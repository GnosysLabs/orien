//! Sell offers on the swap board, in Wallet 2.0: the 1.x SOL swaps
//! (`solswaps.rs`, the SOL half of `board.rs`) carried over as they were,
//! on orien-lock (see docs/sol-swaps.md). A seller posts ORN for SOL and is
//! paid at their own SOL address; a buyer takes any part of an offer and
//! pays from their own SOL wallet to a one-time address; both wallets must
//! be open (the board shows "Seller offline" otherwise), as in 1.x.
//!
//! What changed from 1.x, and why:
//!
//! 1. Nothing random. The seller's secret, and the buyer's one-time pay key
//!    and lock key, are made from the wallet's `order_key(number)` (so from
//!    the 24 words), and each number is added to an append-only journal
//!    before it is used, under the same lock as the lists (`LIST`).
//!    The seller's fee key is the wallet's own Solana key, as in 1.x.
//! 2. Nothing signs without the person's approval. Stepping (checking
//!    Solana and the board, locking SOL, claiming SOL, accepting replies)
//!    never needs the wallet. Locking or claiming ORN, and starting a
//!    seller's swap, happen inside a command the person approved
//!    (`Approved`), or in the background with the approval they gave when
//!    posting or taking the offer (3.). A swap with neither waits with
//!    `APPROVAL`. The seller's secret also mixes in a random salt,
//!    journaled before use, so it never repeats.
//! 3. Approvals are 1.x's (`approval.rs`, `offer-approvals.json`): given when
//!    an offer is posted (seller) or taken (buyer), they let later steps of
//!    that offer, and only that offer, sign in the background through an
//!    `Opener`, which opens the wallet with the kept password, also while
//!    the app is locked. A taken offer is paid from the wallet's own Solana
//!    balance (`auto_pay`, 1.x's rule), once; the QR code and link stay for
//!    a wallet too short of SOL.
//!
//! Every step checks Solana and Orien first and then acts, as `SolSwap`
//! does, so running one again after a crash is harmless.
//!
//! New sell offers lock their ORN when they are listed (`sales.rs`), and need
//! none of the seller's steps here: those are for offers from before, whose
//! ORN are locked when someone takes them.

use super::*;
use crate::approval;
use orien_swap::sol::{Sol, SolOffer, SolReply, SolStage, SolSwap};
use orien_swap::swap::Role;
use serde_json::json;
use std::str::FromStr;

pub mod sales;
use sales::{Sale, Sells};

/// Offer numbers start here, far from the buy orders' (`order_key(0..)`).
pub const OFFER_BASE: u32 = 1_000_000;
/// The most offers one market buy is spread over (the Market's own cap on
/// swaps under way).
pub const MAX_PARTS: usize = 5;

// ---- Keys ---------------------------------------------------------------------

/// What one offer's swap needs, made from the wallet's `order_key(number)`.
pub struct OfferKeys {
    /// Buyer: the one-time address that is paid.
    pub one_time: [u8; 32],
    /// Buyer: the SOL lock account's key.
    pub lock: [u8; 32],
}

pub fn offer_keys(order_key: [u8; 32]) -> OfferKeys {
    OfferKeys {
        one_time: blake3::derive_key("orien exchange offer one-time key 2026-12-14", &order_key),
        lock: blake3::derive_key("orien exchange offer lock key 2026-12-14", &order_key),
    }
}

/// The wallet's means to make keys and sign, given only by a command the
/// person approved.
pub struct Approved<'a> {
    pub order_key: &'a (dyn Fn(u32) -> [u8; 32] + Sync),
    /// The wallet's own Solana key, the seller's fee key.
    pub fee_secret: [u8; 32],
    /// The key of the wallet's own Solana address, which holds its SOL
    /// balance: a taken offer is paid from it.
    pub own_secret: [u8; 32],
}

/// What an offer's stored approval opens: signing on Orien, the keys, and
/// the wallet's Solana fee key, made by the caller from the wallet.
pub struct Granted<'a> {
    pub orien: Box<dyn Sells + 'a>,
    pub order_key: Box<dyn Fn(u32) -> [u8; 32] + Sync + 'a>,
    pub fee_secret: [u8; 32],
    /// The key of the wallet's own Solana address (its SOL balance).
    pub own_secret: [u8; 32],
}

/// Opens the wallet with a stored approval's password (None: no lock).
pub type Opener<'a> = dyn Fn(Option<&str>) -> Option<Granted<'a>> + 'a;

/// The wallets opened in one step, one per password, kept for the step.
/// Every swap that signs in the step signs with the same opened wallet, so
/// it knows what it signed and Orien hasn't made final yet, and the next
/// order number goes after it: two swaps of one seller at once both lock.
pub struct Grants<'o, 'a> {
    opener: Option<&'o Opener<'a>>,
    opened: Vec<(Option<String>, Granted<'a>)>,
}

impl<'o, 'a> Grants<'o, 'a> {
    pub fn new(opener: Option<&'o Opener<'a>>) -> Self {
        Grants { opener, opened: Vec::new() }
    }
    /// The wallet opened with `password`, opened now if it isn't yet.
    pub fn get(&mut self, password: &Option<String>) -> Option<&Granted<'a>> {
        let at = match self.opened.iter().position(|(p, _)| p == password) {
            Some(at) => at,
            None => {
                let granted = (self.opener?)(password.as_deref())?;
                self.opened.push((password.clone(), granted));
                self.opened.len() - 1
            }
        };
        Some(&self.opened[at].1)
    }
}

/// What approves offer `id` (`orn` units from `wallet`): its own approval
/// or, for a part someone bought of an offer, the offer's, which covers any
/// part of it. The part then keeps one of its own for its later steps.
fn approval_for(dir: &Path, id: i64, item: &Value, orn: u64, wallet: &Path) -> Option<Option<String>> {
    if let Some(found) = approval::approved(dir, id, orn, wallet) {
        return Some(found);
    }
    let parent = item["offer"]["parent"].as_i64()?;
    let found = approval::approved(dir, parent, orn, wallet)?;
    approval::approve(dir, id, orn, wallet, found.as_deref()).ok()?;
    Some(found)
}

/// Whether a swap's next step signs on Orien.
fn needs_signing(kept: &Kept) -> bool {
    match (&kept.swap.role, &kept.swap.stage) {
        // Waiting for the SOL and claiming it only read Orien: the wallet
        // isn't opened for them (each opening costs a second of work).
        (Role::Seller, SolStage::Preparing) => true,
        (Role::Buyer, SolStage::ClaimingOrn) => true,
        // Paid: the seller claims the ORN for the buyer a few minutes on, so
        // they arrive even with the buyer's wallet closed (1.x).
        // At most once a minute each: opening the wallet costs a second of
        // work, and delivering can wait on Orien for a while.
        (Role::Seller, SolStage::Done) => {
            !kept.swap.orn_delivered
                && kept.swap.paid_at.is_some_and(|paid| super::now() as i64 >= paid + orien_swap::sol::DELIVER_AFTER_SECONDS)
                && once_a_minute(&kept.id)
        }
        _ => false,
    }
}

/// When each thing paced by `once_a_minute` was last done, in memory.
static PACE: std::sync::Mutex<std::collections::BTreeMap<String, u64>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// True at most once a minute for `id` (in memory).
fn once_a_minute(id: &str) -> bool {
    let mut last = PACE.lock().unwrap_or_else(|e| e.into_inner());
    let now = now();
    if last.get(id).is_some_and(|&at| now < at + 60) {
        return false;
    }
    last.insert(id.to_string(), now);
    true
}

// ---- What is kept ---------------------------------------------------------------

/// One SOL swap, as this app keeps it (1.x's `sol-swaps.json`, as it was).
#[derive(Clone, Serialize, Deserialize)]
pub struct Kept {
    pub id: String,
    pub swap: SolSwap,
    pub offer: Option<String>,
    pub reply: Option<String>,
    pub problem: Option<String>,
    pub created: u64,
    #[serde(default)]
    pub board: Option<i64>,
    #[serde(default)]
    pub wallet: Option<PathBuf>,
    #[serde(default)]
    pub arrived: u64,
    #[serde(default)]
    pub autopaid: Option<(String, u64)>,
    /// The wallet (Orien address) this swap belongs to. Absent from 1.x.
    #[serde(default)]
    pub owner: Option<String>,
    /// Which `order_key` number made this swap's keys.
    #[serde(default)]
    pub key_index: Option<u32>,
    /// Fields a newer build wrote that this one doesn't know: kept, and
    /// written back as they were.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Kept {
    pub fn belongs_to(&self, owner: &str, wallet_file: &Path) -> bool {
        match &self.owner {
            Some(o) => o == owner,
            None => self.wallet.as_deref() == Some(wallet_file) || (self.swap.role == Role::Buyer && self.swap.buyer.to_string() == owner),
        }
    }
}

/// The keys a buyer made when taking an offer, kept until the seller's ORN
/// are locked and the swap can be made. All come back from the 24 words.
#[derive(Clone, Serialize, Deserialize)]
pub struct Taken {
    pub index: u32,
    pub one_time: String,
    pub lock: String,
}

/// An offer of this wallet's on the board, before and while its swap runs.
#[derive(Clone, Serialize, Deserialize)]
pub struct Link {
    pub offer: i64,
    pub selling: bool,
    /// Seller: where the SOL are paid. Buyer: where refunds go.
    pub address: String,
    pub owner: String,
    pub cluster: String,
    pub wallet: PathBuf,
    pub swap: Option<String>,
    pub finished: bool,
    #[serde(default)]
    pub taken: Option<Taken>,
    #[serde(default)]
    pub orn: u64,
    #[serde(default)]
    pub lamports: u64,
    #[serde(default)]
    pub to_pay: u64,
    pub created: u64,
    /// Buyer: paying from this wallet's own Solana balance.
    #[serde(default)]
    pub auto: AutoPay,
    /// Buyer: saved just before the board hears of the take, under the
    /// offer asked for. Made whole once the board answers, or found again
    /// on the board if the app stopped in between.
    #[serde(default)]
    pub pending: bool,
    /// Buyer: what the person, or the AI's approval, was shown for this take.
    /// Nothing else is ever paid. None for a take from before this was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agreed: Option<Agreed>,
    /// Buyer: the Market gave this take another price, or other ORN, than
    /// agreed: it is never paid, and is being given back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unagreed: bool,
    /// Seller, ORN not locked: it was on the Market's list. Off it, the
    /// Market may have taken it down (`taken_down`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub listed: bool,
    /// When this take was cancelled here (seconds), and whether SOL went back
    /// from its one-time address; or when the Market took this offer to sell
    /// down. Shown as Cancelled for a day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancelled: Option<(u64, bool)>,
    /// Seller: the sale on the Orien network this offer sells from, its ORN
    /// locked. None for an offer from before, which locks them when taken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sale: Option<Sale>,
    /// Fields a newer build wrote that this one doesn't know: kept, and
    /// written back as they were.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// How far a price may be off what was shown, in lamports: every part taken
/// from an order in between rounds what is left of it by up to half a lamport.
const ROUNDING: u64 = 10;

/// The price of a take isn't what was shown (said by the Market too).
pub const PRICE_CHANGED: &str = "The price just changed. Look at it again before you buy.";
/// Fewer ORN are left than were asked for.
pub const LESS_LEFT: &str = "Someone just bought part of this order, so less of it is left. Look at it again before you buy.";

/// What a buy was agreed to: exactly these ORN, for at most these lamports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agreed {
    pub orn: u64,
    pub most: u64,
}

impl Agreed {
    /// Agreed by whoever was shown `orn` for `lamports`.
    pub fn shown(orn: u64, lamports: u64) -> Agreed {
        Agreed { orn, most: lamports.saturating_add(ROUNDING) }
    }

    /// Whether `orn` for `lamports` is what was agreed, or cheaper.
    pub fn check(&self, orn: u64, lamports: u64) -> Result<()> {
        if orn < self.orn && u128::from(lamports) * u128::from(self.orn) <= u128::from(self.most) * u128::from(orn) {
            return Err(LESS_LEFT.into());
        }
        if orn != self.orn || lamports > self.most { Err(PRICE_CHANGED.into()) } else { Ok(()) }
    }
}

impl Link {
    /// Whether this take may pay `lamports` for `orn`. One from before the
    /// agreed price was kept holds to what the Market answered it then.
    pub fn may_pay(&self, orn: u64, lamports: u64) -> Result<()> {
        if self.unagreed {
            return Err(PRICE_CHANGED.into());
        }
        self.agreed.unwrap_or(Agreed::shown(self.orn, self.lamports)).check(orn, lamports)
    }
}

