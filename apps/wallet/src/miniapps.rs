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
//! Signed in to Orien Network, the apps added and what each saved (its
//! `localStorage`) are kept with the account too, so they follow the person
//! to every computer (see `apps_sync` and `/__orien/data`). Apps loaded in
//! Developer Mode stay on this computer.
//!
//! The one way to the wallet is `window.orien`, which posts to
//! `/__orien/ask` on the same scheme. A payment or a sign-in is asked of the
//! person with the wallet's own prompt, over the app (hidden meanwhile).
//!
//! An app with the `folder` permission may keep one folder the person
//! chooses, read-only: it lists it and reads its files at
//! `/__orien/folder/…` (in parts, so music and video can seek), never
//! anything outside it.
//!
//! An app can be popped out of the wallet's window into a window of its own
//! (the same page, moved, so nothing stops), and the wallet goes back to
//! its own screens.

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
    /// What it may ask the wallet for: `signIn`, `pay`, `leaderboard`,
    /// `folder`.
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Best played with a game controller: asked for as the app opens.
    #[serde(default, rename = "bestWithController")]
    pub best_with_controller: bool,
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
    let bare = id.strip_suffix(DEV).unwrap_or(id);
    (!bare.is_empty() && bare.len() <= 40 && bare.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')).then_some(id)
}

/// An app loaded from a folder is kept apart from the published one, under
/// its id with this after it (`dust-and-doom_dev`), so both can be on this
/// computer at once, each with its own storage. App ids can't hold `_`.
const DEV: &str = "_dev";

/// The app's own id, from the name it's kept under.
fn app_id(key: &str) -> &str {
    key.strip_suffix(DEV).unwrap_or(key)
}

/// Before dev copies were kept apart they shared the published app's place:
/// they move to their own, and a published copy there stays (or, if it was
/// replaced, comes back from the account the next time apps are synced).
fn move_dev_copies(apps: &Path) {
    let Ok(entries) = std::fs::read_dir(apps) else { return };
    for entry in entries.flatten() {
        let key = entry.file_name().to_string_lossy().to_string();
        let old = entry.path();
        if key.ends_with(DEV) || !old.join("dev.json").exists() {
            continue;
        }
        let new = apps.join(format!("{key}{DEV}"));
        if std::fs::create_dir_all(&new).is_err() {
            continue;
        }
        for name in ["dev.json", "folder.json"] {
            if old.join(name).exists() {
                let _ = std::fs::rename(old.join(name), new.join(name));
            }
        }
        // Nothing of the published app there: the place goes.
        if !old.join("kept.json").exists() && !old.join("files").exists() {
            let _ = std::fs::remove_dir_all(&old);
        }
    }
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
pub async fn apps_installed(app: AppHandle) -> Result<Vec<Kept>, String> {
    use base64::Engine;
    let dir = apps_dir(&app)?;
    move_dev_copies(&dir);
    let mut apps: Vec<Kept> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|e| {
                    let id = e.file_name().to_string_lossy().to_string();
                    let files = files_of(&dir, &id);
                    let mut m = manifest(&files).filter(|m| app_id(&id) == m.id)?;
                    let icon_data = m.icon.as_deref().filter(|i| !i.contains("..")).and_then(|icon| {
                        let path = files.join(icon);
                        let bytes = std::fs::read(&path).ok().filter(|b| b.len() <= 512 * 1024)?;
                        let kind = kind(&path);
                        kind.starts_with("image/").then(|| format!("data:{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
                    });
                    let dev = is_dev(&dir, &id);
                    // A dev copy is opened, previewed and removed by the
                    // name it's kept under.
                    if dev {
                        m.id = id.clone();
                    }
                    Some(Kept { manifest: m, icon_data, dev })
                })
                .collect()
        })
        .unwrap_or_default();
    // In the order the person put them in; any not placed yet after those,
    // by name.
    let placed = order(&dir).apps;
    apps.sort_by_key(|a| (placed.iter().position(|id| *id == a.manifest.id).unwrap_or(usize::MAX), a.manifest.name.to_lowercase()));
    Ok(apps)
}

/// The order of the apps in My Apps, by id, and when it was arranged.
#[derive(Serialize, Deserialize, Default, Clone)]
struct Order {
    apps: Vec<String>,
    changed: i64,
}

fn order_file(apps: &Path) -> PathBuf {
    apps.join("order.json")
}

fn order(apps: &Path) -> Order {
    std::fs::read_to_string(order_file(apps)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_order(apps: &Path, order: &Order) {
    let _ = std::fs::create_dir_all(apps);
    let _ = std::fs::write(order_file(apps), serde_json::to_string(order).unwrap_or_default());
}

/// The person put My Apps in a new order: kept here, and with the account.
#[tauri::command]
pub fn app_order(app: AppHandle, ids: Vec<String>) -> Result<(), String> {
    let apps = apps_dir(&app)?;
    let ids: Vec<String> = ids.iter().filter_map(|id| clean_id(id)).map(str::to_string).take(500).collect();
    save_order(&apps, &Order { apps: ids, changed: now_ms() });
    std::thread::spawn(move || {
        let _ = sync(&app);
    });
    Ok(())
}

/// The webview label for an app.
fn label(id: &str) -> String {
    format!("miniapp-{id}")
}

/// The window an app is popped out into.
fn popped_label(id: &str) -> String {
    format!("popped-{id}")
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
    // Leaderboards show players' pictures, from Orien Network.
    let servers = if m.permissions.iter().any(|p| p == "leaderboard") { format!("{servers} {}", crate::board::base()) } else { servers };
    format!(
        "default-src 'self'; script-src 'self' 'unsafe-inline' 'unsafe-eval' 'wasm-unsafe-eval' blob:; \
         style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: {servers}; media-src 'self' data: blob: {servers}; \
         font-src 'self' data:; connect-src 'self' {servers}; worker-src 'self' blob:; frame-src 'none'; \
         object-src 'none'; form-action 'none'; base-uri 'self'"
    )
}

/// Wording the wallet shows outside its own page (the card in an app, a
/// folder window's title), in the language picked in Settings: from the same
/// language packs the page uses. English when there's none.
fn say(app: &AppHandle, english: &str) -> String {
    static PACKS: Mutex<Option<(String, serde_json::Map<String, serde_json::Value>)>> = Mutex::new(None);
    let Some(code) = crate::folder(app).ok().and_then(|dir| crate::contacts::prefs(&dir).get("lang").map(|p| p.value.clone())) else {
        return english.to_string();
    };
    if code == "en" || !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return english.to_string();
    }
    let mut packs = PACKS.lock().unwrap();
    if packs.as_ref().is_none_or(|(kept, _)| kept != &code) {
        let pack = app
            .asset_resolver()
            .get(format!("lang/{code}.json"))
            .and_then(|asset| serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(&asset.bytes).ok())
            .unwrap_or_default();
        *packs = Some((code, pack));
    }
    let key = english.replace(['\u{2018}', '\u{2019}'], "'");
    packs.as_ref().and_then(|(_, pack)| pack.get(&key)).and_then(|v| v.as_str()).map_or_else(|| english.to_string(), str::to_string)
}

/// The page script every app gets: `window.orien`.
fn bridge(app: &AppHandle, m: &Manifest, sync: Option<&serde_json::Value>) -> String {
    let saved = sync.map(|kept| synced_storage(kept)).unwrap_or_default();
    let saved = if m.best_with_controller {
        // The wallet's card, in the wallet's language.
        let mut card = CONTROLLER_ASK.to_string();
        for words in ["Best with a controller", "Press any button on your controller to connect it.", "Play without one"] {
            let said: String = say(app, words).chars().filter(|c| !matches!(c, '<' | '>' | '&' | '"' | '`' | '$' | '\\')).collect();
            card = card.replace(words, &said);
        }
        format!("{saved}\n{card}")
    } else {
        saved
    };
    let saved = if cfg!(target_os = "linux") { format!("{saved}\n{LINUX_MEDIA}") } else { saved };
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
    /** The app's leaderboards, for apps with the "leaderboard" permission.
     *  Players signed in to Orien Network are on them; anyone can look. */
    leaderboard: Object.freeze({{
      /** Puts a score on a board (each player keeps their best):
       *  {{ posted, signedIn, best, rank, improved }}. Signed out, posted is false. */
      post(score, {{ board = "main" }} = {{}}) {{
        if (!Number.isSafeInteger(score) || score < 0) return Promise.reject(new Error("A score is a whole number, 0 or more."));
        if (typeof board !== "string" || !/^[a-z0-9-]{{1,24}}$/.test(board)) return Promise.reject(new Error("A board's name is 1 to 24 lowercase letters, digits and dashes."));
        return ask({{ score: {{ board, score }} }});
      }},
      /** The top of a board, best first: {{ top: [{{ rank, name, picture, score, you }}], you, signedIn }}. */
      top({{ board = "main", limit = 10 }} = {{}}) {{
        if (typeof board !== "string" || !/^[a-z0-9-]{{1,24}}$/.test(board)) return Promise.reject(new Error("A board's name is 1 to 24 lowercase letters, digits and dashes."));
        return ask({{ board: {{ board, limit: Math.max(1, Math.min(100, Number(limit) || 10)) }} }});
      }},
      /** Opens Orien Wallet's sign-in to Orien Network: {{ signedIn }}. */
      signIn() {{
        return ask({{ account: true }});
      }},
    }}),
    /** A folder the person chooses, kept for this app, read-only: for apps
     *  with the "folder" permission. */
    folder: Object.freeze({{
      /** Asks the person to choose a folder: {{ name }}, or null if they didn't. */
      choose() {{ return ask({{ folder: {{ do: "choose" }} }}).then((a) => a.folder); }},
      /** The folder chosen before: {{ name }}, or null. */
      get() {{ return ask({{ folder: {{ do: "get" }} }}).then((a) => a.folder); }},
      /** Every file in it, in its folders too: {{ name, files: [{{ path, size, modified }}] }}.
       *  extensions: only files ending so, such as ["mp3", "flac"]. */
      list({{ extensions }} = {{}}) {{
        if (extensions !== undefined && (!Array.isArray(extensions) || extensions.some((e) => typeof e !== "string"))) return Promise.reject(new Error("extensions is a list of file endings, such as [\"mp3\"]."));
        return ask({{ folder: {{ do: "list", extensions }} }}).then((a) => a.folder);
      }},
      /** The address of a file in it, for <audio>, <img>, fetch(): it can be read in parts. */
      url(path) {{
        if (typeof path !== "string" || !path) throw new Error("url needs a file's path, as list gives it.");
        return "/__orien/folder/" + path.split("/").map(encodeURIComponent).join("/");
      }},
      /** Forgets the folder. */
      forget() {{ return ask({{ folder: {{ do: "forget" }} }}).then(() => null); }},
    }}),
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
{saved}
}})();"#
    )
}

/// Linux: WebKit's player plays only web addresses, never an app's own
/// (orienapp:), so its music and video would stay silent. There each one is
/// read in first and handed to the player as an in-memory file (blob:); the
/// app still sees the address it gave, and play() waits for the file.
const LINUX_MEDIA: &str = r##"  (() => {
    const own = (u) => { try { const x = new URL(String(u), location.href); return x.protocol === location.protocol ? x.href : null; } catch { return null; } };
    const PART = 16 << 20;
    const whole = async (href) => {
      const first = await fetch(href);
      if (first.ok) return first.blob();
      if (first.status !== 413) throw new Error("not found");
      // A big file comes in parts.
      const parts = [];
      for (let from = 0; ; from += PART) {
        const part = await fetch(href, { headers: { Range: `bytes=${from}-${from + PART - 1}` } });
        if (part.status === 416) break;
        if (part.status !== 206) throw new Error("not found");
        const bytes = await part.blob();
        parts.push(bytes);
        const total = Number((part.headers.get("Content-Range") || "").split("/")[1]);
        if (!bytes.size || !(from + bytes.size < total)) break;
      }
      return new Blob(parts, { type: first.headers.get("Content-Type") || "" });
    };
    const asked = new WeakMap(), pending = new WeakMap(), made = new WeakMap();
    const hand = (el, value, set) => {
      const href = String(value ?? "") ? own(value) : null;
      if (!href) { asked.delete(el); pending.delete(el); return set(value); }
      const given = String(value);
      asked.set(el, given);
      const job = whole(href).then((blob) => {
        if (asked.get(el) !== given) return;
        const old = made.get(el), url = URL.createObjectURL(blob);
        made.set(el, url);
        set(url);
        if (old) URL.revokeObjectURL(old);
      }, () => { if (asked.get(el) === given) set(given); });
      pending.set(el, job);
      job.finally(() => { if (pending.get(el) === job) pending.delete(el); });
    };
    const src = Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, "src");
    Object.defineProperty(HTMLMediaElement.prototype, "src", {
      configurable: true, enumerable: src.enumerable,
      get() { return asked.has(this) ? own(asked.get(this)) : src.get.call(this); },
      set(value) { hand(this, value, (x) => src.set.call(this, x)); },
    });
    const setAttribute = Element.prototype.setAttribute;
    Element.prototype.setAttribute = function (name, value) {
      if (this instanceof HTMLMediaElement && String(name).toLowerCase() === "src") return hand(this, value, (x) => setAttribute.call(this, "src", x));
      return setAttribute.call(this, name, value);
    };
    const play = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function () {
      const job = pending.get(this);
      return job ? job.then(() => play.call(this)) : play.call(this);
    };
    const NativeAudio = window.Audio;
    const Audio = function Audio(value) { const audio = new NativeAudio(); if (value !== undefined) audio.src = value; return audio; };
    Audio.prototype = NativeAudio.prototype;
    window.Audio = Audio;
    // Players and sources written in the page itself.
    const sweep = (node) => {
      if (!(node instanceof Element)) return;
      const found = node.matches("audio,video,source") ? [node] : [];
      found.push(...node.querySelectorAll("audio,video,source"));
      for (const el of found) {
        const value = el.getAttribute("src");
        if (!value || !own(value) || asked.get(el) === value) continue;
        const media = el instanceof HTMLSourceElement ? el.parentElement : null;
        hand(el, value, (x) => { setAttribute.call(el, "src", x); if (media instanceof HTMLMediaElement) media.load(); });
      }
    };
    new MutationObserver((changes) => { for (const change of changes) { if (change.type === "attributes") sweep(change.target); else change.addedNodes.forEach(sweep); } })
      .observe(document, { childList: true, subtree: true, attributes: true, attributeFilter: ["src"] });
  })();"##;

