//! Wallet 2.0 ORN payments. A review is bound to one account and order number.
//! Never treat a request to finish a payment as permission to sign a new one.
use crate::{
    activity, authenticate, check_session, contacts, messages, money,
    payment_auth::{self, Remember},
    profile::{GENESIS, Profile},
    send,
};
use orien_ledger::{AccountId, FEES, FORFEITED, Kind, MINT, REWARDS, SignedOrder};
use orien_net::{
    client::{AccountStatus, Client, Unfinished},
    keys::Wallet,
    unlock::{Signing, session_path},
};
#[cfg(not(target_os = "macos"))]
use orien_net::keys::OpenError;
#[cfg(not(target_os = "macos"))]
use crate::biometric;
#[cfg(target_os = "macos")]
pub(crate) mod mac;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::Path,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};
use zeroize::Zeroizing;

type Result<T> = std::result::Result<T, String>;
const CHANGED: &str = "The payment or balance changed. Check Activity and review again.";
const CONFLICT: &str = "Another order is waiting. Check Activity and refresh before sending.";
const BUSY: &str = "Another wallet operation is in progress. Wait for it to finish.";
const MAC_BUNDLED: bool = cfg!(target_os = "macos") && !tauri::is_dev();
// Only the packaged Windows ORN flow has native per-payment approval.
const WINDOWS_ORN: bool = cfg!(all(windows, not(feature = "live"))) && !tauri::is_dev();
// Linux asks for the wallet's password for each payment, in a native dialog.
const LINUX_ORN: bool = cfg!(all(target_os = "linux", not(feature = "live"))) && !tauri::is_dev();
pub(crate) const CAN_SEND_ORN: bool = MAC_BUNDLED || WINDOWS_ORN || LINUX_ORN;

#[derive(Serialize)]
pub struct State {
    sequence: String,
    most: Option<String>,
    approval: &'static str,
    pending: Option<Pending>,
    blocked: Option<&'static str>,
    notice: Option<&'static str>,
    #[serde(skip)]
    local: Option<SignedOrder>,
}

#[derive(Serialize)]
struct Pending {
    to: String,
    amount: String,
    fee: String,
    total: String,
    digest: String,
}

// Project just the public pending order.
// Never forward the signed bytes, wallet path or any key material.
#[derive(Deserialize)]
struct Header {
    pending: Option<String>,
}

fn approval() -> &'static str {
    if CAN_SEND_ORN {
        "device"
    } else {
        "unavailable"
    }
}

impl State {
    pub(crate) fn most(&self) -> Option<String> {
        self.most.clone()
    }

    pub fn local(profile: &Profile, next: u64) -> Self {
        let mut state = Self {
            sequence: next.to_string(),
            most: None,
            approval: "unavailable",
            pending: None,
            blocked: None,
            notice: None,
            local: None,
        };
        match fs::File::open(&profile.file)
            .ok()
            .and_then(|f| serde_json::from_reader::<_, Header>(f).ok())
        {
            Some(header) => {
                state.approval = approval();
                if let Some(text) = header.pending {
                    state.local = hex::decode(text)
                        .ok()
                        .and_then(|bytes| borsh::from_slice(&bytes).ok());
                    if let Some(signed) = state.local.take() {
                        state.show_pending(profile, &signed);
                        state.local = Some(signed);
                    } else {
                        state.blocked = Some("Could not read this wallet’s pending order.");
                    }
                }
            }
            None => state.blocked = Some("Could not read the selected wallet."),
        }
        state
    }

    fn show_pending(&mut self, profile: &Profile, signed: &SignedOrder) {
        let order = &signed.order;
        if order.from != profile.address || order.kind != Kind::Payment {
            self.blocked = Some("Finish the pending order in its original app before sending ORN.");
            return;
        }
        self.pending = Some(Pending {
            to: order.to.to_string(),
            amount: money::show(order.amount.into()),
            fee: money::show(order.max_fee.into()),
            total: money::show(i128::from(order.amount) + i128::from(order.max_fee)),
            digest: order.digest(&profile.genesis.id()).to_string(),
        });
    }

    pub fn reconcile(&mut self, profile: &Profile, client: &Client, status: &AccountStatus) {
        self.sequence = status.seq.to_string();
        self.most = status
            .spendable
            .map(|b| money::show(money::most(&profile.genesis.fee, b).into()));
        if let Some(order) = self.local.take() {
            if order.order.seq < status.seq || send::retired(status, &order) {
                self.pending = None;
                self.blocked = None;
                self.notice = Some(if order.order.seq < status.seq {
                    "An earlier order has settled. Check Activity before making another payment."
                } else {
                    "The last checkpoint cancelled an earlier order. Check Activity before sending."
                });
            } else if order.order.seq != status.seq {
                self.blocked = Some(CONFLICT);
            }
        }
        if !status.locks.is_empty() {
            // Only request pending bytes when validators report a lock.
            if self.pending.is_none()
                && self.blocked.is_none()
                && let [one] = client.unfinished(&profile.address, status).as_slice()
            {
                self.show_pending(profile, &one.signed);
            }
            if status.locks.iter().any(|lock| {
                self.pending
                    .as_ref()
                    .is_none_or(|p| p.digest != lock.to_string())
            }) {
                self.blocked = Some(CONFLICT);
            }
        }
    }
}

#[tauri::command]
pub fn payment_quote(
    app: AppHandle,
    generation: u64,
    amount: String,
    balance: Option<String>,
) -> Result<money::Quote> {
    check_session(app, generation)?;
    // This is a display hint only. A spend always re-reads validator state.
    let units = balance
        .map(|text| orien_ledger::parse_coins(&text.replace(',', "")).map(i128::from))
        .transpose()?;
    Ok(money::quote(&money::fees(GENESIS), units, &amount))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    to: String,
    amount: String,
    fee: String,
    sequence: String,
    balance: Option<String>,
    resume: Option<String>,
}

impl Review {
    fn validate(&self, owner: AccountId, fees: orien_ledger::Fees) -> Result<(AccountId, u64)> {
        let to: AccountId = self.to.parse().map_err(|_| "Not an Orien address")?;
        if to == owner || [MINT, REWARDS, FEES, FORFEITED].contains(&to) {
            return Err("This address cannot receive this payment.".into());
        }
        let amount = money::read(&self.amount)?;
        let fee = fees.on(&Kind::Payment, amount);
        if self.amount != money::show(amount.into()) || self.fee != money::show(fee.into()) {
            return Err(CHANGED.into());
        }
        if self.resume.is_none() {
            let balance = self.balance.as_ref().ok_or(CHANGED)?;
            let balance = orien_ledger::parse_coins(&balance.replace(',', ""))?;
            if amount.checked_add(fee).is_none_or(|total| total > balance) {
                return Err(CHANGED.into());
            }
        }
        Ok((to, amount))
    }