/// What the wallet has paid on its own for a taken offer, kept with the take
/// so a payment is never sent twice (1.x's `autopaid`).
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct AutoPay {
    /// The payment's signature and the block height after which it can't land.
    #[serde(default)]
    pub paid: Option<(String, u64)>,
    /// How much more SOL the wallet's own balance needs to cover it, if short.
    #[serde(default)]
    pub short_by: u64,
    /// A refund of the buyer's lock sent after its deadline: signature and time sent.
    #[serde(default)]
    pub refund_sent: Option<(String, i64)>,
    /// Why the last try to pay failed, shown until one works.
    #[serde(default)]
    pub failed: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Links {
    /// This app's name for itself on the board: only the device that
    /// claimed a taken offer runs it.
    #[serde(default)]
    pub device: Option<String>,
    #[serde(default)]
    pub links: Vec<Link>,
    /// This wallet's sell orders with their ORN locked, through every number
    /// the Market gave them (`sales::follow`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub orders: Vec<sales::Followed>,
}

fn kept_file(dir: &Path) -> PathBuf {
    dir.join("sol-swaps.json")
}

fn links_file(dir: &Path) -> PathBuf {
    dir.join("exchange-offers.json")
}

fn journal_file(dir: &Path) -> PathBuf {
    dir.join("exchange-offer-keys.jsonl")
}

pub fn load_kept(dir: &Path) -> Vec<Kept> {
    super::read_entries(&kept_file(dir)).map(|(known, _)| known).unwrap_or_default()
}

/// Both lists, as read under the lock.
pub struct Lists {
    dir: PathBuf,
    pub kept: Vec<Kept>,
    pub links: Links,
    before: (String, String),
    /// Entries this build couldn't read (a newer build's), written back
    /// unchanged: swaps, then offers.
    unknown: (Vec<Value>, Vec<Value>),
}

fn text<T: Serialize + ?Sized>(value: &T) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

impl Lists {
    /// Both lists, or an error (and nothing to save) when either file isn't
    /// readable at all.
    fn load(dir: &Path) -> Result<Lists> {
        let (kept, kept_unknown) = super::read_entries::<Kept>(&kept_file(dir))?;
        let path = links_file(dir);
        let (links, links_unknown) = match fs::read(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Links::default(), Vec::new()),
            Err(e) => return Err(format!("Could not read {}: {e}", path.display())),
            Ok(bytes) => {
                let mut whole: Value = serde_json::from_slice(&bytes).map_err(|e| super::unreadable(&path, &e.to_string()))?;
                let entries = whole.as_object_mut().and_then(|o| o.remove("links")).unwrap_or(Value::Array(Vec::new()));
                // Only what the rows are called: one that can't be read is
                // followed anew.
                let orders = whole.as_object_mut().and_then(|o| o.remove("orders")).unwrap_or_default();
                let orders = orders.as_array().into_iter().flatten().filter_map(|o| serde_json::from_value(o.clone()).ok()).collect();
                let device = serde_json::from_value::<Links>(whole).map_err(|e| super::unreadable(&path, &e.to_string()))?.device;
                let Value::Array(entries) = entries else { return Err(super::unreadable(&path, "no list of offers")) };
                let (mut known, mut unknown) = (Vec::new(), Vec::new());
                for entry in entries {
                    match serde_json::from_value::<Link>(entry.clone()) {
                        Ok(link) => known.push(link),
                        Err(_) => unknown.push(entry),
                    }
                }
                (Links { device, links: known, orders }, unknown)
            }
        };
        let before = (text(&kept), text(&links));
        Ok(Lists { dir: dir.to_path_buf(), kept, links, before, unknown: (kept_unknown, links_unknown) })
    }

    fn save(&self) -> Result<()> {
        let (kept, links) = (text(&self.kept), text(&self.links));
        if kept != self.before.0 {
            let mut all: Vec<Value> = self.kept.iter().map(|k| serde_json::to_value(k).map_err(|e| e.to_string())).collect::<Result<_>>()?;
            all.extend(self.unknown.0.iter().cloned());
            write_replacing(&kept_file(&self.dir), text(&all).as_bytes(), true).map_err(|e| format!("could not save the swap: {e}"))?;
        }
        if links != self.before.1 {
            let mut whole = serde_json::to_value(&self.links).map_err(|e| e.to_string())?;
            if let Some(Value::Array(all)) = whole.get_mut("links") {
                all.extend(self.unknown.1.iter().cloned());
            }
            write_replacing(&links_file(&self.dir), text(&whole).as_bytes(), true).map_err(|e| format!("could not save the offer: {e}"))?;
        }
        Ok(())
    }
}

/// Reads, changes and saves both lists, all under the one lock the buy
/// orders use, so nothing is written over by an old copy. Saved even when
/// `work` fails: the steps that did go ahead are never lost.
pub fn with_lists<R>(dir: &Path, work: impl FnOnce(&mut Lists) -> Result<R>) -> Result<R> {
    let _held = LIST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut lists = Lists::load(dir)?;
    let result = work(&mut lists);
    lists.save()?;
    result
}

/// Both lists read whole: an error when either can't be read or has
/// entries this build can't read.
pub fn whole(dir: &Path) -> Result<()> {
    let lists = Lists::load(dir)?;
    if !lists.unknown.0.is_empty() {
        return Err(super::unreadable(&kept_file(dir), "entries from a newer Orien Wallet"));
    }
    if !lists.unknown.1.is_empty() {
        return Err(super::unreadable(&links_file(dir), "entries from a newer Orien Wallet"));
    }
    Ok(())
}

/// One line per number ever used, only ever added to, and written before
/// the number's keys are used.
#[derive(Serialize, Deserialize, Clone)]
pub struct Used {
    pub owner: String,
    pub cluster: String,
    pub index: u32,
    /// "sell" or "buy", or "sale" for a locked sale's secrets.
    pub kind: String,
    #[serde(default)]
    pub offer: Option<i64>,
    /// Buyer: the one-time address, and where SOL left there goes back to.
    #[serde(default)]
    pub address: Option<String>,
    #[serde(default)]
    pub refund: Option<String>,
    /// Seller: random bytes mixed into the swap's secret, so a number used
    /// twice (a restore, lost files, the wallet on two computers) never
    /// makes a secret that is already public again.
    #[serde(default)]
    pub salt: Option<String>,
    pub created: u64,
}

/// A sale's secret: the number's key and the journaled salt together.
pub fn sale_secret(order_key: [u8; 32], salt: &[u8; 32]) -> [u8; 32] {
    let mut both = [0u8; 64];
    both[..32].copy_from_slice(&order_key);
    both[32..].copy_from_slice(salt);
    blake3::derive_key("orien exchange sale secret 2026-12-14b", &both)
}

pub fn journal(dir: &Path) -> Vec<Used> {
    fs::read_to_string(journal_file(dir))
        .map(|t| t.lines().filter_map(|line| serde_json::from_str::<Used>(line).ok()).collect())
        .unwrap_or_default()
}

