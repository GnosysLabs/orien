//! Sell orders whose ORN are locked on the Orien network from the moment
//! they are listed, and that fill while the seller's wallet is closed. See
//! docs/locked-sell-orders.md.
//!
//! The seller's wallet locks the ORN in a *sale* on the network, which names
//! an account of this server's as its *agent*, and hands over the sale's 64
//! secrets. For each part someone takes, this server hands that many ORN of
//! the sale to the buyer behind one secret (`Kind::Part`), and then does what
//! the seller's wallet used to do: gives the buyer the offer code, waits until
//! the buyer's SOL are locked for the seller and final, and takes them for the
//! seller with the secret. That shows the secret, so the ORN are the buyer's.
//! It is the wallet's own `SolSwap`, step by step.
//!
//! What keeps it safe, whatever stops in between:
//!
//! - Every order an agent signs is written down before it is sent, one for
//!   each of its numbers, and no other is signed until it is final. After a
//!   crash the same bytes are sent again.
//! - A swap is saved after each step. The SOL can go nowhere but to the
//!   address the seller listed with, and the ORN are claimed for the buyer
//!   only once the seller's SOL are final.
//! - One worker at a time per sale, and one program at a time for all of
//!   them (a lock on a file beside the database).
//! - The secrets and the agents' keys are only ever in the database, sealed
//!   with a key that isn't in it (`key`), never in an answer or a log, and are
//!   wiped when their sale is over.
//!
//! The board never offers more than the network says the sale has left, less
//! the fees its parts may still cost. A buyer who never pays holds their part
//! until its own deadline, some four hours (six for a wallet from before
//! locked sells, which starts to pay later); only once the network shows those
//! ORN back in the sale are they for sale again.

use crate::api::App;
use crate::order_solana::{OrderSolana, not_seen_yet};
use crate::store::{Store, now};
use crate::swaps::SwapOffer;
use crate::wallets::{Clock, Payments};
use anyhow::{Context, Result, anyhow, bail};
use orien_crypto::keytree::KeyTree;
use orien_crypto::{Hash32, Kdf, ots, prf};
use orien_ledger::{AccountId, Fees, Kind, Order, SALE_SECRETS, SPARE_HEIGHT, Signature, SignedOrder};
use orien_net::client::Selling;
use orien_swap::book::Secrets;
use orien_swap::sol::{MIN_LAMPORTS, ORN_EPOCHS, Sol, SolReply, SolStage, SolSwap};
use orien_swap::solana::{self, Landed, Lock, Pubkey};
use orien_swap::swap::{LockRef, LockState, Orien};
use rusqlite::{OptionalExtension, params};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

mod key;
pub use key::SaleKey;
use key::What;

/// The swap rules of a wallet that locks the ORN it lists.
pub const LOCKED_SWAP_VERSION: u32 = 6;
/// While this file is in the data directory, and once the network takes
/// sales, new sell orders must lock their ORN. Those up that didn't stay for
/// a week and are then taken down.
pub const SWITCH: &str = "locked-sells";
/// Who runs a sale's swaps, where a seller's device is named otherwise.
const RUNNER: &str = "orien-market";
/// How long a sale is waited for before its offer goes.
const APPEARS_SECONDS: u64 = 30 * 60;
/// How long after that it is still looked for, to be given back.
const LATE_SECONDS: u64 = 48 * 3600;
/// A sale must still run this long when it is listed.
const LEAST_SECONDS: u64 = 24 * 3600;
/// A sale with fewer epochs left than this is over: a part needs four, and
/// what is left should be back before its time is up.
const LAST_EPOCHS: u64 = 6;
/// A buyer's wallet starts only with this many epochs left on the ORN.
const BUYER_EPOCHS: u64 = 3;
/// How many epochs longer the ORN are held for a wallet from before locked
/// sells: it can start only after the next checkpoint, and then has to be open.
const SLOW_EPOCHS: u64 = 2;
/// How often a sale with nothing under way is read again.
const READ_SECONDS: u64 = 60;
/// How often the sales are gone over.
const ROUND: Duration = Duration::from_secs(2);
/// A reading of the network's clock is used this long. Each round reads it.
const CLOCK_SECONDS: u64 = 20;
/// An order not final this long after it was signed is told to the operator.
const STUCK_SECONDS: u64 = 600;
/// The SOL are looked for every few seconds this long, then less often.
const KEEN_SECONDS: u64 = 900;
/// How many sales with something under way are worked on at once.
const BUSY_AT_ONCE: usize = 64;
/// How many wallets' other sales are read at once.
const QUIET_AT_ONCE: usize = 8;
/// What one account can have asked of the network for it: so many questions
/// at once, and so many a minute.
const ASKS_AT_ONCE: u32 = 2;
const ASKS_A_MINUTE: u32 = 30;
/// Solana unread for longer than this, a buyer's SOL may have come and gone
/// unseen: their lock lasts an hour.
const BLIND_SECONDS: u64 = 30 * 60;
/// The most prices one order can have, each under a number of its own.
const MOST_PRICES: i64 = 1_000;
/// Lamports an order's price can be off by, from splitting it into parts and
/// putting them together again.
const ROUNDING: u64 = 64;
/// How long old sell orders that locked nothing stay up once new ones must.
const OLD_SECONDS: u64 = 7 * 24 * 3600;

pub const NOT_OPEN: &str = "Selling opens soon, when the Orien network has finished updating. Nothing was listed.";
pub const UPDATE: &str = "Sell orders now lock their ORN. Update Orien Wallet, then list again.";
const UNREACHED: &str = "The Orien network can't be reached right now. Try again in a moment.";
const TOO_OFTEN: &str = "That was asked a lot just now. Try again in a moment.";
const NOT_SHOWN: &str = "The locked ORN aren't showing on the Orien network yet. Try again in a moment.";
const BAD_SALE: &str = "The ORN weren't locked as this order needs, so they're coming back. List them again.";
const TAKEN_DOWN: &str = "We took your old sell orders down. Sell orders now lock their ORN; list again in the newest Orien Wallet.";

/// What sellers with old sell orders up are told when new ones must lock:
/// theirs come down at `until`.
fn staying(until: u64) -> String {
    let date = crate::admin::date(until / 86_400);
    let month = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let named = date.get(5..7).and_then(|m| m.parse::<usize>().ok()).and_then(|m| month.get(m.wrapping_sub(1)));
    let day = match (named, date.get(8..).and_then(|d| d.parse::<u32>().ok())) {
        (Some(month), Some(day)) => format!("{month} {day}"),
        _ => date,
    };
    format!(
        "Sell orders now lock their ORN, so they sell while your wallet is closed. Your old sell orders stay up until {day}. To switch, cancel them and list again in the newest Orien Wallet."
    )
}

// ---- The agent's keys ------------------------------------------------------

/// The account that hands out one sale's parts, made for it alone. Its keys
/// come from its seed as a wallet's do, one for each order.
pub struct Agent {
    seed: [u8; 32],
    spares: Hash32,
}

impl Agent {
    pub fn new() -> Result<Agent> {
        let mut seed = [0u8; 32];
        getrandom::fill(&mut seed).map_err(|e| anyhow!("randomness failed: {e}"))?;
        Ok(Agent::from_seed(seed))
    }

    fn from_seed(seed: [u8; 32]) -> Agent {
        Agent { seed, spares: KeyTree::generate(prf(&seed, Kdf::WalletSpare, 0), SPARE_HEIGHT).root() }
    }

    fn key(&self, seq: u64) -> ots::SecretKey {
        ots::SecretKey::from_seed(prf(&self.seed, Kdf::WalletKey, seq))
    }

    pub fn address(&self) -> AccountId {
        orien_ledger::address(&self.key(0).commitment(), &self.spares)
    }

    /// Its order number `seq`. A key signs once: what this gives must be
    /// written down before anyone sees it, and never asked for again.
    fn sign(&self, network: &Hash32, fees: &Fees, kind: Kind, seq: u64, to: AccountId, amount: u64) -> SignedOrder {
        let max_fee = fees.on(&kind, amount);
        let order = Order { kind, from: self.address(), seq, to, amount, max_fee, next_key: self.key(seq + 1).commitment(), spare: self.spares };
        let digest = order.digest(network);
        SignedOrder { signature: Signature::Key(self.key(seq).sign(digest.as_bytes())), order }
    }
}

/// The most ORN that can still be sold from `left` in up to `parts` parts: a
/// tenth of a percent goes in fees, at least the minimum for each part, and
/// one more minimum to give the rest back.
fn sellable(fees: &Fees, left: u64, parts: u64) -> u64 {
    let fits = |orn: u64| {
        let shares = orn as u128 * fees.rate as u128 / 1_000_000;
        orn as u128 + shares + fees.min as u128 * (parts as u128 + 1) <= left as u128
    };
    let Some(room) = left.checked_sub(fees.min.saturating_mul(parts + 1)) else { return 0 };
    let mut orn = (room as u128 * 1_000_000 / (1_000_000 + fees.rate as u128)) as u64;
    while orn > 0 && !fits(orn) {
        orn -= 1;
    }
    while fits(orn + 1) {
        orn += 1;
    }
    orn
}

/// A part's fee: what any payment of that size pays.
fn part_fee(fees: &Fees, orn: u64) -> u64 {
    fees.on(&Kind::Payment, orn)
}

// ---- What is kept ------------------------------------------------------------

/// A sale as the Market keeps it, under the first number of the offer it was
/// listed as.
struct Sale {
    offer: i64,
    /// The seller's account here (0 once it is deleted), and the wallet the
    /// ORN come from.
    seller: i64,
    wallet: AccountId,
    /// Where the SOL go: the address it was listed with, and no other.
    payout: String,
    root: [u8; 32],
    /// None once they are wiped, and while the key they are sealed with is
    /// missing (`shut`).
    secrets: Option<Vec<[u8; 32]>>,
    seed: Option<[u8; 32]>,
    shut: bool,
    agent: AccountId,
    listed: u64,
    /// The order that made it, once seen, and when its time is up.
    seq: Option<u64>,
    until: u64,
    /// As the network last said.
    left: u64,
    used: u64,
    gone: bool,
    /// "locking" (not on the network yet), "open", "closing" (what is left
    /// goes back) or "over".
    state: String,
    /// Why it is closing.
    why: Option<String>,
    /// The agent can sign no more: what is left comes back without it.
    stuck: bool,
    created: u64,
}

/// A part of a sale that someone took.
#[derive(Clone)]
struct Part {
    id: i64,
    /// The offer's row the buyer took: the listing's, or one split from it.
    row: i64,
    orn: u64,
    lamports: u64,
    buyer: String,
    payout: String,
    index: Option<u8>,
    seq: Option<u64>,
    until: u64,
    /// "new" (taken, nothing signed), "sent" (signed), "made" (final: the
    /// swap runs), "lapsed" (the buyer never paid; its ORN come back at its
    /// deadline), "back" (they did), "done" (sold), "dropped" (never made).
    state: String,
    /// The swap, without its secret and its fee key.
    swap: Option<String>,
    updated: u64,
    /// The buyer's SOL were seen locked as agreed.
    paid: bool,
    /// When Solana last surely said whether they were; and whether it was
    /// ever too long before it did.
    looked: Option<u64>,
    blind: bool,
    /// Its buyer's wallet is from before locked sells.
    slow: bool,
}

/// An order signed by a sale's agent and not final yet.
struct Unfinished {
    seq: u64,
    signed: SignedOrder,
    part: Option<i64>,
    /// The epoch it was signed in.
    epoch: u64,
    created: u64,
}

/// The offer's row a part was taken from, as it stands.
struct Row {
    state: String,
    taker: Option<i64>,
    taker_address: Option<String>,
    payout: Option<String>,
    orn: u64,
    lamports: u64,
    offer_code: Option<String>,
    reply_code: Option<String>,
    updated: u64,
}

const PART: &str = "SELECT id, offer, orn, lamports, buyer, payout, idx, seq, until, state, swap, updated, paid IS NOT NULL, looked, blind, slow FROM sell_parts";

fn part_row(r: &rusqlite::Row) -> rusqlite::Result<Part> {
    Ok(Part {
        id: r.get(0)?,
        row: r.get(1)?,
        orn: r.get::<_, i64>(2)? as u64,
        lamports: r.get::<_, i64>(3)? as u64,
        buyer: r.get(4)?,
        payout: r.get(5)?,
        index: r.get(6)?,
        seq: r.get::<_, Option<i64>>(7)?.map(|n| n as u64),
        until: r.get::<_, Option<i64>>(8)?.unwrap_or(0) as u64,
        state: r.get(9)?,
        swap: r.get(10)?,
        updated: r.get(11)?,
        paid: r.get(12)?,
        looked: r.get(13)?,
        blind: r.get(14)?,
        slow: r.get(15)?,
    })
}

fn bytes32(bytes: Vec<u8>) -> Result<[u8; 32]> {
    bytes.try_into().map_err(|_| anyhow!("a saved sale is damaged"))
}

