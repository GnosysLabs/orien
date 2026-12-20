//! Private collection studio. An upload is a single numbered MP4. Each saved revision
//! is checked again before replacing media or sealing a collection for publication.
use super::*;
use crate::collectables::catalog::{Collection, FILES, media_root, valid_id};
use anyhow::{Context, ensure};
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Request},
};
use std::{fs, path::Path as FsPath, process::Command};
use tokio::sync::Semaphore;

static ENCODER: Semaphore = Semaphore::const_new(1);

pub(super) fn routes() -> Router<Admin> {
    Router::new()
        .route("/api/admin/collectables", get(index).post(save))
        .route("/api/admin/collectables/{id}/publish", post(publish))
        .route(
            "/api/admin/collectables/{id}/{n}/{revision}",
            post(upload).layer(DefaultBodyLimit::max(64 * 1024 * 1024)),
        )
        .route(
            "/api/admin/collectables/{id}/{n}/preview/{file}",
            get(preview),
        )
}

async fn index(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    admin.admins.check(&headers)?;
    let records = {
        let store = admin.app.store();
        let mut query = store
            .db
            .prepare(
                "SELECT id,metadata,opens,revision FROM collection_catalog ORDER BY rowid DESC",
            )
            .map_err(|e| Failure::Broken(e.into()))?;
        query
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<u64>>(2)?,
                    r.get::<_, u64>(3)?,
                ))
            })
            .and_then(|rows| rows.collect::<rusqlite::Result<Vec<_>>>())
            .map_err(|e| Failure::Broken(e.into()))?
    };
    let mut out = vec![];
    for (id, raw, opens, revision) in records {
        let data: Collection = serde_json::from_str(&raw).map_err(|e| Failure::Broken(e.into()))?;
        let root = media_root().join(&id);
        let ready: Vec<_> = (1..=data.names.len())
            .filter(|n| opens.is_some() || root.join(n.to_string()).is_dir())
            .collect();
        out.push(json!({"id":id,"data":data,"opens":opens,"revision":revision,"ready":ready}));
    }
    Ok(Json(out).into_response())
}

#[derive(Deserialize)]
struct Save {
    id: Option<String>,
    revision: u64,
    data: Collection,
}

fn draft(store: &Store, id: &str, revision: u64) -> Result<Collection> {
    ensure!(valid_id(id), "Invalid collection");
    let raw: String = store
        .db
        .query_row(
            "SELECT metadata FROM collection_catalog WHERE id=?1 AND opens IS NULL AND revision=?2",
            params![id, revision],
            |r| r.get(0),
        )
        .context("Draft changed or published. Reload the dashboard.")?;
    Ok(serde_json::from_str(&raw)?)
}

fn save_draft(store: &Store, given: Save) -> Result<String> {
    given.data.validate()?;
    let raw = serde_json::to_string(&given.data)?;
    if let Some(id) = given.id {
        let previous = draft(store, &id, given.revision)?;
        ensure!(
            previous.names.len() <= given.data.names.len(),
            "Pieces can be added to a draft, but saved pieces cannot be removed"
        );
        store.db.execute(
            "UPDATE collection_catalog SET metadata=?2,revision=revision+1 WHERE id=?1",
            params![id, raw],
        )?;
        Ok(id)
    } else {
        ensure!(given.revision == 0, "Start a new draft");
        let id = format!("c{}", hex::encode(crate::store::random::<8>()?));
        store.db.execute(
            "INSERT INTO collection_catalog(id,metadata) VALUES (?1,?2)",
            params![id, raw],
        )?;
        Ok(id)
    }
}

async fn save(State(admin): State<Admin>, headers: HeaderMap, Json(given): Json<Save>) -> Answer {
    admin.admins.check(&headers)?;
    let revision = given
        .revision
        .checked_add(1)
        .ok_or_else(|| Failure::Refused("Invalid revision".into()))?;
    let id = save_draft(&admin.app.store(), given).map_err(refused)?;
    Ok(Json(json!({"id":id,"revision":revision})).into_response())
}

#[derive(Deserialize)]
struct Publish {
    revision: u64,
    opens: Option<u64>,
}

