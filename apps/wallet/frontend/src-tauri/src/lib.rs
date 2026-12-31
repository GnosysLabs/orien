//! Orien Wallet 2.0: the desktop app, and the iPhone app built from the same
//! code. Never start the production wallet's services.
#[allow(dead_code)]
#[path = "../../../src/activity.rs"]
mod activity;
// Mini apps run in windows of their own: computers only. Phones get the
// folder helper and the guard alone.
#[cfg_attr(mobile, path = "phone/apps.rs")]
mod apps;
// The shared exchange verifier uses the app catalog’s trusted signers.
#[cfg(desktop)]
use apps as miniapps;
use apps::profile_dir as folder;
#[cfg(desktop)]
mod ai;
// Apps ask to be paid in Rays: computers only, as the apps are.
#[cfg(desktop)]
mod rays_pay;
// And in ORN.
#[cfg(desktop)]
mod orn_pay;
mod alerts;
#[path = "../../../src/draft_media.rs"]
mod draft_media;
#[path = "../../../src/image_export.rs"]
mod image_export;
#[allow(dead_code)]
#[path = "../../../src/approval.rs"]
mod approval;
#[allow(dead_code)]
#[path = "../../../src/biometric.rs"]
mod biometric;
#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "../../../src/keychain.rs"]
mod keychain;
// The browser extension's local bridge: computers only.
#[cfg(desktop)]
mod bridge;
#[path = "../../../src/browser.rs"]
mod browser;
mod chains;
#[path = "../../../src/signin_slots.rs"]
mod signin_slots;
mod community;
#[cfg(desktop)]
mod youtube;
#[cfg(desktop)]
mod nexus_tools;
mod device;
use chains::next_sign_in_key;
mod linking;
#[cfg(all(target_os = "macos", feature = "native-walletconnect"))]
mod mac_wallet_link;
#[cfg(desktop)]
mod login;
#[allow(dead_code)]
#[path = "../../../src/pair.rs"]
mod pair;
mod board {
    use serde_json::Value;
    use std::time::Duration;
    include!("../../../src/miniapps/catalog.rs");

    fn agent() -> ureq::Agent {
        ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(15))
            .user_agent(concat!("orien-wallet/", env!("CARGO_PKG_VERSION")))
            .build()
    }

    pub fn base() -> &'static str {
        "https://orien.network"
    }
}
#[allow(dead_code)]
#[path = "../../../src/contacts.rs"]
mod contacts;
// No Exchange on phones.
#[cfg(desktop)]
#[path = "../../../src/exchanges.rs"]
mod exchanges;
#[cfg(mobile)]
#[path = "phone/exchanges.rs"]
mod exchanges;
mod exchange;
mod exchange_cmd;
mod explorer;
#[cfg(desktop)]
mod firefox;
#[cfg(desktop)]
#[path = "../../../src/large_pages.rs"]
mod large_pages;
#[cfg(feature = "live")]
mod live;
mod messages;
// Mining everywhere but iPhones: Apple doesn't allow it there. The iPhone
// keeps the Mining page for watching rigs, with nothing to start.
#[cfg_attr(target_os = "ios", path = "phone/miner.rs")]
mod miner;
#[cfg(not(target_os = "ios"))]
#[path = "../../../src/mining.rs"]
mod mining;
#[allow(dead_code)]
#[path = "../../../src/money.rs"]
mod money;
mod payment_auth;
mod payments;
#[cfg(not(target_os = "ios"))]
mod power;
mod prompt;
mod profile;
// Signing up with Apple for notifications, so the Market server can say
// when ORN arrives with the app closed. The phone's keyboard and safe area.
#[cfg(target_os = "ios")]
mod push;
#[cfg(target_os = "ios")]
mod ios;
mod rigs;
mod seen;
#[allow(dead_code)]
#[path = "../../../src/send.rs"]
mod send;
mod settings;
#[cfg(desktop)]
mod sitesignin;
mod solana;
mod stake;
#[allow(dead_code)]
#[path = "../../../src/staking.rs"]
mod staking;
mod transfers;
mod wallets;
#[cfg(windows)]
mod windows_unlock;

