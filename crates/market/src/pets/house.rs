//! Several Oriens per person, living in a house in the Orienverse.
//!
//! The Orien in Messages (the active one) keeps the `pets` row, keyed by
//! its owner, so the chat, notes and group chat code read it unchanged.
//! The others live at home in `pet_home`, up to `HOUSE` Oriens in all.
//! Swapping moves an Orien's own columns between the two rows with
//! UPDATEs: never DELETE a `pets` row to swap, as the house plots
//! (orien_homes, one per house) go with it.
//!
//! An Orien's chat and what it remembers move with it: while it's at home
//! its `pet_messages` and `pet_memory` rows are kept under its own account id
//! instead of its owner's (an Orien's account never owns an Orien, so the
//! two can't mix). That's why only a named Orien can move home.
//!
//! Its outfit moves with it the same way: the one in Messages wears what's
//! in its owner's outfit slots in `shop_worn` (so the shop and Dress screen
//! read it unchanged), and one at home keeps those rows under its own
//! account. So a new egg starts with nothing on, and each Orien keeps its
//! own outfit. The pieces bought stay the owner's, for any of them to wear.
//!
//! The owner's pantry, time zone and language stay on the `pets` row and
//! are shared by every Orien in the house.

use super::*;

/// Oriens in one house, the one in Messages included.
pub const HOUSE: i64 = 3;
/// Most houses one person can own (up to 4 × 3 = 12 Oriens).
pub const MAX_HOUSES: i64 = 4;
/// Rays for each extra house (houses 2, 3 and 4).
pub const EXTRA_HOUSE_RAYS: i64 = 300;
/// Rays for someone's first, second and third egg.
pub const EGGS: [i64; HOUSE as usize] = [ADOPT_RAYS, 50, 100];

/// What adopting is refused with while nested eggs wait on the last spots.
pub const EGG_WAITS: &str = "Your last house spot is kept for a waiting egg. Buy an extra house to adopt another Orien.";

/// The columns that belong to an Orien itself and move with it.
const OWN: &str = "account, seed, traits, likes, hatched, fed_days, fed_day, fed_at, noted_day, read, context_from";

/// One of someone's Oriens, wherever it is. `account` is its own account,
/// which every Orien has once named: the id that stays the same when it
/// moves between Messages and home.
#[derive(Debug, Clone, PartialEq)]
pub struct OrienRef {
    pub account: Option<i64>,
    pub name: Option<String>,
    pub seed: i64,
    pub fed_days: i64,
    /// The one in Messages.
    pub active: bool,
}

/// An Orien at home, as kept.
struct Home {
    account: i64,
    name: Option<String>,
    seed: i64,
    fed_days: i64,
    fed_day: i64,
    fed_at: i64,
}