fn write_used(dir: &Path, used: &Used) -> Result<()> {
    use std::io::Write;
    let line = serde_json::to_string(used).map_err(|e| e.to_string())?;
    let mut options = fs::OpenOptions::new();
    options.append(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(journal_file(dir)).map_err(|e| format!("could not save the offer: {e}"))?;
    file.write_all(format!("{line}\n").as_bytes()).and_then(|_| file.sync_all()).map_err(|e| format!("could not save the offer: {e}"))
}

/// The first number after every one this wallet's journal and lists know,
/// and not below `floor` (a seller's: its next Orien order number, which
/// can only have grown with every swap it ever made).
fn next_number(dir: &Path, owner: &str, lists: &Lists, floor: u64) -> Result<u32> {
    let known = journal(dir)
        .iter()
        .filter(|j| j.owner == owner)
        .map(|j| j.index)
        .chain(lists.kept.iter().filter(|k| k.owner.as_deref() == Some(owner)).filter_map(|k| k.key_index))
        .chain(lists.links.links.iter().filter(|l| l.owner == owner).filter_map(|l| l.taken.as_ref().map(|t| t.index)))
        .max();
    let after = known.map_or(OFFER_BASE, |i| i + 1);
    let floor = OFFER_BASE.checked_add(u32::try_from(floor).unwrap_or(1 << 30)).ok_or("no free offer number")?;
    Ok(after.max(floor))
}

/// A seller's new number, journaled. The caller holds the lists.
pub fn allocate_sale(dir: &Path, owner: &str, cluster: &str, lists: &Lists, seq: u64, offer: Option<i64>) -> Result<(u32, [u8; 32])> {
    allocate(dir, owner, cluster, lists, seq, offer, "sell")
}

/// The same, journaled as `kind`.
fn allocate(dir: &Path, owner: &str, cluster: &str, lists: &Lists, seq: u64, offer: Option<i64>, kind: &str) -> Result<(u32, [u8; 32])> {
    let index = next_number(dir, owner, lists, seq)?;
    let mut salt = [0u8; 32];
    getrandom::fill(&mut salt).map_err(|e| format!("could not make the swap's secret: {e}"))?;
    write_used(dir, &Used { owner: owner.into(), cluster: cluster.into(), index, kind: kind.into(), offer, address: None, refund: None, salt: Some(hex::encode(salt)), created: now() })?;
    Ok((index, salt))
}

/// A buyer's new number and keys, journaled with the address SOL left at
/// goes back from. Skips any number whose addresses Solana shows used.
pub fn allocate_take(env: &Env, owner: &str, lists: &Lists, refund: &str, offer: i64, order_key: &(dyn Fn(u32) -> [u8; 32] + Sync)) -> Result<(u32, OfferKeys)> {
    let mut index = next_number(env.dir, owner, lists, 0)?;
    for _ in 0..64 {
        let keys = offer_keys(order_key(index));
        let (one_time, lock) = (Keypair::from_secret(&keys.one_time).pubkey(), Keypair::from_secret(&keys.lock).pubkey());
        let reach = |e: anyhow::Error| format!("Could not reach Solana: {e}");
        // Used once and emptied since (a lost journal): its history stays,
        // and its keys (and lock secret) must never come up again. One
        // service's word that there's no lock is enough: Solana refuses a
        // second lock at an address that has one.
        let busy = env.sol.balance(&one_time).map_err(reach)? > 0
            || solana::or_missing(env.sol.lock(&lock)).map_err(reach)?.is_some()
            || env.sol.ever_used(&one_time).map_err(reach)?
            || env.sol.ever_used(&lock).map_err(reach)?;
        if !busy {
            write_used(
                env.dir,
                &Used {
                    owner: owner.into(),
                    cluster: env.cluster.into(),
                    index,
                    kind: "buy".into(),
                    offer: Some(offer),
                    address: Some(solana::text(&one_time)),
                    refund: Some(refund.into()),
                    salt: None,
                    created: now(),
                },
            )?;
            return Ok((index, keys));
        }
        // Journaled as used so the next try starts past it.
        write_used(env.dir, &Used { owner: owner.into(), cluster: env.cluster.into(), index, kind: "buy".into(), offer: None, address: None, refund: None, salt: None, created: now() })?;
        index += 1;
    }
    Err("Could not find a free offer number. Try again.".into())
}

// ---- Finding SOL left behind ------------------------------------------------------

/// How many numbers past the newest known one the scan also looks at.
pub const PROBE: u32 = 20;

/// Checks every one-time address this wallet made for taking sell offers
/// (each journaled number, each kept link, and the next [`PROBE`] numbers
/// past them, and from the first number if nothing is known) and sends SOL
/// left there back to the refund address the take named (else the newest,
/// else `fallback`). Signs nothing but the plain transfer from the one-time
/// address, which its key (from the 24 words) allows; a take still being
/// paid or run is left alone. Safe to run again: an empty address sends nothing.
/// `payer`: this wallet's own Solana key, for the fee of a lock whose
/// one-time address holds too little to pay it.
pub fn find_funds(env: &Env, owner: &str, order_key: &(dyn Fn(u32) -> [u8; 32] + Sync), fallback: Option<&Pubkey>, payer: Option<[u8; 32]>) -> Result<Found> {
    super::whole(env.dir)?;
    with_lists(env.dir, |lists| {
        let used = journal(env.dir);
        let mine: Vec<&Used> = used.iter().filter(|j| j.owner == owner && j.cluster == env.cluster).collect();
        let taken: Vec<&Link> = lists.links.links.iter().filter(|l| l.owner == owner && l.cluster == env.cluster).collect();
        let mut indexes: std::collections::BTreeSet<u32> = mine.iter().filter(|j| j.kind == "buy").map(|j| j.index).collect();
        indexes.extend(taken.iter().filter_map(|l| l.taken.as_ref().map(|t| t.index)));
        let known = mine
            .iter()
            .map(|j| j.index)
            .chain(taken.iter().filter_map(|l| l.taken.as_ref().map(|t| t.index)))
            .chain(lists.kept.iter().filter(|k| k.owner.as_deref() == Some(owner)).filter_map(|k| k.key_index))
            .max();
        indexes.extend(OFFER_BASE..OFFER_BASE + PROBE);
        if let Some(known) = known {
            indexes.extend(known.saturating_add(1)..=known.saturating_add(PROBE));
        }
        // Takes still going: their one-time address is the swap's to use.
        let mut busy: Vec<Pubkey> = taken
            .iter()
            .filter(|l| !l.selling && !l.finished)
            .filter_map(|l| l.taken.as_ref())
            .filter_map(|t| key_from_hex(&t.one_time).ok().map(|k| k.pubkey()))
            .collect();
        busy.extend(
            lists
                .kept
                .iter()
                .filter(|k| k.swap.role == Role::Buyer && !k.swap.finished() && k.belongs_to(owner, Path::new("")))
                .filter_map(|k| k.swap.pay_address().ok())
                .filter_map(|a| solana::address(&a).ok()),
        );
        let refund_of = |index: u32| -> Option<Pubkey> {
            let newest = || {
                mine.iter()
                    .filter(|j| j.kind == "buy")
                    .filter_map(|j| j.refund.as_ref().map(|r| (j.created, r)))
                    .chain(taken.iter().filter(|l| !l.selling).map(|l| (l.created, &l.address)))
                    .max_by_key(|(created, _)| *created)
                    .and_then(|(_, r)| solana::address(r).ok())
            };
            mine.iter()
                .rev()
                .find(|j| j.index == index && j.refund.is_some())
                .and_then(|j| j.refund.as_deref().and_then(|r| solana::address(r).ok()))
                .or_else(newest)
                .or(fallback.copied())
        };
        let list: Vec<u32> = indexes.into_iter().collect();
        let mut found = Found::default();
        let (mut total, mut returned) = (0u64, 0u64);
        for chunk in list.chunks(100) {
            // SOL still in a run-out lock of this wallet's comes back to its
            // one-time address first (the next scan sends it on).
            let locks: Vec<Keypair> = chunk.iter().map(|&i| Keypair::from_secret(&offer_keys(order_key(i)).lock)).collect();
            if let Ok(held) = env.sol.balances(&locks.iter().map(|k| k.pubkey()).collect::<Vec<_>>()) {
                for (&index, balance) in chunk.iter().zip(held) {
                    let keys = offer_keys(order_key(index));
                    let taken = Taken { index, one_time: hex32(&keys.one_time), lock: hex32(&keys.lock) };
                    if balance > 0 && !busy.contains(&Keypair::from_secret(&keys.one_time).pubkey()) {
                        let mut sent = None;
                        match reclaim_lock(env.sol, &taken, refund_of(index).as_ref(), &mut sent, &mut || payer) {
                            Ok(true) => found.signatures.extend(sent.map(|(signature, _)| signature)),
                            Ok(false) => {}
                            Err(_) => found.failed += 1,
                        }
                    }
                }
            }
            let keys: Vec<(u32, Keypair)> = chunk.iter().map(|&i| (i, Keypair::from_secret(&offer_keys(order_key(i)).one_time))).collect();
            let held = env.sol.balances(&keys.iter().map(|(_, k)| k.pubkey()).collect::<Vec<_>>()).map_err(|e| e.to_string())?;
            found.scanned += chunk.len() as u32;
            for ((index, key), balance) in keys.iter().zip(held) {
                if balance <= FEE || busy.contains(&key.pubkey()) {
                    continue;
                }
                total += balance;
                let Some(to) = refund_of(*index) else {
                    found.failed += 1;
                    continue;
                };
                match send_back(env.sol, key, &to) {
                    Ok(Some(sent)) => {
                        returned += sent;
                        found.to = Some(solana::text(&to));
                    }
                    Ok(None) => {}
                    Err(_) => found.failed += 1,
                }
            }
        }
        found.found_sol = show_sol(total);
        found.returned_sol = show_sol(returned);
        Ok(found)
    })
}

// ---- Prices, parts --------------------------------------------------------------

fn paid_for(price: u64, total: u64, part: u64) -> u64 {
    // The Market's own rounding: the part's share of the price, to the nearest unit.
    if total == 0 {
        return 0;
    }
    ((price as u128 * part as u128 + total as u128 / 2) / total as u128) as u64
}

/// The smallest ORN part of an offer the Market lets be taken.
pub fn min_part(orn: u64, lamports: u64) -> u64 {
    if lamports == 0 {
        return orn;
    }
    let part = ((MIN_LAMPORTS as u128 * orn as u128).div_ceil(lamports as u128)) as u64;
    let mut part = part.max(1).min(orn);
    while part < orn && paid_for(lamports, orn, part) < MIN_LAMPORTS {
        part += 1;
    }
    part
}

/// An open sell offer, as planning sees it.
#[derive(Clone, Debug)]
pub struct Ask {
    pub id: i64,
    pub orn: u64,
    pub lamports: u64,
    pub mine: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Orn,
    Sol,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    /// (offer id, ORN units of it), cheapest first.
    pub parts: Vec<(i64, u64)>,
    pub orn: u64,
    pub lamports: u64,
    /// Less than asked for could be planned (at most five offers, a price
    /// limit, a thin book).
    pub capped: bool,
    /// Why, when capped: "small" (the rest is under the smallest part one
    /// offer sells), "parts" (five offers at most), "limit" (the rest is
    /// above the price limit), "book" (no more sell offers).
    pub why: Option<&'static str>,
}

/// How a market buy is spread: the cheapest offers first, none of your own,
/// at most [`MAX_PARTS`] of them, each part at least [`MIN_LAMPORTS`] worth
/// and leaving at least that much of its offer (or the whole offer).
/// `amount` is ORN units for `By::Orn`, lamports for `By::Sol`; `limit` is
/// the most lamports to pay for one whole ORN (1,000,000,000 units).
pub fn plan(offers: &[Ask], by: By, amount: u64, limit: Option<u64>) -> Plan {
    let open: Vec<&Ask> = offers.iter().filter(|a| !a.mine && a.orn > 0 && a.lamports >= MIN_LAMPORTS).collect();
    let within = |a: &&Ask| limit.is_none_or(|l| a.lamports as u128 * 1_000_000_000 <= l as u128 * a.orn as u128);
    let priced_out = open.iter().any(|a| !within(a));
    let mut asks: Vec<&Ask> = open.into_iter().filter(within).collect();
    let mut too_small = false;
    let mut full = false;
    asks.sort_by(|a, b| (a.lamports as u128 * b.orn as u128).cmp(&(b.lamports as u128 * a.orn as u128)).then(a.id.cmp(&b.id)));
    let mut remaining = amount;
    let mut out = Plan { parts: Vec::new(), orn: 0, lamports: 0, capped: false, why: None };
    for ask in asks {
        if remaining == 0 {
            break;
        }
        if out.parts.len() == MAX_PARTS {
            full = true;
            break;
        }
        let want = match by {
            By::Orn => remaining.min(ask.orn),
            By::Sol => ask.orn.min((remaining as u128 * ask.orn as u128 / ask.lamports as u128) as u64),
        };
        let spend = |part: u64| if part >= ask.orn { ask.lamports } else { paid_for(ask.lamports, ask.orn, part) };
        let fits = |part: u64| if by == By::Orn { part <= remaining } else { spend(part) <= remaining };
        let mut part = want.min(ask.orn);
        if part == 0 {
            continue;
        }
        if part < ask.orn {
            let (paid, left) = (spend(part), ask.lamports - spend(part));
            if left < MIN_LAMPORTS {
                // Take it all if the amount allows, else only so much that enough is left.
                if fits(ask.orn) {
                    part = ask.orn;
                } else {
                    let allowed = ask.lamports - MIN_LAMPORTS;
                    let mut shrunk = (allowed as u128 * ask.orn as u128 / ask.lamports as u128) as u64;
                    while shrunk > 0 && spend(shrunk) > allowed {
                        shrunk -= 1;
                    }
                    // What is left of the amount is under the smallest
                    // part this offer sells: said as "small", not "book".
                    too_small |= shrunk < part;
                    part = shrunk.min(part);
                }
            } else if paid < MIN_LAMPORTS {
                too_small = true;
                continue;
            }
        }
        if part == 0 || (part < ask.orn && (spend(part) < MIN_LAMPORTS || ask.lamports - spend(part) < MIN_LAMPORTS)) {
            too_small = true;
            continue;
        }
        let cost = spend(part);
        remaining = match by {
            By::Orn => remaining.saturating_sub(part),
            By::Sol => remaining.saturating_sub(cost),
        };
        out.parts.push((ask.id, part));
        out.orn += part;
        out.lamports += cost;
    }
    out.capped = remaining > 0;
    if out.capped {
        out.why = Some(if full {
            "parts"
        } else if too_small {
            "small"
        } else if priced_out {
            "limit"
        } else {
            "book"
        });
    }
    out
}

/// What `part` ORN units of an offer cost.
pub fn cost_of(ask: &Ask, part: u64) -> u64 {
    if part >= ask.orn { ask.lamports } else { paid_for(ask.lamports, ask.orn, part) }
}

/// [`plan`]'s parts: (offer id, ORN units).
#[cfg(test)]
pub fn plan_buy(offers: &[Ask], by: By, amount: u64, limit: Option<u64>) -> Vec<(i64, u64)> {
    plan(offers, by, amount, limit).parts
}

// ---- The swap, as 1.x kept it ---------------------------------------------------------

fn hex32(bytes: &[u8; 32]) -> String {
    hex::encode(bytes)
}

/// Seller: a new swap selling `orn` units to `buyer` for `lamports`, paid at
/// `payout`, with the secret and fee key it is given (made from the wallet).
#[allow(clippy::too_many_arguments)]
pub fn make_sale(orien: &dyn Orien, cluster: &str, buyer: &str, orn: u64, lamports: u64, payout: &str, fee_secret: &[u8; 32], secret: [u8; 32]) -> Result<Kept> {
    let buyer = Hash32::from_str(buyer.trim()).map_err(|_| "That is not an Orien address.".to_string())?;
    let mut swap = SolSwap::sell(orien, cluster, buyer, orn, lamports, payout.trim(), fee_secret).map_err(|e| e.to_string())?;
    // `sell` drew a random secret nothing has used yet: replaced by the derived one.
    swap.secret = Some(secret);
    swap.hash = orien_ledger::types::lock_hash(&secret);
    Ok(Kept {
        id: hex32(&swap.hash),
        swap,
        offer: None,
        reply: None,
        problem: None,
        created: now(),
        board: None,
        wallet: None,
        arrived: 0,
        autopaid: None,
        owner: None,
        key_index: None,
        extra: Default::default(),
    })
}

/// Buyer: takes the seller's offer code, with the keys made when the offer
/// was taken; anything left over and any refund go to `refund`.
pub fn make_purchase(orien: &dyn Orien, sol: &dyn Sol, cluster: &str, offer: &str, refund: &str, taken: &Taken) -> Result<Kept> {
    let offer = SolOffer::read(offer.trim()).map_err(|e| e.to_string())?;
    if offer.payout == refund.trim() {
        return Err("This is a sell offer from this same wallet. A wallet can't buy from itself.".into());
    }
    let lock: [u8; 32] = hex::decode(&taken.lock).ok().and_then(|b| b.try_into().ok()).ok_or("a saved key is damaged")?;
    let (mut swap, mut reply): (SolSwap, SolReply) = SolSwap::buy(orien, sol, cluster, &offer, refund.trim()).map_err(|e| e.to_string())?;
    // `buy` drew random keys nothing has used yet: replaced by the derived ones.
    let lock_address = solana::text(&Keypair::from_secret(&lock).pubkey());
    swap.one_time = Some(taken.one_time.clone());
    swap.sol_lock_key = Some(taken.lock.clone());
    swap.sol_lock = Some(lock_address.clone());
    reply.lock = lock_address;
    Ok(Kept {
        id: hex32(&swap.hash),
        swap,
        offer: None,
        reply: Some(reply.code()),
        problem: None,
        created: now(),
        board: None,
        wallet: None,
        arrived: 0,
        autopaid: None,
        owner: None,
        key_index: Some(taken.index),
        extra: Default::default(),
    })
}

/// Moves one swap along as far as it goes now, and notes what changed.
/// Never signs on Orien: that needs the person (`APPROVAL`).
pub fn advance(orien: &dyn Orien, sol: &dyn Sol, kept: &mut Kept) {
    kept.problem = kept.swap.step(sol, orien).err().map(|e| format!("{e:#}"));
    if kept.offer.is_none() && kept.swap.role == Role::Seller && kept.swap.lock.is_some() {
        kept.offer = kept.swap.offer(orien.network()).ok().map(|o| o.code());
    }
    if kept.swap.stage == SolStage::WaitingForPayment
        && let Ok(address) = kept.swap.pay_address()
        && let Ok(key) = solana::address(&address)
        && let Ok(balance) = sol.balance(&key)
    {
        kept.arrived = balance;
    }
}

/// What a buyer is asked to send before the swap exists: the price, the
/// lock's deposit, the seller's fee key's top-up at most, and a cushion.
/// What is left over goes back to the buyer's wallet.
pub fn estimate_to_pay(sol: &Solana, lamports: u64) -> Result<u64> {
    let err = |e: anyhow::Error| format!("Could not reach Solana: {e}");
    let (deposit, minimum) = (sol.rent(solana::LOCK_LEN).map_err(err)?, sol.rent(0).map_err(err)?);
    Ok(lamports + deposit + minimum + 3 * FEE + (minimum + FEE_KEY_FEES * FEE) + CUSHION)
}

/// What taking one sell offer needs besides the SOL paid for the ORN: the
/// lock's deposit, the fees and cushion, and the payment's own fee.
pub fn take_extras(sol: &Solana) -> Result<u64> {
    // Solana's minimum stays in the wallet, so paying never has to empty it.
    Ok(estimate_to_pay(sol, 0)? + FEE + sol.rent(0).map_err(|e| e.to_string())?)
}

/// The most of `amount` lamports a market buy can spend on ORN when the
/// wallet holds `balance`: each offer taken also needs `extras`. The plan
/// is made again, smaller, until it fits.
pub fn fit_plan(offers: &[Ask], by: By, amount: u64, limit: Option<u64>, balance: u64, extras: u64) -> (Plan, bool) {
    let mut plan = plan(offers, by, amount, limit);
    let mut fitted = false;
    let mut spend = match by {
        By::Sol => amount,
        By::Orn => plan.lamports,
    };
    for _ in 0..12 {
        let need = plan.lamports + extras * plan.parts.len() as u64;
        if need <= balance || plan.parts.is_empty() {
            break;
        }
        // Made again by SOL, smaller: an ORN amount the balance can't pay
        // becomes as much as it can.
        fitted = true;
        spend = spend.saturating_sub((need - balance).max(1));
        plan = self::plan(offers, By::Sol, spend, limit);
    }
    (plan, fitted)
}

/// SOL this wallet still owes what it already started: takes not paid yet
/// and its own buy orders still being paid. Not counted twice when
/// planning more.
/// Said when a take of the same offer still waits for the board's answer.
pub const TAKE_WAITING: &str = "Your last try to take this offer may still go through. Wait a few minutes, then try again.";

pub fn owed(dir: &Path, owner: &str, cluster: &str) -> u64 {
    let takes: u64 = with_lists(dir, |lists| {
        Ok(lists
            .links
            .links
            .iter()
            .filter(|l| l.owner == owner && l.cluster == cluster && !l.selling && !l.finished && !l.unagreed && l.auto.paid.is_none())
            .map(|l| l.to_pay.max(l.lamports))
            .sum())
    })
    .unwrap_or(0);
    let orders: u64 = super::load(dir)
        .iter()
        .filter(|o| o.owner.as_deref() == Some(owner) && o.cluster == cluster && o.self_pay && o.stage == super::OrderStage::Funding && o.auto_paid.is_none())
        .map(|o| o.to_pay.saturating_sub(o.arrived))
        .sum();
    takes + orders
}

pub fn pay_link(address: &str, lamports: u64) -> String {
    format!("solana:{address}?amount={}", show_sol(lamports))
}

// ---- The board ---------------------------------------------------------------------

fn fetch_mine(market: &dyn Market) -> Result<Value> {
    Ok(market.board_get("swaps/mine")?["swaps"].clone())
}

fn device(links: &mut Links) -> Result<String> {
    if let Some(d) = &links.device {
        return Ok(d.clone());
    }
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    let d = hex::encode(bytes);
    links.device = Some(d.clone());
    Ok(d)
}

fn same_price(orn_a: u64, lamports_a: u64, orn_b: u64, lamports_b: u64) -> bool {
    let (a, b) = (lamports_a as u128 * orn_b as u128, lamports_b as u128 * orn_a as u128);
    a.abs_diff(b) * 10_000 <= a.max(b)
}

/// This wallet's whole open SOL sell orders paid at `payout`: (id, orn, lamports), oldest first.
fn own_sales(mine: &Value, address: &str, payout: &str) -> Vec<(i64, u64, u64)> {
    let mut found: Vec<(i64, u64, u64)> = mine
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| {
            let offer = &item["offer"];
            item["selling"].as_bool() == Some(true)
                && offer["state"] == "open"
                && offer["side"] == "sell"
                && offer["coin"] == "sol"
                && offer["parent"].is_null()
                // Locked ORN stay in the sale they were locked for.
                && !sales::is_locked(item)
                && item["short_of_orn"].as_bool() != Some(true)
                && item["wallet"].as_str() == Some(address)
                && item["payout"].as_str() == Some(payout)
        })
        .filter_map(|item| Some((item["offer"]["id"].as_i64()?, item["offer"]["orn"].as_u64()?, item["offer"]["lamports"].as_u64()?)))
        .collect();
    found.sort();
    found
}

