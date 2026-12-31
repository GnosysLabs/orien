//! Crews share seven weekly mining and staking goals. The week starts Monday
//! at 00:00 UTC. Only active members who joined by completion earn Rays.
//! Invite and goal grants share a 700 Ray cap.
//! See weekly.rs for participation, milestones and final settlement.
mod weekly;

use crate::api::{App, Failure, refused, screened};
use crate::explorer::Mined;
use crate::rays::{Kind, RAY};
use crate::store::{Store, now, random};
use anyhow::{Result, bail, ensure};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;
const WEEK: u64 = 7 * DAY;
pub const MIN_NAME: usize = 3;
pub const MAX_NAME: usize = 24;
pub const MAX_MOTTO: usize = 80;
/// Weekly goals completed over a crew's life, and the seats they open. A
/// crew of three that never recruits can meet six of the seven goals, so
/// every level is in reach of a small crew.
pub const LEVELS: [(i64, usize); 4] = [(0, 10), (5, 20), (15, 30), (40, 50)];
/// What a new member must do, and how soon.
pub const RECRUIT_HOURS: i64 = 10;
const RECRUIT_DAYS: u64 = 7;
/// How new an account must be to count as a new member when it joins.
const NEW_ACCOUNT: u64 = 12 * HOUR;
const RECRUITS_A_WEEK: i64 = 10;
/// Waiting time before joining or starting another crew after leaving one.
pub const SWITCH_WAIT: u64 = 7 * DAY;
/// Mining hours in a week that make a member active.
pub const ACTIVE_HOURS: i64 = 3;
/// Crew Rays one person can get in a week, in hundredths.
pub const WEEKLY_CAP: i64 = 700 * RAY;
pub const INVITER_RAYS: i64 = 50 * RAY;
/// Members a crew needs before the goals other than recruiting count.
const GOAL_MEMBERS: usize = 3;
/// ORN's smallest units in one ORN.
const ORN: u64 = 1_000_000_000;
/// Stake held all week that counts: a member with this much is active,
/// and a validator with this much behind it from the crew is backed.
pub const STAKE_COUNTS: u64 = 100 * ORN;
/// Stay staked: this much per member, held all week, by at least
/// `GOAL_MEMBERS` members holding `STAKE_COUNTS` or more.
pub const STAKE_PER_MEMBER: u64 = 500 * ORN;
/// Back multiple validators: this many validators backed, none holding more than
/// half of what the crew holds (two thirds when two); fewer while the network has fewer that
/// people stake behind, but never under two.
pub const SPREAD_VALIDATORS: usize = 3;
/// Monthly milestone: this much new stake per member, in by the last three days
/// of the week and kept to its end, above the most each had staked in the
/// week before (so unstaking and staking again adds nothing).
pub const MORE_PER_MEMBER: u64 = 100 * ORN;
const MORE_KEPT: u64 = 3 * DAY;
/// Mining hours kept.
const KEEP: u64 = 15 * DAY;
/// Crews in the public list.
const LIST: usize = 60;
/// Crews on the leaderboard.
const BOARD: usize = 100;

/// Every Lucide icon a crew can pick as its glyph, one name a line (from the
/// wallet's @lucide/svelte). EMBLEMS are the ones the picker shows first.
const GLYPHS: &str = include_str!("crew_glyphs.txt");

fn known_glyph(name: &str) -> bool {
    !name.is_empty() && GLYPHS.lines().any(|line| line == name)
}

pub const EMBLEMS: &[&str] = &["moon", "flame", "zap", "pickaxe", "gem", "mountain", "rocket", "star", "sun", "waves", "leaf", "crown", "shield", "anchor", "cpu", "atom"];
/// Background colours for the emblem's hexagon, picked from the start.
pub const COLOURS: &[&str] = &["violet", "blue", "teal", "green", "amber", "orange", "rose", "pearl"];

/// The weekly goals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    Recruit = 1,
    Together = 2,
    Clock = 3,
    Participation = 4,
    StakeHold = 5,
    StakeSpread = 6,
    Returning = 7,
    // Extra tiers of Welcome and Keep it going. Each has its own grant key.
    WelcomeThree = 8,
    WelcomeBack = 9,
}

impl Goal {
    pub const ALL: [Goal; 7] = [Goal::Recruit, Goal::Together, Goal::Clock, Goal::Participation, Goal::StakeHold, Goal::StakeSpread, Goal::Returning];

    // Stable API keys are also used to select icons in the Live bundle.
    pub fn name(self) -> &'static str {
        match self {
            Goal::Recruit | Goal::WelcomeThree => "recruit",
            Goal::Together => "together",
            Goal::Clock => "clock",
            Goal::Participation => "full_house",
            Goal::StakeHold => "stake_hold",
            Goal::StakeSpread => "stake_spread",
            Goal::Returning | Goal::WelcomeBack => "stake_more",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Goal::Recruit => "Welcome new members",
            Goal::WelcomeThree => "Welcome three new members",
            Goal::WelcomeBack => "Three newcomers returned",
            Goal::Together => "Pool your hours",
            Goal::Clock => "Cover all 24 hours",
            Goal::Participation => "Everyone counts",
            Goal::StakeHold => "Stay staked",
            Goal::StakeSpread => "Back multiple validators",
            Goal::Returning => "Keep it going",
        }
    }

    /// Each active member's Rays, in hundredths.
    pub fn rays(self) -> i64 {
        match self {
            Goal::Recruit => 50 * RAY,
            Goal::WelcomeThree => 100 * RAY,
            Goal::WelcomeBack => 150 * RAY,
            Goal::Together => 40 * RAY,
            Goal::Clock => 20 * RAY,
            Goal::Participation => 30 * RAY,
            Goal::StakeHold => 60 * RAY,
            Goal::StakeSpread => 60 * RAY,
            Goal::Returning => 60 * RAY,
        }
    }

    fn from(n: i64) -> Option<Goal> {
        Goal::ALL.into_iter().chain([Goal::WelcomeThree, Goal::WelcomeBack]).find(|g| *g as i64 == n)
    }
}

/// Monday-to-Sunday weeks, numbered from the one 1970 began in.
pub fn crew_week(at: u64) -> i64 {
    ((at / DAY) as i64 + 3) / 7
}

/// When crew week `week` begins: 00:00 UTC on its Monday.
pub fn crew_week_start(week: i64) -> u64 {
    ((week * 7 - 3).max(0) as u64) * DAY
}

pub fn level_for(goals: i64) -> usize {
    LEVELS.iter().filter(|(needed, _)| goals >= *needed).count()
}

pub fn seats(level: usize) -> usize {
    LEVELS[level.clamp(1, LEVELS.len()) - 1].1
}

/// A crew's name, tidied, or why it can't be used.
pub fn crew_name_checked(name: &str) -> Result<String> {
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let length = name.chars().count();
    ensure!(length >= MIN_NAME, "a crew's name needs at least {MIN_NAME} characters");
    ensure!(length <= MAX_NAME, "a crew's name is at most {MAX_NAME} characters");
    ensure!(name.chars().all(|c| c.is_alphanumeric() || " '-.&!".contains(c)), "a crew's name can hold letters, numbers, spaces and ' - . & !");
    ensure!(name.chars().any(char::is_alphanumeric), "a crew's name needs a letter or number");
    Ok(name)
}

pub fn motto_checked(motto: &str) -> Result<String> {
    let motto: String = motto.split_whitespace().collect::<Vec<_>>().join(" ");
    ensure!(motto.chars().count() <= MAX_MOTTO, "a motto is at most {MAX_MOTTO} characters");
    ensure!(!motto.chars().any(char::is_control), "a motto can't hold control characters");
    Ok(motto)
}

fn tag_checked(tag: &str) -> Result<String> {
    let tag = tag.trim().to_uppercase();
    ensure!((2..=4).contains(&tag.chars().count()) && tag.chars().all(|c| c.is_ascii_alphanumeric()), "a crew tag is 2 to 4 letters or numbers");
    Ok(tag)
}

/// The address part made from a name: night-owls.
fn slug_of(name: &str) -> String {
    let mut slug = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-').chars().take(30).collect::<String>().trim_matches('-').to_string();
    if slug.is_empty() { "crew".into() } else { slug }
}

/// The invite code in a pasted link or code: 8 hex characters.
pub fn invite_code(text: &str) -> Option<String> {
    let text = text.trim();
    let code = match text.find("i=") {
        Some(at) => &text[at + 2..],
        None => text.rsplit('/').next().unwrap_or(text),
    };
    let code: String = code.chars().take_while(char::is_ascii_hexdigit).collect::<String>().to_uppercase();
    (code.len() == 8).then_some(code)
}