    fn check(&self, status: &AccountStatus, unfinished: &[Unfinished]) -> Result<()> {
        if self.sequence != status.seq.to_string() {
            return Err(CHANGED.into());
        }
        match (self.resume.as_ref(), unfinished) {
            (None, [])
                if status.spendable.is_some()
                    && status.spendable.map(money::show) == self.balance =>
            {
                Ok(())
            }
            (Some(id), [one])
                if *id == one.digest.to_string()
                    && one.signed.order.seq == status.seq
                    && one.signed.order.kind == Kind::Payment
                    && one.signed.order.to.to_string() == self.to
                    && money::show(one.signed.order.amount.into()) == self.amount
                    && money::show(one.signed.order.max_fee.into()) == self.fee =>
            {
                Ok(())
            }
            (_, []) => Err(CHANGED.into()),
            _ => Err(CONFLICT.into()),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    reference: String,
    to: String,
    amount: String,
    fee: String,
    total: String,
    seconds: f64,
    warning: Option<&'static str>,
}

pub(crate) fn current(app: &AppHandle, generation: u64, owner: &str) -> Result<Profile> {
    check_session(app.clone(), generation)?;
    let root = app
        .path()
        .data_dir()
        .map_err(|_| "profile")?
        .join(crate::profile::FOLDER);
    Profile::open(&root, Some(owner))
        .map_err(|_| "The selected wallet is no longer available.".into())
}

// Keep the existing platform restriction for other writers, including
// staking, transfers on other networks and changes to the wallet list.
pub(crate) fn available(file: &Path) -> Result<()> {
    if !CAN_SEND_ORN {
        return Err("This action isn’t available in this build.".into());
    }
    payment_available(file)
}

fn payment_available(file: &Path) -> Result<()> {
    if !CAN_SEND_ORN {
        return Err("Sending ORN isn’t available in this build.".into());
    }
    if session_path(file)
        .try_exists()
        .map_err(|_| "Could not check for a command-line wallet session.")?
    {
        return Err("Lock the command-line wallet before sending here.".into());
    }
    Ok(())
}

pub(crate) fn writer(profile: &Profile) -> Result<fs::File> {
    lock_directory(&profile.root, &profile.file)
}

pub(crate) fn lock_directory(root: &Path, file: &Path) -> Result<fs::File> {
    available(file)?;
    lock_profile(root)
}

// Wallet files are atomically replaced. Lock a stable object shared with
// setup instead, and never queue another payment while awaiting approval.
pub(crate) fn lock_profile(root: &Path) -> Result<fs::File> {
    fs::create_dir_all(root).map_err(|_| "Could not open the wallet folder.")?;
    #[cfg(any(windows, target_os = "linux"))]
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join(".setup.lock"))
        .map_err(|_| "Could not open the wallet folder.")?;
    #[cfg(not(any(windows, target_os = "linux")))]
    let lock = fs::File::open(root).map_err(|_| "Could not open the wallet folder.")?;
    lock.try_lock().map_err(|_| BUSY)?;
    Ok(lock)
}

pub(crate) fn verify_file<T: serde::de::DeserializeOwned>(path: &Path) -> Result<()> {
    match fs::File::open(path) {
        Ok(file) if serde_json::from_reader::<_, T>(&file).is_ok() => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err("Could not read the local wallet records. No changes made.".into()),
    }
}

pub(crate) fn record(profile: &Profile, owner: &str, sent: &send::Sent, reference: &str) -> bool {
    if payment_available(&profile.file).is_err()
        || verify_file::<std::collections::BTreeMap<String, activity::Account>>(
            &profile.root.join("activity.json"),
        )
        .is_err()
    {
        return false;
    }
    let present = || {
        activity::list(&profile.root, owner)
            .iter()
            .any(|e| e.order.as_deref() == Some(reference))
    };
    if present() {
        return true;
    }
    activity::sent(
        &profile.root,
        owner,
        sent.amount,
        sent.fee,
        &sent.to,
        Some(sent.seq),
    );
    present()
}

// On Mac the native password dialog itself can approve the exact action.
// Keep passwords and enrollment in native controls, including in Live.
pub(crate) fn open_wallet(
    app: &AppHandle,
    generation: u64,
    profile: &Profile,
    prompt: &str,
) -> Result<Wallet> {
    unlock(app, generation, profile, prompt, false).map(|(wallet, _)| wallet)
}

/// A password (or Touch ID) that just opened this wallet for any action
/// (sending, staking, the exchange, signing in) also verifies its Bitcoin,
/// EVM and Solana receiving addresses on this device, so the separate
/// "Unlock addresses" step is rarely needed. The addresses come from this
/// same unlocked wallet; only they are saved, never the password. A storage
/// failure never blocks the action itself.
pub(crate) fn verify_addresses(profile: &Profile, wallet: &Wallet) {
    if wallet.address() == profile.address {
        let _ = crate::chains::cache(&profile.root, wallet);
    }
}


/// The first password source that has one: typed, then this session's (Windows),
/// then the device's (ORN enrollment), then 1.x's biometric entry. An empty
/// entry from a closer source is an opt-out and hides the farther ones; it
/// resolves to none. Pure, so the order is tested.
#[cfg(any(test, not(target_os = "macos")))]
pub(crate) fn resolve_password(
    typed: Option<Zeroizing<String>>,
    session: Option<Zeroizing<String>>,
    device: Option<Zeroizing<String>>,
    biometric: Option<Zeroizing<String>>,
) -> Option<Zeroizing<String>> {
    typed
        .or(session)
        .or(device)
        .or(biometric)
        .filter(|password| !password.is_empty())
}

/// Reads every place a remembered wallet password can live, in the order an
/// ORN payment uses. `devices` is false for actions that keep the old policy.
#[cfg(not(target_os = "macos"))]
pub(crate) fn password_sources(
    app: &AppHandle,
    generation: u64,
    profile: &Profile,
    owner: &str,
    typed: Option<Zeroizing<String>>,
    devices: bool,
) -> Result<Option<Zeroizing<String>>> {
    #[cfg(not(windows))]
    let _ = generation;
    if typed.as_ref().is_some_and(|p| !p.is_empty()) {
        return Ok(resolve_password(typed, None, None, None));
    }
    #[cfg(windows)]
    let session = if devices {
        let state = crate::session(app);
        state.check(generation)?;
        state.payment_unlock.password(owner, &profile.file)
    } else {
        None
    };
    #[cfg(not(windows))]
    let session = None;
    let device = if devices && session.is_none() {
        payment_auth::after_approval(app, owner, &profile.file)
    } else {
        None
    };
    let biometric = (session.is_none() && device.is_none() && biometric::enabled(&profile.file))
        .then(|| biometric::kept_password(&profile.file).map(Zeroizing::new))
        .flatten();
    Ok(resolve_password(None, session, device, biometric))
}

/// Saves a password the person chose to remember (this session or this
/// device), the same way after a payment or an exchange action.
pub(crate) fn keep_password(
    app: &AppHandle,
    generation: u64,
    owner: &str,
    profile: &Profile,
    choice: Remember,
    password: &str,
) -> bool {
    let _ = generation;
    match choice {
        Remember::Never => false,
        Remember::Device => payment_auth::save(app, owner, &profile.file, password),
    }
}

type Enrollment = (Remember, Zeroizing<String>);

#[cfg(target_os = "macos")]
fn unlock(
    app: &AppHandle,
    generation: u64,
    profile: &Profile,
    prompt: &str,
    _orn_payment: bool,
) -> Result<(Wallet, Option<Enrollment>)> {
    let opened = mac::open(app, generation, profile, prompt, mac::Purpose::Signing)?;
    Ok((opened.wallet, None))
}

#[cfg(not(target_os = "macos"))]
fn unlock(
    app: &AppHandle,
    generation: u64,
    profile: &Profile,
    prompt: &str,
    orn_payment: bool,
) -> Result<(Wallet, Option<Enrollment>)> {
    check_session(app.clone(), generation)?;
    let owner = profile.address.to_string();
    // Only the reviewed ORN path may use its own enrollment. Other actions
    // retain the previous password policy.
    if orn_payment {
        crate::session(app).check_payment(generation, &owner)?;
    }
    let saved = password_sources(app, generation, profile, &owner, None, orn_payment)?;
    check_session(app.clone(), generation)?;
    // An empty ORN entry opts out of an existing 1.x Keychain enrollment.
    let saved = saved.filter(|password| !password.is_empty());
    let mut enrollment = None;
    let wallet = match Wallet::open(&profile.file, saved.as_ref().map(|s| s.as_str())) {
        Ok(wallet) => wallet,
        Err(e) if e.downcast_ref::<OpenError>().is_some() => {
            check_session(app.clone(), generation)?;
            let detail = format!("Unlock your wallet to {prompt}.");
            let (entered, remember) = if orn_payment {
                crate::device::payment_password(app, detail)
            } else {
                crate::device::wallet_password(app, detail).map(|s| (s, Remember::Never))
            }
            .map_err(|_| "Payment approval cancelled.")?;
            let entered = Zeroizing::new(entered);
            check_session(app.clone(), generation)?;
            let opened = Wallet::open(&profile.file, Some(&entered))
                .map_err(|_| "Could not unlock this wallet. Check your password.")?;
            if remember != Remember::Never && opened.has_password() {
                enrollment = Some((remember, entered));
            }
            opened
        }
        Err(_) => return Err("Could not open the selected wallet.".into()),
    };
    if wallet.address() != profile.address {
        return Err(CHANGED.into());
    }
    verify_addresses(profile, &wallet);
    Ok((wallet, enrollment))
}

// An existing encrypted wallet can enroll without making a test payment.
// The caller cannot pass a password or authorize a transfer with this command.
pub(crate) fn manage_approval(
    app: &AppHandle,
    generation: u64,
    profile: &Profile,
    enabled: bool,
) -> Result<()> {
    let owner = profile.address.to_string();
    let check = || -> Result<()> {
        crate::session(app).check_payment(generation, &owner)?;
        if current(app, generation, &owner)?.file != profile.file {
            return Err(CHANGED.into());
        }
        payment_available(&profile.file)
    };
    let _writer = lock_profile(&profile.root)?;
    check()?;
    let action = if enabled {
        "remember"
    } else {
        "stop remembering"
    };
    let purpose = if cfg!(target_os = "macos") { "Touch ID approvals" } else { "ORN payments" };
    let confirm = || -> Result<()> {
        authenticate(&format!(
            "{action} the wallet password on this computer for {purpose} from {owner}"
        ))
        .map_err(|_| "Cancelled.")?;
        check()
    };
    if !enabled || !cfg!(target_os = "macos") {
        confirm()?;
    }
    if !enabled {
        #[cfg(windows)]
        crate::session(app).payment_unlock.clear();
        #[cfg(target_os = "macos")]
        let removed = payment_auth::touch_id::forget(&owner, &profile.file)
            && payment_auth::forget(app, &owner, &profile.file);
        #[cfg(not(target_os = "macos"))]
        let removed = payment_auth::disable(app, &owner, &profile.file);
        return removed.then_some(())
            .ok_or_else(|| "Could not remove the saved wallet password.".into());
    }
    #[cfg(target_os = "macos")]
    let confirm_touch = || -> Result<()> {
        if !payment_auth::touch_id::approve(&format!(
            "enable Touch ID for payments, sign-ins and other signatures from {owner}"
        )).map_err(|_| "Cancelled.")? {
            return Err("Set up Touch ID on this Mac first.".into());
        }
        check()
    };
    #[cfg(target_os = "macos")]
    let legacy = crate::biometric::enabled(&profile.file);
    #[cfg(target_os = "macos")]
    let password = if legacy {
        // Some 1.x wallets use a generated password that nobody has seen.
        // Import it only after explicit enrollment and a fresh Touch ID check.
        confirm_touch()?;
        Zeroizing::new(crate::biometric::kept_password(&profile.file)
            .ok_or("Could not read this wallet’s original Keychain password.")?)
    } else {
        Zeroizing::new(crate::device::wallet_password(app,
            "Enter your wallet password once to save it in Keychain. Use Touch ID for payments, swaps, staking, sign-ins, profile links and other signatures.".into(),
        ).map_err(|_| "Cancelled.")?)
    };
    #[cfg(not(target_os = "macos"))]
    let password = {
        let detail = if cfg!(windows) {
            "Enter your wallet password once to remember it on this computer for ORN payments."
        } else {
            "Enter your wallet password once to save it in Keychain. You’ll still approve each ORN payment with your Mac."
        };
        Zeroizing::new(crate::device::wallet_password(app, detail.into()).map_err(|_| "Cancelled.")?)
    };
    check()?;
    let wallet = Wallet::open(&profile.file, Some(&password))
        .map_err(|_| "Could not unlock this wallet. Check your password.")?;
    if wallet.address() != profile.address {
        return Err(CHANGED.into());
    }
    if !wallet.has_password() {
        return Err("This wallet has no password to remember.".into());
    }
    verify_addresses(profile, &wallet);
    drop(wallet);
    check()?;
    #[cfg(target_os = "macos")]
    let saved = {
        if !legacy {
            confirm_touch()?;
        }
        payment_auth::touch_id::save(app, &owner, &profile.file, &password)
    };
    #[cfg(not(target_os = "macos"))]
    let saved = payment_auth::save(app, &owner, &profile.file, &password);
    if !saved {
        return Err("Could not save the wallet password on this computer.".into());
    }
    #[cfg(windows)]
    {
        let mut state = crate::session(app);
        state.check_payment(generation, &owner)?;
        state.payment_unlock.clear();
    }
    Ok(())
}

// Only native lookup results can supply a Network identity. Never accept
// display text from the webview as part of a payment approval.
#[derive(Default)]
pub(crate) struct NetworkNames(HashMap<String, (String, Instant)>);

impl NetworkNames {
    const LIFETIME: Duration = Duration::from_secs(300);

