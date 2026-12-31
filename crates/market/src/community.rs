//! The community feed at /community/: people's posts, replies and
//! reactions, and posts the network writes by itself after each checkpoint
//! (records, new miners, milestones), beside the miner leaderboard.
//!
//! Only accounts with a verified wallet post, reply or react: a
//! verified wallet is what ties an account to real mining. Every post is
//! screened like a Market message before anyone sees it, and can be
//! reported to the dashboard.
//!
//! Mining figures come from the explorer's record of each checkpoint's
//! rewards, which covers the checkpoints validators keep records for. An
//! address belongs to an account when the account verified it.

use crate::api::{App, Failure, refused, screened_with};
use crate::explorer::Mined;
use crate::store::{Store, now};
use crate::supers::{Place, Reacted};
use anyhow::{Result, bail};
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const MAX_POST: usize = 500;
/// Photos on one post.
pub const MAX_PICTURES: usize = 4;
/// A poll's choices: at least two, at most four, each this long at most.
pub const POLL_OPTIONS: std::ops::RangeInclusive<usize> = 2..=4;
pub const MAX_OPTION: usize = 25;
/// How long a poll may run, in hours: a day, three days or a week.
pub const POLL_HOURS: [u64; 3] = [24, 72, 168];
/// Straight after an @: people who posted or replied in this many days are offered.
const OFFER_DAYS: u64 = 30;
const POSTS_AN_HOUR: i64 = 20;
pub(crate) const PAGE: i64 = 30;
/// The reactions offered first, one tap away. Any emoji in EMOJI may be
/// left.
pub const REACTIONS: [&str; 5] = ["⛏️", "🔥", "❤️", "👏", "😂"];
/// Every emoji a reaction may be, one a line: the full set up to Emoji 14,
/// as the apps' pickers show it.
const EMOJI: &str = include_str!("emoji.txt");
/// Different emoji one post or message may carry, so none fills up with them.
pub const REACTION_KINDS: i64 = 20;

/// Whether `emoji` may be left as a reaction.
pub fn is_reaction(emoji: &str) -> bool {
    static ALL: std::sync::OnceLock<std::collections::HashSet<&'static str>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| EMOJI.lines().filter(|line| !line.is_empty()).collect()).contains(emoji)
}

/// How many names a reaction lists, for hovering over it; the rest are
/// counted ("and 3 others").
pub const REACTION_NAMES: usize = 10;
/// ORN mined that earns a milestone post.
const MILESTONES: [u64; 9] = [1, 100, 250, 500, 1_000, 5_000, 10_000, 50_000, 100_000];
/// New miners shown with a face on one hour's welcome card; more are counted.
const FACES: usize = 12;
/// New miners are welcomed in blocks of this long.
const BLOCK_SECONDS: u64 = 6 * 3600;
/// What the network posts that every app knows how to show. Newer kinds
/// (`NEWER_KINDS`) reach only apps that ask for them by name, so an older
/// Orien Wallet never shows a card it can't draw.
const KNOWN_KINDS: &str = "'post', 'record', 'welcome', 'milestone', 'streak', 'top_day'";
/// Network posts added later: a finished swap, ORN mined so far, a new validator.
pub const NEWER_KINDS: [&str; 3] = ["swap", "supply", "validator"];

/// The next round number of ORN mined to post about after `orn`: every
/// 100,000 up to a million, then every million.
pub fn next_supply_mark(orn: u64) -> u64 {
    if orn < 1_000_000 { (orn / 100_000 + 1) * 100_000 } else { (orn / 1_000_000 + 1) * 1_000_000 }
}

/// Checkpoints in a row that earn a streak post.
const STREAKS: [u64; 5] = [24, 48, 100, 168, 336];
const UNIT: u128 = 1_000_000_000;
/// Rows on each leaderboard.
const BOARD: usize = 50;

/// Who mined: an account (through its verified wallets), or an address no
/// account verified. Only accounts are ranked; addresses still count for
/// the network's news.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Miner {
    Account(i64),
    Address(String),
}

/// What the network has paid each miner, worked out from the explorer's
/// records each minute.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Board {
    pub epoch: u64,
    pub since: u64,
    pub miners: Vec<MinerRow>,
    #[serde(skip)]
    pub accounts: HashMap<i64, Stats>,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
pub struct Stats {
    /// In ORN's smallest units, as text.
    pub mined: String,
    /// Checkpoints in a row, up to the latest, that paid this miner.
    pub streak: u64,
    pub rank: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct MinerRow {
    /// The account, for the board's own use.
    #[serde(skip)]
    pub account: Option<i64>,
    pub rank: usize,
    pub name: Option<String>,
    pub picture: Option<String>,
    pub address: Option<String>,
    pub mined: String,
    pub streak: u64,
}

/// The board, kept up to date by the watcher.
#[derive(Default)]
pub struct Community {
    board: Mutex<Option<Board>>,
    /// The verified wallets the late posts were last filled in for: they
    /// are filled in again whenever someone verifies a wallet.
    owners_told: Mutex<Option<Vec<(String, i64)>>>,
}

/// Each miner's total and streak, and which miners each checkpoint paid.
struct Tally {
    totals: HashMap<Miner, u128>,
    streaks: HashMap<Miner, u64>,
}

fn whose(address: &str, owners: &HashMap<String, i64>) -> Miner {
    owners.get(address).map_or_else(|| Miner::Address(address.to_string()), |a| Miner::Account(*a))
}

/// The miners each checkpoint paid, and how much, by miner.
fn paid_by_epoch(mined: &Mined, owners: &HashMap<String, i64>) -> Vec<(u64, HashMap<Miner, u128>)> {
    mined
        .by_epoch
        .iter()
        .map(|(epoch, paid)| {
            let mut by: HashMap<Miner, u128> = HashMap::new();
            for (address, amount) in paid {
                *by.entry(whose(address, owners)).or_default() += *amount as u128;
            }
            (*epoch, by)
        })
        .collect()
}

fn tally(mined: &Mined, owners: &HashMap<String, i64>) -> Tally {
    let epochs = paid_by_epoch(mined, owners);
    let mut totals: HashMap<Miner, u128> = HashMap::new();
    for (_, by) in &epochs {
        for (miner, amount) in by {
            *totals.entry(miner.clone()).or_default() += amount;
        }
    }
    let mut streaks: HashMap<Miner, u64> = HashMap::new();
    let paid: HashMap<u64, &HashMap<Miner, u128>> = epochs.iter().map(|(e, by)| (*e, by)).collect();
    for miner in totals.keys() {
        let mut streak = 0;
        let mut epoch = mined.upto;
        while paid.get(&epoch).is_some_and(|by| by.contains_key(miner)) {
            streak += 1;
            if epoch == 0 {
                break;
            }
            epoch -= 1;
        }
        streaks.insert(miner.clone(), streak);
    }
    Tally { totals, streaks }
}

/// The leaderboard from what the network paid. `accounts` gives each
/// account's name and picture.
pub fn board(mined: &Mined, owners: &HashMap<String, i64>, accounts: &HashMap<i64, (String, Option<String>)>) -> Board {
    let tally = tally(mined, owners);
    // Only miners with a verified wallet on their profile are ranked: the
    // board is about people, not addresses.
    let mut ranked: Vec<(&Miner, u128)> =
        tally.totals.iter().filter(|(m, _)| matches!(m, Miner::Account(_))).map(|(m, t)| (m, *t)).collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    let mut board = Board { epoch: mined.upto, since: mined.since, ..Board::default() };
    for (index, (miner, total)) in ranked.iter().enumerate() {
        let streak = tally.streaks.get(*miner).copied().unwrap_or(0);
        if let Miner::Account(id) = miner {
            board.accounts.insert(*id, Stats { mined: total.to_string(), streak, rank: index + 1 });
        }
        if index < BOARD {
            let account = match miner {
                Miner::Account(id) => Some(*id),
                Miner::Address(_) => None,
            };
            let (name, picture, address) = match miner {
                Miner::Account(id) => {
                    let (name, picture) = accounts.get(id).cloned().unwrap_or_default();
                    (Some(name), picture, None)
                }
                Miner::Address(address) => (None, None, Some(address.clone())),
            };
            board.miners.push(MinerRow { account, rank: index + 1, name, picture, address, mined: total.to_string(), streak });
        }
    }
    board
}

/// A miner in a post's data: by account, so the name follows renames, or
/// by address.
fn who(miner: &Miner) -> Value {
    match miner {
        Miner::Account(id) => json!({ "account": id }),
        Miner::Address(address) => json!({ "address": address }),
    }
}

/// A post of the network's own: its kind, subject account and data.
pub type Happening = (String, Option<i64>, Value);

/// What the network says about checkpoint `epoch`: a record, who joined,
/// milestones, streaks, and yesterday's top miner.
pub fn happenings(mined: &Mined, owners: &HashMap<String, i64>, epoch: u64) -> Vec<Happening> {
    happenings_from(mined, owners, epoch).into_iter().find(|(e, _)| *e == epoch).map(|(_, said)| said).unwrap_or_default()
}

/// The same for every checkpoint from `from` on, in one pass over the
/// records: going over them again for each one took half a minute.
pub fn happenings_from(mined: &Mined, owners: &HashMap<String, i64>, from: u64) -> Vec<(u64, Vec<Happening>)> {
    let epochs = paid_by_epoch(mined, owners);
    let block = |e: u64| mined.times.get(&e).map(|t| t / BLOCK_SECONDS);
    let day = |e: u64| mined.times.get(&e).map(|t| t / 86_400);
    let mut found = Vec::new();
    // From the checkpoints gone over so far: the most miners paid in one,
    // when each miner was first paid, what each was paid in all, and until
    // when and for how long without a break.
    let mut most = 0;
    let mut first_paid: HashMap<&Miner, u64> = HashMap::new();
    let mut totals: HashMap<&Miner, u128> = HashMap::new();
    let mut streaks: HashMap<&Miner, (u64, u64)> = HashMap::new();
    for (at, (epoch, now_paid)) in epochs.iter().enumerate() {
        let epoch = *epoch;
        let addresses = mined.by_epoch.get(&epoch).map_or(0, |paid| paid.len());
        for miner in now_paid.keys() {
            let streak = streaks.entry(miner).or_insert((epoch, 0));
            *streak = (epoch, if streak.1 > 0 && streak.0 + 1 == epoch { streak.1 + 1 } else { 1 });
        }
        // Nothing to compare the first hour of the records with.
        if at > 0 && epoch >= from {
            let mut said = Vec::new();
            // A record: more miners paid than any hour before.
            if addresses > most {
                said.push(("record".to_string(), None, json!({ "epoch": epoch, "miners": addresses, "before": most })));
            }
            if let (Some(now_block), Some(last_block)) = (block(epoch), block(epoch - 1))
                && now_block != last_block
            {
                said.extend(welcome(mined, &epochs, &first_paid, epoch, last_block));
            }
            // Milestones and streaks, for people.
            for (miner, amount) in now_paid {
                let Miner::Account(id) = miner else { continue };
                let was = totals.get(miner).copied().unwrap_or(0);
                let is = was + amount;
                if let Some(mark) = MILESTONES.iter().rev().find(|m| was < **m as u128 * UNIT && is >= **m as u128 * UNIT) {
                    said.push(("milestone".to_string(), Some(*id), json!({ "epoch": epoch, "orn": mark, "mined": is.to_string() })));
                }
                let streak = streaks[miner].1;
                if STREAKS.contains(&streak) {
                    said.push(("streak".to_string(), Some(*id), json!({ "epoch": epoch, "hours": streak })));
                }
            }
            if let (Some(today), Some(yesterday)) = (day(epoch), day(epoch - 1))
                && today != yesterday
            {
                let hours = epochs.iter().filter(|(e, _)| day(*e) == Some(yesterday)).map(|(_, by)| by);
                said.extend(top_day(hours, epoch, yesterday));
            }
            found.push((epoch, said));
        }
        most = most.max(addresses);
        for (miner, amount) in now_paid {
            first_paid.entry(miner).or_insert(epoch);
            *totals.entry(miner).or_default() += amount;
        }
    }
    found
}

/// Who was paid for the first time, in the six-hour block that has just
/// ended: one welcome card per block, every newcomer on it. The block the
/// records begin in has nothing to compare with, so it gets none.
fn welcome(mined: &Mined, epochs: &[(u64, HashMap<Miner, u128>)], first_paid: &HashMap<&Miner, u64>, epoch: u64, last_block: u64) -> Option<Happening> {
    let in_block: Vec<&(u64, HashMap<Miner, u128>)> = epochs.iter().filter(|(e, _)| mined.times.get(e).map(|t| t / BLOCK_SECONDS) == Some(last_block)).collect();
    let first = in_block.first().map(|(e, _)| *e).unwrap_or(epoch);
    if first <= mined.since {
        return None;
    }
    let mut paid: HashMap<&Miner, u128> = HashMap::new();
    for (_, by) in &in_block {
        for (miner, amount) in by {
            if first_paid.get(miner).is_none_or(|e| *e >= first) {
                *paid.entry(miner).or_default() += amount;
            }
        }
    }
    if paid.is_empty() {
        return None;
    }
    let mut fresh: Vec<(&Miner, u128)> = paid.into_iter().collect();
    fresh.sort_by(|a, b| {
        let named = |m: &Miner| matches!(m, Miner::Account(_));
        named(b.0).cmp(&named(a.0)).then_with(|| b.1.cmp(&a.1)).then_with(|| a.0.cmp(b.0))
    });
    let subject = fresh.iter().find_map(|(m, _)| if let Miner::Account(id) = m { Some(*id) } else { None });
    let faces: Vec<Value> = fresh
        .iter()
        .take(FACES)
        .map(|(m, a)| {
            let mut face = who(m);
            face["paid"] = json!(a.to_string());
            face
        })
        .collect();
    let last = in_block.last().map(|(e, _)| *e).unwrap_or(epoch);
    let data = json!({ "epoch": last, "from": first, "to": last, "hours": in_block.len(), "count": fresh.len(), "miners": faces });
    Some(("welcome".to_string(), subject, data))
}

/// The day before this checkpoint's, once it is over: its top miner among
/// the members, those with a verified wallet, like the leaderboard. The
/// day's totals count everyone.
fn top_day<'a>(paid: impl Iterator<Item = &'a HashMap<Miner, u128>>, epoch: u64, day: u64) -> Option<Happening> {
    let mut by_miner: HashMap<&Miner, u128> = HashMap::new();
    let mut hours = 0u64;
    for by in paid {
        hours += 1;
        for (miner, amount) in by {
            *by_miner.entry(miner).or_default() += amount;
        }
    }
    let total: u128 = by_miner.values().sum();
    let members = by_miner.iter().filter(|(m, _)| matches!(m, Miner::Account(_)));
    let (top, amount) = members.max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))?;
    let subject = if let Miner::Account(id) = top { Some(*id) } else { None };
    let data = json!({ "epoch": epoch, "day": chrono_date(day * 86_400), "miner": who(top), "mined": amount.to_string(), "total": total.to_string(), "miners": by_miner.len(), "hours": hours });
    Some(("top_day".to_string(), subject, data))
}

