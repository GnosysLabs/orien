//! Red envelopes (红包): ORN gifts in the group chat and in direct messages.
//!
//! The sender's wallet first pays the envelope's ORN, plus a small fee
//! allowance, into the Orien Red Envelope wallet, which only this server
//! holds, and then posts the envelope with that payment's number (`from`,
//! `seq`). The card shows at once as "settling"; once the network shows the
//! payment it opens. In a direct message it is one share, for the other
//! side only.
//!
//! Each account with a verified wallet opens it once and gets a random
//! share (WeChat style: up to twice the average of what is left), paid
//! automatically as Earn 10 free ORN pays its rewards. 24 hours after it was
//! posted, whatever nobody took goes back to the paying wallet. A payment
//! no envelope was posted for goes back too, after an hour or two.
//!
//! Money only leaves by payouts kept here, one row each (a share, a refund,
//! or a stray payment sent back), and each is looked for on the network
//! before it is sent, so a restart never pays twice.

use crate::api::{Answer, App, Failure, refused};
use crate::store::{Store, now, random};
use anyhow::{Context, Result, bail, ensure};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

const UNIT: u64 = 1_000_000_000;
/// The smallest envelope.
pub const MIN_ORN: u64 = UNIT;
/// The largest envelope.
pub const MAX_ORN: u64 = 1_000_000 * UNIT;
/// The smallest share.
pub const MIN_SHARE: u64 = UNIT / 10;
/// Shares are drawn in steps of 0.01 ORN.
const STEP: u64 = UNIT / 100;
pub const MAX_SHARES: u64 = 100;
/// How long an envelope stays open.
pub const HOURS: u64 = 24;
/// A posted envelope whose payment the network never shows fails after this.
const SETTLE_FOR: u64 = 10 * 60;
/// A payment nobody posted an envelope for goes back once it is this many
/// epochs (hours) old.
const STRAY_EPOCHS: u64 = 2;
/// An envelope paid from a wallet its sender hasn't linked opens only this
/// long after its payment shows. Wallets post within seconds of paying, so
/// if someone else posted that payment first, both are known by then.
const UNLINKED_WAIT: u64 = 60;

/// The network's fee on a payment of `amount`.
fn fee(amount: u64) -> u64 {
    orien_ledger::Fees::default().on(&orien_ledger::Kind::Payment, amount)
}

/// What the wallet pays for an envelope of `orn`: the envelope and 0.1%
/// on top (rounded up), which covers every payout's network fee.
pub fn to_pay(orn: u64) -> u64 {
    orn.saturating_add(orn.div_ceil(1000))
}

/// A share for the next opening, with `left` units for `count` shares still
/// to go: random, at least `MIN_SHARE`, at most twice the average, leaving
/// at least `MIN_SHARE` for each share after it. The last takes the rest.
pub fn draw(left: u64, count: u64, roll: u64) -> u64 {
    if count <= 1 {
        return left;
    }
    let keep = (count - 1) * MIN_SHARE;
    let high = (left.saturating_mul(2) / count).min(left.saturating_sub(keep)).max(MIN_SHARE);
    let steps = (high - MIN_SHARE) / STEP;
    MIN_SHARE + (roll % (steps + 1)) * STEP
}

/// A group chat share needs a wallet verified this long before the envelope.
const VERIFIED_BEFORE: u64 = 3 * 24 * 3600;
/// What the hidden rules say when they refuse, so nobody learns which one.
const CANT: &str = "This red envelope can't be opened";

/// What the server learned about an opening outside the database.
#[derive(Debug, Default, Clone)]
pub(crate) struct Guard {
    /// The salted hash of the connection it came from.
    pub connection: Option<String>,
}

/// The line older wallets show in place of the card.
fn fallback(sender: &str) -> String {
    format!("🧧 {sender} sent a red envelope! Update Orien Wallet to open it.")
}

/// An envelope as kept.
#[derive(Debug, Clone)]
pub(crate) struct Envelope {
    pub id: i64,
    pub sender: i64,
    pub conversation: Option<i64>,
    pub recipient: Option<i64>,
    pub payer: String,
    pub seq: u64,
    pub total: u64,
    pub shares: u64,
    pub pay: u64,
    pub created: u64,
    pub epoch: u64,
    pub status: String,
    pub expires: u64,
    pub room_message: Option<i64>,
}

/// A payout still to make.
#[derive(Debug, Clone)]
pub(crate) struct Payout {
    pub id: i64,
    pub wallet: String,
    pub amount: u64,
    pub epoch: u64,
    pub tried: Option<u64>,
    pub outcome: Option<String>,
}

const COLUMNS: &str = "id, sender, conversation, recipient, payer, seq, total, shares, pay, created, epoch, status, expires, room_message";

fn envelope_row(r: &rusqlite::Row) -> rusqlite::Result<Envelope> {
    Ok(Envelope {
        id: r.get(0)?,
        sender: r.get(1)?,
        conversation: r.get(2)?,
        recipient: r.get(3)?,
        payer: r.get(4)?,
        seq: r.get::<_, i64>(5)? as u64,
        total: r.get::<_, i64>(6)? as u64,
        shares: r.get::<_, i64>(7)? as u64,
        pay: r.get::<_, i64>(8)? as u64,
        created: r.get::<_, i64>(9)? as u64,
        epoch: r.get::<_, i64>(10)? as u64,
        status: r.get(11)?,
        expires: r.get::<_, i64>(12)? as u64,
        room_message: r.get(13)?,
    })
}

/// Where an envelope goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum To {
    Room,
    Conversation(i64),
}

