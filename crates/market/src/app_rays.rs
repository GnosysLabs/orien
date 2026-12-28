//! Rays paid in mini apps: an app in Discover asks for Rays, the person
//! says yes in Orien Wallet's own prompt, and the Rays go to the app's
//! developer (the Orien Network account that owns the app), all of them.
//!
//! - A payment is whole Rays, 1 to `MOST`, and one account pays at most
//!   `MOST_A_DAY` in a UTC day. It is final: there is no paying back here.
//! - Rays only move. What the payer loses the developer gets, in one
//!   transaction, so none are ever made. The accounts that get everything
//!   in the shop for free pay real Rays here, because someone receives them.
//! - What a developer is paid can be spent at once. It isn't Rays earned:
//!   it counts toward no cap, streak or weekly top, nor their total.
//! - A payment that moves nothing is a test, and its receipt says so: the
//!   developer paying in their own app, or anyone in an app that isn't on
//!   Orien Network yet (loaded in Developer Mode). Nobody but its developer
//!   can make a test payment for an app people can add, so a server that
//!   forgets to look at `test` isn't open to everyone.
//! - The wallet names each yes with a random `key`. Sent again after a lost
//!   answer, the same key gives the first receipt and pays nothing more.
//!
//! The app's server looks the payment up by its id (`GET
//! /api/market/apps/{id}/rays/{payment}`), checks the Rays and the order,
//! and serves it once. The id is random, so nobody finds a receipt they
//! weren't given. A receipt never says who paid, on purpose, and the
//! developer's Rays activity doesn't either: an app learns who someone is
//! only by asking them to sign in.

use std::sync::Arc;

use anyhow::{Result, bail, ensure};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, header};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::{Answer, App, Failure, refused};
use crate::rays::RAY;
use crate::store::{Store, now, random};

const DAY: u64 = 24 * 3600;
/// The most whole Rays one payment takes.
pub const MOST: i64 = 1_000;
/// The most whole Rays one account pays in apps in a UTC day.
pub const MOST_A_DAY: i64 = 2_000;
/// Test payments one account may make in a UTC day: each is kept.
pub const TESTS_A_DAY: i64 = 200;
/// The longest item or order an app may name.
pub const MOST_TEXT: usize = 120;
/// The payments one look gives the person who made them.
const MOST_SHOWN: i64 = 100;
/// Payments sent, and payments got, in the Rays activity.
const LISTED: i64 = 40;

/// A payment as its payer, the app and its server see it: not who paid.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Receipt {
    pub id: String,
    pub app: String,
    /// Whole Rays.
    pub rays: i64,
    /// What it was for, in the app's words.
    pub item: String,
    /// The app's own id for what was bought.
    pub order: String,
    /// Nothing moved.
    pub test: bool,
    /// Seconds since 1970.
    pub at: u64,
}

/// A payment the person said yes to, as the wallet posts it.
#[derive(Deserialize, Debug, Clone)]
pub struct Payment {
    pub rays: i64,
    #[serde(default)]
    pub item: String,
    #[serde(default)]
    pub order: String,
    /// Random, one for each yes (16 to 64 hex digits).
    pub key: String,
    /// What the person was told: a payment, or a test that moves nothing.
    #[serde(default)]
    pub test: bool,
}

/// Where Rays paid in an app would go.
struct Payee {
    /// The app's name, once a version was ever published.
    name: Option<String>,
    /// Its developer, while that account is there.
    developer: Option<Developer>,
    test: bool,
    /// Why nobody can pay in it now.
    refusal: Option<&'static str>,
}

struct Developer {
    id: i64,
    name: String,
    picture: Option<String>,
}

fn valid_app(id: &str) -> bool {
    (3..=40).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
        && !id.ends_with('-')
}

fn valid_text(text: &str) -> bool {
    text.chars().count() <= MOST_TEXT && !text.chars().any(char::is_control)
}

fn day_start(at: u64) -> i64 {
    (at / DAY * DAY) as i64
}

const RECEIPT: &str = "SELECT id, app, rays, item, order_ref, test, at FROM app_rays";

fn receipt(r: &rusqlite::Row) -> rusqlite::Result<Receipt> {
    Ok(Receipt {
        id: r.get(0)?,
        app: r.get(1)?,
        rays: r.get(2)?,
        item: r.get(3)?,
        order: r.get(4)?,
        test: r.get(5)?,
        at: r.get::<_, i64>(6)? as u64,
    })
}

