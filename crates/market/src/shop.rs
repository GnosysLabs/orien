//! The Rays shop: name colours, fonts and sizes, avatar frames, chat bubble
//! skins, emblems and profile effects, bought with Rays and worn for everyone
//! to see. Outfits for an Orien (the AI pet, pets.rs) sell here too: a hat,
//! something on its face, at its neck, on its back and around it. Its owner
//! buys and wears them, and the Orien shows them wherever it appears. The
//! Orien sticker pack sells here too, and is kept rather than worn: its
//! stickers, of the owner's own Orien, are sent in chats (stickers.rs).
//!
//! Everything bought is kept for good, and can be worn or taken off any
//! time. One item is worn in each slot. Anyone may buy an item for someone
//! else; the receiver can wear it or not. Rays never move between people:
//! only items do, and items can't be cashed out.
//!
//! Send effects (confetti, starfall, supernova) are kept, never worn: the
//! sender picks one they own for a message as it's sent, and everyone in
//! that chat sees it play when the message lands (see `send_effect`).
//!
//! A purchase takes settled Rays only,
//! so faked activity that gets deleted is dropped before it can buy
//! anything. Rays go only here and to an Orien's adoption and food
//! (pets.rs): they are never paid in ORN.
//!
//! The server only knows item ids and prices. The apps hold the art, and
//! draw an id they don't know as nothing.
//!
//! A few accounts (see `FREE`) own every item without paying, and have no
//! daily limit on buying or gifting.
//!
//! Items can be paid in ORN too, at one ORN for each Ray of the price, so
//! Rays earned by taking part are the better deal. The app first asks for an
//! order naming the items, the paying wallet (one of the account's verified
//! wallets) and the number the payment will have, then pays the order's ORN
//! to the Orien Rays wallet, the shop's own. Once the network shows that
//! payment the items are given, here or in the Rays watcher (rays.rs) if the
//! app is gone by then. An item that can no longer be given (they got it meanwhile, or
//! blocked the giver) is paid back to the paying wallet. ORN purchases have
//! no daily limit.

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
use crate::store::{Store, now, orien_address, orn};

const DAY: u64 = 24 * 3600;
/// ORN's smallest units in one ORN, which is what one Ray of price costs.
pub const UNIT: u64 = 1_000_000_000;
/// Most items in one ORN order.
pub const BASKET: usize = 20;
/// An ORN order whose payment the network never shows is dropped after
/// this. The app pays at once after ordering, so this only clears orders
/// reviewed and never paid.
pub const ORDER_FOR: u64 = 3 * DAY;

/// Purchases, gifts included, one account may make in a UTC day. The free
/// accounts have no limit.
pub const BUYS_A_DAY: i64 = 20;
/// Gifts one account may send in a UTC day, but for the free accounts.
pub const GIFTS_A_DAY: i64 = 5;

/// The accounts, by name, that own everything in the shop for free. They
/// are written down by id the first time the shop starts, so a later
/// rename can't hand the privilege to someone else.
pub const FREE: [&str; 2] = ["cyph3r", "spaceface"];

/// Where an item is worn. A name has three: its colour, font and size. Five
/// are the owner's Orien's. The last two are skins: for the lucky wheel the
/// owner spins and the red envelopes they send.
pub const SLOTS: [&str; 14] =
    ["name", "font", "size", "frame", "bubble", "emblem", "effect", "hat", "face", "neck", "back", "aura", "wheel", "envelope"];