/// For an app that's best with a controller: as it opens, a card over it
/// asks the player to press a button on theirs (a web page is only told of
/// a controller once one of its buttons is pressed), or to play without.
/// It goes the moment a controller answers.
const CONTROLLER_ASK: &str = r#"  (() => {
    const pads = () => { try { return [...navigator.getGamepads()].some(Boolean); } catch { return false; } };
    if (pads()) return;
    const show = () => {
      if (pads() || document.getElementById("__orien_pad")) return;
      const host = document.createElement("div");
      host.id = "__orien_pad";
      host.style.cssText = "position:fixed;inset:0;z-index:2147483647;display:grid;place-items:center;background:rgba(6,7,12,0.62);backdrop-filter:blur(6px);-webkit-backdrop-filter:blur(6px);font:15px/1.5 -apple-system,BlinkMacSystemFont,'Segoe UI',system-ui,sans-serif;color:#eef0f6;opacity:0;transition:opacity .25s ease";
      const root = host.attachShadow({ mode: "closed" });
      root.innerHTML = `<style>
        .card{width:min(360px,calc(100vw - 48px));padding:28px 26px 22px;border-radius:22px;background:rgba(24,26,34,0.96);border:1px solid rgba(255,255,255,0.12);box-shadow:0 30px 70px -20px rgba(0,0,0,0.8);text-align:center}
        svg{width:44px;height:44px;color:#c9c2ff}
        h1{margin:14px 0 0;font-size:19px;font-weight:650;letter-spacing:-0.01em}
        p{margin:8px 0 0;color:#a9aec0;font-size:14px}
        button{margin-top:20px;height:40px;padding:0 20px;border-radius:999px;border:1px solid rgba(255,255,255,0.16);background:rgba(255,255,255,0.08);color:inherit;font:inherit;font-weight:600;font-size:14px;cursor:pointer}
        button:hover{background:rgba(255,255,255,0.14)}
        .pulse{animation:p 1.6s ease-in-out infinite}@keyframes p{0%,100%{transform:scale(1)}50%{transform:scale(1.08)}}
      </style><div class="card" role="dialog" aria-label="Best with a controller">
        <svg class="pulse" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><line x1="6" x2="10" y1="11" y2="11"/><line x1="8" x2="8" y1="9" y2="13"/><line x1="15" x2="15.01" y1="12" y2="12"/><line x1="18" x2="18.01" y1="10" y2="10"/><path d="M17.32 5H6.68a4 4 0 0 0-3.978 3.59c-.006.052-.01.101-.017.152C2.604 9.416 2 14.456 2 16a3 3 0 0 0 3 3c1 0 1.5-.5 2-1l1.414-1.414A2 2 0 0 1 9.828 16h4.344a2 2 0 0 1 1.414.586L17 18c.5.5 1 1 2 1a3 3 0 0 0 3-3c0-1.545-.604-6.584-.685-7.258-.007-.05-.011-.1-.017-.151A4 4 0 0 0 17.32 5z"/></svg>
        <h1>Best with a controller</h1>
        <p>Press any button on your controller to connect it.</p>
        <button type="button">Play without one</button>
      </div>`;
      const gone = () => { host.style.opacity = "0"; setTimeout(() => host.remove(), 260); window.removeEventListener("gamepadconnected", gone); clearInterval(watch); };
      root.querySelector("button").addEventListener("click", gone);
      window.addEventListener("gamepadconnected", gone);
      const watch = setInterval(() => { if (pads()) gone(); }, 400);
      (document.body || document.documentElement).append(host);
      requestAnimationFrame(() => { host.style.opacity = "1"; });
    };
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", show, { once: true }); else show();
  })();"#;

/// The part of the page script that keeps the app's `localStorage` with the
/// account: it starts from the account's copy when that's later than the
/// one here (merged with what's here, the first time on this computer), and
/// sends the whole of it back a moment after each change.
fn synced_storage(kept: &serde_json::Value) -> String {
    let kept = serde_json::to_string(kept).unwrap_or_else(|_| "null".into());
    format!(
        r#"  (() => {{
    let ls; try {{ ls = window.localStorage; }} catch {{ return; }}
    if (!ls) return;
    const SYNC = {kept};
    const MARK = "__orien_synced";
    const S = Storage.prototype, set = S.setItem, rem = S.removeItem, clr = S.clear;
    let timer = 0;
    const send = (keep) => {{
      timer = 0;
      const data = {{}};
      for (let i = 0; i < ls.length; i++) {{ const k = ls.key(i); if (k !== MARK) data[k] = ls.getItem(k); }}
      const changed = Date.now();
      set.call(ls, MARK, String(changed));
      fetch("/__orien/data", {{ method: "POST", body: JSON.stringify({{ data, changed }}), keepalive: !!keep }}).catch(() => {{}});
    }};
    const dirty = () => {{ clearTimeout(timer); timer = setTimeout(send, 1500); }};
    const here = Number(ls.getItem(MARK) || 0);
    const before = ls.length;
    const theirs = SYNC && SYNC.data && typeof SYNC.data === "object" ? SYNC.data : null;
    const at = SYNC && Number(SYNC.changed) || 0;
    if (theirs && at > here) {{
      if (here) clr.call(ls);
      for (const [k, v] of Object.entries(theirs)) if (k !== MARK) set.call(ls, k, String(v));
      set.call(ls, MARK, String(at));
      if (!here && before) dirty();
    }} else if (here > at || (!here && before)) dirty();
    S.setItem = function (k, v) {{ set.call(this, k, v); if (this === ls && k !== MARK) dirty(); }};
    S.removeItem = function (k) {{ rem.call(this, k); if (this === ls && k !== MARK) dirty(); }};
    S.clear = function () {{ clr.call(this); if (this === ls) dirty(); }};
    const flush = () => {{ if (timer) {{ clearTimeout(timer); send(true); }} }};
    Object.defineProperty(window, "__orienFlush", {{ value: flush }});
    window.addEventListener("pagehide", flush);
  }})();"#
    )
}

/// To find where a window stops answering: with a file named `trace-on` in
/// the wallet's data folder, each step of opening and closing an app is
/// noted in `trace.log` there, as it starts (nothing is asked of the window
/// to write it). Looked for once, as the wallet starts its first app.
fn step(app: &AppHandle, what: &str) {
    use std::io::Write;
    static FILE: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    let file = FILE.get_or_init(|| {
        let dir = apps_dir(app).ok()?.parent()?.to_path_buf();
        dir.join("trace-on").exists().then(|| dir.join("trace.log"))
    });
    if let Some(file) = file
        && let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(file)
    {
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 10_000_000).unwrap_or(0);
        let _ = writeln!(file, "{at:>7} {:?} {what}", std::thread::current().id());
    }
}

/// Debug builds: a line in /tmp/orien-miniapp-window.log, to follow the
/// window's size through an app opening and closing.
fn trace(app: &AppHandle, what: &str) {
    step(app, what);
    #[cfg(debug_assertions)]
    {
        use std::io::Write;
        let seen = app.get_window("main").map(|w| {
            format!(
                "inner {:?} outer {:?} at {:?} max {:?} full {:?} resizable {:?}",
                w.inner_size().ok(), w.outer_size().ok(), w.outer_position().ok(), w.is_maximized().ok(), w.is_fullscreen().ok(), w.is_resizable().ok()
            )
        });
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 1_000_000).unwrap_or(0);
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open("/tmp/orien-miniapp-window.log") {
            let _ = writeln!(file, "{at:>6} {what}: {}", seen.unwrap_or_else(|| "no window".into()));
        }
    }
    #[cfg(not(debug_assertions))]
    let _ = (app, what);
}

/// The app open in the window, if any.
static OPEN: Mutex<Option<String>> = Mutex::new(None);
/// The window's size and place before an app widened it, for when it closes.
static RESTORE: Mutex<Option<(tauri::PhysicalSize<u32>, tauri::PhysicalPosition<i32>)>> = Mutex::new(None);

/// Where an app's webview sits: under the bar, to the window's edges.
fn bounds(window: &tauri::Window) -> Option<(tauri::LogicalPosition<f64>, tauri::LogicalSize<f64>)> {
    let scale = window.scale_factor().ok()?;
    let size = window.inner_size().ok()?.to_logical::<f64>(scale);
    Some((tauri::LogicalPosition::new(0.0, BAR), tauri::LogicalSize::new(size.width, (size.height - BAR).max(0.0))))
}

/// The smallest an app's window is, and can be made while it's open (or as
/// near as the screen allows).
const APP_MIN_WIDTH: f64 = 1050.0;
const APP_MIN_HEIGHT: f64 = 700.0;

/// A window's outside size and place. On Linux, its inside ones: there the
/// outside isn't known until the window manager has placed the window (until
/// then it reads as the window's place, so a new window's frame, outside less
/// inside, came out hugely negative, and an app popped out was made twice the
/// wallet's size), and afterwards it can be a dot out. The wallet's window has
/// no frame there, so its inside and outside are the same.
pub(crate) fn outside(window: &tauri::Window) -> (tauri::Result<tauri::PhysicalSize<u32>>, tauri::Result<tauri::PhysicalPosition<i32>>) {
    #[cfg(target_os = "linux")]
    {
        (window.inner_size(), window.inner_position())
    }
    #[cfg(not(target_os = "linux"))]
    {
        (window.outer_size(), window.outer_position())
    }
}

/// The size an app's window grows to, if the window is smaller than apps
/// get (`APP_MIN_WIDTH` by `APP_MIN_HEIGHT`): wide to `widen`, the person's
/// own wide width, when that's at least as wide, and no bigger than the
/// screen has room for.
fn grown(window: &tauri::Window, widen: Option<f64>) -> Option<(tauri::LogicalSize<f64>, tauri::LogicalSize<f64>)> {
    let scale = window.scale_factor().ok()?;
    let inner = window.inner_size().ok()?.to_logical::<f64>(scale);
    if inner.width <= 0.0 || (inner.width >= APP_MIN_WIDTH && inner.height >= APP_MIN_HEIGHT) || window.is_fullscreen().unwrap_or(false) {
        return None;
    }
    let (room_w, room_h) = window
        .current_monitor()
        .ok()
        .flatten()
        .map(|m| (m.size().width as f64 / m.scale_factor() - 40.0, m.size().height as f64 / m.scale_factor() - 60.0))
        .unwrap_or((f64::MAX, f64::MAX));
    let width = if inner.width >= APP_MIN_WIDTH { inner.width } else { widen.unwrap_or(1200.0).max(APP_MIN_WIDTH).min(room_w).max(inner.width) };
    let height = inner.height.max(APP_MIN_HEIGHT.min(room_h));
    Some((inner, tauri::LogicalSize::new(width, height)))
}