    fn record(&mut self, address: &str, name: Option<&str>) {
        self.0.remove(address);
        if let Some(name) = name.filter(|n| {
            (3..=20).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        }) {
            if self.0.len() >= 1024 {
                self.0.retain(|_, (_, at)| at.elapsed() < Self::LIFETIME);
                if self.0.len() >= 1024 {
                    self.0.clear();
                }
            }
            self.0
                .insert(address.to_owned(), (format!("@{name}"), Instant::now()));
        }
    }

    fn get(&self, address: &str) -> Option<&str> {
        let (name, at) = self.0.get(address)?;
        (at.elapsed() < Self::LIFETIME).then_some(name)
    }
}

/// A control or text-direction character, which could make a name read as
/// something else.
fn hidden_mark(c: char) -> bool {
    c.is_control()
        || matches!(c,
    '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn approval_label(address: &str, label: Option<&str>) -> String {
    // Match the address shown on Review. Keep both ends visible for
    // contacts with similar names and users with multiple linked wallets.
    let short = if address.is_ascii() && address.len() > 24 {
        format!("{}…{}", &address[..8], &address[address.len() - 6..])
    } else {
        address.to_owned()
    };
    let Some(name) = label.map(str::trim).filter(|s| !s.is_empty()) else {
        return short;
    };
    if name.chars().any(hidden_mark) {
        return short;
    }
    let mut chars = name.chars();
    let mut name: String = chars.by_ref().take(28).collect();
    if chars.next().is_some() {
        name.push('…');
    }
    format!("{name} ({short})")
}

fn own_wallet_name<'a>(profile: &'a Profile, address: &str) -> Option<&'a str> {
    profile
        .wallets
        .iter()
        .find(|w| w.address == address || w.solana_address.as_deref() == Some(address))
        .map(|w| w.name.as_str())
}

