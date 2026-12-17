//! The Gazette reuses the bounded visit archive. No second copy of a name,
//! picture or relationship survives a block, reset or departure.
use super::*;

pub(super) fn create(store: &Store) -> Result<()> {
    store.db.execute_batch(
        "CREATE TABLE IF NOT EXISTS orien_keepsakes(
            plot INTEGER NOT NULL REFERENCES orien_homes(plot) ON DELETE CASCADE,
            kind TEXT NOT NULL, tally INTEGER NOT NULL, last INTEGER NOT NULL,
            PRIMARY KEY(plot,kind)
        ) WITHOUT ROWID;",
    )?;
    Ok(())
}

// Only count finished outings. Keep the high-water mark for each kind
// independently, including when upgrading an existing village.
pub(super) fn settle(store: &Store, district: i64, turn: i64) -> Result<()> {
    let first = district * SIZE;
    store
        .db
        .prepare_cached(
            "INSERT INTO orien_keepsakes(plot,kind,tally,last)
         SELECT v.plot,v.kind,count(*),max(v.turn) FROM orien_visits v
         LEFT JOIN orien_keepsakes k ON k.plot=v.plot AND k.kind=v.kind
         WHERE v.plot>?1 AND v.plot<=?2 AND v.turn<?3 AND v.turn>coalesce(k.last,-1)
         AND v.kind NOT IN ('sleep','shelter','visit','chase','gift')
         GROUP BY v.plot,v.kind ON CONFLICT(plot,kind) DO UPDATE
         SET tally=tally+excluded.tally,last=excluded.last",
        )?
        .execute([first, first + SIZE, turn])?;
    Ok(())
}

pub(in crate::pets::world) fn read(
    store: &Store,
    district: i64,
    turn: i64,
    residents: &[Value],
) -> Result<Value> {
    let first = district * SIZE;
    let visible: HashMap<_, _> = residents
        .iter()
        .filter_map(|r| Some((r["plot"].as_i64()?, r)))
        .collect();
    let mut homes = json!({});
    let mut news = Vec::new();
    let people: HashMap<_, _> = neighbors(store, district)?
        .into_iter()
        .map(|p| (p.plot, p))
        .collect();
    for p in people.values() {
        if !visible.contains_key(&p.plot) {
            continue;
        }
        let born = p.hatched / TURN;
        homes[p.plot.to_string()] = json!({"born":born,"collection":{}});
        if born <= turn && born >= turn - KEEP {
            news.push(json!({"plot":p.plot,"turn":born,"kind":"arrival"}));
        }
    }
    let mut q = store
        .db
        .prepare_cached("SELECT plot,kind,tally FROM orien_keepsakes WHERE plot>?1 AND plot<=?2")?;
    let mut rows = q.query([first, first + SIZE])?;
    while let Some(row) = rows.next()? {
        let plot = row.get::<_, i64>(0)?;
        if visible.contains_key(&plot) {
            homes[plot.to_string()]["collection"][row.get::<_, String>(1)?] =
                json!(row.get::<_, i64>(2)?);
        }
    }
    // One spread per day. Never announce a future plan. Reciprocal records
    // are required for shared stories, even when the other pet still exists.
    let mut q = store.db.prepare_cached(
        "SELECT v.plot,v.turn,v.kind,v.peer FROM orien_visits v
         WHERE v.plot>?1 AND v.plot<=?2 AND v.turn>=?3 AND v.turn<?4
           AND v.kind NOT IN ('sleep','shelter')
           AND (v.bond=0 OR EXISTS(SELECT 1 FROM orien_visits o WHERE o.plot=v.peer
                AND o.turn=v.turn AND o.peer IS NOT NULL))
         ORDER BY v.turn DESC,v.plot",
    )?;
    let mut rows = q.query([first, first + SIZE, turn - KEEP, turn])?;
    let mut printed = HashSet::new();
    let mut allowed = HashMap::new();
    let mut trails = Vec::new();
    while let Some(row) = rows.next()? {
        let plot: i64 = row.get(0)?;
        let Some(resident) = visible.get(&plot) else {
            continue;
        };
        let slot: i64 = row.get(1)?;
        let kind: String = row.get(2)?;
        let peer: Option<i64> = row.get(3)?;
        let mut headline = kind.as_str();
        if let Some(other) = peer {
            if !visible.contains_key(&other) {
                continue;
            }
            let key = (plot.min(other), plot.max(other));
            if let std::collections::hash_map::Entry::Vacant(e) = allowed.entry(key) {
                let (Some(a), Some(b)) = (people.get(&plot), people.get(&other)) else {
                    continue;
                };
                e.insert(!blocked(store, a, b)?);
            }
            if !allowed[&key] {
                continue;
            }
            if resident["friends"].as_array().is_some_and(|friends| {
                friends
                    .iter()
                    .any(|f| f["plot"] == other && f["kind"] == "best")
            }) {
                headline = "best";
            }
        }
        if slot >= turn - DAY {
            trails.push(json!([slot, plot, kind, peer]));
        }
        if matches!(kind.as_str(), "fish" | "derby") && (slot + plot * 7) % 5 == 0 {
            headline = "catch";
        }
        if matches!(
            headline,
            "garden"
                | "market"
                | "mill"
                | "bakery"
                | "flowers"
                | "music"
                | "picnic"
                | "fish"
                | "visit"
        ) {
            continue;
        }
        if printed.insert((slot / DAY, headline.to_owned())) {
            news.push(json!({"turn":slot,"kind":headline,"plot":plot,"peer":peer}));
        }
    }
    news.sort_by_key(|n| (std::cmp::Reverse(n["turn"].as_i64()), n["plot"].as_i64()));
    Ok(json!({"homes":homes,"news":news,"trails":trails}))
}

#[test]
fn only_finished_outings_are_printed_and_souvenirs_outlast_the_archive() {
    use crate::pets::tests::hatched;
    let store = Store::in_memory().unwrap();
    let a = hatched(&store, "maya");
    let b = hatched(&store, "sam");
    let residents = [json!({"plot":1}), json!({"plot":2})];
    store.db.execute_batch("INSERT INTO orien_visits VALUES(1,1,'festival',NULL,0),(1,2,'gift',2,1),(2,2,'gift',1,1),(1,3,'derby',NULL,0)").unwrap();
    for _ in 0..2 {
        settle(&store, 0, 3).unwrap();
    }
    let view = read(&store, 0, 3, &residents).unwrap();
    assert_eq!(view["homes"]["1"]["collection"], json!({"festival":1}));
    assert_eq!(view["news"].as_array().unwrap().len(), 2);
    assert_eq!(
        read(&store, 0, 3, &residents[..1]).unwrap()["trails"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    store.block_account(a, b, true).unwrap();
    assert_eq!(
        read(&store, 0, 3, &residents).unwrap()["news"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    advance(&store, 200 * 90).unwrap();
    assert_eq!(
        read(&store, 0, 200, &residents).unwrap()["homes"]["1"]["collection"]["festival"],
        1
    );
    forget(&store, a, 200 * 90).unwrap();
    assert_eq!(
        read(&store, 0, 200, &residents).unwrap()["homes"]["1"]["collection"],
        json!({})
    );
}
