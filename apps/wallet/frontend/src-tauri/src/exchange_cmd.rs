//! The Tauri side of Orien Exchange: the session, the approval and the
//! Market calls around `exchange.rs`, which holds all the rules.
//!
//! What asks the person: placing a buy order, selling a part and finishing
//! a sale that was waiting (each opens the wallet, as sending does), and
//! "Find my funds". Everything else (reading the book, stepping orders,
//! cancelling, returning leftovers from the journal) needs no approval.
use crate::{
    approval, check_session,
    exchange::{
        self, APPROVAL, Env, KeptOrder, Market, NewBuy, OrderRole, OrderStage, View,
        offers::{self, sales::{self, Sells}},
    },
    messages::Network,
    money, payments,
    profile::Profile,
    send,
};
#[cfg(not(target_os = "macos"))]
use crate::payment_auth::Remember;
use orien_crypto::Hash32;
use orien_ledger::{Fees, Kind, SignedOrder};
use orien_net::{
    client::{Client, Selling},
    keys::{OpenError, Wallet},
    unlock::Signing,
};
use orien_swap::{
    sol::FEE,
    solana::{self, Keypair, Solana},
    swap::{LockRef, LockState, Orien, Waiting},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{io::Read, sync::Mutex, time::Duration};
use tauri::AppHandle;
use zeroize::Zeroizing;

type Result<T> = std::result::Result<T, String>;

// ---- The Market, through the signed-in Orien Network session ----------------

struct Session(Network);

/// What the exchange commands reach the Market through: the signed-in
/// session, or a stand-in on a test network (`e2e`).
pub(crate) trait Board: Market + Send {
    fn signed_in(&self) -> bool;
}

impl Board for Session {
    fn signed_in(&self) -> bool {
        self.0.signed_in()
    }
}

/// What the Market knows of the signed-in account's trades: nothing when
/// signed out, or from a Market that doesn't say. None when it can't be
/// reached.
pub fn trades(app: &AppHandle) -> Option<crate::activity::Trades> {
    let network = Network::new(app).ok()?;
    if !network.signed_in() {
        return Some(Default::default());
    }
    match network.request("GET", crate::activity::TRADES).call() {
        Err(ureq::Error::Status(401 | 404, _)) => Some(Default::default()),
        said => answer(said).ok().map(|said| crate::activity::Trades::from_market(&said)),
    }
}

/// Said when the Market couldn't be asked, or its answer was lost.
pub const UNREACHED: &str = "Orien Network can't be reached. Check your internet connection.";

fn answer(result: std::result::Result<ureq::Response, ureq::Error>) -> Result<Value> {
    match result {
        Ok(response) => serde_json::from_reader(response.into_reader().take(1024 * 1024))
            .map_err(|_| "Orien Network sent an answer this app can't read.".to_string()),
        Err(ureq::Error::Status(401, _)) => Err("signed-out".into()),
        Err(ureq::Error::Status(code, response)) => {
            let said = serde_json::from_reader::<_, Value>(response.into_reader().take(4096)).unwrap_or_default();
            match said["error"].as_str() {
                // The Market's own answer: what it says.
                Some(error) => Err(error.to_owned()),
                // A gateway's (502, 504…) with no word from the Market:
                // whether it did it isn't known, so not reached, never refused.
                None if code >= 500 => Err(UNREACHED.into()),
                None => Err("Orien Network refused that.".into()),
            }
        }
        Err(_) => Err(UNREACHED.into()),
    }
}

impl Market for Session {
    fn register_book_order(&self, order_pubkey: &str, secrets: &[String]) -> Result<i64> {
        let said = answer(self.0.request("POST", "books").send_json(json!({ "order_pubkey": order_pubkey, "secrets": secrets })))?;
        said["order"]["id"].as_i64().ok_or_else(|| "The Market did not return the order ID.".into())
    }
    fn my_book_orders(&self) -> Result<Value> {
        answer(self.0.request("GET", "books/mine").call())
    }
    fn reserve_book_part(&self, id: i64, seller_sol: &str, wallet: &str, orn: u64) -> Result<Value> {
        let said = answer(
            self.0
                .request("POST", &format!("books/{id}/reserve"))
                .send_json(json!({ "seller_sol": seller_sol, "wallet": wallet, "orn": orn })),
        )?;
        Ok(said["part"].clone())
    }
    fn board_get(&self, path: &str) -> Result<Value> {
        answer(self.0.request("GET", path).call())
    }
    fn board_post(&self, path: &str, body: Value) -> Result<Value> {
        answer(self.0.request("POST", path).send_json(body))
    }
    fn report_book_fill(&self, part: i64, lock_from: &str, lock_seq: u64) -> Result<Value> {
        let said = answer(
            self.0
                .request("POST", &format!("books/parts/{part}/fill"))
                .send_json(json!({ "lock_from": lock_from, "lock_seq": lock_seq })),
        )?;
        Ok(said["part"].clone())
    }
}

// ---- Orien, as the exchange reaches it -----------------------------------------

/// This wallet on Orien: the network's client, and, once the person has
/// approved, the wallet to sign locks with. Without it, a lock is refused
/// with `APPROVAL` and the order waits to be finished.
struct Ledger<'a> {
    client: &'a Client,
    me: Hash32,
    fees: Fees,
    network: String,
    epoch_seconds: u64,
    signing: Option<Mutex<Signing>>,
    /// The wallet's folder: its lock is held from reading the account to
    /// sending, so no other copy (an ORN payment, another swap) signs at
    /// the same number in between. None: the command running this already
    /// holds it.
    root: Option<std::path::PathBuf>,
    /// The wallet file, read for a payment pending in it.
    file: std::path::PathBuf,
    /// How long to wait for that lock, in quarter seconds: a command the
    /// person is watching waits ten seconds; background steps, which hold
    /// a list meanwhile, a second, then try next round.
    waits: u32,
    /// The open wallet's own Solana key, for fees of claims it sends itself.
    sol_key: Option<Zeroizing<[u8; 32]>>,
}

impl<'a> Ledger<'a> {
    fn new(client: &'a Client, profile: &Profile, signing: Option<Signing>) -> Ledger<'a> {
        Ledger {
            client,
            me: profile.address,
            fees: profile.genesis.fee,
            network: profile.genesis.id().to_string(),
            epoch_seconds: profile.genesis.epoch_seconds,
            sol_key: match &signing {
                Some(Signing::Here(wallet)) => Some(Zeroizing::new(wallet.solana_devnet_secret())),
                _ => None,
            },
            signing: signing.map(Mutex::new),
            waits: 40,
            root: Some(profile.root.clone()),
            file: profile.file.clone(),
        }
    }

    /// A `Ledger` for a command that holds the wallet's lock itself.
    fn under_writer(client: &'a Client, profile: &Profile, signing: Signing) -> Ledger<'a> {
        Ledger { root: None, ..Ledger::new(client, profile, Some(signing)) }
    }

    fn send(&self, kind: Kind, to: Hash32, amount: u64, at: Option<u64>) -> anyhow::Result<send::Sent> {
        let Some(signing) = &self.signing else { anyhow::bail!(APPROVAL) };
        let mut wallet = signing.lock().unwrap_or_else(|e| e.into_inner());
        // Another payment or swap of this wallet is signing: wait a little
        // for it, then leave this one for the next round.
        let mut held = None;
        if let Some(root) = &self.root {
            for _ in 0..self.waits {
                match crate::payments::lock_profile(root) {
                    Ok(lock) => {
                        held = Some(lock);
                        break;
                    }
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(250)),
                }
            }
            if held.is_none() {
                anyhow::bail!("this wallet is busy with another payment; trying again shortly");
            }
        }
        // Opened before the lock was ours: another payment may have signed
        // since. Signed from what the file says now (the lock is held here,
        // or by the command running this).
        wallet.reload()?;
        let sent = send::send_order_at(self.client, &mut wallet, self.fees, kind.clone(), to, amount, at).map_err(anyhow::Error::msg)?;
        // That finished an earlier payment instead: now send this one.
        if sent.earlier {
            return send::send_order_at(self.client, &mut wallet, self.fees, kind, to, amount, at).map_err(anyhow::Error::msg);
        }
        Ok(sent)
    }
}

impl Orien for Ledger<'_> {
    fn network(&self) -> String {
        self.network.clone()
    }
    fn me(&self) -> Hash32 {
        self.me
    }
    fn epoch(&self) -> anyhow::Result<u64> {
        self.client.follow();
        Ok(self.client.epoch())
    }
    fn latest_epoch(&self) -> anyhow::Result<u64> {
        self.client.follow();
        let head = self.client.head();
        let passed = exchange::now().saturating_sub(head.time) / self.epoch_seconds.max(1);
        Ok(head.epoch + passed)
    }
    fn epoch_seconds(&self) -> u64 {
        self.epoch_seconds
    }
    fn seconds_into_epoch(&self) -> Option<u64> {
        self.client.follow();
        Some(exchange::now().saturating_sub(self.client.head().time) % self.epoch_seconds.max(1))
    }
    fn next_seq(&self) -> anyhow::Result<u64> {
        let status = self.client.account(&self.me, 0);
        if status.views.iter().all(Option::is_none) {
            anyhow::bail!("no validator could be reached");
        }
        // A payment signed here and not yet final is finished before
        // anything new is signed, so the next order comes after it.
        let pending = self
            .signing
            .as_ref()
            .and_then(|s| s.lock().unwrap_or_else(|e| e.into_inner()).pending().map(|signed| signed.order.seq + 1));
        Ok(pending.map_or(status.seq, |after| after.max(status.seq)))
    }
    fn proven(&self, lock: &LockRef) -> anyhow::Result<LockState> {
        let proven = self
            .client
            .proven_lock(&lock.from, lock.seq)
            .ok_or_else(|| anyhow::anyhow!("the validators have not proven the locked ORN yet; trying again"))?;
        Ok(LockState {
            epoch: proven.epoch,
            waiting: proven.made.map(|e| Waiting { to: e.to, amount: e.amount, hash: e.hash, until: e.until }),
            secret: proven.secret,
        })
    }
    fn lock(&self, seq: u64, to: &Hash32, amount: u64, hash: [u8; 32], until: u64) -> anyhow::Result<LockRef> {
        let sent = self.send(Kind::Lock { hash, until }, *to, amount, Some(seq))?;
        Ok(LockRef { from: self.me, seq: sent.seq })
    }
    fn still_waiting(&self, lock: &LockRef) -> anyhow::Result<Option<bool>> {
        let now = self.client.locked(&lock.from, lock.seq, &[0; 32]);
        if now.answered == 0 {
            anyhow::bail!("no validator could be reached");
        }
        Ok(if now.secret.is_some() {
            Some(false)
        } else if now.agreed {
            Some(now.waiting.is_some())
        } else {
            None
        })
    }
    fn sol_key(&self) -> Option<[u8; 32]> {
        self.sol_key.as_deref().copied()
    }
    fn pending_lock(&self) -> Option<(u64, [u8; 32])> {
        // Without the wallet open (the background steps), read from its
        // file: a lock signed and not final must never be forgotten.
        let signed = match &self.signing {
            Some(signing) => signing.lock().unwrap_or_else(|e| e.into_inner()).pending().cloned(),
            None => Wallet::peek_pending(&self.file).ok().flatten(),
        }?;
        match signed.order.kind {
            Kind::Lock { hash, .. } => Some((signed.order.seq, hash)),
            _ => None,
        }
    }
    fn claim(&self, lock: &LockRef, payee: &Hash32, amount: u64, secret: [u8; 32]) -> anyhow::Result<()> {
        self.send(Kind::Claim { from: lock.from, seq: lock.seq, secret }, *payee, amount, None)?;
        Ok(())
    }
}

