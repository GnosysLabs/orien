//! The swap board: offers of ORN for Bitcoin, and the codes the two
//! wallets pass each other through it. The swap itself runs in the wallets;
//! the board only carries messages and cannot touch anyone's coins.
//!
//! An offer is open; a buyer takes it and it is held for them; the seller's
//! wallet locks the ORN and posts its offer code; the buyer's wallet pays the
//! Bitcoin and posts its reply code; the swap runs and either side marks it
//! done or cancelled. A hold whose next step does not come in time lapses,
//! the offer opens again, and the buyer is counted as having let it lapse.

use crate::store::{Store, now};
use anyhow::{Result, bail};
use orien_swap::sol::{MIN_LAMPORTS, SolOffer, SolReply};
use orien_swap::swap::{Offer, Reply};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

/// How long each step may take before the hold lapses.
pub const HOLD_SECONDS: u64 = 30 * 60;
/// How long a device's claim to run a taken offer lasts without its offer code.
pub const RUN_SECONDS: u64 = 5 * 60;
/// How recently a seller's Orien Wallet must have asked about its swaps to
/// count as open: only it can lock the ORN.
pub const ONLINE_SECONDS: u64 = 2 * 60;
/// How long a taken offer waits for a seller whose wallet has gone quiet,
/// before the hold lapses. An open wallet locks in about a minute.
pub const QUIET_SECONDS: u64 = 5 * 60;
/// An open Orien Wallet asks every few seconds: that it is there is saved
/// only this often.
pub(crate) const SEEN_AGAIN: u64 = 20;
/// Offers one account may have on the board at once.
pub const MAX_OFFERS: i64 = 20;
/// Lapses in a week after which an account may not take offers for a week.
pub const LAPSES_ALLOWED: i64 = 2;
/// The swap rules of a wallet that sells part of an order (posting one
/// needs them).
pub const PART_SWAP_VERSION: u32 = 5;
/// Said to a buyer whose price isn't the offer's any more.
pub const PRICE_CHANGED: &str = "The price just changed. Look at it again before you buy.";
/// Sell offers one buyer may have taken and under way at once.
pub const MAX_TAKES: i64 = 5;
/// Parts of one locked order a buyer may have at once that they haven't paid.
pub const MAX_UNPAID: i64 = 2;
const WEEK: u64 = 7 * 24 * 3600;
/// The first moment whose trades count as ORN's price: 21 December 2026,
/// midnight Pacific. Those before it were tests of the Exchange. They stay in
/// the database and among their own traders' trades, and out of the public history.
pub const TRADES_SINCE: u64 = 1_797_840_000;
/// The smallest swap, as the wallet allows on a quiet Bitcoin day. On a
/// busy one the wallet asks for more before anyone pays.
pub const MIN_SATS: u64 = orien_swap::swap::MIN_SATS;
/// ORN locked in a sell order, in the explorer's answers: the wallet's own
/// words for its activity.
pub const SELL: &str = "sell";
/// ORN sold into someone's buy order, likewise.
pub const SOLD: &str = "sold";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SwapOffer {
    pub id: i64,
    pub seller: i64,
    pub seller_name: String,
    pub seller_picture: Option<String>,
    /// Swaps the seller has finished, as buyer or seller.
    pub seller_done: i64,
    pub orn: u64,
    /// "sol" or "btc": what the buyer pays with.
    pub coin: String,
    /// The price, for a Bitcoin offer; 0 for a SOL one.
    pub sats: u64,
    /// The price, for a SOL offer; 0 for a Bitcoin one.
    pub lamports: u64,
    /// open, held, swapping, done, cancelled or closed.
    pub state: String,
    pub created: u64,
    /// Whether the maker's Orien Wallet is open now (asked about its swaps
    /// in the last two minutes): only then can a taken offer start.
    pub seller_online: bool,
    /// "sell" (offering ORN for SOL/BTC) or "buy" (offering SOL/BTC for ORN).
    pub side: String,
    /// For a part someone bought of an order: that order. The seller's
    /// wallet sells it on the order's approval.
    pub parent: Option<i64>,
    /// Its ORN are locked on the Orien network until they sell or come back,
    /// and the Market sells them: the seller's wallet can be closed (see
    /// locked.rs).
    pub locked: bool,
    /// For an order that went on under another number, as a new price gives
    /// it one: the number it has now. This one can't be bought any more.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaced_by: Option<i64>,
}

/// An offer as one of its two sides sees it, with what their wallet needs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MySwap {
    pub offer: SwapOffer,
    pub selling: bool,
    /// For the seller: the Bitcoin address to be paid at, when the offer
    /// says so (offers posted from the website, and newer wallets).
    pub payout: Option<String>,
    /// For the seller: the Orien address the ORN come from.
    pub wallet: Option<String>,
    /// For the seller of an open offer: that wallet no longer holds the
    /// offer's ORN, so the offer is off the board until it does.
    pub short_of_orn: bool,
    /// For the seller: the device running the swap, once one claimed it.
    pub runner: Option<String>,
    pub taker: Option<i64>,
    pub taker_name: Option<String>,
    /// The buyer's Orien address, which the seller locks the ORN for.
    pub taker_wallet: Option<String>,
    pub offer_code: Option<String>,
    pub reply_code: Option<String>,
    /// When the current step lapses, while the offer is held or swapping.
    pub due: Option<u64>,
    /// Whether this side's wallet has reported how the swap ended.
    pub finished: bool,
    /// For the seller, when the ORN are locked: the account that sells them
    /// for the Market, and the number of the order that locked them, once
    /// the Market has seen it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sale_seq: Option<u64>,
    /// For the seller: ORN held for buyers who never paid. They go back into
    /// this order by themselves, within hours.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coming_back: Option<u64>,
}

const OFFER: &str = "SELECT o.id, o.seller, a.name, a.picture,
        (SELECT COUNT(*) FROM swap_offers d WHERE d.state = 'done' AND (d.seller = o.seller OR d.taker = o.seller)),
        o.orn, o.sats, o.state, o.created, o.coin,
        o.sale IS NOT NULL OR EXISTS (SELECT 1 FROM app_seen s WHERE s.account = o.seller
                AND s.at > CAST(strftime('%s', 'now') AS INTEGER) - 120) AND NOT (EXISTS (SELECT 1 FROM swap_ready r WHERE r.offer = o.id AND r.ready = 0
                    AND r.at > CAST(strftime('%s', 'now') AS INTEGER) - 120)
                AND NOT EXISTS (SELECT 1 FROM swap_ready r WHERE r.offer = o.id AND r.ready = 1
                    AND r.at > CAST(strftime('%s', 'now') AS INTEGER) - 120)),
        o.side, o.parent, o.sale IS NOT NULL, o.replaced_by
     FROM swap_offers o JOIN accounts a ON a.id = o.seller";

fn offer_row(row: &rusqlite::Row) -> rusqlite::Result<SwapOffer> {
    Ok(SwapOffer {
        id: row.get(0)?,
        seller: row.get(1)?,
        seller_name: row.get(2)?,
        seller_picture: row.get(3)?,
        seller_done: row.get(4)?,
        orn: row.get::<_, i64>(5)? as u64,
        // The price column holds the coin's smallest unit.
        sats: if row.get::<_, String>(9)? == "sol" { 0 } else { row.get::<_, i64>(6)? as u64 },
        lamports: if row.get::<_, String>(9)? == "sol" { row.get::<_, i64>(6)? as u64 } else { 0 },
        coin: row.get(9)?,
        state: row.get(7)?,
        created: row.get(8)?,
        seller_online: row.get(10)?,
        side: row.get(11)?,
        parent: row.get(12)?,
        locked: row.get(13)?,
        replaced_by: row.get(14)?,
    })
}

/// A Bitcoin address, checked, to be paid at.
fn bitcoin_address(text: &str) -> Result<String> {
    use std::str::FromStr;
    let text = text.trim();
    orien_swap::bitcoin::Address::from_str(text)
        .ok()
        .and_then(|address| address.require_network(orien_swap::bitcoin::Network::Bitcoin).ok())
        .map(|_| text.to_string())
        .ok_or_else(|| anyhow::anyhow!("that is not a Bitcoin address"))
}

