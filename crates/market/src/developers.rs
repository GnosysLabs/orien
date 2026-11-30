//! Orien developers: only people the founder has approved may submit mini
//! apps. A person applies on orien.network (who they are, what they'll
//! build, links to their work) and proves who they are with an ID check run
//! by Didit, which keeps the documents: the Market only learns whether the
//! check passed, the name on the ID, and whether the same face was already
//! checked for another account. The founder then approves or declines on
//! the dashboard. People who already had an app when applications began
//! count as approved.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::{Answer, App, Failure};
use crate::store::{Store, now};

const DIDIT: &str = "https://verification.didit.me/v3/session/";
/// The longest answer to each question, in characters.
const MOST_TEXT: usize = 2000;

/// The Didit API key and the ID-check workflow to run.
static ID_CHECKS: OnceLock<(String, String)> = OnceLock::new();

/// Turns on ID checks; without them, applications can't be sent, but the
/// founder can still approve anyone from the dashboard.
pub fn set_id_checks(key: String, workflow: String) {
    let _ = ID_CHECKS.set((key, workflow));
}

#[derive(Debug, Clone, PartialEq)]
pub struct Developer {
    pub account: i64,
    pub about: String,
    pub plans: String,
    pub links: String,
    /// applying, waiting (for the founder), approved, declined, revoked.
    pub status: String,
    pub id_session: Option<String>,
    /// Didit's status: Not Started, In Progress, In Review, Approved,
    /// Declined, Expired, Abandoned…
    pub id_status: Option<String>,
    pub id_name: Option<String>,
    /// Other accounts whose ID check showed the same face.
    pub same_face: Vec<i64>,
    pub note: Option<String>,
    pub created: u64,
    pub sent: Option<u64>,
    pub decided: Option<u64>,
}

impl Developer {
    fn id_passed(&self) -> bool {
        self.id_status.as_deref() == Some("Approved")
    }

    /// As the developer sees it: never the other accounts.
    fn for_them(&self) -> Value {
        json!({ "status": self.status, "about": self.about, "plans": self.plans, "links": self.links,
            "identity": self.id_status.as_deref().map(simple_id_status).unwrap_or("none"),
            "note": self.note, "sent": self.sent, "decided": self.decided })
    }

    /// As the founder sees it.
    pub fn for_founder(&self, name: Option<String>) -> Value {
        json!({ "account": self.account, "name": name, "status": self.status, "about": self.about, "plans": self.plans,
            "links": self.links, "identity": self.id_status.as_deref().map(simple_id_status).unwrap_or("none"),
            "id_status": self.id_status, "id_name": self.id_name, "same_face": self.same_face, "note": self.note,
            "created": self.created, "sent": self.sent, "decided": self.decided })
    }
}

/// Didit's many states, as the pages show them: none, started, checking,
/// passed, failed.
fn simple_id_status(status: &str) -> &'static str {
    match status {
        "Approved" => "passed",
        "Declined" => "failed",
        "In Review" => "checking",
        "Not Started" | "In Progress" | "Awaiting User" | "Resubmitted" => "started",
        _ => "none", // Expired, Abandoned, Kyc Expired: start again
    }
}

/// A Didit check still going, worth asking about again.
fn id_open(status: Option<&str>) -> bool {
    matches!(status, Some("Not Started" | "In Progress" | "In Review" | "Awaiting User" | "Resubmitted"))
}

const COLUMNS: &str = "account, about, plans, links, status, id_session, id_status, id_name, same_face, note, created, sent, decided";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Developer> {
    Ok(Developer {
        account: r.get(0)?,
        about: r.get(1)?,
        plans: r.get(2)?,
        links: r.get(3)?,
        status: r.get(4)?,
        id_session: r.get(5)?,
        id_status: r.get(6)?,
        id_name: r.get(7)?,
        same_face: r.get::<_, Option<String>>(8)?.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default(),
        note: r.get(9)?,
        created: r.get::<_, i64>(10)? as u64,
        sent: r.get::<_, Option<i64>>(11)?.map(|t| t as u64),
        decided: r.get::<_, Option<i64>>(12)?.map(|t| t as u64),
    })
}