/// Said when the wallet's own numbers couldn't be read from the network.
const BALANCE: &str = "Couldn't read this wallet's balance just now. Try again in a moment.";

impl Ledger<'_> {
    /// The open wallet's key number `index`, for what is made from the words.
    fn order_key(&self, index: u32) -> Option<[u8; 32]> {
        match &*self.signing.as_ref()?.lock().unwrap_or_else(|e| e.into_inner()) {
            Signing::Here(wallet) => Some(wallet.order_key(index)),
            Signing::Unlocked { .. } => None,
        }
    }

    /// What this wallet signed and hasn't seen final yet, from its file.
    fn pending(&self) -> Result<Option<SignedOrder>> {
        Wallet::peek_pending(&self.file).map_err(|e| e.to_string())
    }
}

impl Sells for Ledger<'_> {
    fn fees(&self) -> Fees {
        self.fees
    }
    fn spendable(&self) -> Result<u64> {
        let next = Wallet::peek(&self.file).map_or(0, |(_, next)| next);
        let units = self.client.account(&self.me, next).spendable.ok_or(BALANCE)?;
        Ok(units.clamp(0, u64::MAX.into()) as u64)
    }
    fn selling(&self) -> Result<Selling> {
        self.client.sales(&self.me).map_err(|_| "Couldn't read this wallet's sell orders from the Orien network just now. Try again in a moment.".into())
    }
    fn not_open_yet(&self) -> bool {
        self.client.follow();
        !self.client.committee().selling()
    }
    fn sell(&self, seq: u64, agent: &Hash32, amount: u64, root: [u8; 32], until: u64) -> anyhow::Result<()> {
        self.send(Kind::Sell { root, until }, *agent, amount, Some(seq)).map(|_| ())
    }
    fn withdraw(&self, seq: u64) -> anyhow::Result<()> {
        self.send(Kind::Withdraw { seq }, self.me, 0, None).map(|_| ())
    }
    fn signed_sale(&self) -> Result<Option<(Hash32, [u8; 32])>> {
        Ok(self.pending()?.and_then(|signed| match signed.order.kind {
            Kind::Sell { root, .. } => Some((signed.order.to, root)),
            _ => None,
        }))
    }
    fn never_made(&self, seq: u64) -> Result<bool> {
        // Every command that signs holds this from before it saves a sale
        // until it has ended: free, none is left that could still sign one.
        let _held = match &self.root {
            Some(root) => match crate::payments::lock_profile(root) {
                Ok(held) => Some(held),
                Err(_) => return Ok(false),
            },
            None => None,
        };
        if self.pending()?.is_some_and(|signed| signed.order.seq == seq && matches!(signed.order.kind, Kind::Sell { .. })) {
            return Ok(false);
        }
        // Signed all the same, with the wallet's file put back since: then
        // validators hold an order at its number that isn't final.
        let status = self.client.account(&self.me, 0);
        if status.spendable.is_none() {
            return Err(BALANCE.into());
        }
        Ok(status.seq > seq || status.locks.is_empty())
    }
}

// ---- Shared pieces ------------------------------------------------------------------

/// What every command runs with: this wallet's profile, the Market and Solana.
struct Context {
    profile: Profile,
    market: Box<dyn Board>,
    sol: Solana,
    cluster: &'static str,
}

impl Context {
    fn env(&self) -> Env<'_> {
        Env { dir: &self.profile.root, sol: &self.sol, cluster: self.cluster, market: &*self.market }
    }
}

fn context(app: &AppHandle, generation: u64, owner: &str) -> Result<Context> {
    let profile = payments::current(app, generation, owner)?;
    let cluster = exchange::cluster();
    Ok(Context { market: Box::new(Session(Network::new(app).map_err(str::to_string)?)), sol: exchange::solana_for(cluster), cluster, profile })
}


/// One approval covers a whole market order (1.x): its parts, asked one
/// after another with the same `batch` (made by the window for that one
/// order), follow within this long of the last, for the same wallet in the
/// same session. Anything else asks again. Kept only in memory, briefly.
const ONE_ORDER: std::time::Duration = std::time::Duration::from_secs(60);
#[allow(clippy::type_complexity)]
static APPROVED: std::sync::Mutex<Option<(String, u64, String, std::time::Instant, Option<Zeroizing<String>>)>> = std::sync::Mutex::new(None);

fn approved_just_now(file: &str, generation: u64, batch: Option<&str>) -> Option<Option<Zeroizing<String>>> {
    let batch = batch.filter(|b| !b.is_empty())?;
    let mut guard = APPROVED.lock().unwrap_or_else(|p| p.into_inner());
    match guard.as_mut() {
        Some((f, g, b, at, password)) if f == file && *g == generation && b == batch && at.elapsed() < ONE_ORDER => {
            // The next part keeps the window open as long as parts follow.
            *at = std::time::Instant::now();
            Some(password.clone())
        }
        Some(_) => {
            *guard = None;
            None
        }
        None => None,
    }
}

/// Like `open_wallet`, and also the password that opened it (none for a
/// wallet without one). `batch` names the market order a part belongs to.
fn unlocked(app: &AppHandle, generation: u64, profile: &Profile, prompt: &str, password: Option<String>) -> Result<(Wallet, Option<Zeroizing<String>>)> {
    unlocked_in(app, generation, profile, prompt, password, None)
}

fn unlocked_in(app: &AppHandle, generation: u64, profile: &Profile, prompt: &str, password: Option<String>, batch: Option<&str>) -> Result<(Wallet, Option<Zeroizing<String>>)> {
    if cfg!(feature = "live") {
        return Err("Open the bundled Mac app to approve this.".into());
    }
    let file = profile.file.to_string_lossy().to_string();
    if let Some(kept) = approved_just_now(&file, generation, batch)
        && let Ok(wallet) = Wallet::open(&profile.file, kept.as_ref().map(|p| p.as_str()))
        && wallet.address() == profile.address
    {
        return Ok((wallet, kept));
    }
    let (wallet, used) = unlocked_now(app, generation, profile, prompt, password)?;
    *APPROVED.lock().unwrap_or_else(|p| p.into_inner()) = batch
        .filter(|b| !b.is_empty())
        .map(|b| (file, generation, b.to_string(), std::time::Instant::now(), used.clone()));
    Ok((wallet, used))
}

#[cfg(target_os = "macos")]
fn unlocked_now(app: &AppHandle, generation: u64, profile: &Profile, prompt: &str, _password: Option<String>) -> Result<(Wallet, Option<Zeroizing<String>>)> {
    // Use only the native approval prompt on Mac, never a webview password.
    let opened = payments::mac::open(app, generation, profile, &alert_text(prompt), payments::mac::Purpose::Signing)?;
    Ok((opened.wallet, opened.password))
}

#[cfg(not(target_os = "macos"))]
fn unlocked_now(app: &AppHandle, generation: u64, profile: &Profile, prompt: &str, password: Option<String>) -> Result<(Wallet, Option<Zeroizing<String>>)> {
    // In the person's language, as the alerts are (`exchange_alert_language`).
    let prompt = &alert_text(prompt);
    crate::authenticate(prompt).map_err(|_| "Approval cancelled.".to_string())?;
    check_session(app.clone(), generation)?;
    let owner = profile.address.to_string();
    let typed = password.filter(|p| !p.is_empty()).map(Zeroizing::new);
    let was_typed = typed.is_some();
    let known = payments::password_sources(app, generation, profile, &owner, typed, true)?;
    check_session(app.clone(), generation)?;
    let (wallet, used) = match Wallet::open(&profile.file, known.as_ref().map(|p| p.as_str())) {
        Ok(wallet) => (wallet, known),
        Err(e) => {
            let open = e.downcast_ref::<OpenError>().ok_or_else(|| "Could not open the selected wallet.".to_string())?;
            if was_typed {
                return Err(open_error(open).into());
            }
            // Nothing remembered (or what was is out of date): ask here, in
            // the native prompt, which carries the remember choice.
            let (entered, remember) = match crate::device::payment_password(app, alert_text(&format!("Unlock your wallet to {prompt}."))) {
                Ok(answer) => answer,
                Err(e) if e == "unavailable" => return Err(open_error(open).into()),
                Err(_) => return Err("Approval cancelled.".into()),
            };
            let entered = Zeroizing::new(entered);
            check_session(app.clone(), generation)?;
            let wallet = Wallet::open(&profile.file, Some(&entered)).map_err(|_| "Could not unlock this wallet. Check your password.".to_string())?;
            if wallet.address() == profile.address && remember != Remember::Never && wallet.has_password() {
                payments::keep_password(app, generation, &owner, profile, remember, &entered);
            }
            (wallet, Some(entered))
        }
    };
    if wallet.address() != profile.address {
        return Err("The wallet changed. Try again.".into());
    }
    payments::verify_addresses(profile, &wallet);
    Ok((wallet, used))
}

fn open_error(e: &OpenError) -> &'static str {
    match e {
        OpenError::NeedsPassword => "password: needed",
        OpenError::WrongPassword => "password: wrong",
    }
}

/// Opens the wallet for an offer's stored approval: a signing copy for
/// Orien and a second one to read keys from. Only for the offer it was kept for.
fn open_granted<'a>(ctx: &'a Context, client: &'a Client, password: Option<&str>) -> Option<offers::Granted<'a>> {
    let open = || Wallet::open(&ctx.profile.file, password).ok().filter(|w| w.address() == ctx.profile.address);
    let (signing, reader) = (open()?, open()?);
    let fee_secret = reader.solana_secret();
    let own_secret = reader.solana_devnet_secret();
    Some(offers::Granted {
        orien: Box::new(Ledger { waits: 4, ..Ledger::new(client, &ctx.profile, Some(Signing::Here(signing))) }),
        order_key: Box::new(move |i| reader.order_key(i)),
        fee_secret,
        own_secret,
    })
}

/// Opens the wallet again with the password that just opened it, to read
/// its keys a second time.
fn opened(profile: &Profile, password: Option<&str>) -> Result<Wallet> {
    let wallet = Wallet::open(&profile.file, password.filter(|p| !p.is_empty())).map_err(|e| {
        e.downcast_ref::<OpenError>().map_or("Could not open the selected wallet.", open_error).to_string()
    })?;
    if wallet.address() != profile.address {
        return Err("The wallet changed. Try again.".into());
    }
    Ok(wallet)
}

/// The wallet's own Solana address and its key, as 1.x's `ensureOwnSol`:
/// refunds, payouts and payments always use it. Saved for the window too
/// when this copy hadn't saved it yet, so it is never asked for.
fn own_sol(profile: &Profile, wallet: &Wallet) -> (String, [u8; 32]) {
    let secret = wallet.solana_devnet_secret();
    let address = solana::text(&Keypair::from_secret(&secret).pubkey());
    if profile.solana_address().as_deref() != Some(address.as_str()) {
        let _ = crate::wallets::cache_address(&profile.root, wallet);
    }
    (address, secret)
}

/// Looks quietly for SOL left at this wallet's derived buy order addresses
/// and sends it back: the first time the wallet is open in a session, then
/// every few hours. Says nothing and never fails the action it rides on; a
/// found sum is told once, by `exchange_mine`.
fn scan_quietly(ctx: &Context, owner: &str, generation: u64, wallet: &Wallet) {
    static SEEN: std::sync::Mutex<Vec<(String, u64)>> = std::sync::Mutex::new(Vec::new());
    let first = {
        let mut seen = SEEN.lock().unwrap_or_else(|p| p.into_inner());
        let key = (owner.to_string(), generation);
        if seen.contains(&key) {
            false
        } else {
            seen.retain(|(o, _)| o != owner);
            seen.push(key);
            true
        }
    };
    let keys = |i: u32| wallet.order_key(i);
    let (own, secret) = own_sol(&ctx.profile, wallet);
    let _ = exchange::auto_scan(&ctx.env(), owner, &keys, Some(&own), Some(secret), first);
}

