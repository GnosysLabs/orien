//! Signing in to a website with the wallet. The website asks through the
//! browser extension, whose own window asks "Sign in to example.com?"; only
//! on Sign in does it come here, and this signs the website's one-time value
//! with the wallet's sign-in key (see `orien_crypto::signin`). The website
//! checks the proof itself. No ORN moves and no payment key is used.
//!
//! The sign-in key and its counters live in the same `settings.json` Wallet
//! 1.x keeps them in, so a person never signs in twice with one key.

use crate::profile::Profile;
use crate::signin_slots::reserve;
use crate::{bridge, device, payments};
#[cfg(not(target_os = "macos"))]
use crate::payment_auth;
use orien_crypto::{Hash32, keytree::TreeSignature, signin};
use orien_ledger::AccountId;
use orien_net::keys::Wallet;
#[cfg(not(target_os = "macos"))]
use orien_net::keys::OpenError;
use serde_json::{Value, json};
use std::path::Path;

/// How long a sign-in stays good, in seconds.
const GOOD_FOR: u64 = 300;

type Kept = (signin::SignInKey, TreeSignature, Hash32);

/// Whether a website's request can be signed at all.
fn check(origin: &str, nonce: &str) -> Result<(), String> {
    let secure = origin.starts_with("https://") || origin.starts_with("http://localhost") || origin.starts_with("http://127.0.0.1");
    if !secure || origin.len() > 200 || origin[origin.find("://").unwrap_or(0) + 3..].contains('/') {
        return Err("Sign-in works on secure (https) websites only.".into());
    }
    if nonce.is_empty() || nonce.len() > 200 || nonce.chars().any(|c| c.is_control()) {
        return Err("The website's sign-in request isn't valid.".into());
    }
    Ok(())
}

/// The sign-in key this device keeps for the wallet at `address`, if any.
fn kept(root: &Path, address: &str) -> Option<Kept> {
    let saved: Value = serde_json::from_slice(&std::fs::read(root.join("settings.json")).ok()?).ok()?;
    let count = saved.get("sign_ins")?.get(address)?;
    let secret: [u8; 32] = hex::decode(count.get("key")?.as_str()?).ok()?.try_into().ok()?;
    let binding = borsh::from_slice(&hex::decode(count.get("binding")?.as_str()?).ok()?).ok()?;
    let first_key = count.get("first_key")?.as_str()?.parse().ok()?;
    Some((signin::SignInKey::from_secret(secret), binding, first_key))
}

fn keep(root: &Path, address: &str, made: &Kept) -> Result<(), String> {
    let binding = hex::encode(borsh::to_vec(&made.1).map_err(|error| error.to_string())?);
    device::patch(&root.join("settings.json"), |saved| {
        let count = &mut saved["sign_ins"][address];
        count["key"] = hex::encode(made.0.secret()).into();
        count["binding"] = binding.into();
        count["first_key"] = made.2.to_string().into();
        Ok(())
    })?;
    Ok(())
}

/// The extension has approved the website. Mac also requires one fresh
/// wallet approval, even when this device already has a site sign-in key.
pub fn approved(app: &tauri::AppHandle, origin: String, nonce: String, password: Option<String>) -> Result<Value, String> {
    check(&origin, &nonce)?;
    let _signing = bridge::Signing::start();
    let profile = bridge::current(app).ok_or("Make a wallet in Orien Wallet first.")?;
    let (root, address) = (profile.root.clone(), profile.address);
    #[cfg(target_os = "macos")]
    let (mut wallet, _writer, generation) = {
        drop(password);
        let (generation, owner) = crate::unlocked_wallet(app).ok_or("Unlock ORIEN Wallet first.")?;
        if owner != address.to_string() {
            return Err("The wallet changed. Review again.".into());
        }
        let writer = payments::lock_profile(&root)?;
        let wallet = payments::open_wallet(app, generation, &profile, &format!("sign in to {origin}"))?;
        (wallet, writer, generation)
    };
    let (key, binding, first_key) = match kept(&root, &address.to_string()) {
        Some(kept) => kept,
        // The first sign-in on this device: the wallet makes its sign-in
        // key, once, which needs its seed (and writes the wallet file).
        None => {
            #[cfg(not(target_os = "macos"))]
            let (mut wallet, _writer) = {
                let file = profile.file.clone();
                let _writer = payments::lock_profile(&root)?;
                let password = password.filter(|p| !p.is_empty());
                let open = |password: Option<&str>| Wallet::open(&file, password);
                // Without a password first: a wallet without one must never
                // reach into the keychain. Then a password this device keeps.
                let mut opened = open(password.as_deref());
                if password.is_none() && matches!(&opened, Err(e) if matches!(e.downcast_ref::<OpenError>(), Some(OpenError::NeedsPassword))) {
                    let saved = payment_auth::after_approval(app, &address.to_string(), &file)
                        .map(|p| p.to_string())
                        .filter(|p| !p.is_empty())
                        .or_else(|| crate::biometric::enabled(&file).then(|| crate::biometric::kept_password(&file)).flatten());
                    if saved.is_some() {
                        opened = open(saved.as_deref());
                    }
                }
                let wallet = opened.map_err(|error| match error.downcast_ref::<OpenError>() {
                    Some(OpenError::NeedsPassword) => "password: needed".to_string(),
                    Some(OpenError::WrongPassword) => "password: wrong".to_string(),
                    None => format!("could not open the wallet: {error}"),
                })?;
                payments::verify_addresses(&profile, &wallet);
                (wallet, _writer)
            };
            let made = wallet.sign_in_key().map_err(|error| error.to_string())?;
            keep(&root, &address.to_string(), &made)?;
            made
        }
    };
    #[cfg(target_os = "macos")]
    crate::session(app).check_payment(generation, &address.to_string())?;
    prove(&root, address, (key, binding, first_key), origin, nonce)
}

/// Signs for `origin` with a wallet already open for the payment that asked
/// for it, so one approval covers both. The caller holds the wallet
/// folder's lock.
pub(crate) fn beside_payment(profile: &Profile, wallet: &mut Wallet, origin: &str, nonce: &str) -> Result<Value, String> {
    check(origin, nonce)?;
    if wallet.address() != profile.address {
        return Err("The wallet changed. Review again.".into());
    }
    let address = profile.address.to_string();
    let made = match kept(&profile.root, &address) {
        Some(kept) => kept,
        None => {
            let made = wallet.sign_in_key().map_err(|error| error.to_string())?;
            keep(&profile.root, &address, &made)?;
            made
        }
    };
    prove(&profile.root, profile.address, made, origin.into(), nonce.into())
}

fn prove(root: &Path, address: AccountId, (key, binding, first_key): Kept, origin: String, nonce: String) -> Result<Value, String> {
    use base64::Engine;
    let (slot, leaf) = reserve(root, &address.to_string())?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let message = signin::Message { origin, address, nonce, issued: now, expires: now + GOOD_FOR };
    let proof = key.sign(slot, leaf, message, binding, first_key);
    let bytes = borsh::to_vec(&proof).map_err(|error| error.to_string())?;
    Ok(json!({
        "address": address.to_string(),
        "proof": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes),
    }))
}
