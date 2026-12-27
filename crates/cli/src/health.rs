//! Local diagnostics. The publisher has no public listener and never reads
//! signing keys. A locked marker distinguishes a running node from old files.
use crate::capacity::{self, Resources};
use anyhow::{Context, Result, bail, ensure};
use orien_net::node::{ConnectionStats, Limits, Node};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, VecDeque};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::Read;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const REPORT: &str = "validator-health.json";
const LOCK: &str = "validator-health.lock";
const PERIOD: Duration = Duration::from_secs(5);
const WINDOW: Duration = Duration::from_secs(60);

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    observed: u64,
    version: String,
    listen: SocketAddr,
    live: bool,
    epoch: Option<u64>,
    address: Option<String>,
    account: Option<String>,
    resources: Resources,
}

pub struct Publisher {
    _lock: File,
    file: PathBuf,
    live: bool,
    history: VecDeque<(Instant, ConnectionStats)>,
    last: Option<Instant>,
    failed: bool,
}

impl Publisher {
    pub fn new(dir: &Path, live: bool) -> Option<Self> {
        match Self::open(dir, live) {
            Ok(p) => Some(p),
            Err(e) => {
                eprintln!(
                    "WARNING — Cannot provide local validator health in {} ({e}). Check permissions and the service log.",
                    dir.display()
                );
                None
            }
        }
    }

    fn open(dir: &Path, live: bool) -> Result<Self> {
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let lock = options.open(dir.join(LOCK))?;
        lock.try_lock()?;
        let file = dir.join(REPORT);
        // Never carry a previous run's status through startup.
        if let Err(e) = fs::remove_file(&file) {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err(e.into());
            }
        }
        Ok(Self {
            _lock: lock,
            file,
            live,
            history: VecDeque::from([(Instant::now(), ConnectionStats::default())]),
            last: None,
            failed: false,
        })
    }

    pub fn sample(&mut self, node: &Node, at: Instant, stats: ConnectionStats, limits: Limits) {
        self.history.push_back((at, stats));
        while self.history.len() > 1 && at.duration_since(self.history[0].0) > WINDOW {
            self.history.pop_front();
        }
        if self
            .last
            .is_some_and(|last| at.duration_since(last) < PERIOD)
        {
            return;
        }
        self.last = Some(at);
        let (since, old) = self.history[0];
        let mut resources = capacity::resources(limits);
        let mut lines = vec![
            format!(
                "Connections       {} of {} open, peak {}, limit {} per IP",
                stats.open, limits.total, stats.peak, limits.per_address
            ),
            format!(
                "{:<18}Total limit {}, per-IP limit {}, wallet checks {}",
                format!("Refused ({}s)", at.duration_since(since).as_secs()),
                stats.total_limit - old.total_limit,
                stats.address_limit - old.address_limit,
                stats.wallet_probe_refused - old.wallet_probe_refused
            ),
        ];
        lines.append(&mut resources.lines);
        resources.lines = lines;
        if let Some((title, message)) = capacity::problems(old, stats, limits) {
            resources.warnings.push((title.into(), message));
        }
        if stats.open >= limits.total && limits.total > 0 {
            resources.warnings.push((
                "NO FREE CONNECTIONS".into(),
                "New wallet connections would be refused. Check server load and --max-connections."
                    .into(),
            ));
        }

        let (epoch, member) = match node.local_membership(Duration::from_millis(250)) {
            Some((epoch, member)) => (Some(epoch), member),
            None => {
                resources.warnings.push((
                    "CORE STATUS UNKNOWN".into(),
                    "The validator did not return a current status. Check the service log and retry.".into(),
                ));
                (None, None)
            }
        };
        if member
            .as_ref()
            .is_some_and(|m| m.account.is_some() && m.stake == orien_ledger::attendance::OUT_WEIGHT)
        {
            resources.warnings.push((
                "VOTING WEIGHT SUSPENDED".into(),
                "Check checkpoint participation, node version and public access.".into(),
            ));
        }
        // The node words it: whether it recovers by itself or needs a new key.
        if let Some(trouble) = node.trouble() {
            resources
                .warnings
                .push(("RESTORED FROM AN OLDER COPY".into(), trouble));
        }
        let report = Snapshot {
            observed: now(),
            version: env!("CARGO_PKG_VERSION").into(),
            listen: node.addr,
            live: self.live,
            epoch,
            account: member
                .as_ref()
                .and_then(|m| m.account.map(|a| a.to_string())),
            address: member.map(|m| m.address),
            resources,
        };
        match report.save(&self.file) {
            Ok(()) => self.failed = false,
            Err(e) if !self.failed => {
                eprintln!(
                    "WARNING — Cannot save validator health ({e}). Check the data folder permissions and free disk space."
                );
                self.failed = true;
            }
            Err(_) => {}
        }
    }
}