/// Grows a window too small for apps, at once; the exact size and place it
/// had come back when the app closes. Whether it grew.
fn widen_window(app: &AppHandle, window: &tauri::Window, widen: Option<f64>) -> bool {
    let Some((_, size)) = grown(window, widen) else { return false };
    // Its inside size (what's set again when the app closes: on Windows the
    // outside is bigger by its frame, and the window grew a little each time),
    // kept once: growing in two steps keeps the first.
    let (Ok(inside), Ok(place)) = (window.inner_size(), outside(window).1) else { return false };
    RESTORE.lock().unwrap().get_or_insert((inside, place));
    trace(app, &format!("open: saved {inside:?} {place:?}, growing to {size:?}"));
    if window.is_maximized().unwrap_or(false) {
        let _ = window.unmaximize();
    }
    let _ = window.set_size(size);
    // Grown past the screen's right or bottom edge: moved back onto it.
    if let (Some(m), (Ok(now), Ok(pos))) = (window.current_monitor().ok().flatten(), outside(window)) {
        let (right, bottom) = (m.position().x + m.size().width as i32, m.position().y + m.size().height as i32);
        let x = if pos.x + now.width as i32 > right { (right - now.width as i32).max(m.position().x) } else { pos.x };
        let y = if pos.y + now.height as i32 > bottom { (bottom - now.height as i32).max(m.position().y) } else { pos.y };
        if (x, y) != (pos.x, pos.y) {
            let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
        }
    }
    true
}

/// How long a Mac's window takes to glide to its size for an app.
#[cfg(target_os = "macos")]
const GLIDE: Duration = Duration::from_millis(260);

/// A Mac's window glides to its new size (wider by `wider`, taller by
/// `taller`, its top left corner staying put unless that would leave the
/// screen) instead of jumping there.
#[cfg(target_os = "macos")]
fn glide(window: &tauri::Window, wider: f64, taller: f64) {
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    let Ok(ns_window) = window.ns_window() else { return };
    let ns_window = ns_window as *mut AnyObject;
    if ns_window.is_null() {
        return;
    }
    unsafe {
        let frame: NSRect = objc2::msg_send![ns_window, frame];
        // A Mac measures up from the bottom: taller means a lower origin.
        let mut to = NSRect::new(NSPoint::new(frame.origin.x, frame.origin.y - taller), NSSize::new(frame.size.width + wider, frame.size.height + taller));
        let screen: *mut AnyObject = objc2::msg_send![ns_window, screen];
        if !screen.is_null() {
            let room: NSRect = objc2::msg_send![screen, visibleFrame];
            let (right, top) = (room.origin.x + room.size.width, room.origin.y + room.size.height);
            if to.origin.x + to.size.width > right {
                to.origin.x = (right - to.size.width).max(room.origin.x);
            }
            if to.origin.y < room.origin.y {
                to.origin.y = room.origin.y;
            }
            if to.origin.y + to.size.height > top {
                to.origin.y = (top - to.size.height).max(room.origin.y);
            }
        }
        let context = objc2::class!(NSAnimationContext);
        let _: () = objc2::msg_send![context, beginGrouping];
        let current: *mut AnyObject = objc2::msg_send![context, currentContext];
        let _: () = objc2::msg_send![current, setDuration: GLIDE.as_secs_f64()];
        let animator: *mut AnyObject = objc2::msg_send![ns_window, animator];
        let _: () = objc2::msg_send![animator, setFrame: to, display: true];
        let _: () = objc2::msg_send![context, endGrouping];
    }
}

/// Grows a window too small for apps, before the app's bar shows: the page
/// has its plain ground up meanwhile, so all that's seen is the window
/// growing (gliding, on a Mac). Answers once it's at its size.
#[tauri::command]
pub async fn app_widen(app: AppHandle, widen: Option<f64>) -> bool {
    let Some(window) = app.get_window("main") else { return false };
    #[cfg(target_os = "macos")]
    {
        let Some((inner, size)) = grown(&window, widen) else { return false };
        let (Ok(inside), Ok(place)) = (window.inner_size(), window.outer_position()) else { return false };
        RESTORE.lock().unwrap().get_or_insert((inside, place));
        trace(&app, &format!("open: saved {inside:?} {place:?}, gliding to {size:?}"));
        let target = window.clone();
        let _ = app.run_on_main_thread(move || glide(&target, size.width - inner.width, size.height - inner.height));
        let _ = tauri::async_runtime::spawn_blocking(|| std::thread::sleep(GLIDE + Duration::from_millis(60))).await;
        true
    }
    #[cfg(not(target_os = "macos"))]
    {
        let grew = widen_window(&app, &window, widen);
        if grew {
            let _ = tauri::async_runtime::spawn_blocking(|| std::thread::sleep(Duration::from_millis(120))).await;
        }
        grew
    }
}

/// Opens an app over the wallet's window, edge to edge under the bar.
/// Async: on Windows, making a webview from a synchronous command
/// deadlocks the window (Tauri's note on `add_child`).
#[tauri::command]
pub async fn app_open(app: AppHandle, id: String, widen: Option<f64>) -> Result<Manifest, String> {
    let id = clean_id(&id).ok_or("no such app")?.to_string();
    let files = files_of(&apps_dir(&app)?, &id);
    let m = manifest(&files).ok_or("That app isn't on this computer.")?;
    let window = app.get_window("main").ok_or("no window")?;
    // Apps use the whole wide window (the page widens it first, `app_widen`;
    // done here too in case it didn't).
    // (The window is looked up as a plain window throughout: with an app's
    // view in it, it has two views and is no longer a "webview window", so
    // `get_webview_window` finds nothing until the app closes.)
    if widen_window(&app, &window, widen) {
        // The new size takes a moment to settle before the app's edges are
        // worked out.
        let _ = tauri::async_runtime::spawn_blocking(|| std::thread::sleep(Duration::from_millis(250))).await;
    }
    if let Some(open) = OPEN.lock().unwrap().take()
        && let Some(webview) = app.get_webview(&label(&open))
    {
        let _ = webview.close();
    }
    let (position, size) = bounds(&window).ok_or("no window size")?;
    // Kept with the account: what it saved there, fetched just before by
    // `app_data_pull`. If that couldn't be fetched (offline), this time the
    // app keeps to this computer, so an older copy never goes over a newer.
    let synced = if syncing(&app, &id) { DATA_IN.lock().unwrap().as_ref().and_then(|d| d.get(&id).cloned()) } else { None };
    let url = format!("{SCHEME}://localhost/{id}/index.html").parse().map_err(|_| "bad address")?;
    let home = format!("{SCHEME}://localhost/{id}/");
    #[cfg(windows)]
    let home_alt = format!("http://{SCHEME}.localhost/{id}/");
    #[allow(unused_mut)]
    let mut builder = tauri::webview::WebviewBuilder::new(label(&id), tauri::WebviewUrl::CustomProtocol(url))
        .initialization_script(bridge(&app, &m, synced.as_ref()))
        // Only its own pages: no other website, no new windows.
        .on_navigation(move |url| {
            let url = url.as_str();
            #[cfg(windows)]
            if url.starts_with(&home_alt) {
                return true;
            }
            url.starts_with(&home)
        })
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        // Nothing saved to the computer from an app.
        .on_download(|_, _| false)
        // No camera, microphone, location or the like: refused, never asked.
        .on_permission_request(|_, _| tauri::webview::PermissionResponse::Deny);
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
    linux_prepare(&app);
    trace(&app, "open: before the app's view is added");
    // Made far off the window's edge, in the wallet's own ground colour, and
    // only moved into place once hidden: an empty view never flashes over
    // the loading mark (it is shown when the app says it has drawn).
    let (red, green, blue) = *crate::BACKDROP.lock().unwrap();
    let builder = builder.background_color(tauri::window::Color(red, green, blue, 255));
    // The wallet's page holds the focus as the app's view is made. A Mac's
    // web views only start watching game controllers if one of them has the
    // focus at the moment a page first asks for controllers, and don't look
    // again until the window is left and come back to.
    if let Some(main) = app.get_webview("main") {
        let _ = main.set_focus();
    }
    let webview = window.add_child(builder, tauri::LogicalPosition::new(-30000.0, -30000.0), size).map_err(|error| error.to_string())?;
    // While the app is open the window can be resized freely, down to a
    // smallest size apps can still use (or the size it's at, if that's
    // smaller). (Not `set_resizable`: on a Mac that hands the focus to the
    // bare window beneath, and controllers go unseen.)
    if let (Ok(now), Ok(scale)) = (window.inner_size(), window.scale_factor()) {
        let now = now.to_logical::<f64>(scale);
        let _ = window.set_min_size(Some(tauri::LogicalSize::new(now.width.min(APP_MIN_WIDTH), now.height.min(APP_MIN_HEIGHT))));
        let _ = window.set_max_size(None::<tauri::Size>);
    }
    let _ = webview.hide();
    let _ = webview.set_position(position);
    // Out of sight until it has drawn.
    REVEALED.store(false, std::sync::atomic::Ordering::Relaxed);
    linux_layout(&app);
    page_owns_cursor(&app);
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

/// Apps popped out into windows of their own.
static POPPED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn is_popped(id: &str) -> bool {
    POPPED.lock().unwrap().iter().any(|p| p == id)
}

/// Moves the open app into a window of its own, the wallet window's size
/// and place: the same page, so music keeps playing and nothing reloads. It
/// resizes as the wallet's window does with an app in it. The wallet's window
/// goes back to its own screens and size. Closing the app's window closes the app.
/// Async, as making a window from a synchronous command deadlocks on Windows.
#[tauri::command]
pub async fn app_pop_out(app: AppHandle) -> Result<bool, String> {
    let id = OPEN.lock().unwrap().clone().ok_or("No app is open.")?;
    let webview = app.get_webview(&label(&id)).ok_or("No app is open.")?;
    let main = app.get_window("main").ok_or("no window")?;
    let m = manifest(&files_of(&apps_dir(&app)?, &id)).ok_or("That app isn't on this computer.")?;
    // The new window takes the wallet window's exact size, its frame
    // included, so the app neither grows nor shrinks as it pops out.
    let scale = main.scale_factor().unwrap_or(1.0);
    let (main_size, main_place) = outside(&main);
    let outer = main_size.map(|s| s.to_logical::<f64>(scale)).map_err(|error| error.to_string())?;
    let inner = main.inner_size().map(|s| s.to_logical::<f64>(scale)).map_err(|error| error.to_string())?;
    let at = main_place.map(|p| p.to_logical::<f64>(scale)).unwrap_or(tauri::LogicalPosition::new(80.0, 80.0));
    // A little down and to the right of it, so the wallet shows behind;
    // up and to the left instead where that would leave the screen.
    let place = {
        const STEP: f64 = 40.0;
        let screen = main.current_monitor().ok().flatten().map(|m| {
            let (p, s) = (m.position().to_logical::<f64>(scale), m.size().to_logical::<f64>(scale));
            (p.x, p.y, p.x + s.width, p.y + s.height)
        });
        let shift = |from: f64, length: f64, low: f64, high: f64| {
            if from + STEP + length <= high {
                from + STEP
            } else if from - STEP >= low {
                from - STEP
            } else {
                from
            }
        };
        match screen {
            Some((left, top, right, bottom)) => tauri::LogicalPosition::new(shift(at.x, outer.width, left, right), shift(at.y, outer.height, top, bottom)),
            None => tauri::LogicalPosition::new(at.x + STEP, at.y + STEP),
        }
    };
    let (red, green, blue) = *crate::BACKDROP.lock().unwrap();
    let window = tauri::window::WindowBuilder::new(&app, popped_label(&id))
        .title(&m.name)
        .inner_size(inner.width, inner.height)
        .position(place.x, place.y)
        .background_color(tauri::window::Color(red, green, blue, 255))
        .build()
        .map_err(|error| error.to_string())?;
    // Its own frame (a title bar) comes off the inside, so the outside matches.
    if let (Ok(now_outer), Ok(now_inner)) = (outside(&window).0, window.inner_size()) {
        let frame_w = now_outer.to_logical::<f64>(scale).width - now_inner.to_logical::<f64>(scale).width;
        let frame_h = now_outer.to_logical::<f64>(scale).height - now_inner.to_logical::<f64>(scale).height;
        let (width, height) = ((outer.width - frame_w).max(320.0), (outer.height - frame_h).max(240.0));
        let _ = window.set_size(tauri::LogicalSize::new(width, height));
        let _ = window.set_position(place);
        // The same rules as in the wallet's window: larger and back, never
        // smaller than an app's smallest window (its title bar counted).
        let _ = window.set_min_size(Some(tauri::LogicalSize::new(APP_MIN_WIDTH.min(width), (APP_MIN_HEIGHT - frame_h).min(height))));
    }
    linux_unpin(&webview);
    webview.reparent(&window).map_err(|error| error.to_string())?;
    // The app fills its window exactly, to the pixel: set now, and again
    // once the window has settled at its size (on Windows the size and the
    // move land a moment later), and whenever the window's size or screen
    // changes. (Not auto-resize: that scales whatever bounds the view had,
    // and on Windows those were still the old window's.)
    fill(&window, &webview);
    {
        let (window, webview) = (window.clone(), webview.clone());
        std::thread::spawn(move || {
            for wait in [80, 250, 700] {
                std::thread::sleep(Duration::from_millis(wait));
                fill(&window, &webview);
            }
        });
    }
    OPEN.lock().unwrap().take();
    POPPED.lock().unwrap().push(id.clone());
    linux_layout(&app);
    {
        let (handle, webview, closing) = (app.clone(), webview.clone(), window.clone());
        window.on_window_event(move |event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                // What it saved last goes to the account, then it closes.
                api.prevent_close();
                let _ = webview.eval("window.__orienFlush && window.__orienFlush()");
                let (handle, webview, closing) = (handle.clone(), webview.clone(), closing.clone());
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(400));
                    let _ = webview.close();
                    let _ = closing.destroy();
                    if let Some(at) = webview_app(&webview) {
                        POPPED.lock().unwrap().retain(|p| p != &at);
                    }
                    let _ = handle.emit_to("main", "miniapp-closed", ());
                });
            }
            tauri::WindowEvent::Focused(true) => no_cursor_rects(&handle, &closing.label().to_string()),
            tauri::WindowEvent::Resized(_) | tauri::WindowEvent::ScaleFactorChanged { .. } => fill(&closing, &webview),
            _ => {}
        });
    }
    no_cursor_rects(&app, &popped_label(&id));
    let _ = window.set_focus();
    let _ = webview.set_focus();
    // The wallet's window: its own size again, and resizable.
    Ok(restore_window(&app).is_some())
}