async fn run<T: Send + 'static>(app: AppHandle, generation: u64, work: impl FnOnce(&AppHandle) -> Result<T> + Send + 'static) -> Result<T> {
    check_session(app.clone(), generation)?;
    let task = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || work(&task)).await.map_err(|_| "unavailable".to_string())?;
    check_session(app, generation)?;
    result
}

fn mine(ctx: &Context, owner: &str, all: Vec<KeptOrder>) -> Vec<View> {
    let mut orders: Vec<&KeptOrder> =
        all.iter().filter(|o| o.book && o.belongs_to(owner, &ctx.profile.file) && o.cluster == ctx.cluster).collect();
    orders.sort_by_key(|o| std::cmp::Reverse(o.created));
    orders.into_iter().map(exchange::view).collect()
}

// ---- The book --------------------------------------------------------------------------

fn orn_units(v: &Value) -> u64 {
    v.as_u64().unwrap_or(0)
}

fn per_orn(lamports: u64, orn: u64) -> String {
    if orn == 0 {
        return "0".into();
    }
    // SOL for one whole ORN (1,000,000,000 units).
    let price = lamports as f64 / orn as f64;
    let text = format!("{price:.9}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    id: i64,
    seller: String,
    name: Option<String>,
    orn: String,
    sol: String,
    orn_total: String,
    sol_total: String,
    price: String,
    order_pubkey: String,
    expiry: i64,
    mine: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    open: bool,
    signed_in: bool,
    sol_usd: Option<f64>,
    max_order_sol: String,
    min_part_sol: String,
    /// What taking one sell offer, or making one buy order, needs from this
    /// wallet's Solana balance besides the SOL for the ORN.
    take_extra_sol: Option<String>,
    order_extra_sol: Option<String>,
    /// This wallet's own Solana balance, read here too so the ticket never
    /// waits on the wallet's asset list to know what it can spend.
    own_sol: Option<String>,
    filler_ready: bool,
    offers: Vec<Offer>,
    #[serde(skip)]
    filler: Option<String>,
}

fn read_book(session: &dyn Board, owner: &str) -> Result<Book> {
    let list = session.board_get("swaps?coins=sol&sides=buy")?;
    let offers = list["offers"]
        .as_array()
        .map(|all| {
            all.iter()
                .filter(|o| o["book"].as_bool() == Some(true) && o["order_pubkey"].is_string())
                .map(|o| {
                    let (left, left_sol) = (orn_units(&o["orn"]), orn_units(&o["lamports"]));
                    Offer {
                        id: o["id"].as_i64().unwrap_or(0),
                        // The Market sends the account number here.
                        seller: o["seller"].as_i64().map(|n| n.to_string()).or_else(|| o["seller"].as_str().map(str::to_string)).unwrap_or_default(),
                        name: o["seller_name"].as_str().map(str::to_string),
                        orn: money::show(left as i128),
                        sol: exchange::show_sol(left_sol),
                        orn_total: money::show(orn_units(&o["orn_total"]) as i128),
                        sol_total: exchange::show_sol(orn_units(&o["lamports_total"])),
                        price: per_orn(left_sol, left),
                        order_pubkey: o["order_pubkey"].as_str().unwrap_or_default().to_string(),
                        expiry: o["expiry"].as_i64().unwrap_or(0),
                        // This wallet's own buy order: the Orien address it buys to.
                        mine: o["buyer_orien"].as_str() == Some(owner),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let filler = list["book_filler"].as_str().map(str::to_string);
    Ok(Book {
        open: true,
        signed_in: session.signed_in(),
        sol_usd: list["solana"]["usd"].as_f64(),
        max_order_sol: exchange::show_sol(list["max_order_lamports"].as_u64().unwrap_or(exchange::MAX_ORDER_LAMPORTS)),
        min_part_sol: exchange::show_sol(orien_swap::book::MIN_PART),
        take_extra_sol: None,
        order_extra_sol: None,
        own_sol: None,
        filler_ready: filler.is_some(),
        offers,
        filler,
    })
}

/// How long the order book waits for what Solana says of this wallet, once
/// the Market has given the orders.
const BESIDE_BOOK: Duration = Duration::from_millis(1500);

/// What `ask` finds out, on a thread of its own.
fn beside<T: Send + 'static>(ask: impl FnOnce() -> T + Send + 'static) -> std::sync::mpsc::Receiver<T> {
    let (tell, answer) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let _ = tell.send(ask());
    });
    answer
}

/// The last balance read of each Solana address, for when the next one is slow.
static OWN_SOL: Mutex<std::collections::BTreeMap<String, u64>> = Mutex::new(std::collections::BTreeMap::new());

/// The SOL `sol` says is at `address`, kept for next time.
fn read_own_sol(sol: &Solana, address: &str) -> Option<u64> {
    let balance = solana::address(address).ok().and_then(|key| sol.balance(&key).ok())?;
    OWN_SOL.lock().unwrap_or_else(|p| p.into_inner()).insert(address.into(), balance);
    Some(balance)
}

/// The order book as `read` has it, with this wallet's SOL and the extras
/// asked for meanwhile: Solana being slow or busy never holds the orders
/// back. What isn't there `wait` after them is left out this time, but for a
/// balance known from before.
fn book_with(read: impl FnOnce() -> Result<Book>, own: Option<(Solana, String)>, extras: impl FnOnce() -> Extras + Send + 'static, wait: Duration) -> Result<Book> {
    let address = own.as_ref().map(|(_, address)| address.clone());
    let (balance, extras) = (own.map(|(sol, address)| beside(move || read_own_sol(&sol, &address))), beside(extras));
    let mut book = read()?;
    let until = std::time::Instant::now() + wait;
    let left = || until.saturating_duration_since(std::time::Instant::now());
    let (take, order) = extras.recv_timeout(left()).unwrap_or_default();
    book.take_extra_sol = take.map(exchange::show_sol);
    book.order_extra_sol = order.map(exchange::show_sol);
    let known = || OWN_SOL.lock().unwrap_or_else(|p| p.into_inner()).get(address.as_deref()?).copied();
    book.own_sol = balance.and_then(|balance| balance.recv_timeout(left()).ok().flatten()).or_else(known).map(exchange::show_sol);
    Ok(book)
}

/// SOL a take, and a buy order, need besides the SOL for the ORN.
type Extras = (Option<u64>, Option<u64>);

/// What a take and a buy order need besides the SOL for the ORN, asked of
/// Solana once and kept: rents hardly change.
fn extras() -> Extras {
    static KEPT: Mutex<(Option<u64>, Option<u64>)> = Mutex::new((None, None));
    let mut kept = KEPT.lock().unwrap_or_else(|p| p.into_inner());
    if kept.0.is_none() || kept.1.is_none() {
        let sol = exchange::solana_for(exchange::cluster());
        kept.0 = kept.0.or_else(|| offers::take_extras(&sol).ok());
        kept.1 = kept.1.or_else(|| exchange::order_extras(&sol).ok());
    }
    *kept
}

/// The open buy orders sellers can fill, and what a new order needs to know.
#[tauri::command]
pub async fn exchange_book(app: AppHandle, generation: u64, owner: String) -> Result<Book> {
    run(app, generation, move |app| {
        let profile = payments::current(app, generation, &owner)?;
        let session = Session(Network::new(app).map_err(str::to_string)?);
        let own = profile.solana_address().map(|address| (exchange::solana_for(exchange::cluster()), address));
        book_with(|| read_book(&session, &owner), own, extras, BESIDE_BOOK)
    })
    .await
}

// ---- This wallet's orders ----------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mine {
    signed_in: bool,
    orders: Vec<View>,
    /// SOL the background scan sent back, told once.
    recovered: Option<exchange::Recovered>,
    /// Why some of this wallet's swaps couldn't be moved along (a file
    /// this app can't read), shown until it can.
    problem: Option<String>,
}

/// Held while this wallet's orders are stepped, so the window's look and
/// the background's never step the same orders at once.
static STEPPING: Mutex<()> = Mutex::new(());
/// When the orders were last stepped (seconds).
static LAST_STEP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// What the last step found, for the window to show at once while the next
/// step is still under way: (owner, signed in, the orders).
static LATEST: Mutex<Option<(String, bool, Vec<View>, Option<String>)>> = Mutex::new(None);

/// Whether an order is in the middle of something (so it is stepped and
/// shown every few seconds rather than every 15).
fn moving(view: &View) -> bool {
    !matches!(view.stage, "done" | "cancelled" | "open") && !view.slow
}

// ---- New buy orders ----------------------------------------------------------------------

/// Set when a buy order was just placed, for `follow_placed` (in `watch`).
static PLACED: Mutex<bool> = Mutex::new(false);
static RING: std::sync::Condvar = std::sync::Condvar::new();
/// While new buy orders are followed, a second or two apart.
static FOLLOWING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// How long a new buy order is followed at most: the ordinary steps go on
/// with it all the same.
const FOLLOW_FOR: Duration = Duration::from_secs(180);

/// A buy order was just placed: it shows in the window at once, and is
/// followed until it is on the order book.
fn placed_now(ctx: &Context, owner: &str) {
    show_kept(ctx, owner);
    *PLACED.lock().unwrap_or_else(|e| e.into_inner()) = true;
    RING.notify_all();
}

/// The buy orders and sales as they are kept now, put into `orders`: a step
/// that began earlier may have read them before they moved on.
fn put_kept(ctx: &Context, owner: &str, orders: &mut Vec<View>) {
    for view in mine(ctx, owner, exchange::load(&ctx.profile.root)) {
        match orders.iter_mut().find(|o| o.kind == view.kind && o.id == view.id) {
            Some(old) => *old = view,
            None => orders.push(view),
        }
    }
    orders.sort_by_key(|o| std::cmp::Reverse(o.created));
}

/// What the window is shown of this wallet's buy orders, brought up to date.
/// The list is read while `LATEST` is held, so it never goes back a step.
fn show_kept(ctx: &Context, owner: &str) {
    let mut latest = LATEST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, _, orders, _)) = latest.as_mut().filter(|(o, ..)| o == owner) {
        put_kept(ctx, owner, orders);
    }
}

