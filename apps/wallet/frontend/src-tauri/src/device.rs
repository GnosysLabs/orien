//! Settings owned by this installation. Only the two mini-app preferences
//! and the Network login belong to the shared wallet profile.
use crate::{Result, alerts, authenticate, check_session};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{
    AppHandle, Manager,
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_updater::UpdaterExt;

static WRITING: Mutex<()> = Mutex::new(());
static AWAKE: Mutex<Option<Child>> = Mutex::new(None);
static BACKGROUND: AtomicBool = AtomicBool::new(false);
static UPDATING: tauri::async_runtime::Mutex<()> = tauri::async_runtime::Mutex::const_new(());

pub fn root(app: &AppHandle) -> Result<PathBuf> {
    Ok(app
        .path()
        .data_dir()
        .map_err(|_| "profile")?
        .join("network.orien.wallet"))
}

fn path(app: &AppHandle) -> Result<PathBuf> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|_| "storage")?
        .join("device.json"))
}

fn bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(raw) => Ok(Some(raw)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(_) => Err("storage"),
    }
}

fn load(raw: Option<&[u8]>) -> Result<Value> {
    match raw {
        None => Ok(json!({})),
        Some(raw) => serde_json::from_slice::<Value>(raw)
            .ok()
            .filter(Value::is_object)
            .ok_or("storage"),
    }
}

