//! Each of someone's houses has its own plot on the map (orien_homes.house).
//! The Oriens in house k are the ones the House panel puts there: all of
//! them in order (the one in Messages first, then the ones at home by id),
//! three to a house. The first Orien in a house leads its life in the
//! village; the others are its housemates.
use crate::pets::{HOUSE, stage};
use crate::store::Store;
use anyhow::Result;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::collections::hash_map::Entry;

/// One Orien, as the map and the village see it.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::pets) struct Dweller {
    /// Its own account; none for an egg in Messages not named yet.
    pub account: Option<i64>,
    pub name: Option<String>,
    pub seed: i64,
    pub fed_days: i64,
    pub traits: Vec<String>,
    pub likes: Vec<String>,
    pub hatched: i64,
    /// The one in Messages.
    pub active: bool,
}

impl Dweller {
    pub fn evo(&self, store: &Store) -> Result<u8> {
        match self.account {
            Some(account) => store.pet_evo(account),
            None => Ok(crate::battle::growth::evo(0)),
        }
    }

    /// The one in Messages wears its owner's outfit slots, one at home its
    /// own (pets/house.rs).
    pub fn outfit(&self, store: &Store, owner: i64) -> Result<Value> {
        match (self.active, self.account) {
            (false, Some(account)) => store.outfit(account),
            _ => store.outfit(owner),
        }
    }

    /// As a housemate on the map.
    pub fn face(&self, store: &Store, owner: i64) -> Result<Value> {
        Ok(json!({
            "name": self.name,
            "seed": self.seed,
            "stage": stage(self.fed_days).0,
            "evo": self.evo(store)?,
            "outfit": self.outfit(store, owner)?,
        }))
    }
}

/// `owner`'s houses in order, each with the Oriens living in it in order.
/// Houses bought but not lived in yet are empty.
pub(in crate::pets) fn houses(store: &Store, owner: i64) -> Result<Vec<Vec<Dweller>>> {
    let mut query = store.db.prepare_cached(
        "SELECT p.account, a.name, p.seed, p.fed_days, p.traits, p.likes, p.hatched, 0 AS place FROM pets p
         LEFT JOIN accounts a ON a.id = p.account WHERE p.owner = ?1
         UNION ALL
         SELECT h.account, a.name, h.seed, h.fed_days, h.traits, h.likes, h.hatched, h.id FROM pet_home h
         LEFT JOIN accounts a ON a.id = h.account WHERE h.owner = ?1
         ORDER BY place",
    )?;
    let list = |text: String| serde_json::from_str::<Vec<String>>(&text).unwrap_or_default();
    let everyone = query
        .query_map([owner], |r| {
            Ok(Dweller {
                account: r.get(0)?,
                name: r.get(1)?,
                seed: r.get(2)?,
                fed_days: r.get(3)?,
                traits: list(r.get(4)?),
                likes: list(r.get(5)?),
                hatched: r.get(6)?,
                active: r.get::<_, i64>(7)? == 0,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut houses: Vec<Vec<Dweller>> =
        everyone.chunks(HOUSE as usize).map(<[_]>::to_vec).collect();
    let count = store.house_count(owner)? as usize;
    while houses.len() < count {
        houses.push(Vec::new());
    }
    Ok(houses)
}

/// `houses` for each owner once, for a whole district.
pub(super) fn houses_of<'a>(
    store: &Store,
    known: &'a mut HashMap<i64, Vec<Vec<Dweller>>>,
    owner: i64,
) -> Result<&'a [Vec<Dweller>]> {
    Ok(match known.entry(owner) {
        Entry::Occupied(found) => found.into_mut(),
        Entry::Vacant(slot) => slot.insert(houses(store, owner)?),
    })
}
