//! Spotlight a post: Rays keep one of your own posts on top of People in
//! Community, for everyone, for an hour or a few. At most `MOST` posts are in
//! the spotlight across the network at once, and one per person, so the top
//! of the feed never turns into a wall of paid posts.
//!
//! It is paid with settled Rays only, never ORN: it is used up, not kept, so
//! there is nothing to give back. The free accounts (shop.rs `FREE`) pay
//! nothing but wait for a spot like everyone else.
//!
//! A post in the spotlight earns Rays the usual way, inside the daily cap
//! (rays.rs): the spotlight itself earns nothing.
//!
//! The spotlit posts come with People's first page, apart from its posts,
//! which keep them where they were: apps that know about spotlights show
//! them on top and leave them out below, older ones see the feed as before.
//! A post deleted, or an author suspended, leaves the spotlight at once and
//! frees the spot.

use std::sync::Arc;

use anyhow::{Result, bail};
use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::{App, Failure, refused};
use crate::rays::RAY;
use crate::store::{Store, now};

/// Whole Rays for an hour in the spotlight.
pub const PRICE: i64 = 100;
/// The hours one spotlight can be bought for.
pub const HOURS: [i64; 3] = [1, 2, 3];
/// Posts in the spotlight across the network at once.
pub const MOST: i64 = 3;
const HOUR: i64 = 3600;

/// Spotlights still running at `?1`: their post is up and their author isn't suspended.
const LIVE: &str = "FROM spotlights s JOIN posts p ON p.id = s.post
     WHERE s.ends > ?1 AND p.removed = 0 AND s.account NOT IN (SELECT account FROM suspended)";

/// A post's author, kind, parent, words, what it reposts, and whether it's up.
type Shape = (Option<i64>, String, Option<i64>, String, Option<i64>, bool);