fn seal(store: &Store, root: &FsPath, id: &str, given: Publish, at: u64) -> Result<()> {
    let data = draft(store, id, given.revision)?;
    data.validate()?;
    let opens = given.opens.unwrap_or(at);
    ensure!(
        opens >= at && opens <= 253402300799,
        "Choose a time in the future"
    );
    for n in 1..=data.names.len() {
        let folder = root.join(id).join(n.to_string());
        ensure!(
            FILES.iter().all(|f| folder
                .join(f)
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() > 0)),
            "Upload piece #{n} before publishing"
        );
    }
    store.db.execute(
        "UPDATE collection_catalog SET opens=?2 WHERE id=?1",
        params![id, opens],
    )?;
    Ok(())
}

async fn publish(
    State(admin): State<Admin>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(given): Json<Publish>,
) -> Answer {
    admin.admins.check(&headers)?;
    seal(&admin.app.store(), &media_root(), &id, given, now()).map_err(refused)?;
    Ok(Json(json!({"published":true})).into_response())
}

async fn preview(
    State(admin): State<Admin>,
    headers: HeaderMap,
    Path((id, n, file)): Path<(String, u32, String)>,
    req: Request,
) -> Answer {
    admin.admins.check(&headers)?;
    if !valid_id(&id) || !FILES.contains(&file.as_str()) || !(1..=999).contains(&n) {
        return Err(Failure::NotFound);
    }
    let mut response =
        tower_http::services::ServeFile::new(media_root().join(id).join(n.to_string()).join(file))
            .try_call(req)
            .await
            .map_err(|_| Failure::NotFound)?
            .into_response();
    response
        .headers_mut()
        .insert("cache-control", "private, no-store".parse().unwrap());
    Ok(response)
}

async fn upload(
    State(admin): State<Admin>,
    headers: HeaderMap,
    Path((id, n, revision)): Path<(String, u32, u64)>,
    body: Bytes,
) -> Answer {
    admin.admins.check(&headers)?;
    if headers.get("content-type").and_then(|v| v.to_str().ok()) != Some("video/mp4")
        || body.is_empty()
    {
        return Err(Failure::Refused("Choose an MP4 video".into()));
    }
    let permit = ENCODER
        .try_acquire()
        .map_err(|_| Failure::Refused("Another video is encoding. Try again shortly.".into()))?;
    let data = draft(&admin.app.store(), &id, revision).map_err(refused)?;
    if !(1..=data.names.len() as u32).contains(&n) {
        return Err(Failure::NotFound);
    }
    tokio::task::spawn_blocking(move || -> Result<()> {
        let _permit = permit;
        let root = media_root().join(&id);
        fs::create_dir_all(&root).context("Cannot write the collection storage directory")?;
        let stage = root.join(format!(
            ".upload-{}",
            hex::encode(crate::store::random::<8>()?)
        ));
        fs::create_dir(&stage)?;
        let result = (|| -> Result<()> {
            encode(&stage, &body)?;
            let store = admin.app.store();
            draft(&store, &id, revision)?;
            let target = root.join(n.to_string());
            let backup = stage.join("previous");
            if target.exists() {
                fs::rename(&target, &backup)?;
            }
            if let Err(error) = fs::rename(stage.join("output"), &target) {
                if backup.exists() {
                    fs::rename(&backup, &target)?;
                }
                return Err(error.into());
            }
            store.db.execute(
                "UPDATE collection_catalog SET revision=revision+1 WHERE id=?1",
                [&id],
            )?;
            Ok(())
        })();
        if !stage.join("previous").exists() || root.join(n.to_string()).exists() {
            let _ = fs::remove_dir_all(stage);
        }
        result
    })
    .await
    .map_err(|e| Failure::Broken(e.into()))?
    .map_err(refused)?;
    Ok(Json(json!({"revision":revision+1})).into_response())
}