impl Store {
    pub(crate) fn create_app_rays_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS app_rays (
                 -- Random, so a receipt is found only by who was given it.
                 id TEXT PRIMARY KEY,
                 app TEXT NOT NULL,
                 -- Who paid and who was paid, while those accounts are
                 -- there: a receipt outlives both. A test in an app nobody
                 -- owns yet has no developer.
                 payer INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
                 developer INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
                 -- Whole Rays, all the developer's.
                 rays INTEGER NOT NULL CHECK (rays > 0),
                 item TEXT NOT NULL,
                 order_ref TEXT NOT NULL,
                 key TEXT NOT NULL,
                 -- 1 when nothing moved.
                 test INTEGER NOT NULL,
                 at INTEGER NOT NULL,
                 UNIQUE (payer, key)
             );
             CREATE INDEX IF NOT EXISTS app_rays_by_payer ON app_rays(payer, at);
             CREATE INDEX IF NOT EXISTS app_rays_by_developer ON app_rays(developer, at);
             CREATE INDEX IF NOT EXISTS app_rays_by_app ON app_rays(app, at);",
        )?;
        Ok(())
    }

    /// Who Rays paid by `payer` in `app` go to, and whether they can.
    fn app_payee(&self, app: &str, payer: i64) -> Result<Payee> {
        ensure!(valid_app(app), "no such app");
        let listed: Option<(Option<String>, bool)> = self
            .db
            .query_row("SELECT json_extract(manifest, '$.name'), live FROM mini_apps WHERE id = ?1", [app], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let (name, live) = listed.unwrap_or((None, false));
        // Account ids are used again once the newest account is deleted: an
        // account made after the app got its owner isn't that owner.
        let owner: Option<Option<Developer>> = self
            .db
            .query_row(
                "SELECT a.id, a.name, a.picture FROM app_owners o
                 LEFT JOIN accounts a ON a.id = o.account AND (o.created <= 0 OR a.created <= o.created)
                 WHERE o.app = ?1",
                [app],
                |r| {
                    let Some(id) = r.get::<_, Option<i64>>(0)? else { return Ok(None) };
                    Ok(Some(Developer { id, name: r.get(1)?, picture: r.get(2)? }))
                },
            )
            .optional()?;
        let owned = owner.is_some();
        let developer = owner.flatten();
        let test = if owned { developer.as_ref().is_some_and(|d| d.id == payer) } else { !live };
        let refusal = if test {
            None
        } else if !owned {
            Some("This app can't take Rays yet.")
        } else if !live {
            Some("This app isn't in Discover right now.")
        } else {
            match &developer {
                Some(d) if !self.is_suspended(d.id)? && !self.broadly_banned(d.id)? => None,
                _ => Some("This app can't take Rays right now."),
            }
        };
        Ok(Payee { name, developer, test, refusal })
    }

    /// Why `payer` can't pay in this app at all, whatever the amount.
    fn app_rays_refusal(&self, payee: &Payee, payer: i64, at: u64) -> Result<Option<String>> {
        if let Some(refusal) = payee.refusal {
            return Ok(Some(refusal.into()));
        }
        if payee.test {
            let made: i64 = self.db.query_row(
                "SELECT COUNT(*) FROM app_rays WHERE payer = ?1 AND test = 1 AND at >= ?2",
                params![payer, day_start(at)],
                |r| r.get(0),
            )?;
            return Ok((made >= TESTS_A_DAY).then(|| "That's the most test payments for today. Try again tomorrow.".into()));
        }
        if let Some(reason) = self.rays_why_not(payer)? {
            return Ok(Some(format!("You can't pay with Rays right now: {reason}.")));
        }
        if self.app_rays_left(payer, at)? == 0 {
            return Ok(Some("That's the most Rays you can pay in apps today. Try again tomorrow.".into()));
        }
        Ok(None)
    }

    /// Whole Rays `payer` may still pay in apps today.
    fn app_rays_left(&self, payer: i64, at: u64) -> Result<i64> {
        let paid: i64 = self.db.query_row(
            "SELECT COALESCE(SUM(rays), 0) FROM app_rays WHERE payer = ?1 AND test = 0 AND at >= ?2",
            params![payer, day_start(at)],
            |r| r.get(0),
        )?;
        Ok((MOST_A_DAY - paid).max(0))
    }

    /// What the wallet shows before it asks: who gets the Rays, what the
    /// person has, why they can't pay if they can't, and what they paid in
    /// this app before.
    pub fn app_rays(&self, app: &str, payer: i64, at: u64) -> Result<Value> {
        let payee = self.app_payee(app, payer)?;
        let mut paid = self.db.prepare_cached(&format!("{RECEIPT} WHERE payer = ?1 AND app = ?2 ORDER BY at DESC, rowid DESC LIMIT ?3"))?;
        let paid: Vec<Receipt> = paid.query_map(params![payer, app, MOST_SHOWN], receipt)?.collect::<rusqlite::Result<_>>()?;
        Ok(json!({
            "app": { "id": app, "name": payee.name },
            "developer": payee.developer.as_ref().map(|d| json!({
                "name": d.name,
                "picture": d.picture.as_ref().map(|p| format!("/api/market/images/{p}")),
            })),
            "balance": self.shop_balance(payer)? as f64 / RAY as f64,
            "test": payee.test,
            "reason": self.app_rays_refusal(&payee, payer, at)?,
            "most": MOST,
            "left_today": self.app_rays_left(payer, at)?,
            "payments": paid,
        }))
    }

    /// Pays `asked.rays` from `payer` to the developer of `app`, once for
    /// each key: the same one again gives the first receipt.
    pub fn app_rays_pay(&self, app: &str, payer: i64, asked: &Payment, at: u64) -> Result<Receipt> {
        ensure!((16..=64).contains(&asked.key.len()) && asked.key.bytes().all(|b| b.is_ascii_hexdigit()), "a payment's key is 16 to 64 hex digits");
        // Paid already, its answer lost on the way: whatever has changed since.
        let kept = self.db.query_row(&format!("{RECEIPT} WHERE payer = ?1 AND key = ?2"), params![payer, asked.key], receipt).optional()?;
        if let Some(kept) = kept {
            ensure!(
                kept.app == app && kept.rays == asked.rays && kept.item == asked.item && kept.order == asked.order && kept.test == asked.test,
                "That payment was already used for something else."
            );
            return Ok(kept);
        }
        let payee = self.app_payee(app, payer)?;
        ensure!((1..=MOST).contains(&asked.rays), "A payment is 1 to {MOST} whole Rays.");
        ensure!(valid_text(&asked.item), "What it's for is up to {MOST_TEXT} characters, on one line.");
        ensure!(valid_text(&asked.order), "An order is up to {MOST_TEXT} characters, on one line.");
        if let Some(refusal) = self.app_rays_refusal(&payee, payer, at)? {
            bail!(refusal);
        }
        // Told it was a test and it isn't one any more, or the other way round.
        ensure!(asked.test == payee.test, "Something changed. Try again.");
        let cost = asked.rays * RAY;
        if !payee.test {
            let left = self.app_rays_left(payer, at)?;
            ensure!(asked.rays <= left, "You can pay {left} more Rays in apps today.");
            let balance = self.shop_balance(payer)?;
            ensure!(balance >= cost, "You need {} more Rays for this.", (cost - balance.max(0) + RAY - 1) / RAY);
        }
        let developer = payee.developer.map(|d| d.id);
        let made = Receipt {
            id: hex::encode(random::<16>()?),
            app: app.into(),
            rays: asked.rays,
            item: asked.item.clone(),
            order: asked.order.clone(),
            test: payee.test,
            at,
        };
        let tx = self.db.unchecked_transaction()?;
        if !made.test {
            let Some(developer) = developer.filter(|d| *d != payer) else { bail!("This app can't take Rays right now.") };
            // Taken only when all of it is there.
            let taken = tx.execute("UPDATE rays_balances SET carry = carry - ?2 WHERE account = ?1 AND carry >= ?2", params![payer, cost])?;
            ensure!(taken == 1, "You need more Rays for this.");
            // Paid, not earned: `total` stays what they earned.
            tx.execute(
                "INSERT INTO rays_balances (account, carry, total) VALUES (?1, ?2, 0)
                 ON CONFLICT(account) DO UPDATE SET carry = carry + ?2",
                params![developer, cost],
            )?;
        }
        tx.execute(
            "INSERT INTO app_rays (id, app, payer, developer, rays, item, order_ref, key, test, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![made.id, made.app, payer, developer, made.rays, made.item, made.order, asked.key, made.test, at as i64],
        )?;
        tx.commit()?;
        Ok(made)
    }

    /// A payment's receipt, if it was made in this app.
    pub fn app_rays_receipt(&self, app: &str, id: &str) -> Result<Option<Receipt>> {
        Ok(self.db.query_row(&format!("{RECEIPT} WHERE id = ?1 AND app = ?2"), params![id, app], receipt).optional()?)
    }

    /// Rays `account` paid in apps and got from its own, newest first, for
    /// the Rays status. Tests moved nothing, so they aren't here.
    pub(crate) fn app_rays_activity(&self, account: i64) -> Result<Vec<Value>> {
        let mut rows: Vec<(i64, Value)> = Vec::new();
        for (side, got) in [("payer", false), ("developer", true)] {
            let mut query = self.db.prepare_cached(&format!(
                "SELECT p.id, p.app, COALESCE(json_extract(m.manifest, '$.name'), p.app), p.item, p.rays, p.at
                 FROM app_rays p LEFT JOIN mini_apps m ON m.id = p.app
                 WHERE p.{side} = ?1 AND p.test = 0 ORDER BY p.at DESC, p.rowid DESC LIMIT ?2"
            ))?;
            let found = query.query_map(params![account, LISTED], |r| {
                let at: i64 = r.get(5)?;
                Ok((
                    at,
                    json!({
                        "id": r.get::<_, String>(0)?,
                        "app": r.get::<_, String>(1)?,
                        "name": r.get::<_, String>(2)?,
                        "item": r.get::<_, String>(3)?,
                        "rays": r.get::<_, i64>(4)?,
                        "got": got,
                        "at": at,
                    }),
                ))
            })?;
            for row in found {
                rows.push(row?);
            }
        }
        // Stable, so two in the same second keep their order.
        rows.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        Ok(rows.into_iter().map(|(_, row)| row).collect())
    }

    /// Rays paid in apps this week and ever, and the apps paid most, for the
    /// dashboard.
    pub(crate) fn app_rays_board(&self, at: u64) -> Result<Value> {
        let since = crate::rays::week_start(crate::rays::week_of(at)) as i64;
        let sums = |since: i64| -> Result<Value> {
            Ok(self.db.query_row(
                "SELECT COUNT(*), COUNT(DISTINCT payer), COALESCE(SUM(rays), 0) FROM app_rays WHERE test = 0 AND at >= ?1",
                [since],
                |r| Ok(json!({ "count": r.get::<_, i64>(0)?, "people": r.get::<_, i64>(1)?, "rays": r.get::<_, i64>(2)? })),
            )?)
        };
        let mut top = self.db.prepare(
            "SELECT p.app, COALESCE(json_extract(m.manifest, '$.name'), p.app), COUNT(*), SUM(p.rays) AS paid, SUM(CASE WHEN p.at >= ?1 THEN p.rays ELSE 0 END)
             FROM app_rays p LEFT JOIN mini_apps m ON m.id = p.app WHERE p.test = 0 GROUP BY p.app ORDER BY paid DESC, p.app LIMIT 20",
        )?;
        let top: Vec<Value> = top
            .query_map([since], |r| {
                Ok(json!({ "app": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "count": r.get::<_, i64>(2)?, "rays": r.get::<_, i64>(3)?, "week": r.get::<_, i64>(4)? }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(json!({ "week": sums(since)?, "all": sums(0)?, "top": top }))
    }
}

async fn look(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>) -> Answer {
    let account = app.signed_in(&headers)?;
    let seen = app.store().app_rays(&id, account, now()).map_err(refused)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(seen)).into_response())
}

async fn pay(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>, Json(asked): Json<Payment>) -> Answer {
    let account = app.signed_in(&headers)?;
    let paid = app.store().app_rays_pay(&id, account, &asked, now()).map_err(refused)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(paid)).into_response())
}