// Preserve fields added by the other wallet, and refuse a stale write.
pub fn patch(path: &Path, change: impl FnOnce(&mut Value) -> Result<()>) -> Result<()> {
    let _guard = WRITING.lock().map_err(|_| "storage")?;
    let original = bytes(path)?;
    let mut obj = load(original.as_deref())?;
    change(&mut obj)?;
    let dir = path.parent().ok_or("storage")?;
    fs::create_dir_all(dir).map_err(|_| "storage")?;
    let temp = path.with_extension(format!("{}.tmp", getrandom::u64().map_err(|_| "storage")?));
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&temp).map_err(|_| "storage")?;
    let result = (|| {
        file.write_all(&serde_json::to_vec(&obj).map_err(|_| "storage")?)
            .and_then(|_| file.sync_all())
            .map_err(|_| "storage")?;
        if bytes(path)? != original {
            return Err("changed");
        }
        fs::rename(&temp, path).map_err(|_| "storage")
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[derive(Deserialize, Serialize, Default, Clone, Copy)]
#[serde(default)]
pub struct Prefs {
    skip_launch_lock: bool,
    background: bool,
    awake: bool,
    updates: bool,
    pub received: bool,
    pub mining: bool,
    pub messages: bool,
    pub community: bool,
}

pub fn prefs(app: &AppHandle) -> Result<Prefs> {
    serde_json::from_value(load(bytes(&path(app)?)?.as_deref())?).map_err(|_| "storage")
}

pub fn skip_launch_lock(app: &AppHandle) -> bool {
    prefs(app).is_ok_and(|p| p.skip_launch_lock)
}

#[derive(Deserialize, Serialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Key {
    Lock,
    Sync,
    Developer,
    Login,
    Background,
    Updates,
    Awake,
    Received,
    Mining,
    Messages,
    Community,
}

pub fn read(app: &AppHandle) -> Result<Value> {
    let prefs = prefs(app)?;
    let shared = load(bytes(&root(app)?.join("settings.json"))?.as_deref())?;
    let mut result = json!(prefs);
    result["lock"] = json!(!prefs.skip_launch_lock);
    result["developer"] = json!(shared["developer_mode"].as_bool().unwrap_or(false));
    result["sync"] = json!(!shared["apps_unsynced"].as_bool().unwrap_or(false));
    result["login"] = json!(app.autolaunch().is_enabled().ok());
    result["background"] = json!(background());
    result["awake"] = json!(
        AWAKE
            .lock()
            .map_err(|_| "awake")?
            .as_mut()
            .is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    );
    result["version"] = json!(app.package_info().version.to_string());
    result["live"] = json!(cfg!(feature = "live"));
    result["update"] = json!(LAST_UPDATE.lock().map_err(|_| "update")?.clone());
    Ok(result)
}

pub fn set(app: &AppHandle, generation: u64, key: Key, on: bool) -> Result<Value> {
    match key {
        Key::Lock if !on => authenticate("turn off authentication at startup for Orien Wallet 2.0")
            .map_err(|_| "cancelled")?,
        Key::Received | Key::Mining | Key::Messages | Key::Community if on => alerts::permission()?,
        _ => (),
    }
    check_session(app.clone(), generation)?;
    match key {
        Key::Login => {
            let launch = app.autolaunch();
            if on {
                launch.enable()
            } else {
                launch.disable()
            }
            .map_err(|_| "login")?;
            if launch.is_enabled().ok() != Some(on) {
                return Err("login");
            }
        }
        Key::Sync | Key::Developer => patch(&root(app)?.join("settings.json"), |obj| {
            match key {
                Key::Sync => obj["apps_unsynced"] = json!(!on),
                _ => obj["developer_mode"] = json!(on),
            }
            Ok(())
        })?,
        _ => {
            let path = path(app)?;
            let old = prefs(app)?;
            match key {
                Key::Background => set_background(app, on)?,
                Key::Awake => set_awake(on)?,
                _ => (),
            }
            if let Err(e) = patch(&path, |obj| {
                if matches!(key, Key::Lock) {
                    obj["skip_launch_lock"] = json!(!on);
                } else {
                    obj[json!(key).as_str().ok_or("invalid")?] = json!(on);
                }
                Ok(())
            }) {
                match key {
                    Key::Background => {
                        let _ = set_background(app, old.background);
                    }
                    Key::Awake => {
                        let _ = set_awake(old.awake);
                    }
                    _ => (),
                }
                return Err(e);
            }
        }
    }
    read(app)
}

fn set_awake(on: bool) -> Result<()> {
    let mut hold = AWAKE.lock().map_err(|_| "awake")?;
    if let Some(child) = hold.as_mut() {
        if child.try_wait().map_err(|_| "awake")?.is_none() {
            if on {
                return Ok(());
            }
            child
                .kill()
                .and_then(|_| child.wait())
                .map_err(|_| "awake")?;
        }
        *hold = None;
    }
    if on {
        *hold = Some(
            Command::new("/usr/bin/caffeinate")
                .args(["-i", "-s", "-w", &std::process::id().to_string()])
                .spawn()
                .map_err(|_| "awake")?,
        );
    }
    Ok(())
}

pub fn background() -> bool {
    BACKGROUND.load(Ordering::Acquire)
}

pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn set_background(app: &AppHandle, on: bool) -> Result<()> {
    if on && app.tray_by_id("wallet").is_none() {
        let show_item = MenuItem::with_id(app, "show", "Show Orien Wallet", true, None::<&str>)
            .map_err(|_| "tray")?;
        let quit = MenuItem::with_id(app, "quit", "Quit Orien Wallet", true, None::<&str>)
            .map_err(|_| "tray")?;
        let menu = Menu::with_items(app, &[&show_item, &quit]).map_err(|_| "tray")?;
        let icon = tauri::image::Image::from_bytes(include_bytes!("../../../icons/tray-mac.png"))
            .map_err(|_| "tray")?;
        TrayIconBuilder::with_id("wallet")
            .icon(icon)
            .icon_as_template(true)
            .menu(&menu)
            .on_menu_event(|app, event| match event.id().as_ref() {
                "show" => show(app),
                "quit" => app.exit(0),
                _ => (),
            })
            .build(app)
            .map_err(|_| "tray")?;
    } else if !on {
        app.remove_tray_by_id("wallet");
    }
    BACKGROUND.store(on, Ordering::Release);
    Ok(())
}

static LAST_UPDATE: Mutex<Option<Value>> = Mutex::new(None);

pub async fn update(app: AppHandle, install: bool, generation: Option<u64>) -> Result<Value> {
    let _guard = UPDATING.try_lock().map_err(|_| "checking")?;
    let answer = check_update(&app, install && !cfg!(feature = "live"), generation).await;
    *LAST_UPDATE.lock().map_err(|_| "update")? =
        Some(answer.clone().unwrap_or_else(|_| json!({"failed": true})));
    answer
}

async fn check_update(app: &AppHandle, install: bool, generation: Option<u64>) -> Result<Value> {
    let updater = app
        .updater_builder()
        .timeout(std::time::Duration::from_secs(30))
        .version_comparator(|current, release| {
            release.version.major == current.major && release.version > current
        })
        .build()
        .map_err(|_| "update")?;
    let Some(update) = updater.check().await.map_err(|_| "update")? else {
        return Ok(json!({"current": true}));
    };
    if install {
        let data = update
            .download(|_, _| {}, || {})
            .await
            .map_err(|_| "update")?;
        if let Some(generation) = generation {
            check_session(app.clone(), generation)?;
        } else if !prefs(app)?.updates {
            return Err("cancelled");
        }
        update.install(data).map_err(|_| "update")?;
    }
    Ok(json!({"version":update.version, "installed":install}))
}

pub fn start(app: &AppHandle) {
    let options = prefs(app).unwrap_or_default();
    if options.awake {
        let _ = set_awake(true);
    }
    if options.background {
        let _ = set_background(app, true);
    }
    if options.updates {
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            let _ = update(handle, true, None).await;
        });
    }
    alerts::start(app.clone());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_preserve_other_fields_and_reject_bad_files() {
        let path =
            std::env::temp_dir().join(format!("orien-settings-{}.json", getrandom::u64().unwrap()));
        patch(&path, |v| {
            v["wallets"] = json!([{"name":"Example"}]);
            Ok(())
        })
        .unwrap();
        patch(&path, |v| {
            v["apps_unsynced"] = json!(true);
            Ok(())
        })
        .unwrap();
        let data = load(bytes(&path).unwrap().as_deref()).unwrap();
        assert_eq!(data["wallets"][0]["name"], "Example");
        assert_eq!(data["apps_unsynced"], true);
        fs::write(&path, b"bad").unwrap();
        assert!(patch(&path, |_| Ok(())).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"bad");
        fs::remove_file(path).unwrap();
        assert!(!Prefs::default().skip_launch_lock);
    }
}