/// A day as "2026-11-19", from seconds since 1970.
fn chrono_date(seconds: u64) -> String {
    // Civil-from-days, Howard Hinnant's algorithm.
    let z = (seconds / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

impl Store {
    /// Who left each reaction on `id`, first to react first, up to
    /// REACTION_NAMES each; suspended accounts aren't named.
    pub(crate) fn reactor_names(&self, room: bool, id: i64) -> Result<HashMap<String, Vec<String>>> {
        let sql = if room {
            "SELECT r.emoji, a.name FROM room_reactions r JOIN accounts a ON a.id = r.account
             WHERE r.message = ?1 AND r.account NOT IN (SELECT account FROM suspended) ORDER BY r.rowid"
        } else {
            "SELECT r.emoji, a.name FROM reactions r JOIN accounts a ON a.id = r.account
             WHERE r.post = ?1 AND r.account NOT IN (SELECT account FROM suspended) ORDER BY r.rowid"
        };
        let mut names: HashMap<String, Vec<String>> = HashMap::new();
        let mut rows = self.db.prepare_cached(sql)?;
        for row in rows.query_map(params![id], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))? {
            let (emoji, name) = row?;
            let list = names.entry(emoji).or_default();
            if list.len() < REACTION_NAMES {
                list.push(name);
            }
        }
        Ok(names)
    }

    pub(crate) fn create_community_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS posts (
                 id INTEGER PRIMARY KEY,
                 -- None for posts the network writes.
                 author INTEGER REFERENCES accounts(id) ON DELETE CASCADE,
                 -- post, or what the network says: record, welcome, milestone, streak, top_day.
                 kind TEXT NOT NULL,
                 body TEXT NOT NULL DEFAULT '',
                 data TEXT NOT NULL DEFAULT '{}',
                 -- Whom a network post is about.
                 subject INTEGER REFERENCES accounts(id) ON DELETE CASCADE,
                 parent INTEGER REFERENCES posts(id) ON DELETE CASCADE,
                 created INTEGER NOT NULL,
                 removed INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX IF NOT EXISTS posts_feed ON posts(parent, id);
             -- Photos on posts: uploaded first (post NULL), then put on a
             -- post by its author.
             CREATE TABLE IF NOT EXISTS post_pictures (
                 name TEXT PRIMARY KEY,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 post INTEGER REFERENCES posts(id) ON DELETE CASCADE,
                 position INTEGER NOT NULL DEFAULT 0,
                 width INTEGER NOT NULL,
                 height INTEGER NOT NULL,
                 created INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS post_pictures_by_post ON post_pictures(post, position);
             -- Link previews, once per address: what the page says about
             -- itself, checked (ok = 0 while fetching, or if it can't show).
             CREATE TABLE IF NOT EXISTS link_previews (
                 url TEXT PRIMARY KEY,
                 site TEXT NOT NULL DEFAULT '',
                 title TEXT NOT NULL DEFAULT '',
                 description TEXT NOT NULL DEFAULT '',
                 image TEXT,
                 width INTEGER,
                 height INTEGER,
                 fetched INTEGER NOT NULL,
                 ok INTEGER NOT NULL DEFAULT 0
             );
             -- Which link a post previews.
             CREATE TABLE IF NOT EXISTS post_links (
                 post INTEGER PRIMARY KEY REFERENCES posts(id) ON DELETE CASCADE,
                 url TEXT NOT NULL
             );
             -- Which link a group chat message previews, and a message
             -- between two people.
             CREATE TABLE IF NOT EXISTS room_links (
                 message INTEGER PRIMARY KEY REFERENCES room_messages(id) ON DELETE CASCADE,
                 url TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS message_links (
                 message INTEGER PRIMARY KEY REFERENCES messages(id) ON DELETE CASCADE,
                 url TEXT NOT NULL
             );
             -- A GIF on a post, as KLIPY gave it: loaded straight from
             -- KLIPY, never copied here.
             CREATE TABLE IF NOT EXISTS post_gifs (
                 post INTEGER PRIMARY KEY REFERENCES posts(id) ON DELETE CASCADE,
                 gif TEXT NOT NULL,
                 url TEXT NOT NULL,
                 preview TEXT NOT NULL,
                 width INTEGER NOT NULL,
                 height INTEGER NOT NULL
             );
             -- Polls: a post's choices, when it closes, and one final vote
             -- per account.
             CREATE TABLE IF NOT EXISTS polls (
                 post INTEGER PRIMARY KEY REFERENCES posts(id) ON DELETE CASCADE,
                 options TEXT NOT NULL,
                 ends INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS poll_votes (
                 post INTEGER NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 option INTEGER NOT NULL,
                 at INTEGER NOT NULL,
                 PRIMARY KEY (post, account)
             );
             -- Tips paid to a post's author: each payment, by its sender and
             -- order number, counted once. Totals show; who tipped doesn't.
             CREATE TABLE IF NOT EXISTS post_tips (
                 sender TEXT NOT NULL,
                 seq INTEGER NOT NULL,
                 post INTEGER NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
                 tipper INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
                 orn INTEGER NOT NULL,
                 at INTEGER NOT NULL,
                 PRIMARY KEY (sender, seq)
             );
             CREATE INDEX IF NOT EXISTS post_tips_by_post ON post_tips(post);
             -- (posts.reply_to, added later: the reply a reply answers.)
             -- Validators the network has had, so a new one is posted once.
             CREATE TABLE IF NOT EXISTS seen_validators (
                 account TEXT PRIMARY KEY,
                 at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS posts_by_author ON posts(author, created);
             -- For you: the last week's posts.
             CREATE INDEX IF NOT EXISTS posts_top_by_created ON posts(parent, created);
             CREATE TABLE IF NOT EXISTS reactions (
                 post INTEGER NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 emoji TEXT NOT NULL,
                 PRIMARY KEY (post, account, emoji)
             );
             -- The last checkpoint the network has posted about.
             CREATE TABLE IF NOT EXISTS community_state (
                 key TEXT PRIMARY KEY,
                 value INTEGER NOT NULL
             );",
        )?;
        let has_reply_to: bool =
            self.db.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('posts') WHERE name = 'reply_to'", [], |row| row.get(0))?;
        if !has_reply_to {
            self.db.execute("ALTER TABLE posts ADD COLUMN reply_to INTEGER REFERENCES posts(id) ON DELETE SET NULL", [])?;
        }
        Ok(())
    }

    /// Verified wallets and the accounts they belong to.
    pub(crate) fn wallet_owners(&self) -> Result<HashMap<String, i64>> {
        let mut query = self.db.prepare(
            "SELECT address, account FROM verified_wallets WHERE proven IS NOT NULL
               AND account NOT IN (SELECT account FROM suspended)",
        )?;
        let rows = query.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn names(&self) -> Result<HashMap<i64, (String, Option<String>)>> {
        let mut query = self.db.prepare("SELECT id, name, picture FROM accounts")?;
        let rows = query.query_map([], |row| Ok((row.get::<_, i64>(0)?, (row.get(1)?, row.get(2)?))))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn may_post(&self, account: i64) -> Result<()> {
        self.posting_open(account, now())?;
        if self.verified_wallets(account)?.is_empty() {
            bail!("verify one of your wallets first: only accounts with a verified wallet can post");
        }
        let lately: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM posts WHERE author = ?1 AND created > ?2",
            params![account, now().saturating_sub(3600) as i64],
            |row| row.get(0),
        )?;
        if lately >= POSTS_AN_HOUR {
            bail!("that's {POSTS_AN_HOUR} posts in an hour; take a breather and post again soon");
        }
        Ok(())
    }

    /// A post, or a reply to `parent`. Screened before this is called.
    pub fn add_post(&self, author: i64, body: &str, parent: Option<i64>) -> Result<i64> {
        self.add_reply(author, body, parent, None)
    }

    /// A post, or a reply to one; with `reply_to`, a reply that answers
    /// another reply on the same post. Answers stay one deep: answering an
    /// answer answers the reply it answered.
    pub fn add_reply(&self, author: i64, body: &str, parent: Option<i64>, reply_to: Option<i64>) -> Result<i64> {
        let body = post_text(body)?;
        self.may_post(author)?;
        let reply_to = self.reply_target(parent, reply_to)?;
        self.db.execute(
            "INSERT INTO posts (author, kind, body, parent, created, reply_to) VALUES (?1, 'post', ?2, ?3, ?4, ?5)",
            params![author, body, parent, now() as i64, reply_to],
        )?;
        let id = self.db.last_insert_rowid();
        if let Some(parent) = parent {
            self.notice_reply(id, author, parent, reply_to)?;
        }
        self.after_post(id, author, &body, parent)?;
        Ok(id)
    }

    /// Where a reply goes: checks `parent` is a post that's up, and gives
    /// the reply `reply_to` answers, one deep.
    fn reply_target(&self, parent: Option<i64>, reply_to: Option<i64>) -> Result<Option<i64>> {
        let reply_to = match (reply_to, parent) {
            (None, _) => None,
            (Some(_), None) => bail!("only a reply can answer a reply"),
            (Some(target), Some(parent)) => {
                let found: Option<(Option<i64>, Option<i64>)> = self
                    .db
                    .query_row(
                        "SELECT parent, reply_to FROM posts WHERE id = ?1 AND removed = 0 AND kind = 'post'",
                        [target],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .optional()?;
                match found {
                    Some((Some(on), answers)) if on == parent => Some(answers.unwrap_or(target)),
                    _ => bail!("that reply is gone, or is on another post"),
                }
            }
        };
        if let Some(parent) = parent {
            let open: bool = self
                .db
                .query_row("SELECT removed = 0 AND parent IS NULL FROM posts WHERE id = ?1", [parent], |row| row.get(0))
                .optional()?
                .unwrap_or(false);
            if !open {
                bail!("that post is gone, or is itself a reply");
            }
        }
        Ok(reply_to)
    }

    /// Something the network says, dated `at`: the checkpoint's time.
    pub fn add_happening(&self, kind: &str, subject: Option<i64>, data: &Value, at: u64) -> Result<()> {
        self.db.execute(
            "INSERT INTO posts (kind, data, subject, created) VALUES (?1, ?2, ?3, ?4)",
            params![kind, data.to_string(), subject, at as i64],
        )?;
        self.notice_happening(self.db.last_insert_rowid())
    }

    pub fn remove_own_post(&self, author: i64, post: i64) -> Result<bool> {
        Ok(self.db.execute("UPDATE posts SET removed = 1 WHERE id = ?1 AND author = ?2", params![post, author])? == 1)
    }

    /// Takes a post down, from the dashboard.
    pub fn remove_post(&self, post: i64) -> Result<bool> {
        Ok(self.db.execute("UPDATE posts SET removed = 1 WHERE id = ?1", [post])? == 1)
    }

    pub fn post_removed(&self, post: i64) -> Result<bool> {
        Ok(self.db.query_row("SELECT removed = 1 FROM posts WHERE id = ?1", [post], |row| row.get(0)).optional()?.unwrap_or(true))
    }

    /// Adds `emoji` from `account`, or takes it back. Gives whether it is on.
    pub fn react(&self, account: i64, post: i64, emoji: &str) -> Result<bool> {
        Ok(self.post_reaction(account, post, emoji, false)?.on())
    }

    /// As `react`, or with `super_` a super reaction (supers.rs).
    pub fn post_reaction(&self, account: i64, post: i64, emoji: &str, super_: bool) -> Result<Reacted> {
        if !is_reaction(emoji) {
            bail!("that reaction isn't an emoji");
        }
        let there: bool = self
            .db
            .query_row("SELECT removed = 0 FROM posts WHERE id = ?1", [post], |row| row.get(0))
            .optional()?
            .unwrap_or(false);
        if !there {
            bail!("that post is gone");
        }
        let reacted = self.reaction(Place::Post, post, account, emoji, super_)?;
        // Made super: its owner hears again, now of a super reaction. The
        // Rays it gave stay as they were.
        if reacted == Reacted::Upgraded {
            self.notice_reaction(post, account, emoji, false, None)?;
        }
        self.notice_reaction(post, account, emoji, reacted.on(), Some(now()))?;
        if reacted == Reacted::Added {
            crate::rays::quietly("reaction", self.rays_after_reaction(post, account));
        }
        Ok(reacted)
    }

    /// Feed posts newest first, before post `before`, or a post's replies
    /// oldest first. As seen by `viewer`. `only` narrows the feed to
    /// "people" or the "network".
    /// The feed, newest first, from `before` on; `replies_to` a post's
    /// replies instead, oldest first; `only` people or the network; `about`
    /// an account: its own posts, and the network's posts that name it.
    pub fn feed(
        &self,
        viewer: Option<i64>,
        before: Option<i64>,
        replies_to: Option<i64>,
        only: Option<&str>,
        about: Option<i64>,
        kinds: &str,
        tag: Option<&str>,
    ) -> Result<Vec<Value>> {
        let mut who = match only {
            Some("people") => " AND p.kind = 'post'".to_string(),
            Some("network") => " AND p.kind <> 'post'".to_string(),
            // Posts by the people the viewer follows, and their own.
            Some("following") => " AND p.kind = 'post' AND (p.author = ?2 OR p.author IN (SELECT followed FROM follows WHERE follower = ?2))".to_string(),
            _ => String::new(),
        };
        // Checked to be letters, numbers and underscores only.
        if let Some(tag) = tag.and_then(crate::social::tag_asked) {
            who.push_str(&format!(" AND p.id IN (SELECT post FROM post_tags WHERE tag = '{tag}')"));
        }
        // ?3 is the account, or -1 for everyone.
        let whom = " AND (?3 < 0 OR p.author = ?3 OR p.subject = ?3 OR json_extract(p.data, '$.miner.account') = ?3
                      OR EXISTS (SELECT 1 FROM json_each(p.data, '$.miners') WHERE json_extract(value, '$.account') = ?3))";
        let (filter, order) = match replies_to {
            Some(_) => (format!("p.parent = ?1{whom}"), "p.created ASC, p.id ASC"),
            None => (
                format!(
                    "p.parent IS NULL{who}{whom} AND (p.created, p.id) < (SELECT COALESCE((SELECT created FROM posts WHERE id = ?1), 9223372036854775807), ?1)"
                ),
                "p.created DESC, p.id DESC",
            ),
        };
        let key = replies_to.unwrap_or(before.unwrap_or(i64::MAX));
        // Reposts, in apps that show them: each post once, where it was last
        // shared (a new repost brings it back to the top), with who reposted
        // it. Not on a person's page, where their own reposts show as theirs,
        // nor in Network or a #tag, which plain reposts never reach.
        let shows_reposts = kinds.split(',').any(|k| k.trim() == "repost");
        let once = replies_to.is_none() && about.is_none() && shows_reposts && tag.is_none() && only != Some("network");
        let reposter = format!(
            "r.removed = 0 AND r.body = '' AND r.parent IS NULL AND r.repost IS NOT NULL
             AND r.author NOT IN (SELECT account FROM suspended)
             AND r.author NOT IN (SELECT blocker FROM blocks WHERE blocked = ?2 UNION SELECT blocked FROM blocks WHERE blocker = ?2){}",
            if only == Some("following") { " AND (r.author = ?2 OR r.author IN (SELECT followed FROM follows WHERE follower = ?2))" } else { "" }
        );
        let filter = if once {
            format!(
                "{filter} AND NOT EXISTS (SELECT 1 FROM posts r WHERE {reposter}
                   AND r.repost = (CASE WHEN p.body = '' AND p.repost IS NOT NULL THEN p.repost ELSE p.id END)
                   AND (r.created, r.id) > (p.created, p.id))"
            )
        } else {
            filter
        };
        let mut posts = self.posts_where(viewer, &filter, order, key, about, Some(kinds), true)?;
        if once {
            for post in &mut posts {
                if post["hidden"].as_bool() == Some(true) || post["reposts"].as_i64().unwrap_or(0) == 0 {
                    continue;
                }
                let Some(id) = post["id"].as_i64() else { continue };
                post["reposters"] = self.reposters(viewer, id, &reposter)?;
            }
        }
        Ok(posts)
    }

    /// Who reposted `post`, newest first: up to three faces and how many in all.
    fn reposters(&self, viewer: Option<i64>, post: i64, reposter: &str) -> Result<Value> {
        let pick = format!("FROM posts r JOIN accounts a ON a.id = r.author WHERE {reposter} AND r.repost = ?1");
        let count: i64 = self.db.query_row(&format!("SELECT COUNT(DISTINCT r.author) {pick}"), params![post, viewer.unwrap_or(-1)], |row| row.get(0))?;
        let mut query = self.db.prepare(&format!(
            "SELECT a.id, a.name, a.picture, r.author = ?2 {pick} GROUP BY a.id ORDER BY MAX(r.created) DESC LIMIT 3"
        ))?;
        let people: Vec<Value> = query
            .query_map(params![post, viewer.unwrap_or(-1)], |row| {
                Ok(json!({ "id": row.get::<_, i64>(0)?, "name": row.get::<_, String>(1)?, "picture": row.get::<_, Option<String>>(2)?, "you": row.get::<_, bool>(3)? }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(json!({ "people": people, "count": count }))
    }

    /// Posts and replies whose words hold `text`, newest first, as `viewer`
    /// sees them. Replies come as their post, once.
    pub fn search_posts(&self, viewer: Option<i64>, text: &str) -> Result<Vec<Value>> {
        let text = text.trim().to_lowercase();
        if text.chars().count() < 2 {
            return Ok(Vec::new());
        }
        let escaped: String = text.chars().flat_map(|c| if matches!(c, '%' | '_' | '\\') { vec!['\\', c] } else { vec![c] }).collect();
        let like = format!("%{escaped}%").replace('\'', "''");
        let filter = format!(
            "p.parent IS NULL AND ?1 = ?1 AND ?3 < 0 AND p.kind = 'post' AND (lower(p.body) LIKE '{like}' ESCAPE '\\'
               OR p.id IN (SELECT r.parent FROM posts r WHERE r.removed = 0 AND lower(r.body) LIKE '{like}' ESCAPE '\\'))"
        );
        let mut posts = self.posts_where(viewer, &filter, "p.created DESC, p.id DESC", 0, None, Some("repost"), true)?;
        posts.retain(|p| p["reposted_by"].is_null() && p["hidden"].is_null());
        posts.truncate(10);
        Ok(posts)
    }

    /// Tags that start with `text`, with how many posts carry each.
    pub fn search_tags(&self, text: &str) -> Result<Vec<Value>> {
        let Some(tag) = crate::social::tag_asked(text) else { return Ok(Vec::new()) };
        let mut query = self.db.prepare(
            "SELECT t.tag, COUNT(*) FROM post_tags t JOIN posts p ON p.id = t.post
             WHERE p.removed = 0 AND t.tag LIKE ?1 || '%' GROUP BY t.tag ORDER BY t.tag = ?1 DESC, COUNT(*) DESC LIMIT 5",
        )?;
        let rows = query.query_map([tag], |row| Ok(json!({ "tag": row.get::<_, String>(0)?, "posts": row.get::<_, i64>(1)? })))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// One post as `viewer` sees it, if it is still up and not a reply.
    pub fn one_post(&self, viewer: Option<i64>, id: i64) -> Result<Option<Value>> {
        Ok(self.posts_where(viewer, "p.id = ?1 AND p.parent IS NULL AND ?3 < 0", "p.id", id, None, None, true)?.into_iter().next())
    }

    /// Posts matching `filter`, where ?1 is `key`, ?2 the viewer and ?3
    /// `about`. With `kinds`, the newer kinds of network post only where
    /// named there (comma-separated): what the asking app can show.
    pub(crate) fn posts_where(
        &self,
        viewer: Option<i64>,
        filter: &str,
        order: &str,
        key: i64,
        about: Option<i64>,
        kinds: Option<&str>,
        nest: bool,
    ) -> Result<Vec<Value>> {
        let mut query = self.db.prepare(&format!(
            "SELECT p.id, p.kind, p.body, p.data, p.created, p.parent,
                    a.name, a.picture, s.name, s.picture,
                    (SELECT COUNT(*) FROM posts r WHERE r.parent = p.id AND r.removed = 0
                       AND (r.author IS NULL OR r.author NOT IN (SELECT account FROM suspended))
                       AND (r.author IS NULL OR r.author NOT IN (SELECT blocker FROM blocks WHERE blocked = ?2 UNION SELECT blocked FROM blocks WHERE blocker = ?2))),
                    p.author = ?2, a.banner, p.reply_to,
                    -- Where a tip goes: the author's Market wallet if it's
                    -- verified, otherwise their first verified wallet.
                    COALESCE(
                        (SELECT a.payout WHERE a.payout IS NOT NULL AND EXISTS (SELECT 1 FROM verified_wallets v
                            WHERE v.account = p.author AND v.address = a.payout AND v.proven IS NOT NULL)),
                        (SELECT v.address FROM verified_wallets v WHERE v.account = p.author AND v.proven IS NOT NULL
                            ORDER BY v.proven, v.address LIMIT 1)),
                    (SELECT COUNT(*) FROM post_tips t WHERE t.post = p.id),
                    (SELECT COALESCE(SUM(t.orn), 0) FROM post_tips t WHERE t.post = p.id),
                    p.author, p.subject, p.repost,
                    (SELECT COUNT(*) FROM posts r WHERE r.repost = p.id AND r.removed = 0),
                    EXISTS (SELECT 1 FROM posts r WHERE r.repost = p.id AND r.removed = 0 AND r.body = '' AND r.author = ?2)
             FROM posts p LEFT JOIN accounts a ON a.id = p.author LEFT JOIN accounts s ON s.id = p.subject
             WHERE {filter} AND p.removed = 0
               AND (p.author IS NULL OR p.author NOT IN (SELECT account FROM suspended))
               AND (p.subject IS NULL OR p.subject NOT IN (SELECT account FROM suspended))
               -- A block either way: each is gone for the other, as on other social apps.
               AND (p.author IS NULL OR p.author NOT IN (SELECT blocker FROM blocks WHERE blocked = ?2 UNION SELECT blocked FROM blocks WHERE blocker = ?2))
               AND (p.subject IS NULL OR p.subject NOT IN (SELECT blocker FROM blocks WHERE blocked = ?2 UNION SELECT blocked FROM blocks WHERE blocker = ?2))
               AND (?4 IS NULL OR p.kind IN ({KNOWN_KINDS}) OR instr(',' || ?4 || ',', ',' || p.kind || ',') > 0)
               -- Finished swaps are no longer posted: they read as spam.
               AND p.kind <> 'swap'
               -- Plain reposts: only for apps that show them, and only while
               -- the post they share is up.
               AND (p.repost IS NULL OR p.body <> '' OR (instr(',' || COALESCE(?4, '') || ',', ',repost,') > 0
                    AND EXISTS (SELECT 1 FROM posts o WHERE o.id = p.repost AND o.removed = 0)))
             ORDER BY {order} LIMIT {PAGE}"
        ))?;
        let rows = query.query_map(params![key, viewer.unwrap_or(-1), about.unwrap_or(-1), kinds], |row| {
            let person = |name: Option<String>, picture: Option<String>| name.map(|name| json!({ "name": name, "picture": picture }));
            Ok(json!({
                "id": row.get::<_, i64>(0)?,
                "kind": row.get::<_, String>(1)?,
                "body": row.get::<_, String>(2)?,
                "data": serde_json::from_str::<Value>(&row.get::<_, String>(3)?).unwrap_or(json!({})),
                "created": row.get::<_, i64>(4)?,
                "parent": row.get::<_, Option<i64>>(5)?,
                "author": person(row.get(6)?, row.get(7)?).map(|mut author| {
                    author["banner"] = json!(row.get::<_, Option<String>>(12).ok().flatten());
                    author["tip_to"] = json!(row.get::<_, Option<String>>(14).ok().flatten());
                    author["id"] = json!(row.get::<_, Option<i64>>(17).ok().flatten());
                    author
                }),
                "tips": { "count": row.get::<_, i64>(15)?, "orn": row.get::<_, i64>(16)? },
                "reply_to": row.get::<_, Option<i64>>(13)?,
                "subject": person(row.get(8)?, row.get(9)?).map(|mut subject| {
                    subject["id"] = json!(row.get::<_, Option<i64>>(18).ok().flatten());
                    subject
                }),
                "replies": row.get::<_, i64>(10)?,
                "mine": row.get::<_, Option<bool>>(11)?.unwrap_or(false),
                "feed_id": row.get::<_, i64>(0)?,
                "repost_of": row.get::<_, Option<i64>>(19)?,
                "reposts": row.get::<_, i64>(20)?,
                "reposted": row.get::<_, bool>(21)?,
            }))
        })?;
        let mut posts: Vec<Value> = rows.collect::<rusqlite::Result<_>>()?;
        self.name_faces(&mut posts)?;
        for post in &mut posts {
            for who in ["author", "subject"] {
                if let Some(account) = post[who]["id"].as_i64() {
                    post[who]["badges"] = json!(self.badges(account)?);
                    post[who]["look"] = self.look(account)?;
                }
            }
            let id = post["id"].as_i64().unwrap_or(0);
            let pictures = self.post_pictures(id)?;
            if !pictures.is_empty() {
                post["pictures"] = json!(pictures);
            }
            if let Some(gif) = self.post_gif(id)? {
                post["gif"] = gif;
            }
            if let Some(meme) = self.meme_of(id, viewer)? {
                post["meme"] = meme;
            }
            if let Some(link) = self.post_link(id)? {
                post["link"] = link;
            }
            let mine = post["mine"].as_bool().unwrap_or(false);
            if let Some(poll) = self.poll(id, viewer, mine)? {
                post["poll"] = poll;
            }
            let named = self.post_named(id)?;
            if !named.is_empty() {
                // Older apps read only the names.
                post["mentions"] = named.iter().map(|person| person["name"].clone()).collect();
                post["named"] = json!(named);
            }
            if self.ai_checked(post)? {
                post["ai_checked"] = json!(true);
            }
        }
        for post in &mut posts {
            let id = post["id"].as_i64().unwrap_or(0);
            let mut counts = self.db.prepare("SELECT emoji, COUNT(*), MAX(account = ?2) FROM reactions WHERE post = ?1 GROUP BY emoji ORDER BY MIN(rowid)")?;
            let reactions: Vec<(String, i64, bool)> = counts
                .query_map(params![id, viewer.unwrap_or(-1)], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
                .collect::<rusqlite::Result<_>>()?;
            let mut names = self.reactor_names(false, id)?;
            // What the post has earned its author in Rays, shown to everyone.
            if let Some(author) = post["author"]["id"].as_i64() {
                post["rays"] = json!(self.post_rays(id, author)?);
            }
            let mut chips: Vec<Value> = reactions
                .iter()
                .map(|(emoji, count, me)| {
                    json!({ "emoji": emoji, "count": count, "me": me, "names": names.remove(emoji).unwrap_or_default() })
                })
                .collect();
            self.mark_supers(Place::Post, id, viewer.unwrap_or(-1), &mut chips)?;
            post["reactions"] = json!(chips);
        }
        // A repost shows what it shares: a plain one as the original, with
        // who reposted it; a quote with the original inside it.
        if nest {
            for post in &mut posts {
                let Some(original) = post["repost_of"].as_i64() else { continue };
                let shared = self
                    .posts_where(viewer, "p.id = ?1 AND p.parent IS NULL AND ?3 < 0", "p.id", original, None, None, false)?
                    .into_iter()
                    .next();
                let plain = post["body"].as_str().is_some_and(str::is_empty);
                match (plain, shared) {
                    (true, Some(mut shared)) => {
                        shared["reposted_by"] = post["author"].clone();
                        shared["reposted_mine"] = post["mine"].clone();
                        shared["feed_id"] = post["id"].clone();
                        shared["created_repost"] = post["created"].clone();
                        *post = shared;
                    }
                    // Hidden from this viewer (a block): kept only so the
                    // next page starts in the right place.
                    (true, None) => *post = json!({ "id": post["id"], "feed_id": post["id"], "hidden": true }),
                    (false, Some(shared)) => post["quote"] = shared,
                    (false, None) => post["quote"] = json!({ "gone": true }),
                }
            }
        }
        Ok(posts)
    }

    /// Fills in the name and picture of every account a post's data
    /// mentions (`miners[].account`, `miner.account`), so names follow
    /// renames. Suspended accounts lose their face.
    fn name_faces(&self, posts: &mut [Value]) -> Result<()> {
        // A face shown by its address whose wallet someone has verified
        // since becomes theirs.
        let owners = self.wallet_owners()?;
        let claim = |v: &mut Value| {
            if v.get("account").is_none()
                && let Some(id) = v.get("address").and_then(Value::as_str).and_then(|a| owners.get(a))
            {
                v["account"] = json!(id);
            }
        };
        for post in posts.iter_mut() {
            if let Some(list) = post["data"]["miners"].as_array_mut() {
                list.iter_mut().for_each(claim);
            }
            if post["data"]["miner"].is_object() {
                claim(&mut post["data"]["miner"]);
            }
        }
        let mut ids: Vec<i64> = Vec::new();
        let mut visit = |v: &Value| {
            if let Some(id) = v.get("account").and_then(Value::as_i64) {
                ids.push(id);
            }
        };
        for post in posts.iter() {
            if let Some(list) = post["data"]["miners"].as_array() {
                list.iter().for_each(&mut visit);
            }
            visit(&post["data"]["miner"]);
        }
        if ids.is_empty() {
            return Ok(());
        }
        let mut names: HashMap<i64, (String, Option<String>)> = HashMap::new();
        for id in ids {
            if let Some(found) = self
                .db
                .query_row(
                    "SELECT name, picture FROM accounts WHERE id = ?1 AND id NOT IN (SELECT account FROM suspended)",
                    [id],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)),
                )
                .optional()?
            {
                names.insert(id, found);
            }
        }
        let badges: HashMap<i64, Vec<String>> = names.keys().map(|id| (*id, self.badges(*id).unwrap_or_default())).collect();
        let fill = |v: &mut Value| {
            if let Some(id) = v.get("account").and_then(Value::as_i64) {
                if let Some((name, picture)) = names.get(&id) {
                    v["name"] = json!(name);
                    v["picture"] = json!(picture);
                    v["badges"] = json!(badges.get(&id).cloned().unwrap_or_default());
                }
            }
        };
        for post in posts.iter_mut() {
            if let Some(list) = post["data"]["miners"].as_array_mut() {
                list.iter_mut().for_each(fill);
            }
            if post["data"]["miner"].is_object() {
                fill(&mut post["data"]["miner"]);
            }
        }
        Ok(())
    }

    /// Notes a photo uploaded for a post that isn't written yet.
    pub fn add_post_picture(&self, account: i64, name: &str, width: u32, height: u32) -> Result<()> {
        self.db.execute(
            "INSERT INTO post_pictures (name, account, width, height, created) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![name, account, width, height, now() as i64],
        )?;
        Ok(())
    }

    /// Forgets the photos uploaded before `before` that were never put on a
    /// post or sent in a chat (sending one moves it out of this table).
    /// Gives their names, for their files to go too.
    fn forget_unused_pictures(&self, before: u64) -> Result<Vec<String>> {
        let mut statement = self.db.prepare("DELETE FROM post_pictures WHERE post IS NULL AND created < ?1 RETURNING name")?;
        let names = statement.query_map([before as i64], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(names)
    }

    /// A post's photos, in order: {name, width, height}.
    pub(crate) fn post_pictures(&self, post: i64) -> Result<Vec<Value>> {
        let mut statement = self.db.prepare("SELECT name, width, height FROM post_pictures WHERE post = ?1 ORDER BY position")?;
        let rows = statement.query_map([post], |row| {
            Ok(json!({ "name": row.get::<_, String>(0)?, "width": row.get::<_, i64>(1)?, "height": row.get::<_, i64>(2)? }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A post's link preview, once it's fetched and passed its checks:
    /// {url, site, title, description, image: {name, width, height} | null}.
    fn post_link(&self, post: i64) -> Result<Option<Value>> {
        self.linked("post_links", "post", post)
    }

    /// A group chat message's link preview, as a post's.
    pub(crate) fn room_link(&self, message: i64) -> Result<Option<Value>> {
        self.linked("room_links", "message", message)
    }

    /// A message's link preview, as a post's.
    pub(crate) fn message_link(&self, message: i64) -> Result<Option<Value>> {
        self.linked("message_links", "message", message)
    }

    fn linked(&self, table: &str, column: &str, id: i64) -> Result<Option<Value>> {
        Ok(self
            .db
            .prepare_cached(&format!(
                "SELECT l.url, l.site, l.title, l.description, l.image, l.width, l.height
                 FROM {table} p JOIN link_previews l ON l.url = p.url WHERE p.{column} = ?1 AND l.ok = 1"
            ))?
            .query_row(
                [id],
                |row| {
                    let image: Option<String> = row.get(4)?;
                    Ok(json!({
                        "url": row.get::<_, String>(0)?,
                        "site": row.get::<_, String>(1)?,
                        "title": row.get::<_, String>(2)?,
                        "description": row.get::<_, String>(3)?,
                        "image": image.map(|name| json!({ "name": name, "width": row.get::<_, Option<i64>>(5).ok().flatten(), "height": row.get::<_, Option<i64>>(6).ok().flatten() })),
                    }))
                },
            )
            .optional()?)
    }

    /// Notes the link a new post previews. Returns whether its preview
    /// still has to be fetched: not fetched before, or over a week ago.
    pub fn link_post(&self, post: i64, url: &str) -> Result<bool> {
        self.db.execute("INSERT OR REPLACE INTO post_links (post, url) VALUES (?1, ?2)", params![post, url])?;
        self.claim_preview(url)
    }

    /// The same for a group chat message.
    pub fn link_room_message(&self, message: i64, url: &str) -> Result<bool> {
        self.db.execute("INSERT OR REPLACE INTO room_links (message, url) VALUES (?1, ?2)", params![message, url])?;
        self.claim_preview(url)
    }

    /// The same for a message between two people.
    pub fn link_message(&self, message: i64, url: &str) -> Result<bool> {
        self.db.execute("INSERT OR REPLACE INTO message_links (message, url) VALUES (?1, ?2)", params![message, url])?;
        self.claim_preview(url)
    }

    fn claim_preview(&self, url: &str) -> Result<bool> {
        let week_ago = now().saturating_sub(7 * 24 * 3600) as i64;
        // Claimed here, so a link posted twice at once is fetched once.
        let claimed = self.db.execute(
            "INSERT INTO link_previews (url, fetched, ok) VALUES (?1, ?2, 0)
             ON CONFLICT (url) DO UPDATE SET fetched = ?2, ok = 0 WHERE link_previews.fetched < ?3",
            params![url, now() as i64, week_ago],
        )?;
        Ok(claimed == 1)
    }

    /// Keeps a fetched preview: shown if `ok`.
    pub fn save_preview(&self, url: &str, page: &crate::links::Page, image: Option<(&str, u32, u32)>, ok: bool) -> Result<()> {
        self.db.execute(
            "UPDATE link_previews SET site = ?2, title = ?3, description = ?4, image = ?5, width = ?6, height = ?7, ok = ?8 WHERE url = ?1",
            params![url, page.site, page.title, page.description, image.map(|i| i.0), image.map(|i| i.1), image.map(|i| i.2), ok],
        )?;
        // Group chat messages with it redraw on the next poll.
        self.db.execute(
            "UPDATE room_messages SET version = (SELECT COALESCE(MAX(version), 0) + 1 FROM room_messages)
             WHERE id IN (SELECT message FROM room_links WHERE url = ?1)",
            [url],
        )?;
        Ok(())
    }

    /// A post's GIF: {id, url, preview, width, height}.
    fn post_gif(&self, post: i64) -> Result<Option<Value>> {
        Ok(self
            .db
            .query_row("SELECT gif, url, preview, width, height FROM post_gifs WHERE post = ?1", [post], |row| {
                Ok(json!({
                    "id": row.get::<_, String>(0)?,
                    "url": row.get::<_, String>(1)?,
                    "preview": row.get::<_, String>(2)?,
                    "width": row.get::<_, i64>(3)?,
                    "height": row.get::<_, i64>(4)?,
                }))
            })
            .optional()?)
    }

    /// A poll as `viewer` sees it: how many voted always; each choice's
    /// votes once they voted, it closed, or it's their own.
    fn poll(&self, post: i64, viewer: Option<i64>, mine: bool) -> Result<Option<Value>> {
        let found: Option<(String, i64)> = self
            .db
            .query_row("SELECT options, ends FROM polls WHERE post = ?1", [post], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()?;
        let Some((options, ends)) = found else { return Ok(None) };
        let options: Vec<String> = serde_json::from_str(&options).unwrap_or_default();
        let mut counts = vec![0i64; options.len()];
        let mut statement = self.db.prepare("SELECT option, COUNT(*) FROM poll_votes WHERE post = ?1 GROUP BY option")?;
        for row in statement.query_map([post], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))? {
            let (option, count) = row?;
            if let Some(slot) = counts.get_mut(option as usize) {
                *slot = count;
            }
        }
        let voted: Option<i64> = match viewer {
            Some(viewer) => self
                .db
                .query_row("SELECT option FROM poll_votes WHERE post = ?1 AND account = ?2", params![post, viewer], |row| row.get(0))
                .optional()?,
            None => None,
        };
        let closed = now() as i64 >= ends;
        let shown = voted.is_some() || closed || mine;
        let options: Vec<Value> = options
            .iter()
            .zip(&counts)
            .map(|(text, votes)| json!({ "text": text, "votes": if shown { json!(votes) } else { Value::Null } }))
            .collect();
        Ok(Some(json!({ "options": options, "total": counts.iter().sum::<i64>(), "ends": ends, "closed": closed, "voted": voted })))
    }

    /// Puts photos the author uploaded on their new post, in order.
    fn attach_pictures(&self, author: i64, post: i64, names: &[String]) -> Result<()> {
        if names.len() > MAX_PICTURES {
            bail!("a post has at most {MAX_PICTURES} photos");
        }
        for (position, name) in names.iter().enumerate() {
            let taken = self.db.execute(
                "UPDATE post_pictures SET post = ?3, position = ?4 WHERE name = ?1 AND account = ?2 AND post IS NULL",
                params![name, author, post, position as i64],
            )?;
            if taken == 0 {
                bail!("a photo on this post wasn't uploaded by you, or is on another post already");
            }
        }
        Ok(())
    }

    /// A poll's choices, tidied, or why they can't be one.
    pub fn poll_options(options: &[String], hours: u64) -> Result<Vec<String>> {
        let options: Vec<String> = options.iter().map(|o| o.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
        if !POLL_OPTIONS.contains(&options.len()) {
            bail!("a poll has 2 to 4 choices");
        }
        if options.iter().any(|o| o.is_empty() || o.chars().count() > MAX_OPTION) {
            bail!("each choice is 1 to {MAX_OPTION} characters");
        }
        if !POLL_HOURS.contains(&hours) {
            bail!("a poll runs for 1 day, 3 days or 7 days");
        }
        Ok(options)
    }

    /// A new post with photos, a GIF or a poll, or with `parent` a reply
    /// with photos or a GIF (polls are for posts). Checked and screened
    /// already.
    #[allow(clippy::too_many_arguments)]
    pub fn add_post_with(
        &self,
        author: i64,
        body: &str,
        parent: Option<i64>,
        reply_to: Option<i64>,
        pictures: &[String],
        poll: Option<(&[String], u64)>,
        gif: Option<&Gif>,
    ) -> Result<i64> {
        self.may_post(author)?;
        if parent.is_some() && poll.is_some() {
            bail!("polls are for posts, not replies");
        }
        let reply_to = self.reply_target(parent, reply_to)?;
        let body = body.trim().replace("\r\n", "\n");
        if body.chars().count() > MAX_POST {
            bail!("a post is at most {MAX_POST} characters");
        }
        if body.is_empty() && ((pictures.is_empty() && gif.is_none()) || poll.is_some()) {
            bail!("write something first");
        }
        if let Some(gif) = gif {
            gif.checked()?;
        }
        // Checked before anything is saved.
        let poll = match poll {
            Some((options, hours)) => Some((Store::poll_options(options, hours)?, hours)),
            None => None,
        };
        if pictures.len() > MAX_PICTURES {
            bail!("a post has at most {MAX_PICTURES} photos");
        }
        let at = now();
        // Nobody sees the post before its photos, GIF and poll are there.
        self.db.execute_batch("SAVEPOINT whole_post")?;
        self.db.execute(
            "INSERT INTO posts (author, kind, body, parent, created, reply_to) VALUES (?1, 'post', ?2, ?3, ?4, ?5)",
            params![author, body, parent, at as i64, reply_to],
        )?;
        let id = self.db.last_insert_rowid();
        let done = (|| -> Result<()> {
            self.attach_pictures(author, id, pictures)?;
            if let Some(gif) = gif {
                self.db.execute(
                    "INSERT INTO post_gifs (post, gif, url, preview, width, height) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![id, gif.id_text(), gif.url, gif.preview, gif.width, gif.height],
                )?;
            }
            if let Some((options, hours)) = poll {
                self.db.execute(
                    "INSERT INTO polls (post, options, ends) VALUES (?1, ?2, ?3)",
                    params![id, serde_json::to_string(&options)?, (at + hours * 3600) as i64],
                )?;
            }
            Ok(())
        })();
        if let Err(error) = done {
            self.db.execute("DELETE FROM posts WHERE id = ?1", [id])?;
            self.db.execute("UPDATE post_pictures SET post = NULL WHERE post = ?1", [id])?;
            self.db.execute_batch("RELEASE whole_post")?;
            return Err(error);
        }
        self.db.execute_batch("RELEASE whole_post")?;
        if let Some(parent) = parent {
            self.notice_reply(id, author, parent, reply_to)?;
        }
        self.after_post(id, author, &body, parent)?;
        Ok(id)
    }

    /// `account` votes for choice `option` on a poll: once, and finally.
    pub fn vote(&self, post: i64, account: i64, option: usize) -> Result<Value> {
        let found: Option<(String, i64)> = self
            .db
            .query_row(
                "SELECT l.options, l.ends FROM polls l JOIN posts p ON p.id = l.post WHERE l.post = ?1 AND p.removed = 0",
                [post],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((options, ends)) = found else { bail!("there is no such poll") };
        let count = serde_json::from_str::<Vec<String>>(&options).map_or(0, |o| o.len());
        if option >= count {
            bail!("there is no such choice");
        }
        if now() as i64 >= ends {
            bail!("this poll has closed");
        }
        let new = self.db.execute(
            "INSERT OR IGNORE INTO poll_votes (post, account, option, at) VALUES (?1, ?2, ?3, ?4)",
            params![post, account, option as i64, now() as i64],
        )? == 1;
        if !new {
            bail!("you voted on this poll already");
        }
        let mine: bool = self.db.query_row("SELECT author = ?2 FROM posts WHERE id = ?1", params![post, account], |row| row.get(0))?;
        Ok(self.poll(post, Some(account), mine)?.expect("just voted"))
    }

    /// Who a tip on `post` goes to, and the wallets it may be paid to: a
    /// person's post or reply that's still up.
    pub fn tip_target(&self, post: i64) -> Result<(i64, Vec<String>)> {
        let author: Option<i64> = self
            .db
            .query_row(
                "SELECT author FROM posts WHERE id = ?1 AND kind = 'post' AND removed = 0 AND author IS NOT NULL",
                [post],
                |row| row.get(0),
            )
            .optional()?;
        let Some(author) = author else { bail!("there is no such post") };
        let wallets = self.verified_wallets(author)?.into_iter().map(|w| w.address).collect();
        Ok((author, wallets))
    }

    /// A post's tips: how many, and how much in all (ORN's smallest units).
    pub fn tips_of(&self, post: i64) -> Result<(i64, i64)> {
        Ok(self.db.query_row(
            "SELECT COUNT(*), COALESCE(SUM(orn), 0) FROM post_tips WHERE post = ?1",
            [post],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    }

    /// Whether a payment already counts as a tip.
    pub fn tip_known(&self, sender: &str, seq: u64) -> Result<bool> {
        Ok(self
            .db
            .query_row("SELECT 1 FROM post_tips WHERE sender = ?1 AND seq = ?2", params![sender, seq as i64], |_| Ok(()))
            .optional()?
            .is_some())
    }

    /// Counts a verified payment as a tip on `post`, once, and tells its
    /// author who sent it. Returns whether it was new.
    pub fn add_tip(&self, post: i64, tipper: i64, sender: &str, seq: u64, orn: u64) -> Result<bool> {
        let at = now();
        let new = self.db.execute(
            "INSERT OR IGNORE INTO post_tips (sender, seq, post, tipper, orn, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![sender, seq as i64, post, tipper, orn as i64, at as i64],
        )? == 1;
        if new && let (author, _) = self.tip_target(post)? {
            self.notice_tip(author, post, tipper, orn, at)?;
        }
        Ok(new)
    }

    fn state(&self, key: &str) -> Result<Option<u64>> {
        Ok(self
            .db
            .query_row("SELECT value FROM community_state WHERE key = ?1", [key], |row| row.get::<_, i64>(0))
            .optional()?
            .map(|v| v as u64))
    }

    fn set_state(&self, key: &str, value: u64) -> Result<()> {
        self.db.execute(
            "INSERT INTO community_state (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = ?2",
            params![key, value as i64],
        )?;
        Ok(())
    }

    /// Posts the round number of ORN mined that `released` (whole ORN) has
    /// just passed, once: every 100,000 up to a million, then every million.
    /// The first time, it notes where things stand and posts nothing, so
    /// only marks passed from then on are posted. `cap` is all the ORN
    /// there will ever be.
    pub fn tell_supply(&self, released: u64, cap: u64, at: u64) -> Result<bool> {
        let passed = if released < 1_000_000 { released / 100_000 * 100_000 } else { released / 1_000_000 * 1_000_000 };
        let Some(told) = self.state("supply_told")? else {
            self.set_state("supply_told", passed)?;
            return Ok(false);
        };
        if passed < next_supply_mark(told) {
            return Ok(false);
        }
        let share = if cap > 0 { passed as f64 / cap as f64 * 100.0 } else { 0.0 };
        self.add_happening("supply", None, &json!({ "orn": passed, "cap": cap, "share": share }), at)?;
        self.set_state("supply_told", passed)?;
        Ok(true)
    }

    /// Posts each validator the network hasn't had before: `seats` is every
    /// seat now, (account, seat). The first time, the ones there are noted
    /// without a post.
    pub fn tell_validators(&self, seats: &[(String, usize)], at: u64) -> Result<usize> {
        let first: bool = self.db.query_row("SELECT COUNT(*) = 0 FROM seen_validators", [], |row| row.get(0))?;
        let mut told = 0;
        for (account, seat) in seats {
            let new = self.db.execute("INSERT OR IGNORE INTO seen_validators (account, at) VALUES (?1, ?2)", params![account, at as i64])? == 1;
            if new && !first {
                self.add_happening("validator", None, &json!({ "account": account, "seat": seat + 1, "seats": seats.len() }), at)?;
                told += 1;
            }
        }
        Ok(told)
    }

    fn last_told(&self) -> Result<Option<u64>> {
        Ok(self
            .db
            .query_row("SELECT value FROM community_state WHERE key = 'told'", [], |row| row.get::<_, i64>(0))
            .optional()?
            .map(|v| v as u64))
    }

    fn set_told(&self, epoch: u64) -> Result<()> {
        self.db.execute(
            "INSERT INTO community_state (key, value) VALUES ('told', ?1) ON CONFLICT (key) DO UPDATE SET value = ?1",
            [epoch as i64],
        )?;
        Ok(())
    }

    /// Posts what the network has to say about the checkpoints after the last
    /// one told, up to `upto`. The first time, that is every checkpoint the
    /// records cover, each post dated when its checkpoint was made, so the
    /// feed has the network's whole story from the start.
    pub fn tell(&self, mined: &Mined, said: &[(u64, Vec<Happening>)]) -> Result<()> {
        let told = self.last_told()?.unwrap_or(mined.since);
        for (epoch, said) in said.iter().filter(|(epoch, _)| *epoch > told) {
            let at = mined.times.get(epoch).copied().unwrap_or_else(now);
            for (kind, subject, data) in said {
                self.add_happening(kind, *subject, data, at)?;
            }
            self.set_told(*epoch)?;
        }
        if mined.upto > told { self.set_told(mined.upto) } else { Ok(()) }
    }

    /// Fills in what the network would have said had today's verified
    /// wallets been verified all along: the milestones and streaks of
    /// someone who verified their wallet after they started mining, and
    /// the top miner of each past day that has no post yet. Each is dated
    /// at its own checkpoint, so it sits in the feed where it happened.
    /// A day that already has its top miner keeps it. Nothing is said
    /// twice, a post taken down included, so this can run again and again.
    pub fn tell_late(&self, mined: &Mined, said: &[(u64, Vec<Happening>)]) -> Result<usize> {
        // What each post there already is about: (kind, account, checkpoint
        // or day).
        let mut posted: HashSet<(String, Option<i64>, String)> = self
            .db
            .prepare(
                "SELECT kind, CASE kind WHEN 'top_day' THEN NULL ELSE subject END,
                        CAST(CASE kind WHEN 'top_day' THEN json_extract(data, '$.day') ELSE json_extract(data, '$.epoch') END AS TEXT)
                 FROM posts WHERE kind IN ('top_day', 'milestone', 'streak') AND data IS NOT NULL",
            )?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get::<_, Option<String>>(2)?.unwrap_or_default())))?
            .collect::<rusqlite::Result<_>>()?;
        let mut added = 0;
        for (epoch, said) in said.iter().filter(|(epoch, _)| *epoch > mined.since) {
            for (kind, subject, data) in said {
                let about = match (kind.as_str(), subject) {
                    ("top_day", _) => (kind.clone(), None, data["day"].as_str().unwrap_or_default().to_string()),
                    ("milestone" | "streak", Some(_)) => (kind.clone(), *subject, epoch.to_string()),
                    // Records and welcome cards are about everyone, and were said at the time.
                    _ => continue,
                };
                if posted.insert(about) {
                    let at = mined.times.get(epoch).copied().unwrap_or_else(now);
                    self.add_happening(kind, *subject, data, at)?;
                    added += 1;
                }
            }
        }
        Ok(added)
    }
}

fn post_text(text: &str) -> Result<String> {
    let text = text.trim().replace("\r\n", "\n");
    if text.is_empty() {
        bail!("write something first");
    }
    if text.chars().count() > MAX_POST {
        bail!("a post is at most {MAX_POST} characters");
    }
    if text.chars().any(|c| c.is_control() && c != '\n') {
        bail!("a post can't hold control characters");
    }
    Ok(text)
}

impl Community {
    fn refresh(&self, app: &App) {
        let Some(mined) = app.explorer().mined(app.payments().as_ref()) else { return };
        crate::explorer::name_new_wallets(app);
        let store = app.store();
        if let Err(error) = store.track_referral_mining(&mined) {
            eprintln!("referrals: could not record mining progress: {error:#}");
        }
        if let Err(error) = store.track_wheel_mining(&mined, crate::store::now()) {
            eprintln!("wheel: could not record mining hours: {error:#}");
        }
        if let Err(error) = store.track_crew_mining(&mined, crate::store::now()) {
            eprintln!("crews: could not record mining hours: {error:#}");
        }
        let (Ok(owners), Ok(names), Ok(last)) = (store.wallet_owners(), store.names(), store.last_told()) else { return };
        // Everyone else waits while the store is held, so what there is to
        // say is worked out without it.
        drop(store);
        // On start, and whenever someone verifies (or loses) a wallet.
        let mut now_owners: Vec<(String, i64)> = owners.iter().map(|(a, id)| (a.clone(), *id)).collect();
        now_owners.sort();
        let mut told = self.owners_told.lock().unwrap();
        let late = told.as_ref() != Some(&now_owners);
        let last = last.unwrap_or(mined.since);
        if late || mined.upto > last {
            if let Err(error) = app.track_passport_mining(&mined) {
                eprintln!("passport: could not settle Makers mining progress: {error:#}");
            }
            let sparks = crate::passport::life::first_rewards(&mined, &owners);
            if let Err(error) = app.store().record_sparks(sparks) {
                eprintln!("passport: could not record mining stamps: {error:#}");
            }
        }
        let said = if late || mined.upto > last { happenings_from(&mined, &owners, if late { mined.since } else { last } + 1) } else { Vec::new() };
        let store = app.store();
        if let Err(error) = store.tell(&mined, &said) {
            eprintln!("community: could not post the network's news: {error:#}");
        }
        if late {
            match store.tell_late(&mined, &said) {
                Ok(added) => {
                    if added > 0 {
                        eprintln!("community: filled in {added} posts from before wallets were verified");
                    }
                    *told = Some(now_owners);
                }
                Err(error) => eprintln!("community: could not fill in past posts: {error:#}"),
            }
        }
        drop(told);
        drop(store);
        *self.board.lock().unwrap() = Some(board(&mined, &owners, &names));
        // The network's own news: ORN mined so far, and new validators.
        if let Ok(overview) = app.explorer().overview(app.payments().as_ref()) {
            let store = app.store();
            let at = crate::store::now();
            if let Some(supply) = &overview.supply {
                let whole = |units: &str| units.parse::<u128>().map_or(0, |n| (n / 1_000_000_000) as u64);
                if let Err(error) = store.tell_supply(whole(&supply.released), whole(&supply.cap), at) {
                    eprintln!("community: could not post ORN mined: {error:#}");
                }
            }
            let seats: Vec<(String, usize)> =
                // Known by account, or by address for the launch validators, which have none.
                overview
                    .validators
                    .iter()
                    .map(|v| (v.account.clone().unwrap_or_else(|| v.address.clone()), v.seat))
                    .filter(|(id, _)| !id.is_empty())
                    .collect();
            if !seats.is_empty()
                && let Err(error) = store.tell_validators(&seats, at)
            {
                eprintln!("community: could not post new validators: {error:#}");
            }
        }
    }

    fn snapshot(&self) -> Option<Board> {
        self.board.lock().unwrap().clone()
    }

    /// Members whose names contain `text`, the closest first: name and
    /// picture, and whether they verified a wallet.
    pub(crate) fn find_members(&self, store: &Store, text: &str, viewer: Option<i64>) -> Result<Vec<Value>> {
        let query = text.trim().to_lowercase();
        if query.chars().count() < 2 {
            return Ok(Vec::new());
        }
        let escaped: String = query.chars().flat_map(|c| if matches!(c, '%' | '_' | '\\') { vec!['\\', c] } else { vec![c] }).collect();
        let mut statement = store.db.prepare(
            "SELECT a.id, a.name, a.picture,
                    EXISTS (SELECT 1 FROM verified_wallets v WHERE v.account = a.id AND v.proven IS NOT NULL)
             FROM accounts a
             WHERE lower(a.name) LIKE ?1 ESCAPE '\\' AND a.id NOT IN (SELECT account FROM suspended)
               AND a.id NOT IN (SELECT blocker FROM blocks WHERE blocked = ?4 UNION SELECT blocked FROM blocks WHERE blocker = ?4)
             ORDER BY lower(a.name) = ?2 DESC, lower(a.name) LIKE ?3 ESCAPE '\\' DESC, lower(a.name), a.id
             LIMIT 8",
        )?;
        let rows = statement.query_map(params![format!("%{escaped}%"), query, format!("{escaped}%"), viewer.unwrap_or(-1)], |row| {
            let id: i64 = row.get(0)?;
            Ok((id, row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?, row.get::<_, bool>(3)?))
        })?;
        self.member_rows(store, rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Whom to offer as someone starts an @ in a post, before there are
    /// enough letters to search everyone: the people `viewer` follows, then
    /// those who posted or replied lately, the latest first. Names that start
    /// with `text` (nothing, or a letter) come before names that hold it.
    pub(crate) fn offer_members(&self, store: &Store, text: &str, viewer: Option<i64>) -> Result<Vec<Value>> {
        let since = crate::store::now().saturating_sub(OFFER_DAYS * 24 * 3600) as i64;
        let mut statement = store.db.prepare_cached(
            "WITH recent AS (
                 SELECT author AS account, MAX(created) AS latest FROM posts
                 WHERE created > ?1 AND removed = 0 AND author IS NOT NULL AND kind = 'post'
                   -- Not plain reposts, which say nothing.
                   AND (repost IS NULL OR body <> '')
                 GROUP BY author
             ), followed AS (SELECT followed AS account FROM follows WHERE follower = ?2)
             SELECT a.id, a.name, a.picture,
                    EXISTS (SELECT 1 FROM verified_wallets v WHERE v.account = a.id AND v.proven IS NOT NULL)
             FROM (SELECT account FROM recent UNION SELECT account FROM followed) o
             JOIN accounts a ON a.id = o.account LEFT JOIN recent r ON r.account = a.id
             WHERE a.id <> ?2 AND instr(lower(a.name), ?3) > 0 AND a.id NOT IN (SELECT account FROM suspended)
               AND a.id NOT IN (SELECT blocker FROM blocks WHERE blocked = ?2 UNION SELECT blocked FROM blocks WHERE blocker = ?2)
             ORDER BY substr(lower(a.name), 1, length(?3)) = ?3 DESC, a.id IN (SELECT account FROM followed) DESC,
                      COALESCE(r.latest, 0) DESC, lower(a.name), a.id
             LIMIT 8",
        )?;
        let rows = statement.query_map(params![since, viewer.unwrap_or(-1), text.to_lowercase()], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?;
        self.member_rows(store, rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Members as the @ list and search show them: name, picture, whether they
    /// verified a wallet, given their rank, badges and look.
    fn member_rows(&self, store: &Store, rows: Vec<(i64, String, Option<String>, bool)>) -> Result<Vec<Value>> {
        let mut found = Vec::new();
        for (id, name, picture, verified) in rows {
            let rank = self.stats_of(id).map(|stats| stats.rank);
            let badges = store.badges(id).unwrap_or_default();
            let look = store.look(id).unwrap_or(Value::Null);
            found.push(json!({ "name": name, "picture": picture, "verified": verified, "rank": rank, "badges": badges, "look": look }));
        }
        Ok(found)
    }

    /// An account's rank, ORN mined and streak, when its verified wallets
    /// have been paid for mining.
    pub(crate) fn stats_of(&self, account: i64) -> Option<Stats> {
        self.board.lock().unwrap().as_ref().and_then(|b| b.accounts.get(&account).cloned())
    }
}

/// Keeps the leaderboards current and posts the network's news, each minute.
pub fn watch(app: Arc<App>) {
    std::thread::spawn(move || {
        let mut swept: Option<Instant> = None;
        loop {
            if let Err(error) = app.store().settle_life(now(), app.orientube_library()) {
                eprintln!("passport: could not settle stamps: {error:#}");
            }
            if let Err(error) = app.store().settle_makers(now()) {
                eprintln!("passport: could not settle Makers stamps: {error:#}");
            }
            app.community().refresh(&app);
            if swept.is_none_or(|at| at.elapsed() >= Duration::from_secs(3600)) {
                sweep_pictures(&app);
                swept = Some(Instant::now());
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}

/// How long an uploaded photo waits for its post, in seconds.
const UNUSED_PICTURE: u64 = 24 * 3600;

/// Removes the photos uploaded over a day ago and never used.
fn sweep_pictures(app: &App) {
    let unused = app.store().forget_unused_pictures(now().saturating_sub(UNUSED_PICTURE));
    match unused {
        Ok(names) => names.iter().for_each(|name| app.images().remove(name)),
        Err(error) => eprintln!("community: could not remove unused photos: {error:#}"),
    }
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/community/feed", get(feed))
        .route("/api/market/community/seen", post(saw))
        .route("/api/market/community/board", get(board_answer))
        .route("/api/market/community/posts", post(new_post))
        .route("/api/market/community/posts/{id}", get(replies).delete(remove_post))
        .route("/api/market/community/posts/{id}/react", post(react))
        .route("/api/market/community/posts/{id}/tips", post(tip))
        .route("/api/market/community/posts/{id}/vote", post(vote))
        .route("/api/market/community/gifs/key", get(gif_key))
        .route(
            "/api/market/community/pictures",
            post(add_picture).layer(axum::extract::DefaultBodyLimit::max(crate::images::MAX_UPLOAD)),
        )
        .route("/api/market/community/members", get(members))
}

fn viewer(app: &App, headers: &HeaderMap) -> Option<i64> {
    app.signed_in(headers).ok()
}

#[derive(Deserialize)]
pub struct Before {
    before: Option<i64>,
    only: Option<String>,
    /// The newer kinds of network post this app can show, comma-separated
    /// ("swap,supply,validator"). Older apps send none and see none.
    #[serde(default)]
    kinds: String,
    /// An account's name: only its own posts and the network's posts about it.
    about: Option<String>,
    /// Only posts with this #tag.
    tag: Option<String>,
    /// For you: the time its ranking is worked out at, so pages stay
    /// stable (unix seconds; now when left out, and never over a day old).
    at: Option<u64>,
    /// For you: how many posts of the ranking to skip.
    skip: Option<usize>,
    /// For you: a number the app picks for each visit, so visits differ and
    /// one visit's pages don't. Without it, the plain order.
    mix: Option<u32>,
}

/// Posts that were on the reader's screen.
#[derive(Deserialize)]
struct Saw {
    posts: Vec<i64>,
}

/// Notes what the reader has seen, so For you starts with the rest.
async fn saw(State(app): State<Arc<App>>, headers: HeaderMap, Json(given): Json<Saw>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    app.store().saw_posts(account, &given.posts, now())?;
    Ok(Json(json!({})).into_response())
}

#[derive(Deserialize)]
pub struct Find {
    q: String,
}

async fn members(State(app): State<Arc<App>>, headers: HeaderMap, Query(find): Query<Find>) -> Result<Response, Failure> {
    let me = viewer(&app, &headers);
    let typed = find.q.trim();
    let start = typed.strip_prefix('@').unwrap_or(typed);
    let found = if start.chars().count() < 2 {
        app.community().offer_members(&app.store(), start, me)?
    } else {
        app.community().find_members(&app.store(), &find.q, me)?
    };
    // Each viewer's answer leaves out who blocked them: kept by their browser only.
    Ok(([(axum::http::header::CACHE_CONTROL, "private, max-age=30")], Json(json!({ "members": found }))).into_response())
}

async fn feed(State(app): State<Arc<App>>, headers: HeaderMap, Query(page): Query<Before>) -> Result<Response, Failure> {
    let me = viewer(&app, &headers);
    let store = app.reading()?;
    if page.only.as_deref() == Some("foryou") {
        let now = now();
        let at = page.at.unwrap_or(now).min(now).max(now.saturating_sub(86_400));
        let skip = page.skip.unwrap_or(0);
        let (posts, more) = store.for_you(me, at, page.mix, skip, &page.kinds)?;
        // `ranked` tells apps this Market knows For you; an older one
        // answers with every kind of post, network ones included. `at` is for
        // the later pages: this clock's, not the app's.
        let mut answer = json!({ "posts": posts, "more": more, "ranked": true, "at": at, "reactions": REACTIONS, "max": MAX_POST });
        if skip == 0 {
            answer["spotlight"] = json!(store.spotlit(me, now)?);
        }
        return Ok(Json(answer).into_response());
    }
    let about = match &page.about {
        Some(name) => {
            let id = store.account_by_name(name)?.ok_or(Failure::NotFound)?;
            // A block either way makes them nobody to each other.
            if let Some(me) = me
                && store.blocked_either(id, me)?
            {
                return Err(Failure::NotFound);
            }
            Some(id)
        }
        None => None,
    };
    let posts = store.feed(me, page.before, None, page.only.as_deref(), about, &page.kinds, page.tag.as_deref())?;
    let more = posts.len() as i64 == PAGE;
    let mut answer = json!({ "posts": posts, "more": more, "reactions": REACTIONS, "max": MAX_POST });
    // People's first page: the posts in the spotlight, to show on top. They
    // stay in `posts` too, where apps that don't know spotlights find them.
    if page.only.as_deref() == Some("people") && page.before.is_none() && page.tag.is_none() && about.is_none() {
        answer["spotlight"] = json!(store.spotlit(me, now())?);
    }
    Ok(Json(answer).into_response())
}

async fn replies(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Response, Failure> {
    let me = viewer(&app, &headers);
    let store = app.store();
    Ok(Json(json!({ "post": store.one_post(me, id)?, "replies": store.feed(me, None, Some(id), None, None, "", None)? })).into_response())
}

async fn board_answer(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let me = viewer(&app, &headers);
    let board = app.community().snapshot();
    let you = match me {
        Some(account) => {
            let store = app.reading()?;
            let name = store.account(account)?.map(|a| (a.name, a.picture));
            let verified = !store.verified_wallets(account)?.is_empty();
            let stats = board.as_ref().and_then(|b| b.accounts.get(&account).cloned());
            let social = store.social_of(None, account)?;
            let look = store.look(account)?;
            name.map(|(name, picture)| json!({ "id": account, "name": name, "picture": picture, "verified": verified, "stats": stats, "social": social, "look": look }))
        }
        None => None,
    };
    // Each ranked miner's badges, beside their name.
    let mut shown = serde_json::to_value(&board).unwrap_or(Value::Null);
    if let (Some(board), Some(rows)) = (board.as_ref(), shown["miners"].as_array_mut()) {
        let store = app.reading()?;
        for (row, miner) in rows.iter_mut().zip(&board.miners) {
            if let Some(account) = miner.account {
                row["badges"] = json!(store.badges(account).unwrap_or_default());
            }
        }
    }
    Ok(Json(json!({ "board": shown, "you": you })).into_response())
}

#[derive(Deserialize)]
pub struct NewPost {
    #[serde(default)]
    body: String,
    parent: Option<i64>,
    /// The reply this reply answers, on the same post.
    #[serde(default)]
    reply_to: Option<i64>,
    /// Photos uploaded first, by name, in order: up to four.
    #[serde(default)]
    pictures: Vec<String>,
    /// A poll: its choices and how many hours it runs.
    poll: Option<NewPoll>,
    /// A GIF picked in KLIPY's search.
    gif: Option<Gif>,
    /// The post this one quotes.
    quote: Option<i64>,
    /// A meme from the meme maker (memes.rs), on its own.
    meme: Option<crate::memes::NewMeme>,
}

/// A GIF the person picked in KLIPY's search, as KLIPY gave it to their
/// app: its id, the address to show it from, and a smaller one.
#[derive(Deserialize)]
pub struct Gif {
    id: Value,
    pub(crate) url: String,
    pub(crate) preview: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl Gif {
    pub(crate) fn id_text(&self) -> String {
        match &self.id {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        }
    }

    /// Only KLIPY's own addresses, as it gave them, and a sensible size.
    pub(crate) fn checked(&self) -> Result<()> {
        let klipy = |url: &str| {
            url.len() <= 500
                && url.strip_prefix("https://").and_then(|rest| rest.split_once('/')).is_some_and(|(host, _)| {
                    host == "static.klipy.com" || (host.starts_with("static") && host.ends_with(".klipy.com") && host[6..host.len() - 10].bytes().all(|b| b.is_ascii_digit()))
                })
        };
        let id = self.id_text();
        if id.is_empty() || id.len() > 40 || !klipy(&self.url) || !klipy(&self.preview) {
            bail!("that GIF isn't one from KLIPY");
        }
        if self.width == 0 || self.height == 0 || self.width > 4000 || self.height > 4000 {
            bail!("that GIF's size doesn't look right");
        }
        Ok(())
    }
}

#[derive(Deserialize)]
pub struct NewPoll {
    options: Vec<String>,
    hours: u64,
}

async fn new_post(State(app): State<Arc<App>>, headers: HeaderMap, Json(mut given): Json<NewPost>) -> Result<Response, Failure> {
    let author = app.signed_in(&headers)?;
    let _writer = app.writers.lock(author).await;
    if let Some(meme) = given.meme.take() {
        let alone = given.body.trim().is_empty() && given.pictures.is_empty() && given.gif.is_none() && given.poll.is_none();
        if !alone || given.parent.is_some() || given.reply_to.is_some() || given.quote.is_some() {
            return Err(Failure::Refused("a meme is posted on its own".into()));
        }
        return crate::memes::publish(&app, author, meme).await;
    }
    let media = !given.pictures.is_empty() || given.poll.is_some() || given.gif.is_some();
    if given.body.chars().count() > MAX_POST {
        return Err(Failure::Refused(format!("a post is at most {MAX_POST} characters")));
    }
    let kinds = usize::from(!given.pictures.is_empty()) + usize::from(given.poll.is_some()) + usize::from(given.gif.is_some());
    if kinds > 1 {
        return Err(Failure::Refused("a post has photos, a GIF or a poll: one of them".into()));
    }
    if given.quote.is_some() && given.parent.is_some() {
        return Err(Failure::Refused("replies can't quote a post".into()));
    }
    let quote = match given.quote {
        Some(post) => Some(app.store().repost_target(post).map_err(refused)?),
        None => None,
    };
    if given.poll.is_some() && given.parent.is_some() {
        return Err(Failure::Refused("polls are for posts, not replies".into()));
    }
    if !given.pictures.is_empty() && given.poll.is_some() {
        return Err(Failure::Refused("a post has photos or a poll, not both".into()));
    }
    if !media {
        let store = app.store();
        post_text(&given.body).map_err(refused)?;
        store.may_post(author).map_err(refused)?;
    } else {
        app.store().may_post(author).map_err(refused)?;
        if let Some(poll) = &given.poll {
            Store::poll_options(&poll.options, poll.hours).map_err(refused)?;
        }
    }
    // The words, and a poll's choices, are read like any post.
    let choices = match &given.poll {
        Some(poll) => Store::poll_options(&poll.options, poll.hours).map_err(refused)?,
        None => Vec::new(),
    };
    let text = crate::ai_check::words(&given.body, choices.iter().map(String::as_str));
    // A photo's words were read when it was uploaded, before anyone knew it
    // was for a post.
    for name in &given.pictures {
        if app.store().ai_check(crate::ai_check::Read::Photo(name))? == Some(false) {
            return Err(Failure::Refused(format!(
                "this picture cannot be posted, because it looks like it contains {}. If that is a mistake, try another picture",
                crate::screen::TRICKS
            )));
        }
    }
    let place = crate::spam::Place::Community(given.parent, given.reply_to);
    let nudge = crate::spam::check(&app, author, place, &given.body, text).await?;
    let id = if media {
        let poll = given.poll.as_ref().map(|p| (p.options.as_slice(), p.hours));
        app.store()
            .add_post_with(author, &given.body, given.parent, given.reply_to, &given.pictures, poll, given.gif.as_ref())
            .map_err(refused)?
    } else {
        app.store().add_reply(author, &given.body, given.parent, given.reply_to).map_err(refused)?
    };
    if let Some(original) = quote {
        app.store().quote(id, author, original)?;
    }
    // The first link's preview, fetched in the background: it shows on the
    // next load of the feed.
    if let Some(link) = crate::links::first_link(&given.body)
        && app.store().link_post(id, &link).unwrap_or(false)
    {
        let app = app.clone();
        tokio::task::spawn_blocking(move || preview(&app, &link));
    }
    Ok(Json(crate::spam::receipt(json!({ "id": id }), nudge)).into_response())
}

/// Fetches a link's preview and keeps it, checked: the words as a post's
/// are, the picture as an uploaded photo is. A picture that can't be fetched
/// or doesn't pass is left out; words that don't pass hide the preview.
pub(crate) fn preview(app: &App, link: &str) {
    let page = match crate::links::fetch_page(link) {
        Ok(page) if !page.title.is_empty() || !page.description.is_empty() => page,
        _ => return,
    };
    let words_ok = crate::links::words_allowed(&app.screener(), &page).unwrap_or(false);
    let mut image: Option<(String, u32, u32)> = None;
    if words_ok
        && let Some(src) = &page.image
        && let Ok(bytes) = crate::links::fetch_picture(src, crate::images::MAX_UPLOAD)
        && let Ok((jpeg, width, height)) = crate::images::post_picture(&bytes)
        && matches!(app.screener().picture(&jpeg), Ok(crate::screen::Verdict::Allowed))
        && let Ok(name) = app.images().save(&jpeg)
    {
        image = Some((name, width, height));
    }
    let kept = image.as_ref().map(|(n, w, h)| (n.as_str(), *w, *h));
    if let Err(error) = app.store().save_preview(link, &page, kept, words_ok) {
        eprintln!("community: could not keep a link preview: {error:#}");
    }
}

/// A photo for a post about to be written, sent as the request's whole
/// body: checked like a profile picture, then kept until the post is.
async fn add_picture(State(app): State<Arc<App>>, headers: HeaderMap, body: axum::body::Bytes) -> Result<Response, Failure> {
    let author = app.signed_in(&headers)?;
    app.store().may_post(author).map_err(refused)?;
    app.quotas.picture(author).map_err(refused)?;
    let media = tokio::task::spawn_blocking(move || crate::images::post_media(&body))
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(refused)?;
    let (width, height) = (media.width, media.height);
    // A moving GIF is checked by frames spread through it; any one refused
    // refuses it.
    let looks = media.looks;
    let tricks = screened_with(&app, "picture", move |s| s.post_picture(&looks)).await?;
    let name = app.images().save_as(&media.bytes, media.extension)?;
    let store = app.store();
    store.add_post_picture(author, &name, width, height)?;
    // It may be for a chat, where it is fine. new_post refuses it.
    store.ai_check_done(crate::ai_check::Read::Photo(&name), !tricks)?;
    drop(store);
    Ok(Json(json!({ "name": name, "width": width, "height": height })).into_response())
}

/// What a signed-in app needs to search KLIPY from the person's own
/// device: the key, and an id KLIPY keeps per person that says nothing
/// about them (the account's random handle). 404 when GIFs are off.
async fn gif_key(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    if app.klipy_key().is_empty() {
        return Err(Failure::NotFound);
    }
    let handle: String = app.store().handle_of(account)?;
    Ok((
        [(axum::http::header::CACHE_CONTROL, "private, no-store")],
        Json(json!({ "key": app.klipy_key(), "customer_id": handle, "placeholder": "Search KLIPY" })),
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct Vote {
    option: usize,
}

/// A vote on a poll: one per account, final. Answers the poll.
async fn vote(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(given): Json<Vote>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let poll = app.store().vote(id, account, given.option).map_err(refused)?;
    Ok(Json(poll).into_response())
}

async fn remove_post(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Response, Failure> {
    let author = app.signed_in(&headers)?;
    if !app.store().remove_own_post(author, id)? {
        return Err(Failure::NotFound);
    }
    Ok(Json(json!({ "removed": true })).into_response())
}

#[derive(Deserialize)]
pub struct Reaction {
    emoji: String,
    /// A super reaction, paid with Rays (supers.rs).
    #[serde(default, rename = "super")]
    super_: bool,
}

#[derive(Deserialize)]
pub struct Tip {
    /// The sending wallet, 64 hex characters.
    from: String,
    /// The payment's order number in that wallet's account.
    seq: u64,
}

impl Tip {
    /// The sending wallet and the payment's order number.
    pub(crate) fn parts(&self) -> (String, u64) {
        (self.from.clone(), self.seq)
    }
}

/// A tip someone paid a post's author from their wallet: counted once the
/// network shows the payment settled to one of the author's verified
/// wallets. Answers the post's totals.
async fn tip(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(given): Json<Tip>) -> Result<Response, Failure> {
    let tipper = app.signed_in(&headers)?;
    let sender: orien_ledger::AccountId =
        given.from.trim().parse().map_err(|_| Failure::Refused("that is not an Orien address".into()))?;
    let sender_hex = hex::encode(sender.as_bytes());
    let (author, wallets) = app.store().tip_target(id).map_err(|_| Failure::NotFound)?;
    if author == tipper {
        return Err(Failure::Refused("you can't tip your own post".into()));
    }
    if wallets.is_empty() {
        return Err(Failure::Refused("this person has no verified wallet to tip".into()));
    }
    let answer = |count: i64, orn: i64| Json(json!({ "count": count, "orn": orn })).into_response();
    // Counted already: the totals as they are.
    if app.store().tip_known(&sender_hex, given.seq)? {
        let (count, orn) = app.store().tips_of(id)?;
        return Ok(answer(count, orn));
    }
    let key = format!("{sender_hex}:{}", given.seq);
    let payments = app.payments();
    let paid = tokio::task::spawn_blocking(move || -> anyhow::Result<Option<u64>> {
        let epoch = payments.epoch()?;
        for wallet in &wallets {
            let Ok(to) = wallet.parse::<orien_ledger::AccountId>() else { continue };
            let found = payments.credits(&to, epoch.saturating_sub(48))?.into_iter().find(|c| !c.mined && c.key == key);
            if let Some(credit) = found {
                return Ok(Some(credit.amount));
            }
        }
        Ok(None)
    })
    .await
    .map_err(|e| Failure::Broken(e.into()))?
    .map_err(|_| Failure::Unavailable("the Orien network is not answering right now; try again in a minute".into()))?;
    let Some(orn) = paid else {
        return Err(Failure::Refused("that payment to this post's author isn't settled on the network yet".into()));
    };
    let new = app.store().add_tip(id, tipper, &sender_hex, given.seq, orn)?;
    if new {
        let name = app.store().account(tipper)?.map(|a| a.name).unwrap_or_default();
        app.tell(crate::push::Event {
            account: author,
            address: None,
            body: format!("{name} tipped you {} ORN for your post", crate::store::orn(orn)),
            kind: "tip",
            open: json!({ "post": id }),
        });
    }
    let (count, orn) = app.store().tips_of(id)?;
    Ok(answer(count, orn))
}

async fn react(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(given): Json<Reaction>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let store = app.store();
    let reacted = store.post_reaction(account, id, &given.emoji, given.super_).map_err(refused)?;
    if given.super_ {
        return Ok(Json(store.super_answer(account)?).into_response());
    }
    Ok(Json(json!({ "on": reacted.on() })).into_response())
}

#[cfg(test)]
mod offer_tests {
    use super::*;

    #[test]
    fn an_at_offers_followed_people_then_recent_posters() {
        let store = Store::in_memory().unwrap();
        let make = |name: &str| store.create_account(name, &name.to_lowercase()).unwrap().id;
        let [maya, sam, ana, mel, tom, old, rude, gone] = ["Maya", "Sam", "Ana", "Mel", "Tom", "Olga", "Mo_rude", "Mo_gone"].map(make);
        let wrote = |who: i64, ago: u64| {
            store.db.execute("INSERT INTO posts (author, kind, body, created) VALUES (?1, 'post', 'gm', ?2)", params![who, (crate::store::now() - ago) as i64]).unwrap();
            store.db.last_insert_rowid()
        };
        for (who, ago) in [(maya, 1), (sam, 300), (ana, 200), (old, 40 * 24 * 3600), (rude, 5), (gone, 5)] {
            wrote(who, ago);
        }
        // Mel wrote only a reply; Tom's one post was taken down.
        let reply = wrote(mel, 100);
        store.db.execute("UPDATE posts SET parent = 1 WHERE id = ?1", [reply]).unwrap();
        let removed = wrote(tom, 1);
        store.remove_post(removed).unwrap();
        store.db.execute("INSERT INTO blocks (blocker, blocked) VALUES (?1, ?2)", [rude, maya]).unwrap();
        store.suspend(gone, "spam").unwrap();
        store.db.execute("INSERT INTO follows (follower, followed, at) VALUES (?1, ?2, 1), (?1, ?3, 1)", [maya, old, sam]).unwrap();

        let community = Community::default();
        let names = |text: &str, viewer: Option<i64>| -> Vec<String> {
            let found = community.offer_members(&store, text, viewer).unwrap();
            found.iter().map(|p| p["name"].as_str().unwrap().to_string()).collect()
        };
        assert_eq!(names("", Some(maya)), ["Sam", "Olga", "Mel", "Ana"], "followed first, the latest poster first");
        assert_eq!(names("M", Some(maya)), ["Mel", "Sam"], "names that start with it first");
        assert_eq!(names("a", Some(maya)), ["Ana", "Sam", "Olga"]);
        assert!(names("_", Some(maya)).is_empty(), "an underscore is only itself");
        assert_eq!(names("", None), ["Maya", "Mo_rude", "Mel", "Ana", "Sam"], "signed out: recent posters");
        // The search page still wants two letters.
        assert!(community.find_members(&store, "m", Some(maya)).unwrap().is_empty());
        assert_eq!(
            community.offer_members(&store, "Me", None).unwrap()[0].as_object().unwrap().keys().collect::<Vec<_>>(),
            community.find_members(&store, "Me", None).unwrap()[0].as_object().unwrap().keys().collect::<Vec<_>>()
        );
    }
}

#[cfg(test)]
mod unused_picture_tests {
    use super::*;

    #[test]
    fn only_old_photos_nobody_used_are_forgotten() {
        let store = Store::in_memory().unwrap();
        let maya = store.create_account("Maya", "maya").unwrap().id;
        for name in ["old.jpg", "posted.jpg", "new.jpg"] {
            store.add_post_picture(maya, name, 10, 10).unwrap();
        }
        store.db.execute("INSERT INTO posts (author, kind, body, created) VALUES (?1, 'post', 'Look', 1)", [maya]).unwrap();
        let post = store.db.last_insert_rowid();
        store.db.execute("UPDATE post_pictures SET post = ?1 WHERE name = 'posted.jpg'", [post]).unwrap();
        store.db.execute("UPDATE post_pictures SET created = 100 WHERE name <> 'new.jpg'", []).unwrap();
        assert_eq!(store.forget_unused_pictures(200).unwrap(), ["old.jpg"]);
        assert!(store.forget_unused_pictures(200).unwrap().is_empty());
        let left: i64 = store.db.query_row("SELECT COUNT(*) FROM post_pictures", [], |row| row.get(0)).unwrap();
        assert_eq!(left, 2);
    }
}
