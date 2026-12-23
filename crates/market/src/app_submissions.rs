//! Developers submit mini apps on orien.network, signed in with Orien, as
//! one zip: the app's files at its top (what people will run) and, when
//! those are built from other code (a bundler, a game engine), that code in
//! a `source/` folder, which is split off here and kept private, for review
//! only. An app written as plain files is its own source and needs none. Each
//! package is checked as `apps::check` does and then waits for the founder,
//! who downloads it (`review.zip`: the app with its source), has Claude read
//! it in depth, saves Claude's report with the
//! submission for the record, and approves or rejects; only an approved
//! version reaches Discover. People can report an app from the
//! wallet, and the founder can pull it at once.

use std::path::{Path as FsPath, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Context, Result, ensure};
use axum::body::Bytes;
use axum::extract::{FromRequest, Path, Request, State};
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::{Answer, App, Failure, refused};
use crate::apps::{self, Manifest};
use crate::store::{Store, now};

/// The largest upload: the app and its source together.
const MOST_UPLOAD: usize = 100 << 20;
/// The folder at the top of an upload that holds the source code.
const SOURCE: &str = "source/";
/// Submissions one account may have waiting at once.
const MOST_WAITING: i64 = 5;
/// A submission, as its developer and the dashboard see it.
#[derive(Serialize, Clone, Debug)]
pub struct Submission {
    pub id: i64,
    pub account: i64,
    pub app: String,
    pub name: String,
    pub version: String,
    pub description: String,
    /// needs-source, waiting (for the founder), approved, rejected; older
    /// ones may say reviewing, from when an AI read them first.
    pub status: String,
    pub review: Option<Value>,
    pub note: Option<String>,
    pub created: u64,
    pub decided: Option<u64>,
    pub manifest: Value,
}

fn folder(data: &FsPath, id: i64) -> PathBuf {
    data.join("app-submissions").join(id.to_string())
}