impl Store {
    pub(crate) fn create_sale_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "-- Nothing here goes with an account that is deleted: the keys
             -- must stay until the sale's ORN are back with their owner.
             CREATE TABLE IF NOT EXISTS sell_sales (
                 offer INTEGER PRIMARY KEY,
                 seller INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
                 wallet TEXT NOT NULL,
                 payout TEXT NOT NULL,
                 root BLOB NOT NULL UNIQUE,
                 -- Sealed with the sale key, which is not in here (key.rs), and
                 -- wiped once the sale is over; never in an answer or a log.
                 secrets BLOB,
                 seed BLOB,
                 agent TEXT NOT NULL UNIQUE,
                 listed INTEGER NOT NULL,
                 -- Its price now, as the seller last set it: so many lamports
                 -- for so many ORN.
                 price_orn INTEGER NOT NULL,
                 price_lamports INTEGER NOT NULL,
                 seq INTEGER,
                 until INTEGER,
                 remains INTEGER NOT NULL DEFAULT 0,
                 used INTEGER NOT NULL DEFAULT 0,
                 gone INTEGER NOT NULL DEFAULT 0,
                 state TEXT NOT NULL,
                 why TEXT,
                 stuck INTEGER NOT NULL DEFAULT 0,
                 created INTEGER NOT NULL,
                 updated INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS sell_sales_state ON sell_sales(state);
             CREATE TABLE IF NOT EXISTS sell_parts (
                 id INTEGER PRIMARY KEY,
                 sale INTEGER NOT NULL,
                 offer INTEGER NOT NULL,
                 orn INTEGER NOT NULL,
                 lamports INTEGER NOT NULL,
                 buyer TEXT NOT NULL,
                 -- The buyer's account.
                 taker INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
                 payout TEXT NOT NULL,
                 idx INTEGER,
                 seq INTEGER,
                 until INTEGER,
                 state TEXT NOT NULL,
                 swap TEXT,
                 -- When the buyer's SOL were first seen locked as agreed.
                 paid INTEGER,
                 -- When Solana last surely answered whether they were, and
                 -- whether it was ever too long between two answers to know
                 -- that they never came.
                 looked INTEGER,
                 blind INTEGER NOT NULL DEFAULT 0,
                 -- Taken by a wallet from before locked sells, which starts
                 -- to pay only after the next checkpoint.
                 slow INTEGER NOT NULL DEFAULT 0,
                 created INTEGER NOT NULL,
                 updated INTEGER NOT NULL,
                 UNIQUE (sale, idx)
             );
             CREATE INDEX IF NOT EXISTS sell_parts_sale ON sell_parts(sale, state);
             CREATE INDEX IF NOT EXISTS sell_parts_offer ON sell_parts(offer);
             CREATE INDEX IF NOT EXISTS sell_parts_busy ON sell_parts(sale) WHERE state IN ('new', 'sent', 'made');
             -- Every order an agent signed, kept before it is sent: one for
             -- each of its numbers, ever. final: 0 not yet, 1 final, 2 it
             -- can never be.
             CREATE TABLE IF NOT EXISTS sell_orders (
                 agent TEXT NOT NULL,
                 seq INTEGER NOT NULL,
                 sale INTEGER NOT NULL,
                 part INTEGER,
                 signed BLOB NOT NULL,
                 epoch INTEGER NOT NULL,
                 final INTEGER NOT NULL DEFAULT 0,
                 created INTEGER NOT NULL,
                 PRIMARY KEY (agent, seq)
             );
             CREATE INDEX IF NOT EXISTS sell_orders_sale ON sell_orders(sale, final);
             CREATE INDEX IF NOT EXISTS sell_orders_busy ON sell_orders(sale) WHERE final = 0;
             -- Which key the sales' secrets are sealed with: a mark that tells
             -- it from another, not the key.
             CREATE TABLE IF NOT EXISTS sell_key (id INTEGER PRIMARY KEY CHECK (id = 1), mark BLOB NOT NULL);
             -- When sell orders first had to lock their ORN: kept for good,
             -- so the week the old ones stay up never starts again.
             CREATE TABLE IF NOT EXISTS sell_switch (id INTEGER PRIMARY KEY CHECK (id = 1), started INTEGER NOT NULL);
             -- Sellers told that their old sell orders come down, and that
             -- they did.
             CREATE TABLE IF NOT EXISTS sell_told (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 soon INTEGER,
                 down INTEGER
             );",
        )?;
        Ok(())
    }

    /// Seals and opens the secrets of the sales with this key from now on. An
    /// error when they were sealed with another, which must come back first.
    pub(crate) fn use_sale_key(&mut self, key: SaleKey) -> Result<()> {
        self.db.execute("INSERT OR IGNORE INTO sell_key (id, mark) VALUES (1, ?1)", [&key.mark()[..]])?;
        let mark: Vec<u8> = self.db.query_row("SELECT mark FROM sell_key WHERE id = 1", [], |r| r.get(0))?;
        if mark != key.mark() {
            bail!("the sales were sealed with another sale key than this one");
        }
        self.sale_key = Some(key);
        Ok(())
    }

    /// Whether sales can be taken and go on.
    fn has_sale_key(&self) -> bool {
        self.sale_key.is_some()
    }

    /// The sale the offer in this row sells from: None when its ORN aren't
    /// locked.
    pub(crate) fn sale_of(&self, row: i64) -> Result<Option<i64>> {
        Ok(self.db.query_row("SELECT sale FROM swap_offers WHERE id = ?1", [row], |r| r.get(0)).optional()?.flatten())
    }

    /// Whether this server has a sale with this agent that isn't over: the
    /// number its offer has now. Never None for one that is still going, also
    /// while a buyer holds all of it: a wallet takes None as leave to
    /// withdraw the sale.
    pub(crate) fn sale_by_agent(&self, agent: &str) -> Result<Option<i64>> {
        let sale: Option<i64> = self.db.query_row("SELECT offer FROM sell_sales WHERE agent = ?1 AND state != 'over'", [agent], |r| r.get(0)).optional()?;
        sale.map(|sale| self.number_now(sale)).transpose()
    }

    /// The number a sale's offer has now: the open one's; else the last one
    /// it had, or, when that is over, a part of it that isn't.
    fn number_now(&self, sale: i64) -> Result<i64> {
        let last = self.offer_now(sale)?;
        let live: Option<i64> = self
            .db
            .query_row(
                "SELECT id FROM swap_offers WHERE sale = ?1 AND state IN ('locking', 'open', 'held', 'swapping', 'returning')
                 ORDER BY state = 'open' DESC, id = ?2 DESC, taker IS NULL DESC, id LIMIT 1",
                params![sale, last],
                |r| r.get(0),
            )
            .optional()?;
        Ok(live.unwrap_or(last))
    }

    /// Keeps a new sell order whose ORN are about to be locked: off the
    /// board, until the network shows the sale.
    #[allow(clippy::too_many_arguments)]
    fn post_locked(&self, seller: i64, orn: u64, lamports: u64, payout: &str, wallet: &str, root: &[u8; 32], secrets: &[[u8; 32]], agent: &Agent) -> Result<SwapOffer> {
        let Some(key) = &self.sale_key else { bail!(NOT_OPEN) };
        let address = agent.address();
        let all: Vec<u8> = secrets.iter().flatten().copied().collect();
        let (all, seed) = (key.seal(What::Secrets, &address, &all)?, key.seal(What::Seed, &address, &agent.seed)?);
        let used: bool = self.db.query_row("SELECT EXISTS (SELECT 1 FROM sell_sales WHERE root = ?1)", [&root[..]], |r| r.get(0))?;
        if used {
            bail!("These secrets were used by another order. Try again.");
        }
        // Each is looked for on the network until it comes, also once it is
        // cancelled here.
        let waiting: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM sell_sales WHERE seller = ?1 AND state = 'locking' AND created > ?2",
            params![seller, now().saturating_sub(3_600)],
            |r| r.get(0),
        )?;
        if waiting >= crate::swaps::MAX_OFFERS {
            bail!("Your last {waiting} sell orders are still waiting for their ORN. Try again in an hour.");
        }
        let tx = self.db.unchecked_transaction()?;
        let id = self.insert_offer(seller, "sol", orn, lamports, Some(payout), Some(wallet), "locking")?;
        tx.execute("UPDATE swap_offers SET sale = id, runner = ?2 WHERE id = ?1", params![id, RUNNER])?;
        tx.execute(
            "INSERT INTO sell_sales (offer, seller, wallet, payout, root, secrets, seed, agent, listed, price_orn, price_lamports, state, created, updated)
             SELECT id, seller, wallet, payout, ?2, ?3, ?4, ?5, orn, orn, sats, 'locking', created, created FROM swap_offers WHERE id = ?1",
            params![id, &root[..], all, seed, address.to_string()],
        )?;
        tx.commit()?;
        Ok(self.swap_offer(id)?.expect("just written"))
    }

    fn sale(&self, offer: i64) -> Result<Option<Sale>> {
        type Blobs = (Vec<u8>, Option<Vec<u8>>, Option<Vec<u8>>, String, String);
        let found: Option<(Sale, Blobs)> = self
            .db
            .query_row(
                "SELECT offer, COALESCE(seller, 0), payout, listed, seq, until, remains, used, gone, state, stuck, created, root, secrets, seed, wallet, agent, why
                 FROM sell_sales WHERE offer = ?1",
                [offer],
                |r| {
                    let sale = Sale {
                        offer: r.get(0)?,
                        seller: r.get(1)?,
                        wallet: Hash32([0; 32]),
                        payout: r.get(2)?,
                        root: [0; 32],
                        secrets: None,
                        seed: None,
                        shut: false,
                        agent: Hash32([0; 32]),
                        listed: r.get::<_, i64>(3)? as u64,
                        seq: r.get::<_, Option<i64>>(4)?.map(|n| n as u64),
                        until: r.get::<_, Option<i64>>(5)?.unwrap_or(0) as u64,
                        left: r.get::<_, i64>(6)? as u64,
                        used: r.get::<_, i64>(7)? as u64,
                        gone: r.get(8)?,
                        state: r.get(9)?,
                        stuck: r.get(10)?,
                        created: r.get(11)?,
                        why: r.get(17)?,
                    };
                    Ok((sale, (r.get(12)?, r.get(13)?, r.get(14)?, r.get(15)?, r.get(16)?)))
                },
            )
            .optional()?;
        let Some((mut sale, (root, secrets, seed, wallet, agent))) = found else { return Ok(None) };
        sale.root = bytes32(root)?;
        sale.wallet = wallet.parse().map_err(|_| anyhow!("a saved sale's wallet is damaged"))?;
        sale.agent = agent.parse().map_err(|_| anyhow!("a saved sale's agent is damaged"))?;
        match &self.sale_key {
            Some(key) => {
                let all = secrets.map(|sealed| key.open(What::Secrets, &sale.agent, &sealed)).transpose()?;
                sale.secrets = all
                    .filter(|all| all.len() == SALE_SECRETS * 32)
                    .map(|all| all.chunks(32).map(|one| one.try_into().expect("32 bytes")).collect());
                sale.seed = seed.map(|sealed| key.open(What::Seed, &sale.agent, &sealed).and_then(bytes32)).transpose()?;
            }
            None => sale.shut = seed.is_some(),
        }
        Ok(Some(sale))
    }

    /// Every sale that isn't over.
    fn sales_at_work(&self) -> Result<Vec<i64>> {
        let mut statement = self.db.prepare_cached("SELECT offer FROM sell_sales WHERE state != 'over' ORDER BY offer")?;
        let ids = statement.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(ids)
    }

    /// The sales with something under way: a part just taken, one whose buyer
    /// or seller is owed something, or an order that isn't final. And whether
    /// it is a part just taken.
    fn busy_sales(&self) -> Result<Vec<(i64, bool)>> {
        let mut statement = self.db.prepare_cached(
            "SELECT sale, MAX(new) FROM (SELECT sale, state = 'new' AS new FROM sell_parts WHERE state IN ('new', 'sent', 'made')
                                         UNION ALL SELECT sale, 0 FROM sell_orders WHERE final = 0) GROUP BY sale",
        )?;
        let sales = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(sales)
    }

    /// Every sale that isn't over, with the wallet its ORN come from.
    fn wallets_selling(&self) -> Result<Vec<(i64, String)>> {
        let mut statement = self.db.prepare_cached("SELECT offer, wallet FROM sell_sales WHERE state IN ('locking', 'open', 'closing')")?;
        let sales = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(sales)
    }

    /// How long the sale can be left alone, with nothing under way: not at
    /// all when it is gone or over (None).
    fn rests(&self, id: i64) -> Result<Option<Duration>> {
        let found: Option<(String, u64, u64, bool)> = self
            .db
            .query_row(
                "SELECT s.state, s.created, s.updated, COALESCE(o.state = 'locking', 0) FROM sell_sales s LEFT JOIN swap_offers o ON o.id = s.offer WHERE s.offer = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((state, created, updated, waited)) = found else { return Ok(None) };
        let age = now().saturating_sub(created);
        Ok(match state.as_str() {
            "over" => None,
            // Its seller is locking the ORN now.
            "locking" if waited && age <= 300 => Some(4),
            "locking" if age <= APPEARS_SECONDS => Some(30),
            // Nobody waits for it any more; ORN locked late still come back.
            "locking" if age <= 6 * APPEARS_SECONDS => Some(300),
            "locking" => Some(1_800),
            "closing" if now().saturating_sub(updated) < 120 => Some(10),
            _ => Some(READ_SECONDS),
        }
        .map(Duration::from_secs))
    }

    fn parts_in(&self, sale: i64, state: &str) -> Result<Vec<Part>> {
        let mut statement = self.db.prepare_cached(&format!("{PART} WHERE sale = ?1 AND state = ?2 ORDER BY id"))?;
        let parts = statement.query_map(params![sale, state], part_row)?.collect::<rusqlite::Result<_>>()?;
        Ok(parts)
    }

    fn part(&self, id: i64) -> Result<Part> {
        Ok(self.db.query_row(&format!("{PART} WHERE id = ?1"), [id], part_row)?)
    }

    /// How many of a sale's parts still hold ORN, or will.
    fn parts_under_way(&self, sale: i64) -> Result<u64> {
        Ok(self.db.query_row("SELECT COUNT(*) FROM sell_parts WHERE sale = ?1 AND state IN ('new', 'sent', 'made', 'lapsed')", [sale], |r| r.get(0))?)
    }

    /// The sale's secrets no part has, or is about to.
    fn free_secrets(&self, sale: i64, used: u64) -> Result<Vec<u8>> {
        let mut statement = self.db.prepare_cached("SELECT idx FROM sell_parts WHERE sale = ?1 AND idx IS NOT NULL")?;
        let given: HashSet<u8> = statement.query_map([sale], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok((0..SALE_SECRETS as u8).filter(|i| used & (1 << i) == 0 && !given.contains(i)).collect())
    }

    /// Refuses to sell from a locked offer whose sale is ending.
    pub(crate) fn can_sell(&self, row: i64) -> Result<()> {
        let sale = self.sale_of(row)?.and_then(|sale| self.sale(sale).transpose()).transpose()?;
        let Some(sale) = sale.filter(|sale| sale.state == "open" && !sale.stuck && !sale.shut) else { bail!("this order just ended: take another") };
        let waiting = self.parts_in(sale.offer, "new")?.len();
        if self.free_secrets(sale.offer, sale.used)?.len() <= waiting {
            bail!("this order just ended: take another");
        }
        Ok(())
    }

    /// Refuses a buyer who already has as many parts of this row's sale as
    /// they may without having paid. One they let lapse counts until its ORN
    /// are back.
    pub(crate) fn can_hold(&self, buyer: i64, row: i64) -> Result<()> {
        let unpaid: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM sell_parts WHERE sale = (SELECT sale FROM swap_offers WHERE id = ?1) AND taker = ?2 AND paid IS NULL
                AND state IN ('new', 'sent', 'made', 'lapsed')",
            params![row, buyer],
            |r| r.get(0),
        )?;
        if unpaid >= crate::swaps::MAX_UNPAID {
            bail!("You already took {unpaid} parts of this order that aren't paid yet. Let them finish before you take more of it.");
        }
        Ok(())
    }

    /// Someone took the offer in this row, or it was split off for them: the
    /// part of the sale to hand them. `slow`: their wallet is from before
    /// locked sells. Inside the take's own transaction.
    pub(crate) fn start_part(&self, row: i64, slow: bool) -> Result<()> {
        let at = now();
        self.db.execute(
            "INSERT INTO sell_parts (sale, offer, orn, lamports, buyer, taker, payout, state, slow, created, updated)
             SELECT sale, id, orn, sats, taker_address, taker, payout, 'new', ?3, ?2, ?2 FROM swap_offers WHERE id = ?1",
            params![row, at, slow],
        )?;
        self.db.execute("UPDATE swap_offers SET runner = ?2 WHERE id = ?1", params![row, RUNNER])?;
        Ok(())
    }

    /// The taker of this row is gone: it waits for its ORN, if a part of the
    /// sale holds them.
    fn clear_taker(&self, row: i64) -> Result<()> {
        self.db.execute(
            "UPDATE swap_offers SET state = 'held', taker = NULL, taker_address = NULL, offer_code = NULL, reply_code = NULL, due = NULL, updated = ?2
             WHERE id = ?1 AND state IN ('held', 'swapping')",
            params![row, now()],
        )?;
        self.db.execute("DELETE FROM swap_finishes WHERE offer = ?1", [row])?;
        Ok(())
    }

    /// The take of this row ended without a trade. What was never handed to
    /// the buyer is for sale again at once; the rest once the network gives
    /// it back.
    pub(crate) fn end_take(&self, row: i64) -> Result<()> {
        self.end_take_of(row, None)
    }

    /// `end_take`; with `unpaid`, of a part whose buyer said they would pay
    /// and never did, which counts against them.
    fn end_take_of(&self, row: i64, unpaid: Option<i64>) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        self.clear_taker(row)?;
        if let Some(part) = unpaid {
            // Their account may be gone.
            tx.execute("INSERT INTO swap_lapses (account, at) SELECT taker, ?2 FROM sell_parts WHERE id = ?1 AND taker IS NOT NULL", params![part, now()])?;
            // The row may be too.
            tx.execute("UPDATE sell_parts SET state = 'lapsed', updated = ?2 WHERE id = ?1 AND state = 'made'", params![part, now()])?;
        }
        let held: Option<(i64, String)> = tx
            .query_row(
                "SELECT id, state FROM sell_parts WHERE offer = ?1 AND state IN ('new', 'sent', 'made') ORDER BY id DESC LIMIT 1",
                [row],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        match held {
            Some((part, state)) if state == "made" => self.set_part(part, "lapsed")?,
            // Signed: final or not, only the network can say.
            Some((_, state)) if state == "sent" => {}
            Some((part, _)) => {
                self.set_part(part, "dropped")?;
                self.back_for_sale(row)?;
            }
            None => {}
        }
        tx.commit()?;
        Ok(())
    }

    /// Ends the take of this row if nothing was signed for it yet: whether
    /// it did.
    pub(crate) fn drop_unsigned(&self, row: i64) -> Result<bool> {
        let tx = self.db.unchecked_transaction()?;
        let dropped = tx.execute("UPDATE sell_parts SET state = 'dropped', updated = ?2 WHERE offer = ?1 AND state = 'new'", params![row, now()])?;
        if dropped == 0 {
            return Ok(false);
        }
        self.clear_taker(row)?;
        self.back_for_sale(row)?;
        tx.commit()?;
        Ok(true)
    }

    fn set_part(&self, part: i64, state: &str) -> Result<()> {
        self.db.execute("UPDATE sell_parts SET state = ?2, updated = ?3 WHERE id = ?1", params![part, state, now()])?;
        Ok(())
    }

    /// The ORN of this row can be sold again, at the sale's price now: back
    /// into the sale's open offer, or for sale by itself when there is none.
    /// When the sale is ending it closes, and its ORN go back to the seller
    /// with the rest.
    fn back_for_sale(&self, row: i64) -> Result<()> {
        let at = now();
        let found: Option<(i64, i64, i64, i64, String, i64, i64)> = self
            .db
            .query_row(
                "SELECT o.sale, o.orn, o.sats, o.seller, s.state, s.price_orn, s.price_lamports FROM swap_offers o JOIN sell_sales s ON s.offer = o.sale WHERE o.id = ?1",
                [row],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
            )
            .optional()?;
        let Some((sale, orn, was, seller, state, price_orn, price_lamports)) = found else { return Ok(()) };
        if state != "open" || self.is_suspended(seller)? {
            self.db.execute("UPDATE swap_offers SET state = 'closed', due = NULL, updated = ?2 WHERE id = ?1", params![row, at])?;
            return Ok(());
        }
        let open: Option<i64> = self
            .db
            .query_row("SELECT id FROM swap_offers WHERE sale = ?1 AND state = 'open' AND id != ?2 ORDER BY id LIMIT 1", params![sale, row], |r| r.get(0))
            .optional()?;
        let price = worth(orn as u64, price_orn as u64, price_lamports as u64);
        match open {
            Some(into) => {
                self.db.execute("UPDATE swap_offers SET orn = orn + ?2, sats = sats + ?3, updated = ?4 WHERE id = ?1", params![into, orn, price as i64, at])?;
                // An order of its own, not a part, goes on under that number.
                self.db.execute(
                    "UPDATE swap_offers SET state = 'closed', returned = 1, replaced_by = CASE WHEN parent IS NULL THEN ?3 END, due = NULL, updated = ?2 WHERE id = ?1",
                    params![row, at, into],
                )?;
            }
            // Too little to sell at the price now: it goes back with what is
            // left over.
            None if price < MIN_LAMPORTS => {
                self.db.execute("UPDATE swap_offers SET state = 'closed', due = NULL, updated = ?2 WHERE id = ?1", params![row, at])?;
            }
            // Its price changed while someone had it: never under the number
            // whose old price people have seen.
            None if price.abs_diff(was as u64) > ROUNDING => {
                self.renumber(row, price)?;
            }
            None => {
                self.db.execute("UPDATE swap_offers SET state = 'open', sats = ?3, due = NULL, updated = ?2 WHERE id = ?1", params![row, at, price as i64])?;
            }
        }
        Ok(())
    }

    /// Puts the order in this row up for `lamports` under a new number, in a
    /// transaction of the caller's. The old one closes and says what replaced
    /// it: a buyer who saw the old price can never take it at the new one.
    /// Gives the new number.
    fn renumber(&self, row: i64, lamports: u64) -> Result<i64> {
        let (at, id) = (now(), self.offer_number()?);
        self.db.execute(
            "INSERT INTO swap_offers (id, seller, orn, sats, state, created, updated, payout, wallet, runner, coin, side, sale, first)
             SELECT ?2, seller, orn, ?3, 'open', created, ?4, payout, wallet, runner, coin, side, sale, COALESCE(first, id) FROM swap_offers WHERE id = ?1",
            params![row, id, lamports as i64, at],
        )?;
        self.db.execute("UPDATE swap_offers SET state = 'closed', replaced_by = ?2, due = NULL, updated = ?3 WHERE id = ?1", params![row, id, at])?;
        Ok(id)
    }

    /// For the seller of this row: its sale's agent and order number, and
    /// the ORN held for buyers who never paid.
    pub(crate) fn sale_for_seller(&self, row: i64) -> Result<Option<(String, Option<u64>, u64)>> {
        Ok(self
            .db
            .query_row(
                "SELECT s.agent, s.seq,
                        CASE WHEN o.state IN ('open', 'returning') OR (o.state = 'held' AND o.taker IS NULL) THEN
                            (SELECT COALESCE(SUM(p.orn), 0) FROM sell_parts p LEFT JOIN swap_offers h ON h.id = p.offer
                             WHERE p.sale = s.offer AND COALESCE(h.first, p.offer) >= COALESCE(o.first, o.id) AND (p.state = 'lapsed' OR (p.state = 'sent' AND h.taker IS NULL)))
                        ELSE 0 END
                 FROM swap_offers o JOIN sell_sales s ON s.offer = o.sale WHERE o.id = ?1",
                [row],
                |r| Ok((r.get(0)?, r.get::<_, Option<i64>>(1)?.map(|n| n as u64), r.get::<_, i64>(2)? as u64)),
            )
            .optional()?)
    }

    fn taken_row(&self, id: i64) -> Result<Option<Row>> {
        Ok(self
            .db
            .query_row("SELECT state, taker, taker_address, payout, orn, sats, offer_code, reply_code, updated FROM swap_offers WHERE id = ?1", [id], |r| {
                Ok(Row {
                    state: r.get(0)?,
                    taker: r.get(1)?,
                    taker_address: r.get(2)?,
                    payout: r.get(3)?,
                    orn: r.get::<_, i64>(4)? as u64,
                    lamports: r.get::<_, i64>(5)? as u64,
                    offer_code: r.get(6)?,
                    reply_code: r.get(7)?,
                    updated: r.get(8)?,
                })
            })
            .optional()?)
    }

    /// The network shows a sale that was waited for. `opens`: as the order
    /// needs it, so the offer goes on the board, unless its seller withdrew
    /// it meanwhile; otherwise its ORN go back.
    fn sale_found(&self, sale: &Sale, seq: u64, there: &orien_ledger::Sale, opens: bool) -> Result<bool> {
        let at = now();
        let tx = self.db.unchecked_transaction()?;
        tx.execute(
            "UPDATE sell_sales SET seq = ?2, until = ?3, remains = ?4, used = ?5, updated = ?6 WHERE offer = ?1",
            params![sale.offer, seq as i64, there.until as i64, there.left.max(0) as i64, there.used as i64, at],
        )?;
        let opened = opens
            && !self.is_suspended(sale.seller)?
            && tx.execute("UPDATE swap_offers SET state = 'open', updated = ?2 WHERE id = ?1 AND state = 'locking'", params![sale.offer, at])? > 0;
        if opened {
            tx.execute("UPDATE sell_sales SET state = 'open' WHERE offer = ?1", [sale.offer])?;
        } else {
            tx.execute("UPDATE sell_sales SET state = 'closing', why = ?2 WHERE offer = ?1", params![sale.offer, if opens { "seller" } else { "unfit" }])?;
            tx.execute("UPDATE swap_offers SET state = 'returning', updated = ?2 WHERE id = ?1 AND state = 'locking'", params![sale.offer, at])?;
        }
        tx.commit()?;
        Ok(opened)
    }

    /// No sale came for this order in time: it goes.
    fn sale_never_came(&self, sale: i64) -> Result<bool> {
        Ok(self.db.execute("UPDATE swap_offers SET state = 'closed', updated = ?2 WHERE id = ?1 AND state = 'locking'", params![sale, now()])? > 0)
    }

    /// Takes the sale off the board for good; what is left of it goes back.
    /// Whether that is new. Trades under way go on.
    fn close_sale(&self, sale: i64, why: &str) -> Result<bool> {
        let at = now();
        let tx = self.db.unchecked_transaction()?;
        let changed = tx.execute("UPDATE sell_sales SET state = 'closing', why = ?2, updated = ?3 WHERE offer = ?1 AND state = 'open'", params![sale, why, at])?;
        tx.execute(
            "UPDATE swap_offers SET state = 'returning', updated = ?2 WHERE sale = ?1 AND (state = 'open' OR (state = 'held' AND taker IS NULL))",
            params![sale, at],
        )?;
        tx.commit()?;
        Ok(changed > 0)
    }

    /// The seller withdraws a locked offer. Gives the sale it sells from, if
    /// there is anything to do for it now: None when it was withdrawn before.
    fn withdraw_locked(&self, seller: i64, row: i64) -> Result<Option<i64>> {
        self.lapse_swaps()?;
        // By any number it had: the seller means the order, whatever its price.
        let row = self.offer_now(row)?;
        let found: Option<(i64, String, Option<i64>)> = self
            .db
            .query_row("SELECT sale, state, taker FROM swap_offers WHERE id = ?1 AND seller = ?2 AND sale IS NOT NULL", params![row, seller], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?;
        let Some((sale, state, taker)) = found else { bail!("only an offer of yours that nobody has taken can be withdrawn") };
        let changed = match (state.as_str(), taker) {
            // If the ORN are locked after all, they come back at once.
            ("locking", _) => self.db.execute("UPDATE swap_offers SET state = 'closed', updated = ?2 WHERE id = ?1 AND state = 'locking'", params![row, now()])? > 0,
            ("open", _) | ("held", None) => self.close_sale(sale, "seller")?,
            ("returning" | "closed", _) => false,
            ("held" | "swapping", _) => bail!("Someone is buying all of this order right now. It finishes, or comes back by itself."),
            _ => bail!("This order is already sold."),
        };
        Ok(changed.then_some(sale))
    }

    /// A new price for what is left of an open locked offer: it goes on under
    /// a new number (`renumber`). With `orn`, only while that is what is left;
    /// without, not in the moments after someone took part of it, when the
    /// seller priced another amount.
    fn price_locked(&self, seller: i64, row: i64, lamports: u64, orn: Option<u64>) -> Result<SwapOffer> {
        self.lapse_swaps()?;
        let offer = self.swap_offer(row)?.filter(|o| o.seller == seller && o.side == "sell");
        if offer.as_ref().is_some_and(|o| o.replaced_by.is_some()) {
            bail!("This order already has a newer price. Check it, then set the price again.");
        }
        let Some(offer) = offer.filter(|o| o.state == "open") else { bail!("That sell order isn't open any more.") };
        let Some(sale) = self.sale_of(row)? else { bail!("This order was placed before ORN were locked. Cancel it and place it again.") };
        if !(MIN_LAMPORTS..=i64::MAX as u64).contains(&lamports) {
            bail!("Smallest sell offer is {} SOL.", MIN_LAMPORTS as f64 / 1e9);
        }
        let just_taken: bool = self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM sell_parts WHERE sale = ?1 AND created > ?2 AND state != 'dropped')",
            params![sale, now().saturating_sub(15)],
            |r| r.get(0),
        )?;
        if orn.map_or(just_taken, |orn| orn != offer.orn) {
            bail!("Someone just bought part of this order. Check what is left, then set the price again.");
        }
        if lamports == offer.lamports {
            return Ok(offer);
        }
        let changes: i64 = self.db.query_row("SELECT COUNT(*) FROM swap_offers WHERE sale = ?1 AND replaced_by IS NOT NULL", [sale], |r| r.get(0))?;
        if changes >= MOST_PRICES {
            bail!("The price of this order changed {MOST_PRICES} times, the most one order can. Cancel it and list the ORN again.");
        }
        let tx = self.db.unchecked_transaction()?;
        let id = self.renumber(row, lamports)?;
        // What comes back from buyers who never pay is sold at it too.
        self.db.execute("UPDATE sell_sales SET price_orn = ?2, price_lamports = ?3 WHERE offer = ?1", params![sale, offer.orn as i64, lamports as i64])?;
        tx.commit()?;
        Ok(self.swap_offer(id)?.expect("just written"))
    }

    /// What the network says a sale has left, in `epoch`, with every order of
    /// its agent final: parts whose deadline passed are for sale again, and
    /// the board offers no more than there is.
    fn sale_read(&self, sale: &Sale, there: Option<&orien_ledger::Sale>, epoch: u64, fees: &Fees) -> Result<()> {
        let at = now();
        let left = there.map_or(0, |s| s.left.max(0) as u64);
        let used = there.map_or(sale.used, |s| s.used);
        let tx = self.db.unchecked_transaction()?;
        tx.execute(
            "UPDATE sell_sales SET remains = ?2, used = ?3, gone = ?4 WHERE offer = ?1",
            params![sale.offer, left as i64, used as i64, there.is_none()],
        )?;
        for part in self.parts_in(sale.offer, "lapsed")?.iter().filter(|p| p.until <= epoch || there.is_none()) {
            self.set_part(part.id, "back")?;
            self.back_for_sale(part.row)?;
        }
        // What was taken and not signed for yet is still in `left`.
        let new = self.parts_in(sale.offer, "new")?;
        let promised = new.iter().fold(0u64, |sum, p| sum.saturating_add(p.orn).saturating_add(part_fee(fees, p.orn)));
        let parts = self.free_secrets(sale.offer, used)?.len().saturating_sub(new.len()) as u64;
        let most = if parts == 0 { 0 } else { sellable(fees, left.saturating_sub(promised), parts) };
        let open: Vec<(i64, i64, i64)> = {
            let mut statement = tx.prepare_cached("SELECT id, orn, sats FROM swap_offers WHERE sale = ?1 AND state = 'open' ORDER BY id")?;
            statement.query_map([sale.offer], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?
        };
        let mut room = most;
        for (row, orn, price) in open {
            let (orn, price) = (orn as u64, price as u64);
            let fits = orn.min(room);
            room -= fits;
            let price = worth(fits, orn, price);
            if fits == orn && price >= MIN_LAMPORTS {
                continue;
            }
            if price < MIN_LAMPORTS {
                // Too little to sell: it goes back with what is left over.
                tx.execute("UPDATE swap_offers SET state = 'closed', updated = ?2 WHERE id = ?1", params![row, at])?;
            } else {
                tx.execute("UPDATE swap_offers SET orn = ?2, sats = ?3, updated = ?4 WHERE id = ?1", params![row, fits as i64, price as i64, at])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    fn unfinished_order(&self, sale: i64) -> Result<Option<Unfinished>> {
        let found: Option<(i64, Vec<u8>, Option<i64>, i64, u64)> = self
            .db
            .query_row("SELECT seq, signed, part, epoch, created FROM sell_orders WHERE sale = ?1 AND final = 0 ORDER BY seq LIMIT 1", [sale], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .optional()?;
        let Some((seq, signed, part, epoch, created)) = found else { return Ok(None) };
        let signed = borsh::from_slice(&signed).context("a saved order is damaged")?;
        Ok(Some(Unfinished { seq: seq as u64, signed, part, epoch: epoch as u64, created }))
    }

    /// The number of the agent's next order: one after the last it signed.
    fn next_agent_order(&self, agent: &AccountId) -> Result<u64> {
        Ok(self.db.query_row("SELECT COALESCE(MAX(seq) + 1, 0) FROM sell_orders WHERE agent = ?1", [agent.to_string()], |r| r.get::<_, i64>(0))? as u64)
    }

    /// Writes a signed order down, before anyone is sent it.
    fn keep_order(&self, sale: i64, signed: &SignedOrder, part: Option<i64>, epoch: u64) -> Result<()> {
        let at = now();
        let tx = self.db.unchecked_transaction()?;
        if let Some(part) = part {
            let Kind::Part { index, until, .. } = &signed.order.kind else { bail!("not a part") };
            let kept = tx.execute(
                "UPDATE sell_parts SET state = 'sent', idx = ?2, seq = ?3, until = ?4, updated = ?5 WHERE id = ?1 AND state = 'new'",
                params![part, *index, signed.order.seq as i64, *until as i64, at],
            )?;
            if kept == 0 {
                bail!("that part isn't waiting for its ORN any more");
            }
        }
        tx.execute(
            "INSERT INTO sell_orders (agent, seq, sale, part, signed, epoch, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![signed.order.from.to_string(), signed.order.seq as i64, sale, part, borsh::to_vec(signed)?, epoch as i64, at],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The agent's order `seq` is final, or (`never`) can never be. A part it
    /// made starts its swap.
    fn order_over(&self, agent: &AccountId, seq: u64, never: bool, made: Option<(i64, String)>) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        tx.execute("UPDATE sell_orders SET final = ?3 WHERE agent = ?1 AND seq = ?2", params![agent.to_string(), seq as i64, if never { 2 } else { 1 }])?;
        if let Some((part, swap)) = made {
            tx.execute("UPDATE sell_parts SET state = 'made', swap = ?2, updated = ?3 WHERE id = ?1 AND state = 'sent'", params![part, swap, now()])?;
        }
        tx.commit()?;
        Ok(())
    }

    fn agent_stuck(&self, sale: i64) -> Result<()> {
        self.db.execute("UPDATE sell_sales SET stuck = 1, updated = ?2 WHERE offer = ?1", params![sale, now()])?;
        Ok(())
    }

    /// A part that was never made goes, and what it was to hold is for sale
    /// again. Gives its buyer.
    fn drop_part(&self, part: &Part) -> Result<Option<i64>> {
        let tx = self.db.unchecked_transaction()?;
        let buyer = tx.query_row("SELECT taker FROM swap_offers WHERE id = ?1", [part.row], |r| r.get(0)).optional()?.flatten();
        self.set_part(part.id, "dropped")?;
        self.clear_taker(part.row)?;
        self.back_for_sale(part.row)?;
        tx.commit()?;
        Ok(buyer)
    }

    fn save_part_swap(&self, part: i64, swap: &str) -> Result<()> {
        self.db.execute("UPDATE sell_parts SET swap = ?2, updated = ?3 WHERE id = ?1", params![part, swap, now()])?;
        Ok(())
    }

    /// The buyer of this part says where their SOL will be: looked for there
    /// from `since` on.
    fn part_answered(&self, part: i64, swap: &str, since: u64) -> Result<()> {
        self.db.execute("UPDATE sell_parts SET swap = ?2, looked = ?3, updated = ?4 WHERE id = ?1", params![part, swap, since, now()])?;
        Ok(())
    }

    /// Solana surely said now whether this part's SOL are locked. `paid`: they
    /// are, as agreed.
    fn part_looked(&self, part: &Part, paid: bool) -> Result<()> {
        let at = now();
        let blind = part.blind || part.looked.is_some_and(|before| at.saturating_sub(before) > BLIND_SECONDS);
        // Every few seconds for hours: written down only now and then.
        if (paid && !part.paid) || blind != part.blind || part.looked.is_none_or(|before| at.saturating_sub(before) >= BLIND_SECONDS / 6) {
            self.db.execute(
                "UPDATE sell_parts SET looked = ?2, blind = ?3, paid = COALESCE(paid, CASE WHEN ?4 THEN ?2 END) WHERE id = ?1",
                params![part.id, at, blind, paid],
            )?;
        }
        Ok(())
    }

    fn part_paid(&self, part: i64) -> Result<()> {
        self.db.execute("UPDATE sell_parts SET paid = COALESCE(paid, ?2) WHERE id = ?1", params![part, now()])?;
        Ok(())
    }

    /// Whether this part's SOL surely never came: nobody saw them, and Solana
    /// was read often enough that they would have been.
    fn never_paid(&self, part: i64) -> Result<bool> {
        let part = self.part(part)?;
        Ok(!part.paid && !part.blind && part.looked.is_some_and(|at| now().saturating_sub(at) <= BLIND_SECONDS))
    }

    /// The offer code for the buyer who took this row, good until `due`.
    fn post_locked_code(&self, seller: i64, row: i64, code: &str, due: u64) -> Result<()> {
        self.post_offer_code_from(seller, row, code, Some(RUNNER))?;
        self.db.execute("UPDATE swap_offers SET due = ?2 WHERE id = ?1", params![row, due])?;
        Ok(())
    }

    /// Offers whose ORN are back with their seller are closed.
    fn returned(&self, sale: i64) -> Result<bool> {
        Ok(self.db.execute(
            "UPDATE swap_offers SET state = 'closed', updated = ?2 WHERE sale = ?1 AND state = 'returning'
               AND NOT EXISTS (SELECT 1 FROM sell_parts p WHERE p.offer = swap_offers.id AND p.state IN ('sent', 'lapsed'))",
            params![sale, now()],
        )? > 0)
    }

    /// The sale is over: its secrets and its agent's keys are wiped.
    fn sale_over(&self, sale: i64) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        // Written over first, so that they don't stay in the file's free space.
        tx.execute("UPDATE sell_sales SET secrets = zeroblob(length(secrets)), seed = zeroblob(length(seed)) WHERE offer = ?1", [sale])?;
        tx.execute("UPDATE sell_sales SET state = 'over', secrets = NULL, seed = NULL, updated = ?2 WHERE offer = ?1", params![sale, now()])?;
        tx.execute("UPDATE swap_offers SET state = 'closed', updated = ?2 WHERE sale = ?1 AND state IN ('locking', 'open', 'returning')", params![sale, now()])?;
        tx.commit()?;
        Ok(())
    }

    /// The seller's open sell offers from this wallet that locked no ORN,
    /// newest first: each one's number and ORN.
    fn unlocked_from(&self, seller: i64, wallet: &str) -> Result<Vec<(i64, u64)>> {
        let mut statement = self.db.prepare_cached(
            "SELECT id, orn FROM swap_offers WHERE seller = ?1 AND wallet = ?2 AND state = 'open' AND side = 'sell' AND sale IS NULL ORDER BY created DESC, id DESC",
        )?;
        let offers = statement.query_map(params![seller, wallet], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64)))?.collect::<rusqlite::Result<_>>()?;
        Ok(offers)
    }

    /// Takes one of those down, unless someone takes it first.
    fn close_unlocked(&self, row: i64) -> Result<()> {
        self.db.execute("UPDATE swap_offers SET state = 'closed', updated = ?2 WHERE id = ?1 AND state = 'open' AND sale IS NULL", params![row, now()])?;
        Ok(())
    }

    /// When sell orders first had to lock their ORN, if they ever did.
    fn switched(&self) -> Result<Option<u64>> {
        Ok(self.db.query_row("SELECT started FROM sell_switch", [], |r| r.get(0)).optional()?)
    }

    /// Sell orders must lock their ORN from now on, unless they had to before.
    fn switch_now(&self) -> Result<()> {
        self.db.execute("INSERT OR IGNORE INTO sell_switch (id, started) VALUES (1, ?1)", [now()])?;
        Ok(())
    }

    /// Tells each seller with an open sell offer that locked no ORN what
    /// becomes of it: once that it stays up for a week, and, when the week is
    /// over, once more as it is taken down. Gives whom it told, and what.
    fn old_offers(&self, started: u64) -> Result<Vec<(i64, String)>> {
        let (at, until) = (now(), started + OLD_SECONDS);
        let over = at >= until;
        let sellers: Vec<(i64, bool)> = {
            let mut statement = self.db.prepare_cached(
                "SELECT DISTINCT o.seller, CASE WHEN ?1 THEN t.down ELSE COALESCE(t.soon, t.down) END IS NOT NULL
                 FROM swap_offers o LEFT JOIN sell_told t ON t.account = o.seller
                 WHERE o.state = 'open' AND o.side = 'sell' AND o.sale IS NULL",
            )?;
            statement.query_map([over], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?
        };
        let (body, which) = if over { (TAKEN_DOWN.to_string(), "down") } else { (staying(until), "soon") };
        let mut told = Vec::new();
        for (seller, knows) in sellers {
            let tx = self.db.unchecked_transaction()?;
            if over {
                tx.execute("UPDATE swap_offers SET state = 'closed', updated = ?2 WHERE seller = ?1 AND state = 'open' AND side = 'sell' AND sale IS NULL", params![seller, at])?;
            }
            if !knows {
                tx.execute(&format!("INSERT INTO sell_told (account, {which}) VALUES (?1, ?2) ON CONFLICT (account) DO UPDATE SET {which} = ?2"), params![seller, at])?;
                self.message_from_orien(seller, &body)?;
                told.push((seller, body.clone()));
            }
            tx.commit()?;
        }
        Ok(told)
    }
}

/// What `orn` cost at the price of `has` for `price`, to the nearest unit.
fn worth(orn: u64, has: u64, price: u64) -> u64 {
    if has == 0 {
        return 0;
    }
    ((price as u128 * orn as u128 + has as u128 / 2) / has as u128).min(i64::MAX as u128) as u64
}

// ---- Solana --------------------------------------------------------------------

/// Solana as the seller's half of a swap asks for it, through the services
/// the buy orders use.
pub struct LiveSol {
    solana: Arc<OrderSolana>,
    program: Pubkey,
}

impl LiveSol {
    pub fn new(solana: Arc<OrderSolana>, program: &str) -> Result<LiveSol> {
        Ok(LiveSol { solana, program: solana::address(program)? })
    }

    /// An account; one that isn't surely missing is `OneSaysMissing`, as the
    /// swap knows it.
    fn read<T>(&self, who: &Pubkey, parse: impl Fn(&solana::Account) -> Option<T>) -> Result<Option<T>> {
        self.solana.read(who, parse).map_err(|error| if not_seen_yet(&error) { solana::OneSaysMissing.into() } else { error })
    }
}

impl Sol for LiveSol {
    fn lock_program(&self) -> Option<Pubkey> {
        Some(self.program)
    }
    fn balance(&self, who: &Pubkey) -> Result<u64> {
        Ok(solana::or_missing(self.account(who))?.map_or(0, |account| account.lamports))
    }
    fn account(&self, who: &Pubkey) -> Result<Option<solana::Account>> {
        self.read(who, |account| Some(account.clone()))
    }
    fn lock(&self, at: &Pubkey) -> Result<Option<Lock>> {
        self.read(at, |account| Lock::read(account, &self.program))
    }
    fn time(&self) -> Result<i64> {
        self.solana.time()
    }
    fn rent(&self, len: u64) -> Result<u64> {
        // Solana's rule: two years of an account's rent, for its length and
        // 128 bytes more.
        Ok((len + 128) * 6_960)
    }
    fn blockhash(&self) -> Result<[u8; 32]> {
        self.solana.blockhash()
    }
    fn send(&self, transaction: &[u8]) -> Result<String> {
        self.solana.send(transaction)
    }
    fn landed(&self, signature: &str) -> Result<Option<Landed>> {
        let Some(status) = self.solana.transaction_status(signature)? else { return Ok(None) };
        if let Some(error) = status.error {
            bail!("Solana refused the transaction: {error}");
        }
        Ok(Some(status.level))
    }
    fn secret(&self, lock: &Pubkey, hash: &[u8; 32]) -> Result<Option<[u8; 32]>> {
        Ok(self.solana.claimed(&self.program, lock, hash)?.map(|claimed| claimed.secret))
    }
}

/// How this server takes SOL for sellers whose ORN are locked.
pub struct Seller {
    pub sol: Arc<dyn Sol + Send + Sync>,
    /// The key that pays the claims' network fees, and nothing else.
    pub fee_secret: [u8; 32],
    /// "mainnet", or "devnet" for tests.
    pub cluster: String,
}

/// Orien as the seller's half of a swap asks for it. The part is locked
/// already, so nothing here locks.
struct Sells<'a> {
    payments: &'a dyn Payments,
    agent: AccountId,
    clock: Clock,
}

impl Orien for Sells<'_> {
    fn network(&self) -> String {
        self.payments.network().to_string()
    }
    fn me(&self) -> Hash32 {
        self.agent
    }
    fn epoch(&self) -> Result<u64> {
        Ok(self.clock.epoch)
    }
    fn latest_epoch(&self) -> Result<u64> {
        Ok(self.clock.latest)
    }
    fn seconds_into_epoch(&self) -> Option<u64> {
        Some(self.clock.into)
    }
    fn epoch_seconds(&self) -> u64 {
        self.clock.length
    }
    fn next_seq(&self) -> Result<u64> {
        bail!("the Market's sales lock by themselves")
    }
    fn proven(&self, _lock: &LockRef) -> Result<LockState> {
        bail!("the Market's sales lock by themselves")
    }
    fn lock(&self, _seq: u64, _to: &Hash32, _amount: u64, _hash: [u8; 32], _until: u64) -> Result<LockRef> {
        bail!("the Market's sales lock by themselves")
    }
    fn claim(&self, lock: &LockRef, payee: &Hash32, amount: u64, secret: [u8; 32]) -> Result<()> {
        self.payments.claim_lock(&lock.from, lock.seq, payee, amount, secret)
    }
    fn still_waiting(&self, lock: &LockRef) -> Result<Option<bool>> {
        self.payments.lock_waiting(&lock.from, lock.seq)
    }
}

/// Solana for one step of a swap, with what it just said of the buyer's lock:
/// that is not asked again.
struct Seen<'a> {
    sol: &'a dyn Sol,
    lock: RefCell<Option<(Pubkey, Result<Option<Lock>>)>>,
}

