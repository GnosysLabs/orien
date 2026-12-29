// Shared by the original wallet and the standalone Svelte desktop host.
// Window management and which bridge calls to accept belong to each host.

pub const SCHEME: &str = "orienapp";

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
    /// `folder`, `pet`.
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Best played with a game controller: asked for as the app opens.
    #[serde(default, rename = "bestWithController")]
    pub best_with_controller: bool,
    /// The oldest Orien Wallet it runs in, such as "1.11.0".
    #[serde(default, rename = "minWallet", skip_serializing_if = "Option::is_none")]
    pub min_wallet: Option<String>,
}

/// Whether this wallet is older than `needed` (a version such as "1.11.0").
pub fn wallet_too_old(needed: Option<&str>) -> bool {
    let numbers = |v: &str| -> Vec<u64> { v.split('.').map(|p| p.trim().parse().unwrap_or(0)).collect() };
    needed.is_some_and(|needed| numbers(env!("CARGO_PKG_VERSION")) < numbers(needed))
}

/// What an app needing a newer wallet says, wherever it's stopped.
const UPDATE_TO_OPEN: &str = "This app needs a newer Orien Wallet. Update Orien Wallet to open it.";
const UPDATE_TO_ADD: &str = "This app needs a newer Orien Wallet. Update Orien Wallet to add it.";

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