/// A take saved just before the board heard of it, when the app stopped
/// before the board's answer was saved: found again on the board (this
/// account taking the offer, or a part of it, with no take here), and made
/// whole. One the board never took is dropped after ten minutes.
fn adopt_pending(env: &Env, owner: &str, lists: &mut Lists, mine: &Value) {
    let items = mine.as_array().cloned().unwrap_or_default();
    for li in 0..lists.links.links.len() {
        let link = &lists.links.links[li];
        if !link.pending || link.owner != owner || link.cluster != env.cluster || link.finished {
            continue;
        }
        let asked = link.offer;
        let known: Vec<i64> = lists.links.links.iter().filter(|l| !l.pending).map(|l| l.offer).collect();
        let found = items.iter().find(|i| {
            i["selling"].as_bool() == Some(false)
                && i["offer"]["side"].as_str() != Some("buy")
                && matches!(i["offer"]["state"].as_str(), Some("held" | "swapping"))
                && (i["offer"]["id"].as_i64() == Some(asked) || i["offer"]["parent"].as_i64() == Some(asked))
                && i["offer"]["id"].as_i64().is_some_and(|id| !known.contains(&id))
        });
        match found {
            Some(item) => {
                let id = item["offer"]["id"].as_i64().unwrap_or(asked);
                let orn = item["offer"]["orn"].as_u64().unwrap_or(link.orn);
                // Paid with the approval given for the take. Without one
                // (it never got that far), it goes back on the board rather
                // than leave the seller's ORN locked for a take nobody pays.
                match approval::approved(env.dir, id, orn, &link.wallet).or_else(|| approval::approved(env.dir, asked, orn, &link.wallet)) {
                    Some(password) => {
                        let _ = approval::approve(env.dir, id, orn, &link.wallet, password.as_deref());
                    }
                    None => {
                        let state = item["offer"]["state"].as_str();
                        if state == Some("held") && env.market.board_post(&format!("swaps/{id}/release"), json!({})).is_ok() {
                            lists.links.links[li].finished = true;
                            continue;
                        }
                        if state == Some("held") {
                            continue; // asked again next step
                        }
                    }
                }
                let lamports = item["offer"]["lamports"].as_u64().unwrap_or(0);
                let link = &mut lists.links.links[li];
                link.offer = item["offer"]["id"].as_i64().unwrap_or(asked);
                link.orn = item["offer"]["orn"].as_u64().unwrap_or(link.orn);
                link.lamports = lamports;
                link.to_pay = estimate_to_pay(env.sol, lamports).unwrap_or(0);
                link.pending = false;
                // Asked for before the agreed price was kept, so nobody can
                // say this is it: given back.
                link.unagreed = link.agreed.is_none();
            }
            None if now() > link.created + 600 => lists.links.links[li].finished = true,
            None => {}
        }
    }
}

/// Why a taken offer of this wallet's couldn't start its swap, the last
/// time it tried: shown on the order, not only logged. In memory only.
static START_PROBLEMS: std::sync::Mutex<std::collections::BTreeMap<i64, String>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

fn add_link(lists: &mut Lists, link: Link) {
    lists.links.links.retain(|l| !(l.offer == link.offer && l.owner == link.owner));
    lists.links.links.push(link);
}

/// Posts an offer as wallets did before ORN were locked when listed: the ORN
/// stay in the balance until someone takes it. For the tests of those still
/// open; nothing in the app posts one any more.
#[cfg(test)]
pub(crate) fn post_unlocked(env: &Env, owner: &str, wallet_file: &Path, orn: u64, lamports: u64, payout: &str, password: Option<&str>) -> Result<i64> {
    let posted = env.market.board_post("swaps", json!({ "coin": "sol", "orn": orn, "lamports": lamports, "payout": payout, "wallet": owner, "swap_version": 5 }))?;
    let offer = posted["offer"]["id"].as_i64().ok_or("no offer")?;
    let link = Link {
        offer,
        selling: true,
        address: payout.into(),
        owner: owner.into(),
        cluster: env.cluster.into(),
        wallet: wallet_file.to_path_buf(),
        swap: None,
        finished: false,
        taken: None,
        orn,
        lamports,
        to_pay: 0,
        created: now(),
        auto: Default::default(),
        pending: false,
        cancelled: None,
        agreed: None,
        unagreed: false,
        listed: false,
        sale: None,
        extra: Default::default(),
    };
    with_lists(env.dir, |lists| {
        add_link(lists, link);
        Ok(())
    })?;
    approval::approve(env.dir, offer, orn, wallet_file, password)?;
    Ok(offer)
}

/// What taking an offer starts.
#[derive(Debug)]
pub struct Started {
    /// The offer's number (a part taken is an offer of its own).
    pub offer: i64,
    pub pay_address: String,
    pub pay_link: String,
    pub lamports: u64,
    pub pay_amount: u64,
    pub orn: u64,
}

/// Pays a taken offer's one-time address from the wallet's own Solana
/// balance (`secret`), once: only when the take was made to refund to that
/// same wallet, only the part not there yet, never while an earlier payment
/// could still land (its signature is kept with the take), and never when
/// the balance falls short (then `short_by` says by how much and the QR
/// code and link stay for paying from elsewhere).
pub fn auto_pay(sol: &Solana, secret: &[u8; 32], link: &mut Link) -> Result<()> {
    let Some(taken) = &link.taken else { return Ok(()) };
    let key = Keypair::from_secret(secret);
    if link.selling || link.finished || link.address != solana::text(&key.pubkey()) {
        return Ok(());
    }
    let to = key_from_hex(&taken.one_time)?.pubkey();
    let mut paid = link.auto.paid.clone();
    // Untouched while the swap's SOL lock isn't made (a check that fails
    // counts as made: never paid twice on a guess).
    let untouched = key_from_hex(&taken.lock).is_ok_and(|lock| sol.lock(&lock.pubkey()).is_ok_and(|l| l.is_none()));
    let result = crate::exchange::pay_once(sol, secret, &to, link.to_pay, &mut paid, untouched);
    link.auto.paid = paid;
    match &result {
        Ok(short) => {
            link.auto.short_by = *short;
            link.auto.failed = None;
        }
        Err(error) => link.auto.failed = Some(error.clone()),
    }
    result.map(|_| ())
}

