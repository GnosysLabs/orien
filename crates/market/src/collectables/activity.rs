//! Public metadata for a published gallery. Never return payer addresses,
//! payment sequences, reservations or the private draft catalogue.
use super::*;
use axum::extract::Query;

const PAGE: usize = 250;

#[derive(Deserialize)]
pub(super) struct Cursor {
    before: Option<i64>,
}

pub(super) async fn page(
    State(app): State<Arc<App>>,
    Path(collection): Path<String>,
    Query(cursor): Query<Cursor>,
) -> Result<Response, Failure> {
    let at = now();
    let store = app.store();
    store
        .collection_rules(&collection, at)
        .map_err(|_| Failure::NotFound)?;
    let data = sales(&store, &collection, cursor.before, PAGE)?;
    Ok((
        [
            ("access-control-allow-origin", "*"),
            ("cache-control", "public, max-age=15"),
        ],
        Json(data),
    )
        .into_response())
}

fn sales(store: &Store, id: &str, before: Option<i64>, limit: usize) -> Result<serde_json::Value> {
    // Use insertion order as the cursor. Concurrent purchases and ties
    // within the same second must not shift a page or repeat a payment.
    let mut stmt = store.db.prepare_cached(
        "SELECT s.rowid, s.n, s.orn, s.at, seller.name, buyer.name
         FROM collectable_sales s
         LEFT JOIN accounts seller ON seller.id=s.seller
         LEFT JOIN accounts buyer ON buyer.id=s.buyer
         WHERE s.collection=?1 AND s.rowid<?2 ORDER BY s.rowid DESC LIMIT ?3",
    )?;
    let mut rows = stmt.query(params![id, before.unwrap_or(i64::MAX), limit + 1])?;
    let mut items = Vec::new();
    let mut last = None;
    let mut next = None;
    while let Some(row) = rows.next()? {
        if items.len() == limit {
            next = last;
            break;
        }
        last = Some(row.get::<_, i64>(0)?.to_string());
        items.push(json!({
            "n": row.get::<_, u32>(1)?,
            "units": row.get::<_, u64>(2)?.to_string(),
            "at": row.get::<_, u64>(3)?,
            "seller": row.get::<_, Option<String>>(4)?,
            "buyer": row.get::<_, Option<String>>(5)?,
        }));
    }
    Ok(json!({"sales":items, "next":next}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_completed_sales_and_public_fields_with_stable_pages() {
        let db = Store::in_memory().unwrap();
        let a = db.create_account("alice", "a").unwrap().id;
        let b = db.create_account("bob", "b").unwrap().id;
        let record = |seq, collection: &str, n| {
            db.db.execute("INSERT INTO collectable_sales VALUES ('private', ?1, ?2, ?3, ?4, ?5, 23000000001, 900)",
                params![seq,collection,n,a,b]).unwrap();
        };
        assert_eq!(sales(&db, "1", None, 1).unwrap()["sales"], json!([]));
        record(1, "1", 11);
        record(2, "other", 1);
        record(3, "1", 9);
        let first = sales(&db, "1", None, 1).unwrap();
        assert_eq!(
            first["sales"],
            json!([{"n":9,"units":"23000000001","at":900,"seller":"alice","buyer":"bob"}])
        );
        record(4, "1", 3);
        let before = first["next"].as_str().unwrap().parse().unwrap();
        let second = sales(&db, "1", Some(before), 1).unwrap();
        assert_eq!(second["sales"][0]["n"], 11);
        assert!(second["next"].is_null());
    }
}
