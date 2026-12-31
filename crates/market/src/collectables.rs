//! Collectables: short looping clips in numbered collections that people buy and sell
//! for ORN. Genesis keeps its original media URLs and ownership records.
//! New collections are published from the private dashboard.
//!
//! Every item starts out owned by the founder's account (`HOUSE`) and is not for sale
//! until its owner sets a price. A sale is an ordinary ORN payment from the buyer's
//! wallet straight to a verified wallet of the owner, with no fee: the server checks
//! on the network that the payment settled, then moves the item. To keep a buyer from
//! paying for something that sells meanwhile, they first take a short hold on it
//! (`HOLD_FOR`); while it lasts nobody else can hold or buy it and the price can't
//! change. Every hold is kept, and only a payment made for one of the buyer's own
//! holds buys the item: see `paid_for`. A payment is known only by its epoch, so one can
//! still count at its hold's price for a while after the hold ends; the owner can't
//! change the price or take the item off sale until it no longer can (`payable_until`).

mod activity;
pub(crate) mod catalog;

use std::sync::Arc;

use anyhow::Result;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::json;

use crate::api::{App, Failure};
use crate::store::{Store, now, orn};

/// The account that owns every collectable nobody has bought yet.
pub const HOUSE: &str = "cyph3r";
/// How long a buyer's hold on an item lasts.
pub const HOLD_FOR: u64 = 15 * 60;
/// How long an owner who was told to wait has to change their listing before anybody new
/// can start buying it.
const OWNERS_TURN: u64 = 3600;
/// The most an item may be priced at: a million ORN.
pub const MOST: u64 = 1_000_000 * 1_000_000_000;

#[derive(Debug, PartialEq)]
pub struct Item {
    pub n: u32,
    pub owner: i64,
    pub price: Option<u64>,
    pub held_by: Option<i64>,
}

/// A hold a buyer took: what they were asked to pay, to whom and when.
#[derive(Debug, Clone, PartialEq)]
struct Hold {
    price: u64,
    at: u64,
    /// The network's epoch then; none if it couldn't be asked.
    epoch: Option<u64>,
    /// The wallet the buyer was told to pay; none for holds from before it was kept.
    pay_to: Option<String>,
}

fn hold_row(r: &rusqlite::Row) -> rusqlite::Result<Hold> {
    Ok(Hold {
        price: r.get::<_, i64>(0)? as u64,
        at: r.get::<_, i64>(1)? as u64,
        epoch: r.get::<_, Option<i64>>(2)?.map(|e| e as u64),
        pay_to: r.get(3)?,
    })
}

/// Whether a payment of `amount` in epoch `paid` was made for `hold`: none if not,
/// else whether it came while the hold lasted, so its price still counts.
///
/// Wallets pay exactly the price they were given, and may pay from a wallet the
/// account hasn't linked. So from a wallet that isn't the buyer's own (`own`) only
/// the exact price counts, and never a payment from before the hold.
fn paid_for(hold: &Hold, own: bool, amount: u64, paid: u64, epoch: u64, epoch_seconds: u64, at: u64) -> Option<bool> {
    // A hold ends within the epoch after the one it began in. Counted back from
    // now where its epoch wasn't kept, an epoch either way.
    let (from, to) = match hold.epoch {
        Some(e) => (e, e + 1),
        None => {
            let ago = at.saturating_sub(hold.at) / epoch_seconds.max(1);
            (epoch.saturating_sub(ago + 1), epoch.saturating_sub(ago) + 1)
        }
    };
    let enough = if own { amount >= hold.price } else { amount == hold.price };
    (enough && paid >= from).then_some(paid <= to)
}

/// When a payment for `hold` can no longer count at its price, at the latest; none if it
/// already can't. `epoch` is the network's now, none if it can't be asked. The time is
/// only as good as epochs are regular, so where both epochs are known they decide.
fn payable_until(hold: &Hold, epoch: Option<u64>, epoch_seconds: u64, at: u64) -> Option<u64> {
    match (hold.epoch, epoch) {
        // As `paid_for`: to the end of the epoch after the hold's.
        (Some(began), Some(now)) => (now <= began + 1).then(|| (hold.at + 2 * epoch_seconds).max(at + 60)),
        // An epoch more, for what isn't known.
        _ => Some(hold.at + 3 * epoch_seconds).filter(|until| at < *until),
    }
}