/// A popped-out app's view, to its window's edges. Place and size in one
/// step: on Windows a view moved to another window still measures its place
/// against the first one, so setting the size alone (which keeps the place
/// it reads) shifts it by the gap between the two windows.
fn fill(window: &tauri::Window, webview: &tauri::Webview) {
    // A Mac: the window's own inside is measured. (Asked for the inside size
    // of a window whose one view came from another window, Tauri answers
    // with that view's size there, so the view would be set to the size it
    // already has and never follow the window.)
    #[cfg(target_os = "macos")]
    {
        let (window, webview) = (window.clone(), webview.clone());
        let handle = window.app_handle().clone();
        let _ = handle.run_on_main_thread(move || {
            use objc2::runtime::AnyObject;
            let Ok(ns_window) = window.ns_window() else { return };
            let ns_window = ns_window as *mut AnyObject;
            if ns_window.is_null() {
                return;
            }
            let inside: objc2_foundation::NSRect = unsafe {
                let view: *mut AnyObject = objc2::msg_send![ns_window, contentView];
                if view.is_null() {
                    return;
                }
                objc2::msg_send![view, frame]
            };
            let _ = webview.set_bounds(tauri::Rect {
                position: tauri::LogicalPosition::new(0.0, 0.0).into(),
                size: tauri::LogicalSize::new(inside.size.width, inside.size.height).into(),
            });
        });
    }
    #[cfg(not(target_os = "macos"))]
    if let Ok(inner) = window.inner_size() {
        let _ = webview.set_bounds(tauri::Rect { position: tauri::PhysicalPosition::new(0, 0).into(), size: inner.into() });
    }
}

fn webview_app(webview: &tauri::Webview) -> Option<String> {
    app_of(webview.label()).map(str::to_string)
}

/// An app already in a window of its own comes to the front instead of
/// opening again. True when it was.
#[tauri::command]
pub fn app_focus_popped(app: AppHandle, id: String) -> bool {
    if !is_popped(&id) {
        return false;
    }
    match app.get_window(&popped_label(&id)) {
        Some(window) => {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
            true
        }
        None => {
            POPPED.lock().unwrap().retain(|p| p != &id);
            false
        }
    }
}

/// Closes an app popped out into its own window, if it is.
fn close_popped(app: &AppHandle, id: &str) {
    if let Some(window) = app.get_window(&popped_label(id)) {
        let _ = window.close();
    }
}

/// Closes the open app. Async: its steps resize the window, which from a
/// synchronous command (run on the window's own thread, inside the page's
/// message) left the window not answering on Windows.
#[tauri::command]
pub async fn app_close(app: AppHandle) -> Result<bool, String> {
    step(&app, "close: asked");
    if let Some(open) = OPEN.lock().unwrap().take()
        && let Some(webview) = app.get_webview(&label(&open))
    {
        // What it saved last goes to the account before it closes.
        step(&app, "close: hiding the view");
        let _ = webview.hide();
        linux_layout(&app);
        step(&app, "close: asking the app to save");
        let _ = webview.eval("window.__orienFlush && window.__orienFlush()");
        // Back to its size at once, behind the app's plain ground; set
        // again once the app's view is gone, in case it held it.
        trace(&app, "close: start");
        let size = restore_window(&app);
        let restored = size.is_some();
        let later = app.clone();
        std::thread::spawn(move || {
            let app = later;
            std::thread::sleep(Duration::from_millis(400));
            trace(&app, "close: 400 ms on, before the view closes");
            let closed = webview.close();
            step(&app, "close: view closed, focus to the page");
            // The keyboard goes back to the wallet's page.
            if let Some(main) = app.get_webview("main") {
                let _ = main.set_focus();
            }
            if let (Some((size, place)), Some(window)) = (size, app.get_window("main")) {
                step(&app, "close: size again");
                let set = window.set_size(size);
                step(&app, "close: place again");
                let _ = window.set_position(place);
                trace(&app, &format!("close: view closed {closed:?}, size set again {set:?}"));
            }
            std::thread::sleep(Duration::from_millis(600));
            trace(&app, "close: a second on");
        });
        step(&app, "close: answered");
        return Ok(restored);
    }
    Ok(restore_window(&app).is_some())
}

/// After an app: the window can be resized again and, if it was widened
/// for the app, goes back to the size and place it had.
fn restore_window(app: &AppHandle) -> Option<(tauri::PhysicalSize<u32>, tauri::PhysicalPosition<i32>)> {
    let window = app.get_window("main")?;
    // Resizable again, down to the window's own smallest size (tauri.conf.json).
    step(app, "restore: no largest size");
    let _ = window.set_max_size(None::<tauri::Size>);
    step(app, "restore: smallest size");
    let _ = window.set_min_size(Some(tauri::LogicalSize::new(719.0, 780.0)));
    let saved = RESTORE.lock().unwrap().take();
    trace(app, &format!("restore: saved {saved:?}"));
    let (size, place) = saved?;
    if window.is_maximized().unwrap_or(false) {
        step(app, "restore: out of maximised");
        let _ = window.unmaximize();
    }
    step(app, "restore: size");
    let set = window.set_size(size);
    step(app, "restore: place");
    let _ = window.set_position(place);
    trace(app, &format!("restore: size set {set:?}"));
    Some((size, place))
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

/// Set once the open app has drawn and is shown (Linux's layout goes by it:
/// an app's view made a moment ago is in the window, but not yet to be seen).
static REVEALED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Shows the open app once it has drawn, unless it's aside for a prompt.
fn reveal(app: &AppHandle, id: &str) {
    if OPEN.lock().unwrap().as_deref() != Some(id) || ASIDE.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    REVEALED.store(true, std::sync::atomic::Ordering::Relaxed);
    if let Some(webview) = app.get_webview(&label(id)) {
        let _ = webview.show();
        // The keyboard and controllers go to the app: a web view is told of
        // a controller's buttons only while it has the focus.
        let _ = webview.set_focus();
    }
    linux_layout(app);
}

/// Linux lays a window's views out one under another (in a GTK box) and
/// ignores where each is put; a web view's own preferred height (its page's)
/// then decides how the box splits. So the heights are pinned: while an app
/// shows, the wallet's view asks for exactly the bar's height and the app's
/// view for exactly the rest, which together fill the window, so neither
/// grows. Otherwise (the app loading, stepped aside for a prompt, closed or
/// popped out) nothing is pinned and the wallet's view fills the window.
/// Done from a thread of its own: reaching a view's GTK widget waits for the
/// window's thread, which a command running on it (closing) would hold.
#[cfg(target_os = "linux")]
fn linux_layout(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || linux_layout_now(&app));
}

/// Whether the open app shows under the bar in the wallet's window (Linux).
#[cfg(target_os = "linux")]
static LINUX_SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(target_os = "linux")]
static LINUX_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Linux puts a window's views in a column and shares its height out by
/// what each view asks for, which for web views is whatever their pages
/// hold. So the column's shares are set here instead, every time it's laid
/// out, at any size: with an app showing, the wallet's view is the bar's
/// strip and the app has the rest; otherwise the wallet's view has it all
/// and an app's view is off the bottom edge, out of sight. (Off the edge, not
/// hidden: a hidden view draws nothing, and would show white for a moment
/// when it came back.) Set up once, before the first app's view is made.
/// Not from the window's thread.
#[cfg(target_os = "linux")]
fn linux_prepare(app: &AppHandle) {
    use std::sync::atomic::Ordering::Relaxed;
    if LINUX_READY.swap(true, Relaxed) {
        return;
    }
    let Some(main) = app.get_webview("main") else { return LINUX_READY.store(false, Relaxed) };
    let set = main.with_webview(|view| {
        use gtk::prelude::*;
        let wallet: gtk::Widget = view.inner().upcast();
        let Some(column) = wallet.parent().and_then(|p| p.downcast::<gtk::Box>().ok()) else { return };
        column.connect_size_allocate(move |column, all| {
            let shown = LINUX_SHOWN.load(Relaxed);
            let bar = (BAR as i32).min(all.height());
            for child in column.children() {
                if !child.is_visible() {
                    continue;
                }
                let share = if child == wallet {
                    gtk::Rectangle::new(all.x(), all.y(), all.width(), if shown { bar } else { all.height() })
                } else if shown {
                    gtk::Rectangle::new(all.x(), all.y() + bar, all.width(), (all.height() - bar).max(1))
                } else {
                    // At its full size, so it has drawn by the time it shows.
                    gtk::Rectangle::new(all.x(), all.y() + all.height(), all.width(), (all.height() - bar).max(1))
                };
                child.size_allocate(&share);
            }
        });
    });
    if set.is_err() {
        LINUX_READY.store(false, Relaxed);
    }
}

#[cfg(not(target_os = "linux"))]
fn linux_prepare(_app: &AppHandle) {}

#[cfg(target_os = "linux")]
fn linux_layout_now(app: &AppHandle) {
    // As things are when it runs, so calls close together end the right way.
    let shown = REVEALED.load(std::sync::atomic::Ordering::Relaxed) && OPEN.lock().unwrap().clone().is_some_and(|id| !ASIDE.load(std::sync::atomic::Ordering::Relaxed) && !is_popped(&id));
    LINUX_SHOWN.store(shown, std::sync::atomic::Ordering::Relaxed);
    if let Some(main) = app.get_webview("main") {
        let _ = main.with_webview(move |view| {
            use gtk::prelude::*;
            let widget: gtk::Widget = view.inner().upcast();
            let Some(column) = widget.parent().and_then(|p| p.downcast::<gtk::Box>().ok()) else { return };
            for child in column.children() {
                // The app's view stays shown to the window (the wallet's
                // other code hides and shows it as on a Mac or Windows): where
                // it is, under the bar or off the edge, is the column's doing.
                if child != widget {
                    child.set_no_show_all(false);
                    child.show_all();
                }
            }
            column.queue_resize();
        });
    }
}

/// Before an app's view leaves the wallet's window (popping out), on Linux:
/// it shows again by itself, in its own window.
#[cfg(target_os = "linux")]
fn linux_unpin(webview: &tauri::Webview) {
    // app_pop_out is async (off the window's thread), so this may wait.
    let _ = webview.with_webview(|view| {
        use gtk::prelude::*;
        let widget: gtk::Widget = view.inner().upcast();
        widget.set_no_show_all(false);
        widget.show_all();
    });
}

#[cfg(not(target_os = "linux"))]
fn linux_unpin(_webview: &tauri::Webview) {}

#[cfg(not(target_os = "linux"))]
fn linux_layout(_app: &AppHandle) {}

/// The page, not the window beneath it, chooses the cursor (the pointing
/// hand over what's clickable). On a Mac the page is a view laid over the
/// window's own view, and that view claims its whole area for the arrow
/// (Tauri's window code does so in `resetCursorRects`). The Mac re-applies
/// that claim whenever it rebuilds a window's cursor areas, which it does
/// on a resize, a change of focus or a change in its views, so the arrow
/// kept replacing the hand a moment after the page had set it. Here the
/// window's view stops making that claim at all, for every window, so only
/// the page sets the cursor; its cursor areas are also switched off, as
/// before.
pub fn page_owns_cursor(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            // Does nothing: the window's own view keeps no cursor area.
            unsafe extern "C-unwind" fn keep_none(_view: *mut objc2::runtime::AnyObject, _cmd: objc2::runtime::Sel) {}
            if let Some(class) = objc2::runtime::AnyClass::get(c"TaoView") {
                unsafe {
                    let imp: objc2::runtime::Imp = std::mem::transmute(keep_none as unsafe extern "C-unwind" fn(*mut objc2::runtime::AnyObject, objc2::runtime::Sel));
                    objc2::ffi::class_replaceMethod(class as *const _ as *mut _, objc2::sel!(resetCursorRects), imp, c"v@:".as_ptr());
                }
            }
        });
    }
    // The recorder first, so the keeper wraps it and sees AppKit or WebKit
    // as its own caller.
    #[cfg(all(target_os = "macos", debug_assertions))]
    cursor_recorder(app);
    #[cfg(target_os = "macos")]
    keep_page_cursor();
    no_cursor_rects(app, "main");
}

