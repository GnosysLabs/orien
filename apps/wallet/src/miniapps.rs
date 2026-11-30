//! Mini apps: small web apps that open inside the Orien Wallet window on
//! computers, edge to edge under a thin Orien bar.
//!
//! Each app runs in a webview of its own, sealed off from the wallet:
//! - its files come from the copy kept on this computer, served at
//!   `orienapp://localhost/<app>/…`, and only its own files;
//! - a content policy lets it reach only the servers its manifest names;
//! - it can't leave its own pages, open windows, or call any of the
//!   wallet's commands (see `allowed` and the capability, which names the
//!   wallet's own webview only);
//! - its storage is its own, apart from the wallet's and other apps'.
//!
//! The one way to the wallet is `window.orien`, which posts to
//! `/__orien/ask` on the same scheme. A payment or a sign-in is asked of the
//! person with the wallet's own prompt, over the app (hidden meanwhile).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

pub const SCHEME: &str = "orienapp";
/// The Orien bar's height above an app, in points.
pub const BAR: f64 = 52.0;
/// How long an app waits for the person to answer a payment.
const WAIT: Duration = Duration::from_secs(300);

/// An app's manifest, `orien-app.json`.
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon: Option<String>,
    /// The servers it may reach: `https://…` or `wss://…` origins.
    #[serde(default)]
    pub servers: Vec<String>,
    /// What it may ask the wallet for: `signIn`, `pay`.
    #[serde(default)]
    pub permissions: Vec<String>,
}

fn apps_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(crate::folder(app)?.join("apps"))
}

