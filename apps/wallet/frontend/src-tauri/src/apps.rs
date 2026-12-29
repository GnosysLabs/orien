//! Mini apps run in dedicated native windows. Only the wallet can manage them.
use crate::messages::{Network, decode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;

include!("../../../src/miniapps/shared.rs");

pub(crate) fn profile_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .data_dir()
        .map_err(|_| "profile")?
        .join(crate::profile::FOLDER))
}

// The app window and its webview have the same label in 2.0.
fn folder_parent(app: &AppHandle, id: &str) -> Option<tauri::WebviewWindow> {
    app.get_webview_window(&label(id))
}

pub fn wallet_only<R: tauri::Runtime>(
    handler: impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke| {
        if invoke.message.webview_ref().label() != "main" {
            invoke
                .resolver
                .reject("Use window.orien to ask the wallet.");
            return true;
        }
        handler(invoke)
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Installed,
    Sync,
    Discover,
    Artwork { path: String },
    /// What the makers say about apps in Discover, in the wallet's language:
    /// the one-line descriptions of `ids`, or the longer text of `about`.
    Words { lang: String, ids: Vec<String>, about: Option<String> },
    Open { id: String },
    Add { id: String },
    Remove { id: String },
    Reorder { ids: Vec<String> },
    Folder,
}

/// The language the wallet's window is shown in, which apps may follow.
static LANGUAGE: Mutex<Option<String>> = Mutex::new(None);

fn language_code(code: &str) -> Option<&str> {
    ((2..=12).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).then_some(code)
}

fn display_language(_: &AppHandle) -> String {
    LANGUAGE.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| "en".into())
}

/// The window says which language it is shown in, as it starts and when the
/// person picks another. Apps already open are told.
#[tauri::command]
pub fn app_language(app: AppHandle, code: String) {
    let Some(code) = language_code(&code) else { return };
    *LANGUAGE.lock().unwrap_or_else(|e| e.into_inner()) = Some(code.into());
    for (name, window) in app.webview_windows() {
        if app_of(&name).is_some() {
            let _ = window.eval(format!("window.__orienLanguage?.({})", json!(code)));
        }
    }
}

// Never replace a package while its window is being created or reading its assets.
static LIBRARY: Mutex<()> = Mutex::new(());
struct Instance {
    manifest: Manifest,
    account: Option<Network>,
    sync: bool,
}
static RUNNING: LazyLock<Mutex<HashMap<String, Arc<Instance>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[tauri::command]
pub async fn apps_request(
    app: AppHandle,
    generation: u64,
    request: Request,
) -> Result<Value, String> {
    crate::check_session(app.clone(), generation)?;
    let host = app.clone();
    let answer = tauri::async_runtime::spawn_blocking(move || run(&host, generation, request))
        .await
        .map_err(|e| e.to_string())?;
    crate::check_session(app, generation)?;
    answer
}

