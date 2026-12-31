//! Orien Exchange in Wallet 2.0: buy ORN with SOL, sell parts of ORN into
//! other people's buy orders. Everything runs on `orien-book` on Solana
//! (mainnet `91kXkHE87VAvHr52oKrXcMyycSc1jkyYrSgWLMAuMCdD`), which fills a
//! buy order in parts: the buyer commits to 64 secret hashes, and each
//! seller sells any part of what is left under a secret of its own.
//!
//! This is the 1.x `orders.rs` carried over, with the orders list and the
//! journal in the same files, so nothing placed under 1.x is lost. What
//! changed, and why (1.x lost a buy order's random one-time key when a
//! background step wrote an old copy of the list over a new order, and the
//! SOL sent to that address was stranded):
//!
//! 1. A buy order's keys are never random. The one-time funding key is the
//!    wallet's `order_key(index)`, made from the recovery phrase and the
//!    order's number; the order account's key and the secrets' seed come
//!    from that key. Restoring the phrase gives every order's keys back.
//! 2. The list is only ever read, changed and saved under one lock
//!    ([`change`]), and every key is also appended to a journal first.
//! 3. [`find_funds`] checks the first [`SCAN`] derived addresses for SOL
//!    left behind and sends it back, whatever happened to the files.
//! 4. Every step checks Solana first and only then acts, so a crash at any
//!    point is picked up where it stopped (see the tests).
//!
//! Nothing here touches Tauri or the session: the commands in
//! `exchange_cmd.rs` do the authentication and hand this module what it
//! needs, which also lets the tests run against a pretend Solana and Market.

use crate::money;
use orien_crypto::Hash32;
use orien_net::store::write_replacing;
use orien_swap::book::{self as books, BOOK_LEN, BookTerms, MIN_PART, Secrets};
use orien_swap::order::DEFAULT_EXPIRY_SECONDS;
use orien_swap::sol::{CUSHION, FEE, FEE_KEY_FEES, LAST_CLAIM_SECONDS, MIN_LAMPORTS, RESEND_SECONDS};
use orien_swap::solana::{self, Keypair, LAMPORTS_PER_SOL, Landed, Pubkey, Solana};
use orien_swap::swap::{LockRef, Orien};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// The most a buy order can be (the Market's own cap).
pub const MAX_ORDER_LAMPORTS: u64 = 10 * LAMPORTS_PER_SOL;
/// Seconds that must remain on a part before ORN are locked for it.
const MIN_FILL_SAFETY_SECONDS: i64 = 1_800;
/// How long a part's SOL is held for its seller on Solana. It must outlast
/// the seller's ORN lock (`BOOK_ORN_EPOCHS`) by `BOOK_CLAIM_MARGIN`: the
/// buyer holds the secrets, so while the ORN can still be claimed with one,
/// the seller must still be able to claim the SOL with it.
const BOOK_FILL_WINDOW: i64 = 5 * 3_600;
/// How long a seller's ORN stay locked for a part, in epochs: it ends at the
/// start of the third epoch on, two to three hours later. One more than
/// Orien's least (two), so a lock signed as an epoch closes, or under a
/// clock a little ahead, is never refused: refused, it would stay this
/// wallet's pending order and hold up every later payment. So a lock is
/// signed at any time of the epoch, with a whole epoch to reach Orien.
const BOOK_ORN_EPOCHS: u64 = 3;
/// Time left to claim the SOL after the ORN lock has ended at the latest.
const BOOK_CLAIM_MARGIN: i64 = 1_800;
/// How long a part must last, from now, for a seller to lock ORN for it:
/// the lock (two epochs at most), the claim margin, and half an hour to
/// finalize and sign. The Market reserves parts for this long.
pub fn book_part_needs(orien: &dyn Orien) -> i64 {
    BOOK_ORN_EPOCHS as i64 * orien.epoch_seconds() as i64 + BOOK_CLAIM_MARGIN + 1_800
}
/// When a part held until `deadline` is too old for its seller's wallet to
/// lock ORN for it: the lock could then outlast the part (see the steps).
fn part_send_by(orien: &dyn Orien, deadline: i64) -> i64 {
    deadline - BOOK_ORN_EPOCHS as i64 * orien.epoch_seconds() as i64 - BOOK_CLAIM_MARGIN
}
/// How many derived order addresses "Find my funds" checks.
pub const SCAN: u32 = 300;
/// How many empty addresses in a row, past the last used one, end a scan.
const SCAN_GAP: u32 = 50;
/// The scan runs again after this long (seconds) while the wallet is in use.
pub const SCAN_EVERY: u64 = 6 * 3600;
/// The error a step gives when it needs the wallet's approval to sign.
pub const APPROVAL: &str = "approval";

pub type Result<T> = std::result::Result<T, String>;

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// "0.15", from lamports.
pub fn show_sol(lamports: u64) -> String {
    let text = format!("{}.{:09}", lamports / LAMPORTS_PER_SOL, lamports % LAMPORTS_PER_SOL);
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Lamports, from "0.15".
pub fn read_sol(text: &str) -> Result<u64> {
    let text = text.trim();
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    if (whole.is_empty() && fraction.is_empty())
        || !whole.chars().all(|c| c.is_ascii_digit())
        || !fraction.chars().all(|c| c.is_ascii_digit())
        || fraction.len() > 9
    {
        return Err("Enter an amount of SOL, like 0.5".into());
    }
    let whole: u64 = if whole.is_empty() { 0 } else { whole.parse().map_err(|_| "That amount is too large.".to_string())? };
    let fraction: u64 = format!("{fraction:0<9}").parse().unwrap_or(0);
    whole
        .checked_mul(LAMPORTS_PER_SOL)
        .and_then(|l| l.checked_add(fraction))
        .ok_or_else(|| "That amount is too large.".into())
}

/// Which Solana this copy uses: mainnet, or devnet for test copies
/// (debug builds with `ORIEN_EXCHANGE_CLUSTER=devnet`).
pub fn cluster() -> &'static str {
    if cfg!(debug_assertions) && std::env::var("ORIEN_EXCHANGE_CLUSTER").is_ok_and(|v| v == "devnet") { "devnet" } else { "mainnet" }
}

pub fn solana_for(cluster: &str) -> Solana {
    if cluster == "devnet" { Solana::devnet() } else { Solana::mainnet() }
}

/// Which `orien-book` program this build uses on `cluster`.
pub fn book_program_id(cluster: &str) -> Result<Pubkey> {
    if cfg!(debug_assertions)
        && let Ok(val) = std::env::var("ORIEN_BOOK_PROGRAM")
        && !val.trim().is_empty()
    {
        return solana::address(val.trim()).map_err(|_| "Invalid ORIEN_BOOK_PROGRAM address.".to_string());
    }
    if cluster == "devnet" {
        return solana::address(books::DEVNET_BOOK_PROGRAM).map_err(|e| e.to_string());
    }
    match books::MAINNET_BOOK_PROGRAM {
        Some(id) => solana::address(id).map_err(|e| e.to_string()),
        None => Err("Buy orders that fill in parts aren't on mainnet yet.".into()),
    }
}

/// What the Market does for the exchange. The real one is the signed-in
/// Orien Network session; the tests pretend.
pub trait Market: Sync {
    /// Registers a part-filling order with its 64 secrets; the Market's number for it.
    fn register_book_order(&self, order_pubkey: &str, secrets: &[String]) -> Result<i64>;
    /// This account's part-filling orders (as buyer) and parts (as seller).
    fn my_book_orders(&self) -> Result<Value>;
    /// Reserves `orn` of order `id` for this seller on Solana; the part.
    fn reserve_book_part(&self, id: i64, seller_sol: &str, wallet: &str, orn: u64) -> Result<Value>;
    /// Reports the seller's ORN lock for part `part`; the Market settles it.
    fn report_book_fill(&self, part: i64, lock_from: &str, lock_seq: u64) -> Result<Value>;
    /// The swap board's own calls, for sell offers (1.x's): a GET of `path`.
    fn board_get(&self, _path: &str) -> Result<Value> {
        Err("The swap board isn't available here.".into())
    }
    /// The swap board's own calls: a POST of `body` to `path`.
    fn board_post(&self, _path: &str, _body: Value) -> Result<Value> {
        Err("The swap board isn't available here.".into())
    }
}

/// What the steps work with.
pub struct Env<'a> {
    pub dir: &'a Path,
    pub sol: &'a Solana,
    pub cluster: &'a str,
    pub market: &'a dyn Market,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderRole {
    Buyer,
    Seller,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderStage {
    // Buyer
    Funding,
    Opening,
    Registering,
    Open,
    Cancelling,
    Settling,
    // Seller
    Reserving,
    LockingOrn,
    ReportingFill,
    // Terminal
    Done,
    Cancelled { why: String },
}

/// A part of a buy order whose SOL Solana holds for its seller: what the
/// buyer waits for, or what this wallet, as the seller, has to finish.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldPart {
    pub index: u8,
    pub orn: u64,
    pub lamports: u64,
    /// When it was taken, or first seen here (Unix seconds, as all below).
    pub since: i64,
    /// From then on a seller's wallet no longer locks its ORN for it.
    pub send_by: i64,
    /// Its SOL is held until then, unless the sale finishes.
    pub back_at: i64,
    /// "waiting" for the seller's ORN, "sent", "arrived" (the buyer has
    /// them) or "dropped" (given up); None while the Market hasn't said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
}

/// One order as the wallet keeps it in `funded-orders.json`. The fields are
/// those of 1.x, so its file loads as it is.
#[derive(Clone, Serialize, Deserialize)]
pub struct KeptOrder {
    pub id: String,
    pub role: OrderRole,
    pub stage: OrderStage,
    pub cluster: String,
    pub program: String,
    #[serde(default)]
    pub server_id: Option<i64>,
    pub order_pubkey: String,
    pub orn: u64,
    pub lamports: u64,
    pub hash: [u8; 32],
    pub buyer_orien: String,
    pub buyer_sol: String,
    pub expiry: i64,
    pub max_fill_window: i64,
    #[serde(default)]
    pub wallet: Option<PathBuf>,
    pub created: u64,
    #[serde(default)]
    pub problem: Option<String>,
    /// The wallet (Orien address) this order belongs to. Absent on orders from 1.x.
    #[serde(default)]
    pub owner: Option<String>,
    /// Buyer: which of the wallet's `order_key(index)` keys this order uses.
    #[serde(default)]
    pub key_index: Option<u32>,

    // Buyer secrets and funding state (never given to the window)
    #[serde(default)]
    pub secret: Option<[u8; 32]>,
    #[serde(default)]
    pub one_time: Option<String>,
    #[serde(default)]
    pub order_key: Option<String>,
    #[serde(default)]
    pub authority_key: Option<String>,
    #[serde(default)]
    pub to_pay: u64,
    #[serde(default)]
    pub arrived: u64,
    #[serde(default)]
    pub swept: bool,
    /// Buyer: when an order still being paid or opened was cancelled. SOL
    /// that lands after it (a payment already on its way) goes back for a
    /// while yet, and an open that landed is cancelled on Solana.
    #[serde(default)]
    pub cancelled_at: Option<u64>,
    /// Buyer: an open was sent for this order at least once. From then on
    /// it is never paid again from the wallet's own balance: its SOL went
    /// into the order, or is still at its address, which opens it again.
    #[serde(default)]
    pub open_sent: bool,
    /// Book order (the buyer's, or the one a sale is into): when Solana (its
    /// time) first answered that the order's account is gone, and when last. One answer isn't believed:
    /// a service behind the others can say so of a live order.
    #[serde(default)]
    pub gone_seen: Option<(i64, i64)>,
    #[serde(default)]
    pub sent: Option<(String, i64)>,

    // Seller state
    #[serde(default)]
    pub seller_sol: Option<String>,
    #[serde(default)]
    pub lock_from: u64,
    #[serde(default)]
    pub lock_seq: Option<u64>,
    #[serde(default)]
    pub lock_until: u64,
    #[serde(default)]
    pub reported: bool,
    /// Seller: when this wallet first saw its part's secret out (Solana
    /// time) while the part's SOL still waited for it.
    #[serde(default)]
    pub secret_seen: Option<i64>,
    #[serde(default)]
    pub other_name: Option<String>,

    // Part-filling orders (`orien-book`)
    #[serde(default)]
    pub book: bool,
    #[serde(default)]
    pub filler: Option<String>,
    #[serde(default)]
    pub orn_left: Option<u64>,
    #[serde(default)]
    pub self_pay: bool,
    #[serde(default)]
    pub part_id: Option<i64>,
    #[serde(default)]
    pub index: Option<u8>,
    /// Buyer, paid from the wallet's own Solana balance: the payment sent
    /// (signature, and the block height after which it can't land), kept
    /// before it is sent so it is never sent twice.
    #[serde(default)]
    pub auto_paid: Option<(String, u64)>,
    /// Buyer: how much more SOL the wallet's own balance needs to pay, if short.
    #[serde(default)]
    pub short_by: u64,
    /// Buyer: the press of the button that placed it, as the window named
    /// it. Asked again with the same name, this order is the answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<String>,
    /// Parts whose SOL is held on Solana just now: a buy order's own, or the
    /// one part a sale is about.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held: Vec<HeldPart>,
    /// Fields a newer build wrote that this one doesn't know: kept, and
    /// written back as they were.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl KeptOrder {
    pub fn finished(&self) -> bool {
        match (&self.role, &self.stage) {
            (OrderRole::Buyer, OrderStage::Done | OrderStage::Cancelled { .. }) => self.swept,
            (OrderRole::Seller, OrderStage::Done | OrderStage::Cancelled { .. }) => true,
            _ => false,
        }
    }

