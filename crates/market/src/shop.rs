//! The Rays shop: name colours, avatar frames, chat bubble skins and star
//! sign emblems, bought with Rays and worn for everyone to see.
//!
//! Everything bought is kept for good, and can be worn or taken off any
//! time. One item is worn in each slot. Anyone may buy an item for someone
//! else; the receiver can wear it or not. Rays never move between people:
//! only items do, and items can't be cashed out.
//!
//! A purchase takes settled Rays only (past the 3-day hold, see rays.rs),
//! so faked activity that gets deleted is dropped before it can buy
//! anything. Spent Rays are never paid in ORN.
//!
//! The server only knows item ids and prices. The apps hold the art, and
//! draw an id they don't know as nothing.
//!
//! A few accounts (see `FREE`) own every item without paying.

use std::sync::Arc;

use anyhow::{Result, bail, ensure};
use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::api::{App, Failure, refused};
use crate::rays::RAY;
use crate::store::{Store, now};

const DAY: u64 = 24 * 3600;

/// Purchases, gifts included, one account may make in a UTC day.
pub const BUYS_A_DAY: i64 = 20;
/// Gifts one account may send in a UTC day.
pub const GIFTS_A_DAY: i64 = 5;

/// The accounts, by name, that own everything in the shop for free. They
/// are written down by id the first time the shop starts, so a later
/// rename can't hand the privilege to someone else.
pub const FREE: [&str; 2] = ["cyph3r", "spaceface"];

/// Where an item is worn.
pub const SLOTS: [&str; 4] = ["name", "frame", "bubble", "emblem"];

pub struct Item {
    pub id: &'static str,
    pub slot: &'static str,
    /// In whole Rays.
    pub price: i64,
}

const fn item(id: &'static str, slot: &'static str, price: i64) -> Item {
    Item { id, slot, price }
}

/// Everything on sale, in the order the shop shows it.
pub const ITEMS: &[Item] = &[
    // Name colours: solid, gradient, shimmering.
    item("name-ember", "name", 60),
    item("name-sunrise", "name", 60),
    item("name-mint", "name", 60),
    item("name-lagoon", "name", 60),
    item("name-sky", "name", 60),
    item("name-iris", "name", 60),
    item("name-orchid", "name", 60),
    item("name-rose", "name", 60),
    item("name-coral", "name", 60),
    item("name-pearl", "name", 60),
    item("name-sage", "name", 60),
    item("name-sand", "name", 60),
    item("name-dawn", "name", 150),
    item("name-lagoon-glass", "name", 150),
    item("name-grove", "name", 150),
    item("name-dusk", "name", 150),
    item("name-solar", "name", 150),
    item("name-glacier", "name", 150),
    item("name-bloom", "name", 150),
    item("name-nebula", "name", 150),
    item("name-aurora", "name", 400),
    item("name-ember-shimmer", "name", 400),
    item("name-prism", "name", 400),
    // Avatar frames.
    item("frame-sunlight", "frame", 80),
    item("frame-mint", "frame", 80),
    item("frame-iris", "frame", 80),
    item("frame-rose", "frame", 80),
    item("frame-hexagon", "frame", 150),
    item("frame-notched", "frame", 150),
    item("frame-orbit", "frame", 250),
    item("frame-flare", "frame", 250),
    item("frame-eclipse", "frame", 400),
    item("frame-prism", "frame", 400),
    // Chat bubble skins.
    item("bubble-grove", "bubble", 100),
    item("bubble-lagoon", "bubble", 100),
    item("bubble-ember", "bubble", 100),
    item("bubble-iris", "bubble", 100),
    item("bubble-edge", "bubble", 200),
    item("bubble-halo", "bubble", 200),
    item("bubble-graph", "bubble", 200),
    item("bubble-lines", "bubble", 200),
    item("bubble-sweep", "bubble", 400),
    item("bubble-sunrise", "bubble", 400),
    // Star sign emblems, on profiles.
    item("sign-aries", "emblem", 100),
    item("sign-taurus", "emblem", 100),
    item("sign-gemini", "emblem", 100),
    item("sign-cancer", "emblem", 100),
    item("sign-leo", "emblem", 100),
    item("sign-virgo", "emblem", 100),
    item("sign-libra", "emblem", 100),
    item("sign-scorpio", "emblem", 100),
    item("sign-sagittarius", "emblem", 100),
    item("sign-capricorn", "emblem", 100),
    item("sign-aquarius", "emblem", 100),
    item("sign-pisces", "emblem", 100),
];