#[cfg(not(target_os = "ios"))]
use miner::head_file;
use std::sync::Mutex;
#[cfg(not(any(windows, target_os = "linux")))]
use std::time::Duration;
use tauri::{AppHandle, Manager};
#[cfg(desktop)]
use tauri_plugin_window_state::StateFlags;

type Result<T> = std::result::Result<T, &'static str>;
const LOCKED: &str = "locked";

#[derive(Default)]
struct Session {
    generation: u64,
    open: bool,
    receiving: Option<String>,
    payment_owner: Option<String>,
    payment_names: payments::NetworkNames,
    #[cfg(windows)]
    payment_unlock: windows_unlock::Unlock,
}

impl Session {
    fn lock(&mut self) {
        linking::invalidate();
        self.receiving = None;
        self.generation += 1;
        self.open = false;
        self.payment_owner = None;
        self.payment_names = Default::default();
        #[cfg(windows)]
        {
            self.payment_unlock = Default::default();
        }
    }

    fn check_payment(&self, generation: u64, owner: &str) -> Result<()> {
        self.check(generation)?;
        if self.payment_owner.as_deref() != Some(owner) {
            return Err("The wallet changed. Review again.");
        }
        Ok(())
    }

    fn check(&self, generation: u64) -> Result<()> {
        if !self.open || generation != self.generation {
            return Err(LOCKED);
        }
        Ok(())
    }
}

/// The open session's generation and selected wallet, while the wallet is
/// open (not locked): what background work may act for.
pub(crate) fn unlocked_wallet(app: &AppHandle) -> Option<(u64, String)> {
    let state = session(app);
    if !state.open {
        return None;
    }
    state.payment_owner.clone().map(|owner| (state.generation, owner))
}

fn session(app: &AppHandle) -> std::sync::MutexGuard<'_, Session> {
    app.state::<Mutex<Session>>()
        .inner()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

// Windows and Linux never show a system prompt: no Windows Hello, PIN or
// Windows account password, and no polkit or administrator password on Linux.
// The wallet password, asked in the app's own dialog, is the only check there,
// as in 1.x. Nothing is unlocked by this: signing still needs the wallet's
// password (typed, or remembered by the person's own choice).
#[cfg(any(windows, target_os = "linux"))]
fn authenticate(_: &str) -> Result<()> {
    Ok(())
}

// Local authentication alone never opens a wallet or grants a signing session.
#[cfg(not(any(windows, target_os = "linux")))]
fn authenticate(reason: &str) -> Result<()> {
    use robius_authentication::{
        AndroidText, BiometricStrength, Context, PolicyBuilder, Text, WindowsText,
    };
    let text = Text {
        android: AndroidText {
            title: "Orien Wallet 2.0",
            subtitle: None,
            description: None,
        },
        apple: reason,
        windows: WindowsText::new("Orien Wallet 2.0", reason).ok_or(LOCKED)?,
    };
    let policy = PolicyBuilder::new()
        .biometrics(Some(BiometricStrength::Strong))
        .password(true)
        .companion(true)
        .action_ids(["network.orien.wallet2.authenticate"])
        .build()
        .ok_or(LOCKED)?;
    let (tx, rx) = std::sync::mpsc::channel();
    Context::new(())
        .authenticate(text, &policy, move |answer| {
            let _ = tx.send(answer.is_ok());
        })
        .map_err(|_| LOCKED)?;
    match rx.recv_timeout(Duration::from_secs(120)) {
        Ok(true) => Ok(()),
        _ => Err(LOCKED),
    }
}

#[tauri::command]
async fn unlock(app: AppHandle) -> Result<u64> {
    open_session(app, false).await?.ok_or(LOCKED)
}

