//! Carnival Arena: ranked async battles against other players' defence teams.
//!
//! - Everyone starts at rating 1,000.
//! - Leagues: Spark (<1100), Flare (1100+), Nova (1300+), Supernova (1500+),
//!   Prism (1700+, top 10).
//! - 4-week seasons; 10+ arena battles qualify for season rewards:
//!   Spark 20, Flare 60, Nova 150, Supernova 300, Prism 500 Rays.
//! - Calm weather (no class bonus) for fairness.
//! - Same opponent counts for rating at most 3 times per UTC day.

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

    pub fn arena_set_defence(&self, account: i64, oriens: &[i64], at: u64) -> Result<()> {
        ensure!(!oriens.is_empty() && oriens.len() <= 3, "Pick one to three of your Oriens for defence.");
        let own = team::own_oriens(self, account, at)?;
        for id in oriens {
            ensure!(own.iter().any(|m| m.id == *id), "Every defence Orien must be yours.");
        }
        let season = current_season(at);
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
            "SELECT p.account, a.name, p.rating, p.wins, p.losses
             FROM arena_profiles p JOIN accounts a ON a.id = p.account
             WHERE p.season = ?1
             ORDER BY p.rating DESC, p.wins DESC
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
        let my_team: Vec<_> = my_own.iter().take(3).map(|m| m.fighter()).collect();
        let opp_team: Vec<_> = opp_own.iter().take(3).map(|m| m.fighter()).collect();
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
        let my_rating: i64 = self
            .db
            .query_row("SELECT rating FROM arena_profiles WHERE account = ?1", [attacker], |r| r.get(0))
            .optional()?
            .unwrap_or(START_RATING);
        let opp_rating: i64 = self
            .db
            .query_row("SELECT rating FROM arena_profiles WHERE account = ?1", [defender], |r| r.get(0))
            .optional()?
            .unwrap_or(START_RATING);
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
            "delta": delta,
            "league": lg,
            "reward": reward,
        }))
    }
}

#[derive(Deserialize)]
struct DefenceBody { oriens: Vec<i64> }
#[derive(Deserialize)]
struct FightBody { defender: i64 }

fn who(app: &App, headers: &HeaderMap) -> Result<i64, Failure> {
    let token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .context("sign in required")
        .map_err(refused)?;
    let session = app.store().session(token).map_err(refused)?.context("sign in required").map_err(refused)?;
    Ok(session)
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/battle/arena", get(board))
        .route("/api/market/battle/arena/defence", post(defence))
        .route("/api/market/battle/arena/fight", post(fight))
}

async fn board(State(app): State<Arc<App>>) -> Result<Response, Failure> {
    let season = current_season(now());
    let rows = app.store().arena_board(season).map_err(refused)?;
    Ok(Json(json!({ "season": season, "qualify": QUALIFY_BATTLES, "leaderboard": rows })).into_response())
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
}
