//! Rays: points for social activity, spent in the Rays shop or cashed out
//! in ORN.
//!
//! Most Rays come from what other people do with what you post: a repost,
//! a reply, a reaction, a new follower. A few come from posting and
//! replying yourself, a little from the group chat, and a bonus from
//! showing up seven days in a row. Ten Rays are one ORN.
//!
//! Both people need a verified wallet. OrienBot, suspended accounts and
//! accounts banned from chat cannot earn or give Rays.
//! Each action counts once per person per post. Each person may give
//! another at most 3 Rays a day, and everyone earns at most 30 Rays a day
//! plus any streak bonus.
//!
//! Rays are written down as they happen and stay pending for 3 days (the
//! hold). Then each is settled: a Ray whose post, reply, reaction, repost
//! or follow is gone by then is dropped, and the rest is added to the
//! person's balance. Each Sunday at 00:00 UTC OrienBot tells the group chat
//! how the week went.
//!
//! Nothing is paid by itself. Settled Rays can be spent in the shop
//! (shop.rs) or cashed out by hand, from 50 Rays, once a day and up to 250
//! Rays in any 7 days, to the account's verified wallet, from the Rays
//! wallet (--rays-wallet). Everyone's cash outs together stay within 1,000
//! ORN in any 7 days, first come first served. ORN paid in the shop goes
//! into the same wallet (shop.rs).
//!
//! Amounts here are in hundredths of a Ray, so 0.25 and 0.5 stay whole.

use crate::api::{App, Failure};
use crate::store::{Store, now, orn};
use anyhow::{Result, bail, ensure};
use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::sync::Arc;

const UNIT: u64 = 1_000_000_000;
const DAY: u64 = 24 * 3600;
/// One Ray, in hundredths.
pub const RAY: i64 = 100;
/// ORN units in a hundredth of a Ray: 10 Rays are 1 ORN.
pub const UNITS_PER_HUNDREDTH: u64 = UNIT / 10 / 100;
/// Rays earned in a UTC day, not counting the streak bonus.
pub const DAILY_CAP: i64 = 30 * RAY;
/// From the group chat, in a UTC day.
pub const CHAT_CAP: i64 = 5 * RAY;
/// What one person may give another in a UTC day.
pub const PAIR_CAP: i64 = 3 * RAY;
/// Posts and replies of your own that earn, in a UTC day.
pub const POSTS_A_DAY: i64 = 3;
pub const REPLIES_A_DAY: i64 = 10;
/// How long a Ray stays pending before it can be spent or cashed out.
pub const HOLD: u64 = 3 * DAY;
/// The smallest cash out.
pub const PAYOUT_MIN: i64 = 50 * RAY;
/// The most one person may cash out in any 7 days.
pub const PERSON_WEEK_MAX: i64 = 250 * RAY;
/// The most cashed out by everyone together in any 7 days: 1,000 ORN.
pub const WEEKLY_BUDGET: u64 = 1_000 * UNIT;
/// A post earns from what others do with it for this long.
pub const WINDOW: u64 = 7 * DAY;
/// A post earns its own Ray with at least this much text, or a photo.
pub const MIN_TEXT: usize = 10;

/// What earns, and how much.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// You made a Community post.
    Post,
    /// You replied to someone else's post.
    Reply,
    /// Someone else replied to your post.
    GotReply,
    /// Someone else reacted to your post or reply.
    GotReaction,
    /// Someone else reposted or quoted your post.
    GotRepost,
    /// Someone followed you.
    GotFollow,
    /// Someone answered your group chat message.
    ChatReply,
    /// Someone reacted to your group chat message.
    ChatReaction,
    /// Seven days in a row with at least one Ray.
    Streak,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Post => "post",
            Kind::Reply => "reply",
            Kind::GotReply => "got_reply",
            Kind::GotReaction => "got_reaction",
            Kind::GotRepost => "got_repost",
            Kind::GotFollow => "got_follow",
            Kind::ChatReply => "chat_reply",
            Kind::ChatReaction => "chat_reaction",
            Kind::Streak => "streak",
        }
    }

    fn from_name(name: &str) -> Option<Kind> {
        Some(match name {
            "post" => Kind::Post,
            "reply" => Kind::Reply,
            "got_reply" => Kind::GotReply,
            "got_reaction" => Kind::GotReaction,
            "got_repost" => Kind::GotRepost,
            "got_follow" => Kind::GotFollow,
            "chat_reply" => Kind::ChatReply,
            "chat_reaction" => Kind::ChatReaction,
            "streak" => Kind::Streak,
            _ => return None,
        })
    }

    /// In hundredths of a Ray.
    pub fn amount(self) -> i64 {
        match self {
            Kind::GotRepost => 300,
            Kind::GotReply => 200,
            Kind::GotFollow => 100,
            Kind::Post => 100,
            Kind::GotReaction => 50,
            Kind::Reply => 50,
            Kind::ChatReply => 50,
            Kind::ChatReaction => 25,
            Kind::Streak => 500,
        }
    }

    fn chat(self) -> bool {
        matches!(self, Kind::ChatReply | Kind::ChatReaction)
    }

    /// Earned from your own doing, not given by someone else.
    fn own(self) -> bool {
        matches!(self, Kind::Post | Kind::Reply | Kind::Streak)
    }
}

/// Sunday-to-Saturday weeks, numbered from the one 1970 began in.
pub fn week_of(at: u64) -> i64 {
    ((at / DAY) as i64 + 4) / 7
}

/// When week `week` begins: 00:00 UTC on its Sunday.
pub fn week_start(week: i64) -> u64 {
    ((week * 7 - 4).max(0) as u64) * DAY
}

fn rays(hundredths: i64) -> f64 {
    hundredths as f64 / RAY as f64
}

