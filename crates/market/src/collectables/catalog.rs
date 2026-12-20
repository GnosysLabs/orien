use super::*;
use anyhow::ensure;
use axum::extract::{Query, Request};
use serde::Serialize;
use std::path::PathBuf;

#[derive(Deserialize, Serialize)]
pub(crate) struct Collection {
    pub name: String,
    pub about: String,
    pub covers: [u32; 3],
    pub names: Vec<String>,
    pub limit: u32,
}

impl Collection {
    pub fn validate(&self) -> Result<()> {
        let count = self.names.len() as u32;
        let title = |s: &str| !s.trim().is_empty() && s.chars().count() <= 90;
        ensure!(
            title(&self.name) && self.about.chars().count() <= 320,
            "Check the collection title and description"
        );
        ensure!(
            (1..=999).contains(&count) && self.names.iter().all(|s| title(s)),
            "Name every piece (1–999 pieces)"
        );
        ensure!(
            (1..=count).contains(&self.limit),
            "Choose a holding limit between 1 and the number of pieces"
        );
        let unique = self.covers.iter().collect::<std::collections::HashSet<_>>();
        ensure!(
            self.covers.iter().all(|n| (1..=count).contains(n))
                && unique.len() == count.min(3) as usize,
            "Choose three different cover pieces where possible"
        );
        Ok(())
    }
}

impl Store {
    pub(super) fn init_catalog(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS collection_catalog (
            id TEXT PRIMARY KEY, metadata TEXT NOT NULL, opens INTEGER,
            revision INTEGER NOT NULL DEFAULT 1
        ); CREATE INDEX IF NOT EXISTS collectables_owner ON collectables(owner);",
        )?;
        self.db.execute(
            "INSERT OR IGNORE INTO collection_catalog (id,metadata,opens) VALUES ('1',?1,0)",
            [include_str!("genesis.json")],
        )?;
        Ok(())
    }

    pub(super) fn collection_rules(&self, id: &str, at: u64) -> Result<(u32, i64)> {
        self.db
            .prepare_cached(
                "SELECT json_array_length(metadata,'$.names'),json_extract(metadata,'$.limit')
            FROM collection_catalog WHERE id=?1 AND opens<=?2",
            )?
            .query_row(params![id, at], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .ok_or_else(|| anyhow::anyhow!("no such open collection"))
    }

    pub(crate) fn can_serve_piece(&self, id: &str, n: u32, file: &str, at: u64) -> Result<bool> {
        Ok(self.db.prepare_cached("SELECT EXISTS (SELECT 1 FROM collection_catalog
          WHERE id=?1 AND opens IS NOT NULL AND ?2 BETWEEN 1 AND json_array_length(metadata,'$.names')
          AND (opens<=?3 OR (?4='still.jpg' AND ?2 IN (SELECT value FROM json_each(metadata,'$.covers')))))")?
          .query_row(params![id,n,at,file], |r| r.get(0))?)
    }

    // The two original announcer identities are pinned to account IDs. Require
    // the matching session too, and don't grant access to future announcers.
    fn reviewer(&self, session: Option<i64>, viewer: i64) -> Result<bool> {
        Ok(session == Some(viewer)
            && (self.account_by_name(HOUSE)? == Some(viewer)
                || self.account_by_name("spaceface")? == Some(viewer))
            && self.announcer(viewer)?)
    }

    fn review_drafts(&self, session: Option<i64>, viewer: i64) -> Result<Vec<serde_json::Value>> {
        if !self.reviewer(session, viewer)? {
            return Ok(vec![]);
        }
        let mut query = self.db.prepare(
            "SELECT id,metadata,revision FROM collection_catalog
            WHERE opens IS NULL ORDER BY rowid DESC",
        )?;
        let mut rows = query.query([])?;
        let mut drafts = Vec::new();
        while let Some(row) = rows.next()? {
            let mut item: serde_json::Value = serde_json::from_str(&row.get::<_, String>(1)?)?;
            item["id"] = json!(row.get::<_, String>(0)?);
            item["revision"] = json!(row.get::<_, u64>(2)?);
            item["count"] = json!(item["names"].as_array().map_or(0, Vec::len));
            item["opensAt"] = json!(0);
            drafts.push(item);
        }
        Ok(drafts)
    }

    fn draft_piece(
        &self,
        session: Option<i64>,
        viewer: i64,
        id: &str,
        revision: u64,
        n: u32,
    ) -> Result<bool> {
        Ok(self.reviewer(session, viewer)?
            && self
                .db
                .prepare_cached(
                    "SELECT EXISTS (SELECT 1 FROM collection_catalog WHERE id=?1 AND opens IS NULL
             AND revision=?2 AND ?3 BETWEEN 1 AND json_array_length(metadata,'$.names'))",
                )?
                .query_row(params![id, revision, n], |row| row.get(0))?)
    }

    pub(crate) fn catalog(&self, me: Option<i64>, at: u64) -> Result<serde_json::Value> {
        let house = self.house()?;
        let mut sql = self.db.prepare(
            "SELECT c.id,c.metadata,c.opens,count(p.n),count(p.price),min(p.price),
            count(CASE WHEN p.owner=?1 THEN 1 END)
            FROM collection_catalog c LEFT JOIN collectables p ON p.collection=c.id
            WHERE c.opens IS NOT NULL GROUP BY c.id ORDER BY c.opens DESC,c.id",
        )?;
        let mut rows = sql.query([me])?;
        let mut entries = Vec::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let mut data: Collection = serde_json::from_str(&row.get::<_, String>(1)?)?;
            let opens: u64 = row.get(2)?;
            let count = data.names.len();
            let mut mine: usize = row.get(6)?;
            if me == Some(house) {
                mine += count.saturating_sub(row.get(3)?);
            }
            let upcoming = opens > at;
            if upcoming {
                data.names.clear();
            }
            let mut entry = serde_json::to_value(data)?;
            entry["id"] = json!(id);
            entry["count"] = json!(count);
            entry["opensAt"] = json!(opens);
            if !upcoming {
                entry["forSale"] = json!(row.get::<_, u32>(4)?);
                entry["floor"] = json!(row.get::<_, Option<u64>>(5)?);
                if me.is_some() {
                    entry["mine"] = json!(mine);
                }
            }
            entries.push(entry);
        }
        Ok(json!({"collections":entries,"now":at}))
    }
}

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/collectables/catalog", get(catalog))
        .route(
            "/api/market/collectables/media/drafts/{viewer}/{id}/{revision}/{n}/{file}",
            get(draft_media),
        )
        .route("/api/market/collectables/media/{id}/{n}/{file}", get(media))
}

