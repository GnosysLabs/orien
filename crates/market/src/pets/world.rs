//! The market owns the addresses and the clock. A desktop renders just one
//! neighborhood at a time, without polling for every step of every Orien.
use super::{fresh, owner_of, stage};
use crate::api::{App, Failure};
use crate::store::Store;
use anyhow::Result;
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use houses::{Dweller, houses_of};
use rusqlite::OptionalExtension;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
pub(super) mod houses;
pub(crate) mod life;
pub(super) mod projects;

// Part of the v1 map layout. Never compact plots after a pet is removed.
const SIZE: i64 = 40;

pub(super) fn create_homes(store: &Store) -> Result<()> {
    give_each_house_a_plot(store)?;
    // A plot for each house (pets/house.rs): the first when the first
    // Orien hatches, before it even has a name, and one more as each extra
    // house is bought. Backfill only houses without one: first houses in
    // hatch order, then extra ones in the order they were bought. The
    // triggers are made again each start, so their bodies stay current.
    let tx = store.db.unchecked_transaction()?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS orien_homes (
             plot INTEGER PRIMARY KEY AUTOINCREMENT,
             owner INTEGER NOT NULL REFERENCES pets(owner) ON DELETE CASCADE,
             -- Which of the owner's houses, 0 for the first (the one with
             -- the Orien in Messages).
             house INTEGER NOT NULL DEFAULT 0,
             UNIQUE(owner, house)
         );
         DROP TRIGGER IF EXISTS orien_move_in;
         CREATE TRIGGER orien_move_in AFTER INSERT ON pets
         BEGIN
             INSERT INTO orien_homes(owner, house)
                 SELECT NEW.owner, n.house FROM (SELECT 0 house UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3) n
                 WHERE n.house < MAX(1, COALESCE((SELECT count FROM pet_houses WHERE owner=NEW.owner), 1))
                   AND NOT EXISTS (SELECT 1 FROM orien_homes WHERE owner=NEW.owner AND house=n.house)
                 ORDER BY n.house;
         END;
         DROP TRIGGER IF EXISTS orien_house_bought;
         CREATE TRIGGER orien_house_bought AFTER INSERT ON pet_houses
         BEGIN
             INSERT INTO orien_homes(owner, house)
                 SELECT NEW.owner, n.house FROM (SELECT 0 house UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3) n
                 WHERE n.house < NEW.count AND EXISTS (SELECT 1 FROM pets WHERE owner=NEW.owner)
                   AND NOT EXISTS (SELECT 1 FROM orien_homes WHERE owner=NEW.owner AND house=n.house)
                 ORDER BY n.house;
         END;
         DROP TRIGGER IF EXISTS orien_house_added;
         CREATE TRIGGER orien_house_added AFTER UPDATE OF count ON pet_houses
         BEGIN
             INSERT INTO orien_homes(owner, house)
                 SELECT NEW.owner, n.house FROM (SELECT 0 house UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3) n
                 WHERE n.house < NEW.count AND EXISTS (SELECT 1 FROM pets WHERE owner=NEW.owner)
                   AND NOT EXISTS (SELECT 1 FROM orien_homes WHERE owner=NEW.owner AND house=n.house)
                 ORDER BY n.house;
         END;
         INSERT INTO orien_homes(owner, house)
             SELECT p.owner, 0 FROM pets p LEFT JOIN orien_homes h ON h.owner=p.owner AND h.house=0
             WHERE h.plot IS NULL ORDER BY p.hatched, p.owner;
         INSERT INTO orien_homes(owner, house)
             SELECT c.owner, n.house FROM pet_houses c JOIN pets p ON p.owner=c.owner
             JOIN (SELECT 1 house UNION ALL SELECT 2 UNION ALL SELECT 3) n ON n.house < c.count
             WHERE NOT EXISTS (SELECT 1 FROM orien_homes WHERE owner=c.owner AND house=n.house)
             ORDER BY c.updated, c.owner, n.house;",
    )?;
    tx.commit()?;
    projects::create(store)?;
    life::create(store)
}

