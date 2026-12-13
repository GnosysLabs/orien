//! A separate macOS app. Never start the production wallet's services.
#[allow(dead_code)]
#[path = "../../../src/activity.rs"]
mod activity;
mod apps;
// The shared exchange verifier uses the app catalog’s trusted signers.
use apps as miniapps;
use apps::profile_dir as folder;
mod alerts;
#[allow(dead_code)]
#[path = "../../../src/biometric.rs"]
mod biometric;
mod community;
mod device;
mod linking;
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
#[path = "../../../src/exchanges.rs"]
mod exchanges;
mod explorer;
#[path = "../../../src/large_pages.rs"]
mod large_pages;
#[cfg(feature = "live")]
mod live;
mod messages;
mod miner;
#[path = "../../../src/mining.rs"]
mod mining;
#[allow(dead_code)]
#[path = "../../../src/money.rs"]
mod money;
mod payments;
mod profile;
mod rigs;
#[allow(dead_code)]
#[path = "../../../src/send.rs"]
mod send;
mod settings;
mod solana;
mod stake;
mod transfers;
mod wallets;
#[cfg(windows)]
mod windows_prompt;
#[allow(dead_code)]
#[path = "../../../src/staking.rs"]
mod staking;

use miner::head_file;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Manager};
use tauri_plugin_window_state::StateFlags;

type Result<T> = std::result::Result<T, &'static str>;
const LOCKED: &str = "locked";

#[derive(Default)]
struct Session {
    generation: u64,
    open: bool,
    away: Option<SystemTime>,
}

impl Session {
    fn lock(&mut self) {
        linking::invalidate();
        self.generation += 1;
        self.open = false;
        self.away = None;
    }

    fn expire(&mut self) {
        if self
            .away
            .is_some_and(|at| at.elapsed().unwrap_or(Duration::MAX) >= Duration::from_secs(60))
        {
            self.lock();
        }
    }

    fn check(&mut self, generation: u64) -> Result<()> {
        self.expire();
        if !self.open || generation != self.generation {
            return Err(LOCKED);
        }
        Ok(())
    }
}

fn session(app: &AppHandle) -> std::sync::MutexGuard<'_, Session> {
    app.state::<Mutex<Session>>()
        .inner()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

// Local authentication alone never opens a wallet or grants a signing session.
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
        windows: WindowsText::new("Orien Wallet 2.0", "View your wallet").ok_or(LOCKED)?,
    };
    let policy = PolicyBuilder::new()
        .biometrics(Some(BiometricStrength::Strong))
        .password(true)
        .companion(true)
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
        if automatic && (state.generation != 0 || !device::skip_launch_lock(&app)) {
            return Ok(None);
        }
        state.lock();
        state.generation
    };
    if !automatic {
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
    let snapshot = read(app, generation, owner, move |profile| {
        profile.snapshot(online)
    })
    .await?;
    alerts::select(snapshot.owner());
    Ok(snapshot)
}

#[tauri::command]
async fn read_solana(app: AppHandle, generation: u64, owner: String) -> Result<solana::Assets> {
    read(app, generation, Some(owner), solana::read).await
}

#[tauri::command]
async fn wallet_balances(
    app: AppHandle,
    generation: u64,
    owner: String,
) -> Result<std::collections::BTreeMap<String, String>> {
    read(app, generation, Some(owner), profile::Profile::balances).await
}

fn main() {
    large_pages::grant_if_asked();
    let context = tauri::generate_context!();
    let builder = tauri::Builder::default();
    #[cfg(feature = "live")]
    let (builder, context) = live::configure(builder, context);

    builder
        .manage(Mutex::new(Session::default()))
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .register_asynchronous_uri_scheme_protocol(apps::SCHEME, |ctx, request, responder| {
            apps::serve(ctx.app_handle(), ctx.webview_label(), request, responder)
        })
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            device::start(app.handle());
            Ok(())
        })
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_filter(|label| label == "main")
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .build(),
        )
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if matches!(event, tauri::WindowEvent::Destroyed) {
                apps::close_all(window.app_handle());
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && device::background()
            {
                if window.hide().is_ok() {
                    api.prevent_close();
                    let mut state = session(window.app_handle());
                    if state.open {
                        state.away.get_or_insert_with(SystemTime::now);
                    }
                }
            }
            if let tauri::WindowEvent::Focused(focused) = event {
                let mut state = session(window.app_handle());
                state.expire();
                if *focused {
                    state.away = None;
                } else if state.open {
                    state.away.get_or_insert_with(SystemTime::now);
                }
            }
        })
        .invoke_handler(apps::wallet_only(tauri::generate_handler![
            apps::apps_request,
            unlock,
            auto_unlock,
            wallets::setup::needs_setup,
            wallets::setup::create_first_wallet,
            lock,
            check_session,
            list_exchanges,
            open_exchange,
            payments::payment_quote,
            payments::submit_payment,
            transfers::transfer,
            wallets::wallet_request,
            payments::save_recipient,
            payments::find_recipients,
            payments::recipient_pictures,
            stake::staking_now,
            stake::staking_validators,
            stake::staking_check,
            stake::staking_send,
            stake::validator_page_read,
            stake::validator_page_save,
            stake::validator_picture_remove,
            community::community_request,
            settings::settings_request,
            explorer::read_explorer,
            miner::miner,
            rigs::rigs,
            messages::read_messages,
            messages::media::chat_picture,
            messages::actions::message_action,
            messages::send_text,
            read_profile,
            wallet_balances,
            read_solana
        ]))
        .build(context)
        .expect("Could not start Orien Wallet 2.0")
        .run(|app, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                device::show(app);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_results_are_rejected_after_relock_or_time_away() {
        let mut state = Session {
            generation: 3,
            open: true,
            away: None,
        };
        assert!(state.check(3).is_ok());
        state.lock();
        state.open = true;
        assert!(state.check(3).is_err());
        state.away = Some(SystemTime::now() - Duration::from_secs(61));
        assert!(state.check(4).is_err());
    }
}