#[tauri::command]
async fn auto_unlock(app: AppHandle) -> Result<Option<u64>> {
    open_session(app, true).await
}

async fn open_session(app: AppHandle, automatic: bool) -> Result<Option<u64>> {
    let generation = {
        let mut state = session(&app);
        // A computer has no lock, so its page opens the wallet again after a
        // reload too. A phone opens by itself only once, at launch.
        if automatic && ((cfg!(mobile) && state.generation != 0) || !device::skip_launch_lock(&app)) {
            return Ok(None);
        }
        state.lock();
        state.generation
    };
    if cfg!(mobile) && !automatic {
        tauri::async_runtime::spawn_blocking(|| {
            authenticate("access your wallet and messages in Orien Wallet 2.0")
        })
        .await
        .map_err(|_| LOCKED)??;
    }
    let mut state = session(&app);
    if generation != state.generation {
        return Err(LOCKED);
    }
    state.open = true;
    Ok(Some(generation))
}

#[tauri::command]
fn lock(app: AppHandle) {
    session(&app).lock();
    #[cfg(desktop)]
    ai::locked();
}

#[tauri::command]
async fn market_call(
    app: AppHandle,
    method: String,
    path: String,
    body: Option<serde_json::Value>,
) -> std::result::Result<serde_json::Value, String> {
    let numbered = |id: &str| !id.is_empty() && id.len() <= 19 && !id.starts_with('0') && id.bytes().all(|b| b.is_ascii_digit());
    let nest_req = |rest: &str| {
        let Some((id, tail)) = rest.split_once('/') else { return false };
        numbered(id) && matches!(tail, "accept" | "decline" | "cancel")
    };
    let egg_hatch = |rest: &str| {
        let Some((id, tail)) = rest.split_once('/') else { return false };
        numbered(id) && tail == "hatch"
    };
    let allowed = match method.as_str() {
        "GET" => matches!(path.as_str(), "/pets/nest" | "/battle/arena" | "/apps"),
        "POST" => {
            matches!(
                path.as_str(),
                "/orientube/feed" | "/orientube/watch" | "/orientube/upload" | "/orientube/edit" | "/orientube/remove"
                    | "/orientube/comments" | "/app-translations"
                    | "/pets/house" | "/pets/nest" | "/pets/nest/partner" | "/pets/nest/request" | "/pets/nest/setting" | "/battle/arena/defence" | "/battle/arena/fight"
            ) || path.strip_prefix("/pets/nest/requests/").is_some_and(nest_req)
                || path.strip_prefix("/pets/eggs/").is_some_and(egg_hatch)
        }
        _ => false,
    };
    if !allowed {
        return Err("route not allowed".into());
    }
    if !session(&app).open {
        return Err("sign in required".into());
    }
    let cookie = messages::login(&app)
        .map_err(|_| "sign in required".to_string())?
        .ok_or_else(|| "sign in required".to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        market_http(&cookie, &method, &path, body).map_err(|(_, why)| why)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Asks one Market route as the member signed in with `cookie`, and waits:
/// `market_call` and `ai::social` say which routes. An error has the answer's
/// status, or 0 when none came back whole, and why in the Market's words.
pub(crate) fn market_http(
    cookie: &str,
    method: &str,
    path: &str,
    body: Option<serde_json::Value>,
) -> std::result::Result<serde_json::Value, (u16, String)> {
    let base = std::env::var("ORIEN_MARKET_URL").unwrap_or_else(|_| "https://orien.network".into());
    let url = format!("{}/api/market{}", base.trim_end_matches('/'), path);
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(20))
        .build();
    let response = match method {
        "GET" => agent.get(&url).set("Cookie", &format!("orien_market={cookie}")).call(),
        _ => {
            let req = agent.post(&url).set("Cookie", &format!("orien_market={cookie}"));
            match body {
                Some(b) => req.send_json(b),
                None => req.call(),
            }
        }
    };
    match response {
        Ok(res) => res.into_json::<serde_json::Value>().map_err(|e| (0, e.to_string())),
        Err(ureq::Error::Status(code, res)) => {
            if let Ok(json) = res.into_json::<serde_json::Value>()
                && let Some(msg) = json.get("error").and_then(|v| v.as_str())
            {
                return Err((code, msg.to_string()));
            }
            Err((code, format!("Market returned HTTP {code}")))
        }
        Err(e) => Err((0, e.to_string())),
    }
}

#[tauri::command]
fn check_session(app: AppHandle, generation: u64) -> Result<()> {
    session(&app).check(generation)
}

#[tauri::command]
async fn list_exchanges(app: AppHandle, generation: u64) -> Result<Vec<exchanges::Exchange>> {
    session(&app).check(generation)?;
    let list = exchanges::exchanges_list(app.clone())
        .await
        .map_err(|_| "unavailable")?;
    session(&app).check(generation)?;
    Ok(list)
}

#[tauri::command]
fn open_exchange(app: AppHandle, generation: u64, id: String) -> Result<()> {
    session(&app).check(generation)?;
    exchanges::exchange_open(app, id).map_err(|_| "unavailable")
}

// Check before and after I/O. Locking during a refresh invalidates its response.
async fn read<T: Send + 'static>(
    app: AppHandle,
    generation: u64,
    owner: Option<String>,
    task: impl FnOnce(profile::Profile) -> Result<T> + Send + 'static,
) -> Result<T> {
    check_session(app.clone(), generation)?;
    let root = device::root(&app)?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        let profile = profile::Profile::open(&root, owner.as_deref())?;
        let selected = profile.address;
        let result = task(profile)?;
        if profile::Profile::open(&root, owner.as_deref())?.address != selected {
            return Err("changed");
        }
        Ok(result)
    })
    .await
    .map_err(|_| "unavailable")?;
    check_session(app, generation)?;
    result
}

