//! The browser extensions (Safari, Chrome and Firefox) hold no wallet. They
//! ask this app, over a connection only this computer can make, for the
//! wallet's address and balance, and ask it to send. Wallet 1.x answered the
//! same questions on the same port, so the extensions that people already
//! have keep working unchanged.
//!
//! Every payment is approved here, as it is in the window: the system's own
//! Touch ID or password prompt, bound to the exact order. Nothing the
//! extension sends can skip it, and no key ever leaves this app.

use crate::{contacts, device, messages::Network, money, payments, profile::{GENESIS, Profile}, sitesignin};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::AppHandle;

/// Where the extensions find the app: this computer only. (Only a test copy
/// sets ORIEN_EXTENSION_PORT, to run beside a wallet that already has it.)
pub fn port() -> u16 {
    std::env::var("ORIEN_EXTENSION_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(47_211)
}

/// The Chrome extension, by its ID: the only web origin let in. Safari's
/// extension asks from the app's own process, with no origin at all.
/// The first is the Chrome Web Store's; the second the copy loaded by hand
/// while testing (its fixed key is in chrome/manifest.json).
const CHROME: &[&str] = &["chrome-extension://oogifphigefggbdlcomcohbjfbgomcmn", "chrome-extension://igcefhfeknmnoongmblfhmgclmbikioe"];

/// The balance and most that can be sent, as the app last saw them.
struct Seen {
    address: String,
    balance: Option<String>,
    most: Option<String>,
    at: Instant,
}
static WALLET: Mutex<Option<Seen>> = Mutex::new(None);
static REFRESHING: AtomicBool = AtomicBool::new(false);

/// Whether a payment or sign-in is under way, and when one last started or
/// ended. The extension asks, to tell a slow answer from a question the
/// browser lost on the way (Safari sometimes drops one), which it asks again.
static SIGNING: Mutex<(bool, Option<Instant>)> = Mutex::new((false, None));

pub(crate) fn confirming() -> bool {
    let (running, when) = *SIGNING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    running || when.is_some_and(|when| when.elapsed() < Duration::from_secs(5))
}

/// Marks a payment or sign-in as under way until dropped.
pub(crate) struct Signing;
impl Signing {
    pub(crate) fn start() -> Self {
        *SIGNING.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = (true, Some(Instant::now()));
        Signing
    }
}
impl Drop for Signing {
    fn drop(&mut self) {
        *SIGNING.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = (false, Some(Instant::now()));
    }
}

/// Keeps what the extension shows current, as the window refreshes.
pub fn share(address: &str, balance: Option<String>, most: Option<String>) {
    *WALLET.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Seen { address: address.to_string(), balance, most, at: Instant::now() });
}

/// Whether this copy answers. A preview or development copy never does:
/// those must never take the real wallet's place.
pub fn listens(app: &AppHandle) -> bool {
    !tauri::is_dev() && app.config().identifier == "network.orien.wallet"
}

/// Answers the extension, and the AI apps the person connected (`ai`), for
/// as long as the app runs.
pub fn serve(app: AppHandle) {
    if !listens(&app) {
        return;
    }
    std::thread::spawn(move || {
        let Ok(listener) = std::net::TcpListener::bind(("127.0.0.1", port())) else { return };
        for stream in listener.incoming().flatten() {
            let app = app.clone();
            std::thread::spawn(move || answer(&app, stream));
        }
    });
}

/// What was asked: by the extension, or by an AI app (its name and key).
struct Asked {
    path: String,
    body: Vec<u8>,
    ai: Option<(String, String)>,
}

/// One question, or None if it comes from neither.
fn read(stream: &mut TcpStream) -> Option<Asked> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let mut data = Vec::new();
    let mut buffer = [0u8; 4096];
    let head_end = loop {
        let read = stream.read(&mut buffer).ok().filter(|&n| n > 0)?;
        data.extend_from_slice(&buffer[..read]);
        if let Some(at) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        if data.len() > 16 * 1024 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&data[..head_end]).to_string();
    let lines: Vec<&str> = head.split("\r\n").collect();
    let header = |name: &str| {
        lines.iter().find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().to_string()))
    };
    let mut parts = lines.first()?.split(' ');
    let (method, path) = (parts.next()?, parts.next()?.to_string());
    let path = format!("{method} {path}");
    // An AI app says which it is and shows its key (`ai::answer` checks it).
    // It is a program on this computer, never a web page: one that names an
    // origin is refused.
    let ai = if path == "POST /ai" { Some((header("X-Orien-AI")?, header("X-Orien-AI-Key")?)) } else { None };
    // Otherwise only the extensions: they say so, and a web page can neither
    // add that header to another site nor hide where it comes from. Chrome's
    // comes from its own extension origin, Safari's from none.
    let origin_ok = header("Origin").is_none_or(|origin| ai.is_none() && CHROME.contains(&origin.as_str()));
    if (ai.is_none() && header("X-Orien-Extension").as_deref() != Some("1")) || !origin_ok {
        return None;
    }
    let most = if ai.is_some() { 1024 * 1024 } else { 64 * 1024 };
    let length: usize = header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0).min(most);
    let mut body = data[head_end..].to_vec();
    while body.len() < length {
        let read = stream.read(&mut buffer).ok().filter(|&n| n > 0)?;
        body.extend_from_slice(&buffer[..read]);
    }
    Some(Asked { path, body, ai })
}