/// For the app's server, which has only the id its app was given.
async fn verify(State(app): State<Arc<App>>, Path((id, payment)): Path<(String, String)>) -> Answer {
    let found = app.store().app_rays_receipt(&id, &payment)?.ok_or(Failure::NotFound)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(found)).into_response())
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/me/apps/{id}/rays", get(look).post(pay))
        .route("/api/market/apps/{id}/rays/{payment}", get(verify))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 00:00 UTC on some day, and an hour into it.
    const MIDNIGHT: u64 = 1_800_000_000 / DAY * DAY;
    const AT: u64 = MIDNIGHT + 3600;

    fn signed_up(store: &Store, name: &str) -> i64 {
        let id = store.create_account(name, name).unwrap().id;
        let wallet = format!("{:0>64}", hex::encode(name));
        store
            .db
            .execute("INSERT INTO verified_wallets (account, address, amount, epoch, created, proven) VALUES (?1, ?2, 1, 1, 1, 1)", params![id, wallet])
            .unwrap();
        store.note_referral_wallet(id, &wallet, 1).unwrap();
        id
    }

    /// Hundredths, so a part of a Ray can be left over.
    fn set(store: &Store, account: i64, hundredths: i64) {
        store
            .db
            .execute("INSERT INTO rays_balances (account, carry, total) VALUES (?1, ?2, ?2) ON CONFLICT(account) DO UPDATE SET carry = ?2", params![account, hundredths])
            .unwrap();
    }

    fn balance(store: &Store, account: i64) -> i64 {
        store.shop_balance(account).unwrap()
    }

    /// Every Ray there is, in hundredths.
    fn all(store: &Store) -> i64 {
        store.db.query_row("SELECT COALESCE(SUM(carry), 0) FROM rays_balances", [], |r| r.get(0)).unwrap()
    }

    fn list(store: &Store, app: &str, name: &str, owner: Option<i64>, live: bool) {
        let manifest = json!({ "id": app, "name": name, "version": "1.0.0", "icon": "i.png" }).to_string();
        store
            .db
            .execute(
                "INSERT INTO mini_apps (id, manifest, version, hash, size, live, created, updated) VALUES (?1, ?2, '1.0.0', 'h', 1, ?3, 0, 0)",
                params![app, manifest, live],
            )
            .unwrap();
        if let Some(owner) = owner {
            store.db.execute("INSERT INTO app_owners (app, account, created) VALUES (?1, ?2, ?3)", params![app, owner, now() as i64]).unwrap();
        }
    }

    fn payment(rays: i64, key: u8) -> Payment {
        Payment { rays, item: "50 gems".into(), order: "order-1".into(), key: hex::encode([key; 16]), test: false }
    }

    fn test_of(rays: i64, key: u8) -> Payment {
        Payment { test: true, ..payment(rays, key) }
    }

    /// Dev owns `game`, in Discover; Maya has 5,000 Rays.
    fn shop() -> (Store, i64, i64) {
        let store = Store::in_memory().unwrap();
        let dev = signed_up(&store, "dev");
        let maya = signed_up(&store, "maya");
        list(&store, "game", "Game", Some(dev), true);
        set(&store, maya, 5_000 * RAY);
        (store, dev, maya)
    }

    fn no(result: Result<Receipt>) -> String {
        result.unwrap_err().to_string()
    }

    #[test]
    fn a_payment_moves_exactly_its_rays_to_the_developer() {
        let (store, dev, maya) = shop();
        set(&store, dev, 725);
        let before = all(&store);
        let paid = store.app_rays_pay("game", maya, &payment(25, 1), AT).unwrap();
        assert_eq!((paid.app.as_str(), paid.rays, paid.item.as_str(), paid.order.as_str(), paid.test, paid.at), ("game", 25, "50 gems", "order-1", false, AT));
        assert_eq!((paid.id.len(), balance(&store, maya), balance(&store, dev)), (32, 4_975 * RAY, 725 + 25 * RAY));
        assert_eq!(all(&store), before);
        // What they earned stays what they earned, and no week counts it.
        let total: i64 = store.db.query_row("SELECT total FROM rays_balances WHERE account = ?1", [dev], |r| r.get(0)).unwrap();
        assert_eq!(total, 725);
        assert_eq!(store.db.query_row("SELECT COUNT(*) FROM rays_events", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        // A developer with no balance yet gets one, and can spend it at once.
        let sam = signed_up(&store, "sam");
        list(&store, "other", "Other", Some(sam), true);
        store.app_rays_pay("other", dev, &payment(32, 1), AT).unwrap();
        assert_eq!((balance(&store, dev), balance(&store, sam)), (25, 32 * RAY));
        let total: i64 = store.db.query_row("SELECT total FROM rays_balances WHERE account = ?1", [sam], |r| r.get(0)).unwrap();
        assert_eq!(total, 0);
        assert_eq!(all(&store), before);
    }

    #[test]
    fn the_same_key_pays_once_whatever_changed_since() {
        let (store, dev, maya) = shop();
        let paid = store.app_rays_pay("game", maya, &payment(25, 1), AT).unwrap();
        // The answer was lost, and by now she has no Rays, the app is out of
        // Discover and its developer is suspended.
        set(&store, maya, 0);
        store.app_pull("game").unwrap();
        store.db.execute("INSERT INTO suspended (account, reason, at) VALUES (?1, 'x', 0)", [dev]).unwrap();
        assert_eq!(store.app_rays_pay("game", maya, &payment(25, 1), AT + 3 * DAY).unwrap(), paid);
        assert_eq!((balance(&store, maya), balance(&store, dev)), (0, 25 * RAY));
        assert_eq!(store.app_rays("game", maya, AT).unwrap()["payments"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn another_key_pays_again_and_a_key_is_for_one_payment_only() {
        let (store, dev, maya) = shop();
        let first = store.app_rays_pay("game", maya, &payment(25, 1), AT).unwrap();
        let second = store.app_rays_pay("game", maya, &payment(25, 2), AT).unwrap();
        assert_ne!(first.id, second.id);
        assert_eq!((balance(&store, maya), balance(&store, dev)), (4_950 * RAY, 50 * RAY));
        list(&store, "other", "Other", Some(dev), true);
        let used = "That payment was already used for something else.";
        assert_eq!(no(store.app_rays_pay("other", maya, &payment(25, 1), AT)), used);
        for changed in [
            payment(26, 1),
            Payment { item: "60 gems".into(), ..payment(25, 1) },
            Payment { order: "order-2".into(), ..payment(25, 1) },
            test_of(25, 1),
        ] {
            assert_eq!(no(store.app_rays_pay("game", maya, &changed, AT)), used);
        }
        assert_eq!((balance(&store, maya), balance(&store, dev)), (4_950 * RAY, 50 * RAY));
        // Someone else's key is their own.
        let sam = signed_up(&store, "sam");
        set(&store, sam, 25 * RAY);
        store.app_rays_pay("game", sam, &payment(25, 1), AT).unwrap();
        assert_eq!((balance(&store, sam), balance(&store, dev)), (0, 75 * RAY));
    }

    #[test]
    fn nobody_pays_more_than_they_have() {
        let (store, dev, maya) = shop();
        set(&store, maya, 1_999);
        assert_eq!(no(store.app_rays_pay("game", maya, &payment(20, 1), AT)), "You need 1 more Rays for this.");
        assert_eq!(no(store.app_rays_pay("game", maya, &payment(100, 1), AT)), "You need 81 more Rays for this.");
        store.app_rays_pay("game", maya, &payment(19, 1), AT).unwrap();
        assert_eq!((balance(&store, maya), balance(&store, dev)), (99, 19 * RAY));
        assert_eq!(no(store.app_rays_pay("game", maya, &payment(1, 2), AT)), "You need 1 more Rays for this.");
        // Never had any at all, or owes some.
        let sam = signed_up(&store, "sam");
        assert_eq!(no(store.app_rays_pay("game", sam, &payment(5, 1), AT)), "You need 5 more Rays for this.");
        set(&store, sam, -300);
        assert_eq!(no(store.app_rays_pay("game", sam, &payment(5, 1), AT)), "You need 5 more Rays for this.");
        assert_eq!((balance(&store, sam), balance(&store, dev)), (-300, 19 * RAY));
    }

    #[test]
    fn a_payment_is_1_to_1000_whole_rays_with_short_plain_words() {
        let (store, dev, maya) = shop();
        for rays in [0, -1, -1_000, MOST + 1, i64::MAX, i64::MIN] {
            assert_eq!(no(store.app_rays_pay("game", maya, &payment(rays, 1), AT)), "A payment is 1 to 1000 whole Rays.");
        }
        let long = "é".repeat(MOST_TEXT);
        store.app_rays_pay("game", maya, &Payment { item: long.clone(), order: long.clone(), ..payment(MOST, 1) }, AT).unwrap();
        store.app_rays_pay("game", maya, &Payment { item: String::new(), order: String::new(), ..payment(1, 2) }, AT).unwrap();
        for bad in [format!("{long}é"), "two\nlines".into(), "nul\0".into()] {
            let item = Payment { item: bad.clone(), ..payment(1, 3) };
            assert_eq!(no(store.app_rays_pay("game", maya, &item, AT)), "What it's for is up to 120 characters, on one line.");
            let order = Payment { order: bad, ..payment(1, 3) };
            assert_eq!(no(store.app_rays_pay("game", maya, &order, AT)), "An order is up to 120 characters, on one line.");
        }
        for key in ["", "abc", &"a".repeat(15), &"a".repeat(65), &"g".repeat(32)] {
            assert!(no(store.app_rays_pay("game", maya, &Payment { key: key.to_string(), ..payment(1, 3) }, AT)).contains("16 to 64 hex"));
        }
        assert_eq!((balance(&store, maya), balance(&store, dev)), (3_999 * RAY, 1_001 * RAY));
    }

    #[test]
    fn a_day_takes_2000_and_starts_again_at_midnight() {
        let (store, dev, maya) = shop();
        let late = MIDNIGHT + DAY - 1;
        store.app_rays_pay("game", maya, &payment(1_000, 1), MIDNIGHT).unwrap();
        store.app_rays_pay("game", maya, &payment(990, 2), late).unwrap();
        assert_eq!(store.app_rays("game", maya, late).unwrap()["left_today"], 10);
        assert_eq!(no(store.app_rays_pay("game", maya, &payment(11, 3), late)), "You can pay 10 more Rays in apps today.");
        store.app_rays_pay("game", maya, &payment(10, 3), late).unwrap();
        let over = "That's the most Rays you can pay in apps today. Try again tomorrow.";
        assert_eq!(no(store.app_rays_pay("game", maya, &payment(1, 4), late)), over);
        let seen = store.app_rays("game", maya, late).unwrap();
        assert_eq!((&seen["left_today"], &seen["reason"]), (&json!(0), &json!(over)));
        // Every app counts together, each person alone.
        list(&store, "other", "Other", Some(dev), true);
        assert_eq!(no(store.app_rays_pay("other", maya, &payment(1, 4), late)), over);
        let sam = signed_up(&store, "sam");
        set(&store, sam, 10 * RAY);
        store.app_rays_pay("game", sam, &payment(10, 1), late).unwrap();
        store.app_rays_pay("game", maya, &payment(1_000, 4), MIDNIGHT + DAY).unwrap();
        assert_eq!(store.app_rays("game", maya, MIDNIGHT + DAY).unwrap()["left_today"], 1_000);
        assert_eq!((balance(&store, maya), balance(&store, dev)), (2_000 * RAY, 3_010 * RAY));
    }

    #[test]
    fn the_developer_and_unpublished_apps_only_test() {
        let (store, dev, maya) = shop();
        set(&store, dev, 3 * RAY);
        let before = all(&store);
        // Their own app, for more than they have.
        assert_eq!(store.app_rays("game", dev, AT).unwrap()["test"], true);
        let paid = store.app_rays_pay("game", dev, &test_of(1_000, 1), AT).unwrap();
        assert!(paid.test);
        assert!(store.app_rays_receipt("game", &paid.id).unwrap().unwrap().test);
        // Out of Discover, it still tests.
        store.app_pull("game").unwrap();
        assert!(store.app_rays_pay("game", dev, &test_of(1, 2), AT).unwrap().test);
        // One never published: anyone, verified or not.
        let newcomer = store.create_account("newcomer", "newcomer").unwrap().id;
        for who in [maya, newcomer] {
            let seen = store.app_rays("my-draft", who, AT).unwrap();
            assert_eq!((&seen["test"], &seen["reason"], &seen["developer"], &seen["app"]), (&json!(true), &Value::Null, &Value::Null, &json!({ "id": "my-draft", "name": null })));
            assert!(store.app_rays_pay("my-draft", who, &test_of(1_000, 9), AT).unwrap().test);
        }
        assert_eq!((balance(&store, dev), balance(&store, maya), balance(&store, newcomer), all(&store)), (3 * RAY, 5_000 * RAY, 0, before));
        // The amount and words are still checked, and tests take nothing off the day.
        assert!(no(store.app_rays_pay("my-draft", maya, &test_of(1_001, 8), AT)).contains("1 to 1000"));
        assert_eq!(store.app_rays("my-draft", maya, AT).unwrap()["left_today"], MOST_A_DAY);
        // The person was told something else than what it is.
        let changed = "Something changed. Try again.";
        assert_eq!(no(store.app_rays_pay("my-draft", maya, &payment(5, 7), AT)), changed);
        list(&store, "live", "Live", Some(dev), true);
        assert_eq!(no(store.app_rays_pay("live", maya, &test_of(5, 7), AT)), changed);
        assert_eq!(no(store.app_rays_pay("live", dev, &payment(5, 7), AT)), changed);
        assert_eq!(all(&store), before);
        assert!(store.app_rays_activity(maya).unwrap().is_empty() && store.app_rays_activity(dev).unwrap().is_empty());
    }

    #[test]
    fn a_day_takes_only_so_many_tests() {
        let (store, _, maya) = shop();
        for n in 0..TESTS_A_DAY {
            let key = format!("{n:032x}");
            store.app_rays_pay("my-draft", maya, &Payment { key, ..test_of(1, 0) }, AT).unwrap();
        }
        assert_eq!(no(store.app_rays_pay("my-draft", maya, &test_of(1, 250), AT)), "That's the most test payments for today. Try again tomorrow.");
        assert_eq!(store.app_rays("my-draft", maya, AT).unwrap()["payments"].as_array().unwrap().len() as i64, MOST_SHOWN);
        store.app_rays_pay("my-draft", maya, &test_of(1, 250), AT + DAY).unwrap();
        // Real payments are apart from them.
        store.app_rays_pay("game", maya, &payment(1, 251), AT).unwrap();
    }

    #[test]
    fn who_cant_pay_or_be_paid_is_told_why() {
        let (store, dev, maya) = shop();
        let before = all(&store);
        let refused = |app: &str, who: i64, why: &str| {
            assert_eq!(store.app_rays(app, who, AT).unwrap()["reason"], why);
            assert_eq!(no(store.app_rays_pay(app, who, &payment(5, 1), AT)), why);
        };
        list(&store, "orphan", "Orphan", None, true);
        refused("orphan", maya, "This app can't take Rays yet.");
        list(&store, "pulled", "Pulled", Some(dev), false);
        refused("pulled", maya, "This app isn't in Discover right now.");
        assert!(no(store.app_rays_pay("Bad App", maya, &payment(5, 1), AT)).contains("no such app"));
        // The payer.
        let guest = store.create_account("guest", "guest").unwrap().id;
        set(&store, guest, 100 * RAY);
        refused("game", guest, "You can't pay with Rays right now: verify a wallet to earn Rays.");
        store.db.execute("INSERT INTO suspended (account, reason, at) VALUES (?1, 'x', 0)", [maya]).unwrap();
        refused("game", maya, "You can't pay with Rays right now: this account can't earn Rays right now.");
        store.unsuspend(maya).unwrap();
        assert_eq!(store.app_rays("game", maya, AT).unwrap()["reason"], Value::Null);
        // The developer.
        store.db.execute("INSERT INTO suspended (account, reason, at) VALUES (?1, 'x', 0)", [dev]).unwrap();
        refused("game", maya, "This app can't take Rays right now.");
        store.unsuspend(dev).unwrap();
        store.db.execute("INSERT INTO room_bans (account, by, reason, at) VALUES (?1, ?2, 'x', 0)", params![dev, maya]).unwrap();
        refused("game", maya, "This app can't take Rays right now.");
        assert_eq!(all(&store), before + 100 * RAY);
    }

    #[test]
    fn the_free_accounts_pay_real_rays() {
        let (store, dev, _) = shop();
        let founder = signed_up(&store, "cyph3r");
        assert!(store.shop_free(founder).unwrap());
        assert_eq!(no(store.app_rays_pay("game", founder, &payment(5, 1), AT)), "You need 5 more Rays for this.");
        set(&store, founder, 7 * RAY);
        store.app_rays_pay("game", founder, &payment(5, 1), AT).unwrap();
        assert_eq!((balance(&store, founder), balance(&store, dev)), (2 * RAY, 5 * RAY));
    }

    #[test]
    fn a_receipt_is_for_its_own_app_and_outlives_both_accounts() {
        let (store, dev, maya) = shop();
        let paid = store.app_rays_pay("game", maya, &payment(25, 1), AT).unwrap();
        assert_eq!(store.app_rays_receipt("game", &paid.id).unwrap().unwrap(), paid);
        assert!(store.app_rays_receipt("other", &paid.id).unwrap().is_none());
        assert!(store.app_rays_receipt("game", &"0".repeat(32)).unwrap().is_none());
        store.delete_account(maya).unwrap();
        assert_eq!(store.app_rays_receipt("game", &paid.id).unwrap().unwrap(), paid);
        assert_eq!(store.app_rays_activity(dev).unwrap().len(), 1);
        // Whoever gets her account's number next has none of her payments.
        let next = signed_up(&store, "next");
        assert_eq!(next, maya);
        assert!(store.app_rays("game", next, AT).unwrap()["payments"].as_array().unwrap().is_empty());
        assert!(store.app_rays_activity(next).unwrap().is_empty());
        set(&store, next, 50 * RAY);
        store.app_rays_pay("game", next, &payment(5, 1), AT).unwrap();
        store.delete_account(dev).unwrap();
        assert_eq!(store.app_rays_receipt("game", &paid.id).unwrap().unwrap(), paid);
        assert_eq!(store.app_rays_activity(next).unwrap().len(), 1);
        assert_eq!(no(store.app_rays_pay("game", next, &payment(5, 2), AT)), "This app can't take Rays right now.");
        assert_eq!(balance(&store, next), 45 * RAY);
    }

    #[test]
    fn a_new_account_with_the_old_owners_number_isnt_the_owner() {
        let (store, _, maya) = shop();
        let owner = signed_up(&store, "owner");
        list(&store, "gone", "Gone", Some(owner), true);
        store.db.execute("UPDATE app_owners SET created = created - 100 WHERE app = 'gone'", []).unwrap();
        store.delete_account(owner).unwrap();
        let heir = signed_up(&store, "heir");
        assert_eq!(heir, owner);
        assert_eq!(no(store.app_rays_pay("gone", maya, &payment(5, 1), AT)), "This app can't take Rays right now.");
        assert_eq!(store.app_rays("gone", heir, AT).unwrap()["test"], false);
        assert_eq!(balance(&store, heir), 0);
    }

    #[test]
    fn the_rays_status_and_the_dashboard_show_them() {
        let (store, dev, maya) = shop();
        list(&store, "other", "Other", Some(maya), true);
        set(&store, dev, 100 * RAY);
        let old = AT - 30 * DAY;
        let first = store.app_rays_pay("game", maya, &payment(25, 1), old).unwrap();
        let second = store.app_rays_pay("other", dev, &Payment { item: String::new(), ..payment(7, 1) }, AT).unwrap();
        store.app_rays_pay("game", dev, &test_of(9, 2), AT).unwrap();
        let status = store.rays_status(maya, AT, true).unwrap();
        assert_eq!(
            status["apps"],
            json!([
                { "id": second.id, "app": "other", "name": "Other", "item": "", "rays": 7, "got": true, "at": AT },
                { "id": first.id, "app": "game", "name": "Game", "item": "50 gems", "rays": 25, "got": false, "at": old },
            ])
        );
        assert_eq!((status["balance"].as_f64(), status["total"].as_f64(), status["week"].as_f64()), (Some(4_982.0), Some(5_000.0), Some(0.0)));
        assert!(!store.rays_status(dev, AT, true).unwrap()["apps"].to_string().contains("maya"));
        assert_eq!(
            store.app_rays_board(AT).unwrap(),
            json!({
                "week": { "count": 1, "people": 1, "rays": 7 },
                "all": { "count": 2, "people": 2, "rays": 32 },
                "top": [
                    { "app": "game", "name": "Game", "count": 1, "rays": 25, "week": 0 },
                    { "app": "other", "name": "Other", "count": 1, "rays": 7, "week": 7 },
                ],
            })
        );
    }
}
