//! Funded buy orders backed by `programs/orien-order` on Solana.
//!
//! Flow (neither side needs to be online once their step is sent):
//! 1. Buyer creates secret S and hash H = SHA256(S), locks SOL in `orien-order`,
//!    and registers `{ order_pubkey, secret_hex }` with this server over TLS.
//!    S is kept only in SQLite and is NEVER returned by any endpoint or logged.
//! 2. Seller locks ORN on Orien for `buyer_orien` with hash H, calls `fill` on
//!    Solana naming their `seller_sol` payout, and reports `{ lock_from, lock_seq }`.
//! 3. This server independently verifies BOTH the Solana order AND the Orien
//!    lock directly against Orien validators (never trusting seller claims).
//!    Only after verifying the ORN lock does the server:
//!    (a) claim the ORN on Orien with S (can only pay `buyer_orien`), and
//!    (b) relay `claim` on Solana with S (can only pay the recorded `seller_sol`).
//!    Seller is paid in ~1 minute.

use crate::books::{CLAIM_MARGIN_SECONDS, MAX_LOCK_EPOCHS, ClaimStep, FilledGone, LockSays, filled_gone_step, gone_after_orn_claimed, lock_says, orn_claimed_step, secret_out_alarms};
use crate::store::{Store, now};
use anyhow::{Context, Result, anyhow, bail};
use orien_ledger::AccountId;
use orien_swap::order::{self, OrderAccount, STATE_FILLED, STATE_OPEN};
use orien_swap::sol::MIN_LAMPORTS;
use crate::order_solana::OrderSolana;
use orien_swap::solana::{self, Keypair, Pubkey};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Default per-order SOL cap (10 SOL) to bound server-secret exposure.
pub const DEFAULT_MAX_ORDER_LAMPORTS: u64 = 10 * solana::LAMPORTS_PER_SOL;
/// Maximum active funded buy orders one account may hold at once.
pub const MAX_FUNDED_ORDERS: i64 = 5;
/// Minimum remaining lifetime (seconds) for a newly registered funded order.
pub const MIN_ORDER_LIFE_SECONDS: i64 = 300;
/// The shortest time an order must be able to hold its SOL for a seller: the
/// 30 minutes the seller's wallet wants left before it locks its ORN, and
/// the margin the ORN are claimed with.
pub const MIN_FILL_WINDOW_SECONDS: i64 = 1_800 + CLAIM_MARGIN_SECONDS;
/// The most of these orders an account may hold without having locked its ORN.
const MAX_RESERVED: i64 = 5;
/// How long after a fill's deadline its seller's ORN lock is surely over,
/// where its end was never read: wallets lock for four epochs.
const LOCK_OVER_SECONDS: i64 = 6 * 3600;

/// What is kept of a filled order's settlement.
#[derive(Debug, Default)]
struct FundedMarks {
    /// The epoch the seller's ORN lock ends.
    lock_until: Option<u64>,
    /// The last SOL claim sent, and when (Solana time).
    claim: Option<(String, i64)>,
    /// When Solana was last seen holding the SOL for this seller.
    seen_at: Option<i64>,
}

/// Public view of a funded buy order (NEVER includes the secret S).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FundedOrder {
    pub id: i64,
    pub buyer: i64,
    pub buyer_name: String,
    pub buyer_picture: Option<String>,
    pub buyer_done: i64,
    pub order_pubkey: String,
    pub hash: String,
    pub buyer_orien: String,
    pub buyer_sol: String,
    pub authority_sol: String,
    pub orn: u64,
    pub lamports: u64,
    pub expiry: i64,
    pub min_bond: u64,
    pub max_fill_window: i64,
    /// open, filled, done, cancelled, expired
    pub state: String,
    pub seller: Option<i64>,
    pub seller_name: Option<String>,
    pub seller_sol: Option<String>,
    pub lock_from: Option<String>,
    pub lock_seq: Option<u64>,
    pub fill_deadline: Option<i64>,
    pub orn_claimed: bool,
    pub sol_claimed: bool,
    pub sol_claim_sig: Option<String>,
    pub created: u64,
    pub updated: u64,
}

/// Internal record including the secret S, used ONLY inside settlement.
pub(crate) struct OrderWithSecret {
    pub order: FundedOrder,
    pub secret: [u8; 32],
}

/// How the server reads and relays transactions to the Solana `orien-order`
/// program. Abstracted as a trait so tests run without touching real Solana.
pub trait OrderChain: Send + Sync {
    /// Base58 address of the deployed `orien-order` program.
    fn program_id(&self) -> String;
    /// Current Solana finalized Unix time.
    fn now(&self) -> Result<i64>;
    /// Reads the finalized `orien-order` account at `order_pubkey`, if present.
    fn read_order(&self, order_pubkey: &Pubkey) -> Result<Option<OrderAccount>>;
    /// Relays `fill(order, seller, fill_window)` when `min_bond == 0` so a seller with 0 SOL can reserve.
    fn relay_fill(&self, order_pubkey: &Pubkey, seller: &Pubkey, fill_window: i64) -> Result<String>;
    /// Relays `claim(order, seller, buyer, secret)` and returns the tx signature.
    fn relay_claim(&self, order_pubkey: &Pubkey, seller: &Pubkey, buyer: &Pubkey, secret: &[u8; 32]) -> Result<String>;
    /// Whether a sent transaction landed: `Some(true)` confirmed without
    /// error, `Some(false)` landed with an error, `None` not (yet) seen.
    fn landed(&self, signature: &str) -> Result<Option<bool>>;
    /// Relays `reopen(order, buyer)` after a fill window lapses.
    fn relay_reopen(&self, order_pubkey: &Pubkey, buyer: &Pubkey) -> Result<String>;
    /// Relays `expire(order, buyer)` after order expiry.
    fn relay_expire(&self, order_pubkey: &Pubkey, buyer: &Pubkey) -> Result<String>;
}

/// Live Solana `orien-order` relayer using `orien_swap::solana::Solana`.
pub struct LiveOrderChain {
    /// The free public services, mostly: see `order_solana` for how far their
    /// answers are trusted.
    solana: Arc<OrderSolana>,
    program: Pubkey,
    relayer: Option<Keypair>,
}

impl LiveOrderChain {
    pub fn new(solana: Arc<OrderSolana>, program_id: &str, relayer_secret: Option<[u8; 32]>) -> Result<LiveOrderChain> {
        let program = solana::address(program_id).context("invalid --order-program Solana address")?;
        let relayer = relayer_secret.map(|s| Keypair::from_secret(&s));
        Ok(LiveOrderChain { solana, program, relayer })
    }

    fn send_ixs(&self, ixs: &[solana::Instruction]) -> Result<String> {
        let payer = self.relayer.as_ref().ok_or_else(|| anyhow!("no Solana relayer key configured"))?;
        let blockhash = self.solana.blockhash()?;
        let tx = solana::transaction(payer, &[], ixs, blockhash)?;
        self.solana.send(&tx)
    }

    fn send_ix(&self, ix: solana::Instruction) -> Result<String> {
        self.send_ixs(&[ix])
    }
}

impl OrderChain for LiveOrderChain {
    fn program_id(&self) -> String {
        solana::text(&self.program)
    }