impl Sol for Seen<'_> {
    fn lock_program(&self) -> Option<Pubkey> {
        self.sol.lock_program()
    }
    fn balance(&self, who: &Pubkey) -> Result<u64> {
        self.sol.balance(who)
    }
    fn account(&self, who: &Pubkey) -> Result<Option<solana::Account>> {
        self.sol.account(who)
    }
    fn lock(&self, at: &Pubkey) -> Result<Option<Lock>> {
        match self.lock.borrow_mut().take() {
            Some((of, lock)) if of == *at => lock,
            _ => self.sol.lock(at),
        }
    }
    fn time(&self) -> Result<i64> {
        self.sol.time()
    }
    fn rent(&self, len: u64) -> Result<u64> {
        self.sol.rent(len)
    }
    fn blockhash(&self) -> Result<[u8; 32]> {
        self.sol.blockhash()
    }
    fn send(&self, transaction: &[u8]) -> Result<String> {
        self.sol.send(transaction)
    }
    fn landed(&self, signature: &str) -> Result<Option<Landed>> {
        self.sol.landed(signature)
    }
    fn secret(&self, lock: &Pubkey, hash: &[u8; 32]) -> Result<Option<[u8; 32]>> {
        self.sol.secret(lock, hash)
    }
}

// ---- The worker ------------------------------------------------------------------