fn run(app: &AppHandle, generation: u64, request: Request) -> Result<Value, String> {
    let root = apps_dir(app)?;
    let picked = match &request {
        Request::Artwork { path } => {
            let url = artwork_url(path).ok_or("Invalid app artwork.")?;
            return Ok(Value::String(crate::messages::media::public_picture(&url)?));
        }
        Request::Discover => {
            return crate::board::apps_catalog(None)
                .map(|catalog| catalog["apps"].clone())
                .map_err(|_| {
                    "Couldn’t reach Discover. Check your connection and try again.".into()
                });
        }
        Request::Words { lang, ids, about } => {
            if language_code(lang).is_none()
                || ids.len() > 100
                || ids.iter().chain(about).any(|id| clean_id(id).is_none())
            {
                return Err("Invalid app ID.".into());
            }
            return crate::board::app_words(&json!({"lang":lang, "ids":ids, "about":about}));
        }
        Request::Sync => return sync_library(app, generation, &root).map(Value::Bool),
        Request::Folder => {
            if !preferences(app).is_some_and(|p| p.developer_mode) {
                return Err("Turn on Developer Mode in Settings first.".into());
            }
            let mut picker = app
                .dialog()
                .file()
                .set_title("Choose an app folder with index.html and orien-app.json");
            if let Some(window) = app.get_webview_window("main") {
                picker = picker.set_parent(&window);
            }
            let Some(path) = picker
                .blocking_pick_folder()
                .and_then(|p| p.into_path().ok())
            else {
                return Ok(Value::Null);
            };
            Some(path)
        }
        _ => None,
    };
    let _library = LIBRARY.lock().map_err(|_| "The app library is busy.")?;
    crate::check_session(app.clone(), generation)?;
    match request {
        Request::Installed => {
            return Ok(
                json!({"apps":installed(app.clone())?, "developer": preferences(app).is_some_and(|p| p.developer_mode)}),
            );
        }
        Request::Discover | Request::Artwork { .. } | Request::Words { .. } | Request::Sync => {
            unreachable!()
        },
        Request::Folder => {
            let path = picked.ok_or("Choose a folder first.")?;
            let m = manifest(&path)
                .filter(|m| !m.id.ends_with(DEV) && !m.name.trim().is_empty())
                .ok_or("Choose an app folder with a valid orien-app.json.")?;
            app_asset(&path, "index.html").ok_or("This folder is missing index.html.")?;
            let id = format!("{}{DEV}", m.id);
            ensure_closed(app, &id)?;
            let dest = root.join(&id);
            std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
            std::fs::write(dest.join("dev.json"), json!({"path":path}).to_string())
                .map_err(|e| e.to_string())?;
            return Ok(json!(id));
        }
        Request::Open { id } => {
            clean_id(&id).ok_or("Invalid app ID.")?;
            open(app, generation, &id)?;
        }
        Request::Add { id } => {
            clean_id(&id)
                .filter(|key| !key.ends_with(DEV))
                .ok_or("Invalid app ID.")?;
            ensure_closed(app, &id)?;
            fetch(&root, &id)?;
            mark(&root, &id, true);
        }
        Request::Reorder { ids } => {
            let mut seen = std::collections::HashSet::new();
            if ids.len() > 500 || ids.iter().any(|id| clean_id(id).is_none() || !seen.insert(id)) {
                return Err("Invalid app order.".into());
            }
            let changed = now_ms().max(order(&root).changed.saturating_add(1));
            let data = serde_json::to_vec(&Order { apps: ids, changed }).map_err(|e| e.to_string())?;
            orien_net::store::write_replacing(&order_file(&root), &data, true)
                .map_err(|_| "Could not save the app order.")?;
        }
        Request::Remove { id } => {
            clean_id(&id).ok_or("Invalid app ID.")?;
            ensure_closed(app, &id)?;
            // Remove only the library entry. Never follow a development folder pointer.
            let dir = root.join(&id);
            if !dir.join("dev.json").is_file() && !dir.join("files/orien-app.json").is_file() {
                return Err("That app is no longer installed.".into());
            }
            std::fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
            if !id.ends_with(DEV) {
                mark(&root, &id, false);
            }
        }
    }
    Ok(Value::Null)
}