/// Steps the open wallet's new buy orders alone, every couple of seconds,
/// until all are on the order book. Nothing here signs a payment: an unpaid
/// one waits for the ordinary steps, as ever.
fn follow_placed(app: &AppHandle) {
    let mut until = std::time::Instant::now() + FOLLOW_FOR;
    let mut opened = std::collections::HashMap::new();
    loop {
        if std::mem::take(&mut *PLACED.lock().unwrap_or_else(|e| e.into_inner())) {
            until = std::time::Instant::now() + FOLLOW_FOR;
        }
        // The wallet the ordinary steps would step now.
        let found = match crate::unlocked_wallet(app) {
            Some((generation, owner)) => context(app, generation, &owner).map(|ctx| (ctx, owner)),
            None => last_owner(app).ok_or_else(String::new).and_then(|owner| locked_context(app, &owner).map(|ctx| (ctx, owner))),
        };
        let going = found.and_then(|(ctx, owner)| follow_once(&ctx, &owner, &mut opened));
        if going == Ok(false) || std::time::Instant::now() >= until {
            return;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// One look at the new buy orders: whether any is still on its way.
fn follow_once(ctx: &Context, owner: &str, opened: &mut std::collections::HashMap<String, std::time::Instant>) -> Result<bool> {
    let client = ctx.profile.client();
    let (_, going) = exchange::step_placed(&ctx.env(), &Ledger::new(&client, &ctx.profile, None), owner, &ctx.profile.file, opened)?;
    show_kept(ctx, owner);
    Ok(going)
}

/// Whether all that moves are new buy orders being followed: then the whole
/// list needn't be stepped every few seconds too, all through the free
/// Solana services.
fn only_followed() -> bool {
    let followed = |view: &View| view.kind == "book" && view.role == "buy" && matches!(view.stage, "pay" | "opening" | "registering");
    let latest = LATEST.lock().unwrap_or_else(|e| e.into_inner());
    let all = latest.as_ref().map(|(_, _, orders, _)| orders.iter().filter(|o| moving(o)).map(followed).collect::<Vec<_>>()).unwrap_or_default();
    FOLLOWING.load(std::sync::atomic::Ordering::Relaxed) && !all.is_empty() && !all.contains(&false)
}

pub(crate) fn moving_orders() -> bool {
    LATEST.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|(_, _, orders, _)| orders.iter().any(moving))
}

fn latest(owner: &str) -> Option<Mine> {
    let kept = LATEST.lock().unwrap_or_else(|e| e.into_inner());
    kept.as_ref().filter(|(o, ..)| o == owner).map(|(_, signed_in, orders, problem)| Mine { signed_in: *signed_in, orders: orders.clone(), recovered: None, problem: problem.clone() })
}

/// Lists this wallet's orders as they stand. Moves them a step first (nothing
/// here signs), unless a step is under way or just ran: then what it found
/// is shown at once, so the window never waits behind Solana.
#[tauri::command]
pub async fn exchange_mine(app: AppHandle, generation: u64, owner: String) -> Result<Mine> {
    run(app, generation, move |app| mine_now(app, generation, &owner)).await
}

/// `exchange_mine`, waited for.
fn mine_now(app: &AppHandle, generation: u64, owner: &str) -> Result<Mine> {
    payments::current(app, generation, owner)?;
    let fresh = exchange::now().saturating_sub(LAST_STEP.load(std::sync::atomic::Ordering::Relaxed)) < if only_followed() { 6 } else { 2 };
    match STEPPING.try_lock() {
        Ok(_held) if !fresh => step_mine(app, generation, owner),
        Ok(_held) => match latest(owner) {
            Some(mine) => Ok(mine),
            None => step_mine(app, generation, owner),
        },
        Err(_) => match latest(owner) {
            Some(mine) => Ok(mine),
            None => {
                let _held = STEPPING.lock().unwrap_or_else(|e| e.into_inner());
                step_mine(app, generation, owner)
            }
        },
    }
}

/// One step of everything this wallet has on the exchange, and what to tell
/// the person about it.
fn step_mine(app: &AppHandle, generation: u64, owner: &str) -> Result<Mine> {
    let ctx = context(app, generation, owner)?;
    let mut last = LAST_OWNER.lock().unwrap_or_else(|e| e.into_inner());
    if last.as_deref() != Some(owner) {
        *last = Some(owner.to_string());
        // Kept on disk too, so it goes on after the app is opened again,
        // before anyone unlocks it.
        let _ = std::fs::write(ctx.profile.root.join(LAST_OWNER_FILE), owner);
    }
    drop(last);
    step_with(app, ctx, generation, owner)
}

const LAST_OWNER_FILE: &str = "exchange-last-wallet";

/// The wallet last open here, as kept on disk, read once after launch.
fn last_owner(app: &AppHandle) -> Option<String> {
    use tauri::Manager;
    let mut last = LAST_OWNER.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_none() {
        let root = app.path().data_dir().ok()?.join(crate::profile::FOLDER);
        *last = std::fs::read_to_string(root.join(LAST_OWNER_FILE)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    }
    last.clone()
}

/// The wallet last open here, stepped on while the app is locked (1.x went
/// on with swaps and refunds in the background): nothing is signed but by
/// approvals the person already gave.
static LAST_OWNER: Mutex<Option<String>> = Mutex::new(None);

fn step_locked(app: &AppHandle, owner: &str) -> Result<Mine> {
    step_with(app, locked_context(app, owner)?, u64::MAX, owner)
}

fn locked_context(app: &AppHandle, owner: &str) -> Result<Context> {
    use tauri::Manager;
    let root = app.path().data_dir().map_err(|_| "profile")?.join(crate::profile::FOLDER);
    let profile = Profile::open(&root, Some(owner)).map_err(|_| "The selected wallet is no longer available.".to_string())?;
    let cluster = exchange::cluster();
    Ok(Context { market: Box::new(Session(Network::new(app).map_err(str::to_string)?)), sol: exchange::solana_for(cluster), cluster, profile })
}

fn step_with(app: &AppHandle, ctx: Context, generation: u64, owner: &str) -> Result<Mine> {
    LAST_STEP.store(exchange::now(), std::sync::atomic::Ordering::Relaxed);
    let mut stepped = step_core(&ctx, generation, owner)?;
    tell(app, &ctx.profile.root, owner, &stepped.orders, stepped.board_read);
    let mut latest = LATEST.lock().unwrap_or_else(|e| e.into_inner());
    // New buy orders may have gone on while the rest was stepped.
    put_kept(&ctx, owner, &mut stepped.orders);
    *latest = Some((owner.to_string(), stepped.signed_in, stepped.orders.clone(), stepped.problem.clone()));
    drop(latest);
    LAST_STEP.store(exchange::now(), std::sync::atomic::Ordering::Relaxed);
    Ok(Mine { signed_in: stepped.signed_in, orders: stepped.orders, recovered: stepped.recovered, problem: stepped.problem })
}

/// What one step of a wallet found.
pub(crate) struct Stepped {
    pub orders: Vec<View>,
    pub signed_in: bool,
    pub board_read: bool,
    pub recovered: Option<exchange::Recovered>,
    /// Why the swap board's part couldn't be stepped, when it wasn't the
    /// board being out of reach (a file this app can't read).
    pub problem: Option<String>,
}

/// One step of everything this wallet has on the exchange, as the app runs
/// it every few seconds: the buy orders and sales, stranded SOL, payments
/// and locks waiting on an approval kept, and the swap board's offers.
fn step_core(ctx: &Context, generation: u64, owner: &str) -> Result<Stepped> {
    let owner = owner.to_string();
    let client = ctx.profile.client();
    client.follow();
    let ledger = Ledger::new(&client, &ctx.profile, None);
    let env = ctx.env();
    exchange::rescue(&env);
    // A buy-order file that can't be read is said, and the swap board's
    // swaps still move (locks, claims, refunds); nothing is paid or swept
    // until it can be read.
    let (all, orders_problem) = match exchange::step_all(&env, &ledger, &owner, &ctx.profile.file) {
        Ok(all) => (all, None),
        Err(e) => (Vec::new(), Some(e)),
    };
    // Look for stranded SOL now: a wallet with no password opens without
    // asking; one with a password opens with an approval the person gave
    // for an exchange action still going. It only ever sends SOL home, to
    // this wallet's own Solana address.
    // Opening with a password is slow on purpose: every 5 minutes at most.
    static LAST_UNLOCKED_SCAN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let password = if Wallet::open(&ctx.profile.file, None).is_ok() {
        Some(None)
    } else if exchange::now().saturating_sub(LAST_UNLOCKED_SCAN.load(std::sync::atomic::Ordering::Relaxed)) >= 300 {
        LAST_UNLOCKED_SCAN.store(exchange::now(), std::sync::atomic::Ordering::Relaxed);
        approval::any_for(&ctx.profile.root, &ctx.profile.file)
    } else {
        None
    };
    if orders_problem.is_none()
        && let Some(password) = password
        && let Ok(wallet) = Wallet::open(&ctx.profile.file, password.as_deref())
        && wallet.address() == ctx.profile.address
    {
        scan_quietly(&ctx, &owner, generation, &wallet);
    }
    // A buy order paid from this wallet whose payment hasn't arrived: paid
    // again (never twice: `pay_once` waits for one that can still land),
    // with the approval kept when it was placed.
    for order in all.iter().filter(|o| o.self_pay && o.stage == OrderStage::Funding && o.belongs_to(&owner, &ctx.profile.file)) {
        let password = match order.key_index {
            // Kept by its number alone before exchange.16 (`-1 - index`):
            // still found, filed under this wallet either way.
            Some(index) => approval::approved(&ctx.profile.root, exchange::order_approval(index, &ctx.profile.file), 0, &ctx.profile.file)
                .or_else(|| approval::approved(&ctx.profile.root, -1 - i64::from(index), 0, &ctx.profile.file)),
            None => None,
        };
        let password = password.or_else(|| Wallet::open(&ctx.profile.file, None).ok().map(|_| None));
        if let Some(password) = password
            && let Ok(wallet) = Wallet::open(&ctx.profile.file, password.as_deref())
            && wallet.address() == ctx.profile.address
        {
            let (_, own) = own_sol(&ctx.profile, &wallet);
            let _ = exchange::pay_order(&env, &order.id, &own);
        }
    }
    // A sale whose ORN lock waits on approval: locked now with the approval
    // kept when it was sold, as 1.x, so the buyer isn't left waiting.
    let waiting: Vec<String> = all
        .iter()
        .filter(|o| o.role == OrderRole::Seller && o.problem.as_deref() == Some(APPROVAL) && !o.finished() && o.belongs_to(&owner, &ctx.profile.file))
        .map(|o| o.id.clone())
        .collect();
    let mut locked = false;
    for id in &waiting {
        let password = approval::approved(&ctx.profile.root, exchange::sale_approval(id), 0, &ctx.profile.file)
            .or_else(|| Wallet::open(&ctx.profile.file, None).ok().map(|_| None));
        if let Some(password) = password
            && let Ok(wallet) = Wallet::open(&ctx.profile.file, password.as_deref())
            && wallet.address() == ctx.profile.address
        {
            // The wallet's signing lock first, outside the order list: a
            // busy wallet (another payment signing) waits for the next round
            // rather than hold the list for seconds.
            let Ok(_writer) = crate::payments::lock_profile(&ctx.profile.root) else { break };
            let signing = Ledger::under_writer(&client, &ctx.profile, Signing::Here(wallet));
            let _ = exchange::step_all(&env, &signing, &owner, &ctx.profile.file);
            locked = true;
            break;
        }
    }
    let all = if locked || all.iter().any(|o| o.self_pay && o.stage == OrderStage::Funding) { exchange::load(&ctx.profile.root) } else { all };
    let recovered = exchange::take_recovered(&ctx.profile.root, &owner);
    let mut orders = mine(&ctx, &owner, all);
    let signed_in = ctx.market.signed_in();
    let mut board_read = false;
    // Sell offers and SOL swaps move along too; nothing here signs.
    let mut problem = None;
    if signed_in {
        match offers::step(&env, &ledger, &owner, &ctx.profile.file, None, Some(&|password: Option<&str>| open_granted(ctx, &client, password))) {
            Ok(stepped) => {
                board_read = stepped.board_problem.is_none();
                orders.extend(stepped.views);
                orders.sort_by_key(|o| std::cmp::Reverse(o.created));
            }
            // Out of reach or signed out: the window says so already, and
            // the next step tries again. Anything else is shown.
            Err(e) if e == UNREACHED || e == "signed-out" => {}
            Err(e) => problem = Some(e),
        }
    } else {
        // Locked ORN on their way back come back without the Market too.
        orders.extend(offers::step_sales(&env, &ledger, &owner, &ctx.profile.file, Some(&|password: Option<&str>| open_granted(ctx, &client, password))));
    }
    Ok(Stepped { orders, signed_in, board_read, recovered, problem: orders_problem.or(problem) })
}

/// The engine's sentences in the person's language, as the window sent them
/// (`exchange_alert_language`): English template, then its translation, the
/// templates with the most fixed words first. Empty: English.
static ALERT_TEXTS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// The window says which language the alerts are told in: each English
/// template of the engine's sentences, and its translation.
#[tauri::command]
pub fn exchange_alert_language(texts: std::collections::HashMap<String, String>) {
    let mut list: Vec<(String, String)> = texts.into_iter().filter(|(key, value)| !key.is_empty() && !value.trim().is_empty()).collect();
    list.sort_by(|(a, _), (b, _)| fixed_len(b).cmp(&fixed_len(a)).then_with(|| a.cmp(b)));
    *ALERT_TEXTS.lock().unwrap_or_else(|e| e.into_inner()) = list;
}

/// An alert in the person's language, or as it came when nothing matches.
fn alert_text(text: &str) -> String {
    let texts = ALERT_TEXTS.lock().unwrap_or_else(|e| e.into_inner());
    translate(text, &texts, 0).unwrap_or_else(|| text.to_string())
}

/// A piece of a template: words as written, or slot `{n}`.
enum Piece<'a> {
    Words(&'a str),
    Slot(usize),
}

fn pieces(template: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let close = rest[open..].find('}').map(|c| open + c);
        let slot = close.and_then(|c| rest[open + 1..c].parse::<usize>().ok());
        match (close, slot) {
            (Some(close), Some(slot)) => {
                if open > 0 {
                    out.push(Piece::Words(&rest[..open]));
                }
                out.push(Piece::Slot(slot));
                rest = &rest[close + 1..];
            }
            _ => {
                out.push(Piece::Words(&rest[..open + 1]));
                rest = &rest[open + 1..];
            }
        }
    }
    if !rest.is_empty() {
        out.push(Piece::Words(rest));
    }
    out
}

fn fixed_len(template: &str) -> usize {
    pieces(template).iter().map(|p| if let Piece::Words(w) = p { w.chars().count() } else { 0 }).sum()
}

/// `text` against `pieces`, each slot as short as it can be: the values by slot.
fn fill<'t>(pieces: &[Piece], text: &'t str, values: &mut Vec<(usize, &'t str)>) -> bool {
    match pieces.first() {
        None => text.is_empty(),
        Some(Piece::Words(words)) => text.strip_prefix(words).is_some_and(|rest| fill(&pieces[1..], rest, values)),
        Some(Piece::Slot(slot)) => {
            for (end, _) in text.char_indices().skip(1).chain([(text.len(), ' ')]) {
                if end == 0 {
                    continue;
                }
                values.push((*slot, &text[..end]));
                if fill(&pieces[1..], &text[end..], values) {
                    return true;
                }
                values.pop();
            }
            false
        }
    }
}

/// `text` in the language of `texts`: the same sentence, or its template
/// with the values put back (each value itself translated when it is engine
/// text, as a reason is), or a capitalised reason ending in a full stop.
fn translate(text: &str, texts: &[(String, String)], depth: usize) -> Option<String> {
    if let Some((_, said)) = texts.iter().find(|(key, _)| key == text) {
        return Some(said.clone());
    }
    if depth > 3 {
        return None;
    }
    for (key, said) in texts.iter().filter(|(key, _)| key.contains('{')) {
        let mut values = Vec::new();
        if !fill(&pieces(key), text, &mut values) {
            continue;
        }
        let mut out = String::new();
        for piece in pieces(said) {
            match piece {
                Piece::Words(words) => out.push_str(words),
                Piece::Slot(slot) => {
                    let value = values.iter().find(|(s, _)| *s == slot).map_or("", |(_, v)| *v);
                    out.push_str(&translate(value, texts, depth + 1).unwrap_or_else(|| value.to_string()));
                }
            }
        }
        return Some(out);
    }
    // A reason the alert capitalised and ended with a full stop.
    let mut chars = text.chars();
    let first = chars.next()?;
    let inner = chars.as_str().strip_suffix('.')?;
    if !first.is_uppercase() {
        return None;
    }
    let said = translate(&format!("{}{inner}", first.to_lowercase()), texts, depth + 1)?;
    let mut chars = said.chars();
    let mut out: String = chars.next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
    out.push_str(chars.as_str());
    if !out.ends_with(['.', '。', '!', '?', '！', '？', '।']) {
        let stop = if out.chars().any(|c| ('\u{0900}'..='\u{097f}').contains(&c)) {
            '।'
        } else if out.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c) || ('\u{4e00}'..='\u{9fff}').contains(&c)) {
            '。'
        } else {
            '.'
        };
        out.push(stop);
    }
    Some(out)
}