/// What the workers keep in memory.
#[derive(Default)]
pub struct Workers {
    /// One for each sale: whoever holds it works on that sale.
    sales: Mutex<HashMap<i64, Arc<Mutex<Local>>>>,
    /// The sales with a thread of their own, never more than one each, and
    /// whether it was asked to go over its sale once more.
    at_work: Mutex<HashMap<i64, bool>>,
    /// When each sale was last gone over, and when it wants to be again.
    rests: Mutex<HashMap<i64, (Instant, Instant)>>,
    /// Wallets whose sales with nothing under way are due to be read, those
    /// being read, and how many threads do.
    queue: Mutex<VecDeque<(AccountId, Vec<i64>)>>,
    reading: Mutex<HashSet<AccountId>>,
    readers: AtomicUsize,
    /// This program is the one that runs the sales.
    running: AtomicBool,
    /// For tests: nothing is put off to the next time.
    eager: AtomicBool,
    /// When the network was last asked whether it takes sales yet, for
    /// `locked-sells`, and whether the log says that it doesn't.
    switch_asked: Mutex<Option<Instant>>,
    switch_early: AtomicBool,
    clock: Mutex<Option<(Instant, Clock)>>,
    /// What each account has asked of the network lately: how much at once,
    /// since when, and how often.
    asking: Mutex<HashMap<i64, (u32, Instant, u32)>>,
}