    fn now(&self) -> Result<i64> {
        self.solana.time()
    }

    fn read_order(&self, order_pubkey: &Pubkey) -> Result<Option<OrderAccount>> {
        self.solana.read(order_pubkey, |account| OrderAccount::read(account, &self.program))
    }

    fn relay_fill(&self, order_pubkey: &Pubkey, seller: &Pubkey, fill_window: i64) -> Result<String> {
        let payer = self.relayer.as_ref().ok_or_else(|| anyhow!("no Solana relayer key configured"))?;
        let ixs = order::fill(&self.program, &payer.pubkey(), order_pubkey, seller, fill_window, 0);
        self.send_ixs(&ixs)
    }

    fn relay_claim(&self, order_pubkey: &Pubkey, seller: &Pubkey, buyer: &Pubkey, secret: &[u8; 32]) -> Result<String> {
        self.send_ix(order::claim(&self.program, order_pubkey, seller, buyer, secret))
    }

    fn landed(&self, signature: &str) -> Result<Option<bool>> {
        Ok(match self.solana.transaction_status(signature)? {
            None => None,
            Some(status) if status.error.is_some() => Some(false),
            Some(status) => matches!(status.level, solana::Landed::Confirmed | solana::Landed::Finalized).then_some(true),
        })
    }

    fn relay_reopen(&self, order_pubkey: &Pubkey, buyer: &Pubkey) -> Result<String> {
        self.send_ix(order::reopen(&self.program, order_pubkey, buyer))
    }

    fn relay_expire(&self, order_pubkey: &Pubkey, buyer: &Pubkey) -> Result<String> {
        self.send_ix(order::expire(&self.program, order_pubkey, buyer))
    }
}

/// Loads a 64-byte Solana JSON keypair file (as created by `solana-keygen`)
/// and extracts its 32-byte ed25519 secret seed.
pub fn load_relayer_keypair(path: &std::path::Path) -> Result<[u8; 32]> {
    let text = std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let bytes: Vec<u8> = serde_json::from_str(&text).context("Solana keypair file must be a JSON byte array")?;
    if bytes.len() < 32 {
        bail!("Solana keypair file is too short");
    }
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&bytes[..32]);
    Ok(seed)
}

/// In-memory fake Solana order chain for tests.
#[derive(Default)]
pub struct FakeOrderChain {
    pub program: String,
    pub clock: Mutex<i64>,
    pub orders: Mutex<HashMap<Pubkey, OrderAccount>>,
    pub claims: Mutex<Vec<(Pubkey, Pubkey, Pubkey, [u8; 32])>>,
    pub reopens: Mutex<Vec<Pubkey>>,
    pub expires: Mutex<Vec<Pubkey>>,
    /// While set, SOL claims are taken but never land.
    pub lose_claims: Mutex<bool>,
    /// SOL claims sent, and whether each landed.
    pub sent: Mutex<Vec<(String, bool)>>,
    /// While set, fills fail with this error.
    pub fill_error: Mutex<Option<String>>,
}

impl FakeOrderChain {
    pub fn new(now_unix: i64) -> FakeOrderChain {
        FakeOrderChain {
            program: order::DEVNET_ORDER_PROGRAM.into(),
            clock: Mutex::new(now_unix),
            ..FakeOrderChain::default()
        }
    }
}

impl OrderChain for FakeOrderChain {
    fn program_id(&self) -> String {
        self.program.clone()
    }
    fn now(&self) -> Result<i64> {
        Ok(*self.clock.lock().unwrap())
    }
    fn read_order(&self, order_pubkey: &Pubkey) -> Result<Option<OrderAccount>> {
        Ok(self.orders.lock().unwrap().get(order_pubkey).cloned())
    }
    fn relay_fill(&self, order_pubkey: &Pubkey, seller: &Pubkey, fill_window: i64) -> Result<String> {
        if let Some(error) = self.fill_error.lock().unwrap().clone() {
            bail!(error);
        }
        let mut map = self.orders.lock().unwrap();
        let acct = map.get_mut(order_pubkey).ok_or_else(|| anyhow!("order not found"))?;
        let t = *self.clock.lock().unwrap();
        if acct.state != STATE_OPEN || t >= acct.terms.expiry || seller == &[0u8; 32] || seller == &acct.terms.buyer {
            bail!("cannot fill order");
        }
        if fill_window <= 0 || fill_window > acct.terms.max_fill_window || acct.terms.min_bond > 0 {
            bail!("bad fill window or bond");
        }
        acct.state = STATE_FILLED;
        acct.seller = *seller;
        acct.fill_deadline = t.saturating_add(fill_window).min(acct.terms.expiry);
        Ok(format!("fake-fill-{}", solana::text(order_pubkey)))
    }
    fn relay_claim(&self, order_pubkey: &Pubkey, seller: &Pubkey, buyer: &Pubkey, secret: &[u8; 32]) -> Result<String> {
        let mut map = self.orders.lock().unwrap();
        let acct = map.get(order_pubkey).ok_or_else(|| anyhow!("order not found"))?;
        if acct.state != STATE_FILLED {
            bail!("order is not filled");
        }
        if &acct.seller != seller || &acct.terms.buyer != buyer {
            bail!("payee mismatch");
        }
        if orien_ledger::types::lock_hash(secret) != acct.terms.hash {
            bail!("wrong secret");
        }
        if *self.clock.lock().unwrap() >= acct.fill_deadline {
            bail!("fill deadline passed");
        }
        let mut sent = self.sent.lock().unwrap();
        let signature = format!("fake-claim-{}-{}", solana::text(order_pubkey), sent.len());
        let lands = !*self.lose_claims.lock().unwrap();
        sent.push((signature.clone(), lands));
        if lands {
            map.remove(order_pubkey);
            self.claims.lock().unwrap().push((*order_pubkey, *seller, *buyer, *secret));
        }
        Ok(signature)
    }
    fn landed(&self, signature: &str) -> Result<Option<bool>> {
        Ok(self.sent.lock().unwrap().iter().find(|s| s.0 == signature).and_then(|s| s.1.then_some(true)))
    }
    fn relay_reopen(&self, order_pubkey: &Pubkey, _buyer: &Pubkey) -> Result<String> {
        let mut map = self.orders.lock().unwrap();
        let acct = map.get_mut(order_pubkey).ok_or_else(|| anyhow!("order not found"))?;
        acct.state = STATE_OPEN;
        acct.seller = [0u8; 32];
        acct.fill_deadline = 0;
        self.reopens.lock().unwrap().push(*order_pubkey);
        Ok(format!("fake-reopen-{}", solana::text(order_pubkey)))
    }
    fn relay_expire(&self, order_pubkey: &Pubkey, _buyer: &Pubkey) -> Result<String> {
        self.orders.lock().unwrap().remove(order_pubkey);
        self.expires.lock().unwrap().push(*order_pubkey);
        Ok(format!("fake-expire-{}", solana::text(order_pubkey)))
    }
}

