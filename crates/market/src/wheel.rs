//! The daily lucky wheel: someone signed in to Orien Network whose verified
//! wallet has been mining lately spins once a day, for free, and always wins
//! a little ORN. The server picks the prize; the app only animates to it.
//!
//! Who can spin: the account's verified wallet (the one it was the first to
//! verify, as for the X promo, so a wallet can't be passed around) earned
//! mining rewards in at least three checkpoints in the last 24 hours. Fake
//! accounts then need real, ongoing hashpower each. The more hours it mined
//! in those 24, the more spins it gets that UTC day (see `TIERS`): hours,
//! not hashrate, so a laptop left on all day spins as often as a big rig.
//! The spins are shared by the account and its wallet, and one connection
//! spins for one account a day. Prizes stop for the day once the day's
//! budget is won; near the end a prize that no longer fits becomes the
//! biggest one that does.
//!
//! The prizes are paid from the wheel's own wallet (--wheel-wallet), the way
//! the X promo pays (see `earn::Payer`).

use crate::api::{App, Failure, refused};
use crate::explorer::Mined;
use crate::store::{Store, now, orn, random};
use anyhow::{Context, Result, bail, ensure};
use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::sync::Arc;

const UNIT: u64 = 1_000_000_000;
const DAY: u64 = 24 * 3600;
/// The prizes, in units, and their chances in a thousand. Every spin wins.
pub const PRIZES: [(u64, u32); 6] = [
    (UNIT / 2, 500),
    (UNIT, 300),
    (2 * UNIT, 130),
    (5 * UNIT, 50),
    (10 * UNIT, 15),
    (50 * UNIT, 5),
];
/// The most the wheel gives away in a UTC day.
pub const DAILY_BUDGET: u64 = 600 * UNIT;
/// Spins a day, by checkpoints with mining rewards in the last 24 hours:
/// (hours, spins).
pub const TIERS: [(u64, u64); 4] = [(3, 1), (8, 2), (14, 3), (20, 4)];
/// Checkpoints with mining rewards needed in the last 24 hours to spin at all.
pub const HOURS: u64 = TIERS[0].0;

/// Spins a day for a wallet that mined in `hours` of the last 24.
pub fn spins_for(hours: u64) -> u64 {
    TIERS.iter().rev().find(|(need, _)| hours >= *need).map_or(0, |(_, spins)| *spins)
}

#[derive(Clone, Copy, Serialize)]
pub(crate) struct Tier {
    hours: u64,
    spins: u64,
}

#[derive(Serialize)]
pub(crate) struct Prize {
    orn: String,
    /// In a thousand.
    chance: u32,
}

#[derive(Clone, Serialize)]
pub(crate) struct Spin {
    /// Which of `prizes` it landed on.
    slot: usize,
    orn: String,
    wallet: String,
    /// "paying" or "paid".
    status: &'static str,
}

#[derive(Serialize)]
pub(crate) struct Status {
    /// Whether the wheel's wallet is set up to pay.
    active: bool,
    signed_in: bool,
    prizes: Vec<Prize>,
    daily_budget: String,
    /// What is left of today's budget.
    remaining: String,
    /// Checkpoints with mining rewards in the last 24 hours (at most 24).
    hours: u64,
    hours_required: u64,
    wallet: Option<String>,
    /// Today's latest spin, once spun.
    today: Option<Spin>,
    /// All of today's spins, oldest first.
    spins: Vec<Spin>,
    /// How hours mined turn into spins.
    tiers: Vec<Tier>,
    /// Spins today's hours have unlocked, and how many are still to spin.
    spins_earned: u64,
    spins_left: u64,
    /// The next tier up, when there is one.
    next_tier: Option<Tier>,
    can_spin: bool,
    /// Why not, when signed in and not yet spun.
    reason: Option<String>,
    /// When the next spin opens, in seconds since 1970 (UTC midnight).
    next: u64,
}

/// A prize the payer still has to pay.
pub(crate) struct Unpaid {
    pub id: i64,
    pub wallet: String,
    pub prize: u64,
    pub epoch: u64,
    pub tried: Option<u64>,
    pub outcome: Option<String>,
}

fn slot(prize: u64) -> usize {
    PRIZES
        .iter()
        .position(|(amount, _)| *amount == prize)
        .unwrap_or(0)
}