#[derive(Default)]
struct Local {
    /// When the sale was last read from the network, and in which epoch.
    read: Option<(Instant, u64)>,
    /// What the network said of its wallet's sales just now, asked at that
    /// time for all of them at once.
    given: Option<(Instant, Arc<Selling>)>,
    /// Why that couldn't be read just now: not asked again at once.
    unread: Option<String>,
    /// When an order of its agent was last signed or became final: what the
    /// network said before is out of date.
    changed: Option<Instant>,
    /// The network has no order of its agent that isn't kept here.
    checked: bool,
    /// When giving back what is left of it was last tried.
    ending: Option<Instant>,
    /// When a sale that isn't there yet was last looked for.
    looked: Option<Instant>,
    /// When it opened, until its seller's old offers were surely compared
    /// with what they have left.
    opened: Option<Instant>,
    /// When each part's swap was last moved along.
    stepped: HashMap<i64, Instant>,
    /// Parts whose seller was seen to be paid since this server started.
    paid: HashSet<i64>,
}

/// Takes a lock that a thread may have panicked with: nothing kept under
/// these is ever half made.
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}

impl Workers {
    fn sale(&self, id: i64) -> Arc<Mutex<Local>> {
        held(&self.sales).entry(id).or_default().clone()
    }

    fn forget(&self, id: i64) {
        held(&self.sales).remove(&id);
        held(&self.rests).remove(&id);
    }

    fn eager(&self) -> bool {
        self.eager.load(Ordering::Relaxed)
    }

    /// For tests: `once` does everything there is to do now, however recently
    /// it looked.
    #[doc(hidden)]
    pub fn never_wait(&self) {
        self.eager.store(true, Ordering::Relaxed);
    }

    /// Lets an account have the network asked something for it, unless it
    /// just did too often: until what this gives is dropped.
    fn ask(&self, account: i64) -> std::result::Result<Asked<'_>, No> {
        let mut asking = held(&self.asking);
        if asking.len() > 1_000 {
            asking.retain(|_, (now, since, _)| *now > 0 || since.elapsed() < Duration::from_secs(60));
        }
        let (now, since, count) = asking.entry(account).or_insert((0, Instant::now(), 0));
        if since.elapsed() >= Duration::from_secs(60) {
            (*since, *count) = (Instant::now(), 0);
        }
        if *now >= ASKS_AT_ONCE || *count >= ASKS_A_MINUTE {
            return Err(No::Later(TOO_OFTEN.into()));
        }
        (*now, *count) = (*now + 1, *count + 1);
        Ok(Asked { workers: self, account })
    }

    /// The network's clock as last read, moved on to now; None once that is
    /// too long ago.
    fn clock_now(&self) -> Option<Clock> {
        let (at, mut clock) = (*held(&self.clock))?;
        let passed = at.elapsed().as_secs();
        if passed >= CLOCK_SECONDS {
            return None;
        }
        let length = clock.length.max(1);
        clock.latest += (clock.into + passed) / length;
        clock.into = (clock.into + passed) % length;
        Some(clock)
    }
}

/// A question to the network under way for an account.
struct Asked<'a> {
    workers: &'a Workers,
    account: i64,
}

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        if let Some((now, ..)) = held(&self.workers.asking).get_mut(&self.account) {
            *now = now.saturating_sub(1);
        }
    }
}

/// The network's clock, as the last round read it for all sales: nobody at
/// work on one waits for it.
fn clock(app: &App) -> Result<Clock> {
    if app.workers().eager() {
        return app.payments().clock();
    }
    app.workers().clock_now().ok_or_else(|| anyhow!("the Orien network's clock can't be read right now"))
}

/// How the operator is told which order it is about.
fn named(sale: &Sale) -> String {
    format!("Sell order #{} ({} ORN listed)", sale.offer, crate::store::orn(sale.listed))
}

fn tell(app: &App, account: i64, address: Option<String>, body: impl Into<String>, offer: i64) {
    app.tell(crate::push::Event { account, address, body: body.into(), kind: "swap", open: serde_json::json!({ "swap": offer }) });
}

/// Tells a seller in a message from Orien, which every wallet shows, and on
/// their phone.
fn message(app: &App, sale: &Sale, body: &str) {
    if let Err(error) = app.store_lock().message_from_orien(sale.seller, body) {
        eprintln!("sell order {}: cannot message its seller: {error:#}", sale.offer);
    }
    tell(app, sale.seller, Some(sale.wallet.to_string()), body, sale.offer);
}

/// Works on sale `id` for as long as there is something to do now, after
/// whoever is at work on it.
fn work(app: &App, id: i64) {
    let cell = app.workers().sale(id);
    let mut local = held(&cell);
    work_on(app, id, &mut local);
}

fn work_on(app: &App, id: i64, local: &mut Local) {
    let mut failed = false;
    // Far more than any sale needs: only a mistake would go on for ever.
    for _ in 0..500 {
        match once_on(app, id, local) {
            Ok(true) => {}
            Ok(false) => break,
            Err(error) => {
                eprintln!("sell order {id}: {}", solana::hidden(&format!("{error:#}")));
                failed = true;
                break;
            }
        }
    }
    (local.given, local.unread) = (None, None);
    let rests = app.store_lock().rests(id).unwrap_or(Some(Duration::from_secs(READ_SECONDS)));
    match rests {
        None => app.workers().forget(id),
        Some(rests) => {
            let rests = if failed { rests.max(Duration::from_secs(15)) } else { rests };
            held(&app.workers().rests).insert(id, (Instant::now(), Instant::now() + rests));
        }
    }
}

/// A sale's thread, in `Workers::at_work` for as long as it lives.
struct Turn {
    app: Arc<App>,
    id: i64,
    over: bool,
}

impl Turn {
    /// Whether to go over the sale once more, asked for meanwhile. Else this
    /// turn is over, and the next one who asks gets a new thread.
    fn again(&mut self) -> bool {
        let mut at_work = held(&self.app.workers().at_work);
        if let Some(again) = at_work.get_mut(&self.id).filter(|again| **again) {
            *again = false;
            return true;
        }
        at_work.remove(&self.id);
        self.over = true;
        false
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        if !self.over {
            held(&self.app.workers().at_work).remove(&self.id);
        }
    }
}

/// Gives sale `id` a thread of its own, unless it has one, which `again` has
/// go over it once more. False when there are too many.
fn start(app: &Arc<App>, id: i64, again: bool) -> bool {
    {
        let mut at_work = held(&app.workers().at_work);
        if let Some(more) = at_work.get_mut(&id) {
            *more |= again;
            return true;
        }
        if at_work.len() >= BUSY_AT_ONCE {
            return false;
        }
        at_work.insert(id, false);
    }
    let mut turn = Turn { app: app.clone(), id, over: false };
    let thread = std::thread::Builder::new().name("sale".into()).spawn(move || {
        loop {
            work(&turn.app, turn.id);
            if !turn.again() {
                break;
            }
        }
    });
    if let Err(error) = &thread {
        eprintln!("sell order {id}: cannot start work on it: {error}");
    }
    thread.is_ok()
}

/// Starts work on a sale at once, rather than at the next round. However
/// often it is asked for, one thread does it.
pub fn kick(app: &Arc<App>, id: i64) {
    if app.workers().running.load(Ordering::Relaxed) && !start(app, id, true) {
        // The next round has it, also when nothing of it is under way.
        held(&app.workers().rests).remove(&id);
    }
}

/// One round over every sale, one after the other: for tests.
#[doc(hidden)]
pub fn once(app: &App) {
    take_down(app);
    lapse(app);
    let ids = app.store_lock().sales_at_work().unwrap_or_default();
    for id in ids {
        work(app, id);
    }
}

/// Buyers whose time to pay ran out are counted, also when nobody looks at
/// the board.
fn lapse(app: &App) {
    if let Err(error) = app.store_lock().lapse_swaps() {
        eprintln!("cannot end the takes whose time ran out: {error:#}");
    }
}

/// One round over the sales. Those with something under way go first, each
/// in a thread of its own; the others, however many, share a few threads that
/// ask the network once for each wallet, and only when it is time to.
fn round(app: &Arc<App>) {
    lapse(app);
    let workers = app.workers();
    let (busy, selling) = {
        let store = app.store_lock();
        (store.busy_sales(), store.wallets_selling())
    };
    let (mut busy, selling) = match (busy, selling) {
        (Ok(busy), Ok(selling)) => (busy, selling),
        (Err(error), _) | (_, Err(error)) => return eprintln!("cannot read the sales of locked ORN: {error:#}"),
    };
    // Parts just taken, then whichever waited longest: with too many at once
    // each has its turn.
    let rests = held(&workers.rests).clone();
    busy.sort_by_key(|(id, new)| (!new, rests.get(id).map(|(last, _)| *last)));
    let start_busy = || busy.iter().all(|(id, _)| start(app, *id, false));
    // The clock is read here once, for all. While the last reading is good,
    // nothing under way waits for that either.
    let ready = workers.clock_now().is_some();
    if ready {
        start_busy();
    }
    let read = app.payments().clock();
    match read {
        Ok(clock) => {
            *held(&workers.clock) = Some((Instant::now(), clock));
            app.alerts().fine("locked sells clock", "The Orien network's clock can be read again.");
        }
        Err(error) => app.alerts().trouble_after(
            "locked sells clock",
            format!("Sales of locked ORN wait: the Orien network's clock can't be read: {error:#}"),
            Duration::from_secs(STUCK_SECONDS),
        ),
    }
    if workers.clock_now().is_some() {
        if !ready {
            start_busy();
        }
        read_quiet(app, &busy.iter().map(|(id, _)| *id).collect(), selling, &rests);
    }
    take_down(app);
}

