//! Carnival Arena: ranked async battles against other players' teams.
//!
//! - Everyone starts at rating 1,000.
//! - Leagues: Spark (<1100), Flare (1100+), Nova (1300+), Supernova (1500+),
//!   Prism (1700+, top 10).
//! - Calm weather (no class bonus) for fairness. Nobody plays a move: both
//!   teams pick as the computer does (engine.rs `Battle::play_out`), from a
//!   seed nobody can know before the battle.
//! - Each side fields its saved team (one to three Oriens), or its first
//!   three when it saved none. Only someone in the arena (who saved a team
//!   or battled before) can be challenged.
//! - The same opponent can be challenged at most 3 times per UTC day.
//! - The rating is zero-sum: what the challenger wins the challenged one
//!   loses, and the other way round. Being challenged counts as a defence
//!   won or lost, never as one of the season's battles.
//! - 4-week seasons; 10+ battles of your own (challenges) qualify for the
//!   season reward of your league as the season ends: Spark 20, Flare 60,
//!   Nova 150, Supernova 300, Prism 500 Rays.
//!
//! When a season has ended it is settled, once: everyone's final rating,
//! rank, league and reward are written down (`arena_results`), the season
//! is marked settled (`arena_seasons`), and everyone starts the new one at
//! 1,000 with no wins or losses, their saved team kept. That happens the
//! first time anything asks the arena in the new season, and within a
//! minute of the season's end anyway (`watch`).
//!
//! A reward is paid as one Rays event of kind 'arena' whose target is the
//! season (rays.rs), outside the daily caps, to someone able to earn Rays
//! from battles then, as the adventure asks (adventure.rs `battle_why_not`:
//! a verified wallet that mined 3 hours in the last 24, an account that may
//! earn Rays, not a free shop account). Someone who can't yet keeps the
//! reward: it is paid when they next open the arena able to earn.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, ensure};
use axum::extract::State;
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::{App, Failure};
use crate::battle::adventure::{Refusal, TEAM_TWICE};
use crate::battle::engine::{Battle, Outcome, Setup};
use crate::battle::team;
use crate::rays::{Kind, RAY};
use crate::store::{Store, now, random};

/// Starting Elo-style rating.
pub const START_RATING: i64 = 1000;
/// Nobody's rating goes under this. When a loss clamps at this floor, the
/// loser drops less than `elo_delta` while the winner still gains the full
/// delta, so ratings near the floor aren't strictly zero-sum.
pub const LOWEST_RATING: i64 = 100;
/// Season length: 4 weeks.
pub const SEASON_DAYS: u64 = 28;
/// Battles of your own per season needed to qualify for rewards.
pub const QUALIFY_BATTLES: i64 = 10;
/// Rated battles allowed against the same opponent per UTC day.
pub const SAME_OPPONENT_DAILY: i64 = 3;
/// Oriens a side fields at most.
pub const TEAM: usize = 3;
/// Battles `me.recent` lists.
pub const RECENT: i64 = 5;

// What the player is told, in plain words the apps translate.
pub const NOT_YOURSELF: &str = "You cannot challenge yourself.";
pub const THREE_TODAY: &str = "You already battled this opponent 3 times today.";
pub const NO_ORIEN: &str = "Adopt an Orien to enter the Carnival Arena.";
pub const NOT_IN_ARENA: &str = "That player hasn't entered the Carnival Arena yet.";
pub const NO_OPPONENT_ORIEN: &str = "That opponent has no Oriens ready for the arena.";
pub const CANT_ENTER: &str = "This account can't enter the Carnival Arena right now.";

fn no(reason: impl Into<String>) -> anyhow::Error {
    Refusal(reason.into()).into()
}

/// League name and season reward in whole Rays for a rating. `rank`
/// counts from 0.
pub fn league(rating: i64, rank: Option<usize>) -> (&'static str, i64) {
    if rating >= 1700 && rank.is_some_and(|r| r < 10) {
        ("Prism", 500)
    } else if rating >= 1500 {
        ("Supernova", 300)
    } else if rating >= 1300 {
        ("Nova", 150)
    } else if rating >= 1100 {
        ("Flare", 60)
    } else {
        ("Spark", 20)
    }
}

pub fn current_season(at: u64) -> i64 {
    ((at / 86_400) / SEASON_DAYS) as i64
}

/// When `season` ends, in unix seconds.
pub fn season_ends(season: i64) -> u64 {
    (season.max(0) as u64 + 1) * SEASON_DAYS * 86_400
}

