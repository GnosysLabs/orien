//! Leaderboards for mini apps: each player's best score on each of an app's
//! boards, shown with their Orien Network name and picture.
//!
//! - Only people signed in to Orien Network are on a board; anyone can see
//!   one. Wallets post a score for the person, for apps whose manifest asks
//!   for the `leaderboard` permission.
//! - A board keeps one score per person: their best. Higher wins, unless
//!   the app's manifest says `"leaderboard": { "lowerIsBetter": true }`
//!   (a time, say). `"most"` caps what a score may be.
//! - Only apps in Discover have boards, up to `MOST_BOARDS` each.
//! - A score comes from the player's own computer, so nothing proves it;
//!   the cap turns away the impossible, and Orien can take a score down.

use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use axum::routing::{get, put};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::api::{Answer, App, Failure, refused};
use crate::store::Store;

/// Boards one app may keep.
const MOST_BOARDS: i64 = 10;
/// The highest score any board takes, unless the app's manifest says less.
pub const MOST_SCORE: i64 = 1_000_000_000_000;
/// The most entries one look at a board shows.
const MOST_SHOWN: usize = 100;

/// What an app's manifest says of its boards.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Spec {
    /// A lower score is better (a time, a number of moves).
    #[serde(default, rename = "lowerIsBetter")]
    pub lower_is_better: bool,
    /// The highest score that can be real.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most: Option<i64>,
    /// How a score reads: "number" (the default) or "time" (milliseconds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// The boards, in order, with the names people see; the first is shown
    /// on the app's page. None: just "main".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boards: Vec<BoardName>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct BoardName {
    pub id: String,
    pub name: String,
}

impl Spec {
    /// Whether a manifest's leaderboard settings can be kept.
    pub fn check(&self) -> Result<()> {
        ensure!(self.most.is_none_or(|most| (1..=MOST_SCORE).contains(&most)), "leaderboard.most must be a whole number from 1 up");
        ensure!(matches!(self.format.as_deref(), None | Some("number") | Some("time")), "leaderboard.format can be number or time");
        ensure!(self.boards.len() as i64 <= MOST_BOARDS, "an app can keep up to {MOST_BOARDS} boards");
        for board in &self.boards {
            ensure!(valid_board(&board.id), "a board's id is 1 to 24 lowercase letters, digits and dashes");
            ensure!(!board.name.trim().is_empty() && board.name.chars().count() <= 30, "a board's name is 1 to 30 characters");
        }
        Ok(())
    }
}

/// One person's place on a board.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Entry {
    pub rank: i64,
    pub name: String,
    pub handle: String,
    pub picture: Option<String>,
    pub score: i64,
    /// When they set it, in seconds since 1970.
    pub at: i64,
    /// It's the person looking.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub you: bool,
}

/// After a score is posted: the person's best, where it puts them, and
/// whether this one beat it.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Posted {
    pub best: i64,
    pub rank: i64,
    pub improved: bool,
}