/// How someone joins: by a member's invite code, or the Join button of a
/// public crew (by its address part).
pub enum Join<'a> {
    Link(&'a str),
    Public(&'a str),
}

/// What a member's crew is: its id, chat group, name and level.
struct Crew {
    id: i64,
    name: String,
    slug: String,
    group: Option<i64>,
    level: usize,
    public: bool,
}

impl Store {
    pub(crate) fn create_crew_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS crews (
                 id INTEGER PRIMARY KEY,
                 name TEXT NOT NULL,
                 -- The address part of its page: orien.network/c/<slug>.
                 slug TEXT NOT NULL UNIQUE,
                 motto TEXT NOT NULL DEFAULT '',
                 emblem TEXT NOT NULL,
                 -- Listed with a Join button, or by invite link only.
                 public INTEGER NOT NULL DEFAULT 1,
                 founder INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
                 -- Its chat, a private group.
                 grp INTEGER REFERENCES chat_groups(id) ON DELETE SET NULL,
                 created INTEGER NOT NULL,
                 -- From weekly goals completed: 1 to 4. Never goes down.
                 level INTEGER NOT NULL DEFAULT 1,
                 -- Level 2 and up: a short tag. Any level: the emblem's colour.
                 tag TEXT,
                 colour TEXT
             );
             CREATE UNIQUE INDEX IF NOT EXISTS crews_name ON crews (lower(name));
             CREATE INDEX IF NOT EXISTS crews_group ON crews (grp);
             -- One crew per account.
             CREATE TABLE IF NOT EXISTS crew_members (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 crew INTEGER NOT NULL REFERENCES crews(id) ON DELETE CASCADE,
                 admin INTEGER NOT NULL DEFAULT 0,
                 joined INTEGER NOT NULL,
                 -- Whose link they came by (none: the Join button, or started it).
                 inviter INTEGER REFERENCES accounts(id) ON DELETE SET NULL
             );
             CREATE INDEX IF NOT EXISTS crew_members_by_crew ON crew_members (crew, joined);
             -- The crew each account last left, and when: another crew waits 7 days.
             CREATE TABLE IF NOT EXISTS crew_departures (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 crew INTEGER NOT NULL,
                 name TEXT NOT NULL,
                 left INTEGER NOT NULL
             );
             -- Each member's invite code, kept from crew to crew.
             CREATE TABLE IF NOT EXISTS crew_links (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 code TEXT NOT NULL UNIQUE
             );
             -- Brand-new accounts that joined by a member's link: each once, ever.
             -- status: mining (qualifying), counted, expired, left,
             -- or shared (one internet connection already counted in the crew).
             CREATE TABLE IF NOT EXISTS crew_recruits (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 crew INTEGER NOT NULL,
                 inviter INTEGER,
                 joined INTEGER NOT NULL,
                 connection TEXT,
                 status TEXT NOT NULL DEFAULT 'mining',
                 counted INTEGER,
                 week INTEGER
             );
             CREATE INDEX IF NOT EXISTS crew_recruits_by_crew ON crew_recruits (crew, status, week);
             CREATE INDEX IF NOT EXISTS crew_recruits_by_inviter ON crew_recruits (inviter);
             -- The checkpoints read, with what the middle miner earned in each.
             CREATE TABLE IF NOT EXISTS crew_epochs (
                 epoch INTEGER PRIMARY KEY,
                 time INTEGER NOT NULL,
                 median INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS crew_epochs_by_time ON crew_epochs (time);
             -- Mining hours: checkpoints that paid an account, from wallets it
             -- verified before anyone else, and what they paid.
             CREATE TABLE IF NOT EXISTS crew_hours (
                 account INTEGER NOT NULL,
                 epoch INTEGER NOT NULL,
                 time INTEGER NOT NULL,
                 amount INTEGER NOT NULL,
                 PRIMARY KEY (account, epoch)
             );
             CREATE INDEX IF NOT EXISTS crew_hours_by_time ON crew_hours (time, account);
             CREATE TABLE IF NOT EXISTS crew_state (
                 id INTEGER PRIMARY KEY CHECK (id = 1),
                 -- The newest checkpoint read.
                 epoch INTEGER NOT NULL
             );
             -- Goals met, by crew week (from Monday).
             CREATE TABLE IF NOT EXISTS crew_goals (
                 crew INTEGER NOT NULL REFERENCES crews(id) ON DELETE CASCADE,
                 week INTEGER NOT NULL,
                 goal INTEGER NOT NULL,
                 met INTEGER NOT NULL,
                 -- OrienBot's line in the group chat about it.
                 room_message INTEGER,
                 PRIMARY KEY (crew, week, goal)
             );
             CREATE INDEX IF NOT EXISTS crew_goals_by_message ON crew_goals (room_message);
             -- Crew Rays given, by crew week, for the weekly cap. kind: goal
             -- (about week * 10 + goal) or invite (about the new member).
             CREATE TABLE IF NOT EXISTS crew_rays (
                 account INTEGER NOT NULL,
                 kind TEXT NOT NULL,
                 about INTEGER NOT NULL,
                 crew INTEGER NOT NULL,
                 week INTEGER NOT NULL,
                 amount INTEGER NOT NULL,
                 at INTEGER NOT NULL,
                 PRIMARY KEY (account, kind, about)
             );
             CREATE INDEX IF NOT EXISTS crew_rays_by_week ON crew_rays (account, week);
             -- Epoch starts whose stake was read, and when.
             CREATE TABLE IF NOT EXISTS crew_stake_epochs (
                 epoch INTEGER PRIMARY KEY,
                 time INTEGER NOT NULL,
                 -- Validators anyone had stake behind (other than their own).
                 validators INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX IF NOT EXISTS crew_stake_epochs_by_time ON crew_stake_epochs (time);
             -- Latest delegation targets, including ones no crew member backs yet.
             CREATE TABLE IF NOT EXISTS crew_stake_options (
                 epoch INTEGER NOT NULL,
                 validator TEXT NOT NULL,
                 PRIMARY KEY (epoch, validator)
             );
             -- Crew members' stake at each read, by validator (its operator's
             -- address), from wallets they verified before anyone else.
             -- A member missing from a read had nothing staked.
             CREATE TABLE IF NOT EXISTS crew_stakes (
                 account INTEGER NOT NULL,
                 epoch INTEGER NOT NULL,
                 validator TEXT NOT NULL,
                 amount INTEGER NOT NULL,
                 PRIMARY KEY (account, epoch, validator)
             );
             CREATE INDEX IF NOT EXISTS crew_stakes_by_epoch ON crew_stakes (epoch);
             CREATE TABLE IF NOT EXISTS crew_retained (
                 account INTEGER PRIMARY KEY REFERENCES crew_recruits(account) ON DELETE CASCADE,
                 crew INTEGER NOT NULL REFERENCES crews(id) ON DELETE CASCADE,
                 week INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS crew_retained_by_crew ON crew_retained(crew);
             CREATE TABLE IF NOT EXISTS crew_active (
                 crew INTEGER NOT NULL REFERENCES crews(id) ON DELETE CASCADE,
                 week INTEGER NOT NULL,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 PRIMARY KEY (crew, week, account)
             );
             CREATE TABLE IF NOT EXISTS crew_network (
                 epoch INTEGER PRIMARY KEY REFERENCES crew_epochs(epoch) ON DELETE CASCADE,
                 miners INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS crew_week_stats (
                 crew INTEGER NOT NULL, week INTEGER NOT NULL, members INTEGER NOT NULL,
                 active INTEGER NOT NULL, newcomers INTEGER NOT NULL, retained_four INTEGER,
                 quiet_hours INTEGER NOT NULL, covered INTEGER NOT NULL, largest_share REAL,
                 growth INTEGER NOT NULL, PRIMARY KEY (crew, week)
             );",
        )?;
        Ok(())
    }

    fn crew_of(&self, account: i64) -> Result<Option<Crew>> {
        Ok(self
            .db
            .query_row("SELECT c.id, c.name, c.slug, c.grp, c.level, c.public FROM crew_members m JOIN crews c ON c.id = m.crew WHERE m.account = ?1", [account], |r| {
                Ok(Crew { id: r.get(0)?, name: r.get(1)?, slug: r.get(2)?, group: r.get(3)?, level: r.get::<_, i64>(4)? as usize, public: r.get(5)? })
            })
            .optional()?)
    }

    fn crew_by(&self, column: &str, value: &dyn rusqlite::ToSql) -> Result<Option<Crew>> {
        Ok(self
            .db
            .query_row(&format!("SELECT id, name, slug, grp, level, public FROM crews WHERE {column} = ?1"), [value], |r| {
                Ok(Crew { id: r.get(0)?, name: r.get(1)?, slug: r.get(2)?, group: r.get(3)?, level: r.get::<_, i64>(4)? as usize, public: r.get(5)? })
            })
            .optional()?)
    }

    /// Whether chat group `group` is a crew's.
    /// A crew chat's emblem, for drawing the chat as its crew's hexagon.
    pub(crate) fn crew_emblem_of_group(&self, group: i64) -> Result<Option<Value>> {
        Ok(self
            .db
            .query_row("SELECT emblem, colour, level FROM crews WHERE grp = ?1", [group], |r| {
                Ok(json!({ "emblem": r.get::<_, String>(0)?, "colour": r.get::<_, Option<String>>(1)?, "animated": r.get::<_, i64>(2)? >= 4 }))
            })
            .optional()?)
    }

    pub(crate) fn group_is_crew(&self, group: i64) -> Result<bool> {
        Ok(self.db.query_row("SELECT EXISTS(SELECT 1 FROM crews WHERE grp = ?1)", [group], |r| r.get(0))?)
    }

    fn crew_admin_of(&self, account: i64) -> Result<Crew> {
        let crew = self.crew_of(account)?.ok_or_else(|| anyhow::anyhow!("you aren't in a crew"))?;
        let admin: bool = self.db.query_row("SELECT admin FROM crew_members WHERE account = ?1", [account], |r| r.get(0))?;
        ensure!(admin, "only the crew's captains can do that");
        Ok(crew)
    }

    fn crew_count(&self, crew: i64) -> Result<usize> {
        Ok(self.db.query_row("SELECT COUNT(*) FROM crew_members WHERE crew = ?1", [crew], |r| r.get::<_, i64>(0))? as usize)
    }

    #[cfg(test)]
    fn crew_retained_count(&self, crew: i64) -> Result<i64> {
        Ok(self.db.query_row("SELECT COUNT(*) FROM crew_retained WHERE crew = ?1", [crew], |r| r.get(0))?)
    }

    /// The weekly goals a crew has completed in its life: up to seven a
    /// week. The extra welcome tiers (8 and 9) don't add to it.
    fn crew_goals_total(&self, crew: i64) -> Result<i64> {
        Ok(self.db.query_row("SELECT COUNT(*) FROM crew_goals WHERE crew = ?1 AND goal <= 7", [crew], |r| r.get(0))?)
    }

    fn crew_name_free(&self, name: &str, except: Option<i64>) -> Result<()> {
        let taken: bool = self.db.query_row("SELECT EXISTS(SELECT 1 FROM crews WHERE lower(name) = lower(?1) AND id IS NOT ?2)", params![name, except], |r| r.get(0))?;
        ensure!(!taken, "there's already a crew called {name}");
        Ok(())
    }

    fn crew_free_slug(&self, name: &str, except: Option<i64>) -> Result<String> {
        let base = slug_of(name);
        for n in 1.. {
            let slug = if n == 1 { base.clone() } else { format!("{base}-{n}") };
            let taken: bool = self.db.query_row("SELECT EXISTS(SELECT 1 FROM crews WHERE slug = ?1 AND id IS NOT ?2)", params![slug, except], |r| r.get(0))?;
            if !taken {
                return Ok(slug);
            }
        }
        unreachable!("some number is free")
    }

    /// When `account` may join a crew other than `crew` (or start one), if
    /// not yet.
    fn crew_wait(&self, account: i64, crew: Option<i64>, at: u64) -> Result<Option<(String, u64)>> {
        let left: Option<(i64, String, u64)> =
            self.db.query_row("SELECT crew, name, left FROM crew_departures WHERE account = ?1", [account], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
        Ok(left.filter(|(was, _, left)| Some(*was) != crew && left + SWITCH_WAIT > at).map(|(_, name, left)| (name, left + SWITCH_WAIT)))
    }

    fn crew_waited(&self, account: i64, crew: Option<i64>, at: u64) -> Result<()> {
        if let Some((name, until)) = self.crew_wait(account, crew, at)? {
            let days = until.saturating_sub(at).div_ceil(DAY);
            bail!("you left {name} lately: you can join or start another crew in {days} {}", if days == 1 { "day" } else { "days" });
        }
        Ok(())
    }

    /// Why `account` can't start a crew now, if it can't.
    fn crew_start_why_not(&self, account: i64, at: u64) -> Result<Option<String>> {
        if self.is_suspended(account)? {
            return Ok(Some("this account is suspended".into()));
        }
        if let Some(crew) = self.crew_of(account)? {
            return Ok(Some(format!("you're in {}: leave it first to start your own", crew.name)));
        }
        let handle = self.earn_handle(account)?;
        if self.earn_wallet(&handle)?.is_none() {
            return Ok(Some("verify a wallet first, under Your account › Verified wallets".into()));
        }
        Ok(self.crew_waited(account, None, at).err().map(|e| e.to_string()))
    }

    /// Starts a crew with `founder` as its captain. Gives its id.
    pub fn crew_start(&self, founder: i64, name: &str, motto: &str, emblem: &str, public: bool, at: u64) -> Result<i64> {
        let name = crew_name_checked(name)?;
        let motto = motto_checked(motto)?;
        ensure!(known_glyph(emblem), "pick one of the emblems");
        if let Some(why) = self.crew_start_why_not(founder, at)? {
            bail!(why);
        }
        self.crew_name_free(&name, None)?;
        let slug = self.crew_free_slug(&name, None)?;
        let tx = self.db.unchecked_transaction()?;
        let group = self.crew_group_start(founder, &name, at)?;
        tx.execute(
            "INSERT INTO crews (name, slug, motto, emblem, public, founder, grp, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![name, slug, motto, emblem, public, founder, group, at as i64],
        )?;
        let crew = tx.last_insert_rowid();
        tx.execute("INSERT INTO crew_members (account, crew, admin, joined) VALUES (?1, ?2, 1, ?3)", params![founder, crew, at as i64])?;
        tx.commit()?;
        Ok(crew)
    }

    /// `account`'s invite code, made the first time.
    fn crew_code(&self, account: i64) -> Result<String> {
        loop {
            if let Some(code) = self.db.query_row("SELECT code FROM crew_links WHERE account = ?1", [account], |r| r.get(0)).optional()? {
                return Ok(code);
            }
            let code = hex::encode_upper(random::<4>()?);
            self.db.execute("INSERT OR IGNORE INTO crew_links (account, code) VALUES (?1, ?2)", params![account, code])?;
        }
    }

    fn crew_link(&self, account: i64, slug: &str, origin: &str) -> Result<String> {
        Ok(format!("{}/c/{slug}?i={}", origin.trim_end_matches('/'), self.crew_code(account)?))
    }

    /// Who an invite code is, and their crew.
    fn crew_inviter(&self, code: &str) -> Result<Option<(i64, Crew)>> {
        let Some(inviter) = self.db.query_row("SELECT account FROM crew_links WHERE code = ?1", [code], |r| r.get::<_, i64>(0)).optional()? else {
            return Ok(None);
        };
        Ok(self.crew_of(inviter)?.map(|crew| (inviter, crew)))
    }

    /// `account` joins a crew. A brand-new account joining by link starts
    /// on its way to counting as a new member. Gives the crew's id.
    pub fn crew_join(&self, account: i64, how: Join, connection: Option<&str>, at: u64) -> Result<i64> {
        ensure!(!self.is_suspended(account)?, "this account is suspended");
        let (crew, inviter) = match how {
            Join::Link(code) => {
                let code = invite_code(code).ok_or_else(|| anyhow::anyhow!("paste the whole invite link, or its 8-character code"))?;
                let (inviter, crew) = self.crew_inviter(&code)?.ok_or_else(|| anyhow::anyhow!("that invite link isn't for a crew any more"))?;
                ensure!(inviter != account, "that's your own invite link: send it to a friend");
                ensure!(!self.is_suspended(inviter)?, "that invite link isn't for a crew any more");
                (crew, Some(inviter))
            }
            Join::Public(slug) => {
                let crew = self.crew_by("slug", &slug)?.ok_or_else(|| anyhow::anyhow!("there's no such crew"))?;
                ensure!(crew.public, "{} is private: it takes new members by invite link only", crew.name);
                let handle = self.earn_handle(account)?;
                ensure!(self.earn_wallet(&handle)?.is_some(), "verify a wallet first, under Your account › Verified wallets, or join with a member's invite link");
                (crew, None)
            }
        };
        if let Some(now_in) = self.crew_of(account)? {
            if now_in.id == crew.id {
                return Ok(crew.id);
            }
            bail!("you're in {}: leave it first to join another crew", now_in.name);
        }
        self.crew_waited(account, Some(crew.id), at)?;
        ensure!(self.crew_count(crew.id)? < seats(crew.level), "{} is full: no seats left", crew.name);
        let created: u64 = self.db.query_row("SELECT created FROM accounts WHERE id = ?1", [account], |r| r.get::<_, i64>(0))? as u64;
        let tx = self.db.unchecked_transaction()?;
        tx.execute("INSERT INTO crew_members (account, crew, admin, joined, inviter) VALUES (?1, ?2, 0, ?3, ?4)", params![account, crew.id, at as i64, inviter])?;
        if inviter.is_some() && at.saturating_sub(created) <= NEW_ACCOUNT {
            tx.execute(
                "INSERT OR IGNORE INTO crew_recruits (account, crew, inviter, joined, connection) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![account, crew.id, inviter, at as i64, connection],
            )?;
        }
        if let Some(group) = crew.group {
            self.crew_group_join(group, account, at)?;
            let who = self.name_of(account)?;
            let line = match inviter {
                Some(inviter) => format!("{who} joined, invited by {}", self.name_of(inviter)?),
                None => format!("{who} joined"),
            };
            self.crew_group_say(group, &line)?;
        }
        tx.commit()?;
        Ok(crew.id)
    }

    /// `by` takes `account` out of their crew: a captain removing a member,
    /// or anyone leaving. Either way another crew waits 7 days. The last
    /// captain to go hands over to whoever joined first; the last member to
    /// go ends the crew and its chat.
    pub fn crew_leave(&self, account: i64, by: i64, at: u64) -> Result<()> {
        let crew = if account == by {
            self.crew_of(account)?.ok_or_else(|| anyhow::anyhow!("you aren't in a crew"))?
        } else {
            let crew = self.crew_admin_of(by)?;
            let (theirs, admin): (Option<i64>, bool) =
                self.db.query_row("SELECT crew, admin FROM crew_members WHERE account = ?1", [account], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.unwrap_or((None, false));
            ensure!(theirs == Some(crew.id), "they aren't in your crew");
            ensure!(!admin, "a captain can't be removed: they can step down, or leave");
            crew
        };
        let tx = self.db.unchecked_transaction()?;
        tx.execute("DELETE FROM crew_members WHERE account = ?1", [account])?;
        tx.execute(
            "INSERT INTO crew_departures (account, crew, name, left) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(account) DO UPDATE SET crew = ?2, name = ?3, left = ?4",
            params![account, crew.id, crew.name, at as i64],
        )?;
        tx.execute("UPDATE crew_recruits SET status = 'left' WHERE account = ?1 AND crew = ?2 AND status = 'mining'", params![account, crew.id])?;
        if self.crew_count(crew.id)? == 0 {
            tx.execute("DELETE FROM crews WHERE id = ?1", [crew.id])?;
            if let Some(group) = crew.group {
                tx.execute("DELETE FROM chat_groups WHERE id = ?1", [group])?;
            }
            tx.commit()?;
            return Ok(());
        }
        let admins: i64 = tx.query_row("SELECT COUNT(*) FROM crew_members WHERE crew = ?1 AND admin = 1", [crew.id], |r| r.get(0))?;
        let promoted: Option<i64> = if admins == 0 {
            let first: i64 = tx.query_row("SELECT account FROM crew_members WHERE crew = ?1 ORDER BY joined, rowid LIMIT 1", [crew.id], |r| r.get(0))?;
            tx.execute("UPDATE crew_members SET admin = 1 WHERE account = ?1", [first])?;
            Some(first)
        } else {
            None
        };
        if let Some(group) = crew.group {
            let gone = self.name_of(account)?;
            let line = if account == by { format!("{gone} left") } else { format!("{} removed {gone}", self.name_of(by)?) };
            self.crew_group_leave(group, account)?;
            self.crew_group_say(group, &line)?;
            if let Some(first) = promoted {
                self.crew_group_admin(group, first, true)?;
                self.crew_group_say(group, &format!("{} is now a captain", self.name_of(first)?))?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// A captain makes another member a captain, or not. A crew keeps at
    /// least one captain.
    pub fn crew_set_admin(&self, by: i64, account: i64, on: bool) -> Result<()> {
        let crew = self.crew_admin_of(by)?;
        let theirs: Option<i64> = self.db.query_row("SELECT crew FROM crew_members WHERE account = ?1", [account], |r| r.get(0)).optional()?;
        ensure!(theirs == Some(crew.id), "they aren't in your crew");
        if !on {
            let others: i64 = self.db.query_row("SELECT COUNT(*) FROM crew_members WHERE crew = ?1 AND admin = 1 AND account != ?2", params![crew.id, account], |r| r.get(0))?;
            ensure!(others > 0, "a crew needs at least one captain");
        }
        self.db.execute("UPDATE crew_members SET admin = ?2 WHERE account = ?1", params![account, on])?;
        if let Some(group) = crew.group {
            self.crew_group_admin(group, account, on)?;
        }
        Ok(())
    }

    /// A captain changes the crew. The name is screened by the caller.
    pub fn crew_edit(&self, by: i64, edit: &CrewEdit) -> Result<()> {
        let crew = self.crew_admin_of(by)?;
        let tx = self.db.unchecked_transaction()?;
        if let Some(name) = &edit.name {
            let name = crew_name_checked(name)?;
            if name != crew.name {
                self.crew_name_free(&name, Some(crew.id))?;
                let slug = self.crew_free_slug(&name, Some(crew.id))?;
                tx.execute("UPDATE crews SET name = ?2, slug = ?3 WHERE id = ?1", params![crew.id, name, slug])?;
                if let Some(group) = crew.group {
                    self.crew_group_rename(group, &name)?;
                    self.crew_group_say(group, &format!("{} renamed the crew \u{201c}{name}\u{201d}", self.name_of(by)?))?;
                }
            }
        }
        if let Some(motto) = &edit.motto {
            tx.execute("UPDATE crews SET motto = ?2 WHERE id = ?1", params![crew.id, motto_checked(motto)?])?;
        }
        if let Some(emblem) = &edit.emblem {
            ensure!(known_glyph(emblem), "pick one of the emblems");
            tx.execute("UPDATE crews SET emblem = ?2 WHERE id = ?1", params![crew.id, emblem])?;
        }
        if let Some(public) = edit.public
            && public != crew.public
        {
            tx.execute("UPDATE crews SET public = ?2 WHERE id = ?1", params![crew.id, public])?;
            if let Some(group) = crew.group {
                let line = if public { "is now public: anyone can find it and join" } else { "is now private: invite links only" };
                self.crew_group_say(group, &format!("{} {line}", crew.name))?;
            }
        }
        if let Some(tag) = &edit.tag {
            ensure!(crew.level >= 2, "a crew tag comes at Level 2");
            let tag = if tag.trim().is_empty() { None } else { Some(tag_checked(tag)?) };
            tx.execute("UPDATE crews SET tag = ?2 WHERE id = ?1", params![crew.id, tag])?;
        }
        if let Some(colour) = &edit.colour {
            ensure!(COLOURS.contains(&colour.as_str()), "pick one of the colours");
            tx.execute("UPDATE crews SET colour = ?2 WHERE id = ?1", params![crew.id, colour])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Accounts by the wallets they verified before anyone else, leaving
    /// out suspended ones: the wallets whose mining counts for them.
    fn crew_wallet_owners(&self) -> Result<HashMap<String, i64>> {
        let mut query = self.db.prepare(
            "SELECT v.address, a.id FROM verified_wallets v JOIN accounts a ON a.id = v.account
             JOIN referral_wallets w ON w.address = v.address AND w.account = a.handle
             WHERE v.proven IS NOT NULL AND a.id NOT IN (SELECT account FROM suspended)",
        )?;
        let rows = query.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Reads the checkpoints made since last time into mining hours, then
    /// counts new members, marks goals met and gives their Rays.
    pub(crate) fn track_crew_mining(&self, mined: &Mined, at: u64) -> Result<()> {
        let last: u64 = self.db.query_row("SELECT epoch FROM crew_state WHERE id = 1", [], |r| r.get::<_, i64>(0)).optional()?.unwrap_or(0) as u64;
        let floor = at.saturating_sub(KEEP);
        if mined.upto > last {
            let owners = self.crew_wallet_owners()?;
            let tx = self.db.unchecked_transaction()?;
            for (&epoch, &time) in mined.times.range(last + 1..=mined.upto) {
                if time < floor {
                    continue;
                }
                let mut totals: HashMap<&str, u64> = HashMap::new();
                for (address, amount) in mined.by_epoch.get(&epoch).into_iter().flatten() {
                    *totals.entry(address.as_str()).or_default() += amount;
                }
                let mut paid: Vec<u64> = totals.values().copied().filter(|a| *a > 0).collect();
                paid.sort_unstable();
                let median = if paid.is_empty() { 0 } else { paid[(paid.len() - 1) / 2] };
                tx.execute("INSERT OR IGNORE INTO crew_epochs (epoch, time, median) VALUES (?1, ?2, ?3)", params![epoch as i64, time as i64, median as i64])?;
                tx.execute("INSERT OR IGNORE INTO crew_network (epoch, miners) VALUES (?1, ?2)", params![epoch, paid.len()])?;
                let mut accounts: HashMap<i64, u64> = HashMap::new();
                for (address, amount) in totals {
                    if amount > 0
                        && let Some(account) = owners.get(address)
                    {
                        *accounts.entry(*account).or_default() += amount;
                    }
                }
                for (account, amount) in accounts {
                    tx.execute(
                        "INSERT OR IGNORE INTO crew_hours (account, epoch, time, amount) VALUES (?1, ?2, ?3, ?4)",
                        params![account, epoch as i64, time as i64, amount as i64],
                    )?;
                }
            }
            tx.execute("INSERT INTO crew_state (id, epoch) VALUES (1, ?1) ON CONFLICT(id) DO UPDATE SET epoch = ?1", [mined.upto as i64])?;
            tx.execute("DELETE FROM crew_hours WHERE time < ?1", [floor as i64])?;
            tx.execute("DELETE FROM crew_epochs WHERE time < ?1", [floor as i64])?;
            tx.commit()?;
        }
        if let Some(stakes) = &mined.stakes {
            self.track_crew_stakes(stakes, at)?;
        }
        self.crew_settle(at)
    }

    /// Notes what crew members have staked behind which validators at the
    /// start of an epoch. Read again each minute, so someone who joins a
    /// crew mid-hour shows their stake at once; a read never changes what
    /// was already noted for that epoch.
    fn track_crew_stakes(&self, stakes: &crate::explorer::Stakes, at: u64) -> Result<()> {
        let owners = self.crew_wallet_owners()?;
        let members: std::collections::HashSet<i64> = self.db.prepare("SELECT account FROM crew_members")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let mut held: HashMap<(i64, &str), u64> = HashMap::new();
        for (wallet, behind) in &stakes.by_wallet {
            let Some(account) = owners.get(wallet).filter(|a| members.contains(a)) else { continue };
            for (validator, amount) in behind {
                *held.entry((*account, validator.as_str())).or_default() += amount;
            }
        }
        let tx = self.db.unchecked_transaction()?;
        let open: std::collections::HashSet<&str> =
            stakes.by_wallet.iter().flat_map(|(wallet, behind)| behind.iter().filter(move |(v, _)| v != wallet).map(|(v, _)| v.as_str())).collect();
        tx.execute("INSERT OR IGNORE INTO crew_stake_epochs (epoch, time, validators) VALUES (?1, ?2, ?3)", params![stakes.epoch as i64, at as i64, open.len() as i64])?;
        // Only surface zero balances on small networks. Keep this separate
        // from the frozen weekly count and never create a stake record for them.
        tx.execute("DELETE FROM crew_stake_options WHERE epoch < ?1", [stakes.epoch])?;
        if open.len() <= SPREAD_VALIDATORS {
            for validator in open {
                tx.execute("INSERT OR IGNORE INTO crew_stake_options VALUES (?1, ?2)", params![stakes.epoch, validator])?;
            }
        }
        for ((account, validator), amount) in held {
            tx.execute(
                "INSERT OR IGNORE INTO crew_stakes (account, epoch, validator, amount) VALUES (?1, ?2, ?3, ?4)",
                params![account, stakes.epoch as i64, validator, amount.min(i64::MAX as u64) as i64],
            )?;
        }
        let floor = at.saturating_sub(KEEP) as i64;
        tx.execute("DELETE FROM crew_stakes WHERE epoch IN (SELECT epoch FROM crew_stake_epochs WHERE time < ?1)", [floor])?;
        tx.execute("DELETE FROM crew_stake_epochs WHERE time < ?1", [floor])?;
        tx.commit()?;
        Ok(())
    }

    /// What each member of `crew` has held behind each validator all week
    /// `week` so far (since they joined, if later): the least seen at any
    /// read, so coins staked late or moved out count for nothing.
    fn crew_held(&self, crew: i64, week: i64, at: u64) -> Result<HashMap<i64, HashMap<String, u64>>> {
        let start = crew_week_start(week);
        let end = (start + WEEK).min(at + 1);
        let members: Vec<(i64, u64)> = self
            .db
            .prepare("SELECT account, joined FROM crew_members WHERE crew = ?1")?
            .query_map([crew], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut out = HashMap::new();
        for (account, joined) in members {
            if joined >= end {
                continue;
            }
            // The epoch timestamp belongs to the network, not the member.
            // A mid-hour joiner's first stake can already be recorded in the
            // epoch that began before they joined. Include that reading only
            // when it exists for this member, never an older one.
            let mut from = start.max(joined);
            if joined > start {
                from = self.db.query_row(
                    "SELECT time FROM crew_stake_epochs e WHERE e.epoch = (
                         SELECT epoch FROM crew_stake_epochs WHERE time >= ?1 AND time <= ?2 ORDER BY time DESC, epoch DESC LIMIT 1
                     ) AND EXISTS (SELECT 1 FROM crew_stakes s WHERE s.account = ?3 AND s.epoch = e.epoch)",
                    params![start, joined, account], |r| r.get(0),
                ).optional()?.unwrap_or(joined);
            }
            let reads: i64 = self.db.query_row("SELECT COUNT(*) FROM crew_stake_epochs WHERE time >= ?1 AND time < ?2", params![from, end as i64], |r| r.get(0))?;
            if reads == 0 {
                continue;
            }
            let mut query = self.db.prepare(
                "SELECT s.validator, COUNT(*), MIN(s.amount) FROM crew_stakes s JOIN crew_stake_epochs e ON e.epoch = s.epoch
                 WHERE s.account = ?1 AND e.time >= ?2 AND e.time < ?3 GROUP BY s.validator",
            )?;
            let rows = query.query_map(params![account, from, end as i64], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))?;
            let mut behind = HashMap::new();
            for row in rows {
                let (validator, seen, least) = row?;
                if seen == reads && least > 0 {
                    behind.insert(validator, least as u64);
                }
            }
            out.insert(account, behind);
        }
        Ok(out)
    }

    /// `account`'s whole stake at each read from `from` to `to`, oldest
    /// first: (when, how much).
    fn crew_stake_reads(&self, account: i64, from: u64, to: u64) -> Result<Vec<(u64, u64)>> {
        let mut query = self.db.prepare(
            "SELECT e.time, COALESCE((SELECT SUM(amount) FROM crew_stakes s WHERE s.account = ?1 AND s.epoch = e.epoch), 0)
             FROM crew_stake_epochs e WHERE e.time >= ?2 AND e.time < ?3 ORDER BY e.time",
        )?;
        let rows = query.query_map(params![account, from as i64, to as i64], |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)?.max(0) as u64)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// New stake `crew`'s members added in week `week`: for each, what they
    /// kept staked through the week's last three days (so far, while it
    /// runs) above the most they had staked from a week before it began
    /// to their first read in it.
    fn crew_stake_added(&self, crew: i64, week: i64, at: u64) -> Result<u64> {
        let start = crew_week_start(week);
        let end = start + WEEK;
        let members: Vec<(i64, u64)> = self
            .db
            .prepare("SELECT account, joined FROM crew_members WHERE crew = ?1")?
            .query_map([crew], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut added = 0u64;
        for (account, joined) in members {
            let from = start.max(joined);
            let reads = self.crew_stake_reads(account, start.saturating_sub(WEEK), end.min(at + 1))?;
            let Some(first) = reads.iter().find(|(time, _)| *time >= from).map(|(time, _)| *time) else { continue };
            let before = reads.iter().filter(|(time, _)| *time <= first).map(|(_, amount)| *amount).max().unwrap_or(0);
            let late = end - MORE_KEPT;
            let kept = if at >= late {
                reads.iter().filter(|(time, _)| *time >= late.max(from)).map(|(_, amount)| *amount).min().unwrap_or(0)
            } else {
                // Before the last three days: what's staked now.
                reads.last().map_or(0, |(_, amount)| *amount)
            };
            added += kept.saturating_sub(before);
        }
        Ok(added)
    }

    /// Counts new members who finished, marks goals met this week and last,
    /// and gives each member the Rays they're due.
    pub fn crew_settle(&self, at: u64) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        self.crew_count_recruits(at)?;
        let crews: Vec<i64> = self.db.prepare("SELECT id FROM crews")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let week = crew_week(at);
        self.db.execute("DELETE FROM crew_active WHERE week < ?1", [week - 4])?;
        for crew in crews {
            for w in [week - 1, week] {
                self.settle_week(crew, w, at)?;
            }
            self.crew_level_up(crew)?;
        }
        tx.commit()?;
        Ok(())
    }

    fn crew_count_recruits(&self, at: u64) -> Result<()> {
        let mining: Vec<(i64, i64, Option<i64>, u64, Option<String>)> = self
            .db
            .prepare("SELECT account, crew, inviter, joined, connection FROM crew_recruits WHERE status = 'mining' ORDER BY joined, account")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? as u64, r.get(4)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let week = crew_week(at);
        for (account, crew, inviter, joined, connection) in mining {
            if self.crew_of(account)?.map(|c| c.id) != Some(crew) {
                self.db.execute("UPDATE crew_recruits SET status = 'left' WHERE account = ?1", [account])?;
                continue;
            }
            if self.crew_recruit_hours(account, joined)? < RECRUIT_HOURS && self.invite_stake_hours(account, joined, at)? < 72 {
                if at > joined + RECRUIT_DAYS * DAY {
                    self.db.execute("UPDATE crew_recruits SET status = 'expired' WHERE account = ?1", [account])?;
                }
                continue;
            }
            let this_week: i64 = self.db.query_row("SELECT COUNT(*) FROM crew_recruits WHERE crew = ?1 AND status = 'counted' AND week = ?2", params![crew, week], |r| r.get(0))?;
            if this_week >= RECRUITS_A_WEEK {
                if at >= joined + RECRUIT_DAYS * DAY {
                    self.db.execute("UPDATE crew_recruits SET status = 'expired' WHERE account = ?1", [account])?;
                }
                continue;
            }
            if let Some(connection) = &connection {
                let shared: bool =
                    self.db.query_row("SELECT EXISTS(SELECT 1 FROM crew_recruits WHERE crew = ?1 AND status = 'counted' AND connection = ?2)", params![crew, connection], |r| {
                        r.get(0)
                    })?;
                if shared {
                    self.db.execute("UPDATE crew_recruits SET status = 'shared' WHERE account = ?1", [account])?;
                    continue;
                }
            }
            self.db.execute("UPDATE crew_recruits SET status = 'counted', counted = ?2, week = ?3 WHERE account = ?1", params![account, at as i64, week])?;
            if let Some(inviter) = inviter {
                self.crew_rays(inviter, Kind::CrewInvite, account, crew, week, INVITER_RAYS, at)?;
            }
            if let Some(group) = self.crew_of(account)?.and_then(|c| c.group) {
                let who = self.name_of(account)?;
                let by = match inviter {
                    Some(inviter) => format!(", invited by {}", self.name_of(inviter)?),
                    None => String::new(),
                };
                self.crew_group_say(group, &format!("🎉 {who} qualified{by}. {} newcomers this week", this_week + 1))?;
            }
        }
        Ok(())
    }

    /// Raises a crew to the level its completed goals reach. Levels only go
    /// up, so crews that rose by an earlier rule keep theirs.
    fn crew_level_up(&self, crew: i64) -> Result<()> {
        let (name, group, level): (String, Option<i64>, i64) =
            self.db.query_row("SELECT name, grp, level FROM crews WHERE id = ?1", [crew], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        let now_level = level_for(self.crew_goals_total(crew)?);
        if now_level as i64 > level {
            self.db.execute("UPDATE crews SET level = ?2 WHERE id = ?1", params![crew, now_level as i64])?;
            if let Some(group) = group {
                let perk = match now_level {
                    2 => ", and a crew tag",
                    4 => ", and an animated banner",
                    _ => "",
                };
                self.crew_group_say(group, &format!("🎉 {name} reached Level {now_level}: {} seats{perk}", seats(now_level)))?;
            }
        }
        Ok(())
    }

    /// Hours a new member has mined since joining, within 7 days, each
    /// paying at least a quarter of the middle miner's reward. The hour they
    /// joined in doesn't count.
    fn crew_recruit_hours(&self, account: i64, joined: u64) -> Result<i64> {
        Ok(self.db.query_row(
            "SELECT COUNT(*) FROM crew_hours h JOIN crew_epochs e ON e.epoch = h.epoch
             WHERE h.account = ?1 AND h.time >= ?2 AND h.time <= ?3 AND h.amount * 4 >= e.median",
            params![account, (joined + HOUR) as i64, (joined + RECRUIT_DAYS * DAY) as i64],
            |r| r.get(0),
        )?)
    }

    fn crew_goal_met(&self, crew: i64, week: i64, goal: Goal, at: u64) -> Result<()> {
        if self.db.execute("INSERT OR IGNORE INTO crew_goals (crew, week, goal, met) VALUES (?1, ?2, ?3, ?4)", params![crew, week, goal as i64, at as i64])? == 0 {
            return Ok(());
        }
        let (name, group): (String, Option<i64>) = self.db.query_row("SELECT name, grp FROM crews WHERE id = ?1", [crew], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if let Some(group) = group {
            self.crew_group_say(group, &format!("🏆 Goal met: {}. Up to {} Rays for eligible members", goal.title(), goal.rays() / RAY))?;
        }
        // Recruiting wins are told in the group chat, for everyone to see.
        if goal == Goal::WelcomeThree {
            let bot = self.room_bot_make()?;
            let body = format!(
                "🎉 {name} welcomed three new members this week, unlocking another {} Rays per eligible member. Start your own crew under Crew in Orien Wallet.",
                goal.rays() / RAY
            );
            self.db.execute("INSERT INTO room_messages (author, body, created) VALUES (?1, ?2, ?3)", params![bot, body, at as i64])?;
            let message = self.db.last_insert_rowid();
            self.bump_room_message(message)?;
            self.db.execute("UPDATE crew_goals SET room_message = ?4 WHERE crew = ?1 AND week = ?2 AND goal = ?3", params![crew, week, goal as i64, message])?;
        }
        Ok(())
    }

    /// Gives crew Rays once for each (`kind`, `about`), within the weekly
    /// cap. Gives how many hundredths.
    #[allow(clippy::too_many_arguments)]
    fn crew_rays(&self, account: i64, kind: Kind, about: i64, crew: i64, week: i64, amount: i64, at: u64) -> Result<i64> {
        let label = if kind == Kind::CrewGoal { "goal" } else { "invite" };
        let done: bool =
            self.db.query_row("SELECT EXISTS(SELECT 1 FROM crew_rays WHERE account = ?1 AND kind = ?2 AND about = ?3)", params![account, label, about], |r| r.get(0))?;
        if done || self.rays_why_not(account)?.is_some() {
            return Ok(0);
        }
        // The member qualified for the goal even if invites used the week's entire Rays cap.
        if kind == Kind::CrewGoal {
            self.record_crew_stamp(account, at)?;
            self.record_passport_goal(account, week, crew, about)?;
        }
        let had: i64 = self.db.query_row("SELECT COALESCE(SUM(amount), 0) FROM crew_rays WHERE account = ?1 AND week = ?2", params![account, week], |r| r.get(0))?;
        let amount = amount.min(WEEKLY_CAP - had);
        if amount <= 0 {
            return Ok(0);
        }
        // In the Rays sheet: a goal by its week and number, a new member as
        // the one who gave it.
        let (giver, target) = if kind == Kind::CrewGoal { (account, about) } else { (about, crew) };
        let given = self.rays_grant(kind, account, giver, target, amount, at)?;
        if given > 0 {
            self.db.execute(
                "INSERT INTO crew_rays (account, kind, about, crew, week, amount, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![account, label, about, crew, week, given, at as i64],
            )?;
        }
        Ok(given)
    }

    /// Hours, ORN mined and whether they mined in the latest checkpoint, for
    /// each member, this week since they joined.
    fn crew_member_rows(&self, crew: i64, viewer: Option<i64>, at: u64) -> Result<Vec<Value>> {
        let start = crew_week_start(crew_week(at));
        let latest: i64 = self.db.query_row("SELECT COALESCE(MAX(epoch), 0) FROM crew_epochs", [], |r| r.get(0))?;
        let mut query = self.db.prepare(
            "SELECT a.id, a.name, a.picture, m.admin, m.joined, i.name, c.founder = a.id,
                    (SELECT COUNT(*) FROM crew_hours h WHERE h.account = a.id AND h.time >= ?2 AND h.time >= m.joined),
                    (SELECT COALESCE(SUM(amount), 0) FROM crew_hours h WHERE h.account = a.id AND h.time >= ?2 AND h.time >= m.joined),
                    EXISTS(SELECT 1 FROM crew_hours h WHERE h.account = a.id AND h.epoch = ?3),
                    (SELECT COUNT(*) FROM crew_recruits r WHERE r.inviter = a.id AND r.crew = ?1 AND r.status = 'counted'),
                    (SELECT status FROM crew_recruits r WHERE r.account = a.id AND r.crew = ?1),
                    (SELECT COALESCE(SUM(amount), 0) FROM crew_stakes s WHERE s.account = a.id AND s.epoch = ?4),
                    (SELECT COUNT(*) FROM crew_stakes s WHERE s.account = a.id AND s.epoch = ?4)
             FROM crew_members m JOIN accounts a ON a.id = m.account JOIN crews c ON c.id = m.crew
             LEFT JOIN accounts i ON i.id = m.inviter
             WHERE m.crew = ?1 ORDER BY 8 DESC, m.joined",
        )?;
        let staked_at: i64 = self.db.query_row("SELECT COALESCE(MAX(epoch), -1) FROM crew_stake_epochs", [], |r| r.get(0))?;
        let rows = query.query_map(params![crew, start as i64, latest, staked_at], |r| {
            let id: i64 = r.get(0)?;
            Ok(json!({
                "id": id,
                "name": r.get::<_, String>(1)?,
                "picture": r.get::<_, Option<String>>(2)?,
                "captain": r.get::<_, bool>(3)?,
                "joined": r.get::<_, i64>(4)?,
                "invited_by": r.get::<_, Option<String>>(5)?,
                "founder": r.get::<_, Option<bool>>(6)?.unwrap_or(false),
                "hours": r.get::<_, i64>(7)?,
                "mined": crate::store::orn(r.get::<_, i64>(8)? as u64),
                "mining": r.get::<_, bool>(9)?,
                "brought": r.get::<_, i64>(10)?,
                "new_miner": r.get::<_, Option<String>>(11)?,
                "staked": crate::store::orn(r.get::<_, i64>(12)?.max(0) as u64),
                "validators": r.get::<_, i64>(13)?,
                "you": Some(id) == viewer,
            }))
        })?;
        let mut members = Value::Array(rows.collect::<rusqlite::Result<_>>()?);
        self.dress(&mut members)?;
        let Value::Array(members) = members else { unreachable!("an array stays one") };
        Ok(members)
    }

    /// A crew as anyone sees it: name, emblem, level, members and this
    /// week's mining.
    fn crew_summary(&self, crew: i64, at: u64) -> Result<Value> {
        let start = crew_week_start(crew_week(at));
        let latest: i64 = self.db.query_row("SELECT COALESCE(MAX(epoch), 0) FROM crew_epochs", [], |r| r.get(0))?;
        let staked_at: i64 = self.db.query_row("SELECT COALESCE(MAX(epoch), -1) FROM crew_stake_epochs", [], |r| r.get(0))?;
        let found = self.db.query_row(
            "SELECT c.id, c.name, c.slug, c.motto, c.emblem, c.public, c.level, c.tag, c.colour, c.created, f.name,
                    (SELECT COUNT(*) FROM crew_members m WHERE m.crew = c.id),
                    (SELECT COUNT(*) FROM crew_hours h JOIN crew_members m ON m.account = h.account WHERE m.crew = c.id AND h.time >= ?2 AND h.time >= m.joined),
                    (SELECT COALESCE(SUM(h.amount), 0) FROM crew_hours h JOIN crew_members m ON m.account = h.account WHERE m.crew = c.id AND h.time >= ?2 AND h.time >= m.joined),
                    (SELECT COUNT(*) FROM crew_hours h JOIN crew_members m ON m.account = h.account WHERE m.crew = c.id AND h.epoch = ?3),
                    (SELECT COUNT(*) FROM crew_retained r WHERE r.crew = c.id),
                    (SELECT COALESCE(SUM(s.amount), 0) FROM crew_stakes s JOIN crew_members m ON m.account = s.account WHERE m.crew = c.id AND s.epoch = ?4),
                    (SELECT COUNT(DISTINCT s.validator) FROM crew_stakes s JOIN crew_members m ON m.account = s.account WHERE m.crew = c.id AND s.epoch = ?4),
                    (SELECT COUNT(*) FROM crew_goals g WHERE g.crew = c.id AND g.goal <= 7)
             FROM crews c LEFT JOIN accounts f ON f.id = c.founder WHERE c.id = ?1",
            params![crew, start as i64, latest, staked_at],
            |r| {
                let level = r.get::<_, i64>(6)? as usize;
                let members: i64 = r.get(11)?;
                let recruits: i64 = r.get(15)?;
                let goals: i64 = r.get(18)?;
                // Wallets up to 2.9.7 show `next_level.recruits - recruits` as what's
                // left to the next level: keep that figure the goals left.
                let next = LEVELS.get(level).map(|(needed, seats)| {
                    let left = (needed - goals).max(0);
                    json!({ "level": level + 1, "goals": needed, "left": left, "recruits": recruits + left, "seats": seats })
                });
                Ok(json!({
                    "id": r.get::<_, i64>(0)?,
                    "name": r.get::<_, String>(1)?,
                    "slug": r.get::<_, String>(2)?,
                    "motto": r.get::<_, String>(3)?,
                    "emblem": r.get::<_, String>(4)?,
                    "public": r.get::<_, bool>(5)?,
                    "level": level,
                    "tag": if level >= 2 { r.get::<_, Option<String>>(7)? } else { None },
                    "colour": r.get::<_, Option<String>>(8)?,
                    "animated": level >= 4,
                    "created": r.get::<_, i64>(9)?,
                    "founder": r.get::<_, Option<String>>(10)?,
                    "members": members,
                    "seats": seats(level),
                    "full": members as usize >= seats(level),
                    "hours": r.get::<_, i64>(12)?,
                    "mined": crate::store::orn(r.get::<_, i64>(13)? as u64),
                    "mining": r.get::<_, i64>(14)?,
                    "recruits": recruits,
                    "goals_total": goals,
                    "staked": crate::store::orn(r.get::<_, i64>(16)?.max(0) as u64),
                    "validators": r.get::<_, i64>(17)?,
                    "next_level": next,
                }))
            },
        )?;
        Ok(found)
    }

    /// Up to six members' faces, for lists and the join page.
    fn crew_faces(&self, crew: i64) -> Result<Vec<Value>> {
        let mut query = self.db.prepare(
            "SELECT a.id, a.name, a.picture FROM crew_members m JOIN accounts a ON a.id = m.account
             WHERE m.crew = ?1 ORDER BY m.admin DESC, m.joined LIMIT 6",
        )?;
        let rows = query.query_map([crew], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "picture": r.get::<_, Option<String>>(2)? })))?;
        let mut faces = Value::Array(rows.collect::<rusqlite::Result<_>>()?);
        self.dress(&mut faces)?;
        let Value::Array(faces) = faces else { unreachable!("an array stays one") };
        Ok(faces)
    }

    #[cfg(test)]
    fn crew_goals_now(&self, crew: i64, at: u64) -> Result<Vec<Value>> {
        self.weekly_goals(crew, at, None)
    }

    /// Public crews with seats first, then by hours mined this week; or
    /// those whose name holds `query`. Also the top few, for Community.
    /// Every crew, public and private, ranked by hours mined this week. A
    /// private crew shows its name, emblem and numbers but no address, so
    /// the board never opens a way into it.
    pub fn crew_board(&self, at: u64) -> Result<Vec<Value>> {
        let week = crew_week(at);
        let ids: Vec<i64> = self.db.prepare("SELECT id FROM crews")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let mut board = Vec::new();
        for id in ids {
            let mut crew = self.crew_summary(id, at)?;
            let met: i64 = self.db.query_row("SELECT COUNT(*) FROM crew_goals WHERE crew = ?1 AND week = ?2 AND goal <= 7", params![id, week], |r| r.get(0))?;
            crew["goals_met"] = json!(met);
            if !crew["public"].as_bool().unwrap_or(false) {
                crew["slug"] = Value::Null;
            }
            board.push(crew);
        }
        board.sort_by_key(|c| (std::cmp::Reverse(c["hours"].as_i64().unwrap_or(0)), c["name"].as_str().unwrap_or("").to_lowercase()));
        for (rank, crew) in board.iter_mut().enumerate() {
            crew["rank"] = json!(rank + 1);
        }
        Ok(board)
    }

    pub fn crew_list(&self, query: &str, at: u64) -> Result<Value> {
        let query = query.trim().to_lowercase();
        let board = self.crew_board(at)?;
        let mut crews = Vec::new();
        for crew in board.iter().filter(|c| c["public"].as_bool().unwrap_or(false)) {
            if !query.is_empty() && !crew["name"].as_str().unwrap_or("").to_lowercase().contains(&query) {
                continue;
            }
            let mut crew = crew.clone();
            crew["faces"] = json!(self.crew_faces(crew["id"].as_i64().unwrap_or(0))?);
            crews.push(crew);
        }
        let top: Vec<Value> = board.iter().take(5).cloned().collect();
        crews.sort_by_key(|c| c["full"].as_bool().unwrap_or(false));
        crews.truncate(LIST);
        let count = board.len();
        let mut board = board;
        let participation = self.participation_board(&board, at)?;
        board.truncate(BOARD);
        Ok(json!({ "crews": crews, "top": top, "board": board, "participation": participation, "count": count }))
    }

    /// The crew `account` is in, as its page shows it; or, when in none,
    /// whether they can start one.
    pub fn crew_page(&self, account: i64, origin: &str, at: u64) -> Result<Value> {
        let week = crew_week(at);
        let start = crew_week_start(week);
        let got: i64 = self.db.query_row("SELECT COALESCE(SUM(amount), 0) FROM crew_rays WHERE account = ?1 AND week = ?2", params![account, week], |r| r.get(0))?;
        let mine = json!({
            "week": { "starts": start, "ends": start + WEEK },
            "rays_week": got / RAY,
            "weekly_cap": WEEKLY_CAP / RAY,
            "emblems": EMBLEMS,
            "colours": COLOURS,
            "levels": LEVELS.iter().map(|(goals, seats)| json!({ "goals": goals, "recruits": goals, "seats": seats })).collect::<Vec<_>>(),
        });
        let Some(crew) = self.crew_of(account)? else {
            let why = self.crew_start_why_not(account, at)?;
            let wait = self.crew_wait(account, None, at)?.map(|(name, until)| json!({ "crew": name, "until": until }));
            let mut out = mine;
            out["crew"] = Value::Null;
            out["can_start"] = json!(why.is_none());
            out["reason"] = json!(why);
            out["wait"] = json!(wait);
            return Ok(out);
        };
        let captain: bool = self.db.query_row("SELECT admin FROM crew_members WHERE account = ?1", [account], |r| r.get(0))?;
        // Rank among all crews this week, by hours.
        let hours_of = "(SELECT COUNT(*) FROM crew_hours h JOIN crew_members m ON m.account = h.account WHERE m.crew = c.id AND h.time >= ?1 AND h.time >= m.joined)";
        let (rank, crews): (i64, i64) = self.db.query_row(
            &format!("SELECT 1 + (SELECT COUNT(*) FROM crews c WHERE {hours_of} > (SELECT {hours_of} FROM crews c WHERE c.id = ?2)), (SELECT COUNT(*) FROM crews)"),
            params![start as i64, crew.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let mut invites = Vec::new();
        let mut query = self.db.prepare(
            "SELECT r.account, a.name, a.picture, r.joined, r.status, r.counted FROM crew_recruits r JOIN accounts a ON a.id = r.account
             WHERE r.inviter = ?1 ORDER BY r.joined DESC LIMIT 30",
        )?;
        let rows: Vec<(i64, String, Option<String>, u64, String, Option<i64>)> =
            query.query_map([account], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? as u64, r.get(4)?, r.get(5)?)))?.collect::<rusqlite::Result<_>>()?;
        for (id, name, picture, joined, status, counted) in rows {
            invites.push(json!({
                "id": id,
                "name": name,
                "picture": picture,
                "joined": joined,
                "status": status,
                "counted": counted,
                "hours": self.crew_recruit_hours(id, joined)?.min(RECRUIT_HOURS),
                "needs": RECRUIT_HOURS,
                "stake_hours": self.invite_stake_hours(id, joined, at)?,
                "earned": self.db.query_row("SELECT COALESCE(SUM(amount),0) FROM crew_rays WHERE account=?1 AND kind='invite' AND about=?2", params![account,id], |r| r.get::<_,i64>(0))? / RAY,
                "until": joined + RECRUIT_DAYS * DAY,
            }));
        }
        let mut invites = Value::Array(invites);
        self.dress(&mut invites)?;
        let mut out = mine;
        let mut summary = self.crew_summary(crew.id, at)?;
        summary["rank"] = json!(rank);
        summary["crews"] = json!(crews);
        summary["group"] = json!(crew.group);
        out["crew"] = summary;
        out["captain"] = json!(captain);
        out["link"] = json!(self.crew_link(account, &crew.slug, origin)?);
        out["code"] = json!(self.crew_code(account)?);
        out["goals"] = json!(self.weekly_goals(crew.id, at, Some(account))?);
        out["members"] = json!(self.crew_member_rows(crew.id, Some(account), at)?);
        out["invites"] = invites;
        out["active_hours"] = json!(ACTIVE_HOURS);
        Ok(out)
    }

    /// A public crew's page for anyone; a private one only by invite code.
    pub fn crew_public(&self, slug: &str, at: u64) -> Result<Option<Value>> {
        let Some(crew) = self.crew_by("slug", &slug)? else { return Ok(None) };
        if !crew.public {
            return Ok(None);
        }
        let mut out = self.crew_summary(crew.id, at)?;
        out["faces"] = json!(self.crew_faces(crew.id)?);
        out["goals"] = json!(self.weekly_goals(crew.id, at, None)?);
        Ok(Some(out))
    }

    /// What an invite link opens: the crew and who invited.
    pub fn crew_invite(&self, code: &str, at: u64) -> Result<Option<Value>> {
        let Some(code) = invite_code(code) else { return Ok(None) };
        let Some((inviter, crew)) = self.crew_inviter(&code)? else { return Ok(None) };
        if self.is_suspended(inviter)? {
            return Ok(None);
        }
        let mut out = self.crew_summary(crew.id, at)?;
        out["faces"] = json!(self.crew_faces(crew.id)?);
        let mut who = self.db.query_row("SELECT id, name, picture FROM accounts WHERE id = ?1", [inviter], |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "picture": r.get::<_, Option<String>>(2)? }))
        })?;
        self.dress(&mut who)?;
        out["inviter"] = who;
        out["code"] = json!(code);
        out["recruit_hours"] = json!(RECRUIT_HOURS);
        out["window_hours"] = json!(NEW_ACCOUNT / HOUR);
        Ok(Some(out))
    }

    /// The recruiting win a group chat line tells, if it tells one.
    pub(crate) fn room_crew(&self, message: i64) -> Result<Option<Value>> {
        let found: Option<(i64, i64, i64)> =
            self.db.query_row("SELECT crew, week, goal FROM crew_goals WHERE room_message = ?1", [message], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
        let Some((crew, week, goal)) = found else { return Ok(None) };
        let (name, slug, emblem, level, public, colour): (String, String, String, i64, bool, Option<String>) =
            self.db.query_row("SELECT name, slug, emblem, level, public, colour FROM crews WHERE id = ?1", [crew], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
            })?;
        let miners: Vec<String> = self
            .db
            .prepare(
                "SELECT a.name FROM crew_recruits r JOIN accounts a ON a.id = r.account WHERE r.crew = ?1 AND r.week = ?2 AND r.status = 'counted' ORDER BY r.counted LIMIT 10",
            )?
            .query_map(params![crew, week], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Some(json!({
            "name": name,
            "slug": if public { Some(slug) } else { None },
            "emblem": emblem,
            "level": level,
            "colour": colour,
            "goal": Goal::from(goal).map(Goal::name),
            "rays": Goal::from(goal).map(|g| g.rays() / RAY),
            "miners": miners,
        })))
    }

    /// For the dashboard: every crew, biggest first.
    pub(crate) fn crews_board(&self, at: u64) -> Result<Value> {
        let ids: Vec<i64> = self.db.prepare("SELECT id FROM crews ORDER BY id")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let mut crews = Vec::new();
        for id in ids {
            crews.push(self.crew_summary(id, at)?);
        }
        crews.sort_by_key(|c| std::cmp::Reverse(c["members"].as_i64().unwrap_or(0)));
        let recruits: Vec<(String, i64)> =
            self.db.prepare("SELECT status, COUNT(*) FROM crew_recruits GROUP BY status")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let given: i64 = self.db.query_row("SELECT COALESCE(SUM(amount), 0) FROM crew_rays WHERE week = ?1", [crew_week(at)], |r| r.get(0))?;
        Ok(json!({
            "crews": crews,
            "recruits": recruits.into_iter().collect::<HashMap<_, _>>(),
            "rays_this_week": given / RAY,
            "health": self.crew_health(crew_week(at))?,
        }))
    }
}

#[derive(Deserialize, Default)]
pub struct CrewEdit {
    pub name: Option<String>,
    pub motto: Option<String>,
    pub emblem: Option<String>,
    pub public: Option<bool>,
    pub tag: Option<String>,
    pub colour: Option<String>,
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/crews", get(list).post(start))
        .route("/api/market/crews/join", post(join))
        .route("/api/market/crews/invite/{code}", get(invite))
        .route("/api/market/crews/{slug}", get(public_page))
        .route("/api/market/me/crew", get(mine).put(edit))
        .route("/api/market/me/crew/leave", post(leave))
        .route("/api/market/me/crew/members/{account}", delete(remove).put(set_captain))
}

fn private(answer: Value) -> Response {
    ([(header::CACHE_CONTROL, "private, no-store")], Json(answer)).into_response()
}

#[derive(Deserialize, Default)]
pub struct ListAsk {
    #[serde(default)]
    q: String,
}

async fn list(State(app): State<Arc<App>>, headers: HeaderMap, Query(ask): Query<ListAsk>) -> Result<Response, Failure> {
    let viewer = app.signed_in(&headers).ok();
    let store = app.store();
    let mut answer = store.crew_list(&ask.q, now())?;
    if let Some(viewer) = viewer {
        answer["yours"] = json!(store.crew_of(viewer)?.map(|c| c.slug));
    }
    Ok(private(answer))
}

#[derive(Deserialize)]
pub struct NewCrew {
    name: String,
    #[serde(default)]
    motto: String,
    emblem: String,
    #[serde(default = "yes")]
    public: bool,
    #[serde(default)]
    colour: Option<String>,
}

fn yes() -> bool {
    true
}

async fn screened_crew(app: &App, name: &str, motto: &str) -> Result<(), Failure> {
    let (name, motto) = (name.to_string(), motto.to_string());
    screened(app, "crew name", move |s| s.profile(&name, &motto)).await
}

async fn start(State(app): State<Arc<App>>, headers: HeaderMap, Json(given): Json<NewCrew>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let name = crew_name_checked(&given.name).map_err(refused)?;
    let motto = motto_checked(&given.motto).map_err(refused)?;
    if given.colour.as_deref().is_some_and(|c| !COLOURS.contains(&c)) {
        return Err(Failure::Refused("pick one of the colours".into()));
    }
    {
        let store = app.store();
        if let Some(why) = store.crew_start_why_not(account, now())? {
            return Err(Failure::Refused(why));
        }
        store.crew_name_free(&name, None).map_err(refused)?;
    }
    screened_crew(&app, &name, &motto).await?;
    let store = app.store();
    let crew = store.crew_start(account, &name, &motto, &given.emblem, given.public, now()).map_err(refused)?;
    if let Some(colour) = &given.colour {
        store.db.execute("UPDATE crews SET colour = ?2 WHERE id = ?1", params![crew, colour]).map_err(anyhow::Error::from)?;
    }
    Ok(private(store.crew_page(account, app.origin(), now())?))
}

#[derive(Deserialize)]
pub struct Joining {
    /// An invite link or code.
    code: Option<String>,
    /// A public crew's address part.
    crew: Option<String>,
}

async fn join(State(app): State<Arc<App>>, headers: HeaderMap, Json(given): Json<Joining>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let connection = crate::wheel::connection(&app, &headers)?;
    let how = match (&given.code, &given.crew) {
        (Some(code), _) => Join::Link(code),
        (None, Some(crew)) => Join::Public(crew),
        (None, None) => return Err(Failure::Refused("paste an invite link, or pick a crew".into())),
    };
    let store = app.store();
    store.crew_join(account, how, connection.as_deref(), now()).map_err(refused)?;
    Ok(private(store.crew_page(account, app.origin(), now())?))
}

async fn invite(State(app): State<Arc<App>>, Path(code): Path<String>) -> Result<Response, Failure> {
    let found = app.store().crew_invite(&code, now())?.ok_or(Failure::NotFound)?;
    Ok(([(header::CACHE_CONTROL, "public, max-age=60")], Json(found)).into_response())
}

async fn public_page(State(app): State<Arc<App>>, Path(slug): Path<String>) -> Result<Response, Failure> {
    let found = app.store().crew_public(&slug, now())?.ok_or(Failure::NotFound)?;
    Ok(([(header::CACHE_CONTROL, "public, max-age=60")], Json(found)).into_response())
}

async fn mine(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    Ok(private(app.store().crew_page(account, app.origin(), now())?))
}

async fn edit(State(app): State<Arc<App>>, headers: HeaderMap, Json(given): Json<CrewEdit>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    if given.name.is_some() || given.motto.is_some() {
        let name = given.name.as_deref().map(crew_name_checked).transpose().map_err(refused)?.unwrap_or_default();
        let motto = given.motto.as_deref().map(motto_checked).transpose().map_err(refused)?.unwrap_or_default();
        app.store().crew_admin_of(account).map_err(refused)?;
        screened_crew(&app, &name, &motto).await?;
    }
    let store = app.store();
    store.crew_edit(account, &given).map_err(refused)?;
    Ok(private(store.crew_page(account, app.origin(), now())?))
}

async fn leave(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let store = app.store();
    store.crew_leave(account, account, now()).map_err(refused)?;
    Ok(private(store.crew_page(account, app.origin(), now())?))
}

async fn remove(State(app): State<Arc<App>>, headers: HeaderMap, Path(member): Path<i64>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let store = app.store();
    store.crew_leave(member, account, now()).map_err(refused)?;
    Ok(private(store.crew_page(account, app.origin(), now())?))
}

#[derive(Deserialize)]
pub struct Captain {
    captain: bool,
}

async fn set_captain(State(app): State<Arc<App>>, headers: HeaderMap, Path(member): Path<i64>, Json(given): Json<Captain>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let store = app.store();
    store.crew_set_admin(account, member, given.captain).map_err(refused)?;
    Ok(private(store.crew_page(account, app.origin(), now())?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// Wednesday 10 December 2025, 12:00 UTC.
    const NOW: u64 = 20_432 * DAY + 12 * HOUR;

    fn wallet(n: usize) -> String {
        format!("{n:064x}")
    }

    fn person(store: &Store, name: &str, n: usize) -> i64 {
        let id = store.create_account(name, &format!("h{n}")).unwrap().id;
        store.verified_wallet_for_tests(id, &wallet(n)).unwrap();
        store.db.execute("UPDATE accounts SET created = ?2 WHERE id = ?1", params![id, (NOW - 30 * DAY) as i64]).unwrap();
        id
    }

    /// Checkpoints every hour from `from` for `hours`, paying `amount` to
    /// each wallet in `paid`, and 1,000 to an outsider so the middle miner
    /// is known.
    fn mined(from: u64, hours: u64, paid: &[(usize, u64)]) -> Mined {
        let first = from / HOUR;
        let times: BTreeMap<u64, u64> = (0..hours).map(|h| (first + h, from + h * HOUR)).collect();
        let by_epoch = times
            .keys()
            .map(|epoch| {
                let mut list: Vec<(String, u64)> = paid.iter().map(|(n, amount)| (wallet(*n), *amount)).collect();
                list.push((wallet(999), 1_000));
                (*epoch, list)
            })
            .collect();
        Mined { since: first, upto: first + hours - 1, by_epoch, times, stakes: None }
    }

    fn crew_of_three(store: &Store) -> (i64, i64, i64, i64) {
        let maya = person(store, "Maya", 1);
        let sam = person(store, "Sam", 2);
        let ana = person(store, "Ana", 3);
        let crew = store.crew_start(maya, "Night Owls", "", "moon", true, NOW - 5 * DAY).unwrap();
        store.crew_join(sam, Join::Public("night-owls"), None, NOW - 5 * DAY).unwrap();
        store.crew_join(ana, Join::Public("night-owls"), None, NOW - 5 * DAY).unwrap();
        (crew, maya, sam, ana)
    }

    fn rays_of(store: &Store, account: i64) -> f64 {
        store.rays_status(account, NOW, true).unwrap()["spendable"].as_f64().unwrap()
    }

    #[test]
    fn weeks_start_on_monday() {
        // 1970-01-05 was a Monday.
        assert_eq!(crew_week(4 * DAY), 1);
        assert_eq!(crew_week(4 * DAY - 1), 0);
        assert_eq!(crew_week_start(1), 4 * DAY);
        let week = crew_week(NOW);
        assert!(crew_week_start(week) <= NOW && NOW < crew_week_start(week + 1));
        assert_eq!((crew_week_start(week) / DAY + 3) % 7, 0, "a Monday");
    }

    #[test]
    fn names_links_and_levels() {
        assert_eq!(slug_of("Night  Owls!"), "night-owls");
        assert_eq!(slug_of("ÉÉ"), "crew");
        assert!(crew_name_checked("ab").is_err());
        assert!(crew_name_checked("<script>").is_err());
        assert_eq!(crew_name_checked("  Deep   Blue Diggers ").unwrap(), "Deep Blue Diggers");
        assert_eq!(invite_code("https://orien.network/c/night-owls?i=a1b2c3d4").as_deref(), Some("A1B2C3D4"));
        assert_eq!(invite_code(" A1B2C3D4 ").as_deref(), Some("A1B2C3D4"));
        assert_eq!(invite_code("nope"), None);
        assert_eq!((level_for(0), level_for(4), level_for(5), level_for(15), level_for(40), level_for(99)), (1, 1, 2, 3, 4, 4));
        assert_eq!((seats(1), seats(2), seats(3), seats(4)), (10, 20, 30, 50));
    }

    #[test]
    fn a_crew_has_one_chat_and_people_switch_crews_after_a_week() {
        let store = Store::in_memory().unwrap();
        let maya = person(&store, "Maya", 1);
        let sam = person(&store, "Sam", 2);
        let joe = store.create_account("Joe", "joe").unwrap().id;
        assert!(store.crew_start(joe, "Joes", "", "moon", true, NOW).unwrap_err().to_string().contains("verify"));
        assert!(store.crew_start(maya, "Night Owls", "", "unicorn-horn", true, NOW).is_err(), "a known emblem");
        assert!(known_glyph("cat") && known_glyph("moon") && !known_glyph(""));
        let owls = store.crew_start(maya, "Night Owls", "We mine at night", "moon", false, NOW).unwrap();
        assert!(store.crew_start(sam, "night owls", "", "moon", true, NOW).unwrap_err().to_string().contains("already"));
        // Private: only by link.
        assert!(store.crew_join(sam, Join::Public("night-owls"), None, NOW).unwrap_err().to_string().contains("private"));
        let link = store.crew_page(maya, "https://orien.network", NOW).unwrap()["link"].as_str().unwrap().to_string();
        assert!(link.starts_with("https://orien.network/c/night-owls?i="), "{link}");
        assert!(store.crew_join(maya, Join::Link(&link), None, NOW).is_err(), "not one's own link");
        let group = store.crew_of(maya).unwrap().unwrap().group.unwrap();
        let (before, _) = store.group_send(group, maya, "Welcome, night owls!", None, &[], None, None).unwrap();
        assert_eq!(store.crew_join(sam, Join::Link(&link), None, NOW).unwrap(), owls);
        assert!(store.group_page(group, sam, None, false).unwrap()["messages"].as_array().unwrap().iter().any(|m| m["id"] == before), "joiners see the history");
        assert_eq!(store.db.query_row("SELECT read FROM group_members WHERE grp=?1 AND account=?2", params![group, sam], |r| r.get::<_, i64>(0)).unwrap(), before);
        store.group_send(group, sam, "Thanks!", None, &[], Some(before), None).unwrap();
        let page = store.crew_page(sam, "https://orien.network", NOW).unwrap();
        let group = page["crew"]["group"].as_i64().unwrap();
        assert_eq!(store.group_page(group, sam, None, true).unwrap()["members"].as_array().unwrap().len(), 2);
        // The chat carries the crew's hexagon, in the chat list and on its page.
        assert_eq!(store.group_page(group, sam, None, true).unwrap()["group"]["crew"]["emblem"], "moon");
        let chats = store.groups_of(sam).unwrap();
        assert_eq!(chats.iter().find(|g| g["id"] == group).unwrap()["crew"]["emblem"], "moon");
        assert!(store.group_add(group, maya, &["Joe".into()]).is_err(), "crew chats are managed from Crew");
        assert!(store.group_remove(group, sam, sam).is_err(), "leaving is from Crew");
        // An existing account can join without earning a welcome reward.
        assert_eq!(page["members"].as_array().unwrap().iter().find(|m| m["name"] == "Sam").unwrap()["new_miner"], Value::Null);
        // Sam leaves and waits a week before another crew.
        store.crew_leave(sam, sam, NOW).unwrap();
        assert!(store.group_page(group, sam, None, true).is_err());
        assert!(store.crew_start(sam, "Sams", "", "zap", true, NOW + DAY).unwrap_err().to_string().contains("in 6 days"));
        store.crew_join(sam, Join::Link(&link), None, NOW + DAY).expect("back into the same crew at once");
        store.crew_leave(sam, sam, NOW + DAY).unwrap();
        store.crew_start(sam, "Sams", "", "zap", true, NOW + 8 * DAY).unwrap();
        // The founder leaves alone: the crew and its chat end.
        store.crew_leave(maya, maya, NOW).unwrap();
        assert!(store.crew_by("id", &owls).unwrap().is_none());
        assert!(store.group_page(group, maya, None, true).is_err());
    }

    #[test]
    fn captains_hand_over_and_seats_run_out() {
        let store = Store::in_memory().unwrap();
        let (crew, maya, sam, ana) = crew_of_three(&store);
        assert!(store.crew_leave(maya, sam, NOW).is_err(), "only captains remove people");
        store.crew_leave(maya, maya, NOW).unwrap();
        let page = store.crew_page(sam, "https://orien.network", NOW).unwrap();
        assert_eq!(page["captain"], true, "the first to join takes over");
        store.crew_leave(ana, sam, NOW).unwrap();
        assert_eq!(store.crew_count(crew).unwrap(), 1);
        for n in 10..19 {
            let id = person(&store, &format!("P{n}"), n);
            store.crew_join(id, Join::Public("night-owls"), None, NOW).unwrap();
        }
        let late = person(&store, "Late", 40);
        assert!(store.crew_join(late, Join::Public("night-owls"), None, NOW).unwrap_err().to_string().contains("full"));
    }

    #[test]
    fn new_miners_count_after_ten_fair_hours_and_pay_the_inviter_and_the_crew() {
        let store = Store::in_memory().unwrap();
        let (crew, maya, sam, ana) = crew_of_three(&store);
        let code = store.crew_page(sam, "", NOW).unwrap()["code"].as_str().unwrap().to_string();
        let joined = NOW - 2 * DAY;
        let mut recruits = Vec::new();
        for n in 0..5 {
            let id = store.create_account(&format!("New{n}"), &format!("new{n}")).unwrap().id;
            store.db.execute("UPDATE accounts SET created = ?2 WHERE id = ?1", params![id, (joined - HOUR) as i64]).unwrap();
            store.verified_wallet_for_tests(id, &wallet(100 + n)).unwrap();
            let connection = store.envelope_connection(&format!("198.51.100.{n}")).unwrap();
            store.crew_join(id, Join::Link(&code), Some(&connection), joined).unwrap();
            recruits.push(id);
        }
        // One tiny miner: less than a quarter of the middle miner's reward.
        let mut paid: Vec<(usize, u64)> = (0..4).map(|n| (100 + n, 1_000)).collect();
        paid.push((104, 100));
        // The tiny miner still counts toward participation, but not a welcome tier.
        paid.extend([(1, 1_000), (2, 1_000)]);
        store.track_crew_mining(&mined(joined + 2 * HOUR, 12, &paid), NOW).unwrap();
        let page = store.crew_page(sam, "", NOW).unwrap();
        let goal = &page["goals"][0];
        assert_eq!((goal["goal"].as_str(), goal["done"].as_i64(), goal["met"].is_null()), (Some("recruit"), Some(4), false));
        assert_eq!(page["invites"].as_array().unwrap().len(), 5);
        assert_eq!(rays_of(&store, sam), 380.0, "four invites, two welcome tiers and participation");
        // The tiny miner mines properly for 10 more hours.
        store.track_crew_mining(&mined(joined + 20 * HOUR, 10, &[(104, 1_000), (1, 1_000)]), NOW).unwrap();
        let page = store.crew_page(maya, "", NOW).unwrap();
        assert_eq!(page["goals"][0]["bonus"]["earned"], 100);
        assert_eq!(page["crew"]["level"], 1);
        assert_eq!(page["crew"]["seats"], 10);
        // Seven of eight active (80% rounded up) unlocks Everyone counts.
        assert_eq!(rays_of(&store, maya), 180.0);
        assert_eq!(rays_of(&store, recruits[0]), 180.0);
        assert_eq!(rays_of(&store, sam), 430.0);
        assert_eq!(rays_of(&store, ana), 0.0);
        let message: i64 = store.db.query_row("SELECT room_message FROM crew_goals WHERE crew = ?1 AND goal = 8", [crew], |r| r.get(0)).unwrap();
        let card = store.room_crew(message).unwrap().unwrap();
        assert_eq!((card["name"].as_str(), card["miners"].as_array().unwrap().len()), (Some("Night Owls"), 5));
        store.crew_settle(NOW + 60).unwrap();
        assert_eq!(rays_of(&store, maya), 180.0);
        let next = crew_week_start(crew_week(NOW) + 1);
        store.track_crew_mining(&mined(next, 3, &[(100, 1000), (101, 1000), (102, 1000)]), next + 4 * HOUR).unwrap();
        let page = store.crew_page(recruits[0], "", next + 4 * HOUR).unwrap();
        assert_eq!(page["crew"]["seats"], 10, "newcomers returning no longer raise a level by themselves");
        assert_eq!(page["goals"][6]["bonus"]["earned"], 150);
        assert_eq!(page["goals"][6]["target"], 6);
        assert!(page["goals"][6]["met"].is_null());
        assert_eq!(store.crew_board(next + 4 * HOUR).unwrap()[0]["goals_met"], 0);
        store.track_crew_mining(&mined(next + 3 * WEEK, 3, &[(100, 1000), (101, 1000)]), next + 3 * WEEK + 4 * HOUR).unwrap();
        store.crew_settle(next + 4 * WEEK).unwrap();
        let retained: i64 = store.db.query_row("SELECT retained_four FROM crew_week_stats WHERE crew=?1 AND week=?2", params![crew, crew_week(NOW)], |r| r.get(0)).unwrap();
        assert_eq!(retained, 2);
    }

    #[test]
    fn a_crew_of_three_reaches_every_level_on_goals_alone() {
        let store = Store::in_memory().unwrap();
        let (crew, maya, _, _) = crew_of_three(&store);
        let first = crew_week(NOW) + 1;
        let mut reached = BTreeMap::new();
        for week in first..first + 14 {
            let start = crew_week_start(week);
            // Mining only, 26 hours each: enough to pool the hours and cover a day.
            store.track_crew_mining(&mined(start, 26, &[(1, 1000), (2, 1000), (3, 1000)]), start + 26 * HOUR).unwrap();
            store.crew_settle(start + 26 * HOUR).unwrap();
            let crew = store.crew_page(maya, "", start + 26 * HOUR).unwrap()["crew"].clone();
            reached.entry(crew["level"].as_u64().unwrap()).or_insert(week - first + 1);
            if let Some(next) = crew["next_level"].as_object() {
                let (left, total) = (next["left"].as_i64().unwrap(), crew["goals_total"].as_i64().unwrap());
                assert_eq!(left, next["goals"].as_i64().unwrap() - total);
                assert_eq!(left, next["recruits"].as_i64().unwrap() - crew["recruits"].as_i64().unwrap(), "what older wallets show");
            }
        }
        assert_eq!(store.crew_retained_count(crew).unwrap(), 0, "nobody was recruited");
        assert_eq!(reached.keys().copied().collect::<Vec<_>>(), [1, 2, 3, 4], "{reached:?}");
        let page = store.crew_page(maya, "", crew_week_start(first + 14)).unwrap();
        assert_eq!((page["crew"]["seats"].as_i64(), page["crew"]["animated"].as_bool(), page["crew"]["next_level"].is_null()), (Some(50), Some(true), true));
    }

    #[test]
    fn past_goals_count_bonus_tiers_do_not_and_no_crew_drops() {
        let store = Store::in_memory().unwrap();
        let (crew, _, _, _) = crew_of_three(&store);
        let week = crew_week(NOW);
        let level = |store: &Store| store.crew_summary(crew, NOW).unwrap()["level"].as_i64().unwrap();
        // Goals from weeks long settled, and the extra welcome tiers.
        for (w, goal) in [(week - 9, 2), (week - 9, 3), (week - 9, 4), (week - 8, 2), (week - 9, 8), (week - 8, 9)] {
            store.db.execute("INSERT INTO crew_goals (crew, week, goal, met) VALUES (?1, ?2, ?3, 1)", params![crew, w, goal]).unwrap();
        }
        store.crew_settle(NOW).unwrap();
        assert_eq!(level(&store), 1, "four goals and two bonus tiers");
        store.db.execute("INSERT INTO crew_goals (crew, week, goal, met) VALUES (?1, ?2, 3, 1)", params![crew, week - 8]).unwrap();
        store.crew_settle(NOW).unwrap();
        assert_eq!(level(&store), 2);
        // A crew that reached a higher level by the earlier rule keeps it.
        store.db.execute("UPDATE crews SET level = 3 WHERE id = ?1", [crew]).unwrap();
        store.crew_settle(NOW + HOUR).unwrap();
        let now = store.crew_summary(crew, NOW).unwrap();
        assert_eq!((now["level"].as_i64(), now["seats"].as_i64(), now["next_level"]["left"].as_i64()), (Some(3), Some(30), Some(35)));
    }

    #[test]
    fn invited_staker_needs_three_days_and_the_validator_target_is_fixed_for_the_week() {
        let store = Store::in_memory().unwrap();
        let (crew, maya, _, _) = crew_of_three(&store);
        let week = crew_week(NOW);
        let start = crew_week_start(week);
        let code = store.crew_code(maya).unwrap();
        let id = person(&store, "Julian", 4);
        store.db.execute("UPDATE accounts SET created=?1 WHERE id=?2", params![start, id]).unwrap();
        store.crew_join(id, Join::Link(&code), Some("unique"), start).unwrap();
        for h in 0..=72 {
            let at = start + h * HOUR;
            let mut by_wallet = vec![(wallet(4), vec![("a".into(), 100 * ORN)]), (wallet(1), vec![("b".into(), 100 * ORN)])];
            if h > 0 {
                by_wallet.push((wallet(999), vec![("c".into(), 100 * ORN)]));
            }
            store.track_crew_stakes(&crate::explorer::Stakes { epoch: at / HOUR, by_wallet }, at).unwrap();
            if h >= 71 {
                store.crew_settle(at).unwrap();
                let page = store.crew_page(maya, "", at).unwrap();
                assert_eq!(page["goals"][0]["done"], if h == 72 { 1 } else { 0 });
                assert_eq!(page["goals"][5]["target"], 2);
                assert_eq!(page["goals"][5]["balanced"], true);
                assert_eq!(page["goals"][3]["confirmed"], 0);
            }
        }
        assert_eq!(rays_of(&store, maya), 50.0);
        let board = store.crew_list("", start + 73 * HOUR).unwrap();
        assert_eq!(board["participation"][0]["active"], 2);
        store.track_crew_mining(&mined(start + 74 * HOUR, 10, &[(4, 1000), (2, 1000), (3, 1000)]), start + 85 * HOUR).unwrap();
        assert_eq!(store.crew_list("", start + 85 * HOUR).unwrap()["participation"][0]["active"], 4);
        let next = start + WEEK;
        let later = person(&store, "Kal", 5);
        store.crew_join(later, Join::Public("night-owls"), None, next).unwrap();
        let by_wallet = (1..=3).map(|i| (wallet(i), vec![(i.to_string(), 100 * ORN)])).collect();
        store.track_crew_stakes(&crate::explorer::Stakes { epoch: next / HOUR, by_wallet }, next).unwrap();
        store.crew_settle(next).unwrap();
        let goals = store.crew_goals_now(crew, next).unwrap();
        assert_eq!(goals[5]["target"], 3);
        assert_eq!(goals[6]["previous"], 4);
        assert_eq!(goals[6]["target"], 4);
        let health = store.crews_board(next).unwrap();
        assert_eq!(health["health"][0]["participation"], 100.0);
        assert_eq!(health["health"][0]["concentration"], 50.0);
        assert_eq!(health["health"][0]["coverage"], 100.0);
        assert_eq!(rays_of(&store, later), 0.0);
        assert_eq!(store.crew_retained_count(crew).unwrap(), 0);
        store.track_crew_mining(&mined(next, 3, &[(1, 1000), (2, 1000), (3, 1000), (4, 1000)]), next + 4 * HOUR).unwrap();
        let page = store.crew_page(id, "", next + 4 * HOUR).unwrap();
        assert_eq!(page["goals"][6]["earned"], 60);
        assert_eq!(page["crew"]["recruits"], 1);
    }

    #[test]
    fn a_new_miner_counts_once_and_needs_a_new_account_and_its_own_connection() {
        let store = Store::in_memory().unwrap();
        let (_crew, _maya, sam, _ana) = crew_of_three(&store);
        let code = store.crew_page(sam, "", NOW).unwrap()["code"].as_str().unwrap().to_string();
        let home = store.envelope_connection("203.0.113.7").unwrap();
        let joined = NOW - 2 * DAY;
        let mut ids = Vec::new();
        for n in 0..3 {
            let id = store.create_account(&format!("New{n}"), &format!("new{n}")).unwrap().id;
            store.verified_wallet_for_tests(id, &wallet(200 + n)).unwrap();
            ids.push(id);
        }
        // Too old to be new.
        store.db.execute("UPDATE accounts SET created = ?2 WHERE id = ?1", params![ids[2], (joined - DAY) as i64]).unwrap();
        for &id in &ids[..2] {
            store.db.execute("UPDATE accounts SET created = ?2 WHERE id = ?1", params![id, joined as i64]).unwrap();
        }
        for &id in &ids {
            store.crew_join(id, Join::Link(&code), Some(&home), joined).unwrap();
        }
        let paid: Vec<(usize, u64)> = (200..203).map(|n| (n, 1_000)).collect();
        store.track_crew_mining(&mined(joined + 2 * HOUR, 12, &paid), NOW).unwrap();
        let status = |id: i64| -> Option<String> { store.db.query_row("SELECT status FROM crew_recruits WHERE account = ?1", [id], |r| r.get(0)).optional().unwrap() };
        assert_eq!(status(ids[0]).as_deref(), Some("counted"));
        assert_eq!(status(ids[1]).as_deref(), Some("shared"), "one connection counts once");
        assert_eq!(status(ids[2]), None, "an old account isn't a new member");
        // Leaving and coming back by another link doesn't count again.
        store.crew_leave(ids[0], ids[0], NOW).unwrap();
        assert_eq!(status(ids[0]).as_deref(), Some("counted"));
    }

    #[test]
    fn weekly_goals_need_three_members_and_active_ones_get_paid() {
        let store = Store::in_memory().unwrap();
        let (crew, maya, sam, ana) = crew_of_three(&store);
        let week = crew_week(NOW);
        let monday = crew_week_start(week);
        // Maya and Sam mine all of Monday; Ana only two hours.
        let mut checkpoints = mined(monday, 24, &[(1, 1_000), (2, 1_000)]);
        for (epoch, paid) in checkpoints.by_epoch.iter_mut() {
            if epoch % 12 == 0 {
                paid.push((wallet(3), 1_000));
            }
        }
        store.track_crew_mining(&checkpoints, NOW).unwrap();
        let goals = store.crew_goals_now(crew, NOW).unwrap();
        assert!(goals[2]["met"].is_i64(), "round the clock: {:?}", goals[2]);
        assert!(goals[3]["met"].is_null(), "2 of 3 is below 80%");
        assert!(goals[1]["met"].is_null(), "not 75 hours yet");
        assert_eq!(rays_of(&store, maya), 20.0, "coverage alone");
        assert_eq!(rays_of(&store, ana), 0.0, "not active: under 3 hours");
        // Ana mines a few more hours: she's active now, and paid.
        store.track_crew_mining(&mined(monday + 30 * HOUR, 3, &[(3, 1_000)]), NOW).unwrap();
        assert_eq!(rays_of(&store, ana), 50.0);
        // Social Rays still have their whole day.
        assert_eq!(store.rays_status(maya, NOW, true).unwrap()["today"], 0.0);
        let _ = sam;
    }

    #[test]
    fn staking_goals_need_stake_kept_all_week_spread_out_and_added() {
        let store = Store::in_memory().unwrap();
        let (crew, maya, sam, ana) = crew_of_three(&store);
        let week = crew_week(NOW);
        let monday = crew_week_start(week);
        let (a, b, c) = ("aa".repeat(32), "bb".repeat(32), "cc".repeat(32));
        // A read every hour of the week: Maya 500 behind A, Sam 700 behind B,
        // Ana 300 behind C. On Wednesday Maya adds 300 behind B and keeps it.
        // Sam stakes 1,000 more on Monday but takes it out on Thursday; Ana
        // adds 500 on Saturday, too late to count.
        let read = |t: u64| {
            let mut maya_has = vec![(a.clone(), 500 * ORN)];
            if t >= monday + 2 * DAY {
                maya_has.push((b.clone(), 300 * ORN));
            }
            let sam_has = if (monday + HOUR..monday + 3 * DAY).contains(&t) { 1_700 } else { 700 };
            let ana_has = if t >= monday + 5 * DAY { 800 } else { 300 };
            crate::explorer::Stakes {
                epoch: t / HOUR,
                by_wallet: vec![
                    (wallet(1), maya_has),
                    (wallet(2), vec![(b.clone(), sam_has * ORN)]),
                    (wallet(3), vec![(c.clone(), ana_has * ORN)]),
                    (wallet(999), vec![(a.clone(), 9_999 * ORN)]),
                ],
            }
        };
        let saturday = monday + 5 * DAY + 12 * HOUR;
        for h in 0..(5 * 24 + 12) {
            store.track_crew_stakes(&read(monday + h * HOUR), monday + h * HOUR).unwrap();
        }
        store.crew_settle(saturday).unwrap();
        let goals = store.crew_goals_now(crew, saturday).unwrap();
        assert_eq!(goals[4]["goal"], "stake_hold");
        assert_eq!(goals[4]["done"], 1_500, "500 + 700 + 300 held so far");
        assert_eq!(goals[4]["target"], 1_500);
        assert!(goals[4]["met"].is_null(), "only met once the week is over");
        assert_eq!(goals[5]["done"], 3, "three validators backed");
        assert_eq!(store.crew_stake_added(crew, week, saturday).unwrap(), 300 * ORN, "Maya's 300; Sam took his out, Ana's came too late");
        for h in (5 * 24 + 12)..(7 * 24) {
            store.track_crew_stakes(&read(monday + h * HOUR), monday + h * HOUR).unwrap();
        }
        let next = monday + WEEK + HOUR;
        store.crew_settle(next).unwrap();
        let met: Vec<i64> = store
            .db
            .prepare("SELECT goal FROM crew_goals WHERE crew = ?1 AND week = ?2 ORDER BY goal")
            .unwrap()
            .query_map(params![crew, week], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(met, vec![4, 5, 6], "participation, hold and spread");
        // Stakers who never mined are active members: each gets 3 × 60.
        for who in [maya, sam, ana] {
            let got: i64 = store.db.query_row("SELECT COALESCE(SUM(amount), 0) FROM crew_rays WHERE account = ?1 AND week = ?2", params![who, week], |r| r.get(0)).unwrap();
            assert_eq!(got, 150 * RAY);
        }
        let page = store.crew_member_rows(crew, None, next).unwrap();
        let maya_row = page.iter().find(|m| m["id"] == maya).unwrap();
        assert_eq!(maya_row["validators"], 2);
    }

    #[test]
    fn with_two_validators_open_backing_both_is_spread() {
        let store = Store::in_memory().unwrap();
        let (crew, _maya, _sam, _ana) = crew_of_three(&store);
        let week = crew_week(NOW);
        let monday = crew_week_start(week);
        let (a, b) = ("aa".repeat(32), "bb".repeat(32));
        for h in 0..(7 * 24) {
            let t = monday + h * HOUR;
            let stakes = crate::explorer::Stakes {
                epoch: t / HOUR,
                by_wallet: vec![(wallet(1), vec![(a.clone(), 600 * ORN)]), (wallet(2), vec![(b.clone(), 400 * ORN)]), (wallet(3), vec![(b.clone(), 200 * ORN)])],
            };
            store.track_crew_stakes(&stakes, t).unwrap();
        }
        let goals = store.crew_goals_now(crew, monday + 6 * DAY).unwrap();
        assert_eq!(goals[5]["target"], 2, "only two validators take stake this week");
        store.crew_settle(monday + WEEK + HOUR).unwrap();
        let spread: bool = store.db.query_row("SELECT EXISTS(SELECT 1 FROM crew_goals WHERE crew = ?1 AND week = ?2 AND goal = 6)", params![crew, week], |r| r.get(0)).unwrap();
        assert!(spread, "600 and 600: no more than two thirds on one");
    }

    #[test]
    fn someone_joining_mid_hour_shows_their_stake_at_once() {
        let store = Store::in_memory().unwrap();
        let maya = person(&store, "Maya", 1);
        let crew = store.crew_start(maya, "Night Owls", "", "moon", true, NOW - DAY).unwrap();
        let stakes = |epoch| crate::explorer::Stakes {
            epoch,
            by_wallet: vec![
                (wallet(1), vec![("a".into(), 21_000 * ORN), ("b".into(), 10_000 * ORN)]),
                (wallet(2), vec![("b".into(), 20_000 * ORN)]),
                (wallet(3), vec![("a".into(), 10_000 * ORN)]),
                (wallet(4), vec![("b".into(), 3_507 * ORN)]),
            ],
        };
        store.track_crew_stakes(&stakes(1), NOW).unwrap();
        for (n, name) in [(2, "Sam"), (3, "Ana"), (4, "Joe")] {
            store.crew_join(person(&store, name, n), Join::Public("night-owls"), None, NOW + 60).unwrap();
        }
        let before = store.crew_goals_now(crew, NOW + 60).unwrap();
        assert_eq!(before[4]["holders"], 1);
        assert_eq!(before[5]["balanced"], false);
        store.track_crew_stakes(&stakes(1), NOW + 120).unwrap();
        for at in [NOW + 120, NOW + HOUR] {
            if at == NOW + HOUR {
                store.track_crew_stakes(&stakes(2), at).unwrap();
            }
            let page = store.crew_page(maya, "", at).unwrap();
            assert_eq!(page["crew"]["staked"], "64507");
            assert_eq!(page["goals"][4]["done"], 64_507);
            assert_eq!(page["goals"][4]["holders"], 4);
            assert_eq!(page["goals"][5]["balanced"], true);
            assert_eq!(page["goals"][5]["split"], json!([51.9, 48.1]));
            assert!(page["goals"][4]["met"].is_null());
        }
    }

    #[test]
    fn crew_validator_names_follow_the_address_across_changes_in_share() {
        let store = Store::in_memory().unwrap();
        let (_, maya, _, _) = crew_of_three(&store);
        let owner = person(&store, "Alice", 8);
        store.set_validator_page(owner, &wallet(8), "North", "", "").unwrap();
        person(&store, "South", 9);
        let read = |epoch: u64, south: u64| {
            let at = NOW + epoch * HOUR;
            let stakes = crate::explorer::Stakes {
                epoch,
                by_wallet: vec![(wallet(1), vec![(wallet(8), 701 * ORN), (wallet(9), south * ORN)]), (wallet(7), vec![(wallet(9), ORN)])],
            };
            store.track_crew_stakes(&stakes, at).unwrap();
            store.crew_page(maya, "", at).unwrap()["goals"][5].clone()
        };
        let first = read(1, 300);
        assert_eq!(first["split"], json!([70.0, 30.0]));
        assert_eq!(first["validator_stakes"][0]["name"], "North");
        assert_eq!(first["validator_stakes"][1]["name"], "South");
        assert_eq!(first["validator_stakes"][1]["extra_orn"], 51);
        let next = read(2, 900);
        assert_eq!(next["validator_stakes"][1]["held"], "300");
        assert_eq!(next["validator_stakes"][1]["current"], "900");
        assert!(next["validator_stakes"][1]["extra_orn"].is_null());
        assert_eq!(next["split"], first["split"]);
        assert_eq!(next["balanced"], false);
    }

    #[test]
    fn one_validator_holding_most_of_the_stake_is_not_spread() {
        let store = Store::in_memory().unwrap();
        let (crew, _maya, _sam, _ana) = crew_of_three(&store);
        let week = crew_week(NOW);
        let monday = crew_week_start(week);
        let (a, b, c) = ("aa".repeat(32), "bb".repeat(32), "cc".repeat(32));
        for h in 0..(7 * 24) {
            let t = monday + h * HOUR;
            let stakes = crate::explorer::Stakes {
                epoch: t / HOUR,
                by_wallet: vec![(wallet(1), vec![(a.clone(), 5_000 * ORN)]), (wallet(2), vec![(b.clone(), 100 * ORN)]), (wallet(3), vec![(c.clone(), 100 * ORN)])],
            };
            store.track_crew_stakes(&stakes, t).unwrap();
        }
        let goals = store.crew_goals_now(crew, monday + 6 * DAY).unwrap();
        assert_eq!(goals[5]["balanced"], false);
        assert_eq!(goals[5]["done"], goals[5]["target"]);
        store.crew_settle(monday + WEEK + HOUR).unwrap();
        let spread: bool = store.db.query_row("SELECT EXISTS(SELECT 1 FROM crew_goals WHERE crew = ?1 AND week = ?2 AND goal = 6)", params![crew, week], |r| r.get(0)).unwrap();
        assert!(!spread, "three validators, but one holds nearly all of it");
    }

    #[test]
    fn the_leaderboard_has_private_crews_without_their_address() {
        let store = Store::in_memory().unwrap();
        let (crew, _maya, _sam, _ana) = crew_of_three(&store);
        store.db.execute("UPDATE crews SET public = 0 WHERE id = ?1", [crew]).unwrap();
        let list = store.crew_list("", NOW).unwrap();
        assert_eq!(list["crews"].as_array().unwrap().len(), 0, "private crews stay off Find a crew");
        let board = list["board"].as_array().unwrap();
        assert_eq!(board.len(), 1);
        assert_eq!(board[0]["rank"], 1);
        assert!(board[0]["slug"].is_null());
        assert!(board[0]["name"].is_string());
    }

    #[test]
    fn community_top_crews_include_ones_with_no_hours_yet() {
        let store = Store::in_memory().unwrap();
        let _ = crew_of_three(&store);
        let joe = person(&store, "Joe", 9);
        store.crew_start(joe, "Quiet Ones", "", "leaf", false, NOW).unwrap();
        let list = store.crew_list("", NOW).unwrap();
        let top = list["top"].as_array().unwrap();
        assert_eq!(top.len(), 2, "every crew ranks, hours or not");
        assert!(top[1]["slug"].is_null(), "private ones without their address");
    }

    #[test]
    fn crew_rays_stop_at_the_weekly_cap() {
        let store = Store::in_memory().unwrap();
        let (crew, maya, _sam, _ana) = crew_of_three(&store);
        let week = crew_week(NOW);
        let mut total = 0;
        for about in 0..5 {
            total += store.crew_rays(maya, Kind::CrewInvite, 1000 + about, crew, week, 200 * RAY, NOW).unwrap();
        }
        let stamped = || store.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM passport_life WHERE account=?1 AND stamp='together')",
            [maya], |r| r.get::<_, bool>(0),
        ).unwrap();
        assert_eq!(total, WEEKLY_CAP);
        assert!(!stamped(), "invites do not earn a goal stamp");
        assert_eq!(store.crew_rays(maya, Kind::CrewGoal, week * 10 + 1, crew, week, 300 * RAY, NOW).unwrap(), 0);
        assert!(stamped(), "a qualifying goal counts even with no Rays left");
        assert_eq!(store.crew_rays(maya, Kind::CrewGoal, (week + 1) * 10 + 1, crew, week + 1, 300 * RAY, NOW).unwrap(), 300 * RAY);
    }

    #[test]
    fn the_list_shows_public_crews_and_private_ones_only_by_link() {
        let store = Store::in_memory().unwrap();
        let (_crew, _maya, sam, _ana) = crew_of_three(&store);
        let joe = person(&store, "Joe", 9);
        store.crew_start(joe, "Quiet Ones", "", "leaf", false, NOW).unwrap();
        let list = store.crew_list("", NOW).unwrap();
        let names: Vec<&str> = list["crews"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
        assert_eq!(names, vec!["Night Owls"]);
        assert!(store.crew_public("quiet-ones", NOW).unwrap().is_none());
        let code = store.crew_page(joe, "", NOW).unwrap()["code"].as_str().unwrap().to_string();
        let invite = store.crew_invite(&code, NOW).unwrap().unwrap();
        assert_eq!((invite["name"].as_str(), invite["inviter"]["name"].as_str()), (Some("Quiet Ones"), Some("Joe")));
        assert!(store.crew_list("owl", NOW).unwrap()["crews"].as_array().unwrap().len() == 1);
        let _ = sam;
    }
}