impl Store {
    pub(crate) fn create_collectable_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS collectables (
                collection TEXT NOT NULL, n INTEGER NOT NULL,
                owner INTEGER NOT NULL, price INTEGER,
                hold_by INTEGER, hold_until INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (collection, n)
            );
            CREATE TABLE IF NOT EXISTS collectable_featured (
                account INTEGER PRIMARY KEY, collection TEXT NOT NULL, n INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS collectable_sales (
                sender TEXT NOT NULL, seq INTEGER NOT NULL,
                collection TEXT NOT NULL, n INTEGER NOT NULL,
                seller INTEGER NOT NULL, buyer INTEGER NOT NULL,
                orn INTEGER NOT NULL, at INTEGER NOT NULL,
                PRIMARY KEY (sender, seq)
            );
            CREATE INDEX IF NOT EXISTS collectable_sales_by_collection ON collectable_sales(collection);
            CREATE TABLE IF NOT EXISTS collectable_holds (
                collection TEXT NOT NULL, n INTEGER NOT NULL,
                buyer INTEGER NOT NULL, seller INTEGER NOT NULL,
                price INTEGER NOT NULL, at INTEGER NOT NULL,
                epoch INTEGER, pay_to TEXT,
                PRIMARY KEY (collection, n, buyer, at)
            );",
        )?;
        let has: bool =
            self.db.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('collectables') WHERE name = 'owners_turn'", [], |r| r.get(0))?;
        if !has {
            // Until when nobody new can start buying it, so its owner can change it.
            self.db.execute("ALTER TABLE collectables ADD COLUMN owners_turn INTEGER NOT NULL DEFAULT 0", [])?;
        }
        // Holds taken before they were kept: their buyers may have paid already.
        self.db.execute(
            "INSERT OR IGNORE INTO collectable_holds (collection, n, buyer, seller, price, at)
             SELECT collection, n, hold_by, owner, price, hold_until - ?1 FROM collectables
             WHERE hold_by IS NOT NULL AND price IS NOT NULL AND hold_until > ?1",
            [HOLD_FOR as i64],
        )?;
        self.init_catalog()
    }

    /// Every recorded owner wears the collector gem, including the house.
    pub fn collects(&self, account: i64) -> Result<bool> {
        Ok(self.db.prepare_cached("SELECT EXISTS (SELECT 1 FROM collectables WHERE owner = ?1)")?
            .query_row([account], |row| row.get(0))?)
    }

    pub(crate) fn house(&self) -> Result<i64> {
        // Without the house account (a fresh test store), untouched items belong to nobody.
        Ok(self.account_by_name(HOUSE)?.unwrap_or(0))
    }

    /// One item as it stands. An item nobody has touched belongs to the house.
    pub fn collectable(&self, collection: &str, n: u32, at: u64) -> Result<Item> {
        anyhow::ensure!((1..=self.collection_rules(collection, at)?.0).contains(&n), "there is no such collectable");
        let row: Option<(i64, Option<i64>, Option<i64>, i64)> = self
            .db
            .query_row(
                "SELECT owner, price, hold_by, hold_until FROM collectables WHERE collection = ?1 AND n = ?2",
                params![collection, n],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        Ok(match row {
            None => Item { n, owner: self.house()?, price: None, held_by: None },
            Some((owner, price, hold_by, until)) => Item {
                n,
                owner,
                price: price.map(|p| p as u64),
                held_by: if until as u64 > at { hold_by } else { None },
            },
        })
    }

    pub fn collectables_of(&self, collection: &str, at: u64) -> Result<Vec<Item>> {
        let total = self.collection_rules(collection, at)?.0;
        let house = self.house()?;
        let mut items: Vec<_> = (1..=total).map(|n| Item { n, owner: house, price: None, held_by: None }).collect();
        let mut stmt = self.db.prepare_cached("SELECT n,owner,price,CASE WHEN hold_until>?2 THEN hold_by END
            FROM collectables WHERE collection=?1 AND n BETWEEN 1 AND ?3")?;
        let mut rows = stmt.query(params![collection, at, total])?;
        while let Some(row) = rows.next()? {
            let n: u32 = row.get(0)?;
            items[n as usize - 1] = Item { n, owner: row.get(1)?, price: row.get(2)?, held_by: row.get(3)? };
        }
        Ok(items)
    }

    fn save_collectable(&self, collection: &str, item: &Item, hold_until: u64) -> Result<()> {
        self.db.execute(
            "INSERT INTO collectables (collection, n, owner, price, hold_by, hold_until) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (collection, n) DO UPDATE SET owner = ?3, price = ?4, hold_by = ?5, hold_until = ?6",
            params![collection, item.n, item.owner, item.price.map(|p| p as i64), item.held_by, hold_until as i64],
        )?;
        Ok(())
    }

    /// As `price_collectable`, with the network's epoch not known.
    pub fn set_collectable_price(&self, collection: &str, n: u32, by: i64, price: Option<u64>, at: u64) -> Result<()> {
        self.price_collectable(collection, n, by, price, None, 3600, at)
    }

    /// The owner puts an item up for sale at `price` (ORN's smallest units), or takes
    /// it off sale with `None`. Not while a buyer holds it, nor while a payment for an
    /// earlier hold could still buy it at the price it has now. Asking then keeps new
    /// buyers out, so the owner's turn comes however many are waiting.
    #[allow(clippy::too_many_arguments)]
    fn price_collectable(&self, collection: &str, n: u32, by: i64, price: Option<u64>, epoch: Option<u64>, epoch_seconds: u64, at: u64) -> Result<()> {
        let item = self.collectable(collection, n, at)?;
        anyhow::ensure!(item.owner == by, "you don't own this collectable");
        if let Some(until) = self.collectable_payable_until(collection, n, by, epoch, epoch_seconds, at)? {
            self.db.execute(
                "UPDATE collectables SET owners_turn = ?3 WHERE collection = ?1 AND n = ?2",
                params![collection, n, (until + OWNERS_TURN) as i64],
            )?;
            anyhow::bail!(
                "someone started buying this at its current price, and their payment can still arrive. If they don't buy it, you can change it in about {} minutes; nobody else can start buying it until then",
                (until - at).div_ceil(60)
            );
        }
        anyhow::ensure!(item.held_by.is_none(), "someone is buying this right now; try again in a few minutes");
        if let Some(price) = price {
            anyhow::ensure!(price > 0 && price <= MOST, "that isn't a price this can have");
            anyhow::ensure!(!self.verified_wallets(by)?.is_empty(), "verify a wallet first, so buyers have somewhere to pay you");
        }
        self.save_collectable(collection, &Item { price, ..item }, 0)?;
        self.db.execute("UPDATE collectables SET owners_turn = 0 WHERE collection = ?1 AND n = ?2", params![collection, n])?;
        Ok(())
    }

    /// When no payment for a hold taken while `seller` owned the item can count at its
    /// price any more; none if that is so already.
    fn collectable_payable_until(&self, collection: &str, n: u32, seller: i64, epoch: Option<u64>, epoch_seconds: u64, at: u64) -> Result<Option<u64>> {
        let mut stmt = self.db.prepare_cached(
            "SELECT price, at, epoch, pay_to FROM collectable_holds
             WHERE collection = ?1 AND n = ?2 AND seller = ?3 ORDER BY at DESC LIMIT 50",
        )?;
        let holds = stmt.query_map(params![collection, n, seller], hold_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(holds.iter().filter_map(|hold| payable_until(hold, epoch, epoch_seconds, at)).max())
    }

    /// A buyer holds an item for `HOLD_FOR`. Returns the price and when the hold ends.
    pub fn hold_collectable(&self, collection: &str, n: u32, buyer: i64, at: u64) -> Result<(u64, u64)> {
        let item = self.collectable(collection, n, at)?;
        anyhow::ensure!(item.owner != buyer, "you already own this");
        let Some(price) = item.price else { anyhow::bail!("this one isn't for sale") };
        let owners_turn: i64 =
            self.db.query_row("SELECT owners_turn FROM collectables WHERE collection = ?1 AND n = ?2", params![collection, n], |r| r.get(0))?;
        anyhow::ensure!(item.held_by.is_some() || at >= owners_turn as u64, "the owner is about to change this listing; try again later");
        // Older clients start a brand new payment on a second hold, even
        // when the first payment settled but its receipt never arrived.
        // Keep the original deadline and let /buy retry the receipt instead.
        anyhow::ensure!(
            item.held_by != Some(buyer),
            "you already started buying this piece. Check Activity. If you sent ORN, do not pay again. Otherwise wait for the 15-minute hold to expire"
        );
        anyhow::ensure!(item.held_by.is_none(), "someone else is buying this right now; try again in a few minutes");
        let Some(pay_to) = self.verified_wallets(item.owner)?.into_iter().next().map(|w| w.address) else {
            anyhow::bail!("the owner has no verified wallet to be paid at")
        };
        self.check_limit(collection, buyer, at)?;
        // Reserve a slot before authorizing payment, even on two different devices.
        if buyer != self.house()? {
            let limit = self.collection_rules(collection, at)?.1;
            let reserved: i64 = self.db.query_row("SELECT count(*) FROM collectables
                WHERE collection=?1 AND hold_by=?2 AND hold_until>?3", params![collection,buyer,at], |r| r.get(0))?;
            anyhow::ensure!(self.collectables_held(collection,buyer)? + reserved < limit,
                "another purchase in progress would reach this collection's limit");
        }
        let until = at + HOLD_FOR;
        let tx = self.db.unchecked_transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO collectable_holds (collection, n, buyer, seller, price, at, pay_to) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![collection, n, buyer, item.owner, price as i64, at as i64, pay_to],
        )?;
        self.save_collectable(collection, &Item { held_by: Some(buyer), ..item }, until)?;
        tx.commit()?;
        Ok((price, until))
    }

    /// Keeps the network's epoch when `buyer` took the hold of `at`.
    fn hold_epoch(&self, collection: &str, n: u32, buyer: i64, at: u64, epoch: u64) -> Result<()> {
        self.db.execute(
            "UPDATE collectable_holds SET epoch = ?5 WHERE collection = ?1 AND n = ?2 AND buyer = ?3 AND at = ?4",
            params![collection, n, buyer, at as i64, epoch as i64],
        )?;
        Ok(())
    }

    /// The holds `buyer` took on an item while `seller` owned it, newest first.
    fn collectable_holds(&self, collection: &str, n: u32, buyer: i64, seller: i64) -> Result<Vec<Hold>> {
        let mut stmt = self.db.prepare_cached(
            "SELECT price, at, epoch, pay_to FROM collectable_holds
             WHERE collection = ?1 AND n = ?2 AND buyer = ?3 AND seller = ?4 ORDER BY at DESC",
        )?;
        let rows = stmt.query_map(params![collection, n, buyer, seller], hold_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The account that has proven `address` its own, if any.
    fn proven_owner(&self, address: &str) -> Result<Option<i64>> {
        Ok(self
            .db
            .query_row("SELECT account FROM verified_wallets WHERE address = ?1 AND proven IS NOT NULL", [address], |r| r.get(0))
            .optional()?)
    }

    /// How many of a collection an account holds. Items nobody has touched belong to the house.
    pub fn collectables_held(&self, collection: &str, account: i64) -> Result<i64> {
        let touched: i64 = self.db.query_row("SELECT COUNT(*) FROM collectables WHERE collection = ?1 AND owner = ?2", params![collection, account], |r| r.get(0))?;
        if account != self.house()? {
            return Ok(touched);
        }
        let any: i64 = self.db.query_row("SELECT COUNT(*) FROM collectables WHERE collection = ?1", [collection], |r| r.get(0))?;
        Ok(touched + i64::from(self.collection_rules(collection, now())?.0) - any)
    }

    fn check_limit(&self, collection: &str, buyer: i64, at: u64) -> Result<()> {
        let limit = self.collection_rules(collection, at)?.1;
        anyhow::ensure!(
            buyer == self.house()? || self.collectables_held(collection, buyer)? < limit,
            "you already hold {limit} from this collection, the most one account can"
        );
        Ok(())
    }

    /// Everything an account owns, in collection order.
    pub fn owned_collectables(&self, account: i64, at: u64) -> Result<Vec<(String, u32)>> {
        let mut out = Vec::new();
        if account != self.house()? {
            let mut stmt = self.db.prepare_cached("SELECT p.collection,p.n FROM collectables p
                JOIN collection_catalog c ON c.id=p.collection WHERE p.owner=?1 AND c.opens<=?2 ORDER BY c.opens DESC,c.id,p.n")?;
            return Ok(stmt.query_map(params![account, at], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?);
        }
        let mut stmt = self.db.prepare("SELECT id FROM collection_catalog WHERE opens<=?1 ORDER BY opens DESC,id")?;
        for row in stmt.query_map([at], |r| r.get::<_, String>(0))? {
            let collection = row?;
            for item in self.collectables_of(&collection, at)? {
                if item.owner == account {
                    out.push((collection.to_string(), item.n));
                }
            }
        }
        Ok(out)
    }

    /// Shows one of the owner's collectables on their profile, or none. Only one they own.
    pub fn feature_collectable(&self, account: i64, pick: Option<(&str, u32)>, at: u64) -> Result<()> {
        match pick {
            None => {
                self.db.execute("DELETE FROM collectable_featured WHERE account = ?1", [account])?;
            }
            Some((collection, n)) => {
                anyhow::ensure!(self.collectable(collection, n, at)?.owner == account, "you don't own this collectable");
                let tx = self.db.unchecked_transaction()?;
                tx.execute(
                    "INSERT INTO collectable_featured (account, collection, n) VALUES (?1, ?2, ?3)
                     ON CONFLICT (account) DO UPDATE SET collection = ?2, n = ?3",
                    params![account, collection, n],
                )?;
                self.record_curator(account, Some(at))?;
                tx.commit()?;
            }
        }
        Ok(())
    }

    /// The collectable on someone's profile, if they still own it; selling it takes it down.
    pub fn featured_collectable(&self, account: i64, at: u64) -> Result<Option<(String, u32)>> {
        let row: Option<(String, u32)> = self
            .db
            .query_row("SELECT collection, n FROM collectable_featured WHERE account = ?1", [account], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        Ok(row.filter(|(c, n)| self.collectable(c, *n, at).is_ok_and(|item| item.owner == account)))
    }

    /// Only the same buyer retrying the same piece can get a successful replay.
    fn sale_retry(&self, sender: &str, seq: u64, buyer: i64, collection: &str, n: u32) -> Result<bool> {
        let matches: Option<bool> = self.db.query_row(
            "SELECT buyer = ?3 AND collection = ?4 AND n = ?5 FROM collectable_sales WHERE sender = ?1 AND seq = ?2",
            params![sender, seq as i64, buyer, collection, n],
            |row| row.get(0),
        ).optional()?;
        anyhow::ensure!(matches != Some(false), "that payment was already used for a different purchase");
        Ok(matches.is_some())
    }

    /// Moves an item to its buyer once their payment has been seen on the network.
    /// `paid` is what the owner's wallet received. Returns the previous owner.
    pub fn complete_collectable_sale(&self, collection: &str, n: u32, buyer: i64, sender: &str, seq: u64, paid: u64, at: u64) -> Result<i64> {
        self.settle_collectable_sale(collection, n, buyer, sender, seq, paid, None, at)
    }

    /// As `complete_collectable_sale`. `agreed` is the price of the hold the payment
    /// was made during: it counts even if the owner changed the price or took the
    /// item off sale once that hold ended.
    #[allow(clippy::too_many_arguments)]
    fn settle_collectable_sale(&self, collection: &str, n: u32, buyer: i64, sender: &str, seq: u64, paid: u64, agreed: Option<u64>, at: u64) -> Result<i64> {
        let item = self.collectable(collection, n, at)?;
        let Some(price) = agreed.or(item.price) else { anyhow::bail!("this one is no longer for sale") };
        anyhow::ensure!(item.owner != buyer, "you already own this");
        anyhow::ensure!(
            item.held_by.is_none() || item.held_by == Some(buyer),
            "someone else got there first, and your payment still needs to be sorted out"
        );
        anyhow::ensure!(paid >= price, "that payment is less than the price");
        self.check_limit(collection, buyer, at)?;
        let seller = item.owner;
        let tx = self.db.unchecked_transaction()?;
        let new = self.db.execute(
            "INSERT OR IGNORE INTO collectable_sales (sender, seq, collection, n, seller, buyer, orn, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![sender, seq as i64, collection, n, seller, buyer, paid as i64, at as i64],
        )?;
        anyhow::ensure!(new == 1, "that payment was already used");
        self.save_collectable(collection, &Item { owner: buyer, price: None, held_by: None, ..item }, 0)?;
        tx.commit()?;
        Ok(seller)
    }
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .merge(catalog::routes())
        .route("/api/market/collectables/media/{collection}/activity.json", get(activity::page))
        .route("/api/market/collectables/{collection}", get(list))
        .route("/api/market/collectables/feature", post(feature))
        .route("/api/market/collectables/{collection}/{n}/price", post(price))
        .route("/api/market/collectables/{collection}/{n}/hold", post(hold))
        .route("/api/market/collectables/{collection}/{n}/buy", post(buy))
}

fn refuse(error: anyhow::Error) -> Failure {
    Failure::Refused(error.to_string())
}

async fn list(State(app): State<Arc<App>>, headers: HeaderMap, Path(collection): Path<String>) -> Result<Response, Failure> {
    let me = app.signed_in(&headers).ok();
    let store = app.store();
    let items = store.collectables_of(&collection, now()).map_err(|_| Failure::NotFound)?;
    let shown = me.and_then(|me| store.featured_collectable(me, now()).ok().flatten());
    let mut out = Vec::new();
    for item in items {
        let owner = store.account(item.owner)?;
        out.push(json!({
            "n": item.n,
            "owner": owner.as_ref().map(|a| &a.name),
            "picture": owner.as_ref().and_then(|a| a.picture.as_deref()),
            "price": item.price,
            "mine": me == Some(item.owner),
            "featured": shown.as_ref().is_some_and(|(c, n)| *c == collection && *n == item.n),
            "held": item.held_by.is_some() && item.held_by != me,
        }));
    }
    Ok(Json(json!({ "items": out })).into_response())
}

#[derive(Deserialize)]
struct Feature {
    /// Both, to show one on your profile; neither takes it down.
    collection: Option<String>,
    n: Option<u32>,
}

async fn feature(State(app): State<Arc<App>>, headers: HeaderMap, Json(given): Json<Feature>) -> Result<Response, Failure> {
    let me = app.signed_in(&headers)?;
    let pick = match (&given.collection, given.n) {
        (Some(c), Some(n)) => Some((c.as_str(), n)),
        _ => None,
    };
    app.store().feature_collectable(me, pick, now()).map_err(refuse)?;
    Ok(Json(json!({ "featured": pick.map(|(c, n)| json!({ "collection": c, "n": n })) })).into_response())
}

#[derive(Deserialize)]
struct Price {
    /// In ORN's smallest units; none takes it off sale.
    orn: Option<u64>,
}

async fn price(State(app): State<Arc<App>>, headers: HeaderMap, Path((collection, n)): Path<(String, u32)>, Json(given): Json<Price>) -> Result<Response, Failure> {
    let me = app.signed_in(&headers)?;
    let (epoch, seconds) = crate::api::network(&app, |p| Ok((p.epoch().ok(), p.epoch_seconds()))).await.unwrap_or((None, None));
    app.store().price_collectable(&collection, n, me, given.orn, epoch, seconds.unwrap_or(3600), now()).map_err(refuse)?;
    Ok(Json(json!({ "price": given.orn })).into_response())
}

// Desktop 2.3.1 converts unsigned JSON prices to strings in exact_units,
// but its checkout journal only accepts numbers. For that build alone, send
// the same integer with a decimal point. MOST fits exactly, and all pricing,
// payment verification and storage continue to use integers.
fn hold_price(headers: &HeaderMap, units: u64) -> serde_json::Value {
    const _: () = assert!(MOST < (1 << 53));
    if headers.get(axum::http::header::USER_AGENT).is_some_and(|v| v == "orien-wallet/2.3.1")
        && units <= MOST
    {
        json!(units as f64)
    } else {
        json!(units)
    }
}

async fn hold(State(app): State<Arc<App>>, headers: HeaderMap, Path((collection, n)): Path<(String, u32)>) -> Result<Response, Failure> {
    let me = app.signed_in(&headers)?;
    let epoch = crate::api::network(&app, |p| p.epoch()).await.ok();
    let store = app.store();
    let at = now();
    let (price, until) = store.hold_collectable(&collection, n, me, at).map_err(refuse)?;
    if let Some(epoch) = epoch {
        store.hold_epoch(&collection, n, me, at, epoch)?;
    }
    let owner = store.collectable(&collection, n, now())?.owner;
    let wallets: Vec<String> = store.verified_wallets(owner)?.into_iter().map(|w| w.address).collect();
    Ok(Json(json!({ "price": hold_price(&headers, price), "until": until, "pay_to": wallets.first() })).into_response())
}

#[derive(Deserialize)]
struct Buy {
    /// The paying wallet, 64 hex characters.
    from: String,
    /// The payment's order number in that wallet's account.
    seq: u64,
}

/// A buyer says which payment they made. Once the network shows it settled to one of the
/// owner's verified wallets for one of the buyer's holds, the item is theirs, even if
/// the hold has ended since.
async fn buy(State(app): State<Arc<App>>, headers: HeaderMap, Path((collection, n)): Path<(String, u32)>, Json(given): Json<Buy>) -> Result<Response, Failure> {
    let me = app.signed_in(&headers)?;
    let sender: orien_ledger::AccountId = given.from.trim().parse().map_err(|_| Failure::Refused("that is not an Orien address".into()))?;
    let sender_hex = hex::encode(sender.as_bytes());
    let item = app.store().collectable(&collection, n, now()).map_err(|_| Failure::NotFound)?;
    let done = |owner: Option<String>| Json(json!({ "owner": owner })).into_response();
    if app.store().sale_retry(&sender_hex, given.seq, me, &collection, n).map_err(refuse)? {
        let name = app.store().account(me)?.map(|a| a.name);
        return Ok(done(name));
    }
    let holds = app.store().collectable_holds(&collection, n, me, item.owner)?;
    if holds.is_empty() {
        return Err(Failure::Refused("you haven't started buying this piece from its owner".into()));
    }
    let own = match app.store().proven_owner(&sender_hex)? {
        Some(owner) if owner != me => {
            return Err(Failure::Refused(
                "that payment came from a wallet linked to another account. Do not pay again. If it is your wallet, link it to this account and check the payment again".into(),
            ));
        }
        owner => owner == Some(me),
    };
    let mut wallets: Vec<String> = app.store().verified_wallets(item.owner)?.into_iter().map(|w| w.address).collect();
    // Where the buyer was told to pay, even if the owner has unlinked it since.
    for to in holds.iter().filter_map(|h| h.pay_to.clone()) {
        if !wallets.contains(&to) {
            wallets.push(to);
        }
    }
    let key = format!("{sender_hex}:{}", given.seq);
    let payments = app.payments();
    let paid = tokio::task::spawn_blocking(move || -> anyhow::Result<Option<(String, u64, u64, u64, u64)>> {
        let epoch = payments.epoch()?;
        let seconds = payments.epoch_seconds().unwrap_or(3600);
        for wallet in &wallets {
            let Ok(to) = wallet.parse::<orien_ledger::AccountId>() else { continue };
            if let Some(credit) = payments.credits(&to, epoch.saturating_sub(48))?.into_iter().find(|c| !c.mined && c.key == key) {
                return Ok(Some((wallet.clone(), credit.amount, credit.epoch, epoch, seconds)));
            }
        }
        Ok(None)
    })
    .await
    .map_err(|e| Failure::Broken(e.into()))?
    .map_err(|_| Failure::Unavailable("the Orien network is not answering right now; try again in a minute".into()))?;
    let Some((to, paid, paid_epoch, epoch, seconds)) = paid else {
        return Err(Failure::Refused("that payment to the owner isn't settled on the network yet".into()));
    };
    let fits: Vec<(u64, bool)> = holds
        .iter()
        .filter(|h| h.pay_to.as_ref().is_none_or(|t| *t == to))
        .filter_map(|h| paid_for(h, own, paid, paid_epoch, epoch, seconds, now()).map(|in_time| (h.price, in_time)))
        .collect();
    if fits.is_empty() {
        return Err(Failure::Refused("that payment wasn't made for this piece: it is from before you started buying it, or not its price".into()));
    }
    let agreed = fits.iter().find(|(_, in_time)| *in_time).map(|(price, _)| *price);
    // Another request may have settled during the network lookup. Recheck
    // under the same store lock as the transfer so we notify the seller once.
    let (seller, name) = {
        let store = app.store();
        let name = store.account(me)?.map(|a| a.name).unwrap_or_default();
        if store.sale_retry(&sender_hex, given.seq, me, &collection, n).map_err(refuse)? {
            return Ok(done(Some(name)));
        }
        let current = store.collectable(&collection, n, now())?;
        if current.owner != item.owner {
            return Err(Failure::Refused("the listing changed while checking the payment. Do not pay again".into()));
        }
        let seller = store.settle_collectable_sale(&collection, n, me, &sender_hex, given.seq, paid, agreed, now()).map_err(refuse)?;
        (seller, name)
    };
    app.tell(crate::push::Event {
        account: seller,
        address: None,
        body: format!("{name} bought your collectable #{n:02} for {} ORN", orn(paid)),
        kind: "collectable",
        open: json!({ "collection": collection, "collectable": n }),
    });
    Ok(done(Some(name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(store: &Store, name: &str, wallet: bool) -> i64 {
        let id = store.create_account(name, name).unwrap().id;
        if wallet {
            store
                .db
                .execute(
                    "INSERT INTO verified_wallets (account, address, amount, epoch, created, proven) VALUES (?1, ?2, 1, 1, 1, 1)",
                    params![id, format!("{:0>64}", hex::encode(name))],
                )
                .unwrap();
        }
        id
    }

    #[test]
    fn desktop_231_hold_price_survives_the_wallet_bridge_as_an_exact_number() {
        use axum::http::header::USER_AGENT;
        let mut headers = HeaderMap::new();
        for units in [1, 23_000_000_000, 23_000_000_001, MOST - 1, MOST] {
            for agent in ["orien-wallet/1.12.27", "orien-wallet/2.3.0", "orien-wallet/2.3.2"] {
                headers.insert(USER_AGENT, agent.parse().unwrap());
                assert_eq!(hold_price(&headers, units).as_u64(), Some(units));
            }
            headers.insert(USER_AGENT, "orien-wallet/2.3.1".parse().unwrap());
            let wire = json!({"price": hold_price(&headers, units)}).to_string();
            let decoded: serde_json::Value = serde_json::from_str(&wire).unwrap();
            // messages.rs::exact_units stringifies price only when is_u64().
            assert!(!decoded["price"].is_u64());
            assert_eq!(decoded["price"].as_f64(), Some(units as f64));
        }
    }

    #[test]
    fn everything_starts_with_the_house_and_off_sale() {
        let store = Store::in_memory().unwrap();
        let house = person(&store, HOUSE, true);
        let items = store.collectables_of("1", 100).unwrap();
        assert_eq!(items.len(), 35);
        assert!(items.iter().all(|i| i.owner == house && i.price.is_none()));
        assert!(store.collectables_of("9", 100).is_err());
    }

    #[test]
    fn only_the_owner_prices_and_a_wallet_is_needed() {
        let store = Store::in_memory().unwrap();
        let house = person(&store, HOUSE, true);
        let sam = person(&store, "sam", true);
        assert!(store.set_collectable_price("1", 3, sam, Some(5), 100).is_err(), "not sam's");
        assert!(store.set_collectable_price("1", 36, house, Some(5), 100).is_err(), "no such item");
        assert!(store.set_collectable_price("1", 3, house, Some(0), 100).is_err(), "free is not a price");
        store.set_collectable_price("1", 3, house, Some(5), 100).unwrap();
        assert_eq!(store.collectable("1", 3, 100).unwrap().price, Some(5));
        store.set_collectable_price("1", 3, house, None, 100).unwrap();
        assert_eq!(store.collectable("1", 3, 100).unwrap().price, None);
    }

    #[test]
    fn a_sale_moves_the_item_once_and_the_hold_keeps_others_out() {
        let store = Store::in_memory().unwrap();
        let house = person(&store, HOUSE, true);
        let amy = person(&store, "amy", true);
        let bob = person(&store, "bob", true);
        assert!(store.hold_collectable("1", 1, amy, 100).is_err(), "not for sale");
        store.set_collectable_price("1", 1, house, Some(10), 100).unwrap();
        assert!(store.hold_collectable("1", 1, house, 100).is_err(), "can't buy your own");
        assert_eq!(store.hold_collectable("1", 1, amy, 100).unwrap(), (10, 100 + HOLD_FOR));
        assert!(store.hold_collectable("1", 1, bob, 101).is_err(), "amy holds it");
        assert!(store.hold_collectable("1", 1, amy, 101).is_err(), "a retry cannot start another checkout");
        assert_eq!(store.collectable("1", 1, 100 + HOLD_FOR).unwrap().held_by, None, "retry did not extend the hold");
        assert!(store.set_collectable_price("1", 1, house, Some(1), 101).is_err(), "price is locked during a hold");
        assert!(store.complete_collectable_sale("1", 1, bob, "s", 1, 10, 102).is_err(), "bob didn't hold it");
        assert!(store.complete_collectable_sale("1", 1, amy, "s", 1, 9, 102).is_err(), "short of the price");
        assert_eq!(store.complete_collectable_sale("1", 1, amy, "s", 1, 10, 102).unwrap(), house);
        let sold = store.collectable("1", 1, 103).unwrap();
        assert_eq!((sold.owner, sold.price), (amy, None));
        assert!(store.complete_collectable_sale("1", 1, bob, "s", 1, 10, 104).is_err(), "no longer for sale");
        assert!(store.sale_retry("s", 1, amy, "1", 1).unwrap());
        assert!(store.sale_retry("s", 1, bob, "1", 1).is_err());
        assert!(store.sale_retry("s", 1, amy, "1", 2).is_err());
        assert!(!store.sale_retry("s", 2, amy, "1", 1).unwrap());
        // Amy can resell, and a lapsed hold frees the item.
        store.set_collectable_price("1", 1, amy, Some(20), 200).unwrap();
        store.hold_collectable("1", 1, bob, 300).unwrap();
        assert!(store.hold_collectable("1", 1, house, 300 + HOLD_FOR + 1).is_ok(), "bob's hold ended");
    }

    #[test]
    fn nobody_holds_more_than_three_of_a_collection() {
        let store = Store::in_memory().unwrap();
        let house = person(&store, HOUSE, true);
        let amy = person(&store, "amy", true);
        for n in 1..=4 {
            store.set_collectable_price("1", n, house, Some(10), 100).unwrap();
        }
        for n in 1..=3 {
            store.hold_collectable("1", n, amy, 100).unwrap();
            store.complete_collectable_sale("1", n, amy, "s", n as u64, 10, 101).unwrap();
        }
        assert_eq!(store.collectables_held("1", amy).unwrap(), 3);
        assert_eq!(store.collectables_held("1", house).unwrap(), 32);
        assert!(store.hold_collectable("1", 4, amy, 102).is_err(), "a fourth is refused");
    }

    #[test]
    fn what_someone_owns_is_listed() {
        let store = Store::in_memory().unwrap();
        let house = person(&store, HOUSE, true);
        let amy = person(&store, "amy", true);
        assert_eq!(store.owned_collectables(house, 100).unwrap().len(), 35);
        assert!(store.owned_collectables(amy, 100).unwrap().is_empty());
        store.set_collectable_price("1", 2, house, Some(10), 100).unwrap();
        store.hold_collectable("1", 2, amy, 100).unwrap();
        store.complete_collectable_sale("1", 2, amy, "s", 1, 10, 101).unwrap();
        assert_eq!(store.owned_collectables(amy, 102).unwrap(), vec![("1".to_string(), 2)]);
        assert_eq!(store.owned_collectables(house, 102).unwrap().len(), 34);
    }

    #[test]
    fn only_an_owner_features_and_a_sale_takes_it_down() {
        let store = Store::in_memory().unwrap();
        let house = person(&store, HOUSE, true);
        let amy = person(&store, "amy", true);
        assert!(store.feature_collectable(amy, Some(("1", 1)), 100).is_err(), "not hers");
        store.feature_collectable(house, Some(("1", 1)), 100).unwrap();
        assert_eq!(store.featured_collectable(house, 100).unwrap(), Some(("1".into(), 1)));
        store.set_collectable_price("1", 1, house, Some(10), 100).unwrap();
        store.hold_collectable("1", 1, amy, 100).unwrap();
        store.complete_collectable_sale("1", 1, amy, "s", 1, 10, 101).unwrap();
        assert_eq!(store.featured_collectable(house, 102).unwrap(), None, "sold, so it comes down");
        store.feature_collectable(amy, Some(("1", 1)), 102).unwrap();
        store.feature_collectable(amy, None, 103).unwrap();
        assert_eq!(store.featured_collectable(amy, 103).unwrap(), None);
    }

    #[test]
    fn only_a_payment_made_for_the_buyers_own_hold_counts() {
        let hold = Hold { price: 10, at: 10_000, epoch: Some(50), pay_to: None };
        let fits = |own, amount, paid| paid_for(&hold, own, amount, paid, 52, 3600, 17_000);
        assert_eq!(fits(false, 10, 49), None, "from before the hold");
        assert_eq!(fits(true, 10, 49), None, "even from the buyer's own wallet");
        assert_eq!(fits(false, 10, 50), Some(true));
        assert_eq!(fits(false, 10, 51), Some(true));
        assert_eq!(fits(false, 10, 52), Some(false), "late: only today's price counts");
        assert_eq!(fits(false, 11, 50), None, "an unlinked wallet pays the exact price");
        assert_eq!(fits(true, 11, 50), Some(true));
        assert_eq!(fits(true, 9, 50), None);
        // Without its epoch, a hold from two hours ago reaches back three.
        let old = Hold { epoch: None, ..hold.clone() };
        assert_eq!(paid_for(&old, false, 10, 48, 52, 3600, 17_200), None);
        assert_eq!(paid_for(&old, false, 10, 49, 52, 3600, 17_200), Some(true));
    }

    #[test]
    fn a_buyer_who_paid_in_time_gets_it_after_the_hold_ends() {
        let store = Store::in_memory().unwrap();
        let house = person(&store, HOUSE, true);
        let (amy, bob) = (person(&store, "amy", true), person(&store, "bob", true));
        store.set_collectable_price("1", 1, house, Some(10), 100).unwrap();
        store.hold_collectable("1", 1, amy, 100).unwrap();
        store.hold_epoch("1", 1, amy, 100, 7).unwrap();
        let holds = store.collectable_holds("1", 1, amy, house).unwrap();
        assert_eq!((holds.len(), holds[0].price, holds[0].epoch), (1, 10, Some(7)));
        assert_eq!(holds[0].pay_to.as_deref(), Some(format!("{:0>64}", hex::encode(HOUSE)).as_str()));
        assert!(store.collectable_holds("1", 1, bob, house).unwrap().is_empty());
        // The hold can no longer be paid for and the owner takes it off sale, then asks
        // more: the price paid stands for a buyer who paid in time and says so late.
        let later = 100 + 2 * 3600;
        let price = |price, at| store.price_collectable("1", 1, house, price, Some(9), 3600, at);
        price(None, later).unwrap();
        assert!(store.complete_collectable_sale("1", 1, amy, "s", 1, 10, later).is_err());
        price(Some(50), later).unwrap();
        assert!(store.complete_collectable_sale("1", 1, amy, "s", 1, 10, later).is_err(), "paid late: today's price");
        assert_eq!(store.settle_collectable_sale("1", 1, amy, "s", 1, 10, Some(10), later).unwrap(), house);
        assert_eq!(store.collectable("1", 1, later).unwrap().owner, amy);
    }

    #[test]
    fn a_price_stays_while_a_hold_can_still_be_paid_for_and_then_its_the_owners_turn() {
        let store = Store::in_memory().unwrap();
        let house = person(&store, HOUSE, true);
        let (amy, bob) = (person(&store, "amy", true), person(&store, "bob", true));
        store.set_collectable_price("1", 1, house, Some(10), 1_000).unwrap();
        store.hold_collectable("1", 1, amy, 1_000).unwrap();
        store.hold_epoch("1", 1, amy, 1_000, 7).unwrap();
        let price = |price, epoch, at| store.price_collectable("1", 1, house, price, epoch, 3600, at).map_err(|e| e.to_string());
        // The hold is over, but a payment in epoch 8 still counts at its price.
        let ended = 1_000 + HOLD_FOR + 1;
        for (asked, epoch) in [(Some(50), Some(7)), (None, Some(8)), (None, None)] {
            assert!(price(asked, epoch, ended).unwrap_err().contains("payment can still arrive"));
        }
        assert_eq!(store.collectable("1", 1, ended).unwrap().price, Some(10));
        // Nobody new starts buying it, so the owner isn't kept waiting for ever.
        assert!(store.hold_collectable("1", 1, bob, ended).unwrap_err().to_string().contains("about to change"));
        let hold = store.collectable_holds("1", 1, amy, house).unwrap().remove(0);
        assert_eq!(paid_for(&hold, true, 10, 9, 9, 3600, ended), Some(false), "in epoch 9 its price no longer counts");
        price(Some(50), Some(9), ended).unwrap();
        assert_eq!(store.hold_collectable("1", 1, bob, ended).unwrap().0, 50, "on sale again at once");
        // An owner who never comes back doesn't keep it off the market.
        assert!(price(None, Some(9), ended + 60).is_err());
        assert!(store.hold_collectable("1", 1, amy, ended + 60 + 5 * 3600).is_ok());
        // With no epoch kept, three hours cover any that `paid_for` allows.
        let old = Hold { price: 10, at: 0, epoch: None, pay_to: None };
        assert_eq!(payable_until(&old, Some(9), 3600, 3 * 3600 - 1), Some(3 * 3600));
        assert_eq!(payable_until(&old, Some(9), 3600, 3 * 3600), None);
    }

    #[test]
    fn holds_from_before_they_were_kept_are_carried_over() {
        let store = Store::in_memory().unwrap();
        let house = person(&store, HOUSE, true);
        let amy = person(&store, "amy", true);
        store.set_collectable_price("1", 1, house, Some(10), 5_000).unwrap();
        store.hold_collectable("1", 1, amy, 5_000).unwrap();
        store.db.execute("DROP TABLE collectable_holds", []).unwrap();
        store.create_collectable_tables().unwrap();
        store.create_collectable_tables().unwrap();
        let holds = store.collectable_holds("1", 1, amy, house).unwrap();
        assert_eq!(holds, [Hold { price: 10, at: 5_000, epoch: None, pay_to: None }]);
    }

    #[test]
    fn a_payment_pays_for_one_sale_only() {
        let store = Store::in_memory().unwrap();
        let house = person(&store, HOUSE, true);
        let amy = person(&store, "amy", true);
        store.set_collectable_price("1", 1, house, Some(10), 100).unwrap();
        store.set_collectable_price("1", 2, house, Some(10), 100).unwrap();
        store.hold_collectable("1", 1, amy, 100).unwrap();
        store.hold_collectable("1", 2, amy, 100).unwrap();
        store.complete_collectable_sale("1", 1, amy, "s", 1, 10, 101).unwrap();
        assert!(store.complete_collectable_sale("1", 2, amy, "s", 1, 10, 102).is_err(), "same payment twice");
    }
}
