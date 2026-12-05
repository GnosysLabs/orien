//! The exchange chooser's list: outside exchanges that trade ORN, offered
//! beside Orien Exchange when Exchange is clicked. Orien publishes the list
//! at orien.network/exchanges.json, signed by the founder's wallet on the
//! dashboard, exactly as app versions are approved. Only a list that
//! signature covers is shown, so a server that's taken over can't add an
//! exchange or change where one of its buttons goes. Anything not right
//! (no list, no signature, an old or expired one) and the wallet opens
//! Orien Exchange as it always has.
//!
//! The served file: `{ "list": "<the list's JSON text>", "signer", "signature" }`,
//! the signature a sign-in proof from the dashboard over the one-time value
//! `orien-exchanges/1 <BLAKE3 of the list's text>`. The list:
//! `{ "v": 1, "expires", "exchanges": [{ id, name, about, logo, logoHash,
//! pairs: [{ pair, url }] }] }`. Orien Exchange itself isn't in it: the
//! wallet always shows it first.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

const SOURCE: &str = "https://orien.network/exchanges.json";
/// Logos come from Orien's own site only.
const LOGOS_FROM: &str = "https://orien.network/";
const MOST_LOGO: u64 = 512 * 1024;
const MOST_ABOUT: usize = 80;
const MOST_EXCHANGES: usize = 12;
const MOST_PAIRS: usize = 8;
/// How far ahead a list may run out: about a year.
const MOST_LIFE: u64 = 400 * 86_400;
/// How long a fetched answer is used before asking again: a list for ten
/// minutes, no list for one, so a newly signed list shows within a minute.
const FRESH: Duration = Duration::from_secs(10 * 60);
const FRESH_EMPTY: Duration = Duration::from_secs(60);

/// What the chooser shows for one exchange.
#[derive(Clone, Serialize)]
pub struct Exchange {
    id: String,
    name: String,
    about: String,
    /// The logo as a data: address, checked against the signed hash.
    logo: String,
    pairs: Vec<Pair>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Pair {
    pair: String,
    url: String,
}

#[derive(Deserialize)]
struct Served {
    list: String,
    signer: Option<String>,
    signature: Option<String>,
}

#[derive(Deserialize)]
struct List {
    v: u32,
    expires: u64,
    #[serde(default)]
    exchanges: Vec<Listed>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    id: String,
    name: String,
    about: String,
    logo: String,
    logo_hash: String,
    pairs: Vec<Pair>,
}

static KEPT: Mutex<Option<(Instant, Vec<Exchange>)>> = Mutex::new(None);

/// The one-time value the founder's wallet signs for a list.
fn nonce(list: &str) -> String {
    format!("orien-exchanges/1 {}", blake3::hash(list.as_bytes()).to_hex())
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The signing time of a list, if Orien's wallet signed it on the dashboard.
fn signed_at(list: &str, signer: Option<&str>, signature: Option<&str>) -> Option<u64> {
    signed_by(list, signer, signature, crate::miniapps::APP_SIGNERS)
}

fn signed_by(list: &str, signer: Option<&str>, signature: Option<&str>, signers: &[&str]) -> Option<u64> {
    let (signer, signature) = (signer?, signature?);
    if !signers.iter().any(|k| k.eq_ignore_ascii_case(signer)) {
        return None;
    }
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(signature.trim_end_matches('=')).ok()?;
    let proof = borsh::from_slice::<orien_crypto::signin::Proof>(&bytes).ok()?;
    let origin = crate::miniapps::APPROVED_ON.iter().find(|o| **o == proof.message.origin)?;
    let wallet = orien_crypto::signin::verify(&proof, origin, &nonce(list), proof.message.issued).ok()?;
    wallet.to_string().eq_ignore_ascii_case(signer).then_some(proof.message.issued)
}

/// A pair's trading page: https, a host, nothing odd.
fn good_url(url: &str) -> bool {
    url.len() <= 512
        && url.strip_prefix("https://").is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
        && !url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '@' || c == '\\')
}

fn plain(text: &str, most: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= most && !text.chars().any(char::is_control)
}

/// The list's exchanges, checked one by one (logos fetched separately).
fn checked(list: &str, signed: u64, now: u64) -> Option<Vec<Listed>> {
    let list: List = serde_json::from_str(list).ok()?;
    if list.v != 1 || list.expires <= now || list.expires > signed + MOST_LIFE {
        return None;
    }
    let good = |e: &Listed| {
        e.id.len() <= 40
            && !e.id.is_empty()
            && e.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            && e.id != "orien"
            && plain(&e.name, 40)
            && plain(&e.about, MOST_ABOUT)
            && e.logo.starts_with(LOGOS_FROM)
            && good_url(&e.logo)
            && e.logo_hash.len() == 64
            && e.logo_hash.chars().all(|c| c.is_ascii_hexdigit())
            && !e.pairs.is_empty()
            && e.pairs.len() <= MOST_PAIRS
            && e.pairs.iter().all(|p| plain(&p.pair, 20) && good_url(&p.url))
    };
    Some(list.exchanges.into_iter().take(MOST_EXCHANGES).filter(good).collect())
}

/// The image type of a logo, from its first bytes: PNG, JPEG or WebP only.
fn image_kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(5))
        .redirects(0)
        .user_agent(concat!("orien-wallet/", env!("CARGO_PKG_VERSION")))
        .build()
}

