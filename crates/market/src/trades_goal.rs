//! "Trades today" on the Exchange: a goal everyone shares. Each finished ORN
//! for SOL trade fills a circle, and once enough have, everyone with a
//! verified wallet can claim the day's Rays until midnight UTC, whether or
//! not they traded.
//!
//! The goal, the reward, the smallest trade that counts and whether the bar
//! is on at all are kept here and set on the dashboard (admin.rs), so none
//! needs a new app.
//!
//! What counts. Buy orders are settled by this server, which sees both coins
//! move. A sell offer only ends as its two wallets report, which two friends
//! could make up, so it is checked here first: the offer's ORN lock paid the
//! buyer in full, its SOL lock paid the seller in full, and one secret opened
//! both. A real trade still counts once a day for the same two people, and
//! not at all between accounts that share a wallet or a connection.

use crate::api::{Answer, App, refused};
use crate::order_solana::OrderSolana;
use crate::rays::{Kind, RAY};
use crate::store::{Store, now, orn};
use anyhow::{Context, Result, anyhow, ensure};
use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, header};
use axum::response::IntoResponse;
use orien_swap::sol::{SolOffer, SolReply};
use orien_swap::solana::{self, Claimed, Pubkey};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;

const DAY: u64 = 24 * 3600;
/// How often finished trades are looked for.
const EVERY: std::time::Duration = std::time::Duration::from_secs(8);
/// A sell offer that can't be confirmed for this long never counts.
const GIVE_UP: u64 = 2 * DAY;
/// An offer is checked on this often at first, and less often after
/// `KEEN_TRIES`: each check asks Solana and the validators.
const KEEN: u64 = 15;
const KEEN_TRIES: u64 = 20;
const PATIENT: u64 = 300;
/// The seller may get this much less than the price: network fees, when
/// their own wallet pays for the claim.
const FEES: u64 = 1_000_000;
/// Two accounts seen on one connection within this long are taken as one
/// person.
const SHARED: u64 = DAY;
/// How often an account's connection is noted again.
const NOTE_AGAIN: u64 = 600;
/// The most trades the app is sent, newest kept.
const SHOWN: u64 = 60;

/// What the dashboard sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub on: bool,
    /// Trades a day.
    pub goal: u64,
    /// Whole Rays each.
    pub reward: u64,
    /// The smallest trade that counts.
    pub min_lamports: u64,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { on: true, goal: 3, reward: 10, min_lamports: 50_000_000 }
    }
}

/// Where a sell offer's SOL payment is read.
pub trait SwapChain: Send + Sync {
    /// The claim that took the SOL lock at `lock`; None while none has.
    fn claimed(&self, lock: &Pubkey, hash: &[u8; 32]) -> Result<Option<Claimed>>;
}

/// Solana itself.
pub struct LiveSwapChain {
    solana: Arc<OrderSolana>,
    program: Pubkey,
}

impl LiveSwapChain {
    pub fn new(solana: Arc<OrderSolana>, program: &str) -> Result<LiveSwapChain> {
        Ok(LiveSwapChain { solana, program: solana::address(program)? })
    }
}

impl SwapChain for LiveSwapChain {
    fn claimed(&self, lock: &Pubkey, hash: &[u8; 32]) -> Result<Option<Claimed>> {
        self.solana.claimed(&self.program, lock, hash)
    }
}

/// A trade about to be counted, or not.
struct Trade {
    /// "offer", "part" or "order", and its row there.
    source: &'static str,
    id: i64,
    /// The ORN seller and buyer.
    people: (i64, i64),
    orn: u64,
    lamports: u64,
    finished: u64,
    /// Whether one wallet was on both sides, by the addresses in the trade.
    own: bool,
    /// The hash both its locks share: a payment proves one trade only.
    proof: Option<String>,
}

/// A sell offer still to be checked.
struct Offer {
    id: i64,
    people: (i64, i64),
    orn: u64,
    lamports: u64,
    done: bool,
    updated: u64,
    finished: Option<u64>,
    offer_code: String,
    reply_code: String,
    /// The wallet the ORN are sold from. A sale of locked ORN hands them out
    /// from an account of its own, so the lock doesn't name it.
    wallet: Option<String>,
    /// Whether its ORN lock was already seen, made as agreed. It is read as
    /// soon as the swap starts: once claimed, only the secret is left of it.
    locked: bool,
}

