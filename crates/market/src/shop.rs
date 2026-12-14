//! The Rays shop: name colours, fonts and sizes, avatar frames, chat bubble
//! skins, emblems and profile effects, bought with Rays and worn for everyone
//! to see.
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
//! A few accounts (see `FREE`) own every item without paying, and have no
//! daily limit on buying or gifting.

use std::sync::Arc;

use anyhow::{Result, bail, ensure};
use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::api::{App, Failure, refused};
use crate::rays::RAY;
use crate::store::{Store, now};

const DAY: u64 = 24 * 3600;

/// Purchases, gifts included, one account may make in a UTC day. The free
/// accounts have no limit.
pub const BUYS_A_DAY: i64 = 20;
/// Gifts one account may send in a UTC day, but for the free accounts.
pub const GIFTS_A_DAY: i64 = 5;

/// The accounts, by name, that own everything in the shop for free. They
/// are written down by id the first time the shop starts, so a later
/// rename can't hand the privilege to someone else.
pub const FREE: [&str; 2] = ["cyph3r", "spaceface"];

/// Where an item is worn. A name has three: its colour, font and size.
pub const SLOTS: [&str; 7] = ["name", "font", "size", "frame", "bubble", "emblem", "effect"];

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
    // Name colours: solid, gradient, metal, shimmering, neon and animated.
    item("name-ember", "name", 60), item("name-sunrise", "name", 60), item("name-mint", "name", 60),
    item("name-lagoon", "name", 60), item("name-sky", "name", 60), item("name-iris", "name", 60),
    item("name-orchid", "name", 60), item("name-rose", "name", 60), item("name-coral", "name", 60),
    item("name-pearl", "name", 60), item("name-sage", "name", 60), item("name-sand", "name", 60),
    item("name-lime", "name", 60), item("name-gold", "name", 60), item("name-peach", "name", 60),
    item("name-lilac", "name", 60), item("name-ice", "name", 60), item("name-cherry", "name", 60),
    item("name-jade", "name", 60), item("name-cobalt", "name", 60), item("name-dawn", "name", 150),
    item("name-lagoon-glass", "name", 150), item("name-grove", "name", 150), item("name-dusk", "name", 150),
    item("name-solar", "name", 150), item("name-glacier", "name", 150), item("name-bloom", "name", 150),
    item("name-nebula", "name", 150), item("name-sunset", "name", 150), item("name-tropic", "name", 150),
    item("name-candy", "name", 150), item("name-citrus", "name", 150), item("name-deep-sea", "name", 150),
    item("name-peach-fizz", "name", 150), item("name-mojito", "name", 150), item("name-twilight", "name", 150),
    item("name-gold-leaf", "name", 300), item("name-chrome", "name", 300), item("name-rose-gold", "name", 300),
    item("name-copper", "name", 300), item("name-aurora", "name", 400), item("name-ember-shimmer", "name", 400),
    item("name-prism", "name", 400), item("name-ocean", "name", 400), item("name-candy-shimmer", "name", 400),
    item("name-toxic", "name", 400), item("name-neon-pink", "name", 500), item("name-neon-lime", "name", 500),
    item("name-neon-cyan", "name", 500), item("name-glitch", "name", 600), item("name-inferno", "name", 600),
    item("name-plasma", "name", 600), item("name-holo", "name", 600), item("name-starlight", "name", 600),
    // Name fonts.
    item("font-orbitron", "font", 200), item("font-audiowide", "font", 200), item("font-michroma", "font", 200),
    item("font-unbounded", "font", 200), item("font-arcade", "font", 200), item("font-terminal", "font", 200),
    item("font-bungee", "font", 200), item("font-righteous", "font", 200), item("font-mono", "font", 200),
    item("font-pacifico", "font", 200), item("font-caveat", "font", 200), item("font-graffiti", "font", 200),
    item("font-playfair", "font", 200), item("font-cinzel", "font", 200), item("font-fraktur", "font", 200),
    item("font-glitch", "font", 200),
    // Bigger names.
    item("size-larger", "size", 200), item("size-largest", "size", 500),
    // Avatar frames.
    item("frame-sunlight", "frame", 80), item("frame-mint", "frame", 80), item("frame-iris", "frame", 80),
    item("frame-rose", "frame", 80), item("frame-sky", "frame", 80), item("frame-coral", "frame", 80),
    item("frame-lime", "frame", 80), item("frame-gold", "frame", 80), item("frame-pearl", "frame", 80),
    item("frame-orchid", "frame", 80), item("frame-dawn", "frame", 120), item("frame-lagoon", "frame", 120),
    item("frame-dusk", "frame", 120), item("frame-grove", "frame", 120), item("frame-day-night", "frame", 120),
    item("frame-mint-iris", "frame", 120), item("frame-bezel", "frame", 150), item("frame-segments", "frame", 150),
    item("frame-crosshair", "frame", 150), item("frame-hexagon", "frame", 150), item("frame-notched", "frame", 150),
    item("frame-octagon", "frame", 150), item("frame-diamond", "frame", 150), item("frame-shield", "frame", 150),
    item("frame-seal", "frame", 150), item("frame-orbit", "frame", 250), item("frame-flare", "frame", 250),
    item("frame-aurora", "frame", 250), item("frame-frost", "frame", 250), item("frame-neon", "frame", 250),
    item("frame-toxic", "frame", 250), item("frame-eclipse", "frame", 400), item("frame-prism", "frame", 400),
    item("frame-binary", "frame", 400), item("frame-pulsar", "frame", 400), item("frame-ringed", "frame", 400),
    item("frame-halo", "frame", 400), item("frame-glitch", "frame", 400), item("frame-hex-prism", "frame", 400),
    item("frame-black-hole", "frame", 800), item("frame-galaxy", "frame", 800), item("frame-inferno", "frame", 800),
    item("frame-supernova", "frame", 1000),
    // Chat bubble skins.
    item("bubble-grove", "bubble", 100), item("bubble-lagoon", "bubble", 100), item("bubble-ember", "bubble", 100),
    item("bubble-iris", "bubble", 100), item("bubble-rose", "bubble", 100), item("bubble-sky", "bubble", 100),
    item("bubble-gold", "bubble", 100), item("bubble-orchid", "bubble", 100), item("bubble-coral", "bubble", 100),
    item("bubble-slate", "bubble", 100), item("bubble-dawn", "bubble", 150), item("bubble-lagoon-glass", "bubble", 150),
    item("bubble-dusk", "bubble", 150), item("bubble-grove-glow", "bubble", 150), item("bubble-sunset", "bubble", 150),
    item("bubble-mint-ice", "bubble", 150), item("bubble-edge", "bubble", 200), item("bubble-halo", "bubble", 200),
    item("bubble-graph", "bubble", 200), item("bubble-lines", "bubble", 200), item("bubble-dots", "bubble", 200),
    item("bubble-scanlines", "bubble", 200), item("bubble-zigzag", "bubble", 200),
    item("bubble-starfield", "bubble", 200), item("bubble-checker", "bubble", 200), item("bubble-sweep", "bubble", 400),
    item("bubble-sunrise", "bubble", 400), item("bubble-aurora", "bubble", 400), item("bubble-neon", "bubble", 400),
    item("bubble-rainbow", "bubble", 400), item("bubble-twinkle", "bubble", 400),
    item("bubble-data-rain", "bubble", 400), item("bubble-lava", "bubble", 400), item("bubble-galaxy", "bubble", 800),
    item("bubble-holo", "bubble", 800), item("bubble-gold-leaf", "bubble", 800),
    // Emblems on profiles: star signs, planets, elements, solids, animated ones.
    item("sign-aries", "emblem", 100), item("sign-taurus", "emblem", 100), item("sign-gemini", "emblem", 100),
    item("sign-cancer", "emblem", 100), item("sign-leo", "emblem", 100), item("sign-virgo", "emblem", 100),
    item("sign-libra", "emblem", 100), item("sign-scorpio", "emblem", 100), item("sign-sagittarius", "emblem", 100),
    item("sign-capricorn", "emblem", 100), item("sign-aquarius", "emblem", 100), item("sign-pisces", "emblem", 100),
    item("planet-sun", "emblem", 100), item("planet-moon", "emblem", 100), item("planet-mercury", "emblem", 100),
    item("planet-venus", "emblem", 100), item("planet-mars", "emblem", 100), item("planet-jupiter", "emblem", 100),
    item("planet-saturn", "emblem", 100), item("planet-uranus", "emblem", 100), item("planet-neptune", "emblem", 100),
    item("planet-pluto", "emblem", 100), item("element-fire", "emblem", 80), item("element-water", "emblem", 80),
    item("element-air", "emblem", 80), item("element-earth", "emblem", 80), item("solid-tetrahedron", "emblem", 150),
    item("solid-cube", "emblem", 150), item("solid-octahedron", "emblem", 150),
    item("solid-dodecahedron", "emblem", 150), item("solid-icosahedron", "emblem", 150),
    item("solid-merkaba", "emblem", 150), item("living-orbit", "emblem", 300), item("living-pulsar", "emblem", 300),
    item("living-comet", "emblem", 300), item("living-eclipse", "emblem", 300),
    // Profile effects, over the top of a profile.
    item("effect-snowfall", "effect", 300), item("effect-confetti", "effect", 300),
    item("effect-petals", "effect", 300), item("effect-fireflies", "effect", 400), item("effect-embers", "effect", 400),
    item("effect-starfall", "effect", 400), item("effect-data-rain", "effect", 400),
    item("effect-aurora", "effect", 500), item("effect-sunbeams", "effect", 500),
    item("effect-ray-shower", "effect", 500), item("effect-warp", "effect", 800),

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
            "eligible": free || self.rays_why_not(account)?.is_none(),
        }))
    }

    /// Why `account` can't send `owner` a gift, if it can't.
    fn shop_gift_refusal(&self, account: i64, owner: i64) -> Result<Option<&'static str>> {
        Ok(if self.room_bot_id()? == Some(owner) {
            Some("OrienBot doesn't take gifts")
        } else if self.is_suspended(owner)? {
            Some("that account can't take gifts right now")
        } else if self.account(owner)?.is_none() {
            Some("there is nobody by that name")
        } else if self.blocked_either(account, owner)? {
            Some("you can't send gifts to this person")
        } else {
            None
        })
    }

    /// What `owner` already has, for `account` picking a gift for them:
    /// those can't be given again. The free accounts have everything.
    pub fn shop_gift_for(&self, account: i64, owner: i64) -> Result<Value> {
        ensure!(owner != account, "that's you");
        if let Some(reason) = self.shop_gift_refusal(account, owner)? {
            bail!(reason);
        }
        let owned: Vec<String> = if self.shop_free(owner)? {
            ITEMS.iter().map(|item| item.id.to_string()).collect()
        } else {
            let mut query = self.db.prepare("SELECT item FROM shop_owned WHERE account = ?1")?;
            let mut owned: Vec<String> = query.query_map([owner], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            owned.retain(|id| find(id).is_some());
            owned
        };
        Ok(json!({ "owned": owned }))
    }

    /// Buys `id` for `account`, or for `to` as a gift. Gives the shop again.
    pub fn shop_buy(&self, account: i64, id: &str, to: Option<i64>, at: u64) -> Result<Value> {
        let Some(item) = find(id) else { bail!("that item isn't in the shop") };
        let free = self.shop_free(account)?;
        // The free accounts spend no Rays, so earning them doesn't matter.
        if !free && let Some(reason) = self.rays_why_not(account)? {
            bail!("You can't shop right now: {reason}.");
        }
        let owner = to.unwrap_or(account);
        if owner != account {
            if let Some(reason) = self.shop_gift_refusal(account, owner)? {
                bail!(reason);
            }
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
        if !free {
            let bought: i64 = self.db.query_row("SELECT COUNT(*) FROM shop_owned WHERE giver = ?1 AND at >= ?2", params![account, since], |r| r.get(0))?;
            ensure!(bought < BUYS_A_DAY, "That's the most you can buy today. Try again tomorrow.");
        }
        if owner != account && !free {
            let gifts: i64 = self.db.query_row(
                "SELECT COUNT(*) FROM shop_owned WHERE giver = ?1 AND account != ?1 AND at >= ?2",
                params![account, since],
                |r| r.get(0),
            )?;
            ensure!(gifts < GIFTS_A_DAY, "That's the most gifts you can send today. Try again tomorrow.");
        }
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

/// What someone already owns, while picking a gift for them. Nobody to you
/// (blocked either way, suspended, OrienBot) is not found, as for a profile.
pub(crate) async fn gift_for(State(app): State<Arc<App>>, headers: HeaderMap, Path(owner): Path<i64>) -> Result<Response, Failure> {
    let id = app.signed_in(&headers)?;
    let store = app.store();
    if owner == id || store.shop_gift_refusal(id, owner)?.is_some() {
        return Err(Failure::NotFound);
    }
    let owned = store.shop_gift_for(id, owner).map_err(refused)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(owned)).into_response())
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
            assert!(item.id.starts_with(match item.slot {
                "name" => "name-",
                "font" => "font-",
                "size" => "size-",
                "frame" => "frame-",
                "bubble" => "bubble-",
                "emblem" => "",
                _ => "effect-",
            }));
        }
        assert_eq!(ITEMS.iter().filter(|i| i.id.starts_with("sign-")).count(), 12);
        for slot in SLOTS {
            assert!(ITEMS.iter().any(|i| i.slot == slot), "nothing for {slot}");
        }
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
    fn a_name_wears_its_colour_font_and_size_together() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        give(&store, maya, 1300);
        for id in ["name-neon-pink", "font-orbitron", "size-larger", "effect-snowfall"] {
            store.shop_buy(maya, id, None, now()).unwrap();
        }
        assert_eq!(
            store.look(maya).unwrap(),
            json!({ "name": "name-neon-pink", "font": "font-orbitron", "size": "size-larger", "effect": "effect-snowfall" })
        );
        assert_eq!(store.shop(maya).unwrap()["balance"], 100.0);
        assert!(store.shop_wear(maya, "font", Some("size-larger")).is_err(), "wrong slot");
        store.shop_wear(maya, "size", None).unwrap();
        assert!(store.look(maya).unwrap().get("size").is_none());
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
        // And no daily limit on them.
        for sign in ["sign-aries", "sign-taurus", "sign-gemini", "sign-cancer", "sign-leo", "sign-virgo", "sign-libra"] {
            store.shop_buy(cypher, sign, Some(maya), now()).unwrap();
        }
        // Renaming later doesn't move the privilege.
        store.db.execute("UPDATE accounts SET name = 'cyph3r-old' WHERE id = ?1", [cypher]).unwrap();
        store.db.execute("UPDATE accounts SET name = 'cyph3r' WHERE id = ?1", [maya]).unwrap();
        assert!(store.shop_free(cypher).unwrap() && !store.shop_free(maya).unwrap());
    }

    #[test]
    fn the_free_accounts_gift_without_earning_rays() {
        let store = Store::in_memory().unwrap();
        // No verified wallet, so no Rays: the free account still gives.
        let cypher = store.create_account("cyph3r", "cyph3r").unwrap().id;
        let _face = signed_up(&store, "spaceface");
        let abc = signed_up(&store, "abc");
        assert_eq!(store.shop(cypher).unwrap()["eligible"], true);
        for id in ["name-inferno", "font-caveat", "frame-supernova", "bubble-galaxy", "living-comet", "effect-warp"] {
            store.shop_buy(cypher, id, Some(abc), now()).unwrap();
        }
        assert_eq!(store.shop(abc).unwrap()["items"].as_array().unwrap().iter().filter(|i| i["gift_from"] == "cyph3r").count(), 6);
    }

    #[test]
    fn a_gift_shows_what_they_already_have() {
        let store = Store::in_memory().unwrap();
        let cypher = signed_up(&store, "cyph3r");
        let face = signed_up(&store, "spaceface");
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        give(&store, sam, 100);
        store.shop_buy(sam, "sign-leo", None, now()).unwrap();
        store.shop_buy(cypher, "frame-prism", Some(sam), now()).unwrap();
        let mut owned = store.shop_gift_for(maya, sam).unwrap()["owned"].as_array().unwrap().clone();
        owned.sort_by_key(|v| v.as_str().unwrap().to_string());
        assert_eq!(owned, vec![json!("frame-prism"), json!("sign-leo")]);
        // Giving it again is refused, in words the app can tell apart.
        let again = store.shop_buy(cypher, "frame-prism", Some(sam), now()).unwrap_err().to_string();
        assert!(again.contains("They already own"), "{again}");
        // The free accounts have everything, so nothing is left to give them.
        assert_eq!(store.shop_gift_for(maya, face).unwrap()["owned"].as_array().unwrap().len(), ITEMS.len());
        // Not for yourself, nor across a block.
        assert!(store.shop_gift_for(sam, sam).is_err());
        store.block_account(sam, maya, true).unwrap();
        assert!(store.shop_gift_for(maya, sam).is_err());
        assert!(store.shop_buy(maya, "sign-virgo", Some(sam), now()).is_err());
    }
}