/// The wallet's windows (their NSWindow), where the page decides the cursor.
#[cfg(target_os = "macos")]
static PAGE_WINDOWS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// The Mac itself also sets the cursor, apart from the page: when it brings
/// a window forward, and each time it rebuilds a window's regions as the
/// screen redraws (an animation, a view changing). Over a spot with no area
/// of its own it picks the plain arrow, so the pointing hand the page had
/// just set flicked to the arrow, now and then (the recorder showed these
/// calls coming from AppKit's tracking-area code, never from the page).
/// Here, when AppKit sets the arrow while the pointer is over one of the
/// wallet's windows, the cursor the page last asked for is set instead.
#[cfg(target_os = "macos")]
fn keep_page_cursor() {
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2_foundation::NSPoint;
    static ONCE: std::sync::Once = std::sync::Once::new();
    static ORIGINAL: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    // The cursor WebKit (the page) last set, kept alive.
    static PAGE: Mutex<usize> = Mutex::new(0);
    unsafe extern "C" {
        fn backtrace(frames: *mut *mut std::ffi::c_void, size: std::ffi::c_int) -> std::ffi::c_int;
        fn dladdr(address: *const std::ffi::c_void, info: *mut DlInfo) -> std::ffi::c_int;
        fn objc_retain(object: *mut AnyObject) -> *mut AnyObject;
        fn objc_release(object: *mut AnyObject);
    }
    #[repr(C)]
    struct DlInfo {
        fname: *const std::ffi::c_char,
        fbase: *mut std::ffi::c_void,
        sname: *const std::ffi::c_char,
        saddr: *mut std::ffi::c_void,
    }
    /// The library the code that called `set` is in: "AppKit", "WebKit"…
    /// (frame 0 is here, 1 is `set`, 2 is whoever sent `set`.)
    #[inline(never)]
    unsafe fn caller() -> Option<String> {
        unsafe {
            let mut frames = [std::ptr::null_mut(); 3];
            if backtrace(frames.as_mut_ptr(), 3) < 3 {
                return None;
            }
            let mut info: DlInfo = std::mem::zeroed();
            if dladdr(frames[2], &mut info) == 0 || info.fname.is_null() {
                return None;
            }
            let path = std::ffi::CStr::from_ptr(info.fname).to_string_lossy();
            Some(path.rsplit('/').next().unwrap_or_default().to_string())
        }
    }
    /// Whether the pointer is over one of the wallet's windows.
    unsafe fn over_page_window() -> bool {
        unsafe {
            let (Some(event), Some(window_class), Some(app_class)) = (AnyClass::get(c"NSEvent"), AnyClass::get(c"NSWindow"), AnyClass::get(c"NSApplication")) else { return false };
            let at: NSPoint = objc2::msg_send![event, mouseLocation];
            let number: isize = objc2::msg_send![window_class, windowNumberAtPoint: at, belowWindowWithWindowNumber: 0isize];
            let app: *mut AnyObject = objc2::msg_send![app_class, sharedApplication];
            let window: *mut AnyObject = objc2::msg_send![app, windowWithWindowNumber: number];
            !window.is_null() && PAGE_WINDOWS.lock().unwrap().contains(&(window as usize))
        }
    }
    unsafe extern "C-unwind" fn set(cursor: *mut AnyObject, cmd: Sel) {
        unsafe {
            let Some(original) = ORIGINAL.get() else { return };
            let original: unsafe extern "C-unwind" fn(*mut AnyObject, Sel) = std::mem::transmute(*original);
            let class = AnyClass::get(c"NSCursor").unwrap();
            let arrow: *mut AnyObject = objc2::msg_send![class, arrowCursor];
            let from = caller();
            match from.as_deref() {
                Some(lib) if lib.contains("WebKit") || lib.contains("WebCore") => {
                    let mut page = PAGE.lock().unwrap();
                    if *page != cursor as usize {
                        objc_retain(cursor);
                        if *page != 0 {
                            objc_release(*page as *mut AnyObject);
                        }
                        *page = cursor as usize;
                    }
                }
                Some(lib) if lib == "AppKit" && cursor == arrow && over_page_window() => {
                    let page = *PAGE.lock().unwrap() as *mut AnyObject;
                    if !page.is_null() && page != arrow {
                        #[cfg(debug_assertions)]
                        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open("/tmp/orien-cursor.log") {
                            use std::io::Write;
                            let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 10_000_000).unwrap_or(0);
                            let _ = writeln!(file, "{at:>7} KEPT the page's cursor: AppKit set the arrow over the wallet");
                        }
                        return original(page, cmd);
                    }
                }
                _ => {}
            }
            original(cursor, cmd);
        }
    }
    ONCE.call_once(|| unsafe {
        let Some(class) = AnyClass::get(c"NSCursor") else { return };
        let Some(method) = class.instance_method(objc2::sel!(set)) else { return };
        let _ = ORIGINAL.set(method.implementation() as usize);
        let imp: Imp = std::mem::transmute(set as unsafe extern "C-unwind" fn(*mut AnyObject, Sel));
        objc2::ffi::class_replaceMethod(class as *const _ as *mut _, objc2::sel!(set), imp, c"v@:".as_ptr());
    });
}

/// Test copies on a Mac: each time the cursor changes, what it became and
/// the code that set it go to /tmp/orien-cursor.log, to find what turns the
/// pointing hand back into the arrow.
#[cfg(all(target_os = "macos", debug_assertions))]
fn cursor_recorder(app: &AppHandle) {
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    static ONCE: std::sync::Once = std::sync::Once::new();
    static ORIGINAL: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    static LAST: Mutex<usize> = Mutex::new(0);
    unsafe extern "C-unwind" fn set(cursor: *mut AnyObject, cmd: Sel) {
        unsafe {
            let changed = {
                let mut last = LAST.lock().unwrap();
                let changed = *last != cursor as usize;
                *last = cursor as usize;
                changed
            };
            if changed {
                let class = AnyClass::get(c"NSCursor").unwrap();
                let arrow: *mut AnyObject = objc2::msg_send![class, arrowCursor];
                let hand: *mut AnyObject = objc2::msg_send![class, pointingHandCursor];
                let beam: *mut AnyObject = objc2::msg_send![class, IBeamCursor];
                let name = if cursor == arrow { "ARROW" } else if cursor == hand { "hand" } else if cursor == beam { "text" } else { "other" };
                let thread = AnyClass::get(c"NSThread").unwrap();
                let stack: *mut AnyObject = objc2::msg_send![thread, callStackSymbols];
                let text: *mut AnyObject = objc2::msg_send![stack, description];
                let utf8: *const std::ffi::c_char = objc2::msg_send![text, UTF8String];
                let stack = if utf8.is_null() { String::new() } else { std::ffi::CStr::from_ptr(utf8).to_string_lossy().into_owned() };
                let frames: Vec<String> = stack
                    .lines()
                    .filter_map(|l| l.split_once("0x").map(|(_, rest)| rest.split_once(' ').map_or(rest, |(_, r)| r).trim().to_string()))
                    .skip(1)
                    .take(14)
                    .collect();
                let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 10_000_000).unwrap_or(0);
                if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open("/tmp/orien-cursor.log") {
                    use std::io::Write;
                    let _ = writeln!(file, "{at:>7} {name}\n    {}", frames.join("\n    "));
                }
            }
            if let Some(original) = ORIGINAL.get() {
                let original: unsafe extern "C-unwind" fn(*mut AnyObject, Sel) = std::mem::transmute(*original);
                original(cursor, cmd);
            }
        }
    }
    /// What the screen actually shows, sampled: if it isn't what the wallet
    /// last set while the pointer is on a wallet window, the cursor showing,
    /// the app in front and the window under the pointer are noted. Changes
    /// nothing; it only tells whether the arrow comes from outside.
    unsafe fn sample() {
        unsafe {
            let (Some(cursor), Some(event), Some(window_class), Some(app_class), Some(ws_class)) = (
                AnyClass::get(c"NSCursor"),
                AnyClass::get(c"NSEvent"),
                AnyClass::get(c"NSWindow"),
                AnyClass::get(c"NSApplication"),
                AnyClass::get(c"NSWorkspace"),
            ) else {
                return;
            };
            let at: objc2_foundation::NSPoint = objc2::msg_send![event, mouseLocation];
            let number: isize = objc2::msg_send![window_class, windowNumberAtPoint: at, belowWindowWithWindowNumber: 0isize];
            let shared: *mut AnyObject = objc2::msg_send![app_class, sharedApplication];
            let window: *mut AnyObject = objc2::msg_send![shared, windowWithWindowNumber: number];
            if window.is_null() {
                return;
            }
            let showing: *mut AnyObject = objc2::msg_send![cursor, currentSystemCursor];
            let last = *LAST.lock().unwrap() as *mut AnyObject;
            if showing.is_null() || last.is_null() {
                return;
            }
            let hot = |c: *mut AnyObject| -> (f64, f64) { let p: objc2_foundation::NSPoint = objc2::msg_send![c, hotSpot]; (p.x, p.y) };
            let arrow: *mut AnyObject = objc2::msg_send![cursor, arrowCursor];
            let hand: *mut AnyObject = objc2::msg_send![cursor, pointingHandCursor];
            let kind = |h: (f64, f64)| if h == hot(arrow) { "arrow" } else if h == hot(hand) { "hand" } else { "other" };
            let (shown, set) = (kind(hot(showing)), kind(hot(last)));
            static NOTED: Mutex<String> = Mutex::new(String::new());
            let mut noted = NOTED.lock().unwrap();
            if shown == set {
                noted.clear();
                return;
            }
            let ws: *mut AnyObject = objc2::msg_send![ws_class, sharedWorkspace];
            let front: *mut AnyObject = objc2::msg_send![ws, frontmostApplication];
            let id: *mut AnyObject = if front.is_null() { std::ptr::null_mut() } else { objc2::msg_send![front, bundleIdentifier] };
            let id = if id.is_null() { String::from("?") } else { let c: *const std::ffi::c_char = objc2::msg_send![id, UTF8String]; std::ffi::CStr::from_ptr(c).to_string_lossy().into_owned() };
            // Windows of other apps above the wallet's at the pointer.
            unsafe extern "C" {
                fn CGWindowListCopyWindowInfo(option: u32, relative: u32) -> *mut AnyObject;
            }
            let ns = |text: &std::ffi::CStr| -> *mut AnyObject { let class = AnyClass::get(c"NSString").unwrap(); objc2::msg_send![class, stringWithUTF8String: text.as_ptr()] };
            let text_of = |o: *mut AnyObject| -> String { if o.is_null() { return String::new() } let c: *const std::ffi::c_char = objc2::msg_send![o, description]; let d: *mut AnyObject = c as *mut AnyObject; let u: *const std::ffi::c_char = objc2::msg_send![d, UTF8String]; if u.is_null() { String::new() } else { std::ffi::CStr::from_ptr(u).to_string_lossy().into_owned() } };
            let screen_class = AnyClass::get(c"NSScreen").unwrap();
            let main: *mut AnyObject = objc2::msg_send![screen_class, mainScreen];
            let frame: objc2_foundation::NSRect = objc2::msg_send![main, frame];
            let (px, py) = (at.x, frame.size.height - at.y);
            let mine: isize = objc2::msg_send![window, windowNumber];
            let list = CGWindowListCopyWindowInfo(1, 0);
            let mut above = Vec::new();
            if !list.is_null() {
                let count: usize = objc2::msg_send![list, count];
                for n in 0..count {
                    let w: *mut AnyObject = objc2::msg_send![list, objectAtIndex: n];
                    let number: *mut AnyObject = objc2::msg_send![w, objectForKey: ns(c"kCGWindowNumber")];
                    let number: isize = if number.is_null() { 0 } else { objc2::msg_send![number, integerValue] };
                    if number == mine {
                        break;
                    }
                    let b: *mut AnyObject = objc2::msg_send![w, objectForKey: ns(c"kCGWindowBounds")];
                    if b.is_null() {
                        continue;
                    }
                    let get = |k: &std::ffi::CStr| -> f64 { let v: *mut AnyObject = objc2::msg_send![b, objectForKey: ns(k)]; if v.is_null() { 0.0 } else { objc2::msg_send![v, doubleValue] } };
                    let (x, y, wd, ht) = (get(c"X"), get(c"Y"), get(c"Width"), get(c"Height"));
                    if px >= x && px <= x + wd && py >= y && py <= y + ht {
                        let owner: *mut AnyObject = objc2::msg_send![w, objectForKey: ns(c"kCGWindowOwnerName")];
                        let layer: *mut AnyObject = objc2::msg_send![w, objectForKey: ns(c"kCGWindowLayer")];
                        above.push(format!("{} (layer {})", text_of(owner), text_of(layer)));
                    }
                }
                let _: () = objc2::msg_send![list, release];
            }
            let line = format!("SCREEN shows {shown}, the wallet set {set}; app in front: {id}; above the wallet here: [{}]", above.join(", "));
            if *noted == line {
                return;
            }
            *noted = line.clone();
            let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 10_000_000).unwrap_or(0);
            if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open("/tmp/orien-cursor.log") {
                use std::io::Write;
                let _ = writeln!(file, "{at:>7} {line}");
            }
        }
    }
    ONCE.call_once(|| unsafe {
        let Some(class) = AnyClass::get(c"NSCursor") else { return };
        let Some(method) = class.instance_method(objc2::sel!(set)) else { return };
        let _ = ORIGINAL.set(method.implementation() as usize);
        let imp: Imp = std::mem::transmute(set as unsafe extern "C-unwind" fn(*mut AnyObject, Sel));
        objc2::ffi::class_replaceMethod(class as *const _ as *mut _, objc2::sel!(set), imp, c"v@:".as_ptr());
    });
    let app = app.clone();
    static SAMPLER: std::sync::Once = std::sync::Once::new();
    SAMPLER.call_once(move || {
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(100));
            let _ = app.run_on_main_thread(|| unsafe { sample() });
        });
    });
}