/// The Oriens a side fields, of the ones it has (`own`): its saved team in
/// the saved order, without any it no longer has; its first three when it
/// saved none, or none of them are left.
pub fn fielded(own: &[i64], saved: &[i64]) -> Vec<i64> {
    let mut team: Vec<i64> = Vec::new();
    for id in saved {
        if own.contains(id) && !team.contains(id) {
            team.push(*id);
        }
    }
    if team.is_empty() {
        team = own.to_vec();
    }
    team.truncate(TEAM);
    team
}

fn elo_delta(my_rating: i64, opp_rating: i64, won: bool) -> i64 {
    let expected = 1.0 / (1.0 + 10f64.powf((opp_rating - my_rating) as f64 / 400.0));
    let score = if won { 1.0 } else { 0.0 };
    (32.0 * (score - expected)).round() as i64
}

/// Where someone stands in a season.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Standing {
    rating: i64,
    wins: i64,
    losses: i64,
    defence_wins: i64,
    defence_losses: i64,
}

impl Store {
    pub(crate) fn create_arena_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS arena_profiles (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 season INTEGER NOT NULL,
                 rating INTEGER NOT NULL DEFAULT 1000,
                 -- Battles of its own (challenges) won and lost this season.
                 wins INTEGER NOT NULL DEFAULT 0,
                 losses INTEGER NOT NULL DEFAULT 0,
                 -- JSON array of owned Orien account IDs (1..=3).
                 defence TEXT NOT NULL DEFAULT '[]',
                 updated INTEGER NOT NULL,
                 -- Times it was challenged this season and its team held, or didn't.
                 defence_wins INTEGER NOT NULL DEFAULT 0,
                 defence_losses INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS arena_matches (
                 id INTEGER PRIMARY KEY,
                 season INTEGER NOT NULL,
                 day INTEGER NOT NULL,
                 attacker INTEGER NOT NULL,
                 defender INTEGER NOT NULL,
                 -- Whether the attacker won, and what that did to its rating.
                 won INTEGER NOT NULL,
                 delta INTEGER NOT NULL,
                 at INTEGER NOT NULL,
                 -- The attacker's rating after it, the defender's change and
                 -- its rating after it (none for battles from before the
                 -- defender's rating moved).
                 rating INTEGER,
                 defender_delta INTEGER NOT NULL DEFAULT 0,
                 defender_rating INTEGER
             );
             CREATE INDEX IF NOT EXISTS arena_matches_pair_day ON arena_matches(attacker, defender, day);
             -- A season that has ended and been settled: when, how many
             -- people battled in it, and the whole Rays its rewards came to.
             CREATE TABLE IF NOT EXISTS arena_seasons (
                 season INTEGER PRIMARY KEY,
                 settled INTEGER NOT NULL,
                 players INTEGER NOT NULL,
                 rewards INTEGER NOT NULL
             );
             -- How someone who battled in a settled season finished: `rank`
             -- counts from 1 among everyone in it, `reward` is in whole Rays
             -- (0 without the battles to qualify) and `paid` says when it
             -- became a Rays event (kind 'arena', target the season).
             CREATE TABLE IF NOT EXISTS arena_results (
                 season INTEGER NOT NULL,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 rating INTEGER NOT NULL,
                 rank INTEGER NOT NULL,
                 wins INTEGER NOT NULL,
                 losses INTEGER NOT NULL,
                 league TEXT NOT NULL,
                 reward INTEGER NOT NULL,
                 paid INTEGER,
                 PRIMARY KEY (season, account)
             );
             CREATE INDEX IF NOT EXISTS arena_results_by_account ON arena_results(account, season);",
        )?;
        // Added with the defender's rating moving: a table from before gets them.
        for (table, column, kind) in [
            ("arena_profiles", "defence_wins", "INTEGER NOT NULL DEFAULT 0"),
            ("arena_profiles", "defence_losses", "INTEGER NOT NULL DEFAULT 0"),
            ("arena_matches", "rating", "INTEGER"),
            ("arena_matches", "defender_delta", "INTEGER NOT NULL DEFAULT 0"),
            ("arena_matches", "defender_rating", "INTEGER"),
        ] {
            let has = self.db.prepare(&format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name = ?1"))?.exists([column])?;
            if !has {
                self.db.execute(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind}"), [])?;
            }
        }
        self.db.execute_batch(
            "CREATE INDEX IF NOT EXISTS arena_profiles_by_season ON arena_profiles(season, rating);
             CREATE INDEX IF NOT EXISTS arena_matches_by_defender ON arena_matches(defender, id);
             CREATE INDEX IF NOT EXISTS arena_matches_by_attacker ON arena_matches(season, attacker, id);
             CREATE INDEX IF NOT EXISTS arena_matches_by_season_defender ON arena_matches(season, defender, id);
             CREATE INDEX IF NOT EXISTS arena_matches_attacker_day ON arena_matches(attacker, day, defender);",
        )?;
        Ok(())
    }

    fn arena_blocked(&self, account: i64) -> Result<bool> {
        Ok(self.is_suspended(account)? || self.broadly_banned(account)?)
    }

    fn ensure_season_not_future(&self, account: i64, season: i64) -> Result<()> {
        let existing: Option<i64> =
            self.db.query_row("SELECT season FROM arena_profiles WHERE account = ?1", [account], |r| r.get(0)).optional()?;
        ensure!(existing.is_none_or(|s| s <= season), "Arena clock moved behind the current season.");
        Ok(())
    }

    /// Settles every season that ended before the one `at` is in and still
    /// has someone in it, all at once: writes down how everyone who
    /// battled finished (in the board's order, so rank and league are the
    /// ones last shown), marks the season settled, and starts everyone in
    /// the new season at 1,000 with no wins or losses, the saved team kept.
    /// Then pays the rewards of whoever can earn now. Gives the seasons it
    /// settled; none when there was nothing to do, which costs one read.
    ///
    /// Everything that reads or changes a standing calls this first, so a
    /// standing is never reset before it was written down.
    pub fn arena_settle(&self, at: u64) -> Result<Vec<i64>> {
        let season = current_season(at);
        let ended: Vec<i64> = {
            let mut q = self.db.prepare_cached("SELECT DISTINCT season FROM arena_profiles WHERE season < ?1 ORDER BY season")?;
            q.query_map([season], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
        };
        if ended.is_empty() {
            return Ok(ended);
        }
        let tx = self.db.unchecked_transaction()?;
        for old in &ended {
            let rows: Vec<(i64, i64, i64, i64, i64, bool)> = {
                let mut q = self.db.prepare_cached(
                    "SELECT p.account, p.rating, p.wins, p.losses, p.defence_wins + p.defence_losses,
                            EXISTS(SELECT 1 FROM suspended s WHERE s.account = p.account)
                              OR EXISTS(SELECT 1 FROM room_bans b WHERE b.account = p.account)
                     FROM arena_profiles p
                     WHERE p.season = ?1 ORDER BY p.rating DESC, p.wins DESC, p.account",
                )?;
                q.query_map([old], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?.collect::<rusqlite::Result<_>>()?
            };
            let (mut players, mut rewards) = (0i64, 0i64);
            let mut prism_rank = 0usize;
            for (rank, (account, rating, wins, losses, defences, blocked)) in rows.into_iter().enumerate() {
                // Someone who only saved a team has nothing to look back on.
                if wins + losses + defences == 0 {
                    continue;
                }
                let league_rank = (!blocked).then(|| {
                    let r = prism_rank;
                    prism_rank += 1;
                    r
                });
                let (lg, reward) = league(rating, league_rank);
                let reward = if wins + losses >= QUALIFY_BATTLES { reward } else { 0 };
                let added = self.db.execute(
                    "INSERT OR IGNORE INTO arena_results (season, account, rating, rank, wins, losses, league, reward)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![old, account, rating, rank as i64 + 1, wins, losses, lg, reward],
                )?;
                if added == 1 {
                    players += 1;
                    rewards += reward;
                }
            }
            self.db.execute(
                "INSERT OR IGNORE INTO arena_seasons (season, settled, players, rewards) VALUES (?1, ?2, ?3, ?4)",
                params![old, at as i64, players, rewards],
            )?;
        }
        self.db.execute(
            "UPDATE arena_profiles SET season = ?1, rating = ?2, wins = 0, losses = 0, defence_wins = 0, defence_losses = 0, updated = ?3
             WHERE season < ?1",
            params![season, START_RATING, at as i64],
        )?;
        tx.commit()?;
        for old in &ended {
            let owed: Vec<i64> = {
                let mut q = self.db.prepare_cached("SELECT account FROM arena_results WHERE season = ?1 AND reward > 0 AND paid IS NULL ORDER BY rank")?;
                q.query_map([old], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
            };
            for account in owed {
                if let Err(error) = self.arena_pay(account, at) {
                    eprintln!("arena: paying season {old} reward to account {account}: {error:#}");
                }
            }
        }
        Ok(ended)
    }

    /// Retries paying every account that still has an unpaid season reward.
    /// An error on one account is logged and skipped so the others still run.
    pub fn arena_pay_unpaid(&self, at: u64) -> Result<i64> {
        let owed: Vec<i64> = {
            let mut q = self
                .db
                .prepare_cached("SELECT DISTINCT account FROM arena_results WHERE reward > 0 AND paid IS NULL ORDER BY account")?;
            q.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
        };
        let mut paid = 0;
        for account in owed {
            match self.arena_pay(account, at) {
                Ok(amount) => paid += amount,
                Err(error) => eprintln!("arena: retrying reward for account {account}: {error:#}"),
            }
        }
        Ok(paid)
    }

    /// Pays `account` every season reward it is still owed, if it can earn
    /// Rays from battles now; else nothing, and the rewards wait. Each is
    /// one Rays event, once for a season whatever happens. Gives what it
    /// paid, in hundredths of a Ray.
    pub fn arena_pay(&self, account: i64, at: u64) -> Result<i64> {
        let owed: Vec<(i64, i64)> = {
            let mut q = self
                .db
                .prepare_cached("SELECT season, reward FROM arena_results WHERE account = ?1 AND reward > 0 AND paid IS NULL ORDER BY season")?;
            q.query_map([account], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?
        };
        if owed.is_empty() || self.battle_why_not(account, &[], at)?.is_some() {
            return Ok(0);
        }
        let mut paid = 0;
        for (season, reward) in owed {
            let granted = self.rays_grant(Kind::Arena, account, account, season, reward * RAY, at)?;
            // Already an event, from a payment cut short before it was noted here.
            let there: bool = granted > 0
                || self.db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM rays_events WHERE kind = ?1 AND account = ?2 AND giver = ?2 AND target = ?3)",
                    params![Kind::Arena.name(), account, season],
                    |r| r.get(0),
                )?;
            if there {
                self.db.execute(
                    "UPDATE arena_results SET paid = ?3 WHERE season = ?1 AND account = ?2 AND paid IS NULL",
                    params![season, account, at as i64],
                )?;
                paid += granted;
            }
        }
        Ok(paid)
    }

    /// The team `account` saved, in the saved order; empty when none.
    pub fn arena_defence(&self, account: i64) -> Result<Vec<i64>> {
        let raw: Option<String> =
            self.db.query_row("SELECT defence FROM arena_profiles WHERE account = ?1", [account], |r| r.get(0)).optional()?;
        Ok(raw.and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default())
    }

    /// Where `account` stands in `season`; nothing before its first save
    /// or battle. Ended seasons are settled first (`arena_settle`), so a
    /// profile is never in an older one.
    fn arena_standing(&self, account: i64, season: i64) -> Result<Option<Standing>> {
        Ok(self
            .db
            .query_row(
                "SELECT rating, wins, losses, defence_wins, defence_losses FROM arena_profiles WHERE account = ?1 AND season = ?2",
                params![account, season],
                |r| Ok(Standing { rating: r.get(0)?, wins: r.get(1)?, losses: r.get(2)?, defence_wins: r.get(3)?, defence_losses: r.get(4)? }),
            )
            .optional()?)
    }

    /// The place, counted from 1, of someone with `rating` and `wins`
    /// among everyone in `season`, in the board's order: rating, then
    /// wins, then the older account.
    fn arena_rank(&self, account: i64, season: i64, rating: i64, wins: i64) -> Result<i64> {
        Ok(1 + self.db.query_row(
            "SELECT COUNT(*) FROM arena_profiles
             WHERE season = ?1 AND (rating > ?2 OR (rating = ?2 AND (wins > ?3 OR (wins = ?3 AND account < ?4))))",
            params![season, rating, wins, account],
            |r| r.get::<_, i64>(0),
        )?)
    }

    /// Zero-based rank among accounts eligible for Prism (not suspended or
    /// room-banned) in `season`, in the board's order; `None` if `account`
    /// itself is suspended or room-banned.
    fn arena_prism_rank(&self, account: i64, season: i64, rating: i64, wins: i64) -> Result<Option<usize>> {
        if self.arena_blocked(account)? {
            return Ok(None);
        }
        let ahead: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM arena_profiles p
             WHERE p.season = ?1
               AND NOT EXISTS(SELECT 1 FROM suspended s WHERE s.account = p.account)
               AND NOT EXISTS(SELECT 1 FROM room_bans b WHERE b.account = p.account)
               AND (p.rating > ?2 OR (p.rating = ?2 AND (p.wins > ?3 OR (p.wins = ?3 AND p.account < ?4))))",
            params![season, rating, wins, account],
            |r| r.get(0),
        )?;
        Ok(Some(ahead as usize))
    }

    pub fn arena_set_defence(&self, account: i64, oriens: &[i64], at: u64) -> Result<()> {
        if self.arena_blocked(account)? {
            return Err(no(CANT_ENTER));
        }
        if oriens.is_empty() || oriens.len() > TEAM {
            return Err(no("Pick one to three of your Oriens for defence."));
        }
        let mut seen = HashSet::new();
        for id in oriens {
            if !seen.insert(*id) {
                return Err(no(TEAM_TWICE));
            }
        }
        let own = team::own_oriens(self, account, at)?;
        for id in oriens {
            if !own.iter().any(|m| m.id == *id) {
                return Err(no("Every defence Orien must be yours."));
            }
        }
        self.arena_settle(at)?;
        let season = current_season(at);
        self.ensure_season_not_future(account, season)?;
        let raw = serde_json::to_string(oriens)?;
        self.db.execute(
            "INSERT INTO arena_profiles (account, season, rating, defence, updated)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(account) DO UPDATE SET defence = ?4, updated = ?5",
            params![account, season, START_RATING, raw, at as i64],
        )?;
        Ok(())
    }

    pub fn arena_board(&self, season: i64) -> Result<Vec<Value>> {
        let mut q = self.db.prepare_cached(
            "SELECT p.account, a.name, p.rating, p.wins, p.losses,
                    EXISTS(SELECT 1 FROM suspended s WHERE s.account = p.account)
                      OR EXISTS(SELECT 1 FROM room_bans b WHERE b.account = p.account)
             FROM arena_profiles p JOIN accounts a ON a.id = p.account
             WHERE p.season = ?1
             ORDER BY p.rating DESC, p.wins DESC, p.account
             LIMIT 50",
        )?;
        let mut out = Vec::new();
        let mut rows = q.query([season])?;
        let mut rank = 0usize;
        let mut prism_rank = 0usize;
        while let Some(r) = rows.next()? {
            let rating: i64 = r.get(2)?;
            let wins: i64 = r.get(3)?;
            let losses: i64 = r.get(4)?;
            let blocked: bool = r.get(5)?;
            let league_rank = (!blocked).then(|| {
                let lr = prism_rank;
                prism_rank += 1;
                lr
            });
            let (lg, reward) = league(rating, league_rank);
            out.push(json!({
                "rank": rank + 1,
                "account": r.get::<_, i64>(0)?,
                "name": r.get::<_, String>(1)?,
                "rating": rating,
                "wins": wins,
                "losses": losses,
                "battles": wins + losses,
                "qualified": wins + losses >= QUALIFY_BATTLES,
                "league": lg,
                "reward": reward,
            }));
            rank += 1;
        }
        Ok(out)
    }

    /// The last battles of `season` that `account` was in, newest first,
    /// each as it went for them: who it was against, whether they were the
    /// one challenging, whether their side won, and what it did to their
    /// rating.
    fn arena_recent(&self, account: i64, season: i64) -> Result<Vec<Value>> {
        let mut q = self.db.prepare_cached(
            "SELECT m.at, m.attacker, m.defender, m.won, m.delta, m.rating, m.defender_delta, m.defender_rating, a.name
             FROM arena_matches m
             LEFT JOIN accounts a ON a.id = CASE WHEN m.attacker = ?1 THEN m.defender ELSE m.attacker END
             WHERE m.season = ?2 AND (m.attacker = ?1 OR m.defender = ?1)
             ORDER BY m.id DESC LIMIT ?3",
        )?;
        let rows = q.query_map(params![account, season, RECENT], |r| {
            let (attacker, defender): (i64, i64) = (r.get(1)?, r.get(2)?);
            let attacked = attacker == account;
            let attacker_won: bool = r.get(3)?;
            let (change, rating): (i64, Option<i64>) = if attacked { (r.get(4)?, r.get(5)?) } else { (r.get(6)?, r.get(7)?) };
            Ok(json!({
                "at": r.get::<_, i64>(0)?,
                "opponent": if attacked { defender } else { attacker },
                "opponent_name": r.get::<_, Option<String>>(8)?.unwrap_or_default(),
                "attacked": attacked,
                "won": attacker_won == attacked,
                "change": change,
                "rating": rating,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// How `account` finished the last settled season it battled in, and
    /// whether its reward was paid; `why` says in the adventure's words
    /// what keeps a reward waiting. Nothing for someone with no such season.
    /// Older unpaid seasons are still paid automatically by `arena_pay`.
    fn arena_last_season(&self, account: i64, at: u64) -> Result<Value> {
        let found: Option<(Value, bool)> = self
            .db
            .query_row(
                "SELECT season, rating, rank, wins, losses, league, reward, paid IS NOT NULL FROM arena_results
                 WHERE account = ?1 ORDER BY season DESC LIMIT 1",
                [account],
                |r| {
                    let (wins, losses, reward, paid): (i64, i64, i64, bool) = (r.get(3)?, r.get(4)?, r.get(6)?, r.get(7)?);
                    let told = json!({
                        "season": r.get::<_, i64>(0)?,
                        "rating": r.get::<_, i64>(1)?,
                        "rank": r.get::<_, i64>(2)?,
                        "league": r.get::<_, String>(5)?,
                        "reward": reward,
                        "paid": paid,
                        "battles": wins + losses,
                        "qualified": wins + losses >= QUALIFY_BATTLES,
                        "why": null,
                    });
                    Ok((told, reward > 0 && !paid))
                },
            )
            .optional()?;
        let Some((mut told, waiting)) = found else { return Ok(Value::Null) };
        if waiting {
            told["why"] = json!(self.battle_why_not(account, &[], at)?);
        }
        Ok(told)
    }

    /// Where `account` stands in `season`, for the arena page: its rating,
    /// record, league and saved team, its rank among everyone in the
    /// season (also past the board's 50), how its team did when challenged,
    /// its last battles and how its last season ended. Before its first
    /// save or battle it stands at 1,000 without a rank.
    pub fn arena_me(&self, account: i64, season: i64, at: u64) -> Result<Value> {
        let standing = self.arena_standing(account, season)?;
        let Standing { rating, wins, losses, defence_wins, defence_losses } =
            standing.unwrap_or(Standing { rating: START_RATING, wins: 0, losses: 0, defence_wins: 0, defence_losses: 0 });
        let (rank, prism_rank) = match standing {
            Some(_) => (
                Some(self.arena_rank(account, season, rating, wins)?),
                self.arena_prism_rank(account, season, rating, wins)?,
            ),
            None => (None, None),
        };
        let (lg, reward) = league(rating, prism_rank);
        Ok(json!({
            "account": account,
            "rating": rating,
            "wins": wins,
            "losses": losses,
            "battles": wins + losses,
            "qualified": wins + losses >= QUALIFY_BATTLES,
            "league": lg,
            "reward": reward,
            "rank": rank,
            "defence": self.arena_defence(account)?,
            "defence_wins": defence_wins,
            "defence_losses": defence_losses,
            "recent": self.arena_recent(account, season)?,
            "last_season": self.arena_last_season(account, at)?,
        }))
    }

    /// Battles `attacker` already had on the UTC day of `at`, by defender.
    pub fn arena_fought_today(&self, attacker: i64, at: u64) -> Result<HashMap<i64, i64>> {
        let mut q = self
            .db
            .prepare_cached("SELECT defender, COUNT(*) FROM arena_matches WHERE attacker = ?1 AND day = ?2 GROUP BY defender")?;
        let rows = q.query_map(params![attacker, (at / 86_400) as i64], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// `attacker` challenges `defender`: the battle is played at once, from
    /// a seed drawn now, and both ratings move.
    pub fn arena_fight(&self, attacker: i64, defender: i64, at: u64) -> Result<Value> {
        self.arena_fight_seeded(attacker, defender, u64::from_le_bytes(random()?), at)
    }

    fn arena_fight_seeded(&self, attacker: i64, defender: i64, seed: u64, at: u64) -> Result<Value> {
        if attacker == defender {
            return Err(no(NOT_YOURSELF));
        }
        if self.arena_blocked(attacker)? {
            return Err(no(CANT_ENTER));
        }
        // A season that ended is settled before anyone's rating moves again.
        self.arena_settle(at)?;
        let season = current_season(at);
        self.ensure_season_not_future(attacker, season)?;
        self.ensure_season_not_future(defender, season)?;
        let day = (at / 86_400) as i64;
        let seen_today: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM arena_matches WHERE attacker = ?1 AND defender = ?2 AND day = ?3",
            params![attacker, defender, day],
            |r| r.get(0),
        )?;
        if seen_today >= SAME_OPPONENT_DAILY {
            return Err(no(THREE_TODAY));
        }
        let my_own = team::own_oriens(self, attacker, at)?;
        if my_own.is_empty() {
            return Err(no(NO_ORIEN));
        }
        // Only someone who came to the arena themselves can be challenged:
        // nobody's rating starts moving without them.
        let Some(theirs_before) = self.arena_standing(defender, season)? else { return Err(no(NOT_IN_ARENA)) };
        let opp_own = team::own_oriens(self, defender, at)?;
        if opp_own.is_empty() {
            return Err(no(NO_OPPONENT_ORIEN));
        }
        // Each side's saved team, else its first three.
        let line_up = |own: &[team::Member], saved: Vec<i64>| -> Vec<team::Member> {
            let ids: Vec<i64> = own.iter().map(|m| m.id).collect();
            fielded(&ids, &saved).into_iter().filter_map(|id| own.iter().find(|m| m.id == id).cloned()).collect()
        };
        let mine = line_up(&my_own, self.arena_defence(attacker)?);
        let theirs = line_up(&opp_own, self.arena_defence(defender)?);
        let names = |side: &[team::Member]| side.iter().map(|m| m.name.clone()).collect::<Vec<_>>();
        let (my_names, opp_names) = (names(&mine), names(&theirs));
        let my_team: Vec<_> = mine.iter().map(|m| m.fighter()).collect();
        let opp_team: Vec<_> = theirs.iter().map(|m| m.fighter()).collect();
        let mut battle = Battle::new(Setup { seed, sides: [my_team, opp_team], weather: None, night: false });
        // Both teams pick as the computer does; the challenger's side from
        // numbers of its own, so neither side's picks shift the other's.
        battle.play_out(seed.rotate_left(32) ^ 0xA5A5_5A5A_C3C3_3C3C);
        ensure!(battle.outcome().is_some(), "Arena battle did not reach an outcome.");
        let won = battle.outcome() == Some(Outcome::Won);
        // Turns played: the battle's turn counter starts at 1.
        let rounds = u64::from(battle.turn_number()).saturating_sub(1);
        let mine_before = self.arena_standing(attacker, season)?;
        let my_rating = mine_before.map_or(START_RATING, |s| s.rating);
        let opp_rating = theirs_before.rating;
        // Zero-sum except when a loser clamps at LOWEST_RATING (the winner still
        // gains the full delta).
        let delta = elo_delta(my_rating, opp_rating, won);
        let new_rating = (my_rating + delta).max(LOWEST_RATING);
        let opp_new = (opp_rating - delta).max(LOWEST_RATING);
        let tx = self.db.unchecked_transaction()?;
        self.db.execute(
            "INSERT INTO arena_profiles (account, season, rating, wins, losses, updated)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(account) DO UPDATE SET season = ?2, rating = ?3,
               wins = wins + ?4, losses = losses + ?5, updated = ?6",
            params![attacker, season, new_rating, i64::from(won), i64::from(!won), at as i64],
        )?;
        // Being challenged is a defence won or lost, never a battle of the
        // defender's own: it doesn't count toward the season's reward.
        self.db.execute(
            "UPDATE arena_profiles SET rating = ?2, defence_wins = defence_wins + ?3, defence_losses = defence_losses + ?4
             WHERE account = ?1",
            params![defender, opp_new, i64::from(!won), i64::from(won)],
        )?;
        self.db.execute(
            "INSERT INTO arena_matches (season, day, attacker, defender, won, delta, at, rating, defender_delta, defender_rating)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![season, day, attacker, defender, i64::from(won), new_rating - my_rating, at as i64, new_rating, opp_new - opp_rating, opp_new],
        )?;
        tx.commit()?;
        let wins = mine_before.map_or(0, |s| s.wins) + i64::from(won);
        let rank = self.arena_rank(attacker, season, new_rating, wins)?;
        let prism_rank = self.arena_prism_rank(attacker, season, new_rating, wins)?;
        let (lg, reward) = league(new_rating, prism_rank);
        Ok(json!({
            "outcome": if won { "won" } else { "lost" },
            "rating": new_rating,
            "old_rating": my_rating,
            "delta": new_rating - my_rating,
            "league": lg,
            "reward": reward,
            "rank": rank,
            "rounds": rounds,
            "team": my_names,
            "opponent_team": opp_names,
            "opponent_rating": opp_new,
            "opponent_delta": opp_new - opp_rating,
            "left_today": (SAME_OPPONENT_DAILY - seen_today - 1).max(0),
        }))
    }
}

/// Settles a season within a minute of its end, also when nobody opens
/// the arena then, and retries any season rewards still waiting to be paid.
pub fn watch(app: Arc<App>) {
    std::thread::spawn(move || {
        loop {
            let at = now();
            match app.store().arena_settle(at) {
                Ok(seasons) => {
                    for season in seasons {
                        println!("arena: season {season} settled");
                    }
                }
                Err(error) => eprintln!("arena: settling a season: {error:#}"),
            }
            if let Err(error) = app.store().arena_pay_unpaid(at) {
                eprintln!("arena: retrying unpaid rewards: {error:#}");
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}

#[derive(Deserialize)]
struct DefenceBody { oriens: Vec<i64> }
#[derive(Deserialize)]
struct FightBody { defender: i64 }

fn failure(error: anyhow::Error) -> Failure {
    if let Some(refusal) = error.downcast_ref::<Refusal>() {
        return Failure::Refused(refusal.0.clone());
    }
    Failure::Broken(error)
}

/// Who is asking, if they are signed in: by the session cookie, as the
/// wallet and the website send it, else by a bearer token.
fn viewer(app: &App, headers: &HeaderMap) -> Result<Option<i64>, Failure> {
    match app.signed_in(headers) {
        Ok(account) => return Ok(Some(account)),
        Err(Failure::SignIn) => {}
        Err(other) => return Err(other),
    }
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "));
    match token {
        Some(token) => Ok(app.store().session(token)?),
        None => Ok(None),
    }
}

fn who(app: &App, headers: &HeaderMap) -> Result<i64, Failure> {
    viewer(app, headers)?.ok_or(Failure::SignIn)
}

/// Never kept by a browser or anything between: it differs by who asks.
fn fresh(value: Value) -> Response {
    ([(header::CACHE_CONTROL, "no-store")], Json(value)).into_response()
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/battle/arena", get(board))
        .route("/api/market/battle/arena/defence", post(defence))
        .route("/api/market/battle/arena/fight", post(fight))
}

/// The season's board, open to anyone. Someone signed in also gets `me`
/// (their own standing, saved team, last battles and last season) and, on
/// each row, how many rated battles they have left against it today. A
/// season reward still owed to them is paid now if they can earn.
async fn board(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let at = now();
    let season = current_season(at);
    // Anyone may read the board: a session that can't be read is no session.
    let viewer = viewer(&app, &headers).unwrap_or(None);
    let store = app.store();
    store.arena_settle(at).map_err(failure)?;
    let mut rows = store.arena_board(season).map_err(failure)?;
    let mut out = json!({
        "season": season,
        "season_ends": season_ends(season),
        "qualify": QUALIFY_BATTLES,
        "same_opponent_daily": SAME_OPPONENT_DAILY,
    });
    if let Some(account) = viewer {
        store.arena_pay(account, at).map_err(failure)?;
        let fought = store.arena_fought_today(account, at).map_err(failure)?;
        for row in &mut rows {
            let other = row["account"].as_i64().unwrap_or(0);
            let left = if other == account { 0 } else { (SAME_OPPONENT_DAILY - fought.get(&other).copied().unwrap_or(0)).max(0) };
            row["left_today"] = json!(left);
        }
        out["me"] = store.arena_me(account, season, at).map_err(failure)?;
    }
    out["leaderboard"] = json!(rows);
    Ok(fresh(out))
}

async fn defence(State(app): State<Arc<App>>, headers: HeaderMap, Json(body): Json<DefenceBody>) -> Result<Response, Failure> {
    let account = who(&app, &headers)?;
    app.store().arena_set_defence(account, &body.oriens, now()).map_err(failure)?;
    Ok(fresh(json!({ "ok": true })))
}

async fn fight(State(app): State<Arc<App>>, headers: HeaderMap, Json(body): Json<FightBody>) -> Result<Response, Failure> {
    let account = who(&app, &headers)?;
    let result = app.store().arena_fight(account, body.defender, now()).map_err(failure)?;
    Ok(fresh(result))
}

#[cfg(test)]
#[path = "arena_tests.rs"]
mod tests;