/// Where an app's files are: the folder it was loaded from in Developer
/// Mode, or the copy kept here.
fn files_of(apps: &Path, id: &str) -> PathBuf {
    let kept = apps.join(id);
    std::fs::read_to_string(kept.join("dev.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["path"].as_str().map(PathBuf::from))
        .unwrap_or_else(|| kept.join("files"))
}

fn is_dev(apps: &Path, id: &str) -> bool {
    apps.join(id).join("dev.json").exists()
}

fn clean_id(id: &str) -> Option<&str> {
    (!id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')).then_some(id)
}

fn manifest(dir: &Path) -> Option<Manifest> {
    let mut m: Manifest = serde_json::from_str(&std::fs::read_to_string(dir.join("orien-app.json")).ok()?).ok()?;
    clean_id(&m.id)?;
    m.servers.retain(|s| server_origin(s).is_some());
    Some(m)
}

/// A server as a content-policy source: an https or wss origin, nothing else.
fn server_origin(server: &str) -> Option<String> {
    let url = tauri::Url::parse(server.trim()).ok()?;
    if !matches!(url.scheme(), "https" | "wss") || url.host_str().is_none() {
        return None;
    }
    let mut origin = format!("{}://{}", url.scheme(), url.host_str()?);
    if let Some(port) = url.port() {
        origin.push_str(&format!(":{port}"));
    }
    Some(origin)
}

/// An app as My Apps shows it: its manifest and its icon, ready to draw.
#[derive(Serialize)]
pub struct Kept {
    #[serde(flatten)]
    manifest: Manifest,
    icon_data: Option<String>,
    /// Loaded from a folder in Developer Mode.
    dev: bool,
}

/// The apps kept on this computer.
#[tauri::command]
pub fn apps_installed(app: AppHandle) -> Result<Vec<Kept>, String> {
    use base64::Engine;
    let dir = apps_dir(&app)?;
    let mut apps: Vec<Kept> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|e| {
                    let id = e.file_name().to_string_lossy().to_string();
                    let files = files_of(&dir, &id);
                    let m = manifest(&files).filter(|m| id == m.id)?;
                    let icon_data = m.icon.as_deref().filter(|i| !i.contains("..")).and_then(|icon| {
                        let path = files.join(icon);
                        let bytes = std::fs::read(&path).ok().filter(|b| b.len() <= 512 * 1024)?;
                        let kind = kind(&path);
                        kind.starts_with("image/").then(|| format!("data:{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
                    });
                    let dev = is_dev(&dir, &id);
                    Some(Kept { manifest: m, icon_data, dev })
                })
                .collect()
        })
        .unwrap_or_default();
    apps.sort_by_key(|a| a.manifest.name.to_lowercase());
    Ok(apps)
}

/// The webview label for an app.
fn label(id: &str) -> String {
    format!("miniapp-{id}")
}

/// Which app a webview is, from its label.
fn app_of(label: &str) -> Option<&str> {
    label.strip_prefix("miniapp-")
}

/// Whether a webview may call the wallet's commands: apps never may.
pub fn allowed(webview_label: &str) -> bool {
    app_of(webview_label).is_none()
}

/// What an app's pages may do, as a content policy.
fn policy(m: &Manifest) -> String {
    let servers: Vec<String> = m.servers.iter().filter_map(|s| server_origin(s)).collect();
    let servers = servers.join(" ");
    format!(
        "default-src 'self'; script-src 'self' 'unsafe-inline' 'unsafe-eval' 'wasm-unsafe-eval' blob:; \
         style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: {servers}; media-src 'self' data: blob: {servers}; \
         font-src 'self' data:; connect-src 'self' {servers}; worker-src 'self' blob:; frame-src 'none'; \
         object-src 'none'; form-action 'none'; base-uri 'self'"
    )
}

/// The page script every app gets: `window.orien`.
fn bridge(m: &Manifest) -> String {
    let name = serde_json::to_string(&m.name).unwrap_or_else(|_| "\"\"".into());
    let id = serde_json::to_string(&m.id).unwrap_or_else(|_| "\"\"".into());
    format!(
        r#"(() => {{
  if (window.orien) return;
  const ask = async (question) => {{
    const answer = await fetch("/__orien/ask", {{ method: "POST", headers: {{ "Content-Type": "application/json" }}, body: JSON.stringify(question) }});
    const body = await answer.json();
    if (!answer.ok) throw new Error(body.error || "Orien Wallet said no.");
    return body;
  }};
  const orien = Object.freeze({{
    isOrien: true,
    inWallet: true,
    version: 1,
    app: Object.freeze({{ id: {id}, name: {name} }}),
    /** Asks the person to sign in to this app: {{ address, proof }}. */
    signIn({{ nonce }} = {{}}) {{
      if (typeof nonce !== "string" || !nonce || nonce.length > 200) return Promise.reject(new Error("signIn needs a nonce from your server (up to 200 characters)."));
      return ask({{ signIn: nonce }});
    }},
    /** Asks the person to pay ORN: {{ to, amount, memo, nonce }} → {{ from, to, amount, fee, seq }},
     *  plus {{ address, proof }} when a nonce asks the same Pay to sign them in. */
    pay({{ to, amount, memo, nonce }} = {{}}) {{
      if (typeof to !== "string" || !/^[0-9a-fA-F]{{64}}$/.test(to)) return Promise.reject(new Error("pay needs an Orien address (64 letters and digits)."));
      if (typeof amount !== "string" || !/^\d+(\.\d{{1,9}})?$/.test(amount) || Number(amount) <= 0) return Promise.reject(new Error("pay needs an amount, as a string such as \"12.5\"."));
      if (memo !== undefined && (typeof memo !== "string" || memo.length > 120)) return Promise.reject(new Error("A memo is up to 120 characters."));
      if (nonce !== undefined && (typeof nonce !== "string" || !nonce || nonce.length > 200)) return Promise.reject(new Error("A nonce is a value from your server, up to 200 characters."));
      return ask({{ pay: {{ to, amount, memo: memo || "", nonce }} }});
    }},
  }});
  Object.defineProperty(window, "orien", {{ value: orien, writable: false, configurable: false }});
  window.dispatchEvent(new Event("orien#initialized"));
  // Shown only once it has fully drawn: its page, pictures and fonts loaded,
  // and a moment for the layout to settle, so nothing shifts after.
  let shown = false;
  const ready = () => {{ if (shown) return; shown = true; fetch("/__orien/ready", {{ method: "POST" }}).catch(() => {{}}); }};
  window.addEventListener("load", () => {{
    const fonts = document.fonts && document.fonts.ready ? document.fonts.ready : Promise.resolve();
    Promise.race([fonts, new Promise((done) => setTimeout(done, 2500))]).then(() => setTimeout(ready, 150));
  }}, {{ once: true }});
  // No scroll bars in apps: they scroll as before, without the bars.
  const bars = document.createElement("style");
  bars.textContent = "*{{scrollbar-width:none!important}}*::-webkit-scrollbar{{display:none!important;width:0!important;height:0!important}}";
  const putBars = () => (document.head || document.documentElement).append(bars);
  if (document.documentElement) putBars(); else document.addEventListener("DOMContentLoaded", putBars, {{ once: true }});
  // How far into its own pages the app is, so the Orien bar shows Back only
  // when there is a page to go back to. Each history entry the app makes is
  // marked with its place; the mark rides along in its state.
  const KEY = "__orien_place";
  const marked = (state, place) => (state === null || state === undefined || (typeof state === "object" && !Array.isArray(state))) ? Object.assign({{}}, state || {{}}, {{ __orien: place }}) : state;
  const placeOf = (state) => (state && typeof state === "object" && Number.isInteger(state.__orien)) ? state.__orien : null;
  let place = placeOf(history.state);
  if (place === null) {{
    const before = Number(sessionStorage.getItem(KEY));
    place = sessionStorage.getItem(KEY) === null ? 0 : before + 1;
  }}
  const push = history.pushState.bind(history), replace = history.replaceState.bind(history);
  const tell = () => {{
    try {{ sessionStorage.setItem(KEY, String(place)); }} catch {{}}
    fetch("/__orien/nav", {{ method: "POST", body: JSON.stringify({{ back: place > 0 }}) }}).catch(() => {{}});
  }};
  replace(marked(history.state, place), "");
  history.pushState = function (state, title, url) {{ place += 1; push(marked(state, place), title, url); tell(); }};
  history.replaceState = function (state, title, url) {{ replace(marked(state, place), title, url); }};
  const landed = () => {{
    const found = placeOf(history.state);
    if (found === null) {{ place += 1; replace(marked(history.state, place), ""); }} else place = found;
    tell();
  }};
  window.addEventListener("popstate", landed);
  window.addEventListener("hashchange", () => {{ if (placeOf(history.state) !== place) landed(); }});
  tell();
}})();"#
    )
}