#[tauri::command]
async fn read_profile(
    app: AppHandle,
    generation: u64,
    owner: Option<String>,
    online: bool,
) -> Result<profile::Snapshot> {
    if !online {
        let mut state = session(&app);
        state.check(generation)?;
        state.receiving = None;
        state.payment_owner = None;
        #[cfg(windows)]
        state
            .payment_unlock
            .select(owner.clone().unwrap_or_default());
    }
    let market = app.clone();
    let snapshot = read(app.clone(), generation, owner, move |profile| {
        profile.snapshot_asking(online, &|| exchange_cmd::trades(&market))
    })
    .await?;
    #[cfg(desktop)]
    if online && let Some((address, balance, most)) = snapshot.shared() {
        bridge::share(&address, Some(balance), most);
    }
    if !online {
        let mut state = session(&app);
        state.check(generation)?;
        state.payment_owner = Some(snapshot.owner());
        #[cfg(windows)]
        state.payment_unlock.select(snapshot.owner());
    }
    wallets::names::schedule(&app, generation, false, None);
    alerts::select(snapshot.owner());
    Ok(snapshot)
}

#[tauri::command]
async fn read_solana(
    app: AppHandle,
    generation: u64,
    owner: String,
) -> Result<solana::Assets<solana::Balance>> {
    read(app, generation, Some(owner), solana::balances).await
}

#[tauri::command]
async fn read_solana_activity(
    app: AppHandle,
    generation: u64,
    owner: String,
) -> Result<solana::Assets<solana::Activity>> {
    read(app, generation, Some(owner), solana::activity).await
}

#[tauri::command]
async fn wallet_balances(
    app: AppHandle,
    generation: u64,
    owner: String,
) -> Result<std::collections::BTreeMap<String, String>> {
    read(app, generation, Some(owner), profile::Profile::balances).await
}

