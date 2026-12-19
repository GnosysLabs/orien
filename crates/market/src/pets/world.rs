//! The market owns the addresses and the clock. A desktop renders just one
//! neighborhood at a time, without polling for every step of every Orien.
use super::{fresh, owner_of, stage};
use crate::api::{App, Failure};
use crate::store::Store;
use anyhow::Result;
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use rusqlite::OptionalExtension;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
pub(crate) mod life;
pub(super) mod projects;

// Part of the v1 map layout. Never compact plots after a pet is removed.
const SIZE: i64 = 40;

pub(super) fn create_homes(store: &Store) -> Result<()> {
    // Backfill only unassigned pets, in hatch order. The trigger covers both
    // paid and free adoptions atomically, before the pet even has a name.
    store.db.execute_batch(
        "CREATE TABLE IF NOT EXISTS orien_homes (
             plot INTEGER PRIMARY KEY AUTOINCREMENT,
             owner INTEGER NOT NULL UNIQUE REFERENCES pets(owner) ON DELETE CASCADE
         );
         CREATE TRIGGER IF NOT EXISTS orien_move_in AFTER INSERT ON pets
         BEGIN
             INSERT INTO orien_homes(owner) VALUES (NEW.owner);
         END;
         INSERT INTO orien_homes(owner)
             SELECT p.owner FROM pets p LEFT JOIN orien_homes h ON h.owner=p.owner
             WHERE h.plot IS NULL ORDER BY p.hatched, p.owner;",
    )?;
    projects::create(store)?;
    life::create(store)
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
    let mut snapshot = neighborhood(&app.store(), viewer, visit.district)?;
    snapshot["time"] = json!(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    );
    Ok(fresh(snapshot))
}

fn neighborhood(store: &Store, viewer: i64, requested: Option<u32>) -> Result<Value> {
    let mine = store
        .db
        .query_row(
            "SELECT plot FROM orien_homes WHERE owner=?1",
            [viewer],
            |r| r.get::<_, i64>(0),
        )
        .optional()?;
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
    let mut query = store.db.prepare_cached(
        "WITH hidden(id) AS (
             SELECT account FROM suspended
             UNION SELECT blocker FROM blocks WHERE blocked=?1
             UNION SELECT blocked FROM blocks WHERE blocker=?1
         )
         SELECT h.plot, p.owner, a.name, p.seed, p.fed_days, owner.name, owner.picture, COALESCE(x.xp, 0)
         FROM orien_homes h JOIN pets p ON p.owner=h.owner
         JOIN accounts owner ON owner.id=p.owner
         LEFT JOIN accounts a ON a.id=p.account
         LEFT JOIN pet_battle_xp x ON x.account=p.account
         WHERE h.plot>?2 AND h.plot<=?3
           AND NOT EXISTS (SELECT 1 FROM hidden WHERE id=p.owner OR id=p.account)
         ORDER BY h.plot",
    )?;
    let mut rows = query.query([viewer, start, start + SIZE])?;
    let mut residents = Vec::new();
    while let Some(row) = rows.next()? {
        let owner: i64 = row.get(1)?;
        residents.push(json!({
            "plot": row.get::<_, i64>(0)?,
            "name": row.get::<_, Option<String>>(2)?,
            "owner": {
                "name": row.get::<_, String>(5)?,
                "picture": row.get::<_, Option<String>>(6)?,
                "look": store.look(owner)?,
            },
            "seed": row.get::<_, i64>(3)?,
            "stage": stage(row.get(4)?).0,
            "evo": crate::battle::growth::evo(row.get(7)?),
            "outfit": store.outfit(owner)?,
            // The other Oriens living in this house (pets/house.rs).
            "housemates": store.housemates(owner)?,
        }));
    }
    let at = crate::store::now();
    let timeline = life::timeline(store, district, at, &mut residents)?;
    let turn = at as i64 / life::TURN;
    let mut village = life::history::read(store, district, turn, &residents)?;
    village["projects"] = projects::status(store, viewer, district, at as i64)?;
    Ok(
        json!({"layout": 1, "district": district, "districts": districts, "mine": mine,
              "residents": residents, "timeline": timeline, "village": village}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pets::tests::hatched;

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
        assert_eq!(initial["residents"][0].as_object().unwrap().len(), 10);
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
}