/// The app open in the window, if any.
static OPEN: Mutex<Option<String>> = Mutex::new(None);

/// Where an app's webview sits: under the bar, to the window's edges.
fn bounds(window: &tauri::Window) -> Option<(tauri::LogicalPosition<f64>, tauri::LogicalSize<f64>)> {
    let scale = window.scale_factor().ok()?;
    let size = window.inner_size().ok()?.to_logical::<f64>(scale);
    Some((tauri::LogicalPosition::new(0.0, BAR), tauri::LogicalSize::new(size.width, (size.height - BAR).max(0.0))))
}

/// Opens an app over the wallet's window, edge to edge under the bar.
#[tauri::command]
pub fn app_open(app: AppHandle, id: String) -> Result<Manifest, String> {
    let id = clean_id(&id).ok_or("no such app")?.to_string();
    let files = files_of(&apps_dir(&app)?, &id);
    let m = manifest(&files).ok_or("That app isn't on this computer.")?;
    let window = app.get_window("main").ok_or("no window")?;
    if let Some(open) = OPEN.lock().unwrap().take()
        && let Some(webview) = app.get_webview(&label(&open))
    {
        let _ = webview.close();
    }
    let (position, size) = bounds(&window).ok_or("no window size")?;
    let url = format!("{SCHEME}://localhost/{id}/index.html").parse().map_err(|_| "bad address")?;
    let home = format!("{SCHEME}://localhost/{id}/");
    #[cfg(windows)]
    let home_alt = format!("http://{SCHEME}.localhost/{id}/");
    #[allow(unused_mut)]
    let mut builder = tauri::webview::WebviewBuilder::new(label(&id), tauri::WebviewUrl::CustomProtocol(url))
        .initialization_script(bridge(&m))
        // Only its own pages: no other website, no new windows.
        .on_navigation(move |url| {
            let url = url.as_str();
            #[cfg(windows)]
            if url.starts_with(&home_alt) {
                return true;
            }
            url.starts_with(&home)
        })
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny);
    // Storage of its own.
    #[cfg(any(windows, target_os = "linux"))]
    {
        builder = builder.data_directory(apps_dir(&app)?.join(&id).join("data"));
    }
    #[cfg(target_os = "macos")]
    {
        let digest = blake3::hash(format!("orien-app:{id}").as_bytes());
        let mut identifier = [0u8; 16];
        identifier.copy_from_slice(&digest.as_bytes()[..16]);
        builder = builder.data_store_identifier(identifier);
    }
    let webview = window.add_child(builder, position, size).map_err(|error| error.to_string())?;
    let _ = webview.hide();
    // Shown when the app says it has drawn; at the latest after eight seconds.
    {
        let (app, id) = (app.clone(), id.clone());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(8));
            reveal(&app, &id);
        });
    }
    *OPEN.lock().unwrap() = Some(id);
    Ok(m)
}