fn problem(error: impl std::fmt::Display) -> Value {
    json!({ "problem": error.to_string() })
}

fn answer(app: &AppHandle, mut stream: TcpStream) {
    let (status, body) = match read(&mut stream) {
        None => ("403 Forbidden", json!({})),
        Some(Asked { body, ai: Some((by, key)), .. }) => ("200 OK", crate::ai::answer(app, &by, &key, &serde_json::from_slice(&body).unwrap_or_default())),
        Some(Asked { path: asked, body, ai: None }) => {
            let body: Value = serde_json::from_slice(&body).unwrap_or_default();
            let text = |key: &str| body.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
            let reply = match asked.as_str() {
                "GET /wallet" => wallet(app),
                "GET /people" => people(app),
                "POST /search" => search(app, &text("text")),
                "POST /profiles" => {
                    let addresses: Vec<String> = body.get("addresses").and_then(|a| a.as_array()).map_or_else(Vec::new, |a| {
                        a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()
                    });
                    profiles(app, &addresses)
                }
                "POST /image" => json!({ "url": image(app, &text("name")) }),
                "POST /signin" => match sign_in(app) {
                    Ok(pass) => json!({ "pass": pass }),
                    Err(error) => problem(error),
                },
                "POST /signin-site" => {
                    if body.get("approved").and_then(|a| a.as_bool()) == Some(true) {
                        let password = Some(text("password")).filter(|p| !p.is_empty());
                        sitesignin::approved(app, text("origin"), text("nonce"), password).unwrap_or_else(problem)
                    } else {
                        // The person approves in the extension's own window;
                        // this app has no second window for it.
                        problem("Approve this sign-in in the extension's window.")
                    }
                }
                "GET /wallets" => wallets(app),
                "POST /use-wallet" => problem("Switch wallets in Orien Wallet."),
                "GET /activity" => recent(app),
                "POST /open-app" => {
                    device::show(app);
                    json!({ "ok": true })
                }
                "POST /quote" => quote(&text("amount")),
                "POST /send" => send(app, text("to"), text("amount")).unwrap_or_else(problem),
                _ => json!({ "404": true }),
            };
            if reply.get("404").is_some() { ("404 Not Found", json!({})) } else { ("200 OK", reply) }
        }
    };
    let body = body.to_string();
    let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
}

/// The wallet the window shows (or, with the window locked, the default
/// one), as a profile.
pub(crate) fn current(app: &AppHandle) -> Option<Profile> {
    let root = device::root(app).ok()?;
    let owner = crate::session(app).payment_owner.clone();
    Profile::open(&root, owner.as_deref()).or_else(|_| Profile::open(&root, None)).ok()
}

/// Reads the balance again, off the thread that asked.
fn refresh(app: &AppHandle) {
    if REFRESHING.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(profile) = current(&app) {
            let status = profile.client().account(&profile.address, profile.next());
            if let Some(balance) = status.spendable {
                let most = money::show(money::most(&profile.genesis.fee, balance).into());
                share(&profile.address.to_string(), Some(money::show(balance)), Some(most));
            }
        }
        REFRESHING.store(false, Ordering::Release);
    });
}

