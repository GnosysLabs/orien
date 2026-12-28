//! Rays: points for social activity, spent in the Rays shop.
//!
//! Most Rays come from what other people do with what you post: a repost,
//! a reply, a reaction, a new follower. A few come from posting and
//! replying yourself, a little from the group chat, and a bonus from
//! showing up seven days in a row.
//!
//! Both people need a verified wallet. OrienBot, suspended accounts and
//! accounts banned from chat cannot earn or give Rays.
//! Each action counts once per person per post. Each person may give
//! another at most 3 Rays a day, and everyone earns at most 30 Rays a day
//! plus any streak bonus.
//!
//! Crews (crews.rs) give Rays too, for weekly goals met and new miners
//! brought in, outside the daily caps and with a weekly cap of their own.
//! The lucky wheel (wheel.rs) gives Rays outside the daily caps as well: its
//! spins are limited by hours mined. Wheel Rays don't count toward the
//! streak or the Sunday card, which stay about taking part. Orien battles
//! (battle/adventure.rs) pay the same way, outside the daily cap on social
//! Rays and the streak, within a daily game cap of their own. The Carnival
//! Arena (battle/arena.rs) pays one reward a season, outside the caps, to
//! someone able to earn battle Rays.
//!
//! Each new reward and its spendable balance update are one atomic insert.
//! A removed action cannot earn again. On upgrade, pending rewards are
//! checked once before release. Each Sunday at 00:00 UTC OrienBot tells the group chat
//! how the week went.
//!
//! Settled Rays are spent in the shop (shop.rs), on adopting and feeding
//! an Orien (pets.rs), on super reactions (supers.rs) and in mini apps,
//! where they go to the app's developer (app_rays.rs): the one way Rays move
//! from one person to another. They are never paid out in ORN: cashing out
//! ended in December 2026. The Rays wallet (--rays-wallet) still settles
//! shop orders paid in ORN before the shop took Rays only, pays back what
//! they couldn't give, and finishes any payment owed from before (old cash
//! outs and the X campaign's claims).
//!
//! Amounts here are in hundredths of a Ray, so 0.25 and 0.5 stay whole.