/// Tells the person what changed (`exchange::news`), as system notifications.
fn tell(app: &AppHandle, dir: &std::path::Path, owner: &str, orders: &[View], board_read: bool) {
    let batches = exchange::news::batches(dir);
    let said = exchange::news::with_told(dir, owner, |told, first| exchange::news::news_in(told, orders, &batches, board_read, first, exchange::now()));
    for text in said {
        crate::alerts::tell(app, &alert_text(&text));
    }
    // The Dock (or launcher) badge counts what needs the person, as 1.x.
    let waiting = orders.iter().filter(|v| !v.finished && (v.needs_approval || v.short_by.is_some())).count();
    crate::alerts::badge(app, waiting);
}

/// While the wallet is open: tells the swap board so every 15 seconds on its
/// own (a slow step must never make this wallet's offers look offline, as
/// 1.x's `board_here`), and moves every order along every 15 seconds, so a
/// taken offer is locked, a payment made and a swap finished with the
/// Exchange screen closed too, and the person is told.
pub fn watch(app: AppHandle) {
    let here = app.clone();
    std::thread::spawn(move || {
        loop {
            // While locked too, for the wallet last open: its offers stay
            // online and taken ones are locked (1.x's `board_here`).
            let here_owner = crate::unlocked_wallet(&here).map(|(_, o)| o).or_else(|| last_owner(&here));
            if here_owner.is_some()
                && let Ok(network) = Network::new(&here)
                && network.signed_in()
            {
                let _ = network.request("GET", "swaps/mine").call();
            }
            std::thread::sleep(Duration::from_secs(15));
        }
    });
    let new = app.clone();
    std::thread::spawn(move || {
        loop {
            drop(RING.wait_while(PLACED.lock().unwrap_or_else(|e| e.into_inner()), |placed| !*placed));
            FOLLOWING.store(true, std::sync::atomic::Ordering::Relaxed);
            // Whatever happens in it, the next new order is followed too.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| follow_placed(&new)));
            FOLLOWING.store(false, std::sync::atomic::Ordering::Relaxed);
        }
    });
    std::thread::spawn(move || {
        loop {
            // Every 3 seconds while a swap or order is under way, so each
            // step shows as it happens; every 15 otherwise.
            let busy = moving_orders();
            let gap = if !busy { 15 } else if only_followed() { 6 } else { 3 };
            std::thread::sleep(Duration::from_secs(if busy { 3 } else { 5 }));
            let open = crate::unlocked_wallet(&app);
            let last = last_owner(&app);
            if open.is_none() && last.is_none() {
                continue;
            }
            if exchange::now().saturating_sub(LAST_STEP.load(std::sync::atomic::Ordering::Relaxed)) < gap {
                continue;
            }
            let Ok(_held) = STEPPING.try_lock() else { continue };
            let stepped = match (open, last) {
                (Some((generation, owner)), _) => step_mine(&app, generation, &owner),
                (None, Some(owner)) => step_locked(&app, &owner),
                (None, None) => continue,
            };
            if let Err(error) = stepped
                && error != "signed-out"
            {
                eprintln!("exchange: {error}");
            }
        }
    });
}

/// What a swap answers when a newer Orien Wallet is out (1.x's words).
pub const NEEDS_UPDATE: &str = "The Exchange needs the newest Orien Wallet. Update first: it takes a moment, and the app reopens by itself.";

/// When the newest version was last asked for, and whether a newer one was found.
static NEWEST: Mutex<Option<(u64, bool)>> = Mutex::new(None);

/// Swaps need the newest Orien Wallet: both sides' wallets must run a swap
/// the same way (1.x's gate). Asked again every 10 minutes; offline, or with
/// the update check unavailable, the swap goes ahead and the Market says if
/// it can't.
async fn newest_wallet(app: &AppHandle) -> Result<()> {
    let known = *NEWEST.lock().unwrap_or_else(|e| e.into_inner());
    let newer = match known {
        Some((at, newer)) if exchange::now().saturating_sub(at) < 600 => newer,
        _ => {
            let Ok(answer) = crate::device::update(app.clone(), false, None).await else { return Ok(()) };
            let newer = answer["current"].as_bool() != Some(true) && answer.get("failed").is_none();
            *NEWEST.lock().unwrap_or_else(|e| e.into_inner()) = Some((exchange::now(), newer));
            newer
        }
    };
    if newer { Err(NEEDS_UPDATE.into()) } else { Ok(()) }
}

/// Installs the newest Orien Wallet from the Exchange (1.x's "Update to
/// Latest"): the app reopens by itself.
#[tauri::command]
pub async fn exchange_update(app: AppHandle, generation: u64) -> Result<()> {
    check_session(app.clone(), generation)?;
    crate::device::update(app, true, Some(generation)).await.map(|_| ()).map_err(|e| match e {
        "busy" => "A payment or swap is still going. Try again in a minute.".to_string(),
        _ => "Update failed, try again".to_string(),
    })
}

/// Places a buy order: made and kept (with its keys) at once, then paid
/// from the pay screen. Approved like a payment.
#[tauri::command]
pub async fn exchange_buy(app: AppHandle, generation: u64, owner: String, orn: String, sol: String, _refund: String, password: Option<String>, request: Option<String>) -> Result<Value> {
    newest_wallet(&app).await?;
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        let orn = money::read(&orn)?;
        let lamports = exchange::read_sol(&sol)?;
        let book = read_book(&*ctx.market, &owner).map_err(|e| if e == UNREACHED { exchange::NO_NETWORK.into() } else { e })?;
        if !ctx.market.signed_in() {
            return Err("signed-out".into());
        }
        let filler = book.filler.ok_or("The Market has no order book open right now.")?;
        let (wallet, used) = unlocked(
            app,
            generation,
            &ctx.profile,
            &format!("place a buy order for {} ORN at {} SOL", money::show(orn as i128), exchange::show_sol(lamports)),
            password,
        )?;
        buy_with(&ctx, &owner, generation, &wallet, used.as_ref().map(|p| p.as_str()), orn, lamports, &filler, request.as_deref().filter(|r| !r.is_empty()))
    })
    .await
}

/// `exchange_buy` once the wallet is open.
#[allow(clippy::too_many_arguments)]
fn buy_with(ctx: &Context, owner: &str, generation: u64, wallet: &Wallet, used: Option<&str>, orn: u64, lamports: u64, filler: &str, request: Option<&str>) -> Result<Value> {
    scan_quietly(ctx, owner, generation, wallet);
    // Refunds go to this wallet's own Solana address, and it pays the
    // order from its balance at once (1.x): nothing to send by hand.
    let (refund, own) = own_sol(&ctx.profile, wallet);
    let keys = |i: u32| wallet.order_key(i);
    let id = exchange::create_buy_order(
        &ctx.env(),
        &NewBuy {
            owner,
            wallet_file: &ctx.profile.file,
            orn,
            lamports,
            refund: &refund,
            filler,
            order_key: &keys,
            authority: wallet.solana_secret(),
            own: Some(own),
            request,
        },
    )?;
    placed_now(ctx, owner);
    // Approved now for paying it from this wallet later, as for a take:
    // a payment that didn't go is tried again by the steps unattended.
    if let Some(index) = exchange::load(&ctx.profile.root).iter().find(|o| o.id == id).and_then(|o| o.key_index) {
        // The order is placed: an approval that couldn't be kept never
        // fails it (a retry would place a second one). Its payment then
        // waits on the pay screen, as for an order placed elsewhere.
        let _ = approval::approve(&ctx.profile.root, exchange::order_approval(index, &ctx.profile.file), 0, &ctx.profile.file, used);
    }
    Ok(json!({ "id": id }))
}