const ORDER_SELECT: &str = "SELECT o.id, o.buyer, b.name, b.picture,
        (SELECT COUNT(*) FROM swap_offers d WHERE d.state = 'done' AND (d.seller = o.buyer OR d.taker = o.buyer))
        + (SELECT COUNT(*) FROM funded_orders f WHERE f.state = 'done' AND (f.buyer = o.buyer OR f.seller = o.buyer)),
        o.order_pubkey, o.hash, o.buyer_orien, o.buyer_sol, o.authority_sol,
        o.orn, o.lamports, o.expiry, o.min_bond, o.max_fill_window,
        o.state, o.seller, s.name, o.seller_sol, o.lock_from, o.lock_seq,
        o.fill_deadline, o.orn_claimed, o.sol_claimed, o.sol_claim_sig,
        o.created, o.updated
    FROM funded_orders o
    JOIN accounts b ON b.id = o.buyer
    LEFT JOIN accounts s ON s.id = o.seller";

fn order_row(row: &rusqlite::Row) -> rusqlite::Result<FundedOrder> {
    Ok(FundedOrder {
        id: row.get(0)?,
        buyer: row.get(1)?,
        buyer_name: row.get(2)?,
        buyer_picture: row.get(3)?,
        buyer_done: row.get(4)?,
        order_pubkey: row.get(5)?,
        hash: row.get(6)?,
        buyer_orien: row.get(7)?,
        buyer_sol: row.get(8)?,
        authority_sol: row.get(9)?,
        orn: row.get::<_, i64>(10)? as u64,
        lamports: row.get::<_, i64>(11)? as u64,
        expiry: row.get(12)?,
        min_bond: row.get::<_, i64>(13)? as u64,
        max_fill_window: row.get(14)?,
        state: row.get(15)?,
        seller: row.get(16)?,
        seller_name: row.get(17)?,
        seller_sol: row.get(18)?,
        lock_from: row.get(19)?,
        lock_seq: row.get::<_, Option<i64>>(20)?.map(|v| v as u64),
        fill_deadline: row.get(21)?,
        orn_claimed: row.get::<_, i64>(22)? != 0,
        sol_claimed: row.get::<_, i64>(23)? != 0,
        sol_claim_sig: row.get(24)?,
        created: row.get::<_, i64>(25)? as u64,
        updated: row.get::<_, i64>(26)? as u64,
    })
}

