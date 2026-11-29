//! An account's mining machines, so Orien Wallet can show every one: the
//! apps signed in to the account, which report by themselves, and headless
//! rigs (`orien mine`, HiveOS), which join with the account's pairing code.
//!
//! The code is what stops anyone making rigs appear under someone else's
//! account: a rig that joins gets a secret of its own, and only reports
//! made with it count. Rigs say only their name and how they're mining;
//! what they earn still comes from the network, by address. Nothing here
//! touches validators or the mining rules.

use crate::api::{App, Answer, refused};
use crate::store::{Store, now, random};
use anyhow::{Result, bail, ensure};
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;

/// Most machines one account keeps.
const MOST_RIGS: i64 = 200;
/// A machine that hasn't reported for this long shows as offline: they
/// report about twice a minute, so a few missed reports.
pub const ONLINE_FOR: u64 = 90;
/// Reports closer together than this from one machine are dropped.
const REPORT_GAP: u64 = 30;
/// Letters for pairing codes: no 0/O or 1/I/L to misread.
const CODE_LETTERS: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Rig {
    pub id: String,
    pub name: String,
    /// "app": an Orien Wallet signed in to the account. "rig": a headless one.
    pub kind: String,
    pub address: Option<String>,
    pub mining: bool,
    pub tries_per_second: f64,
    pub threads: u32,
    /// The epoch its shares count were for, and how many validators took.
    pub epoch: u64,
    pub shares: u64,
    pub version: Option<String>,
    pub system: Option<String>,
    pub last_seen: u64,
    pub online: bool,
}

/// What a machine says about itself.
#[derive(Deserialize, Default)]
pub struct Report {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub address: Option<String>,
    #[serde(default)]
    pub mining: bool,
    #[serde(default)]
    pub tries_per_second: f64,
    #[serde(default)]
    pub threads: u32,
    #[serde(default)]
    pub epoch: u64,
    #[serde(default)]
    pub shares: u64,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub system: Option<String>,
}

fn clean_name(name: &str) -> Result<String> {
    let name: String = name.trim().chars().filter(|c| !c.is_control()).take(40).collect();
    ensure!(!name.is_empty(), "give the rig a name");
    Ok(name)
}

fn clean_short(text: Option<&str>, most: usize) -> Option<String> {
    text.map(|t| t.trim().chars().filter(|c| !c.is_control()).take(most).collect::<String>()).filter(|t| !t.is_empty())
}