fn encode(stage: &FsPath, body: &[u8]) -> Result<()> {
    fs::write(stage.join("source.mp4"), body)?;
    fs::create_dir(stage.join("output"))?;
    let status = Command::new("bash")
        .arg("-ec")
        .arg(include_str!("collection-media.sh"))
        .current_dir(stage)
        .status()?;
    ensure!(
        status.success(),
        "Encoding failed. Use a 1–30 second MP4 and check the server's FFmpeg installation."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collectables::HOUSE;

    #[test]
    fn collectable_draft_is_private_and_schedule_locks_artwork_and_trading() -> Result<()> {
        let store = Store::in_memory()?;
        let house = store.create_account(HOUSE, HOUSE)?.id;
        let me = store.create_account("sam", "sam")?.id;
        store.db.execute("INSERT INTO verified_wallets (account,address,amount,epoch,created,proven) VALUES (?1,?2,1,1,1,1)",params![house,"a".repeat(64)])?;
        let root = std::env::temp_dir().join(format!(
            "collection-{}",
            hex::encode(crate::store::random::<8>()?)
        ));
        let id = save_draft(
            &store,
            Save {
                id: None,
                revision: 0,
                data: Collection {
                    name: "Second".into(),
                    about: "".into(),
                    names: vec!["A".into(), "B".into(), "C".into()],
                    covers: [3, 2, 1],
                    limit: 1,
                },
            },
        )?;
        let edit = |revision, data| {
            save_draft(
                &store,
                Save {
                    id: Some(id.clone()),
                    revision,
                    data,
                },
            )
        };
        let mut extended = draft(&store, &id, 1)?;
        extended.names.push("D".into());
        assert_eq!(edit(1, extended)?, id);
        assert!(draft(&store, &id, 1).is_err());
        let mut shortened = draft(&store, &id, 2)?;
        assert_eq!(shortened.names, ["A", "B", "C", "D"]);
        shortened.names.pop();
        assert!(edit(2, shortened).is_err());
        assert_eq!(
            store.catalog(None, 10)?["collections"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(!store.can_serve_piece(&id, 2, "still.jpg", 10)?);
        assert!(store.collectable(&id, 1, 10).is_err());
        let publish = || {
            seal(
                &store,
                &root,
                &id,
                Publish {
                    revision: 2,
                    opens: Some(20),
                },
                10,
            )
        };
        assert!(publish().is_err());
        for n in 1..=4 {
            if n == 4 {
                assert!(publish().is_err());
            }
            let dir = root.join(&id).join(n.to_string());
            fs::create_dir_all(&dir)?;
            for f in FILES {
                fs::write(dir.join(f), b"test")?;
            }
        }
        publish()?;
        fs::remove_dir_all(&root)?;
        assert!(draft(&store, &id, 2).is_err());
        assert!(publish().is_err());
        assert_eq!(
            store.catalog(None, 19)?["collections"][0]["names"],
            json!([])
        );
        assert!(store.can_serve_piece(&id, 2, "still.jpg", 19)?);
        assert!(!store.can_serve_piece(&id, 4, "still.jpg", 19)?);
        assert!(!store.can_serve_piece(&id, 1, "large.mp4", 19)?);
        assert!(store.can_serve_piece(&id, 4, "large.mp4", 20)?);
        assert!(
            store
                .set_collectable_price(&id, 1, house, Some(2), 19)
                .is_err()
        );
        assert!(store.hold_collectable(&id, 1, me, 19).is_err());
        assert!(
            store
                .feature_collectable(house, Some((&id, 1)), 19)
                .is_err()
        );
        assert_eq!(store.owned_collectables(house, 19)?.len(), 35);
        store.set_collectable_price(&id, 1, house, Some(2), 20)?;
        store.set_collectable_price(&id, 2, house, Some(4), 20)?;
        let catalog = store.catalog(Some(house), 20)?;
        assert_eq!(catalog["collections"][0]["mine"], 4);
        assert_eq!(catalog["collections"][0]["forSale"], 2);
        assert_eq!(catalog["collections"][0]["floor"], 2);
        store.hold_collectable(&id, 1, me, 20)?;
        assert!(store.hold_collectable(&id, 2, me, 20).is_err());
        store.complete_collectable_sale(&id, 1, me, "test", 2, 2, 21)?;
        assert!(store.hold_collectable(&id, 2, me, 21).is_err());
        store.set_collectable_price("1", 1, house, Some(1), 21)?;
        store.hold_collectable("1", 1, me, 21)?;
        assert_eq!(store.catalog(Some(me), 21)?["collections"][0]["mine"], 1);
        assert_eq!(store.owned_collectables(me, 21)?, vec![(id, 1)]);
        Ok(())
    }
}