/// Starts the app: the desktop program's main, and the iPhone app's entry.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // scripts/mac.mjs checks a test build really has its own profile, without
    // opening it.
    #[cfg(desktop)]
    if std::env::args().nth(1).as_deref() == Some("--test-id") {
        println!("{}", profile::TEST_ID.unwrap_or(""));
        return;
    }
    // Started by Firefox for its extension: answer it and nothing else.
    #[cfg(desktop)]
    if firefox::asked_by_firefox() {
        firefox::answer_firefox();
        return;
    }
    // Started by an AI app for its tools: the same.
    #[cfg(desktop)]
    if let Some(app) = ai::stdio::asked() {
        ai::stdio::answer(&app);
        return;
    }
    #[cfg(desktop)]
    large_pages::grant_if_asked();
    let context = tauri::generate_context!();
    // Only the main wallet gets custom window controls. Keep native app windows
    // and the macOS traffic lights as configured.
    #[cfg(any(windows, target_os = "linux"))]
    let context = {
        let mut context = context;
        let main = &mut context.config_mut().app.windows[0];
        main.decorations = false;
        main.shadow = cfg!(windows);
        context
    };
    let builder = tauri::Builder::default();
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_deep_link::init());
    // Reopening a hidden wallet must bring back the same miner.
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| device::show(app)));
    #[cfg(feature = "live")]
    let (builder, context) = live::configure(builder, context);
    // Exchange notifications on Windows (`alerts::tell`).
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_notification::init());

    let builder = builder
        .manage(Mutex::new(Session::default()))
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        );
    // Computers: mini apps, opening at login, updates, and the window's
    // remembered size. iPhone copies come from the App Store.
    #[cfg(desktop)]
    let builder = builder
        .register_asynchronous_uri_scheme_protocol(apps::SCHEME, |ctx, request, responder| {
            apps::serve(ctx.app_handle(), ctx.webview_label(), request, responder)
        })
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .args([login::QUIET])
                .build(),
        )
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_filter(|label| label == "main")
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .build(),
        );
    builder
        .setup(|app| {
            // A test build must run under its own bundle id, never the wallet's,
            // and a *.test bundle must have been built as one.
            if let Some(problem) =
                profile::identity_problem(profile::TEST_ID, &app.config().identifier)
            {
                return Err(problem.into());
            }
            device::start(app.handle());
            #[cfg(desktop)]
            {
                bridge::serve(app.handle().clone());
                ai::start(app.handle());
                if !tauri::is_dev() && app.config().identifier == "network.orien.wallet" {
                    std::thread::spawn(firefox::register);
                }
            }
            #[cfg(target_os = "ios")]
            {
                ios::setup(app.handle());
                push::start(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            #[cfg(desktop)]
            if matches!(event, tauri::WindowEvent::Destroyed) {
                apps::close_all(window.app_handle());
            }
            #[cfg(desktop)]
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && (device::background() || miner::active())
            {
                api.prevent_close();
                // If the tray isn't available, leave a way back via the taskbar.
                if window.app_handle().tray_by_id("wallet").is_none() || window.hide().is_err() {
                    let _ = window.minimize();
                }
            }
            // An iPhone tells the Market which wallets it wants to hear
            // about when it comes back to the app.
            #[cfg(target_os = "ios")]
            if let tauri::WindowEvent::Focused(true) = event {
                std::thread::spawn(push::sync);
            }
            #[cfg(mobile)]
            let _ = event;
        })
        .invoke_handler(apps::wallet_only(tauri::generate_handler![
            apps::apps_request,
            #[cfg(desktop)]
            apps::app_language,
            #[cfg(desktop)]
            device::prepare_update,
            #[cfg(desktop)]
            device::install_ready_update,
            unlock,
            auto_unlock,
            prompt::password_prompt,
            prompt::password_waiting,
            prompt::password_answer,
            #[cfg(desktop)]
            prompt::backup::save_backup,
            #[cfg(desktop)]
            ai::ai_request,
            #[cfg(desktop)]
            ai::ai_ask,
            #[cfg(desktop)]
            ai::ai_open,
            #[cfg(desktop)]
            ai::ai_answer,
            #[cfg(desktop)]
            ai::ai_progress,
            #[cfg(desktop)]
            rays_pay::rays_ask,
            #[cfg(desktop)]
            rays_pay::rays_open,
            #[cfg(desktop)]
            rays_pay::rays_answer,
            wallets::setup::needs_setup,
            wallets::setup::create_first_wallet,
            wallets::receive::receive_wallets,
            wallets::receive::cancel_receiving,
            lock,
            check_session,
            market_call,
            list_exchanges,
            open_exchange,
            payments::payment_quote,
            payments::submit_payment,
            transfers::transfer,
            chains::chain_request,
            wallets::wallet_request,
            payments::save_recipient,
            payments::refresh_contacts,
            payments::find_recipients,
            payments::payment_profiles,
            payments::recipient_pictures,
            exchange_cmd::exchange_book,
            exchange_cmd::exchange_market,
            exchange_cmd::exchange_claim_goal,
            exchange_cmd::exchange_mine,
            exchange_cmd::exchange_buy,
            exchange_cmd::exchange_sell,
            exchange_cmd::exchange_finish,
            exchange_cmd::exchange_cancel,
            exchange_cmd::exchange_offers,
            exchange_cmd::exchange_sellable,
            exchange_cmd::exchange_post_offer,
            exchange_cmd::exchange_reprice_offer,
            exchange_cmd::exchange_take_offer,
            exchange_cmd::exchange_cancel_offer,
            exchange_cmd::exchange_finish_offer,
            exchange_cmd::exchange_plan_buy,
            exchange_cmd::exchange_update,
            exchange_cmd::exchange_alert_language,
            stake::staking_now,
            stake::staking_positions,
            stake::staking_validators,
            stake::staking_check,
            stake::staking_send,
            stake::validator_page_read,
            stake::validator_page_save,
            stake::validator_picture_upload,
            stake::validator_picture_remove,
            community::community_request,
            community::collection_preview,
            settings::settings_request,
            explorer::read_explorer,
            miner::miner,
            rigs::rigs,
            messages::read_messages,
            messages::media::chat_picture,
            #[cfg(any(desktop, target_os = "ios"))]
            messages::media::save_postcard,
            messages::media::save_image,
            messages::actions::message_action,
            messages::send_text,
            #[cfg(all(target_os = "macos", feature = "native-walletconnect"))]
            mac_wallet_link::take_wallet_link,
            read_profile,
            wallet_balances,
            read_solana,
            read_solana_activity,
            #[cfg(target_os = "ios")]
            ios::phone_backdrop,
            #[cfg(target_os = "ios")]
            ios::phone_share,
            #[cfg(target_os = "ios")]
            ios::phone_haptic
        ]))
        .build(context)
        .expect("Could not start Orien Wallet 2.0")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                device::show(_app);
            }
            #[cfg(all(target_os = "macos", feature = "native-walletconnect"))]
            if let tauri::RunEvent::Opened { urls } = _event {
                mac_wallet_link::opened(_app, urls);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_lock_rejects_late_results_even_after_reopening() {
        let mut state = Session {
            generation: 3,
            open: true,
            receiving: Some("in-progress".into()),
            payment_owner: Some("alice".into()),
            payment_names: Default::default(),
            #[cfg(windows)]
            payment_unlock: Default::default(),
        };
        assert!(state.check_payment(3, "alice").is_ok());
        assert!(state.check_payment(3, "bob").is_err());
        assert!(state.check(3).is_ok());
        state.lock();
        assert!(state.receiving.is_none());
        assert!(state.check(3).is_err());
        assert!(state.check(4).is_err());
        state.open = true;
        assert!(state.check(3).is_err());
        assert!(state.check(4).is_ok());
        assert!(state.check_payment(4, "alice").is_err());
    }
}