fn clean(text: &str) -> String {
    text.trim().chars().filter(|c| !c.is_control() || *c == '\n').take(MOST_TEXT).collect()
}

impl Store {
    pub(crate) fn create_developer_tables(&self) -> Result<()> {
        let existed: bool =
            self.db.query_row("SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'developers')", [], |r| r.get(0))?;
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS developers (
                account INTEGER PRIMARY KEY, about TEXT NOT NULL DEFAULT '', plans TEXT NOT NULL DEFAULT '', links TEXT NOT NULL DEFAULT '',
                status TEXT NOT NULL, id_session TEXT, id_status TEXT, id_name TEXT, same_face TEXT, note TEXT,
                created INTEGER NOT NULL, sent INTEGER, decided INTEGER
            );",
        )?;
        if !existed {
            // Whoever already had an app keeps submitting.
            self.db.execute(
                "INSERT OR IGNORE INTO developers (account, status, note, created, decided)
                 SELECT DISTINCT account, 'approved', 'Had an app before applications began', ?1, ?1 FROM app_owners",
                [now() as i64],
            )?;
        }
        Ok(())
    }

    pub fn developer(&self, account: i64) -> Result<Option<Developer>> {
        Ok(self.db.query_row(&format!("SELECT {COLUMNS} FROM developers WHERE account = ?1"), [account], row).optional()?)
    }

    /// Every application, those waiting first.
    pub fn developers(&self) -> Result<Vec<Developer>> {
        let mut query = self.db.prepare(&format!(
            "SELECT {COLUMNS} FROM developers ORDER BY (status = 'waiting') DESC, COALESCE(sent, created) DESC LIMIT 500"
        ))?;
        Ok(query.query_map([], row)?.collect::<rusqlite::Result<_>>()?)
    }

    /// Whether `account` may submit apps.
    pub fn is_developer(&self, account: i64) -> Result<bool> {
        Ok(self.developer(account)?.is_some_and(|d| d.status == "approved"))
    }

    /// Saves the application's answers, starting one if needed.
    pub fn save_application(&self, account: i64, about: &str, plans: &str, links: &str) -> Result<()> {
        if let Some(d) = self.developer(account)? {
            ensure!(d.status == "applying", "your application has been sent already");
        }
        self.db.execute(
            "INSERT INTO developers (account, about, plans, links, status, created) VALUES (?1, ?2, ?3, ?4, 'applying', ?5)
             ON CONFLICT (account) DO UPDATE SET about = ?2, plans = ?3, links = ?4",
            params![account, clean(about), clean(plans), clean(links), now() as i64],
        )?;
        Ok(())
    }

    fn set_id_session(&self, account: i64, session: &str) -> Result<()> {
        self.db.execute(
            "UPDATE developers SET id_session = ?2, id_status = 'Not Started', id_name = NULL, same_face = NULL WHERE account = ?1",
            params![account, session],
        )?;
        Ok(())
    }

    fn set_id_result(&self, account: i64, status: &str, name: Option<&str>, same_face: &[i64]) -> Result<()> {
        self.db.execute(
            "UPDATE developers SET id_status = ?2, id_name = COALESCE(?3, id_name), same_face = ?4 WHERE account = ?1",
            params![account, status, name, serde_json::to_string(same_face)?],
        )?;
        Ok(())
    }

    /// Sends the application to the founder: the questions answered and the
    /// ID check passed.
    pub fn send_application(&self, account: i64) -> Result<Developer> {
        let d = self.developer(account)?.context("fill in the application first")?;
        ensure!(d.status == "applying", "your application has been sent already");
        ensure!(!d.about.is_empty() && !d.plans.is_empty(), "say who you are and what you'll build");
        ensure!(d.id_passed(), "finish the ID check first");
        self.db.execute("UPDATE developers SET status = 'waiting', sent = ?2 WHERE account = ?1", params![account, now() as i64])?;
        Ok(self.developer(account)?.context("gone")?)
    }

    /// The founder's decision: approved, declined or revoked, with a note
    /// for the developer.
    pub fn decide_developer(&self, account: i64, status: &str, note: &str) -> Result<()> {
        ensure!(matches!(status, "approved" | "declined" | "revoked"), "not a decision");
        let note = clean(note);
        if status != "approved" {
            ensure!(!note.is_empty(), "say why, so they understand");
        }
        let changed = self.db.execute(
            "INSERT INTO developers (account, status, note, created, decided) VALUES (?1, ?2, ?3, ?4, ?4)
             ON CONFLICT (account) DO UPDATE SET status = ?2, note = ?3, decided = ?4",
            params![account, status, (!note.is_empty()).then_some(note), now() as i64],
        )?;
        ensure!(changed == 1, "no such account");
        Ok(())
    }
}