/// Closes the open app.
#[tauri::command]
pub fn app_close(app: AppHandle) -> Result<(), String> {
    if let Some(open) = OPEN.lock().unwrap().take()
        && let Some(webview) = app.get_webview(&label(&open))
    {
        webview.close().map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// The app's own Back: a page back within it.
#[tauri::command]
pub fn app_back(app: AppHandle) -> Result<(), String> {
    let open = OPEN.lock().unwrap().clone();
    if let Some(webview) = open.and_then(|id| app.get_webview(&label(&id))) {
        webview.eval("history.back()").map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Keeps the open app's webview to the window as it's resized.
pub fn fit(app: &AppHandle) {
    let open = OPEN.lock().unwrap().clone();
    if let (Some(webview), Some(window)) = (open.and_then(|id| app.get_webview(&label(&id))), app.get_window("main"))
        && let Some((position, size)) = bounds(&window)
    {
        let _ = webview.set_position(position);
        let _ = webview.set_size(size);
    }
}

/// Shows the open app once it has drawn, unless it's aside for a prompt.
fn reveal(app: &AppHandle, id: &str) {
    if OPEN.lock().unwrap().as_deref() != Some(id) || ASIDE.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    if let Some(webview) = app.get_webview(&label(id)) {
        let _ = webview.show();
    }
}

/// Set while the app has stepped aside for the wallet's prompt.
static ASIDE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// While the wallet asks the person something, the app steps aside.
fn aside(app: &AppHandle, id: &str, hidden: bool) {
    ASIDE.store(hidden, std::sync::atomic::Ordering::Relaxed);
    if let Some(webview) = app.get_webview(&label(id)) {
        let _ = if hidden { webview.hide() } else { webview.show() };
    }
}

fn reply(status: u16, body: serde_json::Value) -> tauri::http::Response<Vec<u8>> {
    tauri::http::Response::builder()
        .status(status)
        .header("Content-Type", "application/json")
        .body(body.to_string().into_bytes())
        .unwrap_or_default()
}

fn kind(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// A path with its %-escapes undone.
fn decoded(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len() + 0
            && let Ok(byte) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("zz"), 16)
        {
            out.push(byte);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Everything an app's webview asks of `orienapp://`: its own files, and
/// its questions for the wallet.
pub fn serve(app: &AppHandle, webview: &str, request: tauri::http::Request<Vec<u8>>, responder: tauri::UriSchemeResponder) {
    let Some(id) = app_of(webview).map(str::to_string) else {
        return responder.respond(reply(403, serde_json::json!({ "error": "not an app" })));
    };
    let path = request.uri().path().to_string();
    if path == "/__orien/ready" && request.method() == tauri::http::Method::POST {
        reveal(app, &id);
        return responder.respond(reply(200, serde_json::json!({ "ok": true })));
    }
    if path == "/__orien/nav" && request.method() == tauri::http::Method::POST {
        let back = serde_json::from_slice::<serde_json::Value>(request.body()).ok().and_then(|v| v["back"].as_bool()).unwrap_or(false);
        if OPEN.lock().unwrap().as_deref() == Some(id.as_str()) {
            let _ = app.emit_to("main", "miniapp-nav", back);
        }
        return responder.respond(reply(200, serde_json::json!({ "ok": true })));
    }
    if path == "/__orien/ask" && request.method() == tauri::http::Method::POST {
        let app = app.clone();
        let body = request.body().clone();
        std::thread::spawn(move || {
            let answer = ask(&app, &id, &body);
            responder.respond(match answer {
                Ok(value) => reply(200, value),
                Err(error) => reply(400, serde_json::json!({ "error": error })),
            });
        });
        return;
    }
    // Only this app's own files, never another's.
    let Some(rest) = path.strip_prefix(&format!("/{id}/")) else {
        return responder.respond(reply(404, serde_json::json!({ "error": "not found" })));
    };
    let Ok(files) = apps_dir(app).map(|d| files_of(&d, &id)) else {
        return responder.respond(reply(404, serde_json::json!({ "error": "not found" })));
    };
    let rest = decoded(rest);
    let rest = if rest.is_empty() || rest.ends_with('/') { format!("{rest}index.html") } else { rest };
    if rest.split('/').any(|part| part == ".." || part.starts_with('.')) || rest.contains('\\') {
        return responder.respond(reply(404, serde_json::json!({ "error": "not found" })));
    }
    let file = files.join(&rest);
    let Some(m) = manifest(&files) else {
        return responder.respond(reply(404, serde_json::json!({ "error": "not found" })));
    };
    match std::fs::read(&file) {
        Ok(bytes) => responder.respond(
            tauri::http::Response::builder()
                .status(200)
                .header("Content-Type", kind(&file))
                .header("Content-Security-Policy", policy(&m))
                .header("X-Content-Type-Options", "nosniff")
                .body(bytes)
                .unwrap_or_default(),
        ),
        Err(_) => responder.respond(reply(404, serde_json::json!({ "error": "not found" }))),
    }
}

#[derive(Deserialize)]
struct Question {
    #[serde(rename = "signIn")]
    sign_in: Option<String>,
    pay: Option<PayAsk>,
}

#[derive(Deserialize, Clone)]
struct PayAsk {
    to: String,
    amount: String,
    #[serde(default)]
    memo: String,
    /// Given, the same Pay also signs the person in to the app, with this
    /// one-time value from the app's server: one prompt for both.
    #[serde(default)]
    nonce: Option<String>,
    /// The app's sign-in origin, set here, never by the app.
    #[serde(skip)]
    origin: String,
}

/// What the window shows for a payment.
#[derive(Clone, Serialize)]
struct PayShown {
    id: u64,
    app: String,
    to: String,
    amount: String,
    memo: String,
    wallet: String,
    address: String,
    /// The wallet has a password and Touch ID doesn't hold it: ask for it.
    password: bool,
    /// Paying also signs the person in to the app.
    signs_in: bool,
}

type Waiting = HashMap<u64, (Sender<Result<serde_json::Value, String>>, PayAsk)>;
static WAITING: Mutex<Option<Waiting>> = Mutex::new(None);
static NEXT: Mutex<u64> = Mutex::new(0);

/// An app's question, answered by the person through the wallet.
fn ask(app: &AppHandle, id: &str, body: &[u8]) -> Result<serde_json::Value, String> {
    let question: Question = serde_json::from_slice(body).map_err(|_| "Orien Wallet didn't understand the question.".to_string())?;
    let m = apps_dir(app).ok().and_then(|d| manifest(&files_of(&d, id))).ok_or("That app isn't on this computer.")?;
    let may = |what: &str| m.permissions.iter().any(|p| p == what);
    if question.sign_in.is_some() && !may("signIn") {
        return Err("This app didn't say it would ask you to sign in, so it can't.".into());
    }
    if question.pay.is_some() && !may("pay") {
        return Err("This app didn't say it would ask for payments, so it can't.".into());
    }
    if let Some(nonce) = question.sign_in {
        aside(app, id, true);
        // Signs for the app's own name on orien.network, which its server
        // checks the proof against.
        let answer = crate::sitesignin::request_as(app, format!("https://{id}.apps.orien.network"), nonce, Some(m.name.clone()));
        aside(app, id, false);
        return answer;
    }
    let Some(mut pay) = question.pay else { return Err("Orien Wallet didn't understand the question.".into()) };
    if let Some(nonce) = &pay.nonce {
        if !may("signIn") {
            return Err("This app didn't say it would ask you to sign in, so it can't.".into());
        }
        if nonce.is_empty() || nonce.len() > 200 || nonce.chars().any(|c| c.is_control()) {
            return Err("The app's sign-in value isn't valid.".into());
        }
    }
    pay.origin = format!("https://{id}.apps.orien.network");
    if pay.to.len() != 64 || !pay.to.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("That is not an Orien address.".into());
    }
    crate::money::read(&pay.amount)?;
    let dir = crate::folder(app)?;
    let file = crate::wallet_file(&dir).ok_or("Make a wallet in Orien Wallet first.")?;
    let address = orien_net::keys::Wallet::peek(&file).map_err(|error| error.to_string())?.0.to_string();
    let wallet = crate::known_wallets(&dir).into_iter().find(|w| w.path == file).map(|w| w.name).unwrap_or_else(|| "Wallet".into());
    let password = crate::has_password(&file) && !crate::biometric::enabled(&file);
    let number = {
        let mut next = NEXT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        *next += 1;
        *next
    };
    let (tx, rx) = channel();
    WAITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get_or_insert_with(HashMap::new).insert(number, (tx, pay.clone()));
    aside(app, id, true);
    let _ = app.emit_to(
        "main",
        "miniapp-pay",
        PayShown { id: number, app: m.name.clone(), to: pay.to.to_lowercase(), amount: pay.amount, memo: pay.memo, wallet, address, password, signs_in: pay.nonce.is_some() },
    );
    let answer = rx.recv_timeout(WAIT).unwrap_or_else(|_| Err("There was no answer in Orien Wallet.".into()));
    if let Some(waiting) = WAITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_mut()
        && waiting.remove(&number).is_some()
    {
        let _ = app.emit_to("main", "miniapp-pay-gone", number);
    }
    aside(app, id, false);
    answer
}

/// The person's answer to a payment an app asked for. Pay sends it; a
/// password problem keeps the question open to try again.
#[tauri::command]
pub async fn app_pay_answer(app: AppHandle, id: u64, approve: bool, password: Option<String>) -> Result<(), String> {
    let asked = {
        let waiting = WAITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        waiting.as_ref().and_then(|w| w.get(&id)).map(|(_, asked)| asked.clone()).ok_or("The app stopped waiting.")?
    };
    let answer = if approve {
        // Signed in first, so a payment never goes out without the proof
        // the app needs to know who paid.
        let signed = match asked.nonce.clone() {
            Some(nonce) => {
                let (handle, origin, password) = (app.clone(), asked.origin.clone(), password.clone());
                let signed = tauri::async_runtime::spawn_blocking(move || crate::sitesignin::approved(&handle, origin, nonce, password))
                    .await
                    .map_err(|error| error.to_string())?;
                match signed {
                    Ok(signed) => Some(signed),
                    Err(problem) if problem.starts_with("password:") => return Err(problem),
                    Err(problem) => return Err(problem),
                }
            }
            None => None,
        };
        let sent = crate::send_payment(app.clone(), asked.to.clone(), asked.amount.clone(), password).await;
        match sent {
            Err(problem) if problem.starts_with("password:") => return Err(problem),
            Err(problem) => Err(problem),
            Ok(sent) if sent.earlier => Err("An earlier payment from this wallet had to finish first. Try again.".into()),
            Ok(sent) => {
                let dir = crate::folder(&app)?;
                let from = crate::wallet_file(&dir)
                    .and_then(|f| orien_net::keys::Wallet::peek(&f).ok())
                    .map(|w| w.0.to_string())
                    .unwrap_or_default();
                let mut paid = serde_json::json!({ "from": from, "to": sent.to, "amount": sent.amount_text, "fee": sent.fee_text, "seq": sent.seq });
                if let Some(signed) = signed {
                    paid["address"] = signed["address"].clone();
                    paid["proof"] = signed["proof"].clone();
                }
                Ok(paid)
            }
        }
    } else {
        Err("You chose not to pay.".into())
    };
    let sender = WAITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_mut().and_then(|w| w.remove(&id));
    if let Some((tx, _)) = sender {
        let failed = answer.as_ref().err().cloned();
        let _ = tx.send(answer);
        if let Some(problem) = failed
            && approve
        {
            return Err(problem);
        }
    }
    Ok(())
}

/// The apps in Discover, each marked with the version kept here, if any.
#[tauri::command]
pub async fn apps_discover(app: AppHandle) -> Result<serde_json::Value, String> {
    let dir = apps_dir(&app)?;
    let mut catalog = tauri::async_runtime::spawn_blocking(|| crate::board::apps_catalog(None)).await.map_err(|error| error.to_string())??;
    if let Some(apps) = catalog["apps"].as_array_mut() {
        for listed in apps {
            let id = listed["id"].as_str().unwrap_or("").to_string();
            let kept = clean_id(&id).and_then(|id| std::fs::read_to_string(dir.join(id).join("kept.json")).ok());
            let kept: Option<serde_json::Value> = kept.and_then(|k| serde_json::from_str(&k).ok());
            listed["kept"] = kept.map(|k| k["version"].clone()).unwrap_or(serde_json::Value::Null);
            for key in ["icon", "screenshots"] {
                let absolute = |v: &serde_json::Value| v.as_str().map(|p| format!("{}{p}", crate::board::base()));
                listed[key] = match &listed[key] {
                    serde_json::Value::Array(list) => list.iter().filter_map(absolute).collect::<Vec<_>>().into(),
                    one => absolute(one).into(),
                };
            }
        }
    }
    Ok(catalog)
}

/// A package's files, checked: safe names only, within size.
fn unpack(zipped: &[u8], into: &Path) -> Result<(), String> {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zipped)).map_err(|_| "The app's package is damaged.".to_string())?;
    let mut total = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|_| "The app's package is damaged.".to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        if name.starts_with("__MACOSX/") || name.ends_with(".DS_Store") {
            continue;
        }
        let safe = !name.starts_with('/') && !name.contains('\\') && name.split('/').all(|p| !p.is_empty() && p != "." && p != ".." && !p.starts_with('.'));
        if !safe || entry.is_symlink() {
            return Err("The app's package has a file that isn't allowed.".into());
        }
        total += entry.size();
        if total > 150 << 20 {
            return Err("That app is too big.".into());
        }
        let target = into.join(&name);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let mut bytes = Vec::new();
        (&mut entry).take(150 << 20).read_to_end(&mut bytes).map_err(|_| "The app's package is damaged.".to_string())?;
        std::fs::write(&target, bytes).map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Adds an app, or brings it to Discover's version: the package is
/// downloaded, checked against the catalog's hash, and kept here as is.
/// What the app saved (its storage) stays.
#[tauri::command]
pub async fn app_add(app: AppHandle, id: String) -> Result<(), String> {
    let id = clean_id(&id).ok_or("no such app")?.to_string();
    let dir = apps_dir(&app)?.join(&id);
    tauri::async_runtime::spawn_blocking(move || {
        let listed = crate::board::apps_catalog(Some(&id))?;
        let listed = &listed["app"];
        let version = listed["version"].as_str().ok_or("That app isn't offered right now.")?.to_string();
        let hash = listed["hash"].as_str().ok_or("That app isn't offered right now.")?.to_string();
        let zipped = crate::board::app_package(&id, &version)?;
        if blake3::hash(&zipped).to_hex().as_str() != hash {
            return Err("The app's download didn't match what was published, so it wasn't added. Try again.".into());
        }
        let fresh = dir.join("files.new");
        let _ = std::fs::remove_dir_all(&fresh);
        std::fs::create_dir_all(&fresh).map_err(|error| error.to_string())?;
        if let Err(problem) = unpack(&zipped, &fresh) {
            let _ = std::fs::remove_dir_all(&fresh);
            return Err(problem);
        }
        let unpacked = manifest(&fresh).filter(|m| m.id == id);
        if unpacked.is_none() {
            let _ = std::fs::remove_dir_all(&fresh);
            return Err("The app's package isn't right.".into());
        }
        let files = dir.join("files");
        let _ = std::fs::remove_dir_all(&files);
        std::fs::rename(&fresh, &files).map_err(|error| error.to_string())?;
        // The published copy replaces one loaded from a folder.
        let _ = std::fs::remove_file(dir.join("dev.json"));
        std::fs::write(dir.join("kept.json"), serde_json::json!({ "version": version, "hash": hash }).to_string()).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Removes an app and everything it saved here.
#[tauri::command]
pub fn app_remove(app: AppHandle, id: String) -> Result<(), String> {
    let id = clean_id(&id).ok_or("no such app")?.to_string();
    if OPEN.lock().unwrap().as_deref() == Some(id.as_str()) {
        app_close(app.clone())?;
    }
    let dir = apps_dir(&app)?.join(&id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Reports an app to Orien: what's wrong with it, in the person's words.
#[tauri::command]
pub async fn app_report(app: AppHandle, id: String, reason: String) -> Result<(), String> {
    let id = clean_id(&id).ok_or("no such app")?.to_string();
    let reason: String = reason.trim().chars().take(1000).collect();
    if reason.is_empty() {
        return Err("Say what's wrong with the app.".into());
    }
    let dir = crate::folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || crate::board::app_report(&dir, &id, &reason)).await.map_err(|error| error.to_string())?
}

/// Developer Mode, read, or switched on or off with `on`.
#[tauri::command]
pub fn developer_mode(app: AppHandle, on: Option<bool>) -> Result<bool, String> {
    let dir = crate::folder(&app)?;
    let mut saved = crate::settings(&dir);
    if let Some(on) = on {
        saved.developer_mode = on;
        crate::save_settings(&dir, &saved)?;
    }
    Ok(saved.developer_mode)
}

/// Developer Mode: loads an app from a folder on this computer to test it,
/// with the same walls as a published app. The files stay where they are,
/// so a rebuild shows the next time the app opens.
#[tauri::command]
pub async fn app_load_folder(app: AppHandle) -> Result<Option<Manifest>, String> {
    use tauri_plugin_dialog::DialogExt;
    let dir = crate::folder(&app)?;
    if !crate::settings(&dir).developer_mode {
        return Err("Turn on Developer Mode in Settings first.".into());
    }
    let picked = app.dialog().file().set_title("Choose your app's folder (with index.html and orien-app.json)").blocking_pick_folder();
    let Some(folder) = picked.and_then(|f| f.into_path().ok()) else { return Ok(None) };
    if !folder.join("orien-app.json").is_file() {
        return Err("That folder has no orien-app.json. Choose the folder with your app's index.html and orien-app.json.".into());
    }
    if !folder.join("index.html").is_file() {
        return Err("That folder has no index.html beside orien-app.json.".into());
    }
    let m = manifest(&folder).ok_or("orien-app.json isn't right: it needs an id (lowercase letters, digits and dashes) and a name.")?;
    let kept = dir.join("apps").join(&m.id);
    std::fs::create_dir_all(&kept).map_err(|error| error.to_string())?;
    std::fs::write(kept.join("dev.json"), serde_json::json!({ "path": folder }).to_string()).map_err(|error| error.to_string())?;
    Ok(Some(m))
}