fn clean_address(address: Option<&str>) -> Option<String> {
    address.map(|a| a.trim().to_ascii_lowercase()).filter(|a| a.len() == 64 && a.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn new_code() -> Result<String> {
    let bytes = random::<8>()?;
    let letters: String = bytes.iter().map(|b| CODE_LETTERS[*b as usize % CODE_LETTERS.len()] as char).collect();
    Ok(format!("{}-{}", &letters[..4], &letters[4..]))
}

fn hash(secret: &str) -> String {
    blake3::hash(secret.as_bytes()).to_hex().to_string()
}

impl Store {
    pub(crate) fn create_rig_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS rigs (
                id TEXT PRIMARY KEY, account INTEGER NOT NULL, name TEXT NOT NULL, kind TEXT NOT NULL,
                device TEXT, secret TEXT, address TEXT, mining INTEGER NOT NULL DEFAULT 0,
                tries REAL NOT NULL DEFAULT 0, threads INTEGER NOT NULL DEFAULT 0,
                epoch INTEGER NOT NULL DEFAULT 0, shares INTEGER NOT NULL DEFAULT 0,
                version TEXT, system TEXT, last_seen INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS rigs_account ON rigs(account);
            CREATE UNIQUE INDEX IF NOT EXISTS rigs_device ON rigs(account, device) WHERE device IS NOT NULL;
            CREATE TABLE IF NOT EXISTS rig_codes (account INTEGER PRIMARY KEY, code TEXT NOT NULL UNIQUE, created INTEGER NOT NULL);",
        )?;
        Ok(())
    }

    /// The account's pairing code, made the first time it's asked for;
    /// `fresh` replaces it, so rigs can no longer join with the old one.
    pub fn rig_code(&self, account: i64, fresh: bool) -> Result<String> {
        if !fresh
            && let Some(code) =
                self.db.query_row("SELECT code FROM rig_codes WHERE account = ?1", [account], |r| r.get(0)).optional()?
        {
            return Ok(code);
        }
        let code = new_code()?;
        self.db.execute(
            "INSERT INTO rig_codes (account, code, created) VALUES (?1, ?2, ?3)
             ON CONFLICT(account) DO UPDATE SET code = excluded.code, created = excluded.created",
            params![account, code, now()],
        )?;
        Ok(code)
    }

    fn rig_count(&self, account: i64) -> Result<i64> {
        Ok(self.db.query_row("SELECT COUNT(*) FROM rigs WHERE account = ?1", [account], |r| r.get(0))?)
    }

    /// A headless rig joins the account whose pairing code it has: the rig's
    /// id and its secret, which it keeps. Joining again under the same name
    /// is that rig again, with a new secret.
    pub fn join_rig(&self, code: &str, name: &str) -> Result<(String, String)> {
        let code = code.trim().to_ascii_uppercase().replace(' ', "");
        let code = if code.len() == 8 && !code.contains('-') { format!("{}-{}", &code[..4], &code[4..]) } else { code };
        let account: i64 = self
            .db
            .query_row("SELECT account FROM rig_codes WHERE code = ?1", [&code], |r| r.get(0))
            .optional()?
            .ok_or_else(|| anyhow::anyhow!("that pairing code was not found: copy it again from Orien Wallet, Mining, Your rigs"))?;
        let name = clean_name(name)?;
        let secret = hex::encode(random::<24>()?);
        let existing: Option<String> = self
            .db
            .query_row("SELECT id FROM rigs WHERE account = ?1 AND kind = 'rig' AND name = ?2", params![account, name], |r| r.get(0))
            .optional()?;
        if let Some(id) = existing {
            self.db.execute("UPDATE rigs SET secret = ?2 WHERE id = ?1", params![id, hash(&secret)])?;
            return Ok((id, secret));
        }
        ensure!(self.rig_count(account)? < MOST_RIGS, "this account has {MOST_RIGS} rigs, the most it can have: remove some first");
        let id = hex::encode(random::<8>()?);
        self.db.execute(
            "INSERT INTO rigs (id, account, name, kind, secret, created) VALUES (?1, ?2, ?3, 'rig', ?4, ?5)",
            params![id, account, name, hash(&secret), now()],
        )?;
        Ok((id, secret))
    }

    fn write_report(&self, id: &str, report: &Report) -> Result<()> {
        let last: u64 = self.db.query_row("SELECT last_seen FROM rigs WHERE id = ?1", [id], |r| r.get(0))?;
        if now().saturating_sub(last) < REPORT_GAP {
            return Ok(());
        }
        let tries = if report.tries_per_second.is_finite() { report.tries_per_second.clamp(0.0, 1e9) } else { 0.0 };
        self.db.execute(
            "UPDATE rigs SET address = COALESCE(?2, address), mining = ?3, tries = ?4, threads = ?5, epoch = ?6, shares = ?7,
                version = COALESCE(?8, version), system = COALESCE(?9, system), last_seen = ?10 WHERE id = ?1",
            params![
                id,
                clean_address(report.address.as_deref()),
                report.mining,
                tries,
                report.threads.min(4096),
                report.epoch,
                report.shares,
                clean_short(report.version.as_deref(), 20),
                clean_short(report.system.as_deref(), 40),
                now()
            ],
        )?;
        Ok(())
    }

    /// A headless rig's report, made with its secret.
    pub fn rig_report(&self, id: &str, secret: &str, report: &Report) -> Result<()> {
        let kept: Option<String> =
            self.db.query_row("SELECT secret FROM rigs WHERE id = ?1 AND kind = 'rig'", [id], |r| r.get(0)).optional()?;
        match kept {
            Some(kept) if kept == hash(secret) => self.write_report(id, report),
            Some(_) => bail!("this rig was paired again elsewhere: pair it again"),
            None => bail!("this rig was removed: pair it again"),
        }
    }

    /// An Orien Wallet signed in to `account`, reporting as `device`: it
    /// joins by itself, named as it says.
    pub fn app_report(&self, account: i64, device: &str, report: &Report) -> Result<String> {
        let device: String = device.trim().chars().take(64).collect();
        ensure!(!device.is_empty(), "no device");
        let found: Option<String> = self
            .db
            .query_row("SELECT id FROM rigs WHERE account = ?1 AND device = ?2", params![account, device], |r| r.get(0))
            .optional()?;
        let id = match found {
            Some(id) => {
                // A name changed in the list stays; a new machine name is taken.
                if !report.name.trim().is_empty() {
                    self.db.execute("UPDATE rigs SET name = ?2 WHERE id = ?1 AND name = '' ", params![id, clean_name(&report.name)?])?;
                }
                id
            }
            None => {
                ensure!(self.rig_count(account)? < MOST_RIGS, "too many rigs");
                let id = hex::encode(random::<8>()?);
                let name = clean_name(&report.name).unwrap_or_else(|_| "This computer".into());
                self.db.execute(
                    "INSERT INTO rigs (id, account, name, kind, device, created) VALUES (?1, ?2, ?3, 'app', ?4, ?5)",
                    params![id, account, name, device, now()],
                )?;
                id
            }
        };
        self.write_report(&id, report)?;
        Ok(id)
    }

    /// Every machine of the account, those mining first, then by name.
    pub fn rigs(&self, account: i64) -> Result<Vec<Rig>> {
        let mut query = self.db.prepare(
            "SELECT id, name, kind, address, mining, tries, threads, epoch, shares, version, system, last_seen
             FROM rigs WHERE account = ?1 ORDER BY name COLLATE NOCASE",
        )?;
        let at = now();
        let mut rigs: Vec<Rig> = query
            .query_map([account], |r| {
                let last_seen: u64 = r.get(11)?;
                let online = last_seen > 0 && at.saturating_sub(last_seen) <= ONLINE_FOR;
                Ok(Rig {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    kind: r.get(2)?,
                    address: r.get(3)?,
                    mining: online && r.get::<_, bool>(4)?,
                    tries_per_second: if online { r.get(5)? } else { 0.0 },
                    threads: r.get(6)?,
                    epoch: r.get(7)?,
                    shares: r.get(8)?,
                    version: r.get(9)?,
                    system: r.get(10)?,
                    last_seen,
                    online,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        rigs.sort_by_key(|r| !r.mining);
        Ok(rigs)
    }

    pub fn rename_rig(&self, account: i64, id: &str, name: &str) -> Result<()> {
        let changed =
            self.db.execute("UPDATE rigs SET name = ?3 WHERE id = ?1 AND account = ?2", params![id, account, clean_name(name)?])?;
        ensure!(changed == 1, "that rig isn't one of yours");
        Ok(())
    }

    pub fn remove_rig(&self, account: i64, id: &str) -> Result<()> {
        let changed = self.db.execute("DELETE FROM rigs WHERE id = ?1 AND account = ?2", params![id, account])?;
        ensure!(changed == 1, "that rig isn't one of yours");
        Ok(())
    }
}

async fn list(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let account = app.signed_in(&headers)?;
    let store = app.store();
    let rigs = store.rigs(account).map_err(refused)?;
    let code = store.rig_code(account, false).map_err(refused)?;
    Ok(Json(json!({ "rigs": rigs, "code": code, "wanted": orien_ledger::work::LIVE_MOST_SHARES })).into_response())
}

async fn new_code_for(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let account = app.signed_in(&headers)?;
    let code = app.store().rig_code(account, true).map_err(refused)?;
    Ok(Json(json!({ "code": code })).into_response())
}

#[derive(Deserialize)]
struct Join {
    code: String,
    name: String,
}

async fn join(State(app): State<Arc<App>>, Json(request): Json<Join>) -> Answer {
    let (id, secret) = app.store().join_rig(&request.code, &request.name).map_err(refused)?;
    Ok(Json(json!({ "rig": id, "secret": secret })).into_response())
}

#[derive(Deserialize)]
struct RigReport {
    rig: String,
    secret: String,
    #[serde(flatten)]
    report: Report,
}

async fn report(State(app): State<Arc<App>>, Json(request): Json<RigReport>) -> Answer {
    app.store().rig_report(&request.rig, &request.secret, &request.report).map_err(refused)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

#[derive(Deserialize)]
struct AppReport {
    device: String,
    #[serde(flatten)]
    report: Report,
}

async fn report_app(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<AppReport>) -> Answer {
    let account = app.signed_in(&headers)?;
    let id = app.store().app_report(account, &request.device, &request.report).map_err(refused)?;
    Ok(Json(json!({ "rig": id })).into_response())
}

#[derive(Deserialize)]
struct Rename {
    name: String,
}

async fn rename(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>, Json(request): Json<Rename>) -> Answer {
    let account = app.signed_in(&headers)?;
    app.store().rename_rig(account, &id, &request.name).map_err(refused)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn remove(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>) -> Answer {
    let account = app.signed_in(&headers)?;
    app.store().remove_rig(account, &id).map_err(refused)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/rigs", get(list))
        .route("/api/market/rigs/code", post(new_code_for))
        .route("/api/market/rigs/join", post(join))
        .route("/api/market/rigs/report", post(report))
        .route("/api/market/rigs/app", post(report_app))
        .route("/api/market/rigs/{id}", delete(remove).put(rename))
}


#[cfg(test)]
mod tests {
    use super::*;

    const ADDRESS: &str = "be5b7cc81cbe475fe002bee2597c30b0ae4f030434e93f12ade7f1a266c6258b";

    fn report(tries: f64) -> Report {
        Report { mining: true, tries_per_second: tries, threads: 4, epoch: 336, shares: 3, address: Some(ADDRESS.into()), ..Report::default() }
    }

    #[test]
    fn rigs_join_with_the_code_report_with_their_secret_and_can_be_renamed_and_removed() {
        let store = Store::in_memory().unwrap();
        let maya = store.create_account("Maya", "maya").unwrap().id;
        let sam = store.create_account("Sam", "sam").unwrap().id;
        let code = store.rig_code(maya, false).unwrap();
        assert_eq!(store.rig_code(maya, false).unwrap(), code, "the code stays until replaced");
        assert!(store.join_rig("WRONG-CODE", "rig-01").is_err());
        let (id, secret) = store.join_rig(&code.to_lowercase().replace('-', ""), "rig-01").unwrap();
        store.rig_report(&id, &secret, &report(1200.0)).unwrap();
        assert!(store.rig_report(&id, "not the secret", &report(1.0)).is_err());
        let rigs = store.rigs(maya).unwrap();
        assert_eq!(rigs.len(), 1);
        assert!(rigs[0].online && rigs[0].mining);
        assert_eq!((rigs[0].tries_per_second, rigs[0].shares, rigs[0].address.as_deref()), (1200.0, 3, Some(ADDRESS)));
        assert!(store.rigs(sam).unwrap().is_empty(), "Sam sees none of Maya's rigs");
        // Joining again under the same name is the same rig, with a new secret.
        let (again, newer) = store.join_rig(&code, "rig-01").unwrap();
        assert_eq!(again, id);
        assert!(store.rig_report(&id, &secret, &report(1.0)).is_err(), "the old secret no longer works");
        assert!(store.rig_report(&id, &newer, &report(1.0)).is_ok());
        // A new code: rigs can't join with the old one.
        let fresh = store.rig_code(maya, true).unwrap();
        assert_ne!(fresh, code);
        assert!(store.join_rig(&code, "rig-02").is_err());
        assert!(store.rename_rig(sam, &id, "mine now").is_err());
        store.rename_rig(maya, &id, "Garage rig").unwrap();
        assert_eq!(store.rigs(maya).unwrap()[0].name, "Garage rig");
        assert!(store.remove_rig(sam, &id).is_err());
        store.remove_rig(maya, &id).unwrap();
        assert!(store.rigs(maya).unwrap().is_empty());
        assert!(store.rig_report(&id, &newer, &report(1.0)).is_err(), "a removed rig can't report");
    }

    #[test]
    fn apps_join_by_themselves_once_per_device() {
        let store = Store::in_memory().unwrap();
        let maya = store.create_account("Maya", "maya").unwrap().id;
        let first = store.app_report(maya, "device-a", &Report { name: "MacBook".into(), ..report(800.0) }).unwrap();
        let again = store.app_report(maya, "device-a", &Report { name: "MacBook".into(), ..report(900.0) }).unwrap();
        assert_eq!(first, again);
        store.app_report(maya, "device-b", &Report { name: "Linux box".into(), ..report(2000.0) }).unwrap();
        let rigs = store.rigs(maya).unwrap();
        assert_eq!(rigs.len(), 2);
        assert!(rigs.iter().all(|r| r.kind == "app"));
        // Reports closer than REPORT_GAP are dropped: the first figure stands.
        assert_eq!(rigs.iter().find(|r| r.name == "MacBook").unwrap().tries_per_second, 800.0);
        store.rename_rig(maya, &first, "Work laptop").unwrap();
        store.app_report(maya, "device-a", &Report { name: "MacBook".into(), ..report(1.0) }).unwrap();
        assert!(store.rigs(maya).unwrap().iter().any(|r| r.name == "Work laptop"), "a name given in the list stays");
    }
}