/// Gets a buyer's SOL back out of its orien-lock account once the lock's
/// deadline has passed and nothing else is going to (1.x's refund, which the
/// swap makes itself while it is kept). Everything needed comes from the 24
/// words: the lock pays back to the buyer it names, which is the take's
/// refund address (this wallet's own Solana address, `refund`); the one-time
/// key only pays the network fee. Waits to resend like 1.x. Returns whether
/// one was sent.
pub fn reclaim_lock(sol: &Solana, taken: &Taken, refund: Option<&Pubkey>, sent: &mut Option<(String, i64)>, payer: &mut dyn FnMut() -> Option<[u8; 32]>) -> Result<bool> {
    let Some(program) = sol.lock_program else { return Ok(false) };
    let (lock_key, one_time) = (key_from_hex(&taken.lock)?, key_from_hex(&taken.one_time)?);
    let at = lock_key.pubkey();
    // Nothing to ask back, by one service's word too: looked at again next time.
    let Some(lock) = solana::or_missing(sol.lock(&at)).map_err(|e| e.to_string())? else {
        *sent = None;
        return Ok(false);
    };
    // Only a lock that pays back to this wallet: its refund address (or, for
    // older swaps, the one-time address itself).
    if lock.buyer != one_time.pubkey() && Some(&lock.buyer) != refund {
        return Ok(false);
    }
    let now = sol.time().map_err(|e| e.to_string())?;
    if now < lock.deadline {
        return Ok(false);
    }
    if let Some((signature, at)) = sent
        && (sol.landed(signature).ok().flatten().is_some() || now < *at + RESEND_SECONDS)
    {
        return Ok(false);
    }
    // The fee: from the swap's own address, or, when that holds too little,
    // from this wallet's own Solana balance.
    let fee_key = if sol.balance(&one_time.pubkey()).map_err(|e| e.to_string())? >= FEE {
        one_time
    } else {
        match payer() {
            Some(own) => Keypair::from_secret(&own),
            None => {
                return Err("The SOL in the swap's lock can come back once Orien Wallet is open, to pay Solana's small fee from your Solana balance.".into());
            }
        }
    };
    let tx = solana::transaction(&fee_key, &[], &[solana::refund(&program, &at, &lock)], sol.blockhash().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    *sent = Some((solana::signature_of(&tx), now));
    sol.send(&tx).map_err(|e| format!("Couldn't ask for the refund just now ({e}). Trying again shortly."))?;
    Ok(true)
}

/// Takes with no swap kept (a lost or never saved list) whose lock has run
/// out: their SOL is asked back, a step at a time, until it is.
fn reclaim_locks(env: &Env, owner: &str, lists: &mut Lists, payer: &mut dyn FnMut() -> Option<[u8; 32]>) {
    let kept: Vec<String> = lists.kept.iter().map(|k| k.id.clone()).collect();
    for link in lists.links.links.iter_mut().filter(|l| l.owner == owner && l.cluster == env.cluster && !l.selling) {
        if link.swap.as_ref().is_some_and(|s| kept.contains(s)) {
            continue; // the swap refunds itself
        }
        let Some(taken) = link.taken.clone() else { continue };
        let refund = solana::address(&link.address).ok();
        if let Err(error) = reclaim_lock(env.sol, &taken, refund.as_ref(), &mut link.auto.refund_sent, payer) {
            eprintln!("swap board SOL offer {}: {error}", link.offer);
        }
    }
}

/// Takes `orn` units of sell offer `offer` for this wallet: all of it or a
/// part, which the board splits off as an offer of its own. The buyer pays
/// from `refund`, their own SOL wallet, to a one-time address made here and
/// kept (its keys come from the 24 words); anything left over goes back there.
/// `agreed`: the ORN asked for and the most the person agreed to pay for
/// them. The Market is told, and its answer is held to it. A take it answers
/// with anything else is given back, and nothing is paid.
/// `expect_to_pay`: about what it will cost, counted as owed (`owed`) while
/// the take waits for the board's answer.
#[allow(clippy::too_many_arguments)]
pub fn take_offer(env: &Env, owner: &str, wallet_file: &Path, offer: i64, agreed: Agreed, refund: &str, expect_to_pay: u64, order_key: &(dyn Fn(u32) -> [u8; 32] + Sync)) -> Result<Started> {
    // A take of this offer whose answer was lost may still have gone
    // through: never a second one until the board says (a few minutes).
    let waiting = with_lists(env.dir, |lists| {
        Ok(lists.links.links.iter().any(|l| l.pending && !l.finished && l.offer == offer && l.owner == owner && l.cluster == env.cluster))
    })?;
    if waiting {
        return Err(TAKE_WAITING.into());
    }
    let refund = check_refund(env.sol, refund)?;
    // The number is journaled before the board hears of the take.
    let (index, keys) = with_lists(env.dir, |lists| allocate_take(env, owner, lists, &refund, offer, order_key))?;
    let taken = Taken { index, one_time: hex32(&keys.one_time), lock: hex32(&keys.lock) };
    // Saved before the board hears of it: a take never goes unknown here.
    with_lists(env.dir, |lists| {
        lists.links.links.push(Link {
            offer,
            selling: false,
            address: refund.clone(),
            owner: owner.into(),
            cluster: env.cluster.into(),
            wallet: wallet_file.to_path_buf(),
            swap: None,
            finished: false,
            taken: Some(taken.clone()),
            orn: agreed.orn,
            lamports: 0,
            to_pay: expect_to_pay,
            created: now(),
            auto: Default::default(),
            pending: true,
            cancelled: None,
            agreed: Some(agreed),
            unagreed: false,
            listed: false,
            sale: None,
            extra: Default::default(),
        });
        Ok(())
    })?;
    let answer = env.market.board_post(&format!("swaps/{offer}/take"), json!({ "address": owner, "swap_version": 4, "orn": agreed.orn, "most": agreed.most }));
    // Unreached, the take may still have gone through (its answer lost):
    // the pending link stays, and the steps find it on the board or let it
    // go after ten minutes. Refused, nothing was taken: it goes now.
    let answer = match answer {
        Ok(answer) => answer,
        Err(error) => {
            // Unsure (not reached, or an answer cut off): kept.
            if !error.contains("can't be reached") && !error.contains("can't read") {
                let _ = with_lists(env.dir, |lists| {
                    lists.links.links.retain(|l| !(l.pending && l.taken.as_ref().is_some_and(|t| t.index == index)));
                    Ok(())
                });
            }
            return Err(error);
        }
    };
    let part = &answer["swap"]["offer"];
    let id = part["id"].as_i64().unwrap_or(offer);
    let orn = part["orn"].as_u64().unwrap_or(agreed.orn);
    let lamports = part["lamports"].as_u64().ok_or("The swap board did not say the price.")?;
    // An older Market takes it at any price: given back, never paid. While it
    // doesn't hear that, the take stays here as one not to pay.
    if let Err(changed) = agreed.check(orn, lamports) {
        let released = env.market.board_post(&format!("swaps/{id}/release"), json!({})).is_ok();
        with_lists(env.dir, |lists| {
            let links = &mut lists.links.links;
            if released {
                links.retain(|l| !(l.pending && l.taken.as_ref().is_some_and(|t| t.index == index)));
            } else if let Some(link) = links.iter_mut().find(|l| l.pending && l.taken.as_ref().is_some_and(|t| t.index == index)) {
                (link.offer, link.orn, link.lamports, link.to_pay) = (id, orn, lamports, 0);
                (link.pending, link.unagreed) = (false, true);
            }
            Ok(())
        })?;
        return Err(changed);
    }
    let one_time = solana::text(&Keypair::from_secret(&keys.one_time).pubkey());
    let to_pay = estimate_to_pay(env.sol, lamports)?;
    with_lists(env.dir, |lists| {
        lists.links.links.retain(|l| !(l.pending && l.taken.as_ref().is_some_and(|t| t.index == index)));
        add_link(
            lists,
            Link {
                offer: id,
                selling: false,
                address: refund.clone(),
                owner: owner.into(),
                cluster: env.cluster.into(),
                wallet: wallet_file.to_path_buf(),
                swap: None,
                finished: false,
                taken: Some(taken),
                orn,
                lamports,
                to_pay,
                created: now(),
                auto: Default::default(),
                pending: false,
                cancelled: None,
                agreed: Some(agreed),
                unagreed: false,
                listed: false,
                sale: None,
                // A part taken is an offer of its own: the offer it came
                // from is kept, whose approval (given before taking) pays it
                // until the part's own is kept.
                extra: if id == offer { Default::default() } else { serde_json::Map::from_iter([("parent".to_string(), json!(offer))]) },
            },
        );
        Ok(())
    })?;
    Ok(Started { offer: id, pay_link: pay_link(&one_time, to_pay), pay_address: one_time, lamports, pay_amount: to_pay, orn })
}

/// Takes down an open offer of this wallet's.
pub const PAID_TAKE: &str = "Your SOL is already paid into this swap, so it can't be cancelled. It finishes by itself, or if the seller doesn't lock their ORN in time, the SOL comes back to this wallet by itself.";

pub fn cancel_offer(env: &Env, owner: &str, wallet_file: &Path, offer: i64) -> Result<()> {
    let offer = now_of(env.dir, owner, offer);
    // A buyer's take that is not paid into a swap yet: dropped on the Market
    // (`release`) and here. Whatever sits at the one-time address goes back to
    // the refund address first; the link is only closed once that worked.
    // Once the seller's lock was checked and a swap kept (link.swap is set),
    // the SOL is committed to that swap and it is not cancellable.
    let take = with_lists(env.dir, |lists| {
        Ok(lists.links.links.iter().find(|l| l.offer == offer && l.owner == owner && l.cluster == env.cluster && !l.selling && l.swap.is_none() && !l.finished).cloned())
    })?;
    if let Some(link) = take {
        // Paid from this wallet: the swap finishes by itself, or the SOL comes
        // back by itself. Pulling it back by hand could leave the seller's ORN
        // locked for hours, so it is not offered.
        if link.auto.paid.is_some() {
            return Err(PAID_TAKE.into());
        }
        // Only while the seller hasn't locked: once the board shows it
        // swapping, the swap goes on (and finishes or refunds by itself).
        let mine = fetch_mine(env.market)?;
        let state = mine.as_array().into_iter().flatten().find(|i| i["offer"]["id"].as_i64() == Some(offer)).and_then(|i| i["offer"]["state"].as_str());
        if state == Some("swapping") {
            return Err("The seller has already locked the ORN for you, so this can't be cancelled now. It finishes by itself, or your SOL comes back.".into());
        }
        // The Market lets the seller go first, so their wallet doesn't lock
        // ORN for nobody and the buyer isn't counted for walking away.
        // Refused once the seller's ORN are locked: then the swap goes on.
        if let Err(error) = env.market.board_post(&format!("swaps/{offer}/release"), json!({})) {
            if error.contains("already locking") {
                return Err("The seller's wallet has already locked the ORN for you, so this take can't be cancelled now. It finishes by itself.".into());
            }
            // Not heard: the take would stay held on the Market, and the
            // seller might still lock for it. Asked again rather than cancelled
            // here alone. (A Market without `release` refuses it: then the
            // take is let go as before, and the hold lapses by itself.)
            if error.contains("can't be reached") {
                return Err("Couldn't reach Orien Network to cancel this. Try again in a moment.".into());
            }
        }
        let mut sent_back = false;
        if let Some(taken) = &link.taken {
            let from = key_from_hex(&taken.one_time)?;
            let to = solana::address(&link.address).map_err(|e| e.to_string())?;
            sent_back = send_back(env.sol, &from, &to)?.is_some();
        }
        return with_lists(env.dir, |lists| {
            if let Some(l) = lists.links.links.iter_mut().find(|l| l.offer == offer && l.owner == owner && l.cluster == env.cluster && !l.selling && l.swap.is_none()) {
                l.finished = true;
                l.cancelled = Some((now(), sent_back));
            }
            Ok(())
        });
    }
    if sales::cancel(env, owner, wallet_file, offer)? {
        return Ok(());
    }
    let approved = approval::approved(env.dir, offer, 1, wallet_file);
    env.market.board_post(&format!("swaps/{offer}/close"), json!({}))?;
    if keep_parts_approved(env, wallet_file, offer, approved) {
        approval::forget(env.dir, offer, Some(wallet_file));
    }
    with_lists(env.dir, |lists| {
        lists.links.links.retain(|l| !(l.offer == offer && l.owner == owner && l.swap.is_none()));
        Ok(())
    })
}

/// A part someone bought of an offer just before it was taken down, which no
/// step has seen yet, is sold on the offer's approval: it gets one of its
/// own before that one goes. False when the board can't say if there is one:
/// the offer's approval then stays until a step reads the board.
fn keep_parts_approved(env: &Env, wallet_file: &Path, offer: i64, approved: Option<Option<String>>) -> bool {
    let Some(password) = approved else { return true };
    let Ok(mine) = fetch_mine(env.market) else { return false };
    let held = mine.as_array().into_iter().flatten().map(|item| &item["offer"]).filter(|part| part["parent"].as_i64() == Some(offer) && part["state"] == "held");
    held.filter_map(|part| Some((part["id"].as_i64()?, part["orn"].as_u64()?)))
        .filter(|(id, orn)| approval::approved(env.dir, *id, *orn, wallet_file).is_none())
        .all(|(id, orn)| approval::approve(env.dir, id, orn, wallet_file, password.as_deref()).is_ok())
}

/// Makes this wallet's open SOL sell orders at one price, paid to one
/// address, one order: the newer ones go into the oldest.
fn merge_own_sales(env: &Env, owner: &str, wallet_file: &Path, lists: &mut Lists, mine: &Value) -> bool {
    let mut groups: Vec<String> = mine.as_array().into_iter().flatten().filter_map(|i| Some(i["payout"].as_str()?.to_string())).collect();
    groups.sort();
    groups.dedup();
    let mut merged = false;
    for payout in groups {
        let mut sales = own_sales(mine, owner, &payout);
        while let Some((into, into_orn, into_lamports)) = sales.first().copied() {
            sales.remove(0);
            let (same, rest): (Vec<_>, Vec<_>) = sales.into_iter().partition(|&(_, o, l)| same_price(into_orn, into_lamports, o, l));
            sales = rest;
            let mut total = into_orn;
            let password = approval::approved(env.dir, into, into_orn, wallet_file);
            for (from, from_orn, _) in same {
                // Approved offers go into approved ones only, as in 1.x.
                if password.is_some() != approval::approved(env.dir, from, from_orn, wallet_file).is_some() {
                    continue;
                }
                let Ok(grown) = env.market.board_post(&format!("swaps/{into}/merge"), json!({ "from": from })) else { continue };
                merged = true;
                total = grown["offer"]["orn"].as_u64().unwrap_or(total + from_orn);
                if let Some(found) = &password {
                    let _ = approval::approve(env.dir, into, total, wallet_file, found.as_deref());
                }
                approval::forget(env.dir, from, Some(wallet_file));
                lists.links.links.retain(|l| !(l.offer == from && l.owner == owner && l.swap.is_none()));
            }
        }
    }
    merged
}

/// Whether a lock failed because the wallet no longer holds its ORN, as the
/// wallet (`send.rs`) or a validator says it.
fn short_of_orn(problem: Option<&String>) -> bool {
    problem.is_some_and(|p| crate::send::short_of_funds(p))
}

/// The accounts `owner`'s sell orders lock their ORN to, and the orders that
/// locked ORN for one buyer. The files are only ever replaced whole, so this
/// reads them without the lock a step may hold for long.
pub fn trades(dir: &Path, owner: &str) -> crate::activity::Trades {
    let Ok(lists) = Lists::load(dir) else { return Default::default() };
    let sales = lists.links.links.iter().filter(|l| l.owner == owner).filter_map(|l| Some(l.sale.as_ref()?.agent.clone()));
    let followed = lists.links.orders.iter().filter(|o| o.owner == owner).map(|o| o.agent.clone());
    let sold = lists.kept.iter().filter(|k| k.swap.role == Role::Seller).filter_map(|k| k.swap.lock.as_ref()).filter(|lock| lock.from.to_string() == owner);
    crate::activity::Trades { agents: sales.chain(followed).filter(|agent| !agent.is_empty()).collect(), sold: sold.map(|lock| format!("{owner}/{}", lock.seq)).collect() }
}

/// When `owner` placed the sell orders kept here, by the account each locks
/// its ORN to. Read like `trades`, without the lock.
pub fn placed(dir: &Path, owner: &str) -> std::collections::BTreeMap<String, u64> {
    let Ok(lists) = Lists::load(dir) else { return Default::default() };
    let mut placed = std::collections::BTreeMap::new();
    for link in lists.links.links.iter().filter(|l| l.owner == owner && l.created > 0) {
        let Some(sale) = link.sale.as_ref().filter(|sale| !sale.agent.is_empty()) else { continue };
        // A new price, or a part nobody paid for, is a later offer of the same order.
        let first = placed.entry(sale.agent.clone()).or_insert(link.created);
        *first = link.created.min(*first);
    }
    placed
}

/// ORN of `owner`'s cancelled sell orders that are still on their way back.
pub fn orn_coming(dir: &Path, owner: &str, network: &orien_net::client::Selling, fees: &orien_ledger::Fees) -> u64 {
    with_lists(dir, |lists| Ok(lists.links.links.iter().filter(|l| l.owner == owner && !l.finished).map(|l| sales::coming(l, network, fees)).sum())).unwrap_or(0)
}

/// Where each of `owner`'s locked offers kept here stands (`sales::stage_of`).
pub fn stages(dir: &Path, owner: &str) -> std::collections::BTreeMap<i64, &'static str> {
    with_lists(dir, |lists| Ok(lists.links.links.iter().filter(|l| l.owner == owner).filter_map(|l| Some((l.offer, sales::stage_of(l)?))).collect())).unwrap_or_default()
}

/// The steps of locked offers alone, for a wallet not signed in to the
/// Market: ORN on their way back come back without it.
pub fn step_sales(env: &Env, orien: &dyn Sells, owner: &str, wallet_file: &Path, opener: Option<&Opener<'_>>) -> Vec<View> {
    sales::tend(env, orien, owner, wallet_file, &Value::Null, false, &mut Grants::new(opener));
    with_lists(env.dir, |lists| Ok(sales::views(env.cluster, owner, lists, &Value::Null))).unwrap_or_default()
}

/// Asks the board to make this device the runner of a taken offer, if no
/// other device is.
fn runs(env: &Env, id: i64, device: &str) -> bool {
    env.market.board_post(&format!("swaps/{id}/run"), json!({ "device": device })).is_ok_and(|a| a["run"].as_bool() == Some(true))
}