/// Runs this wallet's steps with the wallet's signing at hand, until
/// `done` says the order has gone as far as signing takes it (or a minute
/// has passed), then lists it.
fn drive(ctx: &Context, owner: &str, wallet: Wallet, id: &str) -> Result<View> {
    let client = ctx.profile.client();
    client.follow();
    let ledger = Ledger::under_writer(&client, &ctx.profile, Signing::Here(wallet));
    let env = ctx.env();
    let started = std::time::Instant::now();
    loop {
        let all = exchange::step_all(&env, &ledger, owner, &ctx.profile.file)?;
        let order = all.iter().find(|o| o.id == id).ok_or("Could not find that order.")?;
        let past_signing = !matches!(order.stage, OrderStage::Reserving | OrderStage::LockingOrn);
        let stuck = order.problem.as_deref().is_some_and(|p| p != APPROVAL) && started.elapsed() > Duration::from_secs(10);
        if past_signing || stuck || started.elapsed() > Duration::from_secs(75) {
            return Ok(exchange::view(order));
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}

/// Sells `orn` of an open buy order (any part of it). Approved like a payment.
#[tauri::command]
pub async fn exchange_sell(
    app: AppHandle,
    generation: u64,
    owner: String,
    server_id: i64,
    orn: String,
    _payout: String,
    password: Option<String>,
    batch: Option<String>,
) -> Result<Value> {
    newest_wallet(&app).await?;
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        if !ctx.market.signed_in() {
            return Err("signed-out".into());
        }
        let units = money::read(&orn)?;
        let offer = book_offer(&ctx, server_id)?;
        let _writer = payments::writer(&ctx.profile)?;
        let (wallet, used) = unlocked_in(
            app,
            generation,
            &ctx.profile,
            &format!("sell {} ORN into a buy order", money::show(units as i128)),
            password,
            batch.as_deref(),
        )?;
        sell_with(&ctx, &owner, generation, wallet, used.as_ref().map(|p| p.as_str()), &offer, server_id, units, batch.as_deref())
    })
    .await
}

/// Buy order `server_id` as the Market lists it: the order's details come
/// from the Market's own list, not the window.
fn book_offer(ctx: &Context, server_id: i64) -> Result<Value> {
    let list = ctx.market.board_get("swaps?coins=sol&sides=buy")?;
    Ok(list["offers"]
        .as_array()
        .and_then(|all| all.iter().find(|o| o["id"].as_i64() == Some(server_id) && o["book"].as_bool() == Some(true)))
        .ok_or("That buy order is no longer open.")?
        .clone())
}

/// `exchange_sell` once the wallet is open (it holds the writer).
#[allow(clippy::too_many_arguments)]
fn sell_with(ctx: &Context, owner: &str, generation: u64, wallet: Wallet, used: Option<&str>, offer: &Value, server_id: i64, units: u64, batch: Option<&str>) -> Result<Value> {
    scan_quietly(ctx, owner, generation, &wallet);
    // Paid to this wallet's own Solana address, as in 1.x.
    let (payout, _) = own_sol(&ctx.profile, &wallet);
    let client = ctx.profile.client();
    client.follow();
    let id = {
        let ledger = Ledger::new(&client, &ctx.profile, None);
        exchange::fill_book_order(
            &ctx.env(),
            &ledger,
            owner,
            &ctx.profile.file,
            server_id,
            offer["order_pubkey"].as_str().unwrap_or_default(),
            units,
            offer["buyer_orien"].as_str().unwrap_or_default(),
            offer["seller_name"].as_str().map(str::to_string),
            &payout,
        )?
    };
    // Approved now for locking the ORN later too (1.x): a lock that
    // couldn't go in time is finished by the steps, with no click.
    // The sale is made: an approval that couldn't be kept never fails it
    // (a retry would sell again). It then stops at "approve", as a sale
    // from another computer does.
    let _ = approval::approve(&ctx.profile.root, exchange::sale_approval(&id), 0, &ctx.profile.file, used);
    if let Some(batch) = batch.filter(|b| !b.is_empty()) {
        exchange::news::record_batch(&ctx.profile.root, &id, batch);
    }
    let shown = drive(ctx, owner, wallet, &id)?;
    Ok(json!({ "id": id, "order": shown }))
}

/// Finishes a sale that stopped at the approval: locks the ORN. Approved
/// like a payment.
#[tauri::command]
pub async fn exchange_finish(app: AppHandle, generation: u64, owner: String, id: String, password: Option<String>) -> Result<View> {
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        let order = exchange::load(&ctx.profile.root)
            .into_iter()
            .find(|o| o.id == id && o.role == OrderRole::Seller && o.belongs_to(&owner, &ctx.profile.file))
            .ok_or("Could not find that sale.")?;
        let _writer = payments::writer(&ctx.profile)?;
        let (wallet, used) = unlocked(
            app,
            generation,
            &ctx.profile,
            &format!("lock {} ORN for the buyer to finish your sale", money::show(order.orn as i128)),
            password,
        )?;
        approval::approve_interactive(&ctx.profile.root, exchange::sale_approval(&id), 0, &ctx.profile.file, used.as_ref().map(|p| p.as_str()))?;
        scan_quietly(&ctx, &owner, generation, &wallet);
        drive(&ctx, &owner, wallet, &id)
    })
    .await
}

/// Cancels an order. The buyer's SOL comes back by itself once Solana has it closed.
#[tauri::command]
pub async fn exchange_cancel(app: AppHandle, generation: u64, owner: String, id: String) -> Result<()> {
    run(app, generation, move |app| cancel_with(&context(app, generation, &owner)?, &owner, &id)).await
}

/// `exchange_cancel` with the Market and Solana at hand.
fn cancel_with(ctx: &Context, owner: &str, id: &str) -> Result<()> {
    // A sell offer on the swap board: taken down while nobody has taken it.
    if let Some(offer) = offers::offer_of(id) {
        // Never at the same time as the background steps move it along.
        let _held = STEPPING.lock().unwrap_or_else(|e| e.into_inner());
        // Remembered only once it worked; the steps wait for this lock.
        offers::cancel_offer(&ctx.env(), owner, &ctx.profile.file, offer)?;
        exchange::news::withdrawn_here(&ctx.profile.root, owner, offers::row_of(&ctx.profile.root, owner, offer));
        return Ok(());
    }
    if offers::load_kept(&ctx.profile.root).iter().any(|k| k.id == id && k.belongs_to(owner, &ctx.profile.file)) {
        return Err("A swap that is under way can't be cancelled. It ends by itself.".into());
    }
    let belongs = exchange::load(&ctx.profile.root).iter().any(|o| o.id == id && o.belongs_to(owner, &ctx.profile.file));
    if !belongs {
        return Err("Could not find that buy order.".into());
    }
    exchange::cancel_buy_order(&ctx.env(), id)
}

/// The few Market pages `exchange_market` may read.
fn market_page(path: &str) -> bool {
    let (page, query) = path.split_once('?').unwrap_or((path, ""));
    matches!(page, "swaps" | "swaps/history" | "swaps/history/orders" | "swaps/mine" | "swaps/goal" | "books/mine")
        && path.len() <= 300
        && query.chars().all(|c| c.is_ascii_alphanumeric() || "=&,._-".contains(c))
}

/// A read-only look at the Market's exchange pages (the chart's history,
/// the order book, this account's swaps, the day's trades goal), as the old
/// Exchange drew them. Only these few pages can be asked for.
#[tauri::command]
pub async fn exchange_market(app: AppHandle, generation: u64, path: String) -> Result<Value> {
    if !market_page(&path) {
        return Err("That page isn't available here.".into());
    }
    run(app, generation, move |app| {
        let session = Session(Network::new(app).map_err(str::to_string)?);
        answer(session.0.request("GET", &path).call())
    })
    .await
}

/// Claims this account's Rays for today's trades goal. The Market decides
/// whether it may, and answers with the goal as `swaps/goal` reads it.
#[tauri::command]
pub async fn exchange_claim_goal(app: AppHandle, generation: u64) -> Result<Value> {
    run(app, generation, move |app| {
        let session = Session(Network::new(app).map_err(str::to_string)?);
        if !session.signed_in() {
            return Err("signed-out".into());
        }
        session.board_post("swaps/goal", json!({}))
    })
    .await
}

// ---- Sell offers on the swap board ---------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfferView {
    id: i64,
    seller: String,
    orn: String,
    sol: String,
    price: String,
    mine: bool,
    offline: bool,
    min: String,
    /// Its ORN are locked on the network, so it sells with its seller's
    /// wallet closed.
    locked: bool,
    /// Where this wallet's own locked offer stands (`sales::stage_of`).
    stage: Option<&'static str>,
}