fn logo(agent: &ureq::Agent, url: &str, hash: &str) -> Option<String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    agent.get(url).call().ok()?.into_reader().take(MOST_LOGO + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MOST_LOGO || !blake3::hash(&bytes).to_hex().as_str().eq_ignore_ascii_case(hash) {
        return None;
    }
    let kind = image_kind(&bytes)?;
    Some(format!("data:{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)))
}

/// The newest signing time this wallet has accepted: an older list (one an
/// exchange was since taken off) is never taken back.
fn seen_file(dir: &Path) -> PathBuf {
    dir.join("exchanges-seen")
}

/// Test copies only (never in a released build): a list kept in the app's
/// folder as `exchanges-test.json`, already in the chooser's own shape,
/// so the chooser can be tried before Orien signs a real list.
#[cfg(debug_assertions)]
fn test_list(dir: &Path) -> Option<Vec<Exchange>> {
    #[derive(Deserialize)]
    struct Test {
        id: String,
        name: String,
        about: String,
        logo: String,
        pairs: Vec<Pair>,
    }
    let tests: Vec<Test> = serde_json::from_slice(&std::fs::read(dir.join("exchanges-test.json")).ok()?).ok()?;
    Some(tests.into_iter().map(|t| Exchange { id: t.id, name: t.name, about: t.about, logo: t.logo, pairs: t.pairs }).collect())
}

fn fetch(dir: &Path) -> Vec<Exchange> {
    #[cfg(debug_assertions)]
    if let Some(tests) = test_list(dir) {
        return tests;
    }
    let agent = agent();
    let Ok(response) = agent.get(SOURCE).call() else { return Vec::new() };
    let Ok(served) = response.into_json::<Served>() else { return Vec::new() };
    let Some(signed) = signed_at(&served.list, served.signer.as_deref(), served.signature.as_deref()) else { return Vec::new() };
    let seen = std::fs::read_to_string(seen_file(dir)).ok().and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(0);
    if signed < seen {
        return Vec::new();
    }
    let Some(listed) = checked(&served.list, signed, now()) else { return Vec::new() };
    if signed > seen {
        let _ = std::fs::write(seen_file(dir), signed.to_string());
    }
    listed
        .into_iter()
        .filter_map(|e| {
            let logo = logo(&agent, &e.logo, &e.logo_hash)?;
            Some(Exchange { id: e.id, name: e.name.trim().into(), about: e.about.trim().into(), logo, pairs: e.pairs })
        })
        .collect()
}

/// The outside exchanges to offer beside Orien Exchange: empty when there's
/// no good list, and the wallet then opens Orien Exchange straight away.
#[tauri::command]
pub async fn exchanges_list(app: AppHandle) -> Result<Vec<Exchange>, String> {
    // Test copies only: show the list as empty, to see what that looks like.
    if cfg!(debug_assertions) && std::env::var_os("ORIEN_NO_EXCHANGES").is_some() {
        return Ok(Vec::new());
    }
    if let Some((at, kept)) = KEPT.lock().map_err(|e| e.to_string())?.as_ref() {
        if at.elapsed() < if kept.is_empty() { FRESH_EMPTY } else { FRESH } {
            return Ok(kept.clone());
        }
    }
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let found = tauri::async_runtime::spawn_blocking(move || fetch(&dir)).await.map_err(|e| e.to_string())?;
    *KEPT.lock().map_err(|e| e.to_string())? = Some((Instant::now(), found.clone()));
    Ok(found)
}

/// Opens an exchange's trading page (its first pair's, as the list orders
/// them), looked up here rather than taken from the page, so only an
/// address Orien signed is ever opened.
#[tauri::command]
pub fn exchange_open(app: AppHandle, id: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let url = KEPT
        .lock()
        .map_err(|e| e.to_string())?
        .as_ref()
        .and_then(|(_, kept)| kept.iter().find(|e| e.id == id)?.pairs.first().map(|p| p.url.clone()))
        .ok_or("That exchange isn't offered right now.")?;
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOUNDER: u8 = 7;

    fn list(expires: u64, url: &str) -> String {
        format!(
            r#"{{"v":1,"expires":{expires},"exchanges":[{{"id":"noirtrade","name":"NoirTrade","about":"A spot exchange.","logo":"https://orien.network/exchanges/noirtrade.png","logoHash":"{}","pairs":[{{"pair":"ORN/USDT","url":"{url}"}}]}}]}}"#,
            "ab".repeat(32)
        )
    }

    #[test]
    fn lists_are_checked() {
        let now = 1_800_000_000;
        assert_eq!(checked(&list(now + 86_400, "https://noir.example/trade/ORN_USDT"), now, now).unwrap().len(), 1);
        // Expired, too far ahead, or a pair going somewhere odd: left out.
        assert!(checked(&list(now - 1, "https://noir.example/x"), now - 10, now).is_none());
        assert!(checked(&list(now + MOST_LIFE + 10, "https://noir.example/x"), now, now).is_none());
        assert!(checked(&list(now + 10, "http://noir.example/x"), now, now).unwrap().is_empty());
        assert!(checked(&list(now + 10, "https://user@noir.example/x"), now, now).unwrap().is_empty());
        assert!(checked(&list(now + 10, "javascript:alert(1)"), now, now).unwrap().is_empty());
    }

    /// A stand-in wallet's sign-in proof, as the dashboard gets it from the extension.
    fn approval(seed: u8, origin: &str, nonce: &str, issued: u64) -> (String, String) {
        use orien_crypto::keytree::KeyTree;
        use orien_crypto::signin::{BINDING_SPARE, Message, SPARE_HEIGHT, SignInKey, address, key_message};
        use orien_crypto::{Kdf, prf};
        let seed = [seed; 32];
        let first_key = orien_crypto::ots::SecretKey::from_seed(prf(&seed, Kdf::WalletKey, 0)).commitment();
        let spares = KeyTree::generate(prf(&seed, Kdf::WalletSpare, 0), SPARE_HEIGHT);
        let key = SignInKey::from_wallet_seed(&seed);
        let wallet = address(&first_key, &spares.root());
        let message = Message { origin: origin.into(), address: wallet, nonce: nonce.into(), issued, expires: issued + 300 };
        let binding = spares.sign_with_leaf(BINDING_SPARE, key_message(&key.top()).as_bytes());
        let proof = key.sign(3, 0, message, binding, first_key);
        (wallet.to_string(), base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(borsh::to_vec(&proof).unwrap()))
    }

    #[test]
    fn only_orien_signatures_count() {
        let text = list(1_900_000_000, "https://noir.example/x");
        let issued = 1_800_000_000;
        let dashboard = crate::miniapps::APPROVED_ON[0];
        let (wallet, proof) = approval(FOUNDER, dashboard, &nonce(&text), issued);
        // Signed by a wallet on the list, on the dashboard: good, dated when signed.
        assert_eq!(signed_by(&text, Some(&wallet), Some(&proof), &[wallet.as_str()]), Some(issued));
        // Any other wallet, even with a good proof: refused.
        assert_eq!(signed_at(&text, Some(&wallet), Some(&proof)), None);
        // A changed list (a different trading page): refused.
        let changed = list(1_900_000_000, "https://evil.example/x");
        assert_eq!(signed_by(&changed, Some(&wallet), Some(&proof), &[wallet.as_str()]), None);
        // Signed anywhere but the dashboard: refused.
        let (_, elsewhere) = approval(FOUNDER, "https://example.com", &nonce(&text), issued);
        assert_eq!(signed_by(&text, Some(&wallet), Some(&elsewhere), &[wallet.as_str()]), None);
        // Not signed at all.
        assert_eq!(signed_at(&text, None, None), None);
    }

    #[test]
    fn logos_are_images() {
        assert_eq!(image_kind(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(image_kind(b"<svg onload=x>"), None);
    }
}