pub fn find(id: &str) -> Option<&'static Item> {
    ITEMS.iter().find(|item| item.id == id)
}

impl Store {
    pub(crate) fn create_shop_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS shop_owned (
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 item TEXT NOT NULL,
                 -- Who paid: the owner, or the friend who gave it.
                 giver INTEGER NOT NULL,
                 -- Whole Rays paid; 0 for the free accounts.
                 price INTEGER NOT NULL,
                 at INTEGER NOT NULL,
                 PRIMARY KEY (account, item)
             );
             CREATE INDEX IF NOT EXISTS shop_owned_by_giver ON shop_owned(giver, at);
             CREATE TABLE IF NOT EXISTS shop_worn (
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 slot TEXT NOT NULL,
                 item TEXT NOT NULL,
                 PRIMARY KEY (account, slot)
             );
             CREATE TABLE IF NOT EXISTS shop_free (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE
             );
             CREATE TABLE IF NOT EXISTS shop_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )?;
        self.shop_seed_free()
    }

    /// Writes down the free accounts by id, once, from their names now.
    /// Accounts made later (a fresh database) are picked up the next time
    /// the shop asks, until both are found.
    fn shop_seed_free(&self) -> Result<()> {
        let done: bool = self.db.query_row("SELECT EXISTS(SELECT 1 FROM shop_meta WHERE key = 'free_seeded')", [], |r| r.get(0))?;
        if done {
            return Ok(());
        }
        for name in FREE {
            self.db.execute(
                "INSERT OR IGNORE INTO shop_free (account) SELECT id FROM accounts WHERE lower(name) = lower(?1)",
                [name],
            )?;
        }
        let found: i64 = self.db.query_row("SELECT COUNT(*) FROM shop_free", [], |r| r.get(0))?;
        if found as usize >= FREE.len() {
            self.db.execute("INSERT OR IGNORE INTO shop_meta (key, value) VALUES ('free_seeded', '1')", [])?;
        }
        Ok(())
    }

    pub fn shop_free(&self, account: i64) -> Result<bool> {
        self.shop_seed_free()?;
        Ok(self.db.query_row("SELECT EXISTS(SELECT 1 FROM shop_free WHERE account = ?1)", [account], |r| r.get(0))?)
    }

    fn shop_owns(&self, account: i64, item: &str) -> Result<bool> {
        if self.shop_free(account)? {
            return Ok(true);
        }
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM shop_owned WHERE account = ?1 AND item = ?2)",
            params![account, item],
            |r| r.get(0),
        )?)
    }

    /// What `account` wears, for everyone to see: an object with a key per
    /// slot worn, or null when nothing is (or the account is suspended).
    pub fn look(&self, account: i64) -> Result<Value> {
        let mut query = self.db.prepare_cached(
            "SELECT slot, item FROM shop_worn WHERE account = ?1 AND account NOT IN (SELECT account FROM suspended)",
        )?;
        let worn: Map<String, Value> = query
            .query_map([account], |r| Ok((r.get::<_, String>(0)?, Value::String(r.get(1)?))))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(if worn.is_empty() { Value::Null } else { Value::Object(worn) })
    }

    /// Rays `account` can spend now: settled ones.
    fn shop_balance(&self, account: i64) -> Result<i64> {
        Ok(self
            .db
            .query_row("SELECT carry FROM rays_balances WHERE account = ?1", [account], |r| r.get(0))
            .optional()?
            .unwrap_or(0))
    }

    /// Rays of `account` still on hold, for the shop to say so.
    fn shop_on_hold(&self, account: i64) -> Result<i64> {
        Ok(self.db.query_row(
            "SELECT COALESCE(SUM(amount), 0) FROM rays_events WHERE account = ?1 AND status = 'pending'",
            [account],
            |r| r.get(0),
        )?)
    }

    /// The shop as `account` sees it.
    pub fn shop(&self, account: i64) -> Result<Value> {
        let free = self.shop_free(account)?;
        let mut owned = self.db.prepare("SELECT o.item, a.name FROM shop_owned o LEFT JOIN accounts a ON a.id = o.giver AND o.giver != o.account WHERE o.account = ?1")?;
        let owned: std::collections::HashMap<String, Option<String>> = owned
            .query_map([account], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let items: Vec<Value> = ITEMS
            .iter()
            .map(|item| {
                let mut shown = json!({ "id": item.id, "slot": item.slot, "price": item.price, "owned": free || owned.contains_key(item.id) });
                if let Some(Some(from)) = owned.get(item.id) {
                    shown["gift_from"] = json!(from);
                }
                shown
            })
            .collect();
        let balance = self.shop_balance(account)?;
        Ok(json!({
            "items": items,
            "worn": self.look(account)?,
            "balance": balance as f64 / RAY as f64,
            "on_hold": self.shop_on_hold(account)? as f64 / RAY as f64,
            "free": free,
            "eligible": self.rays_why_not(account)?.is_none(),
        }))
    }

    /// Buys `id` for `account`, or for `to` as a gift. Gives the shop again.
    pub fn shop_buy(&self, account: i64, id: &str, to: Option<i64>, at: u64) -> Result<Value> {
        let Some(item) = find(id) else { bail!("that item isn't in the shop") };
        if let Some(reason) = self.rays_why_not(account)? {
            bail!("You can't shop right now: {reason}.");
        }
        let owner = to.unwrap_or(account);
        if owner != account {
            ensure!(self.room_bot_id()? != Some(owner), "OrienBot doesn't take gifts");
            ensure!(!self.is_suspended(owner)?, "that account can't take gifts right now");
            ensure!(self.account(owner)?.is_some(), "there is nobody by that name");
            ensure!(!self.blocked_either(account, owner)?, "you can't send gifts to this person");
        }
        let have: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM shop_owned WHERE account = ?1 AND item = ?2) OR EXISTS(SELECT 1 FROM shop_free WHERE account = ?1)",
            params![owner, id],
            |r| r.get(0),
        )?;
        if have {
            bail!(if owner == account { "You already own this." } else { "They already own this." });
        }
        let since = (at / DAY * DAY) as i64;
        let bought: i64 = self.db.query_row("SELECT COUNT(*) FROM shop_owned WHERE giver = ?1 AND at >= ?2", params![account, since], |r| r.get(0))?;
        ensure!(bought < BUYS_A_DAY, "That's the most you can buy today. Try again tomorrow.");
        if owner != account {
            let gifts: i64 = self.db.query_row(
                "SELECT COUNT(*) FROM shop_owned WHERE giver = ?1 AND account != ?1 AND at >= ?2",
                params![account, since],
                |r| r.get(0),
            )?;
            ensure!(gifts < GIFTS_A_DAY, "That's the most gifts you can send today. Try again tomorrow.");
        }
        let free = self.shop_free(account)?;
        let price = if free { 0 } else { item.price };
        if price > 0 {
            let balance = self.shop_balance(account)?;
            ensure!(
                balance >= price * RAY,
                "You need {} more settled Rays for this. Rays settle 3 days after you earn them.",
                (price * RAY - balance.max(0) + RAY - 1) / RAY
            );
        }
        let tx = self.db.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO shop_owned (account, item, giver, price, at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![owner, id, account, price, at as i64],
        )?;
        if price > 0 {
            tx.execute(
                "INSERT INTO rays_balances (account, carry, total) VALUES (?1, ?2, 0)
                 ON CONFLICT(account) DO UPDATE SET carry = carry + ?2",
                params![account, -price * RAY],
            )?;
        }
        // Bought for yourself: worn at once.
        if owner == account {
            tx.execute(
                "INSERT INTO shop_worn (account, slot, item) VALUES (?1, ?2, ?3)
                 ON CONFLICT(account, slot) DO UPDATE SET item = ?3",
                params![account, item.slot, id],
            )?;
        }
        tx.commit()?;
        self.shop(account)
    }

    /// Wears `id` in `slot`, or with no id takes that slot off.
    pub fn shop_wear(&self, account: i64, slot: &str, id: Option<&str>) -> Result<Value> {
        ensure!(SLOTS.contains(&slot), "there is no {slot} slot");
        match id {
            Some(id) => {
                let Some(item) = find(id) else { bail!("that item isn't in the shop") };
                ensure!(item.slot == slot, "that doesn't go there");
                ensure!(self.shop_owns(account, id)?, "Buy it first.");
                self.db.execute(
                    "INSERT INTO shop_worn (account, slot, item) VALUES (?1, ?2, ?3)
                     ON CONFLICT(account, slot) DO UPDATE SET item = ?3",
                    params![account, slot, id],
                )?;
            }
            None => {
                self.db.execute("DELETE FROM shop_worn WHERE account = ?1 AND slot = ?2", params![account, slot])?;
            }
        }
        self.shop(account)
    }

    /// Takes everything off an account, from the dashboard.
    pub fn shop_strip(&self, account: i64) -> Result<()> {
        self.db.execute("DELETE FROM shop_worn WHERE account = ?1", [account])?;
        Ok(())
    }

    /// Purchases and gifts, for the Rays activity: what `account` bought,
    /// and what others gave it.
    pub(crate) fn shop_activity(&self, account: i64) -> Result<Vec<Value>> {
        let mut query = self.db.prepare(
            "SELECT o.rowid, o.item, o.price, o.at, o.account, o.giver, a.name, a.picture
             FROM shop_owned o LEFT JOIN accounts a ON a.id = CASE WHEN o.giver = ?1 THEN o.account ELSE o.giver END
             WHERE o.giver = ?1 OR o.account = ?1 ORDER BY o.at DESC LIMIT 40",
        )?;
        let rows = query.query_map([account], |r| {
            let owner: i64 = r.get(4)?;
            let giver: i64 = r.get(5)?;
            let other = json!({ "name": r.get::<_, Option<String>>(6)?, "picture": r.get::<_, Option<String>>(7)? });
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "item": r.get::<_, String>(1)?,
                "rays": if giver == account { r.get::<_, i64>(2)? } else { 0 },
                "at": r.get::<_, i64>(3)?,
                "to": if giver == account && owner != account { other.clone() } else { Value::Null },
                "from": if giver != account { other } else { Value::Null },
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// For the dashboard: what has sold and how many Rays it took.
    pub(crate) fn shop_board(&self) -> Result<Value> {
        let (sold, spent): (i64, i64) =
            self.db.query_row("SELECT COUNT(*), COALESCE(SUM(price), 0) FROM shop_owned", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut query = self.db.prepare("SELECT item, COUNT(*) AS n FROM shop_owned GROUP BY item ORDER BY n DESC LIMIT 10")?;
        let top: Vec<Value> = query
            .query_map([], |r| Ok(json!({ "item": r.get::<_, String>(0)?, "sold": r.get::<_, i64>(1)? })))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(json!({ "sold": sold, "spent": spent, "top": top }))
    }
}

pub(crate) async fn shop(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let id = app.signed_in(&headers)?;
    let shop = app.store().shop(id)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(shop)).into_response())
}

#[derive(Deserialize)]
pub(crate) struct Buy {
    item: String,
    /// A gift: the receiver's account.
    to: Option<i64>,
}

pub(crate) async fn buy(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<Buy>) -> Result<Response, Failure> {
    let id = app.signed_in(&headers)?;
    let shop = app.store().shop_buy(id, &request.item, request.to, now()).map_err(refused)?;
    Ok(Json(shop).into_response())
}

#[derive(Deserialize)]
pub(crate) struct Wear {
    slot: String,
    item: Option<String>,
}

pub(crate) async fn wear(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<Wear>) -> Result<Response, Failure> {
    let id = app.signed_in(&headers)?;
    let shop = app.store().shop_wear(id, &request.slot, request.item.as_deref()).map_err(refused)?;
    Ok(Json(shop).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn every_item_is_unique_and_in_a_slot() {
        let mut seen = std::collections::HashSet::new();
        for item in ITEMS {
            assert!(seen.insert(item.id), "{} twice", item.id);
            assert!(SLOTS.contains(&item.slot));
            assert!(item.price > 0);
        }
        assert_eq!(ITEMS.iter().filter(|i| i.slot == "emblem").count(), 12);
    }

    #[test]
    fn buying_takes_rays_wears_it_and_shows_on_the_face() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        assert!(store.shop_buy(maya, "frame-eclipse", None, now()).unwrap_err().to_string().contains("more settled Rays"));
        give(&store, maya, 420);
        let shop = store.shop_buy(maya, "frame-eclipse", None, now()).unwrap();
        assert_eq!(shop["balance"], 20.0);
        assert_eq!(shop["worn"]["frame"], "frame-eclipse");
        assert_eq!(store.look(maya).unwrap(), json!({ "frame": "frame-eclipse" }));
        assert!(store.shop_buy(maya, "frame-eclipse", None, now()).unwrap_err().to_string().contains("already own"));
        // Off and on again, for free.
        store.shop_wear(maya, "frame", None).unwrap();
        assert_eq!(store.look(maya).unwrap(), Value::Null);
        store.shop_wear(maya, "frame", Some("frame-eclipse")).unwrap();
        assert!(store.shop_wear(maya, "frame", Some("frame-prism")).is_err(), "not owned");
        assert!(store.shop_wear(maya, "name", Some("frame-eclipse")).is_err(), "wrong slot");
    }

    #[test]
    fn rays_on_hold_cant_buy_until_they_settle() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let at = now();
        store
            .db
            .execute(
                "INSERT INTO rays_events (account, giver, kind, target, amount, day, week, at, status) VALUES (?1, ?1, 'streak', 1, 6000, 1, 1, ?2, 'pending')",
                params![maya, at as i64],
            )
            .unwrap();
        assert_eq!(store.shop(maya).unwrap()["on_hold"], 60.0);
        assert!(store.shop_buy(maya, "name-ember", None, at).unwrap_err().to_string().contains("60 more settled Rays"));
        store.rays_settle(at + crate::rays::HOLD).unwrap();
        store.shop_buy(maya, "name-ember", None, at).unwrap();
        assert_eq!(store.shop(maya).unwrap()["balance"], 0.0);
    }

    #[test]
    fn gifts_are_paid_by_the_giver_and_limited() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        give(&store, maya, 2000);
        store.shop_buy(maya, "sign-leo", Some(sam), now()).unwrap();
        let shop = store.shop(sam).unwrap();
        let leo = shop["items"].as_array().unwrap().iter().find(|i| i["id"] == "sign-leo").unwrap().clone();
        assert_eq!(leo["owned"], true);
        assert_eq!(leo["gift_from"], "maya");
        assert_eq!(shop["worn"], Value::Null, "a gift isn't put on for them");
        assert_eq!(store.shop(maya).unwrap()["balance"], 1900.0);
        for sign in ["sign-aries", "sign-taurus", "sign-gemini", "sign-cancer"] {
            store.shop_buy(maya, sign, Some(sam), now()).unwrap();
        }
        assert!(store.shop_buy(maya, "sign-virgo", Some(sam), now()).unwrap_err().to_string().contains("most gifts"));
        assert!(store.shop_buy(maya, "sign-leo", Some(sam), now()).is_err(), "they own it");
    }

    #[test]
    fn the_free_accounts_own_everything_and_pay_nothing() {
        let store = Store::in_memory().unwrap();
        let cypher = signed_up(&store, "cyph3r");
        let face = signed_up(&store, "spaceface");
        let maya = signed_up(&store, "maya");
        assert!(store.shop_free(cypher).unwrap() && store.shop_free(face).unwrap());
        assert!(!store.shop_free(maya).unwrap());
        assert!(store.shop(cypher).unwrap()["items"].as_array().unwrap().iter().all(|i| i["owned"] == true));
        store.shop_wear(cypher, "bubble", Some("bubble-sweep")).unwrap();
        assert_eq!(store.look(cypher).unwrap()["bubble"], "bubble-sweep");
        // A gift from them costs nothing either.
        store.shop_buy(cypher, "frame-prism", Some(maya), now()).unwrap();
        assert_eq!(store.shop(cypher).unwrap()["balance"], 0.0);
        // Renaming later doesn't move the privilege.
        store.db.execute("UPDATE accounts SET name = 'cyph3r-old' WHERE id = ?1", [cypher]).unwrap();
        store.db.execute("UPDATE accounts SET name = 'cyph3r' WHERE id = ?1", [maya]).unwrap();
        assert!(store.shop_free(cypher).unwrap() && !store.shop_free(maya).unwrap());
    }
}