    pub fn pay_address(&self) -> Option<String> {
        let kp = key_from_hex(self.one_time.as_deref()?).ok()?;
        Some(solana::text(&kp.pubkey()))
    }

    pub fn pay_link(&self) -> Option<String> {
        Some(format!("solana:{}?amount={}", self.pay_address()?, show_sol(self.to_pay)))
    }

    /// Whether it is this wallet's: by its owner, or (an order from 1.x,
    /// which named no owner) by the wallet file it was placed with.
    pub fn belongs_to(&self, owner: &str, wallet_file: &Path) -> bool {
        match &self.owner {
            Some(o) => o == owner,
            None => self.wallet.as_deref() == Some(wallet_file) || (self.role == OrderRole::Buyer && self.buyer_orien == owner),
        }
    }
}

// ---- The list, the journal ------------------------------------------------

fn file(dir: &Path) -> PathBuf {
    dir.join("funded-orders.json")
}

/// A list file of entries, read entry by entry. Entries this build can't
/// read (written by a newer one) are kept as they are, to be written back
/// unchanged. A file that isn't a list at all is an error: then nothing is
/// saved over it, and the steps that need it stop and say so. Missing: none.
pub fn read_entries<T: serde::de::DeserializeOwned>(path: &Path) -> Result<(Vec<T>, Vec<serde_json::Value>)> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((Vec::new(), Vec::new())),
        Err(e) => return Err(format!("Could not read {}: {e}", path.display())),
    };
    let entries: Vec<serde_json::Value> = serde_json::from_slice(&bytes).map_err(|e| unreadable(path, &e.to_string()))?;
    let (mut known, mut unknown) = (Vec::new(), Vec::new());
    for entry in entries {
        match serde_json::from_value::<T>(entry.clone()) {
            Ok(value) => known.push(value),
            Err(_) => unknown.push(entry),
        }
    }
    Ok((known, unknown))
}

/// Whether every list of this wallet's exchange is read whole: none
/// unreadable, none with entries this build can't read. SOL left at a
/// one-time address is only ever swept home when it is, since an entry it
/// can't see may be using that address.
pub fn whole(dir: &Path) -> Result<()> {
    let path = file(dir);
    let (_, unknown) = read_entries::<KeptOrder>(&path)?;
    if !unknown.is_empty() {
        return Err(unreadable(&path, "entries from a newer Orien Wallet"));
    }
    offers::whole(dir)
}

/// Said when a file of the exchange can't be read: it is left untouched.
pub fn unreadable(path: &Path, why: &str) -> String {
    format!(
        "Orien Wallet can't read {} ({why}). It was left exactly as it is and nothing in it was changed; the exchange steps that need it are stopped. Update Orien Wallet, or contact Orien support.",
        path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    )
}

/// The buy orders, for reading. A file that can't be read gives none here;
/// `change` refuses to touch it.
pub fn load(dir: &Path) -> Vec<KeptOrder> {
    read_entries(&file(dir)).map(|(known, _)| known).unwrap_or_default()
}

/// Saves `all`, with the entries this build couldn't read written back as
/// they were.
fn save_with(dir: &Path, all: &[KeptOrder], unknown: &[serde_json::Value]) -> Result<()> {
    let mut entries: Vec<serde_json::Value> = all.iter().map(|k| serde_json::to_value(k).map_err(|e| e.to_string())).collect::<Result<_>>()?;
    entries.extend(unknown.iter().cloned());
    let text = serde_json::to_string_pretty(&entries).map_err(|e| e.to_string())?;
    write_replacing(&file(dir), text.as_bytes(), true).map_err(|e| format!("could not save the buy order: {e}"))
}

/// Held across every read-change-save of the list. The steps spend seconds
/// on Solana between reading and saving; without this an order placed or
/// cancelled meanwhile was written over by their old copy.
static LIST: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Loads the list, lets `work` change it, and saves it if `work` succeeds,
/// all while no one else can.
pub fn change<R>(dir: &Path, work: impl FnOnce(&mut Vec<KeptOrder>) -> Result<R>) -> Result<R> {
    let _held = LIST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (mut all, unknown) = read_entries::<KeptOrder>(&file(dir))?;
    let result = work(&mut all)?;
    save_with(dir, &all, &unknown)?;
    Ok(result)
}

fn journal(dir: &Path) -> PathBuf {
    dir.join("funded-orders-keys.jsonl")
}

/// One line per buy order ever placed here: its one-time key, and where SOL
/// left at it goes back to. Only ever added to, and written before the
/// order is, so SOL sent to a one-time address can always be had back.
#[derive(Serialize, Deserialize, Clone)]
pub struct Journaled {
    pub id: String,
    pub cluster: String,
    pub one_time: String,
    pub refund: String,
    pub created: u64,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub key_index: Option<u32>,
}

fn journaled(dir: &Path) -> Vec<Journaled> {
    fs::read_to_string(journal(dir))
        .map(|text| text.lines().filter_map(|line| serde_json::from_str::<Journaled>(line).ok()).collect())
        .unwrap_or_default()
}

/// The one-time Solana addresses `owner` paid buy orders and sell offers
/// through, on this computer.
pub fn pay_addresses(dir: &Path, owner: &str) -> std::collections::HashSet<String> {
    let orders = journaled(dir).into_iter().filter(|j| j.owner.as_deref() == Some(owner)).filter_map(|j| Some(solana::text(&key_from_hex(&j.one_time).ok()?.pubkey())));
    let takes = offers::journal(dir).into_iter().filter(|j| j.owner == owner).filter_map(|j| j.address);
    orders.chain(takes).collect()
}

/// What this computer's own files say `owner` sold on the Exchange, for its
/// activity. Read without waiting for a step under way.
pub fn trades(dir: &Path, owner: &str) -> crate::activity::Trades {
    let mut known = offers::trades(dir, owner);
    known.sold.extend(load(dir).into_iter().filter(|o| o.role == OrderRole::Seller && o.owner.as_deref() == Some(owner)).filter_map(|o| Some(format!("{owner}/{}", o.lock_seq?))));
    known
}

/// When `owner` placed its sell orders on this computer, by the account each
/// locks its ORN to.
pub fn placed(dir: &Path, owner: &str) -> std::collections::BTreeMap<String, u64> {
    offers::placed(dir, owner)
}

fn write_journal(dir: &Path, order: &KeptOrder) -> Result<()> {
    use std::io::Write;
    let Some(one_time) = order.one_time.clone() else { return Ok(()) };
    let line = serde_json::to_string(&Journaled {
        id: order.id.clone(),
        cluster: order.cluster.clone(),
        one_time,
        refund: order.buyer_sol.clone(),
        created: order.created,
        owner: order.owner.clone(),
        key_index: order.key_index,
    })
    .map_err(|e| e.to_string())?;
    let mut options = fs::OpenOptions::new();
    options.append(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(journal(dir)).map_err(|e| format!("could not save the buy order: {e}"))?;
    file.write_all(format!("{line}\n").as_bytes())
        .and_then(|_| file.sync_all())
        .map_err(|e| format!("could not save the buy order: {e}"))
}

// ---- Keys -----------------------------------------------------------------

fn key_from_hex(text: &str) -> Result<Keypair> {
    let bytes: [u8; 32] = hex::decode(text)
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| "a saved Solana key is damaged".to_string())?;
    Ok(Keypair::from_secret(&bytes))
}

/// Everything one buy order needs, made from the wallet's `order_key(index)`.
pub struct Derived {
    /// The one-time address the buyer pays, and that opens the order.
    pub one_time: [u8; 32],
    /// The order account's own key.
    pub order: [u8; 32],
    /// The seed of the order's 64 secrets.
    pub seed: [u8; 32],
}

pub fn derive(order_key: [u8; 32]) -> Derived {
    Derived {
        one_time: order_key,
        order: blake3::derive_key("orien exchange order account 2026-12-14", &order_key),
        seed: blake3::derive_key("orien exchange order secrets 2026-12-14", &order_key),
    }
}

/// An order's 64 secrets, from its seed.
fn book_secrets(seed: &[u8; 32]) -> Vec<[u8; 32]> {
    (0..books::SECRETS as u8)
        .map(|i| {
            let mut x = *seed;
            x[0] ^= i;
            orien_ledger::types::lock_hash(&x)
        })
        .collect()
}

/// Whether anything of `derived` was ever used on Solana: SOL at its
/// one-time address, or the order account. When only one Solana service can
/// say it wasn't, the Market is asked too: it knows this account's orders by
/// their Solana address, and never lists one address twice.
fn used(env: &Env, program: &Pubkey, derived: &Derived) -> Result<bool> {
    let one_time = Keypair::from_secret(&derived.one_time).pubkey();
    let order = Keypair::from_secret(&derived.order).pubkey();
    let reach = |e: anyhow::Error| not_placed(e);
    if env.sol.balance(&one_time).map_err(reach)? > 0 {
        return Ok(true);
    }
    let book = env.sol.book(program, &order);
    let one_says = book.as_ref().is_err_and(solana::one_says_missing);
    if solana::or_missing(book).map_err(reach)?.is_some() {
        return Ok(true);
    }
    // Used once and emptied since (paid, swept or closed): its history stays,
    // and the number must never come up again.
    if env.sol.ever_used(&one_time).map_err(reach)? || env.sol.ever_used(&order).map_err(reach)? {
        return Ok(true);
    }
    if !one_says {
        return Ok(false);
    }
    let mine = env.market.my_book_orders().map_err(|_| NO_NETWORK.to_string())?;
    let order = solana::text(&order);
    Ok(mine["orders"].as_array().is_some_and(|all| all.iter().any(|o| o["order_pubkey"].as_str() == Some(order.as_str()))))
}

/// The number of the wallet's next buy order: after every number this
/// wallet's list and journal know, and skipping any number whose addresses
/// Solana shows used (a lost file must never make a number come up twice).
fn next_index(env: &Env, owner: &str, program: &Pubkey, order_key: &(dyn Fn(u32) -> [u8; 32] + Sync)) -> Result<u32> {
    let known = load(env.dir)
        .iter()
        .filter(|o| o.owner.as_deref() == Some(owner))
        .filter_map(|o| o.key_index)
        .chain(journaled(env.dir).iter().filter(|j| j.owner.as_deref() == Some(owner)).filter_map(|j| j.key_index))
        .max();
    // Any number Solana shows never used is safe. After a restore (lost
    // files, many past orders) the jumps grow, 1, 2, 4, 8…, so a long
    // history is passed in a few dozen checks, not one at a time.
    for index in jump_sequence(known) {
        if !used(env, program, &derive(order_key(index)))? {
            return Ok(index);
        }
    }
    Err("Could not find a free buy order number. Use Find my funds, then try again.".into())
}

/// The numbers `next_index` tries, after the newest known one: the next,
/// then jumps of 1, 2, 4…, forty in all. Find my funds looks at the same.
fn jump_sequence(known: Option<u32>) -> impl Iterator<Item = u32> {
    let mut index = Some(known.map_or(0, |i| i.saturating_add(1)));
    let mut jump = 1u32;
    std::iter::from_fn(move || {
        let at = index?;
        index = at.checked_add(jump);
        jump = jump.saturating_mul(2);
        Some(at)
    })
    .take(40)
}

/// This wallet's newest buy order number, from the list and the journal.
fn list_newest(list: &[KeptOrder], journal: &[Journaled], owner: &str) -> Option<u32> {
    list.iter()
        .filter(|o| o.owner.as_deref() == Some(owner))
        .filter_map(|o| o.key_index)
        .chain(journal.iter().filter(|j| j.owner.as_deref() == Some(owner)).filter_map(|j| j.key_index))
        .max()
}

// ---- Placing, selling, cancelling ----------------------------------------

/// What a new buy order needs besides the chain.
pub struct NewBuy<'a> {
    pub owner: &'a str,
    pub wallet_file: &'a Path,
    pub orn: u64,
    pub lamports: u64,
    pub refund: &'a str,
    /// The Market's key that fills parts.
    pub filler: &'a str,
    /// The wallet's `order_key`.
    pub order_key: &'a (dyn Fn(u32) -> [u8; 32] + Sync),
    /// The wallet's Solana key, which cancels the order.
    pub authority: [u8; 32],
    /// The key of the wallet's own Solana address (where its SOL balance is).
    /// When refunds go there, the order is paid from that balance at once,
    /// as in 1.x: nothing to send by hand.
    pub own: Option<[u8; 32]>,
    /// The window's name for this one order. While the order it placed is
    /// still going, asking again with it gives that order, never a second.
    pub request: Option<&'a str>,
}

/// Why an order wasn't placed. Nothing goes on by itself after any of
/// these: the person decides whether to place it again.
pub const NO_SOLANA: &str = "Order not placed. The wallet couldn't reach Solana. Try again later.";
pub const SOLANA_DISAGREES: &str = "Order not placed. Solana's services gave different answers. Try again later.";
pub const NO_NETWORK: &str = "Order not placed. The wallet couldn't reach Orien Network. Try again later.";
/// The payment was handed to Solana, which didn't say it took it.
pub const NOT_PAID: &str = "Order not placed. Solana didn't accept the payment. Try again later. If any SOL left this wallet, it comes back by itself.";

/// What a Solana read that failed before an order was made means.
fn not_placed(error: impl std::fmt::Display) -> String {
    if error.to_string().contains("disagree") { SOLANA_DISAGREES } else { NO_SOLANA }.into()
}