#[derive(Deserialize)]
struct CatalogQuery {
    review: Option<i64>,
}

async fn catalog(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Query(query): Query<CatalogQuery>,
) -> Result<Response, Failure> {
    let me = app.signed_in(&headers).ok();
    let (mut data, mut drafts) = {
        let store = app.store();
        let drafts = match query.review {
            Some(viewer) => store.review_drafts(me, viewer)?,
            None => vec![],
        };
        (store.catalog(me, now())?, drafts)
    };
    // Only completed uploads have a numbered directory. Do filesystem work
    // after releasing the database lock, and never mix drafts into public data.
    if !drafts.is_empty() {
        let root = media_root();
        for draft in &mut drafts {
            let id = draft["id"]
                .as_str()
                .filter(|id| valid_id(id))
                .ok_or(Failure::NotFound)?;
            let dir = root.join(id);
            let ready: Vec<_> = (1..=draft["count"].as_u64().unwrap_or(0))
                .filter(|n| dir.join(n.to_string()).is_dir())
                .collect();
            draft["ready"] = json!(ready);
        }
        data["reviewer"] = json!(me);
        data["drafts"] = json!(drafts);
    }
    Ok(([("cache-control", "private, no-store")], Json(data)).into_response())
}

pub(crate) fn media_root() -> PathBuf {
    std::env::var_os("ORIEN_COLLECTION_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/var/lib/orien-market/collections"))
}

pub(crate) const FILES: [&str; 7] = [
    "large.mp4",
    "small.mp4",
    "still.jpg",
    "wide.webp",
    "square.webp",
    "wide.jpg",
    "square.jpg",
];