/// The prize a roll from 0 to 999 lands on, made to fit what is left of the
/// day's budget; none once even the smallest doesn't fit.
fn prize_for(roll: u32, remaining: u64) -> Option<u64> {
    let mut left = roll % 1000;
    let drawn = PRIZES
        .iter()
        .find(|(_, chance)| {
            if left < *chance {
                return true;
            }
            left -= chance;
            false
        })
        .map_or(PRIZES[0].0, |(amount, _)| *amount);
    PRIZES
        .iter()
        .rev()
        .map(|(amount, _)| *amount)
        .find(|amount| *amount <= drawn && *amount <= remaining)
}

impl Store {
    pub(crate) fn create_wheel_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS wheel_spins (
                id INTEGER PRIMARY KEY,
                account TEXT NOT NULL,
                wallet TEXT NOT NULL,
                day INTEGER NOT NULL,
                prize INTEGER NOT NULL,
                spun INTEGER NOT NULL,
                epoch INTEGER NOT NULL,
                sequence INTEGER UNIQUE,
                -- The last time the payer ran a payment for it, and how it
                -- ended: 'sent' or 'failed'.
                tried INTEGER,
                outcome TEXT,
                -- The group chat line telling the win.
                room_message INTEGER,
                -- A salted hash of the connection it was spun from (as
                -- for red envelopes); raw addresses are never kept.
                connection TEXT
             );
             CREATE TABLE IF NOT EXISTS wheel_hours (
                address TEXT NOT NULL,
                epoch INTEGER NOT NULL,
                time INTEGER NOT NULL,
                PRIMARY KEY (address, epoch)
             );
             CREATE INDEX IF NOT EXISTS wheel_spins_by_connection ON wheel_spins(connection, day);",
        )?;
        // The wheel once gave one spin a day, kept by UNIQUE (account, day)
        // and UNIQUE (wallet, day); SQLite can't drop those, so the table is
        // copied into one without them.
        let sql: String = self.db.query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'wheel_spins'",
            [],
            |r| r.get(0),
        )?;
        if sql.contains("UNIQUE (account, day)") {
            let columns = "id, account, wallet, day, prize, spun, epoch, sequence, tried, outcome, room_message, connection";
            let new = sql.replacen("wheel_spins", "wheel_spins_new", 1).replace(",\n                UNIQUE (account, day),\n                UNIQUE (wallet, day)", "");
            ensure!(!new.contains("UNIQUE (account"), "couldn't move the wheel's spins to the new table");
            self.db.execute_batch(&format!(
                "BEGIN;
                 {new};
                 INSERT INTO wheel_spins_new ({columns}) SELECT {columns} FROM wheel_spins;
                 DROP TABLE wheel_spins;
                 ALTER TABLE wheel_spins_new RENAME TO wheel_spins;
                 CREATE INDEX IF NOT EXISTS wheel_spins_by_connection ON wheel_spins(connection, day);
                 COMMIT;"
            ))?;
        }
        self.db.execute_batch(
            "CREATE INDEX IF NOT EXISTS wheel_spins_by_account ON wheel_spins(account, day);
             CREATE INDEX IF NOT EXISTS wheel_spins_by_wallet ON wheel_spins(wallet, day);",
        )?;
        Ok(())
    }

    /// Notes which wallets earned mining rewards in the checkpoints of the
    /// last day, and forgets older ones.
    pub(crate) fn track_wheel_mining(&self, mined: &Mined, at: u64) -> Result<()> {
        let since = at.saturating_sub(DAY);
        let tx = self.db.unchecked_transaction()?;
        for (epoch, time) in mined.times.iter().filter(|(_, time)| **time >= since) {
            for (address, amount) in mined.by_epoch.get(epoch).into_iter().flatten() {
                if *amount > 0 {
                    tx.execute("INSERT OR IGNORE INTO wheel_hours (address, epoch, time) VALUES (?1, ?2, ?3)", params![address, epoch, time])?;
                }
            }
        }
        tx.execute(
            "DELETE FROM wheel_hours WHERE time < ?1",
            [at.saturating_sub(2 * DAY)],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn wheel_hours(&self, wallet: &str, at: u64) -> Result<u64> {
        Ok(self.db.query_row(
            "SELECT COUNT(*) FROM wheel_hours WHERE address = ?1 AND time >= ?2",
            params![wallet, at.saturating_sub(DAY)],
            |r| r.get(0),
        )?)
    }

    fn wheel_won(&self, day: u64) -> Result<u64> {
        Ok(self.db.query_row(
            "SELECT COALESCE(SUM(prize), 0) FROM wheel_spins WHERE day = ?1",
            [day],
            |r| r.get(0),
        )?)
    }

    /// The account's spins today, oldest first.
    fn wheel_today(&self, handle: &str, day: u64) -> Result<Vec<Spin>> {
        let mut query = self.db.prepare(
            "SELECT prize, wallet, sequence FROM wheel_spins WHERE account = ?1 AND day = ?2 ORDER BY id",
        )?;
        let rows = query.query_map(params![handle, day], |r| {
            let prize: u64 = r.get(0)?;
            Ok(Spin {
                slot: slot(prize),
                orn: orn(prize),
                wallet: r.get(1)?,
                status: if r.get::<_, Option<u64>>(2)?.is_some() { "paid" } else { "paying" },
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Why this account can't spin now, if it can't, and its wallet.
    fn wheel_ready(&self, handle: &str, connection: Option<&str>, active: bool, at: u64) -> Result<String> {
        let day = at / DAY;
        ensure!(active, "the lucky wheel isn't open yet");
        let wallet = self
            .earn_wallet(handle)?
            .context("verify a wallet first, under Your account › Verified wallets")?;
        let hours = self.wheel_hours(&wallet, at)?;
        ensure!(
            hours >= HOURS,
            "mine with your verified wallet for {HOURS} hours in a day to unlock the wheel ({hours} of {HOURS} so far)"
        );
        let earned = spins_for(hours);
        // Spins are shared by the account and its wallet.
        let used: u64 = self.db.query_row(
            "SELECT COUNT(*) FROM wheel_spins WHERE day = ?1 AND (account = ?2 OR wallet = ?3)",
            params![day, handle, wallet],
            |r| r.get(0),
        )?;
        if used >= earned {
            match TIERS.iter().find(|(_, spins)| *spins > earned) {
                Some((need, _)) => bail!(
                    "you've used today's {}. Mine {} more {} for another",
                    if earned == 1 { "spin".to_string() } else { format!("{earned} spins") },
                    need - hours,
                    if need - hours == 1 { "hour" } else { "hours" }
                ),
                None => bail!("you've used all {earned} of today's spins. Come back tomorrow"),
            }
        }
        if let Some(connection) = connection {
            let shared: bool = self.db.query_row(
                "SELECT EXISTS(SELECT 1 FROM wheel_spins WHERE connection = ?1 AND day = ?2 AND account != ?3)",
                params![connection, day, handle],
                |r| r.get(0),
            )?;
            ensure!(!shared, "someone on this connection has already spun today. Come back tomorrow");
        }
        ensure!(
            DAILY_BUDGET.saturating_sub(self.wheel_won(day)?) >= PRIZES[0].0,
            "today's prizes have all been won. Come back tomorrow"
        );
        Ok(wallet)
    }

    pub(crate) fn wheel_status(&self, id: Option<i64>, connection: Option<&str>, active: bool, at: u64) -> Result<Status> {
        let day = at / DAY;
        let remaining = DAILY_BUDGET.saturating_sub(self.wheel_won(day)?);
        let mut status = Status {
            active,
            signed_in: id.is_some(),
            prizes: PRIZES
                .iter()
                .map(|(amount, chance)| Prize {
                    orn: orn(*amount),
                    chance: *chance,
                })
                .collect(),
            daily_budget: orn(DAILY_BUDGET),
            remaining: orn(remaining),
            hours: 0,
            hours_required: HOURS,
            wallet: None,
            today: None,
            spins: Vec::new(),
            tiers: TIERS.iter().map(|(hours, spins)| Tier { hours: *hours, spins: *spins }).collect(),
            spins_earned: 0,
            spins_left: 0,
            next_tier: Some(Tier { hours: TIERS[0].0, spins: TIERS[0].1 }),
            can_spin: false,
            reason: None,
            next: (day + 1) * DAY,
        };
        let Some(id) = id else { return Ok(status) };
        let handle = self.earn_handle(id)?;
        status.wallet = self.earn_wallet(&handle)?;
        if let Some(wallet) = &status.wallet {
            status.hours = self.wheel_hours(wallet, at)?.min(DAY / 3600);
        }
        status.spins_earned = spins_for(status.hours);
        status.next_tier = TIERS
            .iter()
            .find(|(need, _)| status.hours < *need)
            .map(|(hours, spins)| Tier { hours: *hours, spins: *spins });
        status.spins = self.wheel_today(&handle, day)?;
        let used: u64 = match &status.wallet {
            Some(wallet) => self.db.query_row(
                "SELECT COUNT(*) FROM wheel_spins WHERE day = ?1 AND (account = ?2 OR wallet = ?3)",
                params![day, handle, wallet],
                |r| r.get(0),
            )?,
            None => status.spins.len() as u64,
        };
        status.spins_left = status.spins_earned.saturating_sub(used);
        status.today = status.spins.last().cloned();
        match self.wheel_ready(&handle, connection, active, at) {
            Ok(_) => status.can_spin = true,
            Err(error) => status.reason = Some(error.to_string()),
        }
        Ok(status)
    }

    /// Spins the wheel for this account with a roll from 0 to 999.
    pub(crate) fn wheel_spin(
        &self,
        id: i64,
        connection: Option<&str>,
        active: bool,
        roll: u32,
        epoch: u64,
        at: u64,
    ) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        let handle = self.earn_handle(id)?;
        let wallet = self.wheel_ready(&handle, connection, active, at)?;
        let day = at / DAY;
        let Some(prize) = prize_for(roll, DAILY_BUDGET.saturating_sub(self.wheel_won(day)?)) else {
            bail!("today's prizes have all been won. Come back tomorrow");
        };
        tx.execute(
            "INSERT INTO wheel_spins (account, wallet, day, prize, spun, epoch, connection) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![handle, wallet, day, prize, at, epoch, connection],
        )?;
        let banned: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM room_bans WHERE account = ?1)",
            [id],
            |r| r.get(0),
        )?;
        if !banned {
            let spin = tx.last_insert_rowid();
            // The words are for apps that don't know the wheel yet; newer
            // ones draw it from `wheel`.
            let body = format!("🎡 I won {} ORN on the lucky wheel!", orn(prize));
            tx.execute(
                "INSERT INTO room_messages (author, body, created) VALUES (?1, ?2, ?3)",
                params![id, body, at as i64],
            )?;
            let message = tx.last_insert_rowid();
            tx.execute(
                "UPDATE wheel_spins SET room_message = ?2 WHERE id = ?1",
                params![spin, message],
            )?;
            self.bump_room_message(message)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The win a group chat line tells, if it tells one.
    pub(crate) fn room_wheel(&self, message: i64) -> Result<Option<serde_json::Value>> {
        // `turn`: which of its account's spins that day it was, from 1.
        let found: Option<(u64, u64)> = self
            .db
            .query_row(
                "SELECT s.prize, (SELECT COUNT(*) FROM wheel_spins t WHERE t.account = s.account AND t.day = s.day AND t.id <= s.id)
                 FROM wheel_spins s WHERE s.room_message = ?1",
                [message],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        Ok(found.map(|(prize, turn)| serde_json::json!({ "orn": orn(prize), "slot": slot(prize), "turn": turn })))
    }

    pub(crate) fn wheel_unpaid(&self) -> Result<Vec<Unpaid>> {
        let mut query = self.db.prepare("SELECT id, wallet, prize, epoch, tried, outcome FROM wheel_spins WHERE sequence IS NULL ORDER BY id")?;
        let rows = query.query_map([], |r| {
            Ok(Unpaid {
                id: r.get(0)?,
                wallet: r.get(1)?,
                prize: r.get(2)?,
                epoch: r.get(3)?,
                tried: r.get(4)?,
                outcome: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn wheel_sequences(&self) -> Result<std::collections::HashSet<u64>> {
        let mut query = self
            .db
            .prepare("SELECT sequence FROM wheel_spins WHERE sequence IS NOT NULL")?;
        let rows = query.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn wheel_tried(&self, id: i64, outcome: &str) -> Result<()> {
        self.db.execute(
            "UPDATE wheel_spins SET tried = ?2, outcome = ?3 WHERE id = ?1",
            params![id, now(), outcome],
        )?;
        Ok(())
    }

    pub(crate) fn wheel_paid(&self, id: i64, sequence: u64) -> Result<()> {
        self.db.execute(
            "UPDATE wheel_spins SET sequence = ?2 WHERE id = ?1 AND sequence IS NULL",
            params![id, sequence],
        )?;
        Ok(())
    }

    /// The latest spins, newest first, for the dashboard.
    fn wheel_spins(&self, limit: u64) -> Result<Vec<serde_json::Value>> {
        let mut query = self.db.prepare(
            "SELECT s.id, s.account, a.name, s.wallet, s.prize, s.spun, s.sequence, s.outcome
             FROM wheel_spins s LEFT JOIN accounts a ON a.handle = s.account ORDER BY s.id DESC LIMIT ?1",
        )?;
        let rows = query.query_map([limit], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, i64>(0)?,
                "account": r.get::<_, String>(1)?,
                "name": r.get::<_, Option<String>>(2)?,
                "wallet": r.get::<_, String>(3)?,
                "prize": r.get::<_, u64>(4)?,
                "spun": r.get::<_, u64>(5)?,
                "sequence": r.get::<_, Option<u64>>(6)?,
                "outcome": r.get::<_, Option<String>>(7)?,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

/// The wheel's wallet address, once the payer has read it.
pub static WALLET: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn active() -> bool {
    WALLET.get().is_some()
}

type Answer = Result<Response, Failure>;

/// The connection a request came from, salted and hashed as for red envelopes.
/// A salted hash of the visitor's internet address, to tell connections
/// apart without keeping the address.
pub(crate) fn connection(app: &App, headers: &HeaderMap) -> Result<Option<String>, Failure> {
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("").trim().to_string();
    let address = [header("cf-connecting-ip"), header("x-forwarded-for").split(',').next().unwrap_or("").trim().to_string()]
        .into_iter()
        .find(|a| !a.is_empty());
    Ok(match address {
        Some(address) => Some(app.store().envelope_connection(&address)?),
        None => None,
    })
}

pub(crate) async fn status(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let id = app.signed_in(&headers).ok();
    let connection = connection(&app, &headers)?;
    let status = app.store().wheel_status(id, connection.as_deref(), active(), now())?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(status)).into_response())
}

pub(crate) async fn spin(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let id = app.signed_in(&headers)?;
    let connection = connection(&app, &headers)?;
    let epoch = crate::api::network(&app, |p| p.epoch()).await?;
    let roll = u32::from_le_bytes(random::<4>().map_err(Failure::Broken)?);
    let at = now();
    let store = app.store();
    store
        .wheel_spin(id, connection.as_deref(), active(), roll, epoch, at)
        .map_err(refused)?;
    let status = store.wheel_status(Some(id), connection.as_deref(), active(), at)?;
    drop(store);
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(status)).into_response())
}

/// The latest spins and the wheel's wallet, for the dashboard.
pub(crate) async fn dashboard(app: &App) -> Result<serde_json::Value, Failure> {
    let (spins, won_today) = {
        let store = app.store();
        (store.wheel_spins(200)?, store.wheel_won(now() / DAY)?)
    };
    let wallet = WALLET.get().cloned();
    let balance = match wallet.clone() {
        Some(address) => {
            let id = crate::referrals::address_id(&address).map_err(Failure::Broken)?;
            crate::api::network(app, move |p| p.spendable(&id))
                .await
                .ok()
        }
        None => None,
    };
    Ok(serde_json::json!({
        "wallet": wallet,
        "balance": balance,
        "daily_budget": DAILY_BUDGET,
        "won_today": won_today,
        "spins": spins,
    }))
}

const RETRY_AFTER: u64 = 15 * 60;

/// Pays the prizes the way the X promo payer does: a prize is first looked
/// for on the network, a payment of exactly its amount from the wheel's
/// wallet since the spin, and only sent when none is there. A "sent" one is
/// never sent again; after a "failed" one the wallet first finishes what was
/// left waiting (`orien resume`).
fn pay_round(app: &App, payer: &crate::earn::Payer, from: &orien_ledger::AccountId) -> Result<()> {
    let unpaid = app.store().wheel_unpaid()?;
    if unpaid.is_empty() {
        return Ok(());
    }
    let network = app.payments();
    let mut used = app.store().wheel_sequences()?;
    let mut resumed = false;
    // Wallets paid in this round. The payment just sent shows on the network
    // at once, so a second spin of the same prize for the same wallet would
    // find it and take it as its own, leaving the first spin "sent" with no
    // payment and never paid again. They wait for the next round, where the
    // older spin claims that payment first.
    let mut sent_to = std::collections::HashSet::new();
    for spin in unpaid {
        if sent_to.contains(&spin.wallet) {
            continue;
        }
        let to = crate::referrals::address_id(&spin.wallet)?;
        if let Some(sequence) =
            crate::envelopes::paid(network.as_ref(), from, &to, spin.prize, spin.epoch)
                .into_iter()
                .find(|s| !used.contains(s))
        {
            app.store().wheel_paid(spin.id, sequence)?;
            used.insert(sequence);
            continue;
        }
        match spin.outcome.as_deref() {
            Some("sent") => continue,
            Some(_) if now().saturating_sub(spin.tried.unwrap_or(0)) < RETRY_AFTER => continue,
            Some(_) if !resumed => {
                payer.run(&["resume"])?;
                resumed = true;
                continue;
            }
            _ => {}
        }
        let spendable = network.spendable(from)?;
        ensure!(
            spendable >= spin.prize + network.payment_fee(spin.prize),
            "the wheel's wallet is out of ORN"
        );
        // Marked before running, so a crash part-way counts as failed and
        // goes through `resume`, never straight to a second payment.
        app.store().wheel_tried(spin.id, "failed")?;
        let amount = orn(spin.prize);
        match payer.run(&["send", "--to", &spin.wallet, "--amount", &amount]) {
            Ok(_) => {
                app.store().wheel_tried(spin.id, "sent")?;
                println!("wheel: sent {amount} ORN for spin {}", spin.id);
                sent_to.insert(spin.wallet.clone());
            }
            Err(error) => {
                eprintln!("wheel: paying spin {} failed: {error:#}", spin.id);
                return Ok(());
            }
        }
    }
    Ok(())
}

/// Opens the wheel and pays its prizes, every 30 seconds.
pub fn watch(app: Arc<App>, payer: crate::earn::Payer) {
    std::thread::spawn(move || {
        let from = loop {
            match payer
                .address()
                .and_then(|a| crate::referrals::address_id(&a))
            {
                Ok(from) => break from,
                Err(error) => eprintln!("wheel: {error:#}"),
            }
            std::thread::sleep(std::time::Duration::from_secs(60));
        };
        println!("wheel: paying prizes from {}", hex::encode(from.as_bytes()));
        let _ = WALLET.set(hex::encode(from.as_bytes()));
        loop {
            if let Err(error) = pay_round(&app, &payer, &from) {
                eprintln!("wheel: {error:#}");
            }
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const NOW: u64 = 1_796_550_000;

    fn signed_up(store: &Store, name: &str, wallet: &str) -> i64 {
        let id = store.create_account(name, name).unwrap().id;
        store
            .db
            .execute("INSERT INTO verified_wallets (account, address, amount, epoch, created, proven) VALUES (?1, ?2, 1, 1, 1, 1)", params![id, wallet])
            .unwrap();
        store.note_referral_wallet(id, wallet, 1).unwrap();
        id
    }

    /// `wallet` mined in `hours` hourly checkpoints, the last one at NOW.
    fn mined(wallet: &str, hours: u64) -> Mined {
        let mut by_epoch = BTreeMap::new();
        let mut times = BTreeMap::new();
        for hour in 0..hours {
            let epoch = 100 + hour;
            times.insert(epoch, NOW - (hours - 1 - hour) * 3600);
            by_epoch.insert(epoch, vec![(wallet.to_string(), 5)]);
        }
        Mined {
            since: 100,
            upto: 100 + hours,
            by_epoch,
            times,
            stakes: None,
        }
    }

    #[test]
    fn the_chances_add_up_and_every_roll_wins() {
        assert_eq!(PRIZES.iter().map(|(_, c)| c).sum::<u32>(), 1000);
        assert_eq!(prize_for(0, DAILY_BUDGET), Some(UNIT / 2));
        assert_eq!(prize_for(500, DAILY_BUDGET), Some(UNIT));
        assert_eq!(prize_for(999, DAILY_BUDGET), Some(50 * UNIT));
        // Near the day's end a big prize shrinks to what fits.
        assert_eq!(prize_for(999, 3 * UNIT), Some(2 * UNIT));
        assert_eq!(prize_for(999, UNIT / 4), None);
        let average: u64 = PRIZES.iter().map(|(a, c)| a * *c as u64).sum::<u64>() / 1000;
        assert_eq!(average, 1_460_000_000);
    }

    #[test]
    fn spinning_needs_three_mining_hours_in_the_last_day() {
        let store = Store::in_memory().unwrap();
        let wallet = "a".repeat(64);
        let id = signed_up(&store, "first", &wallet);
        store.track_wheel_mining(&mined(&wallet, 2), NOW).unwrap();
        let status = store.wheel_status(Some(id), None, true, NOW).unwrap();
        assert!(!status.can_spin && status.hours == 2);
        assert!(store.wheel_spin(id, None, true, 0, 1, NOW).is_err());
        store.track_wheel_mining(&mined(&wallet, 3), NOW).unwrap();
        assert!(store.wheel_status(Some(id), None, true, NOW).unwrap().can_spin);
        // A day later those hours no longer count.
        assert!(
            !store
                .wheel_status(Some(id), None, true, NOW + DAY + 3600)
                .unwrap()
                .can_spin
        );
    }

    #[test]
    fn one_spin_per_account_and_wallet_each_day() {
        let store = Store::in_memory().unwrap();
        let wallet = "b".repeat(64);
        let id = signed_up(&store, "first", &wallet);
        store.track_wheel_mining(&mined(&wallet, 5), NOW).unwrap();
        assert!(store.wheel_spin(id, None, false, 0, 1, NOW).is_err());
        store.wheel_spin(id, None, true, 600, 1, NOW).unwrap();
        let status = store.wheel_status(Some(id), None, true, NOW).unwrap();
        let today = status.today.unwrap();
        assert_eq!(
            (today.orn.as_str(), today.slot, today.status),
            ("1", 1, "paying")
        );
        assert!(store.wheel_spin(id, None, true, 0, 1, NOW).is_err());
        // The wallet passed to a second account doesn't spin again.
        // Seed a shared wallet from before the single-owner rule, then migrate.
        store.db.execute_batch("DROP TRIGGER verified_orn_insert").unwrap();
        let second = signed_up(&store, "second", &wallet);
        store.create_proof_table().unwrap();
        assert!(
            store
                .wheel_status(Some(second), None, true, NOW)
                .unwrap()
                .wallet
                .is_none()
        );
        assert!(store.wheel_spin(second, None, true, 0, 1, NOW).is_err());
        // Paid, and the next day it spins again.
        let unpaid = store.wheel_unpaid().unwrap();
        assert_eq!((unpaid.len(), unpaid[0].prize), (1, UNIT));
        store.wheel_paid(unpaid[0].id, 9).unwrap();
        assert!(store.wheel_unpaid().unwrap().is_empty());
        let tomorrow = (NOW / DAY + 1) * DAY + 60;
        store
            .track_wheel_mining(&mined(&wallet, 5), tomorrow)
            .unwrap();
        let mut later = mined(&wallet, 5);
        later.times.values_mut().for_each(|t| *t = tomorrow - 60);
        store.track_wheel_mining(&later, tomorrow).unwrap();
        // Different epochs, so new hours count.
        let mut next = BTreeMap::new();
        let mut times = BTreeMap::new();
        for epoch in 200..205 {
            next.insert(epoch, vec![(wallet.clone(), 5)]);
            times.insert(epoch, tomorrow - 60);
        }
        store
            .track_wheel_mining(
                &Mined {
                    since: 200,
                    upto: 205,
                    by_epoch: next,
                    times,
                    stakes: None,
                },
                tomorrow,
            )
            .unwrap();
        store.wheel_spin(id, None, true, 0, 2, tomorrow).unwrap();
    }

    #[test]
    fn the_wheel_stops_when_the_days_budget_is_won() {
        let store = Store::in_memory().unwrap();
        let mut last = None;
        for n in 0..13 {
            let wallet = format!("{n:x}").repeat(64);
            let id = signed_up(&store, &format!("player{n}"), &wallet);
            store.track_wheel_mining(&mined(&wallet, 3), NOW).unwrap();
            last = Some(store.wheel_spin(id, None, true, 999, 1, NOW));
        }
        // Twelve 50s use up the 600, then nothing is left.
        assert!(
            last.unwrap()
                .unwrap_err()
                .to_string()
                .contains("all been won")
        );
        assert_eq!(store.wheel_won(NOW / DAY).unwrap(), DAILY_BUDGET);
        // Every spin is told in the group chat.
        let told: i64 = store
            .db
            .query_row("SELECT COUNT(*) FROM room_messages", [], |r| r.get(0))
            .unwrap();
        assert_eq!(told, 12);
        let message: i64 = store
            .db
            .query_row("SELECT MIN(room_message) FROM wheel_spins", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(store.room_wheel(message).unwrap().unwrap()["orn"], "50");
    }

    #[test]
    fn more_hours_mined_unlock_more_spins() {
        assert_eq!([0, 2, 3, 7, 8, 13, 14, 19, 20, 24].map(spins_for), [0, 0, 1, 1, 2, 2, 3, 3, 4, 4]);
        let store = Store::in_memory().unwrap();
        let wallet = "c".repeat(64);
        let id = signed_up(&store, "first", &wallet);
        store.track_wheel_mining(&mined(&wallet, 9), NOW).unwrap();
        let status = store.wheel_status(Some(id), None, true, NOW).unwrap();
        assert_eq!((status.hours, status.spins_earned, status.spins_left), (9, 2, 2));
        assert_eq!(status.next_tier.map(|t| (t.hours, t.spins)), Some((14, 3)));
        store.wheel_spin(id, None, true, 0, 1, NOW).unwrap();
        store.wheel_spin(id, None, true, 600, 1, NOW).unwrap();
        let status = store.wheel_status(Some(id), None, true, NOW).unwrap();
        assert_eq!((status.spins.len(), status.spins_left, status.can_spin), (2, 0, false));
        assert_eq!(status.today.unwrap().orn, "1");
        assert!(status.reason.unwrap().contains("Mine 5 more hours"));
        assert!(store.wheel_spin(id, None, true, 0, 1, NOW).is_err());
        // Mining on to 20 hours unlocks the last two.
        store.track_wheel_mining(&mined(&wallet, 20), NOW).unwrap();
        store.wheel_spin(id, None, true, 0, 1, NOW).unwrap();
        store.wheel_spin(id, None, true, 0, 1, NOW).unwrap();
        let status = store.wheel_status(Some(id), None, true, NOW).unwrap();
        assert_eq!((status.spins.len(), status.spins_earned, status.next_tier.is_none()), (4, 4, true));
        assert!(status.reason.unwrap().contains("all 4"));
        // Each spin is told on its own line, numbered for the day.
        let turns: Vec<u64> = store
            .db
            .prepare("SELECT room_message FROM wheel_spins ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get::<_, i64>(0))
            .unwrap()
            .map(|m| store.room_wheel(m.unwrap()).unwrap().unwrap()["turn"].as_u64().unwrap())
            .collect();
        assert_eq!(turns, [1, 2, 3, 4]);
    }

    #[test]
    fn spins_from_the_one_a_day_wheel_move_to_the_new_table() {
        let store = Store::in_memory().unwrap();
        store
            .db
            .execute_batch(
                "DROP TABLE wheel_spins;
                 CREATE TABLE wheel_spins (
                id INTEGER PRIMARY KEY,
                account TEXT NOT NULL,
                wallet TEXT NOT NULL,
                day INTEGER NOT NULL,
                prize INTEGER NOT NULL,
                spun INTEGER NOT NULL,
                epoch INTEGER NOT NULL,
                sequence INTEGER UNIQUE,
                -- The last time the payer ran a payment for it, and how it
                -- ended: 'sent' or 'failed'.
                tried INTEGER,
                outcome TEXT,
                -- The group chat line telling the win.
                room_message INTEGER,
                -- A salted hash of the connection it was spun from (as
                -- for red envelopes); raw addresses are never kept.
                connection TEXT,
                UNIQUE (account, day),
                UNIQUE (wallet, day)
             );
                 INSERT INTO wheel_spins (account, wallet, day, prize, spun, epoch, sequence) VALUES ('old', 'w', 1, 5, 1, 1, 7);",
            )
            .unwrap();
        store.create_wheel_tables().unwrap();
        store.create_wheel_tables().unwrap();
        let (count, sequence): (i64, u64) = store
            .db
            .query_row("SELECT COUNT(*), MAX(sequence) FROM wheel_spins", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!((count, sequence), (1, 7));
        store
            .db
            .execute("INSERT INTO wheel_spins (account, wallet, day, prize, spun, epoch) VALUES ('old', 'w', 1, 5, 1, 1)", [])
            .unwrap();
    }

    #[test]
    fn one_spin_per_connection_each_day() {
        let store = Store::in_memory().unwrap();
        let (a, b) = ("d".repeat(64), "e".repeat(64));
        let first = signed_up(&store, "first", &a);
        let second = signed_up(&store, "second", &b);
        store.track_wheel_mining(&mined(&a, 3), NOW).unwrap();
        let mut both = mined(&b, 3);
        for paid in both.by_epoch.values_mut() {
            paid.push((a.clone(), 5));
        }
        store.track_wheel_mining(&both, NOW).unwrap();
        let home = store.envelope_connection("203.0.113.7").unwrap();
        store.wheel_spin(first, Some(&home), true, 0, 1, NOW).unwrap();
        let status = store.wheel_status(Some(second), Some(&home), true, NOW).unwrap();
        assert!(!status.can_spin && status.reason.unwrap().contains("connection"));
        assert!(store.wheel_spin(second, Some(&home), true, 0, 1, NOW).is_err());
        let other = store.envelope_connection("198.51.100.9").unwrap();
        store.wheel_spin(second, Some(&other), true, 0, 1, NOW).unwrap();
    }
}
