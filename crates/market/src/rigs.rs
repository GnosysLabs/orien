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
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::sync::broadcast;

/// Most machines one account keeps.
const MOST_RIGS: i64 = 200;
/// A machine that hasn't reported for this long shows as offline: they
/// report every few seconds, so a few missed reports.
pub const ONLINE_FOR: u64 = 20;
/// Reports from one machine closer together than this, in milliseconds,
/// are dropped.
const REPORT_GAP_MS: u128 = 2_000;
/// How often a machine's state is saved to the database while nothing about
/// it changes; in between it lives in memory.
const SAVE_EVERY: u64 = 60;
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
    /// An anonymous tag for the computer, the same from Orien Wallet and
    /// from `orien` on it, so the app shows the computer once.
    pub machine: Option<String>,
    pub last_seen: u64,
    pub online: bool,
}

/// What a machine says about itself.
#[derive(Deserialize, Default, Clone)]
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
    #[serde(default)]
    pub machine: Option<String>,
}

/// What an app's machine is called until it says its own name.
const UNNAMED: &str = "This computer";

/// A machine's own name, as an app reports it: none when it gave none or
/// only the stand-in.
fn reported_name(name: &str) -> Option<String> {
    clean_name(name).ok().filter(|n| !n.eq_ignore_ascii_case(UNNAMED))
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

fn clean_machine(machine: Option<&str>) -> Option<String> {
    machine.map(|m| m.trim().to_ascii_lowercase()).filter(|m| m.len() == 32 && m.bytes().all(|b| b.is_ascii_hexdigit()))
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
        let has_machine: bool =
            self.db.query_row("SELECT COUNT(*) FROM pragma_table_info('rigs') WHERE name = 'machine'", [], |r| r.get::<_, i64>(0))? > 0;
        if !has_machine {
            self.db.execute_batch("ALTER TABLE rigs ADD COLUMN machine TEXT")?;
        }
        Ok(())
    }

    /// The account's pairing code, made the first time it's asked for;
    /// `fresh` replaces it, so rigs can no longer join with the old one.
    pub fn rig_code(&self, account: i64, fresh: bool) -> Result<String> {
        if !fresh
            && let Some(code) = self.kept_rig_code(account)?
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

    fn kept_rig_code(&self, account: i64) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT code FROM rig_codes WHERE account = ?1", [account], |r| r.get(0)).optional()?)
    }

    /// Whether this app's machine isn't noted yet, or is another now.
    fn app_machine_differs(&self, account: i64, device: &str, machine: &str) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM rigs WHERE account = ?1 AND device = ?2 AND machine IS NOT ?3)",
            params![account, device, machine],
            |r| r.get(0),
        )?)
    }

    fn rig_count(&self, account: i64) -> Result<i64> {
        Ok(self.db.query_row("SELECT COUNT(*) FROM rigs WHERE account = ?1", [account], |r| r.get(0))?)
    }

    /// A headless rig joins the account whose pairing code it has: the rig's
    /// id and its secret, which it keeps. Joining again under the same name
    /// is that rig again, with a new secret.
    pub fn join_rig(&self, code: &str, name: &str) -> Result<(String, String)> {
        let code = code.trim().to_ascii_uppercase().replace(' ', "");
        // Codes are plain letters and digits: anything else is no code.
        ensure!(code.is_ascii(), "that pairing code was not found: copy it again from Orien Wallet, Mining, Your rigs");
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
        let tries = if report.tries_per_second.is_finite() { report.tries_per_second.clamp(0.0, 1e9) } else { 0.0 };
        self.db.execute(
            "UPDATE rigs SET address = COALESCE(?2, address), mining = ?3, tries = ?4, threads = ?5, epoch = ?6, shares = ?7,
                version = COALESCE(?8, version), system = COALESCE(?9, system), last_seen = ?10,
                machine = COALESCE(?11, machine) WHERE id = ?1",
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
                now(),
                clean_machine(report.machine.as_deref())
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
                self.name_app(&id, &report.name)?;
                id
            }
            None => {
                ensure!(self.rig_count(account)? < MOST_RIGS, "too many rigs");
                let id = hex::encode(random::<8>()?);
                let name = reported_name(&report.name).unwrap_or_else(|| UNNAMED.into());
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

    /// Gives an app's machine the name it reports, where it has none of its
    /// own yet: a name changed in the list stays. The name given, if any.
    fn name_app(&self, id: &str, name: &str) -> Result<Option<String>> {
        let Some(name) = reported_name(name) else { return Ok(None) };
        let changed = self.db.execute(
            "UPDATE rigs SET name = ?2 WHERE id = ?1 AND kind = 'app' AND (name = '' OR name = ?3)",
            params![id, name, UNNAMED],
        )?;
        Ok((changed == 1).then_some(name))
    }

    /// One machine and its account, as saved.
    fn rig_row(&self, id: &str) -> Result<Option<(i64, Rig)>> {
        let at = now();
        Ok(self
            .db
            .query_row(
                "SELECT id, name, kind, address, mining, tries, threads, epoch, shares, version, system, last_seen, account, machine
                 FROM rigs WHERE id = ?1",
                [id],
                |r| {
                    let last_seen: u64 = r.get(11)?;
                    Ok((
                        r.get(12)?,
                        Rig {
                            id: r.get(0)?,
                            name: r.get(1)?,
                            kind: r.get(2)?,
                            address: r.get(3)?,
                            mining: r.get(4)?,
                            tries_per_second: r.get(5)?,
                            threads: r.get(6)?,
                            epoch: r.get(7)?,
                            shares: r.get(8)?,
                            version: r.get(9)?,
                            system: r.get(10)?,
                            machine: r.get(13)?,
                            last_seen,
                            online: last_seen > 0 && at.saturating_sub(last_seen) <= ONLINE_FOR,
                        },
                    ))
                },
            )
            .optional()?)
    }

    /// Every machine of the account, by name.
    pub fn rigs(&self, account: i64) -> Result<Vec<Rig>> {
        let mut query = self.db.prepare(
            "SELECT id, name, kind, address, mining, tries, threads, epoch, shares, version, system, last_seen, machine
             FROM rigs WHERE account = ?1 ORDER BY name COLLATE NOCASE",
        )?;
        let at = now();
        let rigs: Vec<Rig> = query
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
                    machine: r.get(12)?,
                    last_seen,
                    online,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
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

/// Every machine's latest state, kept in memory and pushed to the account's
/// open apps the moment it changes; saved to the database now and then.
pub struct Live {
    rigs: Mutex<HashMap<String, Cached>>,
    /// An app's rig, by account and device.
    apps: Mutex<HashMap<(i64, String), String>>,
    tx: broadcast::Sender<(i64, String)>,
}

struct Cached {
    account: i64,
    /// For a headless rig, its secret's hash, checked once against the database.
    secret: Option<String>,
    rig: Rig,
    heard: std::time::Instant,
    saved_at: u64,
    saved_mining: bool,
}

pub static LIVE: LazyLock<Live> = LazyLock::new(|| Live {
    rigs: Mutex::new(HashMap::new()),
    apps: Mutex::new(HashMap::new()),
    tx: broadcast::channel(1024).0,
});

/// An Orien Wallet in `Live::apps`: its account and device.
fn app_key(account: i64, device: &str) -> (i64, String) {
    (account, device.trim().chars().take(64).collect())
}

impl Live {
    fn send(&self, account: i64, message: serde_json::Value) {
        let _ = self.tx.send((account, message.to_string()));
    }

    /// A report for a machine already in memory: kept and pushed. Whether to
    /// save it too: when it's time, or mining started or stopped.
    fn take(&self, cached: &mut Cached, report: &Report) -> bool {
        if cached.heard.elapsed().as_millis() < REPORT_GAP_MS && cached.rig.last_seen > 0 && cached.rig.mining == report.mining {
            return false;
        }
        cached.heard = std::time::Instant::now();
        let rig = &mut cached.rig;
        if let Some(address) = clean_address(report.address.as_deref()) {
            rig.address = Some(address);
        }
        rig.mining = report.mining;
        rig.tries_per_second = if report.tries_per_second.is_finite() { report.tries_per_second.clamp(0.0, 1e9) } else { 0.0 };
        rig.threads = report.threads.min(4096);
        rig.epoch = report.epoch;
        rig.shares = report.shares;
        if let Some(version) = clean_short(report.version.as_deref(), 20) {
            rig.version = Some(version);
        }
        if let Some(system) = clean_short(report.system.as_deref(), 40) {
            rig.system = Some(system);
        }
        if let Some(machine) = clean_machine(report.machine.as_deref()) {
            rig.machine = Some(machine);
        }
        rig.last_seen = now();
        rig.online = true;
        let save = now().saturating_sub(cached.saved_at) >= SAVE_EVERY || rig.mining != cached.saved_mining;
        if save {
            cached.saved_at = now();
            cached.saved_mining = rig.mining;
        }
        self.send(cached.account, json!({ "rig": cached.rig }));
        save
    }

    /// `rig_report` for a rig already in memory, without the database: whether
    /// to save it. None when the database must be asked.
    fn rig_remembered(&self, id: &str, secret: &str, report: &Report) -> Option<bool> {
        let hashed = hash(secret);
        let mut rigs = self.rigs.lock().unwrap();
        let cached = rigs.get_mut(id).filter(|c| c.secret.as_deref() == Some(hashed.as_str()))?;
        Some(self.take(cached, report))
    }

    /// The same for an Orien Wallet that has its name, with its id.
    fn app_remembered(&self, account: i64, device: &str, report: &Report) -> Option<(String, bool)> {
        let id = self.apps.lock().unwrap().get(&app_key(account, device)).cloned()?;
        let mut rigs = self.rigs.lock().unwrap();
        let cached = rigs.get_mut(&id).filter(|c| !c.rig.name.is_empty() && c.rig.name != UNNAMED)?;
        let save = self.take(cached, report);
        Some((id, save))
    }

    fn cache(&self, store: &Store, id: &str, secret: Option<String>) -> Result<Cached> {
        let (account, rig) = store.rig_row(id)?.ok_or_else(|| anyhow::anyhow!("this rig was removed: pair it again"))?;
        Ok(Cached { account, secret, saved_mining: rig.mining, saved_at: rig.last_seen, rig, heard: std::time::Instant::now() - Duration::from_secs(60) })
    }

    /// A headless rig's report: its secret checked against the database the
    /// first time, then from memory.
    pub fn rig_report(&self, store: &Store, id: &str, secret: &str, report: &Report) -> Result<()> {
        let hashed = hash(secret);
        // Everyone's reports wait for the machines in memory, so nothing is
        // saved while they are held.
        let known = self.rigs.lock().unwrap().get(id).is_some_and(|c| c.secret.as_deref() == Some(hashed.as_str()));
        if !known {
            let kept: Option<String> =
                store.db.query_row("SELECT secret FROM rigs WHERE id = ?1 AND kind = 'rig'", [id], |r| r.get(0)).optional()?;
            match kept {
                Some(kept) if kept == hashed => {
                    let cached = self.cache(store, id, Some(kept))?;
                    self.rigs.lock().unwrap().insert(id.to_string(), cached);
                }
                Some(_) => bail!("this rig was paired again elsewhere: pair it again"),
                None => bail!("this rig was removed: pair it again"),
            }
        }
        let save = self.rigs.lock().unwrap().get_mut(id).is_some_and(|cached| self.take(cached, report));
        if save { store.write_report(id, report) } else { Ok(()) }
    }

    /// An Orien Wallet's report, as its device; joins the list by itself.
    pub fn app_report(&self, store: &Store, account: i64, device: &str, report: &Report) -> Result<String> {
        let key = app_key(account, device);
        let known = self.apps.lock().unwrap().get(&key).cloned();
        let name = known.as_ref().and_then(|id| self.rigs.lock().unwrap().get(id).map(|cached| cached.rig.name.clone()));
        let id = match known.zip(name) {
            Some((id, name)) => {
                if (name.is_empty() || name == UNNAMED)
                    && let Some(name) = store.name_app(&id, &report.name)?
                    && let Some(cached) = self.rigs.lock().unwrap().get_mut(&id)
                {
                    cached.rig.name = name;
                }
                id
            }
            None => {
                let id = store.app_report(account, &key.1, report)?;
                let cached = self.cache(store, &id, None)?;
                self.rigs.lock().unwrap().insert(id.clone(), cached);
                self.apps.lock().unwrap().insert(key, id.clone());
                id
            }
        };
        let save = self.rigs.lock().unwrap().get_mut(&id).is_some_and(|cached| self.take(cached, report));
        if save {
            store.write_report(&id, report)?;
        }
        Ok(id)
    }

    /// The account's machines, as saved, with the latest from memory.
    pub fn list(&self, store: &Store, account: i64) -> Result<Vec<Rig>> {
        let rigs = self.rigs.lock().unwrap();
        let at = now();
        let list: Vec<Rig> = store
            .rigs(account)?
            .into_iter()
            .map(|saved| {
                let mut rig = rigs.get(&saved.id).map_or(saved.clone(), |c| Rig { name: saved.name.clone(), ..c.rig.clone() });
                rig.online = rig.last_seen > 0 && at.saturating_sub(rig.last_seen) <= ONLINE_FOR;
                if !rig.online {
                    rig.mining = false;
                    rig.tries_per_second = 0.0;
                }
                rig
            })
            .collect();
        Ok(list)
    }

    /// Takes those of `ids` off the account that are paired rigs, offline
    /// after at least one report, all at once. One that came back since the
    /// list was read stays. Gives the ids that went.
    pub fn remove_offline(&self, store: &Store, account: i64, ids: &[String]) -> Result<Vec<String>> {
        ensure!(ids.len() <= MOST_RIGS as usize, "that's more rigs than an account can have");
        let wanted: HashSet<&str> = ids.iter().map(String::as_str).collect();
        let gone: Vec<String> = self
            .list(store, account)?
            .into_iter()
            .filter(|rig| rig.kind == "rig" && !rig.online && rig.last_seen > 0 && wanted.contains(rig.id.as_str()))
            .map(|rig| rig.id)
            .collect();
        let saving = store.db.unchecked_transaction()?;
        for id in &gone {
            store.remove_rig(account, id)?;
        }
        saving.commit()?;
        for id in &gone {
            self.removed(account, id);
        }
        Ok(gone)
    }

    /// An app's computer tag, said when it lists its machines.
    fn tag_app(&self, store: &Store, account: i64, device: &str, machine: &str) -> Result<()> {
        let id: Option<String> = store
            .db
            .query_row("SELECT id FROM rigs WHERE account = ?1 AND device = ?2", params![account, device], |r| r.get(0))
            .optional()?;
        let Some(id) = id else { return Ok(()) };
        store.db.execute("UPDATE rigs SET machine = ?2 WHERE id = ?1 AND machine IS NOT ?2", params![id, machine])?;
        if let Some(cached) = self.rigs.lock().unwrap().get_mut(&id) {
            cached.rig.machine = Some(machine.to_string());
        }
        Ok(())
    }

    fn renamed(&self, account: i64, id: &str, name: &str) {
        let mut rigs = self.rigs.lock().unwrap();
        if let Some(cached) = rigs.get_mut(id) {
            cached.rig.name = name.to_string();
            self.send(account, json!({ "rig": cached.rig }));
        }
    }

    fn removed(&self, account: i64, id: &str) {
        self.rigs.lock().unwrap().remove(id);
        self.apps.lock().unwrap().retain(|_, rig| rig != id);
        self.send(account, json!({ "removed": id }));
    }
}

#[derive(Deserialize)]
struct ListQuery {
    /// The asking app's device, so it can tell which machine is itself.
    device: Option<String>,
    /// Its computer's tag: an app that isn't mining sends no reports, so it
    /// says it here, and its entry joins the computer's other ones.
    machine: Option<String>,
}

async fn list(State(app): State<Arc<App>>, headers: HeaderMap, axum::extract::Query(query): axum::extract::Query<ListQuery>) -> Answer {
    let account = app.signed_in(&headers)?;
    // Both are saved once, and only read from then on.
    if let (Some(device), Some(machine)) = (query.device.as_deref().map(str::trim).filter(|d| !d.is_empty()), clean_machine(query.machine.as_deref())) {
        let differs = app.reading()?.app_machine_differs(account, device, &machine)?;
        if differs {
            LIVE.tag_app(&app.store(), account, device, &machine).map_err(refused)?;
        }
    }
    let code = app.reading()?.kept_rig_code(account)?;
    let code = match code {
        Some(code) => code,
        None => app.store().rig_code(account, false).map_err(refused)?,
    };
    let store = app.reading()?;
    let rigs = LIVE.list(&store, account).map_err(refused)?;
    let this: Option<String> = match query.device.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
        Some(device) => store
            .db
            .query_row("SELECT id FROM rigs WHERE account = ?1 AND device = ?2", params![account, device], |r| r.get(0))
            .optional()
            .map_err(|e| refused(e.into()))?,
        None => None,
    };
    Ok(Json(json!({ "rigs": rigs, "code": code, "wanted": orien_ledger::work::LIVE_MOST_SHARES, "online_for": ONLINE_FOR, "this": this })).into_response())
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
    match LIVE.rig_remembered(&request.rig, &request.secret, &request.report) {
        Some(true) => app.save_later("cannot save a rig's report", move |store| store.write_report(&request.rig, &request.report)),
        Some(false) => {}
        None => LIVE.rig_report(&app.store(), &request.rig, &request.secret, &request.report).map_err(refused)?,
    }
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
    let id = match LIVE.app_remembered(account, &request.device, &request.report) {
        Some((id, save)) => {
            if save {
                let rig = id.clone();
                app.save_later("cannot save a wallet's report", move |store| store.write_report(&rig, &request.report));
            }
            id
        }
        None => LIVE.app_report(&app.store(), account, &request.device, &request.report).map_err(refused)?,
    };
    Ok(Json(json!({ "rig": id })).into_response())
}

#[derive(Deserialize)]
struct Rename {
    name: String,
}

async fn rename(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>, Json(request): Json<Rename>) -> Answer {
    let account = app.signed_in(&headers)?;
    app.store().rename_rig(account, &id, &request.name).map_err(refused)?;
    LIVE.renamed(account, &id, request.name.trim());
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn remove(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>) -> Answer {
    let account = app.signed_in(&headers)?;
    app.store().remove_rig(account, &id).map_err(refused)?;
    LIVE.removed(account, &id);
    Ok(Json(json!({ "ok": true })).into_response())
}

#[derive(Deserialize)]
struct RemoveMany {
    ids: Vec<String>,
}

async fn remove_many(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<RemoveMany>) -> Answer {
    let account = app.signed_in(&headers)?;
    let removed = LIVE.remove_offline(&app.store(), account, &request.ids).map_err(refused)?;
    Ok(Json(json!({ "removed": removed })).into_response())
}

/// How long the live line is silent at most. Shorter than nginx's 30
/// seconds, after which it hangs up (`proxy_read_timeout`).
const QUIET: Duration = Duration::from_secs(15);

/// The lines `account` gets: its own machines' changes, and a comment
/// whenever `quiet` passed without one, however busy others' machines are.
fn lines(account: i64, rx: broadcast::Receiver<(i64, String)>, quiet: Duration) -> impl futures_util::Stream<Item = String> {
    use tokio::sync::broadcast::error::RecvError;
    futures_util::stream::unfold(rx, move |mut rx| async move {
        // From the last line sent: others' changes don't put it off.
        let until = tokio::time::Instant::now() + quiet;
        loop {
            let next = match tokio::time::timeout_at(until, rx.recv()).await {
                Ok(Ok((to, message))) if to == account => format!("data: {message}\n\n"),
                Ok(Ok(_)) | Ok(Err(RecvError::Lagged(_))) => continue,
                Ok(Err(RecvError::Closed)) => return None,
                Err(_) => ": open\n\n".to_string(),
            };
            return Some((next, rx));
        }
    })
}

/// The account's machines as they change, the moment they do: one line of
/// JSON an event, `{"rig": …}` or `{"removed": id}`, and a comment every 15
/// seconds to keep the line open.
async fn live(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    use futures_util::StreamExt;
    let account = app.signed_in(&headers)?;
    let events = lines(account, LIVE.tx.subscribe(), QUIET).map(|line| Ok::<_, std::convert::Infallible>(axum::body::Bytes::from(line)));
    Ok((
        [
            (axum::http::header::CONTENT_TYPE, "text/event-stream"),
            (axum::http::header::CACHE_CONTROL, "no-cache"),
            (axum::http::HeaderName::from_static("x-accel-buffering"), "no"),
        ],
        axum::body::Body::from_stream(events),
    )
        .into_response())
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/rigs", get(list))
        .route("/api/market/rigs/code", post(new_code_for))
        .route("/api/market/rigs/join", post(join))
        .route("/api/market/rigs/report", post(report))
        .route("/api/market/rigs/app", post(report_app))
        .route("/api/market/rigs/live", get(live))
        .route("/api/market/rigs/remove", post(remove_many))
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
        for typed in ["ééééé", "ABCé1234", "éééé", "", "🦊🦊"] {
            assert!(store.join_rig(typed, "rig-01").unwrap_err().to_string().contains("not found"), "{typed}");
        }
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

    /// Others' machines report many times a second: the line of someone whose
    /// own are quiet still gets its comment in time, or nginx hangs up.
    #[tokio::test]
    async fn a_quiet_live_line_is_kept_open_while_others_report() {
        use futures_util::StreamExt;
        let (tx, rx) = broadcast::channel(16);
        let others = tx.clone();
        let busy = tokio::spawn(async move {
            loop {
                let _ = others.send((2, "theirs".to_string()));
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        });
        let mut mine = Box::pin(lines(1, rx, Duration::from_millis(100)));
        for _ in 0..3 {
            let line = tokio::time::timeout(Duration::from_secs(2), mine.next()).await.expect("a line in time");
            assert_eq!(line.as_deref(), Some(": open\n\n"), "and nothing of theirs");
        }
        tx.send((1, "mine".to_string())).unwrap();
        assert_eq!(mine.next().await.as_deref(), Some("data: mine\n\n"));
        busy.abort();
    }

    #[test]
    fn offline_rigs_go_together_and_the_rest_stay() {
        let store = Store::in_memory().unwrap();
        let maya = store.create_account("Maya", "maya").unwrap().id;
        let sam = store.create_account("Sam", "sam").unwrap().id;
        let live = Live { rigs: Mutex::default(), apps: Mutex::default(), tx: broadcast::channel(16).0 };
        let rig = |account: i64, name: &str, ago: u64| {
            let code = store.rig_code(account, false).unwrap();
            let id = store.join_rig(&code, name).unwrap().0;
            store.db.execute("UPDATE rigs SET last_seen = ?2 WHERE id = ?1", params![id, if ago == 0 { 0 } else { now() - ago }]).unwrap();
            id
        };
        let (one, two) = (rig(maya, "one", 600), rig(maya, "two", 60));
        let (unasked, back, new, other) = (rig(maya, "three", 600), rig(maya, "back", 1), rig(maya, "new", 0), rig(sam, "sam's", 600));
        let app = store.app_report(maya, "device-a", &Report { name: "MacBook".into(), ..report(1.0) }).unwrap();
        store.db.execute("UPDATE rigs SET last_seen = 5 WHERE id = ?1", [&app]).unwrap();
        let ids = [&one, &two, &one, &back, &new, &other, &app].map(String::clone);
        let mut gone = live.remove_offline(&store, maya, &ids).unwrap();
        gone.sort();
        let mut expected = vec![one, two];
        expected.sort();
        assert_eq!(gone, expected);
        let mut left: Vec<String> = store.rigs(maya).unwrap().into_iter().map(|r| r.id).collect();
        left.sort();
        let mut expected = vec![unasked, back, new, app];
        expected.sort();
        assert_eq!(left, expected);
        assert_eq!(store.rigs(sam).unwrap().len(), 1, "Sam's rig isn't Maya's to remove");
        assert!(live.remove_offline(&store, maya, &vec![String::new(); MOST_RIGS as usize + 1]).is_err());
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
        assert_eq!(rigs.iter().find(|r| r.name == "MacBook").unwrap().tries_per_second, 900.0);
        store.rename_rig(maya, &first, "Work laptop").unwrap();
        store.app_report(maya, "device-a", &Report { name: "MacBook".into(), ..report(1.0) }).unwrap();
        assert!(store.rigs(maya).unwrap().iter().any(|r| r.name == "Work laptop"), "a name given in the list stays");
    }

    #[test]
    fn an_unnamed_app_takes_its_machine_name_later() {
        let store = Store::in_memory().unwrap();
        let maya = store.create_account("Maya", "maya").unwrap().id;
        let id = store.app_report(maya, "device-a", &Report { name: "".into(), ..report(1.0) }).unwrap();
        assert_eq!(store.rigs(maya).unwrap()[0].name, "This computer");
        store.app_report(maya, "device-a", &Report { name: "this computer".into(), ..report(1.0) }).unwrap();
        assert_eq!(store.rigs(maya).unwrap()[0].name, "This computer", "the stand-in is not a name");
        store.app_report(maya, "device-a", &Report { name: "GAMING-PC".into(), ..report(1.0) }).unwrap();
        assert_eq!(store.rigs(maya).unwrap()[0].name, "GAMING-PC");
        store.rename_rig(maya, &id, "Desk").unwrap();
        store.app_report(maya, "device-a", &Report { name: "GAMING-PC".into(), ..report(1.0) }).unwrap();
        assert_eq!(store.rigs(maya).unwrap()[0].name, "Desk", "a name given in the list stays");
        let live = Live { rigs: Mutex::new(HashMap::new()), apps: Mutex::new(HashMap::new()), tx: broadcast::channel(8).0 };
        let other = live.app_report(&store, maya, "device-b", &Report { name: "".into(), ..report(1.0) }).unwrap();
        live.app_report(&store, maya, "device-b", &Report { name: "Office PC".into(), ..report(2.0) }).unwrap();
        assert_eq!(live.rigs.lock().unwrap()[&other].rig.name, "Office PC");
        assert!(store.rigs(maya).unwrap().iter().any(|r| r.name == "Office PC"));
    }

    #[test]
    fn the_wallet_and_orien_on_one_computer_share_its_tag() {
        let store = Store::in_memory().unwrap();
        let maya = store.create_account("Maya", "maya").unwrap().id;
        let tag = "0123456789abcdef0123456789abcdef";
        store.app_report(maya, "device-a", &Report { name: "Box".into(), machine: Some(tag.into()), ..report(0.0) }).unwrap();
        let code = store.rig_code(maya, false).unwrap();
        let (id, secret) = store.join_rig(&code, "Box").unwrap();
        store.rig_report(&id, &secret, &Report { machine: Some(tag.to_uppercase()), ..report(5000.0) }).unwrap();
        store.rig_report(&id, &secret, &Report { machine: Some("not a tag".into()), ..report(5000.0) }).unwrap();
        let rigs = store.rigs(maya).unwrap();
        assert_eq!(rigs.len(), 2);
        assert!(rigs.iter().all(|r| r.machine.as_deref() == Some(tag)), "both carry the tag; a bad one is ignored");
    }
}