/// Stores from before a plot per house had one plot per owner, `owner`
/// UNIQUE. SQLite cannot drop a UNIQUE, so the table is rebuilt once,
/// keeping every plot and never handing an old plot out again, with
/// foreign keys off so the visits, bonds and keepsakes of each plot stay.
fn give_each_house_a_plot(store: &Store) -> Result<()> {
    let old: bool = store.db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='orien_homes')
            AND NOT EXISTS(SELECT 1 FROM pragma_table_info('orien_homes') WHERE name='house')",
        [],
        |r| r.get(0),
    )?;
    if !old {
        return Ok(());
    }
    // Foreign keys can only be turned off outside a transaction.
    store.db.execute_batch("PRAGMA foreign_keys = OFF;")?;
    let rebuilt = (|| -> Result<()> {
        // Were they still on, dropping the table would take every plot's
        // visits, friends and keepsakes with it.
        let on: bool = store.db.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?;
        anyhow::ensure!(!on, "foreign keys must be off to give each house a plot");
        let tx = store.db.unchecked_transaction()?;
        // Each table pointing at a plot, to check nothing was left behind.
        let tables: Vec<String> = tx
            .prepare(
                "SELECT DISTINCT m.name FROM sqlite_master m, pragma_foreign_key_list(m.name) f
                 WHERE m.type='table' AND f.\"table\"='orien_homes' ORDER BY m.name",
            )?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let broken = |tx: &rusqlite::Transaction| -> Result<i64> {
            let mut count = 0;
            for table in tables.iter().map(String::as_str).chain(["orien_homes"]) {
                count += tx.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check(?1)", [table], |r| {
                    r.get::<_, i64>(0)
                })?;
            }
            Ok(count)
        };
        let before = broken(&tx)?;
        let sequence: i64 = tx.query_row(
            "SELECT COALESCE(MAX(seq), 0) FROM sqlite_sequence WHERE name='orien_homes'",
            [],
            |r| r.get(0),
        )?;
        // The trigger names the old table; renaming over it fails while it's there.
        tx.execute_batch(
            "DROP TRIGGER IF EXISTS orien_move_in;
             DROP TABLE IF EXISTS orien_homes_new;
             CREATE TABLE orien_homes_new (
                 plot INTEGER PRIMARY KEY AUTOINCREMENT,
                 owner INTEGER NOT NULL REFERENCES pets(owner) ON DELETE CASCADE,
                 house INTEGER NOT NULL DEFAULT 0,
                 UNIQUE(owner, house)
             );
             INSERT INTO orien_homes_new(plot, owner, house) SELECT plot, owner, 0 FROM orien_homes ORDER BY plot;
             DROP TABLE orien_homes;
             ALTER TABLE orien_homes_new RENAME TO orien_homes;",
        )?;
        // The copy only counts up to the last plot still there.
        tx.execute(
            "UPDATE sqlite_sequence SET seq=MAX(seq, ?1) WHERE name='orien_homes'",
            [sequence],
        )?;
        tx.execute(
            "INSERT INTO sqlite_sequence(name, seq) SELECT 'orien_homes', ?1
             WHERE NOT EXISTS (SELECT 1 FROM sqlite_sequence WHERE name='orien_homes')",
            [sequence],
        )?;
        let after = broken(&tx)?;
        anyhow::ensure!(after <= before, "moving to a plot per house would break {} links", after - before);
        tx.commit()?;
        Ok(())
    })();
    store.db.execute_batch("PRAGMA foreign_keys = ON;")?;
    rebuilt
}

#[derive(Deserialize)]
pub(super) struct Visit {
    district: Option<u32>,
}

pub(super) async fn read(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Query(visit): Query<Visit>,
) -> Result<Response, Failure> {
    let viewer = owner_of(&app, &headers)?;
    let store = app.store();
    let mut snapshot = neighborhood(&store, viewer, visit.district)?;
    // An opaque ticket proves the member loaded this district during this
    // village day. No visit history needs to be kept.
    if let Some(district) = snapshot["district"].as_u64()
        && !store.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM passport_discoveries WHERE account=?1 AND stamp='telescope')",
            [viewer], |row| row.get::<_, bool>(0),
        ).map_err(anyhow::Error::from)?
    {
        snapshot["skyTicket"] = json!(sky_ticket(viewer, district as u32, crate::store::now()));
    }
    snapshot["time"] = json!(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    );
    Ok(fresh(snapshot))
}