use crate::api::{App, Failure};
use crate::store::{Store, now, orn};
use anyhow::{Result, ensure};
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
/// ORN units in a hundredth of a Ray at the old cash-out rate, 10 Rays to
/// the ORN. Only weekly cards for phone apps that show ORN still use it.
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
/// What phone apps from before cash outs ended still read as the payout
/// minimum. Nothing is paid out.
const OLD_PAYOUT_MIN: i64 = 50 * RAY;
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
    /// Your crew met a weekly goal (crews.rs). The target is the crew week
    /// times ten plus the goal's number.
    CrewGoal,
    /// Someone you brought into your crew counted as a new miner, and gave
    /// it (crews.rs). The target is the crew.
    CrewInvite,
    /// A lucky wheel prize (wheel.rs). The target is the spin.
    Wheel,
    /// Rays from Orien battles (battle/adventure.rs): first clears and the
    /// daily goal, paid within the game's own daily cap. The target is the
    /// payment.
    Battle,
    /// A Carnival Arena season reward (battle/arena.rs), paid once the
    /// season has ended, outside the daily caps. The target is the season.
    Arena,
    /// The day's trades goal was met and its reward claimed
    /// (trades_goal.rs), outside the daily caps. The target is the UTC day.
    TradesGoal,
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
            Kind::CrewGoal => "crew_goal",
            Kind::CrewInvite => "crew_invite",
            Kind::Wheel => "wheel",
            Kind::Battle => "battle",
            Kind::Arena => "arena",
            Kind::TradesGoal => "trades_goal",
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
            "crew_goal" => Kind::CrewGoal,
            "crew_invite" => Kind::CrewInvite,
            "wheel" => Kind::Wheel,
            "battle" => Kind::Battle,
            "arena" => Kind::Arena,
            "trades_goal" => Kind::TradesGoal,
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
            // Set by crews.rs, wheel.rs and battles, which give them with `rays_grant`.
            Kind::CrewGoal | Kind::CrewInvite | Kind::Wheel | Kind::Battle | Kind::Arena | Kind::TradesGoal => 0,
        }
    }

    fn chat(self) -> bool {
        matches!(self, Kind::ChatReply | Kind::ChatReaction)
    }

    /// Earned from your own doing, not given by someone else.
    fn own(self) -> bool {
        matches!(self, Kind::Post | Kind::Reply | Kind::Streak | Kind::CrewGoal | Kind::Wheel | Kind::Battle | Kind::Arena | Kind::TradesGoal)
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
             -- Credit only newly inserted events. Duplicate actions ignored by
             -- the unique constraint never fire this trigger. This also works
             -- inside a transaction owned by the action granting the reward.
             CREATE TRIGGER IF NOT EXISTS credit_new_rays AFTER INSERT ON rays_events
             WHEN NEW.status = 'settled'
             BEGIN
                 INSERT INTO rays_balances (account, carry, total) VALUES (NEW.account, NEW.amount, NEW.amount)
                 ON CONFLICT(account) DO UPDATE SET carry = carry + NEW.amount, total = total + NEW.amount;
             END;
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
        if self.is_suspended(account)? || self.broadly_banned(account)? {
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

    /// What `account` earned on UTC day `day`, not counting the streak,
    /// crew Rays (which have their own weekly cap), lucky wheel prizes,
    /// battle Rays (which have their own daily cap), Carnival Arena
    /// season rewards or the trades goal.
    fn rays_day(&self, account: i64, day: u64) -> Result<i64> {
        self.rays_sum(
            "SELECT SUM(amount) FROM rays_events WHERE account = ?1 AND day = ?2
               AND kind NOT IN ('streak', 'crew_goal', 'crew_invite', 'wheel', 'battle', 'arena', 'trades_goal') AND status != 'dropped'",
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
            "INSERT OR IGNORE INTO rays_events (account, giver, kind, target, amount, day, week, at, status) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'settled')",
            params![account, giver, kind.name(), target, amount, day, week_of(at), at],
        )?;
        // The first Ray of the day may finish a seven-day streak.
        if before < RAY && before + amount >= RAY {
            self.rays_streak(account, day, at)?;
        }
        Ok(amount)
    }

    /// Writes down Rays that another part of the Market works out itself,
    /// outside the daily caps (crews have their own). Once for each kind,
    /// account, giver and target; nothing for someone who can't earn.
    /// Gives how many hundredths it wrote down.
    pub(crate) fn rays_grant(&self, kind: Kind, account: i64, giver: i64, target: i64, amount: i64, at: u64) -> Result<i64> {
        if amount <= 0 || self.rays_why_not(account)?.is_some() {
            return Ok(0);
        }
        let added = self.db.execute(
            "INSERT OR IGNORE INTO rays_events (account, giver, kind, target, amount, day, week, at, status) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'settled')",
            params![account, giver, kind.name(), target, amount, at / DAY, week_of(at), at],
        )?;
        Ok(if added == 1 { amount } else { 0 })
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
                "INSERT OR IGNORE INTO rays_events (account, giver, kind, target, amount, day, week, at, status) VALUES (?1, ?1, 'streak', ?2, ?3, ?2, ?4, ?5, 'settled')",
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
        if self.is_suspended(account)? || self.broadly_banned(account)? {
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

    /// Old versions recorded uncredited rewards. Check those once, after
    /// the social tables exist, before the first balance can be read.
    pub(crate) fn release_pending_rays(&self) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        let pending: Vec<(i64, i64, i64, String, i64, i64)> = tx
            .prepare("SELECT id, account, giver, kind, target, amount FROM rays_events WHERE status = 'pending'")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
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
        tx.commit()?;
        Ok(())
    }

    /// Record each finished week once for the group announcement.
    pub fn rays_settle(&self, at: u64) -> Result<Vec<i64>> {
        let tx = self.db.unchecked_transaction()?;
        let weeks: Vec<i64> = tx
            .prepare("SELECT DISTINCT week FROM rays_events WHERE week < ?1 AND week NOT IN (SELECT week FROM rays_weeks) ORDER BY week")?
            .query_map([week_of(at)], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for week in &weeks {
            let (total, people): (i64, i64) = tx.query_row(
                "SELECT COALESCE(SUM(amount), 0), COUNT(DISTINCT account) FROM rays_events WHERE week = ?1 AND status != 'dropped' AND kind NOT IN ('wheel', 'battle', 'arena', 'trades_goal')",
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
             WHERE e.week = ?1 AND e.status != 'dropped' AND e.kind NOT IN ('wheel', 'battle', 'arena', 'trades_goal') GROUP BY e.account ORDER BY got DESC, a.name LIMIT ?2",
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
        // ones the old ten-to-one worth, only for phone apps from before cash
        // outs ended, which show ORN here. Current apps show the Rays.
        let worth = if paid > 0 { paid as u64 } else { (earned / RAY * RAY).max(0) as u64 * UNITS_PER_HUNDREDTH };
        Ok(Some(json!({ "orn": orn(worth), "rays": earned / RAY, "paid": paid > 0, "people": people, "top": self.rays_top(week, 3)? })))
    }

    /// What the app shows: this week's Rays, today, the streak, the
    /// balance, what earned what, shop activity and any past cash outs.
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
        let reason = self.rays_why_not(account)?;
        let shop = self.shop_activity(account)?;
        let pets = self.pet_rays_activity(account)?;
        let spotlights = self.spotlight_activity(account)?;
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
            // Read only by phone apps from before cash outs ended, which
            // break without them. Drop once those have updated.
            "rate": 10,
            "payout_min": rays(OLD_PAYOUT_MIN),
            "estimate": if owed >= OLD_PAYOUT_MIN { orn((owed / RAY * RAY) as u64 * UNITS_PER_HUNDREDTH) } else { "0".into() },
            "next_payout": week_start(week + 1),
            "settles": null,
            "hold_days": 0,
            // Rays the shop takes: settled ones.
            "spendable": rays(carry),
            "events": events,
            // Cash outs from before they ended, kept as history.
            "payouts": payouts,
            "shop": shop,
            // Adopting and food for an Orien paid with Rays (pets.rs).
            "pets": pets,
            // Shouts in the group chat (shout.rs).
            "shouts": self.shout_activity(account)?,
            // Posts put in the spotlight with Rays (spotlight.rs).
            "spotlights": spotlights,
            // Rays paid in mini apps, and got from the person's own (app_rays.rs).
            "apps": self.app_rays_activity(account)?,
            "gave": gave,
            // Super reactions sent lately, newest first, and what one costs
            // in whole Rays (supers.rs). The free accounts pay nothing.
            "supers": self.supers_sent(account)?,
            "super_price": crate::supers::SUPER_PRICE,
            "free": self.shop_free(account)?,
        }))
    }

    pub(crate) fn rays_unpaid(&self) -> Result<Vec<(i64, String, u64, u64, Option<u64>, Option<String>)>> {
        let mut query = self.db.prepare("SELECT id, wallet, amount, epoch, tried, outcome FROM rays_payouts WHERE sequence IS NULL ORDER BY id")?;
        let rows = query.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as u64, r.get::<_, i64>(3)? as u64, r.get(4)?, r.get(5)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn rays_sequences(&self) -> Result<std::collections::HashSet<u64>> {
        // The same wallet also finishes the former X campaign's claims, and
        // pays back ORN shop orders from before Rays only that couldn't be
        // given.
        let mut query = self.db.prepare(
            "SELECT sequence FROM rays_payouts WHERE sequence IS NOT NULL
             UNION SELECT sequence FROM earn_claims WHERE sequence IS NOT NULL
             UNION SELECT sequence FROM shop_refunds WHERE sequence IS NOT NULL",
        )?;
        let rows = query.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The first epoch any payment of `amount` to `wallet` was owed from the
    /// Rays wallet, over everything `rays_sequences` counts.
    pub(crate) fn rays_wallet_since(&self, wallet: &str, amount: u64) -> Result<Option<u64>> {
        Ok(self
            .db
            .query_row(
                "SELECT MIN(epoch) FROM (
                     SELECT epoch FROM rays_payouts WHERE wallet = ?1 AND amount = ?2
                     UNION ALL SELECT epoch FROM earn_claims WHERE wallet = ?1 AND ?2 = ?3
                     UNION ALL SELECT epoch FROM shop_refunds WHERE wallet = ?1 AND amount = ?2)",
                params![wallet, amount as i64, crate::earn::REWARD as i64],
                |r| r.get::<_, Option<i64>>(0),
            )?
            .map(|e| e as u64))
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
        let earned = self.rays_sum("SELECT SUM(amount) FROM rays_events WHERE week = ?1 AND status = 'settled'", [week])?;
        let earners = self.rays_sum("SELECT COUNT(DISTINCT account) FROM rays_events WHERE week = ?1 AND status = 'settled'", [week])?;
        let mut top = self.db.prepare(
            "SELECT a.name, SUM(e.amount) AS got FROM rays_events e JOIN accounts a ON a.id = e.account
             WHERE e.week = ?1 AND e.status = 'settled' GROUP BY e.account ORDER BY got DESC LIMIT 20",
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
            "week_ends": week_start(week + 1),
            "earned": rays(earned),
            "pending": 0,
            "earners": earners,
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

/// The week, payments still owed and the Rays wallet, for the dashboard.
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
    board["supers"] = app.store().supers_board()?;
    board["apps"] = app.store().app_rays_board(now())?;
    board["balance"] = json!(balance.map(orn));
    Ok(board)
}

const RETRY_AFTER: u64 = 15 * 60;
/// A payment sent is in the network's history within the hour. The founder
/// is told of one not matched to any after this long.
pub(crate) const SENT_LOST_AFTER: u64 = DAY;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PayoutAction {
    Wait,
    Resume,
    Send,
}

// After a failed send, resume once and persist the epoch, including when
// there was nothing to resume. Wait for its checkpoint before trying again.
// One that went through is never sent again by itself, however long it
// doesn't show: history is one validator's word, and a validator hiding a
// payment to its own operator would have it paid twice.
pub(crate) fn payout_action(outcome: Option<&str>, elapsed: u64, closed_until: u64) -> PayoutAction {
    match outcome {
        None => PayoutAction::Send,
        Some("failed") if elapsed >= RETRY_AFTER => PayoutAction::Resume,
        Some(state) => match state.strip_prefix("resumed:").and_then(|n| n.parse::<u64>().ok()) {
            Some(epoch) if epoch < closed_until => PayoutAction::Send,
            _ => PayoutAction::Wait,
        },
    }
}

/// What a payout that may be sent a second time turns out to need.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Again {
    /// It was paid, by this payment.
    Paid(u64),
    /// Complete history shows it was not: send it.
    Send,
    /// History can't show that yet.
    Wait,
}

/// Looks once more before a payout tried earlier (now `resumed:<epoch>`) is
/// sent a second time.
///
/// Payouts of the same amount to the same wallet can't be told apart, so one
/// may have been matched to another's payment. Each payment number is given
/// to one payout only, so if this one's payment landed and a twin has it,
/// the twin's own payment (if it landed) is left over, or a further twin's
/// is. That one may be from before this payout was owed, where its own
/// search doesn't look. So this looks from `since`, when the first of the
/// twins was owed: a payment left over there means every one of them was
/// paid, and this payout takes it. With none left over in complete history,
/// one payment fewer landed than payouts were settled or are owed, and
/// sending one is right whichever of them it was.
pub(crate) fn look_again(
    from: &orien_ledger::AccountId,
    amount: u64,
    since: u64,
    outcome: &str,
    used: &std::collections::HashSet<u64>,
    page: impl FnMut(u64) -> Option<orien_net::history::HistoryPage>,
) -> Again {
    let history = crate::envelopes::payment_history(from, amount, since, page);
    if let Some(sequence) = history.sequences.into_iter().find(|s| !used.contains(s)) {
        return Again::Paid(sequence);
    }
    match payout_action(Some(outcome), 0, history.closed_until) {
        PayoutAction::Send => Again::Send,
        _ => Again::Wait,
    }
}

/// Tells the founder of a payout stuck for a day, once ever, restarts
/// included: `outcome` is how its last try went, `elapsed` seconds ago. While it waits, so does
/// every later one of the same amount to the same wallet.
pub(crate) fn tell_if_stuck(app: &App, what: &str, wallet: &str, amount: u64, outcome: Option<&str>, elapsed: u64) {
    if elapsed < SENT_LOST_AFTER {
        return;
    }
    let text = match outcome {
        Some("sent") => "was sent a day ago or more, but the network shows no payment for it. It is never sent again by itself: check it by hand. Later ones of the same amount to that wallet wait for it",
        Some(state) if state.starts_with("resumed:") => "still waits for complete network history to show whether it was paid. Check it by hand",
        _ => return,
    };
    let said = app.store().payout_stuck(what, &format!("The {what} of {} ORN to {wallet} {text}.", orn(amount)));
    if let Err(error) = said {
        eprintln!("cannot tell that the {what} is stuck: {error:#}");
    }
}

/// `what` is paid: tells the founder, if they were told it was stuck.
pub(crate) fn tell_if_unstuck(app: &App, what: &str) {
    let said = app.store().payout_unstuck(what, &format!("The {what} is paid."));
    if let Err(error) = said {
        eprintln!("cannot tell that the {what} is paid: {error:#}");
    }
}

/// One payment owed from the Rays wallet: id, wallet, amount, the epoch
/// it was owed from, when it was last tried and how that went.
pub(crate) type Owed = (i64, String, u64, u64, Option<u64>, Option<String>);

/// How one kind of owed payment (old cash outs, shop refunds) is marked.
pub(crate) struct Book<'a> {
    pub what: &'a str,
    pub paid: fn(&Store, i64, u64) -> Result<()>,
    pub tried: fn(&Store, i64, &str) -> Result<()>,
    /// The paying wallet's payment numbers already matched to something.
    pub sequences: fn(&Store) -> Result<std::collections::HashSet<u64>>,
    /// The first epoch any payment of this amount to this wallet was owed
    /// from, over all that `sequences` counts (see `look_again`).
    pub since: fn(&Store, &str, u64) -> Result<Option<u64>>,
    /// The most the wallet pays of this in a day (see `earn::within_day`);
    /// none for people's own money going back to them, which never waits.
    pub a_day: fn(&Store, i64) -> Result<Option<u64>>,
}

/// Finishes cash outs asked for before they ended. No new ones are made.
fn pay_round(app: &App, payer: &crate::earn::Payer, from: &orien_ledger::AccountId) -> Result<()> {
    let unpaid = app.store().rays_unpaid()?;
    let book = Book { what: "payout", paid: Store::rays_paid, tried: Store::rays_tried, sequences: Store::rays_sequences, since: Store::rays_wallet_since, a_day: |_, _| Ok(Some(crate::earn::RAYS_A_DAY)) };
    pay_owed(app, payer, from, unpaid, &book)
}

/// Pays what is owed from the Rays wallet. Each payment is first looked for
/// on the network, and one that shows there is never sent again. Nor is one
/// that was sent and doesn't show: the founder is told of it after a day. A
/// failed one is sent again only on complete history (see `look_again`). One
/// that can't be paid now is left for later and the rest go on.
pub(crate) fn pay_owed(app: &App, payer: &crate::earn::Payer, from: &orien_ledger::AccountId, unpaid: Vec<Owed>, book: &Book) -> Result<()> {
    if unpaid.is_empty() {
        return Ok(());
    }
    let network = app.payments();
    let mut used = (book.sequences)(&app.store())?;
    let mut resumed_epoch = None;
    let mut pending = std::collections::HashSet::new();
    let mut short = 0;
    for (id, wallet, amount, epoch, tried, outcome) in unpaid {
        // Reconcile the oldest first so a later payout of the same amount
        // cannot claim its payment.
        if pending.contains(&(wallet.clone(), amount)) {
            continue;
        }
        let to = match crate::referrals::address_id(&wallet) {
            Ok(to) => to,
            Err(error) => {
                eprintln!("{} {id} can't be paid to {wallet}: {error:#}", book.what);
                continue;
            }
        };
        let history = crate::envelopes::payment_history(from, amount, epoch, |start| network.earnings(&to, start));
        if let Some(sequence) = history.sequences.into_iter().find(|s| !used.contains(s)) {
            (book.paid)(&app.store(), id, sequence)?;
            tell_if_unstuck(app, &format!("{} {id}", book.what));
            used.insert(sequence);
            continue;
        }
        pending.insert((wallet.clone(), amount));
        let elapsed = now().saturating_sub(tried.unwrap_or(0));
        tell_if_stuck(app, &format!("{} {id}", book.what), &wallet, amount, outcome.as_deref(), elapsed);
        match payout_action(outcome.as_deref(), elapsed, history.closed_until) {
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
        if let Some(outcome) = outcome.as_deref() {
            let since = (book.since)(&app.store(), &wallet, amount)?.unwrap_or(epoch).min(epoch);
            match look_again(from, amount, since, outcome, &used, |start| network.earnings(&to, start)) {
                Again::Paid(sequence) => {
                    (book.paid)(&app.store(), id, sequence)?;
                    tell_if_unstuck(app, &format!("{} {id}", book.what));
                    used.insert(sequence);
                    continue;
                }
                Again::Wait => continue,
                Again::Send => {}
            }
        }
        let spendable = network.spendable(from)?;
        if spendable < amount.saturating_add(network.payment_fee(amount)) {
            short += 1;
            continue;
        }
        let a_day = (book.a_day)(&app.store(), id)?;
        if !crate::earn::within_day(app, from, book.what, a_day, amount)? {
            continue;
        }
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
    ensure!(short == 0, "the paying wallet is too short of ORN for {short} of what it owes ({})", book.what);
    Ok(())
}

/// Settles each week once it is over, tells the group chat, and pays what
/// is still owed from before, every 30 seconds. The Rays wallet was the X
/// promo's: any X promo reward still owed is paid from it too.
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
            // ORN shop orders from before the shop took Rays only were paid
            // into this wallet: give what they bought, and pay back what
            // couldn't be given.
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
        assert_eq!(payout_action(Some("sent"), SENT_LOST_AFTER - 1, 12), Wait);
        assert_eq!(payout_action(Some("sent"), SENT_LOST_AFTER, 12), Wait, "never by itself");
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

    /// Rays wallet payouts of 1 ORN to one wallet, over a fake network.
    struct Payouts {
        app: App,
        network: Arc<crate::wallets::Fake>,
        payer: crate::earn::Payer,
        from: orien_ledger::AccountId,
        account: i64,
    }

    const TO: [u8; 32] = [0xb0; 32];

    impl Payouts {
        fn new(name: &str) -> Payouts {
            let folder = std::env::temp_dir().join(format!("rays-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            let network = Arc::new(crate::wallets::Fake::default());
            *network.epoch.lock().unwrap() = 20;
            let store = Store::in_memory().unwrap();
            let account = store.create_account("Maya", "maya").unwrap().id;
            let app = App::new(store, crate::images::Folder::open(&folder).unwrap(), "https://orien.network", true, crate::mail::Mailer::log_only(), crate::screen::Screener::off(), network.clone(), &"0".repeat(64)).unwrap();
            let payer = crate::earn::Payer { program: "/usr/bin/true".into(), wallet: folder.join("w"), genesis: folder.join("g"), home: folder.clone() };
            Payouts { app, network, payer, from: orien_crypto::Hash32([9; 32]), account }
        }

        fn owe(&self, week: i64, epoch: u64, outcome: Option<&str>, sequence: Option<u64>) -> i64 {
            let store = self.app.store();
            store
                .db
                .execute(
                    "INSERT INTO rays_payouts (account, wallet, week, rays, amount, epoch, created, tried, outcome, sequence) VALUES (?1, ?2, ?3, 1, ?4, ?5, 1, 1, ?6, ?7)",
                    params![self.account, hex::encode(TO), week, UNIT as i64, epoch as i64, outcome, sequence.map(|s| s as i64)],
                )
                .unwrap();
            store.db.last_insert_rowid()
        }

        fn landed(&self, payments: &[(u64, u64)]) {
            let to = orien_crypto::Hash32(TO);
            *self.network.history.lock().unwrap() = Some(payments.iter().map(|(seq, epoch)| (to, self.from, *seq, UNIT, *epoch)).collect());
        }

        fn round(&self) {
            pay_round(&self.app, &self.payer, &self.from).unwrap();
        }

        fn row(&self, id: i64) -> (Option<String>, Option<i64>) {
            self.app.store().db.query_row("SELECT outcome, sequence FROM rays_payouts WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap()
        }
    }

    #[test]
    fn a_payout_sent_long_ago_that_doesnt_show_is_never_sent_again_by_itself() {
        let p = Payouts::new("lost");
        p.owe(1, 10, Some("sent"), Some(6));
        let lost = p.owe(2, 12, Some("sent"), None);
        let later = p.owe(3, 13, None, None);
        p.landed(&[(6, 12)]);
        for epoch in [20, 21, 40] {
            *p.network.epoch.lock().unwrap() = epoch;
            p.round();
            assert_eq!((p.row(lost), p.row(later)), ((Some("sent".into()), None), (None, None)), "epoch {epoch}");
        }
        let next = || p.app.store().next_payout_alert().unwrap();
        let (told, text) = next().expect("the founder is told");
        assert!(text.starts_with(&format!("🔴 The payout {lost} of 1 ORN")), "{text}");
        p.app.store().payout_alert_sent(told).unwrap();
        p.round();
        assert!(next().is_none(), "once");
        // It shows after all: settled, and the next one goes.
        p.landed(&[(6, 12), (7, 21)]);
        p.round();
        assert_eq!((p.row(lost).1, p.row(later).0.as_deref()), (Some(7), Some("sent")));
        assert_eq!(next().unwrap().1, format!("🟢 The payout {lost} is paid."));
    }

    #[test]
    fn a_failed_payout_is_sent_again_only_on_complete_history() {
        let p = Payouts::new("failed");
        let failed = p.owe(1, 12, Some("failed"), None);
        p.landed(&[]);
        p.round();
        p.round();
        assert_eq!(p.row(failed).0.as_deref(), Some("resumed:20"), "epoch 20 isn't over");
        *p.network.epoch.lock().unwrap() = 21;
        p.round();
        assert_eq!(p.row(failed), (Some("sent".into()), None));
    }

    #[test]
    fn a_payout_whose_payment_a_twin_took_is_never_paid_twice() {
        // Both landed: 5 for the first and 6 for the second, but the first
        // was matched to 6. Payment 5 is from before the second was owed.
        let p = Payouts::new("twin");
        p.owe(1, 10, Some("sent"), Some(6));
        let second = p.owe(2, 12, Some("failed"), None);
        p.landed(&[(5, 11), (6, 12)]);
        p.round();
        *p.network.epoch.lock().unwrap() = 21;
        p.round();
        assert_eq!(p.row(second), (Some("resumed:20".into()), Some(5)), "takes what is left over, and nothing is sent");
        // With no history to look in, nothing is sent either.
        let p = Payouts::new("blind");
        let only = p.owe(1, 10, Some("failed"), None);
        p.round();
        *p.network.epoch.lock().unwrap() = 40;
        p.round();
        assert_eq!(p.row(only).0.as_deref(), Some("resumed:20"));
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
        // Unreleased events from the old server still get their final check.
        store.db.execute(
            "INSERT INTO rays_events (account, giver, kind, target, amount, day, week, at, status)
             VALUES (?1, ?2, 'got_repost', 1000000, 300, ?3, ?4, ?5, 'pending')",
            params![maya, ids[1], at / DAY, week_of(at), at],
        ).unwrap();
        store.release_pending_rays().unwrap();
        let week = week_of(at);
        let after = week_start(week + 1) + 60;
        assert_eq!(store.rays_settle(after).unwrap(), vec![week]);
        let dropped: i64 = store.rays_sum("SELECT COUNT(*) FROM rays_events WHERE status = 'dropped' AND reason = 'post removed'", []).unwrap();
        assert_eq!(dropped, 1);
        let status = store.rays_status(maya, after, true).unwrap();
        assert_eq!(status["pending"], 0.0);
        assert_eq!(status["balance"], 1.0);
        assert!(store.rays_unpaid().unwrap().is_empty(), "nothing is paid by itself");
        assert!(store.rays_settle(after).unwrap().is_empty(), "a week settles once");
    }

    #[test]
    fn a_settled_week_is_told_and_rays_are_never_paid_out() {
        let store = Store::in_memory().unwrap();
        let at = now();
        let [maya] = people(&store, &["maya"])[..] else { panic!() };
        store.db.execute("INSERT INTO rays_balances (account, carry, total) VALUES (?1, 7350, 7350)", [maya]).unwrap();
        store
            .db
            .execute(
                "INSERT INTO rays_events (account, giver, kind, target, amount, day, week, at, status) VALUES (?1, ?1, 'streak', 1, 500, 1, ?2, ?3, 'pending')",
                params![maya, week_of(at) - 1, (at - 60) as i64],
            )
            .unwrap();
        store.release_pending_rays().unwrap();
        store.release_pending_rays().unwrap();
        let weeks = store.rays_settle(at).unwrap();
        assert_eq!(weeks.len(), 1);
        assert!(store.rays_unpaid().unwrap().is_empty(), "no automatic payout");
        let message = store.rays_announce(weeks[0]).unwrap().unwrap();
        assert!(store.rays_announce(weeks[0]).unwrap().is_none(), "told once");
        let card = store.room_rays(message).unwrap().unwrap();
        assert_eq!(card["rays"], 5);
        assert_eq!(card["top"][0]["name"], "maya");
        // 73.5 + 5 = 78.5 settled Rays, for the shop only.
        let status = store.rays_status(maya, at, true).unwrap();
        assert_eq!(status["spendable"], 78.5);
        assert!(status.get("cash_out").is_none(), "nothing offers a cash out");
        assert!(store.rays_unpaid().unwrap().is_empty());
    }

    #[test]
    fn a_cash_out_asked_for_before_they_ended_is_still_paid_and_shown() {
        let store = Store::in_memory().unwrap();
        let at = now();
        let [maya] = people(&store, &["maya"])[..] else { panic!() };
        store
            .db
            .execute(
                "INSERT INTO rays_payouts (account, wallet, week, rays, amount, epoch, created) VALUES (?1, 'w', 1, 7800, ?2, 7, ?3)",
                params![maya, (78 * UNIT / 10) as i64, at as i64],
            )
            .unwrap();
        let unpaid = store.rays_unpaid().unwrap();
        assert_eq!(unpaid.len(), 1, "the payer finishes it");
        assert_eq!(unpaid[0].2, 78 * UNIT / 10);
        assert_eq!(unpaid[0].3, 7, "searched for from the epoch it was asked at");
        let status = store.rays_status(maya, at, true).unwrap();
        assert_eq!(status["payouts"][0]["status"], "paying");
        store.rays_paid(unpaid[0].0, 3).unwrap();
        assert!(store.rays_unpaid().unwrap().is_empty());
        assert_eq!(store.rays_status(maya, at, true).unwrap()["payouts"][0]["status"], "paid");
    }

    #[test]
    fn rays_are_immediately_spendable_once_even_if_a_follow_is_reversed() {
        let store = Store::in_memory().unwrap();
        let [maya, sam] = people(&store, &["maya", "sam"])[..] else { panic!() };
        let at = now();
        store.db.execute("INSERT INTO follows (follower, followed, at) VALUES (?1, ?2, ?3)", params![sam, maya, at as i64]).unwrap();
        store.rays_note(Kind::GotFollow, maya, sam, 0, at).unwrap();
        let status = store.rays_status(maya, at, true).unwrap();
        assert_eq!(status["hold_days"], 0);
        assert_eq!(status["spendable"], 1.0);
        store.db.execute("DELETE FROM follows WHERE follower=?1 AND followed=?2", params![sam, maya]).unwrap();
        assert_eq!(store.rays_note(Kind::GotFollow, maya, sam, 0, at).unwrap(), 0);
        store.release_pending_rays().unwrap();
        let status = store.rays_status(maya, at, true).unwrap();
        assert_eq!(status["pending"], 0.0);
        assert_eq!(status["balance"], 1.0);
        assert_eq!(store.rays_board(at).unwrap()["earned"], 1.0);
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