pub(crate) fn valid_id(id: &str) -> bool {
    id.len() == 17 && id.starts_with('c') && id.bytes().all(|b| b.is_ascii_hexdigit())
}

async fn draft_media(
    State(app): State<Arc<App>>,
    Path((viewer, id, revision, n, file)): Path<(i64, String, u64, u32, String)>,
    req: Request,
) -> Result<Response, Failure> {
    let me = app.signed_in(req.headers()).ok();
    if !valid_id(&id)
        || !FILES.contains(&file.as_str())
        || !app.store().draft_piece(me, viewer, &id, revision, n)?
    {
        return Err(Failure::NotFound);
    }
    let path = media_root().join(id).join(n.to_string()).join(file);
    let mut response = tower_http::services::ServeFile::new(path)
        .try_call(req)
        .await
        .map_err(|_| Failure::NotFound)?
        .into_response();
    response
        .headers_mut()
        .insert("cache-control", "private, no-store".parse().unwrap());
    Ok(response)
}

async fn media(
    State(app): State<Arc<App>>,
    Path((id, n, file)): Path<(String, u32, String)>,
    req: Request,
) -> Result<Response, Failure> {
    if !valid_id(&id) || !FILES.contains(&file.as_str()) || n == 0 {
        return Err(Failure::NotFound);
    }
    if !app.store().can_serve_piece(&id, n, &file, now())? {
        return Err(Failure::NotFound);
    }
    let path = media_root().join(id).join(n.to_string()).join(file);
    let mut response = tower_http::services::ServeFile::new(path)
        .try_call(req)
        .await
        .map_err(|_| Failure::NotFound)?
        .into_response();
    if response.status().is_success() {
        response.headers_mut().insert(
            "cache-control",
            "public, max-age=31536000, immutable".parse().unwrap(),
        );
        response
            .headers_mut()
            .insert("access-control-allow-origin", "*".parse().unwrap());
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collectable_review_is_bound_to_session_identity_revision_and_draft_status() -> Result<()> {
        let s = Store::in_memory()?;
        let cy = s.create_account("Cyph3r", "one")?.id;
        let sp = s.create_account("SpaceFace", "two")?.id;
        let other = s.create_account("sam", "three")?.id;
        let id = "c0000000000000001";
        s.db.execute("INSERT INTO collection_catalog (id,metadata) SELECT ?1,metadata FROM collection_catalog WHERE id='1'",[id])?;
        for reviewer in [cy, sp] {
            assert_eq!(s.review_drafts(Some(reviewer), reviewer)?[0]["id"], id);
            assert!(s.draft_piece(Some(reviewer), reviewer, id, 1, 35)?);
            assert!(!s.draft_piece(Some(reviewer), reviewer, id, 1, 36)?);
            assert!(!s.draft_piece(Some(reviewer), reviewer, id, 2, 1)?);
            assert!(s.collectable(id, 1, 123).is_err());
            assert!(s.feature_collectable(reviewer, Some((id, 1)), 123).is_err());
            assert!(
                s.set_collectable_price(id, 1, reviewer, Some(1), 123)
                    .is_err()
            );
        }
        for (session, viewer) in [
            (None, cy),
            (Some(other), other),
            (Some(other), cy),
            (Some(cy), sp),
        ] {
            assert!(s.review_drafts(session, viewer)?.is_empty());
            assert!(!s.draft_piece(session, viewer, id, 1, 1)?);
        }
        s.db.execute("UPDATE accounts SET name='old' WHERE id=?1", [sp])?;
        s.db.execute("UPDATE accounts SET name='SpaceFace' WHERE id=?1", [other])?;
        assert!(!s.draft_piece(Some(other), other, id, 1, 1)?);
        s.db.execute("UPDATE collection_catalog SET opens=200 WHERE id=?1", [id])?;
        assert!(s.review_drafts(Some(cy), cy)?.is_empty());
        assert!(!s.draft_piece(Some(cy), cy, id, 1, 1)?);
        assert!(!s.can_serve_piece(id, 1, "large.mp4", 123)?);
        Ok(())
    }
}