pub(crate) fn payment_names(
    app: &AppHandle,
    profile: &Profile,
    from: &str,
    to: &str,
) -> (String, String) {
    let recipient = recipient_name(app, profile, to);
    let state = crate::session(app);
    let sender = state.payment_names.get(from).or_else(|| own_wallet_name(profile, from));
    (approval_label(from, sender), approval_label(to, recipient.as_deref()))
}

fn recipient_name(app: &AppHandle, profile: &Profile, to: &str) -> Option<String> {
    static OFFICIAL: std::sync::LazyLock<HashMap<&str, &str>> = std::sync::LazyLock::new(|| {
        serde_json::from_str(include_str!("../../src/services/official.json"))
            .expect("bundled wallet names")
    });
    let contacts = contacts::list(&profile.root);
    let contact = contacts.iter().find(|entry| {
        entry.address == to || (contacts::is_orien(to) && entry.address.eq_ignore_ascii_case(to))
    });
    let state = crate::session(app);
    let names = &state.payment_names;
    OFFICIAL
        .get(to)
        .copied()
        .or_else(|| own_wallet_name(profile, to))
        .or_else(|| contact.map(|c| c.name.as_str()))
        .or_else(|| names.get(to))
        .map(str::to_owned)
}

/// The bare name this person knows an address by: an official wallet, one of
/// their own, a contact or an Orien Network member. Never shown without the
/// address.
#[cfg(desktop)]
pub(crate) fn known_name(app: &AppHandle, network: &messages::Network, profile: &Profile, address: &str) -> Option<String> {
    let name = || recipient_name(app, profile, address).filter(|name| !name.chars().any(hidden_mark));
    if let Some(name) = name() {
        return Some(name);
    }
    let person = owner_of(network, address).ok().flatten()?;
    crate::session(app).payment_names.record(address, Some(&person.name));
    name()
}

/// A payment of `units` as it would be made now, read from the network.
#[cfg(desktop)]
pub(crate) struct Now {
    pub fee: u64,
    pub balance: i128,
    pub review: Review,
    /// An earlier order isn't finished, so this one can't be sent yet.
    pub waiting: bool,
}

#[cfg(desktop)]
pub(crate) fn now(profile: &Profile, to: AccountId, units: u64) -> Result<Now> {
    let client = profile.client();
    let status = client.account(&profile.address, profile.next());
    let fee = profile.genesis.fee.on(&Kind::Payment, units);
    let mut state = State::local(profile, profile.next());
    state.reconcile(profile, &client, &status);
    let waiting = state.pending.is_some() || state.blocked.is_some();
    let balance = status.spendable.ok_or("Could not read this wallet's balance. Try again.")?;
    Ok(Now {
        fee,
        balance,
        waiting,
        review: Review {
            to: to.to_string(),
            amount: money::show(units.into()),
            fee: money::show(fee.into()),
            sequence: status.seq.to_string(),
            balance: Some(money::show(balance)),
            resume: None,
        },
    })
}

/// Whether an account can be paid from this wallet at all.
#[cfg(desktop)]
pub(crate) fn payable(owner: AccountId, to: AccountId) -> bool {
    to != owner && ![MINT, REWARDS, FEES, FORFEITED].contains(&to)
}