// Accept only the Market's versioned public assets, including nested screenshots.
// Pass path components to URL separately so a filename cannot change the route.
fn artwork_url(path: &str) -> Option<String> {
    let tail = path.strip_prefix("/api/market/apps/")?;
    let mut parts = tail.splitn(4, '/');
    let id = clean_id(parts.next()?)?;
    let version = parts.next()?;
    if id.ends_with(DEV)
        || parts.next()? != "asset"
        || version.split('.').count() != 3
        || !version
            .split('.')
            .all(|part| (1..=6).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let name = parts.next()?;
    if name.len() > 200
        || name.contains('\\')
        || name.chars().any(char::is_control)
        || name
            .split('/')
            .any(|part| part.is_empty() || part.starts_with('.'))
    {
        return None;
    }
    let mut url = tauri::Url::parse(crate::board::base()).ok()?;
    url.path_segments_mut()
        .ok()?
        .extend(["api", "market", "apps", id, version, "asset"])
        .extend(name.split('/'));
    Some(url.into())
}

// Keep the shared profile's installation history for account reconciliation.
fn mark(root: &Path, id: &str, added: bool) {
    let mut kept = lines(root);
    kept.insert(id.into(), json!({"added":added,"changed":now_ms()}));
    save_lines(root, &kept);
}

fn ensure_closed(app: &AppHandle, id: &str) -> Result<(), String> {
    if app.get_webview_window(&label(id)).is_some() {
        return Err("Close the app window first.".into());
    }
    Ok(())
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct AppPreferences {
    developer_mode: bool,
    apps_unsynced: bool,
}

fn preferences(app: &AppHandle) -> Option<AppPreferences> {
    let file = profile_dir(app).ok()?.join("settings.json");
    match std::fs::read(file) {
        Ok(bytes) => serde_json::from_slice(&bytes).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(AppPreferences::default()),
        Err(_) => None,
    }
}

fn sync_enabled(app: &AppHandle) -> bool {
    preferences(app).is_some_and(|p| !p.apps_unsynced)
}

fn open(app: &AppHandle, generation: u64, id: &str) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(&label(id)) {
        let _ = window.unminimize();
        return window
            .show()
            .and_then(|_| window.set_focus())
            .map_err(|e| e.to_string());
    }
    let root = apps_dir(app)?;
    let files = files_of(&root, id);
    let m = manifest(&files)
        .filter(|m| m.id == app_id(id) && is_dev(&root, id) == id.ends_with(DEV))
        .ok_or("That app isn't available on this computer.")?;
    app_asset(&files, "index.html").ok_or("The app's index.html is missing.")?;
    if wallet_too_old(m.min_wallet.as_deref()) {
        return Err(UPDATE_TO_OPEN.into());
    }
    let account = Network::new(app).ok();
    // Only enable writes after a successful pull for this exact login. Offline
    // launches continue with the app's own on-device store.
    let saved = account
        .as_ref()
        .filter(|n| n.signed_in() && !id.ends_with(DEV) && sync_enabled(app))
        .and_then(|n| {
            decode(
                n.request("GET", &format!("me/apps/{id}/data"))
                    .timeout(Duration::from_secs(4))
                    .call(),
                false,
            )
            .ok()
        });
    crate::check_session(app.clone(), generation)?;
    let home = format!("{SCHEME}://localhost/{id}/");
    let url = format!("{home}index.html")
        .parse()
        .map_err(|_| "Invalid app URL.")?;
    #[cfg(windows)]
    let home_alt = format!("http://{SCHEME}.localhost/{id}/");
    let builder = WebviewWindowBuilder::new(app, label(id), WebviewUrl::CustomProtocol(url))
        .title(&m.name)
        .inner_size(1100., 740.)
        .min_inner_size(760., 520.)
        .prevent_overflow()
        .resizable(true)
        .disable_drag_drop_handler()
        .initialization_script(bridge(app, &m, saved.as_ref(), crate::orn_pay::currencies()))
        .on_navigation(move |url| {
            #[cfg(windows)]
            if url.as_str().starts_with(&home_alt) {
                return true;
            }
            url.as_str().starts_with(&home)
        })
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .on_permission_request(|_, _| tauri::webview::PermissionResponse::Deny);
    #[cfg(any(windows, target_os = "linux"))]
    let builder = builder.data_directory(root.join(id).join("data"));
    #[cfg(target_os = "macos")]
    let builder = {
        let digest = blake3::hash(format!("orien-app:{id}").as_bytes());
        let mut identifier = [0; 16];
        identifier.copy_from_slice(&digest.as_bytes()[..16]);
        builder.data_store_identifier(identifier)
    };
    // Register before build: WebKit may ask for the initial document immediately.
    let instance = Arc::new(Instance {
        manifest: m,
        account,
        sync: saved.is_some(),
    });
    RUNNING.lock().unwrap().insert(id.into(), instance.clone());
    let window = builder.build().map_err(|e| {
        RUNNING.lock().unwrap().remove(id);
        e.to_string()
    })?;
    let key = id.to_owned();
    let handle = app.clone();
    let closing = std::sync::atomic::AtomicBool::new(false);
    window.on_window_event(move |event| match event {
        tauri::WindowEvent::CloseRequested { api, .. } if instance.sync => {
            if let Some(view) = handle.get_webview_window(&label(&key)) {
                api.prevent_close();
                if closing.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                let _ = view.eval("window.__orienFlush?.()");
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(350));
                    let _ = view.destroy();
                });
            }
        }
        tauri::WindowEvent::Destroyed => {
            let mut live = RUNNING.lock().unwrap();
            if live
                .get(&key)
                .is_some_and(|entry| Arc::ptr_eq(entry, &instance))
            {
                live.remove(&key);
            }
        }
        _ => {}
    });
    let _ = window.set_focus();
    Ok(())
}