impl Store {
    pub(crate) fn create_swap_tables(&self) -> Result<()> {
        self.create_swap_tables_first()?;
        // Added after the board was first built: where the buyer wants the ORN.
        let has: bool = self
            .db
            .prepare("SELECT 1 FROM pragma_table_info('swap_offers') WHERE name = 'taker_address'")?
            .exists([])?;
        if !has {
            self.db.execute("ALTER TABLE swap_offers ADD COLUMN taker_address TEXT", [])?;
        }
        // Added later still: what any of the seller's wallets needs to run
        // the swap (the Bitcoin address to be paid at, and the wallet the
        // ORN come from), and which of the seller's devices is running it.
        let has_payout: bool = self
            .db
            .prepare("SELECT 1 FROM pragma_table_info('swap_offers') WHERE name = 'payout'")?
            .exists([])?;
        let has_coin: bool =
            self.db.prepare("SELECT 1 FROM pragma_table_info('swap_offers') WHERE name = 'coin'")?.exists([])?;
        if !has_coin {
            // Added for SOL swaps: what the buyer pays with. The sats column
            // holds the price in that coin's smallest unit.
            self.db.execute("ALTER TABLE swap_offers ADD COLUMN coin TEXT NOT NULL DEFAULT 'btc'", [])?;
        }
        if !has_payout {
            self.db.execute_batch(
                "ALTER TABLE swap_offers ADD COLUMN payout TEXT;
                 ALTER TABLE swap_offers ADD COLUMN wallet TEXT;
                 ALTER TABLE swap_offers ADD COLUMN runner TEXT;
                 ALTER TABLE swap_offers ADD COLUMN runner_at INTEGER;",
            )?;
        }
        // Added for the public history: when a swap finished as done, and
        // what it was worth in dollars then (unknown for older swaps).
        let has_finished = self.db.prepare("SELECT 1 FROM pragma_table_info('swap_offers') WHERE name = 'finished'")?.exists([])?;
        if !has_finished {
            self.db.execute_batch(
                "ALTER TABLE swap_offers ADD COLUMN finished INTEGER;
                 ALTER TABLE swap_offers ADD COLUMN usd REAL;
                 UPDATE swap_offers SET finished = updated WHERE state = 'done';",
            )?;
        }
        // Added for buy offers: "sell" (default) or "buy".
        let has_side = self.db.prepare("SELECT 1 FROM pragma_table_info('swap_offers') WHERE name = 'side'")?.exists([])?;
        if !has_side {
            self.db.execute("ALTER TABLE swap_offers ADD COLUMN side TEXT NOT NULL DEFAULT 'sell'", [])?;
        }
        // Added for partial fills: the order a taken part was split from.
        let has_parent = self.db.prepare("SELECT 1 FROM pragma_table_info('swap_offers') WHERE name = 'parent'")?.exists([])?;
        if !has_parent {
            self.db.execute("ALTER TABLE swap_offers ADD COLUMN parent INTEGER", [])?;
        }
        // An order's parts are looked for each time a shared offer's card asks
        // what became of it.
        self.db.execute("CREATE INDEX IF NOT EXISTS swap_offers_parent ON swap_offers(parent) WHERE parent IS NOT NULL", [])?;
        // Added to tell a merged order from a withdrawn one: the order it
        // went into (unknown for those merged before).
        let has_joined = self.db.prepare("SELECT 1 FROM pragma_table_info('swap_offers') WHERE name = 'joined'")?.exists([])?;
        if !has_joined {
            self.db.execute("ALTER TABLE swap_offers ADD COLUMN joined INTEGER", [])?;
        }
        // Added for sell orders that lock their ORN: the order whose locked
        // ORN this one sells (its own number, or the one it was split from),
        // and whether a part's ORN went back into the order.
        let has_sale = self.db.prepare("SELECT 1 FROM pragma_table_info('swap_offers') WHERE name = 'sale'")?.exists([])?;
        if !has_sale {
            self.db.execute_batch(
                "ALTER TABLE swap_offers ADD COLUMN sale INTEGER;
                 ALTER TABLE swap_offers ADD COLUMN returned INTEGER;",
            )?;
        }
        self.db.execute("CREATE INDEX IF NOT EXISTS swap_offers_sale ON swap_offers(sale) WHERE sale IS NOT NULL", [])?;
        // Added for new prices, each of which gives an order a new number: the
        // number that came next, and the first one the order had.
        let has_replaced = self.db.prepare("SELECT 1 FROM pragma_table_info('swap_offers') WHERE name = 'replaced_by'")?.exists([])?;
        if !has_replaced {
            self.db.execute_batch(
                "ALTER TABLE swap_offers ADD COLUMN replaced_by INTEGER;
                 ALTER TABLE swap_offers ADD COLUMN first INTEGER;",
            )?;
        }
        self.db.execute("CREATE INDEX IF NOT EXISTS swap_offers_replaced ON swap_offers(replaced_by) WHERE replaced_by IS NOT NULL", [])?;
        // The explorer looks for the offers that locked ORN for an address.
        self.db.execute(
            "CREATE INDEX IF NOT EXISTS swap_offers_locked_for ON swap_offers(taker_address) WHERE sale IS NULL AND offer_code IS NOT NULL",
            [],
        )?;
        self.create_sale_tables()?;
        // What each of the seller's devices says of an open offer: whether
        // it can lock for it unattended (an offer posted before that app,
        // never approved there, can't).
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS swap_ready (
                 offer INTEGER NOT NULL,
                 device TEXT NOT NULL,
                 ready INTEGER NOT NULL,
                 at INTEGER NOT NULL,
                 PRIMARY KEY (offer, device)
             );
             -- The last number an offer was given. Offers go with a deleted
             -- account, and SQLite would give the newest one's number again.
             CREATE TABLE IF NOT EXISTS swap_numbers (id INTEGER PRIMARY KEY CHECK (id = 1), last INTEGER NOT NULL);",
        )?;
        Ok(())
    }

    /// The first time: offers are numbered past every number still written
    /// down anywhere. Once all tables are there.
    pub(crate) fn number_offers(&self) -> Result<()> {
        self.db.execute(
            "INSERT OR IGNORE INTO swap_numbers (id, last)
             SELECT 1, MAX((SELECT COALESCE(MAX(id), 0) FROM swap_offers), (SELECT COALESCE(MAX(offer), 0) FROM sell_sales),
                           (SELECT COALESCE(MAX(offer), 0) FROM sell_parts), (SELECT COALESCE(MAX(offer), 0) FROM swap_ready),
                           (SELECT COALESCE(MAX(ref), 0) FROM trades_goal_trades WHERE source = 'offer'))",
            [],
        )?;
        Ok(())
    }

    /// The number for the next offer, which none ever had. Every row of
    /// `swap_offers` is written with one.
    pub(crate) fn offer_number(&self) -> Result<i64> {
        // What an older release of this server gave counts too.
        Ok(self.db.query_row(
            "UPDATE swap_numbers SET last = MAX(last, (SELECT COALESCE(MAX(id), 0) FROM swap_offers)) + 1 WHERE id = 1 RETURNING last",
            [],
            |r| r.get(0),
        )?)
    }

    /// Swaps finished as done whose dollar value was kept, newest first,
    /// before `before` (seconds since 1970): what ORN traded for, with no
    /// names or addresses. None from before `TRADES_SINCE`. Up to `limit`.
    pub fn swap_history(&self, before: Option<u64>, limit: u32) -> Result<Vec<serde_json::Value>> {
        let mut statement = self.db.prepare(
            "SELECT orn, coin, sats, usd, finished FROM swap_offers
             WHERE state = 'done' AND usd IS NOT NULL AND finished < ?1 AND finished >= ?3
             ORDER BY finished DESC, id DESC LIMIT ?2",
        )?;
        let rows = statement.query_map(params![before.unwrap_or(i64::MAX as u64) as i64, limit, TRADES_SINCE as i64], |r| {
            let coin: String = r.get(1)?;
            let price = r.get::<_, i64>(2)? as u64;
            let mut swap = serde_json::json!({
                "orn": r.get::<_, i64>(0)? as u64,
                "coin": coin,
                "usd": r.get::<_, Option<f64>>(3)?,
                "at": r.get::<_, i64>(4)? as u64,
            });
            swap[if coin == "sol" { "lamports" } else { "sats" }] = serde_json::json!(price);
            Ok(swap)
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What tells `account`'s trades from payments in its wallets' history: the
    /// agents its sell orders locked ORN to, and the orders ("sender/number")
    /// that locked ORN for one buyer.
    pub fn own_locks(&self, account: i64) -> Result<(Vec<String>, Vec<String>)> {
        let agents = self.db.prepare("SELECT agent FROM sell_sales WHERE seller = ?1")?.query_map([account], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let mut sold: Vec<String> = self
            .db
            .prepare(
                "SELECT lock_from || '/' || lock_seq FROM book_parts WHERE seller = ?1 AND lock_from IS NOT NULL AND lock_seq IS NOT NULL
                 UNION SELECT lock_from || '/' || lock_seq FROM funded_orders WHERE seller = ?1 AND lock_from IS NOT NULL AND lock_seq IS NOT NULL",
            )?
            .query_map([account], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        // Sell offers from before ORN were locked when listed. An offer's
        // `seller` is whoever posted it.
        let codes: Vec<String> = self
            .db
            .prepare(
                "SELECT offer_code FROM swap_offers WHERE sale IS NULL AND offer_code IS NOT NULL
                 AND ((side = 'sell' AND seller = ?1) OR (side = 'buy' AND taker = ?1))",
            )?
            .query_map([account], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        sold.extend(codes.iter().filter_map(|code| SolOffer::read(code).ok()).map(|offer| format!("{}/{}", offer.lock.from, offer.lock.seq)));
        Ok((agents, sold))
    }

    /// Which of the orders `address` sent (each one's number and who it went
    /// to) were trades, in the same order: [`SELL`], [`SOLD`] or neither. As
    /// `own_locks`, for anyone's address, and for the public explorer: only
    /// the word, never which Exchange order, account or price it was.
    pub(crate) fn trades_among(&self, address: &str, sent: &[(Option<u64>, Option<&str>)]) -> Result<Vec<Option<&'static str>>> {
        if sent.is_empty() {
            return Ok(vec![]);
        }
        let sold: HashSet<i64> = self
            .db
            .prepare_cached(
                "SELECT lock_seq FROM book_parts WHERE lock_from = ?1 AND lock_seq IS NOT NULL
                 UNION SELECT lock_seq FROM funded_orders WHERE lock_from = ?1 AND lock_seq IS NOT NULL",
            )?
            .query_map([address], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut agent = self.db.prepare_cached("SELECT 1 FROM sell_sales WHERE agent = ?1")?;
        // Offers from before ORN were locked when listed. Their codes say
        // which order locked the ORN; only those for the same buyer are read.
        let mut codes = self.db.prepare_cached("SELECT offer_code FROM swap_offers WHERE taker_address = ?1 AND sale IS NULL AND offer_code IS NOT NULL")?;
        // By who it went to: whether that is an agent, and the orders that
        // locked ORN for them.
        let mut known: HashMap<&str, (bool, HashSet<u64>)> = HashMap::new();
        let mut words = Vec::with_capacity(sent.len());
        for (seq, to) in sent {
            let (to_agent, old) = match to {
                Some(to) => {
                    if !known.contains_key(to) {
                        let read = codes.query_map([to], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
                        let locks = read.iter().filter_map(|code| SolOffer::read(code).ok()).map(|offer| offer.lock);
                        let old = locks.filter(|lock| lock.from.to_string() == address).map(|lock| lock.seq).collect();
                        known.insert(to, (agent.exists([to])?, old));
                    }
                    let (to_agent, old) = &known[to];
                    (*to_agent, Some(old))
                }
                None => (false, None),
            };
            let was_sold = seq.is_some_and(|seq| sold.contains(&(seq as i64)) || old.is_some_and(|old| old.contains(&seq)));
            words.push(if was_sold { Some(SOLD) } else { to_agent.then_some(SELL) });
        }
        Ok(words)
    }

    /// The trades of the public history (`swap_history`, `funded_order_history`
    /// and `book_history`) that `account` bought or sold in, newest first, with
    /// the side it was on. Nothing about the other side. Up to `limit`.
    pub fn own_trades(&self, account: i64, limit: u32) -> Result<Vec<serde_json::Value>> {
        // An offer's `seller` is whoever posted it: the buyer of the ORN when its side is "buy".
        let mut statement = self.db.prepare(
            "SELECT orn, coin, amount, at, mine FROM (
                 SELECT orn, coin, sats AS amount, finished AS at, usd, state,
                        CASE WHEN (seller = ?1) = (side = 'sell') THEN 'sell' ELSE 'buy' END AS mine
                 FROM swap_offers WHERE seller = ?1 OR taker = ?1
                 UNION ALL
                 SELECT p.orn, 'sol', p.lamports, p.finished, p.usd, p.state, CASE WHEN p.seller = ?1 THEN 'sell' ELSE 'buy' END
                 FROM book_parts p JOIN book_orders o ON o.id = p.order_id WHERE p.seller = ?1 OR o.buyer = ?1
                 UNION ALL
                 SELECT orn, 'sol', lamports, finished, usd, state, CASE WHEN seller = ?1 THEN 'sell' ELSE 'buy' END
                 FROM funded_orders WHERE seller = ?1 OR buyer = ?1
             ) WHERE state = 'done' AND at IS NOT NULL AND usd IS NOT NULL
             ORDER BY at DESC LIMIT ?2",
        )?;
        let rows = statement.query_map(params![account, limit], |r| {
            let coin: String = r.get(1)?;
            let amount = r.get::<_, i64>(2)? as u64;
            let mut trade = serde_json::json!({
                "orn": r.get::<_, i64>(0)? as u64,
                "coin": coin,
                "at": r.get::<_, i64>(3)? as u64,
                "mine": r.get::<_, String>(4)?,
            });
            trade[if coin == "sol" { "lamports" } else { "sats" }] = serde_json::json!(amount);
            Ok(trade)
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Swaps finished as done in the last ten minutes whose dollar value
    /// isn't kept yet: (id, coin, coin amount in its smallest unit).
    pub fn unpriced_swaps(&self) -> Result<Vec<(i64, String, u64)>> {
        let mut statement = self.db.prepare(
            "SELECT id, coin, sats FROM swap_offers WHERE state = 'done' AND usd IS NULL AND finished > ?1",
        )?;
        let rows = statement.query_map([now().saturating_sub(600)], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as u64)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Keeps a finished swap's dollar value, for its price history. (Swaps
    /// were once posted to the community too; no longer: too many.)
    pub fn price_swap(&self, id: i64, usd: f64) -> Result<()> {
        self.db.execute("UPDATE swap_offers SET usd = ?2 WHERE id = ?1 AND usd IS NULL", params![id, usd])?;
        Ok(())
    }

    fn create_swap_tables_first(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS swap_offers (
                 id INTEGER PRIMARY KEY,
                 seller INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 orn INTEGER NOT NULL,
                 sats INTEGER NOT NULL,
                 state TEXT NOT NULL,
                 taker INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
                 offer_code TEXT,
                 reply_code TEXT,
                 due INTEGER,
                 created INTEGER NOT NULL,
                 updated INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS swap_offers_state ON swap_offers(state, created);
             CREATE TABLE IF NOT EXISTS swap_finishes (
                 offer INTEGER NOT NULL REFERENCES swap_offers(id) ON DELETE CASCADE,
                 account INTEGER NOT NULL,
                 done INTEGER NOT NULL,
                 at INTEGER NOT NULL,
                 PRIMARY KEY (offer, account)
             );
             CREATE TABLE IF NOT EXISTS swap_lapses (
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 at INTEGER NOT NULL
             );
             -- When each account's Orien Wallet last asked about its swaps.
             CREATE TABLE IF NOT EXISTS app_seen (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 at INTEGER NOT NULL
             );",
        )?;
        Ok(())
    }

    /// Whether `lapse_swaps` has anything to do now: the same questions,
    /// only read.
    pub(crate) fn swaps_to_lapse(&self) -> Result<bool> {
        let at = now();
        Ok(self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM swap_offers o WHERE o.state = 'swapping'
                        AND (SELECT COUNT(*) FROM swap_finishes f WHERE f.offer = o.id) = 1
                        AND (SELECT MIN(at) FROM swap_finishes f WHERE f.offer = o.id) < ?1)
                 OR EXISTS (SELECT 1 FROM swap_offers
                        WHERE state = 'held' AND sale IS NULL AND offer_code IS NULL AND due > ?2 AND due - ?3 <= ?2 - ?4
                          AND NOT EXISTS (
                              SELECT 1 FROM app_seen s
                              WHERE s.account = CASE WHEN swap_offers.side = 'buy' THEN swap_offers.taker ELSE swap_offers.seller END
                                AND s.at > ?2 - ?5))
                 OR EXISTS (SELECT 1 FROM swap_offers
                        WHERE state IN ('held', 'swapping') AND due < ?2 AND taker IS NOT NULL AND reply_code IS NULL)",
            params![at.saturating_sub(3 * 24 * 3600), at, HOLD_SECONDS, QUIET_SECONDS, ONLINE_SECONDS],
            |row| row.get(0),
        )?)
    }

    /// Lets holds whose next step did not come in time lapse: the offer
    /// opens again and the buyer is counted.
    pub fn lapse_swaps(&self) -> Result<()> {
        let at = now();
        // A swap only one side ever reported on is finished three days later.
        let lonely: Vec<i64> = {
            let mut statement = self.db.prepare(
                "SELECT o.id FROM swap_offers o WHERE o.state = 'swapping'
                 AND (SELECT COUNT(*) FROM swap_finishes f WHERE f.offer = o.id) = 1
                 AND (SELECT MIN(at) FROM swap_finishes f WHERE f.offer = o.id) < ?1",
            )?;
            statement.query_map([at.saturating_sub(3 * 24 * 3600)], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?
        };
        for id in lonely {
            self.settle_swap(id, true)?;
        }
        // A taken offer whose ORN seller's wallet has gone quiet before locking:
        // the other side waits five minutes, not thirty.
        self.db.execute(
            "UPDATE swap_offers SET due = ?1
             WHERE state = 'held' AND sale IS NULL AND offer_code IS NULL AND due > ?1 AND due - ?2 <= ?1 - ?3
               AND NOT EXISTS (
                   SELECT 1 FROM app_seen s
                   WHERE s.account = CASE WHEN swap_offers.side = 'buy' THEN swap_offers.taker ELSE swap_offers.seller END
                     AND s.at > ?1 - ?4
               )",
            params![at.saturating_sub(1), HOLD_SECONDS, QUIET_SECONDS, ONLINE_SECONDS],
        )?;
        let lapsed: Vec<(i64, i64, i64, String)> = {
            let mut statement = self.db.prepare(
                "SELECT id, seller, taker, side FROM swap_offers WHERE state IN ('held', 'swapping') AND due < ?1 AND taker IS NOT NULL",
            )?;
            statement
                .query_map([at], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?
                .collect::<rusqlite::Result<_>>()?
        };
        for (id, maker, taker, side) in lapsed {
            // Once the buyer has paid and replied, nothing lapses: the swap
            // finishes in the wallets, and either side marks it.
            let replied: bool = self.db.query_row("SELECT reply_code IS NOT NULL FROM swap_offers WHERE id = ?1", [id], |r| r.get(0))?;
            if replied {
                continue;
            }
            // Whose step was it? Before the offer code, the ORN seller's wallet
            // was to lock the ORN.
            let buyers_turn: bool =
                self.db.query_row("SELECT offer_code IS NOT NULL FROM swap_offers WHERE id = ?1", [id], |r| r.get(0))?;
            if self.sale_of(id)?.is_some() {
                // Its ORN may be held for this buyer until their deadline:
                // they are for sale again once the network gives them back.
                self.end_take(id)?;
                if buyers_turn {
                    self.db.execute("INSERT INTO swap_lapses (account, at) VALUES (?1, ?2)", params![taker, at])?;
                }
                continue;
            }
            if side == "buy" {
                if buyers_turn {
                    // The buyer who posted this buy offer never paid after a seller
                    // locked ORN for them: close the buy offer and count the lapse.
                    self.db.execute(
                        "UPDATE swap_offers SET state = 'closed', due = NULL, updated = ?2 WHERE id = ?1",
                        params![id, at],
                    )?;
                    self.db.execute("INSERT INTO swap_lapses (account, at) VALUES (?1, ?2)", params![maker, at])?;
                } else {
                    // The seller who took the buy offer didn't lock ORN in time:
                    // reopen the buy offer, keeping the buyer's Orien address.
                    self.db.execute(
                        "UPDATE swap_offers SET state = 'open', taker = NULL, payout = NULL, wallet = NULL, offer_code = NULL, due = NULL,
                             runner = NULL, runner_at = NULL, updated = ?2
                         WHERE id = ?1",
                        params![id, at],
                    )?;
                }
            } else {
                // A part split from an order goes back into it while it's
                // still open; withdrawn, the part goes too.
                let parent: Option<(i64, String)> = self
                    .db
                    .query_row(
                        "SELECT p.id, p.state FROM swap_offers c JOIN swap_offers p ON p.id = c.parent WHERE c.id = ?1",
                        [id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                match parent {
                    Some((parent, state)) if state == "open" => {
                        // At once: nobody sees the ORN in both, or saves one only.
                        self.db.execute_batch("SAVEPOINT back_into_order")?;
                        self.db.execute(
                            "UPDATE swap_offers SET orn = orn + (SELECT orn FROM swap_offers WHERE id = ?1),
                                 sats = sats + (SELECT sats FROM swap_offers WHERE id = ?1), updated = ?3
                             WHERE id = ?2",
                            params![id, parent, at],
                        )?;
                        self.db.execute("UPDATE swap_offers SET state = 'closed', due = NULL, updated = ?2 WHERE id = ?1", params![id, at])?;
                        self.db.execute_batch("RELEASE back_into_order")?;
                    }
                    Some((_, state)) if state == "closed" => {
                        self.db.execute("UPDATE swap_offers SET state = 'closed', due = NULL, updated = ?2 WHERE id = ?1", params![id, at])?;
                    }
                    _ => {
                        self.db.execute(
                            "UPDATE swap_offers SET state = 'open', taker = NULL, taker_address = NULL, offer_code = NULL, due = NULL,
                                 runner = NULL, runner_at = NULL, updated = ?2
                             WHERE id = ?1",
                            params![id, at],
                        )?;
                    }
                }
                if buyers_turn {
                    self.db.execute("INSERT INTO swap_lapses (account, at) VALUES (?1, ?2)", params![taker, at])?;
                }
            }
        }
        Ok(())
    }

    /// Puts an offer of `orn` for `sats` on the board.
    /// No verified wallet is needed: the ORN locked on the network are the
    /// proof, and the buyer pays only once their wallet has seen them.
    pub fn post_swap(&self, seller: i64, orn: u64, sats: u64) -> Result<SwapOffer> {
        self.post_swap_for(seller, orn, sats, None, None)
    }

    /// `post_swap`, saying where the Bitcoin go and which wallet sells, so
    /// that any of the seller's wallets can run it.
    pub fn post_swap_for(&self, seller: i64, orn: u64, sats: u64, payout: Option<&str>, wallet: Option<&str>) -> Result<SwapOffer> {
        self.post_offer(seller, "btc", orn, sats, payout, wallet)
    }

    /// An offer of `orn` for `price` of `coin` ("sol", in lamports, or
    /// "btc", in satoshis), with where the seller is paid and which wallet
    /// sells. A SOL offer needs its payout: the buyer's lock names it.
    pub fn post_offer(&self, seller: i64, coin: &str, orn: u64, price: u64, payout: Option<&str>, wallet: Option<&str>) -> Result<SwapOffer> {
        let id = self.insert_offer(seller, coin, orn, price, payout, wallet, "open")?;
        Ok(self.swap_offer(id)?.expect("just written"))
    }

    /// Checks an offer and writes it, in `state`: its number.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn insert_offer(&self, seller: i64, coin: &str, orn: u64, price: u64, payout: Option<&str>, wallet: Option<&str>, state: &str) -> Result<i64> {
        let sats = price;
        let payout = match coin {
            "btc" => {
                if sats < MIN_SATS {
                    bail!(
                        "a swap is at least {MIN_SATS} satoshis ({} BTC), so that any Bitcoin wallet can send it and its fees leave enough",
                        format!("{:.8}", MIN_SATS as f64 / 1e8).trim_end_matches('0')
                    );
                }
                payout.map(bitcoin_address).transpose()?
            }
            "sol" => {
                if price < MIN_LAMPORTS {
                    bail!("a SOL swap is at least {} SOL", MIN_LAMPORTS as f64 / 1e9);
                }
                let payout = payout.ok_or_else(|| anyhow::anyhow!("say the SOL address you're paid at"))?.trim();
                orien_swap::solana::address(payout).map_err(|_| anyhow::anyhow!("that is not a Solana address"))?;
                Some(payout.to_string())
            }
            _ => bail!("swaps are for SOL or Bitcoin"),
        };
        let wallet = wallet.map(crate::store::orien_address).transpose()?;
        if orn == 0 {
            bail!("offer more than nothing");
        }
        let open: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM swap_offers WHERE seller = ?1 AND state IN ('locking', 'open', 'held', 'swapping') AND parent IS NULL",
            [seller],
            |r| r.get(0),
        )?;
        if open >= MAX_OFFERS {
            bail!("you can have {MAX_OFFERS} sell orders up at once: withdraw one to post another");
        }
        let (at, id) = (now(), self.offer_number()?);
        self.db.execute(
            "INSERT INTO swap_offers (id, seller, orn, sats, state, created, updated, payout, wallet, coin) VALUES (?9, ?1, ?2, ?3, ?8, ?4, ?4, ?5, ?6, ?7)",
            params![seller, orn as i64, sats as i64, at, payout, wallet, coin, state, id],
        )?;
        Ok(id)
    }

    /// A buy offer: `buyer` wants `orn` ORN and will pay `price` of `coin`
    /// ("sol", in lamports, or "btc", in satoshis), with the ORN locked for
    /// `address`. No verified wallet is needed: someone with no ORN yet can
    /// post a buy offer to get their first.
    pub fn post_buy_offer(&self, buyer: i64, coin: &str, orn: u64, price: u64, address: &str) -> Result<SwapOffer> {
        self.lapse_swaps()?;
        match coin {
            "btc" => {
                if price < MIN_SATS {
                    bail!(
                        "a swap is at least {MIN_SATS} satoshis ({} BTC), so that any Bitcoin wallet can send it and its fees leave enough",
                        format!("{:.8}", MIN_SATS as f64 / 1e8).trim_end_matches('0')
                    );
                }
            }
            "sol" => {
                if price < MIN_LAMPORTS {
                    bail!("a SOL swap is at least {} SOL", MIN_LAMPORTS as f64 / 1e9);
                }
            }
            _ => bail!("swaps are for SOL or Bitcoin"),
        }
        let address = crate::store::orien_address(address)?;
        if orn == 0 {
            bail!("offer more than nothing");
        }
        let lapses: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM swap_lapses WHERE account = ?1 AND at > ?2",
            params![buyer, now().saturating_sub(WEEK)],
            |r| r.get(0),
        )?;
        if lapses >= LAPSES_ALLOWED {
            bail!("swaps you took lapsed {lapses} times this week, so you can post buy offers again in a few days");
        }
        let open: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM swap_offers WHERE seller = ?1 AND state IN ('open', 'held', 'swapping')",
            [buyer],
            |r| r.get(0),
        )?;
        if open >= MAX_OFFERS {
            bail!("you can have {MAX_OFFERS} buy orders up at once: withdraw one to post another");
        }
        let (at, id) = (now(), self.offer_number()?);
        self.db.execute(
            "INSERT INTO swap_offers (id, seller, orn, sats, state, created, updated, taker_address, coin, side)
             VALUES (?7, ?1, ?2, ?3, 'open', ?4, ?4, ?5, ?6, 'buy')",
            params![buyer, orn as i64, price as i64, at, address, coin, id],
        )?;
        Ok(self.swap_offer(id)?.expect("just written"))
    }

    pub fn swap_offer(&self, id: i64) -> Result<Option<SwapOffer>> {
        let sql = format!("{OFFER} WHERE o.id = ?1");
        let mut offer = self.db.query_row(&sql, [id], offer_row).optional()?;
        if let Some(offer) = offer.as_mut().filter(|offer| offer.replaced_by.is_some()) {
            // Straight to where it stands now, however often it changed.
            offer.replaced_by = Some(self.offer_now(id)?);
        }
        Ok(offer)
    }

    /// The number the order that was `id` has now: `id` itself unless it was
    /// replaced.
    pub(crate) fn offer_now(&self, id: i64) -> Result<i64> {
        Ok(self.db.query_row(
            "WITH RECURSIVE after(id) AS (
                 SELECT ?1 UNION SELECT o.replaced_by FROM after JOIN swap_offers o ON o.id = after.id WHERE o.replaced_by IS NOT NULL
             )
             SELECT after.id FROM after LEFT JOIN swap_offers o ON o.id = after.id WHERE o.replaced_by IS NULL",
            [id],
            |r| r.get(0),
        )?)
    }

    /// The Orien wallet an offer's ORN come from, when it says.
    pub fn offer_wallet(&self, id: i64) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT wallet FROM swap_offers WHERE id = ?1", [id], |r| r.get(0)).optional()?.flatten())
    }

    /// Open sell offers, cheapest Bitcoin per ORN first.
    pub fn open_swaps(&self) -> Result<Vec<SwapOffer>> {
        self.open_swaps_in(&["btc"])
    }

    /// Open sell offers in these coins: SOL first, then each coin's cheapest
    /// per ORN first.
    pub fn open_swaps_in(&self, coins: &[&str]) -> Result<Vec<SwapOffer>> {
        self.open_swaps_in_sides(coins, &["sell"])
    }

    /// Open offers in these coins and sides ("sell", "buy"). Sell offers are
    /// cheapest per ORN first; buy offers are highest per ORN first.
    pub fn open_swaps_in_sides(&self, coins: &[&str], sides: &[&str]) -> Result<Vec<SwapOffer>> {
        self.lapse_swaps()?;
        self.open_swaps_as_is(coins, sides)
    }

    /// `open_swaps_in_sides`, only read: whoever asks sees to the takes whose
    /// time ran out.
    pub(crate) fn open_swaps_as_is(&self, coins: &[&str], sides: &[&str]) -> Result<Vec<SwapOffer>> {
        let sql = format!(
            "{OFFER} WHERE o.state = 'open'
             ORDER BY o.side = 'buy', o.coin = 'btc',
                      CASE WHEN o.side = 'buy' THEN -(CAST(o.sats AS REAL) / o.orn) ELSE CAST(o.sats AS REAL) / o.orn END,
                      o.created
             LIMIT 400"
        );
        let mut statement = self.db.prepare(&sql)?;
        let offers: Vec<SwapOffer> = statement.query_map([], offer_row)?.collect::<rusqlite::Result<_>>()?;
        Ok(offers
            .into_iter()
            .filter(|o| coins.contains(&o.coin.as_str()) && sides.contains(&o.side.as_str()))
            .take(200)
            .collect())
    }

    /// Takes a sell offer off the board. The offer is held for `buyer` while
    /// the seller's wallet locks the ORN for `address`: the buyer's wallet
    /// sends its own. No verified wallet and no ORN are needed, so someone with
    /// none can buy their first. A wrong address only hurts its giver, whose
    /// wallet would never see ORN locked for it, and so never pay.
    pub fn take_swap(&self, buyer: i64, id: i64, address: &str) -> Result<MySwap> {
        self.take_swap_part(buyer, id, address, None)
    }

    /// `take_swap`, for `orn` of the offer only (all of it when None or
    /// more): the offer splits into the part taken, a swap of its own at the
    /// same price, and the rest, which stays on the board. Each must be at
    /// least the coin's smallest swap.
    pub fn take_swap_part(&self, buyer: i64, id: i64, address: &str, orn: Option<u64>) -> Result<MySwap> {
        self.take_swap_for(buyer, id, address, orn, None)
    }

    /// `take_swap_part`, for no more than `most`: what the buyer agreed to
    /// pay, in the coin's smallest unit, for the ORN they ask for. When it
    /// costs more now, nothing is taken.
    pub fn take_swap_for(&self, buyer: i64, id: i64, address: &str, orn: Option<u64>, most: Option<u64>) -> Result<MySwap> {
        self.lapse_swaps()?;
        let address = crate::store::orien_address(address)?;
        let lapses: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM swap_lapses WHERE account = ?1 AND at > ?2",
            params![buyer, now().saturating_sub(WEEK)],
            |r| r.get(0),
        )?;
        if lapses >= LAPSES_ALLOWED {
            bail!("swaps you took lapsed {lapses} times this week, so you can take offers again in a few days");
        }
        let busy: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM swap_offers WHERE taker = ?1 AND state IN ('held', 'swapping')",
            [buyer],
            |r| r.get(0),
        )?;
        // A market buy fills from several sellers at once, each a swap of
        // its own; a few at a time, so no one can hold the whole board.
        if busy >= MAX_TAKES {
            bail!("you have {MAX_TAKES} swaps under way already: let one finish before taking another");
        }
        let Some(offer) = self.swap_offer(id)? else { bail!("there is no such offer") };
        if offer.side != "sell" {
            bail!("this is a buy offer, not a sell offer");
        }
        if offer.seller == buyer {
            bail!("this is your own offer");
        }
        // Its seller set another price, and it has another number since.
        if offer.replaced_by.is_some() {
            bail!(PRICE_CHANGED);
        }
        if !offer.locked && self.not_ready(id)? {
            bail!("the seller's Orien Wallet hasn't approved this offer yet, so it can't be taken right now");
        }
        let at = now();
        if offer.locked {
            self.can_sell(id)?;
            self.can_hold(buyer, id)?;
        }
        if let Some(part) = orn.filter(|part| *part < offer.orn) {
            return self.take_part(buyer, &offer, part, &address, at, most);
        }
        // Someone bought some of them first. A wallet that says what its buyer
        // agreed to pay gives fewer back, so none are held for it.
        if most.is_some() && orn.is_some_and(|asked| asked > offer.orn) {
            bail!("Someone just bought part of this order, so less of it is left. Look at it again before you buy.");
        }
        let price = offer.lamports + offer.sats;
        if most.is_some_and(|most| price > most) {
            bail!(PRICE_CHANGED);
        }
        let tx = self.db.unchecked_transaction()?;
        let taken = self.db.execute(
            "UPDATE swap_offers SET state = 'held', taker = ?2, taker_address = ?5, due = ?3, updated = ?4
             WHERE id = ?1 AND state = 'open' AND side = 'sell' AND orn = ?6 AND sats = ?7",
            params![id, buyer, at + HOLD_SECONDS, at, address, offer.orn as i64, price as i64],
        )?;
        if taken == 0 {
            bail!("someone else took this offer a moment ago");
        }
        if offer.locked {
            self.start_part(id, most.is_none())?;
        }
        tx.commit()?;
        self.my_swap(id, buyer)
    }

    /// Splits `part` ORN off open sell offer `offer` for `buyer` to take.
    fn take_part(&self, buyer: i64, offer: &SwapOffer, part: u64, address: &str, at: u64, most: Option<u64>) -> Result<MySwap> {
        let (price, minimum, unit) = match offer.coin.as_str() {
            "sol" => (offer.lamports, MIN_LAMPORTS, "SOL"),
            _ => (offer.sats, MIN_SATS, "BTC"),
        };
        // Its share of the price, rounded to the nearest unit; the rest keeps
        // the remainder, so the two add up to the whole.
        let paid = ((price as u128 * part as u128 + offer.orn as u128 / 2) / offer.orn as u128) as u64;
        let show = |units: u64| {
            let value = units as f64 / if unit == "SOL" { 1e9 } else { 1e8 };
            format!("{value:.9}").trim_end_matches('0').trim_end_matches('.').to_string()
        };
        if most.is_some_and(|most| paid > most) {
            bail!(PRICE_CHANGED);
        }
        if part == 0 || paid < minimum {
            bail!("take at least {} {unit} worth of this offer", show(minimum));
        }
        if price - paid < minimum {
            bail!("take all of this offer, or leave at least {} {unit} worth of it", show(minimum));
        }
        let tx = self.db.unchecked_transaction()?;
        let shrunk = tx.execute(
            "UPDATE swap_offers SET orn = orn - ?2, sats = sats - ?3, updated = ?4
             WHERE id = ?1 AND state = 'open' AND side = 'sell' AND orn = ?5 AND sats = ?6",
            params![offer.id, part as i64, paid as i64, at, offer.orn as i64, price as i64],
        )?;
        if shrunk == 0 {
            bail!("someone else took this offer a moment ago");
        }
        let id = self.offer_number()?;
        tx.execute(
            "INSERT INTO swap_offers (id, seller, orn, sats, state, created, updated, payout, wallet, coin, side, taker, taker_address, due, parent, sale)
             SELECT ?8, seller, ?2, ?3, 'held', ?4, ?4, payout, wallet, coin, 'sell', ?5, ?6, ?7, id, sale FROM swap_offers WHERE id = ?1",
            params![offer.id, part as i64, paid as i64, at, buyer, address, at + HOLD_SECONDS, id],
        )?;
        if offer.locked {
            self.start_part(id, most.is_none())?;
        }
        tx.commit()?;
        self.my_swap(id, buyer)
    }

    /// Takes a buy offer off the board: `seller` agrees to sell ORN from
    /// `wallet` and be paid in SOL or Bitcoin at `payout`. The seller's wallet
    /// locks the ORN for the buyer's address, then the buyer pays.
    pub fn take_buy_swap(&self, seller: i64, id: i64, payout: &str, wallet: &str) -> Result<MySwap> {
        self.lapse_swaps()?;
        let wallet = crate::store::orien_address(wallet)?;
        let busy: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM swap_offers WHERE taker = ?1 AND state IN ('held', 'swapping')",
            [seller],
            |r| r.get(0),
        )?;
        if busy > 0 {
            bail!("finish the swap you have under way before taking another");
        }
        let Some(offer) = self.swap_offer(id)? else { bail!("there is no such offer") };
        if offer.side != "buy" {
            bail!("this is a sell offer, not a buy offer");
        }
        if offer.seller == seller {
            bail!("this is your own offer");
        }
        let payout = match offer.coin.as_str() {
            "btc" => bitcoin_address(payout)?,
            "sol" => {
                let p = payout.trim();
                orien_swap::solana::address(p).map_err(|_| anyhow::anyhow!("that is not a Solana address"))?;
                p.to_string()
            }
            _ => bail!("swaps are for SOL or Bitcoin"),
        };
        let at = now();
        let taken = self.db.execute(
            "UPDATE swap_offers SET state = 'held', taker = ?2, payout = ?5, wallet = ?6, due = ?3, updated = ?4
             WHERE id = ?1 AND state = 'open' AND side = 'buy'",
            params![id, seller, at + HOLD_SECONDS, at, payout, wallet],
        )?;
        if taken == 0 {
            bail!("someone else took this offer a moment ago");
        }
        self.my_swap(id, seller)
    }

    /// An open SOL sell order of `seller`'s, as (orn, lamports, wallet,
    /// payout), if it's one they can add to or merge.
    fn mergeable(&self, seller: i64, id: i64) -> Result<(u64, u64, Option<String>, Option<String>)> {
        if self.sale_of(id)?.is_some() {
            bail!("This order's ORN are locked, so nothing can be added to it. Place another order instead.");
        }
        let row: Option<(i64, i64, Option<String>, Option<String>)> = self
            .db
            .query_row(
                "SELECT orn, sats, wallet, payout FROM swap_offers
                 WHERE id = ?1 AND seller = ?2 AND state = 'open' AND side = 'sell' AND coin = 'sol' AND parent IS NULL",
                params![id, seller],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let (orn, lamports, wallet, payout) = row.ok_or_else(|| anyhow::anyhow!("that order isn't one of your open sell orders any more"))?;
        Ok((orn as u64, lamports as u64, wallet, payout))
    }

    /// Adds `orn` units for `lamports` to one of `seller`'s open SOL sell
    /// orders at the same price (within a hundredth of a percent, for
    /// rounding), instead of posting a second order beside it.
    pub fn add_to_offer(&self, seller: i64, id: i64, orn: u64, lamports: u64) -> Result<SwapOffer> {
        self.lapse_swaps()?;
        let (had_orn, had_lamports, _, _) = self.mergeable(seller, id)?;
        if orn == 0 || lamports == 0 {
            bail!("add more than nothing");
        }
        if !same_price(had_orn, had_lamports, orn, lamports) {
            bail!("that is a different price from this order's");
        }
        let changed = self.db.execute(
            "UPDATE swap_offers SET orn = orn + ?2, sats = sats + ?3, updated = ?4
             WHERE id = ?1 AND state = 'open' AND orn = ?5 AND sats = ?6",
            params![id, orn as i64, lamports as i64, now(), had_orn as i64, had_lamports as i64],
        )?;
        if changed == 0 {
            bail!("someone bought from this order a moment ago: try again");
        }
        Ok(self.swap_offer(id)?.expect("just written"))
    }

    /// Puts `seller`'s open SOL sell order `from` into `into`, the same
    /// price, wallet and payout: one order where there were two, so a buyer
    /// taking it runs one swap. `from` closes; nobody may be buying part of
    /// it at the time.
    pub fn merge_offers(&self, seller: i64, into: i64, from: i64) -> Result<SwapOffer> {
        self.lapse_swaps()?;
        if into == from {
            bail!("an order can't be merged into itself");
        }
        let (into_orn, into_lamports, into_wallet, into_payout) = self.mergeable(seller, into)?;
        let (from_orn, from_lamports, from_wallet, from_payout) = self.mergeable(seller, from)?;
        if into_wallet != from_wallet || into_payout != from_payout {
            bail!("these orders sell from different wallets or are paid to different addresses");
        }
        if !same_price(into_orn, into_lamports, from_orn, from_lamports) {
            bail!("these orders are at different prices");
        }
        let busy: bool = self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM swap_offers WHERE parent = ?1 AND state IN ('held', 'swapping'))",
            [from],
            |r| r.get(0),
        )?;
        if busy {
            bail!("someone is buying part of that order: merge it once they're done");
        }
        let tx = self.db.unchecked_transaction()?;
        let at = now();
        let closed = tx.execute(
            "UPDATE swap_offers SET state = 'closed', joined = ?5, updated = ?2 WHERE id = ?1 AND state = 'open' AND orn = ?3 AND sats = ?4",
            params![from, at, from_orn as i64, from_lamports as i64, into],
        )?;
        let grown = tx.execute(
            "UPDATE swap_offers SET orn = orn + ?2, sats = sats + ?3, updated = ?4 WHERE id = ?1 AND state = 'open' AND orn = ?5 AND sats = ?6",
            params![into, from_orn as i64, from_lamports as i64, at, into_orn as i64, into_lamports as i64],
        )?;
        if closed == 0 || grown == 0 {
            bail!("someone bought from one of these orders a moment ago: try again");
        }
        tx.commit()?;
        Ok(self.swap_offer(into)?.expect("just written"))
    }

    /// The maker withdraws an offer nobody holds.
    pub fn close_swap(&self, seller: i64, id: i64) -> Result<()> {
        self.close_swap_short(seller, id, false).map(|_| ())
    }

    /// `close_swap`; with `short`, also an offer someone took that the ORN
    /// seller's wallet could not lock, being short of ORN: nothing was locked
    /// yet, so the buyer lost nothing and isn't counted. For a buy offer, it
    /// goes back on the board instead of closing. Returns that buyer, to be
    /// told.
    pub fn close_swap_short(&self, account: i64, id: i64, short: bool) -> Result<Option<i64>> {
        let row: Option<(String, i64, Option<i64>, String, Option<String>)> = self
            .db
            .query_row(
                "SELECT side, seller, taker, state, offer_code FROM swap_offers WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;
        let Some((side, maker, taker, state, offer_code)) = row else {
            bail!("only an offer of yours that nobody has taken can be withdrawn");
        };
        if self.sale_of(id)?.is_some() {
            // Its ORN have to come back: see `return_sale`.
            bail!("only an offer of yours that nobody has taken can be withdrawn");
        }
        if state == "open" && maker == account {
            self.db.execute("UPDATE swap_offers SET state = 'closed', updated = ?2 WHERE id = ?1", params![id, now()])?;
            return Ok(None);
        }
        if short && state == "held" && offer_code.is_none() {
            if side == "sell" && maker == account {
                self.db.execute("UPDATE swap_offers SET state = 'closed', updated = ?2 WHERE id = ?1", params![id, now()])?;
                return Ok(taker);
            }
            if side == "buy" && taker == Some(account) {
                self.db.execute(
                    "UPDATE swap_offers SET state = 'open', taker = NULL, payout = NULL, wallet = NULL, due = NULL, runner = NULL, runner_at = NULL, updated = ?2 WHERE id = ?1",
                    params![id, now()],
                )?;
                return Ok(Some(maker));
            }
        }
        bail!("only an offer of yours that nobody has taken can be withdrawn");
    }

    /// The buyer drops a sell offer they took, before the seller's wallet has
    /// started locking the ORN: nothing was locked or paid, so nobody is
    /// counted. A part goes back into the order it was split from while that
    /// is still open (as when a take lapses); a whole offer goes back on the
    /// board. Once the seller's wallet has started (it runs the swap, or
    /// has a lock code), it can't be dropped: the swap goes on, or lapses
    /// by itself.
    pub fn release_take(&self, taker: i64, id: i64) -> Result<()> {
        let at = now();
        let row: Option<(String, Option<i64>, String, Option<String>, Option<String>, Option<u64>)> = self
            .db
            .query_row(
                "SELECT side, taker, state, offer_code, runner, runner_at FROM swap_offers WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .optional()?;
        let Some((side, held_by, state, offer_code, runner, runner_at)) = row else { bail!("there is no such offer") };
        if side != "sell" || held_by != Some(taker) || state != "held" {
            bail!("only a sell offer you took and nobody is swapping yet can be dropped");
        }
        if self.sale_of(id)?.is_some() {
            // The Market locks within seconds: only before that.
            if !self.drop_unsigned(id)? {
                bail!("the ORN are already locked for you, so this take can't be cancelled now");
            }
            return Ok(());
        }
        // Once the seller's wallet has started on it, the swap goes on: a
        // lock it is making could land after the take went back on the
        // board, with the ORN tied up for a buyer who left.
        if offer_code.is_some() || runner.is_some() || runner_at.is_some() {
            bail!("the seller's wallet is already locking the ORN for you, so this take can't be cancelled now");
        }
        let parent: Option<(i64, String)> = self
            .db
            .query_row(
                "SELECT p.id, p.state FROM swap_offers c JOIN swap_offers p ON p.id = c.parent WHERE c.id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        match parent {
            Some((parent, state)) if state == "open" => {
                self.db.execute(
                    "UPDATE swap_offers SET orn = orn + (SELECT orn FROM swap_offers WHERE id = ?1),
                         sats = sats + (SELECT sats FROM swap_offers WHERE id = ?1), updated = ?3
                     WHERE id = ?2",
                    params![id, parent, at],
                )?;
                self.db.execute("UPDATE swap_offers SET state = 'closed', due = NULL, updated = ?2 WHERE id = ?1", params![id, at])?;
            }
            Some((_, state)) if state == "closed" => {
                self.db.execute("UPDATE swap_offers SET state = 'closed', due = NULL, updated = ?2 WHERE id = ?1", params![id, at])?;
            }
            _ => {
                self.db.execute(
                    "UPDATE swap_offers SET state = 'open', taker = NULL, taker_address = NULL, offer_code = NULL, due = NULL,
                         runner = NULL, runner_at = NULL, updated = ?2
                     WHERE id = ?1",
                    params![id, at],
                )?;
            }
        }
        Ok(())
    }

    /// For tests: a swap between two accounts, finished as done just now.
    #[doc(hidden)]
    pub fn swap_done_for_tests(&self, seller: i64, buyer: i64, orn: u64, coin: &str, amount: u64) -> i64 {
        let (at, id) = (now() as i64, self.offer_number().unwrap());
        self.db
            .execute(
                "INSERT INTO swap_offers (id, seller, orn, sats, state, taker, created, updated, coin, finished) VALUES (?7, ?1, ?2, ?3, 'done', ?4, ?5, ?5, ?6, ?5)",
                params![seller, orn as i64, amount as i64, buyer, at, coin, id],
            )
            .unwrap();
        id
    }

    /// For tests: how many lapses are counted against buyers.
    #[doc(hidden)]
    pub fn lapses_for_tests(&self) -> i64 {
        self.db.query_row("SELECT COUNT(*) FROM swap_lapses", [], |r| r.get(0)).unwrap()
    }

    /// The account's Orien Wallet asked about its swaps: it is open.
    pub fn saw_app(&self, account: i64) -> Result<()> {
        self.db.execute(
            "INSERT INTO app_seen (account, at) VALUES (?1, ?2) ON CONFLICT (account) DO UPDATE SET at = ?2",
            params![account, now()],
        )?;
        Ok(())
    }

    /// When the account's Orien Wallet last asked about its swaps.
    pub(crate) fn app_seen(&self, account: i64) -> Result<u64> {
        Ok(self.db.query_row("SELECT at FROM app_seen WHERE account = ?1", [account], |row| row.get(0)).optional()?.unwrap_or(0))
    }

    /// Whether an order goes by this account's wallet being open: then every
    /// time it asks is saved.
    pub(crate) fn app_awaited(&self, account: i64) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM swap_offers WHERE (seller = ?1 OR taker = ?1) AND sale IS NULL AND state IN ('open', 'held'))",
            [account],
            |row| row.get(0),
        )?)
    }

    /// The seller's wallet has locked the ORN: its offer code, for the buyer.
    pub fn post_offer_code(&self, seller: i64, id: i64, code: &str) -> Result<MySwap> {
        self.post_offer_code_from(seller, id, code, None)
    }

    /// `post_offer_code`, from `device`: refused when another of the
    /// seller's devices is running this swap.
    pub fn post_offer_code_from(&self, seller: i64, id: i64, code: &str, device: Option<&str>) -> Result<MySwap> {
        self.lapse_swaps()?;
        let swap = self.my_swap(id, seller)?;
        if !swap.selling || swap.offer.state != "held" {
            bail!("this offer is not waiting for your wallet");
        }
        if let Some(runner) = &swap.runner
            && device != Some(runner.as_str())
        {
            bail!("another of your devices is running this swap");
        }
        let expected = swap.taker_wallet.as_deref().unwrap_or_default();
        let fits = if swap.offer.coin == "sol" {
            let offer = SolOffer::read(code.trim())?;
            offer.orn == swap.offer.orn
                && offer.lamports == swap.offer.lamports
                && offer.buyer.to_string() == expected
                && swap.payout.as_deref().is_none_or(|payout| payout == offer.payout)
        } else {
            let offer = Offer::read(code.trim())?;
            offer.orn == swap.offer.orn && offer.sats == swap.offer.sats && offer.buyer.to_string() == expected
        };
        if !fits {
            bail!("that offer code is not for this swap");
        }
        self.db.execute(
            "UPDATE swap_offers SET state = 'swapping', offer_code = ?2, due = ?3, updated = ?4 WHERE id = ?1",
            params![id, code.trim(), now() + HOLD_SECONDS, now()],
        )?;
        self.my_swap(id, seller)
    }

    /// One of the seller's devices asks to run this taken offer. The first
    /// to ask runs it; a claim lapses if no offer code follows within
    /// RUN_SECONDS, since nothing is locked yet. Once the offer code is in,
    /// the runner is settled: only it knows the secret.
    /// One of the seller's devices says whether it can lock for open offer
    /// `id` unattended, every minute or so while it runs. The offer is off
    /// the board and not takeable while a device seen in the last two
    /// minutes says it can't and none says it can: a second computer with
    /// the same wallet but no approval never hides one the first runs.
    pub fn set_ready(&self, seller: i64, id: i64, device: &str, ready: bool) -> Result<()> {
        let mine: bool = self
            .db
            .prepare("SELECT 1 FROM swap_offers WHERE id = ?1 AND seller = ?2 AND side = 'sell'")?
            .exists(params![id, seller])?;
        if !mine {
            bail!("that is not one of your offers");
        }
        // The Market sells locked ORN, whatever the seller's wallets say.
        if self.sale_of(id)?.is_some() {
            return Ok(());
        }
        self.db.execute(
            "INSERT INTO swap_ready (offer, device, ready, at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (offer, device) DO UPDATE SET ready = ?3, at = ?4",
            params![id, device, ready as i64, now()],
        )?;
        Ok(())
    }

    /// Whether offer `id` is off the board for want of approval.
    pub fn not_ready(&self, id: i64) -> Result<bool> {
        let since = now().saturating_sub(120) as i64;
        let said = |ready: i64| -> Result<bool> {
            Ok(self.db.prepare("SELECT 1 FROM swap_ready WHERE offer = ?1 AND ready = ?2 AND at > ?3")?.exists(params![id, ready, since])?)
        };
        Ok(said(0)? && !said(1)?)
    }

    pub fn run_swap(&self, seller: i64, id: i64, device: &str) -> Result<bool> {
        let device = device.trim();
        if device.is_empty() || device.len() > 100 {
            bail!("name this device with 1 to 100 characters");
        }
        self.lapse_swaps()?;
        let swap = self.my_swap(id, seller)?;
        if !swap.selling {
            bail!("only the seller's wallets run an offer");
        }
        // The Market runs a sale of locked ORN itself.
        if swap.offer.locked {
            return Ok(false);
        }
        let (runner, runner_at): (Option<String>, Option<u64>) =
            self.db.query_row("SELECT runner, runner_at FROM swap_offers WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if runner.as_deref() == Some(device) {
            return Ok(true);
        }
        if swap.offer.state != "held" || swap.offer_code.is_some() {
            return Ok(false);
        }
        let lapsed = runner_at.is_none_or(|at| now() >= at + RUN_SECONDS);
        if runner.is_some() && !lapsed {
            return Ok(false);
        }
        self.db.execute("UPDATE swap_offers SET runner = ?2, runner_at = ?3 WHERE id = ?1", params![id, device, now()])?;
        Ok(true)
    }

    /// The buyer's wallet has paid the Bitcoin: its reply code, for the seller.
    pub fn post_reply_code(&self, buyer: i64, id: i64, code: &str) -> Result<MySwap> {
        self.lapse_swaps()?;
        let swap = self.my_swap(id, buyer)?;
        if swap.selling || swap.offer.state != "swapping" || swap.reply_code.is_some() {
            bail!("this swap is not waiting for your wallet");
        }
        let matches = if swap.offer.coin == "sol" {
            let (reply, offer) = (SolReply::read(code.trim())?, SolOffer::read(swap.offer_code.as_deref().unwrap_or_default())?);
            // orien-lock refuses a lock paying the same address both ways.
            if reply.refund == offer.payout {
                bail!("your refund address is the seller's payout address: give your own wallet's address");
            }
            if orien_swap::solana::address(&reply.lock).is_err() {
                bail!("that reply code is damaged: its lock isn't a Solana address");
            }
            reply.hash == offer.hash
        } else {
            Reply::read(code.trim())?.hash == Offer::read(swap.offer_code.as_deref().unwrap_or_default())?.hash
        };
        if !matches {
            bail!("that reply code is not for this swap");
        }
        self.db.execute(
            "UPDATE swap_offers SET reply_code = ?2, due = NULL, updated = ?3 WHERE id = ?1",
            params![id, code.trim(), now()],
        )?;
        self.my_swap(id, buyer)
    }

    /// One side's wallet reports how a swap under way ended for it: done, or
    /// cancelled (its coins came back). The swap is finished once both have
    /// said so, done only if both say done; or, if only one side ever
    /// reports, three days after it did.
    /// A wallet's report that the swap ended, done or not. Gives the swap,
    /// as its seller sees it, when this is the first report that it's done.
    pub fn finish_swap(&self, account: i64, id: i64, done: bool) -> Result<Option<MySwap>> {
        let swap = self.my_swap(id, account)?;
        if swap.offer.state != "swapping" {
            bail!("this swap is not under way");
        }
        let done_before: bool =
            self.db.query_row("SELECT COUNT(*) > 0 FROM swap_finishes WHERE offer = ?1 AND done", [id], |r| r.get(0))?;
        self.db.execute(
            "INSERT OR REPLACE INTO swap_finishes (offer, account, done, at) VALUES (?1, ?2, ?3, ?4)",
            params![id, account, done, now()],
        )?;
        self.settle_swap(id, false)?;
        let orn_seller = if swap.offer.side == "buy" { swap.taker.unwrap_or(swap.offer.seller) } else { swap.offer.seller };
        Ok(if done && !done_before { Some(self.my_swap(id, orn_seller)?) } else { None })
    }

    /// Finishes a swap both sides have reported on, or, with `waited`, one
    /// that one side reported on long enough ago.
    fn settle_swap(&self, id: i64, waited: bool) -> Result<()> {
        let (reports, all_done): (i64, bool) = self.db.query_row(
            "SELECT COUNT(*), COALESCE(MIN(done), 0) FROM swap_finishes WHERE offer = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        // Of a locked sale this server itself saw whether the SOL arrived: it
        // reports for the seller, and no buyer's word changes that.
        let all_done = match self.sale_of(id)? {
            Some(_) => self.db.query_row(
                "SELECT EXISTS (SELECT 1 FROM swap_finishes f JOIN swap_offers o ON o.id = f.offer AND o.seller = f.account WHERE f.offer = ?1 AND f.done)",
                [id],
                |r| r.get(0),
            )?,
            None => all_done,
        };
        if reports >= 2 || (waited && reports == 1) {
            let state = if all_done { "done" } else { "cancelled" };
            self.db.execute(
                "UPDATE swap_offers SET state = ?2, due = NULL, updated = ?3, finished = CASE WHEN ?2 = 'done' THEN ?3 END WHERE id = ?1",
                params![id, state, now()],
            )?;
        }
        Ok(())
    }

    /// One offer as `account`, its seller or its buyer, sees it.
    pub fn my_swap(&self, id: i64, account: i64) -> Result<MySwap> {
        type Row = (i64, Option<i64>, Option<String>, Option<String>, Option<u64>, Option<String>, [Option<String>; 3]);
        let found: Option<Row> = self
            .db
            .query_row(
                "SELECT seller, taker, offer_code, reply_code, due, taker_address, payout, wallet, runner FROM swap_offers WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, [r.get(6)?, r.get(7)?, r.get(8)?])),
            )
            .optional()?;
        let Some((seller, taker, offer_code, reply_code, due, taker_address, [payout, wallet, runner])) = found else {
            bail!("there is no such offer")
        };
        if account != seller && Some(account) != taker {
            bail!("there is no such swap of yours");
        }
        let taker_account = match taker {
            Some(t) => self.account(t)?,
            None => None,
        };
        let offer = self.swap_offer(id)?.expect("just read");
        // Only the ORN seller's own wallets need payout, wallet and runner.
        let selling = if offer.side == "buy" { Some(account) == taker } else { account == seller };
        let (payout, wallet, runner) = if selling { (payout, wallet, runner) } else { (None, None, None) };
        let sale = if selling && offer.locked { self.sale_for_seller(id)? } else { None };
        Ok(MySwap {
            offer,
            selling,
            payout,
            wallet,
            short_of_orn: false,
            runner,
            taker,
            taker_name: taker_account.as_ref().map(|a| a.name.clone()),
            taker_wallet: taker_address,
            offer_code,
            reply_code,
            due,
            finished: self
                .db
                .query_row("SELECT 1 FROM swap_finishes WHERE offer = ?1 AND account = ?2", params![id, account], |_| Ok(()))
                .optional()?
                .is_some(),
            agent: sale.as_ref().map(|(agent, ..)| agent.clone()),
            sale_seq: sale.as_ref().and_then(|(_, seq, _)| *seq),
            coming_back: sale.map(|(.., back)| back),
        })
    }

    /// Every offer `account` posted or took, newest first: what its wallet
    /// polls to know what to do next.
    pub fn my_swaps(&self, account: i64) -> Result<Vec<MySwap>> {
        self.lapse_swaps()?;
        self.my_swaps_as_is(account)
    }

    /// `my_swaps`, only read: whoever asks sees to the takes whose time ran
    /// out.
    pub(crate) fn my_swaps_as_is(&self, account: i64) -> Result<Vec<MySwap>> {
        let mut ids: Vec<i64> = {
            let mut statement = self.db.prepare(
                // A part whose buyer never paid is shown with the order its
                // ORN go back into (`coming_back`), not by itself. An order
                // with a new number keeps the place of its first one.
                "SELECT id FROM swap_offers o WHERE (seller = ?1 OR taker = ?1) AND state != 'closed'
                   AND NOT (o.sale IS NOT NULL AND o.state IN ('held', 'returning') AND o.taker IS NULL
                            AND EXISTS (SELECT 1 FROM swap_offers x WHERE x.sale = o.sale AND COALESCE(x.first, x.id) < COALESCE(o.first, o.id)
                                          AND x.taker IS NULL AND x.state IN ('open', 'held', 'returning')))
                 ORDER BY updated DESC LIMIT 50",
            )?;
            statement.query_map([account], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
        };
        // Last, the seller's numbers that a new price replaced lately, so that
        // each of their wallets finds what became of the one it knows.
        let mut replaced = self.db.prepare(
            "SELECT o.id FROM sell_sales s JOIN swap_offers o ON o.sale = s.offer
             WHERE s.seller = ?1 AND s.state != 'over' AND o.seller = ?1 AND o.replaced_by IS NOT NULL ORDER BY o.updated DESC, o.id DESC LIMIT 20",
        )?;
        for id in replaced.query_map([account], |r| r.get(0))? {
            ids.push(id?);
        }
        ids.into_iter().map(|id| self.my_swap(id, account)).collect()
    }

    /// Swaps an account has finished, as buyer or seller.
    pub fn swaps_done(&self, account: i64) -> Result<i64> {
        Ok(self.db.query_row(
            "SELECT COUNT(*) FROM swap_offers WHERE state = 'done' AND (seller = ?1 OR taker = ?1)",
            [account],
            |r| r.get(0),
        )?)
    }
}

/// Whether two orders' prices per ORN are the same, to a hundredth of a
/// percent (prices in lamports round slightly differently by amount).
pub fn same_price(orn_a: u64, lamports_a: u64, orn_b: u64, lamports_b: u64) -> bool {
    let (a, b) = (lamports_a as u128 * orn_b as u128, lamports_b as u128 * orn_a as u128);
    a.abs_diff(b) * 10_000 <= a.max(b)
}

/// For tests: a sell order with this agent, and sales from `address` into
/// buy orders by its orders `sold`, the first into an order sold whole.
#[cfg(test)]
pub(crate) fn trades_for_tests(store: &Store, agent: &str, address: &str, sold: &[u64]) {
    let seller = store.create_account("Seller", "seller").unwrap().id;
    let buyer = store.create_account("Buyer", "buyer").unwrap().id;
    store
        .db
        .execute(
            "INSERT INTO sell_sales (offer, seller, wallet, payout, root, agent, listed, price_orn, price_lamports, state, created, updated)
             VALUES (1, ?1, ?2, '', x'00', ?3, 5, 5, 5, 'over', 1, 1)",
            params![seller, address, agent],
        )
        .unwrap();
    store
        .db
        .execute(
            "INSERT INTO book_orders (id, buyer, order_pubkey, secrets, buyer_orien, buyer_sol, orn_total, lamports_total, orn_left, lamports_left, expiry, state, created, updated)
             VALUES (7, ?1, 'pk7', x'00', '', '', 9, 9, 9, 9, 1000, 'open', 1, 1)",
            [buyer],
        )
        .unwrap();
    for (index, seq) in sold.iter().enumerate() {
        if index == 0 {
            store.db.execute(
                "INSERT INTO funded_orders (buyer, order_pubkey, hash, secret, buyer_orien, buyer_sol, authority_sol, orn, lamports, expiry, max_fill_window, state, seller, lock_from, lock_seq, created, updated)
                 VALUES (?1, 'pk', 'h', x'00', '', '', '', 5, 5, 1000, 1, 'done', ?2, ?3, ?4, 1, 1)",
                params![buyer, seller, address, *seq as i64],
            )
        } else {
            store.db.execute(
                "INSERT INTO book_parts (order_id, idx, hash, seller, seller_sol, orn, lamports, state, lock_from, lock_seq, created, updated)
                 VALUES (7, ?1, 'h', ?2, '', 5, 5, 'done', ?3, ?4, 1, 1)",
                params![index as i64, seller, address, *seq as i64],
            )
        }
        .unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use orien_swap::swap::LockRef;

    const MAYA_WALLET: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const SAM_WALLET: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn board() -> (Store, i64, i64) {
        let store = Store::in_memory().unwrap();
        let maya = store.create_account("Maya", "maya").unwrap().id;
        let sam = store.create_account("Sam", "sam").unwrap().id;
        store.verified_wallet_for_tests(maya, MAYA_WALLET).unwrap();
        store.verified_wallet_for_tests(sam, SAM_WALLET).unwrap();
        (store, maya, sam)
    }

    fn offer_code(orn: u64, sats: u64, buyer: &str) -> (String, [u8; 32]) {
        let offer = Offer {
            network: "orien".into(),
            orn,
            sats,
            hash: [7; 32],
            lock: LockRef { from: MAYA_WALLET.parse().unwrap(), seq: 1 },
            buyer: buyer.parse().unwrap(),
            key: "02".to_string() + &"11".repeat(32),
        };
        (offer.code(), offer.hash)
    }

    #[test]
    fn an_addresses_trades_are_told_from_its_payments() {
        let (store, maya, sam) = board();
        let agent = "cc".repeat(32);
        trades_for_tests(&store, &agent, MAYA_WALLET, &[3, 4]);
        // An offer from before ORN were locked when listed, whose code says
        // which order locked them.
        let id = store.post_offer(maya, "sol", 5, MIN_LAMPORTS, Some(&"1".repeat(32)), Some(MAYA_WALLET)).unwrap().id;
        let code = SolOffer {
            network: "orien".into(),
            orn: 5,
            lamports: MIN_LAMPORTS,
            hash: [7; 32],
            lock: LockRef { from: MAYA_WALLET.parse().unwrap(), seq: 6 },
            buyer: SAM_WALLET.parse().unwrap(),
            payout: "1".repeat(32),
            fee: String::new(),
        };
        store.take_swap(sam, id, SAM_WALLET).unwrap();
        store.post_offer_code(maya, id, &code.code()).unwrap();

        let sent = [
            (Some(1), Some(SAM_WALLET)),
            (Some(2), Some(agent.as_str())),
            (Some(3), Some(SAM_WALLET)),
            (Some(4), Some(SAM_WALLET)),
            (Some(6), Some(SAM_WALLET)),
            (None, None),
        ];
        assert_eq!(store.trades_among(MAYA_WALLET, &sent).unwrap(), [None, Some(SELL), Some(SOLD), Some(SOLD), Some(SOLD), None]);
        // The same numbers from another address are its own orders.
        assert_eq!(store.trades_among(SAM_WALLET, &[sent[0], sent[2], sent[3], sent[4]]).unwrap(), [None; 4]);
        assert!(store.trades_among(MAYA_WALLET, &[]).unwrap().is_empty());

        // The old offers are found by the index, not by reading them all.
        let plan: String = store
            .db
            .query_row(
                "EXPLAIN QUERY PLAN SELECT offer_code FROM swap_offers WHERE taker_address = ?1 AND sale IS NULL AND offer_code IS NOT NULL",
                [SAM_WALLET],
                |r| r.get(3),
            )
            .unwrap();
        assert!(plan.contains("swap_offers_locked_for"), "{plan}");
    }

    #[test]
    fn a_swap_goes_from_offer_to_done_through_the_board() {
        let (store, maya, sam) = board();
        let posted = store.post_swap(maya, 500_000_000_000, 1_000_000).unwrap();
        assert_eq!(store.open_swaps().unwrap(), vec![posted.clone()]);
        assert!(store.take_swap(maya, posted.id, MAYA_WALLET).is_err(), "not one's own");

        let newcomer = store.create_account("Nina", "nina").unwrap().id;
        assert!(store.take_swap(newcomer, posted.id, "not an address").is_err());
        let held = store.take_swap(sam, posted.id, SAM_WALLET).unwrap();
        assert_eq!((held.offer.state.as_str(), held.selling), ("held", false));
        assert!(store.open_swaps().unwrap().is_empty(), "held for one buyer only");
        let mine = store.my_swaps(maya).unwrap();
        assert_eq!(mine[0].taker_wallet.as_deref(), Some(SAM_WALLET), "the seller's wallet learns where to lock");

        let (wrong, _) = offer_code(500_000_000_000, 1_000_000, MAYA_WALLET);
        assert!(store.post_offer_code(maya, posted.id, &wrong).is_err(), "an offer for someone else");
        assert!(store.post_offer_code(maya, posted.id, "orien-offer:nonsense").is_err());
        let (code, hash) = offer_code(500_000_000_000, 1_000_000, SAM_WALLET);
        assert!(store.post_offer_code(sam, posted.id, &code).is_err(), "only the seller's wallet");
        let swapping = store.post_offer_code(maya, posted.id, &code).unwrap();
        assert_eq!(swapping.offer.state, "swapping");
        assert_eq!(store.my_swaps(sam).unwrap()[0].offer_code.as_deref(), Some(code.as_str()));

        let other = Reply { hash: [9; 32], key: "02".to_string() + &"22".repeat(32), height: 900_000 }.code();
        assert!(store.post_reply_code(sam, posted.id, &other).is_err(), "a reply for another swap");
        let reply = Reply { hash, key: "02".to_string() + &"22".repeat(32), height: 900_000 }.code();
        store.post_reply_code(sam, posted.id, &reply).unwrap();
        assert_eq!(store.my_swaps(maya).unwrap()[0].reply_code.as_deref(), Some(reply.as_str()));

        // Done only once both wallets say so.
        store.finish_swap(sam, posted.id, true).unwrap();
        assert_eq!(store.swap_offer(posted.id).unwrap().unwrap().state, "swapping", "the seller is still claiming");
        assert!(store.my_swap(posted.id, sam).unwrap().finished);
        assert!(!store.my_swap(posted.id, maya).unwrap().finished);
        store.finish_swap(maya, posted.id, true).unwrap();
        assert_eq!(store.swap_offer(posted.id).unwrap().unwrap().state, "done");
        assert_eq!((store.swaps_done(maya).unwrap(), store.swaps_done(sam).unwrap()), (1, 1));

        // It goes into the public history once priced: no names, and its
        // dollar value when it finished. Without one, it stays out.
        assert!(store.swap_history(None, 30).unwrap().is_empty(), "not priced yet");
        assert_eq!(store.unpriced_swaps().unwrap(), vec![(posted.id, "btc".to_string(), 1_000_000)]);
        store.price_swap(posted.id, 650.0).unwrap();
        assert!(store.unpriced_swaps().unwrap().is_empty());
        let history = store.swap_history(None, 30).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!((history[0]["orn"].as_u64(), history[0]["coin"].as_str(), history[0]["sats"].as_u64()), (Some(500_000_000_000), Some("btc"), Some(1_000_000)));
        assert!(history[0]["usd"] == 650.0 && history[0].get("seller").is_none() && history[0]["at"].as_u64().unwrap() > 0);
        let at = history[0]["at"].as_u64().unwrap();
        assert!(store.swap_history(Some(at), 30).unwrap().is_empty(), "paged by time");
        // The test trades from before the Exchange opened are kept, and left out of it.
        let finished = |at: u64| store.db.execute("UPDATE swap_offers SET finished = ?1 WHERE id = ?2", params![at as i64, posted.id]).unwrap();
        finished(TRADES_SINCE - 1);
        assert!(store.swap_history(None, 30).unwrap().is_empty(), "a test trade");
        finished(TRADES_SINCE);
        assert_eq!(store.swap_history(None, 30).unwrap().len(), 1, "the first that counts");
    }

    #[test]
    fn a_swap_one_side_reports_on_finishes_after_three_days_and_any_cancel_counts() {
        let (store, maya, sam) = board();
        let id = store.post_swap(maya, 1, MIN_SATS).unwrap().id;
        store.take_swap(sam, id, SAM_WALLET).unwrap();
        store.db.execute("UPDATE swap_offers SET state = 'swapping', reply_code = 'r' WHERE id = ?1", [id]).unwrap();
        store.finish_swap(maya, id, false).unwrap();
        store.lapse_swaps().unwrap();
        assert_eq!(store.swap_offer(id).unwrap().unwrap().state, "swapping");
        store.db.execute("UPDATE swap_finishes SET at = 1", []).unwrap();
        store.lapse_swaps().unwrap();
        assert_eq!(store.swap_offer(id).unwrap().unwrap().state, "cancelled");
        assert_eq!(store.swaps_done(maya).unwrap(), 0);
    }

    #[test]
    fn an_offer_its_wallet_cant_run_unattended_is_off_the_board_until_approved() {
        let (store, maya, sam) = board();
        let id = store.post_swap(maya, 500_000_000_000, 1_000_000).unwrap().id;
        store.saw_app(maya).unwrap();
        // Never said: as before (older wallets say nothing).
        assert!(store.swap_offer(id).unwrap().unwrap().seller_online);
        store.set_ready(maya, id, "laptop", false).unwrap();
        assert!(!store.swap_offer(id).unwrap().unwrap().seller_online, "shown as away: buyers skip it");
        assert!(store.not_ready(id).unwrap());
        assert!(store.take_swap(sam, id, SAM_WALLET).is_err(), "and it can't be taken");
        assert!(store.take_swap_part(sam, id, SAM_WALLET, Some(1_000_000_000)).is_err(), "nor a part of it");
        assert!(store.set_ready(sam, id, "x", true).is_err(), "only its seller says");
        // A second computer with the same wallet that can run it: on the board.
        store.set_ready(maya, id, "desktop", true).unwrap();
        assert!(store.swap_offer(id).unwrap().unwrap().seller_online, "any device that can run it is enough");
        // That computer went quiet two minutes ago: off again.
        store.db.execute("UPDATE swap_ready SET at = ?1 WHERE device = 'desktop'", [now() - 130]).unwrap();
        assert!(store.not_ready(id).unwrap());
        // A stale "can't" alone hides nothing.
        store.db.execute("UPDATE swap_ready SET at = ?1", [now() - 130]).unwrap();
        assert!(!store.not_ready(id).unwrap());
        store.set_ready(maya, id, "laptop", true).unwrap();
        store.take_swap(sam, id, SAM_WALLET).unwrap();
    }

    #[test]
    fn a_taken_offer_lapses_after_five_minutes_when_the_sellers_wallet_is_quiet() {
        let (store, maya, sam) = board();
        let id = store.post_swap(maya, 500_000_000_000, 1_000_000).unwrap().id;
        store.saw_app(maya).unwrap();
        assert!(store.swap_offer(id).unwrap().unwrap().seller_online);
        store.take_swap(sam, id, SAM_WALLET).unwrap();
        // Taken six minutes ago, and Maya's wallet was last seen then.
        let at = now();
        store.db.execute("UPDATE swap_offers SET due = ?2 WHERE id = ?1", params![id, at - 360 + HOLD_SECONDS]).unwrap();
        store.db.execute("UPDATE app_seen SET at = ?1", [at - 360]).unwrap();
        store.lapse_swaps().unwrap();
        let offer = store.swap_offer(id).unwrap().unwrap();
        assert_eq!((offer.state.as_str(), offer.seller_online), ("open", false), "back on the board, as offline");
        assert_eq!(store.lapses_for_tests(), 0, "not the buyer's doing");

        // While her wallet is open, the buyer waits the usual time.
        store.saw_app(maya).unwrap();
        store.take_swap(sam, id, SAM_WALLET).unwrap();
        store.db.execute("UPDATE swap_offers SET due = ?2 WHERE id = ?1", params![id, at - 360 + HOLD_SECONDS]).unwrap();
        store.lapse_swaps().unwrap();
        assert_eq!(store.swap_offer(id).unwrap().unwrap().state, "held");
    }

    #[test]
    fn part_of_a_sell_offer_can_be_taken_and_the_rest_stays_open() {
        let (store, maya, sam) = board();
        let payout = "FoEVrwapoHbNbxLaDCGbwnbeoszu6LHB3ps1BvSZyDh1";
        let orn = 10_000_000_000_000u64; // 10,000 ORN
        let price = 10 * MIN_LAMPORTS + 7; // an odd price, to check rounding
        let id = store.post_offer(maya, "sol", orn, price, Some(payout), Some(MAYA_WALLET)).unwrap().id;
        // Too small a part, or too little left: refused, nothing changes.
        assert!(store.take_swap_part(sam, id, SAM_WALLET, Some(orn / 20)).is_err());
        assert!(store.take_swap_part(sam, id, SAM_WALLET, Some(orn - orn / 20)).is_err());
        // A quarter: a swap of its own, the rest still open at the same price.
        let part = store.take_swap_part(sam, id, SAM_WALLET, Some(orn / 4)).unwrap();
        assert_ne!(part.offer.id, id);
        assert_eq!(part.offer.orn, orn / 4);
        assert_eq!(part.offer.state, "held");
        let rest = store.swap_offer(id).unwrap().unwrap();
        assert_eq!(rest.state, "open");
        assert_eq!(rest.orn, orn - orn / 4);
        assert_eq!(part.offer.lamports + rest.lamports, price, "the two prices add up to the whole");
        assert_eq!(part.offer.lamports, (price + 2) / 4);
        // The part runs like any taken offer; the seller can still post.
        for _ in 0..MAX_OFFERS - 1 {
            store.post_offer(maya, "sol", orn, price, Some(payout), Some(MAYA_WALLET)).unwrap();
        }
        // The buyer never comes back: the part goes back into the offer.
        store.db.execute("UPDATE swap_offers SET due = 1 WHERE id = ?1", [part.offer.id]).unwrap();
        store.lapse_swaps().unwrap();
        let whole = store.swap_offer(id).unwrap().unwrap();
        assert_eq!((whole.orn, whole.lamports, whole.state.as_str()), (orn, price, "open"));
        assert_eq!(store.swap_offer(part.offer.id).unwrap().unwrap().state, "closed");
        // Taking it all (or more) takes the offer itself.
        let all = store.take_swap_part(sam, id, SAM_WALLET, Some(orn * 2)).unwrap();
        assert_eq!(all.offer.id, id);
    }

    #[test]
    fn a_seller_adds_to_and_merges_orders_at_one_price() {
        let (store, maya, sam) = board();
        let payout = "FoEVrwapoHbNbxLaDCGbwnbeoszu6LHB3ps1BvSZyDh1";
        let orn = 4_000_000_000_000u64;
        let a = store.post_offer(maya, "sol", orn, 4 * MIN_LAMPORTS, Some(payout), Some(MAYA_WALLET)).unwrap().id;
        // Adding at the same price (a hair off, from rounding) grows the order.
        let grown = store.add_to_offer(maya, a, orn / 2, 2 * MIN_LAMPORTS + 1).unwrap();
        assert_eq!((grown.orn, grown.lamports), (orn + orn / 2, 6 * MIN_LAMPORTS + 1));
        // A different price, someone else's order, or nothing: refused.
        assert!(store.add_to_offer(maya, a, orn, 5 * MIN_LAMPORTS).is_err());
        assert!(store.add_to_offer(sam, a, orn, 4 * MIN_LAMPORTS).is_err());
        assert!(store.add_to_offer(maya, a, 0, 0).is_err());
        // Two orders at one price become one; the second closes.
        let b = store.post_offer(maya, "sol", orn, 4 * MIN_LAMPORTS, Some(payout), Some(MAYA_WALLET)).unwrap().id;
        let merged = store.merge_offers(maya, a, b).unwrap();
        assert_eq!(merged.orn, 2 * orn + orn / 2);
        assert_eq!(store.swap_offer(b).unwrap().unwrap().state, "closed");
        assert_eq!(store.open_swaps_in(&["sol"]).unwrap().len(), 1);
        // Not at another price, into itself, or while part is being bought.
        let c = store.post_offer(maya, "sol", orn, 8 * MIN_LAMPORTS, Some(payout), Some(MAYA_WALLET)).unwrap().id;
        assert!(store.merge_offers(maya, a, c).is_err());
        assert!(store.merge_offers(maya, a, a).is_err());
        let d = store.post_offer(maya, "sol", orn, 4 * MIN_LAMPORTS, Some(payout), Some(MAYA_WALLET)).unwrap().id;
        store.take_swap_part(sam, d, SAM_WALLET, Some(orn / 4)).unwrap();
        assert!(store.merge_offers(maya, a, d).is_err());
        // Paid to a different address: kept apart.
        let e = store.post_offer(maya, "sol", orn, 4 * MIN_LAMPORTS, Some("9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin"), Some(MAYA_WALLET)).unwrap().id;
        assert!(store.merge_offers(maya, a, e).is_err());
    }

    #[test]
    fn a_buyer_drops_a_take_before_the_seller_locks_and_nobody_is_counted() {
        let (store, maya, sam) = board();
        let payout = "FoEVrwapoHbNbxLaDCGbwnbeoszu6LHB3ps1BvSZyDh1";
        let orn = 10_000_000_000_000u64;
        let price = 10 * MIN_LAMPORTS;
        let id = store.post_offer(maya, "sol", orn, price, Some(payout), Some(MAYA_WALLET)).unwrap().id;
        // Two parts taken at once, as one market order does.
        let first = store.take_swap_part(sam, id, SAM_WALLET, Some(orn / 4)).unwrap().offer.id;
        let second = store.take_swap_part(sam, id, SAM_WALLET, Some(orn / 4)).unwrap().offer.id;
        // Only the taker can drop it, and not someone else.
        assert!(store.release_take(maya, second).is_err());
        store.release_take(sam, second).unwrap();
        assert_eq!(store.swap_offer(second).unwrap().unwrap().state, "closed");
        let rest = store.swap_offer(id).unwrap().unwrap();
        assert_eq!((rest.state.as_str(), rest.orn), ("open", orn - orn / 4), "the part went back into the order");
        assert_eq!(store.lapses_for_tests(), 0);
        // Once the seller's lock is reported, it can't be dropped.
        store.db.execute("UPDATE swap_offers SET offer_code = 'x' WHERE id = ?1", [first]).unwrap();
        assert!(store.release_take(sam, first).is_err());
        // A whole offer taken goes back on the board.
        let whole = store.post_offer(maya, "sol", orn, price, Some(payout), Some(MAYA_WALLET)).unwrap().id;
        store.take_swap(sam, whole, SAM_WALLET).unwrap();
        store.release_take(sam, whole).unwrap();
        let back = store.swap_offer(whole).unwrap().unwrap();
        assert_eq!(back.state, "open");
    }

    #[test]
    fn a_buyer_cannot_drop_a_take_once_the_sellers_wallet_runs_it() {
        let (store, maya, sam) = board();
        let payout = "FoEVrwapoHbNbxLaDCGbwnbeoszu6LHB3ps1BvSZyDh1";
        let orn = 10_000_000_000_000u64;
        let id = store.post_offer(maya, "sol", orn, 10 * MIN_LAMPORTS, Some(payout), Some(MAYA_WALLET)).unwrap().id;
        store.take_swap(sam, id, SAM_WALLET).unwrap();
        // The seller's wallet has started locking, with no lock code yet.
        assert!(store.run_swap(maya, id, "maya's laptop").unwrap());
        let e = store.release_take(sam, id).unwrap_err().to_string();
        assert!(e.contains("already locking"), "{e}");
        assert_eq!(store.swap_offer(id).unwrap().unwrap().state, "held");
        // Only a runner time left behind still counts as started.
        store.db.execute("UPDATE swap_offers SET runner = NULL WHERE id = ?1", [id]).unwrap();
        assert!(store.release_take(sam, id).unwrap_err().to_string().contains("already locking"));
    }

    #[test]
    fn a_part_of_a_withdrawn_offer_closes_when_it_lapses() {
        let (store, maya, sam) = board();
        let payout = "FoEVrwapoHbNbxLaDCGbwnbeoszu6LHB3ps1BvSZyDh1";
        let id = store.post_offer(maya, "sol", 4_000, 4 * MIN_LAMPORTS, Some(payout), Some(MAYA_WALLET)).unwrap().id;
        let part = store.take_swap_part(sam, id, SAM_WALLET, Some(1_000)).unwrap();
        store.close_swap_short(maya, id, false).unwrap();
        store.db.execute("UPDATE swap_offers SET due = 1 WHERE id = ?1", [part.offer.id]).unwrap();
        store.lapse_swaps().unwrap();
        assert_eq!(store.swap_offer(part.offer.id).unwrap().unwrap().state, "closed");
        assert!(store.open_swaps_in(&["sol"]).unwrap().is_empty());
    }

    #[test]
    fn holds_lapse_and_repeat_lapsers_are_paused() {
        let (store, maya, sam) = board();
        let first = store.post_swap(maya, 1, MIN_SATS).unwrap().id;
        store.take_swap(sam, first, SAM_WALLET).unwrap();
        for n in 1..MAX_TAKES {
            store.take_swap(sam, store.post_swap(maya, 2 + n as u64, MIN_SATS).unwrap().id, SAM_WALLET).unwrap();
        }
        let sixth = store.create_account("Tess", "tess").unwrap().id;
        let extra = store.post_swap(sixth, 9, MIN_SATS).unwrap().id;
        assert!(store.take_swap(sam, extra, SAM_WALLET).is_err(), "a few at a time");
        store.db.execute("UPDATE swap_offers SET due = 1 WHERE taker = ?1 AND id != ?2", params![sam, first]).unwrap();
        store.lapse_swaps().unwrap();
        // The seller's wallet never came: the hold lapses, the buyer is not blamed.
        store.db.execute("UPDATE swap_offers SET due = 1 WHERE taker = ?1", [sam]).unwrap();
        store.lapse_swaps().unwrap();
        assert_eq!(store.swap_offer(first).unwrap().unwrap().state, "open", "a lapsed hold reopens");
        let blamed: i64 = store.db.query_row("SELECT COUNT(*) FROM swap_lapses", [], |r| r.get(0)).unwrap();
        assert_eq!(blamed, 0, "the seller's step was missed, not the buyer's");
        // The buyer never paid: that counts.
        for _ in 0..LAPSES_ALLOWED {
            store.take_swap(sam, first, SAM_WALLET).unwrap();
            store.post_offer_code(maya, first, &offer_code(1, MIN_SATS, SAM_WALLET).0).unwrap();
            store.db.execute("UPDATE swap_offers SET due = 1 WHERE taker = ?1", [sam]).unwrap();
            store.lapse_swaps().unwrap();
            assert_eq!(store.swap_offer(first).unwrap().unwrap().state, "open");
        }
        let err = store.take_swap(sam, first, SAM_WALLET).unwrap_err().to_string();
        assert!(err.contains("lapsed"), "{err}");
    }

    #[test]
    fn any_of_the_sellers_devices_runs_a_taken_offer_but_only_one() {
        let (store, maya, sam) = board();
        let payout = "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq";
        assert!(store.post_swap_for(maya, 5, MIN_SATS, Some("not bitcoin"), Some(MAYA_WALLET)).is_err());
        assert!(store.post_swap_for(maya, 5, MIN_SATS, Some(payout), Some("123")).is_err());
        let id = store.post_swap_for(maya, 5, MIN_SATS, Some(payout), Some(MAYA_WALLET)).unwrap().id;
        assert!(!store.run_swap(maya, id, "mac").unwrap(), "nothing to run until it is taken");
        store.take_swap(sam, id, SAM_WALLET).unwrap();
        let mine = store.my_swap(id, maya).unwrap();
        assert_eq!((mine.payout.as_deref(), mine.wallet.as_deref()), (Some(payout), Some(MAYA_WALLET)));
        assert_eq!(store.my_swap(id, sam).unwrap().payout, None, "the buyer is not shown it");
        assert!(store.run_swap(sam, id, "phone").is_err(), "only the seller's devices");

        assert!(store.run_swap(maya, id, "mac").unwrap());
        assert!(store.run_swap(maya, id, "mac").unwrap(), "the same device again");
        assert!(!store.run_swap(maya, id, "linux").unwrap(), "another device waits");
        assert_eq!(store.my_swap(id, maya).unwrap().runner.as_deref(), Some("mac"));

        // The Mac went to sleep before locking anything: after five minutes
        // another device may take over, and the Mac's late code is refused.
        store.db.execute("UPDATE swap_offers SET runner_at = runner_at - ?2 WHERE id = ?1", params![id, RUN_SECONDS as i64]).unwrap();
        assert!(store.run_swap(maya, id, "linux").unwrap());
        let code = offer_code(5, MIN_SATS, SAM_WALLET).0;
        assert!(store.post_offer_code_from(maya, id, &code, Some("mac")).is_err());
        assert!(store.post_offer_code_from(maya, id, &code, None).is_err(), "an old wallet cannot cut in either");
        store.post_offer_code_from(maya, id, &code, Some("linux")).unwrap();

        // With the code in, the runner is settled for good.
        store.db.execute("UPDATE swap_offers SET runner_at = 0 WHERE id = ?1", [id]).unwrap();
        assert!(!store.run_swap(maya, id, "mac").unwrap());
        assert!(store.run_swap(maya, id, "linux").unwrap());
    }

    #[test]
    fn offers_are_checked() {
        let (store, maya, _) = board();
        assert!(store.post_swap(maya, 0, MIN_SATS).is_err());
        assert!(store.post_swap(maya, 1, MIN_SATS - 1).is_err());
        let stranger = store.create_account("Eve", "eve").unwrap().id;
        assert!(store.post_swap(stranger, 1, MIN_SATS).is_ok(), "no verified wallet needed: the lock is the proof");
        for _ in 0..MAX_OFFERS {
            store.post_swap(maya, 1, MIN_SATS).unwrap();
        }
        assert!(store.post_swap(maya, 1, MIN_SATS).is_err());
        let mine = store.open_swaps().unwrap().into_iter().find(|o| o.seller == maya).unwrap();
        store.close_swap(maya, mine.id).unwrap();
        let left = store.open_swaps().unwrap().into_iter().filter(|o| o.seller == maya).count() as i64;
        assert_eq!(left, MAX_OFFERS - 1);
    }

    #[test]
    fn buy_offers_go_from_bid_to_done_and_handle_lapses_and_short() {
        let (store, maya, sam) = board();
        // Sam wants to buy 500 ORN for 0.01 BTC (highest bid first).
        let low = store.post_buy_offer(sam, "btc", 500_000_000_000, 500_000, SAM_WALLET).unwrap();
        let high = store.post_buy_offer(sam, "btc", 500_000_000_000, 1_000_000, SAM_WALLET).unwrap();
        assert_eq!(high.side, "buy");
        // Default open_swaps_in only returns sell offers (backwards compatible).
        assert!(store.open_swaps_in(&["btc"]).unwrap().is_empty());
        let buys = store.open_swaps_in_sides(&["btc"], &["buy"]).unwrap();
        assert_eq!(buys.iter().map(|o| o.id).collect::<Vec<_>>(), vec![high.id, low.id], "highest bid first");

        // Sam can't take his own buy offer; Maya takes the high bid.
        let payout = "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq";
        assert!(store.take_buy_swap(sam, high.id, payout, MAYA_WALLET).is_err());
        let held = store.take_buy_swap(maya, high.id, payout, MAYA_WALLET).unwrap();
        assert_eq!((held.offer.state.as_str(), held.selling), ("held", true));
        assert_eq!(held.taker_wallet.as_deref(), Some(SAM_WALLET));
        assert_eq!(held.payout.as_deref(), Some(payout));
        assert_eq!(held.wallet.as_deref(), Some(MAYA_WALLET));

        // If Maya's wallet is short of ORN before locking, the buy offer reopens.
        let notify = store.close_swap_short(maya, high.id, true).unwrap();
        assert_eq!(notify, Some(sam));
        let reopened = store.swap_offer(high.id).unwrap().unwrap();
        assert_eq!(reopened.state, "open");
        assert_eq!(store.my_swap(high.id, sam).unwrap().taker_wallet.as_deref(), Some(SAM_WALLET));

        // Maya takes again, locks ORN, posts offer code; Sam replies; both finish.
        store.take_buy_swap(maya, high.id, payout, MAYA_WALLET).unwrap();
        assert!(store.run_swap(maya, high.id, "mac").unwrap());
        assert!(store.run_swap(sam, high.id, "phone").is_err(), "only the ORN seller runs it");
        let (code, hash) = offer_code(500_000_000_000, 1_000_000, SAM_WALLET);
        let swapping = store.post_offer_code_from(maya, high.id, &code, Some("mac")).unwrap();
        assert_eq!(swapping.offer.state, "swapping");
        let reply = Reply { hash, key: "02".to_string() + &"22".repeat(32), height: 900_000 }.code();
        store.post_reply_code(sam, high.id, &reply).unwrap();
        store.finish_swap(sam, high.id, true).unwrap();
        store.finish_swap(maya, high.id, true).unwrap();
        assert_eq!(store.swap_offer(high.id).unwrap().unwrap().state, "done");

        // On low bid: if seller doesn't lock in time, buy offer reopens and buyer isn't blamed.
        store.take_buy_swap(maya, low.id, payout, MAYA_WALLET).unwrap();
        store.db.execute("UPDATE swap_offers SET due = 1 WHERE id = ?1", [low.id]).unwrap();
        store.lapse_swaps().unwrap();
        assert_eq!(store.swap_offer(low.id).unwrap().unwrap().state, "open");
        assert_eq!(store.lapses_for_tests(), 0);

        // If seller locks ORN and buyer never pays, buy offer closes and buyer is counted.
        store.take_buy_swap(maya, low.id, payout, MAYA_WALLET).unwrap();
        let (code2, _) = offer_code(500_000_000_000, 500_000, SAM_WALLET);
        store.post_offer_code(maya, low.id, &code2).unwrap();
        store.db.execute("UPDATE swap_offers SET due = 1 WHERE id = ?1", [low.id]).unwrap();
        store.lapse_swaps().unwrap();
        assert_eq!(store.swap_offer(low.id).unwrap().unwrap().state, "closed");
        assert_eq!(store.lapses_for_tests(), 1);
    }
}