/// Has the wallets read whose sales are due, those that waited longest first.
fn read_quiet(app: &Arc<App>, busy: &HashSet<i64>, selling: Vec<(i64, String)>, rests: &HashMap<i64, (Instant, Instant)>) {
    let (workers, now) = (app.workers(), Instant::now());
    // Each wallet with when the first of its sales was due; None: never read.
    let mut wallets: HashMap<String, (Option<Instant>, bool, Vec<i64>)> = HashMap::new();
    for (id, wallet) in selling.into_iter().filter(|(id, _)| !busy.contains(id)) {
        let due = rests.get(&id).map(|(_, due)| *due);
        let one = wallets.entry(wallet).or_insert((due, false, Vec::new()));
        one.0 = one.0.min(due);
        one.1 |= due.is_none_or(|due| due <= now);
        one.2.push(id);
    }
    let mut due: Vec<_> = wallets.into_iter().filter(|(_, (_, due, _))| *due).collect();
    due.sort_by_key(|(_, (since, ..))| *since);
    let waiting = {
        let reading = held(&workers.reading).clone();
        let mut queue = held(&workers.queue);
        *queue = due.into_iter().filter_map(|(wallet, (.., ids))| Some((wallet.parse().ok()?, ids))).filter(|(wallet, _)| !reading.contains(wallet)).collect();
        queue.len()
    };
    for _ in 0..waiting.min(QUIET_AT_ONCE) {
        if workers.readers.fetch_add(1, Ordering::Relaxed) >= QUIET_AT_ONCE {
            workers.readers.fetch_sub(1, Ordering::Relaxed);
            break;
        }
        let reader = Reader { app: app.clone(), wallet: None };
        if let Err(error) = std::thread::Builder::new().name("sales".into()).spawn(move || reader.read_all()) {
            eprintln!("cannot start reading the sales of locked ORN: {error}");
        }
    }
}

/// A thread that reads the wallets in the queue.
struct Reader {
    app: Arc<App>,
    wallet: Option<AccountId>,
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.done();
        self.app.workers().readers.fetch_sub(1, Ordering::Relaxed);
    }
}

impl Reader {
    fn done(&mut self) {
        if let Some(wallet) = self.wallet.take() {
            held(&self.app.workers().reading).remove(&wallet);
        }
    }

    fn read_all(mut self) {
        loop {
            let next = held(&self.app.workers().queue).pop_front();
            let Some((wallet, ids)) = next else { return };
            if held(&self.app.workers().reading).insert(wallet) {
                self.wallet = Some(wallet);
                read_wallet(&self.app, &wallet, &ids);
                self.done();
            }
        }
    }
}

/// Asks the network once what this wallet has for sale, and goes over those
/// of its sales with it.
fn read_wallet(app: &App, wallet: &AccountId, ids: &[i64]) {
    let asked = Instant::now();
    let selling = app.payments().sales(wallet).map(Arc::new).map_err(|error| format!("cannot read what {wallet} has for sale: {error:#}"));
    for id in ids {
        let cell = app.workers().sale(*id);
        let mut local = match cell.try_lock() {
            Ok(local) => local,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            // Whoever is at work on it reads it too.
            Err(std::sync::TryLockError::WouldBlock) => continue,
        };
        match &selling {
            Ok(selling) => local.given = Some((asked, selling.clone())),
            Err(why) => local.unread = Some(why.clone()),
        }
        work_on(app, *id, &mut local);
    }
}

/// Runs the sales for as long as this program does. Another program on the
/// same data waits until this one ends.
pub fn watch(app: Arc<App>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(ROUND);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut held: Option<std::fs::File> = None;
        loop {
            tick.tick().await;
            if held.is_none() {
                match only_one(&app) {
                    Ok(file) => held = Some(file),
                    Err(error) => {
                        app.alerts().trouble_after("locked sells", format!("Sales of locked ORN aren't running: {error:#}"), Duration::from_secs(120));
                        continue;
                    }
                }
                app.workers().running.store(true, Ordering::Relaxed);
                app.alerts().fine("locked sells", "Sales of locked ORN are running.");
            }
            if app.seller().is_some() && !app.store_lock().has_sale_key() {
                app.alerts().trouble("locked sells key", "No ORN can be listed and no sale of locked ORN goes on: the sale key is missing, or isn't the one the sales were sealed with. Put it back and restart the Market. Nothing is lost meanwhile.".into());
            }
            let app = app.clone();
            let _ = tokio::task::spawn_blocking(move || round(&app)).await;
        }
    });
}

/// The lock that keeps a second program on the same data from running the
/// sales too: held until this one ends, however it ends.
fn only_one(app: &App) -> Result<std::fs::File> {
    let path = app.data_dir().join("locked-sells.lock");
    let file = std::fs::File::options().create(true).truncate(false).write(true).open(&path).with_context(|| format!("cannot open {}", path.display()))?;
    file.try_lock().map_err(|_| anyhow!("another program is running them"))?;
    Ok(file)
}

fn switch(app: &App) -> PathBuf {
    app.data_dir().join(SWITCH)
}

/// Whether new sell orders must lock their ORN: the file is there, looked at
/// afresh each time, and the network took sales while it was. Asks nobody.
pub fn required(app: &App) -> bool {
    // A file that can't be looked at counts as there.
    switch(app).try_exists().unwrap_or(true) && app.store_lock().switched().is_ok_and(|started| started.is_some())
}

/// `required`, asking the network the first time whether it takes sales yet:
/// until it does, the file changes nothing.
pub fn must_lock(app: &App) -> bool {
    if !switch(app).try_exists().unwrap_or(true) {
        return false;
    }
    if required(app) {
        return true;
    }
    let workers = app.workers();
    {
        let mut asked = workers.switch_asked.lock().unwrap_or_else(|e| e.into_inner());
        if !workers.eager() && asked.is_some_and(|at| at.elapsed() < Duration::from_secs(10)) {
            return false;
        }
        *asked = Some(Instant::now());
    }
    // Any account will do: what matters is whether sales are open.
    match app.payments().sales(&Hash32([0; 32])) {
        Ok(selling) if selling.open() => match app.store_lock().switch_now() {
            Ok(()) => true,
            Err(error) => {
                eprintln!("cannot note that sell orders must lock their ORN: {error:#}");
                false
            }
        },
        Ok(_) => {
            if !workers.switch_early.swap(true, Ordering::Relaxed) {
                eprintln!("{SWITCH} is there, but the Orien network doesn't take sales yet: it changes nothing until it does");
            }
            false
        }
        Err(_) => false,
    }
}

/// Once sell orders must lock their ORN, those that didn't stay up for a week
/// more and then come down, and their sellers are told of both. Parts being
/// traded finish; one that falls through after the week comes down on a later
/// round. Buy orders are left alone.
fn take_down(app: &App) {
    if !must_lock(app) {
        return;
    }
    let told = {
        let store = app.store_lock();
        store.switched().and_then(|started| started.map_or(Ok(Vec::new()), |started| store.old_offers(started)))
    };
    let told = match told {
        Ok(told) => told,
        Err(error) => return eprintln!("cannot see to the old sell orders: {error:#}"),
    };
    for (seller, body) in told {
        app.tell(crate::push::Event { account: seller, address: None, body, kind: "swap", open: serde_json::json!({}) });
    }
}

/// The next thing to do for a sale: whether something was done, so there may
/// be more. Only whoever holds the sale's `Local` may call it.
fn once_on(app: &App, id: i64, local: &mut Local) -> Result<bool> {
    let Some(sale) = app.store_lock().sale(id)? else { return Ok(false) };
    // Without its secrets nothing can be done for it, and nothing is given up
    // either: it goes on once the key is back.
    if sale.state == "over" || sale.shut {
        return Ok(false);
    }
    // An order signed and not final comes before anything else: the agent
    // can sign no other.
    let unfinished = app.store_lock().unfinished_order(id)?;
    if let Some(order) = unfinished {
        // The swaps of parts already made don't wait for it.
        let moved = parts(app, &sale, local)?;
        return Ok(send(app, &sale, &order, local)? || moved);
    }
    if sale.state == "locking" {
        return look(app, &sale, local);
    }
    let clock = clock(app)?;
    let new = app.store_lock().parts_in(id, "new")?;
    let eager = app.workers().eager();
    let stale = local.given.is_some() || local.read.is_none_or(|(at, epoch)| epoch < clock.epoch || at.elapsed() >= Duration::from_secs(READ_SECONDS));
    // At once when it was just withdrawn.
    let ending = sale.state == "closing" && !sale.stuck && local.ending.is_none_or(|at| at.elapsed() >= Duration::from_secs(10));
    if stale || ending || eager || !new.is_empty() {
        let epoch = match read(app, &sale, local) {
            Ok(epoch) => epoch,
            // Buyers' SOL already locked don't wait for that.
            Err(error) => {
                for _ in 0..8 {
                    if !parts(app, &sale, local)? {
                        break;
                    }
                }
                return Err(error);
            }
        };
        let sale = app.store_lock().sale(id)?.ok_or_else(|| anyhow!("the sale is gone"))?;
        // Asked for first, so the store isn't held while the part is made.
        let new = app.store_lock().parts_in(id, "new")?;
        if let Some(part) = new.first() {
            return hand_out(app, &sale, part, epoch.max(clock.latest), epoch, local);
        }
        if sale.state == "closing" {
            local.ending = Some(Instant::now());
            if give_back(app, &sale, epoch, local)? {
                return Ok(true);
            }
        }
    }
    parts(app, &sale, local)
}

/// What the sale's wallet has for sale: as it was just asked for all of the
/// wallet's sales, unless the sale's agent did something since, or else asked
/// now.
///
/// An answer for all of them may be from before this one's ORN were locked:
/// that they are gone counts only when asked for it alone.
fn selling(app: &App, sale: &Sale, local: &mut Local) -> Result<Arc<Selling>> {
    if let Some(why) = local.unread.take() {
        bail!(why);
    }
    match local.given.take() {
        Some((asked, selling))
            if local.changed.is_none_or(|changed| changed < asked) && (sale.state == "locking" || found(&selling, sale).is_some()) =>
        {
            Ok(selling)
        }
        _ => Ok(Arc::new(app.payments().sales(&sale.wallet)?)),
    }
}

/// This sale, in what the network says its wallet has for sale.
fn found<'a>(selling: &'a Selling, sale: &Sale) -> Option<&'a (u64, orien_ledger::Sale, u64)> {
    selling.sales.iter().find(|(seq, there, _)| there.agent == sale.agent && sale.seq.is_none_or(|known| known == *seq))
}

/// Reads the sale from the network, once every order of its agent is final,
/// and settles what follows from it. Gives the epoch.
fn read(app: &App, sale: &Sale, local: &mut Local) -> Result<u64> {
    let payments = app.payments();
    let selling = selling(app, sale, local)?;
    let there = found(&selling, sale).map(|(_, there, _)| there).filter(|there| there.root == sale.root);
    let fees = payments.fees();
    let ends = {
        let store = app.store_lock();
        store.sale_read(sale, there, selling.epoch, &fees)?;
        local.read = Some((Instant::now(), selling.epoch));
        if sale.state != "open" {
            None
        } else if there.is_none_or(|there| there.withdrawn) {
            Some("withdrawn")
        } else if there.is_some_and(|there| there.until < selling.epoch + LAST_EPOCHS) {
            Some("time")
        } else if store.account(sale.seller)?.is_none() || store.is_suspended(sale.seller)? {
            Some("account")
        } else if store.free_secrets(sale.offer, there.map_or(0, |there| there.used))?.len() <= store.parts_in(sale.offer, "new")?.len() {
            Some("parts")
        } else if store.parts_under_way(sale.offer)? == 0 && !store.db.query_row("SELECT EXISTS (SELECT 1 FROM swap_offers WHERE sale = ?1 AND state = 'open')", [sale.offer], |r| r.get::<_, bool>(0))? {
            Some("sold")
        } else {
            None
        }
    };
    let ended = match ends {
        Some(why) if app.store_lock().close_sale(sale.offer, why)? => Some(why),
        _ => None,
    };
    if let Some(why) = ended {
        let words = match why {
            "withdrawn" => "You took back the ORN of your sell order, so it's off the Exchange.",
            "time" => "Your sell order's time is up. The ORN that didn't sell are coming back to your wallet. List them again any time.",
            "parts" => "Your sell order was bought in 64 parts, the most one order can have. The ORN left are coming back to your wallet. List them again any time.",
            _ => "",
        };
        if !words.is_empty() {
            message(app, sale, words);
        }
    }
    if local.opened.is_some_and(|at| at.elapsed() >= Duration::from_secs(READ_SECONDS / 2) || app.workers().eager()) && uncovered(app, sale) {
        local.opened = None;
    }
    Ok(selling.epoch)
}

/// A seller who lists ORN they had up for sale before, and which now are
/// locked, has less left for the old offers that locked nothing. Those their
/// free balance doesn't cover come down, the newest kept first, so that no
/// buyer takes one and waits for nothing. While the balance can't be read
/// they all stay, and this gives false.
fn uncovered(app: &App, sale: &Sale) -> bool {
    let wallet = sale.wallet.to_string();
    let old = app.store_lock().unlocked_from(sale.seller, &wallet).unwrap_or_default();
    if old.is_empty() {
        return true;
    }
    let mut left = match app.payments().free_balance(&sale.wallet) {
        Ok(left) => left,
        Err(error) => {
            eprintln!("sell order {}: cannot read what its seller has left: {error:#}", sale.offer);
            return false;
        }
    };
    for (id, orn) in old {
        if orn <= left {
            left -= orn;
        } else if let Err(error) = app.store_lock().close_unlocked(id) {
            eprintln!("cannot take sell order {id} down, whose ORN are locked in {}: {error:#}", sale.offer);
        }
    }
    true
}