fn installed(app: AppHandle) -> Result<Vec<Kept>, String> {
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
                        let path = app_asset(&files, icon)?;
                        if path.metadata().ok()?.len() > 1 << 20 { return None; }
                        let bytes = std::fs::read(&path).ok()?;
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

/// The webview label for an app.
fn label(id: &str) -> String {
    format!("miniapp-{id}")
}

/// Which app a webview is, from its label.
fn app_of(label: &str) -> Option<&str> {
    label.strip_prefix("miniapp-")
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
fn bridge(app: &AppHandle, m: &Manifest, sync: Option<&serde_json::Value>, currencies: &[&str]) -> String {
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
    let saved = if cfg!(target_os = "macos") { saved } else { format!("{saved}\n{FULL_SCREEN_OFF}") };
    bridge_script(m, currencies, &display_language(app), &saved)
}

/// `currencies`: what this wallet can pay in, such as "ORN" and "RAYS".
/// `language`: the one the wallet is shown in, such as "de" or "zh-TW".
fn bridge_script(m: &Manifest, currencies: &[&str], language: &str, saved: &str) -> String {
    let currencies = serde_json::to_string(currencies).unwrap_or_else(|_| "[]".into());
    // Drawing Oriens goes along only with an app that says it shows them.
    let (draw_pet, pet) = if m.permissions.iter().any(|p| p == "pet") { (DRAW_PET, PET) } else { ("", "") };
    let language = serde_json::to_string(language).unwrap_or_else(|_| "\"en\"".into());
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
  const currencies = Object.freeze({currencies});
  const line = (text) => typeof text === "string" && text.length <= 120 && !/[\u0000-\u001f\u007f-\u009f]/.test(text);
  // Rays always go to the app's developer, so there is no address to give.
  const payRays = ({{ to, amount, memo, nonce, order }}) => {{
    if (to !== undefined) return Promise.reject(new Error("Rays always go to the app's developer: leave out to."));
    if (nonce !== undefined) return Promise.reject(new Error("A payment in Rays can't sign in too: leave out nonce."));
    const rays = typeof amount === "number" ? String(amount) : amount;
    if (typeof rays !== "string" || !/^[1-9][0-9]{{0,3}}$/.test(rays) || Number(rays) > 1000) return Promise.reject(new Error("pay needs a whole number of Rays, from 1 to 1000."));
    if (!line(memo) || !memo.trim()) return Promise.reject(new Error("A payment in Rays needs a memo: what it's for, up to 120 characters, on one line."));
    if (order !== undefined && !line(order)) return Promise.reject(new Error("An order is up to 120 characters, on one line."));
    return ask({{ pay: {{ currency: "RAYS", amount: rays, memo: memo.trim(), order: order || "" }} }});
  }};
  // The language the wallet is shown in. The wallet says when it changes; the
  // page asks once too, as one that reloads starts from what it opened with.
  let language = {language};
  const speak = (now) => {{
    if (typeof now !== "string" || !now || now === language) return;
    language = now;
    window.dispatchEvent(new Event("orien#languagechange"));
  }};
  Object.defineProperty(window, "__orienLanguage", {{ value: speak }});
  ask({{ language: true }}).then((a) => speak(a.language)).catch(() => {{}});
{draw_pet}
  const orien = Object.freeze({{
    isOrien: true,
    inWallet: true,
    version: 3,
    app: Object.freeze({{ id: {id}, name: {name} }}),
    /** The language Orien Wallet is shown in, as a code for lang and Intl:
     *  "en", "de", "zh-TW". When it changes, "orien#languagechange" fires on
     *  window. */
    get language() {{ return language; }},
    /** Asks the person to sign in to this app: {{ address, proof }}. */
    signIn({{ nonce }} = {{}}) {{
      if (typeof nonce !== "string" || !nonce || nonce.length > 200) return Promise.reject(new Error("signIn needs a nonce from your server (up to 200 characters)."));
      return ask({{ signIn: nonce }});
    }},
    /** The currencies pay can ask for here. (Wallets before 1.11 have no
     *  such list, and pay only in ORN.) */
    currencies,
    /** Asks the person to pay: {{ to, amount, memo, nonce, currency, order }}.
     *  ORN (the default): to an Orien address → {{ currency, from, to, amount, fee, seq, order, receipt }}:
     *  final, and recorded on Orien Network as this app's, for `order`
     *  (receipt true), so the app's server can look up exactly this payment.
     *  SOL or USDC: to a Solana wallet address, from the wallet's own Solana
     *  account, the memo going on Solana with it →
     *  {{ currency, from, to, amount, fee, memo, signature, state }}.
     *  Plus {{ address, proof }} when a nonce asks the same Pay to sign them in.
     *  RAYS: {{ currency, amount, memo, order }}, a whole number from 1 to 1000,
     *  to the app's developer → {{ currency, id, amount, memo, order, test }}. */
    pay({{ to, amount, memo, nonce, currency = "ORN", order }} = {{}}) {{
      currency = String(currency).toUpperCase();
      if (!currencies.includes(currency)) return Promise.reject(new Error("This Orien Wallet can't take a payment in " + currency.slice(0, 12) + ", only in " + currencies.join(", ") + "."));
      if (currency === "RAYS") return payRays({{ to, amount, memo, nonce, order }});
      const places = {{ ORN: 9, SOL: 9, USDC: 6 }}[currency];
      if (currency === "ORN" && (typeof to !== "string" || !/^[0-9a-fA-F]{{64}}$/.test(to))) return Promise.reject(new Error("pay needs an Orien address (64 letters and digits)."));
      if (currency !== "ORN" && (typeof to !== "string" || !/^[1-9A-HJ-NP-Za-km-z]{{32,44}}$/.test(to))) return Promise.reject(new Error("pay needs a Solana wallet address for " + currency + "."));
      if (typeof amount !== "string" || !new RegExp("^\\d+(\\.\\d{{1," + places + "}})?$").test(amount) || Number(amount) <= 0) return Promise.reject(new Error("pay needs an amount, as a string such as \"12.5\" (up to " + places + " decimals for " + currency + ")."));
      if (memo !== undefined && (typeof memo !== "string" || memo.length > 120)) return Promise.reject(new Error("A memo is up to 120 characters."));
      if (nonce !== undefined && (typeof nonce !== "string" || !nonce || nonce.length > 200)) return Promise.reject(new Error("A nonce is a value from your server, up to 200 characters."));
      if (order !== undefined && (typeof order !== "string" || order.length > 120 || /[\u0000-\u001f\u007f]/.test(order))) return Promise.reject(new Error("An order is up to 120 characters, on one line."));
      return ask({{ pay: {{ to, amount, memo: memo || "", nonce, currency, order }} }});
    }},
    /** What the person has paid this app in Rays, newest first:
     *  [{{ id, amount, memo, order, test, at }}]. Empty when signed out. */
    raysPayments() {{
      return ask({{ raysPayments: true }}).then((a) => a.payments);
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
{pet}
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

/// What draws an Orien in an app's page, as `OrienPet`: the wallet's own
/// drawing, built from frontend/src/miniapps/pet.ts (`pnpm build:app-pet`).
const DRAW_PET: &str = include_str!("orien-pet.js");

/// `window.orien.pet`, for apps with the "pet" permission.
const PET: &str = r#"    /** The person's own Oriens, as they look. What an Orien remembers and
     *  what they say to each other never reach an app. */
    pet: Object.freeze({
      /** { signedIn, pet, pets }: `pet` is the one in Messages, or null, and
       *  `pets` all of them, that one first. Each is { id, name, seed, stage,
       *  evo, outfit }. */
      get() { return ask({ pet: true }); },
      /** Puts one in an element, moving: { update, hop, eat, remove }.
       *  Options: size (160), mood ("happy", "hungry", "asleep"), view
       *  ("whole", "face"), label. */
      show(element, pet, options) { return OrienPet.show(element, pet, options); },
      /** A still picture of one, as a canvas, for a game: the same options. */
      canvas(pet, options) { return OrienPet.canvas(pet, options); },
    }),"#;

/// Windows and Linux: when the app's page leaves full screen, or Esc is
/// pressed while nothing in it is full screen, the window leaves it too (see
/// `leave_full_screen`).
const FULL_SCREEN_OFF: &str = r#"  (() => {
    const off = () => { if (!document.fullscreenElement) fetch("/__orien/full-screen-off", { method: "POST" }).catch(() => {}); };
    document.addEventListener("fullscreenchange", off);
    document.addEventListener("webkitfullscreenchange", off);
    window.addEventListener("keydown", (e) => { if (e.key === "Escape") setTimeout(off, 50); }, true);
  })();"#;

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

// Also check resolved paths: a development folder can contain symlinks.
fn app_asset(root: &Path, relative: &str) -> Option<PathBuf> {
    let root = root.canonicalize().ok()?;
    let path = root.join(relative).canonicalize().ok()?;
    (path.starts_with(root) && path.is_file()).then_some(path)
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
    let Some(file) = app_asset(&files, &rest) else { return missing() };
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
            let parent = folder_parent(app, id);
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

/// The wallets that approve app versions for Orien: the founder's main
/// wallet. Approving on the dashboard asks it to sign, as a website asks it
/// to sign in, so the key is the wallet's own, backed up by its recovery
/// phrase. Only a version one of these signed is installed or updated, so
/// an app this wallet runs was approved by Orien, whatever the server says.
pub(crate) const APP_SIGNERS: &[&str] = &["be5b7cc81cbe475fe002bee2597c30b0ae4f030434e93f12ade7f1a266c6258b"];

/// Where approvals are signed: Orien's dashboard, on its private network.
/// The browser reports the page's address, so no other website can sign
/// one, even with the founder's wallet.
pub(crate) const APPROVED_ON: &[&str] = &["https://cyphers-vps.yakalo-lizard.ts.net:8448"];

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
        if wallet_too_old(listed["minWallet"].as_str()) {
            return Err(UPDATE_TO_ADD.into());
        }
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

fn save_order(apps: &Path, order: &Order) {
    let _ = std::fs::create_dir_all(apps);
    let _ = std::fs::write(order_file(apps), serde_json::to_string(order).unwrap_or_default());
}

fn sync_payload(apps: &Path) -> (serde_json::Value, serde_json::Value) {
    let mut mine = lines(apps);
    // Apps kept here from before, without a line yet.
    if let Ok(entries) = std::fs::read_dir(apps) {
        for entry in entries.flatten() {
            let id = entry.file_name().to_string_lossy().to_string();
            let kept = entry.path().join("kept.json");
            if clean_id(&id).is_some() && !mine.contains_key(&id) && kept.exists() && !is_dev(apps, &id) {
                let when = std::fs::metadata(&kept).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(1);
                mine.insert(id, serde_json::json!({ "added": true, "changed": when }));
            }
        }
    }
    let sent: Vec<serde_json::Value> = mine.iter().map(|(id, l)| serde_json::json!({ "id": id, "added": l["added"], "changed": l["changed"] })).collect();
    // The order goes along once it has been arranged here.
    let here_order = order(apps);
    let sent_order = if here_order.changed > 0 { serde_json::to_value(&here_order).unwrap_or_default() } else { serde_json::Value::Null };
    (serde_json::Value::Array(sent), sent_order)
}
