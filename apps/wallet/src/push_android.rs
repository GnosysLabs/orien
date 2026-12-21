//! Android notifications when ORN arrives, even with the app closed: the
//! same as iPhones (push.rs), with Firebase in Apple's place. The app's
//! Kotlin (Push.kt) gets this phone's token from Firebase; this hands it to
//! the Market server with the addresses of the wallets in the app, and the
//! server asks Firebase to tell the phone.

use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::AppHandle;

/// The app, to find the wallets' folder.
static APP: OnceLock<AppHandle> = OnceLock::new();
/// What the server was last told, so it is only told again on a change.
static TOLD: Mutex<Option<(String, Vec<String>, bool, Vec<String>)>> = Mutex::new(None);

/// Asks to show notifications and for this phone's token, then tells the
/// server once Firebase has given it (it takes a moment).
pub fn start(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let _ = crate::java::with("network.orien.wallet.Push", |env, class| env.call_static_method(class, "start", "()V", &[]).map(|_| ()));
    std::thread::spawn(|| {
        for _ in 0..60 {
            if token().is_some() {
                sync();
                return;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

/// This phone's Firebase token, once given; none in a build without Firebase.
fn token() -> Option<String> {
    crate::java::with("network.orien.wallet.Push", |env, class| {
        let value = env.call_static_method(class, "token", "()Ljava/lang/String;", &[])?.l()?;
        let text: String = env.get_string(&value.into())?.into();
        Ok(text)
    })
    .ok()
    .filter(|token| !token.is_empty())
}

/// Tells the server which wallets this phone wants to hear about, if they
/// (or the token) changed since it was last told. Runs off the main thread.
/// A refused or failed sign-up (no network, or a server not ready for it)
/// is tried again in a minute, then five, then fifteen, rather than waiting
/// for the app to be opened again.
pub fn sync() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static RETRYING: AtomicBool = AtomicBool::new(false);
    if tell() || RETRYING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        for minutes in [1, 5, 15] {
            std::thread::sleep(Duration::from_secs(minutes * 60));
            if tell() {
                break;
            }
        }
        RETRYING.store(false, Ordering::SeqCst);
    });
}

/// One sign-up with the server; false if it was needed and failed.
fn tell() -> bool {
    let Some(token) = token() else { return true };
    let Some(dir) = APP.get().and_then(|app| crate::folder(app).ok()) else { return true };
    let mut addresses: Vec<String> = crate::known_wallets(&dir)
        .into_iter()
        .filter_map(|w| orien_net::keys::Wallet::peek(&w.path).ok().map(|(address, _)| address.to_string()))
        .collect();
    addresses.sort();
    addresses.dedup();
    addresses.truncate(50);
    // Signed in to the Market, the token is tied to the account too, so
    // messages and red envelopes reach this phone; signed out, it's untied.
    let session = crate::board::session(&dir);
    let mute = crate::muted(&dir);
    let now = Some((token.clone(), addresses.clone(), session.is_some(), mute.clone()));
    if *TOLD.lock().unwrap() == now {
        return true;
    }
    // Asked for by name: the server sends staking rewards only to apps that
    // have a switch for them. A server from before them ignores it.
    let staking = !mute.iter().any(|kind| kind == "staking");
    let url = format!("{}/api/market/push/register", crate::board::base());
    let body = serde_json::json!({ "token": token, "platform": "android", "addresses": addresses, "mute": mute, "staking": staking });
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).user_agent("orien-wallet").build();
    let mut request = agent.post(&url);
    if let Some(cookie) = &session {
        request = request.set("Cookie", &format!("orien_market={cookie}"));
    }
    if request.send_json(body).is_err() {
        return false;
    }
    *TOLD.lock().unwrap() = now;
    true
}