/// Looks for a sale whose seller is locking the ORN now.
fn look(app: &App, sale: &Sale, local: &mut Local) -> Result<bool> {
    let age = now().saturating_sub(sale.created);
    let every = match age {
        0..=300 => 4,
        301..=APPEARS_SECONDS => 30,
        _ => 300,
    };
    if !app.workers().eager() && local.given.is_none() && local.looked.is_some_and(|at| at.elapsed() < Duration::from_secs(every)) {
        return Ok(false);
    }
    local.looked = Some(Instant::now());
    let payments = app.payments();
    let selling = selling(app, sale, local)?;
    let Some((seq, there, _)) = found(&selling, sale) else {
        // Still looked for a while after the offer went: ORN locked late must
        // come back.
        let store = app.store_lock();
        if age > APPEARS_SECONDS {
            store.sale_never_came(sale.offer)?;
        }
        if age > APPEARS_SECONDS + LATE_SECONDS {
            store.sale_over(sale.offer)?;
        }
        return Ok(false);
    };
    let length = payments.epoch_seconds().unwrap_or(3600).max(1);
    let least = selling.epoch + LEAST_SECONDS.div_ceil(length).max(LAST_EPOCHS + 1);
    let opens = there.root == sale.root
        && !there.withdrawn
        && there.used == 0
        && there.left >= (sale.listed as i128 + payments.fees().reserve(sale.listed) as i128)
        && there.until >= least;
    // What was said before the ORN were locked is out of date.
    local.changed = Some(Instant::now());
    if app.store_lock().sale_found(sale, *seq, there, opens)? {
        // Their balance may show it only in a moment: once more a little later.
        uncovered(app, sale);
        local.opened = Some(Instant::now());
    }
    Ok(true)
}

/// Whether the network has orders of the sale's agent this server knows
/// nothing of: its database was put back from an older copy. The next number
/// was signed with already, and a second order under it could be taken for the
/// first. So the agent signs no more. Asked once, before the first order
/// signed since this server started.
fn behind(app: &App, sale: &Sale, local: &mut Local) -> Result<bool> {
    if local.checked {
        return Ok(false);
    }
    let there = app.payments().next_order_agreed(&sale.agent)?;
    {
        let store = app.store_lock();
        let next = store.next_agent_order(&sale.agent)?;
        if there <= next {
            local.checked = true;
            return Ok(false);
        }
        store.agent_stuck(sale.offer)?;
        store.close_sale(sale.offer, "stuck")?;
    }
    stopped(app, sale, "the network has orders of it that this database doesn't, so an older copy was put back");
    Ok(true)
}

/// Tells the operator and the seller that a sale can't go on.
fn stopped(app: &App, sale: &Sale, why: &str) {
    app.alerts().event(format!("🔴 {} can't go on: {why}. Its seller has to take the ORN left back in their wallet.", named(sale)));
    message(app, sale, "Your sell order had to stop. Cancel it in Orien Wallet to get the ORN left back.");
}

/// Signs the part of the sale someone took, for them alone, and sends it.
/// `latest` is the epoch by the clock, `epoch` the network's.
fn hand_out(app: &App, sale: &Sale, part: &Part, latest: u64, epoch: u64, local: &mut Local) -> Result<bool> {
    let payments = app.payments();
    let fees = payments.fees();
    let until = (latest + ORN_EPOCHS + if part.slow { SLOW_EPOCHS } else { 0 }).min(sale.until);
    let withdrawn = sale.why.as_deref() == Some("withdrawn");
    let free = app.store_lock().free_secrets(sale.offer, sale.used)?;
    let enough = sale.left >= part.orn.saturating_add(part_fee(&fees, part.orn)) && part.orn > fees.min;
    let fits = !sale.stuck && !sale.gone && !withdrawn && enough && until >= latest + BUYER_EPOCHS;
    let (Some(index), Some(secrets), Some(seed), Some(seq), true) = (free.first(), &sale.secrets, sale.seed, sale.seq, fits) else {
        let buyer = app.store_lock().drop_part(part)?;
        if let Some(buyer) = buyer {
            tell(app, buyer, Some(part.buyer.clone()), "That sell order ended before your ORN were locked. Nothing was paid. Take another one.", part.row);
        }
        return Ok(true);
    };
    let tree = Secrets::from_secrets(secrets).filter(|tree| tree.root() == sale.root).ok_or_else(|| anyhow!("the sale's secrets are damaged"))?;
    let to: AccountId = part.buyer.parse().map_err(|_| anyhow!("the buyer's address is damaged"))?;
    let agent = Agent::from_seed(seed);
    if agent.address() != sale.agent {
        bail!("the sale's agent is damaged");
    }
    let kind = Kind::Part { seller: sale.wallet, seq, index: *index, hash: tree.hash(*index as usize), proof: tree.proof(*index as usize), until };
    if behind(app, sale, local)? {
        return Ok(true);
    }
    let network = payments.network();
    let (number, signed) = {
        // Signed and written down in one go: its buyer may drop it any time
        // before, and then this number must stay unsigned.
        let store = app.store_lock();
        if store.part(part.id)?.state != "new" {
            return Ok(true);
        }
        let number = store.next_agent_order(&sale.agent)?;
        let signed = agent.sign(&network, &fees, kind, number, to, part.orn);
        store.keep_order(sale.offer, &signed, Some(part.id), epoch)?;
        (number, signed)
    };
    send(app, sale, &Unfinished { seq: number, signed, part: Some(part.id), epoch, created: now() }, local)
}

/// Gives back what is left of a sale that is ending, once nobody is buying
/// from it, or at once when that is more than its parts' fees. Whether it did
/// something.
fn give_back(app: &App, sale: &Sale, epoch: u64, local: &mut Local) -> Result<bool> {
    let payments = app.payments();
    let fees = payments.fees();
    let busy = app.store_lock().parts_under_way(sale.offer)?;
    // What the fees may still take waits for the last part.
    let much = sale.left > fees.min && (busy == 0 || sale.left > fees.reserve(sale.listed));
    if much && !sale.stuck && !sale.gone {
        let (Some(seed), Some(seq)) = (sale.seed, sale.seq) else { bail!("the sale's agent is missing") };
        let agent = Agent::from_seed(seed);
        if agent.address() != sale.agent {
            bail!("the sale's agent is damaged");
        }
        if behind(app, sale, local)? {
            return Ok(true);
        }
        let network = payments.network();
        let (number, signed) = {
            let store = app.store_lock();
            let number = store.next_agent_order(&sale.agent)?;
            let signed = agent.sign(&network, &fees, Kind::Return { seq }, number, sale.wallet, sale.left - fees.min);
            store.keep_order(sale.offer, &signed, None, epoch)?;
            (number, signed)
        };
        send(app, sale, &Unfinished { seq: number, signed, part: None, epoch, created: now() }, local)?;
        return Ok(true);
    }
    if much && sale.stuck {
        // Only its seller, or its time, can bring it back.
        return Ok(false);
    }
    let store = app.store_lock();
    let closed = store.returned(sale.offer)?;
    if busy == 0 {
        store.sale_over(sale.offer)?;
        return Ok(true);
    }
    Ok(closed)
}

/// Sends an order that isn't final yet, and what follows once it is.
fn send(app: &App, sale: &Sale, order: &Unfinished, local: &mut Local) -> Result<bool> {
    let sent = send_now(app, sale, order);
    // Whatever the network said of the sale before is out of date.
    (local.read, local.changed) = (None, Some(Instant::now()));
    sent
}

fn send_now(app: &App, sale: &Sale, order: &Unfinished) -> Result<bool> {
    let payments = app.payments();
    let trouble = format!("sell order {}", sale.offer);
    if let Err(error) = payments.send_order(&order.signed) {
        // Its answer may only be lost: past its number, it is final, since
        // no other order was ever signed with it.
        if payments.next_order(&sale.agent)? <= order.seq {
            if let Some(why) = never(app, sale, order)? {
                return give_up(app, sale, order, why);
            }
            if now().saturating_sub(order.created) >= STUCK_SECONDS {
                app.alerts().trouble(&trouble, format!("{} is stuck: its order {} has not gone through for {} min: {error:#}", named(sale), order.seq, now().saturating_sub(order.created) / 60));
            }
            return Err(error.context("an order isn't final yet; it is sent again"));
        }
    }
    app.alerts().fine(&trouble, &format!("{} goes on.", named(sale)));
    let made = match (order.part, &order.signed.order.kind) {
        (Some(id), Kind::Part { index, until, .. }) => {
            let part = app.store_lock().part(id)?;
            let secret = sale.secrets.as_ref().and_then(|all| all.get(*index as usize)).ok_or_else(|| anyhow!("the part's secret is missing"))?;
            let seller = app.seller().ok_or_else(|| anyhow!("no Solana key is set for sales"))?;
            let lock = LockRef { from: sale.agent, seq: order.seq };
            let swap = SolSwap::sell_locked(&seller.cluster, order.signed.order.to, part.orn, part.lamports, &sale.payout, &seller.fee_secret, lock, *secret, *until)?;
            Some((id, bare(&swap)?))
        }
        _ => None,
    };
    app.store_lock().order_over(&sale.agent, order.seq, false, made)?;
    Ok(true)
}

/// Why an order that isn't final can never be: the network refuses it for
/// good. Asked only in an epoch after the one it was signed in.
fn never(app: &App, sale: &Sale, order: &Unfinished) -> Result<Option<&'static str>> {
    let selling = app.payments().sales(&sale.wallet)?;
    if selling.epoch <= order.epoch {
        return Ok(None);
    }
    let there = found(&selling, sale);
    Ok(match (there, &order.signed.order.kind) {
        (None, _) => Some("the sale is gone"),
        (Some((_, there, _)), Kind::Part { .. }) if there.withdrawn => Some("its seller withdrew the sale"),
        (Some(_), Kind::Part { until, .. }) if selling.epoch + 2 > *until => Some("it was signed too long ago"),
        _ => None,
    })
}

/// The agent's order can never be final, so it can sign no more. The buyer
/// it was for paid nothing; what is left of the sale comes back when its
/// seller withdraws it, or at its time.
fn give_up(app: &App, sale: &Sale, order: &Unfinished, why: &str) -> Result<bool> {
    let gone = why != "it was signed too long ago";
    let (buyer, part) = {
        let store = app.store_lock();
        store.order_over(&sale.agent, order.seq, true, None)?;
        store.agent_stuck(sale.offer)?;
        store.close_sale(sale.offer, if gone { "withdrawn" } else { "stuck" })?;
        match order.part {
            Some(part) => {
                let part = store.part(part)?;
                (store.drop_part(&part)?, Some(part))
            }
            None => (None, None),
        }
    };
    if let (Some(buyer), Some(part)) = (buyer, part) {
        tell(app, buyer, Some(part.buyer), "That sell order ended before your ORN were locked. Nothing was paid. Take another one.", part.row);
    }
    if !gone {
        stopped(app, sale, why);
    }
    Ok(true)
}

/// A swap as it is saved: without the secret and the fee key, which are kept
/// where they belong.
fn bare(swap: &SolSwap) -> Result<String> {
    let mut swap = swap.clone();
    swap.secret = None;
    swap.fee = String::new();
    Ok(serde_json::to_string(&swap)?)
}

/// Moves the swaps of a sale's parts along. Whether one changed.
fn parts(app: &App, sale: &Sale, local: &mut Local) -> Result<bool> {
    let made = app.store_lock().parts_in(sale.offer, "made")?;
    let mut moved = false;
    for part in made {
        match run(app, sale, &part, local) {
            Ok(changed) => moved |= changed,
            Err(error) => {
                let trouble = format!("sale part {}", part.id);
                let text = solana::hidden(&format!("{error:#}"));
                eprintln!("sell order {}, part {}: {text}", sale.offer, part.id);
                app.alerts().trouble_after(&trouble, format!("{}, part {}: {text}", named(sale), part.id), Duration::from_secs(STUCK_SECONDS));
            }
        }
    }
    Ok(moved)
}

/// Moves one part's swap along: whether it changed.
fn run(app: &App, sale: &Sale, part: &Part, local: &mut Local) -> Result<bool> {
    let seller = app.seller().ok_or_else(|| anyhow!("no Solana key is set for sales"))?;
    let saved = part.swap.as_deref().ok_or_else(|| anyhow!("its swap is missing"))?;
    let mut swap: SolSwap = serde_json::from_str(saved).context("its swap is damaged")?;
    let index = part.index.ok_or_else(|| anyhow!("its secret's number is missing"))?;
    let secret = *sale.secrets.as_ref().and_then(|all| all.get(index as usize)).ok_or_else(|| anyhow!("its secret is missing"))?;
    let row = app.store_lock().taken_row(part.row)?;
    // Everything said about this part must say the same: a mistake anywhere
    // stops it here, before anyone is paid.
    let same = swap.payout == sale.payout
        && part.payout == sale.payout
        && swap.buyer.to_string() == part.buyer
        && (swap.orn, swap.lamports, swap.until) == (part.orn, part.lamports, part.until)
        && swap.lock == part.seq.map(|seq| LockRef { from: sale.agent, seq })
        && swap.hash == orien_ledger::lock_hash(&secret)
        && row.as_ref().filter(|row| row.taker.is_some()).is_none_or(|row| {
            row.payout.as_deref() == Some(sale.payout.as_str())
                && row.taker_address.as_deref() == Some(part.buyer.as_str())
                && (row.orn, row.lamports) == (part.orn, part.lamports)
        });
    if !same {
        bail!("its records don't agree, so it is stopped");
    }
    (swap.secret, swap.fee) = (Some(secret), hex::encode(seller.fee_secret));
    let clock = clock(app)?;
    if swap.stage == SolStage::WaitingForReply {
        return wait_for_reply(app, sale, part, row, swap, &clock);
    }
    let eager = app.workers().eager();
    let pause = match &swap.stage {
        SolStage::WaitingForSol if now().saturating_sub(part.updated) > KEEN_SECONDS => 30,
        SolStage::Done if now().saturating_sub(part.updated) > 120 => 20,
        _ => 3,
    };
    if !eager && local.stepped.get(&part.id).is_some_and(|at| at.elapsed() < Duration::from_secs(pause)) {
        return Ok(false);
    }
    local.stepped.insert(part.id, Instant::now());
    let payments = app.payments();
    let orien = Sells { payments: payments.as_ref(), agent: sale.agent, clock };
    let before = swap.clone();
    let mut stepped = Ok(());
    let sol = Seen { sol: seller.sol.as_ref(), lock: RefCell::new(None) };
    if swap.stage == SolStage::WaitingForSol && look_for_sol(app, part, &mut swap, &sol, &orien.clock)? {
        // Taken with the secret, so everyone can see it: by this server just
        // before it stopped, or by the seller themselves. The buyer paid, and
        // gets the ORN now, not in the few minutes their own wallet is given
        // otherwise.
        swap.paid_at = swap.paid_at.map(|at| at - orien_swap::sol::DELIVER_AFTER_SECONDS);
        stepped = swap.step(&sol, &orien);
    }
    // Their own wallet mostly claims the ORN within seconds. Seen at once,
    // so that what the sale has left over doesn't wait for it.
    if swap.stage == SolStage::Done
        && !swap.orn_delivered
        && let Some(lock) = swap.lock
        && payments.lock_waiting(&lock.from, lock.seq).is_ok_and(|waiting| waiting == Some(false))
    {
        swap.orn_delivered = true;
    } else if swap.stage == before.stage {
        stepped = swap.step(&sol, &orien);
    }
    let changed = bare(&swap)? != saved;
    if changed {
        app.store_lock().save_part_swap(part.id, &bare(&swap)?)?;
    }
    // A lock good enough to be claimed is a payment, whatever becomes of it.
    if !part.paid && matches!(swap.stage, SolStage::Claiming | SolStage::Done) {
        app.store_lock().part_paid(part.id)?;
    }
    let trouble = format!("sale part {}", part.id);
    // Both also when it was saved like this and the server stopped before it
    // went on.
    if let SolStage::Cancelled { why } = &swap.stage {
        fell_through(app, sale, part, &swap, why)?;
        return Ok(true);
    }
    if swap.stage == SolStage::Done && local.paid.insert(part.id) {
        paid(app, sale, part);
    }
    if swap.finished() {
        delivered(app, sale, part, &swap)?;
        local.stepped.remove(&part.id);
        app.alerts().fine(&trouble, &format!("{}, part {} is done.", named(sale), part.id));
        return Ok(true);
    }
    let late = matches!(swap.stage, SolStage::Claiming) && swap.deadline.is_some_and(|deadline| now() as i64 > deadline)
        || swap.stage == SolStage::Done && swap.paid_at.is_some_and(|at| now() as i64 > at + 3 * orien_swap::sol::DELIVER_AFTER_SECONDS);
    if late {
        app.alerts().trouble(&trouble, format!("{}, part {} is stuck: {} ORN for {:.4} SOL, {:?}.", named(sale), part.id, crate::store::orn(part.orn), part.lamports as f64 / 1e9, swap.stage));
    } else if stepped.is_ok() {
        app.alerts().fine(&trouble, &format!("{}, part {} goes on.", named(sale), part.id));
    }
    stepped.map(|()| changed && swap.stage != before.stage)
}