#[cfg(test)]
pub(crate) fn night_visit_for_test(viewer: i64) -> (u64, String) {
    let at = ((2_000_000 * life::DAY + 6) * life::TURN) as u64;
    (at, sky_ticket(viewer, 0, at))
}

fn sky_ticket(viewer: i64, district: u32, at: u64) -> String {
    static KEY: std::sync::LazyLock<[u8; 32]> = std::sync::LazyLock::new(|| {
        let mut key = [0; 32];
        getrandom::fill(&mut key).expect("system randomness");
        key
    });
    let day = at / (life::TURN * life::DAY) as u64;
    blake3::keyed_hash(&KEY, format!("{viewer}/{district}/{day}").as_bytes()).to_hex().to_string()
}

pub(crate) fn night_seal(store: &Store, viewer: i64, district: u32, ticket: &str, at: u64) -> Result<()> {
    let turn = at as i64 / life::TURN;
    anyhow::ensure!(
        turn % life::DAY >= 6 && ticket == sky_ticket(viewer, district, at),
        "Visit the observatory during village night."
    );
    let ready: bool = store.db.query_row(
        "SELECT EXISTS(SELECT 1 FROM orien_projects WHERE district=?1 AND project='observatory'
         AND finished IS NOT NULL AND finished<=?2)",
        [i64::from(district), turn], |row| row.get(0),
    )?;
    anyhow::ensure!(ready, "The observatory is still under construction.");
    Ok(())
}