impl Store {
    pub(crate) fn create_funded_order_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS funded_orders (
                 id INTEGER PRIMARY KEY,
                 buyer INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 order_pubkey TEXT NOT NULL UNIQUE,
                 hash TEXT NOT NULL,
                 secret BLOB NOT NULL,
                 buyer_orien TEXT NOT NULL,
                 buyer_sol TEXT NOT NULL,
                 authority_sol TEXT NOT NULL,
                 orn INTEGER NOT NULL,
                 lamports INTEGER NOT NULL,
                 expiry INTEGER NOT NULL,
                 min_bond INTEGER NOT NULL DEFAULT 0,
                 max_fill_window INTEGER NOT NULL,
                 state TEXT NOT NULL,
                 seller INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
                 seller_sol TEXT,
                 lock_from TEXT,
                 lock_seq INTEGER,
                 fill_deadline INTEGER,
                 orn_claimed INTEGER NOT NULL DEFAULT 0,
                 sol_claimed INTEGER NOT NULL DEFAULT 0,
                 sol_claim_sig TEXT,
                 created INTEGER NOT NULL,
                 updated INTEGER NOT NULL,
                 finished INTEGER,
                 usd REAL
             );
             CREATE INDEX IF NOT EXISTS funded_orders_state ON funded_orders(state, created);
             -- Every SOL claim sent for an order, so it counts done if any landed.
             CREATE TABLE IF NOT EXISTS funded_claims (
                 order_id INTEGER NOT NULL REFERENCES funded_orders(id) ON DELETE CASCADE,
                 sig TEXT NOT NULL,
                 at INTEGER NOT NULL,
                 UNIQUE (order_id, sig)
             );
             -- Who asked to have an order reserved for them, when last, and
             -- when a reservation of theirs last ran out with no ORN locked.
             CREATE TABLE IF NOT EXISTS funded_reservations (
                 order_id INTEGER NOT NULL REFERENCES funded_orders(id) ON DELETE CASCADE,
                 seller INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 seller_sol TEXT NOT NULL,
                 at INTEGER NOT NULL,
                 lapsed INTEGER,
                 PRIMARY KEY (order_id, seller)
             );",
        )?;
        // The seller's ORN lock's end, when Solana last held the SOL for
        // them, and the epoch before which the order isn't sold again: an
        // earlier seller's ORN lock under the same secret is still open.
        for column in ["lock_until", "seen_at", "resell_from"] {
            let has: bool = self.db.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('funded_orders') WHERE name = ?1", [column], |r| r.get(0))?;
            if !has {
                self.db.execute(&format!("ALTER TABLE funded_orders ADD COLUMN {column} INTEGER"), [])?;
            }
        }
        // The Orien wallet a reservation's ORN are to be locked from.
        let has: bool = self.db.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('funded_reservations') WHERE name = 'wallet'", [], |r| r.get(0))?;
        if !has {
            self.db.execute("ALTER TABLE funded_reservations ADD COLUMN wallet TEXT", [])?;
        }
        Ok(())
    }

    fn funded_marks(&self, id: i64) -> Result<FundedMarks> {
        let claim = self
            .db
            .query_row("SELECT sig, at FROM funded_claims WHERE order_id = ?1 ORDER BY at DESC, rowid DESC LIMIT 1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        Ok(self.db.query_row("SELECT lock_until, seen_at FROM funded_orders WHERE id = ?1", [id], |r| {
            Ok(FundedMarks { lock_until: r.get::<_, Option<i64>>(0)?.map(|u| u as u64), claim, seen_at: r.get(1)? })
        })?)
    }

    fn keep_funded_lock_until(&self, id: i64, until: u64) -> Result<()> {
        self.db.execute(
            "UPDATE funded_orders SET lock_until = COALESCE(lock_until, ?2) WHERE id = ?1",
            params![id, until.min(i64::MAX as u64) as i64],
        )?;
        Ok(())
    }

    /// Keeps order `id` from being sold again before epoch `until`, when an
    /// earlier seller's ORN lock ends: the next sale lets the secret out,
    /// and that lock could then be claimed for nothing.
    fn keep_funded_resell_from(&self, id: i64, until: u64) -> Result<()> {
        self.db.execute(
            "UPDATE funded_orders SET resell_from = MAX(COALESCE(resell_from, 0), ?2) WHERE id = ?1",
            params![id, until.min(i64::MAX as u64) as i64],
        )?;
        Ok(())
    }

    fn funded_resell_from(&self, id: i64) -> Result<Option<u64>> {
        Ok(self.db.query_row("SELECT resell_from FROM funded_orders WHERE id = ?1", [id], |r| r.get::<_, Option<i64>>(0))?.map(|e| e as u64))
    }

    /// The day `seller` last reserved order `id`.
    fn funded_reserved_day(&self, id: i64, seller: i64) -> Result<Option<u64>> {
        let at: Option<i64> = self
            .db
            .query_row("SELECT at FROM funded_reservations WHERE order_id = ?1 AND seller = ?2", params![id, seller], |r| r.get(0))
            .optional()?;
        Ok(at.map(|at| at as u64 / 86_400))
    }

    fn funded_seen(&self, id: i64, at: i64) -> Result<()> {
        self.db.execute("UPDATE funded_orders SET seen_at = ?2 WHERE id = ?1", params![id, at])?;
        Ok(())
    }

    fn funded_claim_sent(&self, id: i64, sig: &str, at: i64) -> Result<()> {
        self.db.execute("INSERT OR IGNORE INTO funded_claims (order_id, sig, at) VALUES (?1, ?2, ?3)", params![id, sig, at])?;
        Ok(())
    }

    fn funded_claims(&self, id: i64) -> Result<Vec<String>> {
        let mut stmt = self.db.prepare("SELECT sig FROM funded_claims WHERE order_id = ?1 ORDER BY at")?;
        let rows = stmt.query_map([id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Whether `seller` may have `order` reserved: not just after letting it
    /// run out, nor while holding `MAX_RESERVED` others with no ORN locked.
    fn may_reserve_funded(&self, order: i64, seller: i64) -> Result<()> {
        let at = now() as i64;
        let lapsed: bool = self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM funded_reservations WHERE order_id = ?1 AND seller = ?2 AND lapsed > ?3)",
            params![order, seller, at - crate::books::UNFILLED_COOLDOWN_SECONDS],
            |r| r.get(0),
        )?;
        if lapsed {
            bail!("your last try at this order ran out before your ORN were locked; try again in an hour");
        }
        let held: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM funded_reservations r JOIN funded_orders o ON o.id = r.order_id
             WHERE r.seller = ?1 AND r.order_id != ?2 AND o.state = 'open'
               AND r.at + o.max_fill_window > ?3 AND (r.lapsed IS NULL OR r.lapsed < r.at)",
            params![seller, order, at],
            |r| r.get(0),
        )?;
        if held >= MAX_RESERVED {
            bail!("you already hold {held} buy orders without having locked your ORN; finish those first");
        }
        Ok(())
    }

    fn funded_reserved(&self, order: i64, seller: i64, seller_sol: &str, wallet: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO funded_reservations (order_id, seller, seller_sol, at, wallet) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (order_id, seller) DO UPDATE SET seller_sol = ?3, at = ?4, wallet = ?5",
            params![order, seller, seller_sol, now() as i64, wallet],
        )?;
        Ok(())
    }

    /// `seller`'s own reservation of `order`: the SOL address and the Orien
    /// wallet it was made with, and when.
    fn funded_reservation(&self, order: i64, seller: i64) -> Result<Option<(String, Option<String>, i64)>> {
        Ok(self
            .db
            .query_row("SELECT seller_sol, wallet, at FROM funded_reservations WHERE order_id = ?1 AND seller = ?2", params![order, seller], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?)
    }

    /// Refuses `wallet` for `seller`'s reservation of `order` unless it is
    /// theirs alone there. Every sale of an order uses the same hash, so an
    /// earlier seller's ORN lock would pass for a later seller's. One account
    /// keeps to one wallet, so that no wallet used is ever forgotten.
    fn may_sell_funded_from(&self, order: i64, seller: i64, wallet: &str) -> Result<()> {
        let taken: bool = self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM funded_reservations WHERE order_id = ?1 AND seller != ?2 AND wallet = ?3)",
            params![order, seller, wallet],
            |r| r.get(0),
        )?;
        if taken {
            bail!("another account already used that wallet for this order; use a wallet of your own");
        }
        if let Some((_, Some(before), _)) = self.funded_reservation(order, seller)?
            && before != wallet
        {
            bail!("you started selling into this order from another wallet; go on with that one");
        }
        Ok(())
    }

    fn funded_reservation_lapsed(&self, order: i64, seller_sol: &str) -> Result<()> {
        self.db.execute(
            "UPDATE funded_reservations SET lapsed = ?3 WHERE order_id = ?1 AND seller_sol = ?2",
            params![order, seller_sol, now() as i64],
        )?;
        Ok(())
    }

    /// Registers a buyer's on-chain funded Solana order and stores secret S
    /// strictly inside SQLite (never returned or logged).
    pub fn post_funded_order(
        &self,
        buyer: i64,
        order_pubkey: &str,
        on_chain: &OrderAccount,
        secret: &[u8; 32],
        max_lamports: u64,
    ) -> Result<FundedOrder> {
        if on_chain.state != STATE_OPEN {
            bail!("that Solana order is not open");
        }
        if on_chain.terms.amount < MIN_LAMPORTS {
            bail!("a SOL buy order is at least {} SOL", MIN_LAMPORTS as f64 / 1e9);
        }
        if on_chain.terms.amount > max_lamports {
            bail!("buy orders are limited to {} SOL per order for now", max_lamports as f64 / 1e9);
        }
        if on_chain.terms.max_fill_window < MIN_FILL_WINDOW_SECONDS {
            bail!("a buy order must give its seller at least {} minutes", MIN_FILL_WINDOW_SECONDS / 60);
        }
        if on_chain.terms.orn_amount == 0 {
            bail!("order more than nothing");
        }
        if orien_ledger::types::lock_hash(secret) != on_chain.terms.hash {
            bail!("the secret does not match the on-chain order's hash");
        }
        let open: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM funded_orders WHERE buyer = ?1 AND state IN ('open', 'filled')",
            [buyer],
            |r| r.get(0),
        )?;
        if open >= MAX_FUNDED_ORDERS {
            bail!("you can have at most {MAX_FUNDED_ORDERS} active buy orders at once");
        }
        let at = now() as i64;
        let hash_hex = hex::encode(on_chain.terms.hash);
        let buyer_orien_hex = hex::encode(on_chain.terms.buyer_orien);
        let buyer_sol = solana::text(&on_chain.terms.buyer);
        let authority_sol = solana::text(&on_chain.terms.authority);
        self.db
            .execute(
                "INSERT INTO funded_orders (
                     buyer, order_pubkey, hash, secret, buyer_orien, buyer_sol, authority_sol,
                     orn, lamports, expiry, min_bond, max_fill_window, state, created, updated
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 'open', ?13, ?13)",
                params![
                    buyer,
                    order_pubkey,
                    hash_hex,
                    secret.as_slice(),
                    buyer_orien_hex,
                    buyer_sol,
                    authority_sol,
                    on_chain.terms.orn_amount as i64,
                    on_chain.terms.amount as i64,
                    on_chain.terms.expiry,
                    on_chain.terms.min_bond as i64,
                    on_chain.terms.max_fill_window,
                    at,
                ],
            )
            .map_err(|e| {
                if e.to_string().contains("UNIQUE") {
                    anyhow!("that Solana order is already listed")
                } else {
                    e.into()
                }
            })?;
        Ok(self.funded_order(self.db.last_insert_rowid())?.expect("just written"))
    }

    pub fn funded_order(&self, id: i64) -> Result<Option<FundedOrder>> {
        let sql = format!("{ORDER_SELECT} WHERE o.id = ?1");
        Ok(self.db.query_row(&sql, [id], order_row).optional()?)
    }

    pub(crate) fn funded_order_with_secret(&self, id: i64) -> Result<Option<OrderWithSecret>> {
        let Some(order) = self.funded_order(id)? else { return Ok(None) };
        let blob: Vec<u8> = self.db.query_row("SELECT secret FROM funded_orders WHERE id = ?1", [id], |r| r.get(0))?;
        let secret: [u8; 32] = blob.try_into().map_err(|_| anyhow!("corrupt secret length"))?;
        Ok(Some(OrderWithSecret { order, secret }))
    }

    /// Open funded buy orders, highest SOL per ORN first (best bid at top).
    pub fn open_funded_orders(&self) -> Result<Vec<FundedOrder>> {
        let sql = format!(
            "{ORDER_SELECT} WHERE o.state = 'open' AND o.expiry > ?1
             ORDER BY -(CAST(o.lamports AS REAL) / o.orn), o.created LIMIT 200"
        );
        let mut stmt = self.db.prepare(&sql)?;
        let rows = stmt.query_map([now() as i64], order_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Funded orders where `account` is buyer or seller, newest first.
    pub fn my_funded_orders(&self, account: i64) -> Result<Vec<FundedOrder>> {
        let sql = format!("{ORDER_SELECT} WHERE o.buyer = ?1 OR o.seller = ?1 ORDER BY o.updated DESC LIMIT 50");
        let mut stmt = self.db.prepare(&sql)?;
        let rows = stmt.query_map([account], order_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// All funded orders that need background monitoring/settlement.
    pub(crate) fn active_funded_order_ids(&self) -> Result<Vec<i64>> {
        let mut stmt = self.db.prepare("SELECT id FROM funded_orders WHERE state IN ('open', 'filled') ORDER BY updated ASC LIMIT 200")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Marks an open funded order as filled once BOTH the Solana fill AND
    /// the Orien ORN lock have been verified directly on-chain.
    #[allow(clippy::too_many_arguments)]
    pub fn mark_funded_filled(
        &self,
        id: i64,
        seller: i64,
        seller_sol: &str,
        lock_from: &str,
        lock_seq: u64,
        fill_deadline: i64,
        lock_until: Option<u64>,
    ) -> Result<FundedOrder> {
        let updated = self.db.execute(
            "UPDATE funded_orders
             SET state = 'filled', seller = ?2, seller_sol = ?3, lock_from = ?4, lock_seq = ?5, fill_deadline = ?6, updated = ?7, lock_until = ?8
             WHERE id = ?1 AND state = 'open'",
            params![id, seller, seller_sol, lock_from, lock_seq as i64, fill_deadline, now() as i64, lock_until.map(|u| u.min(i64::MAX as u64) as i64)],
        )?;
        if updated == 0 {
            bail!("that order is no longer open");
        }
        Ok(self.funded_order(id)?.expect("just updated"))
    }

    pub fn mark_funded_orn_claimed(&self, id: i64) -> Result<()> {
        self.db.execute("UPDATE funded_orders SET orn_claimed = 1, updated = ?2 WHERE id = ?1", params![id, now() as i64])?;
        Ok(())
    }

    pub fn mark_funded_done(&self, id: i64, sol_claim_sig: Option<&str>) -> Result<bool> {
        let at = now() as i64;
        let changed = self.db.execute(
            "UPDATE funded_orders
             SET state = 'done', orn_claimed = 1, sol_claimed = 1, sol_claim_sig = COALESCE(?2, sol_claim_sig),
                 updated = ?3, finished = COALESCE(finished, ?3)
             WHERE id = ?1 AND state != 'done'",
            params![id, sol_claim_sig, at],
        )?;
        Ok(changed > 0)
    }

    pub fn reopen_funded_order(&self, id: i64) -> Result<()> {
        self.db.execute(
            "UPDATE funded_orders
             SET state = 'open', seller = NULL, seller_sol = NULL, lock_from = NULL, lock_seq = NULL,
                 fill_deadline = NULL, orn_claimed = 0, lock_until = NULL, seen_at = NULL, updated = ?2
             WHERE id = ?1 AND state = 'filled' AND orn_claimed = 0",
            params![id, now() as i64],
        )?;
        Ok(())
    }

    pub fn close_funded_order(&self, id: i64, state: &str) -> Result<()> {
        self.db.execute(
            "UPDATE funded_orders SET state = ?2, updated = ?3 WHERE id = ?1 AND state IN ('open', 'filled')",
            params![id, state, now() as i64],
        )?;
        Ok(())
    }

    pub fn unpriced_funded_orders(&self) -> Result<Vec<(i64, u64)>> {
        let mut stmt = self.db.prepare(
            "SELECT id, lamports FROM funded_orders WHERE state = 'done' AND usd IS NULL AND finished > ?1",
        )?;
        let rows = stmt.query_map([now().saturating_sub(600) as i64], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn price_funded_order(&self, id: i64, usd: f64) -> Result<()> {
        if self.db.execute("UPDATE funded_orders SET usd = ?2 WHERE id = ?1 AND usd IS NULL", params![id, usd])? == 0 {
            return Ok(());
        }
        let (orn, lamports, finished): (i64, i64, Option<i64>) = self.db.query_row(
            "SELECT orn, lamports, finished FROM funded_orders WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let data = serde_json::json!({ "orn": orn as u64, "coin": "sol", "lamports": lamports as u64, "usd": usd });
        self.add_happening("swap", None, &data, finished.map_or_else(now, |f| f as u64))
    }

    /// Finished funded buy orders with dollar prices, newest first before `before`, none from before `TRADES_SINCE`.
    pub fn funded_order_history(&self, before: Option<u64>, limit: u32) -> Result<Vec<serde_json::Value>> {
        let mut stmt = self.db.prepare(
            "SELECT orn, lamports, usd, finished FROM funded_orders
             WHERE state = 'done' AND usd IS NOT NULL AND finished < ?1 AND finished >= ?3
             ORDER BY finished DESC, id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![before.unwrap_or(i64::MAX as u64) as i64, limit, crate::swaps::TRADES_SINCE as i64], |r| {
            Ok(serde_json::json!({
                "orn": r.get::<_, i64>(0)? as u64,
                "coin": "sol",
                "lamports": r.get::<_, i64>(1)? as u64,
                "usd": r.get::<_, Option<f64>>(2)?,
                "at": r.get::<_, i64>(3)? as u64,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

/// Checks a lock as read from Orien: that it pays exactly `buyer_orien`,
/// `orn` and `hash`, with at least `min_epochs_left`. `Ok(true)` if it is
/// already claimed with `expected_secret`, `Ok(false)` if it is waiting and
/// valid to claim now, or `Err` otherwise.
pub fn check_proven_lock(
    proven: &orien_net::client::ProvenLock,
    buyer_orien: &AccountId,
    orn: u64,
    expected_hash: &[u8; 32],
    expected_secret: Option<&[u8; 32]>,
    min_epochs_left: u64,
) -> Result<bool> {
    if let (Some(revealed), Some(want)) = (proven.secret, expected_secret)
        && &revealed == want
    {
        return Ok(true);
    }
    let Some(escrow) = proven.made.as_ref() else {
        bail!("no active ORN lock found at that address and sequence");
    };
    if &escrow.to != buyer_orien {
        bail!("that ORN lock pays a different Orien address");
    }
    if escrow.amount != orn {
        bail!("that ORN lock holds the wrong amount of ORN");
    }
    if &escrow.hash != expected_hash {
        bail!("that ORN lock uses a different secret hash");
    }
    if escrow.until < proven.epoch.saturating_add(min_epochs_left) {
        bail!("that ORN lock expires too soon to settle safely");
    }
    Ok(false)
}

/// Reserves order `order` on Solana for `seller`, paid at `seller_sol` for
/// ORN locked from the Orien address `wallet`, with the relayer's SOL. Gives the transaction, or none if it is theirs already.
/// Asked again by a wallet whose first try hasn't landed. Blocking.
pub fn reserve(app: &crate::api::App, chain: &dyn OrderChain, order: &FundedOrder, seller: i64, seller_sol: &Pubkey, wallet: &str) -> Result<Option<String>> {
    static RESERVING: Mutex<()> = Mutex::new(());
    let _one = RESERVING.lock().unwrap_or_else(|p| p.into_inner());
    let order_pk = solana::address(&order.order_pubkey)?;
    let Some(acct) = chain.read_order(&order_pk)? else {
        bail!("that order is no longer on Solana");
    };
    app.store_lock().may_sell_funded_from(order.id, seller, wallet)?;
    if acct.state == STATE_FILLED && &acct.seller == seller_sol {
        let own = app.store_lock().funded_reservation(order.id, seller)?;
        if own.is_none_or(|(sol, _, _)| sol != solana::text(seller_sol)) {
            bail!("someone else is already filling that order");
        }
        return Ok(None);
    }
    if acct.state != STATE_OPEN {
        bail!("someone else is already filling that order");
    }
    if acct.terms.min_bond > 0 {
        bail!("this order requires a SOL bond to fill");
    }
    if !crate::books::fillable(Some(acct.terms.max_fill_window), acct.terms.expiry, chain.now()?, MIN_FILL_WINDOW_SECONDS) {
        bail!(crate::books::TOO_LITTLE_TIME);
    }
    app.store_lock().may_reserve_funded(order.id, seller)?;
    let resell_from = app.store_lock().funded_resell_from(order.id)?;
    if let Some(from) = resell_from
        && app.payments().epoch().context("the Orien network is not answering right now; try again in a minute")? < from
    {
        bail!("an earlier seller's ORN are still locked for this order; try another order, or this one later");
    }
    let day = crate::books::take_reservation(app, seller)?;
    app.store_lock().funded_reserved(order.id, seller, &solana::text(seller_sol), wallet)?;
    match chain.relay_fill(&order_pk, seller_sol, acct.terms.max_fill_window) {
        Ok(sig) => Ok(Some(sig)),
        Err(e) => {
            crate::books::reservation_refused(app, seller, day, &e)?;
            Err(e)
        }
    }
}

/// Checks `seller`'s report that they locked order `order`'s ORN: they
/// reserved it, with the wallet the lock is from; the order is on Solana for
/// them with time left to settle; and the lock on Orien pays the buyer the
/// ORN under the order's hash, and ends soon enough. The seller's SOL
/// address, the fill's deadline and the epoch the lock ends. Blocking.
///
/// Whoever reports a lock is paid for it, so it must be their own: an earlier
/// seller's lock under the same hash can still be waiting. For the same
/// reason a good lock refused here keeps the order from being sold until it
/// ends. The next sale lets the secret out, and this lock's ORN with it.
///
/// A lock too late to settle, or a long one, would only keep the buyer's SOL
/// held: the ORN can't be claimed any more, and the order goes back only
/// once the lock is over.
pub fn check_lock(app: &crate::api::App, chain: &dyn OrderChain, order: &FundedOrder, seller: i64, lock_from: &AccountId, lock_seq: u64) -> Result<(String, i64, u64)> {
    let (seller_sol, wallet, reserved_at) =
        app.store_lock().funded_reservation(order.id, seller)?.ok_or_else(|| anyhow!("you haven't reserved that order"))?;
    if wallet.as_deref() != Some(lock_from.to_string().as_str()) {
        bail!("that ORN lock isn't from the wallet you reserved this order with");
    }
    let acct = chain.read_order(&solana::address(&order.order_pubkey)?)?.ok_or_else(|| anyhow!("that order is no longer on Solana"))?;
    let t = chain.now()?;
    // Solana may not show their fill yet. Once its time is up, an open order
    // is one that went back.
    if acct.state != STATE_FILLED && t < reserved_at.saturating_add(order.max_fill_window) {
        bail!("Solana hasn't finalized your fill yet; try again in a few seconds");
    }
    let buyer_orien = order.buyer_orien.parse::<AccountId>().map_err(|_| anyhow!("bad buyer address"))?;
    let hash: [u8; 32] = hex::decode(&order.hash).ok().and_then(|b| b.try_into().ok()).ok_or_else(|| anyhow!("bad hash"))?;
    let proven = app.payments().proven_lock(lock_from, lock_seq)?.ok_or_else(|| anyhow!("the seller's ORN lock is not proven on Orien yet"))?;
    check_proven_lock(&proven, &buyer_orien, order.orn, &hash, None, 1)?;
    let until = proven.made.as_ref().map(|e| e.until).ok_or_else(|| anyhow!("no active ORN lock found at that address and sequence"))?;
    let refuse = |why: String| -> Result<(String, i64, u64)> {
        app.store_lock().keep_funded_resell_from(order.id, until)?;
        bail!(why)
    };
    if until > proven.epoch.saturating_add(MAX_LOCK_EPOCHS) {
        return refuse(format!("that ORN lock runs too long; lock until at most {MAX_LOCK_EPOCHS} epochs ahead"));
    }
    if acct.state != STATE_FILLED || solana::text(&acct.seller) != seller_sol {
        return refuse("your time to sell into that order ran out, so the sale was not made; your ORN come back to your wallet when their lock ends".into());
    }
    if t + CLAIM_MARGIN_SECONDS >= acct.fill_deadline {
        return refuse("too little time is left to settle this sale, so it was not made; your ORN come back to your wallet when their lock ends".into());
    }
    // Checked here too: Solana takes a fill sent without this server.
    if app.store_lock().funded_resell_from(order.id)?.is_some_and(|from| proven.epoch < from) {
        return refuse("an earlier seller's ORN are still locked for this order, so the sale was not made; your ORN come back to your wallet when their lock ends".into());
    }
    Ok((seller_sol, acct.fill_deadline, until))
}

/// What Orien says of a filled order's ORN lock (see `books::lock_says`),
/// keeping the lock's end the first time it is read.
fn funded_lock_says(app: &crate::api::App, order: &FundedOrder, t: i64) -> Result<LockSays> {
    let lock = funded_lock(app, order);
    let mut until = app.store_lock().funded_marks(order.id)?.lock_until;
    // A lock over before its end was kept: long past the deadline, its end
    // is past too.
    if until.is_none() && t >= order.fill_deadline.unwrap_or(i64::MAX).saturating_add(LOCK_OVER_SECONDS) {
        until = lock.as_ref().ok().and_then(|l| l.as_ref()).map(|l| l.epoch);
    }
    Ok(lock_says(&lock, until))
}

fn funded_lock(app: &crate::api::App, order: &FundedOrder) -> Result<Option<orien_net::client::ProvenLock>> {
    let (Some(from), Some(seq)) = (order.lock_from.as_deref(), order.lock_seq) else { return Ok(None) };
    let from = from.parse::<AccountId>().map_err(|_| anyhow!("bad lock address"))?;
    let lock = app.payments().proven_lock_checked(&from, seq)?;
    if let Some(escrow) = lock.as_ref().and_then(|l| l.made.as_ref()) {
        app.store_lock().keep_funded_lock_until(order.id, escrow.until)?;
    }
    Ok(lock)
}

/// The end of a filled order's ORN lock when the order may go back before it:
/// the lock runs longer than any this server now takes, and was reported so
/// late that this server can never have tried to claim it, so the secret
/// hasn't left here. The order is then not sold again until the lock ends.
/// On Solana anyone may reopen an order past its deadline, so waiting here
/// protected nobody. Any other long lock is left alone and the founder told.
fn may_go_back_early(app: &crate::api::App, order: &FundedOrder, t: i64) -> Result<Option<u64>> {
    let Some(deadline) = order.fill_deadline.filter(|d| t >= *d) else { return Ok(None) };
    let Ok(Some(proven)) = funded_lock(app, order) else { return Ok(None) };
    let Some(until) = app.store_lock().funded_marks(order.id)?.lock_until else { return Ok(None) };
    if until <= proven.epoch.saturating_add(MAX_LOCK_EPOCHS) {
        return Ok(None);
    }
    // `updated` is when the lock was reported, by this server's clock.
    // Solana's time as read here can run behind it by up to
    // `SPARE_TIME_BEHIND`, so only a report later than that allows for counts.
    let never_tried = order.updated as i64 + CLAIM_MARGIN_SECONDS - crate::order_solana::SPARE_TIME_BEHIND >= deadline;
    if proven.checked && proven.secret.is_none() && never_tried {
        return Ok(Some(until));
    }
    app.alerts().trouble_every(
        &format!("funded-order-{}-long-lock", order.id),
        format!(
            "Funded buy order #{} is past its deadline, but its seller's ORN lock runs until epoch {until} (now {}), and the ORN may have been claimed. The buyer's {} lamports wait until then. Check the lock on Orien, then reopen the order on Solana by hand if its secret is not out.",
            order.id, proven.epoch, order.lamports
        ),
        std::time::Duration::from_secs(86_400),
    );
    Ok(None)
}

/// Whether any SOL claim sent for order `id` landed.
fn funded_claim_landed(app: &crate::api::App, chain: &dyn OrderChain, id: i64) -> Result<bool> {
    let sigs = app.store_lock().funded_claims(id)?;
    Ok(sigs.iter().any(|sig| chain.landed(sig).unwrap_or(None) == Some(true)))
}

/// The seller was paid: the order is done, and both are told. Whether it
/// wasn't known yet.
fn funded_done(app: &Arc<crate::api::App>, order: &FundedOrder, sig: Option<&str>) -> Result<bool> {
    let new = app.store_lock().mark_funded_done(order.id, sig)?;
    if new {
        if let Some(seller) = order.seller {
            let store = app.store_lock();
            if let Some(day) = store.funded_reserved_day(order.id, seller)? {
                crate::books::reservation_sold(&store, seller, day)?;
            }
        }
        app.alerts().fine(&format!("funded-order-{}", order.id), &format!("Funded buy order #{}: its seller was paid after all.", order.id));
        notify_done(app, order);
    }
    Ok(new)
}

/// A filled order is gone from Solana: done if its SOL was claimed for the
/// seller, closed if it went back to the buyer, and the founder told when
/// the buyer has the ORN too. Kept while Orien can't say. Whether it is done.
fn funded_gone(app: &Arc<crate::api::App>, chain: &dyn OrderChain, order: &FundedOrder, t: i64) -> Result<bool> {
    let landed = funded_claim_landed(app, chain, order.id)?;
    let seen = order.fill_deadline.map(|d| (d, app.store_lock().funded_marks(order.id).ok().and_then(|m| m.seen_at).unwrap_or(0)));
    let step = if order.orn_claimed {
        match (landed, gone_after_orn_claimed(seen, t)) {
            (true, _) | (_, "done") => FilledGone::Done,
            (_, "released") => FilledGone::Owed,
            _ => FilledGone::Unsure,
        }
    } else {
        let says = if landed { LockSays::Unknown } else { funded_lock_says(app, order, t)? };
        filled_gone_step(landed, seen, t, says)
    };
    let closed = if t >= order.expiry { "expired" } else { "cancelled" };
    match step {
        FilledGone::Done => return funded_done(app, order, None),
        FilledGone::Released => app.store_lock().close_funded_order(order.id, closed)?,
        FilledGone::Owed | FilledGone::Unsure => {
            app.store_lock().close_funded_order(order.id, closed)?;
            let sure = if step == FilledGone::Unsure { " (it may have been claimed for the seller just before its deadline; check Solana)" } else { "" };
            app.alerts().event(format!("🔴 {}{sure}.", owed_text(order)));
        }
        FilledGone::Wait => eprintln!("funded order #{}: gone from Solana; Orien can't say yet whether its ORN were claimed", order.id),
    }
    Ok(false)
}

fn owed_text(order: &FundedOrder) -> String {
    format!(
        "Funded buy order #{}: its {} ORN were claimed for the buyer, but its SOL can no longer be claimed for the seller: {} is owed {} lamports",
        order.id,
        crate::store::orn(order.orn),
        order.seller_sol.as_deref().unwrap_or("the seller"),
        order.lamports
    )
}

/// Runs one settlement & housekeeping pass across all active funded buy orders.
///
/// SECURITY INVARIANT: the server NEVER uses or relays secret S until it has
/// verified the seller's ORN lock directly against Orien validators, with
/// Solana still holding the SOL for that seller long enough to claim it.
pub fn settle_once(app: &Arc<crate::api::App>) -> Result<usize> {
    let Some(chain) = app.order_chain() else {
        return Ok(0);
    };
    static SETTLING: Mutex<()> = Mutex::new(());
    let _one = SETTLING.lock().unwrap_or_else(|p| p.into_inner());
    let ids = app.store_lock().active_funded_order_ids()?;
    // With no order there is nothing to ask Solana.
    if ids.is_empty() {
        return Ok(0);
    }
    let mut settled = 0usize;
    let t = chain.now()?;
    for id in ids {
        match settle_order(app, chain.as_ref(), id, t) {
            Ok(done) => settled += usize::from(done),
            Err(e) => eprintln!("funded order #{id}: {e:#}"),
        }
    }
    Ok(settled)
}

/// One order's part of `settle_once`. Whether it is newly done.
fn settle_order(app: &Arc<crate::api::App>, chain: &dyn OrderChain, id: i64, t: i64) -> Result<bool> {
    let Some(OrderWithSecret { mut order, secret }) = app.store_lock().funded_order_with_secret(id)? else { return Ok(false) };
    let order_pk = solana::address(&order.order_pubkey)?;
    let buyer_pk = solana::address(&order.buyer_sol)?;

    // 1. Account already closed on Solana. A "no account"
    // from the free public services gets here only once they all said so
    // twice, 30 s apart (`order_solana`).
    let Some(acct) = chain.read_order(&order_pk).context("cannot read Solana account")? else {
        if order.state == "filled" {
            return funded_gone(app, chain, &order, t);
        }
        app.store_lock().close_funded_order(id, if t >= order.expiry { "expired" } else { "cancelled" })?;
        return Ok(false);
    };
    let filled = order.state == "filled";
    // Solana holds the SOL for this very fill: not reopened since, nor
    // filled again by someone else.
    let held = filled
        && acct.state == STATE_FILLED
        && Some(solana::text(&acct.seller)) == order.seller_sol
        && Some(acct.fill_deadline) == order.fill_deadline;

    // 2. A filled order whose ORN aren't known to be claimed.
    if filled && !order.orn_claimed {
        if held {
            app.store_lock().funded_seen(id, t)?;
        }
        let claimed = if held && t + CLAIM_MARGIN_SECONDS < acct.fill_deadline {
            claim_orn(app, &order, &secret)?
        } else {
            // Too late to claim the ORN here. The order goes back only once
            // Orien proves they weren't claimed and can't be any more: a
            // second seller's sale would let this one's secret out.
            match funded_lock_says(app, &order, t)? {
                LockSays::Revealed => {
                    app.store_lock().mark_funded_orn_claimed(id)?;
                    true
                }
                LockSays::Unknown => match may_go_back_early(app, &order, t)? {
                    Some(until) => {
                        app.store_lock().keep_funded_resell_from(id, until)?;
                        false
                    }
                    None => return Ok(false),
                },
                LockSays::Unclaimed if held && t < acct.fill_deadline => return Ok(false),
                LockSays::Unclaimed => false,
            }
        };
        if !claimed && held && t < acct.fill_deadline {
            return Ok(false);
        }
        order.orn_claimed = claimed;
    }

    // 3. ORN claimed for the buyer: the seller's SOL must follow. Done once
    // that claim has landed; sent again if it hasn't.
    if filled && order.orn_claimed {
        if funded_claim_landed(app, chain, id)? {
            return funded_done(app, &order, None);
        }
        if !held || secret_out_alarms(acct.fill_deadline, t) {
            app.alerts().trouble_once(&format!("funded-order-{id}"), format!("{}. Check Solana.", owed_text(&order)));
            return Ok(false);
        }
        let sent = app.store_lock().funded_marks(id)?.claim;
        let sent = sent.map(|(sig, at)| (at, chain.landed(&sig).unwrap_or(None)));
        if orn_claimed_step(sent, acct.fill_deadline, t) == ClaimStep::Send {
            // Never log the secret!
            let sig = chain.relay_claim(&order_pk, &acct.seller, &acct.terms.buyer, &secret).context("Solana claim relay failed")?;
            eprintln!("funded order #{id}: sent the SOL claim to {} ({sig})", solana::text(&acct.seller));
            app.store_lock().funded_claim_sent(id, &sig, t)?;
            if chain.landed(&sig).unwrap_or(None) == Some(true) {
                return funded_done(app, &order, Some(&sig));
            }
        }
        return Ok(false);
    }

    // 4. Order expired on Solana -> relay expire to refund buyer.
    if t >= acct.terms.expiry {
        chain.relay_expire(&order_pk, &buyer_pk).context("cannot relay expire")?;
        eprintln!("funded order #{id}: expired and refunded buyer");
        app.store_lock().close_funded_order(id, "expired")?;
        return Ok(false);
    }

    // 5. A lapsed fill (whether or not the seller reported an ORN lock) -> relay reopen.
    if acct.state == STATE_FILLED && t >= acct.fill_deadline {
        chain.relay_reopen(&order_pk, &buyer_pk).context("cannot relay reopen")?;
        eprintln!("funded order #{id}: fill lapsed, reopened order");
        if !filled {
            app.store_lock().funded_reservation_lapsed(id, &solana::text(&acct.seller))?;
        }
        app.store_lock().reopen_funded_order(id)?;
    } else if filled {
        // Reopened on Solana by someone else.
        app.store_lock().reopen_funded_order(id)?;
    }
    Ok(false)
}

/// Checks a filled order's ORN lock directly on Orien and claims it for the
/// buyer. Whether the buyer has the ORN.
fn claim_orn(app: &crate::api::App, order: &FundedOrder, secret: &[u8; 32]) -> Result<bool> {
    let id = order.id;
    let (Some(from), Some(seq)) = (order.lock_from.as_deref(), order.lock_seq) else { return Ok(false) };
    let from = from.parse::<AccountId>().map_err(|_| anyhow!("bad lock address"))?;
    let buyer_orien = order.buyer_orien.parse::<AccountId>().map_err(|_| anyhow!("bad buyer address"))?;
    let hash: [u8; 32] = hex::decode(&order.hash).ok().and_then(|b| b.try_into().ok()).ok_or_else(|| anyhow!("bad hash"))?;
    let lock = funded_lock(app, order)?.ok_or_else(|| anyhow!("the seller's ORN lock is not proven on Orien yet"))?;
    // Already claimed on Orien (e.g. buyer's own open wallet claimed it)?
    if !check_proven_lock(&lock, &buyer_orien, order.orn, &hash, Some(secret), 1).context("waiting for a valid ORN lock")? {
        app.payments().claim_lock(&from, seq, &buyer_orien, order.orn, *secret).context("ORN claim failed")?;
        // Never log the secret!
        eprintln!("funded order #{id}: claimed {} ORN on Orien for buyer", crate::store::orn(order.orn));
    }
    app.store_lock().mark_funded_orn_claimed(id)?;
    Ok(true)
}

fn notify_done(app: &Arc<crate::api::App>, order: &FundedOrder) {
    let orn = crate::store::orn(order.orn);
    let sol = format!("{} SOL", format!("{:.4}", order.lamports as f64 / 1e9).trim_end_matches('0').trim_end_matches('.'));
    app.tell(crate::push::Event {
        account: order.buyer,
        address: Some(order.buyer_orien.clone()),
        body: format!("Buy order filled: {orn} ORN are in your wallet"),
        kind: "swap",
        open: serde_json::json!({ "order": order.id }),
    });
    if let Some(seller) = order.seller {
        app.tell(crate::push::Event {
            account: seller,
            address: order.lock_from.clone(),
            body: format!("Order settled: {sol} sent to your SOL wallet"),
            kind: "swap",
            open: serde_json::json!({ "order": order.id }),
        });
    }
}

/// Background worker that settles funded buy orders every few seconds so
/// sellers are paid in ~1 minute without either side staying online.
pub fn watch(app: Arc<crate::api::App>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(8));
        loop {
            tick.tick().await;
            let app_clone = app.clone();
            let _ = tokio::task::spawn_blocking(move || {
                if let Err(e) = settle_once(&app_clone) {
                    eprintln!("funded orders watcher: {e}");
                }
            })
            .await;
            crate::api::price_finished_orders(&app).await;
        }
    });
}