/// Moves this wallet's board offers along, as 1.x's `drive_sol` did, with
/// `mine`, the board's list. Starting a seller's swap needs `approved`.
fn drive(env: &Env, orien: &dyn Orien, owner: &str, wallet_file: &Path, lists: &mut Lists, mine: &Value, approved: Option<&Approved>, grants: &mut Grants<'_, '_>) -> Result<()> {
    let device = device(&mut lists.links)?;
    adopt_pending(env, owner, lists, mine);
    for item in mine.as_array().into_iter().flatten() {
        if item["offer"]["coin"].as_str() != Some("sol") {
            continue;
        }
        let Some(id) = item["offer"]["id"].as_i64() else { continue };
        // Its ORN are locked already: the Market sells it (`sales::tend`),
        // and locking for a buyer here would take them twice.
        if item["selling"].as_bool() == Some(true) && sales::sells_locked(&lists.links.links, owner, item) {
            continue;
        }
        let state = item["offer"]["state"].as_str().unwrap_or_default();
        // Posted elsewhere (the website, 1.x) from this wallet: this app can run it.
        if state == "held"
            && item["selling"].as_bool() == Some(true)
            && item["wallet"].as_str() == Some(owner)
            && !lists.links.links.iter().any(|l| l.offer == id && l.owner == owner)
            && let Some(payout) = item["payout"].as_str()
            && solana::address(payout).is_ok()
        {
            add_link(
                lists,
                Link {
                    offer: id,
                    selling: true,
                    address: payout.into(),
                    owner: owner.into(),
                    cluster: env.cluster.into(),
                    wallet: wallet_file.to_path_buf(),
                    swap: None,
                    finished: false,
                    taken: None,
                    orn: item["offer"]["orn"].as_u64().unwrap_or(0),
                    lamports: item["offer"]["lamports"].as_u64().unwrap_or(0),
                    to_pay: 0,
                    created: item["offer"]["created"].as_u64().unwrap_or_else(now),
                    auto: Default::default(),
                    pending: false,
                    cancelled: None,
                    agreed: None,
                    unagreed: false,
                    listed: false,
                    sale: None,
                    extra: Default::default(),
                },
            );
        }
        let Some(li) = lists.links.links.iter().position(|l| l.offer == id && l.owner == owner && l.cluster == env.cluster) else { continue };
        if item["finished"].as_bool() == Some(true) {
            lists.links.links[li].finished = true;
        }
        let selling = lists.links.links[li].selling;
        let swap_id = lists.links.links[li].swap.clone();
        // Buyer: not what was agreed. Never paid: given back while the seller
        // hasn't started, else left to run out.
        if !selling && swap_id.is_none() && !lists.links.links[li].finished && matches!(state, "held" | "swapping") {
            let link = &mut lists.links.links[li];
            if link.may_pay(item["offer"]["orn"].as_u64().unwrap_or(0), item["offer"]["lamports"].as_u64().unwrap_or(u64::MAX)).is_err() {
                link.unagreed = true;
                link.to_pay = 0;
                if state == "held" {
                    let _ = env.market.board_post(&format!("swaps/{id}/release"), json!({}));
                }
                continue;
            }
        }
        let mut ki = swap_id.as_ref().and_then(|s| lists.kept.iter().position(|k| &k.id == s));
        // Seller: the buyer this swap was started for is gone (their take
        // lapsed and the offer went back on the board).
        if selling
            && let Some(index) = ki
            && matches!(lists.kept[index].swap.stage, SolStage::Preparing | SolStage::WaitingForReply)
            && item["offer_code"].is_null()
        {
            let taker = item["taker_wallet"].as_str().unwrap_or_default();
            let same_buyer = lists.kept[index].swap.buyer.to_string() == taker;
            // Whether this swap's ORN may be locked already: recorded, or
            // signed and not final, or something waiting at its number (a
            // lock whose answer was lost). Then it is never dropped (the
            // board may also have been read before the take): it goes on,
            // and ends by itself if the buyer has really gone.
            let swap = &lists.kept[index].swap;
            let at = LockRef { from: orien.me(), seq: swap.lock_from };
            let maybe_locked = swap.lock.is_some()
                || orien.pending_lock() == Some((swap.lock_from, swap.hash))
                || orien.still_waiting(&at).map_or(true, |w| w != Some(false));
            if state == "open" && !maybe_locked {
                let gone = lists.kept[index].id.clone();
                lists.kept.retain(|k| k.id != gone);
                lists.links.links[li].swap = None;
                ki = None;
            } else if state == "held" && !same_buyer {
                let why = if maybe_locked { "the buyer didn't go on; your ORN come back when the lock ends" } else { "the buyer didn't go on; none of your ORN were locked" };
                lists.kept[index].swap.stage = SolStage::Cancelled { why: why.into() };
                lists.links.links[li].swap = None;
                ki = None;
            }
        }
        let orn = item["offer"]["orn"].as_u64().unwrap_or(0);
        let address = lists.links.links[li].address.clone();
        let result: Result<()> = match (selling, ki) {
            // Seller: someone took the offer. Starting the swap makes its
            // secret from the wallet, so it waits for the person's approval.
            (true, None) if state == "held" => {
                // Approved by the person now, or when the offer was posted.
                let stored = if approved.is_none() { approval_for(env.dir, id, item, orn, wallet_file) } else { None };
                if (approved.is_some() || stored.is_some()) && runs(env, id, &device) {
                    let granted = match &stored {
                        Some(password) => grants.get(password),
                        None => None,
                    };
                    let grant: Option<(&dyn Orien, &(dyn Fn(u32) -> [u8; 32] + Sync), [u8; 32])> = match (approved, granted) {
                        (Some(ok), _) => Some((orien, ok.order_key, ok.fee_secret)),
                        (None, Some(g)) => Some((g.orien.as_ref(), g.order_key.as_ref(), g.fee_secret)),
                        _ => None,
                    };
                    match grant {
                        Some((signer, order_key, fee_secret)) => {
                            let lamports = item["offer"]["lamports"].as_u64().unwrap_or(0);
                            let buyer = item["taker_wallet"].as_str().unwrap_or_default();
                            let started = signer.next_seq().map_err(|e| e.to_string()).and_then(|seq| {
                                let (index, salt) = allocate_sale(env.dir, owner, env.cluster, lists, seq, Some(id))?;
                                let mut kept = make_sale(signer, env.cluster, buyer, orn, lamports, &address, &fee_secret, sale_secret(order_key(index), &salt))?;
                                // Never a secret any swap here has had.
                                if lists.kept.iter().any(|k| k.swap.hash == kept.swap.hash) {
                                    return Err("This sale's secret was used before; it will start again with a new one.".to_string());
                                }
                                // Another sale of this wallet started and not locked
                                // yet holds its number: this one takes the next.
                                if let Some(held) = lists
                                    .kept
                                    .iter()
                                    .filter(|k| k.owner.as_deref() == Some(owner) && k.swap.role == Role::Seller && k.swap.stage == SolStage::Preparing && k.swap.lock.is_none())
                                    .map(|k| k.swap.lock_from)
                                    .max()
                                    && kept.swap.lock_from <= held
                                {
                                    kept.swap.lock_from = held + 1;
                                }
                                kept.board = Some(id);
                                kept.owner = Some(owner.into());
                                kept.wallet = Some(wallet_file.to_path_buf());
                                kept.key_index = Some(index);
                                Ok(kept)
                            });
                            started.map(|kept| {
                                lists.links.links[li].swap = Some(kept.id.clone());
                                lists.kept.push(kept);
                            })
                        }
                        None => Err("This wallet could not be opened with the approval kept for this offer. Approve it again.".to_string()),
                    }
                } else {
                    Ok(())
                }
            }
            // Seller: the wallet no longer holds the ORN to lock. Nothing is
            // locked and nothing was paid: the offer comes down.
            (true, Some(index)) if state == "held" && item["offer_code"].is_null() && short_of_orn(lists.kept[index].problem.as_ref()) => {
                if env.market.board_post(&format!("swaps/{id}/close"), json!({ "short": true })).is_ok() {
                    approval::forget(env.dir, id, Some(wallet_file));
                    lists.links.links[li].finished = true;
                    lists.links.links[li].cancelled = Some((now(), false));
                    let gone = lists.kept[index].id.clone();
                    lists.links.links[li].swap = None;
                    lists.kept.retain(|k| k.id != gone);
                }
                Ok(())
            }
            // Seller: the ORN are locked; pass the offer code on.
            (true, Some(index)) if state == "held" && item["offer_code"].is_null() => match lists.kept[index].offer.clone() {
                Some(code) => env.market.board_post(&format!("swaps/{id}/offer"), json!({ "code": code, "device": device })).map(|_| ()),
                None => Ok(()),
            },
            // Seller: the buyer replied; take it up.
            (true, Some(index)) if lists.kept[index].swap.stage == SolStage::WaitingForReply => match item["reply_code"].as_str() {
                Some(reply) => SolReply::read(reply.trim()).map_err(|e| e.to_string()).and_then(|r| lists.kept[index].swap.accept(&r).map_err(|e| e.to_string())),
                None => Ok(()),
            },
            // Buyer: the seller's ORN are locked; check them and reply at
            // once. Paying is the buyer's to do, from their own wallet.
            // A take the person cancelled never becomes a swap.
            (false, None) if state == "swapping" && !lists.links.links[li].finished => match (item["offer_code"].as_str(), lists.links.links[li].taken.clone()) {
                (Some(code), Some(taken)) => make_purchase(orien, env.sol, env.cluster, code, &address, &taken).map(|mut kept| {
                    let link = &mut lists.links.links[li];
                    // The seller's own code, held to what was agreed as well.
                    if link.may_pay(kept.swap.orn, kept.swap.lamports).is_err() {
                        link.unagreed = true;
                        link.to_pay = 0;
                        return;
                    }
                    kept.board = Some(id);
                    kept.owner = Some(owner.into());
                    kept.wallet = Some(wallet_file.to_path_buf());
                    link.swap = Some(kept.id.clone());
                    lists.kept.push(kept);
                }),
                _ => Ok(()),
            },
            (false, Some(index)) if state == "swapping" && item["reply_code"].is_null() => match lists.kept[index].reply.clone() {
                Some(code) => env.market.board_post(&format!("swaps/{id}/reply"), json!({ "code": code })).map(|_| ()),
                None => Ok(()),
            },
            _ => Ok(()),
        };
        if let Err(error) = result {
            let index = lists.links.links[li].swap.as_ref().and_then(|s| lists.kept.iter().position(|k| &k.id == s));
            match index {
                Some(index) => lists.kept[index].problem = Some(error),
                None => {
                    eprintln!("swap board SOL offer {id}: {error}");
                    START_PROBLEMS.lock().unwrap_or_else(|e| e.into_inner()).insert(id, error);
                }
            }
        } else if lists.links.links[li].swap.is_some() {
            START_PROBLEMS.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        }
        // Either side, at the end.
        if let Some(index) = lists.links.links[li].swap.as_ref().and_then(|s| lists.kept.iter().position(|k| &k.id == s))
            && !lists.links.links[li].finished
            && state == "swapping"
        {
            let done = match &lists.kept[index].swap.stage {
                SolStage::Done => Some(true),
                SolStage::Cancelled { .. } => Some(false),
                _ => None,
            };
            if let Some(done) = done
                && env.market.board_post(&format!("swaps/{id}/finish"), json!({ "done": done })).is_ok()
            {
                lists.links.links[li].finished = true;
            }
        }
        if matches!(state, "done" | "cancelled") && lists.links.links[li].swap.is_some() {
            lists.links.links[li].finished = true;
        }
    }
    // A taken offer that came to nothing (the hold lapsed, or it was closed)
    // never made a swap: whatever the buyer sent to its one-time address goes back.
    let kept: Vec<String> = lists.kept.iter().map(|k| k.id.clone()).collect();
    for link in lists.links.links.iter_mut().filter(|l| l.owner == owner && l.cluster == env.cluster && !l.selling && !l.swap.as_ref().is_some_and(|s| kept.contains(s)) && !l.finished) {
        let ongoing = mine
            .as_array()
            .into_iter()
            .flatten()
            .any(|i| i["offer"]["id"].as_i64() == Some(link.offer) && matches!(i["offer"]["state"].as_str(), Some("held" | "swapping")));
        if ongoing || now().saturating_sub(link.created) < 120 || !mine.is_array() {
            continue;
        }
        let Some(taken) = &link.taken else { continue };
        let (Ok(from), Ok(to)) = (key_from_hex(&taken.one_time), solana::address(&link.address)) else { continue };
        // SOL still in the swap's lock comes back first (`reclaim_locks`): not done yet.
        if key_from_hex(&taken.lock).ok().is_some_and(|k| env.sol.lock(&k.pubkey()).ok().flatten().is_some()) {
            continue;
        }
        match send_back(env.sol, &from, &to) {
            Ok(None) => link.finished = true,
            Ok(Some(_)) | Err(_) => {}
        }
    }
    Ok(())
}

/// Stops this wallet's buys whose swap isn't what was agreed, before anything
/// is paid or locked for them: what reached their one-time address comes back.
fn stop_unagreed(env: &Env, owner: &str, lists: &mut Lists) {
    for link in lists.links.links.iter_mut().filter(|l| l.owner == owner && l.cluster == env.cluster && !l.selling) {
        let Some(kept) = link.swap.as_ref().and_then(|s| lists.kept.iter_mut().find(|k| &k.id == s)) else { continue };
        if kept.swap.role == Role::Buyer && kept.swap.stage == SolStage::WaitingForPayment && link.may_pay(kept.swap.orn, kept.swap.lamports).is_err() {
            link.unagreed = true;
            link.to_pay = 0;
            kept.swap.stage = SolStage::Cancelled { why: "the price changed; nothing was bought".into() };
        }
    }
}

/// Pays each taken offer still on the board from the wallet's own Solana
/// balance, with the approval given now or when it was taken.
fn pay_takes(env: &Env, owner: &str, lists: &mut Lists, mine: &Value, approved: Option<&Approved>, grants: &mut Grants<'_, '_>) {
    // As in 1.x: paid only once the seller's ORN are locked and checked,
    // which is when the take has a swap waiting for its payment. Until then
    // nothing is paid, and the take can still be cancelled.
    let ready: Vec<(String, u64)> = lists
        .kept
        .iter()
        .filter(|k| k.swap.role == Role::Buyer && k.swap.stage == SolStage::WaitingForPayment)
        // The most the swap can ask for (the seller's fee key's top-up can
        // grow before the lock): paying less would leave it waiting.
        // What isn't used comes back to the buyer.
        .map(|k| (k.id.clone(), estimate_to_pay(env.sol, k.swap.lamports).map_or(k.swap.to_pay, |worst| worst.max(k.swap.to_pay))))
        .collect();
    for link in lists.links.links.iter_mut().filter(|l| l.owner == owner && l.cluster == env.cluster && !l.selling && !l.finished && !l.unagreed && l.taken.is_some()) {
        let Some(&(_, to_pay)) = link.swap.as_ref().and_then(|s| ready.iter().find(|(id, _)| id == s)) else { continue };
        let on_board = mine.as_array().into_iter().flatten().any(|i| i["offer"]["id"].as_i64() == Some(link.offer) && i["offer"]["state"].as_str() == Some("swapping"));
        if !on_board {
            continue;
        }
        // The swap's own amount (at most what it can ask for), checked against the seller's lock.
        link.to_pay = to_pay;
        let secret = match approved {
            Some(ok) => Some(ok.own_secret),
            None => take_approval(env.dir, link).and_then(|password| grants.get(&password).map(|g| g.own_secret)),
        };
        if let Some(secret) = secret
            && let Err(error) = auto_pay(env.sol, &secret, link)
        {
            eprintln!("swap board SOL offer {}: {error}", link.offer);
        }
    }
}

/// The offer a taken part came from, if it is a part.
pub fn parent_of(link: &Link) -> Option<i64> {
    link.extra.get("parent").and_then(|p| p.as_i64())
}

/// What unlocks the wallet to pay `link`, a take: its own approval, or
/// the one given for the offer it was taken from (before taking).
fn take_approval(dir: &Path, link: &Link) -> Option<Option<String>> {
    approval::approved(dir, link.offer, link.orn, &link.wallet).or_else(|| parent_of(link).and_then(|p| approval::approved(dir, p, link.orn, &link.wallet)))
}

