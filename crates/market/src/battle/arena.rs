//! Carnival Arena: ranked async battles against other players' defence teams.
//!
//! - Everyone starts at rating 1,000.
//! - Leagues: Spark (<1100), Flare (1100+), Nova (1300+), Supernova (1500+),
//!   Prism (1700+, top 10).
//! - 4-week seasons; 10+ arena battles qualify for season rewards:
//!   Spark 20, Flare 60, Nova 150, Supernova 300, Prism 500 Rays.
//! - Calm weather (no class bonus) for fairness.
//! - Same opponent counts for rating at most 3 times per UTC day.
//! - Each side fields its saved team (one to three Oriens), or its first
//!   three when it saved none.
//! - A new season starts everyone again at 1,000 with no wins or losses;
//!   the saved team is kept.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::{App, Failure, refused};
use crate::battle::engine::{Battle, Outcome, Setup};
use crate::battle::team;
use crate::store::{Store, now};

/// Starting Elo-style rating.
pub const START_RATING: i64 = 1000;
/// Season length: 4 weeks.
pub const SEASON_DAYS: u64 = 28;
/// Battles per season needed to qualify for rewards.
pub const QUALIFY_BATTLES: i64 = 10;
/// Rated battles allowed against the same opponent per UTC day.
pub const SAME_OPPONENT_DAILY: i64 = 3;
/// Oriens a side fields at most.
pub const TEAM: usize = 3;

/// League name and season reward in whole Rays for a rating.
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

impl Store {
    pub(crate) fn create_arena_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS arena_profiles (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 season INTEGER NOT NULL,
                 rating INTEGER NOT NULL DEFAULT 1000,
                 wins INTEGER NOT NULL DEFAULT 0,
                 losses INTEGER NOT NULL DEFAULT 0,
                 -- JSON array of owned Orien account IDs (1..=3).
                 defence TEXT NOT NULL DEFAULT '[]',
                 updated INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS arena_matches (
                 id INTEGER PRIMARY KEY,
                 season INTEGER NOT NULL,
                 day INTEGER NOT NULL,
                 attacker INTEGER NOT NULL,
                 defender INTEGER NOT NULL,
                 won INTEGER NOT NULL,
                 delta INTEGER NOT NULL,
                 at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS arena_matches_pair_day ON arena_matches(attacker, defender, day);",
        )?;
        Ok(())
    }

    /// Brings `account`'s profile from an older season into `season`: 1,000
    /// again with no wins or losses, the saved team kept. Nothing happens
    /// to a profile already in `season`, or to an account without one.
    pub fn arena_roll(&self, account: i64, season: i64, at: u64) -> Result<()> {
        self.db.execute(
            "UPDATE arena_profiles SET season = ?2, rating = ?3, wins = 0, losses = 0, updated = ?4
             WHERE account = ?1 AND season < ?2",
            params![account, season, START_RATING, at as i64],
        )?;
        Ok(())
    }

    /// The team `account` saved, in the saved order; empty when none.
    pub fn arena_defence(&self, account: i64) -> Result<Vec<i64>> {
        let raw: Option<String> =
            self.db.query_row("SELECT defence FROM arena_profiles WHERE account = ?1", [account], |r| r.get(0)).optional()?;
        Ok(raw.and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default())
    }