impl Store {
    pub(crate) fn create_house_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "-- The Oriens at home, not in Messages. Same columns as pets for
             -- what belongs to the Orien itself; `moved` orders them.
             CREATE TABLE IF NOT EXISTS pet_home (
                 id INTEGER PRIMARY KEY,
                 owner INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 account INTEGER NOT NULL UNIQUE,
                 seed INTEGER NOT NULL,
                 traits TEXT NOT NULL,
                 likes TEXT NOT NULL,
                 hatched INTEGER NOT NULL,
                 fed_days INTEGER NOT NULL,
                 fed_day INTEGER NOT NULL,
                 fed_at INTEGER NOT NULL,
                 noted_day INTEGER NOT NULL DEFAULT 0,
                 read INTEGER NOT NULL DEFAULT 0,
                 context_from INTEGER NOT NULL DEFAULT 0,
                 moved INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS pet_home_by_owner ON pet_home(owner, id);
             -- Extra houses bought (count starts at 1 for the free first house, up to 4).
             CREATE TABLE IF NOT EXISTS pet_houses (
                 owner INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 count INTEGER NOT NULL DEFAULT 1,
                 updated INTEGER NOT NULL
             );",
        )?;
        Ok(())
    }

    fn homes(&self, owner: i64) -> Result<Vec<Home>> {
        let mut query = self.db.prepare_cached(
            "SELECT h.account, a.name, h.seed, h.fed_days, h.fed_day, h.fed_at FROM pet_home h
             LEFT JOIN accounts a ON a.id = h.account WHERE h.owner = ?1 ORDER BY h.id",
        )?;
        let rows = query.query_map([owner], |r| {
            Ok(Home { account: r.get(0)?, name: r.get(1)?, seed: r.get(2)?, fed_days: r.get(3)?, fed_day: r.get(4)?, fed_at: r.get(5)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every Orien `owner` has: the one in Messages first, then the ones at
    /// home in the order they moved in.
    pub fn oriens(&self, owner: i64) -> Result<Vec<OrienRef>> {
        let mut all = Vec::new();
        if let Some(pet) = self.pet(owner)? {
            all.push(OrienRef { account: pet.account, name: pet.name, seed: pet.seed, fed_days: pet.fed_days, active: true });
        }
        for home in self.homes(owner)? {
            all.push(OrienRef { account: Some(home.account), name: home.name, seed: home.seed, fed_days: home.fed_days, active: false });
        }
        Ok(all)
    }

    /// How many houses `owner` owns (1 free, up to `MAX_HOUSES`).
    pub fn house_count(&self, owner: i64) -> Result<i64> {
        let count: i64 = self
            .db
            .query_row("SELECT count FROM pet_houses WHERE owner = ?1", [owner], |r| r.get(0))
            .optional()?
            .unwrap_or(1);
        Ok(count.clamp(1, MAX_HOUSES))
    }

    /// Total Orien spots across all of `owner`'s houses.
    pub fn house_capacity(&self, owner: i64) -> Result<i64> {
        Ok(self.house_count(owner)? * HOUSE)
    }

    /// Rays for the next extra house, or None at `MAX_HOUSES`.
    pub fn house_price(&self, owner: i64) -> Result<Option<i64>> {
        Ok((self.house_count(owner)? < MAX_HOUSES).then_some(EXTRA_HOUSE_RAYS))
    }

    /// Buys one extra house (3 more Orien spots) for `EXTRA_HOUSE_RAYS` settled Rays.
    /// Free shop accounts get it free. Returns the new house count.
    pub fn buy_house(&self, owner: i64, at: u64) -> Result<i64> {
        let current = self.house_count(owner)?;
        ensure!(current < MAX_HOUSES, "You already have the maximum of {MAX_HOUSES} houses.");
        ensure!(self.pet(owner)?.is_some(), "Adopt an Orien first.");
        let free = self.shop_free(owner)?;
        if !free {
            if let Some(reason) = self.rays_why_not(owner)? {
                bail!("{reason}");
            }
            let cost = EXTRA_HOUSE_RAYS * RAY;
            let tx = self.db.unchecked_transaction()?;
            let taken = self.db.execute(
                "UPDATE rays_balances SET carry = carry - ?2 WHERE account = ?1 AND carry >= ?2",
                params![owner, cost],
            )?;
            ensure!(taken == 1, "Not enough ready Rays. You need {EXTRA_HOUSE_RAYS} Rays for an extra house.");
            self.db.execute(
                "INSERT INTO pet_rays (account, kind, meals, rays, at) VALUES (?1, 'house', 0, ?2, ?3)",
                params![owner, cost, at as i64],
            )?;
            let next = current + 1;
            self.db.execute(
                "INSERT INTO pet_houses (owner, count, updated) VALUES (?1, ?2, ?3)
                 ON CONFLICT(owner) DO UPDATE SET count = ?2, updated = ?3",
                params![owner, next, at as i64],
            )?;
            tx.commit()?;
            return Ok(next);
        }
        let next = current + 1;
        self.db.execute(
            "INSERT INTO pet_houses (owner, count, updated) VALUES (?1, ?2, ?3)
             ON CONFLICT(owner) DO UPDATE SET count = ?2, updated = ?3",
            params![owner, next, at as i64],
        )?;
        Ok(next)
    }

    /// The Rays `owner`'s next egg costs, or None when the house is full
    /// or its last spots are kept for nested eggs waiting to hatch.
    pub fn egg_price(&self, owner: i64) -> Result<Option<i64>> {
        if self.egg_waits(owner)? {
            return Ok(None);
        }
        let had = self.oriens(owner)?.len();
        Ok(EGGS.get(had).copied())
    }

    /// Whether nested eggs waiting to hatch hold every spot `owner` has
    /// left, so adopting would leave one of them nowhere to hatch. Never
    /// for someone with no Orien: a first one is what lets an egg hatch.
    pub fn egg_waits(&self, owner: i64) -> Result<bool> {
        let had = self.oriens(owner)?.len();
        Ok(had > 0 && had < EGGS.len() && self.nest_free_spots(owner)? == 0)
    }

    /// Checks that a new egg can come to Messages: room in the house, none
    /// of it kept for a nested egg, and a name on the Orien there now, so
    /// it can move home.
    pub(super) fn egg_allowed(&self, owner: i64) -> Result<i64> {
        ensure!(!self.egg_waits(owner)?, EGG_WAITS);
        let price = self.egg_price(owner)?.context("Your house is full. Three Oriens live in a house.")?;
        if let Some(pet) = self.pet(owner)? {
            ensure!(pet.account.is_some(), "Name your Orien first, so it can move into your house.");
        }
        Ok(price)
    }

    /// A new egg in Messages, for someone who already has an Orien there:
    /// that one moves home first. Today counts as fed; the pantry is shared.
    pub(super) fn pet_hatch_another(&self, owner: i64, tz: i64, at: u64) -> Result<()> {
        self.pet_move_home(owner, at)?;
        let (seed, traits, likes) = hatchling()?;
        let day = local_day(at, zone(tz));
        self.db.execute(
            "UPDATE pets SET account = NULL, seed = ?2, traits = ?3, likes = ?4, hatched = ?5, fed_days = 1, fed_day = ?6,
             fed_at = ?5, noted_day = ?6, read = 0, context_from = 0, tz = ?7 WHERE owner = ?1",
            params![owner, seed, traits, likes, at as i64, day, zone(tz)],
        )?;
        Ok(())
    }

    /// Moves the Orien in Messages home, with its chat and memories. Leaves
    /// the `pets` row for the caller to fill.
    fn pet_move_home(&self, owner: i64, at: u64) -> Result<()> {
        let pet = self.pet(owner)?.context("Adopt an Orien first.")?;
        let account = pet.account.context("Name your Orien first, so it can move into your house.")?;
        self.db.execute(
            &format!("INSERT INTO pet_home (owner, {OWN}, moved) SELECT owner, {OWN}, ?2 FROM pets WHERE owner = ?1"),
            params![owner, at as i64],
        )?;
        self.db.execute("UPDATE pet_messages SET owner = ?2 WHERE owner = ?1", params![owner, account])?;
        self.move_memory(owner, account)?;
        self.move_outfit(owner, account)?;
        Ok(())
    }

    /// Moves what's worn in the outfit slots from account `from` to `to`,
    /// replacing whatever `to` had on there.
    fn move_outfit(&self, from: i64, to: i64) -> Result<()> {
        let slots = outfit_slots();
        self.db.execute(&format!("DELETE FROM shop_worn WHERE account = ?1 AND slot IN ({slots})"), [to])?;
        self.db.execute(&format!("UPDATE shop_worn SET account = ?2 WHERE account = ?1 AND slot IN ({slots})"), params![from, to])?;
        Ok(())
    }

    /// What one of `owner`'s Oriens wears: the one in Messages wears its
    /// owner's outfit slots, one at home its own.
    pub(crate) fn orien_outfit(&self, owner: i64, orien: &OrienRef) -> Result<Value> {
        match (orien.active, orien.account) {
            (false, Some(account)) => self.outfit(account),
            _ => self.outfit(owner),
        }
    }

    /// How `owner`'s named Oriens look, the one in Messages first: all a
    /// mini app may see of them. Never add what one knows, says or feels,
    /// or whose it is. Only reads.
    pub fn orien_looks(&self, owner: i64) -> Result<Vec<Value>> {
        let mut looks = Vec::new();
        for orien in self.oriens(owner)? {
            // One just hatched has no account or name yet.
            let (Some(account), Some(name)) = (orien.account, &orien.name) else { continue };
            looks.push(json!({
                "id": account,
                "name": name,
                "seed": orien.seed,
                "stage": stage(orien.fed_days).0,
                "evo": self.pet_evo(account)?,
                "outfit": self.orien_outfit(owner, &orien)?,
            }));
        }
        Ok(looks)
    }

    /// Brings the Orien at home whose own account is `id` into Messages,
    /// with its chat and memories, from wherever it was in the `pets` row.
    fn pet_move_in(&self, owner: i64, id: i64) -> Result<()> {
        let moved = self.db.execute(
            &format!("UPDATE pets SET ({OWN}) = (SELECT {OWN} FROM pet_home WHERE owner = ?1 AND account = ?2) WHERE owner = ?1"),
            params![owner, id],
        )?;
        ensure!(moved == 1, "Adopt an Orien first.");
        self.db.execute("DELETE FROM pet_home WHERE owner = ?1 AND account = ?2", params![owner, id])?;
        self.db.execute("UPDATE pet_messages SET owner = ?1 WHERE owner = ?2", params![owner, id])?;
        self.move_memory(id, owner)?;
        self.move_outfit(id, owner)?;
        Ok(())
    }

    /// The Orien at home whose own account is `id` comes to Messages and
    /// the one there goes home.
    pub fn pet_switch(&self, owner: i64, id: i64, at: u64) -> Result<()> {
        let home: bool =
            self.db.query_row("SELECT COUNT(*) > 0 FROM pet_home WHERE owner = ?1 AND account = ?2", params![owner, id], |r| r.get(0))?;
        ensure!(home, "That Orien doesn't live in your house.");
        let tx = self.db.unchecked_transaction()?;
        self.pet_move_home(owner, at)?;
        self.pet_move_in(owner, id)?;
        tx.commit()?;
        Ok(())
    }

    /// When the Orien in Messages is taken away (pet_reset): the first one at
    /// home comes to Messages instead. False if nobody is home.
    pub(super) fn pet_promote(&self, owner: i64) -> Result<bool> {
        let first: Option<i64> = self
            .db
            .query_row("SELECT account FROM pet_home WHERE owner = ?1 ORDER BY id LIMIT 1", [owner], |r| r.get(0))
            .optional()?;
        match first {
            Some(id) => {
                self.pet_move_in(owner, id)?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// Feeds the Orien at home whose own account is `id`, from the shared
    /// pantry. Its owner's day, as for the one in Messages.
    pub fn pet_feed_home(&self, owner: i64, id: i64, tz: i64, at: u64) -> Result<()> {
        let pet = self.pet(owner)?.context("Adopt an Orien first.")?;
        let home = self.homes(owner)?.into_iter().find(|h| h.account == id).context("That Orien doesn't live in your house.")?;
        let tz = zone(tz);
        let name = home.name.clone().unwrap_or_else(|| "Your Orien".into());
        ensure!(local_day(at, tz) - home.fed_day >= 1, "{name} has already eaten today.");
        ensure!(pet.meals > 0, "The pantry is empty. Buy food first.");
        ensure!(at as i64 - home.fed_at >= FEED_GAP as i64, "{name} only just ate. Try again a bit later.");
        let tx = self.db.unchecked_transaction()?;
        self.db.execute("UPDATE pets SET meals = meals - 1, tz = ?2 WHERE owner = ?1", params![owner, tz])?;
        self.db.execute(
            "UPDATE pet_home SET fed_days = fed_days + 1, fed_day = ?3, fed_at = ?4 WHERE owner = ?1 AND account = ?2",
            params![owner, id, local_day(at, tz), at as i64],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Feeds every Orien at home that can eat now, while the pantry lasts.
    /// Gives how many ate.
    pub fn pet_feed_homes(&self, owner: i64, tz: i64, at: u64) -> Result<usize> {
        let mut fed = 0;
        for home in self.homes(owner)? {
            if self.pet_feed_home(owner, home.account, tz, at).is_ok() {
                fed += 1;
            }
        }
        Ok(fed)
    }

    /// The Oriens at home as the app shows them.
    pub(super) fn pet_home_view(&self, owner: i64, at: u64) -> Result<Vec<Value>> {
        let Some(pet) = self.pet(owner)? else { return Ok(Vec::new()) };
        let today = local_day(at, pet.tz);
        Ok(self
            .homes(owner)?
            .into_iter()
            .map(|h| {
                let since = today - h.fed_day;
                let (evo, battle_level, battle_xp, level_xp, next_xp) =
                    crate::battle::growth::view_json(self.pet_battle_xp(h.account).unwrap_or(0));
                json!({
                    "id": h.account,
                    "name": h.name,
                    "seed": h.seed,
                    "stage": stage(h.fed_days).0,
                    "evo": evo,
                    "battle_level": battle_level,
                    "battle_xp": battle_xp,
                    "level_xp": level_xp,
                    "next_xp": next_xp,
                    "mood": mood(since),
                    "fed_days": h.fed_days,
                    "outfit": self.outfit(h.account).unwrap_or(Value::Null),
                    "fed_today": since <= 0,
                    "can_feed": since >= 1 && pet.meals > 0 && at as i64 - h.fed_at >= FEED_GAP as i64,
                })
            })
            .collect())
    }

    /// An Orien at home whose own account is `account`: (owner, seed, fed days).
    pub(super) fn pet_home_of_account(&self, account: i64) -> Result<Option<(i64, i64, i64)>> {
        Ok(self
            .db
            .query_row("SELECT owner, seed, fed_days FROM pet_home WHERE account = ?1", [account], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?)
    }
}

/// The outfit slots as an SQL list, for `slot IN (...)`.
pub(super) fn outfit_slots() -> String {
    crate::shop::OUTFIT.map(|slot| format!("'{slot}'")).join(",")
}

/// Looks and personality for a new Orien: its seed, two temperaments and
/// two likes (as JSON lists).
pub(super) fn hatchling() -> Result<(i64, String, String)> {
    let seed = u32::from_le_bytes(crate::store::random::<4>()?) as i64;
    let traits = two(TRAITS)?.map(|(name, _)| name);
    let likes = two(LIKES)?;
    Ok((seed, serde_json::to_string(&traits)?, serde_json::to_string(&likes)?))
}

#[derive(Deserialize)]
pub(crate) struct Switch {
    id: i64,
}

/// Buys one extra house (3 more Orien spots) for 300 Rays.
pub(super) async fn add_house(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    let store = app.store();
    let count = store.buy_house(owner, now()).map_err(refused)?;
    Ok(fresh(json!({ "count": count, "state": view(&store, owner, now())? })))
}

/// How the signed-in person's Oriens look, for the mini apps they let see them.
pub(super) async fn looks(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    Ok(fresh(json!({ "pets": app.reading()?.orien_looks(owner)? })))
}

/// The Orien at home `id` comes to Messages; the one there goes home.
pub(super) async fn switch(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<Switch>) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    let store = app.store();
    store.pet_switch(owner, request.id, now()).map_err(refused)?;
    Ok(fresh(json!({ "state": view(&store, owner, now())? })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pets::tests::{app_with, give_rays, hatched, signed_up};

    fn active(store: &Store, owner: i64) -> Option<i64> {
        store.pet(owner).unwrap().and_then(|p| p.account)
    }

    /// When `owner`'s first Orien hatched.
    fn hatch_time(store: &Store, owner: i64) -> u64 {
        store.pet(owner).unwrap().unwrap().hatched as u64
    }

    #[test]
    fn eggs_fill_a_house_of_three_and_each_orien_keeps_its_chat() {
        let store = Store::in_memory().unwrap();
        let maya = hatched(&store, "maya");
        let t = hatch_time(&store, maya);
        let first = active(&store, maya).unwrap();
        store.pet_say(maya, true, "hello first", "text", t + 100).unwrap();
        store.pet_memory_set(maya, "- likes tea", t + 100).unwrap();
        assert_eq!(store.egg_price(maya).unwrap(), Some(50));
        give_rays(&store, maya, 200);

        // The egg comes to Messages; the first one goes home with its chat.
        store.pet_rays(maya, "adopt", 0, 0, t + 1_000).unwrap();
        let egg = store.pet(maya).unwrap().unwrap();
        assert!(egg.account.is_none());
        assert_eq!(egg.fed_days, 1);
        assert_eq!(store.pet_messages(maya, None).unwrap().0.len(), 0);
        assert!(store.pet_memory(maya).unwrap().text.is_empty());
        let home = store.pet_home_view(maya, t + 1_000).unwrap();
        assert_eq!(home.len(), 1);
        assert_eq!(home[0]["id"], first);
        assert_eq!(home[0]["name"], "maya_pet");

        // An unnamed egg can't move home, so no switching or third egg yet.
        assert!(store.pet_switch(maya, first, t + 1_100).is_err());
        assert!(store.pet_rays(maya, "adopt", 0, 0, t + 1_100).is_err());
        store.pet_name(maya, "sprout", t + 1_200).unwrap();
        let second = active(&store, maya).unwrap();
        store.pet_say(maya, true, "hello second", "text", t + 1_300).unwrap();

        // Switching brings back the first one's chat and memories.
        store.pet_switch(maya, first, t + 1_400).unwrap();
        assert_eq!(active(&store, maya), Some(first));
        let (chat, _) = store.pet_messages(maya, None).unwrap();
        assert_eq!(chat.iter().map(|m| m["body"].as_str().unwrap()).collect::<Vec<_>>(), ["hello first"]);
        assert_eq!(store.pet_memory(maya).unwrap().text, "- likes tea");
        assert_eq!(store.pet_home_view(maya, t + 1_400).unwrap()[0]["id"], second);

        // The third egg costs 100, then the house is full.
        let before = store.shop_balance(maya).unwrap();
        store.pet_rays(maya, "adopt", 0, 0, t + 1_500).unwrap();
        assert_eq!(before - store.shop_balance(maya).unwrap(), 100 * RAY);
        assert_eq!(store.oriens(maya).unwrap().len(), 3);
        assert_eq!(store.egg_price(maya).unwrap(), None);
        store.pet_name(maya, "pebble", t + 1_600).unwrap();
        let full = store.pet_rays(maya, "adopt", 0, 0, t + 1_700).unwrap_err().to_string();
        assert!(full.contains("house is full"), "{full}");
        assert_eq!(store.oriens(maya).unwrap().iter().filter(|o| o.active).count(), 1);
    }

    #[test]
    fn each_orien_keeps_its_own_outfit_and_a_new_egg_starts_with_nothing_on() {
        let store = Store::in_memory().unwrap();
        let maya = hatched(&store, "maya");
        let t = hatch_time(&store, maya);
        let first = active(&store, maya).unwrap();
        give_rays(&store, maya, 2_000);
        store.shop_buy(maya, "hat-crown", None, t + 10).unwrap();
        store.shop_buy(maya, "back-cape", None, t + 10).unwrap();
        assert_eq!(store.outfit(maya).unwrap(), json!({ "hat": "hat-crown", "back": "back-cape" }));

        // The new egg has nothing on; the first one keeps its outfit at home.
        store.pet_rays(maya, "adopt", 0, 0, t + 1_000).unwrap();
        assert_eq!(store.outfit(maya).unwrap(), Value::Null, "the egg starts bare");
        let home = store.pet_home_view(maya, t + 1_000).unwrap();
        assert_eq!(home[0]["outfit"], json!({ "hat": "hat-crown", "back": "back-cape" }));
        let houses = world::houses::houses(&store, maya).unwrap();
        assert_eq!(houses[0][1].face(&store, maya).unwrap()["outfit"], json!({ "hat": "hat-crown", "back": "back-cape" }));
        assert_eq!(store.pet_face(first).unwrap().unwrap()["outfit"], json!({ "hat": "hat-crown", "back": "back-cape" }));
        assert_eq!(store.look(first).unwrap(), Value::Null, "never on its own look");

        // Dressing the new one, with pieces already bought, leaves the first alone.
        store.pet_name(maya, "sprout", t + 1_100).unwrap();
        let second = active(&store, maya).unwrap();
        store.shop_wear(maya, "hat", Some("hat-crown")).unwrap();
        store.shop_wear(maya, "hat", None).unwrap();
        store.shop_wear(maya, "back", Some("back-cape")).unwrap();
        assert_eq!(store.pet_face(second).unwrap().unwrap()["outfit"], json!({ "back": "back-cape" }));
        assert_eq!(store.pet_face(first).unwrap().unwrap()["outfit"], json!({ "hat": "hat-crown", "back": "back-cape" }));

        // Switching brings each one's own outfit with it.
        store.pet_switch(maya, first, t + 1_200).unwrap();
        assert_eq!(store.outfit(maya).unwrap(), json!({ "hat": "hat-crown", "back": "back-cape" }));
        assert_eq!(store.pet_face(second).unwrap().unwrap()["outfit"], json!({ "back": "back-cape" }));
        let team = store.oriens(maya).unwrap();
        assert_eq!(store.orien_outfit(maya, &team[1]).unwrap(), json!({ "back": "back-cape" }));

        // A reset takes its outfit off with it, and the next one comes in its own.
        store.pet_reset(maya).unwrap();
        assert_eq!(active(&store, maya), Some(second));
        assert_eq!(store.outfit(maya).unwrap(), json!({ "back": "back-cape" }));
        store.pet_reset(maya).unwrap();
        assert_eq!(store.outfit(maya).unwrap(), Value::Null, "nobody left wearing anything");
        assert!(store.shop_owns(maya, "hat-crown").unwrap(), "the pieces stay bought");
    }

    /// Asks for the signed-in person's Oriens as the wallet does for a mini app.
    async fn ask_looks(app: &Arc<App>, session: Option<&str>) -> (axum::http::StatusCode, Value) {
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let mut request = axum::http::Request::get("/api/market/pets/looks");
        if let Some(session) = session {
            request = request.header(header::COOKIE, format!("{}={session}", crate::api::COOKIE));
        }
        let response = crate::api::router(app.clone()).oneshot(request.body(axum::body::Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    #[tokio::test]
    async fn a_mini_app_sees_only_how_your_named_oriens_look() {
        use axum::http::StatusCode;
        let store = Store::in_memory().unwrap();
        let sam = signed_up(&store, "sam");
        let maya = hatched(&store, "maya");
        let t = hatch_time(&store, maya);
        let first = active(&store, maya).unwrap();
        give_rays(&store, maya, 2_000);
        store.shop_buy(maya, "hat-crown", None, t + 10).unwrap();
        store.pet_say(maya, true, "hello first", "text", t + 100).unwrap();
        store.pet_memory_set(maya, "- likes tea", t + 100).unwrap();
        // The first one goes home in its crown, and the new egg has no name yet.
        store.pet_rays(maya, "adopt", 0, 0, t + 1_000).unwrap();
        let (hers, his) = (store.start_session(maya).unwrap(), store.start_session(sam).unwrap());
        let app = app_with(store, Brain::Off);

        assert_eq!(ask_looks(&app, None).await.0, StatusCode::UNAUTHORIZED);
        assert_eq!(ask_looks(&app, Some(&his)).await, (StatusCode::OK, json!({ "pets": [] })), "no Orien, and never someone else's");
        let (status, body) = ask_looks(&app, Some(&hers)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let pets = body["pets"].as_array().unwrap();
        assert_eq!(pets.len(), 1, "the unnamed one is left out: {body}");
        assert_eq!((&pets[0]["id"], &pets[0]["outfit"]), (&json!(first), &json!({ "hat": "hat-crown" })));

        // Once named, the one in Messages comes first, in what its owner has on it.
        let second = {
            let store = app.store();
            store.pet_name(maya, "sprout", t + 1_100).unwrap();
            store.shop_buy(maya, "back-cape", None, t + 1_200).unwrap();
            store.db.execute("UPDATE pet_home SET fed_days = 30 WHERE account = ?1", [first]).unwrap();
            active(&store, maya).unwrap()
        };
        let seeds: Vec<i64> = app.store().oriens(maya).unwrap().iter().map(|o| o.seed).collect();
        let changes = || app.store().db.query_row("SELECT total_changes()", [], |r| r.get::<_, i64>(0)).unwrap();
        let before = changes();
        let (status, body) = ask_looks(&app, Some(&hers)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(changes(), before, "it only reads");
        // The whole answer, so nothing else is ever in it.
        assert_eq!(
            body,
            json!({ "pets": [
                { "id": second, "name": "sprout", "seed": seeds[0], "stage": "Visitor", "evo": 0, "outfit": { "back": "back-cape" } },
                { "id": first, "name": "maya_pet", "seed": seeds[1], "stage": "Regular", "evo": 0, "outfit": { "hat": "hat-crown" } },
            ] })
        );

        // With nothing on, the outfit is null and still there.
        app.store().shop_wear(maya, "back", None).unwrap();
        let (_, body) = ask_looks(&app, Some(&hers)).await;
        assert_eq!(body["pets"][0].as_object().unwrap().get("outfit"), Some(&Value::Null));
        for pet in body["pets"].as_array().unwrap() {
            let mut keys: Vec<&str> = pet.as_object().unwrap().keys().map(String::as_str).collect();
            keys.sort();
            assert_eq!(keys, ["evo", "id", "name", "outfit", "seed", "stage"]);
        }
    }

    #[test]
    fn oriens_at_home_eat_from_the_shared_pantry_once_a_day() {
        let store = Store::in_memory().unwrap();
        let sam = hatched(&store, "sam");
        let t = hatch_time(&store, sam);
        let first = active(&store, sam).unwrap();
        give_rays(&store, sam, 100);
        store.pet_rays(sam, "adopt", 0, 0, t + 10).unwrap();
        let meals = store.pet(sam).unwrap().unwrap().meals;
        let later = t + 2 * DAY;
        let home = &store.pet_home_view(sam, later).unwrap()[0];
        assert_eq!(home["can_feed"], true);
        assert_eq!(home["fed_today"], false);
        assert_eq!(store.pet_feed_homes(sam, 0, later).unwrap(), 1);
        assert_eq!(store.pet(sam).unwrap().unwrap().meals, meals - 1);
        assert!(store.pet_feed_home(sam, first, 0, later + 60).is_err());
        let home = &store.pet_home_view(sam, later).unwrap()[0];
        assert_eq!(home["fed_today"], true);
        assert_eq!(home["fed_days"], 2);
    }

    #[test]
    fn a_reset_brings_the_next_orien_from_home_and_others_cant_take_one() {
        let store = Store::in_memory().unwrap();
        let maya = hatched(&store, "maya");
        let sam = hatched(&store, "sam");
        let t = hatch_time(&store, maya);
        let first = active(&store, maya).unwrap();
        give_rays(&store, maya, 100);
        store.pet_rays(maya, "adopt", 0, 0, t + 10).unwrap();
        store.pet_name(maya, "sprout", t + 20).unwrap();
        assert!(store.pet_switch(sam, first, t + 30).is_err());
        assert!(store.pet_feed_home(sam, first, 0, t + 2 * DAY).is_err());
        assert_eq!(store.pet_face(first).unwrap().unwrap()["owner"], "maya");
        store.pet_reset(maya).unwrap();
        assert_eq!(active(&store, maya), Some(first));
        assert!(store.pet_home_view(maya, t + 40).unwrap().is_empty());
        assert_eq!(store.egg_price(maya).unwrap(), Some(50));
    }
}