/// A payment an app asked for and the person said yes to. With the wallet
/// open, `opened` runs before anything is signed, and can still stop it.
/// `signed` runs once this very payment is signed, final or not, with its
/// number.
#[cfg(desktop)]
pub(crate) fn submit_for_app(
    app: &AppHandle,
    generation: u64,
    owner: &str,
    review: Review,
    name: &str,
    check: impl Fn() -> Result<()>,
    opened: impl FnOnce(&Profile, &mut Wallet) -> Result<()>,
    signed: impl FnOnce(&Profile, &mut Wallet, u64),
) -> Result<Receipt> {
    let name: String = name.chars().filter(|c| !hidden_mark(*c)).take(40).collect();
    submit_with(app.clone(), generation, owner.into(), review, Some(&name), check, opened, signed)
}

#[cfg(feature = "native-walletconnect")]
pub(crate) fn walletconnect_payment(
    app: &AppHandle,
    generation: u64,
    owner: &str,
    payment: &crate::chains::OrnPayment,
) -> Result<()> {
    let review = Review {
        to: payment.to.to_string(),
        amount: money::show(payment.amount.into()),
        fee: money::show(payment.fee.into()),
        sequence: payment.sequence.to_string(),
        balance: Some(money::show(payment.balance)),
        resume: None,
    };
    submit_checked(app.clone(), generation, owner.into(), review, Some(payment.origin()), || payment.check())?;
    Ok(())
}

pub(crate) fn submit(task: AppHandle, generation: u64, owner: String, review: Review) -> Result<Receipt> {
    submit_checked(task, generation, owner, review, None, || Ok(()))
}

fn submit_checked(
    task: AppHandle,
    generation: u64,
    owner: String,
    review: Review,
    origin: Option<&str>,
    check_request: impl Fn() -> Result<()>,
) -> Result<Receipt> {
    submit_with(task, generation, owner, review, origin, check_request, |_, _| Ok(()), |_, _, _| ())
}

#[allow(clippy::too_many_arguments)]
fn submit_with(
    task: AppHandle,
    generation: u64,
    owner: String,
    review: Review,
    origin: Option<&str>,
    check_request: impl Fn() -> Result<()>,
    on_open: impl FnOnce(&Profile, &mut Wallet) -> Result<()>,
    on_signed: impl FnOnce(&Profile, &mut Wallet, u64),
) -> Result<Receipt> {
    crate::session(&task).check_payment(generation, &owner)?;
    let profile = current(&task, generation, &owner)?;
    payment_available(&profile.file)?;
    let _writer = lock_profile(&profile.root)?;
    let (to, amount) = review.validate(profile.address, profile.genesis.fee)?;
    let action = if review.resume.is_some() {
        "finish sending"
    } else {
        "send"
    };
    let (sender, recipient) = payment_names(&task, &profile, &owner, &to.to_string());
    #[cfg(windows)]
    let prompt = format!(
        "Approve to {action} {} ORN plus a fee of {} ORN\nTo {recipient}\nFrom {sender}",
        review.amount, review.fee
    );
    #[cfg(not(windows))]
    let prompt = format!(
        "{action} {} ORN from {sender} to {recipient} with a fee of {} ORN",
        review.amount, review.fee
    );
    let prompt = match origin {
        Some(site) => format!("{prompt} at the request of {site}"),
        None => prompt,
    };
    check_request()?;
    // Every validator is asked while the person approves, so that the read
    // before signing needn't wait for the slowest again (`Client::brisk`).
    let (asked, next) = (profile.client(), profile.next());
    let address = profile.address;
    std::thread::spawn(move || asked.account(&address, next));
    #[cfg(not(target_os = "macos"))]
    authenticate(&prompt).map_err(|_| "Payment approval cancelled.")?;
    // The native Windows password field has a short caption. Authentication
    // above identifies the validated order even for unsealed wallets.
    #[cfg(windows)]
    let prompt = format!("{action} {} ORN", review.amount);
    check_session(task.clone(), generation)?;
    let modified = || {
        fs::metadata(&profile.file)
            .and_then(|m| m.modified())
            .map_err(|_| CHANGED)
    };
    let mut opened = modified()?;

    let (mut wallet, enrollment) = unlock(&task, generation, &profile, &prompt, true)?;
    if wallet.address() != profile.address {
        return Err(CHANGED.into());
    }
    if opened != modified()? {
        return Err(CHANGED.into());
    }
    on_open(&profile, &mut wallet)?;
    // It may have written the wallet file itself, holding the lock.
    opened = modified()?;
    let sequence: u64 = review.sequence.parse().map_err(|_| CHANGED)?;
    // One signed before this can only be an earlier payment.
    let earlier = wallet.pending().map(|p| p.order.digest(&profile.genesis.id()));
    let mut signing = Signing::Here(wallet);
    let client = profile.client();
    let sent = send::send_order_checked(
        &client,
        &mut signing,
        profile.genesis.fee,
        Kind::Payment,
        to,
        amount,
        Some(sequence),
        |status, pending| {
            check_request()?;
            review.check(status, pending)?;
            if current(&task, generation, &owner)?.file != profile.file || opened != modified()? {
                return Err(CHANGED.into());
            }
            payment_available(&profile.file)?;
            crate::session(&task).check_payment(generation, &owner)?;
            Ok(())
        },
    );
    let mine = sent.is_ok()
        || signing.pending().is_some_and(|p| p.order.seq == sequence && Some(p.order.digest(&profile.genesis.id())) != earlier);
    if let (true, Signing::Here(wallet)) = (mine, &mut signing) {
        on_signed(&profile, wallet, sequence);
    }
    let sent = sent.map_err(|error| {
        // A signed but unconfirmed order remains in the wallet. The UI
        // must refresh and offer Resume, never retry as a new payment.
        if error.contains(profile.file.to_string_lossy().as_ref()) {
            "Could not update the wallet. Check Activity and Pending before sending again.".into()
        } else if signing.pending().is_some() && error.contains("Press Send again") {
            "A signed order is still waiting. Refresh and check Pending before sending again."
                .to_string()
        } else {
            error
        }
    })?;
    let reference = format!("{owner}/{}", sent.seq);
    let mut warning = (!record(&profile, &owner, &sent, &reference))
        .then_some("Payment final. Refresh to load the network record.");
    if let Some((choice, password)) = enrollment {
        // Enrollment happens only after finality, for the very same file.
        let still_selected = crate::session(&task)
            .check_payment(generation, &owner)
            .is_ok();
        let kept = still_selected
            && current(&task, generation, &owner).is_ok_and(|p| p.file == profile.file)
            && keep_password(&task, generation, &owner, &profile, choice, &password);
        if !kept {
            warning =
                Some("Payment final. Wallet password could not be saved for future approvals.");
        }
    }
    Ok(Receipt {
        reference,
        to: sent.to,
        amount: sent.amount_text,
        fee: sent.fee_text,
        total: money::show(i128::from(sent.amount) + i128::from(sent.fee)),
        seconds: sent.seconds,
        warning,
    })
}