impl Store {
    pub(crate) fn create_envelope_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS envelopes (
                 id INTEGER PRIMARY KEY,
                 sender INTEGER NOT NULL REFERENCES accounts(id),
                 -- A direct conversation, and its other side; both null in the group chat.
                 conversation INTEGER,
                 recipient INTEGER,
                 -- The payment: the paying wallet and its number.
                 payer TEXT NOT NULL,
                 seq INTEGER NOT NULL,
                 total INTEGER NOT NULL,
                 shares INTEGER NOT NULL,
                 -- What the payment must be: the total and the fee allowance.
                 pay INTEGER NOT NULL,
                 created INTEGER NOT NULL,
                 -- The network's epoch when it was posted.
                 epoch INTEGER NOT NULL,
                 -- settling, open, done (every share taken), expired or failed.
                 status TEXT NOT NULL DEFAULT 'settling',
                 expires INTEGER NOT NULL,
                 room_message INTEGER,
                 dm_message INTEGER,
                 UNIQUE (payer, seq)
             );
             CREATE INDEX IF NOT EXISTS envelopes_by_status ON envelopes(status);
             CREATE INDEX IF NOT EXISTS envelopes_by_room_message ON envelopes(room_message);
             CREATE INDEX IF NOT EXISTS envelopes_by_dm_message ON envelopes(dm_message);
             -- Everything paid out of the envelope wallet: shares, refunds,
             -- and payments nobody posted an envelope for, sent back.
             CREATE TABLE IF NOT EXISTS envelope_payouts (
                 id INTEGER PRIMARY KEY,
                 envelope INTEGER REFERENCES envelopes(id),
                 kind TEXT NOT NULL,
                 account INTEGER,
                 wallet TEXT NOT NULL,
                 amount INTEGER NOT NULL,
                 at INTEGER NOT NULL,
                 epoch INTEGER NOT NULL,
                 tried INTEGER,
                 outcome TEXT,
                 sequence INTEGER UNIQUE,
                 stray_from TEXT,
                 stray_seq INTEGER,
                 UNIQUE (envelope, account),
                 UNIQUE (stray_from, stray_seq)
             );
             CREATE UNIQUE INDEX IF NOT EXISTS envelope_refund_once ON envelope_payouts(envelope) WHERE kind = 'refund';
             -- The salt for connection hashes; raw addresses are never kept.
             CREATE TABLE IF NOT EXISTS envelope_salt (salt TEXT NOT NULL);",
        )?;
        let has: bool = self.db.query_row(
            "SELECT COUNT(*) > 0 FROM pragma_table_info('envelope_payouts') WHERE name = 'connection'",
            [],
            |r| r.get(0),
        )?;
        if !has {
            // A salted hash of the connection a share was opened from.
            self.db.execute_batch(
                "ALTER TABLE envelope_payouts ADD COLUMN connection TEXT;
                 CREATE INDEX IF NOT EXISTS envelope_payouts_by_connection ON envelope_payouts(envelope, connection);",
            )?;
        }
        let skinned: bool =
            self.db.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('envelopes') WHERE name = 'skin'", [], |r| r.get(0))?;
        if !skinned {
            // The shop skin the sender wore when they sent it: it keeps it.
            self.db.execute("ALTER TABLE envelopes ADD COLUMN skin TEXT", [])?;
        }
        let seen: bool = self.db.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('envelopes') WHERE name = 'seen'", [], |r| r.get(0))?;
        if !seen {
            // When the network first showed the payment of one still settling.
            self.db.execute("ALTER TABLE envelopes ADD COLUMN seen INTEGER", [])?;
        }
        let salted: bool = self.db.query_row("SELECT COUNT(*) > 0 FROM envelope_salt", [], |r| r.get(0))?;
        if !salted {
            self.db.execute("INSERT INTO envelope_salt (salt) VALUES (?1)", [hex::encode(random::<16>()?)])?;
        }
        Ok(())
    }

    pub(crate) fn envelope(&self, id: i64) -> Result<Option<Envelope>> {
        Ok(self.db.query_row(&format!("SELECT {COLUMNS} FROM envelopes WHERE id = ?1"), [id], envelope_row).optional()?)
    }

    fn envelopes_in(&self, status: &str) -> Result<Vec<Envelope>> {
        let mut statement = self.db.prepare(&format!("SELECT {COLUMNS} FROM envelopes WHERE status = ?1 ORDER BY id"))?;
        Ok(statement.query_map([status], envelope_row)?.collect::<rusqlite::Result<_>>()?)
    }

    /// The account that has linked the wallet `address`, if any.
    fn envelope_payer_owner(&self, address: &str) -> Result<Option<i64>> {
        Ok(self
            .db
            .query_row("SELECT account FROM verified_wallets WHERE address = ?1 AND proven IS NOT NULL", [address], |r| r.get(0))
            .optional()?)
    }

    /// Whether a settling envelope whose payment the network shows may open
    /// at `at`. One paid from its sender's own linked wallet at once; one
    /// from a wallet nobody linked after `UNLINKED_WAIT`; one from a wallet
    /// someone else has linked never: it fails, and the payment goes back.
    fn envelope_may_settle(&self, envelope: &Envelope, at: u64) -> Result<bool> {
        match self.envelope_payer_owner(&envelope.payer)? {
            Some(owner) if owner == envelope.sender => return Ok(true),
            Some(_) => {
                self.envelope_fail(envelope)?;
                return Ok(false);
            }
            None => {}
        }
        self.db.execute("UPDATE envelopes SET seen = COALESCE(seen, ?2) WHERE id = ?1", params![envelope.id, at as i64])?;
        let seen: i64 = self.db.query_row("SELECT seen FROM envelopes WHERE id = ?1", [envelope.id], |r| r.get(0))?;
        Ok(at >= seen as u64 + UNLINKED_WAIT)
    }

    /// Fails a settling envelope. Its payment goes back as a stray one.
    fn envelope_fail(&self, envelope: &Envelope) -> Result<()> {
        self.db.execute("UPDATE envelopes SET status = 'failed' WHERE id = ?1 AND status = 'settling'", [envelope.id])?;
        self.envelope_changed(envelope)
    }

    /// Posts an envelope paid by `from`'s payment `seq`: its card goes in
    /// the chat at once, settling. Posting the same payment again gives the
    /// same envelope. Two accounts posting the same payment, with the wallet
    /// not linked to the first, both get nothing and it goes back: nobody
    /// can take someone's payment by posting it before them.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn envelope_post(&self, sender: i64, to: To, from: &str, seq: u64, orn: u64, shares: u64, epoch: u64, at: u64) -> Result<i64> {
        let from = crate::store::orien_address(from)?;
        let owner = self.envelope_payer_owner(&from)?;
        let posted = self
            .db
            .query_row(&format!("SELECT {COLUMNS} FROM envelopes WHERE payer = ?1 AND seq = ?2"), params![from, seq as i64], envelope_row)
            .optional()?;
        if let Some(posted) = &posted {
            if posted.sender == sender {
                return Ok(posted.id);
            }
            ensure!(
                posted.status == "settling" && owner.is_none_or(|o| o == sender),
                "That payment is already used for another red envelope"
            );
        }
        let returned: bool = self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM envelope_payouts WHERE stray_from = ?1 AND stray_seq = ?2)",
            params![from, seq as i64],
            |r| r.get(0),
        )?;
        ensure!(!returned, "That payment was already sent back to your wallet");
        // Someone else's verified wallet: not theirs to spend.
        ensure!(owner.is_none_or(|o| o == sender), "That payment came from someone else's wallet");
        ensure!(orn >= MIN_ORN, "A red envelope needs at least 1 ORN");
        ensure!(orn <= MAX_ORN, "A red envelope holds at most 1,000,000 ORN");
        ensure!((1..=MAX_SHARES).contains(&shares), "A red envelope has 1 to {MAX_SHARES} shares");
        ensure!(orn >= shares * MIN_SHARE, "Every share needs at least 0.1 ORN");
        let recipient = match to {
            To::Room => {
                self.may_talk(sender)?;
                None
            }
            To::Conversation(conversation) => {
                ensure!(shares == 1, "A red envelope in a direct message has one share");
                self.may_send(conversation, sender)?;
                let (buyer, seller) = self.sides(conversation, sender)?;
                Some(if buyer == sender { seller } else { buyer })
            }
        };
        // Only someone who could have posted it themselves gets this far.
        if let Some(posted) = posted {
            self.envelope_fail(&posted)?;
            bail!("That payment was already used by someone else, so it goes back to the wallet it came from");
        }
        let name: String = self.db.query_row("SELECT name FROM accounts WHERE id = ?1", [sender], |r| r.get(0))?;
        let body = fallback(&name);
        // The envelope keeps the skin worn now, whatever is worn later.
        let skin: Option<String> = self
            .db
            .query_row("SELECT item FROM shop_worn WHERE account = ?1 AND slot = 'envelope'", [sender], |r| r.get(0))
            .optional()?
            .filter(|id: &String| crate::shop::find(id).is_some_and(|item| item.slot == "envelope"));
        let conversation = match to {
            To::Conversation(c) => Some(c),
            To::Room => None,
        };
        self.db.execute("BEGIN IMMEDIATE", [])?;
        let done = (|| -> Result<i64> {
            self.db.execute(
                "INSERT INTO envelopes (sender, conversation, recipient, payer, seq, total, shares, pay, created, epoch, expires, skin)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    sender,
                    conversation,
                    recipient,
                    from,
                    seq as i64,
                    orn as i64,
                    shares as i64,
                    to_pay(orn) as i64,
                    at as i64,
                    epoch as i64,
                    (at + HOURS * 3600) as i64,
                    skin
                ],
            )?;
            let id = self.db.last_insert_rowid();
            match conversation {
                None => {
                    self.db.execute("INSERT INTO room_messages (author, body, created) VALUES (?1, ?2, ?3)", params![sender, body, at as i64])?;
                    let message = self.db.last_insert_rowid();
                    self.db.execute("UPDATE envelopes SET room_message = ?2 WHERE id = ?1", params![id, message])?;
                    self.bump_room_message(message)?;
                }
                Some(conversation) => {
                    let message = self.post_envelope_message(conversation, sender, &body, orn)?;
                    self.db.execute("UPDATE envelopes SET dm_message = ?2 WHERE id = ?1", params![id, message])?;
                }
            }
            Ok(id)
        })();
        match done {
            Ok(id) => {
                self.db.execute("COMMIT", [])?;
                Ok(id)
            }
            Err(error) => {
                self.db.execute("ROLLBACK", [])?;
                Err(error)
            }
        }
    }

    fn envelope_changed(&self, envelope: &Envelope) -> Result<()> {
        if let Some(message) = envelope.room_message {
            self.bump_room_message(message)?;
        }
        Ok(())
    }

    /// The network shows `amount` paid for a settling envelope: open it,
    /// or, paid short, fail it and send the payment back.
    pub(crate) fn envelope_settled(&self, id: i64, amount: u64, epoch: u64, at: u64) -> Result<bool> {
        let envelope = self.envelope(id)?.context("no such envelope")?;
        ensure!(envelope.status == "settling", "envelope {id} isn't settling");
        // Never for more than was paid, whatever was asked for.
        let open = envelope.total <= MAX_ORN && amount >= envelope.pay.max(to_pay(envelope.total));
        if open {
            self.db.execute("UPDATE envelopes SET status = 'open' WHERE id = ?1", [id])?;
        } else {
            self.db.execute("UPDATE envelopes SET status = 'failed' WHERE id = ?1", [id])?;
            let back = amount.saturating_sub(fee(amount));
            self.db.execute(
                "INSERT INTO envelope_payouts (envelope, kind, wallet, amount, at, epoch, outcome) VALUES (?1, 'refund', ?2, ?3, ?4, ?5, ?6)",
                params![id, envelope.payer, back as i64, at as i64, epoch as i64, if back > 0 { None } else { Some("none") }],
            )?;
        }
        self.envelope_changed(&envelope)?;
        Ok(open)
    }

    /// `account` opens an envelope: their share, or none if all are taken
    /// or it has expired. Opening again gives the same share.
    /// `wallet`, if it is one of the account's verified wallets, is where the
    /// share goes; otherwise its payout wallet. Gives the share and where it went.
    ///
    /// In the group chat a share also needs: a wallet verified at least 3
    /// days before the envelope was sent; a message sent in the chat before
    /// it (not said to the person); and no other share of it from the same
    /// connection. The last two refuse with the same plain words.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn envelope_open(
        &self,
        id: i64,
        account: i64,
        wallet: Option<&str>,
        guard: &Guard,
        epoch: u64,
        at: u64,
        roll: u64,
    ) -> Result<Option<(u64, String)>> {
        if let Some((found, to)) = self
            .db
            .query_row(
                "SELECT amount, wallet FROM envelope_payouts WHERE envelope = ?1 AND account = ?2 AND kind = 'grab'",
                params![id, account],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?
        {
            return Ok(Some((found as u64, to)));
        }
        let envelope = self.envelope(id)?.context("There is no such red envelope")?;
        ensure!(envelope.sender != account, "You can't open your own red envelope");
        if let Some(recipient) = envelope.recipient {
            ensure!(recipient == account, "This red envelope is for someone else");
        }
        ensure!(!self.is_suspended(account)?, "This account is suspended");
        ensure!(envelope.total <= MAX_ORN, CANT);
        match envelope.status.as_str() {
            "open" if at < envelope.expires => {}
            "open" | "done" | "expired" => return Ok(None),
            "settling" => bail!("This red envelope is still arriving; try again in a moment"),
            _ => bail!("This red envelope didn't arrive"),
        }
        // The wallets it may be paid to: any verified one in a direct
        // message; in the group chat, only those verified 3 days before it.
        let before = if envelope.conversation.is_none() { envelope.created.saturating_sub(VERIFIED_BEFORE) } else { u64::MAX };
        let eligible: Vec<String> = {
            let mut s = self.db.prepare(
                "SELECT v.address FROM verified_wallets v JOIN accounts a ON a.id = v.account
                 WHERE v.account = ?1 AND v.proven IS NOT NULL AND v.proven <= ?2
                 ORDER BY v.address IS NOT a.payout, v.proven",
            )?;
            s.query_map(params![account, before.min(i64::MAX as u64) as i64], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
        };
        if eligible.is_empty() {
            ensure!(!self.verified_wallets(account)?.is_empty(), "Link one of your wallets to open red envelopes");
            bail!("Only wallets verified at least 3 days before this red envelope was sent can open it");
        }
        let chosen = wallet.map(|w| w.trim().to_lowercase()).filter(|w| eligible.contains(w));
        let wallet = chosen.unwrap_or_else(|| eligible[0].clone());
        if envelope.conversation.is_none() {
            let talked: bool = self.db.query_row(
                "SELECT EXISTS (SELECT 1 FROM room_messages m WHERE m.author = ?1 AND m.created < ?2
                     AND NOT EXISTS (SELECT 1 FROM envelopes e WHERE e.room_message = m.id))",
                params![account, envelope.created as i64],
                |r| r.get(0),
            )?;
            let shared = match &guard.connection {
                Some(connection) => self.db.query_row(
                    "SELECT EXISTS (SELECT 1 FROM envelope_payouts WHERE envelope = ?1 AND kind = 'grab' AND connection = ?2)",
                    params![id, connection],
                    |r| r.get(0),
                )?,
                None => false,
            };
            ensure!(talked && !shared, CANT);
        }
        self.db.execute("BEGIN IMMEDIATE", [])?;
        let done = (|| -> Result<u64> {
            let (count, taken): (i64, i64) = self.db.query_row(
                "SELECT COUNT(*), COALESCE(SUM(amount), 0) FROM envelope_payouts WHERE envelope = ?1 AND kind = 'grab'",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let (count, taken) = (count as u64, taken as u64);
            if count >= envelope.shares {
                return Ok(0);
            }
            let amount = draw(envelope.total.saturating_sub(taken), envelope.shares - count, roll);
            self.db.execute(
                "INSERT INTO envelope_payouts (envelope, kind, account, wallet, amount, at, epoch, connection) VALUES (?1, 'grab', ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, account, wallet, amount as i64, at as i64, epoch as i64, guard.connection],
            )?;
            if count + 1 == envelope.shares {
                self.db.execute("UPDATE envelopes SET status = 'done' WHERE id = ?1", [id])?;
            }
            self.envelope_changed(&envelope)?;
            Ok(amount)
        })();
        match done {
            Ok(amount) => {
                self.db.execute("COMMIT", [])?;
                Ok((amount > 0).then_some((amount, wallet)))
            }
            Err(error) => {
                self.db.execute("ROLLBACK", [])?;
                Err(error)
            }
        }
    }

    /// Fails envelopes whose payment never showed, and ends envelopes
    /// whose day is over, sending back what nobody took (and the fee
    /// allowance not spent).
    pub(crate) fn envelope_tidy(&self, epoch: u64, at: u64) -> Result<()> {
        for envelope in self.envelopes_in("settling")? {
            let seen: bool = self.db.query_row("SELECT seen IS NOT NULL FROM envelopes WHERE id = ?1", [envelope.id], |r| r.get(0))?;
            if !seen && at >= envelope.created + SETTLE_FOR {
                self.envelope_fail(&envelope)?;
            }
        }
        let mut statement = self.db.prepare(&format!(
            "SELECT {COLUMNS} FROM envelopes e WHERE status IN ('open', 'done') AND expires <= ?1
               AND NOT EXISTS (SELECT 1 FROM envelope_payouts p WHERE p.envelope = e.id AND p.kind = 'refund')"
        ))?;
        let ended: Vec<Envelope> = statement.query_map([at as i64], envelope_row)?.collect::<rusqlite::Result<_>>()?;
        for envelope in ended {
            let grabs: Vec<u64> = {
                let mut s = self.db.prepare("SELECT amount FROM envelope_payouts WHERE envelope = ?1 AND kind = 'grab'")?;
                s.query_map([envelope.id], |r| Ok(r.get::<_, i64>(0)? as u64))?.collect::<rusqlite::Result<_>>()?
            };
            let spent: u64 = grabs.iter().fold(0, |sum: u64, g| sum.saturating_add(*g).saturating_add(fee(*g)));
            let rest = envelope.pay.saturating_sub(spent);
            let back = rest.saturating_sub(fee(rest));
            if envelope.status == "open" {
                self.db.execute("UPDATE envelopes SET status = 'expired' WHERE id = ?1", [envelope.id])?;
                self.envelope_changed(&envelope)?;
            }
            // Under 0.001 ORN isn't worth a payment; marked so it isn't looked at again.
            let worth = back >= UNIT / 1000;
            self.db.execute(
                "INSERT OR IGNORE INTO envelope_payouts (envelope, kind, wallet, amount, at, epoch, outcome) VALUES (?1, 'refund', ?2, ?3, ?4, ?5, ?6)",
                params![envelope.id, envelope.payer, if worth { back as i64 } else { 0 }, at as i64, epoch as i64, if worth { None } else { Some("none") }],
            )?;
        }
        Ok(())
    }

    /// A payment into the envelope wallet that no envelope took: sent back,
    /// less its fee. (A failed envelope's payment that arrived late counts.)
    pub(crate) fn envelope_stray(&self, from: &str, seq: u64, amount: u64, epoch: u64, at: u64) -> Result<bool> {
        let known: bool = self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM envelopes e WHERE payer = ?1 AND seq = ?2 AND (status != 'failed'
                     OR EXISTS (SELECT 1 FROM envelope_payouts p WHERE p.envelope = e.id AND p.kind = 'refund')))
                 OR EXISTS (SELECT 1 FROM envelope_payouts WHERE stray_from = ?1 AND stray_seq = ?2)",
            params![from, seq as i64],
            |r| r.get(0),
        )?;
        let back = amount.saturating_sub(fee(amount));
        if known || back == 0 {
            return Ok(false);
        }
        self.db.execute(
            "INSERT INTO envelope_payouts (kind, wallet, amount, at, epoch, stray_from, stray_seq) VALUES ('stray', ?1, ?2, ?3, ?4, ?1, ?5)",
            params![from, back as i64, at as i64, epoch as i64, seq as i64],
        )?;
        Ok(true)
    }

    pub(crate) fn envelope_unpaid(&self) -> Result<Vec<Payout>> {
        let mut statement = self.db.prepare(
            "SELECT id, wallet, amount, epoch, tried, outcome FROM envelope_payouts
             WHERE sequence IS NULL AND amount > 0 AND (outcome IS NULL OR outcome != 'none') ORDER BY id",
        )?;
        Ok(statement
            .query_map([], |r| {
                Ok(Payout {
                    id: r.get(0)?,
                    wallet: r.get(1)?,
                    amount: r.get::<_, i64>(2)? as u64,
                    epoch: r.get::<_, i64>(3)? as u64,
                    tried: r.get::<_, Option<i64>>(4)?.map(|t| t as u64),
                    outcome: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    fn envelope_used(&self) -> Result<std::collections::HashSet<u64>> {
        let mut statement = self.db.prepare("SELECT sequence FROM envelope_payouts WHERE sequence IS NOT NULL")?;
        Ok(statement.query_map([], |r| Ok(r.get::<_, i64>(0)? as u64))?.collect::<rusqlite::Result<_>>()?)
    }

    /// The first epoch any payment of `amount` to `wallet` was owed from.
    fn envelope_since(&self, wallet: &str, amount: u64) -> Result<Option<u64>> {
        Ok(self
            .db
            .query_row("SELECT MIN(epoch) FROM envelope_payouts WHERE wallet = ?1 AND amount = ?2", params![wallet, amount as i64], |r| r.get::<_, Option<i64>>(0))?
            .map(|e| e as u64))
    }

    fn envelope_tried(&self, id: i64, outcome: &str) -> Result<()> {
        self.db.execute("UPDATE envelope_payouts SET tried = ?2, outcome = ?3 WHERE id = ?1", params![id, now() as i64, outcome])?;
        Ok(())
    }

    /// Shares count toward the wallet's daily ceiling. Refunds and strays
    /// are people's own money going back, and don't.
    fn envelope_a_day(&self, id: i64) -> Result<Option<u64>> {
        let share: bool = self.db.query_row("SELECT kind = 'grab' FROM envelope_payouts WHERE id = ?1", [id], |r| r.get(0))?;
        Ok(share.then_some(crate::earn::ENVELOPES_A_DAY))
    }

    fn envelope_payout_done(&self, id: i64, sequence: u64) -> Result<()> {
        self.db.execute("UPDATE envelope_payouts SET sequence = ?2 WHERE id = ?1", params![id, sequence as i64])?;
        Ok(())
    }

    /// An envelope's card as `viewer` sees it.
    pub(crate) fn envelope_card(&self, id: i64, viewer: i64) -> Result<Option<Value>> {
        let Some(envelope) = self.envelope(id)? else { return Ok(None) };
        let (name, picture): (String, Option<String>) =
            self.db.query_row("SELECT name, picture FROM accounts WHERE id = ?1", [envelope.sender], |r| Ok((r.get(0)?, r.get(1)?)))?;
        // A skin the shop no longer sells draws as the plain red envelope.
        let skin: Option<String> = self
            .db
            .query_row("SELECT skin FROM envelopes WHERE id = ?1", [id], |r| r.get::<_, Option<String>>(0))?
            .filter(|id: &String| crate::shop::find(id).is_some_and(|item| item.slot == "envelope"));
        let mut statement = self.db.prepare_cached(
            "SELECT p.account, a.name, a.picture, p.amount, p.at
             FROM envelope_payouts p JOIN accounts a ON a.id = p.account
             WHERE p.envelope = ?1 AND p.kind = 'grab' ORDER BY p.id",
        )?;
        type Claim = (i64, String, Option<String>, u64, u64);
        let claims: Vec<Claim> = statement
            .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? as u64, r.get::<_, i64>(4)? as u64)))?
            .collect::<rusqlite::Result<_>>()?;
        // A day on, an open one is over even before the watcher marks it.
        let status = if envelope.status == "open" && now() >= envelope.expires { "expired" } else { envelope.status.as_str() };
        let ended = matches!(status, "done" | "expired");
        // The luckiest: the biggest share, the earliest on a tie, once it's all decided.
        let luckiest = if ended && claims.len() > 1 {
            claims.iter().enumerate().max_by(|a, b| a.1.3.cmp(&b.1.3).then(b.0.cmp(&a.0))).map(|(i, _)| i)
        } else {
            None
        };
        let taken: u64 = claims.iter().map(|c| c.3).sum();
        let mine = claims.iter().find(|c| c.0 == viewer).map(|c| c.3);
        let count = claims.len() as u64;
        let claims: Vec<Value> = claims
            .iter()
            .enumerate()
            .map(|(i, c)| json!({ "id": c.0, "name": c.1, "picture": c.2, "orn": c.3, "at": c.4, "luckiest": luckiest == Some(i) }))
            .collect();
        let mut card = json!({
            "id": envelope.id,
            "sender": { "id": envelope.sender, "name": name, "picture": picture },
            "orn": envelope.total,
            "shares": envelope.shares,
            "left": envelope.shares.saturating_sub(count),
            "left_orn": envelope.total.saturating_sub(taken),
            "state": status,
            "expires": envelope.expires,
            "mine": mine,
            "yours": viewer == envelope.sender,
            "claims": claims,
            // The shop skin it was sent in, or null for the plain red one.
            "skin": skin,
        });
        // What the sender and each taker wear, for their frames and names.
        self.dress(&mut card["sender"])?;
        self.dress(&mut card["claims"])?;
        Ok(Some(card))
    }

    /// The card a group chat message carries, if it is an envelope.
    pub(crate) fn room_envelope(&self, message: i64, viewer: i64) -> Result<Option<Value>> {
        let id: Option<i64> = self.db.query_row("SELECT id FROM envelopes WHERE room_message = ?1", [message], |r| r.get(0)).optional()?;
        match id {
            Some(id) => self.envelope_card(id, viewer),
            None => Ok(None),
        }
    }

    /// The card a direct message carries, if it is an envelope.
    pub(crate) fn dm_envelope(&self, message: i64, viewer: i64) -> Result<Option<Value>> {
        let id: Option<i64> = self.db.query_row("SELECT id FROM envelopes WHERE dm_message = ?1", [message], |r| r.get(0)).optional()?;
        match id {
            Some(id) => self.envelope_card(id, viewer),
            None => Ok(None),
        }
    }

    /// Group chat envelopes `viewer` can open now, newest first.
    pub(crate) fn room_envelopes_open(&self, viewer: i64, at: u64) -> Result<Vec<Value>> {
        let mut statement = self.db.prepare(
            "SELECT e.id FROM envelopes e JOIN room_messages m ON m.id = e.room_message
             WHERE e.status = 'open' AND e.expires > ?2 AND e.sender != ?1 AND m.removed = 0
               AND EXISTS (SELECT 1 FROM verified_wallets v WHERE v.account = ?1 AND v.proven IS NOT NULL AND v.proven <= e.created - 259200)
               AND EXISTS (SELECT 1 FROM room_messages t WHERE t.author = ?1 AND t.created < e.created
                           AND NOT EXISTS (SELECT 1 FROM envelopes x WHERE x.room_message = t.id))
               AND NOT EXISTS (SELECT 1 FROM envelope_payouts p WHERE p.envelope = e.id AND p.kind = 'grab' AND p.account = ?1)
             ORDER BY e.id DESC LIMIT 20",
        )?;
        let ids: Vec<i64> = statement.query_map(params![viewer, at as i64], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let mut cards = Vec::new();
        for id in ids {
            if let Some(card) = self.envelope_card(id, viewer)?
                && card["left"].as_u64().unwrap_or(0) > 0
            {
                cards.push(card);
            }
        }
        Ok(cards)
    }

    /// A connection's address, salted and hashed.
    pub(crate) fn envelope_connection(&self, address: &str) -> Result<String> {
        let salt: String = self.db.query_row("SELECT salt FROM envelope_salt LIMIT 1", [], |r| r.get(0))?;
        Ok(blake3::hash(format!("{salt}:{address}").as_bytes()).to_hex().to_string())
    }

    /// Whether `viewer` may see an envelope.
    fn may_see_envelope(&self, envelope: &Envelope, viewer: i64) -> bool {
        envelope.conversation.is_none() || viewer == envelope.sender || Some(viewer) == envelope.recipient
    }

    /// Envelopes and payouts, for the founder's dashboard.
    #[allow(dead_code)]
    pub(crate) fn envelope_summary(&self) -> Result<Value> {
        let mut statement = self.db.prepare(
            "SELECT e.id, a.name, e.total, e.shares, e.status, e.created, e.conversation IS NOT NULL,
                    (SELECT COUNT(*) FROM envelope_payouts p WHERE p.envelope = e.id AND p.kind = 'grab')
             FROM envelopes e JOIN accounts a ON a.id = e.sender ORDER BY e.id DESC LIMIT 200",
        )?;
        let envelopes: Vec<Value> = statement
            .query_map([], |r| {
                Ok(json!({
                    "id": r.get::<_, i64>(0)?, "sender": r.get::<_, String>(1)?, "orn": r.get::<_, i64>(2)?,
                    "shares": r.get::<_, i64>(3)?, "state": r.get::<_, String>(4)?, "created": r.get::<_, i64>(5)?,
                    "direct": r.get::<_, bool>(6)?, "claimed": r.get::<_, i64>(7)?,
                }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let waiting: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM envelope_payouts WHERE sequence IS NULL AND amount > 0 AND (outcome IS NULL OR outcome != 'none')",
            [],
            |r| r.get(0),
        )?;
        Ok(json!({ "envelopes": envelopes, "payouts_waiting": waiting }))
    }
}

/// The Orien Red Envelope wallet's address, once the payer has read it.
pub static WALLET: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn roll() -> Result<u64> {
    Ok(u64::from_le_bytes(random::<8>()?))
}

fn private(view: Value) -> axum::response::Response {
    ([(header::CACHE_CONTROL, "private, no-store")], Json(view)).into_response()
}

async fn config() -> Answer {
    Ok((
        [(header::CACHE_CONTROL, "public, max-age=60")],
        Json(json!({
            "address": WALLET.get(),
            "min_orn": MIN_ORN,
            "min_share": MIN_SHARE,
            "max_shares": MAX_SHARES,
            "hours": HOURS,
            // The wallet pays orn + ceil(orn × allowance_per_mille / 1000).
            "allowance_per_mille": 1,
        })),
    )
        .into_response())
}

#[derive(Deserialize)]
struct Posted {
    from: String,
    seq: u64,
    orn: u64,
    #[serde(default = "one")]
    shares: u64,
}

fn one() -> u64 {
    1
}

fn ready() -> Result<(), Failure> {
    match WALLET.get() {
        Some(_) => Ok(()),
        None => Err(Failure::Unavailable("Red envelopes aren't available right now; try again in a minute".into())),
    }
}

async fn post_room(State(app): State<Arc<App>>, headers: HeaderMap, Json(posted): Json<Posted>) -> Answer {
    let sender = app.signed_in(&headers)?;
    ready()?;
    let epoch = crate::api::network(&app, |p| p.epoch()).await?;
    let store = app.store();
    let id = store.envelope_post(sender, To::Room, &posted.from, posted.seq, posted.orn, posted.shares, epoch, now()).map_err(refused)?;
    let envelope = store.envelope(id)?.ok_or(Failure::NotFound)?;
    let message = envelope.room_message.context("That payment is already used for a direct message").map_err(refused)?;
    let row = store.room_rows(Some(sender), false, "m.id = ?1", "ASC", message, 1)?.into_iter().next().ok_or(Failure::NotFound)?;
    Ok(private(row))
}

async fn post_direct(State(app): State<Arc<App>>, headers: HeaderMap, Path(conversation): Path<i64>, Json(posted): Json<Posted>) -> Answer {
    let sender = app.signed_in(&headers)?;
    ready()?;
    let epoch = crate::api::network(&app, |p| p.epoch()).await?;
    let store = app.store();
    let id = store
        .envelope_post(sender, To::Conversation(conversation), &posted.from, posted.seq, posted.orn, 1, epoch, now())
        .map_err(refused)?;
    let found: Option<i64> = store.db.query_row("SELECT dm_message FROM envelopes WHERE id = ?1", [id], |r| r.get(0)).map_err(anyhow::Error::from)?;
    let found = found.context("That payment is already used in the group chat").map_err(refused)?;
    let (_, messages) = store.peek(conversation, sender).map_err(refused)?;
    let message = messages.into_iter().find(|m| m.id == found).ok_or(Failure::NotFound)?;
    Ok(private(json!({ "conversation": conversation, "message": message })))
}

async fn room_open(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let envelopes = match app.signed_in(&headers) {
        Ok(viewer) => app.store().room_envelopes_open(viewer, now())?,
        Err(_) => Vec::new(),
    };
    Ok(private(json!({ "envelopes": envelopes })))
}

#[derive(Deserialize, Default)]
struct Opening {
    wallet: Option<String>,
}

async fn open(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, body: Option<Json<Opening>>) -> Answer {
    let opening = body.map(|Json(o)| o).unwrap_or_default();
    let account = app.signed_in(&headers)?;
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("").trim().to_string();
    let address = [header("cf-connecting-ip"), header("x-forwarded-for").split(',').next().unwrap_or("").trim().to_string()]
        .into_iter()
        .find(|a| !a.is_empty());
    let connection = match address {
        Some(address) => Some(app.store().envelope_connection(&address)?),
        None => None,
    };
    let guard = Guard { connection };
    let epoch = crate::api::network(&app, |p| p.epoch()).await?;
    let roll = roll().map_err(Failure::Broken)?;
    let store = app.store();
    let envelope = store.envelope(id)?.filter(|e| store.may_see_envelope(e, account)).ok_or(Failure::NotFound)?;
    let got = store.envelope_open(envelope.id, account, opening.wallet.as_deref(), &guard, epoch, now(), roll).map_err(refused)?;
    let card = store.envelope_card(id, account)?.ok_or(Failure::NotFound)?;
    let (got, wallet) = got.map_or((None, None), |(amount, wallet)| (Some(amount), Some(wallet)));
    Ok(private(json!({ "got": got, "wallet": wallet, "envelope": card })))
}

async fn read(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    let viewer = app.signed_in(&headers)?;
    let store = app.store();
    let envelope = store.envelope(id)?.filter(|e| store.may_see_envelope(e, viewer)).ok_or(Failure::NotFound)?;
    let card = store.envelope_card(envelope.id, viewer)?.ok_or(Failure::NotFound)?;
    Ok(private(card))
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/envelopes/config", get(config))
        .route("/api/market/room/envelopes", get(room_open).post(post_room))
        .route("/api/market/conversations/{id}/envelopes", post(post_direct))
        .route("/api/market/envelopes/{id}", get(read))
        .route("/api/market/envelopes/{id}/open", post(open))
}

/// A payment into the envelope wallet.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Incoming {
    pub from: String,
    pub seq: u64,
    pub amount: u64,
    pub epoch: u64,
}

/// Payments into `to` since `epoch`, as the network's history has them.
fn incoming(network: &dyn crate::wallets::Payments, to: &orien_ledger::AccountId, epoch: u64) -> Vec<Incoming> {
    let mut start = epoch;
    let mut found = Vec::new();
    while let Some(history) = network.earnings(to, start) {
        found.extend(history.entries.into_iter().filter_map(|entry| {
            let (sender, seq) = entry.order?;
            (entry.income == orien_ledger::Income::Payment && entry.epoch >= epoch).then(|| Incoming {
                from: hex::encode(sender.as_bytes()),
                seq,
                amount: entry.amount,
                epoch: entry.epoch,
            })
        }));
        let Some(next) = history.next.filter(|next| *next > start) else { break };
        start = next;
    }
    found
}

pub(crate) struct PaymentHistory {
    pub sequences: Vec<u64>,
    /// Exclusive end of the unbroken range of closed epochs starting at the requested epoch.
    pub closed_until: u64,
}

pub(crate) fn payment_history(
    from: &orien_ledger::AccountId,
    amount: u64,
    epoch: u64,
    mut page: impl FnMut(u64) -> Option<orien_net::history::HistoryPage>,
) -> PaymentHistory {
    let mut start = epoch;
    let mut found = PaymentHistory { sequences: Vec::new(), closed_until: epoch };
    while let Some(history) = page(start) {
        // An entry can prove payment even on a partial page. Only complete,
        // checkpointed history can establish that a failed send never landed.
        if found.closed_until == start && history.since <= start {
            let end = history.next.unwrap_or(history.epoch).min(history.epoch);
            let gap = history.unknown.iter().copied().min().unwrap_or(end);
            found.closed_until = end.min(gap).max(start);
        }
        found.sequences.extend(history.entries.into_iter().filter_map(|entry| {
            let (sender, sequence) = entry.order?;
            (sender == *from && entry.income == orien_ledger::Income::Payment && entry.amount == amount && entry.epoch >= epoch).then_some(sequence)
        }));
        let Some(next) = history.next.filter(|next| *next > start) else { break };
        start = next;
    }
    found
}

/// Opens settling envelopes whose payment the network now shows.
fn settle(app: &App, wallet: &orien_ledger::AccountId) -> Result<()> {
    let settling = app.store().envelopes_in("settling")?;
    let Some(since) = settling.iter().map(|e| e.epoch).min() else { return Ok(()) };
    let network = app.payments();
    let seen = incoming(network.as_ref(), wallet, since.saturating_sub(2));
    let epoch = network.epoch()?;
    for envelope in settling {
        let Some(payment) = seen.iter().find(|p| p.from == envelope.payer && p.seq == envelope.seq) else { continue };
        if !app.store().envelope_may_settle(&envelope, now())? {
            continue;
        }
        let opened = app.store().envelope_settled(envelope.id, payment.amount, epoch, now())?;
        // A gift in a direct message: the other side's phones hear of it.
        if let (true, Some(conversation), Some(recipient)) = (opened, envelope.conversation, envelope.recipient) {
            let name: String = app.store().db.query_row("SELECT name FROM accounts WHERE id = ?1", [envelope.sender], |r| r.get(0))?;
            app.tell(crate::push::Event {
                account: recipient,
                address: None,
                body: crate::push::message_text(&name, "envelope", "", Some(envelope.total)),
                kind: "message",
                open: json!({ "conversation": conversation }),
            });
        }
    }
    Ok(())
}

/// Sends back payments no envelope took, once an hour or two old.
fn return_strays(app: &App, wallet: &orien_ledger::AccountId) -> Result<()> {
    let network = app.payments();
    let epoch = network.epoch()?;
    for payment in incoming(network.as_ref(), wallet, epoch.saturating_sub(48)) {
        if epoch.saturating_sub(payment.epoch) < STRAY_EPOCHS {
            continue;
        }
        if app.store().envelope_stray(&payment.from, payment.seq, payment.amount, epoch, now())? {
            println!("envelopes: sending back {} ORN to {} (payment {})", crate::store::orn(payment.amount), payment.from, payment.seq);
        }
    }
    Ok(())
}

/// Pays what is owed, as `rays::pay_owed` does: each payout is first looked
/// for on the network, one that went through is never sent again, and one
/// that can't be paid doesn't hold up the rest.
fn pay_round(app: &App, payer: &crate::earn::Payer, from: &orien_ledger::AccountId) -> Result<()> {
    let unpaid = app.store().envelope_unpaid()?.into_iter().map(|p| (p.id, p.wallet, p.amount, p.epoch, p.tried, p.outcome)).collect();
    let book = crate::rays::Book {
        what: "envelope payout",
        paid: Store::envelope_payout_done,
        tried: Store::envelope_tried,
        sequences: Store::envelope_used,
        since: Store::envelope_since,
        a_day: Store::envelope_a_day,
    };
    crate::rays::pay_owed(app, payer, from, unpaid, &book)
}

/// How often the network is asked for the payments of settling envelopes.
/// With none settling it isn't asked at all.
const LOOK_EVERY: std::time::Duration = std::time::Duration::from_secs(3);
/// How long after one round of payouts the next begins.
const PAY_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

/// Opens envelopes and ends old ones on one thread and pays out on another:
/// a payout can take a while, and no new envelope waits for it.
pub fn watch(app: Arc<App>, payer: crate::earn::Payer) {
    std::thread::spawn(move || {
        let from = loop {
            match payer.address().and_then(|a| crate::referrals::address_id(&a)) {
                Ok(from) => break from,
                Err(error) => eprintln!("envelopes: {error:#}"),
            }
            std::thread::sleep(std::time::Duration::from_secs(60));
        };
        println!("envelopes: paying from {}", hex::encode(from.as_bytes()));
        let _ = WALLET.set(hex::encode(from.as_bytes()));
        let paying = app.clone();
        std::thread::spawn(move || {
            loop {
                if let Err(error) = pay_round(&paying, &payer, &from) {
                    eprintln!("envelopes: {error:#}");
                }
                std::thread::sleep(PAY_EVERY);
            }
        });
        let mut round: u64 = 0;
        loop {
            if let Err(error) = settle(&app, &from) {
                eprintln!("envelopes: {error:#}");
            }
            // Old ones every 15 seconds, always after a look for payments:
            // one that waited too long for its payment fails here.
            if round % 5 == 0 {
                let epoch = app.payments().epoch().unwrap_or(0);
                if epoch > 0
                    && let Err(error) = app.store().envelope_tidy(epoch, now())
                {
                    eprintln!("envelopes: {error:#}");
                }
            }
            // Strays every five minutes.
            if round % 100 == 0
                && let Err(error) = return_strays(&app, &from)
            {
                eprintln!("envelopes: {error:#}");
            }
            round += 1;
            std::thread::sleep(LOOK_EVERY);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_are_random_within_bounds_and_add_up() {
        for seed in 0..200u64 {
            let (total, count) = (10 * UNIT + 37, 7);
            let mut left = total;
            for i in 0..count {
                let share = draw(left, count - i, seed.wrapping_mul(2_654_435_761).wrapping_add(i * 97));
                assert!(share >= MIN_SHARE, "share {share}");
                left -= share;
            }
            assert_eq!(left, 0);
        }
        // The tightest envelope: every share is the least.
        let mut left = UNIT;
        for i in 0..10 {
            let share = draw(left, 10 - i, u64::MAX - i);
            assert_eq!(share, MIN_SHARE);
            left -= share;
        }
    }

    #[test]
    fn the_allowance_covers_every_payout_fee() {
        for total in [UNIT, 7 * UNIT + 3, 999 * UNIT, 5_000 * UNIT] {
            let shares = (total / MIN_SHARE).min(MAX_SHARES);
            let each = total / shares;
            let fees: u64 = (0..shares).map(|_| fee(each)).sum();
            assert!(to_pay(total) >= total + fees);
        }
    }

    fn account(store: &Store, name: &str, wallet: &str) -> i64 {
        let id = store.create_account(name, &format!("h-{name}")).unwrap().id;
        store
            .db
            .execute("INSERT INTO verified_wallets (account, address, amount, epoch, created, proven) VALUES (?1, ?2, 1, 1, 1, 1)", params![id, wallet])
            .unwrap();
        id
    }

    #[test]
    fn a_group_envelope_settles_shares_out_once_each_and_returns_the_rest() {
        let store = Store::in_memory().unwrap();
        let (a, b, c) = (account(&store, "Ana", &"a".repeat(64)), account(&store, "Ben", &"b".repeat(64)), account(&store, "Cyd", &"c".repeat(64)));
        let pay = "f".repeat(64);
        let t = now();
        let talk = |who: i64| {
            store.db.execute("INSERT INTO room_messages (author, body, created) VALUES (?1, 'hi', ?2)", params![who, (t - 100) as i64]).unwrap();
        };
        talk(b);
        talk(c);
        // Rules first.
        assert!(store.envelope_post(a, To::Room, &pay, 1, UNIT / 2, 1, 10, t + 0).is_err());
        assert!(store.envelope_post(a, To::Room, &pay, 1, UNIT, 11, 10, t + 0).is_err());
        // Not someone else's verified wallet.
        assert!(store.envelope_post(a, To::Room, &"b".repeat(64), 1, UNIT, 1, 10, t + 0).is_err());
        let id = store.envelope_post(a, To::Room, &pay, 4, 3 * UNIT, 3, 10, t + 0).unwrap();
        // Posting the same payment again is the same envelope.
        assert_eq!(store.envelope_post(a, To::Room, &pay, 4, 3 * UNIT, 3, 10, t + 5).unwrap(), id);
        let message = store.envelope(id).unwrap().unwrap().room_message.unwrap();
        let row = store.room_rows(Some(b), false, "m.id = ?1", "ASC", message, 1).unwrap().remove(0);
        // It stays up: not by its sender, nor by a moderator.
        assert!(store.room_remove_own(a, message).is_err());
        assert_eq!(row["envelope"]["state"], "settling");
        assert!(row["body"].as_str().unwrap().contains("Update Orien Wallet"));
        assert!(store.room_envelopes_open(b, t + 10).unwrap().is_empty());
        // Settling: nobody opens it yet.
        assert!(store.envelope_open(id, b, None, &Guard::default(), 10, t + 10, 5).is_err());
        assert!(store.envelope_settled(id, to_pay(3 * UNIT), 11, t + 20).unwrap());
        assert!(store.envelope_post(b, To::Room, &pay, 4, 3 * UNIT, 3, 10, t + 25).is_err());
        // The sender can't open their own; Ben opens once.
        assert!(store.envelope_open(id, a, None, &Guard::default(), 11, t + 30, 5).is_err());
        assert_eq!(store.room_envelopes_open(b, t + 25).unwrap().len(), 1);
        assert!(store.room_envelopes_open(a, t + 25).unwrap().is_empty());
        let (first, to) = store.envelope_open(id, b, None, &Guard::default(), 11, t + 30, 5).unwrap().unwrap();
        assert_eq!(to, "b".repeat(64));
        assert!(store.room_envelopes_open(b, t + 31).unwrap().is_empty());
        assert_eq!(store.envelope_open(id, b, None, &Guard::default(), 11, t + 31, 9).unwrap().unwrap().0, first);
        // Cyd names a second verified wallet of theirs: paid there. Someone else's wouldn't count.
        store.db.execute("INSERT INTO verified_wallets (account, address, amount, epoch, created, proven) VALUES (?1, ?2, 1, 1, 1, 2)", params![c, "9".repeat(64)]).unwrap();
        // The same connection can't take a second share.
        let same = Guard { connection: Some("x".into()) };
        store.db.execute("UPDATE envelope_payouts SET connection = 'x' WHERE account = ?1", [b]).unwrap();
        assert!(store.envelope_open(id, c, None, &same, 11, t + 35, 9).is_err());
        // Nor someone who never talked in the chat, or verified too late.
        let quiet = account(&store, "Quiet", &"7".repeat(64));
        assert_eq!(store.envelope_open(id, quiet, None, &Guard::default(), 11, t + 35, 9).unwrap_err().to_string(), CANT);
        let fresh = account(&store, "Fresh", &"6".repeat(64));
        talk(fresh);
        store.db.execute("UPDATE verified_wallets SET proven = ?2 WHERE account = ?1", params![fresh, t as i64]).unwrap();
        assert!(store.envelope_open(id, fresh, None, &Guard::default(), 11, t + 35, 9).unwrap_err().to_string().contains("3 days"));
        let (second, to) = store.envelope_open(id, c, Some(&"9".repeat(64)), &Guard::default(), 11, t + 40, 9).unwrap().unwrap();
        assert_eq!(to, "9".repeat(64));
        assert!(first + second < 3 * UNIT);
        let card = store.envelope_card(id, b).unwrap().unwrap();
        assert_eq!(card["mine"], first);
        assert_eq!(card["left"], 1);
        assert_eq!(card["claims"].as_array().unwrap().iter().filter(|c| c["luckiest"] == true).count(), 0);
        // A day on, the last share goes back, with the unspent fee allowance.
        let later = t + 0 + HOURS * 3600;
        store.envelope_tidy(40, later).unwrap();
        assert_eq!(store.envelope(id).unwrap().unwrap().status, "expired");
        assert_eq!(store.envelope_open(id, account(&store, "Dee", &"e".repeat(64)), None, &Guard::default(), 40, later, 1).unwrap(), None);
        let card = store.envelope_card(id, a).unwrap().unwrap();
        assert_eq!(card["claims"].as_array().unwrap().iter().filter(|c| c["luckiest"] == true).count(), 1);
        let payouts = store.envelope_unpaid().unwrap();
        assert_eq!(payouts.len(), 3);
        assert_eq!(payouts[2].wallet, pay);
        let left = 3 * UNIT - first - second;
        assert!(payouts[2].amount >= left - fee(left) && payouts[2].amount <= left + to_pay(3 * UNIT) - 3 * UNIT);
        store.envelope_tidy(41, later + 60).unwrap();
        assert_eq!(store.envelope_unpaid().unwrap().len(), 3);
    }

    #[test]
    fn a_payout_that_cant_be_paid_doesnt_hold_up_the_rest() {
        let network = Arc::new(crate::wallets::Fake::default());
        let from = orien_crypto::Hash32([9; 32]);
        network.spendable.lock().unwrap().push((from, 100 * UNIT));
        let folder = std::env::temp_dir().join(format!("envelope-round-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let app = App::new(Store::in_memory().unwrap(), crate::images::Folder::open(&folder).unwrap(), "https://orien.network", true, crate::mail::Mailer::log_only(), crate::screen::Screener::off(), network, &"0".repeat(64)).unwrap();
        let payer = crate::earn::Payer { program: "/usr/bin/true".into(), wallet: folder.join("w"), genesis: folder.join("g"), home: folder.clone() };
        let id = {
            let store = app.store();
            let a = account(&store, "Ana", &"a".repeat(64));
            store.envelope_post(a, To::Room, &"a".repeat(64), 1, 9 * UNIT, 3, 1, 1_000).unwrap()
        };
        let row = |kind: &str, wallet: &str, amount: u64, outcome: Option<&str>, tried: u64| {
            let store = app.store();
            store
                .db
                .execute(
                    "INSERT INTO envelope_payouts (envelope, kind, wallet, amount, at, epoch, outcome, tried) VALUES (?1, ?2, ?3, ?4, 1, 1, ?5, ?6)",
                    params![id, kind, wallet, amount as i64, outcome, tried as i64],
                )
                .unwrap();
            store.db.last_insert_rowid()
        };
        let (b, c) = ("b".repeat(64), "c".repeat(64));
        let bad = row("grab", "not a wallet", UNIT, None, 0);
        let large = row("grab", &b, i64::MAX as u64, None, 0);
        let good = row("grab", &b, UNIT, None, 0);
        let same = row("grab", &b, UNIT, None, 0);
        // Two that failed long ago: finished first, not sent again in the same round.
        let failed = [row("grab", &c, UNIT, Some("failed"), 1), row("grab", &c, 2 * UNIT, Some("failed"), 1)];
        // The wallet's day is spent, but a refund still goes.
        let day = now() / 86_400;
        let refund = row("refund", &"a".repeat(64), 3 * UNIT, None, 0);
        assert!(pay_round(&app, &payer, &from).unwrap_err().to_string().contains("short of ORN for 1"));
        let outcome = |id: i64| -> Option<String> { app.store().db.query_row("SELECT outcome FROM envelope_payouts WHERE id = ?1", [id], |r| r.get(0)).unwrap() };
        assert_eq!((outcome(bad), outcome(large)), (None, None));
        assert_eq!(outcome(good).as_deref(), Some("sent"));
        assert_eq!(outcome(same), None, "waits until the first is matched to its payment");
        assert!(failed.iter().all(|id| outcome(*id).as_deref() == Some("resumed:0")));
        assert_eq!(outcome(refund).as_deref(), Some("sent"));
        // At the ceiling a share waits, unmarked; a refund doesn't.
        app.store().db.execute("UPDATE payer_days SET spent = ?1 WHERE day = ?2", params![crate::earn::ENVELOPES_A_DAY as i64, day as i64]).unwrap();
        let share = row("grab", &"d".repeat(64), UNIT, None, 0);
        let stray = row("stray", &"e".repeat(64), UNIT, None, 0);
        let _ = pay_round(&app, &payer, &from);
        assert_eq!(outcome(share), None);
        assert_eq!(outcome(stray).as_deref(), Some("sent"));
        assert!(app.store().envelope_unpaid().unwrap().iter().any(|p| p.id == share), "still owed");
        let _ = std::fs::remove_dir_all(folder);
    }

    /// A payout here takes 20 seconds. An envelope posted meanwhile opens
    /// all the same.
    #[cfg(unix)]
    #[test]
    fn a_new_envelope_doesnt_wait_for_payouts() {
        use std::os::unix::fs::PermissionsExt;
        let folder = std::env::temp_dir().join(format!("envelope-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let from = orien_crypto::Hash32([9; 32]);
        let program = folder.join("orien");
        std::fs::write(
            &program,
            format!("#!/bin/sh\n[ \"$1\" = wallet ] && echo {} && exit 0\ntouch '{}'\nexec sleep 20\n", hex::encode(from.as_bytes()), folder.join("paying").display()),
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let network = Arc::new(crate::wallets::Fake::default());
        *network.epoch.lock().unwrap() = 10;
        let sender = orien_crypto::Hash32([0xaa; 32]);
        *network.history.lock().unwrap() = Some(vec![(from, sender, 7, to_pay(3 * UNIT), 10)]);
        let app = Arc::new(App::new(Store::in_memory().unwrap(), crate::images::Folder::open(&folder).unwrap(), "https://orien.network", true, crate::mail::Mailer::log_only(), crate::screen::Screener::off(), network, &"0".repeat(64)).unwrap());
        let ana = {
            let store = app.store();
            let ana = account(&store, "Ana", &hex::encode(sender.as_bytes()));
            store
                .db
                .execute(
                    "INSERT INTO envelope_payouts (kind, wallet, amount, at, epoch, stray_from, stray_seq) VALUES ('stray', ?1, ?2, 1, 10, ?1, 1)",
                    params!["b".repeat(64), UNIT as i64],
                )
                .unwrap();
            ana
        };
        watch(app.clone(), crate::earn::Payer { program, wallet: folder.join("w"), genesis: folder.join("g"), home: folder.clone() });
        let within = |seconds: u64, done: &dyn Fn() -> bool| {
            let until = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
            while std::time::Instant::now() < until && !done() {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            done()
        };
        assert!(within(10, &|| folder.join("paying").exists()), "a payout is under way");
        let id = app.store().envelope_post(ana, To::Room, &hex::encode(sender.as_bytes()), 7, 3 * UNIT, 3, 10, now()).unwrap();
        assert!(within(10, &|| app.store().envelope(id).unwrap().unwrap().status == "open"));
        assert_eq!(
            app.store().db.query_row("SELECT outcome FROM envelope_payouts WHERE stray_seq = 1", [], |r| r.get::<_, Option<String>>(0)).unwrap().as_deref(),
            Some("failed"),
            "marked so while it is still being sent"
        );
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_payment_two_people_post_goes_back() {
        let store = Store::in_memory().unwrap();
        let (a, b) = (account(&store, "Ana", &"a".repeat(64)), account(&store, "Ben", &"b".repeat(64)));
        let unlinked = "f".repeat(64);
        // Ben posts Ana's payment before she does: neither gets it.
        let taken = store.envelope_post(b, To::Room, &unlinked, 4, 3 * UNIT, 1, 10, 1_000).unwrap();
        let envelope = store.envelope(taken).unwrap().unwrap();
        assert!(!store.envelope_may_settle(&envelope, 1_005).unwrap(), "not while someone else may still post it");
        assert!(store.envelope_post(a, To::Room, &unlinked, 4, 3 * UNIT, 1, 10, 1_010).unwrap_err().to_string().contains("goes back"));
        assert_eq!(store.envelope(taken).unwrap().unwrap().status, "failed");
        assert!(store.envelope_settled(taken, to_pay(3 * UNIT), 10, 1_100).is_err());
        assert!(store.envelope_stray(&unlinked, 4, to_pay(3 * UNIT), 12, 9_000).unwrap());
        // Posted by one only, it opens a minute after its payment shows, even past the ten minutes.
        let alone = store.envelope_post(a, To::Room, &unlinked, 5, 3 * UNIT, 1, 10, 2_000).unwrap();
        let envelope = store.envelope(alone).unwrap().unwrap();
        assert!(!store.envelope_may_settle(&envelope, 2_000 + SETTLE_FOR - 10).unwrap());
        store.envelope_tidy(10, 2_000 + SETTLE_FOR).unwrap();
        assert!(store.envelope_may_settle(&envelope, 2_050 + SETTLE_FOR).unwrap());
        assert!(store.envelope_settled(alone, to_pay(3 * UNIT), 10, 2_050 + SETTLE_FOR).unwrap());
        assert!(store.envelope_post(b, To::Room, &unlinked, 5, 3 * UNIT, 1, 10, 2_700).is_err());
        assert_eq!(store.envelope(alone).unwrap().unwrap().status, "open");
        // From her own linked wallet at once, and nobody can contest it.
        let own = store.envelope_post(a, To::Room, &"a".repeat(64), 6, 3 * UNIT, 1, 10, 3_000).unwrap();
        assert!(store.envelope_post(b, To::Room, &"a".repeat(64), 6, 3 * UNIT, 1, 10, 3_001).is_err());
        let envelope = store.envelope(own).unwrap().unwrap();
        assert_eq!(envelope.status, "settling");
        assert!(store.envelope_may_settle(&envelope, 3_002).unwrap());
    }

    #[test]
    fn an_envelope_never_holds_more_than_was_paid() {
        let store = Store::in_memory().unwrap();
        let a = account(&store, "Ana", &"a".repeat(64));
        for orn in [MAX_ORN + 1, i64::MAX as u64, u64::MAX, u64::MAX / 1001 * 1000 + 1000] {
            assert!(store.envelope_post(a, To::Room, &"a".repeat(64), 1, orn, 2, 10, 1_000).is_err(), "{orn}");
        }
        assert_eq!(to_pay(u64::MAX), u64::MAX);
        let id = store.envelope_post(a, To::Room, &"a".repeat(64), 1, MAX_ORN, 2, 10, 1_000).unwrap();
        // One kept from before the limit, asking for more than its payment.
        store.db.execute("UPDATE envelopes SET total = -5, pay = 7 WHERE id = ?1", [id]).unwrap();
        assert!(!store.envelope_settled(id, UNIT, 10, 1_010).unwrap());
        assert_eq!(store.envelope_unpaid().unwrap()[0].amount, UNIT - fee(UNIT));
        let refund = store.envelope_unpaid().unwrap()[0].id;
        assert_eq!(store.envelope_a_day(refund).unwrap(), None, "a refund never waits for a ceiling");
    }

    #[test]
    fn an_envelope_keeps_the_skin_it_was_sent_in() {
        let store = Store::in_memory().unwrap();
        let a = account(&store, "Ana", &"a".repeat(64));
        let b = account(&store, "Ben", &"b".repeat(64));
        store.db.execute("INSERT INTO room_messages (author, body, created) VALUES (?1, 'hi', 1)", [a]).unwrap();
        let plain = store.envelope_post(a, To::Room, &"a".repeat(64), 1, 2 * UNIT, 2, 10, 1_000).unwrap();
        assert!(store.envelope_card(plain, b).unwrap().unwrap()["skin"].is_null());
        // Bought and worn: the next envelope is sent in it.
        store.db.execute("INSERT INTO shop_owned (account, item, giver, price, at) VALUES (?1, 'envelope-gold', ?1, 400, 1)", [a]).unwrap();
        store.shop_wear(a, "envelope", Some("envelope-gold")).unwrap();
        let gold = store.envelope_post(a, To::Room, &"a".repeat(64), 2, 2 * UNIT, 2, 10, 1_001).unwrap();
        assert_eq!(store.envelope_card(gold, b).unwrap().unwrap()["skin"], "envelope-gold");
        // Changing skins later leaves envelopes already sent as they were.
        store.shop_wear(a, "envelope", None).unwrap();
        assert_eq!(store.envelope_card(gold, a).unwrap().unwrap()["skin"], "envelope-gold");
        assert!(store.envelope_card(plain, a).unwrap().unwrap()["skin"].is_null());
        // A skin the shop stopped selling draws as the plain one.
        store.db.execute("UPDATE envelopes SET skin = 'envelope-retired' WHERE id = ?1", [gold]).unwrap();
        assert!(store.envelope_card(gold, b).unwrap().unwrap()["skin"].is_null());
    }

    #[test]
    fn short_late_and_unposted_payments_go_back() {
        let store = Store::in_memory().unwrap();
        let a = account(&store, "Ana", &"a".repeat(64));
        let id = store.envelope_post(a, To::Room, &"a".repeat(64), 4, 2 * UNIT, 2, 10, 1_000).unwrap();
        assert!(!store.envelope_settled(id, UNIT, 11, 1_020).unwrap());
        assert_eq!(store.envelope(id).unwrap().unwrap().status, "failed");
        assert_eq!(store.envelope_unpaid().unwrap()[0].amount, UNIT - fee(UNIT));
        // Its payment isn't a stray; one nobody posted is, once.
        assert!(!store.envelope_stray(&"a".repeat(64), 4, UNIT, 20, 2_000).unwrap());
        assert!(store.envelope_stray(&"d".repeat(64), 9, 5 * UNIT, 20, 2_000).unwrap());
        assert!(!store.envelope_stray(&"d".repeat(64), 9, 5 * UNIT, 21, 2_100).unwrap());
        // ...and can't be posted after it went back.
        assert!(store.envelope_post(a, To::Room, &"d".repeat(64), 9, 5 * UNIT, 1, 21, 2_200).is_err());
        // A payment that never shows fails after ten minutes, and is sent back if it turns up.
        let late = store.envelope_post(a, To::Room, &"a".repeat(64), 5, 2 * UNIT, 2, 30, 3_000).unwrap();
        store.envelope_tidy(30, 3_000 + SETTLE_FOR).unwrap();
        assert_eq!(store.envelope(late).unwrap().unwrap().status, "failed");
        assert!(store.envelope_stray(&"a".repeat(64), 5, to_pay(2 * UNIT), 33, 9_000).unwrap());
    }
}