impl Store {
    pub(crate) fn create_spotlight_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS spotlights (
                 id INTEGER PRIMARY KEY,
                 post INTEGER NOT NULL,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 hours INTEGER NOT NULL,
                 -- Whole Rays paid; 0 for the free accounts.
                 rays INTEGER NOT NULL,
                 starts INTEGER NOT NULL,
                 ends INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS spotlights_by_end ON spotlights(ends);
             CREATE INDEX IF NOT EXISTS spotlights_by_account ON spotlights(account, ends);",
        )?;
        Ok(())
    }

    /// How many spotlights are running at `at`.
    fn spotlights_live(&self, at: u64) -> Result<i64> {
        Ok(self.db.query_row(&format!("SELECT COUNT(*) {LIVE}"), [at as i64], |r| r.get(0))?)
    }

    /// `account`'s spotlight running at `at`: its post and when it ends.
    fn spotlight_mine(&self, account: i64, at: u64) -> Result<Option<(i64, i64)>> {
        Ok(self
            .db
            .query_row(
                &format!("SELECT s.post, s.ends {LIVE} AND s.account = ?2 ORDER BY s.ends DESC LIMIT 1"),
                params![at as i64, account],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    /// Spotlighting as `account` sees it at `at`: the price, the spots open
    /// and when the next one frees if none are, their own running one, and
    /// the Rays they can spend.
    pub fn spotlight_status(&self, account: i64, at: u64) -> Result<Value> {
        let free = self.shop_free(account)?;
        let reason = if free { None } else { self.rays_why_not(account)? };
        let live = self.spotlights_live(at)?;
        let next_free: Option<i64> = if live >= MOST {
            self.db.query_row(&format!("SELECT MIN(s.ends) {LIVE}"), [at as i64], |r| r.get(0))?
        } else {
            None
        };
        let mine = self.spotlight_mine(account, at)?.map(|(post, ends)| json!({ "post": post, "ends": ends }));
        Ok(json!({
            "price": PRICE,
            "hours": HOURS,
            "max": MOST,
            "live": live,
            "next_free": next_free,
            "mine": mine,
            "balance": self.shop_balance(account)? as f64 / RAY as f64,
            "free": free,
            "eligible": reason.is_none(),
            "reason": reason,
        }))
    }

    /// Puts `account`'s post `post` in the spotlight for `hours` from `at`,
    /// paid in settled Rays. Gives the status again.
    pub fn spotlight_buy(&self, account: i64, post: i64, hours: i64, at: u64) -> Result<Value> {
        if !HOURS.contains(&hours) {
            bail!("Pick 1 to 3 hours.");
        }
        let free = self.shop_free(account)?;
        if !free && let Some(reason) = self.rays_why_not(account)? {
            bail!("You can't shop right now: {reason}.");
        }
        let found: Option<Shape> = self
            .db
            .query_row(
                "SELECT author, kind, parent, body, repost, removed = 0 FROM posts WHERE id = ?1",
                [post],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .optional()?;
        let Some((author, kind, parent, body, repost, up)) = found else { bail!("That post isn't up any more.") };
        if !up {
            bail!("That post isn't up any more.");
        }
        if author != Some(account) || kind != "post" {
            bail!("Only your own posts can be in the spotlight.");
        }
        if parent.is_some() || (body.is_empty() && repost.is_some()) {
            bail!("Replies and reposts can't be in the spotlight.");
        }
        if self.spotlight_mine(account, at)?.is_some() {
            bail!("You already have a post in the spotlight.");
        }
        if self.spotlights_live(at)? >= MOST {
            bail!("All 3 spotlights are taken right now.");
        }
        let price = if free { 0 } else { PRICE * hours };
        if price > 0 {
            let balance = self.shop_balance(account)?;
            if balance < price * RAY {
                bail!("You need {} more settled Rays for this.", (price * RAY - balance.max(0) + RAY - 1) / RAY);
            }
        }
        let tx = self.db.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO spotlights (post, account, hours, rays, starts, ends) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![post, account, hours, price, at as i64, at as i64 + hours * HOUR],
        )?;
        if price > 0 {
            tx.execute(
                "INSERT INTO rays_balances (account, carry, total) VALUES (?1, ?2, 0)
                 ON CONFLICT(account) DO UPDATE SET carry = carry + ?2",
                params![account, -price * RAY],
            )?;
        }
        tx.commit()?;
        self.spotlight_status(account, at)
    }

    /// The posts in the spotlight at `at`, newest first, as `viewer` sees
    /// them (one they blocked, or who blocked them, isn't there). Each
    /// carries `spotlight`: when it started and ends.
    pub fn spotlit(&self, viewer: Option<i64>, at: u64) -> Result<Vec<Value>> {
        let mut query = self.db.prepare(&format!("SELECT s.post, s.starts, s.ends {LIVE} ORDER BY s.starts DESC, s.id DESC LIMIT {MOST}"))?;
        let running: Vec<(i64, i64, i64)> = query
            .query_map([at as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut posts = Vec::new();
        for (post, starts, ends) in running {
            if let Some(mut shown) = self.one_post(viewer, post)? {
                shown["spotlight"] = json!({ "starts": starts, "ends": ends });
                posts.push(shown);
            }
        }
        Ok(posts)
    }

    /// `account`'s spotlights, newest first, for their Rays history.
    pub(crate) fn spotlight_activity(&self, account: i64) -> Result<Vec<Value>> {
        let mut query = self.db.prepare_cached("SELECT id, post, hours, rays, starts FROM spotlights WHERE account = ?1 ORDER BY id DESC LIMIT 40")?;
        let rows = query.query_map([account], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "post": r.get::<_, i64>(1)?,
                "hours": r.get::<_, i64>(2)?,
                "rays": r.get::<_, i64>(3)?,
                "at": r.get::<_, i64>(4)?,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

pub(crate) async fn status(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let id = app.signed_in(&headers)?;
    let status = app.store().spotlight_status(id, now())?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(status)).into_response())
}

#[derive(Deserialize)]
pub(crate) struct Buy {
    post: i64,
    hours: i64,
}

pub(crate) async fn buy(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<Buy>) -> Result<Response, Failure> {
    let id = app.signed_in(&headers)?;
    let status = app.store().spotlight_buy(id, request.post, request.hours, now()).map_err(refused)?;
    Ok(Json(status).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: u64 = 1_800_000_000;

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

    fn give(store: &Store, account: i64, rays: i64) {
        store
            .db
            .execute(
                "INSERT INTO rays_balances (account, carry, total) VALUES (?1, ?2, ?2)
                 ON CONFLICT(account) DO UPDATE SET carry = carry + ?2, total = total + ?2",
                params![account, rays * RAY],
            )
            .unwrap();
    }

    fn people_first_page(store: &Store, viewer: i64, at: u64) -> Vec<i64> {
        store.spotlit(Some(viewer), at).unwrap().iter().map(|p| p["id"].as_i64().unwrap()).collect()
    }

    #[test]
    fn an_hour_costs_100_settled_rays_and_puts_the_post_on_top() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        let post = store.add_post(maya, "Six rigs, one closet", None).unwrap();
        // Posting earned her a Ray already.
        give(&store, maya, 249);
        assert_eq!(store.spotlight_status(maya, AT).unwrap()["balance"].as_f64(), Some(250.0));
        let short = store.spotlight_buy(maya, post, 3, AT).unwrap_err().to_string();
        assert_eq!(short, "You need 50 more settled Rays for this.");
        let status = store.spotlight_buy(maya, post, 2, AT).unwrap();
        assert_eq!(status["balance"].as_f64(), Some(50.0));
        assert_eq!(status["mine"]["post"], post);
        assert_eq!(status["mine"]["ends"], AT as i64 + 2 * HOUR);
        assert_eq!(status["live"], 1);
        // Everyone sees it on top, with when it ends.
        let shown = store.spotlit(Some(sam), AT + 60).unwrap();
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0]["id"], post);
        assert_eq!(shown[0]["spotlight"]["ends"], AT as i64 + 2 * HOUR);
        assert_eq!(shown[0]["author"]["name"], "maya");
        // Until it ends.
        assert!(people_first_page(&store, sam, AT + 2 * HOUR as u64).is_empty());
        assert_eq!(store.spotlight_status(maya, AT + 2 * HOUR as u64).unwrap()["mine"], Value::Null);
        // In the Rays history.
        let history = store.rays_status(maya, AT + 60, true).unwrap();
        assert_eq!(history["spotlights"][0]["rays"], 200);
        assert_eq!(history["spotlights"][0]["hours"], 2);
    }

    #[test]
    fn three_at_a_time_and_one_each() {
        let store = Store::in_memory().unwrap();
        let names = ["ana", "ben", "cyd", "dee"];
        let ids: Vec<i64> = names.iter().map(|n| signed_up(&store, n)).collect();
        let posts: Vec<i64> = ids.iter().map(|&id| store.add_post(id, "gm Orien", None).unwrap()).collect();
        for &id in &ids {
            give(&store, id, 1000);
        }
        let second = store.add_post(ids[0], "another one", None).unwrap();
        let had: Vec<Option<f64>> = ids.iter().map(|&id| store.spotlight_status(id, AT).unwrap()["balance"].as_f64()).collect();
        store.spotlight_buy(ids[0], posts[0], 1, AT).unwrap();
        assert_eq!(store.spotlight_buy(ids[0], second, 1, AT + 5).unwrap_err().to_string(), "You already have a post in the spotlight.");
        store.spotlight_buy(ids[1], posts[1], 3, AT + 10).unwrap();
        store.spotlight_buy(ids[2], posts[2], 2, AT + 20).unwrap();
        assert_eq!(store.spotlight_buy(ids[3], posts[3], 1, AT + 30).unwrap_err().to_string(), "All 3 spotlights are taken right now.");
        // Newest first, and the next spot frees when the first one ends.
        assert_eq!(people_first_page(&store, ids[3], AT + 30), vec![posts[2], posts[1], posts[0]]);
        let status = store.spotlight_status(ids[3], AT + 30).unwrap();
        assert_eq!(status["live"], 3);
        assert_eq!(status["next_free"], AT as i64 + HOUR);
        // Nothing was taken for the refused ones.
        assert_eq!(store.spotlight_status(ids[3], AT + 30).unwrap()["balance"].as_f64(), had[3]);
        assert_eq!(store.spotlight_status(ids[0], AT + 30).unwrap()["balance"].as_f64(), had[0].map(|b| b - 100.0));
        // An hour on, a spot is open again, and Ana can spotlight another post.
        store.spotlight_buy(ids[3], posts[3], 1, AT + HOUR as u64).unwrap();
        // Dee's hour ends first now.
        assert_eq!(store.spotlight_status(ids[0], AT + HOUR as u64).unwrap()["next_free"], AT as i64 + 2 * HOUR);
    }

    #[test]
    fn a_deleted_post_frees_its_spot() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let post = store.add_post(maya, "hello", None).unwrap();
        give(&store, maya, 100);
        store.spotlight_buy(maya, post, 1, AT).unwrap();
        assert!(store.remove_own_post(maya, post).unwrap());
        assert_eq!(store.spotlight_status(maya, AT + 1).unwrap()["live"], 0);
        assert!(store.spotlit(None, AT + 1).unwrap().is_empty());
    }

    #[test]
    fn only_your_own_top_level_posts() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        give(&store, maya, 1000);
        let hers = store.add_post(maya, "mine", None).unwrap();
        let his = store.add_post(sam, "his", None).unwrap();
        let reply = store.add_post(maya, "a reply", Some(his)).unwrap();
        assert!(store.toggle_repost(maya, his).unwrap());
        let before = store.spotlight_status(maya, AT).unwrap()["balance"].as_f64();
        let repost: i64 = store.db.query_row("SELECT id FROM posts WHERE author = ?1 AND repost = ?2", params![maya, his], |r| r.get(0)).unwrap();
        let refusal = |post: i64, hours: i64| store.spotlight_buy(maya, post, hours, AT).unwrap_err().to_string();
        assert_eq!(refusal(his, 1), "Only your own posts can be in the spotlight.");
        assert_eq!(refusal(reply, 1), "Replies and reposts can't be in the spotlight.");
        assert_eq!(refusal(repost, 1), "Replies and reposts can't be in the spotlight.");
        assert_eq!(refusal(9999, 1), "That post isn't up any more.");
        assert_eq!(refusal(hers, 4), "Pick 1 to 3 hours.");
        assert_eq!(refusal(hers, 0), "Pick 1 to 3 hours.");
        assert_eq!(store.spotlight_status(maya, AT).unwrap()["balance"].as_f64(), before);
    }

    #[test]
    fn spending_needs_the_right_to_earn_rays_but_the_free_accounts_pay_nothing() {
        let store = Store::in_memory().unwrap();
        let cyph3r = signed_up(&store, "cyph3r");
        let lone = store.create_account("lone", "lone").unwrap().id;
        let post = store.add_post(cyph3r, "on the house", None).unwrap();
        let status = store.spotlight_status(lone, AT).unwrap();
        assert_eq!(status["eligible"], false);
        assert!(status["reason"].is_string());
        let before = store.spotlight_status(cyph3r, AT).unwrap()["balance"].as_f64();
        let status = store.spotlight_buy(cyph3r, post, 3, AT).unwrap();
        assert_eq!(status["free"], true);
        assert_eq!(status["balance"].as_f64(), before);
        assert_eq!(store.spotlight_activity(cyph3r).unwrap()[0]["rays"], 0);
    }

    #[test]
    fn a_block_hides_it_both_ways() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        let ana = signed_up(&store, "ana");
        let post = store.add_post(maya, "hello", None).unwrap();
        give(&store, maya, 100);
        store.spotlight_buy(maya, post, 1, AT).unwrap();
        store.block_account(sam, maya, true).unwrap();
        assert!(people_first_page(&store, sam, AT + 1).is_empty());
        assert_eq!(people_first_page(&store, ana, AT + 1), vec![post]);
    }
}