/// Sell offers of this wallet's from before ORN were locked that the Market
/// took down by itself: their ORN were spent, or locked for another order.
/// Only on its own word, as its list has only the latest and only one
/// account's. They are shown as cancelled for a day.
fn taken_down(env: &Env, owner: &str, mine: &Value) {
    let Some(items) = mine.as_array() else { return };
    let listed = |offer: i64| items.iter().any(|i| i["offer"]["id"].as_i64() == Some(offer));
    let gone = with_lists(env.dir, |lists| {
        let mut gone = Vec::new();
        for link in lists.links.links.iter_mut().filter(|l| l.selling && l.owner == owner && l.cluster == env.cluster && l.sale.is_none() && l.swap.is_none() && !l.finished) {
            if listed(link.offer) {
                link.listed = true;
            } else if link.listed {
                gone.push(link.offer);
            }
        }
        Ok(gone)
    })
    .unwrap_or_default();
    for offer in gone {
        if !once_a_minute(&format!("gone-{}-{offer}", env.dir.display())) {
            continue;
        }
        let Ok(said) = env.market.board_get(&format!("swaps/history/orders?of=sell-{offer}")) else { continue };
        let state = said["orders"].as_array().into_iter().flatten().find(|o| o["id"].as_i64() == Some(offer)).and_then(|o| o["state"].as_str());
        let cancelled = match state {
            Some("withdrawn") => Some((now(), false)),
            // Sold, or joined with another: nothing of it is left to show.
            Some("filled" | "refunded" | "joined") => None,
            _ => continue,
        };
        let _ = with_lists(env.dir, |lists| {
            if let Some(link) = lists.links.links.iter_mut().find(|l| l.offer == offer && l.owner == owner && l.selling && l.swap.is_none() && !l.finished) {
                (link.finished, link.cancelled) = (true, cancelled);
            }
            Ok(())
        });
    }
}

/// What a step made of the offers.
pub struct Stepped {
    pub views: Vec<View>,
    /// Why the board could not be asked, if so.
    pub board_problem: Option<String>,
}

/// Moves this wallet's sell offers and SOL swaps along. Checks the board
/// and Solana and acts; signs on Orien only with `orien` allowed to, which
/// only a command the person approved gives. Returns what the Orders list shows.
pub fn step(env: &Env, orien: &dyn Sells, owner: &str, wallet_file: &Path, approved: Option<&Approved>, opener: Option<&Opener<'_>>) -> Result<Stepped> {
    // Approvals given after this (a take or post while the step runs) are
    // not in what it reads, and never trimmed by it.
    let since = approval::mark();
    let board = fetch_mine(env.market);
    let board_problem = board.as_ref().err().cloned();
    let mine = board.unwrap_or(Value::Null);
    let mut grants = Grants::new(opener);
    // Offers whose ORN are locked, also while the Market can't be read: the
    // wallet can bring them back without it.
    sales::tend(env, orien, owner, wallet_file, &mine, approved.is_some(), &mut grants);
    taken_down(env, owner, &mine);
    let views = with_lists(env.dir, |lists| {
        if mine.is_array() {
            if merge_own_sales(env, owner, wallet_file, lists, &mine) {
                // The merged offers are gone from the board; the next step reads it again.
            }
            // Its fee, when the swap's address can't pay it: from the
            // wallet's own Solana balance, opened only if needed.
            let mut payer = || match approved {
                Some(ok) => Some(ok.own_secret),
                None => approval::any_for(env.dir, wallet_file).and_then(|password| grants.get(&password).map(|g| g.own_secret)),
            };
            reclaim_locks(env, owner, lists, &mut payer);
            drive(env, orien, owner, wallet_file, lists, &mine, approved, &mut grants)?;
        }
        // Looked at again right before anything is paid or locked.
        stop_unagreed(env, owner, lists);
        if mine.is_array() {
            pay_takes(env, owner, lists, &mine, approved, &mut grants);
        }
        for index in 0..lists.kept.len() {
            let kept = &mut lists.kept[index];
            if kept.swap.finished() || !kept.belongs_to(owner, wallet_file) || kept.swap.cluster != env.cluster {
                continue;
            }
            // Approved when posted or taken: the stored approval signs this step.
            let stored = if approved.is_none() && needs_signing(kept) { kept.board.and_then(|b| approval::approved(env.dir, b, kept.swap.orn, wallet_file)) } else { None };
            match stored.and_then(|password| grants.get(&password)) {
                Some(granted) => advance(granted.orien.as_ref(), env.sol, kept),
                None => advance(orien, env.sol, kept),
            }
        }
        // An offer that ended keeps no approval, and nothing else does
        // either (1.x's `keep_only`): only offers and swaps still going, of
        // any wallet here, and buy orders still being paid. Only after the
        // board was read, so a failed read never wipes them.
        // Nor while a list has entries this build can't read (or can't be
        // read at all): their approvals would be wiped as if they'd ended.
        let orders = super::read_entries::<super::KeptOrder>(&super::file(env.dir)).ok().filter(|(_, unknown)| unknown.is_empty()).map(|(known, _)| known);
        let whole = lists.unknown.0.is_empty() && lists.unknown.1.is_empty();
        if let (true, Some(orders), true) = (mine.is_array(), orders, whole) {
            let mut live: Vec<i64> = lists.links.links.iter().filter(|l| !l.finished).map(|l| l.offer).collect();
            // A part still running keeps the approval of the offer it came
            // from, which pays it while its own isn't kept.
            live.extend(lists.links.links.iter().filter(|l| !l.finished).filter_map(parent_of));
            // Every offer of this wallet's still on the board, as 1.x kept
            // them: one posted before this app (or elsewhere) has no link
            // until it is taken, and wiping its approval left each part
            // taken from it waiting for the person.
            live.extend(
                mine.as_array()
                    .into_iter()
                    .flatten()
                    .filter(|i| matches!(i["offer"]["state"].as_str(), Some("open" | "held" | "swapping")))
                    .filter_map(|i| i["offer"]["id"].as_i64()),
            );
            live.extend(lists.kept.iter().filter(|k| !k.swap.finished()).filter_map(|k| k.board));
            live.extend(
                orders
                    .iter()
                    .filter(|o| !o.finished())
                    .flat_map(|o| match o.role {
                        // Its approval as kept now, and as kept before exchange.16.
                        OrderRole::Buyer => o.key_index.map_or(vec![], |i| {
                            o.wallet.as_deref().map(|w| super::order_approval(i, w)).into_iter().chain([-1 - i64::from(i)]).collect()
                        }),
                        OrderRole::Seller => vec![super::sale_approval(&o.id)],
                    }),
            );
            approval::keep_only_since(env.dir, &live, since);
        }
        let items = mine.as_array().cloned().unwrap_or_default();
        let approved_offers: Vec<i64> = lists
            .links
            .links
            .iter()
            .filter(|l| l.selling && l.owner == owner && l.swap.is_none() && l.sale.is_none() && !l.finished)
            .filter(|l| {
                let item = items.iter().find(|i| i["offer"]["id"].as_i64() == Some(l.offer));
                let orn = item.and_then(|i| i["offer"]["orn"].as_u64()).unwrap_or(l.orn);
                approval::approved(env.dir, l.offer, orn, wallet_file).is_some()
                    || item.and_then(|i| i["offer"]["parent"].as_i64()).is_some_and(|p| approval::approved(env.dir, p, orn, wallet_file).is_some())
            })
            .map(|l| l.offer)
            .chain(own_open(&items, owner).filter(|(id, orn)| approval::approved(env.dir, *id, *orn, wallet_file).is_some()).map(|(id, _)| id))
            // Takes this wallet can pay by itself.
            .chain(lists.links.links.iter().filter(|l| !l.selling && l.owner == owner && !l.finished && !l.unagreed && l.taken.is_some() && take_approval(env.dir, l).is_some()).map(|l| l.offer))
            .collect();
        // Said once the lists are let go: the Market may be slow to answer.
        let ready = device(&mut lists.links).ok().map(|device| (device, items.clone(), approved_offers.clone()));
        Ok((views(env.cluster, owner, wallet_file, lists, &mine, &approved_offers), ready))
    })?;
    let (views, ready) = views;
    if let Some((device, items, approved)) = ready {
        tell_ready(env, &items, owner, &approved, &device);
    }
    Ok(Stepped { views, board_problem })
}

// ---- What the window sees --------------------------------------------------------------

/// A swap, as `exchange::View`: `kind` "offer". Stage names are 1.x's.
pub fn view(kept: &Kept) -> View {
    let swap = &kept.swap;
    let sol = show_sol(swap.lamports);
    let (stage, status) = match (&swap.role, &swap.stage) {
        (Role::Seller, SolStage::Preparing) => ("locking", "Locking your ORN for the buyer.".to_string()),
        (Role::Seller, SolStage::WaitingForReply) => ("reply", "Accepted: your ORN are locked for the buyer. Waiting for them to pay.".to_string()),
        (Role::Seller, SolStage::WaitingForSol) => ("paying", "The buyer is paying. This app takes the SOL as soon as it's locked, usually within a minute.".to_string()),
        (Role::Seller, SolStage::Claiming) => ("claiming", format!("Paid: {sol} SOL is on its way to your SOL address.")),
        (Role::Seller, SolStage::Done) => ("done", format!("Done: {sol} SOL is in your SOL wallet.")),
        (Role::Buyer, SolStage::WaitingForPayment) => ("pay", format!("The seller accepted. Send exactly {} SOL from your SOL wallet to the address below. This app sees it by itself.", show_sol(swap.to_pay))),
        (Role::Buyer, SolStage::Locking) => ("locking", "Payment received. Locking it for the swap.".to_string()),
        (Role::Buyer, SolStage::WaitingForSecret) => ("confirming", "Your SOL is locked for the seller. Their wallet takes it and your ORN arrive, usually within a minute.".to_string()),
        (Role::Buyer, SolStage::ClaimingOrn) => ("claim", "The seller took the SOL. Claiming your ORN.".to_string()),
        (Role::Buyer, SolStage::Refunding) => ("refunding", "The seller didn't take the SOL in time. Sending it back to your SOL wallet.".to_string()),
        (Role::Buyer, SolStage::Done) if swap.orn_claimed => ("done", "Done: the ORN are in your wallet, and anything left over went back to your SOL wallet.".to_string()),
        (Role::Buyer, SolStage::Done) => ("done", "Done: your SOL went back to your SOL wallet.".to_string()),
        (_, SolStage::Cancelled { why }) => ("cancelled", format!("Stopped: {why}.")),
        _ => ("locking", String::new()),
    };
    let buyer = swap.role == Role::Buyer;
    let paying = buyer && swap.stage == SolStage::WaitingForPayment;
    let approval = kept.problem.as_deref() == Some(APPROVAL);
    View {
        id: kept.id.clone(),
        role: if buyer { "buy" } else { "sell" },
        stage,
        orn: money::show(swap.orn as i128),
        sol,
        orn_bought: None,
        pay_address: paying.then(|| swap.pay_address().ok()).flatten(),
        pay_amount: paying.then(|| show_sol(swap.to_pay)),
        pay_link: paying.then(|| swap.pay_link().ok()).flatten(),
        arrived: (paying && kept.arrived > 0).then(|| show_sol(kept.arrived)),
        refund: buyer.then(|| swap.refund.clone()),
        payout: (!buyer).then(|| swap.payout.clone()),
        expiry: None,
        created: kept.created,
        cancelled_why: match &swap.stage {
            SolStage::Cancelled { why } => Some(why.clone()),
            _ => None,
        },
        problem: kept.problem.clone().filter(|_| !approval),
        needs_approval: approval,
        can_cancel: false,
        finished: swap.finished() || matches!(swap.stage, SolStage::Done | SolStage::Cancelled { .. }),
        other: None,
        sent_sig: None,
        kind: "offer",
        stage_text: Some(status),
        offer: kept.board,
        server_id: None,
        offline: false,
        from_wallet: false,
        short_by: None,
        parts: Vec::new(),
        locked: false,
        slow: false,
    }
}

fn blank(id: String, role: &'static str, stage: &'static str, orn: u64, lamports: u64, created: u64, text: String) -> View {
    View {
        id,
        role,
        stage,
        orn: money::show(orn as i128),
        sol: show_sol(lamports),
        orn_bought: None,
        pay_address: None,
        pay_amount: None,
        pay_link: None,
        arrived: None,
        refund: None,
        payout: None,
        expiry: None,
        created,
        cancelled_why: None,
        problem: None,
        needs_approval: false,
        can_cancel: false,
        finished: false,
        other: None,
        sent_sig: None,
        kind: "offer",
        stage_text: Some(text),
        offer: None,
        server_id: None,
        offline: false,
        from_wallet: false,
        short_by: None,
        parts: Vec::new(),
        locked: false,
        slow: false,
    }
}

/// The id of an offer that has no swap yet.
pub fn offer_id(offer: i64) -> String {
    format!("offer-{offer}")
}

/// The board's number in an id made by [`offer_id`].
pub fn offer_of(id: &str) -> Option<i64> {
    id.strip_prefix("offer-")?.parse().ok()
}