// Passwords never travel through the webview, including in Live builds.
pub fn wallet_password(app: &AppHandle, detail: String) -> Result<String> {
    secure_input(app, "Wallet password", detail)
}

#[cfg(target_os = "macos")]
pub fn secure_input(app: &AppHandle, title: &'static str, detail: String) -> Result<String> {
    use objc2::MainThreadOnly;
    use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSSecureTextField};
    use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};

    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    app.run_on_main_thread(move || {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let prompt = NSAlert::new(mtm);
        prompt.setMessageText(&NSString::from_str(title));
        prompt.setInformativeText(&NSString::from_str(&detail));
        let input = NSSecureTextField::initWithFrame(
            NSSecureTextField::alloc(mtm),
            NSRect::new(NSPoint::new(0., 0.), NSSize::new(300., 24.)),
        );
        prompt.setAccessoryView(Some(&input));
        prompt.window().setInitialFirstResponder(Some(&input));
        prompt.addButtonWithTitle(&NSString::from_str("Continue"));
        prompt.addButtonWithTitle(&NSString::from_str("Cancel"));
        let answer = (prompt.runModal() == NSAlertFirstButtonReturn)
            .then(|| input.stringValue().to_string());
        input.setStringValue(&NSString::from_str(""));
        let _ = tx.send(answer);
    })
    .map_err(|_| "cancelled")?;
    rx.recv()
        .ok()
        .flatten()
        .filter(|s| !s.is_empty())
        .ok_or("cancelled")
}

#[cfg(windows)]
pub fn secure_input(app: &AppHandle, title: &'static str, detail: String) -> Result<String> {
    windows_dialog(app, title, detail, false)
}

#[cfg(windows)]
pub fn windows_dialog(
    app: &AppHandle,
    title: &'static str,
    detail: String,
    backup: bool,
) -> Result<String> {
    let window = app.get_webview_window("main").ok_or("unavailable")?;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    app.run_on_main_thread(move || {
        let Ok(hwnd) = window.hwnd() else { return };
        let _ = tx.send(crate::windows_prompt::show(hwnd.0, title, detail, backup));
    })
    .map_err(|_| "unavailable")?;
    rx.recv().ok().flatten().ok_or("cancelled")
}

#[cfg(target_os = "linux")]
pub fn secure_input(app: &AppHandle, title: &'static str, detail: String) -> Result<String> {
    linux_dialog(app, title, detail, false)
}

// Run only on GTK's main thread. The webview receives neither the secret
// typed into the masked entry nor the recovery words shown for backup.
#[cfg(target_os = "linux")]
pub fn linux_dialog(
    app: &AppHandle,
    title: &'static str,
    detail: String,
    backup: bool,
) -> Result<String> {
    use gtk::{Dialog, DialogFlags, Entry, InputPurpose, Label, ResponseType, prelude::*};
    let window = app.get_webview_window("main").ok_or("unavailable")?;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    app.run_on_main_thread(move || {
        let Ok(parent) = window.gtk_window() else {
            return;
        };
        let confirm = if backup {
            "I saved my words"
        } else {
            "Continue"
        };
        let dialog = Dialog::with_buttons(
            Some(title),
            Some(&parent),
            DialogFlags::MODAL | DialogFlags::DESTROY_WITH_PARENT,
            &[
                ("Cancel", ResponseType::Cancel),
                (confirm, ResponseType::Ok),
            ],
        );
        let area = dialog.content_area();
        area.set_margin(18);
        area.set_spacing(16);
        let label = Label::new(Some(&detail));
        label.set_line_wrap(true);
        label.set_max_width_chars(56);
        label.set_xalign(0.);
        area.add(&label);
        let entry = Entry::new();
        if backup {
            dialog.set_default_response(ResponseType::Cancel);
        } else {
            entry.set_visibility(false);
            entry.set_input_purpose(InputPurpose::Password);
            entry.set_activates_default(true);
            area.add(&entry);
            dialog.set_default_response(ResponseType::Ok);
            entry.grab_focus();
        }
        dialog.show_all();
        let answer = (dialog.run() == ResponseType::Ok).then(|| entry.text().to_string());
        entry.set_text("");
        label.set_text("");
        dialog.close();
        let _ = tx.send(answer);
    })
    .map_err(|_| "unavailable")?;
    rx.recv()
        .ok()
        .flatten()
        .filter(|s| backup || !s.is_empty())
        .ok_or("cancelled")
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn secure_input(_: &AppHandle, _: &'static str, _: String) -> Result<String> {
    Err("unavailable")
}