/// Whether the buyer's SOL are locked, or were and are gone: with the secret,
/// which shows that the seller has them, the swap is done, and this gives
/// true. A seller's wallet knows the secrets too, and can take the SOL before
/// this server ever sees them locked. Keeps the answer for the swap's own
/// step, and what it says of whether the buyer paid.
fn look_for_sol(app: &App, part: &Part, swap: &mut SolSwap, sol: &Seen, clock: &Clock) -> Result<bool> {
    let at = solana::address(swap.sol_lock.as_deref().ok_or_else(|| anyhow!("no SOL lock yet"))?)?;
    let lock = sol.sol.lock(&at);
    let missing = match &lock {
        Ok(lock) => lock.is_none(),
        Err(error) => solana::one_says_missing(error),
    };
    // Not knowing whether it was claimed, nothing else is done about it.
    let claimed = missing && swap.found_claimed(sol.sol)?;
    if let Ok(lock) = &lock {
        // What an agreed lock is, besides in time: it lasts an hour from when
        // it was made, which was after the last look.
        let since = part.looked.map_or(BLIND_SECONDS, |before| now().saturating_sub(before)) as i64;
        // Never to be taken when it was made: the ORN have to stay locked for
        // an hour after it. A minute more, for clocks that don't agree.
        let latest = now() as i64 + clock.until(part.until) as i64 - orien_swap::sol::MARGIN_SECONDS + 60;
        let agreed = lock.as_ref().is_some_and(|lock| {
            lock.hash == swap.hash
                && solana::text(&lock.seller) == swap.payout
                && lock.amount >= swap.lamports
                && lock.deadline <= latest
                && lock.deadline - now() as i64 + since + orien_swap::sol::SAFETY_SECONDS >= orien_swap::sol::SOL_LOCK_SECONDS
        });
        app.store_lock().part_looked(part, agreed || claimed)?;
    } else if claimed {
        app.store_lock().part_looked(part, true)?;
    }
    *sol.lock.borrow_mut() = Some((at, lock));
    Ok(claimed)
}

/// A part whose buyer hasn't answered: gives them the offer code, takes
/// their reply in, or lets the part lapse with their take.
fn wait_for_reply(app: &App, sale: &Sale, part: &Part, row: Option<Row>, mut swap: SolSwap, clock: &Clock) -> Result<bool> {
    let store = app.store_lock();
    let taken = row.filter(|row| row.taker.is_some() && matches!(row.state.as_str(), "held" | "swapping"));
    let Some(row) = taken else {
        // Their take ended, or their account did. The ORN come back.
        store.set_part(part.id, "lapsed")?;
        return Ok(true);
    };
    if let Some(reply) = &row.reply_code {
        match SolReply::read(reply).and_then(|reply| swap.accept(&reply)) {
            Ok(()) => store.part_answered(part.id, &bare(&swap)?, row.updated)?,
            // No SOL can come for a reply that makes no sense: as if there
            // were none.
            Err(_) => store.end_take(part.row)?,
        }
        return Ok(true);
    }
    if clock.epoch >= part.until {
        // With the offer code it was theirs to pay, and they never answered.
        store.end_take_of(part.row, row.offer_code.is_some().then_some(part.id))?;
        return Ok(true);
    }
    if row.offer_code.is_some() {
        return Ok(false);
    }
    if clock.latest + BUYER_EPOCHS > part.until {
        // It became final too late for the buyer to pay safely: not their
        // doing, so it isn't counted.
        store.end_take(part.row)?;
        drop(store);
        if let Some(buyer) = row.taker {
            tell(app, buyer, Some(part.buyer.clone()), "The ORN couldn't be locked for you in time. Nothing was paid. Take them again.", part.row);
        }
        return Ok(true);
    }
    // Held for as long as the buyer's wallet may still start. One from before
    // locked sells sees the lock only at the next checkpoint, up to an hour
    // away, and then starts by itself.
    let due = now() + clock.until(part.until + 1 - BUYER_EPOCHS).max(60);
    let code = swap.offer(app.payments().network().to_string())?.code();
    store.post_locked_code(sale.seller, part.row, &code, due)?;
    Ok(true)
}

/// The seller's SOL are final.
fn paid(app: &App, sale: &Sale, part: &Part) {
    // Already done, or with an account that is gone: nothing to write down.
    let first = {
        let store = app.store_lock();
        match store.taken_row(part.row) {
            Ok(Some(row)) if row.state == "swapping" => store.finish_swap(sale.seller, part.row, true),
            Ok(_) => return,
            Err(error) => Err(error),
        }
    };
    match first {
        Ok(Some(swap)) => crate::api::tell_swap_done(app, part.row, &swap),
        Ok(None) => {}
        Err(error) => eprintln!("sell order {}, part {}: cannot mark it done: {error:#}", sale.offer, part.id),
    }
    crate::api::price_swaps(app);
}

/// The buyer has the ORN, or their deadline passed.
fn delivered(app: &App, sale: &Sale, part: &Part, swap: &SolSwap) -> Result<()> {
    if let Some(seq) = part.seq
        && app.payments().lock_claimed(&sale.agent, seq, &swap.hash)?.is_none()
        && clock(app)?.epoch >= part.until
    {
        // The SOL were paid and the ORN never claimed in time.
        app.alerts().event(format!(
            "🔴 {}, part {}: the seller was paid but the buyer's {} ORN went back into the sale unclaimed. Send them to {}.",
            named(sale),
            part.id,
            crate::store::orn(part.orn),
            part.buyer
        ));
    }
    app.store_lock().set_part(part.id, "done")
}

/// The SOL never came, or went back to the buyer.
fn fell_through(app: &App, sale: &Sale, part: &Part, swap: &SolSwap, why: &str) -> Result<()> {
    if let Some(seq) = part.seq
        && app.payments().lock_claimed(&sale.agent, seq, &swap.hash)?.is_some()
    {
        app.alerts().event(format!(
            "🔴 {}, part {}: the buyer got {} ORN but {why}. The seller is owed {:.4} SOL at {}.",
            named(sale),
            part.id,
            crate::store::orn(part.orn),
            part.lamports as f64 / 1e9,
            part.payout
        ));
    }
    let store = app.store_lock();
    // It counts against a buyer whose SOL never came; not when Solana couldn't
    // be read, or their SOL were there and couldn't be taken in time.
    let unpaid = store.never_paid(part.id)?;
    store.end_take_of(part.row, unpaid.then_some(part.id))?;
    // Its row may be gone with an account.
    if store.part(part.id)?.state == "made" {
        store.set_part(part.id, "lapsed")?;
    }
    Ok(())
}

// ---- What the seller asks for -------------------------------------------------------

/// What came of asking for something about a locked order.
pub enum No {
    /// Refused, in words for the person.
    Refused(String),
    /// Not now: something couldn't be reached.
    Later(String),
}

impl From<anyhow::Error> for No {
    fn from(error: anyhow::Error) -> No {
        No::Refused(error.to_string())
    }
}

/// Posts a sell order whose ORN its seller is about to lock: the offer, and
/// the account to lock them to.
#[allow(clippy::too_many_arguments)]
pub fn post(app: &App, seller: i64, orn: u64, lamports: u64, payout: &str, wallet: &str, root: &str, secrets: &[String]) -> std::result::Result<(SwapOffer, String), No> {
    let Some(chain) = app.seller().filter(|_| app.store_lock().has_sale_key()) else { return Err(No::Refused(NOT_OPEN.into())) };
    let bytes = |text: &str| hex::decode(text).ok().and_then(|bytes| <[u8; 32]>::try_from(bytes).ok());
    let root = bytes(root).ok_or_else(|| No::Refused("root must be 64 hex characters".into()))?;
    let secrets: Vec<[u8; 32]> = secrets.iter().map(|one| bytes(one)).collect::<Option<_>>().ok_or_else(|| No::Refused("each secret must be 64 hex characters".into()))?;
    let tree = Secrets::from_secrets(&secrets).ok_or_else(|| No::Refused(format!("a sell order needs {SALE_SECRETS} secrets")))?;
    if tree.root() != root {
        return Err(No::Refused("those secrets aren't the root's".into()));
    }
    let payments = app.payments();
    if orn <= payments.fees().min {
        return Err(No::Refused("That is too little ORN to sell.".into()));
    }
    let from: AccountId = wallet.parse().map_err(|_| No::Refused("that is not an Orien address".into()))?;
    let _asked = app.workers().ask(seller)?;
    match payments.sales(&from) {
        Ok(selling) if selling.open() => {}
        Ok(_) => return Err(No::Refused(NOT_OPEN.into())),
        Err(_) => return Err(No::Later(UNREACHED.into())),
    }
    // SOL locked for an address that can't be paid could never be taken.
    let paid_at = solana::address(payout).map_err(|_| No::Refused("that is not a Solana address".into()))?;
    match solana::or_missing(chain.sol.account(&paid_at)) {
        Ok(None) => {}
        Ok(Some(account)) if account.owner == solana::SYSTEM_PROGRAM && !account.executable => {}
        Ok(Some(_)) => return Err(No::Refused(orien_swap::sol::NOT_A_WALLET.into())),
        Err(error) => {
            eprintln!("cannot check a seller's Solana address: {}", solana::hidden(&format!("{error:#}")));
            return Err(No::Later("Solana can't be reached right now. Try again in a moment.".into()));
        }
    }
    let agent = Agent::new()?;
    let offer = app.store_lock().post_locked(seller, orn, lamports, payout.trim(), wallet, &root, &secrets, &agent)?;
    Ok((offer, agent.address().to_string()))
}

/// The seller's wallet locked the ORN of offer `id`: looks for them on the
/// network now, and opens the offer.
pub fn locked(app: &App, seller: i64, id: i64) -> std::result::Result<SwapOffer, No> {
    let find = || -> Result<(Sale, SwapOffer)> {
        let store = app.store_lock();
        let offer = store.swap_offer(id)?.filter(|offer| offer.seller == seller && offer.locked);
        let offer = offer.ok_or_else(|| anyhow!("there is no such sell order of yours"))?;
        let sale = store.sale_of(id)?.and_then(|sale| store.sale(sale).transpose()).transpose()?;
        let sale = sale.ok_or_else(|| anyhow!("there is no such sell order of yours"))?;
        // By an older number: as it stands now.
        match offer.replaced_by {
            Some(now) => Ok((sale, store.swap_offer(now)?.unwrap_or(offer))),
            None => Ok((sale, offer)),
        }
    };
    // Only a sale that wasn't seen yet needs the network.
    if find()?.0.state == "locking" {
        // Whoever is at work on it is waited for, by a few at most.
        let _asked = app.workers().ask(seller)?;
        let cell = app.workers().sale(find()?.0.offer);
        let mut local = held(&cell);
        let (sale, _) = find()?;
        if sale.state == "locking" {
            local.looked = None;
            match look(app, &sale, &mut local) {
                Ok(true) => {}
                Ok(false) => return Err(No::Refused(NOT_SHOWN.into())),
                Err(error) => {
                    eprintln!("sell order {id}: {error:#}");
                    return Err(No::Later(UNREACHED.into()));
                }
            }
        }
    }
    let (sale, offer) = find()?;
    match (sale.state.as_str(), offer.state.as_str()) {
        ("open", _) => Ok(offer),
        (_, "returning") => Err(No::Refused(BAD_SALE.into())),
        _ => Err(No::Refused("That sell order was cancelled. Its ORN are coming back.".into())),
    }
}

/// The seller takes a locked offer down. Gives the sale if it is to be worked
/// on now.
pub fn close(app: &App, seller: i64, id: i64) -> Result<Option<i64>> {
    app.store_lock().withdraw_locked(seller, id)
}

/// The seller sets another price for what is left of a locked offer, which
/// has a new number from then on.
pub fn price(app: &App, seller: i64, id: i64, lamports: u64, orn: Option<u64>) -> Result<SwapOffer> {
    app.store_lock().price_locked(seller, id, lamports, orn)
}

#[cfg(test)]
mod tests;