/// The wallet as the extension shows it. Payments are approved by the
/// system's own prompt here: "touch" on a Mac, "none" elsewhere (the prompt
/// still appears, here, not in the browser).
fn wallet(app: &AppHandle) -> Value {
    let Some(profile) = current(app) else { return json!({ "confirming": confirming() }) };
    let address = profile.address.to_string();
    let mut seen = json!({ "address": address });
    let kept = {
        let held = WALLET.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        held.as_ref().filter(|s| s.address == address).map(|s| (s.balance.clone(), s.most.clone(), s.at.elapsed() > Duration::from_secs(60)))
    };
    match kept {
        Some((balance, most, stale)) => {
            seen["balance"] = balance.into();
            seen["most"] = most.into();
            if stale {
                refresh(app);
            }
        }
        None => refresh(app),
    }
    if let Some(own) = profile.wallets.iter().find(|w| w.address == address) {
        seen["name"] = own.name.clone().into();
        if let Some(icon) = &own.icon {
            seen["icon"] = icon.clone().into();
        }
    }
    seen["approve"] = if cfg!(target_os = "macos") { "touch" } else { "none" }.into();
    // The theme chosen in the app, so the extension looks the same.
    let theme = std::fs::read(profile.root.join("prefs.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|prefs| prefs["theme"]["value"].as_str().map(str::to_string))
        .unwrap_or_default();
    seen["theme"] = theme.into();
    seen["signed_in"] = Network::new(app).is_ok_and(|network| network.signed_in()).into();
    seen["confirming"] = confirming().into();
    seen
}

/// What Send shows while an amount is typed.
fn quote(amount: &str) -> Value {
    let units = WALLET
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .and_then(|s| s.balance.clone())
        .and_then(|text| orien_ledger::parse_coins(&text.replace(',', "")).ok())
        .map(i128::from);
    serde_json::to_value(money::quote(&money::fees(GENESIS), units, amount)).unwrap_or_default()
}

/// Sends, as the window's Send does: the order is read from the network,
/// reviewed against it, and approved with the system's own prompt. The
/// extension supplies only who and how much.
fn send(app: &AppHandle, to: String, amount: String) -> Result<Value, String> {
    let _signing = Signing::start();
    let (generation, owner) = {
        let state = crate::session(app);
        if !state.open {
            return Err("Unlock Orien Wallet first, then send from here.".into());
        }
        (state.generation, state.payment_owner.clone().ok_or("Open Orien Wallet's window first, then send from here.")?)
    };
    let profile = payments::current(app, generation, &owner)?;
    let to = to.split_whitespace().collect::<String>();
    let units = money::read(&amount)?;
    let fee = profile.genesis.fee.on(&orien_ledger::Kind::Payment, units);
    let status = profile.client().account(&profile.address, profile.next());
    let balance = status.spendable.map(money::show).ok_or("Could not read this wallet's balance. Try again.")?;
    let review = serde_json::from_value(json!({
        "to": to,
        "amount": money::show(units.into()),
        "fee": money::show(fee.into()),
        "sequence": status.seq.to_string(),
        "balance": balance,
        "resume": null,
    }))
    .map_err(|_| "Could not read that payment.".to_string())?;
    let receipt = payments::submit(app.clone(), generation, owner, review)?;
    refresh(app);
    let sent = serde_json::to_value(receipt).map_err(|error| error.to_string())?;
    Ok(json!({
        "to": sent["to"],
        "amount_text": sent["amount"],
        "fee_text": sent["fee"],
        "total": sent["total"],
        "seconds": sent["seconds"],
    }))
}

/// Who can be sent to by name, as the app's own Send suggests: contacts,
/// and this person's other wallets with their icons.
fn people(app: &AppHandle) -> Value {
    let (Ok(root), Some(profile)) = (device::root(app), current(app)) else { return json!({}) };
    let contacts: Vec<_> = contacts::list(&root)
        .into_iter()
        // Orien addresses only: the extension sends ORN, and a saved Solana
        // address isn't somewhere ORN can go.
        .filter(|c| contacts::is_orien(&c.address))
        .map(|c| json!({ "name": c.name, "address": c.address }))
        .collect();
    let own = profile.address.to_string();
    let wallets: Vec<_> = profile
        .wallets
        .iter()
        .filter(|w| w.address != own)
        .map(|w| json!({ "name": w.name, "address": w.address, "icon": w.icon }))
        .collect();
    json!({ "contacts": contacts, "wallets": wallets })
}

/// Every wallet the app knows, with which is open now.
fn wallets(app: &AppHandle) -> Value {
    let Some(profile) = current(app) else { return json!([]) };
    let own = profile.address.to_string();
    Value::Array(
        profile
            .wallets
            .iter()
            .map(|w| json!({ "name": w.name, "address": w.address, "icon": w.icon, "current": w.address == own }))
            .collect(),
    )
}

/// The three latest payments, for the extension's home.
fn recent(app: &AppHandle) -> Value {
    current(app).and_then(|profile| profile.snapshot(false).ok()).map_or_else(|| json!([]), |snapshot| snapshot.recent(3))
}

/// Network accounts by name, for the recipient box. Null when unreachable.
fn search(app: &AppHandle, text: &str) -> Value {
    let Ok(network) = Network::new(app) else { return Value::Null };
    network
        .request("GET", "profiles")
        .query("q", text.trim())
        .call()
        .ok()
        .and_then(|answer| answer.into_json::<Value>().ok())
        .map_or(Value::Null, |body| body["profiles"].clone())
}

/// Name and picture for the Orien addresses an account has proven.
fn profiles(app: &AppHandle, addresses: &[String]) -> Value {
    let addresses: Vec<String> = addresses.iter().map(|a| a.trim().to_lowercase()).filter(|a| contacts::is_orien(a)).take(100).collect();
    if addresses.is_empty() {
        return json!({});
    }
    let Ok(network) = Network::new(app) else { return Value::Null };
    network
        .request("POST", "wallets/lookup")
        .send_json(json!({ "addresses": addresses }))
        .ok()
        .and_then(|answer| answer.into_json::<Value>().ok())
        .map_or(Value::Null, |body| body["profiles"].clone())
}

/// A Network picture by name as a data: URL, kept on disk after the first
/// fetch (a new picture always has a new name, so a kept one never goes
/// stale). None for a name that isn't a picture's or can't be fetched.
fn image(app: &AppHandle, name: &str) -> Option<String> {
    use base64::Engine;
    if name.is_empty() || name.len() > 100 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_') || name.starts_with('.') {
        return None;
    }
    let kept = device::root(app).ok()?.join("pictures");
    let file = kept.join(name);
    let bytes = match std::fs::read(&file) {
        Ok(bytes) => bytes,
        Err(_) => {
            let response = Network::new(app).ok()?.request("GET", &format!("images/{name}")).call().ok()?;
            let mut bytes = Vec::new();
            response.into_reader().take(9 * 1024 * 1024).read_to_end(&mut bytes).ok()?;
            let _ = std::fs::create_dir_all(&kept);
            let _ = std::fs::write(&file, &bytes);
            bytes
        }
    };
    let kind = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) { "image/png" } else if bytes.starts_with(b"RIFF") { "image/webp" } else if bytes.starts_with(b"GIF8") { "image/gif" } else { "image/jpeg" };
    Some(format!("data:{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)))
}

/// Sign in with Orien Wallet on orien.network: the click on the page is the
/// approval (no money moves), for a single-use pass that signs the browser
/// in to this app's Orien Network account. No wallet keys are used.
fn sign_in(app: &AppHandle) -> Result<String, String> {
    const FIRST: &str = "Sign in to Orien Network in Orien Wallet first.";
    let _signing = Signing::start();
    let network = Network::new(app)?;
    if !network.signed_in() {
        return Err(FIRST.into());
    }
    let answer = crate::messages::decode(network.request("POST", "oidc/pass").send_json(json!({})), true).map_err(|reason| if reason == "signed-out" { FIRST.to_string() } else { reason.to_string() })?;
    answer["pass"].as_str().filter(|p| p.starts_with("ornp_")).map(str::to_string).ok_or_else(|| "Orien Network gave no sign-in pass.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn asked(request: &str) -> Option<Asked> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        client.write_all(request.as_bytes()).unwrap();
        client.shutdown(std::net::Shutdown::Write).unwrap();
        read(&mut listener.accept().unwrap().0)
    }

    /// An AI app shows its name and key, and never comes from a web page. The
    /// extension's own header opens nothing for it, nor its key the rest.
    #[test]
    fn only_the_extension_and_ai_apps_are_answered() {
        let ai = asked("POST /ai HTTP/1.1\r\nX-Orien-AI: claude\r\nx-orien-ai-key: ab12\r\nContent-Length: 2\r\n\r\n{}").unwrap();
        assert_eq!((ai.ai, ai.body), (Some(("claude".into(), "ab12".into())), b"{}".to_vec()));
        for refused in [
            "POST /ai HTTP/1.1\r\nX-Orien-AI: claude\r\n\r\n",
            "POST /ai HTTP/1.1\r\nX-Orien-Extension: 1\r\n\r\n",
            "POST /ai HTTP/1.1\r\nX-Orien-AI: claude\r\nX-Orien-AI-Key: ab12\r\nOrigin: https://example.com\r\n\r\n",
            &format!("POST /ai HTTP/1.1\r\nX-Orien-AI: claude\r\nX-Orien-AI-Key: ab12\r\nOrigin: {}\r\n\r\n", CHROME[0]),
            "GET /wallet HTTP/1.1\r\nX-Orien-AI: claude\r\nX-Orien-AI-Key: ab12\r\n\r\n",
            "GET /wallet HTTP/1.1\r\nX-Orien-Extension: 1\r\nOrigin: https://example.com\r\n\r\n",
            "GET /wallet HTTP/1.1\r\n\r\n",
        ] {
            assert!(asked(refused).is_none(), "{refused}");
        }
        let extension = asked("GET /wallet HTTP/1.1\r\nX-Orien-Extension: 1\r\n\r\n").unwrap();
        assert_eq!((extension.path.as_str(), extension.ai), ("GET /wallet", None));
    }
}