// ---- Didit ----

/// Starts an ID check for `account`; the page the person opens to do it.
fn start_id_check(origin: &str, account: i64) -> Result<(String, String)> {
    let (key, workflow) = ID_CHECKS.get().context("ID checks aren't switched on yet")?;
    let body = json!({
        "workflow_id": workflow,
        "vendor_data": format!("orien-account-{account}"),
        "callback": format!("{origin}/developers/apps/submit/"),
    });
    let mut response = ureq::post(DIDIT)
        .header("x-api-key", key)
        .config()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .send_json(&body)?;
    let status = response.status();
    let answer: Value = response.body_mut().read_json().unwrap_or(Value::Null);
    if !status.is_success() {
        bail!("Didit answered {status}: {answer}");
    }
    let session = answer["session_id"].as_str().context("Didit gave no session")?.to_string();
    let url = answer["url"].as_str().context("Didit gave no link")?.to_string();
    Ok((session, url))
}

/// What Didit decided: its status, the name on the ID, and other Orien
/// accounts the same face was checked for.
fn id_decision(session: &str, account: i64) -> Result<(String, Option<String>, Vec<i64>)> {
    let (key, _) = ID_CHECKS.get().context("ID checks aren't switched on")?;
    let mut response = ureq::get(&format!("{DIDIT}{session}/decision/"))
        .header("x-api-key", key)
        .config()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .call()?;
    ensure!(response.status().is_success(), "Didit answered {}", response.status());
    let decision: Value = response.body_mut().read_json()?;
    Ok(read_decision(&decision, account))
}

fn read_decision(decision: &Value, account: i64) -> (String, Option<String>, Vec<i64>) {
    let status = decision["status"].as_str().unwrap_or("In Progress").to_string();
    let name = decision["id_verifications"]
        .as_array()
        .and_then(|ids| ids.iter().find_map(|id| id["full_name"].as_str().filter(|n| !n.trim().is_empty())))
        .map(|n| n.trim().to_string());
    let mut same: Vec<i64> = decision["face_matches"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|m| m["matches"].as_array().cloned().unwrap_or_default())
        .filter_map(|m| m["vendor_data"].as_str()?.strip_prefix("orien-account-")?.parse::<i64>().ok())
        .filter(|other| *other != account)
        .collect();
    same.sort_unstable();
    same.dedup();
    (status, name, same)
}

/// Asks Didit again about an unfinished check, and keeps what it says.
async fn refresh(app: &Arc<App>, d: Developer) -> Developer {
    let (Some(session), true) = (d.id_session.clone(), id_open(d.id_status.as_deref())) else { return d };
    let account = d.account;
    let answer = tokio::task::spawn_blocking(move || id_decision(&session, account)).await;
    if let Ok(Ok((status, name, same))) = answer {
        let store = app.store();
        let _ = store.set_id_result(account, &status, name.as_deref(), &same);
        if let Ok(Some(fresh)) = store.developer(account) {
            return fresh;
        }
    }
    d
}

// ---- The developer, on the website ----

async fn mine(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let account = app.signed_in(&headers)?;
    let found = app.store().developer(account)?;
    let shown = match found {
        Some(d) => refresh(&app, d).await.for_them(),
        None => json!({ "status": "none", "identity": "none" }),
    };
    Ok(Json(json!({ "developer": shown, "id_checks": ID_CHECKS.get().is_some() })).into_response())
}

#[derive(Deserialize)]
struct Application {
    #[serde(default)]
    about: String,
    #[serde(default)]
    plans: String,
    #[serde(default)]
    links: String,
}