/// Held while an order is placed, so a second press waits for the first
/// and then finds its order, and no two orders are ever given one number.
static PLACING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Whether `refund` can be paid SOL back.
pub fn check_refund(sol: &Solana, refund: &str) -> Result<String> {
    let refund = refund.trim();
    let key = solana::address(refund).map_err(|_| "That is not a SOL address.".to_string())?;
    match orien_swap::sol::payable(sol, &key).map_err(|e| e.to_string())? {
        None => Err("This wallet's Solana address can't receive SOL just now. Try again in a moment.".into()),
        Some(0) => Err("This wallet's Solana balance is empty. Add SOL to this wallet's Solana address, then try again.".into()),
        Some(_) => Ok(refund.into()),
    }
}

/// Buyer: makes a buy order and keeps it, with its keys, before anything
/// can be paid to it. Returns its id.
pub fn create_buy_order(env: &Env, new: &NewBuy) -> Result<String> {
    if new.orn == 0 {
        return Err("Enter an amount of ORN to buy.".into());
    }
    if new.lamports < MIN_LAMPORTS {
        return Err(format!("Smallest buy order is {} SOL.", show_sol(MIN_LAMPORTS)));
    }
    if new.lamports > MAX_ORDER_LAMPORTS {
        return Err(format!("Buy orders are limited to {} SOL per order for now.", show_sol(MAX_ORDER_LAMPORTS)));
    }
    let filler = solana::address(new.filler.trim()).map_err(|_| "The Market has no order book open right now.".to_string())?;
    let program = book_program_id(env.cluster)?;
    let _placing = PLACING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // This press placed its order already (the answer was lost, or it was
    // pressed again meanwhile): that order, never another.
    if let Some(request) = new.request
        && let Some(placed) = load(env.dir).into_iter().find(|o| {
            o.request.as_deref() == Some(request)
                && o.owner.as_deref() == Some(new.owner)
                && !matches!(o.stage, OrderStage::Done | OrderStage::Cancelled { .. })
        })
    {
        return Ok(placed.id);
    }
    // Paid from this wallet's own Solana balance when that's where refunds go (1.x).
    let own = new.own.filter(|key| new.refund.trim() == solana::text(&Keypair::from_secret(key).pubkey()));
    let refund = if own.is_some() { new.refund.trim().to_string() } else { check_refund(env.sol, new.refund)? };
    let buyer_orien = new.owner.to_string();
    let auth_kp = Keypair::from_secret(&new.authority);

    let order_rent = env.sol.rent(BOOK_LEN).map_err(not_placed)?;
    let rent0 = env.sol.rent(0).map_err(not_placed)?;
    let auth_topup = authority_topup(env.sol, &auth_kp.pubkey()).map_err(not_placed)?;
    let needed = new.lamports + order_rent + rent0 + 3 * FEE + auth_topup;
    // Checked before anything is made: Solana refuses a payment that would
    // leave a wallet with some SOL but less than its minimum.
    if let Some(key) = own {
        let balance = env.sol.balance(&Keypair::from_secret(&key).pubkey()).map_err(not_placed)?;
        if let Some(problem) = short_for_order(balance, new.lamports, needed + CUSHION, rent0) {
            return Err(problem);
        }
    }

    // One order is made at a time (`PLACING`): nothing else gives out a
    // number, so the list isn't held while Solana is asked about it, and the
    // orders under way go on meanwhile.
    let index = next_index(env, new.owner, &program, new.order_key)?;
    let derived = derive((new.order_key)(index));
    let hash = Secrets::from_secrets(&book_secrets(&derived.seed)).ok_or("could not make the order's secrets")?.root();
    let order_pubkey = solana::text(&Keypair::from_secret(&derived.order).pubkey());
    let id = hex::encode(hash);

    let kept = KeptOrder {
        id: id.clone(),
        role: OrderRole::Buyer,
        stage: OrderStage::Funding,
        cluster: env.cluster.into(),
        program: solana::text(&program),
        server_id: None,
        order_pubkey,
        orn: new.orn,
        lamports: new.lamports,
        hash,
        buyer_orien,
        buyer_sol: refund,
        expiry: 0,
        // A part a seller abandons goes back within the hour.
        max_fill_window: BOOK_FILL_WINDOW,
        wallet: Some(new.wallet_file.to_path_buf()),
        created: now(),
        problem: None,
        owner: Some(new.owner.to_string()),
        key_index: Some(index),
        secret: Some(derived.seed),
        one_time: Some(hex::encode(derived.one_time)),
        order_key: Some(hex::encode(derived.order)),
        authority_key: Some(hex::encode(new.authority)),
        to_pay: needed + CUSHION,
        arrived: 0,
        swept: false,
        cancelled_at: None,
        open_sent: false,
        gone_seen: None,
        sent: None,
        seller_sol: None,
        lock_from: 0,
        lock_seq: None,
        lock_until: 0,
        reported: false,
        secret_seen: None,
        other_name: None,
        book: true,
        filler: Some(solana::text(&filler)),
        orn_left: None,
        // Paid from the wallet's own balance from the start (1.x), so a
        // payment that fails now is tried again by the steps.
        self_pay: own.is_some(),
        part_id: None,
        index: None,
        auto_paid: None,
        short_by: 0,
        request: new.request.map(str::to_string),
        held: Vec::new(),
        extra: Default::default(),
    };
    // The key is journaled first, then the order listed. Whatever happens
    // between the two, SOL sent to its address can be had back.
    let _held = LIST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    write_journal(env.dir, &kept)?;
    let (mut all, unknown) = read_entries::<KeptOrder>(&file(env.dir))?;
    all.push(kept);
    save_with(env.dir, &all, &unknown)?;
    drop(_held);
    // Paid at once, tried once. If the payment doesn't go, the order is given
    // up here and the person is told: it never goes on trying by itself.
    if let Some(key) = own
        && let Err(unpaid) = pay_order_once(env, &id, &key)
    {
        return give_up(env, id, unpaid);
    }
    Ok(id)
}

/// Takes back an order just made whose payment didn't go, and says why it
/// wasn't placed. One paid meanwhile after all (by the steps) stands.
fn give_up(env: &Env, id: String, unpaid: Unpaid) -> Result<String> {
    let stands = change(env.dir, |all| {
        let Some(at) = all.iter().position(|o| o.id == id) else { return Ok(false) };
        let order = &mut all[at];
        if order.stage != OrderStage::Funding || order.open_sent || order.auto_paid.is_some() {
            return Ok(true);
        }
        match unpaid {
            // Nothing was sent: as if it was never made. Its key stays in
            // the journal, so its number is never used again.
            Unpaid::NotSent(_) => {
                all.remove(at);
            }
            // It may have reached Solana all the same: kept as cancelled, so
            // the steps send back whatever arrives.
            Unpaid::Unsure(_) => {
                order.stage = OrderStage::Cancelled { why: "cancelled before funding; anything sent goes back to your SOL wallet".into() };
                order.cancelled_at = Some(now());
                order.problem = None;
            }
        }
        Ok(false)
    })?;
    if stands {
        return Ok(id);
    }
    Err(match unpaid {
        Unpaid::NotSent(error) => not_placed(error),
        Unpaid::Unsure(_) => NOT_PAID.into(),
    })
}

/// Everything a buy order paid from this wallet's own Solana balance needs
/// besides the order itself, as `short_for_order` counts it: the deposit,
/// fees and cushion, the most the authority could need topping up, and the
/// minimum Solana keeps in the wallet.
pub fn order_extras(sol: &Solana) -> Result<u64> {
    let err = |e: anyhow::Error| format!("Could not reach Solana: {e}");
    let (order_rent, rent0) = (sol.rent(BOOK_LEN).map_err(err)?, sol.rent(0).map_err(err)?);
    Ok(order_rent + 2 * rent0 + 4 * FEE + CUSHION + rent0 + FEE_KEY_FEES * FEE)
}

/// Why this wallet's own Solana balance can't pay a buy order of `lamports`
/// that needs `to_pay` in all (1.x's words), if it can't.
pub fn short_for_order(balance: u64, lamports: u64, to_pay: u64, rent0: u64) -> Option<String> {
    let extras = to_pay.saturating_sub(lamports) + FEE;
    if balance.checked_sub(lamports + extras).is_some_and(|left| left == 0 || left >= rent0) {
        return None;
    }
    let most = balance.saturating_sub(extras + rent0);
    Some(format!(
        "This wallet has {} SOL. Besides the order's {} SOL, Solana needs about {} SOL for its deposit and fees (most of it comes back) and keeps {} SOL in the wallet. The most this order can be is {} SOL.",
        show_sol(balance),
        show_sol(lamports),
        show_sol(extras),
        show_sol(rent0),
        show_sol(most / 10_000 * 10_000)
    ))
}

/// The approval kept for paying buy order number `index` from the wallet:
/// negative, so it never meets a swap board offer's number.
/// By the wallet too: two wallets in this app each have an order number 0.
pub fn order_approval(index: u32, wallet: &Path) -> i64 {
    let hash = wallet.to_string_lossy().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3));
    -1 - (((hash & 0x7_ffff) << 20) | (index as u64 & 0xf_ffff)) as i64
}

/// The stored approval for one sale into a buy order: by the sale's own id,
/// so two sales into the same order keep one each. Below every buy order's.
pub fn sale_approval(id: &str) -> i64 {
    let hash = id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3));
    -(1_i64 << 40) - (hash & 0xff_ffff_ffff) as i64
}

/// True once Solana has said `order`'s book account is gone on two reads
/// at least 30 s apart (its own time), within five minutes of each other.
/// Notes this read either way.
fn gone_confirmed(order: &mut KeptOrder, t: i64) -> bool {
    seen_gone(&mut order.gone_seen, t)
}

pub(crate) fn seen_gone(seen: &mut Option<(i64, i64)>, t: i64) -> bool {
    let first = match *seen {
        Some((first, last)) if t - last <= 300 => first,
        _ => t,
    };
    *seen = Some((first, t));
    t - first >= 30
}

/// Why a buy order can't be cancelled while a part is held.
pub fn part_held(minutes: i64) -> String {
    format!("A seller is filling part of this order, or gave that part up. Its SOL comes back when the part's time runs out, in {minutes} min; cancel after that.")
}
/// A buy order no seller can fill any more.
pub const TOO_SHORT: &str = "Sellers can't fill this order any more: it has too little time left for a sale. Cancel it to get the SOL back, and place a new one if you like.";

/// How a failed payment from the wallet starts.
pub const PAY_FAILED: &str = "Couldn't send the SOL just now";

/// Sends `to_pay` to `to` from the wallet's own Solana key, once: only the
/// part not there yet, never while an earlier payment (`paid`) could still
/// land or after it landed, and not at all when the balance falls short (then the shortfall is
/// returned, and nothing is sent). 0: paid, or nothing left to pay.
///
/// `untouched`: nothing has taken from `to` yet (no order opened from it, no
/// lock made), so what it holds is all that was paid. Then a payment that
/// landed but falls short (what's needed went up since) is topped up once
/// per rise; otherwise it is never paid again.
pub fn pay_once(sol: &Solana, own: &[u8; 32], to: &Pubkey, to_pay: u64, paid: &mut Option<(String, u64)>, untouched: bool) -> Result<u64> {
    let key = Keypair::from_secret(own);
    let arrived = sol.balance(to).map_err(|e| e.to_string())?;
    if arrived >= to_pay {
        return Ok(0);
    }
    if let Some((signature, last)) = paid.as_ref() {
        // Solana couldn't be asked about it: not known either way, so it is
        // waited for, never paid again on a guess.
        let Ok(status) = sol.transaction_status(signature) else { return Ok(0) };
        if status.is_some_and(|s| s.error.is_none()) {
            // It landed. Once the order or the lock is made, the address
            // keeps a little (rent, fees) that would look like a short
            // payment: never paid again from here then. Untouched, what it
            // left there is read from Solana's record of the payment itself,
            // never from a balance a service behind the others reports: only
            // a payment that really left it short is topped up.
            let left = match sol.balance_after(signature, to) {
                Ok(Some(left)) => left,
                _ => return Ok(0),
            };
            if !untouched || left >= to_pay {
                return Ok(0);
            }
            *paid = None;
            let need = to_pay - left;
            return send_short(sol, &key, to, need, paid);
        } else {
            // Sent already: wait for it while it can still land. Once it
            // can't, it is forgotten, so the order can be cancelled or paid.
            // Paying again is the one thing a wrong "it isn't there" makes
            // costly, so this takes two services that say so.
            if !sol.never_landed(signature, *last).unwrap_or(false) {
                return Ok(0);
            }
            *paid = None;
        }
    }
    send_short(sol, &key, to, to_pay - arrived, paid)
}

/// Sends `need` to `to` from `key`, keeping the payment in `paid` before it
/// goes. Returns how much more the wallet needs, if short.
fn send_short(sol: &Solana, key: &Keypair, to: &Pubkey, need: u64, paid: &mut Option<(String, u64)>) -> Result<u64> {
    let balance = sol.balance(&key.pubkey()).map_err(|e| e.to_string())?;
    if balance < need + FEE {
        return Ok(need + FEE - balance);
    }
    // Solana refuses a payment that leaves a wallet some SOL but less than
    // its minimum. Then everything goes: what isn't needed comes back with
    // the swap's leftovers.
    let send = send_amount(balance, need, sol.rent(0).map_err(|e| e.to_string())?);
    let (blockhash, last) = sol.blockhash_lifetime().map_err(|e| e.to_string())?;
    let wire = solana::transaction(&key, &[], &[solana::transfer(&key.pubkey(), to, send)], blockhash).map_err(|e| e.to_string())?;
    // Kept before it is sent, so a crash after sending can't pay twice.
    *paid = Some((solana::signature_of(&wire), last));
    if let Err(error) = sol.send(&wire) {
        *paid = None;
        return Err(format!("{PAY_FAILED} ({error}). Trying again shortly."));
    }
    Ok(0)
}