/// The open sell offers (asks) for SOL, as (view, ask for planning).
fn read_offers(session: &dyn Board) -> Result<Vec<(OfferView, offers::Ask)>> {
    let list = session.board_get("swaps?coins=sol&sides=sell")?;
    // The offers of this account: the list names sellers by account, not by wallet.
    let mine_ids: Vec<i64> = if session.signed_in() {
        session.board_get("swaps/mine")
            .ok()
            .and_then(|m| {
                m["swaps"].as_array().map(|all| {
                    all.iter().filter(|i| i["selling"].as_bool() == Some(true)).filter_map(|i| i["offer"]["id"].as_i64()).collect()
                })
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    Ok(list["offers"]
        .as_array()
        .map(|all| {
            all.iter()
                .filter(|o| o["side"].as_str() == Some("sell") && o["coin"].as_str() == Some("sol") && o["state"].as_str() == Some("open"))
                .filter(|o| o["book"].as_bool() != Some(true) && o["order_pubkey"].is_null())
                // As in 1.x: a seller whose wallet is closed is left off the board (their own offers stay listed).
                .filter(|o| o["seller_online"].as_bool() != Some(false) || sales::is_locked(o) || mine_ids.contains(&o["id"].as_i64().unwrap_or(0)))
                .map(|o| {
                    let id = o["id"].as_i64().unwrap_or(0);
                    let (orn, lamports) = (orn_units(&o["orn"]), orn_units(&o["lamports"]));
                    let (mine, locked) = (mine_ids.contains(&id), sales::is_locked(o));
                    (
                        OfferView {
                            id,
                            seller: o["seller_name"].as_str().unwrap_or_default().to_string(),
                            orn: money::show(orn as i128),
                            sol: exchange::show_sol(lamports),
                            price: per_orn(lamports, orn),
                            mine,
                            offline: !locked && o["seller_online"].as_bool() == Some(false),
                            locked,
                            stage: (mine && locked).then_some("open"),
                            min: money::show(offers::min_part(orn, lamports) as i128),
                        },
                        offers::Ask { id, orn, lamports, mine },
                    )
                })
                .collect()
        })
        .unwrap_or_default())
}

/// The sell offers on the swap board (asks): SOL for ORN.
#[tauri::command]
pub async fn exchange_offers(app: AppHandle, generation: u64, owner: String) -> Result<Vec<OfferView>> {
    run(app, generation, move |app| {
        let profile = payments::current(app, generation, &owner)?;
        let mut offers: Vec<OfferView> = read_offers(&Session(Network::new(app).map_err(str::to_string)?))?.into_iter().map(|(v, _)| v).collect();
        // One just cancelled here may still be on the Market's list.
        let stages = offers::stages(&profile.root, &owner);
        for offer in offers.iter_mut().filter(|o| o.mine) {
            offer.stage = stages.get(&offer.id).copied().or(offer.stage);
        }
        Ok(offers)
    })
    .await
}

/// This wallet's ORN as the Exchange counts them.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sellable {
    /// What it can spend.
    free: String,
    /// What its sell orders have locked, the parts being bought included.
    locked: String,
    /// The most one more sell order can list.
    most: String,
}

fn sellable(profile: &Profile) -> Result<Sellable> {
    let client = profile.client();
    client.follow();
    let ledger = Ledger::new(&client, profile, None);
    let free = ledger.spendable()?;
    let locked = match ledger.selling() {
        Ok(network) => network.locked(),
        // Its validators can't say yet: no sale can have been made either.
        Err(_) if ledger.not_open_yet() => 0,
        Err(error) => return Err(error),
    };
    Ok(Sellable { free: money::show(free.into()), locked: money::show(locked.into()), most: money::show(sales::most(&ledger.fees, free).into()) })
}

/// How much ORN this wallet has free, how much its sell orders hold, and the
/// most one more can list.
#[tauri::command]
pub async fn exchange_sellable(app: AppHandle, generation: u64, owner: String) -> Result<Sellable> {
    run(app, generation, move |app| sellable(&payments::current(app, generation, &owner)?)).await
}

/// Locks ORN on the Orien network and puts them on the board (any part can be
/// bought, with this wallet closed too). Approved like a payment.
#[tauri::command]
pub async fn exchange_post_offer(app: AppHandle, generation: u64, owner: String, orn: String, sol: String, _payout: String, password: Option<String>) -> Result<()> {
    newest_wallet(&app).await?;
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        if !ctx.market.signed_in() {
            return Err("signed-out".into());
        }
        let (units, lamports) = (money::read(&orn)?, exchange::read_sol(&sol)?);
        let _writer = payments::writer(&ctx.profile)?;
        // Said before the person is asked for anything.
        {
            let client = ctx.profile.client();
            client.follow();
            sales::can_list(&Ledger::new(&client, &ctx.profile, None), units)?;
        }
        let (wallet, used) = unlocked(
            app,
            generation,
            &ctx.profile,
            &format!("sell {} ORN for {} SOL. They are locked until they sell or you cancel", money::show(units as i128), exchange::show_sol(lamports)),
            password,
        )?;
        post_offer_with(&ctx, &owner, generation, wallet, used.as_ref().map(|p| p.as_str()), units, lamports).map(|_| ())
    })
    .await
}

/// `exchange_post_offer` once the wallet is open (it holds the writer): the
/// offer's number.
fn post_offer_with(ctx: &Context, owner: &str, generation: u64, wallet: Wallet, used: Option<&str>, units: u64, lamports: u64) -> Result<i64> {
    scan_quietly(ctx, owner, generation, &wallet);
    // Paid to this wallet's own Solana address, as in 1.x.
    let (payout, _) = own_sol(&ctx.profile, &wallet);
    let client = ctx.profile.client();
    client.follow();
    let ledger = Ledger::under_writer(&client, &ctx.profile, Signing::Here(wallet));
    let order_key = |i: u32| ledger.order_key(i).expect("the wallet was opened here");
    // Approved here once, as in 1.x: a step that finishes the lock, or brings
    // the ORN back, goes ahead with this approval.
    let approve = |offer: i64, total: u64| approval::approve(&ctx.profile.root, offer, total, &ctx.profile.file, used);
    sales::post_offer(&ctx.env(), &ledger, owner, &ctx.profile.file, units, lamports, &payout, &order_key, &approve)
}

/// Gives this wallet's open sell order `id` a new price: `sol` for the `orn`
/// seen as left of it, and nothing if that isn't what is left. Its ORN stay
/// locked, and nothing is signed. The Market gives it a new number; its row
/// stays the one it was.
#[tauri::command]
pub async fn exchange_reprice_offer(app: AppHandle, generation: u64, owner: String, id: String, sol: String, orn: String) -> Result<()> {
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        let offer = offers::offer_of(&id).ok_or("Could not find that sell order.")?;
        reprice_with(&ctx, &owner, offer, exchange::read_sol(&sol)?, money::read(&orn)?).map(|_| ())
    })
    .await
}

/// `exchange_reprice_offer` with the Market at hand: the order's number now.
fn reprice_with(ctx: &Context, owner: &str, offer: i64, lamports: u64, orn: u64) -> Result<i64> {
    // Never at the same time as the background steps move it along.
    let _held = STEPPING.lock().unwrap_or_else(|e| e.into_inner());
    sales::reprice_offer(&ctx.env(), owner, offer, lamports, orn)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TakeStarted {
    id: String,
    pay_address: String,
    pay_link: String,
    sol: String,
    pay_amount: String,
    orn: String,
    /// The wallet paid it from its own Solana balance: nothing to send.
    paid_from_wallet: bool,
    /// SOL the wallet's Solana balance is short by (it then waits for the QR or link).
    short_by: Option<String>,
}

/// Takes `orn` of an offer (all or part) for at most `sol`, the price the
/// person was shown for them. The buyer pays from their own SOL wallet to the
/// address returned. Needs the wallet open (its keys make the
/// address), so with a password it asks for one, like placing a buy order.
#[tauri::command]
pub async fn exchange_take_offer(app: AppHandle, generation: u64, owner: String, offer: i64, orn: String, sol: String, _refund: String, password: Option<String>, batch: Option<String>) -> Result<TakeStarted> {
    newest_wallet(&app).await?;
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        if !ctx.market.signed_in() {
            return Err("signed-out".into());
        }
        let units = money::read(&orn)?;
        let agreed = offers::Agreed::shown(units, exchange::read_sol(&sol)?);
        let _writer = payments::writer(&ctx.profile)?;
        let (wallet, used) = unlocked_in(app, generation, &ctx.profile, &format!("buy {} ORN from a sell offer", money::show(units as i128)), password, batch.as_deref())?;
        take_offer_with(&ctx, &owner, generation, &wallet, used.as_ref().map(|p| p.as_str()), offer, agreed, batch.as_deref())
    })
    .await
}

/// `exchange_take_offer` once the wallet is open.
#[allow(clippy::too_many_arguments)]
fn take_offer_with(ctx: &Context, owner: &str, generation: u64, wallet: &Wallet, used: Option<&str>, offer: i64, agreed: offers::Agreed, batch: Option<&str>) -> Result<TakeStarted> {
    let units = agreed.orn;
    scan_quietly(ctx, owner, generation, wallet);
    // Paid from, and refunded to, this wallet's own Solana address (1.x).
    // Too little SOL there: said now, before the offer is held for nothing.
    let (refund, own) = own_sol(&ctx.profile, wallet);
    let mut expect = 0;
    if let Some((_, ask)) = read_offers(&*ctx.market)?.into_iter().find(|(v, _)| v.id == offer) {
        // Already another price: said before the seller's order is held for nothing.
        agreed.check(units.min(ask.orn), offers::cost_of(&ask, units))?;
        let need = offers::estimate_to_pay(&ctx.sol, offers::cost_of(&ask, units.min(ask.orn)))? + FEE;
        expect = need;
        // Less what it already owes the offers it took and orders it is paying.
        let balance = ctx
            .sol
            .balance(&Keypair::from_secret(&own).pubkey())
            .map_err(|e| format!("Could not reach Solana: {e}"))?
            .saturating_sub(offers::owed(&ctx.profile.root, owner, ctx.cluster));
        // Solana keeps a minimum in any wallet it doesn't empty.
        let minimum = ctx.sol.rent(0).map_err(|e| format!("Could not reach Solana: {e}"))?;
        if balance.checked_sub(need).is_none_or(|left| left != 0 && left < minimum) {
            return Err(format!(
                "This wallet's Solana balance has {} SOL free (after what your other buys still owe), and buying this needs about {} SOL, with {} SOL left in the wallet as Solana requires. Add SOL to this wallet's Solana address, then try again.",
                exchange::show_sol(balance),
                exchange::show_sol(need),
                exchange::show_sol(minimum)
            ));
        }
    }
    let keys = |i: u32| wallet.order_key(i);
    // Approved before the board hears of it: if the take goes through
    // but this command fails after, the step that finds it on the board
    // pays it with this approval (or gives it back without one).
    approval::approve(&ctx.profile.root, offer, units, &ctx.profile.file, used)?;
    let started = offers::take_offer(&ctx.env(), owner, &ctx.profile.file, offer, agreed, &refund, expect, &keys)?;
    // Approved at taking, as in 1.x: claiming the ORN later needs no prompt.
    // The take went through: an approval that couldn't be kept never
    // fails it (the buy would take SOL elsewhere too). The take then asks
    // for its approval on the Orders list.
    let _ = approval::approve(&ctx.profile.root, started.offer, started.orn, &ctx.profile.file, used);
    if let Some(batch) = batch.filter(|b| !b.is_empty()) {
        exchange::news::record_batch(&ctx.profile.root, &offers::offer_id(started.offer), batch);
    }
    // Paid from this wallet's own Solana balance by the steps, as in
    // 1.x: once the seller's ORN are locked and checked.
    Ok(TakeStarted {
        paid_from_wallet: true,
        short_by: None,
        id: offers::offer_id(started.offer),
        pay_address: started.pay_address,
        pay_link: started.pay_link,
        sol: exchange::show_sol(started.lamports),
        pay_amount: exchange::show_sol(started.pay_amount),
        orn: money::show(started.orn as i128),
    })
}

/// Takes down this wallet's open offer.
#[tauri::command]
pub async fn exchange_cancel_offer(app: AppHandle, generation: u64, owner: String, offer: i64, _password: Option<String>) -> Result<()> {
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        // Never at the same time as the background steps move it along.
        let _held = STEPPING.lock().unwrap_or_else(|e| e.into_inner());
        offers::cancel_offer(&ctx.env(), &owner, &ctx.profile.file, offer)?;
        exchange::news::withdrawn_here(&ctx.profile.root, &owner, offers::row_of(&ctx.profile.root, &owner, offer));
        Ok(())
    })
    .await
}

/// The step of an offer's swap that needs the person: starting a sale when
/// someone took the offer (locks the ORN) or claiming a purchase's ORN.
/// Approved like a payment.
#[tauri::command]
pub async fn exchange_finish_offer(app: AppHandle, generation: u64, owner: String, id: String, password: Option<String>) -> Result<()> {
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        let offer = offers::offer_for(&ctx.profile.root, &owner, &ctx.profile.file, &id).ok_or("Could not find that swap.")?;
        let _writer = payments::writer(&ctx.profile)?;
        let (wallet, used) = unlocked(app, generation, &ctx.profile, "finish your swap on the swap board", password)?;
        finish_offer_with(&ctx, &owner, generation, wallet, used.as_ref().map(|p| p.as_str()), offer)
    })
    .await
}