async fn save(State(app): State<Arc<App>>, headers: HeaderMap, Json(given): Json<Application>) -> Answer {
    let account = app.signed_in(&headers)?;
    app.store().save_application(account, &given.about, &given.plans, &given.links).map_err(|e| Failure::Refused(e.to_string()))?;
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn identity(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let account = app.signed_in(&headers)?;
    let d = app.store().developer(account)?.ok_or_else(|| Failure::Refused("save your application first".into()))?;
    if d.status != "applying" {
        return Err(Failure::Refused("your application has been sent already".into()));
    }
    if d.id_passed() {
        return Err(Failure::Refused("your ID check has passed already".into()));
    }
    if ID_CHECKS.get().is_none() {
        return Err(Failure::Unavailable("ID checks aren't open yet. Try again soon.".into()));
    }
    let origin = app.origin().to_string();
    let (session, url) = tokio::task::spawn_blocking(move || start_id_check(&origin, account))
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(|e| {
            eprintln!("ID check for account {account} couldn't start: {e:#}");
            Failure::Unavailable("The ID check couldn't start right now. Try again in a minute.".into())
        })?;
    app.store().set_id_session(account, &session)?;
    Ok(Json(json!({ "url": url })).into_response())
}

async fn send(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let account = app.signed_in(&headers)?;
    let found = app.store().developer(account)?;
    if let Some(d) = found {
        refresh(&app, d).await;
    }
    let d = app.store().send_application(account).map_err(|e| Failure::Refused(e.to_string()))?;
    let who = app.store().account(account)?.map(|a| a.name).unwrap_or_else(|| format!("account {account}"));
    let twin = if d.same_face.is_empty() { String::new() } else { format!("\n⚠️ Same face as account(s) {:?}.", d.same_face) };
    app.alerts().app_submission(format!(
        "🧑‍💻 **Developer application: {who}**\nID check passed ({}).{twin}\nOpen the dashboard's Apps page, Developers, to approve or decline.",
        d.id_name.as_deref().unwrap_or("no name read")
    ));
    Ok(Json(json!({ "ok": true })).into_response())
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/developer", get(mine).post(save))
        .route("/api/market/developer/identity", post(identity))
        .route("/api/market/developer/send", post(send))
}

/// Refuses anyone who isn't an approved developer.
pub fn may_submit(store: &Store, account: i64) -> Result<(), Failure> {
    if store.is_developer(account)? {
        Ok(())
    } else {
        Err(Failure::Refused("Only approved Orien developers can submit apps. Apply on the Submit an app page first.".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        Store::in_memory().unwrap()
    }

    #[test]
    fn an_application_needs_answers_and_a_passed_id_check_and_then_the_founder() {
        let s = store();
        assert!(!s.is_developer(7).unwrap());
        s.save_application(7, " I make games ", "A puzzle game", "https://example.com").unwrap();
        assert_eq!(s.developer(7).unwrap().unwrap().about, "I make games");
        assert!(s.send_application(7).unwrap_err().to_string().contains("ID check"));
        s.set_id_session(7, "abc").unwrap();
        s.set_id_result(7, "Approved", Some("Ada Lovelace"), &[3]).unwrap();
        let sent = s.send_application(7).unwrap();
        assert_eq!((sent.status.as_str(), sent.same_face.clone()), ("waiting", vec![3]));
        assert!(s.save_application(7, "x", "y", "").is_err());
        assert!(!s.is_developer(7).unwrap());
        assert!(s.decide_developer(7, "declined", " ").is_err());
        s.decide_developer(7, "approved", "").unwrap();
        assert!(s.is_developer(7).unwrap());
        s.decide_developer(7, "revoked", "Sent a harmful app").unwrap();
        assert!(!s.is_developer(7).unwrap());
    }

    #[test]
    fn didit_s_decision_gives_the_name_and_other_accounts_with_the_same_face() {
        let decision = json!({
            "status": "Approved",
            "id_verifications": [{ "full_name": "Ada Lovelace" }],
            "face_matches": [{ "matches": [{ "vendor_data": "orien-account-3" }, { "vendor_data": "orien-account-7" }, { "vendor_data": "other" }] }],
        });
        assert_eq!(read_decision(&decision, 7), ("Approved".into(), Some("Ada Lovelace".into()), vec![3]));
        assert_eq!(simple_id_status("Approved"), "passed");
        assert_eq!(simple_id_status("Expired"), "none");
    }
}
