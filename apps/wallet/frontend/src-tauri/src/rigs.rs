//! Network account operations for Your rigs. Only fixed routes and local
//! miner readings are sent. No webview-supplied telemetry or session data.
#[cfg(not(target_os = "ios"))]
use crate::mining;
use crate::{
    Result, check_session,
    messages::{Network, decode, still_current},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{fs, sync::Mutex};
#[cfg(not(target_os = "ios"))]
use std::{
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
use tauri::{AppHandle, Manager};

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Action {
    List {
        pairing: bool,
    },
    Rotate {
        viewer: u64,
    },
    Rename {
        viewer: u64,
        id: String,
        name: String,
    },
    Remove {
        viewer: u64,
        id: String,
    },
}

fn valid_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|c| c.is_ascii_hexdigit())
}

// A separate device ID keeps a 2.0 stop from overwriting a simultaneous
// 1.x report. The common machine tag groups the two in the list.
fn device(app: &AppHandle) -> Result<String> {
    static ID: Mutex<Option<String>> = Mutex::new(None);
    let mut id = ID.lock().map_err(|_| "unavailable")?;
    if let Some(value) = id.as_ref() {
        return Ok(value.clone());
    }
    let dir = app.path().app_data_dir().map_err(|_| "settings")?;
    let file = dir.join("mining-device");
    let value = match fs::read_to_string(&file) {
        Ok(value) if value.len() == 32 && value.bytes().all(|c| c.is_ascii_hexdigit()) => value,
        _ => {
            let mut bytes = [0; 16];
            getrandom::fill(&mut bytes).map_err(|_| "unavailable")?;
            let value: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            fs::create_dir_all(dir).map_err(|_| "settings")?;
            orien_net::store::write_replacing(&file, value.as_bytes(), true)
                .map_err(|_| "settings")?;
            value
        }
    };
    *id = Some(value.clone());
    Ok(value)
}

fn list(app: &AppHandle, network: &Network) -> Result<Value> {
    let machine = orien_net::machine::tag()
        .map(|id| format!("&machine={id}"))
        .unwrap_or_default();
    network.get(&format!("rigs?device={}{machine}", device(app)?))
}

fn execute(app: &AppHandle, generation: u64, network: &Network, action: Action) -> Result<Value> {
    if !network.signed_in() {
        return Err("signed-out");
    }
    let (viewer, method, path, data) = match action {
        Action::List { pairing } => {
            let mut answer = list(app, network)?;
            let viewer = network.get("me")?["account"]["id"]
                .as_u64()
                .ok_or("signed-out")?;
            let fields = answer.as_object_mut().ok_or("unavailable")?;
            fields.insert("viewer".into(), json!(viewer));
            if !pairing {
                fields.remove("code");
            }
            return Ok(answer);
        }
        Action::Rotate { viewer } => (viewer, "POST", "rigs/code".to_string(), Some(json!({}))),
        Action::Rename { viewer, id, name } if valid_id(&id) => {
            let name = name.trim();
            if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
                return Err("invalid");
            }
            (
                viewer,
                "PUT",
                format!("rigs/{id}"),
                Some(json!({"name":name})),
            )
        }
        Action::Remove { viewer, id } if valid_id(&id) => {
            let answer = list(app, network)?;
            let rig = answer["rigs"]
                .as_array()
                .and_then(|rows| rows.iter().find(|row| row["id"] == id))
                .ok_or("not-found")?;
            if rig["kind"] == "app" && (rig["online"] != false || answer["this"] == id) {
                return Err("refused");
            }
            (viewer, "DELETE", format!("rigs/{id}"), None)
        }
        _ => return Err("invalid"),
    };
    network.require(Some(viewer))?;
    still_current(app, generation, network)?;
    let request = network.request(method, &path);
    decode(
        match data {
            Some(data) => request.send_json(data),
            None => request.call(),
        },
        true,
    )
}

#[tauri::command]
pub async fn rigs(app: AppHandle, generation: u64, action: Action) -> Result<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        check_session(app.clone(), generation)?;
        let network = Network::new(&app)?;
        let result = execute(&app, generation, &network, action);
        still_current(&app, generation, &network)?;
        result
    })
    .await
    .map_err(|_| "unavailable")?
}

// iPhones never mine, so they have nothing to report.
#[cfg(not(target_os = "ios"))]
fn name() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        #[cfg(target_os = "macos")]
        if let Ok(out) = std::process::Command::new("/usr/sbin/scutil")
            .args(["--get", "ComputerName"])
            .output()
            && out.status.success()
        {
            return String::from_utf8_lossy(&out.stdout).trim().to_string();
        }
        // Nothing rather than a stand-in: Orien Network keeps the first
        // name it hears, so a made-up one would stick.
        std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .ok()
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .or_else(hostname)
            .map(|n| n.trim_end_matches(".local").to_string())
            .unwrap_or_default()
    })
}

// Windows always sets COMPUTERNAME, and a command there would flash a window.
#[cfg(not(any(target_os = "ios", windows)))]
fn hostname() -> Option<String> {
    std::process::Command::new("hostname")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        // A phone's hostname is "localhost": no name at all.
        .filter(|n| !n.is_empty() && n != "localhost")
}

#[cfg(windows)]
fn hostname() -> Option<String> {
    None
}

#[cfg(not(target_os = "ios"))]
fn report(app: &AppHandle, status: &mining::Status) -> Result<()> {
    let network = Network::new(app)?;
    if !network.signed_in() {
        return Ok(());
    }
    let report = json!({
        "device": device(app)?, "name": name(), "machine": orien_net::machine::tag(),
        "system": format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        "version": env!("CARGO_PKG_VERSION"), "address": status.address,
        "mining": status.running, "tries_per_second": if status.running && !status.preparing {status.tries_per_second} else {0.0},
        "threads": status.threads, "epoch": status.epoch.unwrap_or(0), "shares": status.taken
    });
    decode(network.request("POST", "rigs/app").send_json(report), true)?;
    Ok(())
}

#[cfg(not(target_os = "ios"))]
static REPORT_FAILED: AtomicBool = AtomicBool::new(false);

#[cfg(not(target_os = "ios"))]
pub fn report_failed() -> bool {
    REPORT_FAILED.load(Ordering::Relaxed)
}

#[cfg(not(target_os = "ios"))]
fn send(app: &AppHandle, status: &mining::Status) {
    let result = report(app, status);
    REPORT_FAILED.store(
        !matches!(result, Ok(()) | Err("signed-out")),
        Ordering::Relaxed,
    );
}

// One reporter, started only by explicit mining. It follows mining through
// window locks and pauses indefinitely after the final stopped report.
#[cfg(not(target_os = "ios"))]
pub fn watch(app: AppHandle) {
    static THREAD: OnceLock<thread::Thread> = OnceLock::new();
    THREAD
        .get_or_init(|| {
            thread::spawn(move || {
                let mut sent = false;
                loop {
                    let status = mining::status();
                    if !status.running {
                        if sent {
                            send(&app, &status);
                        }
                        sent = false;
                        thread::park();
                    } else {
                        // Preparation can outlast the server's 20-second online
                        // window. Keep sending a heartbeat with zero speed.
                        send(&app, &status);
                        sent = true;
                        thread::park_timeout(Duration::from_secs(5));
                    }
                }
            })
            .thread()
            .clone()
        })
        .unpark();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_rig_identifiers_can_enter_a_route() {
        assert!(valid_id("0011223344556677"));
        for bad in ["", "../rigs/code", "AABBCCDD?test=12", "00112233445566770"] {
            assert!(!valid_id(bad));
        }
    }
}