pub fn valid_board(board: &str) -> bool {
    (1..=24).contains(&board.len()) && board.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Store {
    pub(crate) fn create_app_score_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS app_scores (
                app TEXT NOT NULL, board TEXT NOT NULL,
                account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                score INTEGER NOT NULL, at INTEGER NOT NULL,
                PRIMARY KEY (app, board, account)
            );
            CREATE INDEX IF NOT EXISTS app_scores_by_score ON app_scores (app, board, score);",
        )?;
        Ok(())
    }

    /// A live app's board rules, or an error if it isn't in Discover.
    pub fn board_spec(&self, app: &str) -> Result<Spec> {
        let manifest: Option<String> = self.db.query_row("SELECT manifest FROM mini_apps WHERE id = ?1 AND live = 1", [app], |r| r.get(0)).optional()?;
        let manifest = manifest.context("leaderboards work once an app is in Discover")?;
        let manifest: serde_json::Value = serde_json::from_str(&manifest)?;
        Ok(serde_json::from_value(manifest["leaderboard"].clone()).unwrap_or_default())
    }

    /// Keeps a score if it's the person's best on that board.
    pub fn post_score(&self, app: &str, board: &str, account: i64, score: i64) -> Result<Posted> {
        ensure!(valid_board(board), "a board's name is 1 to 24 lowercase letters, digits and dashes");
        let spec = self.board_spec(app)?;
        let most = spec.most.unwrap_or(MOST_SCORE).min(MOST_SCORE);
        ensure!((0..=most).contains(&score), "that score can't be real");
        let boards: i64 = self.db.query_row("SELECT COUNT(DISTINCT board) FROM app_scores WHERE app = ?1 AND board != ?2", params![app, board], |r| r.get(0))?;
        ensure!(boards < MOST_BOARDS, "an app can keep up to {MOST_BOARDS} boards");
        let kept: Option<i64> = self.db.query_row("SELECT score FROM app_scores WHERE app = ?1 AND board = ?2 AND account = ?3", params![app, board, account], |r| r.get(0)).optional()?;
        let improved = match kept {
            None => true,
            Some(kept) if spec.lower_is_better => score < kept,
            Some(kept) => score > kept,
        };
        if improved {
            self.db.execute(
                "INSERT INTO app_scores (app, board, account, score, at) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (app, board, account) DO UPDATE SET score = excluded.score, at = excluded.at",
                params![app, board, account, score, crate::store::now() as i64],
            )?;
        }
        let best = if improved { score } else { kept.unwrap_or(score) };
        Ok(Posted { best, rank: self.rank(app, board, account, &spec)?.unwrap_or(1), improved })
    }

    /// Where a person is on a board: ahead are better scores, and equal ones
    /// set earlier.
    fn rank(&self, app: &str, board: &str, account: i64, spec: &Spec) -> Result<Option<i64>> {
        let better = if spec.lower_is_better { "<" } else { ">" };
        Ok(self
            .db
            .query_row(
                &format!(
                    "SELECT 1 + (SELECT COUNT(*) FROM app_scores o WHERE o.app = s.app AND o.board = s.board
                        AND o.account NOT IN (SELECT account FROM suspended)
                        AND (o.score {better} s.score OR (o.score = s.score AND (o.at < s.at OR (o.at = s.at AND o.account < s.account)))))
                     FROM app_scores s WHERE s.app = ?1 AND s.board = ?2 AND s.account = ?3"
                ),
                params![app, board, account],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// The top of a board, best first, and the person looking if they're
    /// on it further down.
    pub fn board_top(&self, app: &str, board: &str, limit: usize, me: Option<i64>) -> Result<(Vec<Entry>, Option<Entry>)> {
        ensure!(valid_board(board), "no such board");
        let spec = self.board_spec(app)?;
        let order = if spec.lower_is_better { "ASC" } else { "DESC" };
        let mut query = self.db.prepare(&format!(
            "SELECT s.account, a.name, a.handle, a.picture, s.score, s.at FROM app_scores s JOIN accounts a ON a.id = s.account
             WHERE s.app = ?1 AND s.board = ?2 AND s.account NOT IN (SELECT account FROM suspended)
             ORDER BY s.score {order}, s.at ASC, s.account ASC LIMIT ?3"
        ))?;
        let entry = |r: &rusqlite::Row, rank: i64| -> rusqlite::Result<Entry> {
            let account: i64 = r.get(0)?;
            Ok(Entry {
                rank,
                name: r.get(1)?,
                handle: r.get(2)?,
                picture: r.get::<_, Option<String>>(3)?.map(|p| format!("/api/market/images/{p}")),
                score: r.get(4)?,
                at: r.get(5)?,
                you: Some(account) == me,
            })
        };
        let mut top = Vec::new();
        let mut rows = query.query(params![app, board, limit.clamp(1, MOST_SHOWN) as i64])?;
        while let Some(r) = rows.next()? {
            let rank = top.len() as i64 + 1;
            top.push(entry(r, rank)?);
        }
        let mine = match me {
            Some(account) if !top.iter().any(|e| e.you) => match self.rank(app, board, account, &spec)? {
                Some(rank) => self
                    .db
                    .query_row(
                        "SELECT s.account, a.name, a.handle, a.picture, s.score, s.at FROM app_scores s JOIN accounts a ON a.id = s.account
                         WHERE s.app = ?1 AND s.board = ?2 AND s.account = ?3 AND s.account NOT IN (SELECT account FROM suspended)",
                        params![app, board, account],
                        |r| entry(r, rank),
                    )
                    .optional()?,
                None => None,
            },
            _ => top.iter().find(|e| e.you).cloned(),
        };
        Ok((top, mine))
    }

    /// Takes one person's score off a board (Orien's admins).
    pub fn remove_score(&self, app: &str, board: &str, handle: &str) -> Result<()> {
        let removed = self.db.execute(
            "DELETE FROM app_scores WHERE app = ?1 AND board = ?2 AND account = (SELECT id FROM accounts WHERE handle = ?3)",
            params![app, board, handle],
        )?;
        ensure!(removed == 1, "no such score");
        Ok(())
    }
}

#[derive(Deserialize)]
struct Post {
    #[serde(default = "main_board")]
    board: String,
    score: i64,
}

fn main_board() -> String {
    "main".into()
}

#[derive(Deserialize)]
struct Look {
    #[serde(default = "main_board")]
    board: String,
    #[serde(default)]
    limit: Option<usize>,
}

async fn post(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>, Json(request): Json<Post>) -> Answer {
    let account = app.signed_in(&headers)?;
    let posted = app.store().post_score(&id, &request.board, account, request.score).map_err(refused)?;
    Ok(Json(posted).into_response())
}

async fn look(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>, Query(look): Query<Look>) -> Answer {
    // Anyone can look; signed in, they're marked, and shown if further down.
    let me = match app.signed_in(&headers) {
        Ok(account) => Some(account),
        Err(Failure::SignIn) => None,
        Err(failure) => return Err(failure),
    };
    let store = app.store();
    let (top, mine) = store.board_top(&id, &look.board, look.limit.unwrap_or(25), me).map_err(refused)?;
    let spec = store.board_spec(&id).map_err(refused)?;
    Ok(Json(json!({
        "board": look.board,
        "top": top,
        "you": mine,
        "signedIn": me.is_some(),
        "lowerIsBetter": spec.lower_is_better,
        "format": spec.format.unwrap_or_else(|| "number".into()),
        "boards": spec.boards,
    }))
    .into_response())
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/apps/{id}/scores", get(look))
        .route("/api/market/me/apps/{id}/scores", put(post))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store_with_app(spec: serde_json::Value) -> Store {
        let store = Store::in_memory().unwrap();
        for (name, handle) in [("Maya", "a"), ("Sam", "b"), ("Ro", "c")] {
            store.db.execute("INSERT INTO accounts (name, handle, created) VALUES (?1, ?2, 0)", params![name, handle]).unwrap();
        }
        let manifest = json!({ "id": "game", "name": "Game", "version": "1.0.0", "icon": "i.png", "leaderboard": spec });
        store
            .db
            .execute(
                "INSERT INTO mini_apps (id, manifest, version, hash, size, live, created, updated) VALUES ('game', ?1, '1.0.0', 'h', 1, 1, 0, 0)",
                [manifest.to_string()],
            )
            .unwrap();
        store
    }

    #[test]
    fn a_board_keeps_each_players_best_and_ranks_them() {
        let store = store_with_app(json!(null));
        assert_eq!(store.post_score("game", "main", 1, 500).unwrap(), Posted { best: 500, rank: 1, improved: true });
        assert_eq!(store.post_score("game", "main", 2, 900).unwrap(), Posted { best: 900, rank: 1, improved: true });
        // A worse score keeps the best.
        assert_eq!(store.post_score("game", "main", 2, 100).unwrap(), Posted { best: 900, rank: 1, improved: false });
        // A tie goes to whoever set it first.
        assert_eq!(store.post_score("game", "main", 3, 500).unwrap().rank, 3);
        let (top, mine) = store.board_top("game", "main", 2, Some(3)).unwrap();
        assert_eq!(top.iter().map(|e| (e.name.as_str(), e.score, e.rank)).collect::<Vec<_>>(), [("Sam", 900, 1), ("Maya", 500, 2)]);
        let mine = mine.unwrap();
        assert_eq!((mine.rank, mine.score, mine.you), (3, 500, true));
        // A suspended player drops off.
        store.db.execute("INSERT INTO suspended (account, reason, at) VALUES (2, 'x', 0)", []).unwrap();
        assert_eq!(store.board_top("game", "main", 5, None).unwrap().0[0].name, "Maya");
        assert_eq!(store.post_score("game", "main", 1, 1).unwrap().rank, 1);
        store.remove_score("game", "main", "a").unwrap();
        assert!(store.board_top("game", "main", 5, Some(1)).unwrap().1.is_none());
    }

    #[test]
    fn lower_can_be_better_and_impossible_scores_are_refused() {
        let store = store_with_app(json!({ "lowerIsBetter": true, "most": 3600, "format": "time", "boards": [{ "id": "fastest", "name": "Fastest" }] }));
        assert_eq!(store.board_spec("game").unwrap().boards[0].name, "Fastest");
        assert!(Spec { format: Some("feet".into()), ..Spec::default() }.check().is_err());
        store.post_score("game", "fastest", 1, 300).unwrap();
        assert!(store.post_score("game", "fastest", 1, 250).unwrap().improved);
        assert!(!store.post_score("game", "fastest", 1, 400).unwrap().improved);
        assert!(store.post_score("game", "fastest", 1, 3601).is_err());
        assert!(store.post_score("game", "fastest", 1, -1).is_err());
        assert!(store.post_score("game", "Bad Name", 1, 1).is_err());
        assert!(store.post_score("other", "main", 1, 1).is_err());
        for n in 0..9 {
            store.post_score("game", &format!("b{n}"), 1, 1).unwrap();
        }
        assert!(store.post_score("game", "one-too-many", 1, 1).is_err());
    }
}