/// `exchange_finish_offer` once the wallet is open (it holds the writer).
fn finish_offer_with(ctx: &Context, owner: &str, generation: u64, wallet: Wallet, used: Option<&str>, offer: i64) -> Result<()> {
    scan_quietly(ctx, owner, generation, &wallet);
    // The same wallet, read again for the keys: only the first one signs.
    let reader = opened(&ctx.profile, used)?;
    let order_key = |i: u32| reader.order_key(i);
    let approved = offers::Approved { order_key: &order_key, fee_secret: reader.solana_secret(), own_secret: reader.solana_devnet_secret() };
    let client = ctx.profile.client();
    client.follow();
    let ledger = Ledger::under_writer(&client, &ctx.profile, Signing::Here(wallet));
    let env = ctx.env();
    offers::approve_open(&env, owner, &ctx.profile.file, offer, used)?;
    let row = offers::offer_id(offers::row_of(&ctx.profile.root, owner, offer));
    let started = std::time::Instant::now();
    for round in 0.. {
        let stepped = offers::step(&env, &ledger, owner, &ctx.profile.file, Some(&approved), None)?;
        let Some(view) = stepped.views.into_iter().find(|v| v.offer == Some(offer) || v.id == row) else {
            // A sell order whose ORN are all back is no longer listed.
            return if round > 0 { Ok(()) } else { Err("Could not find that swap.".into()) };
        };
        let past = !view.needs_approval && !matches!(view.stage, "locking" | "claim" | "approve") && round >= 1;
        let stuck = view.problem.is_some() && started.elapsed() > Duration::from_secs(10);
        if past || stuck || started.elapsed() > Duration::from_secs(75) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_secs(3));
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedPart {
    offer: i64,
    orn: String,
    sol: String,
    seller: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Planned {
    parts: Vec<PlannedPart>,
    orn: String,
    sol: String,
    capped: bool,
    /// Why less could be bought, when capped (see `offers::Plan::why`).
    why: Option<&'static str>,
    /// Made smaller so this wallet's Solana balance also covers the deposit
    /// and fees of each offer taken.
    fitted: bool,
}

/// How a market buy would be spread over the cheapest offers: by ORN
/// (`by` "orn", `amount` in ORN) or by SOL ("sol"), with an optional price
/// limit in SOL per ORN, or over the one offer named (`offer`), opened from
/// its card in a chat. Nothing is taken.
#[tauri::command]
pub async fn exchange_plan_buy(app: AppHandle, generation: u64, owner: String, by: String, amount: String, limit: Option<String>, offer: Option<i64>) -> Result<Planned> {
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        plan_buy_with(&ctx, &owner, &by, &amount, limit, offer, extras().0)
    })
    .await
}

/// `exchange_plan_buy` with the Market and Solana at hand; `each`: what
/// taking one offer needs besides the SOL for the ORN, if known.
fn plan_buy_with(ctx: &Context, owner: &str, by: &str, amount: &str, limit: Option<String>, only: Option<i64>, each: Option<u64>) -> Result<Planned> {
    let profile = &ctx.profile;
    let (by, amount) = match by {
        "orn" => (offers::By::Orn, money::read(amount)?),
        "sol" => (offers::By::Sol, exchange::read_sol(amount)?),
        _ => return Err("Choose ORN or SOL.".into()),
    };
    let limit = limit.filter(|l| !l.trim().is_empty()).map(|l| exchange::read_sol(&l)).transpose()?;
    let list = read_offers(&*ctx.market)?;
    let asks: Vec<offers::Ask> = list.iter().map(|(_, a)| a.clone()).filter(|a| only.is_none_or(|id| a.id == id)).collect();
    // A buy spends at most what this wallet's own Solana balance can pay
    // once each offer's deposit and fees are counted (1.x), less what it
    // already owes offers it took and orders it is paying.
    let own = profile.solana_address().and_then(|a| solana::address(&a).ok());
    let cluster = ctx.cluster;
    let balance = match (own, each) {
        (Some(key), Some(each)) => ctx.sol.balance(&key).ok().map(|b| (b.saturating_sub(offers::owed(&profile.root, owner, cluster)), each)),
        _ => None,
    };
    let (plan, fitted) = match balance {
        Some((balance, each)) => {
            let (plan, fitted) = offers::fit_plan(&asks, by, amount, limit, balance, each);
            if plan.parts.is_empty() && fitted {
                return Err(format!(
                    "This wallet's Solana balance is {} SOL, and taking an offer needs about {} SOL besides the ORN. Add SOL to this wallet's Solana address, then try again.",
                    exchange::show_sol(balance),
                    exchange::show_sol(each)
                ));
            }
            (plan, fitted)
        }
        None => (offers::plan(&asks, by, amount, limit), false),
    };
    let parts = plan
        .parts
        .iter()
        .map(|(id, orn)| {
            let ask = asks.iter().find(|a| a.id == *id);
            let sol = ask.map_or(0, |a| offers::cost_of(a, *orn));
            PlannedPart {
                offer: *id,
                orn: money::show(*orn as i128),
                sol: exchange::show_sol(sol),
                seller: list.iter().find(|(v, _)| v.id == *id).map(|(v, _)| v.seller.clone()).unwrap_or_default(),
            }
        })
        .collect();
    Ok(Planned { parts, orn: money::show(plan.orn as i128), sol: exchange::show_sol(plan.lamports), capped: plan.capped, why: plan.why, fitted })
}

#[cfg(test)]
mod book_tests {
    use super::*;
    use crate::exchange::tests::{Chain, b58};

    fn book() -> Result<Book> {
        struct Empty;
        impl Market for Empty {
            fn register_book_order(&self, _: &str, _: &[String]) -> Result<i64> {
                Err(UNREACHED.into())
            }
            fn my_book_orders(&self) -> Result<Value> {
                Err(UNREACHED.into())
            }
            fn reserve_book_part(&self, _: i64, _: &str, _: &str, _: u64) -> Result<Value> {
                Err(UNREACHED.into())
            }
            fn report_book_fill(&self, _: i64, _: &str, _: u64) -> Result<Value> {
                Err(UNREACHED.into())
            }
            fn board_get(&self, _: &str) -> Result<Value> {
                Ok(json!({ "offers": [] }))
            }
        }
        impl Board for Empty {
            fn signed_in(&self) -> bool {
                true
            }
        }
        read_book(&Empty, "someone")
    }

    /// Solana being slow, or not answering at all, never holds the order
    /// book back; the balance known from before stands in.
    #[test]
    fn the_order_book_never_waits_for_a_slow_solana() {
        let (chain, address) = (Chain::new(), [0x51; 32]);
        chain.pay(&address, 2_500_000_000);
        // One that takes a request and never answers.
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let slow = || Solana::with(&[&format!("http://{}", silent.local_addr().unwrap())], None);
        let wait = Duration::from_millis(300);
        let never = || {
            std::thread::sleep(Duration::from_secs(5));
            (Some(1), Some(1))
        };

        let started = std::time::Instant::now();
        let first = book_with(book, Some((slow(), b58(&address))), never, wait).unwrap();
        assert_eq!((first.own_sol, first.take_extra_sol, first.order_extra_sol), (None, None, None));
        assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());

        let good = book_with(book, Some((chain.connect(), b58(&address))), || (Some(1_000_000_000), Some(2_000_000_000)), Duration::from_secs(10)).unwrap();
        assert_eq!((good.own_sol.as_deref(), good.take_extra_sol.as_deref(), good.order_extra_sol.as_deref()), (Some("2.5"), Some("1"), Some("2")));

        let again = book_with(book, Some((slow(), b58(&address))), never, wait).unwrap();
        assert_eq!(again.own_sol.as_deref(), Some("2.5"), "as last read");
        let other = book_with(book, Some((slow(), b58(&[0x52; 32]))), never, wait).unwrap();
        assert_eq!(other.own_sol, None, "never another address's");
    }
}

#[cfg(test)]
mod unlock_tests {
    use super::*;

    #[test]
    fn one_approval_covers_only_the_parts_of_one_market_order() {
        *APPROVED.lock().unwrap() = Some(("w".into(), 1, "order-a".into(), std::time::Instant::now(), None));
        // Another order, no order, or another wallet: asked again.
        assert!(approved_just_now("w", 1, Some("order-b")).is_none());
        *APPROVED.lock().unwrap() = Some(("w".into(), 1, "order-a".into(), std::time::Instant::now(), None));
        assert!(approved_just_now("w", 1, None).is_none());
        assert!(approved_just_now("other", 1, Some("order-a")).is_none());
        // The same order's next part: covered, and the window starts again.
        *APPROVED.lock().unwrap() = Some(("w".into(), 1, "order-a".into(), std::time::Instant::now() - ONE_ORDER / 2 - ONE_ORDER / 4, None));
        assert!(approved_just_now("w", 1, Some("order-a")).is_some());
        assert!(APPROVED.lock().unwrap().as_ref().unwrap().3.elapsed() < ONE_ORDER / 4, "refreshed");
        // Too late: asked again.
        *APPROVED.lock().unwrap() = Some(("w".into(), 1, "order-a".into(), std::time::Instant::now() - ONE_ORDER, None));
        assert!(approved_just_now("w", 1, Some("order-a")).is_none());
    }

    #[test]
    fn only_the_exchange_pages_can_be_read() {
        for path in ["swaps", "swaps?coins=sol&sides=sell,buy", "swaps/history?before=1797960000", "swaps/history/orders?of=sell-216,buy-21", "swaps/mine", "swaps/goal", "books/mine"] {
            assert!(market_page(path), "{path}");
        }
        for path in ["", "me", "swaps/goal/", "swaps/goals", "swaps/../me", "/swaps/goal", "swaps/goal#x", "swaps/goal?a=../me", "admin/trades-goal"] {
            assert!(!market_page(path), "{path}");
        }
        assert!(!market_page(&format!("swaps?coins={}", "a".repeat(300))));
    }

    #[test]
    fn open_errors_ask_for_the_password() {
        assert_eq!(open_error(&OpenError::NeedsPassword), "password: needed");
        assert_eq!(open_error(&OpenError::WrongPassword), "password: wrong");
    }

    #[test]
    fn alerts_are_told_in_the_chosen_language() {
        let texts: Vec<(String, String)> = [
            ("Sold {0} ORN for {1} SOL. It's in your Solana balance.", "{0} ORN für {1} SOL verkauft. Das SOL ist in deinem Solana-Guthaben."),
            ("{0} took your offer to sell {1} ORN. Your wallet is locking the ORN for them.", "{0} hat dein Angebot über {1} ORN angenommen. Deine Wallet sperrt die ORN für ihn."),
            ("Someone", "Jemand"),
            ("Your buy order stopped. {0}", "Deine Kauforder wurde gestoppt. {0}"),
            ("{0}; SOL returned to your wallet", "{0}; SOL an deine Wallet zurückgegeben"),
            ("order expired", "Order abgelaufen"),
            ("A swap stopped.", "Ein Tausch wurde gestoppt."),
        ]
        .into_iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        assert_eq!(translate("A swap stopped.", &texts, 0).as_deref(), Some("Ein Tausch wurde gestoppt."));
        assert_eq!(
            translate("Sold 1,250.5 ORN for 0.625 SOL. It's in your Solana balance.", &texts, 0).as_deref(),
            Some("1,250.5 ORN für 0.625 SOL verkauft. Das SOL ist in deinem Solana-Guthaben.")
        );
        assert_eq!(
            translate("Someone took your offer to sell 1,000 ORN. Your wallet is locking the ORN for them.", &texts, 0).as_deref(),
            Some("Jemand hat dein Angebot über 1,000 ORN angenommen. Deine Wallet sperrt die ORN für ihn.")
        );
        assert_eq!(
            translate("Your buy order stopped. Order expired; SOL returned to your wallet.", &texts, 0).as_deref(),
            Some("Deine Kauforder wurde gestoppt. Order abgelaufen; SOL an deine Wallet zurückgegeben.")
        );
        // Not known: said in English, as it came.
        assert_eq!(translate("Something new happened.", &texts, 0), None);
        *ALERT_TEXTS.lock().unwrap() = Vec::new();
        assert_eq!(alert_text("A swap stopped."), "A swap stopped.");
    }
}

#[cfg(desktop)]
pub(crate) mod ai;

#[cfg(test)]
mod e2e;