/// What checking a sell offer found.
#[derive(Debug, PartialEq, Eq)]
enum Checked {
    /// Both coins moved. The hash that ties them together.
    Moved { hash: String, own: bool },
    /// Not yet, or it can't be read now. Whether the ORN lock was seen.
    Waiting { locked: bool },
    /// It can never be confirmed, and why.
    Never(&'static str),
}

const UNCONFIRMED: &str = "the coins could not be confirmed on both networks";

/// Checks on both networks that `offer`'s coins moved as agreed.
fn check(app: &App, offer: &Offer) -> Result<Checked> {
    let Some(chain) = app.swap_chain() else { return Ok(Checked::Waiting { locked: offer.locked }) };
    let (Ok(terms), Ok(reply)) = (SolOffer::read(&offer.offer_code), SolReply::read(&offer.reply_code)) else {
        return Ok(Checked::Never(UNCONFIRMED));
    };
    let (Ok(lock), Ok(payout)) = (solana::address(&reply.lock), solana::address(&terms.payout)) else {
        return Ok(Checked::Never(UNCONFIRMED));
    };
    if terms.orn != offer.orn || terms.lamports != offer.lamports || reply.hash != terms.hash {
        return Ok(Checked::Never("the wallets agreed on other amounts than the offer's"));
    }
    let payments = app.payments();
    let mut locked = offer.locked;
    if !locked && let Some(made) = payments.proven_lock_checked(&terms.lock.from, terms.lock.seq)?.and_then(|proven| proven.made) {
        if made.to != terms.buyer || made.amount != terms.orn || made.hash != terms.hash {
            return Ok(Checked::Never("the ORN locked were not what the offer said"));
        }
        locked = true;
    }
    let waiting = Ok(Checked::Waiting { locked });
    if !locked {
        return waiting;
    }
    // An error past here still keeps that the lock was seen.
    let claimed = match chain.claimed(&lock, &terms.hash) {
        Ok(Some(claimed)) => claimed,
        Ok(None) => return waiting,
        Err(error) => {
            eprintln!("trades goal: offer {}: cannot read Solana: {}", offer.id, solana::hidden(&format!("{error:#}")));
            return waiting;
        }
    };
    if claimed.seller != Some(payout) || claimed.paid.saturating_add(FEES) < terms.lamports {
        return Ok(Checked::Never("the seller was not paid the full price in SOL"));
    }
    // The buyer has their ORN too: claimed with the same secret.
    match payments.lock_claimed(&terms.lock.from, terms.lock.seq, &terms.hash) {
        Ok(Some(secret)) if secret == claimed.secret => {}
        _ => return waiting,
    }
    Ok(Checked::Moved { hash: hex::encode(terms.hash), own: terms.lock.from == terms.buyer || offer.wallet.as_deref() == Some(terms.buyer.to_string().as_str()) || terms.payout == reply.refund })
}

impl Store {
    pub(crate) fn create_trades_goal_tables(&self) -> Result<()> {
        let standard = Settings::default();
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS trades_goal_settings (
                 id INTEGER PRIMARY KEY CHECK (id = 1),
                 active INTEGER NOT NULL,
                 goal INTEGER NOT NULL,
                 reward INTEGER NOT NULL,
                 min_lamports INTEGER NOT NULL,
                 changed_by TEXT,
                 changed_at INTEGER,
                 -- Trades from before this never count.
                 since INTEGER NOT NULL
             );
             -- Every finished trade looked at, once: counted, or why not.
             CREATE TABLE IF NOT EXISTS trades_goal_trades (
                 source TEXT NOT NULL,
                 ref INTEGER NOT NULL,
                 day INTEGER NOT NULL,
                 at INTEGER NOT NULL,
                 orn INTEGER NOT NULL,
                 lamports INTEGER NOT NULL,
                 low INTEGER NOT NULL,
                 high INTEGER NOT NULL,
                 counted INTEGER NOT NULL,
                 why TEXT,
                 proof TEXT UNIQUE,
                 PRIMARY KEY (source, ref)
             );
             CREATE INDEX IF NOT EXISTS trades_goal_trades_day ON trades_goal_trades(day, counted);
             -- A day's goal and reward; settled for good once met.
             CREATE TABLE IF NOT EXISTS trades_goal_days (
                 day INTEGER PRIMARY KEY,
                 goal INTEGER NOT NULL,
                 reward INTEGER NOT NULL,
                 met INTEGER
             );
             CREATE TABLE IF NOT EXISTS trades_goal_claims (
                 day INTEGER NOT NULL,
                 account TEXT NOT NULL,
                 wallet TEXT NOT NULL,
                 -- Salted and hashed, as for the lucky wheel.
                 connection TEXT,
                 reward INTEGER NOT NULL,
                 at INTEGER NOT NULL,
                 PRIMARY KEY (day, account),
                 UNIQUE (day, wallet)
             );
             CREATE INDEX IF NOT EXISTS trades_goal_claims_connection ON trades_goal_claims(day, connection);
             -- Sell offers being checked. `mark` changes as the swap moves on,
             -- which starts the tries again.
             CREATE TABLE IF NOT EXISTS trades_goal_tries (
                 offer INTEGER PRIMARY KEY,
                 mark INTEGER NOT NULL,
                 tries INTEGER NOT NULL,
                 next INTEGER NOT NULL,
                 locked INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS trades_goal_connections (
                 account INTEGER NOT NULL,
                 connection TEXT NOT NULL,
                 at INTEGER NOT NULL,
                 PRIMARY KEY (account, connection)
             );",
        )?;
        self.db.execute(
            "INSERT OR IGNORE INTO trades_goal_settings (id, active, goal, reward, min_lamports, since) VALUES (1, ?1, ?2, ?3, ?4, ?5)",
            params![standard.on, standard.goal, standard.reward, standard.min_lamports, now()],
        )?;
        Ok(())
    }

    pub(crate) fn trades_goal_settings(&self) -> Result<Settings> {
        Ok(self.db.query_row("SELECT active, goal, reward, min_lamports FROM trades_goal_settings WHERE id = 1", [], |r| {
            Ok(Settings { on: r.get(0)?, goal: r.get(1)?, reward: r.get(2)?, min_lamports: r.get(3)? })
        })?)
    }

    pub(crate) fn set_trades_goal(&self, settings: &Settings, by: &str, at: u64) -> Result<()> {
        ensure!((1..=50).contains(&settings.goal), "the goal is 1 to 50 trades a day");
        ensure!((1..=500).contains(&settings.reward), "the reward is 1 to 500 Rays each");
        ensure!((10_000_000..=100_000_000_000).contains(&settings.min_lamports), "the smallest trade is 0.01 to 100 SOL");
        self.db.execute(
            "UPDATE trades_goal_settings SET active = ?1, goal = ?2, reward = ?3, min_lamports = ?4, changed_by = ?5, changed_at = ?6 WHERE id = 1",
            params![settings.on, settings.goal, settings.reward, settings.min_lamports, by, at],
        )?;
        self.settle_trades_goal(at)
    }

    /// Keeps today's goal and reward as set now, and marks the day met once
    /// enough trades have counted. A met day never changes again.
    fn settle_trades_goal(&self, at: u64) -> Result<()> {
        let (settings, day) = (self.trades_goal_settings()?, at / DAY);
        self.db.execute(
            "INSERT INTO trades_goal_days (day, goal, reward) VALUES (?1, ?2, ?3)
             ON CONFLICT (day) DO UPDATE SET goal = ?2, reward = ?3 WHERE met IS NULL",
            params![day, settings.goal, settings.reward],
        )?;
        if settings.on && self.trades_counted(day)? >= settings.goal {
            self.db.execute("UPDATE trades_goal_days SET met = ?2 WHERE day = ?1 AND met IS NULL", params![day, at])?;
        }
        Ok(())
    }

    fn trades_counted(&self, day: u64) -> Result<u64> {
        Ok(self.db.query_row("SELECT COUNT(*) FROM trades_goal_trades WHERE day = ?1 AND counted", [day], |r| r.get(0))?)
    }

    fn trades_goal_met(&self, day: u64) -> Result<bool> {
        Ok(self.db.query_row("SELECT EXISTS(SELECT 1 FROM trades_goal_days WHERE day = ?1 AND met IS NOT NULL)", [day], |r| r.get(0))?)
    }

    /// Days in a row met, up to today, or up to yesterday while today isn't.
    fn trades_goal_streak(&self, today: u64) -> Result<u64> {
        let mut query = self.db.prepare("SELECT day FROM trades_goal_days WHERE met IS NOT NULL AND day <= ?1 ORDER BY day DESC")?;
        let (mut streak, mut next) = (0, if self.trades_goal_met(today)? { today } else { today.saturating_sub(1) });
        for day in query.query_map([today], |r| r.get::<_, u64>(0))? {
            if day? != next {
                break;
            }
            streak += 1;
            next = next.saturating_sub(1);
        }
        Ok(streak)
    }

    /// Today's goal and reward: what it was met with, once met.
    fn trades_goal_today(&self, day: u64) -> Result<(u64, u64, bool)> {
        let met = self
            .db
            .query_row("SELECT goal, reward FROM trades_goal_days WHERE day = ?1 AND met IS NOT NULL", [day], |r| Ok((r.get(0)?, r.get(1)?, true)))
            .optional()?;
        let settings = self.trades_goal_settings()?;
        Ok(met.unwrap_or((settings.goal, settings.reward, false)))
    }

