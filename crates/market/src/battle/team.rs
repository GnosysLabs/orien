//! Which Oriens someone can field: their own, and Oriens they may borrow
//! for the adventure.
//!
//! A team is one to three Oriens, at least one of them your own. Up to two
//! can be borrowed from your crewmates (offered first) and from people
//! whose Orien lives in your district of the Orienverse (the same 40
//! plots), never from suspended accounts or from anyone either of you has
//! shut out. You play a borrowed Orien's cards; its owner gets no Rays and
//! nothing happens to it.
//!
//! Every read of pets for battles is here, in `own_oriens`, `lenders` and
//! `home_district`. Someone's Oriens come from `Store::oriens` (pets/
//! house.rs): the one in Messages and the ones at home. An Orien's id in
//! battles is its own account id, which it gets when named and keeps when
//! it moves between Messages and home, so only named Oriens can fight.

use std::collections::HashSet;

use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

use super::cards;
use super::engine::{Fighter, fighter_json};
use super::growth;
use super::parts;
use crate::pets::{self, OrienRef};
use crate::store::Store;

/// The most Oriens offered to borrow.
pub const MOST_LENDERS: usize = 30;
/// Plots in a district of the Orienverse (pets/world.rs).
const DISTRICT: i64 = 40;

/// Whose Orien it is, as the apps show them.
#[derive(Debug, Clone)]
pub struct Owner {
    pub id: i64,
    pub name: String,
    pub picture: Option<String>,
    pub look: Value,
}

/// An Orien that can be fielded.
#[derive(Debug, Clone)]
pub struct Member {
    /// Its id in battles: its owner's account id while each account has one.
    pub id: i64,
    pub name: String,
    pub owner: Owner,
    pub seed: i64,
    /// Visitor, Local, Regular or Legend.
    pub stage: &'static str,
    /// Battle evolution form (0 = Base, 1 = Evolved, 2 = Final), level (1..=30) and XP.
    pub evo: u8,
    pub battle_level: u32,
    pub battle_xp: i64,
    /// Fed today, in its owner's day.
    pub fed: bool,
    pub outfit: Value,
    /// For one that can be borrowed: "crew" or "district".
    pub via: Option<&'static str>,
}

