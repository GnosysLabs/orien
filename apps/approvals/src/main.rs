//! Orien Approvals: the small Mac app the founder approves mini apps with.
//!
//! It asks Orien's dashboard (reachable only on Orien's private network)
//! which app versions wait for approval and which in Discover aren't signed
//! yet, and signs the one chosen with Orien's main wallet: a sign-in for the
//! dashboard's address whose one-time value names the exact package. Orien
//! Wallet installs only versions signed so.
//!
//! The wallet's sign-in keys are one-time keys. This app keeps its own slot
//! and count, in its own folder, as another device does, so it never uses a
//! key the wallet app used.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

use base64::Engine;
use orien_net::keys::{OpenError, Wallet};
use tauri::{AppHandle, Manager};

/// Orien's main wallet: the one address whose approvals wallets trust.
const SIGNER: &str = "be5b7cc81cbe475fe002bee2597c30b0ae4f030434e93f12ade7f1a266c6258b";
/// Orien's dashboard, on Orien's private network.
const DASHBOARD: &str = "https://cyphers-vps.yakalo-lizard.ts.net:8448";
/// How long a signature is good for: the dashboard uses it at once.
const GOOD_FOR: u64 = 300;

/// The main wallet, once unlocked, for as long as the app is open.
static OPENED: Mutex<Option<Wallet>> = Mutex::new(None);

fn home() -> PathBuf {
    std::env::var_os("ORIEN_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".orien"))
}

/// The wallet files on this computer: orien's own, and those Orien Wallet knows.
fn wallet_files() -> Vec<PathBuf> {
    let mut all = vec![home().join("wallet")];
    let library = PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/Application Support/network.orien.wallet/settings.json");
    if let Some(settings) = fs::read(library).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) {
        if let Some(chosen) = settings["wallet"].as_str() {
            all.push(chosen.into());
        }
        for w in settings["wallets"].as_array().into_iter().flatten() {
            if let Some(path) = w["path"].as_str() {
                all.push(path.into());
            }
        }
    }
    all
}

/// The main wallet's file, if it's on this computer.
fn main_wallet() -> Option<PathBuf> {
    wallet_files()
        .into_iter()
        .filter(|p| p.is_file())
        .find(|p| Wallet::peek(p).is_ok_and(|(address, _)| address.to_string().eq_ignore_ascii_case(SIGNER)))
}

fn sealed(file: &Path) -> bool {
    fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .is_some_and(|f| f.get("sealed").is_some_and(|s| !s.is_null()))
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(20)).user_agent("orien-approvals").build()
}

fn get(path: &str) -> Result<serde_json::Value, String> {
    agent()
        .get(&format!("{DASHBOARD}/api/admin{path}"))
        .call()
        .map_err(|_| "Orien's dashboard isn't answering. Is Tailscale on?".to_string())?
        .into_json()
        .map_err(|error| error.to_string())
}

