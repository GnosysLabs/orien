//! The webview sees the confirmation emoji and public wallet summaries only.
//! Serialize operations on the shared protocol's single sending mailbox.
use crate::{Result, authenticate, biometric, check_session, device, pair, profile::Profile};
use orien_net::keys::{OpenError, Wallet};
use serde_json::{Value, json};
use std::{
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::AppHandle;

struct Pending {
    generation: u64,
    nonce: u64,
    started: Instant,
    emoji: String,
    addresses: Vec<String>,
}
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);
static NONCE: AtomicU64 = AtomicU64::new(0);

pub fn invalidate() {
    let nonce = NONCE.fetch_add(1, Ordering::SeqCst) + 1;
    // Never wait for a network request on the window thread.
    tauri::async_runtime::spawn_blocking(move || {
        if let Ok(mut state) = PENDING.lock()
            && NONCE.load(Ordering::SeqCst) == nonce
            && state.take().is_some()
        {
            pair::cancel_sending();
        }
    });
}

pub fn begin(app: &AppHandle, generation: u64, code: String) -> Result<Value> {
    if code.len() > 96 || code.trim().is_empty() {
        return Err("invalid");
    }
    let mut state = PENDING.try_lock().map_err(|_| "busy")?;
    let nonce = NONCE.fetch_add(1, Ordering::SeqCst) + 1;
    let wallets = Profile::open(&device::root(app)?, None)?.wallets;
    *state = None;
    let emoji = pair::accept(code.trim()).map_err(|_| "pairing")?;
    if NONCE.load(Ordering::SeqCst) != nonce || check_session(app.clone(), generation).is_err() {
        pair::cancel_sending();
        return Err("expired");
    }
    *state = Some(Pending {
        generation,
        nonce,
        started: Instant::now(),
        emoji: emoji.clone(),
        addresses: wallets.iter().map(|w| w.address.clone()).collect(),
    });
    Ok(json!({"emoji":emoji, "wallets":wallets, "token":nonce.to_string()}))
}

pub fn send(app: &AppHandle, generation: u64, token: String) -> Result<Value> {
    let mut state = PENDING.try_lock().map_err(|_| "busy")?;
    let task = state.as_ref().ok_or("expired")?;
    let valid = || {
        check_session(app.clone(), generation)?;
        if task.generation != generation
            || task.nonce.to_string() != token
            || task.nonce != NONCE.load(Ordering::SeqCst)
            || task.started.elapsed() > Duration::from_secs(180)
        {
            return Err("expired");
        }
        Ok(())
    };
    valid()?;
    authenticate(&format!("copy your wallets to the device showing {}. Only approve if those emoji match on your other device",task.emoji))
        .map_err(|_| "cancelled")?;
    valid()?;
    let items = Profile::open(&device::root(app)?, None)?.wallets;
    if items.iter().map(|w| &w.address).ne(&task.addresses) {
        return Err("changed");
    }
    let mut wallets = Vec::new();
    for item in items {
        valid()?;
        let kept = if biometric::enabled(&item.file) {
            biometric::kept_password(&item.file)
        } else {
            None
        };
        let wallet = match Wallet::open(&item.file, kept.as_deref()) {
            Ok(w) => w,
            Err(error) if error.downcast_ref::<OpenError>().is_some() => {
                valid()?;
                let entered = device::wallet_password(
                    app,
                    format!(
                        "Unlock {} ({}) to copy it to your other device.",
                        item.name, item.address
                    ),
                )?;
                valid()?;
                Wallet::open(&item.file, Some(&entered)).map_err(|_| "wrong-password")?
            }
            Err(_) => return Err("profile"),
        };
        if wallet.address().to_string() != item.address {
            return Err("changed");
        }
        let Some(words) = wallet.phrase() else {
            continue;
        };
        wallets.push(pair::Parcel {
            words: words.join(" "),
            account: wallet.account_number().unwrap_or(1),
            name: item.name,
            icon: item.icon,
        });
    }
    valid()?;
    if wallets.is_empty() {
        return Err("no-phrase");
    }
    let count = wallets.len();
    *state = None;
    if pair::accept_send(&pair::Bundle { wallets }).is_err() {
        pair::cancel_sending();
        return Err("unconfirmed");
    }
    Ok(json!({"count":count}))
}