pub fn close_all(app: &AppHandle) {
    for (name, window) in app.webview_windows() {
        if app_of(&name).is_some() {
            let _ = window.close();
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Question {
    Board(BoardAsk),
    Score(ScoreAsk),
    Account(bool),
    Folder(FolderAsk),
    /// How the person's own Oriens look.
    Pet(bool),
    /// Which language the wallet is shown in.
    Language(serde::de::IgnoredAny),
    Pay(Value),
    RaysPayments(serde::de::IgnoredAny),
    SignIn(serde::de::IgnoredAny),
}

/// The app's icon as My Apps draws it.
fn icon(app: &AppHandle, key: &str) -> Option<String> {
    installed(app.clone()).ok()?.into_iter().find(|kept| kept.manifest.id == key)?.icon_data
}

/// The person's Oriens as an app gets them: how each looks and its name,
/// whatever else the answer may hold.
fn app_pets(answer: &Value) -> Value {
    let pets: Vec<Value> = answer["pets"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            json!({"id":p["id"], "name":p["name"], "seed":p["seed"], "stage":p["stage"],
                "evo":p["evo"], "outfit":p["outfit"]})
        })
        .collect();
    json!({"signedIn":true, "pet":pets.first(), "pets":pets})
}

impl Instance {
    fn permits(&self, what: &str) -> bool {
        self.manifest.permissions.iter().any(|p| p == what)
    }

    fn pays(&self) -> Result<(), String> {
        if self.permits("pay") { Ok(()) } else { Err("This app didn't request payments.".into()) }
    }

    /// The account that pays: the one the app was opened with. An app opened
    /// signed out takes whoever has signed in since.
    fn payer(&self, app: &AppHandle) -> Result<Network, String> {
        if self.account.as_ref().is_some_and(Network::signed_in) {
            self.network(app)?;
        }
        Network::new(app).map_err(|_| "Orien Network is unavailable.".into())
    }

    fn network(&self, app: &AppHandle) -> Result<&Network, String> {
        let n = self
            .account
            .as_ref()
            .ok_or("Orien Network is unavailable.")?;
        n.check_login(app)
            .map_err(|_| "Account changed. Reopen the app.")?;
        Ok(n)
    }

    fn ask(&self, app: &AppHandle, key: &str, body: &[u8]) -> Result<Value, String> {
        if body.len() > 16384 {
            return Err("Request too large.".into());
        }
        let question: Question =
            serde_json::from_slice(body).map_err(|_| "Invalid app request.")?;
        let id = app_id(key);
        match question {
            Question::Language(_) => Ok(json!({"language":display_language(app)})),
            Question::Pay(asked) if asked["currency"] == "RAYS" => {
                self.pays()?;
                let asked = crate::rays_pay::Asked::read(&asked)?;
                let app_shown = crate::rays_pay::AppShown {
                    name: self.manifest.name.clone(),
                    icon: icon(app, key),
                };
                crate::rays_pay::pay(app, &self.payer(app)?, id, &label(key), app_shown, asked)
            }
            Question::RaysPayments(_) => {
                self.pays()?;
                crate::rays_pay::payments(&self.payer(app)?, id)
            }
            Question::Pay(asked) if asked["currency"].is_null() || asked["currency"] == "ORN" => {
                self.pays()?;
                let asked = crate::orn_pay::Asked::read(&asked)?;
                if asked.signs_in() && !self.permits("signIn") {
                    return Err("This app didn't request sign-in.".into());
                }
                let app_shown = crate::rays_pay::AppShown {
                    name: self.manifest.name.clone(),
                    icon: icon(app, key),
                };
                crate::orn_pay::pay(app, id, &label(key), app_shown, asked, key.ends_with(DEV))
            }
            Question::Pay(_) => Err("Apps can ask for ORN or Rays in this version of Orien Wallet.".into()),
            Question::SignIn(_) => {
                Err("Apps can't ask to sign in with a wallet in this version of Orien Wallet.".into())
            }
            Question::Folder(ask) if self.permits("folder") => {
                folder(app, key, &self.manifest.name, ask)
            }
            Question::Folder(_) => Err("This app didn't request folder access.".into()),
            Question::Pet(true) if self.permits("pet") => {
                let guest = json!({"signedIn":false, "pet":null, "pets":[]});
                let n = self.network(app)?;
                if !n.signed_in() {
                    return Ok(guest);
                }
                match n.get("pets/looks") {
                    Ok(answer) => Ok(app_pets(&answer)),
                    Err("signed-out") => Ok(guest),
                    Err(_) => Err("Couldn’t reach Orien Network. Try again.".into()),
                }
            }
            Question::Pet(_) => Err("This app didn't request access to Oriens.".into()),
            _ if !self.permits("leaderboard") => {
                Err("This app didn't request leaderboard access.".into())
            }
            Question::Account(true) => Ok(json!({"signedIn":self.network(app)?.signed_in()})),
            Question::Board(BoardAsk { board, limit }) if valid_board(&board) => {
                let mut result = self.network(app)?.get(&format!(
                    "apps/{id}/scores?board={board}&limit={}",
                    limit.clamp(1, 100)
                ))?;
                shown_board(&mut result);
                Ok(result)
            }
            Question::Score(ScoreAsk { board, score }) if valid_board(&board) && score >= 0 => {
                let n = self.network(app)?;
                let guest = json!({"posted":false, "signedIn":false});
                if !n.signed_in() {
                    return Ok(guest);
                }
                let result = decode(
                    n.request("PUT", &format!("me/apps/{id}/scores"))
                        .send_json(json!({"board":board,"score":score})),
                    true,
                );
                if matches!(result, Err("signed-out")) {
                    return Ok(guest);
                }
                let seen = result?;
                Ok(
                    json!({"posted":true,"signedIn":true,"best":seen["best"],"rank":seen["rank"],"improved":seen["improved"]}),
                )
            }
            _ => Err("Invalid leaderboard request.".into()),
        }
    }

    fn save(&self, app: &AppHandle, key: &str, body: &[u8]) -> Result<Value, String> {
        if !self.sync || !sync_enabled(app) || body.len() > (1 << 20) + 4096 {
            return Err("App sync unavailable.".into());
        }
        let saved: Value = serde_json::from_slice(body).map_err(|_| "Invalid save.")?;
        let changed = saved["changed"].as_i64().ok_or("Invalid save time.")?;
        if !saved["data"].is_object() {
            return Err("Invalid save.".into());
        }
        let req = self
            .network(app)?
            .request("PUT", &format!("me/apps/{key}/data"));
        decode(
            req.send_json(json!({"data":saved["data"],"changed":changed})),
            true,
        )?;
        Ok(json!({"ok":true}))
    }
}

pub fn serve(
    app: &AppHandle,
    webview: &str,
    request: tauri::http::Request<Vec<u8>>,
    responder: tauri::UriSchemeResponder,
) {
    use tauri::http::Method;
    let Some(key) = app_of(webview).and_then(clean_id) else {
        return responder.respond(reply(403, json!({"error":"App window required."})));
    };
    let Some(instance) = RUNNING.lock().unwrap().get(key).cloned() else {
        return responder.respond(reply(403, json!({"error":"App closed."})));
    };
    let key = key.to_string();
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let path = request.uri().path();
        if request.method() == Method::GET || request.method() == Method::HEAD {
            if path.starts_with("/__orien/folder/") && !instance.permits("folder") {
                return responder.respond(reply(403, json!({"error":"Folder access denied."})));
            }
            let range = request.headers().get("range").and_then(|h| h.to_str().ok());
            let mut res = app_file(&app, &key, path, range);
            if request.method() == Method::HEAD {
                res.body_mut().clear();
            }
            return responder.respond(res);
        }
        if request.method() != Method::POST {
            return responder.respond(reply(405, json!({})));
        }
        let result = match path {
            "/__orien/ready" => Ok(json!({"ok":true})),
            "/__orien/full-screen-off" => {
                if let Some(view) = app.get_webview_window(&label(&key)) {
                    let _ = view.set_fullscreen(false);
                }
                Ok(json!({"ok":true}))
            }
            "/__orien/ask" => instance.ask(&app, &key, request.body()),
            "/__orien/data" => instance.save(&app, &key, request.body()),
            _ => return responder.respond(reply(404, json!({"error":"Not found."}))),
        };
        responder.respond(match result {
            Ok(value) => reply(200, value),
            Err(error) => reply(400, json!({"error":error})),
        })
    });
}

