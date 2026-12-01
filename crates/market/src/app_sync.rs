//! Mini apps kept with the Orien Network account, so a person's apps and
//! what they saved in them follow them to every computer they sign in on.
//!
//! - The apps: one line per app the account has added or removed, with
//!   when. Wallets send theirs and get back the two merged, the later
//!   change winning for each app.
//! - The order the person put their apps in (My Apps): one list, the later
//!   arrangement winning.
//! - What each app saved (its `localStorage`, as text keys and values): one
//!   copy per app, at most 1 MB, the later copy winning. Removing an app
//!   removes what it saved here too.
//!
//! Only the account sees its own; no app can read another's. It isn't
//! encrypted for the person alone, so apps must not keep secrets in it.

use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::{Result, ensure};
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use axum::routing::{get, put};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::api::{Answer, App, refused};
use crate::store::Store;

/// The most one app may keep with the account, as JSON.
pub const MOST_DATA: usize = 1 << 20;
/// The most apps one account keeps lines for.
const MOST_APPS: usize = 500;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Line {
    pub id: String,
    /// Added (true) or removed (false).
    pub added: bool,
    /// When, in milliseconds since 1970, by the computer that did it.
    pub changed: i64,
}

fn valid_id(id: &str) -> bool {
    (1..=40).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Store {
    pub(crate) fn create_app_sync_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS account_apps (
                account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                app TEXT NOT NULL, added INTEGER NOT NULL, changed INTEGER NOT NULL,
                PRIMARY KEY (account, app)
            );
            CREATE TABLE IF NOT EXISTS account_app_order (
                account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                apps TEXT NOT NULL, changed INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS account_app_data (
                account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                app TEXT NOT NULL, data TEXT NOT NULL, changed INTEGER NOT NULL,
                PRIMARY KEY (account, app)
            );",
        )?;
        Ok(())
    }

    pub fn account_apps(&self, account: i64) -> Result<Vec<Line>> {
        let mut query = self.db.prepare("SELECT app, added, changed FROM account_apps WHERE account = ?1 ORDER BY app")?;
        let lines = query
            .query_map(params![account], |r| Ok(Line { id: r.get(0)?, added: r.get::<_, i64>(1)? != 0, changed: r.get(2)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(lines)
    }

    /// Merges a wallet's lines into the account's: for each app the later
    /// change wins. An app removed loses what it saved here. The merged
    /// lines come back.
    pub fn merge_account_apps(&self, account: i64, lines: &[Line]) -> Result<Vec<Line>> {
        ensure!(lines.len() <= MOST_APPS, "too many apps");
        let mut kept: BTreeMap<String, Line> = self.account_apps(account)?.into_iter().map(|l| (l.id.clone(), l)).collect();
        for line in lines {
            ensure!(valid_id(&line.id), "that isn't an app");
            let newer = kept.get(&line.id).is_none_or(|k| line.changed > k.changed);
            if newer {
                self.db.execute(
                    "INSERT INTO account_apps (account, app, added, changed) VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT (account, app) DO UPDATE SET added = excluded.added, changed = excluded.changed",
                    params![account, line.id, line.added as i64, line.changed],
                )?;
                if !line.added {
                    self.db.execute("DELETE FROM account_app_data WHERE account = ?1 AND app = ?2", params![account, line.id])?;
                }
                kept.insert(line.id.clone(), line.clone());
            }
        }
        ensure!(kept.len() <= MOST_APPS, "too many apps");
        Ok(kept.into_values().collect())
    }

    /// The order the account's apps are in, and when it was set.
    pub fn account_app_order(&self, account: i64) -> Result<Option<Order>> {
        let kept: Option<(String, i64)> = self
            .db
            .query_row("SELECT apps, changed FROM account_app_order WHERE account = ?1", params![account], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        Ok(kept.map(|(apps, changed)| Order { apps: serde_json::from_str(&apps).unwrap_or_default(), changed }))
    }

    /// Keeps an order unless a later one is kept already. The one kept now
    /// comes back.
    pub fn merge_account_app_order(&self, account: i64, order: &Order) -> Result<Order> {
        ensure!(order.apps.len() <= MOST_APPS, "too many apps");
        ensure!(order.apps.iter().all(|id| valid_id(id)), "that isn't an app");
        if let Some(kept) = self.account_app_order(account)?
            && kept.changed >= order.changed
        {
            return Ok(kept);
        }
        self.db.execute(
            "INSERT INTO account_app_order (account, apps, changed) VALUES (?1, ?2, ?3)
             ON CONFLICT (account) DO UPDATE SET apps = excluded.apps, changed = excluded.changed",
            params![account, serde_json::to_string(&order.apps)?, order.changed],
        )?;
        Ok(order.clone())
    }

    /// What an app saved, and when: None if nothing.
    pub fn account_app_data(&self, account: i64, app: &str) -> Result<Option<(String, i64)>> {
        Ok(self
            .db
            .query_row("SELECT data, changed FROM account_app_data WHERE account = ?1 AND app = ?2", params![account, app], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?)
    }

    /// Keeps what an app saved, unless a later copy is already kept: then
    /// that one comes back instead.
    pub fn save_account_app_data(&self, account: i64, app: &str, data: &str, changed: i64) -> Result<Option<(String, i64)>> {
        ensure!(valid_id(app), "that isn't an app");
        ensure!(data.len() <= MOST_DATA, "an app can keep up to 1 MB with your account");
        if let Some((kept, when)) = self.account_app_data(account, app)?
            && when >= changed
        {
            return Ok(Some((kept, when)));
        }
        let apps: i64 = self.db.query_row("SELECT COUNT(*) FROM account_app_data WHERE account = ?1 AND app != ?2", params![account, app], |r| r.get(0))?;
        ensure!((apps as usize) < MOST_APPS, "too many apps");
        self.db.execute(
            "INSERT INTO account_app_data (account, app, data, changed) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (account, app) DO UPDATE SET data = excluded.data, changed = excluded.changed",
            params![account, app, data, changed],
        )?;
        Ok(None)
    }
}

/// The order of the apps in My Apps, by id, and when it was arranged (in
/// milliseconds since 1970, by the computer that did it).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Order {
    pub apps: Vec<String>,
    pub changed: i64,
}

#[derive(Deserialize)]
struct Lines {
    apps: Vec<Line>,
    /// Wallets from 1.10.1 send their order too; earlier ones don't.
    #[serde(default)]
    order: Option<Order>,
}

async fn apps(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let account = app.signed_in(&headers)?;
    let lines = app.store().account_apps(account).map_err(refused)?;
    let order = app.store().account_app_order(account).map_err(refused)?;
    Ok(Json(json!({ "apps": lines, "order": order })).into_response())
}

async fn merge_apps(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<Lines>) -> Answer {
    let account = app.signed_in(&headers)?;
    let lines = app.store().merge_account_apps(account, &request.apps).map_err(refused)?;
    let order = match &request.order {
        Some(order) => Some(app.store().merge_account_app_order(account, order).map_err(refused)?),
        None => app.store().account_app_order(account).map_err(refused)?,
    };
    Ok(Json(json!({ "apps": lines, "order": order })).into_response())
}

/// Keys and values, all text: what `localStorage` holds.
#[derive(Deserialize)]
struct Saved {
    data: BTreeMap<String, String>,
    changed: i64,
}

async fn data(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>) -> Answer {
    let account = app.signed_in(&headers)?;
    let kept = app.store().account_app_data(account, &id).map_err(refused)?;
    Ok(Json(match kept {
        Some((data, changed)) => json!({ "data": serde_json::from_str::<serde_json::Value>(&data).unwrap_or_default(), "changed": changed }),
        None => json!({ "data": null, "changed": 0 }),
    })
    .into_response())
}

async fn save_data(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>, Json(request): Json<Saved>) -> Answer {
    let account = app.signed_in(&headers)?;
    let text = serde_json::to_string(&request.data).map_err(|e| refused(e.into()))?;
    let later = app.store().save_account_app_data(account, &id, &text, request.changed).map_err(refused)?;
    Ok(Json(match later {
        Some((data, changed)) => json!({ "kept": false, "data": serde_json::from_str::<serde_json::Value>(&data).unwrap_or_default(), "changed": changed }),
        None => json!({ "kept": true, "changed": request.changed }),
    })
    .into_response())
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/me/apps", get(apps).put(merge_apps))
        .route("/api/market/me/apps/{id}/data", put(save_data).get(data))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(store: &Store) -> i64 {
        store.db.execute("INSERT INTO accounts (name, handle, email, created) VALUES ('A', 'a', 'a@example.com', 0)", []).unwrap();
        store.db.last_insert_rowid()
    }

    #[test]
    fn the_later_change_wins_for_each_app_and_removing_drops_its_data() {
        let store = Store::in_memory().unwrap();
        let a = account(&store);
        let line = |id: &str, added, changed| Line { id: id.into(), added, changed };
        let merged = store.merge_account_apps(a, &[line("chess", true, 10), line("tarot", true, 10)]).unwrap();
        assert_eq!(merged.len(), 2);
        // Another computer removed chess earlier than it was added: still added.
        let merged = store.merge_account_apps(a, &[line("chess", false, 5)]).unwrap();
        assert!(merged.iter().find(|l| l.id == "chess").unwrap().added);
        // Saved data, then removed later: the data goes too.
        assert!(store.save_account_app_data(a, "chess", r#"{"k":"v"}"#, 20).unwrap().is_none());
        assert_eq!(store.account_app_data(a, "chess").unwrap().unwrap().1, 20);
        store.merge_account_apps(a, &[line("chess", false, 30)]).unwrap();
        assert!(store.account_app_data(a, "chess").unwrap().is_none());
        assert!(store.merge_account_apps(a, &[line("../x", true, 1)]).is_err());
    }

    #[test]
    fn the_later_order_wins() {
        let store = Store::in_memory().unwrap();
        let a = account(&store);
        assert!(store.account_app_order(a).unwrap().is_none());
        let order = |apps: &[&str], changed| Order { apps: apps.iter().map(|s| s.to_string()).collect(), changed };
        assert_eq!(store.merge_account_app_order(a, &order(&["tarot", "chess"], 10)).unwrap(), order(&["tarot", "chess"], 10));
        // An older arrangement from another computer: the newer one comes back.
        assert_eq!(store.merge_account_app_order(a, &order(&["chess", "tarot"], 5)).unwrap(), order(&["tarot", "chess"], 10));
        assert_eq!(store.merge_account_app_order(a, &order(&["chess", "tarot"], 20)).unwrap(), order(&["chess", "tarot"], 20));
        assert!(store.merge_account_app_order(a, &order(&["../x"], 30)).is_err());
    }

    #[test]
    fn an_older_copy_of_saved_data_does_not_replace_a_newer_one() {
        let store = Store::in_memory().unwrap();
        let a = account(&store);
        assert!(store.save_account_app_data(a, "tarot", r#"{"n":"2"}"#, 200).unwrap().is_none());
        let later = store.save_account_app_data(a, "tarot", r#"{"n":"1"}"#, 100).unwrap();
        assert_eq!(later, Some((r#"{"n":"2"}"#.to_string(), 200)));
        let big = "x".repeat(MOST_DATA + 1);
        assert!(store.save_account_app_data(a, "tarot", &big, 300).is_err());
    }
}