/// The same, for any of the wallet's windows (an app's own, popped out).
fn no_cursor_rects(app: &AppHandle, window: &str) {
    #[cfg(target_os = "macos")]
    {
        let (handle, window_label) = (app.clone(), window.to_string());
        let _ = app.run_on_main_thread(move || {
            if let Some(window) = handle.get_window(&window_label)
                && let Ok(ns_window) = window.ns_window()
            {
                let ns_window = ns_window as *mut objc2::runtime::AnyObject;
                if !ns_window.is_null() {
                    unsafe {
                        let _: () = objc2::msg_send![ns_window, disableCursorRects];
                    }
                    let mut windows = PAGE_WINDOWS.lock().unwrap();
                    if !windows.contains(&(ns_window as usize)) {
                        windows.push(ns_window as usize);
                    }
                }
            }
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, window);
}

/// Set while the app has stepped aside for the wallet's prompt.
static ASIDE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// While the wallet asks the person something, the app steps aside.
fn aside(app: &AppHandle, id: &str, hidden: bool) {
    ASIDE.store(hidden, std::sync::atomic::Ordering::Relaxed);
    let popped = is_popped(id);
    // Popped out: the app stays put, and the wallet's window, where the
    // prompt is, comes to the front; then the app's window again.
    if popped {
        let to_front = if hidden { app.get_window("main") } else { app.get_window(&popped_label(id)) };
        if let Some(window) = to_front {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
        if !hidden && let Some(webview) = app.get_webview(&label(id)) {
            let _ = webview.set_focus();
        }
        return;
    }
    if let Some(webview) = app.get_webview(&label(id)) {
        let _ = if hidden { webview.hide() } else { webview.show() };
        if !hidden {
            let _ = webview.set_focus();
        }
    }
    linux_layout(app);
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
        "ogg" | "oga" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "m4a" | "m4b" | "aac" => "audio/mp4",
        "flac" => "audio/flac",
        "aif" | "aiff" => "audio/aiff",
        "mov" => "video/quicktime",
        "m4v" => "video/mp4",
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
    if path == "/__orien/data" && request.method() == tauri::http::Method::POST {
        if request.body().len() <= MOST_SAVED + 4096 && syncing(app, &id)
            && let Ok(saved) = serde_json::from_slice::<serde_json::Value>(request.body())
            && saved["data"].is_object()
            && let Some(changed) = saved["changed"].as_i64()
        {
            DATA_IN.lock().unwrap().get_or_insert_with(HashMap::new).insert(id.clone(), serde_json::json!({ "data": saved["data"], "changed": changed }));
            if let Ok(dir) = crate::folder(app) {
                std::thread::spawn(move || {
                    let _ = crate::board::save_app_data(&dir, &id, &saved["data"], changed);
                });
            }
        }
        return responder.respond(reply(200, serde_json::json!({ "ok": true })));
    }
    if path == "/__orien/ask" && request.method() == tauri::http::Method::POST {
        let app = app.clone();
        let body = request.body().clone();
        std::thread::spawn(move || {
            let answer = ask(&app, &id, &body);
            // Test copies note each question and its answer (not the
            // published wallet): /tmp/orien-miniapp-window.log.
            trace(&app, &format!("ask {id}: {} -> {}", String::from_utf8_lossy(&body).chars().take(160).collect::<String>(), match &answer {
                Ok(value) => value.to_string().chars().take(160).collect::<String>(),
                Err(error) => format!("refused: {error}"),
            }));
            responder.respond(match answer {
                Ok(value) => reply(200, value),
                Err(error) => reply(400, serde_json::json!({ "error": error })),
            });
        });
        return;
    }
    // Files are read off the main thread: an app's folder may be in iCloud
    // Drive (the Desktop, say), where a read can wait, and the window would
    // freeze meanwhile.
    let app = app.clone();
    let range = request.headers().get("range").and_then(|r| r.to_str().ok()).map(str::to_string);
    std::thread::spawn(move || responder.respond(app_file(&app, &id, &path, range.as_deref())));
}

/// One of an app's own files, or one in its chosen folder.
fn app_file(app: &AppHandle, id: &str, path: &str, range: Option<&str>) -> tauri::http::Response<Vec<u8>> {
    let missing = || reply(404, serde_json::json!({ "error": "not found" }));
    let Ok(files) = apps_dir(app).map(|d| files_of(&d, id)) else { return missing() };
    let Some(m) = manifest(&files) else { return missing() };
    // A file in its chosen folder.
    if let Some(rest) = path.strip_prefix("/__orien/folder/") {
        if !m.permissions.iter().any(|p| p == "folder") {
            return reply(403, serde_json::json!({ "error": "This app didn't say it would use a folder." }));
        }
        return folder_file(app, id, rest, range);
    }
    // Only this app's own files, never another's.
    let Some(rest) = path.strip_prefix(&format!("/{id}/")) else { return missing() };
    let rest = decoded(rest);
    let rest = if rest.is_empty() || rest.ends_with('/') { format!("{rest}index.html") } else { rest };
    if rest.split('/').any(|part| part == ".." || part.starts_with('.')) || rest.contains('\\') {
        return missing();
    }
    let file = files.join(&rest);
    // A player (music, video) asks for parts; WebKit on Linux needs them.
    if range.is_some() && file.is_file() {
        return ranged(&file, range, Some(policy(&m)));
    }
    match std::fs::read(&file) {
        Ok(bytes) => tauri::http::Response::builder()
            .status(200)
            .header("Content-Type", kind(&file))
            .header("Content-Security-Policy", policy(&m))
            .header("Accept-Ranges", "bytes")
            .header("X-Content-Type-Options", "nosniff")
            .body(bytes)
            .unwrap_or_default(),
        Err(_) => missing(),
    }
}

#[derive(Deserialize)]
struct Question {
    #[serde(rename = "signIn")]
    sign_in: Option<String>,
    pay: Option<PayAsk>,
    /// A score for one of the app's leaderboards.
    score: Option<ScoreAsk>,
    /// A look at one of its leaderboards.
    board: Option<BoardAsk>,
    /// Signing in to Orien Network, to be on its leaderboards.
    account: Option<bool>,
    /// The app's chosen folder.
    folder: Option<FolderAsk>,
}

#[derive(Deserialize)]
struct FolderAsk {
    #[serde(rename = "do")]
    what: String,
    #[serde(default)]
    extensions: Option<Vec<String>>,
}

/// The most files a folder's list gives.
const MOST_LISTED: usize = 100_000;

/// The folder the person chose for an app, if it's still there.
fn kept_folder(app: &AppHandle, id: &str) -> Option<PathBuf> {
    let text = std::fs::read_to_string(apps_dir(app).ok()?.join(id).join("folder.json")).ok()?;
    let path = PathBuf::from(serde_json::from_str::<serde_json::Value>(&text).ok()?["path"].as_str()?);
    path.is_dir().then_some(path)
}

fn folder_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}

/// An app's question about its folder.
fn folder(app: &AppHandle, id: &str, name: &str, asked: FolderAsk) -> Result<serde_json::Value, String> {
    let kept = || kept_folder(app, id);
    match asked.what.as_str() {
        "get" => Ok(serde_json::json!({ "folder": kept().map(|p| serde_json::json!({ "name": folder_name(&p) })) })),
        "forget" => {
            let _ = std::fs::remove_file(apps_dir(app)?.join(id).join("folder.json"));
            Ok(serde_json::json!({ "folder": null }))
        }
        "choose" => {
            use tauri_plugin_dialog::DialogExt;
            let mut dialog = app.dialog().file().set_title(say(app, "Choose a folder for {name}: it can read what's in it, and change nothing").replace("{name}", name));
            if let Some(start) = kept() {
                dialog = dialog.set_directory(start);
            }
            let parent = app.get_window(&popped_label(id)).or_else(|| app.get_window("main"));
            if let Some(parent) = &parent {
                dialog = dialog.set_parent(parent);
            }
            let Some(path) = dialog.blocking_pick_folder().and_then(|f| f.into_path().ok()) else {
                return Ok(serde_json::json!({ "folder": null }));
            };
            let dir = apps_dir(app)?.join(id);
            std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
            std::fs::write(dir.join("folder.json"), serde_json::json!({ "path": path }).to_string()).map_err(|error| error.to_string())?;
            Ok(serde_json::json!({ "folder": { "name": folder_name(&path) } }))
        }
        "list" => {
            let Some(root) = kept() else { return Ok(serde_json::json!({ "folder": null })) };
            let endings: Option<Vec<String>> = asked.extensions.map(|e| e.iter().map(|x| x.trim_start_matches('.').to_ascii_lowercase()).collect());
            let mut files = Vec::new();
            let mut waiting = vec![(root.clone(), String::new(), 0)];
            while let Some((dir, prefix, depth)) = waiting.pop() {
                let Ok(entries) = std::fs::read_dir(&dir) else { continue };
                for entry in entries.flatten() {
                    let file_name = entry.file_name().to_string_lossy().into_owned();
                    if file_name.starts_with('.') {
                        continue;
                    }
                    // Links are left out: nothing outside the folder.
                    let Ok(kind) = entry.file_type() else { continue };
                    let path = if prefix.is_empty() { file_name.clone() } else { format!("{prefix}/{file_name}") };
                    if kind.is_dir() && depth < 16 {
                        waiting.push((entry.path(), path, depth + 1));
                    } else if kind.is_file() {
                        let ending = file_name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
                        if endings.as_ref().is_some_and(|e| !e.contains(&ending)) {
                            continue;
                        }
                        let meta = entry.metadata().ok();
                        let modified = meta.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0);
                        files.push(serde_json::json!({ "path": path, "size": meta.map(|m| m.len()).unwrap_or(0), "modified": modified }));
                        if files.len() >= MOST_LISTED {
                            waiting.clear();
                            break;
                        }
                    }
                }
            }
            Ok(serde_json::json!({ "folder": { "name": folder_name(&root), "files": files } }))
        }
        _ => Err("Orien Wallet didn't understand the question.".into()),
    }
}

/// The most of a file one answer gives: a player asks for the rest as it goes.
const MOST_PART: u64 = 16 << 20;
/// The largest file read whole (without asking for a part): bigger ones are
/// read in parts, so an app can't have the wallet load a huge file at once.
const MOST_WHOLE: u64 = 64 << 20;

/// A file in an app's chosen folder, whole or the part asked for.
fn folder_file(app: &AppHandle, id: &str, rest: &str, range: Option<&str>) -> tauri::http::Response<Vec<u8>> {
    let missing = || reply(404, serde_json::json!({ "error": "not found" }));
    let Some(root) = kept_folder(app, id).and_then(|r| r.canonicalize().ok()) else { return missing() };
    let rest = decoded(rest);
    if rest.is_empty() || rest.split('/').any(|part| part.is_empty() || part == ".." || part.starts_with('.')) || rest.contains('\\') {
        return missing();
    }
    let Ok(file) = root.join(&rest).canonicalize() else { return missing() };
    if !file.starts_with(&root) || !file.is_file() {
        return missing();
    }
    ranged(&file, range, None)
}

/// A file, whole or the part asked for ("bytes=..." in a Range header).
fn ranged(file: &Path, range: Option<&str>, policy: Option<String>) -> tauri::http::Response<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let missing = || reply(404, serde_json::json!({ "error": "not found" }));
    let Ok(mut opened) = std::fs::File::open(file) else { return missing() };
    let length = opened.metadata().map(|m| m.len()).unwrap_or(0);
    // "bytes=start-end", "bytes=start-" or "bytes=-last".
    let asked = range.and_then(|r| r.trim().strip_prefix("bytes=")).and_then(|r| r.split(',').next()).and_then(|r| {
        let (from, to) = r.trim().split_once('-')?;
        match (from.parse::<u64>().ok(), to.parse::<u64>().ok()) {
            (Some(from), Some(to)) => Some((from, to.min(length.saturating_sub(1)))),
            (Some(from), None) => Some((from, length.saturating_sub(1))),
            (None, Some(last)) => Some((length.saturating_sub(last), length.saturating_sub(1))),
            _ => None,
        }
    });
    let mut builder = tauri::http::Response::builder()
        .header("Content-Type", kind(file))
        .header("Accept-Ranges", "bytes")
        .header("X-Content-Type-Options", "nosniff");
    if let Some(policy) = policy {
        builder = builder.header("Content-Security-Policy", policy);
    }
    match asked {
        Some((from, _)) if from >= length => builder.status(416).header("Content-Range", format!("bytes */{length}")).body(Vec::new()).unwrap_or_default(),
        Some((from, to)) => {
            let to = to.max(from).min(from + MOST_PART - 1);
            let mut part = vec![0u8; (to - from + 1) as usize];
            if opened.seek(SeekFrom::Start(from)).is_err() || opened.read_exact(&mut part).is_err() {
                return missing();
            }
            builder.status(206).header("Content-Range", format!("bytes {from}-{to}/{length}")).body(part).unwrap_or_default()
        }
        None if length > MOST_WHOLE => builder
            .status(413)
            .body(b"This file is too big to read whole: ask for it in parts (a Range header). Audio and video do this by themselves.".to_vec())
            .unwrap_or_default(),
        None => {
            let mut whole = Vec::with_capacity(length as usize);
            if opened.read_to_end(&mut whole).is_err() {
                return missing();
            }
            builder.status(200).body(whole).unwrap_or_default()
        }
    }
}