impl Snapshot {
    fn save(&self, file: &Path) -> Result<()> {
        orien_net::store::write_replacing(file, &serde_json::to_vec(self)?, false)?;
        Ok(())
    }

    fn read(dir: &Path) -> Result<Self> {
        let marker = File::open(dir.join(LOCK)).context(
            "no readable health marker. Check the data folder, node version and service account",
        )?;
        match marker.try_lock_shared() {
            Err(TryLockError::WouldBlock) => {}
            Ok(()) => bail!("the validator is stopped. Check the service and its log"),
            Err(e) => return Err(e.into()),
        }
        let file = File::open(dir.join(REPORT)).context(
            "waiting for a health report. Retry in five seconds or check the service log",
        )?;
        ensure!(file.metadata()?.is_file(), "invalid report file");
        let report: Self =
            serde_json::from_reader(file.take(65536)).context("invalid health report")?;
        ensure!(
            now()
                .checked_sub(report.observed)
                .is_some_and(|age| age <= 15),
            "health report is stale or in the future. Check the service, clock and data folder"
        );
        Ok(report)
    }
}

fn locate() -> Result<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("data"),
        PathBuf::from("."),
        crate::orien_home().join("data"),
    ];
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        dirs.push(PathBuf::from(home).join("data"));
    }
    #[cfg(target_os = "linux")]
    {
        dirs.push("/home/orien/data".into());
        dirs.push("/var/lib/orien/data".into());
        if let Ok(entries) = fs::read_dir("/var/lib/orien") {
            for entry in entries.flatten() {
                if entry
                    .file_name()
                    .to_string_lossy()
                    .strip_prefix('v')
                    .is_some_and(|n| n.parse::<u16>().is_ok())
                {
                    dirs.push(entry.path().join("data"));
                }
            }
        }
    }
    let mut found: BTreeSet<_> = dirs
        .into_iter()
        .filter(|d| d.join(LOCK).is_file())
        .filter_map(|d| d.canonicalize().ok())
        .collect();
    match found.len() {
        0 => bail!(
            "no local validator report found. Run as the validator user with --data <node data folder>. The running node must support health reports"
        ),
        1 => Ok(found.pop_first().unwrap()),
        _ => bail!(
            "multiple validator folders found. Select one with --data followed by one of these paths\n{}",
            found
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join("\n")
        ),
    }
}

// Only the operator's CLI requests the public directory. No address or other
// local information is sent. Never substitute a local ping for outside evidence.
fn directory() -> Option<serde_json::Value> {
    let response = std::process::Command::new("curl")
        .args([
            "-q",
            "-fsS",
            "--max-time",
            "4",
            "--max-filesize",
            "2097152",
            "https://orien.network/api/market/validators",
        ])
        .output()
        .ok()?;
    if !response.status.success() {
        return None;
    }
    serde_json::from_slice(&response.stdout).ok()
}

fn outside(s: &Snapshot, directory: &serde_json::Value, time: u64) -> Option<(u64, u64, u64)> {
    if !s.live || directory["epoch"].as_u64()? != s.epoch? {
        return None;
    }
    let account = s.account.as_deref()?;
    let address = s.address.as_deref()?;
    let mut matches = directory["validators"].as_array()?.iter().filter(|v| {
        v["account"].as_str() == Some(account) && v["address"].as_str() == Some(address)
    });
    let access = &matches.next()?["public_access"];
    if matches.next().is_some() || time.checked_sub(access["oldest"].as_u64()?)? > 120 {
        return None;
    }
    let (tested, answered, current) = (
        access["tested"].as_u64()?,
        access["answered"].as_u64()?,
        access["current"].as_u64()?,
    );
    ((1..=3).contains(&tested) && current <= answered && answered <= tested)
        .then_some((tested, answered, current))
}

