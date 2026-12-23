//! Settings owned by this installation. Only the two mini-app preferences
//! and the Network login belong to the shared wallet profile.
use crate::payment_auth::Remember;
#[cfg(desktop)]
use crate::power::Awake;
use crate::{Result, authenticate, check_session};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{AppHandle, Manager};
#[cfg(desktop)]
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
#[cfg(desktop)]
use tauri_plugin_updater::{Update, UpdaterExt};

static WRITING: Mutex<()> = Mutex::new(());
#[cfg(desktop)]
static AWAKE: Mutex<Option<Awake>> = Mutex::new(None);
static BACKGROUND: AtomicBool = AtomicBool::new(true);
#[cfg(desktop)]
static UPDATING: tauri::async_runtime::Mutex<()> = tauri::async_runtime::Mutex::const_new(());

pub fn root(app: &AppHandle) -> Result<PathBuf> {
    Ok(app
        .path()
        .data_dir()
        .map_err(|_| "profile")?
        .join(crate::profile::FOLDER))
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

#[derive(Deserialize, Serialize, Clone, Copy)]
#[serde(default)]
pub struct Prefs {
    skip_launch_lock: bool,
    // Missing in older previews. Only an explicit opt-out quits on close.
    background: Option<bool>,
    awake: bool,
    updates: Option<bool>,
    pub received: bool,
    pub mining: bool,
    pub staking: bool,
    pub messages: bool,
    pub community: bool,
}

// Message notifications are on until turned off, as in 1.x.
impl Default for Prefs {
    fn default() -> Self {
        Self {
            skip_launch_lock: false,
            background: None,
            awake: false,
            updates: None,
            received: false,
            mining: false,
            staking: false,
            messages: true,
            community: false,
        }
    }
}

impl Prefs {
    fn close_to_tray(&self) -> bool {
        self.background.unwrap_or(true)
    }
}

// Wallet 1.x kept two of these as marker files. Until this installation has
// chosen, follow them, so an updated copy behaves as the person had it.
pub fn prefs(app: &AppHandle) -> Result<Prefs> {
    let mut prefs: Prefs =
        serde_json::from_value(load(bytes(&path(app)?)?.as_deref())?).map_err(|_| "storage")?;
    if let Ok(dir) = root(app) {
        if prefs.updates.is_none() {
            prefs.updates = Some(!dir.join("updates-by-hand").exists());
        }
        if prefs.background.is_none() && dir.join("closing-quits").exists() {
            prefs.background = Some(false);
        }
    }
    Ok(prefs)
}

pub fn skip_launch_lock(app: &AppHandle) -> bool {
    // Computers open straight to the wallet, as 1.x did, the same on Mac,
    // Windows and Linux (the person chose one behaviour everywhere, so there is
    // no lock at startup or Lock button on any computer). Payments still ask
    // for the wallet password or Touch ID. Only the iPhone keeps Face ID to open.
    cfg!(desktop) || prefs(app).is_ok_and(|p| p.skip_launch_lock)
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
    Staking,
    Messages,
    Community,
}

// Display-only, scoped to this installation. Never used to unlock or sign.
#[cfg(not(target_os = "macos"))]
pub fn orn_preference(app: &AppHandle, id: &str) -> Result<Option<bool>> {
    let prefs = load(bytes(&path(app)?)?.as_deref())?;
    Ok(prefs["remember_orn"][id].as_bool())
}

pub fn set_orn_preference(app: &AppHandle, id: &str, enabled: Option<bool>) -> Result<()> {
    patch(&path(app)?, |prefs| {
        if prefs["remember_orn"].is_null() {
            prefs["remember_orn"] = json!({});
        }
        let entries = prefs["remember_orn"].as_object_mut().ok_or("storage")?;
        if let Some(on) = enabled {
            entries.insert(id.to_owned(), json!(on));
        } else {
            entries.remove(id);
        }
        Ok(())
    })
}

pub fn read(app: &AppHandle) -> Result<Value> {
    let prefs = prefs(app)?;
    let shared = load(bytes(&root(app)?.join("settings.json"))?.as_deref())?;
    let mut result = json!(prefs);
    result["lock"] = json!(!prefs.skip_launch_lock);
    // No "Lock on startup" row on Windows or Linux: nothing to unlock with there.
    result["lockAvailable"] = json!(!cfg!(any(windows, target_os = "linux")));
    result["developer"] = json!(shared["developer_mode"].as_bool().unwrap_or(false));
    result["sync"] = json!(!shared["apps_unsynced"].as_bool().unwrap_or(false));
    result["systemAlerts"] = json!(cfg!(any(target_os = "macos", target_os = "ios")));
    #[cfg(desktop)]
    {
        result["login"] = json!(crate::login::enabled(app));
        result["background"] = json!(background());
        result["awake"] = json!(AWAKE.lock().map_err(|_| "awake")?.is_some());
        result["update"] = json!(LAST_UPDATE.lock().map_err(|_| "update")?.clone());
    }
    // An iPhone's alerts come from the Market server, as in 1.x: on unless
    // turned off, kept in 1.x's own file so the choices carry over.
    #[cfg(target_os = "ios")]
    {
        let off = muted(app);
        for (key, kind) in PUSHED {
            result[key] = json!(!off.iter().any(|k| k == kind));
        }
    }
    result["version"] = json!(app.package_info().version.to_string());
    result["live"] = json!(cfg!(feature = "live"));
    Ok(result)
}

/// The settings' alert keys and the kinds the Market server knows them by.
#[cfg(target_os = "ios")]
const PUSHED: [(&str, &str); 5] = [
    ("received", "received"),
    ("mining", "mining"),
    ("staking", "staking"),
    ("messages", "market"),
    ("community", "community"),
];

/// The kinds of notification turned off on this phone (1.x's file).
#[cfg(mobile)]
pub fn muted(app: &AppHandle) -> Vec<String> {
    root(app)
        .ok()
        .and_then(|dir| fs::read(dir.join("notifications-off.json")).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

#[cfg(target_os = "ios")]
fn set_pushed(app: &AppHandle, key: Key, on: bool) -> Result<()> {
    let name = json!(key);
    let name = name.as_str().ok_or("invalid")?;
    let (_, kind) = PUSHED.iter().find(|(k, _)| *k == name).ok_or("invalid")?;
    let mut off = muted(app);
    off.retain(|k| k != kind);
    if !on {
        off.push((*kind).to_owned());
    }
    off.sort();
    let dir = root(app)?;
    fs::create_dir_all(&dir).map_err(|_| "storage")?;
    orien_net::store::write_replacing(
        &dir.join("notifications-off.json"),
        &serde_json::to_vec(&off).map_err(|_| "storage")?,
        true,
    )
    .map_err(|_| "storage")?;
    std::thread::spawn(crate::push::sync);
    Ok(())
}

pub fn set(app: &AppHandle, generation: u64, key: Key, on: bool) -> Result<Value> {
    match key {
        Key::Lock if !on => authenticate("turn off authentication at startup for Orien Wallet 2.0")
            .map_err(|_| "cancelled")?,
        #[cfg(not(target_os = "ios"))]
        Key::Received | Key::Mining | Key::Staking | Key::Messages | Key::Community if on => crate::alerts::permission()?,
        #[cfg(target_os = "ios")]
        Key::Received | Key::Mining | Key::Staking | Key::Messages | Key::Community
            if on && !crate::push::permission() =>
        {
            return Err("permission");
        }
        // Phones don't open at login, run in a tray, update themselves or
        // keep awake.
        #[cfg(mobile)]
        Key::Login | Key::Background | Key::Updates | Key::Awake => return Err("unavailable"),
        _ => (),
    }
    check_session(app.clone(), generation)?;
    match key {
        #[cfg(target_os = "ios")]
        Key::Received | Key::Mining | Key::Staking | Key::Messages | Key::Community => {
            set_pushed(app, key, on)?
        }
        #[cfg(desktop)]
        Key::Login => {
            crate::login::set(app, on).map_err(|_| "login")?;
            if crate::login::enabled(app) != Some(on) {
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
            #[cfg(desktop)]
            if matches!(key, Key::Awake) {
                set_awake(on)?;
            }
            if let Err(e) = patch(&path, |obj| {
                if matches!(key, Key::Lock) {
                    obj["skip_launch_lock"] = json!(!on);
                } else {
                    obj[json!(key).as_str().ok_or("invalid")?] = json!(on);
                }
                Ok(())
            }) {
                #[cfg(desktop)]
                if matches!(key, Key::Awake) {
                    let _ = set_awake(old.awake);
                }
                return Err(e);
            }
            if matches!(key, Key::Background) {
                BACKGROUND.store(on, Ordering::Release);
            }
        }
    }
    read(app)
}

#[cfg(desktop)]
fn set_awake(on: bool) -> Result<()> {
    let mut hold = AWAKE.lock().map_err(|_| "awake")?;
    if on && hold.is_none() {
        *hold = Some(Awake::acquire("Keeping Orien Wallet awake").ok_or("awake")?);
    } else if !on {
        *hold = None;
    }
    Ok(())
}

#[cfg_attr(mobile, allow(dead_code))]
pub fn background() -> bool {
    BACKGROUND.load(Ordering::Acquire)
}

#[cfg(desktop)]
pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

// Keep a way to show or explicitly quit the wallet even when only mining
// requires it to stay open. Closing a window never tears down the tray.
#[cfg(desktop)]
fn install_tray(app: &AppHandle) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "Show Orien Wallet", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Orien Wallet", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &quit])?;
    #[cfg(target_os = "macos")]
    let icon = include_bytes!("../../../icons/tray-mac.png");
    #[cfg(not(target_os = "macos"))]
    let icon = include_bytes!("../../../icons/tray.png");
    TrayIconBuilder::with_id("wallet")
        .icon(tauri::image::Image::from_bytes(icon)?)
        .icon_as_template(cfg!(target_os = "macos"))
        .tooltip("Orien Wallet 2.0")
        .menu(&menu)
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show(app),
            "quit" => app.exit(0),
            _ => (),
        })
        .on_tray_icon_event(|tray, event| {
            if !cfg!(target_os = "macos")
                && matches!(
                    event,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                )
            {
                show(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

#[cfg(desktop)]
static LAST_UPDATE: Mutex<Option<Value>> = Mutex::new(None);

// Keep one signature-checked download, never an installer path or bytes from JS.
// The main window asks to apply it only after checking for activity and drafts.
#[cfg(desktop)]
static READY: Mutex<Option<(Update, Vec<u8>)>> = Mutex::new(None);

#[cfg(desktop)]
fn automatic(app: &AppHandle) -> bool {
    !cfg!(feature = "live")
        && crate::profile::TEST_ID.is_none()
        && prefs(app).is_ok_and(|p| p.updates.unwrap_or(true))
}

/// iPhone copies come from the App Store, which updates them.
#[cfg(mobile)]
pub async fn update(_app: AppHandle, _install: bool, _generation: Option<u64>) -> Result<Value> {
    Ok(json!({"current": true}))
}

#[cfg(desktop)]
pub async fn update(app: AppHandle, install: bool, generation: Option<u64>) -> Result<Value> {
    let _guard = UPDATING.try_lock().map_err(|_| "checking")?;
    let answer = check_update(&app, install && !cfg!(feature = "live"), generation).await;
    *LAST_UPDATE.lock().map_err(|_| "update")? =
        Some(answer.clone().unwrap_or_else(|_| json!({"failed": true})));
    answer
}

#[cfg(desktop)]
async fn check_update(app: &AppHandle, install: bool, generation: Option<u64>) -> Result<Value> {
    // A test build would install the real Orien Wallet over itself.
    if crate::profile::TEST_ID.is_some() {
        return Ok(json!({"current": true}));
    }
    // Any newer release, 1.x or 2.x: the update key and the endpoint are the
    // same ones Wallet 1.x uses.
    let updater = app
        .updater_builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|_| "update")?;
    let Some(update) = updater.check().await.map_err(|_| "update")? else {
        *READY.lock().map_err(|_| "update")? = None;
        return Ok(json!({"current": true}));
    };
    let version = update.version.clone();
    // A replaced release (including the same version with a different
    // signature) invalidates the previous download.
    let cached = {
        let mut ready = READY.lock().map_err(|_| "update")?;
        if ready
            .as_ref()
            .is_some_and(|(old, _)| old.version != version || old.signature != update.signature)
        {
            *ready = None;
        }
        if install { ready.take() } else { None }
    };
    if install {
        let data = match cached {
            Some((_, bytes)) => bytes,
            None => update
                .download(|_, _| {}, || {})
                .await
                .map_err(|_| "update")?,
        };
        if let Some(generation) = generation {
            check_session(app.clone(), generation)?;
            // Manual installs may wait for an in-flight payment to finish.
            let waiting = root(app)?;
            let _quiet = tauri::async_runtime::spawn_blocking(move || {
                for _ in 0..180 {
                    if let Ok(held) = crate::payments::lock_profile(&waiting) {
                        return Some(held);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(500));
                }
                None
            })
            .await
            .map_err(|_| "update")?
            .ok_or("busy")?;
            check_session(app.clone(), generation)?;
            apply_update(app, update, data, false)?;
        } else if automatic(app) {
            *READY.lock().map_err(|_| "update")? = Some((update, data));
        }
    }
    Ok(json!({"version":version, "installed":install && generation.is_some()}))
}

#[cfg(desktop)]
fn apply_update(app: &AppHandle, update: Update, data: Vec<u8>, quiet: bool) -> Result<()> {
    let dir = root(app)?;
    remember_window(app);
    crate::miner::remember_for_update(app);
    if quiet {
        let _ = fs::write(dir.join("reopen-as"), window_now(app));
    }
    if update.install(data).is_err() {
        crate::miner::forget_resume(app);
        let _ = fs::remove_file(dir.join("reopen-as"));
        return Err("update");
    }
    relaunch(app, quiet);
    Ok(())
}

/// Check at launch, when idle and hourly. The UI rechecks input *after* a slow download.
#[cfg(desktop)]
#[tauri::command]
pub async fn prepare_update(app: AppHandle) -> Result<bool> {
    if prefs(&app)?.updates.unwrap_or(true) {
        if let Err(error) = update(app, true, None).await {
            // Don't apply an older cached release when the feed couldn't be refreshed.
            if error != "checking" {
                *READY.lock().map_err(|_| "update")? = None;
            }
            return Err(error);
        }
    } else {
        *READY.lock().map_err(|_| "update")? = None;
    }
    Ok(READY.lock().map_err(|_| "update")?.is_some())
}

/// Never wait on a busy wallet here: the person could be back by the time
/// the lock opens. The window will check again next minute.
#[cfg(desktop)]
#[tauri::command]
pub async fn install_ready_update(app: AppHandle) -> Result<()> {
    let _guard = UPDATING.try_lock().map_err(|_| "checking")?;
    let mut ready = READY.lock().map_err(|_| "update")?;
    if ready.is_none() {
        return Ok(());
    }
    if !automatic(&app) {
        *ready = None;
        return Ok(());
    }
    if !crate::prompt::password_waiting().is_empty()
        || crate::bridge::confirming()
        || crate::ai::busy()
        || crate::mining::status().bench.is_some()
        || crate::exchange_cmd::moving_orders()
        || app.webview_windows().keys().any(|label| label != "main")
    {
        return Ok(());
    }
    let Ok(_quiet) = crate::payments::lock_profile(&root(&app)?) else {
        return Ok(());
    };
    if let Some((update, data)) = ready.take() {
        drop(ready);
        apply_update(&app, update, data, true)?;
    }
    Ok(())
}

#[cfg(desktop)]
fn remember_window(app: &AppHandle) {
    use tauri_plugin_window_state::{AppHandleExt, StateFlags};
    if app
        .get_webview_window("main")
        .is_some_and(|w| w.is_fullscreen().unwrap_or(false))
    {
        return;
    }
    let _ = app.save_window_state(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED);
}

// How the window was when an update installed by itself, so the new copy
// comes back the same way: "hidden" (closed to the menu bar or tray),
// "minimized", or "behind" (open, under other windows).
#[cfg(desktop)]
fn window_now(app: &AppHandle) -> &'static str {
    let Some(window) = app.get_webview_window("main") else {
        return "hidden";
    };
    if !window.is_visible().unwrap_or(false) {
        "hidden"
    } else if window.is_minimized().unwrap_or(false) {
        "minimized"
    } else {
        "behind"
    }
}

#[cfg(desktop)]
fn reopen_as(app: &AppHandle) -> Option<String> {
    let file = root(app).ok()?.join("reopen-as");
    let how = fs::read_to_string(&file).ok();
    let _ = fs::remove_file(file);
    how
}

// The waiter that opens the new copy once this one (`pid`) has closed, given
// the app's bundle as `$0`. Right after the close the Mac can still count the
// app as open, and an `open` then does nothing: so it tries again until the
// wallet runs. Only the wallet itself counts as running, started with no
// arguments or at login: AI apps and Firefox keep copies of this same program
// going for their tools (`--mcp <app>`, `ai::stdio`), and taking one of those
// for the wallet would leave it closed.
#[cfg(any(target_os = "macos", all(test, unix)))]
fn reopen_script(pid: u32, quiet: bool) -> String {
    format!(
        "while kill -0 {pid} 2>/dev/null; do sleep 0.2; done; i=0; while [ $i -lt 8 ]; do sleep 1; {RUNNING} >/dev/null && exit 0; /usr/bin/open {}\"$0\"; i=$((i+1)); sleep 2; done",
        if quiet { "-g " } else { "" }
    )
}

#[cfg(any(target_os = "macos", all(test, unix)))]
const RUNNING: &str = "pgrep -f \"$0/Contents/MacOS/[^ /]+( --background)?\\$\"";

// The same hand-over as 1.x: Tauri's own restart starts a second copy while
// this one still runs, which on a Mac gets a Dock icon of its own and on Linux
// finds this copy and quits. So close first, and open the new copy after.
#[cfg(desktop)]
fn relaunch(app: &AppHandle, quiet: bool) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        #[cfg(target_os = "macos")]
        let script = {
            let Ok(binary) = tauri::process::current_binary(&app.env()) else {
                app.restart()
            };
            // .../Orien Wallet.app/Contents/MacOS/orien-wallet
            let Some(bundle) = binary
                .ancestors()
                .nth(3)
                .filter(|b| b.extension().is_some_and(|e| e == "app"))
                .map(Path::to_path_buf)
            else {
                app.restart()
            };
            let script = reopen_script(std::process::id(), quiet);
            (script, bundle)
        };
        #[cfg(not(target_os = "macos"))]
        let script = {
            let program = std::env::var_os("APPIMAGE")
                .map(PathBuf::from)
                .or_else(|| tauri::process::current_binary(&app.env()).ok());
            let Some(program) = program else {
                app.restart()
            };
            let _ = quiet;
            (
                format!(
                    "while kill -0 {} 2>/dev/null; do sleep 0.2; done; exec \"$0\"",
                    std::process::id()
                ),
                program,
            )
        };
        let (script, target) = script;
        // In a process group of its own: the system ends every process in an
        // app's group when it quits, which would take this waiter with it.
        let started = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(script)
            .arg(target)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .process_group(0)
            .spawn();
        if started.is_ok() {
            std::process::exit(0);
        }
    }
    app.restart()
}

// Where the window should go at launch. Started at login, or back from an
// update that installed by itself while the person was away: out of sight (or
// minimized, or behind), never in front.
#[cfg(desktop)]
fn show_window(app: &AppHandle) {
    let how = reopen_as(app);
    let tray = app.tray_by_id("wallet").is_some();
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    match how.as_deref() {
        Some("hidden") if tray => return,
        Some("minimized") => {
            let _ = window.show();
            let _ = window.minimize();
            return;
        }
        Some("behind") => {
            let _ = window.show();
            return;
        }
        _ => (),
    }
    if how.is_none() && tray && crate::login::started_at_login() {
        return;
    }
    show(app);
}

/// Phones: nothing to start here. The iPhone's alerts come from the Market
/// server (push.rs), not from watching in the app.
#[cfg(mobile)]
pub fn start(_app: &AppHandle) {}

#[cfg(desktop)]
pub fn start(app: &AppHandle) {
    let options = prefs(app).unwrap_or_default();
    if options.awake {
        let _ = set_awake(true);
    }
    BACKGROUND.store(options.close_to_tray(), Ordering::Release);
    if let Err(error) = install_tray(app) {
        eprintln!("Tray unavailable, minimizing on close instead: {error}");
    }
    crate::login::first_run(app);
    show_window(app);
    // An update that restarted the app stopped the miner: start it again, once.
    crate::miner::resume(app);
    crate::alerts::start(app.clone());
    crate::exchange_cmd::watch(app.clone());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_is_the_default_for_new_and_existing_profiles() {
        assert!(Prefs::default().close_to_tray());
        let old: Prefs = serde_json::from_value(json!({"mining": true})).unwrap();
        assert!(old.close_to_tray());
        let opted_out: Prefs = serde_json::from_value(json!({"background": false})).unwrap();
        assert!(!opted_out.close_to_tray());
    }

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

    /// An AI app's copy of the program isn't the wallet: the wallet is still
    /// opened after an update while one runs.
    #[cfg(unix)]
    #[test]
    fn only_the_wallet_itself_counts_as_reopened() {
        use std::os::unix::fs::PermissionsExt;
        let bundle = std::env::temp_dir().join(format!("orien {}/Orien Wallet.app", getrandom::u64().unwrap()));
        let program = bundle.join("Contents/MacOS/orien-wallet");
        fs::create_dir_all(program.parent().unwrap()).unwrap();
        fs::write(&program, "#!/bin/sh\nread wait\n").unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let running = |args: &[&str]| {
            let mut copy = std::process::Command::new(&program)
                .args(args)
                .stdin(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(300));
            let found = std::process::Command::new("/bin/sh").arg("-c").arg(RUNNING).arg(&bundle).output().unwrap();
            copy.kill().unwrap();
            copy.wait().unwrap();
            found.status.success()
        };
        assert!(running(&[]));
        assert!(running(&[crate::login::QUIET]));
        assert!(!running(&["--mcp", "claude"]));
        assert!(!running(&["/manifest/network.orien.json", "wallet@orien.network"]), "Firefox's copy");
        assert!(reopen_script(1, false).contains(RUNNING));
        fs::remove_dir_all(bundle.parent().unwrap()).unwrap();
    }

    #[test]
    fn message_notifications_are_on_until_turned_off() {
        assert!(Prefs::default().messages);
        let old: Prefs = serde_json::from_value(json!({"mining": true})).unwrap();
        assert!(old.messages && old.mining);
        assert!(!old.staking, "staking rewards wait to be turned on");
        let off: Prefs = serde_json::from_value(json!({"messages": false})).unwrap();
        assert!(!off.messages);
    }
}

// Password and recovery-word prompts are shown inside the wallet window
// (prompt.rs). These run on worker threads and wait for the answer.
pub fn wallet_password(_: &AppHandle, detail: String) -> Result<String> {
    secure_input_as(crate::prompt::Kind::Password, "Wallet password", detail)
}

pub fn secure_input(_: &AppHandle, title: &'static str, detail: String) -> Result<String> {
    secure_input_as(crate::prompt::Kind::Password, title, detail)
}

pub fn recovery_words(_: &AppHandle, title: &'static str, detail: String) -> Result<String> {
    secure_input_as(crate::prompt::Kind::Words, title, detail)
}

/// Shows new recovery words to write down. Ok only after "I saved my words".
pub fn show_words(
    _: &AppHandle,
    title: &'static str,
    detail: String,
    account: u32,
    words: Vec<String>,
) -> Result<()> {
    crate::prompt::ask(crate::prompt::Kind::Backup { account }, title, detail, false, words)
        .map(|_| ())
}

fn secure_input_as(kind: crate::prompt::Kind, title: &str, detail: String) -> Result<String> {
    crate::prompt::ask(kind, title, detail, false, Vec::new()).map(|a| a.secret.to_string())
}

// Mac signing requires a separate, explicit Touch ID enrollment in Settings.
const CAN_REMEMBER: bool = cfg!(any(windows, target_os = "ios"));

fn remembered(answer: crate::prompt::Answer) -> (String, Remember) {
    let choice = if answer.remember {
        Remember::Device
    } else {
        Remember::Never
    };
    (answer.secret.to_string(), choice)
}

#[cfg(not(target_os = "macos"))]
pub fn payment_password(_: &AppHandle, detail: String) -> Result<(String, Remember)> {
    crate::prompt::ask(
        crate::prompt::Kind::Password,
        "Wallet password",
        detail,
        CAN_REMEMBER,
        Vec::new(),
    )
    .map(remembered)
}

pub fn confirm_password(_: &AppHandle) -> Result<(String, Remember)> {
    crate::prompt::ask(
        crate::prompt::Kind::Password,
        "Confirm wallet password",
        "Enter the same password again.".into(),
        CAN_REMEMBER,
        Vec::new(),
    )
    .map(remembered)
}