impl Member {
    /// One of `owner`'s named Oriens. Its day runs in the owner's time
    /// zone, kept with the one in Messages. Each wears its own outfit.
    fn of(store: &Store, owner: i64, orien: &OrienRef, via: Option<&'static str>, at: u64) -> Result<Option<Member>> {
        let Some(id) = orien.account else { return Ok(None) };
        let Some(active) = store.pet(owner)? else { return Ok(None) };
        let fed_day: i64 = if orien.active {
            active.fed_day
        } else {
            match store.db.query_row("SELECT fed_day FROM pet_home WHERE account = ?1", [id], |r| r.get(0)).optional()? {
                Some(day) => day,
                None => return Ok(None),
            }
        };
        let (name, picture): (String, Option<String>) =
            store.db.query_row("SELECT name, picture FROM accounts WHERE id = ?1", [owner], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let battle_xp = store.pet_battle_xp(id)?;
        let (evo, battle_level, battle_xp, _, _) = growth::view_json(battle_xp);
        Ok(Some(Member {
            id,
            name: orien.name.clone().unwrap_or_else(|| "Orien".into()),
            owner: Owner { id: owner, name, picture, look: store.look(owner)? },
            seed: orien.seed,
            stage: pets::stage(orien.fed_days).0,
            evo,
            battle_level,
            battle_xp,
            fed: pets::local_day(at, active.tz) == fed_day,
            outfit: store.orien_outfit(owner, orien)?,
            via,
        }))
    }

    pub fn borrowed(&self) -> bool {
        self.via.is_some()
    }

    /// How it enters a battle: its parts' class, cards, eye trait and
    /// stats, boosted by its battle evolution form. A borrowed one's look
    /// names its owner.
    pub fn fighter(&self) -> Fighter {
        let kit = cards::kit(&parts::looks(self.seed));
        let (health_pct, damage_pct) = growth::bonuses(self.evo);
        let owner = self.via.map(|_| json!({ "name": self.owner.name, "picture": self.owner.picture, "look": self.owner.look }));
        Fighter {
            name: self.name.clone(),
            class: kit.class,
            cards: kit.cards,
            eyes: Some(kit.eyes),
            stats: kit.stats,
            health_pct,
            damage_pct,
            boss: None,
            look: json!({ "kind": "orien", "seed": self.seed, "outfit": self.outfit, "stage": self.stage, "evo": self.evo, "owner": owner }),
        }
    }

    /// As the adventure lists it: the fighter at the front at full health,
    /// with its id, seed, stage, evolution, battle XP, fed and outfit; one to
    /// borrow also with its owner and how it is known.
    pub fn json(&self) -> Value {
        let mut out = fighter_json(0, &self.fighter());
        let (level_xp, next_xp) = growth::progress(self.battle_xp);
        out["id"] = json!(self.id);
        out["seed"] = json!(self.seed);
        out["stage"] = json!(self.stage);
        out["evo"] = json!(self.evo);
        out["battle_level"] = json!(self.battle_level);
        out["battle_xp"] = json!(self.battle_xp);
        out["level_xp"] = json!(level_xp);
        out["next_xp"] = json!(next_xp);
        out["fed"] = json!(self.fed);
        out["outfit"] = self.outfit.clone();
        if let Some(via) = self.via {
            out["owner"] = json!({ "id": self.owner.id, "name": self.owner.name, "picture": self.owner.picture, "look": self.owner.look });
            out["via"] = json!(via);
        }
        out
    }
}

/// `owner`'s own named Oriens, the one in Messages first.
pub fn own_oriens(store: &Store, owner: i64, at: u64) -> Result<Vec<Member>> {
    let mut out = Vec::new();
    for orien in store.oriens(owner)? {
        if let Some(member) = Member::of(store, owner, &orien, None, at)? {
            out.push(member);
        }
    }
    Ok(out)
}

/// Oriens `owner` may borrow: their crewmates' first, then their district
/// neighbours', at most `MOST_LENDERS`.
pub fn lenders(store: &Store, owner: i64, at: u64) -> Result<Vec<Member>> {
    let mut crew = store.db.prepare_cached(
        "SELECT m.account FROM crew_members m JOIN crew_members me ON me.crew = m.crew
         WHERE me.account = ?1 AND m.account != ?1 ORDER BY m.joined, m.account",
    )?;
    let crew: Vec<i64> = crew.query_map([owner], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let district: Vec<i64> = match home_district(store, owner)? {
        Some(district) => {
            let mut near = store
                .db
                .prepare_cached("SELECT owner FROM orien_homes WHERE plot > ?1 AND plot <= ?2 AND owner != ?3 GROUP BY owner ORDER BY MIN(plot)")?;
            near.query_map(params![district * DISTRICT, (district + 1) * DISTRICT, owner], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?
        }
        None => Vec::new(),
    };
    let mut seen = HashSet::from([owner]);
    let mut out = Vec::new();
    for (account, via) in crew.into_iter().map(|a| (a, "crew")).chain(district.into_iter().map(|a| (a, "district"))) {
        if out.len() >= MOST_LENDERS {
            break;
        }
        if !seen.insert(account) || store.is_suspended(account)? || store.blocked_either(owner, account)? {
            continue;
        }
        for orien in store.oriens(account)? {
            if out.len() >= MOST_LENDERS {
                break;
            }
            if let Some(id) = orien.account
                && store.is_suspended(id)?
            {
                continue;
            }
            if let Some(member) = Member::of(store, account, &orien, Some(via), at)? {
                out.push(member);
            }
        }
    }
    Ok(out)
}

/// The district `owner`'s Orien lives in, if they have one.
pub fn home_district(store: &Store, owner: i64) -> Result<Option<i64>> {
    Ok(store
        .db
        .query_row("SELECT (plot - 1) / ?2 FROM orien_homes WHERE owner = ?1 AND house = 0", params![owner, DISTRICT], |r| r.get(0))
        .optional()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::adventure::tests::{AT, crew, orien, player};

    #[test]
    fn your_own_orien_fights_as_its_parts_say() {
        let store = Store::in_memory().unwrap();
        let sam = store.create_account("sam", "sam").unwrap().id;
        assert!(own_oriens(&store, sam, AT).unwrap().is_empty(), "no Orien yet");
        let maya = player(&store, "maya");
        let orien_id = orien(&store, maya);
        let own = own_oriens(&store, maya, AT).unwrap();
        assert_eq!(own.len(), 1);
        let orien = &own[0];
        assert_eq!((orien.id, orien.owner.id, orien.name.as_str(), orien.stage, orien.fed, orien.borrowed()), (orien_id, maya, "maya_pet", "Visitor", true, false));
        let fighter = orien.fighter();
        let kit = cards::kit(&parts::looks(orien.seed));
        assert_eq!((fighter.class, fighter.cards, fighter.eyes, fighter.stats), (kit.class, kit.cards, Some(kit.eyes), kit.stats));
        assert_eq!((fighter.health_pct, fighter.damage_pct, fighter.boss), (100, 100, None));
        assert_eq!(fighter.look, json!({ "kind": "orien", "seed": orien.seed, "outfit": null, "stage": "Visitor", "evo": 0, "owner": null }));
        let listed = orien.json();
        assert_eq!((&listed["id"], &listed["fed"], &listed["slot"], &listed["owner"]), (&json!(orien_id), &json!(true), &json!(0), &Value::Null));
        // One at home fights too, under its own account id, in its own outfit (none here).
        let home = store.create_account("maya_home", "maya_home").unwrap().id;
        let today = pets::local_day(AT, 0);
        store
            .db
            .execute(
                "INSERT INTO pet_home (owner, account, seed, traits, likes, hatched, fed_days, fed_day, fed_at, moved)
                 VALUES (?1, ?2, 77, '[]', '[]', 1, 8, ?3, 1, 1)",
                params![maya, home, today - 1],
            )
            .unwrap();
        let own = own_oriens(&store, maya, AT).unwrap();
        assert_eq!(own.len(), 2);
        assert_eq!((own[1].id, own[1].seed, own[1].stage, own[1].fed, &own[1].outfit), (home, 77, "Local", false, &Value::Null));
        // Not fed today; an Orien without a name can't fight.
        store.db.execute("UPDATE pets SET fed_day = fed_day - 1 WHERE owner = ?1", [maya]).unwrap();
        assert!(!own_oriens(&store, maya, AT).unwrap()[0].fed);
        store.db.execute("UPDATE pets SET account = NULL WHERE owner = ?1", [maya]).unwrap();
        assert_eq!(own_oriens(&store, maya, AT).unwrap().iter().map(|m| m.id).collect::<Vec<_>>(), [home]);
    }

    #[test]
    fn crewmates_come_first_and_at_most_thirty_are_offered() {
        let store = Store::in_memory().unwrap();
        let maya = player(&store, "maya");
        let neighbours: Vec<i64> = (0..31).map(|i| player(&store, &format!("near{i}"))).collect();
        let sam = player(&store, "sam");
        crew(&store, &[maya, sam]);
        assert_eq!(home_district(&store, sam).unwrap(), Some(0));
        let offered = lenders(&store, maya, AT).unwrap();
        assert_eq!(offered.len(), MOST_LENDERS);
        assert_eq!((offered[0].owner.id, offered[0].via), (sam, Some("crew")));
        assert_eq!(offered[1..].iter().map(|m| m.owner.id).collect::<Vec<_>>(), neighbours[..MOST_LENDERS - 1]);
        let lent = &offered[0];
        assert_eq!(lent.fighter().look["owner"], json!({ "name": "sam", "picture": null, "look": null }));
        let listed = lent.json();
        assert_eq!((&listed["owner"], &listed["via"]), (&json!({ "id": sam, "name": "sam", "picture": null, "look": null }), &json!("crew")));
        // Someone without an Orien has no district and only crewmates to borrow from.
        let eve = store.create_account("eve", "eve").unwrap().id;
        assert_eq!(home_district(&store, eve).unwrap(), None);
        assert!(lenders(&store, eve, AT).unwrap().is_empty());
    }
}