/// How much to send for `need` from a wallet holding `balance`: all of it
/// (less the fee) when paying `need` would leave less than Solana's
/// `minimum` behind but more than nothing.
pub fn send_amount(balance: u64, need: u64, minimum: u64) -> u64 {
    let left = balance.saturating_sub(need + FEE);
    if left > 0 && left < minimum { balance - FEE } else { need }
}

/// Why a buy order's payment didn't go.
enum Unpaid {
    /// Nothing was handed to Solana.
    NotSent(String),
    /// It was, and Solana's answer wasn't a yes; or it couldn't be noted.
    Unsure(String),
}

/// Pays buy order `id` from the wallet's own Solana balance (`own`), if it
/// was placed to be and isn't paid yet. Tries a few times over a few
/// seconds, as one slow answer from Solana must not leave it to the person.
/// For an order already placed; placing one tries once (`create_buy_order`).
pub fn pay_order(env: &Env, id: &str, own: &[u8; 32]) -> Result<()> {
    let mut last = Ok(());
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
        last = pay_order_once(env, id, own).map_err(|unpaid| match unpaid {
            Unpaid::NotSent(error) | Unpaid::Unsure(error) => error,
        });
        if last.is_ok() {
            break;
        }
    }
    last
}

fn pay_order_once(env: &Env, id: &str, own: &[u8; 32]) -> std::result::Result<(), Unpaid> {
    // Saved whatever happens (a failure too), so the order shows why
    // and the steps try again.
    let mut outcome = Ok(());
    change(env.dir, |all| {
        let Some(order) = all.iter_mut().find(|o| o.id == id) else { return Ok(()) };
        if order.role != OrderRole::Buyer || order.stage != OrderStage::Funding {
            return Ok(());
        }
        // An open was sent for it once (and it is back here, refused or
        // not seen): its SOL went into the order, or is still at its
        // address, which opens it again by itself. Never paid again from
        // the wallet, whatever Solana can or can't say of the payment.
        if order.open_sent {
            return Ok(());
        }
        if order.buyer_sol != solana::text(&Keypair::from_secret(own).pubkey()) {
            return Ok(());
        }
        order.self_pay = true;
        let to = key_from_hex(order.one_time.as_deref().ok_or("missing funding key")?)?.pubkey();
        let mut paid = order.auto_paid.clone();
        // Still being paid: no open was ever sent from that address.
        let result = pay_once(env.sol, own, &to, order.to_pay, &mut paid, true);
        order.auto_paid = paid;
        match &result {
            Ok(short) => {
                order.short_by = *short;
                if order.problem.as_deref().is_some_and(|p| p.starts_with(PAY_FAILED)) {
                    order.problem = None;
                }
            }
            Err(error) => order.problem = Some(error.clone()),
        }
        outcome = result.map(|_| ());
        Ok(())
    })
    .map_err(Unpaid::Unsure)?;
    // Only sending says `PAY_FAILED`; anything else failed before it.
    outcome.map_err(|error| if error.starts_with(PAY_FAILED) { Unpaid::Unsure(error) } else { Unpaid::NotSent(error) })
}

fn authority_topup(sol: &Solana, auth: &Pubkey) -> Result<u64> {
    let balance = sol.balance(auth).map_err(|e| e.to_string())?;
    let minimum = sol.rent(0).map_err(|e| e.to_string())?;
    Ok(if balance >= minimum + 5 * FEE { 0 } else { (minimum + FEE_KEY_FEES * FEE).saturating_sub(balance) })
}

/// What's wrong with `payout` as a seller's SOL address, if anything.
pub fn payout_problem(sol: &Solana, payout: &str) -> Option<String> {
    let Ok(key) = solana::address(payout.trim()) else {
        return Some("That is not a SOL address.".into());
    };
    match orien_swap::sol::payable(sol, &key) {
        Ok(None) => Some("This wallet's Solana address can't receive SOL just now. Try again in a moment.".into()),
        _ => None,
    }
}

/// Seller: sells `orn` of a part-filling buy order. The Market reserves the
/// part on Solana under a secret of its own; the steps check it there
/// before locking a single ORN, then lock them and report the lock.
#[allow(clippy::too_many_arguments)]
pub fn fill_book_order(
    env: &Env,
    orien: &dyn offers::sales::Sells,
    owner: &str,
    wallet_file: &Path,
    server_id: i64,
    order_pubkey: &str,
    orn: u64,
    buyer_orien: &str,
    buyer_name: Option<String>,
    payout: &str,
) -> Result<String> {
    let payout = payout.trim();
    if let Some(problem) = payout_problem(env.sol, payout) {
        return Err(problem);
    }
    let program = book_program_id(env.cluster)?;
    let order_pk = solana::address(order_pubkey.trim()).map_err(|_| "That order has an invalid Solana address.".to_string())?;
    let buyer_orien_id = Hash32::from_str(buyer_orien.trim()).map_err(|_| "Invalid buyer Orien address.".to_string())?;
    if buyer_orien_id == orien.me() {
        return Err("You cannot fill your own buy order.".into());
    }
    let acct = env
        .sol
        .book(&program, &order_pk)
        .map_err(|e| format!("Could not check Solana: {e}"))?
        .ok_or_else(|| "That buy order is no longer open on Solana.".to_string())?;
    if acct.terms.buyer_orien != buyer_orien_id.0 {
        return Err("That buy order does not match Solana's on-chain record.".into());
    }
    if solana::text(&acct.terms.buyer) == payout {
        return Err("That SOL address is the buyer's own. Give your own SOL wallet address.".into());
    }
    if acct.share(orn).is_none() {
        return Err(format!(
            "Sell at least {} SOL worth, and leave at least that much of the order (or sell all of it).",
            show_sol(MIN_PART)
        ));
    }
    // Enough time for a part to outlast the ORN lock: refused here, before
    // a part of the buyer's order is held for nothing (orders made by older
    // builds hold a part for only an hour; any order near its expiry).
    let t = env.sol.time().map_err(|e| format!("Could not check Solana: {e}"))?;
    if acct.terms.expiry.min(t + acct.terms.max_fill_window) < t + book_part_needs(orien) {
        return Err("This buy order doesn't have enough time left to sell into.".into());
    }
    // The ORN and the fee of locking them, before the buyer's SOL is held:
    // a lock that can't be paid for keeps it held for hours for nothing.
    if let Some(why) = offers::sales::cant_lock(&orien.fees(), orien.spendable()?, orn) {
        return Err(why);
    }
    let next_seq = orien.next_seq().map_err(|e| e.to_string())?;
    // Set again as the lock is signed (see the Reserving step).
    let until = orien.epoch().map_err(|e| e.to_string())? + BOOK_ORN_EPOCHS;
    let part = env.market.reserve_book_part(server_id, payout, &orien.me().to_string(), orn)?;
    let part_id = part["id"].as_i64().ok_or("The Market did not return the part.")?;
    let hash: [u8; 32] = part["hash"]
        .as_str()
        .and_then(|h| hex::decode(h).ok())
        .and_then(|b| b.try_into().ok())
        .ok_or("The Market returned a damaged part.")?;
    let lamports = part["lamports"].as_u64().ok_or("The Market returned a damaged part.")?;
    let index = part["index"].as_u64().map(|i| i as u8);

    let id = format!("part-{part_id}");
    let kept = KeptOrder {
        id: id.clone(),
        role: OrderRole::Seller,
        stage: OrderStage::Reserving,
        cluster: env.cluster.into(),
        program: solana::text(&program),
        server_id: Some(server_id),
        order_pubkey: solana::text(&order_pk),
        orn,
        lamports,
        hash,
        buyer_orien: buyer_orien_id.to_string(),
        buyer_sol: solana::text(&acct.terms.buyer),
        expiry: acct.terms.expiry,
        max_fill_window: acct.terms.max_fill_window,
        wallet: Some(wallet_file.to_path_buf()),
        created: now(),
        problem: None,
        owner: Some(owner.to_string()),
        key_index: None,
        secret: None,
        one_time: None,
        order_key: None,
        authority_key: None,
        to_pay: 0,
        arrived: 0,
        swept: true,
        cancelled_at: None,
        open_sent: false,
        gone_seen: None,
        sent: None,
        seller_sol: Some(payout.to_string()),
        lock_from: next_seq,
        lock_seq: None,
        lock_until: until,
        reported: false,
        secret_seen: None,
        other_name: buyer_name,
        book: true,
        filler: None,
        orn_left: None,
        self_pay: false,
        part_id: Some(part_id),
        index,
        auto_paid: None,
        short_by: 0,
        request: None,
        held: Vec::new(),
        extra: Default::default(),
    };
    change(env.dir, |all| {
        all.retain(|o| o.id != id);
        all.push(kept);
        Ok(())
    })?;
    Ok(id)
}

/// Why an order couldn't be cancelled.
enum BookRead {
    /// Only one Solana service answers, and it doesn't show the order.
    OneSaysGone,
    /// Solana couldn't be asked, or didn't take the cancel: worth trying again.
    Unreached(String),
    /// It can't be cancelled as it stands (a part is held, say).
    Refused(String),
}

impl From<String> for BookRead {
    fn from(error: String) -> BookRead {
        BookRead::Refused(error)
    }
}

impl From<&str> for BookRead {
    fn from(error: &str) -> BookRead {
        BookRead::Refused(error.into())
    }
}

impl From<BookRead> for String {
    fn from(read: BookRead) -> String {
        match read {
            BookRead::OneSaysGone => solana::ONE_SAYS.into(),
            BookRead::Unreached(error) | BookRead::Refused(error) => error,
        }
    }
}

/// Sends a part-filling order's cancel, first giving back any parts whose
/// time ran out, and keeps how much ORN was left then. None: the order is
/// already closed.
fn book_cancel(sol: &Solana, order: &mut KeptOrder) -> std::result::Result<Option<String>, BookRead> {
    let program = solana::address(&order.program).map_err(|e| e.to_string())?;
    let order_pk = solana::address(&order.order_pubkey).map_err(|e| e.to_string())?;
    let buyer_pk = solana::address(&order.buyer_sol).map_err(|e| e.to_string())?;
    let auth = key_from_hex(order.authority_key.as_deref().ok_or("Missing cancel authority key.")?)?;
    let book = sol.book(&program, &order_pk);
    if book.as_ref().is_err_and(solana::one_says_missing) {
        return Err(BookRead::OneSaysGone);
    }
    let unread = |e: String| BookRead::Unreached(format!("Could not check Solana: {e}"));
    let Some(acct) = book.map_err(|e| unread(e.to_string()))? else {
        return Ok(None);
    };
    let t = sol.time().map_err(|e| unread(e.to_string()))?;
    if let Some(last) = acct.parts.iter().map(|p| p.deadline).filter(|d| t < *d).max() {
        // Filled or given up, a part's SOL stays held until its time runs
        // out: Solana gives it back only then.
        let minutes = (last - t + 59) / 60;
        return Err(part_held(minutes).into());
    }
    let mut ixs: Vec<_> = acct.parts.iter().map(|p| books::release(&program, &order_pk, p.slot)).collect();
    ixs.push(books::cancel(&program, &order_pk, &auth.pubkey(), &buyer_pk));
    let bh = sol.blockhash().map_err(|e| unread(e.to_string()))?;
    let tx = solana::transaction(&auth, &[], &ixs, bh).map_err(|e| e.to_string())?;
    let sent = sol.send(&tx).map_err(|e| BookRead::Unreached(format!("Could not send cancel transaction: {e}")))?;
    // What the order holds as it closes: the parts released with it go back first.
    order.orn_left = Some(acct.orn_left + acct.parts.iter().map(|p| p.orn).sum::<u64>());
    Ok(Some(sent))
}

/// Tells the Market this order's cancel was just sent, so it leaves the
/// public order book now, not once the Market sees it gone from Solana. Best
/// effort: nothing depends on it.
fn say_cancelling(env: &Env, order: &KeptOrder) {
    if let Some(id) = order.server_id {
        let _ = env.market.board_post(&format!("books/{id}/cancelling"), serde_json::json!({}));
    }
}