    /// `account`'s rating, wins and losses in `season`. A profile kept from
    /// an older season doesn't count: its owner starts again.
    fn arena_standing(&self, account: i64, season: i64) -> Result<Option<(i64, i64, i64)>> {
        Ok(self
            .db
            .query_row(
                "SELECT rating, wins, losses FROM arena_profiles WHERE account = ?1 AND season = ?2",
                params![account, season],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?)
    }

    pub fn arena_set_defence(&self, account: i64, oriens: &[i64], at: u64) -> Result<()> {
        ensure!(!oriens.is_empty() && oriens.len() <= TEAM, "Pick one to three of your Oriens for defence.");
        let own = team::own_oriens(self, account, at)?;
        for id in oriens {
            ensure!(own.iter().any(|m| m.id == *id), "Every defence Orien must be yours.");
        }
        let season = current_season(at);
        let raw = serde_json::to_string(oriens)?;
        self.arena_roll(account, season, at)?;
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
            "SELECT p.account, a.name, p.rating, p.wins, p.losses
             FROM arena_profiles p JOIN accounts a ON a.id = p.account
             WHERE p.season = ?1
             ORDER BY p.rating DESC, p.wins DESC, p.account
             LIMIT 50",
        )?;
        let mut out = Vec::new();
        let mut rows = q.query([season])?;
        let mut rank = 0usize;
        while let Some(r) = rows.next()? {
            let rating: i64 = r.get(2)?;
            let wins: i64 = r.get(3)?;
            let losses: i64 = r.get(4)?;
            let (lg, reward) = league(rating, Some(rank));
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

    /// Where `account` stands in `season`, for the arena page: its rating,
    /// record, league and saved team, and its rank among everyone in the
    /// season (also past the board's 50). Before its first save or battle of
    /// the season it stands at 1,000 without a rank.
    pub fn arena_me(&self, account: i64, season: i64) -> Result<Value> {
        let standing = self.arena_standing(account, season)?;
        let (rating, wins, losses) = standing.unwrap_or((START_RATING, 0, 0));
        // The board's own order: rating, then wins, then the older account.
        let rank: Option<i64> = match standing {
            Some(_) => Some(
                1 + self.db.query_row(
                    "SELECT COUNT(*) FROM arena_profiles
                     WHERE season = ?1 AND (rating > ?2 OR (rating = ?2 AND (wins > ?3 OR (wins = ?3 AND account < ?4))))",
                    params![season, rating, wins, account],
                    |r| r.get::<_, i64>(0),
                )?,
            ),
            None => None,
        };
        let (lg, reward) = league(rating, rank.map(|rank| (rank - 1) as usize));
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

    pub fn arena_fight(&self, attacker: i64, defender: i64, at: u64) -> Result<Value> {
        ensure!(attacker != defender, "You cannot challenge yourself.");
        let season = current_season(at);
        let day = (at / 86_400) as i64;
        let seen_today: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM arena_matches WHERE attacker = ?1 AND defender = ?2 AND day = ?3",
            params![attacker, defender, day],
            |r| r.get(0),
        )?;
        ensure!(seen_today < SAME_OPPONENT_DAILY, "You already battled this opponent 3 times today.");
        let my_own = team::own_oriens(self, attacker, at)?;
        ensure!(!my_own.is_empty(), "Adopt an Orien to enter the Carnival Arena.");
        let opp_own = team::own_oriens(self, defender, at)?;
        ensure!(!opp_own.is_empty(), "That opponent has no Oriens ready for the arena.");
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
        let mut battle = Battle::new(Setup {
            seed: at,
            sides: [my_team, opp_team],
            weather: None,
            night: false,
        });
        while battle.outcome().is_none() {
            let view = battle.view();
            let pick = if view["must_swap"] == true {
                view["sides"][0]
                    .as_array()
                    .and_then(|line| line.iter().position(|f| f["asleep"] == false))
                    .map(|slot| 4 + slot as u8)
                    .unwrap_or(4)
            } else {
                view["moves"]
                    .as_array()
                    .and_then(|moves| moves.iter().position(|m| m["usable"] == true))
                    .map(|i| i as u8)
                    .unwrap_or(0)
            };
            if battle.round(&[pick]).is_err() {
                break;
            }
        }
        let won = battle.outcome() == Some(Outcome::Won);
        // Turns played: the battle's turn counter starts at 1.
        let rounds = battle.view()["turn"].as_u64().unwrap_or(1).saturating_sub(1);
        // A new season starts the attacker again before this battle counts;
        // a defender still in an older season is met at the starting rating.
        self.arena_roll(attacker, season, at)?;
        let my_rating = self.arena_standing(attacker, season)?.map_or(START_RATING, |(rating, ..)| rating);
        let opp_rating = self.arena_standing(defender, season)?.map_or(START_RATING, |(rating, ..)| rating);
        let delta = elo_delta(my_rating, opp_rating, won);
        let new_rating = (my_rating + delta).max(100);
        let tx = self.db.unchecked_transaction()?;
        self.db.execute(
            "INSERT INTO arena_profiles (account, season, rating, wins, losses, updated)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(account) DO UPDATE SET season = ?2, rating = ?3,
               wins = wins + ?4, losses = losses + ?5, updated = ?6",
            params![attacker, season, new_rating, i64::from(won), i64::from(!won), at as i64],
        )?;
        self.db.execute(
            "INSERT INTO arena_matches (season, day, attacker, defender, won, delta, at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![season, day, attacker, defender, i64::from(won), delta, at as i64],
        )?;
        tx.commit()?;
        let (lg, reward) = league(new_rating, None);
        Ok(json!({
            "outcome": if won { "won" } else { "lost" },
            "rating": new_rating,
            "old_rating": my_rating,
            "delta": delta,
            "league": lg,
            "reward": reward,
            "rounds": rounds,
            "team": my_names,
            "opponent_team": opp_names,
            "left_today": (SAME_OPPONENT_DAILY - seen_today - 1).max(0),
        }))
    }
}

#[derive(Deserialize)]
struct DefenceBody { oriens: Vec<i64> }
#[derive(Deserialize)]
struct FightBody { defender: i64 }

/// Who is asking, if they are signed in: by the session cookie, as the
/// wallet and the website send it, else by a bearer token.
fn viewer(app: &App, headers: &HeaderMap) -> Result<Option<i64>, Failure> {
    if let Ok(account) = app.signed_in(headers) {
        return Ok(Some(account));
    }
    let token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "));
    match token {
        Some(token) => Ok(app.store().session(token).map_err(refused)?),
        None => Ok(None),
    }
}

fn who(app: &App, headers: &HeaderMap) -> Result<i64, Failure> {
    viewer(app, headers)?.context("sign in required").map_err(refused)
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/battle/arena", get(board))
        .route("/api/market/battle/arena/defence", post(defence))
        .route("/api/market/battle/arena/fight", post(fight))
}

/// The season's board, open to anyone. Someone signed in also gets `me`
/// (their own standing and saved team) and, on each row, how many rated
/// battles they have left against it today.
async fn board(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let at = now();
    let season = current_season(at);
    // Anyone may read the board: a session that can't be read is no session.
    let viewer = viewer(&app, &headers).unwrap_or(None);
    let store = app.store();
    if let Some(account) = viewer {
        store.arena_roll(account, season, at).map_err(refused)?;
    }
    let mut rows = store.arena_board(season).map_err(refused)?;
    let mut out = json!({
        "season": season,
        "season_ends": season_ends(season),
        "qualify": QUALIFY_BATTLES,
        "same_opponent_daily": SAME_OPPONENT_DAILY,
    });
    if let Some(account) = viewer {
        let fought = store.arena_fought_today(account, at).map_err(refused)?;
        for row in &mut rows {
            let other = row["account"].as_i64().unwrap_or(0);
            let left = if other == account { 0 } else { (SAME_OPPONENT_DAILY - fought.get(&other).copied().unwrap_or(0)).max(0) };
            row["left_today"] = json!(left);
        }
        out["me"] = store.arena_me(account, season).map_err(refused)?;
    }
    out["leaderboard"] = json!(rows);
    Ok(Json(out).into_response())
}

async fn defence(State(app): State<Arc<App>>, headers: HeaderMap, Json(body): Json<DefenceBody>) -> Result<Response, Failure> {
    let account = who(&app, &headers)?;
    app.store().arena_set_defence(account, &body.oriens, now()).map_err(refused)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn fight(State(app): State<Arc<App>>, headers: HeaderMap, Json(body): Json<FightBody>) -> Result<Response, Failure> {
    let account = who(&app, &headers)?;
    let result = app.store().arena_fight(account, body.defender, now()).map_err(refused)?;
    Ok(Json(result).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leagues_and_elo_work() {
        assert_eq!(league(950, None), ("Spark", 20));
        assert_eq!(league(1150, None), ("Flare", 60));
        assert_eq!(league(1350, None), ("Nova", 150));
        assert_eq!(league(1550, None), ("Supernova", 300));
        assert_eq!(league(1750, Some(3)), ("Prism", 500));
        assert_eq!(league(1750, Some(12)), ("Supernova", 300));
        assert!(elo_delta(1000, 1000, true) > 0);
        assert!(elo_delta(1000, 1000, false) < 0);
    }

    #[test]
    fn a_season_ends_where_the_next_begins() {
        let at = 1_797_689_000;
        let season = current_season(at);
        let ends = season_ends(season);
        assert!(ends > at && ends - at <= SEASON_DAYS * 86_400);
        assert_eq!(current_season(ends - 1), season);
        assert_eq!(current_season(ends), season + 1);
    }

    #[test]
    fn a_side_fields_its_saved_team_else_its_first_three() {
        let own = [11, 12, 13, 14];
        // Saved order wins, also over the order they are owned in.
        assert_eq!(fielded(&own, &[14, 12]), vec![14, 12]);
        // One it no longer has is left out; a repeat counts once.
        assert_eq!(fielded(&own, &[99, 13, 13, 11]), vec![13, 11]);
        // Nothing saved, or nothing saved that is left: the first three.
        assert_eq!(fielded(&own, &[]), vec![11, 12, 13]);
        assert_eq!(fielded(&own, &[98, 99]), vec![11, 12, 13]);
        // Never more than three, and none when it has none.
        assert_eq!(fielded(&own, &[14, 13, 12, 11]), vec![14, 13, 12]);
        assert!(fielded(&[], &[11]).is_empty());
    }

    fn profile(store: &Store, account: i64, season: i64, rating: i64, wins: i64, losses: i64, defence: &str) {
        store
            .db
            .execute(
                "INSERT INTO arena_profiles (account, season, rating, wins, losses, defence, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)",
                params![account, season, rating, wins, losses, defence],
            )
            .unwrap();
    }

    #[test]
    fn me_says_where_someone_stands_and_a_new_season_starts_them_again() {
        let store = Store::in_memory().unwrap();
        store.create_arena_tables().unwrap();
        let ann = store.create_account("ann", "ann").unwrap().id;
        let bob = store.create_account("bob", "bob").unwrap().id;
        let cy = store.create_account("cyd", "cyd").unwrap().id;
        let dee = store.create_account("dee", "dee").unwrap().id;
        let season = 7;
        profile(&store, ann, season, 1320, 9, 1, "[5,6]");
        profile(&store, bob, season, 1320, 4, 2, "[]");
        profile(&store, cy, season - 1, 1900, 30, 0, "[8]");

        // Ranked as the board orders them: rating, then wins.
        let me = store.arena_me(ann, season).unwrap();
        assert_eq!(me["rank"], 1);
        assert_eq!(me["rating"], 1320);
        assert_eq!(me["battles"], 10);
        assert_eq!(me["qualified"], true);
        assert_eq!(me["league"], "Nova");
        assert_eq!(me["reward"], 150);
        assert_eq!(me["defence"], json!([5, 6]));
        assert_eq!(store.arena_me(bob, season).unwrap()["rank"], 2);
        let board = store.arena_board(season).unwrap();
        assert_eq!(board.iter().map(|row| row["account"].as_i64().unwrap()).collect::<Vec<_>>(), vec![ann, bob]);

        // Last season's profile doesn't count until it is brought over; its team is kept.
        let stale = store.arena_me(cy, season).unwrap();
        assert_eq!((stale["rating"].as_i64(), stale["wins"].as_i64(), stale["rank"].is_null()), (Some(START_RATING), Some(0), true));
        assert_eq!(stale["defence"], json!([8]));
        store.arena_roll(cy, season, 50).unwrap();
        let rolled = store.arena_me(cy, season).unwrap();
        assert_eq!((rolled["rating"].as_i64(), rolled["battles"].as_i64(), rolled["rank"].as_i64()), (Some(START_RATING), Some(0), Some(3)));
        assert_eq!(rolled["defence"], json!([8]));
        // Rolling again, or rolling someone already in the season, changes nothing.
        store.arena_roll(ann, season, 60).unwrap();
        assert_eq!(store.arena_me(ann, season).unwrap()["rating"], 1320);

        // Someone who never saved a team or fought: the start, no rank, no team.
        let new = store.arena_me(dee, season).unwrap();
        assert_eq!((new["rating"].as_i64(), new["rank"].is_null(), new["league"].as_str()), (Some(START_RATING), true, Some("Spark")));
        assert_eq!(new["defence"], json!([]));
        assert!(store.arena_defence(dee).unwrap().is_empty());
    }

    #[test]
    fn battles_already_had_today_are_counted_by_opponent() {
        let store = Store::in_memory().unwrap();
        store.create_arena_tables().unwrap();
        let day = 20_000u64;
        let at = day * 86_400 + 100;
        let fought = |attacker: i64, defender: i64, day: u64| {
            store
                .db
                .execute(
                    "INSERT INTO arena_matches (season, day, attacker, defender, won, delta, at) VALUES (0, ?3, ?1, ?2, 1, 16, 0)",
                    params![attacker, defender, day as i64],
                )
                .unwrap();
        };
        fought(1, 2, day);
        fought(1, 2, day);
        fought(1, 3, day);
        fought(1, 2, day - 1);
        fought(4, 2, day);
        let today = store.arena_fought_today(1, at).unwrap();
        assert_eq!((today.get(&2), today.get(&3), today.get(&4)), (Some(&2), Some(&1), None));
    }
}