/// What an Orien wears, worn through its owner's account and never part of
/// the owner's own look.
pub const OUTFIT: [&str; 5] = ["hat", "face", "neck", "back", "aura"];
/// Kinds of item that are kept, never worn, so never one of `SLOTS`: send
/// effects, picked for a message as it's sent, and sticker packs, sent in
/// chats (stickers.rs).
pub const KEPT: [&str; 2] = ["send", "stickers"];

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
    // Send effects: kept, and picked for a message as it's sent (never worn).
    item("send-confetti", "send", 150), item("send-starfall", "send", 150), item("send-supernova", "send", 150),
    // Outfits for your Orien.
    item("hat-party", "hat", 80), item("hat-beanie", "hat", 120), item("hat-flowers", "hat", 200),
    item("hat-crown", "hat", 400), item("hat-wizard", "hat", 250), item("hat-halo", "hat", 300),
    item("face-glasses", "face", 100), item("face-mask", "face", 120), item("face-shades", "face", 150),
    item("face-stars", "face", 180), item("face-monocle", "face", 200), item("face-visor", "face", 250),
    item("neck-bow", "neck", 80), item("neck-scarf", "neck", 100), item("neck-bell", "neck", 120),
    item("neck-pearls", "neck", 200), item("neck-pendant", "neck", 250), item("neck-medal", "neck", 300),
    item("back-backpack", "back", 150), item("back-cape", "back", 300), item("back-bat", "back", 350),
    item("back-fairy", "back", 400), item("back-jetpack", "back", 450), item("back-feathers", "back", 500),
    item("aura-notes", "aura", 250), item("aura-hearts", "aura", 250), item("aura-sparkles", "aura", 300),
    item("aura-moon", "aura", 350), item("aura-blocks", "aura", 400),
    // Lucky wheel skins: everyone sees them on the owner's wins in the chat.
    item("wheel-pastel", "wheel", 200), item("wheel-jade", "wheel", 200), item("wheel-midnight", "wheel", 250),
    item("wheel-neon", "wheel", 300), item("wheel-chrome", "wheel", 400), item("wheel-galaxy", "wheel", 500),
    // Red envelope skins: an envelope keeps the one it was sent in.
    item("envelope-jade", "envelope", 200), item("envelope-midnight", "envelope", 200),
    item("envelope-sakura", "envelope", 250), item("envelope-aurora", "envelope", 300),
    item("envelope-gold", "envelope", 400), item("envelope-galaxy", "envelope", 500),
    // Sticker packs, sent in chats.
    item("stickers-orien", "stickers", 300),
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
             CREATE TABLE IF NOT EXISTS shop_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             -- Purchases paid in ORN: what for, and the payment that pays.
             CREATE TABLE IF NOT EXISTS shop_orders (
                 id INTEGER PRIMARY KEY,
                 -- Who pays, and who gets the items: the same, or a gift's receiver.
                 -- Not linked to accounts, so a refund outlives a deleted account.
                 account INTEGER NOT NULL,
                 owner INTEGER NOT NULL,
                 -- The item ids, and what each costs in ORN's smallest units, as JSON lists.
                 items TEXT NOT NULL,
                 prices TEXT NOT NULL,
                 -- The paying wallet and the number its payment has.
                 payer TEXT NOT NULL,
                 seq INTEGER NOT NULL,
                 -- ORN to pay, in the smallest units.
                 amount INTEGER NOT NULL,
                 created INTEGER NOT NULL,
                 -- The network's epoch when it was made.
                 epoch INTEGER NOT NULL,
                 -- waiting (for the payment), done, refunded (nothing could be
                 -- given, all paid back) or expired (never paid).
                 status TEXT NOT NULL DEFAULT 'waiting',
                 -- What the network showed paid, and when.
                 paid INTEGER,
                 settled INTEGER,
                 UNIQUE (payer, seq)
             );
             CREATE INDEX IF NOT EXISTS shop_orders_by_status ON shop_orders(status);
             -- ORN paid back for items that couldn't be given, sent from the Rays wallet.
             CREATE TABLE IF NOT EXISTS shop_refunds (
                 id INTEGER PRIMARY KEY,
                 shop_order INTEGER NOT NULL UNIQUE REFERENCES shop_orders(id),
                 wallet TEXT NOT NULL,
                 amount INTEGER NOT NULL,
                 epoch INTEGER NOT NULL,
                 created INTEGER NOT NULL,
                 tried INTEGER,
                 outcome TEXT,
                 sequence INTEGER UNIQUE
             );",
        )?;
        let has: bool =
            self.db.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('shop_owned') WHERE name = 'orn'", [], |r| r.get(0))?;
        if !has {
            // ORN paid for an item, in the smallest units; null when Rays paid.
            self.db.execute("ALTER TABLE shop_owned ADD COLUMN orn INTEGER", [])?;
        }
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

    pub(crate) fn shop_owns(&self, account: i64, item: &str) -> Result<bool> {
        if self.shop_free(account)? {
            return Ok(true);
        }
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM shop_owned WHERE account = ?1 AND item = ?2)",
            params![account, item],
            |r| r.get(0),
        )?)
    }

    /// The send effect `account` picked for a message, checked before the
    /// message is posted: none, or one in the shop that they own (the free
    /// accounts own them all). Gives its id. Sending spends no Rays.
    pub fn send_effect(&self, account: i64, id: Option<&str>) -> Result<Option<&'static str>> {
        let Some(id) = id.map(str::trim).filter(|id| !id.is_empty()) else { return Ok(None) };
        let Some(item) = find(id).filter(|item| item.slot == "send") else { bail!("That effect isn't in the shop.") };
        ensure!(self.shop_owns(account, item.id)?, "You don't have that effect yet.");
        Ok(Some(item.id))
    }

    /// What `account` wears, for everyone to see: an object with a key per
    /// slot worn, or null when nothing is (or the account is suspended).
    /// Its Orien's outfit isn't part of it (see `outfit`).
    pub fn look(&self, account: i64) -> Result<Value> {
        self.worn(account, false)
    }

    /// What `owner`'s Orien wears: an object with a key per outfit slot
    /// worn, or null.
    pub fn outfit(&self, owner: i64) -> Result<Value> {
        self.worn(owner, true)
    }

    fn worn(&self, account: i64, outfit: bool) -> Result<Value> {
        let mut query = self.db.prepare_cached(
            "SELECT slot, item FROM shop_worn WHERE account = ?1 AND account NOT IN (SELECT account FROM suspended)",
        )?;
        let worn: Map<String, Value> = query
            .query_map([account], |r| Ok((r.get::<_, String>(0)?, Value::String(r.get(1)?))))?
            // Keep purchase history, but never send retired outfits to older clients.
            // Kept items (send effects) are never worn.
            .filter(|row| row.as_ref().map_or(true, |(slot, id)| {
                OUTFIT.contains(&slot.as_str()) == outfit && !KEPT.contains(&slot.as_str()) && (!outfit || id.as_str().and_then(find).is_some())
            }))
            .collect::<rusqlite::Result<_>>()?;
        Ok(if worn.is_empty() { Value::Null } else { Value::Object(worn) })
    }

    /// What the account called `name` wears (names are unique in any case),
    /// or null when no account has that name.
    pub fn look_named(&self, name: &str) -> Result<Value> {
        let id: Option<i64> = self
            .db
            .prepare_cached("SELECT id FROM accounts WHERE lower(name) = lower(?1)")?
            .query_row([name], |r| r.get(0))
            .optional()?;
        match id {
            Some(id) => self.look(id),
            None => Ok(Value::Null),
        }
    }

    /// Puts what each person wears beside them, in an answer that names
    /// people without saying it (the chat list's faces, notifications, group
    /// members, red envelope claims): every object with a `name` and a
    /// `picture` but no `look` gets one, found by its `id` if it has one,
    /// else by its name.
    pub fn dress(&self, value: &mut Value) -> Result<()> {
        let mut seen: std::collections::HashMap<String, Value> = std::collections::HashMap::new();
        self.dress_with(value, &mut seen, 0)
    }

    fn dress_with(&self, value: &mut Value, seen: &mut std::collections::HashMap<String, Value>, depth: usize) -> Result<()> {
        if depth > 8 {
            return Ok(());
        }
        match value {
            Value::Array(items) => {
                for item in items {
                    self.dress_with(item, seen, depth + 1)?;
                }
            }
            Value::Object(object) => {
                if !object.contains_key("look")
                    && object.contains_key("picture")
                    && let Some(name) = object.get("name").and_then(Value::as_str)
                {
                    let id = object.get("id").and_then(Value::as_i64);
                    let key = match id {
                        Some(id) => format!("#{id}"),
                        None => name.to_lowercase(),
                    };
                    let look = match seen.get(&key) {
                        Some(look) => look.clone(),
                        None => {
                            let look = match id {
                                Some(id) => self.look(id)?,
                                None => self.look_named(name)?,
                            };
                            seen.insert(key, look.clone());
                            look
                        }
                    };
                    object.insert("look".into(), look);
                }
                for (key, child) in object.iter_mut() {
                    if key != "look" && (child.is_array() || child.is_object()) {
                        self.dress_with(child, seen, depth + 1)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Rays `account` can spend now: settled ones.
    pub(crate) fn shop_balance(&self, account: i64) -> Result<i64> {
        Ok(self
            .db
            .query_row("SELECT carry FROM rays_balances WHERE account = ?1", [account], |r| r.get(0))
            .optional()?
            .unwrap_or(0))
    }

    /// Rays of `account` still on hold, for the shop to say so.
    pub(crate) fn shop_on_hold(&self, account: i64) -> Result<i64> {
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
        // Their Orien, for the Outfits tab to dress.
        let orien = self.pet(account)?.map(|pet| json!({ "seed": pet.seed, "stage": crate::pets::stage(pet.fed_days).0, "name": pet.name }));
        Ok(json!({
            "items": items,
            "worn": self.look(account)?,
            "outfit": self.outfit(account)?,
            "orien": orien,
            "balance": balance as f64 / RAY as f64,
            "on_hold": self.shop_on_hold(account)? as f64 / RAY as f64,
            "free": free,
            "eligible": free || self.rays_why_not(account)?.is_none(),
            "orn": self.shop_orn(account)?,
        }))
    }

    /// Paying in ORN, as `account` sees it: where the ORN goes (null while
    /// the Rays wallet isn't known yet) and which of its wallets may pay.
    fn shop_orn(&self, account: i64) -> Result<Value> {
        let mut query = self.db.prepare_cached(
            "SELECT address FROM verified_wallets WHERE account = ?1 AND proven IS NOT NULL ORDER BY address",
        )?;
        let wallets: Vec<String> = query.query_map([account], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(json!({ "to": crate::rays::WALLET.get(), "per_ray": "1", "wallets": wallets }))
    }

    /// Why `account` can't send `owner` a gift, if it can't.
    fn shop_gift_refusal(&self, account: i64, owner: i64) -> Result<Option<&'static str>> {
        Ok(if self.room_bot_id()? == Some(owner) {
            Some("OrienBot doesn't take gifts")
        } else if self.pet_of_account(owner)?.is_some() {
            Some("Oriens don't take gifts")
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
        if let Some(reason) = self.shop_cant_have(account, owner, id)? {
            bail!(reason);
        }
        let since = (at / DAY * DAY) as i64;
        if !free {
            // Only what Rays paid counts: ORN purchases have no daily limit.
            let bought: i64 = self.db.query_row(
                "SELECT COUNT(*) FROM shop_owned WHERE giver = ?1 AND at >= ?2 AND orn IS NULL",
                params![account, since],
                |r| r.get(0),
            )?;
            ensure!(bought < BUYS_A_DAY, "That's the most you can buy today. Try again tomorrow.");
        }
        if owner != account && !free {
            let gifts: i64 = self.db.query_row(
                "SELECT COUNT(*) FROM shop_owned WHERE giver = ?1 AND account != ?1 AND at >= ?2 AND orn IS NULL",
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
                "You need {} more settled Rays for this.",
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
        // Bought for yourself: worn at once, unless it's kept, not worn.
        if owner == account && SLOTS.contains(&item.slot) {
            tx.execute(
                "INSERT INTO shop_worn (account, slot, item) VALUES (?1, ?2, ?3)
                 ON CONFLICT(account, slot) DO UPDATE SET item = ?3",
                params![account, item.slot, id],
            )?;
            if OUTFIT.contains(&item.slot) {
                self.outfit_changed(account)?;
            }
        }
        tx.commit()?;
        self.shop(account)
    }

    // The owner buys the pieces, but the pet's own account wrote the
    // messages. Invalidate those avatars for clients already in the room.
    fn outfit_changed(&self, owner: i64) -> Result<()> {
        if let Some(author) = self.pet(owner)?.and_then(|pet| pet.account) {
            self.bump_room_author(author)?;
        }
        Ok(())
    }

    /// Wears `id` in `slot`, or with no id takes that slot off.
    pub fn shop_wear(&self, account: i64, slot: &str, id: Option<&str>) -> Result<Value> {
        ensure!(slot != "stickers", "Sticker packs are sent in chats, not worn.");
        ensure!(SLOTS.contains(&slot), "there is no {slot} slot");
        let changed = match id {
            Some(id) => {
                let Some(item) = find(id) else { bail!("that item isn't in the shop") };
                ensure!(item.slot == slot, "that doesn't go there");
                ensure!(self.shop_owns(account, id)?, "Buy it first.");
                self.db.execute(
                    "INSERT INTO shop_worn (account, slot, item) VALUES (?1, ?2, ?3)
                     ON CONFLICT(account, slot) DO UPDATE SET item = ?3 WHERE item != ?3",
                    params![account, slot, id],
                )?
            }
            None => {
                self.db.execute("DELETE FROM shop_worn WHERE account = ?1 AND slot = ?2", params![account, slot])?
            }
        };
        if changed > 0 && OUTFIT.contains(&slot) {
            self.outfit_changed(account)?;
        }
        self.shop(account)
    }

    /// Takes everything off an account, from the dashboard.
    pub fn shop_strip(&self, account: i64) -> Result<()> {
        self.db.execute("DELETE FROM shop_worn WHERE account = ?1", [account])?;
        self.outfit_changed(account)
    }

    /// Why `account` can't get `id` for `owner` now, in the shop's own
    /// words, if it can't. The Orien sticker pack is of your own Orien, so
    /// buying it for yourself takes one; a gift doesn't.
    fn shop_cant_have(&self, account: i64, owner: i64, id: &str) -> Result<Option<String>> {
        let have: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM shop_owned WHERE account = ?1 AND item = ?2) OR EXISTS(SELECT 1 FROM shop_free WHERE account = ?1)",
            params![owner, id],
            |r| r.get(0),
        )?;
        if have {
            return Ok(Some(if owner == account { "You already own this.".into() } else { "They already own this.".into() }));
        }
        if id == crate::stickers::PACK && owner == account && self.pet(account)?.is_none() {
            return Ok(Some(crate::stickers::NO_ORIEN.into()));
        }
        Ok(None)
    }

    /// An order for `items`, for `account` or as gifts to `to`, paid in ORN
    /// by `account`'s verified wallet `from` with its payment number `seq`.
    /// The same payment ordered again before it is paid changes that order
    /// (the basket changed); whoever asks has verified the paying wallet
    /// too, so it is the same person. Gives the order's id.
    #[allow(clippy::too_many_arguments)]
    pub fn shop_order(&self, account: i64, items: &[String], to: Option<i64>, from: &str, seq: u64, epoch: u64, at: u64) -> Result<i64> {
        let from = orien_address(from)?;
        ensure!(!self.shop_free(account)?, "Everything in the shop is already yours, for free.");
        if self.room_bot_id()? == Some(account) || self.is_suspended(account)? {
            bail!("Your account can't shop right now.");
        }
        let mine: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM verified_wallets WHERE account = ?1 AND address = ?2 AND proven IS NOT NULL)",
            params![account, from],
            |r| r.get(0),
        )?;
        ensure!(mine, "Pay from one of your verified wallets.");
        ensure!(!items.is_empty() && items.len() <= BASKET, "Pick 1 to {BASKET} items.");
        let mut seen = std::collections::HashSet::new();
        ensure!(items.iter().all(|id| seen.insert(id)), "An item is in there twice.");
        let owner = to.unwrap_or(account);
        if owner != account
            && let Some(reason) = self.shop_gift_refusal(account, owner)?
        {
            bail!(reason);
        }
        let mut prices = Vec::new();
        for id in items {
            let Some(item) = find(id) else { bail!("that item isn't in the shop") };
            if let Some(reason) = self.shop_cant_have(account, owner, id)? {
                bail!(reason);
            }
            prices.push(item.price as u64 * UNIT);
        }
        let amount: u64 = prices.iter().sum();
        let (list, prices) = (serde_json::to_string(items)?, serde_json::to_string(&prices)?);
        let existing: Option<(i64, String)> = self
            .db
            .query_row("SELECT id, status FROM shop_orders WHERE payer = ?1 AND seq = ?2", params![from, seq as i64], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        match existing {
            Some((id, status)) if status == "waiting" => {
                self.db.execute(
                    "UPDATE shop_orders SET account = ?2, owner = ?3, items = ?4, prices = ?5, amount = ?6, created = ?7, epoch = ?8 WHERE id = ?1",
                    params![id, account, owner, list, prices, amount as i64, at as i64, epoch as i64],
                )?;
                Ok(id)
            }
            Some(_) => bail!("That payment is already used for another order. Review the payment again."),
            None => {
                self.db.execute(
                    "INSERT INTO shop_orders (account, owner, items, prices, payer, seq, amount, created, epoch)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![account, owner, list, prices, from, seq as i64, amount as i64, at as i64, epoch as i64],
                )?;
                Ok(self.db.last_insert_rowid())
            }
        }
    }

    /// An order as the account that made it sees it. Not found for anyone else.
    pub fn shop_order_view(&self, id: i64, account: i64) -> Result<Value> {
        let row = self
            .db
            .query_row(
                "SELECT o.owner, o.items, o.payer, o.seq, o.amount, o.status, o.paid, o.created, a.name,
                        (SELECT amount FROM shop_refunds r WHERE r.shop_order = o.id),
                        (SELECT sequence FROM shop_refunds r WHERE r.shop_order = o.id)
                 FROM shop_orders o LEFT JOIN accounts a ON a.id = o.owner AND o.owner != o.account
                 WHERE o.id = ?1 AND o.account = ?2",
                params![id, account],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, i64>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, Option<i64>>(6)?,
                        r.get::<_, i64>(7)?,
                        r.get::<_, Option<String>>(8)?,
                        r.get::<_, Option<i64>>(9)?,
                        r.get::<_, Option<i64>>(10)?,
                    ))
                },
            )
            .optional()?;
        let Some((owner, items, payer, seq, amount, status, paid, created, name, refund, refunded)) = row else {
            bail!("there is no such order");
        };
        let items: Vec<String> = serde_json::from_str(&items)?;
        // What the owner has of them now: given, or paid back.
        let given: Vec<&String> = if status == "done" || status == "refunded" {
            let mut query = self.db.prepare_cached("SELECT EXISTS(SELECT 1 FROM shop_owned WHERE account = ?1 AND item = ?2 AND orn IS NOT NULL AND giver = ?3)")?;
            items.iter().filter(|id| query.query_row(params![owner, id, account], |r| r.get::<_, bool>(0)).unwrap_or(false)).collect()
        } else {
            Vec::new()
        };
        Ok(json!({
            "id": id,
            "items": items,
            "given": given,
            "to": if owner != account { json!({ "id": owner, "name": name }) } else { Value::Null },
            "from": payer,
            "seq": seq,
            "pay_to": crate::rays::WALLET.get(),
            "amount": amount,
            "orn": orn(amount as u64),
            "status": status,
            "paid": paid.map(|p| orn(p as u64)),
            "created": created,
            "expires": created as u64 + ORDER_FOR,
            "refund": refund.filter(|r| *r > 0).map(|r| json!({ "orn": orn(r as u64), "sent": refunded.is_some() })),
        }))
    }

    /// The payment an order of `account` waits for: the paying wallet, its
    /// number, the epoch the order was made in, and the order's status.
    pub(crate) fn shop_order_payment(&self, id: i64, account: i64) -> Result<Option<(String, u64, u64, String)>> {
        Ok(self
            .db
            .query_row("SELECT payer, seq, epoch, status FROM shop_orders WHERE id = ?1 AND account = ?2", params![id, account], |r| {
                Ok((r.get(0)?, r.get::<_, i64>(1)? as u64, r.get::<_, i64>(2)? as u64, r.get(3)?))
            })
            .optional()?)
    }

    /// ORN orders still waiting for their payment: id, paying wallet,
    /// payment number and the epoch they were made in.
    pub(crate) fn shop_orders_waiting(&self) -> Result<Vec<(i64, String, u64, u64)>> {
        let mut query = self.db.prepare("SELECT id, payer, seq, epoch FROM shop_orders WHERE status = 'waiting' ORDER BY id")?;
        let rows = query.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as u64, r.get::<_, i64>(3)? as u64)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Drops orders never paid within `ORDER_FOR`.
    pub(crate) fn shop_orders_expire(&self, at: u64) -> Result<usize> {
        Ok(self.db.execute(
            "UPDATE shop_orders SET status = 'expired' WHERE status = 'waiting' AND created <= ?1",
            [at.saturating_sub(ORDER_FOR) as i64],
        )?)
    }

    /// The network shows `paid` units paid for a waiting order: give what
    /// can still be given (worn at once when bought for yourself), and pay
    /// back the rest, any amount over and a payment that came up short.
    /// Settling again does nothing.
    pub fn shop_order_settle(&self, id: i64, paid: u64, epoch: u64, at: u64) -> Result<()> {
        let (account, owner, items, prices, payer, amount, status): (i64, i64, String, String, String, i64, String) = self.db.query_row(
            "SELECT account, owner, items, prices, payer, amount, status FROM shop_orders WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
        )?;
        if status != "waiting" {
            return Ok(());
        }
        let amount = amount as u64;
        let items: Vec<String> = serde_json::from_str(&items)?;
        let prices: Vec<u64> = serde_json::from_str(&prices)?;
        // A payment short of the order gives nothing; nor does one for
        // someone gone, or who blocked the giver meanwhile.
        let open = paid >= amount
            && self.account(account)?.is_some()
            && self.account(owner)?.is_some()
            && (owner == account || self.shop_gift_refusal(account, owner)?.is_none());
        let mut give = Vec::new();
        if open {
            for (id, price) in items.iter().zip(prices) {
                if find(id).is_some() && self.shop_cant_have(account, owner, id)?.is_none() {
                    give.push((id.clone(), price));
                }
            }
        }
        // Whatever wasn't given goes back, with anything paid over.
        let back = paid.saturating_sub(give.iter().map(|(_, price)| price).sum());
        let tx = self.db.unchecked_transaction()?;
        for (item, price) in &give {
            tx.execute(
                "INSERT INTO shop_owned (account, item, giver, price, at, orn) VALUES (?1, ?2, ?3, 0, ?4, ?5)",
                params![owner, item, account, at as i64, *price as i64],
            )?;
            // Worn at once when bought for yourself, but for what's kept.
            let slot = find(item).map(|i| i.slot).unwrap_or_default();
            if owner == account && SLOTS.contains(&slot) {
                tx.execute(
                    "INSERT INTO shop_worn (account, slot, item) VALUES (?1, ?2, ?3)
                     ON CONFLICT(account, slot) DO UPDATE SET item = ?3",
                    params![account, slot, item],
                )?;
            }
        }
        if owner == account && give.iter().any(|(id, _)| find(id).is_some_and(|i| OUTFIT.contains(&i.slot))) {
            self.outfit_changed(owner)?;
        }
        // Under 0.001 ORN isn't worth a payment.
        if back >= UNIT / 1000 {
            tx.execute(
                "INSERT INTO shop_refunds (shop_order, wallet, amount, epoch, created) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, payer, back as i64, epoch as i64, at as i64],
            )?;
        }
        tx.execute(
            "UPDATE shop_orders SET status = ?2, paid = ?3, settled = ?4 WHERE id = ?1",
            params![id, if give.is_empty() { "refunded" } else { "done" }, paid as i64, at as i64],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Refunds not yet seen on the network: id, wallet, amount, epoch,
    /// when last tried and how that went.
    pub(crate) fn shop_refunds_unpaid(&self) -> Result<Vec<crate::rays::Owed>> {
        let mut query = self.db.prepare("SELECT id, wallet, amount, epoch, tried, outcome FROM shop_refunds WHERE sequence IS NULL ORDER BY id")?;
        let rows = query.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as u64, r.get::<_, i64>(3)? as u64, r.get(4)?, r.get(5)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn shop_refund_tried(&self, id: i64, outcome: &str) -> Result<()> {
        self.db.execute("UPDATE shop_refunds SET tried = ?2, outcome = ?3 WHERE id = ?1", params![id, now() as i64, outcome])?;
        Ok(())
    }

    pub(crate) fn shop_refund_paid(&self, id: i64, sequence: u64) -> Result<()> {
        self.db.execute("UPDATE shop_refunds SET sequence = ?2 WHERE id = ?1 AND sequence IS NULL", params![id, sequence as i64])?;
        Ok(())
    }

    /// Purchases and gifts, for the Rays activity: what `account` bought,
    /// and what others gave it.
    pub(crate) fn shop_activity(&self, account: i64) -> Result<Vec<Value>> {
        let mut query = self.db.prepare(
            "SELECT o.rowid, o.item, o.price, o.at, o.account, o.giver, a.name, a.picture, o.orn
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
                // Paid in ORN instead: how much, written out.
                "orn": if giver == account { r.get::<_, Option<i64>>(8)?.map(|units| orn(units as u64)) } else { None },
                "at": r.get::<_, i64>(3)?,
                "to": if giver == account && owner != account { other.clone() } else { Value::Null },
                "from": if giver != account { other } else { Value::Null },
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// For the dashboard: what has sold and how many Rays it took.
    pub(crate) fn shop_board(&self) -> Result<Value> {
        let (sold, spent, paid): (i64, i64, i64) = self.db.query_row(
            "SELECT COUNT(*), COALESCE(SUM(price), 0), COALESCE(SUM(orn), 0) FROM shop_owned",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let mut query = self.db.prepare("SELECT item, COUNT(*) AS n FROM shop_owned GROUP BY item ORDER BY n DESC LIMIT 10")?;
        let top: Vec<Value> = query
            .query_map([], |r| Ok(json!({ "item": r.get::<_, String>(0)?, "sold": r.get::<_, i64>(1)? })))?
            .collect::<rusqlite::Result<_>>()?;
        let refunded: i64 = self.db.query_row("SELECT COALESCE(SUM(amount), 0) FROM shop_refunds", [], |r| r.get(0))?;
        Ok(json!({ "sold": sold, "spent": spent, "orn": orn(paid as u64), "refunded": orn(refunded as u64), "top": top }))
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

#[derive(Deserialize)]
pub(crate) struct Order {
    items: Vec<String>,
    /// A gift: the receiver's account.
    to: Option<i64>,
    /// The paying wallet, and the number its payment will have.
    from: String,
    seq: u64,
}

/// Paying in ORN, step one: an order naming the payment the app is about
/// to make. Gives the order, with where to pay and how much.
pub(crate) async fn order(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<Order>) -> Result<Response, Failure> {
    let id = app.signed_in(&headers)?;
    if crate::rays::WALLET.get().is_none() {
        return Err(Failure::Unavailable("Paying with ORN isn't open right now. Try again in a few minutes.".into()));
    }
    let epoch = crate::api::network(&app, |p| p.epoch()).await?;
    let store = app.store();
    let order = store.shop_order(id, &request.items, request.to, &request.from, request.seq, epoch, now()).map_err(refused)?;
    let order = store.shop_order_view(order, id)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(json!({ "order": order }))).into_response())
}

/// Step two, once paid: looks for the order's payment on the network now,
/// and gives the items when it is there. The app asks again until it is;
/// the Rays watcher settles it too if the app is gone.
pub(crate) async fn paid(State(app): State<Arc<App>>, headers: HeaderMap, Path(order): Path<i64>) -> Result<Response, Failure> {
    let id = app.signed_in(&headers)?;
    let (payer, seq, epoch, status) = app.store().shop_order_payment(order, id)?.ok_or(Failure::NotFound)?;
    if status == "waiting"
        && let Some(wallet) = crate::rays::WALLET.get()
    {
        let to = crate::referrals::address_id(wallet).map_err(Failure::Broken)?;
        let key = format!("{payer}:{seq}");
        let (found, now_epoch) = crate::api::network(&app, move |p| {
            let found = p.credits(&to, epoch.saturating_sub(2))?.into_iter().find(|c| !c.mined && c.key == key).map(|c| c.amount);
            Ok((found, p.epoch()?))
        })
        .await?;
        if let Some(amount) = found {
            app.store().shop_order_settle(order, amount, now_epoch, now())?;
        }
    }
    let store = app.store();
    let answer = json!({ "order": store.shop_order_view(order, id)?, "shop": store.shop(id)? });
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(answer)).into_response())
}

/// Gives the items of orders whose payment the network now shows, and
/// drops orders never paid. Run by the Rays watcher, with its wallet.
pub(crate) fn settle(app: &App, wallet: &orien_ledger::AccountId) -> Result<()> {
    let waiting = app.store().shop_orders_waiting()?;
    if let Some(since) = waiting.iter().map(|(.., epoch)| *epoch).min() {
        let network = app.payments();
        let credits = network.credits(wallet, since.saturating_sub(2))?;
        let epoch = network.epoch()?;
        for (id, payer, seq, _) in waiting {
            let key = format!("{payer}:{seq}");
            if let Some(credit) = credits.iter().find(|c| !c.mined && c.key == key) {
                app.store().shop_order_settle(id, credit.amount, epoch, now())?;
                println!("shop: order {id} paid {} ORN", orn(credit.amount));
            }
        }
    }
    app.store().shop_orders_expire(now())?;
    Ok(())
}

/// Pays back what couldn't be given, from the Rays wallet, the way the old
/// cash outs were paid. A refund is always at least the cheapest item (60
/// ORN), more than any one old cash out could be (25 ORN), so the two are
/// never mistaken for each other on the network; only an overpayment's
/// change could be.
pub(crate) fn refund_round(app: &App, payer: &crate::earn::Payer, from: &orien_ledger::AccountId) -> Result<()> {
    let unpaid = app.store().shop_refunds_unpaid()?;
    let book = crate::rays::Book {
        what: "shop refund",
        paid: Store::shop_refund_paid,
        tried: Store::shop_refund_tried,
        sequences: Store::rays_sequences,
    };
    crate::rays::pay_owed(app, payer, from, unpaid, &book)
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
            // Worn in a slot, or kept and never worn.
            assert!(SLOTS.contains(&item.slot) != KEPT.contains(&item.slot), "{}", item.id);
            assert!(item.price > 0);
            assert!(item.id.starts_with(match item.slot {
                "name" => "name-",
                "font" => "font-",
                "size" => "size-",
                "frame" => "frame-",
                "bubble" => "bubble-",
                "emblem" => "",
                "effect" => "effect-",
                "send" => "send-",
                "wheel" => "wheel-",
                "envelope" => "envelope-",
                "stickers" => "stickers-",
                outfit => {
                    assert!(OUTFIT.contains(&outfit));
                    outfit
                }
            }));
        }
        assert_eq!(ITEMS.iter().filter(|i| i.id.starts_with("sign-")).count(), 12);
        for slot in SLOTS.iter().chain(&KEPT) {
            assert!(ITEMS.iter().any(|i| i.slot == *slot), "nothing for {slot}");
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
    fn a_send_effect_is_bought_and_kept_but_never_worn() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        give(&store, maya, 520);
        let shop = store.shop_buy(maya, "send-confetti", None, now()).unwrap();
        assert_eq!(shop["balance"], 370.0, "150 Rays");
        let confetti = shop["items"].as_array().unwrap().iter().find(|i| i["id"] == "send-confetti").unwrap().clone();
        assert_eq!((confetti["slot"].as_str(), confetti["owned"].as_bool()), (Some("send"), Some(true)));
        assert_eq!(shop["worn"], Value::Null, "kept, not worn");
        assert_eq!(store.look(maya).unwrap(), Value::Null);
        assert!(store.shop_wear(maya, "send", Some("send-confetti")).is_err(), "there is no send slot");
        assert!(store.shop_buy(maya, "send-confetti", None, now()).unwrap_err().to_string().contains("already own"));
        // What she wears stays as it is.
        store.shop_buy(maya, "name-ember", None, now()).unwrap();
        store.shop_buy(maya, "send-starfall", None, now()).unwrap();
        assert_eq!(store.look(maya).unwrap(), json!({ "name": "name-ember" }));
        // Given like any item, and not put on for them either.
        store.shop_buy(maya, "send-supernova", Some(sam), now()).unwrap();
        let theirs = store.shop(sam).unwrap();
        let supernova = theirs["items"].as_array().unwrap().iter().find(|i| i["id"] == "send-supernova").unwrap().clone();
        assert_eq!((supernova["owned"].as_bool(), supernova["gift_from"].as_str()), (Some(true), Some("maya")));
        assert_eq!(theirs["worn"], Value::Null);
        // Paid in ORN: given, and still not worn.
        let at = now();
        let order = store.shop_order(sam, &ids(&["send-confetti", "frame-mint"]), None, &wallet_of("sam"), 1, 1, at).unwrap();
        store.shop_order_settle(order, 230 * UNIT, 2, at).unwrap();
        assert_eq!(store.shop_order_view(order, sam).unwrap()["given"], json!(["send-confetti", "frame-mint"]));
        assert_eq!(store.look(sam).unwrap(), json!({ "frame": "frame-mint" }));
        let worn: i64 = store.db.query_row("SELECT COUNT(*) FROM shop_worn WHERE slot = 'send'", [], |r| r.get(0)).unwrap();
        assert_eq!(worn, 0);
    }

    #[test]
    fn only_an_owned_send_effect_goes_on_a_message() {
        let store = Store::in_memory().unwrap();
        let cypher = signed_up(&store, "cyph3r");
        let _face = signed_up(&store, "spaceface");
        let maya = signed_up(&store, "maya");
        assert_eq!(store.send_effect(maya, None).unwrap(), None);
        assert_eq!(store.send_effect(maya, Some("")).unwrap(), None);
        let refused = |account: i64, id: &str| store.send_effect(account, Some(id)).unwrap_err().to_string();
        assert_eq!(refused(maya, "send-confetti"), "You don't have that effect yet.");
        for id in ["send-sparkles", "frame-eclipse", "effect-confetti"] {
            assert_eq!(refused(maya, id), "That effect isn't in the shop.");
            assert_eq!(refused(cypher, id), "That effect isn't in the shop.", "not even for the free accounts");
        }
        // The free accounts have every one without buying.
        for item in ITEMS.iter().filter(|i| i.slot == "send") {
            assert_eq!(store.send_effect(cypher, Some(item.id)).unwrap(), Some(item.id));
        }
        give(&store, maya, 150);
        store.shop_buy(maya, "send-confetti", None, now()).unwrap();
        assert_eq!(store.send_effect(maya, Some("send-confetti")).unwrap(), Some("send-confetti"));
        assert_eq!(refused(maya, "send-starfall"), "You don't have that effect yet.");
        // Sending spends nothing.
        assert_eq!(store.shop(maya).unwrap()["balance"], 0.0);
    }

    #[test]
    fn lists_that_name_people_say_what_they_wear() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        give(&store, maya, 420);
        store.shop_buy(maya, "frame-eclipse", None, now()).unwrap();
        let worn = json!({ "frame": "frame-eclipse" });
        // By id, by name in any case, and null for nothing worn or no one.
        let mut people = json!([
            { "id": maya, "name": "x", "picture": null },
            { "name": "MAYA", "picture": null },
            { "name": "sam", "picture": "p.png" },
            { "name": "nobody", "picture": null },
            { "name": "a group, not a person" },
            { "name": "maya", "picture": null, "look": "kept" },
        ]);
        store.dress(&mut people).unwrap();
        assert_eq!(people[0]["look"], worn);
        assert_eq!(people[1]["look"], worn);
        assert_eq!(people[2]["look"], Value::Null);
        assert_eq!(people[3]["look"], Value::Null);
        assert!(people[4].get("look").is_none(), "only people, who have a picture field");
        assert_eq!(people[5]["look"], "kept");
        // The chat list and the bell carry the other side's look.
        let chat = store.direct_conversation(sam, "maya").unwrap();
        store.send(chat, sam, "hi", None).unwrap();
        store.send(chat, maya, "hello", None).unwrap();
        assert_eq!(store.conversations(sam).unwrap()[0].with_look, worn);
        assert_eq!(store.conversations(maya).unwrap()[0].with_look, Value::Null);
        let bell = store.notices_social(sam, true, true, true, true).unwrap();
        let line = bell.iter().find(|l| l["kind"] == "message").expect("maya's message");
        assert_eq!(line["people"][0]["look"], worn);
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
    fn wheel_and_envelope_skins_are_kept_and_worn_like_the_rest() {
        let store = Store::in_memory().unwrap();
        let ana = signed_up(&store, "Ana");
        give(&store, ana, 1_000);
        let shop = store.shop_buy(ana, "wheel-galaxy", None, 100).unwrap();
        assert_eq!(shop["worn"]["wheel"], "wheel-galaxy");
        let shop = store.shop_buy(ana, "envelope-jade", None, 100).unwrap();
        assert_eq!(shop["worn"]["envelope"], "envelope-jade");
        assert_eq!(shop["balance"], 300.0);
        // Kept, not used up: off and back on costs nothing.
        store.shop_wear(ana, "wheel", None).unwrap();
        let shop = store.shop_wear(ana, "wheel", Some("wheel-galaxy")).unwrap();
        assert_eq!(shop["worn"]["wheel"], "wheel-galaxy");
        assert_eq!(shop["balance"], 300.0);
        assert!(store.shop_wear(ana, "envelope", Some("wheel-galaxy")).is_err());
        // Everyone sees the wheel skin with the spinner's look.
        assert_eq!(store.look(ana).unwrap()["wheel"], "wheel-galaxy");
        // Every skin sells for 200 to 500 Rays.
        for item in ITEMS.iter().filter(|item| item.slot == "wheel" || item.slot == "envelope") {
            assert!((200..=500).contains(&item.price), "{}", item.id);
        }
    }

    #[test]
    fn earned_rays_can_buy_immediately() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let at = now();
        store.rays_grant(crate::rays::Kind::CrewGoal, maya, maya, 1, 6000, at).unwrap();
        assert_eq!(store.shop(maya).unwrap()["on_hold"], 0.0);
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

    fn wallet_of(name: &str) -> String {
        format!("{:0>64}", hex::encode(name))
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn orn_orders_pay_one_orn_a_ray_from_your_own_wallet_and_give_once_paid() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        let at = now();
        let basket = ids(&["frame-eclipse", "name-ember"]);
        // Only from one of your own verified wallets.
        let theirs = store.shop_order(maya, &basket, None, &wallet_of("sam"), 4, 10, at).unwrap_err().to_string();
        assert!(theirs.contains("verified wallets"), "{theirs}");
        let order = store.shop_order(maya, &basket, None, &wallet_of("maya"), 4, 10, at).unwrap();
        let view = store.shop_order_view(order, maya).unwrap();
        assert_eq!((view["orn"].as_str(), view["status"].as_str(), view["seq"].as_i64()), (Some("460"), Some("waiting"), Some(4)));
        assert!(store.shop_order_view(order, sam).is_err(), "only yours");
        assert_eq!(store.shop(maya).unwrap()["orn"]["wallets"], json!([wallet_of("maya")]));
        assert_eq!(store.shop_orders_waiting().unwrap()[0].0, order);
        assert_eq!(store.look(maya).unwrap(), Value::Null, "nothing until paid");

        store.shop_order_settle(order, 460 * UNIT, 11, at).unwrap();
        assert_eq!(store.look(maya).unwrap(), json!({ "frame": "frame-eclipse", "name": "name-ember" }), "worn at once");
        let shop = store.shop(maya).unwrap();
        assert_eq!(shop["balance"], 0.0, "no Rays spent");
        assert!(store.shop_orders_waiting().unwrap().is_empty());
        let view = store.shop_order_view(order, maya).unwrap();
        assert_eq!((view["status"].as_str(), view["given"].as_array().unwrap().len()), (Some("done"), 2));
        // Settling again gives and pays back nothing.
        store.shop_order_settle(order, 460 * UNIT, 12, at).unwrap();
        assert!(store.shop_refunds_unpaid().unwrap().is_empty());
        // The activity says what it cost in ORN.
        let activity = store.shop_activity(maya).unwrap();
        assert!(activity.iter().any(|a| a["item"] == "frame-eclipse" && a["orn"] == "400" && a["rays"] == 0), "{activity:?}");
        let again = store.shop_order(maya, &ids(&["frame-eclipse"]), None, &wallet_of("maya"), 5, 10, at).unwrap_err().to_string();
        assert!(again.contains("already own"), "{again}");
        let board = store.shop_board().unwrap();
        assert_eq!((board["sold"].as_i64(), board["spent"].as_i64(), board["orn"].as_str()), (Some(2), Some(0), Some("460")));
    }

    #[test]
    fn orn_purchases_have_no_daily_limit_and_leave_the_rays_ones_alone() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        give(&store, maya, 1000);
        let at = now();
        let emblems: Vec<String> = ITEMS.iter().filter(|i| i.slot == "emblem").take(BASKET).map(|i| i.id.to_string()).collect();
        let cost: u64 = emblems.iter().map(|id| find(id).unwrap().price as u64 * UNIT).sum();
        let order = store.shop_order(maya, &emblems, Some(sam), &wallet_of("maya"), 1, 1, at).unwrap();
        store.shop_order_settle(order, cost, 1, at).unwrap();
        assert_eq!(store.shop_gift_for(maya, sam).unwrap()["owned"].as_array().unwrap().len(), BASKET);
        // Twenty gifts in ORN today, and Rays still buy and gift.
        store.shop_buy(maya, "name-ember", None, at).unwrap();
        store.shop_buy(maya, "name-mint", Some(sam), at).unwrap();
        let too_many = store.shop_order(maya, &vec!["name-ember".to_string(); 2], None, &wallet_of("maya"), 2, 1, at).unwrap_err().to_string();
        assert!(too_many.contains("twice"), "{too_many}");
    }

    #[test]
    fn what_cant_be_given_once_paid_goes_back_to_the_paying_wallet() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        let abc = signed_up(&store, "abc");
        give(&store, abc, 500);
        let at = now();
        let pay = wallet_of("maya");
        // Someone else gives Sam one of the two before Maya's payment lands.
        let both = store.shop_order(maya, &ids(&["sign-leo", "frame-prism"]), Some(sam), &pay, 1, 1, at).unwrap();
        store.shop_buy(abc, "sign-leo", Some(sam), at).unwrap();
        store.shop_order_settle(both, 500 * UNIT, 2, at).unwrap();
        let view = store.shop_order_view(both, maya).unwrap();
        assert_eq!((view["status"].as_str(), view["given"].clone()), (Some("done"), json!(["frame-prism"])));
        assert_eq!(view["refund"], json!({ "orn": "100", "sent": false }));
        let shop = store.shop(sam).unwrap();
        let from = |id: &str| shop["items"].as_array().unwrap().iter().find(|i| i["id"] == id).unwrap()["gift_from"].clone();
        assert_eq!((from("frame-prism"), from("sign-leo")), (json!("maya"), json!("abc")));
        // Sam blocks Maya before her next gift lands: all of it goes back.
        let blocked = store.shop_order(maya, &ids(&["sign-virgo"]), Some(sam), &pay, 2, 1, at).unwrap();
        store.block_account(sam, maya, true).unwrap();
        store.shop_order_settle(blocked, 100 * UNIT, 2, at).unwrap();
        assert_eq!(store.shop_order_view(blocked, maya).unwrap()["status"], "refunded");
        // Paid short: nothing given, all of it back.
        let short = store.shop_order(maya, &ids(&["name-ember"]), None, &pay, 3, 1, at).unwrap();
        store.shop_order_settle(short, 30 * UNIT, 2, at).unwrap();
        assert_eq!(store.shop_order_view(short, maya).unwrap()["status"], "refunded");
        assert_eq!(store.look(maya).unwrap(), Value::Null);
        // Paid over: given, and the change back.
        let over = store.shop_order(maya, &ids(&["name-mint"]), None, &pay, 4, 1, at).unwrap();
        store.shop_order_settle(over, 61 * UNIT, 2, at).unwrap();
        assert_eq!(store.look(maya).unwrap(), json!({ "name": "name-mint" }));
        let refunds: Vec<(String, u64)> = store.shop_refunds_unpaid().unwrap().into_iter().map(|r| (r.1, r.2)).collect();
        assert_eq!(refunds, vec![(pay.clone(), 100 * UNIT), (pay.clone(), 100 * UNIT), (pay.clone(), 30 * UNIT), (pay, UNIT)]);
        // Once the network shows a refund, it is done.
        let first = store.shop_refunds_unpaid().unwrap()[0].0;
        store.shop_refund_paid(first, 77).unwrap();
        assert_eq!(store.shop_refunds_unpaid().unwrap().len(), 3);
        assert!(store.rays_sequences().unwrap().contains(&77), "never claimed again for a cash out");
        assert_eq!(store.shop_order_view(both, maya).unwrap()["refund"]["sent"], true);
    }

    fn adopt(store: &Store, owner: i64) {
        store
            .db
            .execute(
                "INSERT INTO pets (owner, seed, traits, likes, hatched, meals, fed_days, fed_day, fed_at) VALUES (?1, 7, '[]', '[]', 0, 0, 1, 0, 0)",
                [owner],
            )
            .unwrap();
    }

    #[test]
    fn the_sticker_pack_is_for_your_own_orien_and_never_worn() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        give(&store, maya, 1000);
        let pack = crate::stickers::PACK;
        assert_eq!(find(pack).map(|i| (i.slot, i.price)), Some(("stickers", 300)));
        // For yourself, only with an Orien: in Rays or in ORN.
        let none = store.shop_buy(maya, pack, None, now()).unwrap_err().to_string();
        assert_eq!(none, crate::stickers::NO_ORIEN);
        let none = store.shop_order(maya, &ids(&[pack]), None, &wallet_of("maya"), 1, 1, now()).unwrap_err().to_string();
        assert_eq!(none, crate::stickers::NO_ORIEN);
        // A gift is fine: they may adopt one later.
        store.shop_buy(maya, pack, Some(sam), now()).unwrap();
        assert_eq!(store.shop(sam).unwrap()["worn"], Value::Null, "a gift isn't put on");
        adopt(&store, maya);
        let shop = store.shop_buy(maya, pack, None, now()).unwrap();
        assert_eq!(shop["balance"], 400.0);
        assert!(shop["items"].as_array().unwrap().iter().any(|i| i["id"] == pack && i["owned"] == true));
        assert_eq!((shop["worn"].clone(), shop["outfit"].clone()), (Value::Null, Value::Null), "kept, not worn");
        let worn: i64 = store.db.query_row("SELECT COUNT(*) FROM shop_worn WHERE account = ?1", [maya], |r| r.get(0)).unwrap();
        assert_eq!(worn, 0);
        let wear = store.shop_wear(maya, "stickers", Some(pack)).unwrap_err().to_string();
        assert!(wear.contains("not worn"), "{wear}");
        assert!(store.shop_wear(maya, "stickers", None).is_err());
        // Even written down by hand, nobody's look shows it.
        store.db.execute("INSERT INTO shop_worn VALUES (?1, 'stickers', ?2)", params![maya, pack]).unwrap();
        assert_eq!(store.look(maya).unwrap(), Value::Null);
        assert_eq!(store.outfit(maya).unwrap(), Value::Null);
        // Paid in ORN for yourself, it isn't worn either.
        let abc = signed_up(&store, "abc");
        adopt(&store, abc);
        let order = store.shop_order(abc, &ids(&[pack, "frame-eclipse"]), None, &wallet_of("abc"), 1, 1, now()).unwrap();
        store.shop_order_settle(order, 700 * UNIT, 1, now()).unwrap();
        assert_eq!(store.look(abc).unwrap(), json!({ "frame": "frame-eclipse" }));
        assert_eq!(store.shop_order_view(order, abc).unwrap()["given"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn one_payment_is_one_order_and_unpaid_orders_end() {
        let store = Store::in_memory().unwrap();
        let cypher = signed_up(&store, "cyph3r");
        let _face = signed_up(&store, "spaceface");
        let maya = signed_up(&store, "maya");
        let at = now();
        let pay = wallet_of("maya");
        // The basket changed before paying: the same payment, the same order.
        let order = store.shop_order(maya, &ids(&["name-ember"]), None, &pay, 9, 1, at).unwrap();
        assert_eq!(store.shop_order(maya, &ids(&["name-mint", "name-lime"]), None, &pay, 9, 1, at).unwrap(), order);
        assert_eq!(store.shop_order_view(order, maya).unwrap()["orn"], "120");
        store.shop_order_settle(order, 120 * UNIT, 1, at).unwrap();
        let used = store.shop_order(maya, &ids(&["name-ember"]), None, &pay, 9, 1, at).unwrap_err().to_string();
        assert!(used.contains("already used"), "{used}");
        // The free accounts have it all already.
        let free = store.shop_order(cypher, &ids(&["name-ember"]), None, &wallet_of("cyph3r"), 1, 1, at).unwrap_err().to_string();
        assert!(free.contains("free"), "{free}");
        // Never paid: dropped after three days, and a late settle gives nothing.
        let unpaid = store.shop_order(maya, &ids(&["name-ember"]), None, &pay, 10, 1, at).unwrap();
        assert_eq!(store.shop_orders_expire(at + ORDER_FOR - 1).unwrap(), 0);
        assert_eq!(store.shop_orders_expire(at + ORDER_FOR).unwrap(), 1);
        assert!(store.shop_orders_waiting().unwrap().is_empty());
        store.shop_order_settle(unpaid, 60 * UNIT, 3, at).unwrap();
        assert_eq!(store.shop_order_view(unpaid, maya).unwrap()["status"], "expired");
    }
}