#[tauri::command]
pub async fn submit_payment(
    app: AppHandle,
    generation: u64,
    owner: String,
    review: Review,
) -> Result<Receipt> {
    let task = app.clone();
    let result =
        tauri::async_runtime::spawn_blocking(move || submit(task, generation, owner, review))
            .await
            .map_err(|_| "Result unknown. Check Activity before sending again.")?;
    check_session(app, generation)?;
    result
}

/// What a save added: the name it's under, and for an Orien Network member,
/// their account and how many wallets of theirs it saved.
#[derive(Serialize)]
pub struct Saved {
    name: String,
    person: Option<i64>,
    wallets: usize,
}

/// Saves `address` as a contact. An address that belongs to an Orien Network
/// profile is saved as that person: under their profile's name, which is not
/// chosen here, with every wallet they verify and its Solana address. Only an
/// address without a profile takes `name`.
#[tauri::command]
pub async fn save_recipient(
    app: AppHandle,
    generation: u64,
    owner: String,
    address: String,
    name: Option<String>,
) -> Result<Saved> {
    check_session(app.clone(), generation)?;
    let network = messages::Network::new(&app)?;
    let task = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || -> Result<Saved> {
        let profile = current(&task, generation, &owner)?;
        let address = address.trim();
        let address = if contacts::is_orien(address) {
            address.to_ascii_lowercase()
        } else {
            address.to_owned()
        };
        if address.eq_ignore_ascii_case(&owner)
            || profile.solana_address().as_deref() == Some(address.as_str())
        {
            return Err("That is this wallet’s own address.".into());
        }
        if !contacts::is_orien(&address) && orien_swap::solana::address(&address).is_err() {
            return Err("Enter a valid Orien or Solana address.".into());
        }
        // Ask Orien Network before taking the lock: it can be slow.
        let person = owner_of(&network, &address);
        check_session(task.clone(), generation)?;
        let _writer = writer(&profile)?;
        verify_file::<Vec<contacts::Contact>>(&profile.root.join("contacts.json"))?;
        verify_file::<Vec<contacts::Member>>(&profile.root.join("members.json"))?;
        check_session(task, generation)?;
        match person {
            Ok(Some(person)) => {
                contacts::save_person(&profile.root, person.id, &person.name, &person.wallets)?;
                Ok(Saved { wallets: person.wallets.len(), person: Some(person.id), name: person.name })
            }
            // No profile, or Orien Network couldn't say: the name given. A
            // later refresh brings it in line if it does have a profile.
            found => {
                let Some(name) = name.as_deref().map(str::trim).filter(|n| !n.is_empty()) else {
                    return Err(match found {
                        Err(_) => "Couldn’t reach Orien Network. Try again.",
                        Ok(_) => "Give the contact a name.",
                    }
                    .into());
                };
                contacts::save(&profile.root, name, &address, None)?;
                Ok(Saved { name: name.to_owned(), person: None, wallets: 1 })
            }
        }
    })
    .await
    .map_err(|_| "Could not save contact.")?;
    check_session(app, generation)?;
    result
}

/// Brings Contacts in line with Orien Network: each saved member's name as
/// it is now and every wallet they verify now, and any saved address that
/// belongs to a member becomes that member, with all their wallets. Members
/// whose profiles are gone, or can't be reached, are left as saved. True if
/// Contacts changed.
#[tauri::command]
pub async fn refresh_contacts(app: AppHandle, generation: u64, owner: String) -> Result<bool> {
    check_session(app.clone(), generation)?;
    let network = messages::Network::new(&app)?;
    let task = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || -> Result<bool> {
        let profile = current(&task, generation, &owner)?;
        let saved = contacts::list(&profile.root);
        let known = contacts::members(&profile.root);
        let mut ids: Vec<i64> = known.iter().map(|m| m.id).collect();
        let loose: Vec<&str> = saved
            .iter()
            .map(|c| c.address.as_str())
            .filter(|a| {
                !known.iter().flat_map(|m| &m.wallets).any(|w| {
                    w.address == *a || w.solana.as_deref() == Some(*a)
                })
            })
            .collect();
        for batch in loose.chunks(LOOKUP) {
            let found = messages::decode(
                network
                    .request("POST", "wallets/lookup")
                    .send_json(serde_json::json!({ "addresses": batch })),
                false,
            )?;
            for address in batch {
                if let Some(id) = found["profiles"][*address]["id"].as_i64().filter(|id| *id > 0) {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
            }
        }
        let mut people = Vec::new();
        for id in ids.into_iter().take(100) {
            check_session(task.clone(), generation)?;
            if let Ok(Some(person)) = member(&network, id) {
                people.push(person);
            }
        }
        if people.is_empty() {
            return Ok(false);
        }
        let _writer = writer(&profile)?;
        verify_file::<Vec<contacts::Contact>>(&profile.root.join("contacts.json"))?;
        verify_file::<Vec<contacts::Member>>(&profile.root.join("members.json"))?;
        check_session(task, generation)?;
        let mut changed = false;
        for person in people {
            changed |= contacts::save_person(&profile.root, person.id, &person.name, &person.wallets)?;
        }
        Ok(changed)
    })
    .await
    .map_err(|_| "unavailable")?;
    check_session(app, generation)?;
    result
}

const LOOKUP: usize = 100;

/// An Orien Network member as their profile shows them: their username and
/// the wallets they verify.
struct Person {
    id: i64,
    name: String,
    wallets: Vec<contacts::MemberWallet>,
}

/// The member `address` belongs to, or None if it belongs to nobody (or to
/// someone hidden from you by a block).
fn owner_of(network: &messages::Network, address: &str) -> std::result::Result<Option<Person>, &'static str> {
    let found = messages::decode(
        network
            .request("POST", "wallets/lookup")
            .send_json(serde_json::json!({ "addresses": [address] })),
        false,
    )?;
    let Some(id) = found["profiles"][address]["id"].as_i64().filter(|id| *id > 0) else {
        return Ok(None);
    };
    let Some(person) = member(network, id)? else {
        return Ok(None);
    };
    // Their profile must still list the address that led to them.
    if !person.wallets.iter().any(|w| w.address == address || w.solana.as_deref() == Some(address)) {
        return Err("unavailable");
    }
    Ok(Some(person))
}