/// What waits: new versions to approve, and versions in Discover not signed yet.
#[tauri::command]
async fn list() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let wallet = main_wallet();
        let subs = get("/app-submissions")?;
        let apps = get("/apps")?;
        let item = |kind: &str, v: &serde_json::Value, id: &serde_json::Value, app: &serde_json::Value| {
            serde_json::json!({ "kind": kind, "id": id, "app": app, "name": v["name"], "version": v["version"], "by": v["developer"] })
        };
        let waiting: Vec<_> = subs["submissions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|s| matches!(s["status"].as_str(), Some("waiting" | "reviewing")))
            .map(|s| item("submission", s, &s["id"], &s["app"]))
            .collect();
        let unsigned: Vec<_> = apps["apps"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|a| a["live"].as_bool() == Some(true) && a["signer"].is_null())
            .map(|a| item("app", a, &a["id"], &a["id"]))
            .collect();
        let exchanges = get("/exchanges/to-sign")?;
        let exchange_list: Vec<_> = if exchanges["waiting"].as_bool() == Some(true) {
            let count = exchanges["count"].as_u64().unwrap_or(0);
            let names: Vec<String> = serde_json::from_str::<serde_json::Value>(exchanges["list"].as_str().unwrap_or("{}"))
                .ok()
                .and_then(|l| l["exchanges"].as_array().map(|a| a.iter().filter_map(|e| e["name"].as_str().map(str::to_string)).collect()))
                .unwrap_or_default();
            vec![serde_json::json!({ "kind": "exchanges", "id": "list", "name": "Exchange list", "count": count, "names": names })]
        } else {
            vec![]
        };
        let signed = apps["apps"].as_array().into_iter().flatten().filter(|a| a["live"].as_bool() == Some(true) && !a["signer"].is_null()).count();
        Ok(serde_json::json!({
            "waiting": waiting,
            "exchanges": exchange_list,
            "unsigned": unsigned,
            "signed": signed,
            "wallet": wallet.is_some(),
            "unlocked": OPENED.lock().unwrap().is_some(),
            "password": wallet.as_deref().is_some_and(sealed),
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// This app's next one-time key: its own slot, counted before it signs.
fn next_key(app: &AppHandle) -> Result<(u32, u32), String> {
    let dir = app.path().app_data_dir().map_err(|error| error.to_string())?;
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let file = dir.join("sign-in.json");
    let saved = fs::read(&file).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    let (mut slot, mut next) = saved.map_or((0, 0), |s| (s["slot"].as_u64().unwrap_or(0) as u32, s["next"].as_u64().unwrap_or(0) as u32));
    if next == 0 || next >= 1 << orien_crypto::signin::BOTTOM_HEIGHT {
        let random = orien_net::keys::random_seed();
        slot = u32::from_le_bytes([random[0], random[1], random[2], 0]);
        next = 0;
    }
    let key = (slot, next);
    let body = serde_json::to_vec(&serde_json::json!({ "slot": slot, "next": next + 1 })).map_err(|error| error.to_string())?;
    let temp = dir.join("sign-in.json.new");
    fs::write(&temp, body).map_err(|error| error.to_string())?;
    fs::rename(&temp, &file).map_err(|error| error.to_string())?;
    Ok(key)
}

/// Approves a waiting version ("submission", its number), signs one in
/// Discover ("app", its id) or signs the exchange list ("exchanges") with
/// the main wallet. The wallet's password the
/// first time, if it has one.
#[tauri::command]
async fn approve(app: AppHandle, kind: String, id: String, password: Option<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (to_sign, post) = match kind.as_str() {
            "submission" => (format!("/app-submissions/{id}/to-sign"), format!("/app-submissions/{id}/approve")),
            "app" => (format!("/apps/{id}/to-sign"), format!("/apps/{id}/sign")),
            "exchanges" => ("/exchanges/to-sign".to_string(), "/exchanges/sign".to_string()),
            _ => return Err("That isn't something to approve.".to_string()),
        };
        let what = get(&to_sign)?;
        let message = what["message"].as_str().ok_or("The dashboard didn't say what to sign.")?.to_string();
        let version = what["version"].as_str().unwrap_or("").to_string();
        let proof = {
            let mut opened = OPENED.lock().unwrap();
            if opened.is_none() {
                let file = main_wallet().ok_or("Orien's main wallet isn't on this computer.")?;
                let password = password.filter(|p| !p.is_empty());
                let wallet = Wallet::open(&file, password.as_deref()).map_err(|error| match error.downcast_ref::<OpenError>() {
                    Some(OpenError::NeedsPassword) => "password: needed".to_string(),
                    Some(OpenError::WrongPassword) => "password: wrong".to_string(),
                    _ => format!("Couldn't open the wallet: {error}"),
                })?;
                *opened = Some(wallet);
            }
            let wallet = opened.as_mut().expect("just opened");
            let (slot, leaf) = next_key(&app)?;
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let proof = wallet.sign_in(slot, leaf, DASHBOARD, &message, now, now + GOOD_FOR).map_err(|error| error.to_string())?;
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(borsh::to_vec(&proof).map_err(|error| error.to_string())?)
        };
        match agent().post(&format!("{DASHBOARD}/api/admin{post}")).send_json(serde_json::json!({ "proof": proof, "version": version })) {
            Ok(_) => Ok(()),
            Err(ureq::Error::Status(_, response)) => Err(response
                .into_json::<serde_json::Value>()
                .ok()
                .and_then(|v| v["error"].as_str().map(str::to_string))
                .unwrap_or_else(|| "The dashboard refused it.".into())),
            Err(_) => Err("Orien's dashboard isn't answering. Is Tailscale on?".into()),
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![list, approve])
        .run(tauri::generate_context!())
        .expect("Orien Approvals couldn't start");
}