impl Store {
    pub(crate) fn create_app_submission_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS app_submissions (
                id INTEGER PRIMARY KEY AUTOINCREMENT, account INTEGER NOT NULL, app TEXT NOT NULL, version TEXT NOT NULL,
                manifest TEXT NOT NULL, status TEXT NOT NULL, review TEXT, note TEXT, created INTEGER NOT NULL, decided INTEGER
            );
            CREATE INDEX IF NOT EXISTS app_submissions_account ON app_submissions(account);
            CREATE TABLE IF NOT EXISTS app_owners (app TEXT PRIMARY KEY, account INTEGER NOT NULL, created INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS mini_app_reports (
                id INTEGER PRIMARY KEY AUTOINCREMENT, app TEXT NOT NULL, account INTEGER, reason TEXT NOT NULL,
                created INTEGER NOT NULL, done INTEGER
            );",
        )?;
        Ok(())
    }

    fn submission_row(r: &rusqlite::Row) -> rusqlite::Result<Submission> {
        let manifest: Value = serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or(Value::Null);
        Ok(Submission {
            id: r.get(0)?,
            account: r.get(1)?,
            app: r.get(2)?,
            version: r.get(3)?,
            name: manifest["name"].as_str().unwrap_or("").to_string(),
            description: manifest["description"].as_str().unwrap_or("").to_string(),
            status: r.get(5)?,
            review: r.get::<_, Option<String>>(6)?.and_then(|t| serde_json::from_str(&t).ok()),
            note: r.get(7)?,
            created: r.get::<_, i64>(8)? as u64,
            decided: r.get::<_, Option<i64>>(9)?.map(|d| d as u64),
            manifest,
        })
    }

    pub fn submission(&self, id: i64) -> Result<Option<Submission>> {
        Ok(self
            .db
            .query_row(
                "SELECT id, account, app, version, manifest, status, review, note, created, decided FROM app_submissions WHERE id = ?1",
                [id],
                Store::submission_row,
            )
            .optional()?)
    }

    pub fn submissions_of(&self, account: i64) -> Result<Vec<Submission>> {
        let mut query = self.db.prepare(
            "SELECT id, account, app, version, manifest, status, review, note, created, decided FROM app_submissions
             WHERE account = ?1 ORDER BY id DESC LIMIT 50",
        )?;
        Ok(query.query_map([account], Store::submission_row)?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn submissions_recent(&self) -> Result<Vec<Submission>> {
        let mut query = self.db.prepare(
            "SELECT id, account, app, version, manifest, status, review, note, created, decided FROM app_submissions
             WHERE status != 'needs-source' ORDER BY (status = 'waiting') DESC, id DESC LIMIT 100",
        )?;
        Ok(query.query_map([], Store::submission_row)?.collect::<rusqlite::Result<_>>()?)
    }

    fn app_owner(&self, app: &str) -> Result<Option<i64>> {
        Ok(self.db.query_row("SELECT account FROM app_owners WHERE app = ?1", [app], |r| r.get(0)).optional()?)
    }

    fn set_submission(&self, id: i64, status: &str, review: Option<&Value>, note: Option<&str>) -> Result<()> {
        let decided = matches!(status, "approved" | "rejected").then(now);
        self.db.execute(
            "UPDATE app_submissions SET status = ?2, review = COALESCE(?3, review), note = COALESCE(?4, note),
                decided = COALESCE(?5, decided) WHERE id = ?1",
            params![id, status, review.map(|r| r.to_string()), note, decided.map(|d| d as i64)],
        )?;
        Ok(())
    }

    /// A newly uploaded package, waiting for its source.
    fn add_submission(&self, account: i64, m: &Manifest) -> Result<i64> {
        if let Some(owner) = self.app_owner(&m.id)? {
            ensure!(owner == account, "the app id {} belongs to another developer: choose another id", m.id);
        }
        let live: Option<String> = self.db.query_row("SELECT version FROM mini_apps WHERE id = ?1", [&m.id], |r| r.get(0)).optional()?;
        if let Some(live) = live {
            ensure!(newer(&m.version, &live), "version {} is out already: give this one a higher version than {live}", m.version);
        }
        let waiting: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM app_submissions WHERE account = ?1 AND status IN ('needs-source', 'reviewing', 'waiting')",
            [account],
            |r| r.get(0),
        )?;
        ensure!(waiting < MOST_WAITING, "you have {MOST_WAITING} submissions waiting already: wait for a decision first");
        let pending: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM app_submissions WHERE app = ?1 AND status IN ('reviewing', 'waiting')",
            [&m.id],
            |r| r.get(0),
        )?;
        ensure!(pending == 0, "{} already has a version waiting for review", m.name);
        self.db.execute(
            "INSERT INTO app_submissions (account, app, version, manifest, status, created) VALUES (?1, ?2, ?3, ?4, 'needs-source', ?5)",
            params![account, m.id, m.version, serde_json::to_string(m)?, now() as i64],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    fn claim_app(&self, app: &str, account: i64) -> Result<()> {
        self.db.execute("INSERT OR IGNORE INTO app_owners (app, account, created) VALUES (?1, ?2, ?3)", params![app, account, now() as i64])?;
        Ok(())
    }

    pub fn add_mini_app_report(&self, app: &str, account: Option<i64>, reason: &str) -> Result<i64> {
        self.db.execute(
            "INSERT INTO mini_app_reports (app, account, reason, created) VALUES (?1, ?2, ?3, ?4)",
            params![app, account, reason, now() as i64],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    pub fn mini_app_reports(&self) -> Result<Vec<Value>> {
        let mut query = self.db.prepare("SELECT id, app, account, reason, created, done FROM mini_app_reports ORDER BY (done IS NULL) DESC, id DESC LIMIT 100")?;
        Ok(query
            .query_map([], |r| {
                Ok(json!({ "id": r.get::<_, i64>(0)?, "app": r.get::<_, String>(1)?, "account": r.get::<_, Option<i64>>(2)?,
                    "reason": r.get::<_, String>(3)?, "created": r.get::<_, i64>(4)?, "done": r.get::<_, Option<i64>>(5)? }))
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn mini_app_report_done(&self, id: i64) -> Result<()> {
        self.db.execute("UPDATE mini_app_reports SET done = ?2 WHERE id = ?1", params![id, now() as i64])?;
        Ok(())
    }

    /// Every app, live or pulled, for the dashboard.
    pub fn apps_all(&self) -> Result<Vec<Value>> {
        let mut query = self.db.prepare(
            "SELECT m.id, m.manifest, m.version, m.live, m.updated, o.account, m.category, m.signer,
                (SELECT COUNT(*) FROM account_apps x WHERE x.app = m.id AND x.added = 1),
                (SELECT COUNT(*) FROM account_apps x WHERE x.app = m.id)
             FROM mini_apps m LEFT JOIN app_owners o ON o.app = m.id ORDER BY m.id",
        )?;
        Ok(query
            .query_map([], |r| {
                let manifest: Value = serde_json::from_str(&r.get::<_, String>(1)?).unwrap_or(Value::Null);
                Ok(json!({ "id": r.get::<_, String>(0)?, "name": manifest["name"], "description": manifest["description"],
                    "version": r.get::<_, String>(2)?, "live": r.get::<_, bool>(3)?, "updated": r.get::<_, i64>(4)?,
                    "owner": r.get::<_, Option<i64>>(5)?, "signer": r.get::<_, Option<String>>(7)?,
                    // Signed-in people who have it now, and who ever added it.
                    "people": r.get::<_, i64>(8)?, "ever": r.get::<_, i64>(9)?,
                    "category": r.get::<_, Option<String>>(6)?.unwrap_or_else(|| manifest["category"].as_str().unwrap_or("").to_string()) }))
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
}

/// Whether version `a` is higher than `b` (both like 1.2.3).
fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| v.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    parts(a) > parts(b)
}

/// Puts a submission in the founder's queue and tells them.
fn queue(app: &App, id: i64) {
    let store = app.store();
    let _ = store.set_submission(id, "waiting", None, None);
    if let Ok(Some(sub)) = store.submission(id) {
        let who = store.account(sub.account).ok().flatten().map(|a| a.name).unwrap_or_else(|| format!("account {}", sub.account));
        app.alerts().app_submission(format!(
            "🧩 **App submitted: {} {}** by {who}\nIt's waiting for review on the dashboard's Apps page.",
            sub.name, sub.version
        ));
    }
}

// ---- Developers, on the website ----

async fn mine(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let account = app.signed_in(&headers)?;
    let subs = app.store().submissions_of(account)?;
    // The developer sees the decision and the founder's note, and, on older
    // submissions, the AI's summary and findings; the founder's review
    // report stays private.
    let shown: Vec<Value> = subs
        .into_iter()
        .map(|s| {
            json!({ "id": s.id, "app": s.app, "name": s.name, "version": s.version, "status": s.status,
                "note": s.note, "created": s.created, "decided": s.decided,
                "review": s.review.as_ref().filter(|r| r.get("summary").is_some()).map(|r| json!({ "summary": r["summary"], "findings": r["findings"] })) })
        })
        .collect();
    Ok(Json(json!({ "submissions": shown })).into_response())
}

/// Splits an upload in two: the app's package (everything but `source/`),
/// as people will get it, and the source, with `source/` taken off its
/// names (None if there's none); its hidden files and `node_modules` are
/// left out.
pub fn split_upload(upload: &[u8]) -> Result<(Vec<u8>, Option<Vec<u8>>)> {
    use std::io::Cursor;
    let mut archive = zip::ZipArchive::new(Cursor::new(upload)).context("that isn't a zip file")?;
    let mut package = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut source = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut has_source = false;
    for i in 0..archive.len() {
        let entry = archive.by_index_raw(i)?;
        let name = entry.name().to_string();
        if let Some(inner) = name.strip_prefix(SOURCE) {
            let parts: Vec<&str> = inner.split('/').collect();
            let skip = inner.is_empty() || entry.is_dir() || entry.is_symlink() || parts.iter().any(|p| p.starts_with('.') || *p == "node_modules" || p.is_empty());
            ensure!(!parts.contains(&"..") && !inner.contains('\\') && !inner.starts_with('/'), "the source has a file name that isn't allowed: {name}");
            if !skip {
                source.raw_copy_file_rename(entry, inner)?;
                has_source = true;
            }
        } else {
            package.raw_copy_file(entry)?;
        }
    }
    let package = package.finish()?.into_inner();
    let source = has_source.then(|| source.finish().map(|c| c.into_inner())).transpose()?;
    Ok((package, source))
}

/// How long an upload may take to arrive: nginx has the whole of it before
/// it passes it on.
const UPLOAD_SECONDS: u64 = 120;

/// Reads an upload into memory once `allowed`, at most two at a time. One
/// that isn't is read past and thrown away, so the answer still arrives.
async fn take_upload(
    app: &App,
    request: Request,
    allowed: Result<i64, Failure>,
) -> Result<(i64, Bytes, tokio::sync::OwnedSemaphorePermit), Failure> {
    let slot = allowed.and_then(|account| {
        let slot = app.quotas.app_uploads.clone().try_acquire_owned();
        let slot = slot.map_err(|_| Failure::Unavailable("other apps are being uploaded right now; try again in a minute".into()))?;
        Ok((account, slot))
    });
    let arriving = async {
        match slot {
            Ok((account, slot)) => {
                let body = Bytes::from_request(request, &()).await;
                Ok((account, body.map_err(|_| Failure::Refused("the upload didn't arrive whole, or is over 100 MB".into()))?, slot))
            }
            Err(failure) => {
                use futures_util::StreamExt;
                let mut rest = request.into_body().into_data_stream();
                let mut read = 0;
                while let Some(Ok(piece)) = rest.next().await {
                    read += piece.len();
                    if read > MOST_UPLOAD {
                        break;
                    }
                }
                Err(failure)
            }
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(UPLOAD_SECONDS), arriving)
        .await
        .unwrap_or_else(|_| Err(Failure::Refused("the upload took too long; try again".into())))
}

async fn upload_package(State(app): State<Arc<App>>, headers: HeaderMap, request: Request) -> Answer {
    let allowed = app.signed_in(&headers).and_then(|account| crate::developers::may_submit(&app.store(), account).map(|()| account));
    let (account, body, slot) = take_upload(&app, request, allowed).await?;
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        keep_package(&app, account, body)
    })
    .await
    .map_err(|e| Failure::Broken(e.into()))?
}

fn keep_package(app: &App, account: i64, body: Bytes) -> Answer {
    let (package, source) = split_upload(&body).map_err(|e| Failure::Refused(e.to_string()))?;
    drop(body);
    let (manifest, _) = apps::check(&package).map_err(|e| Failure::Refused(e.to_string()))?;
    let id = app.store().add_submission(account, &manifest).map_err(|e| Failure::Refused(e.to_string()))?;
    let dir = folder(&app.data_dir(), id);
    std::fs::create_dir_all(&dir).map_err(|e| refused(e.into()))?;
    std::fs::write(dir.join("package.zip"), &package).map_err(|e| refused(e.into()))?;
    if let Some(source) = &source {
        std::fs::write(dir.join("source.zip"), source).map_err(|e| refused(e.into()))?;
    }
    queue(app, id);
    Ok(Json(json!({ "id": id, "app": manifest.id, "name": manifest.name, "version": manifest.version })).into_response())
}

async fn upload_source(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, request: Request) -> Answer {
    let allowed = app.signed_in(&headers).and_then(|account| needs_source(&app, id, account).map(|()| account));
    let (account, body, _slot) = take_upload(&app, request, allowed).await?;
    // Again, now that it has arrived: another may have come meanwhile.
    needs_source(&app, id, account)?;
    zip::ZipArchive::new(std::io::Cursor::new(&body[..])).map_err(|_| Failure::Refused("the source must be a zip file".into()))?;
    std::fs::write(folder(&app.data_dir(), id).join("source.zip"), &body).map_err(|e| refused(e.into()))?;
    queue(&app, id);
    Ok(Json(json!({ "ok": true })).into_response())
}

/// Whether submission `id` is `account`'s and still waits for its source.
fn needs_source(app: &App, id: i64, account: i64) -> Result<(), Failure> {
    crate::developers::may_submit(&app.store(), account)?;
    let sub = app.store().submission(id)?.ok_or_else(|| Failure::Refused("no such submission".into()))?;
    if sub.account != account {
        return Err(Failure::Refused("no such submission".into()));
    }
    if sub.status != "needs-source" {
        return Err(Failure::Refused("this submission has its source already".into()));
    }
    Ok(())
}

// ---- People reporting an app, from the wallet ----

#[derive(Deserialize)]
struct Reported {
    reason: String,
}

static REPORTS_SENT: Mutex<Vec<(Instant, String)>> = Mutex::new(Vec::new());

async fn report(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>, Json(reported): Json<Reported>) -> Answer {
    let reason: String = reported.reason.trim().chars().filter(|c| !c.is_control() || *c == '\n').take(1000).collect();
    if reason.is_empty() {
        return Err(Failure::Refused("say what's wrong with the app".into()));
    }
    let from = headers
        .get("cf-connecting-ip")
        .or_else(|| headers.get("x-forwarded-for"))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("unknown")
        .split(',')
        .next()
        .unwrap_or("unknown")
        .trim()
        .to_string();
    {
        let mut sent = REPORTS_SENT.lock().unwrap();
        sent.retain(|(at, _)| at.elapsed().as_secs() < 3600);
        if sent.iter().filter(|(_, f)| *f == from).count() >= 5 {
            return Err(Failure::Refused("too many reports for now; try again in an hour".into()));
        }
        sent.push((Instant::now(), from));
    }
    let account = app.signed_in(&headers).ok();
    let report_id = app.store().add_mini_app_report(&id, account, &reason)?;
    let quoted: String = reason.lines().map(|l| format!("> {l}\n")).collect();
    app.alerts().app_submission(format!("🚩 **Report {report_id}: the app {id}**\n{quoted}Pull it from the dashboard's Apps page if needed."));
    Ok(Json(json!({ "ok": true })).into_response())
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/apps/submissions", get(mine).post(upload_package).layer(axum::extract::DefaultBodyLimit::max(MOST_UPLOAD)))
        .route("/api/market/apps/submissions/{id}/source", post(upload_source).layer(axum::extract::DefaultBodyLimit::max(MOST_UPLOAD)))
        .route("/api/market/apps/{id}/report", post(report))
}

// ---- The founder, on the dashboard (see admin.rs) ----

/// Approves a submission: its package is published as it was reviewed.
pub fn approve(app: &App, id: i64, proof: &str) -> Result<Manifest> {
    // Read before the store is taken: looking at its pictures can take a while.
    let zipped = std::fs::read(folder(&app.data_dir(), id).join("package.zip")).context("no such submission")?;
    let checked = apps::check(&zipped)?;
    let store = app.store();
    let sub = store.submission(id)?.context("no such submission")?;
    ensure!(matches!(sub.status.as_str(), "waiting" | "reviewing"), "this submission isn't waiting for a decision");
    // Signed for exactly this package before anything is published.
    let hash = blake3::hash(&zipped).to_hex().to_string();
    let now = crate::store::now();
    crate::app_signing::signer(&sub.app, &sub.version, &hash, proof, Some(now))?;
    let manifest = apps::keep(&store, &app.data_dir(), &zipped, checked)?;
    store.app_sign(&manifest.id, &manifest.version, proof, now)?;
    store.claim_app(&manifest.id, sub.account)?;
    store.set_submission(id, "approved", None, None)?;
    Ok(manifest)
}

pub fn reject(app: &App, id: i64, note: &str) -> Result<()> {
    let store = app.store();
    let sub = store.submission(id)?.context("no such submission")?;
    ensure!(matches!(sub.status.as_str(), "waiting" | "reviewing"), "this submission isn't waiting for a decision");
    let note = note.trim();
    ensure!(!note.is_empty(), "say why, so the developer can fix it");
    store.set_submission(id, "rejected", None, Some(note))
}

/// A submission's package or source, for the founder to download, or
/// `review.zip`: the package with its source in a `source/` folder, as the
/// developer sent it, in one file to review.
pub fn file(app: &App, id: i64, which: &str) -> Option<Vec<u8>> {
    let dir = folder(&app.data_dir(), id);
    match which {
        "package.zip" | "source.zip" => std::fs::read(dir.join(which)).ok(),
        "review.zip" => {
            let package = std::fs::read(dir.join("package.zip")).ok()?;
            let source = std::fs::read(dir.join("source.zip")).ok();
            join_for_review(&package, source.as_deref()).ok()
        }
        _ => None,
    }
}

fn join_for_review(package: &[u8], source: Option<&[u8]>) -> Result<Vec<u8>> {
    use std::io::Cursor;
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut app = zip::ZipArchive::new(Cursor::new(package))?;
    for i in 0..app.len() {
        out.raw_copy_file(app.by_index_raw(i)?)?;
    }
    if let Some(source) = source {
        let mut src = zip::ZipArchive::new(Cursor::new(source))?;
        for i in 0..src.len() {
            let entry = src.by_index_raw(i)?;
            let name = format!("{SOURCE}{}", entry.name());
            out.raw_copy_file_rename(entry, name)?;
        }
    }
    Ok(out.finish()?.into_inner())
}

/// Saves the review report (Claude's, pasted by the founder) with a
/// submission, for the record. It replaces any earlier one.
pub fn save_report(app: &App, id: i64, report: &str) -> Result<()> {
    let store = app.store();
    let sub = store.submission(id)?.context("no such submission")?;
    let report = report.trim();
    ensure!(!report.is_empty(), "paste the report first");
    ensure!(report.len() <= 200_000, "that report is too long");
    let mut review = sub.review.filter(|r| r.is_object()).unwrap_or_else(|| json!({}));
    review["report"] = json!(report);
    review["reported"] = json!(now());
    store.db.execute("UPDATE app_submissions SET review = ?2 WHERE id = ?1", params![id, review.to_string()])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        assert!(newer("1.0.10", "1.0.9"));
        assert!(newer("2.0.0", "1.9.9"));
        assert!(!newer("1.0.0", "1.0.0"));
        assert!(!newer("0.9.0", "1.0.0"));
    }
}

#[cfg(test)]
mod split_tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn one_upload_splits_into_the_package_and_its_source() {
        let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, body) in [("index.html", "<p>hi</p>"), ("orien-app.json", "{}"), ("source/src/main.ts", "let a = 1"), ("source/.git/HEAD", "x"), ("source/node_modules/x/i.js", "x")] {
            out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            out.write_all(body.as_bytes()).unwrap();
        }
        let upload = out.finish().unwrap().into_inner();
        let (package, source) = split_upload(&upload).unwrap();
        let names = |z: &[u8]| {
            let mut a = zip::ZipArchive::new(std::io::Cursor::new(z.to_vec())).unwrap();
            (0..a.len()).map(|i| a.by_index(i).unwrap().name().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(names(&package), vec!["index.html", "orien-app.json"]);
        assert_eq!(names(source.as_ref().unwrap()), vec!["src/main.ts"]);
        // The review copy puts them back together as they were sent.
        let joined = join_for_review(&package, source.as_deref()).unwrap();
        assert_eq!(names(&joined), vec!["index.html", "orien-app.json", "source/src/main.ts"]);
        // An upload without a source folder has none.
        let (_, none) = split_upload(&package).unwrap();
        assert!(none.is_none());
    }
}

#[cfg(test)]
mod upload_tests {
    use super::*;
    use crate::api::{COOKIE, router, sign_in_without_wallet_for_tests};
    use axum::body::Body;
    use axum::http::{StatusCode, header};
    use tower::ServiceExt;

    #[tokio::test]
    async fn app_uploads_are_for_developers_and_two_at_a_time() {
        let folder = crate::images::Folder::open(&std::env::temp_dir().join(format!("orien-uploads-test-{}", hex::encode(crate::store::random::<8>().unwrap())))).unwrap();
        let app = Arc::new(
            App::new(Store::in_memory().unwrap(), folder, "https://orien.network", true, crate::mail::Mailer::log_only(), crate::screen::Screener::off(), Arc::new(crate::wallets::Fake::default()), &"0".repeat(64)).unwrap(),
        );
        let upload = |token: Option<&str>, body: Body| {
            let mut request = Request::builder().method("POST").uri("/api/market/apps/submissions");
            if let Some(token) = token {
                request = request.header(header::COOKIE, format!("{COOKIE}={token}"));
            }
            router(app.clone()).oneshot(request.body(body).unwrap())
        };
        assert_eq!(upload(None, Body::from("x")).await.unwrap().status(), StatusCode::UNAUTHORIZED);
        let maya = sign_in_without_wallet_for_tests(&app, "Maya");
        assert_eq!(upload(Some(&maya), Body::from("x")).await.unwrap().status(), StatusCode::BAD_REQUEST, "not a developer");
        let id = app.store().account_by_name("Maya").unwrap().unwrap();
        app.store().db.execute("INSERT INTO developers (account, about, plans, links, status, created) VALUES (?1, '', '', '', 'approved', 1)", [id]).unwrap();
        // Two whose bodies never finish arriving hold both places.
        let slow = || Body::from_stream(futures_util::stream::pending::<Result<Vec<u8>, std::io::Error>>());
        let held: Vec<_> = (0..2).map(|_| tokio::spawn(upload(Some(&maya), slow()))).collect();
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert_eq!(upload(Some(&maya), Body::from("x")).await.unwrap().status(), StatusCode::SERVICE_UNAVAILABLE);
        held.iter().for_each(|one| one.abort());
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let answer = upload(Some(&maya), Body::from("not a zip")).await.unwrap();
        assert_eq!(answer.status(), StatusCode::BAD_REQUEST, "read, and refused for what it is");
    }
}