#[derive(Deserialize)]
struct ScoreAsk {
    board: String,
    score: i64,
}

#[derive(Deserialize)]
struct BoardAsk {
    board: String,
    limit: usize,
}

fn valid_board(board: &str) -> bool {
    (1..=24).contains(&board.len()) && board.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Waiting for the person to sign in to Orien Network for an app.
static ACCOUNT: Mutex<Option<Sender<bool>>> = Mutex::new(None);
/// How long an app waits for that: an email code can take a while.
const ACCOUNT_WAIT: Duration = Duration::from_secs(900);

/// An app's question about its leaderboards.
fn leaderboard(app: &AppHandle, key: &str, name: &str, question: Question) -> Result<serde_json::Value, String> {
    let dir = crate::folder(app)?;
    // Boards are the app's own, whichever copy asks (a dev copy posts to
    // the published app's boards).
    let id = app_id(key);
    if let Some(ScoreAsk { board, score }) = question.score {
        if !valid_board(&board) || score < 0 {
            return Err("That score or board isn't valid.".into());
        }
        return Ok(match crate::board::post_app_score(&dir, id, &board, score)? {
            Some(posted) => serde_json::json!({ "posted": true, "signedIn": true, "best": posted["best"], "rank": posted["rank"], "improved": posted["improved"] }),
            None => serde_json::json!({ "posted": false, "signedIn": false }),
        });
    }
    if let Some(BoardAsk { board, limit }) = question.board {
        if !valid_board(&board) {
            return Err("That board isn't valid.".into());
        }
        let mut seen = crate::board::app_scores(&dir, id, &board, limit.clamp(1, 100))?;
        shown_board(&mut seen);
        return Ok(seen);
    }
    // Signing in: the wallet's own sign-in, over the app.
    if crate::board::signed_in(&dir) {
        return Ok(serde_json::json!({ "signedIn": true }));
    }
    let (tx, rx) = channel();
    *ACCOUNT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(tx);
    aside(app, key, true);
    let _ = app.emit_to("main", "miniapp-account", name.to_string());
    let signed_in = rx.recv_timeout(ACCOUNT_WAIT).unwrap_or(false);
    ACCOUNT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
    aside(app, key, false);
    Ok(serde_json::json!({ "signedIn": signed_in && crate::board::signed_in(&dir) }))
}

/// The top of an app's leaderboard, for its page in Discover.
#[tauri::command]
pub async fn app_board(app: AppHandle, id: String, board: Option<String>, limit: Option<usize>) -> Result<serde_json::Value, String> {
    let id = clean_id(&id).ok_or("no such app")?.to_string();
    let dir = crate::folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        // No board named: the app's first, from a first look at "main".
        let limit = limit.unwrap_or(5).clamp(1, 100);
        let board = match board {
            Some(board) => board,
            None => {
                let first = crate::board::app_scores(&dir, &id, "main", limit)?;
                match first["boards"].get(0).and_then(|b| b["id"].as_str()) {
                    Some(board) if board != "main" => board.to_string(),
                    _ => return Ok(first),
                }
            }
        };
        if !valid_board(&board) {
            return Err("That board isn't valid.".into());
        }
        crate::board::app_scores(&dir, &id, &board, limit)
    })
    .await
    .map_err(|error| error.to_string())?
    .map(|mut seen| {
        shown_board(&mut seen);
        seen
    })
}

/// A board as an app or a page shows it: pictures as whole addresses
/// (Orien Network's), and no account handles.
fn shown_board(seen: &mut serde_json::Value) {
    let base = crate::board::base();
    let shown = |entry: &mut serde_json::Value| {
        if let Some(picture) = entry["picture"].as_str().filter(|p| p.starts_with('/')).map(|p| format!("{base}{p}")) {
            entry["picture"] = picture.into();
        }
        if let Some(object) = entry.as_object_mut() {
            object.remove("handle");
        }
    };
    for entry in seen["top"].as_array_mut().into_iter().flatten() {
        shown(entry);
    }
    if let Some(you) = seen.get_mut("you").filter(|you| you.is_object()) {
        shown(you);
    }
}

/// The person signed in to Orien Network for an app, or turned back.
#[tauri::command]
pub fn app_account_answer(signed_in: bool) -> Result<(), String> {
    if let Some(tx) = ACCOUNT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take() {
        let _ = tx.send(signed_in);
    }
    Ok(())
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
    let mut m = apps_dir(app).ok().and_then(|d| manifest(&files_of(&d, id))).ok_or("That app isn't on this computer.")?;
    // A copy loaded from a folder says so in every prompt: it acts as the
    // published app's id, so the person must see it isn't that app.
    if apps_dir(app).is_ok_and(|d| is_dev(&d, id)) {
        m.name = format!("{} (in development)", m.name);
    }
    let may = |what: &str| m.permissions.iter().any(|p| p == what);
    if let Some(asked) = question.folder {
        if !may("folder") {
            return Err("This app didn't say it would use a folder, so it can't.".into());
        }
        return folder(app, id, &m.name, asked);
    }
    if question.score.is_some() || question.board.is_some() || question.account.is_some() {
        if !may("leaderboard") {
            return Err("This app didn't say it would use leaderboards, so it can't.".into());
        }
        return leaderboard(app, id, &m.name, question);
    }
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
        let answer = crate::sitesignin::request_as(app, format!("https://{}.apps.orien.network", app_id(id)), nonce, Some(m.name.clone()));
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
    pay.origin = format!("https://{}.apps.orien.network", app_id(id));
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
            if let Some(picture) = listed["developer"]["picture"].as_str().map(|p| format!("{}{p}", crate::board::base())) {
                listed["developer"]["picture"] = picture.into();
            }
        }
    }
    Ok(catalog)
}

/// A package's files, checked: safe names only, within size.
fn unpack(zipped: &[u8], into: &Path) -> Result<(), String> {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zipped)).map_err(|_| "The app's package is damaged.".to_string())?;
    const MOST_UNPACKED: u64 = 150 << 20;
    const MOST_FILES: usize = 4000;
    let (mut total, mut files) = (0u64, 0usize);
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
        files += 1;
        if files > MOST_FILES {
            return Err("That app has too many files.".into());
        }
        let target = into.join(&name);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        // What it really unpacks to is counted, not what the zip says.
        let left = MOST_UNPACKED.saturating_sub(total);
        let mut bytes = Vec::new();
        (&mut entry).take(left + 1).read_to_end(&mut bytes).map_err(|_| "The app's package is damaged.".to_string())?;
        total += bytes.len() as u64;
        if total > MOST_UNPACKED {
            return Err("That app is too big.".into());
        }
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
    let apps = apps_dir(&app)?;
    let added = id.clone();
    tauri::async_runtime::spawn_blocking(move || fetch(&apps, &added)).await.map_err(|error| error.to_string())??;
    mark(&app, &id, true);
    Ok(())
}

/// Apps update themselves: every app added from Discover whose published
/// version is newer is fetched again, quietly. One that's open (in the
/// window or popped out) waits for next time, so it never changes under the
/// person. True when any changed.
fn update_all(app: &AppHandle) -> bool {
    static UPDATING: Mutex<()> = Mutex::new(());
    let Ok(_one) = UPDATING.try_lock() else { return false };
    let Ok(apps) = apps_dir(app) else { return false };
    let Ok(catalog) = crate::board::apps_catalog(None) else { return false };
    let mut changed = false;
    for listed in catalog["apps"].as_array().into_iter().flatten() {
        let (Some(id), Some(version)) = (listed["id"].as_str().and_then(clean_id), listed["version"].as_str()) else { continue };
        let kept = std::fs::read_to_string(apps.join(id).join("kept.json")).ok().and_then(|k| serde_json::from_str::<serde_json::Value>(&k).ok());
        let Some(kept) = kept else { continue };
        if kept["version"].as_str() == Some(version) || OPEN.lock().unwrap().as_deref() == Some(id) || is_popped(id) {
            continue;
        }
        if fetch(&apps, id).is_ok() {
            changed = true;
        }
    }
    if changed {
        let _ = app.emit_to("main", "miniapps-updated", ());
    }
    changed
}

/// Keeps apps up to date in the background: a minute after the wallet
/// starts, then every few hours.
pub fn keep_updated(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        loop {
            update_all(&app);
            std::thread::sleep(Duration::from_secs(4 * 60 * 60));
        }
    });
}