// Exchange the library after showing the local list. Never hold the library
// lock for the sync request or apply an old reply over a newer local edit.
static SYNCING: Mutex<()> = Mutex::new(());
fn sync_library(app: &AppHandle, generation: u64, root: &Path) -> Result<bool, String> {
    let _sync = SYNCING.lock().map_err(|_| "Sync busy.")?;
    crate::check_session(app.clone(), generation)?;
    if !sync_enabled(app) {
        return Ok(false);
    }
    let account = Network::new(app)?;
    if !account.signed_in() {
        return Ok(false);
    }
    let (sent, ordered) = sync_payload(root);
    let answer = decode(
        account
            .request("PUT", "me/apps")
            .send_json(json!({"apps":sent,"order":ordered})),
        true,
    )?;
    let _lock = LIBRARY.lock().map_err(|_| "Library busy.")?;
    crate::check_session(app.clone(), generation)?;
    account.check_login(app)?;
    if !sync_enabled(app) {
        return Ok(false);
    }
    let mut changed = false;
    if let Ok(remote) = serde_json::from_value::<Order>(answer["order"].clone()) {
        if remote.changed > order(root).changed {
            save_order(root, &remote);
            changed = true;
        }
    }
    let mut history = lines(root);
    for item in answer["apps"].as_array().into_iter().flatten() {
        let (Some(id), Some(added), Some(at)) = (
            item["id"].as_str().and_then(clean_id),
            item["added"].as_bool(),
            item["changed"].as_i64(),
        ) else {
            continue;
        };
        if id.ends_with(DEV)
            || is_dev(root, id)
            || ensure_closed(app, id).is_err()
            || history
                .get(id)
                .and_then(|h| h["changed"].as_i64())
                .is_some_and(|local| local > at)
        {
            continue;
        }
        let dir = root.join(id);
        let here = dir.join("kept.json").is_file();
        if added != here {
            crate::check_session(app.clone(), generation)?;
            account.check_login(app)?;
            if added {
                if fetch(root, id).is_err() {
                    continue;
                }
            } else if std::fs::remove_dir_all(dir).is_err() {
                continue;
            }
            changed = true;
        }
        history.insert(id.into(), json!({"added":added,"changed":at}));
    }
    save_lines(root, &history);
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_gets_how_your_oriens_look_and_nothing_private() {
        let seen = app_pets(&json!({"pets":[
            {"id":7,"name":"Nova","seed":5,"stage":"Local","evo":1,"outfit":{"hat":"hat-crown"},"memory":"secret","last":{"body":"hi"}},
            {"id":8,"name":"Moss","seed":6,"stage":"Visitor","evo":0,"outfit":null},
        ]}));
        let nova = json!({"id":7,"name":"Nova","seed":5,"stage":"Local","evo":1,"outfit":{"hat":"hat-crown"}});
        assert_eq!(seen["pet"], nova);
        assert_eq!(seen["pets"][0], nova);
        assert_eq!(seen["pets"].as_array().unwrap().len(), 2);
        assert_eq!(app_pets(&json!({"pets":[]})), json!({"signedIn":true,"pet":null,"pets":[]}));
    }

    #[test]
    fn the_question_an_app_asks_is_understood() {
        assert!(matches!(serde_json::from_str::<Question>(r#"{"pet":true}"#), Ok(Question::Pet(true))));
    }
}