/// Every offer and SOL swap of this wallet, newest first.
pub fn views(cluster: &str, owner: &str, wallet_file: &Path, lists: &Lists, mine: &Value, approved_offers: &[i64]) -> Vec<View> {
    let mut out: Vec<View> = lists.kept.iter().filter(|k| k.swap.cluster == cluster && k.belongs_to(owner, wallet_file)).map(view).collect();
    let items = mine.as_array().cloned().unwrap_or_default();
    let board = |id: i64| items.iter().find(|i| i["offer"]["id"].as_i64() == Some(id));
    // Offers still on the board with no swap yet.
    let mut seen = Vec::new();
    for link in lists.links.links.iter().filter(|l| l.owner == owner && l.cluster == cluster && l.swap.is_none() && l.sale.is_none() && !l.finished && !l.pending && !l.unagreed) {
        let item = board(link.offer);
        // Its ORN are locked and the Market sells it: shown by `sales::views`.
        // A wallet from before that, on the same folder, keeps it as one that
        // still has to lock.
        if link.selling && item.is_some_and(|i| sales::sells_locked(&lists.links.links, owner, i)) {
            continue;
        }
        let state = item.and_then(|i| i["offer"]["state"].as_str()).unwrap_or_default();
        let orn = item.and_then(|i| i["offer"]["orn"].as_u64()).unwrap_or(link.orn);
        let lamports = item.and_then(|i| i["offer"]["lamports"].as_u64()).unwrap_or(link.lamports);
        let created = item.and_then(|i| i["offer"]["created"].as_u64()).unwrap_or(link.created);
        seen.push(link.offer);
        let mut v = if link.selling {
            match state {
                "open" => {
                    let mut v = blank(offer_id(link.offer), "sell", "open", orn, lamports, created, "On the swap board. A buyer can take it while Orien Wallet is running.".into());
                    v.can_cancel = true;
                    v.payout = Some(link.address.clone());
                    // Its approval gone from this computer (lost, or the
                    // folder copied without it): off the board until it is
                    // given again, and said so, never "on the board".
                    if !approved_offers.contains(&link.offer) {
                        v.needs_approval = true;
                        v.stage_text = Some("Off the swap board until you approve it here, so this wallet locks the ORN by itself when someone takes it.".into());
                    }
                    v.offline = !v.needs_approval && item.is_some_and(|i| i["offer"]["seller_online"].as_bool() == Some(false));
                    if item.is_some_and(|i| i["short_of_orn"].as_bool() == Some(true)) {
                        // From before sell orders locked their ORN, and those
                        // are locked for a newer one: nothing is wrong.
                        let relisted = items.iter().any(|i| i["selling"].as_bool() == Some(true) && i["wallet"].as_str() == Some(owner) && sales::is_locked(i) && i["offer"]["state"] != "closed");
                        if relisted {
                            v.offline = false;
                            v.stage_text = Some("Off the Exchange, because this wallet's ORN are locked for a newer sell order. You can cancel this one.".into());
                        } else {
                            v.problem = Some("This wallet doesn't hold enough ORN for the offer, so it is off the board until it does.".into());
                        }
                    }
                    v
                }
                "held" | "swapping" => {
                    // Approved when posted: the wallet locks the ORN by itself.
                    // Only an offer posted elsewhere (1.x, the website) asks.
                    let approved = approved_offers.contains(&link.offer);
                    let text = if approved { "A buyer took your offer. Locking your ORN for them; nothing to do." } else { "A buyer took your offer. Finish to lock the ORN for them." };
                    let mut v = blank(offer_id(link.offer), "sell", if approved { "locking" } else { "approve" }, orn, lamports, created, text.into());
                    v.needs_approval = !approved;
                    // Why it hasn't started, if it tried and couldn't.
                    v.problem = START_PROBLEMS.lock().unwrap_or_else(|e| e.into_inner()).get(&link.offer).cloned();
                    v.payout = Some(link.address.clone());
                    // Who took it, as 1.x said in its alert.
                    v.other = item.and_then(|i| i["taker_name"].as_str()).filter(|n| !n.is_empty()).map(str::to_string);
                    v
                }
                _ => continue,
            }
        } else {
            match state {
                "held" | "swapping" => {
                    // The wallet pays from its own Solana balance; the text
                    // is set with the other taken offers below.
                    let mut v = blank(offer_id(link.offer), "buy", "waiting", orn, lamports, created, String::new());
                    v.refund = Some(link.address.clone());
                    // Cancellable only while nothing is paid and the seller
                    // hasn't started locking: then nobody is left waiting.
                    v.can_cancel = link.swap.is_none() && link.auto.paid.is_none() && state == "held";
                    v
                }
                _ => continue,
            }
        };
        v.offer = Some(link.offer);
        out.push(v);
    }
    // A take cancelled here, or an offer to sell that the Market took down:
    // shown as Cancelled for a day, so its page and the orders list end on a
    // clear word, not "Cancelling…".
    for link in lists.links.links.iter().filter(|l| l.owner == owner && l.cluster == cluster && l.swap.is_none()) {
        let Some((at, sent_back)) = link.cancelled else { continue };
        if now().saturating_sub(at) > 86_400 {
            continue;
        }
        let text = match (link.selling, sent_back) {
            (true, _) => "Cancelled. It is off the Exchange, and none of its ORN were locked.",
            (false, true) => "Cancelled. Your SOL was sent back to this wallet.",
            (false, false) => "Cancelled. No SOL was paid.",
        };
        let mut v = blank(offer_id(link.offer), if link.selling { "sell" } else { "buy" }, "cancelled", link.orn, link.lamports, link.created, text.into());
        v.finished = true;
        v.offer = Some(link.offer);
        out.push(v);
    }
    // A take that ended with no swap and wasn't cancelled here: its price
    // changed, or the seller's wallet never locked (the Market let the hold
    // lapse, or the offer was closed). Said so for a day, never just gone
    // from the list.
    for link in lists.links.links.iter().filter(|l| {
        l.owner == owner && l.cluster == cluster && !l.selling && l.swap.is_none() && (l.finished || l.unagreed) && !l.pending && l.cancelled.is_none() && l.taken.is_some()
    }) {
        if now().saturating_sub(link.created) > 86_400 {
            continue;
        }
        let text = if link.unagreed {
            "The price changed before anything was paid, so nothing was bought."
        } else {
            "The seller's wallet didn't lock its ORN in time, so this take lapsed and nothing was bought. Any SOL sent for it came back to this wallet."
        };
        let mut v = blank(offer_id(link.offer), "buy", "cancelled", link.orn, link.lamports, link.created, text.into());
        v.finished = true;
        v.offer = Some(link.offer);
        out.push(v);
    }
    // A taken offer: the wallet pays from its own Solana balance. Its
    // words and the pay box say exactly where that stands.
    for v in out.iter_mut().filter(|v| v.role == "buy" && !v.finished) {
        let Some(link) = v.offer.and_then(|o| lists.links.links.iter().find(|l| l.offer == o && l.owner == owner && l.cluster == cluster && l.taken.is_some())) else { continue };
        if !matches!(v.stage, "waiting" | "pay") {
            continue;
        }
        let short = link.auto.short_by > 0;
        v.from_wallet = !short;
        v.short_by = short.then(|| show_sol(link.auto.short_by));
        v.problem = link.auto.failed.clone().or(v.problem.take());
        let seller = if v.stage == "pay" { "The seller's ORN are locked." } else { "Waiting for the seller's wallet to lock their ORN." };
        // Its approval couldn't be kept here: nothing would pay it, so the
        // person is asked (Finish pays it and keeps the approval).
        if link.auto.paid.is_none() && !approved_offers.contains(&link.offer) {
            v.needs_approval = true;
            v.from_wallet = false;
            v.stage_text = Some(format!("{seller} Approve this buy here so this wallet pays for it."));
            continue;
        }
        v.stage_text = Some(if short {
            format!("This wallet's Solana balance is {} SOL short. Add it to this wallet's Solana address and this app pays by itself.", show_sol(link.auto.short_by))
        } else if link.auto.paid.is_some() {
            format!("{seller} Your SOL is paid from this wallet; nothing to do.")
        } else if v.stage == "pay" {
            format!("{seller} Paying from your wallet; nothing to do.")
        } else {
            format!("{seller} Then this wallet pays by itself; nothing to do.")
        });
        // Nothing to send by hand: the box shows what the wallet pays, or,
        // when short, where to add SOL.
        v.pay_amount = Some(show_sol(if short { link.auto.short_by } else { link.to_pay }));
        v.pay_address = short.then(|| link.address.clone());
        v.pay_link = short.then(|| pay_link(&link.address, link.auto.short_by));
        v.arrived = None;
    }
    // Open offers posted from elsewhere (the website, 1.x), from this wallet.
    for item in &items {
        let id = item["offer"]["id"].as_i64().unwrap_or(0);
        if seen.contains(&id)
            || item["selling"].as_bool() != Some(true)
            || item["offer"]["coin"] != "sol"
            || item["offer"]["state"] != "open"
            || item["wallet"].as_str() != Some(owner)
            || sales::sells_locked(&lists.links.links, owner, item)
            || lists.kept.iter().any(|k| k.board == Some(id))
        {
            continue;
        }
        let mut v = blank(
            offer_id(id),
            "sell",
            "open",
            item["offer"]["orn"].as_u64().unwrap_or(0),
            item["offer"]["lamports"].as_u64().unwrap_or(0),
            item["offer"]["created"].as_u64().unwrap_or(0),
            "On the swap board. A buyer can take it while Orien Wallet is running.".into(),
        );
        // Posted before this app or on another computer: never approved
        // here, so a take would wait for the person. Asked now, once.
        if !approved_offers.contains(&id) {
            v.needs_approval = true;
            v.stage_text = Some("Posted before this app or on another computer. Approve it here so this wallet locks the ORN by itself when someone takes it.".into());
        }
        v.can_cancel = true;
        v.offer = Some(id);
        v.payout = item["payout"].as_str().map(str::to_string);
        // Off the board for want of approval, not because the wallet is away.
        v.offline = !v.needs_approval && item["offer"]["seller_online"].as_bool() == Some(false);
        out.push(v);
    }
    out.extend(sales::views(cluster, owner, lists, mine));
    out.sort_by_key(|v| std::cmp::Reverse(v.created));
    out
}

/// This wallet's own offers open on the board that lock their ORN only when
/// taken, with those ORN: the ones an approval is kept for to lock with.
fn own_open<'a>(items: &'a [Value], owner: &'a str) -> impl Iterator<Item = (i64, u64)> + 'a {
    items
        .iter()
        .filter(move |i| i["selling"].as_bool() == Some(true) && i["wallet"].as_str() == Some(owner) && i["offer"]["coin"] == "sol" && i["offer"]["state"] == "open" && !sales::is_locked(i))
        .filter_map(|i| Some((i["offer"]["id"].as_i64()?, i["offer"]["orn"].as_u64()?)))
}

/// Tells the Market, as this device, which of this account's open offers
/// it can lock for by itself, again every minute while it runs. One it
/// can't is off the board while no device of the seller's says it can: a
/// buyer who took it would wait for the person. Those are an offer of this
/// wallet's posted before this app (or on another computer) and never
/// approved here, and any offer of another wallet of the account, which
/// this app doesn't step while that wallet isn't the one open. Offers whose
/// ORN are locked need no device.
fn tell_ready(env: &Env, items: &[Value], owner: &str, approved: &[i64], device: &str) {
    // By device and offer: one data folder is one device (and a test
    // process runs many, each with its own Market numbering offers).
    static TOLD: std::sync::Mutex<std::collections::BTreeMap<(String, i64), (bool, u64)>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
    let open = items.iter().filter(|i| i["selling"].as_bool() == Some(true) && i["offer"]["coin"] == "sol" && i["offer"]["side"] != "buy" && i["offer"]["state"] == "open" && !sales::is_locked(i));
    for item in open {
        let Some(id) = item["offer"]["id"].as_i64() else { continue };
        let ready = item["wallet"].as_str() == Some(owner) && approved.contains(&id);
        let at = now();
        {
            let told = TOLD.lock().unwrap_or_else(|e| e.into_inner());
            if told.get(&(device.to_string(), id)).is_some_and(|&(said, when)| said == ready && at.saturating_sub(when) < 60) {
                continue;
            }
        }
        match env.market.board_post(&format!("swaps/{id}/ready"), json!({ "ready": ready, "device": device })) {
            // Said, or refused by a Market that answered (an older one has
            // no `ready`): asked again in a minute either way. Not reached:
            // asked again at the next step, so a blip never leaves an
            // approved offer off the board.
            Err(e) if e == crate::exchange_cmd::UNREACHED || e == "signed-out" => {}
            _ => {
                TOLD.lock().unwrap_or_else(|e| e.into_inner()).insert((device.to_string(), id), (ready, at));
            }
        }
    }
}

/// Approves `offer`, one of this wallet's open on the board (posted before
/// this app, or on another computer, so never approved here): a part taken
/// from it then starts by itself, as for offers posted here.
pub fn approve_open(env: &Env, owner: &str, wallet_file: &Path, offer: i64, password: Option<&str>) -> Result<()> {
    // A sell order whose ORN are locked, for what is left to sign of it: also
    // while the Market can't be reached.
    let sale = with_lists(env.dir, |lists| {
        Ok(lists.links.links.iter().find(|l| l.offer == offer && l.owner == owner && !l.finished && l.sale.is_some()).map(|l| l.orn))
    })?;
    if let Some(orn) = sale {
        return approval::approve_interactive(env.dir, offer, orn, wallet_file, password);
    }
    let mine = fetch_mine(env.market)?;
    let items = mine.as_array().cloned().unwrap_or_default();
    if let Some((_, orn)) = own_open(&items, owner).find(|(id, _)| *id == offer) {
        approval::approve_interactive(env.dir, offer, orn, wallet_file, password)?;
    }
    // A take of this wallet's whose approval wasn't kept: kept now, so the
    // steps pay it.
    let take = with_lists(env.dir, |lists| {
        Ok(lists.links.links.iter().find(|l| l.offer == offer && l.owner == owner && !l.selling && !l.finished && !l.unagreed && l.taken.is_some()).map(|l| l.orn))
    })?;
    if let Some(orn) = take {
        approval::approve_interactive(env.dir, offer, orn, wallet_file, password)?;
    }
    Ok(())
}

/// The number the order that was ever offer `offer` has on the board now: a
/// new price gives a locked one another.
pub fn now_of(dir: &Path, owner: &str, offer: i64) -> i64 {
    with_lists(dir, |lists| Ok(sales::now_of(&lists.links.orders, owner, offer))).unwrap_or(offer)
}

/// Whether sell order `offer` was placed and isn't on the order book yet: its
/// ORN are still being locked. Only a look, so it never waits for a step.
pub fn going_up(dir: &Path, owner: &str, offer: i64) -> bool {
    let up = |link: &Link| link.offer == offer && link.owner == owner && !link.finished && link.sale.as_ref().is_some_and(|sale| !sale.open && sale.returning.is_none());
    Lists::load(dir).is_ok_and(|lists| lists.links.links.iter().any(up))
}

/// The number the row of the order that is now offer `offer` goes by: its
/// first, so that it stays one row whatever its price.
pub fn row_of(dir: &Path, owner: &str, offer: i64) -> i64 {
    with_lists(dir, |lists| Ok(sales::row_of(&lists.links.orders, owner, offer))).unwrap_or(offer)
}

/// Which board offer an order id of this module is now, whether it is
/// `offer-N` or the swap's own id.
pub fn offer_for(dir: &Path, owner: &str, wallet_file: &Path, id: &str) -> Option<i64> {
    offer_of(id).map(|offer| now_of(dir, owner, offer)).or_else(|| load_kept(dir).into_iter().find(|k| k.id == id && k.belongs_to(owner, wallet_file)).and_then(|k| k.board))
}

#[cfg(test)]
mod tests;