/// An app about to open: if a newer version is published, it's fetched
/// first (the page waits a moment for it, then opens what's here).
#[tauri::command]
pub async fn app_freshen(app: AppHandle, id: String) -> Result<bool, String> {
    let id = clean_id(&id).ok_or("no such app")?.to_string();
    let apps = apps_dir(&app)?;
    if is_dev(&apps, &id) || is_popped(&id) {
        return Ok(false);
    }
    tauri::async_runtime::spawn_blocking(move || {
        let Some(kept) = std::fs::read_to_string(apps.join(&id).join("kept.json")).ok().and_then(|k| serde_json::from_str::<serde_json::Value>(&k).ok()) else {
            return Ok(false);
        };
        let listed = crate::board::apps_catalog(Some(&id))?;
        let Some(version) = listed["app"]["version"].as_str() else { return Ok(false) };
        if kept["version"].as_str() == Some(version) {
            return Ok(false);
        }
        fetch(&apps, &id).map(|_| true)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The wallets that approve app versions for Orien: the founder's main
/// wallet. Approving on the dashboard asks it to sign, as a website asks it
/// to sign in, so the key is the wallet's own, backed up by its recovery
/// phrase. Only a version one of these signed is installed or updated, so
/// an app this wallet runs was approved by Orien, whatever the server says.
const APP_SIGNERS: &[&str] = &["be5b7cc81cbe475fe002bee2597c30b0ae4f030434e93f12ade7f1a266c6258b"];

/// Where approvals are signed: Orien's dashboard, on its private network.
/// The browser reports the page's address, so no other website can sign
/// one, even with the founder's wallet.
const APPROVED_ON: &[&str] = &["https://cyphers-vps.yakalo-lizard.ts.net:8448"];

/// What an approval signs: the Market server's `app_signing::message`.
fn approval_text(app: &str, version: &str, hash: &str) -> String {
    format!("orien-app/1 {app} {version} {hash}")
}

/// Whether a version carries an approval from one of Orien's wallets: a
/// sign-in proof made on the dashboard over exactly this app, version and
/// package (kept, so its time window doesn't apply).
fn signed_by_orien(app: &str, version: &str, hash: &str, signer: Option<&str>, signature: Option<&str>) -> Result<(), String> {
    use base64::Engine;
    let refused = || Err("Orien hasn't approved this version of the app, so it wasn't added.".to_string());
    let (Some(signer), Some(signature)) = (signer, signature) else { return refused() };
    if !APP_SIGNERS.iter().any(|k| k.eq_ignore_ascii_case(signer)) {
        return refused();
    }
    let Ok(bytes) = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(signature.trim_end_matches('=')) else { return refused() };
    let Ok(proof) = borsh::from_slice::<orien_crypto::signin::Proof>(&bytes) else { return refused() };
    let Some(origin) = APPROVED_ON.iter().find(|o| **o == proof.message.origin) else { return refused() };
    match orien_crypto::signin::verify(&proof, origin, &approval_text(app, version, hash), proof.message.issued) {
        Ok(wallet) if wallet.to_string().eq_ignore_ascii_case(signer) => Ok(()),
        _ => refused(),
    }
}

/// Downloads an app from Discover and keeps it here.
fn fetch(apps: &Path, id: &str) -> Result<(), String> {
    let dir = apps.join(id);
    let id = id.to_string();
    {
        let listed = crate::board::apps_catalog(Some(&id))?;
        let listed = &listed["app"];
        let version = listed["version"].as_str().ok_or("That app isn't offered right now.")?.to_string();
        let hash = listed["hash"].as_str().ok_or("That app isn't offered right now.")?.to_string();
        let zipped = crate::board::app_package(&id, &version)?;
        if blake3::hash(&zipped).to_hex().as_str() != hash {
            return Err("The app's download didn't match what was published, so it wasn't added. Try again.".into());
        }
        // Approved by Orien: signed by a key this wallet carries.
        signed_by_orien(&id, &version, &hash, listed["signer"].as_str(), listed["signature"].as_str())?;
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
    }
}

/// Removes an app and everything it saved here.
#[tauri::command]
pub async fn app_remove(app: AppHandle, id: String) -> Result<(), String> {
    let id = clean_id(&id).ok_or("no such app")?.to_string();
    if OPEN.lock().unwrap().as_deref() == Some(id.as_str()) {
        let _ = app_close(app.clone()).await?;
    }
    close_popped(&app, &id);
    let apps = apps_dir(&app)?;
    let dev = is_dev(&apps, &id);
    let dir = apps.join(&id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|error| error.to_string())?;
    }
    DATA_IN.lock().unwrap().get_or_insert_with(HashMap::new).remove(&id);
    if !dev {
        mark(&app, &id, false);
    }
    Ok(())
}

/// The demo app, built in: a working example of sign-in and payments for
/// developers to open and copy from (apps/wallet/miniapp-demo).
const DEMO: [(&str, &[u8]); 4] = [
    ("orien-app.json", include_bytes!("../miniapp-demo/orien-app.json")),
    ("index.html", include_bytes!("../miniapp-demo/index.html")),
    ("icon.png", include_bytes!("../miniapp-demo/icon.png")),
    ("screenshot-1.jpg", include_bytes!("../miniapp-demo/screenshot-1.jpg")),
];

/// Developer Mode: puts the demo app in In development, as an app loaded
/// from a folder (its files are written beside the wallet's own).
#[tauri::command]
pub async fn app_load_demo(app: AppHandle) -> Result<Manifest, String> {
    let dir = crate::folder(&app)?;
    if !crate::settings(&dir).developer_mode {
        return Err("Turn on Developer Mode in Settings first.".into());
    }
    let folder = dir.join("apps-demo");
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    for (name, bytes) in DEMO {
        std::fs::write(folder.join(name), bytes).map_err(|error| error.to_string())?;
    }
    let mut m = manifest(&folder).ok_or("The demo app couldn't be read.")?;
    move_dev_copies(&dir.join("apps"));
    let key = format!("{}{DEV}", m.id);
    let kept = dir.join("apps").join(&key);
    std::fs::create_dir_all(&kept).map_err(|error| error.to_string())?;
    std::fs::write(kept.join("dev.json"), serde_json::json!({ "path": folder }).to_string()).map_err(|error| error.to_string())?;
    m.id = key;
    Ok(m)
}

/// Developer Mode: an app loaded from a folder as its Discover page would
/// show it: its manifest as written, its icon and screenshots as pictures,
/// and its size. The page checks it against what Discover asks for.
#[tauri::command]
pub async fn app_preview(app: AppHandle, id: String) -> Result<serde_json::Value, String> {
    use base64::Engine;
    let id = clean_id(&id).ok_or("no such app")?.to_string();
    let apps = apps_dir(&app)?;
    if !is_dev(&apps, &id) {
        return Err("Only apps loaded from a folder have a preview.".into());
    }
    let files = files_of(&apps, &id);
    let text = std::fs::read_to_string(files.join("orien-app.json")).map_err(|_| "orien-app.json can't be read.".to_string())?;
    let mut m: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("orien-app.json isn't valid JSON: {e}"))?;
    let picture = |name: &str| -> serde_json::Value {
        if name.contains("..") || name.starts_with('/') {
            return serde_json::Value::Null;
        }
        let path = files.join(name);
        match std::fs::read(&path) {
            Ok(bytes) if bytes.len() <= 8 << 20 && kind(&path).starts_with("image/") => format!("data:{};base64,{}", kind(&path), base64::engine::general_purpose::STANDARD.encode(bytes)).into(),
            _ => serde_json::Value::Null,
        }
    };
    m["icon_data"] = m["icon"].as_str().map(picture).unwrap_or(serde_json::Value::Null);
    let shots: Vec<serde_json::Value> = m["screenshots"].as_array().into_iter().flatten().take(12).filter_map(|s| s.as_str()).map(picture).collect();
    m["screenshot_data"] = shots.into();
    fn size_of(dir: &Path) -> u64 {
        std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
                    .map(|e| match e.file_type() {
                        Ok(t) if t.is_dir() => size_of(&e.path()),
                        Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
                        _ => 0,
                    })
                    .sum()
            })
            .unwrap_or(0)
    }
    m["size"] = size_of(&files).into();
    m["has_index"] = files.join("index.html").is_file().into();
    Ok(m)
}

// ---- Kept with the Orien Network account ----

/// The most an app keeps with the account, as JSON (the Market's limit).
const MOST_SAVED: usize = 1 << 20;

/// What each app saved, as last known from the account or sent to it.
static DATA_IN: Mutex<Option<HashMap<String, serde_json::Value>>> = Mutex::new(None);

/// Apps and their data go with the account: signed in, the setting on, and
/// not an app loaded from a folder.
fn syncing(app: &AppHandle, id: &str) -> bool {
    let Ok(dir) = crate::folder(app) else { return false };
    !crate::settings(&dir).apps_unsynced && crate::board::signed_in(&dir) && apps_dir(app).is_ok_and(|apps| !is_dev(&apps, id))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// This computer's lines: each app added or removed here, and when.
fn lines_file(apps: &Path) -> PathBuf {
    apps.join("sync.json")
}

fn lines(apps: &Path) -> serde_json::Map<String, serde_json::Value> {
    std::fs::read_to_string(lines_file(apps)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_lines(apps: &Path, lines: &serde_json::Map<String, serde_json::Value>) {
    let _ = std::fs::create_dir_all(apps);
    let _ = std::fs::write(lines_file(apps), serde_json::Value::Object(lines.clone()).to_string());
}

/// Notes an app added or removed here, then tells the account.
fn mark(app: &AppHandle, id: &str, added: bool) {
    let Ok(apps) = apps_dir(app) else { return };
    let mut kept = lines(&apps);
    kept.insert(id.to_string(), serde_json::json!({ "added": added, "changed": now_ms() }));
    save_lines(&apps, &kept);
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = sync(&app);
    });
}

static SYNCING: Mutex<()> = Mutex::new(());

/// Sends this computer's lines and brings this computer to the merged
/// list: apps added elsewhere are downloaded, apps removed elsewhere are
/// removed here. True when anything here changed.
fn sync(app: &AppHandle) -> Result<bool, String> {
    let _one = SYNCING.lock().unwrap();
    let dir = crate::folder(app)?;
    if crate::settings(&dir).apps_unsynced {
        return Ok(false);
    }
    let apps = apps_dir(app)?;
    let mut mine = lines(&apps);
    // Apps kept here from before, without a line yet.
    if let Ok(entries) = std::fs::read_dir(&apps) {
        for entry in entries.flatten() {
            let id = entry.file_name().to_string_lossy().to_string();
            let kept = entry.path().join("kept.json");
            if clean_id(&id).is_some() && !mine.contains_key(&id) && kept.exists() && !is_dev(&apps, &id) {
                let when = std::fs::metadata(&kept).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(1);
                mine.insert(id, serde_json::json!({ "added": true, "changed": when }));
            }
        }
    }
    let sent: Vec<serde_json::Value> = mine.iter().map(|(id, l)| serde_json::json!({ "id": id, "added": l["added"], "changed": l["changed"] })).collect();
    // The order goes along once it has been arranged here.
    let here_order = order(&apps);
    let sent_order = if here_order.changed > 0 { serde_json::to_value(&here_order).unwrap_or_default() } else { serde_json::Value::Null };
    let Some(answer) = crate::board::apps_synced(&dir, &serde_json::Value::Array(sent), &sent_order)? else { return Ok(false) };
    let merged = answer["apps"].clone();
    let mut changed = false;
    // Arranged later on another computer: that order here too.
    if let Ok(theirs) = serde_json::from_value::<Order>(answer["order"].clone())
        && theirs.changed > here_order.changed
    {
        changed |= theirs.apps != here_order.apps;
        save_order(&apps, &theirs);
    }
    let mut kept = serde_json::Map::new();
    for line in merged.as_array().into_iter().flatten() {
        let Some(id) = line["id"].as_str().and_then(clean_id) else { continue };
        let added = line["added"].as_bool().unwrap_or(false);
        let here = apps.join(id).join("kept.json").exists();
        if is_dev(&apps, id) {
            // A folder being tested here stays as it is.
        } else if added && !here {
            if fetch(&apps, id).is_err() {
                // Pulled from Discover, or offline: tried again next time.
                continue;
            }
            changed = true;
        } else if !added && here {
            if OPEN.lock().unwrap().as_deref() == Some(id) {
                let _ = tauri::async_runtime::block_on(app_close(app.clone()));
            }
            close_popped(app, id);
            let _ = std::fs::remove_dir_all(apps.join(id));
            DATA_IN.lock().unwrap().get_or_insert_with(HashMap::new).remove(id);
            changed = true;
        }
        kept.insert(id.to_string(), serde_json::json!({ "added": added, "changed": line["changed"] }));
    }
    save_lines(&apps, &kept);
    Ok(changed)
}

/// Brings My Apps in line with the account. True when it changed, so the
/// list is drawn again.
#[tauri::command]
pub async fn apps_sync(app: AppHandle) -> Result<bool, String> {
    // Brought in line with the account, then up to date.
    tauri::async_runtime::spawn_blocking(move || sync(&app).map(|changed| update_all(&app) || changed)).await.map_err(|error| error.to_string())?
}

/// Whether apps go with the account, read, or switched with `on`.
#[tauri::command]
pub fn apps_sync_setting(app: AppHandle, on: Option<bool>) -> Result<bool, String> {
    let dir = crate::folder(&app)?;
    let mut saved = crate::settings(&dir);
    if let Some(on) = on {
        saved.apps_unsynced = !on;
        crate::save_settings(&dir, &saved)?;
    }
    Ok(!saved.apps_unsynced)
}

/// Fetches what an app saved with the account, just before it opens.
#[tauri::command]
pub async fn app_data_pull(app: AppHandle, id: String) -> Result<(), String> {
    let id = clean_id(&id).ok_or("no such app")?.to_string();
    if !syncing(&app, &id) {
        return Ok(());
    }
    DATA_IN.lock().unwrap().get_or_insert_with(HashMap::new).remove(&id);
    let dir = crate::folder(&app)?;
    let fetched = {
        let id = id.clone();
        tauri::async_runtime::spawn_blocking(move || crate::board::app_data(&dir, &id)).await.map_err(|error| error.to_string())?
    };
    if let Ok(Some(kept)) = fetched {
        DATA_IN.lock().unwrap().get_or_insert_with(HashMap::new).insert(id, serde_json::json!({ "data": kept["data"], "changed": kept["changed"] }));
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
    let picked = app.dialog().file().set_title(say(&app, "Choose your app's folder (with index.html and orien-app.json)")).blocking_pick_folder();
    let Some(folder) = picked.and_then(|f| f.into_path().ok()) else { return Ok(None) };
    if !folder.join("orien-app.json").is_file() {
        return Err("That folder has no orien-app.json. Choose the folder with your app's index.html and orien-app.json.".into());
    }
    if !folder.join("index.html").is_file() {
        return Err("That folder has no index.html beside orien-app.json.".into());
    }
    let mut m = manifest(&folder).ok_or("orien-app.json isn't right: it needs an id (lowercase letters, digits and dashes) and a name.")?;
    move_dev_copies(&dir.join("apps"));
    let key = format!("{}{DEV}", m.id);
    let kept = dir.join("apps").join(&key);
    std::fs::create_dir_all(&kept).map_err(|error| error.to_string())?;
    std::fs::write(kept.join("dev.json"), serde_json::json!({ "path": folder }).to_string()).map_err(|error| error.to_string())?;
    m.id = key;
    Ok(Some(m))
}
