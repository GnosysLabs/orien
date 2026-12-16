//! macOS can deliver Opened before the wallet has finished unlocking.
//! Keep one short-lived link until the main window can consume it. Never
//! broadcast pairing secrets to mini apps or put a URL in evaluated code.
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, Url};

static PENDING: Mutex<Option<(Instant, Url)>> = Mutex::new(None);

fn wallet_link(url: &Url) -> bool {
    url.as_str().len() <= 4096
        && url.scheme() == "orienwallet"
        && url.host_str() == Some("wc")
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && matches!(url.path(), "" | "/")
        && url.fragment().is_none()
}

pub fn opened(app: &AppHandle, urls: Vec<Url>) {
    let Some(url) = urls.into_iter().find(wallet_link) else {
        return;
    };
    *PENDING.lock().unwrap() = Some((Instant::now(), url));
    crate::device::show(app);
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.eval("window.dispatchEvent(new Event('orien-wallet-link'))");
    }
}

// Registered through apps::wallet_only. Pairing and approval still use the
// same validation and user actions as a link pasted into WalletConnect.
#[tauri::command]
pub fn take_wallet_link() -> Option<String> {
    let (received, url) = PENDING.lock().unwrap().take()?;
    (received.elapsed() < Duration::from_secs(300)).then(|| url.to_string())
}