/// Buyer: cancels an order (before it was paid, or while it is open).
pub fn cancel_buy_order(env: &Env, id: &str) -> Result<()> {
    change(env.dir, |all| {
        let Some(order) = all.iter_mut().find(|o| o.id == id) else {
            return Err("Could not find that buy order.".into());
        };
        if order.role != OrderRole::Buyer {
            return Err("Only the buyer can cancel a buy order.".into());
        }
        match order.stage {
            // Not while this wallet's own payment to it can still land: it
            // would arrive after the order is gone.
            OrderStage::Funding if order.auto_paid.as_ref().is_some_and(|(signature, last)| {
                // Landed (then it goes back with the cancel) or past its
                // time (then it never lands): either way it can be cancelled.
                let landed = env.sol.transaction_status(signature).ok().flatten().is_some();
                let ran_out = env.sol.finalized_block_height().is_ok_and(|height| height > *last);
                !landed && !ran_out
            }) =>
            {
                Err("Your payment to this order is on its way. It can be cancelled once it lands or runs out, within a minute or two.".into())
            }
            OrderStage::Funding => {
                order.stage = OrderStage::Cancelled { why: "cancelled before funding; anything sent goes back to your SOL wallet".into() };
                order.cancelled_at = Some(now());
                order.problem = None;
                Ok(())
            }
            // Its open is sent and may still land, but it was never given to
            // the Market, so it is on no one's book. What is still at its
            // address goes back now; if the open landed, the steps cancel the
            // order on Solana too (the Done | Cancelled step), however long
            // Solana can't be read, up to the order's own expiry.
            OrderStage::Opening if order.book && order.server_id.is_none() => {
                order.stage = OrderStage::Cancelled { why: "cancelled before it went live; your SOL goes back to your SOL wallet".into() };
                order.cancelled_at = Some(now());
                order.problem = None;
                Ok(())
            }
            OrderStage::Open | OrderStage::Registering | OrderStage::Settling if order.book => {
                match book_cancel(env.sol, order) {
                    Ok(Some(sig)) => {
                        order.sent = Some((sig, env.sol.time().unwrap_or(0)));
                        order.stage = OrderStage::Cancelling;
                        say_cancelling(env, order);
                    }
                    // One service says it's gone, and no other can say; or
                    // Solana was busy (several cancels at once can be more
                    // than a free service takes): left to the steps, which
                    // cancel it if it is there.
                    Err(BookRead::OneSaysGone | BookRead::Unreached(_)) => {
                        order.sent = None;
                        order.stage = OrderStage::Cancelling;
                    }
                    Err(BookRead::Refused(error)) => return Err(error),
                    // Solana says it's gone: one read isn't believed. The
                    // steps confirm it (two reads 30 s apart) or cancel it.
                    Ok(None) => {
                        order.sent = None;
                        if let Ok(t) = env.sol.time() {
                            gone_confirmed(order, t);
                        }
                        order.stage = OrderStage::Cancelling;
                    }
                }
                order.problem = None;
                Ok(())
            }
            OrderStage::Cancelling => Ok(()),
            _ => Err("That order cannot be cancelled right now.".into()),
        }
    })
}

// ---- The steps --------------------------------------------------------------

/// Sends what is left at the order's one-time address back to the buyer.
/// Done only when Solana shows it empty or the transfer was sent.
fn sweep_one_time(order: &mut KeptOrder, sol: &Solana) {
    if order.swept {
        return;
    }
    let Some(hex_key) = order.one_time.as_deref() else {
        order.swept = true;
        return;
    };
    let Ok(one_time) = key_from_hex(hex_key) else { return };
    let Ok(balance) = sol.balance(&one_time.pubkey()) else { return };
    if balance <= FEE {
        // Cancelled while being paid: watched a quarter of an hour more,
        // so a payment that lands late goes back at once, not hours later.
        if !order.cancelled_at.is_some_and(|at| now() < at + 900) {
            order.swept = true;
        }
        return;
    }
    // Swept only once Solana shows the address empty (above): a send that
    // never lands is sent again a minute later, and SOL that arrives after
    // a cancel goes back too.
    // Keyed by the amount too: a second payment landing is sent at once.
    static SENT: std::sync::Mutex<Vec<(String, u64, std::time::Instant)>> = std::sync::Mutex::new(Vec::new());
    let mut sent = SENT.lock().unwrap_or_else(|p| p.into_inner());
    sent.retain(|(_, _, at)| at.elapsed().as_secs() < 60);
    if sent.iter().any(|(id, amount, _)| *id == order.id && *amount == balance) {
        return;
    }
    let Ok(refund) = solana::address(&order.buyer_sol) else { return };
    let Ok(bh) = sol.blockhash() else { return };
    let ix = solana::transfer(&one_time.pubkey(), &refund, balance - FEE);
    if let Ok(tx) = solana::transaction(&one_time, &[], &[ix], bh)
        && sol.send(&tx).is_ok()
    {
        sent.push((order.id.clone(), balance, std::time::Instant::now()));
    }
}

/// What a part-filling order the buyer stopped (or that expired) came to.
fn book_stopped(order: &KeptOrder, why: &str) -> OrderStage {
    let bought = order.orn - order.orn_left.unwrap_or(order.orn);
    if bought > 0 {
        OrderStage::Cancelled { why: format!("{why} after {} ORN were bought; the rest of your SOL went back to your wallet", money::show(bought as i128)) }
    } else {
        OrderStage::Cancelled { why: format!("{why}; SOL returned to your wallet") }
    }
}

/// How it is known that an order is gone from Solana.
#[derive(Clone, Copy)]
enum Gone {
    /// This wallet's own cancel landed.
    Sure,
    /// Solana says so: believed once two reads agree, or the Market does.
    Shown,
    /// Only one Solana service does: believed once the Market agrees.
    OneSays,
}

/// A book order Solana says is gone: how it closed and what was bought,
/// as the Market says. While the Market is still deciding a part: next time.
/// Once this wallet's own cancel landed, the Market isn't waited for unless
/// it is deciding a part: it takes a minute or more to see an order gone.
fn closed_book(env: &Env, order: &mut KeptOrder, t: i64, gone: Gone) {
    let is_closed = |state: &str| matches!(state, "done" | "expired" | "cancelled");
    let mut undecided = true;
    let state = order.server_id.and_then(|sid| {
        let mine = env.market.my_book_orders().ok()?;
        // A Market that doesn't say (an older one) may be deciding one.
        undecided = mine["filling"].as_array().is_none_or(|parts| {
            parts.iter().any(|p| p["order"].as_i64() == Some(sid) && matches!(p["state"].as_str(), Some("reserved" | "filled" | "orn_claimed")))
        });
        let found = mine["orders"].as_array()?.iter().find(|o| o["id"].as_i64() == Some(sid))?.clone();
        let state = found["state"].as_str()?.to_string();
        if is_closed(&state) && let Some(left) = found["orn_left"].as_u64() {
            order.orn_left = Some(left);
        }
        Some(state)
    });
    let closed = state.as_deref().is_some_and(is_closed);
    if !match gone {
        Gone::Sure => true,
        Gone::Shown => closed || gone_confirmed(order, t),
        Gone::OneSays => closed,
    } {
        return;
    }
    order.stage = match state.as_deref() {
        Some("done") => {
            order.orn_left = Some(0);
            OrderStage::Done
        }
        Some("expired") => book_stopped(order, "order expired"),
        Some("cancelled") => book_stopped(order, "cancelled"),
        // The Market hasn't seen it close yet; this wallet's cancel landed,
        // and no part is left to decide.
        Some("open") if matches!(gone, Gone::Sure) && !undecided => book_stopped(order, "cancelled"),
        // The Market hasn't seen it close yet, or is deciding a part.
        Some(_) => return,
        None if order.expiry > 0 && t >= order.expiry => book_stopped(order, "order expired"),
        None if order.orn_left == Some(0) => OrderStage::Done,
        None => book_stopped(order, "cancelled"),
    };
}

/// For a buy order cancelled before it was given to the Market: cancels it
/// on Solana if its open landed after all. A cancel goes out at most every
/// [`RESEND_SECONDS`] (counted from the open, or the last cancel); once one
/// is sent, the order is Cancelling. True once there's nothing more to look
/// for: Solana said twice that the order isn't there, or its expiry passed
/// (never in the first quarter of an hour, `early`, while an open could
/// still land).
fn cancel_if_opened(sol: &Solana, order: &mut KeptOrder, early: bool) -> Result<bool> {
    let t = sol.time().map_err(|e| format!("Could not check Solana: {e}"))?;
    if !early && order.expiry > 0 && t >= order.expiry {
        return Ok(true);
    }
    if order.sent.as_ref().is_some_and(|(_, at)| t < at + RESEND_SECONDS) {
        return Ok(false);
    }
    match book_cancel(sol, order)? {
        Some(signature) => {
            order.sent = Some((signature, t));
            order.stage = OrderStage::Cancelling;
            Ok(false)
        }
        None => Ok(gone_confirmed(order, t)),
    }
}