/// A member's username and verified wallets, from their profile. None if the
/// profile is gone or hidden from you.
fn member(network: &messages::Network, id: i64) -> std::result::Result<Option<Person>, &'static str> {
    let profile = match network.get(&format!("profiles/{id}")) {
        Err("not-found") => return Ok(None),
        other => other?,
    };
    if profile["account"]["id"].as_i64() != Some(id) {
        return Err("unavailable");
    }
    let Some(name) = profile["account"]["name"].as_str().filter(|n| username(n)) else {
        return Ok(None);
    };
    let mut wallets: Vec<contacts::MemberWallet> = Vec::new();
    for wallet in profile["wallets"].as_array().into_iter().flatten().take(20) {
        let Some(address) = wallet["address"]
            .as_str()
            .map(str::to_ascii_lowercase)
            .filter(|a| contacts::is_orien(a))
        else {
            continue;
        };
        if wallets.iter().any(|w| w.address == address) {
            continue;
        }
        // The same case-sensitive Solana wallet receives both SOL and USDC.
        let solana = wallet["solana_devnet"]
            .as_str()
            .filter(|s| {
                orien_swap::solana::address(s).is_ok_and(|key| orien_swap::solana::is_wallet_key(&key))
            })
            .map(str::to_owned);
        let name = wallet["name"].as_str().map(wallet_name).filter(|n| !n.is_empty());
        wallets.push(contacts::MemberWallet { address, name, solana });
    }
    Ok(Some(Person { id, name: name.to_owned(), wallets }))
}

/// An Orien Network username: 3 to 20 letters, digits or underscores.
fn username(name: &str) -> bool {
    (3..=20).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// A wallet's name as its owner typed it, safe to show: no control or
/// direction characters, and short.
fn wallet_name(text: &str) -> String {
    let shown: String = text.chars().filter(|c| !hidden_mark(*c)).collect();
    shown.trim().chars().take(24).collect::<String>().trim_end().to_owned()
}

#[derive(Serialize)]
pub struct Recipient {
    address: String,
    name: String,
    picture: Option<String>,
}

#[tauri::command]
pub async fn payment_profiles(app: AppHandle, generation: u64, term: String) -> Result<serde_json::Value> {
    check_session(app.clone(), generation)?;
    if !(2..=20).contains(&term.len())
        || !term.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err("invalid".into());
    }
    let login = messages::login(&app)?;
    let results = tauri::async_runtime::spawn_blocking(move || -> Result<serde_json::Value> {
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(10))
            .build();
        let mut get = agent
            .get("https://orien.network/api/market/profiles")
            .query("q", &term);
        if let Some(cookie) = login {
            get = get.set("Cookie", &format!("orien_market={cookie}"));
        }
        let response = get.call().map_err(|_| "unavailable")?;
        let mut body: serde_json::Value =
            serde_json::from_reader(response.into_reader().take(512 * 1024))
                .map_err(|_| "unavailable")?;
        if !body["profiles"].is_array() {
            return Err("unavailable".into());
        }
        Ok(body["profiles"].take())
    }).await.map_err(|_| "unavailable")??;
    check_session(app, generation)?;
    Ok(results)
}

#[tauri::command]
pub async fn find_recipients(
    app: AppHandle,
    generation: u64,
    term: String,
    solana: Option<bool>,
) -> Result<Vec<Recipient>> {
    let profiles = payment_profiles(app.clone(), generation, term).await?;
    let mut results = Vec::new();
    for profile in profiles.as_array().ok_or("unavailable")? {
        let Some(person) = profile["name"].as_str() else {
            continue;
        };
        for wallet in profile["wallets"].as_array().into_iter().flatten() {
            // Only select the verified address for this rail. The same
            // case-sensitive Solana wallet receives both SOL and USDC.
            let address = if solana.unwrap_or(false) {
                wallet["solana_devnet"]
                    .as_str()
                    .filter(|s| {
                        orien_swap::solana::address(s)
                            .is_ok_and(|key| orien_swap::solana::is_wallet_key(&key))
                    })
                    .map(str::to_owned)
            } else {
                wallet["address"]
                    .as_str()
                    .filter(|a| contacts::is_orien(a))
                    .map(str::to_ascii_lowercase)
            };
            let Some(address) = address else { continue };
            let name = wallet["name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map_or_else(|| person.to_owned(), |w| format!("{person} · {w}"));
            results.push(Recipient {
                name,
                address,
                picture: profile["picture"].as_str().map(str::to_owned),
            });
        }
    }
    let mut state = crate::session(&app);
    state.check(generation)?;
    for recipient in &results {
        state
            .payment_names
            .record(&recipient.address, recipient.name.split(" · ").next());
    }
    Ok(results)
}

#[derive(Deserialize, Serialize)]
pub struct RecipientProfile {
    /// Their account: an address with one is saved as that person.
    id: Option<i64>,
    name: String,
    wallet_name: Option<String>,
    picture: Option<String>,
    /// What they wear from the Rays shop, when the Market says so (left
    /// out when it doesn't, so the app keeps what it has seen elsewhere).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    look: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct Lookup {
    profiles: std::collections::HashMap<String, RecipientProfile>,
}

/// Only return the public fields needed for names and avatars, including
/// accounts that use a generated avatar instead of an uploaded picture.
#[tauri::command]
pub async fn recipient_pictures(
    app: AppHandle,
    generation: u64,
    addresses: Vec<String>,
) -> Result<std::collections::HashMap<String, RecipientProfile>> {
    check_session(app.clone(), generation)?;
    let addresses: Vec<String> = addresses
        .iter()
        .map(|a| a.trim())
        .filter_map(|a| {
            if contacts::is_orien(a) {
                Some(a.to_ascii_lowercase())
            } else {
                // SOL and USDC share case-sensitive Solana addresses.
                orien_swap::solana::address(a).ok().map(|_| a.to_owned())
            }
        })
        .take(100)
        .collect();
    if addresses.is_empty() {
        return Ok(Default::default());
    }
    let login = messages::login(&app)?;
    let requested = addresses.clone();
    let found = tauri::async_runtime::spawn_blocking(move || -> Result<Lookup> {
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(10))
            .build();
        let mut post = agent.post("https://orien.network/api/market/wallets/lookup");
        if let Some(cookie) = login {
            post = post.set("Cookie", &format!("orien_market={cookie}"));
        }
        let response = post
            .send_json(serde_json::json!({ "addresses": addresses }))
            .map_err(|_| "unavailable")?;
        serde_json::from_reader(response.into_reader().take(512 * 1024))
            .map_err(|_| "unavailable".into())
    })
    .await
    .map_err(|_| "unavailable")?;
    let mut state = crate::session(&app);
    state.check(generation)?;
    let profiles = found?.profiles;
    for address in requested {
        state
            .payment_names
            .record(&address, profiles.get(&address).map(|p| p.name.as_str()));
    }
    Ok(profiles)
}

