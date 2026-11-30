//! Developers submit mini apps on orien.network, signed in with Orien, as
//! one zip: the app's built files at its top (what people will run) and its
//! source code in a `source/` folder, which is split off here and kept
//! private, for review only. Each package is checked as `apps::check` does, then an AI
//! reads every file and writes a report: hidden or obfuscated code, data
//! sent anywhere unexpected, payments the description doesn't mention. The
//! founder reads the report on the dashboard and approves or rejects; only
//! an approved version reaches Discover. People can report an app from the
//! wallet, and the founder can pull it at once.

use std::path::{Path as FsPath, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use anyhow::{Context, Result, ensure};
use axum::body::Bytes;
use axum::extract::{Path, State};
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
/// The model that reviews apps, through OpenRouter.
const REVIEWER: &str = "anthropic/claude-sonnet-5.5";
const ENDPOINT: &str = "https://openrouter.ai/api/v1/chat/completions";
/// How much of an app the review reads: each file and all of them.
const READ_FILE: usize = 120_000;
const READ_ALL: usize = 700_000;

static REVIEW_KEY: OnceLock<String> = OnceLock::new();

/// The OpenRouter key the reviews use; without one, a submission waits for
/// the founder with a note that no AI review ran.
pub fn set_review_key(key: String) {
    let _ = REVIEW_KEY.set(key);
}

/// A submission, as its developer and the dashboard see it.
#[derive(Serialize, Clone, Debug)]
pub struct Submission {
    pub id: i64,
    pub account: i64,
    pub app: String,
    pub name: String,
    pub version: String,
    pub description: String,
    /// needs-source, reviewing, waiting (for the founder), approved, rejected.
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
            "SELECT m.id, m.manifest, m.version, m.live, m.updated, o.account, m.category FROM mini_apps m LEFT JOIN app_owners o ON o.app = m.id ORDER BY m.id",
        )?;
        Ok(query
            .query_map([], |r| {
                let manifest: Value = serde_json::from_str(&r.get::<_, String>(1)?).unwrap_or(Value::Null);
                Ok(json!({ "id": r.get::<_, String>(0)?, "name": manifest["name"], "description": manifest["description"],
                    "version": r.get::<_, String>(2)?, "live": r.get::<_, bool>(3)?, "updated": r.get::<_, i64>(4)?,
                    "owner": r.get::<_, Option<i64>>(5)?,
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

// ---- The AI review ----

const RULES: &str = r#"You review mini apps before they are offered in Orien Wallet, a cryptocurrency wallet. An app is plain web code that runs inside the wallet in a sealed webview. It can only reach the servers its manifest lists (the wallet enforces this), and it can only ask the wallet, through window.orien, to sign the person in (signIn) or to ask them to approve a payment in ORN (pay); the wallet shows its own prompt for both.

Read every file you are given and report what a careful reviewer must know before approving. Look for:
- hidden, obfuscated or encoded code (packed JavaScript, long base64 or hex strings that are decoded and run, eval of fetched text);
- data sent anywhere, and what: anything sent to servers, especially personal data or anything from window.orien;
- payments: every call to window.orien.pay, how the amount and recipient are chosen, and whether the description and about text make the payments clear to users. Payments the description doesn't mention, payments to addresses that change, or repeated payment prompts are serious;
- anything that tries to trick the person (fake wallet prompts, fake seed-phrase or password forms, instructions to send ORN elsewhere);
- attempts to escape the sandbox, reach the wallet's internals (__TAURI__, __TAURI_INTERNALS__, ipc), or servers the manifest doesn't list;
- anything else harmful, deceptive, illegal or adult.
Minified third-party libraries (React, Phaser, three.js and so on) are normal: say so briefly and don't list their internals.

Answer with JSON only, in this shape:
{"verdict": "clean" | "concerns" | "reject", "summary": "two or three plain sentences for the founder", "payments": "how the app asks for ORN, or none", "data": "what it sends where, or nothing", "findings": [{"file": "path", "severity": "low" | "medium" | "high", "issue": "what and why, one or two sentences"}]}
"clean": nothing to worry about. "concerns": the founder should look at the findings. "reject": clearly harmful or deceptive."#;

/// The text of a package, for the reviewer: the manifest, then each text
/// file, cut down where long; other files are only named.
fn review_input(manifest: &Manifest, files: &[(String, Vec<u8>)]) -> String {
    let mut text = format!(
        "Manifest:\n{}\n\n",
        serde_json::to_string_pretty(manifest).unwrap_or_default()
    );
    let mut read = 0usize;
    let mut skipped = Vec::new();
    let texty = |name: &str| {
        let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        matches!(ext.as_str(), "html" | "htm" | "js" | "mjs" | "cjs" | "css" | "json" | "svg" | "txt" | "md" | "xml" | "webmanifest" | "map")
    };
    for (name, bytes) in files {
        if !texty(name) {
            skipped.push(format!("{name} ({} bytes)", bytes.len()));
            continue;
        }
        let body = String::from_utf8_lossy(bytes);
        if read >= READ_ALL {
            skipped.push(format!("{name} (not read: the review's limit was reached)"));
            continue;
        }
        let room = READ_FILE.min(READ_ALL - read);
        let shown: String = body.chars().take(room).collect();
        read += shown.len();
        let cut = if shown.len() < body.len() { format!("\n[… {} more characters not shown]", body.len() - shown.len()) } else { String::new() };
        text.push_str(&format!("=== {name} ===\n{shown}{cut}\n\n"));
    }
    if !skipped.is_empty() {
        text.push_str(&format!("Other files (not text): {}\n", skipped.join(", ")));
    }
    text
}

/// Asks the reviewer; the report as JSON, or one saying why there's none.
fn review(manifest: &Manifest, files: &[(String, Vec<u8>)]) -> Value {
    let Some(key) = REVIEW_KEY.get() else {
        return json!({ "verdict": "unreviewed", "summary": "No AI review ran: the server has no key for it. Look at the files yourself.", "findings": [] });
    };
    let body = json!({
        "model": REVIEWER,
        "messages": [{ "role": "system", "content": RULES }, { "role": "user", "content": review_input(manifest, files) }],
        "max_tokens": 3000,
        "temperature": 0,
        "response_format": { "type": "json_object" },
    });
    let answer = ureq::post(ENDPOINT)
        .header("Authorization", &format!("Bearer {key}"))
        .header("HTTP-Referer", "https://orien.network")
        .header("X-Title", "Orien app review")
        .config()
        .http_status_as_error(false)
        .timeout_global(Some(std::time::Duration::from_secs(240)))
        .build()
        .send_json(&body);
    let text = match answer {
        Ok(response) if response.status().is_success() => response
            .into_body()
            .read_to_string()
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v["choices"][0]["message"]["content"].as_str().map(str::to_string)),
        Ok(response) => {
            let status = response.status();
            return json!({ "verdict": "unreviewed", "summary": format!("The AI review couldn't run (OpenRouter answered {status}). Look at the files yourself."), "findings": [] });
        }
        Err(error) => {
            return json!({ "verdict": "unreviewed", "summary": format!("The AI review couldn't run ({error}). Look at the files yourself."), "findings": [] });
        }
    };
    let text = text.unwrap_or_default();
    let trimmed = text.trim().trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```").trim();
    match serde_json::from_str::<Value>(trimmed) {
        Ok(report) if report.get("verdict").is_some() => report,
        _ => json!({ "verdict": "unreviewed", "summary": "The AI review answered in a way that couldn't be read. Look at the files yourself.", "raw": text, "findings": [] }),
    }
}

/// Reviews a submission in the background and tells the founder.
fn start_review(app: Arc<App>, id: i64) {
    std::thread::spawn(move || {
        let data = app.data_dir();
        let package = std::fs::read(folder(&data, id).join("package.zip"));
        let report = match package.map_err(anyhow::Error::from).and_then(|zipped| apps::check(&zipped)) {
            Ok((manifest, files)) => review(&manifest, &files),
            Err(error) => json!({ "verdict": "unreviewed", "summary": format!("The package couldn't be read again: {error}"), "findings": [] }),
        };
        let store = app.store();
        let _ = store.set_submission(id, "waiting", Some(&report), None);
        if let Ok(Some(sub)) = store.submission(id) {
            let who = store.account(sub.account).ok().flatten().map(|a| a.name).unwrap_or_else(|| format!("account {}", sub.account));
            let verdict = report["verdict"].as_str().unwrap_or("unreviewed");
            let summary = report["summary"].as_str().unwrap_or("");
            app.alerts().app_submission(format!(
                "🧩 **App submitted: {} {}** by {who}\nAI review: **{verdict}**. {summary}\nOpen the dashboard's Apps page to approve or reject.",
                sub.name, sub.version
            ));
        }
    });
}

// ---- Developers, on the website ----

async fn mine(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let account = app.signed_in(&headers)?;
    let subs = app.store().submissions_of(account)?;
    // The developer sees the decision and the founder's note, and the AI's
    // summary and findings so they can fix things.
    let shown: Vec<Value> = subs
        .into_iter()
        .map(|s| {
            json!({ "id": s.id, "app": s.app, "name": s.name, "version": s.version, "status": s.status,
                "note": s.note, "created": s.created, "decided": s.decided,
                "review": s.review.as_ref().map(|r| json!({ "summary": r["summary"], "findings": r["findings"] })) })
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

async fn upload_package(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Answer {
    let account = app.signed_in(&headers)?;
    let (package, source) = split_upload(&body).map_err(|e| Failure::Refused(e.to_string()))?;
    let Some(source) = source else {
        return Err(Failure::Refused("add your app's source code in a folder named source at the top of the zip, beside index.html".into()));
    };
    let (manifest, _) = apps::check(&package).map_err(|e| Failure::Refused(e.to_string()))?;
    let id = app.store().add_submission(account, &manifest).map_err(|e| Failure::Refused(e.to_string()))?;
    let dir = folder(&app.data_dir(), id);
    std::fs::create_dir_all(&dir).map_err(|e| refused(e.into()))?;
    std::fs::write(dir.join("package.zip"), &package).map_err(|e| refused(e.into()))?;
    std::fs::write(dir.join("source.zip"), &source).map_err(|e| refused(e.into()))?;
    app.store().set_submission(id, "reviewing", None, None)?;
    start_review(app.clone(), id);
    Ok(Json(json!({ "id": id, "app": manifest.id, "name": manifest.name, "version": manifest.version, "reviewing": true })).into_response())
}

async fn upload_source(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, body: Bytes) -> Answer {
    let account = app.signed_in(&headers)?;
    let sub = app.store().submission(id)?.ok_or_else(|| Failure::Refused("no such submission".into()))?;
    if sub.account != account {
        return Err(Failure::Refused("no such submission".into()));
    }
    if sub.status != "needs-source" {
        return Err(Failure::Refused("this submission has its source already".into()));
    }
    zip::ZipArchive::new(std::io::Cursor::new(&body[..])).map_err(|_| Failure::Refused("the source must be a zip file".into()))?;
    std::fs::write(folder(&app.data_dir(), id).join("source.zip"), &body).map_err(|e| refused(e.into()))?;
    app.store().set_submission(id, "reviewing", None, None)?;
    start_review(app.clone(), id);
    Ok(Json(json!({ "ok": true })).into_response())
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
pub fn approve(app: &App, id: i64) -> Result<Manifest> {
    let store = app.store();
    let sub = store.submission(id)?.context("no such submission")?;
    ensure!(sub.status == "waiting", "this submission isn't waiting for a decision");
    let zipped = std::fs::read(folder(&app.data_dir(), id).join("package.zip"))?;
    let manifest = apps::publish(&store, &app.data_dir(), &zipped)?;
    store.claim_app(&manifest.id, sub.account)?;
    store.set_submission(id, "approved", None, None)?;
    Ok(manifest)
}

pub fn reject(app: &App, id: i64, note: &str) -> Result<()> {
    let store = app.store();
    let sub = store.submission(id)?.context("no such submission")?;
    ensure!(sub.status == "waiting", "this submission isn't waiting for a decision");
    let note = note.trim();
    ensure!(!note.is_empty(), "say why, so the developer can fix it");
    store.set_submission(id, "rejected", None, Some(note))
}

/// A submission's package or source, for the founder to download.
pub fn file(app: &App, id: i64, which: &str) -> Option<Vec<u8>> {
    matches!(which, "package.zip" | "source.zip").then(|| std::fs::read(folder(&app.data_dir(), id).join(which)).ok()).flatten()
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
        assert_eq!(names(&source.unwrap()), vec!["src/main.ts"]);
        // An upload without a source folder has none.
        let (_, none) = split_upload(&package).unwrap();
        assert!(none.is_none());
    }
}