fn neighborhood(store: &Store, viewer: i64, requested: Option<u32>) -> Result<Value> {
    // The first house is the one with the Orien in Messages.
    let mine = store
        .db
        .query_row(
            "SELECT plot FROM orien_homes WHERE owner=?1 AND house=0",
            [viewer],
            |r| r.get::<_, i64>(0),
        )
        .optional()?;
    let houses: Vec<i64> = store
        .db
        .prepare_cached("SELECT plot FROM orien_homes WHERE owner=?1 ORDER BY house")?
        .query_map([viewer], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let last: i64 =
        store
            .db
            .query_row("SELECT COALESCE(MAX(plot),0) FROM orien_homes", [], |r| {
                r.get(0)
            })?;
    let districts = ((last + SIZE - 1) / SIZE).max(1);
    let district = requested
        .map(i64::from)
        .unwrap_or_else(|| (mine.unwrap_or(1) - 1) / SIZE)
        .min(districts - 1);
    let start = district * SIZE;
    // Filter both accounts in either direction. Gaps are intentional: a
    // different viewer's block list must never move anyone else's house.
    let plots: Vec<(i64, i64, i64, String, Option<String>)> = store
        .db
        .prepare_cached(
            "WITH hidden(id) AS (
                 SELECT account FROM suspended
                 UNION SELECT blocker FROM blocks WHERE blocked=?1
                 UNION SELECT blocked FROM blocks WHERE blocker=?1
             )
             SELECT h.plot, h.owner, h.house, owner.name, owner.picture
             FROM orien_homes h JOIN accounts owner ON owner.id=h.owner
             WHERE h.plot>?2 AND h.plot<=?3
               AND NOT EXISTS (SELECT 1 FROM hidden WHERE id=h.owner)
             ORDER BY h.plot",
        )?
        .query_map([viewer, start, start + SIZE], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut known = HashMap::new();
    let mut residents = Vec::new();
    // The housemates shown in each house, for what they get up to.
    let mut crews: HashMap<i64, (i64, Vec<Dweller>)> = HashMap::new();
    for (plot, owner, house, name, picture) in plots {
        // A house nobody lives in yet keeps its plot, empty.
        let Some([lead, others @ ..]) = houses_of(store, &mut known, owner)?
            .get(house as usize)
            .map(Vec::as_slice)
        else {
            continue;
        };
        if hidden(store, viewer, lead.account)? {
            continue;
        }
        let mut mates = Vec::new();
        for mate in others {
            if !hidden(store, viewer, mate.account)? {
                mates.push(mate.clone());
            }
        }
        residents.push(json!({
            "plot": plot,
            "house": house,
            "name": lead.name,
            "owner": {
                "name": name,
                "picture": picture,
                "look": store.look(owner)?,
            },
            "seed": lead.seed,
            "stage": stage(lead.fed_days).0,
            "evo": lead.evo(store)?,
            "outfit": lead.outfit(store, owner)?,
            // The other Oriens living in this house (pets/house.rs).
            "housemates": mates
                .iter()
                .map(|mate| mate.face(store, owner))
                .collect::<Result<Vec<_>>>()?,
        }));
        crews.insert(plot, (owner, mates));
    }
    let at = crate::store::now();
    let timeline = life::timeline(store, district, at, &mut residents, &crews)?;
    let turn = at as i64 / life::TURN;
    let mut village = life::history::read(store, district, turn, &residents)?;
    village["projects"] = projects::status(store, viewer, district, at as i64)?;
    Ok(
        json!({"layout": 1, "district": district, "districts": districts, "mine": mine,
              "houses": houses, "residents": residents, "timeline": timeline, "village": village}),
    )
}

/// Whether `viewer` doesn't get to see the Orien with account `account`:
/// it's suspended, or one has blocked the other.
fn hidden(store: &Store, viewer: i64, account: Option<i64>) -> Result<bool> {
    let Some(account) = account else { return Ok(false) };
    Ok(store
        .db
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM suspended WHERE account=?2)
                 OR EXISTS(SELECT 1 FROM blocks WHERE (blocker=?1 AND blocked=?2) OR (blocker=?2 AND blocked=?1))",
        )?
        .query_row([viewer, account], |r| r.get(0))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pets::tests::{give_rays, hatched};

    #[test]
    fn night_seal_needs_a_visit_to_a_completed_observatory_at_night() {
        let store = Store::in_memory().unwrap();
        let day = (life::TURN * life::DAY) as u64;
        let night = 6 * life::TURN as u64;
        let ticket = sky_ticket(1, 0, night);
        assert!(night_seal(&store, 1, 0, &ticket, night).is_err());
        store.db.execute("INSERT INTO orien_projects VALUES(0,'observatory',10,5)", []).unwrap();
        assert!(night_seal(&store, 1, 0, &ticket, night).is_ok());
        assert!(night_seal(&store, 1, 0, &ticket, night - 1).is_err());
        assert!(night_seal(&store, 2, 0, &ticket, night).is_err());
        assert!(night_seal(&store, 1, 0, &ticket, night + day).is_err());
    }

    #[test]
    fn homes_follow_hatches_and_only_the_owner_controls_the_look() {
        let store = Store::in_memory().unwrap();
        let maya = hatched(&store, "maya");
        let sam = hatched(&store, "sam");
        store
            .db
            .execute_batch("DROP TRIGGER orien_move_in; DROP TABLE orien_homes;")
            .unwrap();
        create_homes(&store).unwrap();
        create_homes(&store).unwrap();
        let initial = neighborhood(&store, sam, None).unwrap();
        assert_eq!(initial["mine"], 2);
        assert_eq!(initial["residents"][0]["name"], "maya_pet");
        assert_eq!(initial["residents"][0]["owner"]["name"], "maya");
        assert_eq!(initial["residents"][0].as_object().unwrap().len(), 11);
        assert_eq!(initial["residents"][0]["house"], 0);
        assert_eq!(initial["houses"], json!([2]));
        assert_eq!(initial["residents"][0]["evo"], 0);
        assert_eq!(initial["residents"][0]["housemates"], json!([]));
        assert!(initial["residents"][0]["decor"].is_string());
        assert_eq!(initial["residents"][0]["friends"],json!([]));
        store
            .db
            .execute("INSERT INTO shop_free(account) VALUES (?1)", [maya])
            .unwrap();
        store.shop_wear(maya, "hat", Some("hat-crown")).unwrap();
        store
            .shop_wear(maya, "frame", Some("frame-aurora"))
            .unwrap();
        store.shop_wear(maya, "name", Some("name-aurora")).unwrap();
        store.set_picture(maya, "portrait.jpg").unwrap();
        store.pet_name(maya, "sunbeam", 123).unwrap();
        let after = neighborhood(&store, sam, None).unwrap();
        let pet = &after["residents"][0];
        assert_eq!(pet["name"], "sunbeam");
        assert_eq!(
            pet["owner"],
            json!({"name":"maya", "picture":"portrait.jpg", "look":{"frame":"frame-aurora","name":"name-aurora"}})
        );
        assert_eq!(pet["plot"], 1);
        assert_eq!(pet["outfit"], json!({"hat":"hat-crown"}));
        assert_eq!(
            neighborhood(&store, maya, None).unwrap()["residents"],
            after["residents"]
        );
        store.block_account(maya, sam, true).unwrap();
        let filtered = neighborhood(&store, sam, None).unwrap();
        assert_eq!(filtered["residents"], json!([initial["residents"][1]]));
        store.pet_reset(maya).unwrap();
        assert_eq!(neighborhood(&store, sam, None).unwrap()["mine"], 2);
        store
            .db
            .execute(
                "UPDATE sqlite_sequence SET seq=40 WHERE name='orien_homes'",
                [],
            )
            .unwrap();
        let new_owner = hatched(&store, "sora");
        let next = neighborhood(&store, new_owner, None).unwrap();
        assert_eq!(next["district"], 1);
        assert_eq!(next["districts"], 2);
        assert_eq!(next["residents"][0]["plot"], 41);
        assert_eq!(
            neighborhood(&store, sam, Some(1)).unwrap()["residents"],
            next["residents"]
        );
    }

    fn plots(store: &Store, owner: i64) -> Vec<(i64, i64)> {
        store
            .db
            .prepare("SELECT plot, house FROM orien_homes WHERE owner=?1 ORDER BY house")
            .unwrap()
            .query_map([owner], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    fn count(store: &Store, sql: &str) -> i64 {
        store.db.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    /// One more Orien at home for `owner`, as a hatched nest egg arrives.
    pub(super) fn at_home(store: &Store, owner: i64, name: &str, seed: i64) -> i64 {
        let account = store.create_account(name, name).unwrap().id;
        store
            .db
            .execute(
                "INSERT INTO pet_home (owner, account, seed, traits, likes, hatched, fed_days, fed_day, fed_at, moved)
                 VALUES (?1, ?2, ?3, '[\"calm\",\"curious\"]', '[\"tea\",\"music\"]', 1, 8, 1, 1, 1)",
                rusqlite::params![owner, account, seed],
            )
            .unwrap();
        account
    }

    #[test]
    fn old_stores_keep_every_plot_and_their_friendships() {
        let store = Store::in_memory().unwrap();
        let maya = hatched(&store, "maya");
        let sam = hatched(&store, "sam");
        let sora = hatched(&store, "sora");
        // As before a plot per house: one per owner, with gaps from
        // Oriens given up, and a later plot given up too (sequence 9).
        store
            .db
            .execute_batch(
                "DROP TRIGGER orien_move_in; DROP TRIGGER orien_house_bought; DROP TRIGGER orien_house_added;
                 PRAGMA foreign_keys = OFF;
                 DROP TABLE orien_homes;
                 CREATE TABLE orien_homes (
                     plot INTEGER PRIMARY KEY AUTOINCREMENT,
                     owner INTEGER NOT NULL UNIQUE REFERENCES pets(owner) ON DELETE CASCADE
                 );
                 CREATE TRIGGER orien_move_in AFTER INSERT ON pets
                 BEGIN
                     INSERT INTO orien_homes(owner) VALUES (NEW.owner);
                 END;
                 PRAGMA foreign_keys = ON;",
            )
            .unwrap();
        store
            .db
            .execute(
                "INSERT INTO orien_homes(plot, owner) VALUES (1, ?1), (3, ?2), (7, ?3)",
                [maya, sam, sora],
            )
            .unwrap();
        store
            .db
            .execute_batch(
                "UPDATE sqlite_sequence SET seq=9 WHERE name='orien_homes';
                 INSERT INTO orien_visits(plot,turn,kind,peer,bond) VALUES (1,5,'visit',3,1), (3,5,'visit',1,1), (7,5,'mill',NULL,0);
                 INSERT INTO orien_bonds(a,b,visits,games,last) VALUES (1,3,4,0,5);
                 INSERT INTO orien_keepsakes(plot,kind,tally,last) VALUES (7,'mill',1,5);",
            )
            .unwrap();
        // Sam and maya bought houses before plots came with them: maya first.
        store
            .db
            .execute(
                "INSERT INTO pet_houses(owner, count, updated) VALUES (?1, 2, 20), (?2, 3, 10)",
                [sam, maya],
            )
            .unwrap();
        create_homes(&store).unwrap();
        create_homes(&store).unwrap();
        assert_eq!(plots(&store, maya), [(1, 0), (10, 1), (11, 2)]);
        assert_eq!(plots(&store, sam), [(3, 0), (12, 1)]);
        assert_eq!(plots(&store, sora), [(7, 0)]);
        assert_eq!(count(&store, "SELECT COUNT(*) FROM orien_visits"), 3);
        assert_eq!(count(&store, "SELECT COUNT(*) FROM orien_visits WHERE peer IS NOT NULL"), 2);
        assert_eq!(count(&store, "SELECT COUNT(*) FROM orien_bonds"), 1);
        assert_eq!(count(&store, "SELECT COUNT(*) FROM orien_keepsakes"), 1);
        assert_eq!(count(&store, "PRAGMA foreign_keys"), 1);
        assert_eq!(count(&store, "SELECT COUNT(*) FROM pragma_foreign_key_check"), 0);
        // Plots given up are never handed out again.
        let new_owner = hatched(&store, "tai");
        assert_eq!(plots(&store, new_owner), [(13, 0)]);
        // A plot still goes with its Orien, taking its outings with it.
        store.pet_reset(sora).unwrap();
        assert_eq!(count(&store, "SELECT COUNT(*) FROM orien_visits"), 2);
        assert_eq!(count(&store, "SELECT COUNT(*) FROM orien_keepsakes"), 0);
        // And a store already moved over is left alone.
        create_homes(&store).unwrap();
        assert_eq!(plots(&store, maya), [(1, 0), (10, 1), (11, 2)]);
        assert_eq!(count(&store, "SELECT seq FROM sqlite_sequence WHERE name='orien_homes'"), 13);
    }

    #[test]
    fn each_house_bought_gets_the_next_plot_and_keeps_it_through_a_reset() {
        let store = Store::in_memory().unwrap();
        let maya = hatched(&store, "maya");
        let sam = hatched(&store, "sam");
        store
            .db
            .execute("INSERT INTO shop_free(account) VALUES (?1)", [maya])
            .unwrap();
        assert_eq!(store.buy_house(maya, 10).unwrap(), 2);
        let sora = hatched(&store, "sora");
        assert_eq!(store.buy_house(maya, 20).unwrap(), 3);
        give_rays(&store, sam, 300);
        assert_eq!(store.buy_house(sam, 30).unwrap(), 2);
        assert_eq!(plots(&store, maya), [(1, 0), (3, 1), (5, 2)]);
        assert_eq!(plots(&store, sam), [(2, 0), (6, 1)]);
        assert_eq!(plots(&store, sora), [(4, 0)]);
        // Houses nobody lives in yet keep their plots, but nobody's there.
        let view = neighborhood(&store, maya, None).unwrap();
        assert_eq!(view["mine"], 1);
        assert_eq!(view["houses"], json!([1, 3, 5]));
        let shown: Vec<_> = view["residents"].as_array().unwrap().iter().map(|r| r["plot"].clone()).collect();
        assert_eq!(shown, [json!(1), json!(2), json!(4)]);
        assert_eq!(neighborhood(&store, sora, None).unwrap()["houses"], json!([4]));
        let nobody = store.create_account("eve", "eve").unwrap().id;
        assert_eq!(neighborhood(&store, nobody, None).unwrap()["houses"], json!([]));
        // Giving up the only Orien gives up every plot; adopting again
        // brings a plot for each house still owned.
        store.pet_reset(maya).unwrap();
        assert!(plots(&store, maya).is_empty());
        store.pet_free(maya, "adopt", 0, 0, 40).unwrap();
        assert_eq!(plots(&store, maya), [(7, 0), (8, 1), (9, 2)]);
        assert_eq!(neighborhood(&store, maya, None).unwrap()["houses"], json!([7, 8, 9]));
    }

    #[test]
    fn every_house_has_its_own_lead_and_housemates_who_get_out_too() {
        let store = Store::in_memory().unwrap();
        let maya = hatched(&store, "maya");
        let sam = hatched(&store, "sam");
        let t = store.pet(maya).unwrap().unwrap().hatched as u64;
        give_rays(&store, maya, 1_000);
        store.pet_rays(maya, "adopt", 0, 0, t + 10).unwrap();
        store.pet_name(maya, "sprout", t + 20).unwrap();
        store.pet_rays(maya, "adopt", 0, 0, t + 30).unwrap();
        store.pet_name(maya, "pebble", t + 40).unwrap();
        assert_eq!(store.buy_house(maya, t + 50).unwrap(), 2);
        let fern = at_home(&store, maya, "fern", 11);
        let moss = at_home(&store, maya, "moss", 12);
        at_home(&store, maya, "reed", 13);
        store
            .db
            .execute("INSERT INTO pet_battle_xp(account, xp) VALUES (?1, 1000000)", [fern])
            .unwrap();
        store
            .db
            .execute("INSERT INTO shop_worn(account, slot, item) VALUES (?1, 'hat', 'hat-crown')", [fern])
            .unwrap();
        let names = |v: &Value| -> Vec<String> {
            v.as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap().to_owned()).collect()
        };

        let view = neighborhood(&store, sam, None).unwrap();
        assert_eq!(view["houses"], json!([2]));
        let residents = view["residents"].as_array().unwrap();
        assert_eq!(residents.len(), 3);
        let (first, second) = (&residents[0], &residents[2]);
        assert_eq!((&first["plot"], &first["house"], &first["name"]), (&json!(1), &json!(0), &json!("pebble")));
        assert_eq!(names(&first["housemates"]), ["maya_pet", "sprout"]);
        assert_eq!((&second["plot"], &second["house"], &second["name"]), (&json!(3), &json!(1), &json!("fern")));
        assert_eq!(names(&second["housemates"]), ["moss", "reed"]);
        assert_eq!(second["seed"], 11);
        assert_eq!(second["stage"], stage(8).0);
        assert_eq!(second["evo"], crate::battle::growth::evo(1_000_000));
        assert_eq!(second["outfit"], json!({"hat": "hat-crown"}));
        assert_eq!(second["owner"]["name"], "maya");
        assert_eq!(second["housemates"][0].as_object().unwrap().len(), 5);
        assert_eq!(second.as_object().unwrap().len(), 11);
        assert_eq!(neighborhood(&store, maya, None).unwrap()["houses"], json!([1, 3]));

        // Each house plans its own outings; each housemate gets out too,
        // by its place in its house's list, never on a visit of its own.
        for period in view["timeline"].as_array().unwrap() {
            let planned: Vec<_> = period["plans"].as_array().unwrap().iter().map(|p| p["plot"].clone()).collect();
            assert_eq!(planned, [json!(1), json!(2), json!(3)]);
            let mates: Vec<_> = period["mates"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| (m["plot"].as_i64().unwrap(), m["mate"].as_i64().unwrap()))
                .collect();
            assert_eq!(mates, [(1, 0), (1, 1), (3, 0), (3, 1)]);
            for mate in period["mates"].as_array().unwrap() {
                let kind = mate["kind"].as_str().unwrap();
                assert!(!["visit", "gift", "chase", ""].contains(&kind), "{kind}");
                assert_eq!(mate.as_object().unwrap().len(), 3);
            }
        }

        // Someone suspended or blocked stays inside: a housemate leaves the
        // list (and the mates follow it), a lead takes the house off the map.
        store.suspend(moss, "test").unwrap();
        let view = neighborhood(&store, sam, None).unwrap();
        assert_eq!(names(&view["residents"][2]["housemates"]), ["reed"]);
        for period in view["timeline"].as_array().unwrap() {
            let mates: Vec<_> = period["mates"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|m| m["plot"] == 3)
                .map(|m| m["mate"].clone())
                .collect();
            assert_eq!(mates, [json!(0)]);
        }
        store.block_account(sam, fern, true).unwrap();
        let view = neighborhood(&store, sam, None).unwrap();
        let shown: Vec<_> = view["residents"].as_array().unwrap().iter().map(|r| r["plot"].clone()).collect();
        assert_eq!(shown, [json!(1), json!(2)]);
        assert!(view["timeline"][0]["mates"].as_array().unwrap().iter().all(|m| m["plot"] == 1));
        let own = neighborhood(&store, maya, None).unwrap();
        assert_eq!(own["residents"].as_array().unwrap().len(), 3);
    }
}