#[cfg(test)]
mod tests {
    #[test]
    fn password_source_order() {
        use super::resolve_password as pick;
        use zeroize::Zeroizing as Z;
        let some = |s: &str| Some(Z::new(s.to_string()));
        let got = |p: Option<Z<String>>| p.map(|p| p.to_string());
        assert_eq!(got(pick(some("t"), some("s"), some("d"), some("b"))), Some("t".into()));
        assert_eq!(got(pick(None, some("s"), some("d"), some("b"))), Some("s".into()));
        assert_eq!(got(pick(None, None, some("d"), some("b"))), Some("d".into()));
        assert_eq!(got(pick(None, None, None, some("b"))), Some("b".into()));
        assert_eq!(got(pick(None, None, None, None)), None);
        // An empty device entry is an opt-out of the 1.x entry.
        assert_eq!(got(pick(None, None, some(""), some("b"))), None);
    }

    use super::*;
    use orien_crypto::{Hash32, ots};
    use orien_ledger::{Order, Signature};

    #[test]
    fn member_names_come_from_the_profile_and_are_safe_to_show() {
        assert!(username("maya_k") && username("Bob") && !username("ab") && !username("Maya K"));
        assert!(!username("m\u{202e}aya") && !username(&"x".repeat(21)));
        assert_eq!(wallet_name("  Savings\u{202e}\n "), "Savings");
        assert_eq!(wallet_name("A very long wallet name that goes on"), "A very long wallet name");
    }

    #[test]
    fn approval_names_stay_bound_to_addresses() {
        let address = "ab".repeat(32);
        let mut names = NetworkNames::default();
        names.record(&address, Some("Alice_8"));
        assert_eq!(
            approval_label(&address, names.get(&address)),
            "@Alice_8 (abababab…ababab)"
        );
        assert_eq!(
            approval_label(&address, Some("Alice Smith")),
            "Alice Smith (abababab…ababab)"
        );
        assert_eq!(
            approval_label(&address, Some("Alice\u{202e}fee")),
            "abababab…ababab"
        );
        assert_eq!(names.get("different"), None);
        names.record(&address, None);
        assert_eq!(names.get(&address), None);
        names.record(&address, Some("Alice\nTo Bob"));
        assert_eq!(names.get(&address), None);
    }

    fn review() -> Review {
        Review {
            to: "cd".repeat(32),
            amount: "5".into(),
            fee: "0.005".into(),
            sequence: "7".into(),
            balance: Some("10".into()),
            resume: None,
        }
    }

    fn status() -> AccountStatus {
        AccountStatus {
            views: vec![],
            seq: 7,
            proven: None,
            signer: None,
            spendable: Some(10_000_000_000),
            locks: vec![],
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_orn_uses_native_approval_only_in_the_packaged_app() {
        let file = Path::new("synthetic.wallet");
        let expected = if tauri::is_dev() || cfg!(feature = "live") {
            "unavailable"
        } else {
            "device"
        };
        assert_eq!(approval(), expected);
        assert!(available(file).is_err(), "unrelated writers stay disabled");
    }

    #[test]
    fn profile_writer_does_not_queue_a_second_approval() {
        let root = std::env::temp_dir().join(format!("orien-lock-{}", getrandom::u64().unwrap()));
        let first = lock_profile(&root).unwrap();
        assert_eq!(lock_profile(&root).unwrap_err(), BUSY);
        drop(first);
        drop(lock_profile(&root).unwrap());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn validates_canonical_review_and_rechecks_spendable_balance() {
        let fees = money::fees(GENESIS);
        let owner = Hash32([0xab; 32]);
        assert!(review().validate(owner, fees).is_ok());
        for bad in [
            Review {
                to: owner.to_string(),
                ..review()
            },
            Review {
                to: MINT.to_string(),
                ..review()
            },
            Review {
                amount: "0".into(),
                ..review()
            },
            Review {
                amount: "5.0000000001".into(),
                ..review()
            },
            Review {
                fee: "0".into(),
                ..review()
            },
            Review {
                balance: Some("5".into()),
                ..review()
            },
        ] {
            assert!(bad.validate(owner, fees).is_err());
        }
        assert!(review().check(&status(), &[]).is_ok());
        assert!(
            review()
                .check(&AccountStatus { seq: 8, ..status() }, &[])
                .is_err()
        );
        assert!(
            review()
                .check(
                    &AccountStatus {
                        spendable: None,
                        ..status()
                    },
                    &[]
                )
                .is_err()
        );
        assert!(
            review()
                .check(
                    &AccountStatus {
                        spendable: Some(1),
                        ..status()
                    },
                    &[]
                )
                .is_err()
        );
    }

    #[test]
    fn resume_only_accepts_the_one_matching_order_and_never_signs_afresh() {
        // Synthetic fields only. No wallet, key, actual signature or client.
        let pending = Unfinished {
            digest: Hash32([4; 32]),
            stake: 1,
            signed: SignedOrder {
                order: Order {
                    kind: Kind::Payment,
                    from: Hash32([0xab; 32]),
                    to: Hash32([0xcd; 32]),
                    seq: 7,
                    amount: 5_000_000_000,
                    max_fee: 5_000_000,
                    next_key: Hash32([0; 32]),
                    spare: Hash32([0; 32]),
                },
                signature: Signature::Key(ots::Signature {
                    pub_seed: [0; ots::N],
                    chains: [[0; ots::N]; ots::CHAINS],
                }),
            },
        };
        let one = std::slice::from_ref(&pending);
        let resume = Review {
            resume: Some(pending.digest.to_string()),
            ..review()
        };
        assert!(resume.check(&status(), one).is_ok());
        assert!(review().check(&status(), one).is_err());
        assert!(resume.check(&status(), &[]).is_err());
        assert!(
            resume
                .check(&status(), &[pending.clone(), pending.clone()])
                .is_err()
        );
        assert!(
            Review {
                to: "aa".repeat(32),
                ..resume
            }
            .check(&status(), one)
            .is_err()
        );
    }
}