fn step_book(env: &Env, orien: &dyn Orien, order: &mut KeptOrder) -> Result<()> {
    let sol = env.sol;
    let program = solana::address(&order.program).map_err(|e| e.to_string())?;
    let order_pk = solana::address(&order.order_pubkey).map_err(|e| e.to_string())?;
    match (&order.role, &order.stage.clone()) {
        // ---- Buyer ----
        (OrderRole::Buyer, OrderStage::Funding) => {
            if let Ok(Some(acct)) = sol.book(&program, &order_pk) {
                order.expiry = acct.terms.expiry;
                order.stage = OrderStage::Registering;
                return Ok(());
            }
            let one_time = key_from_hex(order.one_time.as_deref().ok_or("missing funding key")?)?;
            let balance = sol.balance(&one_time.pubkey()).map_err(|e| e.to_string())?;
            order.arrived = balance;
            let auth = key_from_hex(order.authority_key.as_deref().ok_or("missing authority key")?)?;
            let order_kp = key_from_hex(order.order_key.as_deref().ok_or("missing order key")?)?;
            let deposit = sol.rent(BOOK_LEN).map_err(|e| e.to_string())?;
            let rent0 = sol.rent(0).map_err(|e| e.to_string())?;
            let topup = authority_topup(sol, &auth.pubkey())?;
            let needed = order.lamports + deposit + topup + FEE + rent0 + 2 * FEE;
            if balance < needed {
                // What's needed went up since the order was made (the fee
                // key spent its SOL): ask for the difference too, so the
                // wallet pays it, or the person sees what's missing.
                if needed + CUSHION > order.to_pay {
                    order.to_pay = needed + CUSHION;
                }
                return Ok(());
            }
            let t = sol.time().map_err(|e| e.to_string())?;
            let expiry = t + DEFAULT_EXPIRY_SECONDS;
            let filler = solana::address(order.filler.as_deref().ok_or("missing filler")?).map_err(|e| e.to_string())?;
            let buyer_orien = Hash32::from_str(&order.buyer_orien).map_err(|_| "bad buyer_orien".to_string())?;
            let terms = BookTerms {
                root: order.hash,
                buyer: solana::address(&order.buyer_sol).map_err(|e| e.to_string())?,
                authority: auth.pubkey(),
                filler,
                buyer_orien: buyer_orien.0,
                orn_total: order.orn,
                lamports_total: order.lamports,
                expiry,
                max_fill_window: order.max_fill_window,
                min_part: MIN_PART,
            };
            let mut ixs = books::open(&program, &one_time.pubkey(), &order_kp.pubkey(), &terms, deposit);
            if topup > 0 {
                ixs.push(solana::transfer(&one_time.pubkey(), &auth.pubkey(), topup));
            }
            let bh = sol.blockhash().map_err(|e| e.to_string())?;
            let tx = solana::transaction(&one_time, &[&order_kp], &ixs, bh).map_err(|e| e.to_string())?;
            // Noted before it is sent: from here the wallet never pays it again.
            order.open_sent = true;
            let sig = sol.send(&tx).map_err(|e| format!("Could not open buy order on Solana: {e}"))?;
            order.expiry = expiry;
            order.sent = Some((sig, t));
            order.stage = OrderStage::Opening;
            Ok(())
        }
        (OrderRole::Buyer, OrderStage::Opening) => {
            // Orders already opening when this build came: never paid again.
            order.open_sent = true;
            let book = sol.book(&program, &order_pk);
            if let Ok(Some(acct)) = &book {
                order.expiry = acct.terms.expiry;
                order.stage = OrderStage::Registering;
                return Ok(());
            }
            let Some((sig, sent_at)) = order.sent.clone() else { return Ok(()) };
            match sol.transaction_status(&sig) {
                // The open itself is final: the order is on Solana, whatever
                // a service that can't read its account (or is behind) says.
                Ok(Some(status)) if status.error.is_none() && status.level == Landed::Finalized => {
                    order.stage = OrderStage::Registering;
                }
                // Refused: it never opens. Opened again from Funding.
                Ok(Some(status)) if status.error.is_some() => {
                    order.stage = OrderStage::Funding;
                    order.sent = None;
                }
                // On its way.
                Ok(Some(_)) => {}
                // Solana answered and has no such transaction: opened again
                // once it can no longer land.
                Ok(None) => {
                    if sol.time().is_ok_and(|t| t >= sent_at + RESEND_SECONDS) {
                        order.stage = OrderStage::Funding;
                        order.sent = None;
                    }
                }
                // Solana couldn't be asked: not known either way, so never
                // as if it didn't land. When the order can't be read either,
                // the order says so rather than wait without a word.
                Err(error) => {
                    if book.is_err() {
                        return Err(format!("Could not check Solana: {error}"));
                    }
                }
            }
            Ok(())
        }
        (OrderRole::Buyer, OrderStage::Registering) => {
            // Onto the order book first: what is left at its address can wait.
            let seed = order.secret.ok_or("missing order secret")?;
            let secrets: Vec<String> = book_secrets(&seed).iter().map(hex::encode).collect();
            let server_id = match env.market.register_book_order(&order.order_pubkey, &secrets) {
                Ok(id) => id,
                Err(error) => {
                    // Registered already, the answer lost with a crash: take its number.
                    let known = env.market.my_book_orders().ok().and_then(|mine| {
                        mine["orders"].as_array()?.iter().find(|o| o["order_pubkey"].as_str() == Some(order.order_pubkey.as_str()))?["id"].as_i64()
                    });
                    let Some(known) = known else {
                        sweep_one_time(order, sol);
                        // The Market's Solana services can be a moment behind
                        // this wallet's: nothing is wrong yet.
                        let new = order.sent.as_ref().is_some_and(|(_, at)| (now() as i64) < at + MARKET_CATCHES_UP);
                        return if new && error.starts_with(NOT_FINAL_YET) { Ok(()) } else { Err(error) };
                    };
                    known
                }
            };
            order.server_id = Some(server_id);
            order.stage = OrderStage::Open;
            sweep_one_time(order, sol);
            Ok(())
        }
        (OrderRole::Buyer, OrderStage::Open | OrderStage::Settling) => {
            sweep_one_time(order, sol);
            let book = sol.book(&program, &order_pk);
            if book.as_ref().is_err_and(solana::one_says_missing) {
                // Left as it is, without a word, until a second service (or
                // the Market) says so too.
                closed_book(env, order, sol.time().unwrap_or(0), Gone::OneSays);
                return Ok(());
            }
            match book.map_err(|e| e.to_string())? {
                Some(acct) => {
                    order.gone_seen = None;
                    let t = sol.time().map_err(|e| e.to_string())?;
                    // ORN counted as bought once their part is claimed.
                    let busy: u64 = acct.parts.iter().map(|p| p.orn).sum();
                    order.orn_left = Some(acct.orn_left + busy);
                    hold_parts(env, orien, order, &acct.parts, t);
                    order.stage = if order.held.is_empty() { OrderStage::Open } else { OrderStage::Settling };
                    // Placed by an older build, or near its end: sellers are
                    // no longer offered it, so say so on the order.
                    if acct.orn_left > 0 && acct.terms.expiry.min(t + acct.terms.max_fill_window) < t + book_part_needs(orien) {
                        return Err(TOO_SHORT.into());
                    }
                    Ok(())
                }
                None => {
                    closed_book(env, order, sol.time().unwrap_or(0), Gone::Shown);
                    Ok(())
                }
            }
        }
        (OrderRole::Buyer, OrderStage::Cancelling) => {
            sweep_one_time(order, sol);
            let t = sol.time().map_err(|e| e.to_string())?;
            let book = sol.book(&program, &order_pk);
            let one_says = book.as_ref().is_err_and(solana::one_says_missing);
            if solana::or_missing(book).map_err(|e| e.to_string())?.is_none() {
                // Gone only once the cancel landed (for good, when only one
                // service says the order is gone), or two reads agree.
                // How it closed (this cancel, or by itself just before it,
                // or fully bought) and what was bought: the Market says.
                let cancel = order.sent.as_ref().and_then(|(sig, _)| sol.transaction_status(sig).ok().flatten()).filter(|s| s.error.is_none());
                let gone = match cancel {
                    Some(status) if !one_says || status.level == Landed::Finalized => Gone::Sure,
                    _ if one_says => Gone::OneSays,
                    _ => Gone::Shown,
                };
                closed_book(env, order, t, gone);
                return Ok(());
            }
            order.gone_seen = None;
            if order.sent.as_ref().is_none_or(|(_, sent_at)| t >= sent_at + RESEND_SECONDS)
                && let Some(sig) = book_cancel(sol, order)?
            {
                order.sent = Some((sig, t));
                say_cancelling(env, order);
            }
            Ok(())
        }
        (OrderRole::Buyer, OrderStage::Done | OrderStage::Cancelled { .. }) => {
            // Cancelled before it was given to the Market (so on no one's
            // book), while its opening could still land or had landed
            // unseen: if it opened, it is cancelled on Solana too, so its SOL
            // comes back rather than sit in an order nobody runs. Looked for
            // a quarter of an hour in any case; once an open was sent (it has
            // an expiry), until Solana says twice that it isn't there, or
            // until its expiry, however long Solana can't be read. Kept in
            // the list (not finished) till then.
            let early = order.cancelled_at.is_some_and(|at| now() < at + 900);
            let opened = order.expiry > 0;
            if !(order.book && order.server_id.is_none() && order.cancelled_at.is_some() && (early || opened)) {
                sweep_one_time(order, sol);
                return Ok(());
            }
            let looked = cancel_if_opened(sol, order, early);
            if order.stage == OrderStage::Cancelling {
                return Ok(());
            }
            sweep_one_time(order, sol);
            match looked {
                Ok(true) => Ok(()),
                Ok(false) => {
                    order.swept = false;
                    Ok(())
                }
                Err(error) if opened => {
                    order.swept = false;
                    Err(error)
                }
                // Never opened: nothing of it can be on Solana after all.
                Err(_) => Ok(()),
            }
        }

        // ---- Seller: one part ----
        (OrderRole::Seller, OrderStage::Reserving | OrderStage::LockingOrn) => {
            let seller_pk = solana::address(order.seller_sol.as_deref().ok_or("missing seller SOL address")?).map_err(|e| e.to_string())?;
            let buyer_orien = Hash32::from_str(&order.buyer_orien).map_err(|_| "bad buyer_orien".to_string())?;
            let index = order.index.ok_or("missing part number")?;
            // Crash recovery: the ORN already locked at lock_from.
            let lock_ref = LockRef { from: orien.me(), seq: order.lock_from };
            if let Ok(state) = orien.proven(&lock_ref) {
                let ours = state.secret.is_some_and(|secret| orien_ledger::types::lock_hash(&secret) == order.hash)
                    || state.waiting.as_ref().is_some_and(|w| w.hash == order.hash && w.to == buyer_orien && w.amount == order.orn);
                if ours {
                    order.lock_seq = Some(order.lock_from);
                    order.stage = OrderStage::ReportingFill;
                    return Ok(());
                }
                // That number went to another of this wallet's locks (two
                // sales started at once): a new one, never this sale's own.
                if orien_swap::sol::taken_by_another(&state, &order.hash) {
                    order.lock_from = orien.next_seq().map_err(|e| e.to_string())?;
                    return Ok(());
                }
            }
            // That number went to something that is no lock at all (a payment
            // or a claim signed just before this sale counted its number): the
            // account is past it, and the validators agree nothing waits there.
            // This sale's own lock would still be waiting (its secret only
            // shows after it), so it can't be this sale's.
            let next = orien.next_seq().map_err(|e| e.to_string())?;
            // This sale's own lock, signed and not final yet, is finished at
            // its number (by `lock` below), never signed a second time.
            let own_pending = orien.pending_lock() == Some((order.lock_from, order.hash));
            if next > order.lock_from && !own_pending && order.lock_seq.is_none() && orien.still_waiting(&lock_ref).map_err(|e| e.to_string())? == Some(false) {
                order.lock_from = next;
                return Ok(());
            }
            let t = sol.time().map_err(|e| e.to_string())?;
            let Some(acct) = sol.book(&program, &order_pk).map_err(|e| e.to_string())? else {
                // While this part is held the order can't close: one such
                // read is a service behind the others. Two 30 s apart are
                // believed.
                if gone_confirmed(order, t) {
                    order.stage = OrderStage::Cancelled { why: "that buy order closed before your ORN were locked".into() };
                }
                return Ok(());
            };
            order.gone_seen = None;
            let Some(part) = acct.parts.iter().find(|p| p.index == index) else {
                if acct.used & (1u64 << index) != 0 || now() > order.created + 300 {
                    order.stage = OrderStage::Cancelled { why: "your part of the order lapsed before your ORN were locked".into() };
                }
                // Otherwise Solana hasn't finalized it yet.
                return Ok(());
            };
            if part.seller != seller_pk || part.hash != order.hash || part.orn != order.orn || part.lamports != order.lamports || acct.terms.buyer_orien != buyer_orien.0 {
                order.stage = OrderStage::Cancelled { why: "that part on Solana doesn't match what you agreed".into() };
                return Ok(());
            }
            hold_sale(orien, order, part, t, "waiting");
            // This sale's own lock, signed already, had its end checked when
            // it was signed. It will land (with this wallet's next ORN
            // payment, if not now), so it is finished and watched from here,
            // never dropped by a later look at the clock.
            if !own_pending && t + MIN_FILL_SAFETY_SECONDS >= part.deadline {
                order.stage = OrderStage::Cancelled { why: "that part's time is too short to settle safely".into() };
                return Ok(());
            }
            // The ORN lock must end before the part's SOL can go back, with
            // time to spare: the buyer holds the secret, and could otherwise
            // claim the ORN after the SOL went back. When the lock ends at
            // the latest: the start of epoch `lock_until`, counted from the
            // current epoch (the start of the next is under an epoch away).
            //
            // Its end is set now, as it is signed (Orien takes no lock shorter
            // than two epochs from the epoch it lands in): set when the part
            // was reserved, a lock signed an epoch later would be refused at
            // every try. A lock of this sale's already signed keeps its own.
            let epoch = orien.latest_epoch().map_err(|e| e.to_string())?;
            if !own_pending {
                order.lock_until = epoch + BOOK_ORN_EPOCHS;
            }
            let lock_ends_by = t + order.lock_until.saturating_sub(epoch) as i64 * orien.epoch_seconds() as i64;
            if !own_pending && lock_ends_by + BOOK_CLAIM_MARGIN > part.deadline {
                order.stage = OrderStage::Cancelled { why: "that part's time on Solana is shorter than your ORN lock would be".into() };
                return Ok(());
            }
            // The buyer's SOL for this part is held for us on Solana: lock the ORN.
            order.stage = OrderStage::LockingOrn;
            let locked = orien
                .lock(order.lock_from, &buyer_orien, order.orn, order.hash, order.lock_until)
                .map_err(|e| e.to_string())?;
            order.lock_seq = Some(locked.seq);
            order.stage = OrderStage::ReportingFill;
            Ok(())
        }
        (OrderRole::Seller, OrderStage::ReportingFill) => {
            let part_id = order.part_id.ok_or("missing part")?;
            let seq = order.lock_seq.ok_or("missing lock sequence")?;
            if !order.reported {
                if let Err(e) = env.market.report_book_fill(part_id, &orien.me().to_string(), seq) {
                    // Reported before after all (its answer was lost), or the
                    // part went on without it: what the Market says of it is
                    // what counts from here.
                    let state = market_part_state(env, part_id);
                    if state.as_deref().is_none_or(|s| s == "reserved") {
                        // Normal while validators finalize the ORN lock.
                        let e2 = e.to_lowercase();
                        if e2.contains("not proven") || e2.contains("finalized") {
                            return Ok(());
                        }
                        return Err(e);
                    }
                }
                order.reported = true;
            }
            let index = order.index.ok_or("missing part number")?;
            let book = sol.book(&program, &order_pk);
            // One service's "gone" is enough where something else shows the
            // seller was paid; never to give the part up.
            let one_says = book.as_ref().is_err_and(solana::one_says_missing);
            let acct = solana::or_missing(book).map_err(|e| e.to_string())?;
            let on_chain = acct.as_ref().and_then(|a| a.parts.iter().find(|p| p.index == index).map(|p| (p.slot, p.deadline, a.terms.buyer)));
            let secret = orien.proven(&LockRef { from: orien.me(), seq }).ok().and_then(|s| s.secret);
            if let Some(part) = acct.as_ref().and_then(|a| a.parts.iter().find(|p| p.index == index)) {
                hold_sale(orien, order, part, sol.time().unwrap_or_else(|_| now() as i64), "sent");
            } else if !one_says {
                order.held.clear();
            }
            if let Some((slot, deadline, buyer)) = on_chain {
                // The buyer's ORN were claimed (the secret is out) and the
                // SOL still waits: the seller claims it, not waiting for the
                // Market, before anyone can give it back.
                let t = sol.time().map_err(|e| e.to_string())?;
                let Some(secret) = secret else { return Ok(()) };
                // Never sent so late that it could land after the deadline.
                if t + LAST_CLAIM_SECONDS >= deadline {
                    return Ok(());
                }
                // The Market claims it within moments of the secret coming
                // out; the wallet steps in when it hasn't for two minutes.
                let seen = *order.secret_seen.get_or_insert(t);
                if t < seen + 120 || order.sent.as_ref().is_some_and(|(_, at)| t < at + RESEND_SECONDS) {
                    return Ok(());
                }
                // Signing needs the wallet open: the steps that run with the
                // sale's approval (kept when the sale was made) do it.
                let Some(key) = orien.sol_key() else { return Err(APPROVAL.into()) };
                let payer = Keypair::from_secret(&key);
                if sol.balance(&payer.pubkey()).map_err(|e| e.to_string())? < FEE {
                    return Err(format!(
                        "The Market hasn't paid this part's SOL yet. Your wallet can claim it itself, but its Solana address {} needs 0.00001 SOL for the fee first.",
                        solana::text(&payer.pubkey())
                    ));
                }
                let seller = solana::address(order.seller_sol.as_deref().ok_or("missing seller SOL address")?).map_err(|e| e.to_string())?;
                let bh = sol.blockhash().map_err(|e| e.to_string())?;
                let buyer = solana::Pubkey::from(buyer);
                let tx = solana::transaction(&payer, &[], &[books::claim(&program, &order_pk, slot, &seller, &buyer, &secret)], bh).map_err(|e| e.to_string())?;
                if let Ok(sig) = sol.send(&tx) {
                    order.sent = Some((sig, t));
                }
                return Ok(());
            }
            // Gone from Solana: paid or given back. Done only once paid: the
            // Market says so, or this wallet's own claim landed. Neither yet
            // (it can lag): ask again next time.
            let market = market_part_state(env, part_id);
            let own_claim = order.sent.as_ref().is_some_and(|(sig, _)| sol.transaction_status(sig).ok().flatten().is_some_and(|s| s.error.is_none()));
            // A secret let out this epoch is proven only at the next
            // checkpoint (up to an hour on): until then the validators
            // agreeing it is out counts, as for a swap on the board.
            let secret = secret.or_else(|| {
                (market.as_deref() == Some("done") && matches!(orien.still_waiting(&LockRef { from: orien.me(), seq }), Ok(Some(false)))).then_some([0; 32])
            });
            match market.as_deref() {
                // Sold only once the buyer's ORN were claimed (the secret is
                // out on Orien): the Market's word alone could be a mistake,
                // and then the ORN come back to this wallet instead.
                Some("done") if secret.is_some() => order.stage = OrderStage::Done,
                _ if own_claim => order.stage = OrderStage::Done,
                _ if one_says => {}
                Some("released" | "failed") if secret.is_some() => {
                    order.stage = OrderStage::Cancelled { why: "the part's time ran out before its SOL was claimed, so the SOL went back to the buyer".into() }
                }
                Some("released" | "failed") => {
                    order.stage = OrderStage::Cancelled { why: "the part lapsed before it settled; your ORN come back when the lock ends".into() }
                }
                _ => {}
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Notes which parts of a buy order are held at Solana time `t`, and how far
/// the Market says each is. Without its word, what it last said stays.
fn hold_parts(env: &Env, orien: &dyn Orien, order: &mut KeptOrder, parts: &[books::Part], t: i64) {
    let before = std::mem::take(&mut order.held);
    order.held = parts
        .iter()
        .filter(|p| t < p.deadline)
        .map(|p| {
            // A number is used once per order: the same number is the same part.
            let known = before.iter().find(|h| h.index == p.index);
            HeldPart {
                index: p.index,
                orn: p.orn,
                lamports: p.lamports,
                since: known.map_or(t, |h| h.since),
                send_by: part_send_by(orien, p.deadline),
                back_at: p.deadline,
                state: known.and_then(|h| h.state.clone()),
            }
        })
        .collect();
    // Asked only while something of it can still change.
    if order.held.iter().all(|h| matches!(h.state.as_deref(), Some("arrived" | "dropped"))) {
        return;
    }
    let Some(server_id) = order.server_id else { return };
    let Ok(mine) = env.market.my_book_orders() else { return };
    // An older Market doesn't list them.
    let Some(filling) = mine["filling"].as_array() else { return };
    for held in &mut order.held {
        let Some(said) = filling.iter().find(|p| p["order"].as_i64() == Some(server_id) && p["index"].as_u64() == Some(held.index.into())) else { continue };
        if let Some(created) = said["created"].as_i64().filter(|at| *at > 0) {
            held.since = held.since.min(created);
        }
        let state = match said["state"].as_str() {
            Some("reserved") => "waiting",
            Some("filled") => "sent",
            Some("orn_claimed" | "done") => "arrived",
            Some("released" | "failed") => "dropped",
            _ => continue,
        };
        held.state = Some(state.into());
    }
}

/// Notes the part a sale of this wallet's is about, as Solana holds it.
fn hold_sale(orien: &dyn Orien, order: &mut KeptOrder, part: &books::Part, t: i64, state: &str) {
    order.held = vec![HeldPart {
        index: part.index,
        orn: part.orn,
        lamports: part.lamports,
        since: order.held.first().map_or_else(|| t.min(order.created as i64), |h| h.since),
        send_by: part_send_by(orien, part.deadline),
        back_at: part.deadline,
        state: Some(state.into()),
    }];
}

/// Whether an order at `stage` can have parts held that are worth telling.
fn holds(stage: &OrderStage) -> bool {
    matches!(stage, OrderStage::Open | OrderStage::Settling | OrderStage::Reserving | OrderStage::LockingOrn | OrderStage::ReportingFill)
}

/// What the Market says of this seller's part `part_id`, if it answers.
fn market_part_state(env: &Env, part_id: i64) -> Option<String> {
    env.market.my_book_orders().ok().and_then(|mine| {
        mine["parts"].as_array()?.iter().find(|p| p["id"].as_i64() == Some(part_id))?["state"].as_str().map(str::to_string)
    })
}

/// Moves one order a step. Orders placed under 1.x on the older
/// `orien-order` program are not continued here; only their leftover SOL is
/// sent back.
fn step_one(env: &Env, orien: &dyn Orien, order: &mut KeptOrder) -> Result<()> {
    if order.cluster != env.cluster {
        return Ok(());
    }
    if !order.book {
        if order.role == OrderRole::Buyer && matches!(order.stage, OrderStage::Done | OrderStage::Cancelled { .. }) {
            sweep_one_time(order, env.sol);
        }
        return Ok(());
    }
    let reserving = order.role == OrderRole::Seller && order.stage == OrderStage::Reserving;
    let listing = order.role == OrderRole::Buyer && matches!(order.stage, OrderStage::Funding | OrderStage::Opening);
    let mut result = step_book(env, orien, order);
    // Its open is final: nothing left to wait for, so it goes on the order
    // book now, not at the next step.
    if listing && result.is_ok() && order.stage == OrderStage::Registering {
        result = step_book(env, orien, order);
    }
    if !holds(&order.stage) {
        order.held.clear();
    }
    // ORN locked at this very step, or found locked after a crash.
    if order.role == OrderRole::Seller && order.stage == OrderStage::ReportingFill {
        for held in &mut order.held {
            held.state = Some("sent".into());
        }
    }
    // A sale given up before its ORN were locked: the Market frees that part
    // of the buyer's order now rather than hold it for hours. Best effort
    // (the Market frees it when its time runs out anyway).
    if reserving
        && order.lock_seq.is_none()
        && matches!(order.stage, OrderStage::Cancelled { .. })
        && let Some(part) = order.part_id
    {
        let _ = env.market.board_post(&format!("books/parts/{part}/abandon"), serde_json::json!({}));
    }
    result
}

/// Advances this wallet's unfinished orders one step each, saving after
/// each, and returns the list as it then stands. Each step holds the list,
/// so an order placed or cancelled meanwhile waits its turn rather than
/// being written over.
pub fn step_all(env: &Env, orien: &dyn Orien, owner: &str, wallet_file: &Path) -> Result<Vec<KeptOrder>> {
    step_some(env, orien, owner, wallet_file, |_| true)
}

/// `step_all` for the unfinished orders that `which` picks, asked again
/// right before each step: another step may have moved it on meanwhile.
fn step_some(env: &Env, orien: &dyn Orien, owner: &str, wallet_file: &Path, which: impl Fn(&KeptOrder) -> bool) -> Result<Vec<KeptOrder>> {
    // A file that can't be read stops here and says so (never as if empty).
    let (known, _) = read_entries::<KeptOrder>(&file(env.dir))?;
    let ids: Vec<String> = known.into_iter().filter(|o| !o.finished() && o.belongs_to(owner, wallet_file) && which(o)).map(|o| o.id).collect();
    for id in ids {
        let step = || {
            change(env.dir, |all| {
                let Some(order) = all.iter_mut().find(|o| o.id == id && !o.finished() && which(o)) else { return Ok(false) };
                // A failed payment from the wallet stays shown until paying works.
                let unpaid = order.problem.take().filter(|p| p.starts_with(PAY_FAILED) && order.self_pay && order.stage == OrderStage::Funding);
                let number = order.lock_from;
                order.problem = step_one(env, orien, order).err().or(unpaid);
                Ok(order.problem.is_none() && order.lock_from != number)
            })
        };
        // Its number went to another payment (two sales started together):
        // the new one is saved, so its ORN go now, not a round later.
        if step()? {
            step()?;
        }
    }
    Ok(load(env.dir))
}

/// How long after an open was sent it can't be final yet: Solana takes some
/// 13 seconds, so it isn't asked before this.
pub const FINAL_AFTER: std::time::Duration = std::time::Duration::from_secs(12);
/// What the Market answers while its Solana services don't show an order's
/// open as final, and how long after the open (by Solana's finalized time)
/// that is only a matter of waiting.
const NOT_FINAL_YET: &str = "That Solana order isn't finalized yet";
const MARKET_CATCHES_UP: i64 = 120;

/// Whether `order` is a buy order just placed, on its way onto the order book.
pub fn being_placed(order: &KeptOrder) -> bool {
    order.role == OrderRole::Buyer && order.book && matches!(order.stage, OrderStage::Funding | OrderStage::Opening | OrderStage::Registering)
}

/// Steps only this wallet's buy orders that are `being_placed`, exactly as
/// `step_all` does, so a new one isn't held up by everything else there is
/// to step. `opened` keeps since when each is known to be opening: until
/// `FINAL_AFTER` it is left alone. Returns the list, and whether any is
/// still on its way.
pub fn step_placed(env: &Env, orien: &dyn Orien, owner: &str, wallet_file: &Path, opened: &mut std::collections::HashMap<String, std::time::Instant>) -> Result<(Vec<KeptOrder>, bool)> {
    let all = step_some(env, orien, owner, wallet_file, |o| {
        being_placed(o) && (o.stage != OrderStage::Opening || opened.get(&o.id).is_some_and(|at| at.elapsed() >= FINAL_AFTER))
    })?;
    for order in all.iter().filter(|o| o.stage == OrderStage::Opening) {
        opened.entry(order.id.clone()).or_insert_with(std::time::Instant::now);
    }
    // Sent back to be opened again: the count starts anew.
    opened.retain(|id, _| all.iter().any(|o| o.id == *id && o.stage == OrderStage::Opening));
    let going = all.iter().any(|o| being_placed(o) && o.belongs_to(owner, wallet_file) && o.cluster == env.cluster);
    Ok((all, going))
}

// ---- Getting SOL back -------------------------------------------------------

/// When the one-time addresses were last checked.
static RESCUED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// Sends back SOL left at a one-time address whose order is no longer in
/// the list, so it never becomes an order. Every ten minutes at most; costs
/// nothing while every key is in the list.
pub fn rescue(env: &Env) {
    {
        let mut last = RESCUED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if last.is_some_and(|at| at.elapsed().as_secs() < 600) {
            return;
        }
        *last = Some(std::time::Instant::now());
    }
    rescue_now(env);
}

/// [`rescue`] without the ten minutes' wait. Returns what it sent back, in lamports.
pub fn rescue_now(env: &Env) -> u64 {
    // What to look at, read under the list's lock; Solana asked after it
    // is let go, a hundred addresses a call, so the steps never wait on it.
    let candidates: Vec<(String, Keypair, Pubkey)> = {
        let _held = LIST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        // Only with the whole list read: an order this build can't read
        // keeps its SOL where it is.
        let Ok((orders, unknown)) = read_entries::<KeptOrder>(&file(env.dir)) else { return 0 };
        if !unknown.is_empty() {
            return 0;
        }
        let listed: Vec<String> = orders.into_iter().filter_map(|o| o.one_time).collect();
        journaled(env.dir)
            .into_iter()
            // An order still being paid or opened keeps its own SOL; a listed
            // one is swept by its own steps.
            .filter(|entry| entry.cluster == env.cluster && !listed.contains(&entry.one_time))
            .filter_map(|entry| Some((key_from_hex(&entry.one_time).ok()?, solana::address(&entry.refund).ok()?, entry.one_time)))
            .map(|(key, refund, hex)| (hex, key, refund))
            .collect()
    };
    let mut returned = 0;
    for chunk in candidates.chunks(100) {
        let Ok(held) = env.sol.balances(&chunk.iter().map(|(_, k, _)| k.pubkey()).collect::<Vec<_>>()) else { continue };
        for ((hex, one_time, refund), balance) in chunk.iter().zip(held) {
            if balance <= FEE {
                continue;
            }
            // Still not listed: an order made meanwhile keeps its SOL.
            let listed = {
                let _held = LIST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                read_entries::<KeptOrder>(&file(env.dir)).map_or(true, |(known, unknown)| !unknown.is_empty() || known.iter().any(|o| o.one_time.as_ref() == Some(hex)))
            };
            if listed {
                continue;
            }
            if let Ok(Some(back)) = send_back(env.sol, one_time, refund) {
                returned += back;
            }
        }
    }
    returned
}

/// Sends everything at `from` but the fee to `to`; what was sent, if any.
fn send_back(sol: &Solana, from: &Keypair, to: &Pubkey) -> Result<Option<u64>> {
    let balance = sol.balance(&from.pubkey()).map_err(|e| e.to_string())?;
    if balance <= FEE {
        return Ok(None);
    }
    let bh = sol.blockhash().map_err(|e| e.to_string())?;
    let ix = solana::transfer(&from.pubkey(), to, balance - FEE);
    let tx = solana::transaction(from, &[], &[ix], bh).map_err(|e| e.to_string())?;
    sol.send(&tx).map_err(|e| e.to_string())?;
    Ok(Some(balance - FEE))
}

/// What a scan for SOL left behind found.
#[derive(Serialize, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub scanned: u32,
    pub found_sol: String,
    pub returned_sol: String,
    pub to: Option<String>,
    pub signatures: Vec<String>,
    /// Addresses that held SOL but could not be emptied right now.
    pub failed: u32,
}

/// Checks the wallet's first `count` derived buy-order addresses for SOL
/// left behind (a lost file, a crash) and sends it to the address that
/// order named (from the list or the journal), or else to `fallback`. An
/// order still being paid or opened is left alone.
pub fn find_funds(env: &Env, owner: &str, order_key: &(dyn Fn(u32) -> [u8; 32] + Sync), count: u32, fallback: Option<&str>, payer: Option<[u8; 32]>) -> Result<Found> {
    let bought = find_buy_funds(env, owner, order_key, count, fallback);
    // The one-time addresses of taken sell offers too (see `offers::find_funds`).
    let taken = offers::find_funds(env, owner, order_key, fallback.map(str::trim).and_then(|f| solana::address(f).ok()).as_ref(), payer);
    match (bought, taken) {
        (Ok(mut found), Ok(more)) => {
            let sum = |a: &str, b: &str| show_sol(read_sol(a).unwrap_or(0) + read_sol(b).unwrap_or(0));
            found.found_sol = sum(&found.found_sol, &more.found_sol);
            found.returned_sol = sum(&found.returned_sol, &more.returned_sol);
            found.failed += more.failed;
            found.to = more.to.or(found.to);
            found.signatures.extend(more.signatures);
            Ok(found)
        }
        (Ok(found), Err(_)) => Ok(found),
        (Err(error), Ok(more)) if more.returned_sol != "0" => {
            let _ = error;
            Ok(more)
        }
        (Err(error), _) => Err(error),
    }
}

fn find_buy_funds(env: &Env, owner: &str, order_key: &(dyn Fn(u32) -> [u8; 32] + Sync), count: u32, fallback: Option<&str>) -> Result<Found> {
    let _held = LIST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    whole(env.dir)?;
    let list = load(env.dir);
    let journal = journaled(env.dir);
    let fallback = fallback.map(str::trim).filter(|f| !f.is_empty()).map(|f| solana::address(f).map_err(|_| "That is not a SOL address.".to_string())).transpose()?;
    // Where an order's SOL goes back to: its own refund address, else the newest of the wallet's, else `fallback`.
    let newest = list
        .iter()
        .filter(|o| o.owner.as_deref() == Some(owner) && o.role == OrderRole::Buyer)
        .map(|o| (o.created, o.buyer_sol.clone()))
        .chain(journal.iter().filter(|j| j.owner.as_deref() == Some(owner)).map(|j| (j.created, j.refund.clone())))
        .max_by_key(|(created, _)| *created)
        .and_then(|(_, refund)| solana::address(&refund).ok());
    let refund_for = |index: u32| -> Option<Pubkey> {
        list.iter()
            .find(|o| o.owner.as_deref() == Some(owner) && o.key_index == Some(index))
            .map(|o| o.buyer_sol.clone())
            .or_else(|| journal.iter().find(|j| j.owner.as_deref() == Some(owner) && j.key_index == Some(index)).map(|j| j.refund.clone()))
            .and_then(|r| solana::address(&r).ok())
            .or(newest)
            .or(fallback)
    };
    let busy = |index: u32| list.iter().any(|o| o.owner.as_deref() == Some(owner) && o.key_index == Some(index) && matches!(o.stage, OrderStage::Funding | OrderStage::Opening));

    // Asked a hundred addresses to a call (`getMultipleAccounts`), and only as
    // far as can matter: past the newest number this wallet is known to have
    // used (or the last address found holding SOL), a run of `SCAN_GAP`
    // empty ones ends it.
    let known = list
        .iter()
        .filter(|o| o.owner.as_deref() == Some(owner))
        .filter_map(|o| o.key_index)
        .chain(journal.iter().filter(|j| j.owner.as_deref() == Some(owner)).filter_map(|j| j.key_index))
        .max()
        .unwrap_or(0);
    // Never stops short of this wallet's own newest number: one with more
    // than `count` orders is scanned past them too.
    let count = count.max(known.saturating_add(SCAN_GAP + 1));
    let mut reach = known;
    let mut balances: Vec<(u32, u64)> = Vec::new();
    let mut scanned = 0;
    for start in (0..count).step_by(100) {
        let end = (start + 100).min(count);
        let keys: Vec<(u32, Pubkey)> = (start..end).map(|i| (i, Keypair::from_secret(&order_key(i)).pubkey())).collect();
        let held = env.sol.balances(&keys.iter().map(|(_, k)| *k).collect::<Vec<_>>()).map_err(|e| e.to_string())?;
        scanned = end;
        for ((index, _), balance) in keys.iter().zip(held) {
            if balance > 0 {
                reach = reach.max(*index);
            }
            if !busy(*index) {
                balances.push((*index, balance));
            }
        }
        if end > reach + SCAN_GAP {
            break;
        }
    }
    // Past that, the numbers a new order could have jumped to (see
    // `next_index`: 1, 2, 4… on from the newest known) when this wallet's
    // files were lost: a long history leaves them far beyond any run of
    // empty addresses.
    let jumps: Vec<u32> = jump_sequence(list_newest(&list, &journal, owner)).filter(|&i| i >= scanned).collect();
    if !jumps.is_empty() {
        let keys: Vec<Pubkey> = jumps.iter().map(|&i| Keypair::from_secret(&order_key(i)).pubkey()).collect();
        let held = env.sol.balances(&keys).map_err(|e| e.to_string())?;
        for (&index, balance) in jumps.iter().zip(held) {
            if !busy(index) {
                balances.push((index, balance));
            }
        }
    }
    let mut found = Found { scanned, ..Default::default() };
    let (mut total, mut returned) = (0u64, 0u64);
    for (index, balance) in balances {
        if balance <= FEE {
            continue;
        }
        total += balance;
        let Some(to) = refund_for(index) else {
            found.failed += 1;
            continue;
        };
        let key = Keypair::from_secret(&order_key(index));
        match send_back(env.sol, &key, &to) {
            Ok(Some(sent)) => {
                returned += sent;
                found.to = Some(solana::text(&to));
            }
            Ok(None) => {}
            Err(_) => found.failed += 1,
        }
    }
    found.found_sol = show_sol(total);
    found.returned_sol = show_sol(returned);
    if total > 0 && returned == 0 && found.to.is_none() && found.failed > 0 && fallback.is_none() && newest.is_none() {
        return Err("refund: needed".into());
    }
    Ok(found)
}

/// The scan, on its own: no more often than [`SCAN_EVERY`] for each wallet,
/// and quiet unless it sent SOL back (then what it found is kept for the
/// window to tell about, once; see [`take_recovered`]). `now_unlocked`: the
/// first run after the wallet was opened goes ahead whatever the clock says.
pub fn auto_scan(env: &Env, owner: &str, order_key: &(dyn Fn(u32) -> [u8; 32] + Sync), fallback: Option<&str>, payer: Option<[u8; 32]>, first_since_unlock: bool) -> Result<Option<Found>> {
    let stamps = env.dir.join("exchange-scan.json");
    let read = || -> serde_json::Map<String, Value> { fs::read_to_string(&stamps).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() };
    let last = read().get(owner).and_then(Value::as_u64).unwrap_or(0);
    if !first_since_unlock && now().saturating_sub(last) < SCAN_EVERY {
        return Ok(None);
    }
    let found = find_funds(env, owner, order_key, SCAN, fallback, payer)?;
    let mut all = read();
    all.insert(owner.to_string(), Value::from(now()));
    let _ = write_replacing(&stamps, serde_json::to_string(&all).unwrap_or_default().as_bytes(), true);
    if found.returned_sol != "0" {
        let _held = LIST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let file = env.dir.join("exchange-recovered.json");
        let mut kept: Vec<Value> = fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        kept.push(serde_json::json!({ "owner": owner, "sol": found.returned_sol, "to": found.to }));
        let _ = write_replacing(&file, serde_json::to_string(&kept).unwrap_or_default().as_bytes(), true);
        return Ok(Some(found));
    }
    Ok(None)
}

/// What a scan sent back that the person has not been told about yet
/// (once only): total and where it went.
pub fn take_recovered(dir: &Path, owner: &str) -> Option<Recovered> {
    let _held = LIST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let file = dir.join("exchange-recovered.json");
    let kept: Vec<Value> = fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok())?;
    let (mine, others): (Vec<Value>, Vec<Value>) = kept.into_iter().partition(|v| v["owner"].as_str() == Some(owner));
    if mine.is_empty() {
        return None;
    }
    let _ = write_replacing(&file, serde_json::to_string(&others).unwrap_or_default().as_bytes(), true);
    let total: u64 = mine.iter().filter_map(|v| read_sol(v["sol"].as_str()?).ok()).sum();
    let to = mine.iter().rev().find_map(|v| v["to"].as_str().map(str::to_string)).unwrap_or_default();
    Some(Recovered { sol: show_sol(total), to })
}

/// SOL a scan found and sent back, for one quiet line in the window.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct Recovered {
    pub sol: String,
    pub to: String,
}

// ---- What the window sees ----------------------------------------------------

/// An order as the window shows it. Never carries a key or a secret.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub id: String,
    pub role: &'static str,
    pub stage: &'static str,
    pub orn: String,
    pub sol: String,
    pub orn_bought: Option<String>,
    pub pay_address: Option<String>,
    pub pay_amount: Option<String>,
    pub pay_link: Option<String>,
    pub arrived: Option<String>,
    pub refund: Option<String>,
    pub payout: Option<String>,
    pub expiry: Option<i64>,
    pub created: u64,
    pub cancelled_why: Option<String>,
    pub problem: Option<String>,
    pub needs_approval: bool,
    pub can_cancel: bool,
    pub finished: bool,
    pub other: Option<String>,
    pub sent_sig: Option<String>,
    /// "book" (a buy order filled in parts) or "offer" (a sell offer on the swap board).
    pub kind: &'static str,
    /// Plain words for where the order stands (offers).
    pub stage_text: Option<String>,
    /// The swap board's number for the offer (offers).
    pub offer: Option<i64>,
    /// The Market's number for a buy order, once it is on the order book.
    pub server_id: Option<i64>,
    /// An open offer of this wallet's whose wallet isn't open, so it can't be taken.
    pub offline: bool,
    /// A taken offer the wallet pays itself, from its own Solana balance.
    pub from_wallet: bool,
    /// SOL to add to this wallet's Solana address for it to pay (offers).
    pub short_by: Option<String>,
    /// Parts of a buy order whose SOL is held for a seller just now (book
    /// orders, and sales into them).
    pub parts: Vec<PartView>,
    /// A sell order whose ORN are locked on the Orien network
    /// (`offers::sales`): `stage` is "locking", "open" or "returning", or
    /// "paying" and "done" for what someone is buying or bought of it.
    pub locked: bool,
    /// What it waits for comes within the hour, not in seconds.
    #[serde(skip)]
    pub slow: bool,
}