impl Store {
    pub(crate) fn create_rays_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS rays_events (
                 id INTEGER PRIMARY KEY,
                 -- Who earns, and who gave it (the earner themselves for
                 -- their own posts, replies and streaks).
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 giver INTEGER NOT NULL,
                 kind TEXT NOT NULL,
                 -- The post, reply, group chat message or day it is about.
                 target INTEGER NOT NULL,
                 amount INTEGER NOT NULL,
                 day INTEGER NOT NULL,
                 week INTEGER NOT NULL,
                 at INTEGER NOT NULL,
                 -- pending, settled or dropped (with why).
                 status TEXT NOT NULL DEFAULT 'pending',
                 reason TEXT,
                 UNIQUE (kind, account, giver, target)
             );
             CREATE INDEX IF NOT EXISTS rays_events_by_account ON rays_events(account, day);
             CREATE INDEX IF NOT EXISTS rays_events_by_status ON rays_events(status, week);
             CREATE INDEX IF NOT EXISTS rays_events_by_target ON rays_events(target, account);
             -- Settled Rays not yet paid, and all ever settled.
             CREATE TABLE IF NOT EXISTS rays_balances (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 carry INTEGER NOT NULL DEFAULT 0,
                 total INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS rays_payouts (
                 id INTEGER PRIMARY KEY,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 wallet TEXT NOT NULL,
                 week INTEGER NOT NULL,
                 rays INTEGER NOT NULL,
                 amount INTEGER NOT NULL,
                 epoch INTEGER NOT NULL,
                 created INTEGER NOT NULL,
                 sequence INTEGER UNIQUE,
                 -- The last time the payer ran a payment for it, and how it
                 -- ended: 'sent', 'failed' or 'resumed:<epoch>'.
                 tried INTEGER,
                 outcome TEXT
             );
             CREATE INDEX IF NOT EXISTS rays_payouts_by_account ON rays_payouts(account, id);
             CREATE TABLE IF NOT EXISTS rays_weeks (
                 week INTEGER PRIMARY KEY,
                 settled INTEGER NOT NULL,
                 rays INTEGER NOT NULL,
                 paid INTEGER NOT NULL,
                 people INTEGER NOT NULL,
                 -- Parts per million of what was owed that the budget paid.
                 scale INTEGER NOT NULL,
                 room_message INTEGER
             );",
        )?;
        Ok(())
    }

    /// Why `account` can't earn or give Rays at `at`, if it can't.
    pub(crate) fn rays_why_not(&self, account: i64) -> Result<Option<String>> {
        if self.room_bot_id()? == Some(account) {
            return Ok(Some("OrienBot doesn't take part".into()));
        }
        if self.is_suspended(account)? || self.room_banned(account)? {
            return Ok(Some("this account can't earn Rays right now".into()));
        }
        let handle = self.earn_handle(account)?;
        if self.earn_wallet(&handle)?.is_none() {
            return Ok(Some("verify a wallet to earn Rays".into()));
        }
        Ok(None)
    }

    fn rays_sum(&self, sql: &str, args: impl rusqlite::Params) -> Result<i64> {
        Ok(self.db.query_row(sql, args, |r| r.get::<_, Option<i64>>(0))?.unwrap_or(0))
    }

    /// What `account` earned on UTC day `day`, not counting the streak.
    fn rays_day(&self, account: i64, day: u64) -> Result<i64> {
        self.rays_sum(
            "SELECT SUM(amount) FROM rays_events WHERE account = ?1 AND day = ?2 AND kind != 'streak' AND status != 'dropped'",
            params![account, day],
        )
    }

    /// Writes down Rays `kind` for `account`, given by `giver`, about
    /// `target`, if they count. Gives how many hundredths it earned.
    pub fn rays_note(&self, kind: Kind, account: i64, giver: i64, target: i64, at: u64) -> Result<i64> {
        if kind.own() != (account == giver) {
            return Ok(0);
        }
        let done: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM rays_events WHERE kind = ?1 AND account = ?2 AND giver = ?3 AND target = ?4)",
            params![kind.name(), account, giver, target],
            |r| r.get(0),
        )?;
        if done || self.rays_why_not(account)?.is_some() || (giver != account && self.rays_why_not(giver)?.is_some()) {
            return Ok(0);
        }
        let day = at / DAY;
        let before = self.rays_day(account, day)?;
        let mut amount = kind.amount().min(DAILY_CAP - before);
        let count = |k: Kind| -> Result<i64> {
            self.rays_sum(
                "SELECT COUNT(*) FROM rays_events WHERE account = ?1 AND day = ?2 AND kind = ?3 AND status != 'dropped'",
                params![account, day, k.name()],
            )
        };
        match kind {
            Kind::Post if count(Kind::Post)? >= POSTS_A_DAY => return Ok(0),
            Kind::Reply if count(Kind::Reply)? >= REPLIES_A_DAY => return Ok(0),
            _ => {}
        }
        if kind.chat() {
            let chat = self.rays_sum(
                "SELECT SUM(amount) FROM rays_events WHERE account = ?1 AND day = ?2 AND kind IN ('chat_reply', 'chat_reaction') AND status != 'dropped'",
                params![account, day],
            )?;
            amount = amount.min(CHAT_CAP - chat);
        }
        if giver != account {
            let given = self.rays_sum(
                "SELECT SUM(amount) FROM rays_events WHERE account = ?1 AND giver = ?2 AND day = ?3 AND status != 'dropped'",
                params![account, giver, day],
            )?;
            amount = amount.min(PAIR_CAP - given);
        }
        if amount <= 0 {
            return Ok(0);
        }
        self.db.execute(
            "INSERT OR IGNORE INTO rays_events (account, giver, kind, target, amount, day, week, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![account, giver, kind.name(), target, amount, day, week_of(at), at],
        )?;
        // The first Ray of the day may finish a seven-day streak.
        if before < RAY && before + amount >= RAY {
            self.rays_streak(account, day, at)?;
        }
        Ok(amount)
    }

    fn rays_streak(&self, account: i64, day: u64, at: u64) -> Result<()> {
        if day < 6 {
            return Ok(());
        }
        for back in 1..=6 {
            if self.rays_day(account, day - back)? < RAY {
                return Ok(());
            }
        }
        let recent: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM rays_events WHERE account = ?1 AND kind = 'streak' AND target > ?2)",
            params![account, (day - 7) as i64],
            |r| r.get(0),
        )?;
        if !recent {
            self.db.execute(
                "INSERT OR IGNORE INTO rays_events (account, giver, kind, target, amount, day, week, at) VALUES (?1, ?1, 'streak', ?2, ?3, ?2, ?4, ?5)",
                params![account, day as i64, Kind::Streak.amount(), week_of(at), at],
            )?;
        }
        Ok(())
    }

    /// Rays for a Community post or reply just made.
    pub(crate) fn rays_after_post(&self, post: i64, author: i64, body: &str, parent: Option<i64>) -> Result<()> {
        let at = now();
        match parent {
            None => {
                let media: bool = self.db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM post_pictures WHERE post = ?1) OR EXISTS(SELECT 1 FROM post_gifs WHERE post = ?1)",
                    [post],
                    |r| r.get(0),
                )?;
                let text = body.trim();
                if text.chars().count() < MIN_TEXT && !media {
                    return Ok(());
                }
                // The same words again within a day earn nothing.
                if !text.is_empty() {
                    let again: bool = self.db.query_row(
                        "SELECT EXISTS(SELECT 1 FROM posts WHERE author = ?1 AND id != ?2 AND body = ?3 AND created > ?4 AND parent IS NULL)",
                        params![author, post, text, at.saturating_sub(DAY) as i64],
                        |r| r.get(0),
                    )?;
                    if again {
                        return Ok(());
                    }
                }
                self.rays_note(Kind::Post, author, author, post, at)?;
            }
            Some(parent) => {
                let Some((owner, created)) = self.rays_post_owner(parent)? else { return Ok(()) };
                if owner == author {
                    return Ok(());
                }
                self.rays_note(Kind::Reply, author, author, post, at)?;
                if at.saturating_sub(created) <= WINDOW {
                    self.rays_note(Kind::GotReply, owner, author, parent, at)?;
                }
            }
        }
        Ok(())
    }

    fn rays_post_owner(&self, post: i64) -> Result<Option<(i64, u64)>> {
        Ok(self
            .db
            .query_row(
                "SELECT author, created FROM posts WHERE id = ?1 AND removed = 0 AND author IS NOT NULL",
                [post],
                |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64)),
            )
            .optional()?)
    }

    /// Rays for a reaction on a Community post or reply.
    pub(crate) fn rays_after_reaction(&self, post: i64, account: i64) -> Result<()> {
        let at = now();
        if let Some((owner, created)) = self.rays_post_owner(post)?
            && at.saturating_sub(created) <= WINDOW
        {
            self.rays_note(Kind::GotReaction, owner, account, post, at)?;
        }
        Ok(())
    }

    /// Rays for a repost or quote of `original`.
    pub(crate) fn rays_after_repost(&self, original: i64, account: i64) -> Result<()> {
        let at = now();
        if let Some((owner, created)) = self.rays_post_owner(original)?
            && at.saturating_sub(created) <= WINDOW
        {
            self.rays_note(Kind::GotRepost, owner, account, original, at)?;
        }
        Ok(())
    }

    pub(crate) fn rays_after_follow(&self, follower: i64, followed: i64) -> Result<()> {
        self.rays_note(Kind::GotFollow, followed, follower, 0, now())?;
        Ok(())
    }

    fn rays_message_owner(&self, message: i64) -> Result<Option<(i64, u64)>> {
        Ok(self
            .db
            .query_row(
                "SELECT author, created FROM room_messages WHERE id = ?1 AND removed = 0",
                [message],
                |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64)),
            )
            .optional()?)
    }

    /// Rays for an answer (`reply`) or reaction (`reply` None) to group
    /// chat message `message`.
    pub(crate) fn rays_after_chat(&self, message: i64, account: i64, answer: bool) -> Result<()> {
        let at = now();
        if let Some((owner, created)) = self.rays_message_owner(message)?
            && at.saturating_sub(created) <= WINDOW
        {
            let kind = if answer { Kind::ChatReply } else { Kind::ChatReaction };
            // Apps redraw what changed: the message shows its new Rays.
            if self.rays_note(kind, owner, account, message, at)? > 0 {
                self.bump_room_message(message)?;
            }
        }
        Ok(())
    }

    /// Whether what a pending Ray was for is still there; why not, if not.
    fn rays_gone(&self, kind: Kind, account: i64, giver: i64, target: i64) -> Result<Option<&'static str>> {
        let yes = |sql: &str, args: &[&dyn rusqlite::ToSql]| -> Result<bool> { Ok(self.db.query_row(sql, args, |r| r.get(0))?) };
        let post_up = |post: i64| yes("SELECT EXISTS(SELECT 1 FROM posts WHERE id = ?1 AND removed = 0)", &[&post]);
        let message_up = |m: i64| yes("SELECT EXISTS(SELECT 1 FROM room_messages WHERE id = ?1 AND removed = 0)", &[&m]);
        if self.is_suspended(account)? || self.room_banned(account)? {
            return Ok(Some("account suspended"));
        }
        Ok(match kind {
            Kind::Streak => None,
            Kind::Post if !post_up(target)? => Some("post removed"),
            Kind::Reply if !post_up(target)? => Some("reply removed"),
            Kind::GotReply if !post_up(target)? => Some("post removed"),
            Kind::GotReply if !yes("SELECT EXISTS(SELECT 1 FROM posts WHERE parent = ?1 AND author = ?2 AND removed = 0)", &[&target, &giver])? => {
                Some("reply removed")
            }
            Kind::GotReaction if !post_up(target)? => Some("post removed"),
            Kind::GotReaction if !yes("SELECT EXISTS(SELECT 1 FROM reactions WHERE post = ?1 AND account = ?2)", &[&target, &giver])? => {
                Some("reaction taken back")
            }
            Kind::GotRepost if !post_up(target)? => Some("post removed"),
            Kind::GotRepost if !yes("SELECT EXISTS(SELECT 1 FROM posts WHERE repost = ?1 AND author = ?2 AND removed = 0)", &[&target, &giver])? => {
                Some("repost taken back")
            }
            Kind::GotFollow if !yes("SELECT EXISTS(SELECT 1 FROM follows WHERE follower = ?1 AND followed = ?2)", &[&giver, &account])? => {
                Some("unfollowed")
            }
            Kind::ChatReply | Kind::ChatReaction if !message_up(target)? => Some("message removed"),
            Kind::ChatReply if !yes("SELECT EXISTS(SELECT 1 FROM room_messages WHERE reply_to = ?1 AND author = ?2 AND removed = 0)", &[&target, &giver])? => {
                Some("answer removed")
            }
            Kind::ChatReaction if !yes("SELECT EXISTS(SELECT 1 FROM room_reactions WHERE message = ?1 AND account = ?2)", &[&target, &giver])? => {
                Some("reaction taken back")
            }
            _ => None,
        })
    }

    /// Settles every pending Ray past the hold: one whose post, reply,
    /// follow or reaction is gone by then is dropped, the rest join the
    /// balance. Then writes down each week that has ended, once, for
    /// OrienBot's weekly message, and gives those weeks.
    pub fn rays_settle(&self, at: u64) -> Result<Vec<i64>> {
        let ripe = at.saturating_sub(HOLD) as i64;
        let tx = self.db.unchecked_transaction()?;
        let pending: Vec<(i64, i64, i64, String, i64, i64)> = tx
            .prepare("SELECT id, account, giver, kind, target, amount FROM rays_events WHERE status = 'pending' AND at <= ?1")?
            .query_map([ripe], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut earned: std::collections::BTreeMap<i64, i64> = Default::default();
        for (id, account, giver, kind, target, amount) in pending {
            let gone = match Kind::from_name(&kind) {
                Some(kind) => self.rays_gone(kind, account, giver, target)?,
                None => Some("unknown"),
            };
            match gone {
                Some(reason) => {
                    tx.execute("UPDATE rays_events SET status = 'dropped', reason = ?2 WHERE id = ?1", params![id, reason])?;
                }
                None => {
                    tx.execute("UPDATE rays_events SET status = 'settled' WHERE id = ?1", [id])?;
                    *earned.entry(account).or_default() += amount;
                }
            }
        }
        for (account, amount) in &earned {
            tx.execute(
                "INSERT INTO rays_balances (account, carry, total) VALUES (?1, ?2, ?2)
                 ON CONFLICT(account) DO UPDATE SET carry = carry + ?2, total = total + ?2",
                params![account, amount],
            )?;
        }
        // Each ended week once, for the weekly message. Rays still on hold
        // count; ones already dropped don't. Nothing is paid here.
        let weeks: Vec<i64> = tx
            .prepare("SELECT DISTINCT week FROM rays_events WHERE week < ?1 AND week NOT IN (SELECT week FROM rays_weeks) ORDER BY week")?
            .query_map([week_of(at)], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for week in &weeks {
            let (total, people): (i64, i64) = tx.query_row(
                "SELECT COALESCE(SUM(amount), 0), COUNT(DISTINCT account) FROM rays_events WHERE week = ?1 AND status != 'dropped'",
                [week],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            tx.execute(
                "INSERT INTO rays_weeks (week, settled, rays, paid, people, scale) VALUES (?1, ?2, ?3, 0, ?4, 1000000)",
                params![week, at as i64, total, people],
            )?;
        }
        tx.commit()?;
        Ok(weeks)
    }

    /// OrienBot tells the group chat how week `week` went, once.
    pub fn rays_announce(&self, week: i64) -> Result<Option<i64>> {
        let found: Option<(i64, i64, Option<i64>)> = self
            .db
            .query_row("SELECT rays, people, room_message FROM rays_weeks WHERE week = ?1", [week], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?;
        let Some((earned, people, None)) = found else { return Ok(None) };
        if people == 0 || earned < RAY {
            return Ok(None);
        }
        let top = self.rays_top(week, 3)?;
        let names: Vec<&str> = top.iter().filter_map(|t| t["name"].as_str()).collect();
        let body = format!(
            "☀️ This week {people} {} earned {} Rays. Top: {}.",
            if people == 1 { "person" } else { "people" },
            earned / RAY,
            names.join(", ")
        );
        let bot = self.room_bot_make()?;
        self.db.execute("INSERT INTO room_messages (author, body, created) VALUES (?1, ?2, ?3)", params![bot, body, now() as i64])?;
        let id = self.db.last_insert_rowid();
        self.bump_room_message(id)?;
        self.db.execute("UPDATE rays_weeks SET room_message = ?2 WHERE week = ?1", params![week, id])?;
        Ok(Some(id))
    }

    /// The week's top earners, most first.
    fn rays_top(&self, week: i64, limit: i64) -> Result<Vec<Value>> {
        let mut query = self.db.prepare(
            "SELECT a.name, a.picture, SUM(e.amount) AS got FROM rays_events e JOIN accounts a ON a.id = e.account
             WHERE e.week = ?1 AND e.status != 'dropped' GROUP BY e.account ORDER BY got DESC, a.name LIMIT ?2",
        )?;
        let rows = query.query_map(params![week, limit], |r| {
            Ok(json!({ "name": r.get::<_, String>(0)?, "picture": r.get::<_, Option<String>>(1)?, "rays": rays(r.get(2)?) }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Rays a Community post or reply has earned its author: for writing
    /// it, and the replies, reactions and reposts it got. Public on every
    /// post; each person's own totals stay private.
    pub(crate) fn post_rays(&self, post: i64, author: i64) -> Result<f64> {
        Ok(rays(self.rays_sum(
            "SELECT SUM(amount) FROM rays_events WHERE target = ?1 AND account = ?2 AND status != 'dropped'
               AND kind IN ('post', 'reply', 'got_reply', 'got_reaction', 'got_repost')",
            params![post, author],
        )?))
    }

    /// Rays a group chat message has earned its author from answers and
    /// reactions. Public on every message, as on posts.
    pub(crate) fn message_rays(&self, message: i64, author: i64) -> Result<f64> {
        Ok(rays(self.rays_sum(
            "SELECT SUM(amount) FROM rays_events WHERE target = ?1 AND account = ?2 AND status != 'dropped'
               AND kind IN ('chat_reply', 'chat_reaction')",
            params![message, author],
        )?))
    }

    /// The week a group chat line tells, if it tells one.
    pub(crate) fn room_rays(&self, message: i64) -> Result<Option<Value>> {
        let found: Option<(i64, i64, i64, i64)> = self
            .db
            .query_row("SELECT week, paid, people, rays FROM rays_weeks WHERE room_message = ?1", [message], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()?;
        let Some((week, paid, people, earned)) = found else { return Ok(None) };
        // Weeks from before cash outs were by hand say what was paid; later
        // ones what the Rays earned were worth, for apps that only show ORN.
        let worth = if paid > 0 { paid as u64 } else { (earned / RAY * RAY).max(0) as u64 * UNITS_PER_HUNDREDTH };
        Ok(Some(json!({ "orn": orn(worth), "rays": earned / RAY, "paid": paid > 0, "people": people, "top": self.rays_top(week, 3)? })))
    }

    /// What `account` may cash out at `at`, in hundredths, and why not
    /// more: its settled Rays, its own 7-day limit and everyone's budget.
    fn rays_cash_room(&self, account: i64, at: u64) -> Result<Value> {
        let carry: i64 = self
            .db
            .query_row("SELECT carry FROM rays_balances WHERE account = ?1", [account], |r| r.get(0))
            .optional()?
            .unwrap_or(0);
        let week_ago = at.saturating_sub(7 * DAY) as i64;
        let last: Option<i64> = self.db.query_row("SELECT MAX(created) FROM rays_payouts WHERE account = ?1", [account], |r| r.get(0))?;
        let next = last.map(|t| t as u64 + DAY).filter(|t| *t > at);
        let mine = self.rays_sum("SELECT SUM(rays) FROM rays_payouts WHERE account = ?1 AND created > ?2", params![account, week_ago])?;
        let used = self.rays_sum("SELECT SUM(amount) FROM rays_payouts WHERE created > ?1", [week_ago])?.max(0) as u64;
        let budget_left = WEEKLY_BUDGET.saturating_sub(used);
        // When the budget is short, it opens again as the oldest cash out in
        // the window turns 7 days old.
        let reopens: Option<i64> = if budget_left < PAYOUT_MIN as u64 * UNITS_PER_HUNDREDTH {
            self.db.query_row("SELECT MIN(created) FROM rays_payouts WHERE created > ?1", [week_ago], |r| r.get(0))?
        } else {
            None
        };
        let person_left = (PERSON_WEEK_MAX - mine).max(0);
        let budget_rays = (budget_left / UNITS_PER_HUNDREDTH) as i64;
        // Under the 50 Ray line nothing can go yet.
        let most = Some(carry.min(person_left).min(budget_rays).max(0) / RAY * RAY).filter(|m| *m >= PAYOUT_MIN).unwrap_or(0);
        let wallet = self.earn_wallet(&self.earn_handle(account)?)?;
        Ok(json!({
            "min": rays(PAYOUT_MIN),
            "most": rays(if next.is_some() { 0 } else { most }),
            "settled": rays(carry),
            "week_max": rays(PERSON_WEEK_MAX),
            "week_used": rays(mine),
            "next": next,
            "budget_left": orn(budget_left),
            "reopens": reopens.map(|t| t as u64 + 7 * DAY),
            "wallet": wallet,
        }))
    }

    /// Cashes out `whole` Rays of `account`'s settled ones to its verified
    /// wallet. The payer sends it within a minute. Gives the status again.
    pub fn rays_cash_out(&self, account: i64, whole: i64, at: u64, epoch: u64) -> Result<Value> {
        if let Some(reason) = self.rays_why_not(account)? {
            bail!("You can't cash out right now: {reason}.");
        }
        let amount = whole.saturating_mul(RAY);
        ensure!(amount >= PAYOUT_MIN, "Cash out at least {} Rays.", PAYOUT_MIN / RAY);
        let room = self.rays_cash_room(account, at)?;
        ensure!(room["next"].is_null(), "You can cash out once a day. Try again tomorrow.");
        let carry = (room["settled"].as_f64().unwrap_or(0.0) * RAY as f64).round() as i64;
        ensure!(amount <= carry, "Only settled Rays can be cashed out, and you have {} of them. Rays settle 3 days after you earn them.", carry.max(0) / RAY);
        let left = PERSON_WEEK_MAX - (room["week_used"].as_f64().unwrap_or(0.0) * RAY as f64).round() as i64;
        ensure!(amount <= left, "You can cash out up to {} Rays in any 7 days; {} are left.", PERSON_WEEK_MAX / RAY, left.max(0) / RAY);
        let units = amount as u64 * UNITS_PER_HUNDREDTH;
        let used = self.rays_sum("SELECT SUM(amount) FROM rays_payouts WHERE created > ?1", [at.saturating_sub(7 * DAY) as i64])?.max(0) as u64;
        ensure!(used + units <= WEEKLY_BUDGET, "This week's cash-out budget is used up. It opens again in a few days.");
        let Some(wallet) = self.earn_wallet(&self.earn_handle(account)?)? else { bail!("Verify a wallet to cash out.") };
        let tx = self.db.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO rays_payouts (account, wallet, week, rays, amount, epoch, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![account, wallet, week_of(at), amount, units as i64, epoch as i64, at as i64],
        )?;
        tx.execute("UPDATE rays_balances SET carry = carry - ?2 WHERE account = ?1", params![account, amount])?;
        tx.commit()?;
        self.rays_status(account, at, true)
    }

    /// What the app shows: this week's Rays, today, the streak, the
    /// balance, what earned what and the payouts.
    pub fn rays_status(&self, account: i64, at: u64, active: bool) -> Result<Value> {
        let day = at / DAY;
        let week = week_of(at);
        let pending = self.rays_sum(
            "SELECT SUM(amount) FROM rays_events WHERE account = ?1 AND status = 'pending'",
            [account],
        )?;
        let this_week = self.rays_sum(
            "SELECT SUM(amount) FROM rays_events WHERE account = ?1 AND week = ?2 AND status != 'dropped'",
            params![account, week],
        )?;
        let (carry, total): (i64, i64) = self
            .db
            .query_row("SELECT carry, total FROM rays_balances WHERE account = ?1", [account], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .unwrap_or((0, 0));
        let today = self.rays_day(account, day)?;
        let streak: Vec<bool> = (0..7u64)
            .rev()
            .map(|back| day >= back && self.rays_day(account, day - back).unwrap_or(0) >= RAY)
            .collect();
        let mut events = self.db.prepare(
            "SELECT e.id, e.kind, e.amount, e.at, e.status, e.reason, e.target, e.week, a.name, a.picture
             FROM rays_events e LEFT JOIN accounts a ON a.id = e.giver AND e.giver != e.account
             WHERE e.account = ?1 ORDER BY e.id DESC LIMIT 80",
        )?;
        let events: Vec<Value> = events
            .query_map([account], |r| {
                let name: Option<String> = r.get(8)?;
                Ok(json!({
                    "id": r.get::<_, i64>(0)?,
                    "kind": r.get::<_, String>(1)?,
                    "rays": rays(r.get(2)?),
                    "at": r.get::<_, i64>(3)?,
                    "status": r.get::<_, String>(4)?,
                    "reason": r.get::<_, Option<String>>(5)?,
                    "target": r.get::<_, i64>(6)?,
                    "week": r.get::<_, i64>(7)?,
                    "from": name.map(|n| json!({ "name": n, "picture": r.get::<_, Option<String>>(9).ok().flatten() })),
                }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut payouts = self.db.prepare(
            "SELECT id, week, rays, amount, created, sequence FROM rays_payouts WHERE account = ?1 ORDER BY id DESC LIMIT 10",
        )?;
        let payouts: Vec<Value> = payouts
            .query_map([account], |r| {
                Ok(json!({
                    "id": r.get::<_, i64>(0)?,
                    "week": r.get::<_, i64>(1)?,
                    "rays": rays(r.get(2)?),
                    "orn": orn(r.get::<_, i64>(3)? as u64),
                    "at": r.get::<_, i64>(4)?,
                    "status": if r.get::<_, Option<i64>>(5)?.is_some() { "paid" } else { "paying" },
                }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        // What this person gave others lately, so the app can show it.
        let mut gave = self.db.prepare(
            "SELECT e.id, e.kind, e.amount, e.target, e.at, a.name FROM rays_events e JOIN accounts a ON a.id = e.account
             WHERE e.giver = ?1 AND e.account != ?1 ORDER BY e.id DESC LIMIT 20",
        )?;
        let gave: Vec<Value> = gave
            .query_map([account], |r| {
                Ok(json!({ "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "rays": rays(r.get(2)?), "target": r.get::<_, i64>(3)?, "at": r.get::<_, i64>(4)?, "to": r.get::<_, String>(5)? }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let owed = carry + pending;
        // When the oldest Rays still on hold settle.
        let oldest: Option<i64> = self.db.query_row("SELECT MIN(at) FROM rays_events WHERE account = ?1 AND status = 'pending'", [account], |r| r.get(0))?;
        let reason = self.rays_why_not(account)?;
        let cash_out = self.rays_cash_room(account, at)?;
        let shop = self.shop_activity(account)?;
        Ok(json!({
            "active": active,
            "eligible": reason.is_none(),
            "reason": reason,
            "week": rays(this_week),
            "pending": rays(pending),
            "balance": rays(carry),
            "total": rays(total),
            "today": rays(today),
            "daily_cap": rays(DAILY_CAP),
            "streak": streak,
            "rate": 10,
            "payout_min": rays(PAYOUT_MIN),
            "estimate": if owed >= PAYOUT_MIN { orn((owed / RAY * RAY) as u64 * UNITS_PER_HUNDREDTH) } else { "0".into() },
            "next_payout": week_start(week + 1),
            "settles": oldest.map(|t| t as u64 + HOLD),
            "hold_days": HOLD / DAY,
            // Rays the shop takes: settled ones.
            "spendable": rays(carry),
            "cash_out": cash_out,
            "events": events,
            "payouts": payouts,
            "shop": shop,
            "gave": gave,
        }))
    }

    pub(crate) fn rays_unpaid(&self) -> Result<Vec<(i64, String, u64, u64, Option<u64>, Option<String>)>> {
        let mut query = self.db.prepare("SELECT id, wallet, amount, epoch, tried, outcome FROM rays_payouts WHERE sequence IS NULL ORDER BY id")?;
        let rows = query.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as u64, r.get::<_, i64>(3)? as u64, r.get(4)?, r.get(5)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn rays_sequences(&self) -> Result<std::collections::HashSet<u64>> {
        // The same wallet also finishes the former X campaign's claims, and
        // pays back shop orders in ORN that couldn't be given.
        let mut query = self.db.prepare(
            "SELECT sequence FROM rays_payouts WHERE sequence IS NOT NULL
             UNION SELECT sequence FROM earn_claims WHERE sequence IS NOT NULL
             UNION SELECT sequence FROM shop_refunds WHERE sequence IS NOT NULL",
        )?;
        let rows = query.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn rays_tried(&self, id: i64, outcome: &str) -> Result<()> {
        self.db.execute("UPDATE rays_payouts SET tried = ?2, outcome = ?3 WHERE id = ?1", params![id, now() as i64, outcome])?;
        Ok(())
    }

    fn rays_paid(&self, id: i64, sequence: u64) -> Result<()> {
        self.db.execute("UPDATE rays_payouts SET sequence = ?2 WHERE id = ?1 AND sequence IS NULL", params![id, sequence as i64])?;
        Ok(())
    }

    /// For the dashboard.
    fn rays_board(&self, at: u64) -> Result<Value> {
        let week = week_of(at);
        let pending = self.rays_sum("SELECT SUM(amount) FROM rays_events WHERE week = ?1 AND status = 'pending'", [week])?;
        let earners = self.rays_sum("SELECT COUNT(DISTINCT account) FROM rays_events WHERE week = ?1 AND status = 'pending'", [week])?;
        let mut top = self.db.prepare(
            "SELECT a.name, SUM(e.amount) AS got FROM rays_events e JOIN accounts a ON a.id = e.account
             WHERE e.week = ?1 AND e.status = 'pending' GROUP BY e.account ORDER BY got DESC LIMIT 20",
        )?;
        let top: Vec<Value> = top
            .query_map([week], |r| Ok(json!({ "name": r.get::<_, String>(0)?, "rays": rays(r.get(1)?) })))?
            .collect::<rusqlite::Result<_>>()?;
        let mut weeks = self.db.prepare("SELECT week, rays, paid, people, scale FROM rays_weeks ORDER BY week DESC LIMIT 12")?;
        let weeks: Vec<Value> = weeks
            .query_map([], |r| {
                let week: i64 = r.get(0)?;
                Ok(json!({ "week": week, "starts": week_start(week), "rays": rays(r.get(1)?), "paid": orn(r.get::<_, i64>(2)? as u64), "people": r.get::<_, i64>(3)?, "scale": r.get::<_, i64>(4)? }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut unpaid = self.db.prepare(
            "SELECT p.id, a.name, p.wallet, p.amount, p.created, p.outcome FROM rays_payouts p JOIN accounts a ON a.id = p.account
             WHERE p.sequence IS NULL ORDER BY p.id",
        )?;
        let unpaid: Vec<Value> = unpaid
            .query_map([], |r| {
                Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "wallet": r.get::<_, String>(2)?, "orn": orn(r.get::<_, i64>(3)? as u64), "created": r.get::<_, i64>(4)?, "outcome": r.get::<_, Option<String>>(5)? }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(json!({
            "week": week,
            "next_payout": week_start(week + 1),
            "pending": rays(pending),
            "pending_orn": orn(pending.max(0) as u64 * UNITS_PER_HUNDREDTH),
            "earners": earners,
            "budget": orn(WEEKLY_BUDGET),
            "cashed_week": orn(self.rays_sum("SELECT SUM(amount) FROM rays_payouts WHERE created > ?1", [at.saturating_sub(7 * DAY) as i64])?.max(0) as u64),
            "top": top,
            "weeks": weeks,
            "unpaid": unpaid,
        }))
    }
}

/// The Rays wallet's address, once the payer has read it.
pub static WALLET: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn active() -> bool {
    WALLET.get().is_some()
}

/// Something about Rays went wrong behind something else that worked: the
/// post, reaction or follow still stands; the Ray is only logged.
pub(crate) fn quietly(what: &str, done: Result<()>) {
    if let Err(error) = done {
        eprintln!("rays: {what}: {error:#}");
    }
}

pub(crate) async fn status(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let id = app.signed_in(&headers)?;
    let status = app.store().rays_status(id, now(), active())?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(status)).into_response())
}

#[derive(serde::Deserialize)]
pub(crate) struct CashOut {
    /// Whole Rays.
    rays: i64,
}

pub(crate) async fn cash_out(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<CashOut>) -> Result<Response, Failure> {
    let id = app.signed_in(&headers)?;
    if !active() {
        return Err(Failure::Unavailable("Cash out isn't open right now. Try again in a few minutes.".into()));
    }
    let epoch = crate::api::network(&app, |p| p.epoch()).await?;
    let status = app.store().rays_cash_out(id, request.rays, now(), epoch).map_err(crate::api::refused)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(status)).into_response())
}

/// The week, the payouts and the Rays wallet, for the dashboard.
pub(crate) async fn dashboard(app: &App) -> Result<Value, Failure> {
    let mut board = app.store().rays_board(now())?;
    let wallet = WALLET.get().cloned();
    let balance = match wallet.clone() {
        Some(address) => {
            let id = crate::referrals::address_id(&address).map_err(Failure::Broken)?;
            crate::api::network(app, move |p| p.spendable(&id)).await.ok()
        }
        None => None,
    };
    board["wallet"] = json!(wallet);
    board["shop"] = app.store().shop_board()?;
    board["pets"] = app.store().pets_board()?;
    board["balance"] = json!(balance.map(orn));
    Ok(board)
}

const RETRY_AFTER: u64 = 15 * 60;

#[derive(Debug, PartialEq, Eq)]
enum PayoutAction {
    Wait,
    Resume,
    Send,
}

// After a failed send, resume once and persist the epoch, including when
// there was nothing to resume. Wait for its checkpoint before trying again.
fn payout_action(outcome: Option<&str>, elapsed: u64, closed_until: u64) -> PayoutAction {
    match outcome {
        None => PayoutAction::Send,
        Some("failed") if elapsed >= RETRY_AFTER => PayoutAction::Resume,
        Some(state) => match state.strip_prefix("resumed:").and_then(|n| n.parse::<u64>().ok()) {
            Some(epoch) if epoch < closed_until => PayoutAction::Send,
            _ => PayoutAction::Wait,
        },
    }
}

/// One payment owed from the Rays wallet: id, wallet, amount, the epoch
/// it was owed from, when it was last tried and how that went.
pub(crate) type Owed = (i64, String, u64, u64, Option<u64>, Option<String>);

/// How one kind of owed payment (cash outs, shop refunds) is marked.
pub(crate) struct Book<'a> {
    pub what: &'a str,
    pub paid: fn(&Store, i64, u64) -> Result<()>,
    pub tried: fn(&Store, i64, &str) -> Result<()>,
    /// The paying wallet's payment numbers already matched to something.
    pub sequences: fn(&Store) -> Result<std::collections::HashSet<u64>>,
}

fn pay_round(app: &App, payer: &crate::earn::Payer, from: &orien_ledger::AccountId) -> Result<()> {
    let unpaid = app.store().rays_unpaid()?;
    let book = Book { what: "payout", paid: Store::rays_paid, tried: Store::rays_tried, sequences: Store::rays_sequences };
    pay_owed(app, payer, from, unpaid, &book)
}

/// Pays what is owed from the Rays wallet. Each payment is first looked for
/// on the network, and one that went through is never sent again.
pub(crate) fn pay_owed(app: &App, payer: &crate::earn::Payer, from: &orien_ledger::AccountId, unpaid: Vec<Owed>, book: &Book) -> Result<()> {
    if unpaid.is_empty() {
        return Ok(());
    }
    let network = app.payments();
    let mut used = (book.sequences)(&app.store())?;
    let mut resumed_epoch = None;
    let mut pending = std::collections::HashSet::new();
    for (id, wallet, amount, epoch, tried, outcome) in unpaid {
        // Reconcile the oldest first so a later payout cannot claim its payment.
        if pending.contains(&wallet) {
            continue;
        }
        let to = crate::referrals::address_id(&wallet)?;
        let history = crate::envelopes::payment_history(from, amount, epoch, |start| network.earnings(&to, start));
        if let Some(sequence) = history.sequences.into_iter().find(|s| !used.contains(s)) {
            (book.paid)(&app.store(), id, sequence)?;
            used.insert(sequence);
            continue;
        }
        pending.insert(wallet.clone());
        match payout_action(outcome.as_deref(), now().saturating_sub(tried.unwrap_or(0)), history.closed_until) {
            PayoutAction::Wait => continue,
            PayoutAction::Resume => {
                let after = match resumed_epoch {
                    Some(after) => after,
                    None => {
                        payer.run(&["resume"])?;
                        let after = network.epoch()?;
                        resumed_epoch = Some(after);
                        after
                    }
                };
                (book.tried)(&app.store(), id, &format!("resumed:{after}"))?;
                continue;
            }
            PayoutAction::Send => {}
        }
        let spendable = network.spendable(from)?;
        ensure!(spendable >= amount + network.payment_fee(amount), "the paying wallet is out of ORN");
        (book.tried)(&app.store(), id, "failed")?;
        let text = orn(amount);
        match payer.run(&["send", "--to", &wallet, "--amount", &text]) {
            Ok(_) => {
                (book.tried)(&app.store(), id, "sent")?;
                println!("sent {text} ORN for {} {id}", book.what);
            }
            Err(error) => {
                eprintln!("paying {} {id} failed: {error:#}", book.what);
                return Ok(());
            }
        }
    }
    Ok(())
}

/// Settles each week once it is over, tells the group chat, and pays, every
/// 30 seconds. The Rays wallet was the X promo's: any X promo reward still
/// owed is paid from it too.
pub fn watch(app: Arc<App>, payer: crate::earn::Payer) {
    std::thread::spawn(move || {
        let from = loop {
            match payer.address().and_then(|a| crate::referrals::address_id(&a)) {
                Ok(from) => break from,
                Err(error) => eprintln!("rays: {error:#}"),
            }
            std::thread::sleep(std::time::Duration::from_secs(60));
        };
        println!("rays: paying from {}", hex::encode(from.as_bytes()));
        let _ = WALLET.set(hex::encode(from.as_bytes()));
        loop {
            let round = || -> Result<()> {
                let weeks = app.store().rays_settle(now())?;
                for week in weeks {
                    app.store().rays_announce(week)?;
                }
                crate::earn::pay_round(&app, &payer, &from)?;
                pay_round(&app, &payer, &from)
            };
            if let Err(error) = round() {
                eprintln!("rays: {error:#}");
            }
            // The shop's ORN orders are paid into this wallet: give what
            // they bought, and pay back what couldn't be given.
            let shop = || -> Result<()> {
                crate::shop::settle(&app, &from)?;
                crate::shop::refund_round(&app, &payer, &from)
            };
            if let Err(error) = shop() {
                eprintln!("shop: {error:#}");
            }
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_payout_resumes_once_then_waits_for_complete_history() {
        use crate::envelopes::payment_history;
        use orien_net::history::{HistoryPage, Received};
        use PayoutAction::*;

        let from = orien_crypto::Hash32([1; 32]);
        let page = HistoryPage { epoch: 12, since: 9, ..Default::default() };
        let check = |p: Option<HistoryPage>| {
            let history = payment_history(&from, UNIT, 9, |_| p.clone());
            payout_action(Some("resumed:11"), RETRY_AFTER, history.closed_until)
        };
        assert_eq!(payout_action(None, 0, 0), Send);
        assert_eq!(payout_action(Some("failed"), RETRY_AFTER - 1, 12), Wait);
        assert_eq!(payout_action(Some("failed"), RETRY_AFTER, 12), Resume);
        assert_eq!(payout_action(Some("sent"), RETRY_AFTER, 12), Wait);
        assert_eq!(check(None), Wait);
        assert_eq!(check(Some(HistoryPage { epoch: 11, ..page.clone() })), Wait);
        assert_eq!(check(Some(HistoryPage { since: 10, ..page.clone() })), Wait);
        assert_eq!(check(Some(HistoryPage { unknown: vec![10], ..page.clone() })), Wait);
        assert_eq!(check(Some(page.clone())), Send);

        let paid = Received {
            income: orien_ledger::Income::Payment, epoch: 11, amount: UNIT, time: None,
            order: Some((from, 42)), counterparty: Some(from),
        };
        let first = HistoryPage { next: Some(11), ..page.clone() };
        let partial = payment_history(&from, UNIT, 9, |start| (start == 9).then(|| first.clone()));
        assert_eq!(partial.closed_until, 11);
        let history = payment_history(&from, UNIT, 9, |start| match start {
            9 => Some(first.clone()),
            11 => Some(HistoryPage { entries: vec![paid.clone()], ..page.clone() }),
            _ => unreachable!(),
        });
        assert_eq!(history.sequences, vec![42]);
        assert_eq!(history.closed_until, 12);
    }

    fn signed_up(store: &Store, name: &str) -> i64 {
        let id = store.create_account(name, name).unwrap().id;
        let wallet = format!("{:0>64}", hex::encode(name));
        store
            .db
            .execute(
                "INSERT INTO verified_wallets (account, address, amount, epoch, created, proven) VALUES (?1, ?2, 1, 1, 1, 1)",
                params![id, wallet],
            )
            .unwrap();
        store.note_referral_wallet(id, &wallet, 1).unwrap();
        id
    }

    fn people(store: &Store, names: &[&str]) -> Vec<i64> {
        names.iter().map(|name| signed_up(store, name)).collect()
    }

    fn total(store: &Store, account: i64) -> i64 {
        store.rays_sum("SELECT SUM(amount) FROM rays_events WHERE account = ?1 AND status != 'dropped'", [account]).unwrap()
    }

    #[test]
    fn weeks_start_on_sunday() {
        // 2026-12-13 is a Sunday.
        let sunday = 1_797_120_000;
        assert_eq!(week_start(week_of(sunday)), sunday);
        assert_eq!(week_of(sunday - 1) + 1, week_of(sunday));
        assert_eq!(week_of(sunday + 6 * DAY + DAY - 1), week_of(sunday));
    }

    #[test]
    fn verified_wallets_earn_without_mining() {
        let store = Store::in_memory().unwrap();
        let at = now();
        let [maya, sam] = people(&store, &["maya", "sam"])[..] else { panic!() };
        let idle = signed_up(&store, "idle");
        assert_eq!(store.rays_note(Kind::GotFollow, maya, sam, 0, at).unwrap(), 100);
        assert_eq!(store.rays_note(Kind::GotFollow, maya, sam, 0, at).unwrap(), 0, "once ever");
        assert_eq!(store.rays_note(Kind::GotFollow, maya, idle, 0, at).unwrap(), 100);
        assert_eq!(store.rays_note(Kind::GotFollow, idle, maya, 0, at).unwrap(), RAY);
        store.add_post(idle, "A quiet day in the garden", None).unwrap();
        assert_eq!(total(&store, idle), 2 * RAY);
        assert_eq!(store.rays_status(idle, at, true).unwrap()["eligible"], true);
        let unlinked = store.create_account("unlinked", "unlinked").unwrap().id;
        assert!(store.rays_why_not(unlinked).unwrap().is_some());
        assert_eq!(store.rays_note(Kind::GotFollow, unlinked, sam, 0, at).unwrap(), 0);
        assert_eq!(store.rays_note(Kind::GotFollow, sam, unlinked, 0, at).unwrap(), 0);
        assert_eq!(store.rays_note(Kind::GotReply, maya, maya, 5, at).unwrap(), 0, "nothing from yourself");
    }

    #[test]
    fn team_badge_does_not_change_reaction_rewards() {
        let store = Store::in_memory().unwrap();
        let [maya, sam] = people(&store, &["maya", "sam"])[..] else { panic!() };
        store.give_badge(sam, "team", true).unwrap();
        let post = store.add_post(maya, "Today's mining update", None).unwrap();
        let before = total(&store, maya);
        assert!(store.react(sam, post, "🔥").unwrap());
        let status = store.rays_status(sam, now(), true).unwrap();
        assert_eq!(status["eligible"], true);
        assert_eq!(status["gave"][0]["target"], post);
        assert_eq!(status["gave"][0]["rays"], 0.5);
        assert_eq!(status["gave"][0]["to"], "maya");
        assert_eq!(total(&store, maya) - before, 50);
        store.react(sam, post, "😂").unwrap();
        assert_eq!(total(&store, maya) - before, 50, "one award per post");

        let reply = store.add_post(sam, "Thanks for the update", Some(post)).unwrap();
        let before = total(&store, sam);
        store.react(maya, reply, "🔥").unwrap();
        assert_eq!(total(&store, sam) - before, 50);
        let idle = signed_up(&store, "idle");
        store.give_badge(idle, "team", true).unwrap();
        assert!(store.rays_why_not(idle).unwrap().is_none());
    }

    #[test]
    fn everyone_sees_what_a_post_and_a_chat_message_earned() {
        let store = Store::in_memory().unwrap();
        let [maya, sam, lumi] = people(&store, &["maya", "sam", "lumi"])[..] else { panic!() };
        let post = store.add_post(maya, "Mining all day on my laptop", None).unwrap();
        store.react(sam, post, "🔥").unwrap();
        for viewer in [Some(lumi), Some(maya), None] {
            assert_eq!(store.one_post(viewer, post).unwrap().unwrap()["rays"], 1.5);
        }
        store.rays_note(Kind::ChatReaction, maya, sam, 77, now()).unwrap();
        assert_eq!(store.message_rays(77, maya).unwrap(), 0.25);
        assert_eq!(store.message_rays(77, sam).unwrap(), 0.0, "only what the author earned");

    }

    #[test]
    fn caps_hold_per_pair_per_day_and_for_the_chat() {
        let store = Store::in_memory().unwrap();
        let at = now();
        let ids = people(&store, &["maya", "sam", "a1xx", "a2xx", "a3xx", "a4xx", "a5xx", "a6xx", "a7xx", "a8xx", "a9xx", "b1xx", "b2xx", "b3xx", "b4xx", "b5xx", "b6xx"]);
        let (maya, sam) = (ids[0], ids[1]);
        // Sam can give Maya at most 3 Rays a day, however many posts.
        let given: i64 = (1..=5).map(|post| store.rays_note(Kind::GotReply, maya, sam, post, at).unwrap()).sum();
        assert_eq!(given, PAIR_CAP);
        // The chat gives at most 5 Rays a day.
        let chat: i64 = ids[2..]
            .iter()
            .enumerate()
            .map(|(n, giver)| store.rays_note(Kind::ChatReply, maya, *giver, 100 + n as i64, at).unwrap())
            .sum();
        assert_eq!(chat, CHAT_CAP);
        // And 30 a day in all.
        for (n, giver) in ids[2..].iter().enumerate() {
            store.rays_note(Kind::GotRepost, maya, *giver, 200 + n as i64, at).unwrap();
        }
        assert_eq!(total(&store, maya), DAILY_CAP);
    }

    #[test]
    fn own_posts_count_three_a_day_and_need_real_words() {
        let store = Store::in_memory().unwrap();
        let [maya, sam] = people(&store, &["maya", "sam"])[..] else { panic!() };
        store.add_post(maya, "gm", None).unwrap();
        assert_eq!(total(&store, maya), 0, "too short");
        for n in 0..5 {
            store.add_post(maya, &format!("Mining all day on my laptop, post {n}"), None).unwrap();
        }
        assert_eq!(total(&store, maya), 3 * RAY);
        let post = store.add_post(sam, "Staking is live, who runs a validator?", None).unwrap();
        let before = total(&store, sam);
        store.add_post(maya, "I do, since this morning", Some(post)).unwrap();
        assert_eq!(total(&store, sam) - before, 200, "a reply from someone else");
        assert_eq!(total(&store, maya), 3 * RAY + 50, "and half a Ray for replying");
        store.react(maya, post, "🔥").unwrap();
        store.react(maya, post, "😂").unwrap();
        assert_eq!(total(&store, sam) - before, 250, "one person counts once per post");
    }

    #[test]
    fn settling_drops_what_is_gone_and_keeps_small_balances() {
        let store = Store::in_memory().unwrap();
        let at = week_start(week_of(now())) + 3600 * 12;
        let names = ["maya", "sam", "c1xx", "c2xx", "c3xx", "c4xx", "c5xx", "c6xx", "c7xx", "c8xx", "c9xx", "d1xx", "d2xx"];
        let ids = people(&store, &names);
        let maya = ids[0];
        // Her own post is real and stays.
        store.add_post(maya, "A post that stays up all week", None).unwrap();
        // Reposts of posts that don't exist drop at settling.
        let mut target = 1_000_000;
        for day in 0..3u64 {
            for giver in &ids[1..] {
                store.rays_note(Kind::GotRepost, maya, *giver, target, at + day * DAY).unwrap();
                target += 1;
            }
        }
        let reposts: i64 = store.rays_sum("SELECT COUNT(*) FROM rays_events WHERE kind = 'got_repost'", []).unwrap();
        assert!(reposts > 0);
        let week = week_of(at);
        // Settle once the hold is over for everything in the week, her own
        // post too (it is written at the real time, maybe late in the week).
        let after = week_start(week + 1) + HOLD + 60;
        assert_eq!(store.rays_settle(after).unwrap(), vec![week]);
        let dropped: i64 = store.rays_sum("SELECT COUNT(*) FROM rays_events WHERE status = 'dropped' AND reason = 'post removed'", []).unwrap();
        assert_eq!(dropped, reposts);
        let status = store.rays_status(maya, after, true).unwrap();
        assert_eq!(status["pending"], 0.0);
        assert_eq!(status["balance"], 1.0);
        assert!(store.rays_unpaid().unwrap().is_empty(), "nothing is paid by itself");
        assert_eq!(status["cash_out"]["most"], 0.0, "1 Ray is under the 50 Ray line");
        assert!(store.rays_settle(after).unwrap().is_empty(), "a week settles once");
    }

    #[test]
    fn a_settled_week_is_told_but_nobody_is_paid_until_they_cash_out() {
        let store = Store::in_memory().unwrap();
        let at = now();
        let [maya, sam] = people(&store, &["maya", "sam"])[..] else { panic!() };
        store.db.execute("INSERT INTO rays_balances (account, carry, total) VALUES (?1, 7350, 7350)", [maya]).unwrap();
        store
            .db
            .execute(
                "INSERT INTO rays_events (account, giver, kind, target, amount, day, week, at, status) VALUES (?1, ?1, 'streak', 1, 500, 1, ?2, ?3, 'pending')",
                params![maya, week_of(at) - 1, (at - HOLD - 60) as i64],
            )
            .unwrap();
        let weeks = store.rays_settle(at).unwrap();
        assert_eq!(weeks.len(), 1);
        assert!(store.rays_unpaid().unwrap().is_empty(), "no automatic payout");
        let message = store.rays_announce(weeks[0]).unwrap().unwrap();
        assert!(store.rays_announce(weeks[0]).unwrap().is_none(), "told once");
        let card = store.room_rays(message).unwrap().unwrap();
        assert_eq!(card["rays"], 5);
        assert_eq!(card["orn"], "0.5");
        assert_eq!(card["top"][0]["name"], "maya");
        // 73.5 + 5 = 78.5 settled Rays: 78 can go.
        let status = store.rays_status(maya, at, true).unwrap();
        assert_eq!(status["cash_out"]["most"], 78.0);
        assert!(store.rays_cash_out(maya, 49, at, 7).unwrap_err().to_string().contains("at least 50"));
        assert!(store.rays_cash_out(maya, 79, at, 7).unwrap_err().to_string().contains("settled"));
        let status = store.rays_cash_out(maya, 78, at, 7).unwrap();
        assert_eq!(status["balance"], 0.5);
        let unpaid = store.rays_unpaid().unwrap();
        assert_eq!(unpaid.len(), 1);
        assert_eq!(unpaid[0].2, 78 * UNIT / 10);
        assert_eq!(unpaid[0].3, 7, "searched for from the epoch it was asked at");
        // Once a day.
        store.db.execute("UPDATE rays_balances SET carry = 30000 WHERE account = ?1", [maya]).unwrap();
        assert!(store.rays_cash_out(maya, 50, at + 3600, 7).unwrap_err().to_string().contains("once a day"));
        // 250 Rays in any 7 days: 78 went, 172 are left.
        assert!(store.rays_cash_out(maya, 173, at + DAY + 1, 7).unwrap_err().to_string().contains("172 are left"));
        store.rays_cash_out(maya, 172, at + DAY + 1, 7).unwrap();
        // Everyone's budget: 1,000 ORN in any 7 days.
        store.db.execute("INSERT INTO rays_balances (account, carry, total) VALUES (?1, 20000, 20000)", [sam]).unwrap();
        store
            .db
            .execute(
                "INSERT INTO rays_payouts (account, wallet, week, rays, amount, epoch, created, sequence) VALUES (?1, 'x', 1, 0, ?2, 1, ?3, 99)",
                params![maya, (WEEKLY_BUDGET - 25 * UNIT - 2 * UNIT) as i64, at as i64],
            )
            .unwrap();
        assert_eq!(store.rays_status(sam, at + DAY + 2, true).unwrap()["cash_out"]["most"], 0.0);
        assert!(store.rays_cash_out(sam, 50, at + DAY + 2, 7).unwrap_err().to_string().contains("budget"));
        assert!(store.rays_status(sam, at + DAY + 2, true).unwrap()["cash_out"]["reopens"].is_u64());
    }

    #[test]
    fn rays_stay_on_hold_for_three_days() {
        let store = Store::in_memory().unwrap();
        let [maya, sam] = people(&store, &["maya", "sam"])[..] else { panic!() };
        let at = now();
        store.db.execute("INSERT INTO follows (follower, followed, at) VALUES (?1, ?2, ?3)", params![sam, maya, at as i64]).unwrap();
        store.rays_note(Kind::GotFollow, maya, sam, 0, at).unwrap();
        store.rays_settle(at + HOLD - 60).unwrap();
        let status = store.rays_status(maya, at + HOLD - 60, true).unwrap();
        assert_eq!(status["pending"], 1.0);
        assert_eq!(status["spendable"], 0.0);
        assert_eq!(status["settles"], at + HOLD);
        store.rays_settle(at + HOLD).unwrap();
        let status = store.rays_status(maya, at + HOLD, true).unwrap();
        assert_eq!((status["pending"].as_f64(), status["balance"].as_f64()), (Some(0.0), Some(1.0)));
        assert!(status["settles"].is_null());
    }

    #[test]
    fn seven_days_in_a_row_earn_the_streak_once() {
        let store = Store::in_memory().unwrap();
        let start = now() - 6 * DAY;
        let ids = people(&store, &["maya", "g1xx", "g2xx", "g3xx", "g4xx", "g5xx", "g6xx", "g7xx"]);
        let maya = ids[0];
        for day in 0..7u64 {
            let at = start + day * DAY;
            store.rays_note(Kind::GotFollow, maya, ids[1 + day as usize], 0, at).unwrap();
        }
        let streaks: i64 = store.rays_sum("SELECT COUNT(*) FROM rays_events WHERE kind = 'streak' AND account = ?1", [maya]).unwrap();
        assert_eq!(streaks, 1);
    }
}