    /// Notes the connection `account` is on.
    fn note_connection(&self, account: i64, connection: &str, at: u64) -> Result<()> {
        self.db.execute(
            "INSERT INTO trades_goal_connections (account, connection, at) VALUES (?1, ?2, ?3)
             ON CONFLICT (account, connection) DO UPDATE SET at = ?3 WHERE at <= ?3 - ?4",
            params![account, connection, at, NOTE_AGAIN],
        )?;
        Ok(())
    }

    /// Whether `note_connection` would change nothing.
    fn connection_noted(&self, account: i64, connection: &str, at: u64) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM trades_goal_connections WHERE account = ?1 AND connection = ?2 AND at > ?3 - ?4)",
            params![account, connection, at, NOTE_AGAIN],
            |row| row.get(0),
        )?)
    }

    /// Why a real trade doesn't count towards the goal, if it doesn't.
    fn trade_uncounted(&self, trade: &Trade, at: u64) -> Result<Option<&'static str>> {
        let (a, b) = trade.people;
        if trade.lamports < self.trades_goal_settings()?.min_lamports {
            return Ok(Some("smaller than the smallest trade that counts"));
        }
        if self.is_suspended(a)? || self.is_suspended(b)? {
            return Ok(Some("one of the accounts is suspended"));
        }
        let shared_wallet: bool = a == b
            || trade.own
            || self.db.query_row(
                "WITH held AS (SELECT account, address FROM account_wallets UNION SELECT account, address FROM verified_wallets)
                 SELECT EXISTS(SELECT 1 FROM held x JOIN held y ON y.address = x.address WHERE x.account = ?1 AND y.account = ?2)",
                [a, b],
                |r| r.get(0),
            )?;
        if shared_wallet {
            return Ok(Some("both sides share a wallet"));
        }
        let shared_connection: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM trades_goal_connections x JOIN trades_goal_connections y ON y.connection = x.connection
             WHERE x.account = ?1 AND y.account = ?2 AND x.at >= ?3 AND y.at >= ?3)",
            params![a, b, at.saturating_sub(SHARED)],
            |r| r.get(0),
        )?;
        if shared_connection {
            return Ok(Some("both sides are on the same connection"));
        }
        let again: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM trades_goal_trades WHERE day = ?1 AND counted AND low = ?2 AND high = ?3)",
            params![at / DAY, a.min(b), a.max(b)],
            |r| r.get(0),
        )?;
        if again {
            return Ok(Some("the same two people already traded today"));
        }
        if let Some(proof) = &trade.proof {
            let used: bool = self.db.query_row("SELECT EXISTS(SELECT 1 FROM trades_goal_trades WHERE proof = ?1)", [proof], |r| r.get(0))?;
            if used {
                return Ok(Some("its payment already counted for another trade"));
            }
        }
        Ok(None)
    }

    /// Keeps a finished trade, once: counted, or `why` not.
    fn keep_trade(&self, trade: &Trade, why: Option<&str>, at: u64) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        let why = match why {
            Some(why) => Some(why),
            None => self.trade_uncounted(trade, at)?,
        };
        let day = at / DAY;
        // One finished before midnight and confirmed after counts for the
        // new day, and is shown in it.
        let shown = trade.finished.clamp(day * DAY, at);
        let (a, b) = trade.people;
        tx.execute(
            "INSERT OR IGNORE INTO trades_goal_trades (source, ref, day, at, orn, lamports, low, high, counted, why, proof)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                trade.source,
                trade.id,
                day,
                shown,
                trade.orn,
                trade.lamports,
                a.min(b),
                a.max(b),
                why.is_none(),
                why,
                trade.proof.as_ref().filter(|_| why.is_none()),
            ],
        )?;
        if trade.source == "offer" {
            tx.execute("DELETE FROM trades_goal_tries WHERE offer = ?1", [trade.id])?;
        }
        self.settle_trades_goal(at)?;
        tx.commit()?;
        Ok(())
    }

    /// Buy orders and parts of them this server settled, not looked at yet.
    fn settled_trades(&self, at: u64) -> Result<Vec<Trade>> {
        let mut query = self.db.prepare(
            "SELECT 'part', p.id, p.seller, o.buyer, p.orn, p.lamports, p.finished, p.seller_sol IS o.buyer_sol OR p.lock_from IS o.buyer_orien
             FROM book_parts p JOIN book_orders o ON o.id = p.order_id
             WHERE p.state = 'done' AND p.finished >= MAX(?1, (SELECT since FROM trades_goal_settings))
               AND NOT EXISTS (SELECT 1 FROM trades_goal_trades t WHERE t.source = 'part' AND t.ref = p.id)
             UNION ALL
             SELECT 'order', f.id, f.seller, f.buyer, f.orn, f.lamports, f.finished, f.seller_sol IS f.buyer_sol OR f.lock_from IS f.buyer_orien
             FROM funded_orders f
             WHERE f.state = 'done' AND f.seller IS NOT NULL AND f.finished >= MAX(?1, (SELECT since FROM trades_goal_settings))
               AND NOT EXISTS (SELECT 1 FROM trades_goal_trades t WHERE t.source = 'order' AND t.ref = f.id)
             ORDER BY 7",
        )?;
        let rows = query.query_map([at.saturating_sub(GIVE_UP)], |r| {
            Ok(Trade {
                source: if r.get::<_, String>(0)? == "part" { "part" } else { "order" },
                id: r.get(1)?,
                people: (r.get(2)?, r.get(3)?),
                orn: r.get(4)?,
                lamports: r.get(5)?,
                finished: r.get(6)?,
                own: r.get(7)?,
                proof: None,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Sell offers for SOL under way or reported done, due a check now.
    fn offers_to_check(&self, at: u64) -> Result<Vec<Offer>> {
        let mut query = self.db.prepare(
            "SELECT s.id, s.seller, s.taker, s.orn, s.sats, s.state = 'done', s.updated, s.finished, s.offer_code, s.reply_code,
                    COALESCE(t.locked, 0), s.wallet
             FROM swap_offers s LEFT JOIN trades_goal_tries t ON t.offer = s.id
             WHERE s.coin = 'sol' AND s.taker IS NOT NULL AND s.offer_code IS NOT NULL AND s.reply_code IS NOT NULL
               AND (s.state = 'done' OR (s.state = 'swapping' AND s.updated >= ?2))
               AND s.updated >= MAX(?3, (SELECT since FROM trades_goal_settings))
               AND NOT EXISTS (SELECT 1 FROM trades_goal_trades x WHERE x.source = 'offer' AND x.ref = s.id)
               AND (t.offer IS NULL OR t.next <= ?1
                    OR t.mark != s.updated + (SELECT COUNT(*) FROM swap_finishes f WHERE f.offer = s.id))
             ORDER BY s.updated LIMIT 40",
        )?;
        // Done ones a little past giving up are still read, to say so.
        let rows = query.query_map(params![at, at.saturating_sub(GIVE_UP), at.saturating_sub(GIVE_UP + 7 * DAY)], |r| {
            Ok(Offer {
                id: r.get(0)?,
                people: (r.get(1)?, r.get(2)?),
                orn: r.get(3)?,
                lamports: r.get(4)?,
                done: r.get(5)?,
                updated: r.get(6)?,
                finished: r.get(7)?,
                offer_code: r.get(8)?,
                reply_code: r.get(9)?,
                locked: r.get(10)?,
                wallet: r.get(11)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// `offer` can't be confirmed yet: asks again later, less often in time.
    fn check_later(&self, offer: &Offer, locked: bool, at: u64) -> Result<()> {
        let mark: u64 =
            offer.updated + self.db.query_row("SELECT COUNT(*) FROM swap_finishes WHERE offer = ?1", [offer.id], |r| r.get::<_, u64>(0))?;
        self.db.execute(
            "INSERT INTO trades_goal_tries (offer, mark, tries, next, locked) VALUES (?1, ?2, 1, ?3 + ?4, ?7)
             ON CONFLICT (offer) DO UPDATE SET
                 tries = CASE WHEN mark = ?2 THEN tries + 1 ELSE 1 END,
                 next = ?3 + CASE WHEN mark = ?2 AND tries >= ?5 THEN ?6 ELSE ?4 END,
                 mark = ?2,
                 locked = MAX(locked, ?7)",
            params![offer.id, mark, at, KEEN, KEEN_TRIES, PATIENT, locked],
        )?;
        Ok(())
    }

    /// Why this account can't claim today's reward, if it can't, and the
    /// wallet it claims with. The app shows these words in every language,
    /// so each is one of a few it knows (goal.ts in the wallet).
    fn trades_goal_claimable(&self, id: i64, connection: Option<&str>, day: u64) -> Result<std::result::Result<String, &'static str>> {
        const NOT_NOW: &str = "This account can't claim right now";
        if self.is_suspended(id)? {
            return Ok(Err(NOT_NOW));
        }
        let handle = self.earn_handle(id)?;
        let Some(wallet) = self.earn_wallet(&handle)? else { return Ok(Err("Verify a wallet to claim")) };
        if self.rays_why_not(id)?.is_some() {
            return Ok(Err(NOT_NOW));
        }
        let wallet_used: bool =
            self.db.query_row("SELECT EXISTS(SELECT 1 FROM trades_goal_claims WHERE day = ?1 AND wallet = ?2)", params![day, wallet], |r| r.get(0))?;
        if wallet_used {
            return Ok(Err(NOT_NOW));
        }
        if let Some(connection) = connection {
            let shared: bool = self.db.query_row(
                "SELECT EXISTS(SELECT 1 FROM trades_goal_claims WHERE day = ?1 AND connection = ?2)",
                params![day, connection],
                |r| r.get(0),
            )?;
            if shared {
                return Ok(Err("Someone on this connection has already claimed today"));
            }
        }
        Ok(Ok(wallet))
    }

    fn trades_goal_claimed(&self, id: i64, day: u64) -> Result<bool> {
        let handle = self.earn_handle(id)?;
        Ok(self.db.query_row("SELECT EXISTS(SELECT 1 FROM trades_goal_claims WHERE day = ?1 AND account = ?2)", params![day, handle], |r| r.get(0))?)
    }

    /// Today's goal as the app draws it.
    pub(crate) fn trades_goal_status(&self, id: Option<i64>, connection: Option<&str>, at: u64) -> Result<Value> {
        let day = at / DAY;
        let settings = self.trades_goal_settings()?;
        let (goal, reward, met) = self.trades_goal_today(day)?;
        let mut query = self.db.prepare("SELECT orn, lamports, at FROM trades_goal_trades WHERE day = ?1 AND counted ORDER BY at DESC, rowid DESC LIMIT ?2")?;
        let mut trades = query
            .query_map([day, SHOWN], |r| Ok(json!({ "orn": r.get::<_, u64>(0)?, "lamports": r.get::<_, u64>(1)?, "at": r.get::<_, u64>(2)? })))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        trades.reverse();
        let week = (0..7).rev().map(|back| self.trades_goal_met(day.saturating_sub(back))).collect::<Result<Vec<_>>>()?;
        let claimed = id.map_or(Ok(false), |id| self.trades_goal_claimed(id, day))?;
        let why_not = match id {
            _ if !met || claimed => None,
            None => Some("Sign in to claim"),
            Some(id) => self.trades_goal_claimable(id, connection, day)?.err(),
        };
        Ok(json!({
            "on": settings.on,
            "goal": goal,
            "reward": reward,
            "min_lamports": settings.min_lamports,
            "count": self.trades_counted(day)?,
            "trades": trades,
            "met": met,
            "streak": self.trades_goal_streak(day)?,
            "week": week,
            "ends": (day + 1) * DAY,
            "now": at,
            "signed_in": id.is_some(),
            "claimed": claimed,
            "can_claim": met && !claimed && why_not.is_none(),
            "reason": why_not,
        }))
    }

    /// Adds today's reward to this account's Rays, once.
    pub(crate) fn claim_trades_goal(&self, id: i64, connection: Option<&str>, at: u64) -> Result<()> {
        let day = at / DAY;
        let tx = self.db.unchecked_transaction()?;
        if self.trades_goal_claimed(id, day)? {
            return Ok(());
        }
        let (_, reward, met) = self.trades_goal_today(day)?;
        ensure!(met, "Today's goal hasn't been met yet");
        let wallet = self.trades_goal_claimable(id, connection, day)?.map_err(|why| anyhow!(why))?;
        tx.execute(
            "INSERT INTO trades_goal_claims (day, account, wallet, connection, reward, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![day, self.earn_handle(id)?, wallet, connection, reward, at],
        )?;
        let added = self.rays_grant(Kind::TradesGoal, id, id, day as i64, reward as i64 * RAY, at)?;
        ensure!(added > 0, "This account can't claim right now");
        tx.commit()?;
        Ok(())
    }

    /// The settings and how the last days went, for the dashboard.
    pub(crate) fn trades_goal_board(&self, at: u64) -> Result<Value> {
        let today = at / DAY;
        let settings = self.trades_goal_settings()?;
        let changed = self.db.query_row("SELECT changed_by, changed_at FROM trades_goal_settings WHERE id = 1", [], |r| {
            Ok(r.get::<_, Option<String>>(0)?.zip(r.get::<_, Option<u64>>(1)?).map(|(by, at)| json!({ "by": by, "at": at })))
        })?;
        let claims = |day: u64| -> Result<(u64, u64)> {
            Ok(self.db.query_row("SELECT COUNT(*), COALESCE(SUM(reward), 0) FROM trades_goal_claims WHERE day = ?1", [day], |r| Ok((r.get(0)?, r.get(1)?)))?)
        };
        let (goal, reward, met) = self.trades_goal_today(today)?;
        let (claimed, rays) = claims(today)?;
        let waiting: u64 = self.db.query_row(
            "SELECT COUNT(*) FROM swap_offers s WHERE s.coin = 'sol' AND s.state = 'done' AND s.reply_code IS NOT NULL AND s.offer_code IS NOT NULL
               AND s.taker IS NOT NULL AND s.updated >= MAX(?1, (SELECT since FROM trades_goal_settings))
               AND NOT EXISTS (SELECT 1 FROM trades_goal_trades x WHERE x.source = 'offer' AND x.ref = s.id)",
            [at.saturating_sub(GIVE_UP)],
            |r| r.get(0),
        )?;
        let mut days = Vec::new();
        let mut query = self.db.prepare("SELECT day, goal, reward, met IS NOT NULL, date(day * 86400, 'unixepoch') FROM trades_goal_days ORDER BY day DESC LIMIT 30")?;
        for row in query.query_map([], |r| Ok((r.get::<_, u64>(0)?, r.get::<_, u64>(1)?, r.get::<_, u64>(2)?, r.get::<_, bool>(3)?, r.get::<_, String>(4)?)))? {
            let (day, goal, reward, met, date) = row?;
            let (claimed, rays) = claims(day)?;
            days.push(json!({ "day": date, "count": self.trades_counted(day)?, "goal": goal, "reward": reward, "met": met, "claims": claimed, "rays": rays }));
        }
        let mut query = self.db.prepare("SELECT at, orn, lamports, why FROM trades_goal_trades WHERE NOT counted ORDER BY at DESC, rowid DESC LIMIT 20")?;
        let skipped = query
            .query_map([], |r| {
                // SOL has nine decimals, as ORN do.
                Ok(json!({ "at": r.get::<_, u64>(0)?, "orn": orn(r.get(1)?), "sol": orn(r.get(2)?), "why": r.get::<_, String>(3)? }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(json!({
            "settings": settings,
            "changed": changed,
            "today": {
                "count": self.trades_counted(today)?, "goal": goal, "reward": reward, "met": met,
                "claims": claimed, "rays": rays, "streak": self.trades_goal_streak(today)?,
            },
            "waiting": waiting,
            "days": days,
            "skipped": skipped,
        }))
    }
}

/// Looks for finished trades and counts those that should. `at` is now.
pub fn count_once(app: &App, at: u64) -> Result<()> {
    let offers = {
        let store = app.store();
        for trade in store.settled_trades(at)? {
            store.keep_trade(&trade, None, at)?;
        }
        store.db.execute("DELETE FROM trades_goal_connections WHERE at < ?1", [at.saturating_sub(2 * SHARED)])?;
        store.offers_to_check(at)?
    };
    // The networks are asked without holding the store.
    for offer in offers {
        let checked = check(app, &offer).unwrap_or_else(|error| {
            eprintln!("trades goal: offer {}: {error:#}", offer.id);
            Checked::Waiting { locked: offer.locked }
        });
        let trade = |proof, own| Trade {
            source: "offer",
            id: offer.id,
            people: offer.people,
            orn: offer.orn,
            lamports: offer.lamports,
            finished: offer.finished.unwrap_or(at),
            own,
            proof,
        };
        let store = app.store();
        match checked {
            Checked::Moved { hash, own } => store.keep_trade(&trade(Some(hash), own), None, at)?,
            Checked::Never(why) if offer.done => store.keep_trade(&trade(None, false), Some(why), at)?,
            _ if offer.done && offer.updated + GIVE_UP <= at => store.keep_trade(&trade(None, false), Some(UNCONFIRMED), at)?,
            Checked::Waiting { locked } => store.check_later(&offer, locked, at)?,
            Checked::Never(_) => store.check_later(&offer, false, at)?,
        }
    }
    Ok(())
}

/// Counts finished trades every few seconds.
pub fn watch(app: Arc<App>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            let app = app.clone();
            let _ = tokio::task::spawn_blocking(move || {
                if let Err(error) = count_once(&app, now()) {
                    eprintln!("trades goal: {error:#}");
                }
            })
            .await;
        }
    });
}

/// Notes the connection an account trades from. Never in the way of what it
/// asked for.
pub(crate) fn seen(app: &App, headers: &HeaderMap, account: i64) {
    if let Ok(Some(connection)) = crate::wheel::connection(app, headers)
        && !app.reading().and_then(|store| store.connection_noted(account, &connection, now())).unwrap_or(false)
        && let Err(error) = app.store().note_connection(account, &connection, now())
    {
        eprintln!("trades goal: {error:#}");
    }
}

pub(crate) async fn status(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let id = app.signed_in(&headers).ok();
    if let Some(id) = id {
        seen(&app, &headers, id);
    }
    answer(&app, id, &headers)
}

pub(crate) async fn claim(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let id = app.signed_in(&headers)?;
    let connection = crate::wheel::connection(&app, &headers)?;
    app.store().claim_trades_goal(id, connection.as_deref(), now()).map_err(refused)?;
    answer(&app, Some(id), &headers)
}

fn answer(app: &App, id: Option<i64>, headers: &HeaderMap) -> Answer {
    let connection = crate::wheel::connection(app, headers)?;
    let status = app.reading()?.trades_goal_status(id, connection.as_deref(), now()).context("the trades goal")?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(status)).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{COOKIE, router, sign_in_for_tests, sign_in_without_wallet_for_tests};
    use crate::wallets::Fake;
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use orien_crypto::Hash32;
    use orien_ledger::Escrow;
    use orien_ledger::types::lock_hash;
    use orien_swap::swap::LockRef;
    use std::sync::Mutex;
    use tower::ServiceExt;

    const ORN: u64 = 1_000_000_000;
    const SOL: u64 = 1_000_000_000;

    /// Claims on a pretend Solana, by lock.
    #[derive(Default)]
    struct FakeSwapChain(Mutex<Vec<(Pubkey, Claimed)>>);

    impl SwapChain for FakeSwapChain {
        fn claimed(&self, lock: &Pubkey, hash: &[u8; 32]) -> Result<Option<Claimed>> {
            Ok(self.0.lock().unwrap().iter().find(|(at, c)| at == lock && lock_hash(&c.secret) == *hash).map(|(_, c)| *c))
        }
    }

    struct Market {
        app: Arc<App>,
        orien: Arc<Fake>,
        solana: Arc<FakeSwapChain>,
    }

    /// A sell offer's two codes and what each network should show for it.
    #[derive(Clone)]
    struct Swap {
        id: i64,
        secret: [u8; 32],
        offer: SolOffer,
        lock: Pubkey,
        payout: Pubkey,
    }

    impl Market {
        fn new() -> Market {
            let folder = crate::images::Folder::open(&std::env::temp_dir().join(format!("orien-goal-test-{}", hex::encode(crate::store::random::<8>().unwrap())))).unwrap();
            let (orien, solana) = (Arc::new(Fake::default()), Arc::new(FakeSwapChain::default()));
            let app = App::new(
                Store::in_memory().unwrap(),
                folder,
                "https://orien.network",
                true,
                crate::mail::Mailer::log_only(),
                crate::screen::Screener::off(),
                orien.clone(),
                "0000000000000000000000000000000000000000000000000000000000000abc",
            )
            .unwrap()
            .with_swap_chain(solana.clone());
            app.store().db.execute("UPDATE trades_goal_settings SET since = since - 200000", []).unwrap();
            Market { app: Arc::new(app), orien, solana }
        }

        fn person(&self, name: &str) -> i64 {
            sign_in_for_tests(&self.app, name);
            self.app.store().account_by_name(name).unwrap().unwrap()
        }

        /// A sell offer taken and under way, `n` apart from every other.
        fn swap(&self, n: u8, (seller, buyer): (i64, i64), lamports: u64, at: u64) -> Swap {
            let secret = [n; 32];
            let key = |kind: u8| -> Pubkey { [kind, n, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7] };
            let (payout, lock, refund) = (key(1), key(2), key(3));
            let offer = SolOffer {
                network: "mainnet".into(),
                orn: 220 * ORN,
                lamports,
                hash: lock_hash(&secret),
                lock: LockRef { from: Hash32([n; 32]), seq: 4 },
                buyer: Hash32([n ^ 0x80; 32]),
                payout: solana::text(&payout),
                fee: solana::text(&key(4)),
            };
            let reply = SolReply { hash: offer.hash, lock: solana::text(&lock), refund: solana::text(&refund) };
            let store = self.app.store();
            store
                .db
                .execute(
                    "INSERT INTO swap_offers (seller, taker, orn, sats, state, offer_code, reply_code, created, updated, coin)
                     VALUES (?1, ?2, ?3, ?4, 'swapping', ?5, ?6, ?7, ?7, 'sol')",
                    params![seller, buyer, offer.orn, lamports, offer.code(), reply.code(), at],
                )
                .unwrap();
            Swap { id: store.db.last_insert_rowid(), secret, offer, lock, payout }
        }

        fn lock_orn(&self, swap: &Swap) {
            let escrow = Escrow { to: swap.offer.buyer, amount: swap.offer.orn, hash: swap.offer.hash, until: 9 };
            self.orien.locks.lock().unwrap().push((swap.offer.lock.from, swap.offer.lock.seq, escrow));
        }

        fn pay_sol(&self, swap: &Swap) {
            let claimed = Claimed { secret: swap.secret, seller: Some(swap.payout), paid: swap.offer.lamports };
            self.solana.0.lock().unwrap().push((swap.lock, claimed));
        }

        /// The buyer claims the ORN; from then on only the secret is left.
        fn claim_orn(&self, swap: &Swap) {
            let lock = swap.offer.lock.clone();
            self.orien.claimed_locks.lock().unwrap().push((lock.from, lock.seq, swap.offer.buyer, swap.offer.orn, swap.secret));
            self.orien.locks.lock().unwrap().retain(|(from, ..)| *from != lock.from);
        }

        /// Both wallets say the swap is done.
        fn report_done(&self, swap: &Swap, at: u64) {
            self.app.store().db.execute("UPDATE swap_offers SET state = 'done', updated = ?2, finished = ?2 WHERE id = ?1", params![swap.id, at]).unwrap();
        }

        /// A whole real trade, counted (or not) at `at`.
        fn trade(&self, n: u8, people: (i64, i64), lamports: u64, at: u64) {
            let swap = self.swap(n, people, lamports, at - 60);
            self.lock_orn(&swap);
            count_once(&self.app, at - 60).unwrap();
            self.pay_sol(&swap);
            self.claim_orn(&swap);
            self.report_done(&swap, at);
            count_once(&self.app, at).unwrap();
        }

        fn status(&self, id: Option<i64>, connection: Option<&str>, at: u64) -> Value {
            self.app.store().trades_goal_status(id, connection, at).unwrap()
        }

        fn skipped(&self, at: u64) -> Vec<String> {
            let board = self.app.store().trades_goal_board(at).unwrap();
            board["skipped"].as_array().unwrap().iter().map(|s| s["why"].as_str().unwrap().to_string()).collect()
        }

        fn rays(&self, id: i64) -> i64 {
            let store = self.app.store();
            store.db.query_row("SELECT COALESCE(SUM(amount), 0) FROM rays_events WHERE account = ?1 AND kind = 'trades_goal'", [id], |r| r.get(0)).unwrap()
        }
    }

    /// Midday today, so nothing here crosses midnight by itself.
    fn midday() -> u64 {
        now() / DAY * DAY + DAY / 2
    }

    #[tokio::test]
    async fn a_sell_offer_counts_only_once_both_networks_show_the_coins_moved() {
        let market = Market::new();
        let (maya, sam, at) = (market.person("Maya"), market.person("Sam"), midday());
        let swap = market.swap(1, (maya, sam), SOL, at);
        // Two friends' wallets saying "done" is not enough.
        market.report_done(&swap, at);
        for later in 0..3 {
            count_once(&market.app, at + later * KEEN).unwrap();
        }
        assert_eq!(market.status(None, None, at)["count"], 0);
        assert_eq!(market.app.store().trades_goal_board(at).unwrap()["waiting"], 1);
        // Nor are the ORN locked, nor the SOL paid without the ORN claimed.
        market.lock_orn(&swap);
        count_once(&market.app, at + 100).unwrap();
        market.pay_sol(&swap);
        count_once(&market.app, at + 200).unwrap();
        assert_eq!(market.status(None, None, at)["count"], 0);
        // Once claimed, the lock itself can't be read any more; it was seen.
        market.claim_orn(&swap);
        count_once(&market.app, at + 201).unwrap();
        assert_eq!(market.status(None, None, at)["count"], 0, "checked every 15 s, not every round");
        count_once(&market.app, at + 300).unwrap();
        count_once(&market.app, at + 400).unwrap();
        let status = market.status(None, None, at);
        assert_eq!(status["count"], 1);
        assert_eq!(status["trades"], json!([{ "orn": 220 * ORN, "lamports": SOL, "at": at }]));
        assert_eq!((status["met"].clone(), status["ends"].clone()), (json!(false), json!((at / DAY + 1) * DAY)));
        assert_eq!(market.app.store().trades_goal_board(at).unwrap()["waiting"], 0);
    }

    #[tokio::test]
    async fn a_payment_that_is_short_misdirected_or_used_twice_never_counts() {
        let market = Market::new();
        let at = midday();
        let people: Vec<i64> = ["Ada", "Bob", "Cyd", "Dia", "Edd", "Flo", "Gus", "Hal", "Ivy", "Joe"].iter().map(|n| market.person(n)).collect();
        // The SOL went to someone else.
        let elsewhere = market.swap(1, (people[0], people[1]), SOL, at);
        market.lock_orn(&elsewhere);
        market.solana.0.lock().unwrap().push((elsewhere.lock, Claimed { secret: elsewhere.secret, seller: Some([9; 32]), paid: SOL }));
        // Less SOL than the price.
        let short = market.swap(2, (people[2], people[3]), SOL, at);
        market.lock_orn(&short);
        market.solana.0.lock().unwrap().push((short.lock, Claimed { secret: short.secret, seller: Some(short.payout), paid: SOL / 100 }));
        // Fewer ORN than the offer said.
        let fewer = market.swap(3, (people[4], people[5]), SOL, at);
        market.pay_sol(&fewer);
        let escrow = Escrow { to: fewer.offer.buyer, amount: 1, hash: fewer.offer.hash, until: 9 };
        market.orien.locks.lock().unwrap().push((fewer.offer.lock.from, fewer.offer.lock.seq, escrow));
        for swap in [&elsewhere, &short, &fewer] {
            market.report_done(swap, at);
        }
        count_once(&market.app, at).unwrap();
        assert_eq!(market.status(None, None, at)["count"], 0);
        assert_eq!(market.skipped(at).len(), 3, "{:?}", market.skipped(at));

        // One real trade, whose codes other accounts then hand in again.
        let real = market.swap(4, (people[6], people[7]), SOL, at);
        market.lock_orn(&real);
        count_once(&market.app, at).unwrap();
        let copy = market.swap(4, (people[8], people[9]), SOL, at);
        count_once(&market.app, at).unwrap();
        market.pay_sol(&real);
        market.claim_orn(&real);
        market.report_done(&real, at);
        market.report_done(&copy, at + 1);
        count_once(&market.app, at + 60).unwrap();
        assert_eq!(market.status(None, None, at)["count"], 1);
        assert_eq!(market.skipped(at)[0], "its payment already counted for another trade");

        // One that never shows up is let go after two days.
        let lost = market.swap(5, (people[0], people[3]), SOL, at);
        market.report_done(&lost, at);
        count_once(&market.app, at + GIVE_UP - 1).unwrap();
        assert_eq!(market.skipped(at).len(), 4);
        count_once(&market.app, at + GIVE_UP + PATIENT).unwrap();
        assert_eq!(market.skipped(at)[0], UNCONFIRMED);
    }

    #[tokio::test]
    async fn the_same_people_small_trades_and_shared_wallets_or_connections_dont_count() {
        let market = Market::new();
        let (maya, sam, ivy, at) = (market.person("Maya"), market.person("Sam"), market.person("Ivy"), midday());
        market.trade(1, (maya, sam), SOL, at);
        assert_eq!(market.status(None, None, at)["count"], 1);
        // The other way round is still the same two.
        market.trade(2, (sam, maya), SOL, at);
        assert_eq!(market.skipped(at)[0], "the same two people already traded today");
        market.trade(3, (maya, ivy), 49_999_999, at);
        assert_eq!(market.skipped(at)[0], "smaller than the smallest trade that counts");
        market.app.store().note_connection(ivy, "home", at).unwrap();
        market.app.store().note_connection(sam, "home", at).unwrap();
        market.trade(4, (ivy, sam), SOL, at);
        assert_eq!(market.skipped(at)[0], "both sides are on the same connection");
        for account in [maya, ivy] {
            market.app.store().db.execute("INSERT INTO account_wallets (account, device, address, name, updated) VALUES (?1, 'd', 'same', '', 0)", [account]).unwrap();
        }
        market.trade(5, (ivy, maya), SOL, at);
        assert_eq!(market.skipped(at)[0], "both sides share a wallet");
        assert_eq!(market.status(None, None, at)["count"], 1);
        // Tomorrow the first two count again.
        market.trade(6, (maya, sam), SOL, at + DAY);
        assert_eq!(market.status(None, None, at + DAY)["count"], 1);
    }

    #[tokio::test]
    async fn once_met_everyone_claims_once_and_the_day_stays_met() {
        let market = Market::new();
        let at = midday();
        let people: Vec<i64> = ["Ada", "Bob", "Cyd", "Dia"].iter().map(|n| market.person(n)).collect();
        let onlooker = market.person("Olive");
        sign_in_without_wallet_for_tests(&market.app, "Newt");
        let newt = market.app.store().account_by_name("Newt").unwrap().unwrap();
        market.trade(1, (people[0], people[1]), SOL, at);
        market.trade(2, (people[1], people[2]), SOL, at);
        let store = || market.app.store();
        assert!(store().claim_trades_goal(onlooker, None, at).unwrap_err().to_string().contains("hasn't been met"));
        assert_eq!(market.status(Some(onlooker), None, at)["reason"], Value::Null);
        market.trade(3, (people[2], people[3]), SOL, at);

        // Someone who didn't trade claims, once.
        let status = market.status(Some(onlooker), Some("a"), at);
        assert_eq!((status["met"].clone(), status["can_claim"].clone(), status["streak"].clone()), (json!(true), json!(true), json!(1)));
        assert_eq!(status["week"], json!([false, false, false, false, false, false, true]));
        store().claim_trades_goal(onlooker, Some("a"), at).unwrap();
        store().claim_trades_goal(onlooker, Some("a"), at).unwrap();
        assert_eq!(market.rays(onlooker), 10 * RAY);
        let status = market.status(Some(onlooker), Some("a"), at);
        assert_eq!((status["claimed"].clone(), status["can_claim"].clone(), status["reason"].clone()), (json!(true), json!(false), Value::Null));

        // The reasons the app knows.
        assert_eq!(market.status(None, None, at)["reason"], "Sign in to claim");
        assert_eq!(market.status(Some(newt), None, at)["reason"], "Verify a wallet to claim");
        let shared = "Someone on this connection has already claimed today";
        assert_eq!(market.status(Some(people[0]), Some("a"), at)["reason"], shared);
        assert_eq!(store().claim_trades_goal(people[0], Some("a"), at).unwrap_err().to_string(), shared);

        // Changing the goal doesn't undo a met day, nor what it pays; and
        // switching the bar off still leaves what was won to claim.
        store().set_trades_goal(&Settings { on: false, goal: 9, reward: 50, min_lamports: SOL }, "founder", at).unwrap();
        let status = market.status(Some(people[0]), Some("b"), at);
        assert_eq!([&status["on"], &status["goal"], &status["reward"], &status["met"], &status["can_claim"]], [&json!(false), &json!(3), &json!(10), &json!(true), &json!(true)]);
        store().claim_trades_goal(people[0], Some("b"), at).unwrap();
        assert_eq!(market.rays(people[0]), 10 * RAY);
        let board = store().trades_goal_board(at).unwrap();
        assert_eq!((board["today"]["claims"].clone(), board["today"]["rays"].clone()), (json!(2), json!(20)));
        assert_eq!(board["changed"], json!({ "by": "founder", "at": at }));

        // It ends at midnight; the streak holds until the next day is missed.
        let next = market.status(Some(people[1]), None, at + DAY);
        assert_eq!((next["met"].clone(), next["goal"].clone(), next["streak"].clone()), (json!(false), json!(9), json!(1)));
        assert!(store().claim_trades_goal(people[1], None, at + DAY).is_err());
        assert_eq!(market.status(None, None, at + 2 * DAY)["streak"], 0);
    }

    #[tokio::test]
    async fn lowering_the_goal_can_meet_the_day_and_off_never_does() {
        let market = Market::new();
        let (maya, sam, at) = (market.person("Maya"), market.person("Sam"), midday());
        let set = |on, goal| market.app.store().set_trades_goal(&Settings { on, goal, ..Settings::default() }, "founder", at).unwrap();
        set(false, 1);
        market.trade(1, (maya, sam), SOL, at);
        let status = market.status(None, None, at);
        assert_eq!((status["count"].clone(), status["met"].clone()), (json!(1), json!(false)));
        set(true, 2);
        assert_eq!(market.status(None, None, at)["met"], false);
        set(true, 1);
        assert_eq!(market.status(None, None, at)["met"], true);
        for wrong in [Settings { goal: 0, ..Settings::default() }, Settings { goal: 51, ..Settings::default() }, Settings { reward: 501, ..Settings::default() }, Settings { min_lamports: 1, ..Settings::default() }] {
            assert!(market.app.store().set_trades_goal(&wrong, "founder", at).is_err(), "{wrong:?}");
        }
    }

    #[tokio::test]
    async fn settled_buy_orders_count_without_another_check() {
        let market = Market::new();
        let (maya, sam, at) = (market.person("Maya"), market.person("Sam"), midday());
        {
            let store = market.app.store();
            store.db.execute(
                "INSERT INTO book_orders (id, buyer, order_pubkey, secrets, buyer_orien, buyer_sol, orn_total, lamports_total, orn_left, lamports_left, expiry, state, created, updated)
                 VALUES (1, ?1, 'o', x'00', 'bo', 'bs', 1, 1, 0, 0, 0, 'done', ?2, ?2)", params![sam, at]).unwrap();
            let part = "INSERT INTO book_parts (order_id, idx, hash, seller, seller_sol, orn, lamports, state, lock_from, created, updated, finished) VALUES (1, ?1, 'h', ?2, 'ss', 5, 90000000, ?3, 'so', ?4, ?4, ?4)";
            store.db.execute(part, params![0, maya, "done", at - 60]).unwrap();
            store.db.execute(part, params![1, maya, "reserved", at - 60]).unwrap();
            // From before the goal existed.
            store.db.execute("UPDATE trades_goal_settings SET since = ?1", [at - 100]).unwrap();
            store.db.execute(part, params![2, maya, "done", at - 200]).unwrap();
        }
        count_once(&market.app, at).unwrap();
        let status = market.status(None, None, at);
        assert_eq!(status["trades"], json!([{ "orn": 5, "lamports": 90_000_000, "at": at - 60 }]));
        assert!(market.skipped(at).is_empty());
    }

    #[tokio::test]
    async fn the_app_and_the_dashboard_ask_over_http() {
        let market = Market::new();
        let token = sign_in_for_tests(&market.app, "Maya");
        let ask = async |admin: bool, method: &str, path: &str, token: Option<&str>, body: Option<Value>| -> (u16, Value) {
            let mut request = Request::builder().method(method).uri(path).header("cf-connecting-ip", "203.0.113.7").header("tailscale-user-login", "founder@example.com");
            if let Some(token) = token {
                request = request.header(header::COOKIE, format!("{COOKIE}={token}"));
            }
            let body = body.map_or(Body::empty(), |b| Body::from(b.to_string()));
            let request = request.header(header::CONTENT_TYPE, "application/json").body(body).unwrap();
            let router = if admin { crate::admin::admin_router(market.app.clone(), crate::admin::Admins(Vec::new()), None) } else { router(market.app.clone()) };
            let response = router.oneshot(request).await.unwrap();
            let status = response.status().as_u16();
            (status, serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap_or(Value::Null))
        };
        let goal = "/api/market/swaps/goal";
        let (status, body) = ask(false, "GET", goal, None, None).await;
        assert_eq!((status, &body["on"], &body["goal"], &body["reward"], &body["min_lamports"], &body["signed_in"]), (200, &json!(true), &json!(3), &json!(10), &json!(50_000_000), &json!(false)));
        assert_eq!(ask(false, "POST", goal, None, None).await.0, 401);
        let (status, body) = ask(false, "POST", goal, Some(&token), Some(json!({}))).await;
        assert_eq!((status, body["error"].as_str()), (400, Some("Today's goal hasn't been met yet")));
        // Asking noted the connection.
        assert_eq!(market.app.store().db.query_row("SELECT COUNT(*) FROM trades_goal_connections", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        ask(false, "GET", "/api/market/swaps/mine", Some(&token), None).await;
        assert_eq!(market.app.store().db.query_row("SELECT COUNT(*) FROM trades_goal_connections", [], |r| r.get::<_, i64>(0)).unwrap(), 1);

        let settings = json!({ "on": true, "goal": 5, "reward": 25, "min_lamports": 10_000_000 });
        assert_eq!(ask(true, "POST", "/api/admin/trades-goal", None, Some(settings.clone())).await, (200, json!({ "ok": true })));
        let (status, body) = ask(true, "GET", "/api/admin/trades-goal", None, None).await;
        assert_eq!((status, &body["settings"], &body["changed"]["by"]), (200, &settings, &json!("founder@example.com")));
        assert_eq!((&body["days"][0]["goal"], &body["days"][0]["met"]), (&json!(5), &json!(false)));
        let mut wrong = settings;
        wrong["goal"] = json!(99);
        assert_eq!(ask(true, "POST", "/api/admin/trades-goal", None, Some(wrong)).await.0, 400);
        assert_eq!(ask(false, "GET", goal, Some(&token), None).await.1["goal"], 5);
        if let Ok(folder) = std::env::var("GOAL_SAMPLES") {
            let trader = |name| market.person(name);
            let (a, b, c) = (trader("Ada"), trader("Bob"), trader("Cyd"));
            market.app.store().set_trades_goal(&Settings { goal: 2, ..Settings::default() }, "founder", now()).unwrap();
            market.trade(1, (a, b), SOL, now());
            market.trade(2, (b, a), SOL, now());
            market.trade(3, (b, c), SOL, now());
            let keep = |name: &str, body: Value| std::fs::write(format!("{folder}/{name}.json"), body.to_string()).unwrap();
            keep("goal", ask(false, "GET", goal, Some(&token), None).await.1);
            keep("claimed", ask(false, "POST", goal, Some(&token), None).await.1);
            keep("admin", ask(true, "GET", "/api/admin/trades-goal", None, None).await.1);
        }
    }
}