/// A held part as the window shows it. Times are Unix seconds.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PartView {
    pub orn: String,
    pub sol: String,
    pub since: i64,
    pub send_by: i64,
    pub back_at: i64,
    pub state: Option<String>,
}

pub fn view(o: &KeptOrder) -> View {
    let buyer = o.role == OrderRole::Buyer;
    let stage = match (&o.role, &o.stage) {
        (OrderRole::Buyer, OrderStage::Funding) => "pay",
        (_, OrderStage::Opening) => "opening",
        (_, OrderStage::Registering) => "registering",
        (_, OrderStage::Open) => "open",
        (_, OrderStage::Settling) => "settling",
        (_, OrderStage::Cancelling) => "cancelling",
        (_, OrderStage::Done) => "done",
        (_, OrderStage::Cancelled { .. }) => "cancelled",
        (_, OrderStage::Reserving) => "reserving",
        (_, OrderStage::LockingOrn) => "locking",
        (_, OrderStage::ReportingFill) => "reporting",
        (OrderRole::Seller, OrderStage::Funding) => "reserving",
    };
    let paying = buyer && o.stage == OrderStage::Funding;
    let bought = (buyer && o.book).then(|| o.orn.saturating_sub(o.orn_left.unwrap_or(o.orn))).filter(|n| *n > 0);
    let approval = o.problem.as_deref() == Some(APPROVAL);
    View {
        id: o.id.clone(),
        role: if buyer { "buy" } else { "sell" },
        stage,
        orn: money::show(o.orn as i128),
        sol: show_sol(o.lamports),
        orn_bought: bought.map(|n| money::show(n as i128)),
        pay_address: paying.then(|| o.pay_address()).flatten(),
        pay_amount: paying.then(|| show_sol(o.to_pay)),
        pay_link: paying.then(|| o.pay_link()).flatten(),
        arrived: (paying && o.arrived > 0).then(|| show_sol(o.arrived)),
        refund: buyer.then(|| o.buyer_sol.clone()),
        payout: o.seller_sol.clone(),
        expiry: (o.expiry > 0).then_some(o.expiry),
        created: o.created,
        cancelled_why: match &o.stage {
            OrderStage::Cancelled { why } => Some(why.clone()),
            _ => None,
        },
        problem: o.problem.clone().filter(|_| !approval),
        needs_approval: approval,
        // While the wallet's own payment is on its way, the cancel answers
        // that it can be cancelled once it lands or runs out (1.x).
        can_cancel: buyer
            && (matches!(o.stage, OrderStage::Open | OrderStage::Registering | OrderStage::Funding)
                || (o.stage == OrderStage::Opening && o.book && o.server_id.is_none())),
        finished: o.finished(),
        other: o.other_name.clone(),
        sent_sig: o.sent.as_ref().map(|(sig, _)| sig.clone()),
        kind: "book",
        stage_text: None,
        offer: None,
        server_id: if buyer { o.server_id } else { None },
        offline: false,
        from_wallet: paying && o.self_pay && o.short_by == 0,
        short_by: (paying && o.self_pay && o.short_by > 0).then(|| show_sol(o.short_by)),
        parts: o
            .held
            .iter()
            .filter(|_| holds(&o.stage))
            .map(|h| PartView { orn: money::show(h.orn as i128), sol: show_sol(h.lamports), since: h.since, send_by: h.send_by, back_at: h.back_at, state: h.state.clone() })
            .collect(),
        locked: false,
        slow: false,
    }
}

pub mod news;
pub mod offers;

#[cfg(test)]
pub(crate) mod tests;