pub fn show(data: Option<PathBuf>, offline: bool) -> Result<()> {
    let dir = match data {
        Some(dir) => dir,
        None => locate()?,
    };
    let read = || {
        Snapshot::read(&dir)
            .with_context(|| format!("validator health unavailable in {}", dir.display()))
    };
    let mut s = read()?;
    let info = if s.live && !offline && s.account.is_some() {
        let result = directory();
        // The node may have stopped or changed epoch during the lookup.
        s = read()?;
        result
    } else {
        None
    };
    let access = info.as_ref().and_then(|d| outside(&s, d, now()));
    let mut warnings = s.resources.warnings;
    if let (Some(local), Some(remote)) = (s.epoch, info.as_ref().and_then(|d| d["epoch"].as_u64()))
    {
        if local < remote {
            warnings.push((
                "NODE BEHIND DIRECTORY".into(),
                format!("Local epoch {local}, directory epoch {remote}. Check synchronization and the running version."),
            ));
        }
    }
    let public = match access {
        Some((tested, answered, current)) => {
            if current < tested {
                warnings.push((
                    "OUTSIDE WALLET CHECKS FAILED".into(),
                    "Check the advertised address, firewall, port forwarding, connection limits and checkpoint progress.".into(),
                ));
            }
            format!(
                "Current replies {current}/{tested}, any reply {answered}/{tested} outside networks"
            )
        }
        None if offline => "Unknown (offline mode)".into(),
        None => "Unknown (no recent matching outside checks)".into(),
    };
    let status = if !warnings.is_empty() {
        "WARNING"
    } else if access.is_none() {
        "NO LOCAL WARNINGS — PUBLIC ACCESS UNKNOWN"
    } else {
        "AVAILABLE CHECKS PASSED"
    };
    println!("Validator health — {status}");
    println!(
        "Node              {} on {} (report {}s old)",
        s.version,
        s.listen,
        now().saturating_sub(s.observed)
    );
    if let Some(epoch) = s.epoch {
        println!(
            "Epoch             {epoch} ({})",
            if s.address.is_some() {
                "in committee"
            } else {
                "following only"
            }
        );
    }
    if let Some(address) = &s.address {
        println!("Advertised        {}", address.escape_default());
    }
    for line in s.resources.lines {
        println!("{line}");
    }
    println!("Public access     {public}");
    for (title, details) in &warnings {
        capacity::warn(title, details);
    }
    if !warnings.is_empty() {
        std::process::exit(2);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn outside_checks_must_be_fresh_for_this_operator_address_and_epoch() {
        let mut s = Snapshot {
            observed: 1000,
            version: "test".into(),
            listen: "127.0.0.1:7100".parse().unwrap(),
            live: true,
            epoch: Some(9),
            address: Some("test:7100".into()),
            account: Some("owner".into()),
            resources: Resources::default(),
        };
        let mut d = json!({"epoch":9,"validators":[{
            "account":"owner","address":"test:7100",
            "public_access":{"tested":3,"answered":2,"current":1,"oldest":1000}
        }]});
        assert_eq!(outside(&s, &d, 1120), Some((3, 2, 1)));
        assert_eq!(outside(&s, &d, 1121), None);
        assert_eq!(outside(&s, &d, 999), None);
        s.epoch = Some(10);
        assert_eq!(outside(&s, &d, 1001), None);
        s.epoch = Some(9);
        s.live = false;
        assert_eq!(outside(&s, &d, 1001), None);
        s.live = true;
        d["validators"][0]["address"] = json!("old:7100");
        assert_eq!(outside(&s, &d, 1001), None);
        d["validators"][0]["address"] = json!("test:7100");
        d["validators"][0]["account"] = json!("someone else");
        assert_eq!(outside(&s, &d, 1001), None);
        d["validators"][0]["account"] = json!("owner");
        d["validators"][0]["public_access"]["current"] = json!(3);
        assert_eq!(outside(&s, &d, 1001), None);
        d["validators"][0]["public_access"] = serde_json::Value::Null;
        assert_eq!(outside(&s, &d, 1001), None);
    }
}
