//! Desktop mining never opens a signing session. The selected public account
//! is resolved once at start. Changing wallets cannot redirect a running job.
use crate::{
    Result, activity, check_session, large_pages, mining, money, power, profile::Profile, rigs,
};
use orien_net::{miner, store::write_replacing};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Instant,
};
use tauri::{AppHandle, Manager};

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Action {
    Status,
    Set { threads: usize },
    Start { threads: usize },
    Stop,
    Benchmark { threads: usize, start: bool },
    Cancel,
    Pages,
    Restart,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Settings {
    mining_threads: Option<usize>,
    mining_percent: Option<u8>,
    mining_sweet: Option<mining::Sweet>,
    large_pages_granted: bool,
}

impl Settings {
    fn load(dir: &Path, old: &Path) -> Result<Self> {
        // Inherit 1.x tuning on first use. The update/resume flag is handled
        // apart (`resume`), never read here.
        for file in [dir.join("mining.json"), old.join("settings.json")] {
            match fs::read(file) {
                Ok(bytes) => return serde_json::from_slice(&bytes).map_err(|_| "settings"),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => return Err("settings"),
            }
        }
        Ok(Self::default())
    }

    fn threads(&self) -> usize {
        self.mining_threads
            .unwrap_or_else(|| miner::threads_for(self.mining_percent.unwrap_or(50)))
            .clamp(1, miner::cores())
    }

    fn save(&self, dir: &Path) -> Result<()> {
        let bytes = serde_json::to_vec(self).map_err(|_| "settings")?;
        fs::create_dir_all(dir).map_err(|_| "settings")?;
        write_replacing(&dir.join("mining.json"), &bytes, true).map_err(|_| "settings")?;
        SAVE_FAILED.store(false, Ordering::Relaxed);
        Ok(())
    }
}

// Serialize starts, stops and settings writes. Never queue a stale start behind a stop.
static COMMAND: Mutex<Option<Instant>> = Mutex::new(None);
static SAVE_FAILED: AtomicBool = AtomicBool::new(false);

#[derive(Serialize)]
pub struct View {
    status: mining::Status,
    configured: bool,
    threads: usize,
    sweet: Option<mining::Sweet>,
    pages: large_pages::State,
    seconds: u64,
    settings_error: bool,
    report_error: bool,
    power_warning: Option<&'static str>,
    last_reward: Option<Reward>,
}

#[derive(Serialize)]
struct Reward {
    time: u64,
    amount: String,
}

// Protect the gap between requesting Start and the worker publishing status.
// Polls and settings reads should never override an idle close preference.
static STARTING: AtomicUsize = AtomicUsize::new(0);
struct Starting;
impl Drop for Starting {
    fn drop(&mut self) {
        STARTING.fetch_sub(1, Ordering::Release);
    }
}

pub fn active() -> bool {
    STARTING.load(Ordering::Acquire) != 0 || mining::status().running
}

pub fn head_file(dir: &Path) -> PathBuf {
    dir.join("mining.head")
}

fn valid_threads(threads: usize) -> Result<()> {
    if (1..=miner::cores()).contains(&threads) {
        Ok(())
    } else {
        Err("invalid")
    }
}

fn start(
    app: &AppHandle,
    generation: Option<u64>,
    dir: &Path,
    old: &Path,
    owner: Option<&str>,
    threads: usize,
    settings: &Settings,
) -> Result<()> {
    valid_threads(threads)?;
    let profile = Profile::open(old, owner)?;
    let cache = head_file(dir);
    let client = profile.mining_client(&cache);
    if let Some(generation) = generation {
        check_session(app.clone(), generation)?;
    }
    settings.save(dir)?;
    if let Some(generation) = generation {
        check_session(app.clone(), generation)?;
    }
    mining::start_with_activity(
        profile.address,
        threads,
        move || {
            client.follow();
            let head = client.head();
            if !client
                .info()
                .iter()
                .flatten()
                .any(|info| info.network == head.network)
            {
                return Err("offline".into());
            }
            let _ = head.save_if_newer(&cache);
            Ok(client)
        },
        dir.to_owned(),
        power::Mining::begin,
    );
    rigs::watch(app.clone());
    Ok(())
}

fn run(app: &AppHandle, generation: u64, owner: &str, action: Action) -> Result<View> {
    check_session(app.clone(), generation)?;
    let mut since = COMMAND.try_lock().map_err(|_| "busy")?;
    // Stop remains available if the profile or saved settings disappeared.
    if matches!(action, Action::Stop) {
        mining::stop();
        *since = None;
    }
    if matches!(action, Action::Cancel) {
        mining::cancel_benchmark();
    }
    let dir = app.path().app_data_dir().map_err(|_| "settings")?;
    let old = app
        .path()
        .data_dir()
        .map_err(|_| "profile")?
        .join(crate::profile::FOLDER);
    let saved = Settings::load(&dir, &old);
    let unreadable = saved.is_err();
    let mut settings = saved.unwrap_or_default();
    let before = mining::status();
    let benchmarking = matches!(action, Action::Benchmark { .. });
    match action {
        Action::Status | Action::Stop | Action::Cancel => {}
        _ if before.bench.is_some() => return Err("busy"),
        Action::Set { threads } => {
            valid_threads(threads)?;
            settings.mining_threads = Some(threads);
            settings.save(&dir)?;
            if before.running && !mining::set_threads(threads) {
                return Err("changed");
            }
        }
        Action::Start { threads }
        | Action::Benchmark {
            threads,
            start: true,
        } => {
            if before.running {
                return Err("changed");
            }
            valid_threads(threads)?;
            settings.mining_threads = Some(threads);
            start(app, Some(generation), &dir, &old, Some(owner), threads, &settings)?;
            *since = Some(Instant::now());
        }
        Action::Benchmark {
            start: false,
            threads,
        } => {
            valid_threads(threads)?;
            if !before.running || before.threads != threads {
                return Err("changed");
            }
        }
        Action::Pages => {
            let pages = large_pages::state(settings.large_pages_granted);
            if !pages.supported || pages.ready || pages.sign_out {
                return Err("unavailable");
            }
            large_pages::set_up().map_err(|_| "pages")?;
            settings.large_pages_granted = true;
            settings.save(&dir)?;
        }
        Action::Restart => {
            if !before.running
                || before.address.as_deref() != Some(owner)
                || !large_pages::state(settings.large_pages_granted).ready
            {
                return Err("changed");
            }
            mining::stop();
            start(
                app,
                Some(generation),
                &dir,
                &old,
                Some(owner),
                before.threads,
                &settings,
            )?;
            *since = Some(Instant::now());
        }
    }
    if benchmarking {
        let back = settings.threads();
        let mut result = Settings { ..settings };
        if !mining::benchmark(back, move |sweet| {
            result.mining_sweet = Some(sweet);
            result.mining_threads = Some(sweet.threads);
            if result.save(&dir).is_err() {
                SAVE_FAILED.store(true, Ordering::Relaxed);
            }
        }) {
            return Err("benchmark");
        }
    }
    let status = mining::status();
    // The selected account normally supplies fresher rewards through read_profile.
    // After a switch only use the previous payout address's recorded reward.
    let last_reward = status
        .address
        .as_ref()
        .filter(|address| status.running && *address != owner)
        .and_then(|address| {
            activity::list(&old, address)
                .into_iter()
                .find(|entry| entry.kind == Some(activity::Kind::Mining))
        })
        .map(|entry| Reward {
            time: entry.time,
            amount: money::show(entry.amount.into()),
        });
    let view = View {
        last_reward,
        configured: settings.mining_threads.is_some() || settings.mining_sweet.is_some(),
        threads: settings.threads(),
        sweet: settings.mining_sweet.filter(|s| {
            s.cores == status.cores
                && valid_threads(s.threads).is_ok()
                && s.tries_per_second.is_finite()
                && s.tries_per_second > 0.0
        }),
        pages: large_pages::state(settings.large_pages_granted),
        seconds: since
            .filter(|_| status.running)
            .map_or(0, |t| t.elapsed().as_secs()),
        settings_error: unreadable || SAVE_FAILED.load(Ordering::Relaxed),
        report_error: status.running && rigs::report_failed(),
        power_warning: power::warning().filter(|_| status.running),
        status,
    };
    check_session(app.clone(), generation)?;
    Ok(view)
}

#[tauri::command]
pub async fn miner(app: AppHandle, generation: u64, owner: String, action: Action) -> Result<View> {
    let starting = matches!(
        action,
        Action::Start { .. } | Action::Restart | Action::Benchmark { start: true, .. }
    )
    .then(|| {
        STARTING.fetch_add(1, Ordering::Relaxed);
        Starting
    });
    tauri::async_runtime::spawn_blocking(move || {
        let _starting = starting;
        run(&app, generation, &owner, action)
    })
    .await
    .map_err(|_| "unavailable")?
}

// An update restarts the app. Wallet 1.x notes "mining was running" in the
// shared settings.json just before it installs one, and starts it again once,
// on the same threads. Use the same file and key, so 1.x and 2.x hand over to
// each other, and a rollback still finds the flag.
const RESUME: &str = "resume_mining";

fn shared(app: &AppHandle) -> Result<PathBuf> {
    Ok(crate::device::root(app)?.join("settings.json"))
}

/// Notes that mining is running, just before an update installs.
pub fn remember_for_update(app: &AppHandle) {
    let status = mining::status();
    if !status.running {
        return;
    }
    let threads = status.threads.max(1);
    if let Ok(path) = shared(app) {
        let _ = crate::device::patch(&path, |settings| {
            settings[RESUME] = serde_json::json!(threads);
            Ok(())
        });
    }
}

/// An update that didn't install: nothing to start again.
pub fn forget_resume(app: &AppHandle) {
    take_resume(app);
}

fn take_resume(app: &AppHandle) -> Option<usize> {
    let path = shared(app).ok()?;
    // Never create or rewrite the shared file when there is nothing to take.
    let text = fs::read_to_string(&path).ok()?;
    if !text.contains(RESUME) {
        return None;
    }
    let mut found = None;
    crate::device::patch(&path, |settings| {
        found = settings
            .as_object_mut()
            .and_then(|object| object.remove(RESUME))
            .and_then(|threads| threads.as_u64())
            .map(|threads| threads as usize);
        Ok(())
    })
    .ok()?;
    found
}

/// Starts mining again at launch if an update stopped it, once, with no
/// unlock: mining only needs the public payout account.
pub fn resume(app: &AppHandle) {
    let Some(threads) = take_resume(app) else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Ok(dir) = app.path().app_data_dir() else {
            return;
        };
        let Ok(old) = crate::device::root(&app) else {
            return;
        };
        let Ok(mut since) = COMMAND.try_lock() else {
            return;
        };
        if mining::status().running {
            return;
        }
        let threads = threads.clamp(1, miner::cores());
        let settings = Settings::load(&dir, &old).unwrap_or_default();
        STARTING.fetch_add(1, Ordering::Relaxed);
        let _starting = Starting;
        if start(&app, None, &dir, &old, None, threads, &settings).is_ok() {
            *since = Some(Instant::now());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_counts_and_unexpected_commands_are_refused() {
        assert!(valid_threads(0).is_err());
        assert!(valid_threads(miner::cores() + 1).is_err());
        assert!(valid_threads(1).is_ok());
        assert!(
            serde_json::from_str::<Action>(r#"{"kind":"start","threads":2,"path":"/tmp"}"#)
                .is_err()
        );
        assert!(serde_json::from_str::<Action>(r#"{"kind":"resume"}"#).is_err());
    }

    #[test]
    fn connection_failure_does_not_leave_a_phantom_miner() {
        let account = "01".repeat(32).parse().unwrap();
        mining::start(account, 1, || Err("offline".into()), PathBuf::new());
        // Join the failed connection thread. It cannot reach the mining loop.
        mining::stop();
        let result = mining::status();
        assert!(!result.running);
        assert_eq!(result.problem.as_deref(), Some("offline"));
        assert!(!mining::set_threads(1));
        assert!(!mining::benchmark(1, |_| unreachable!()));
    }

    #[test]
    fn tuning_is_inherited_but_saved_separately() {
        let dir = std::env::temp_dir().join(format!("orien-v2-miner-{}", std::process::id()));
        let old = dir.join("old");
        let new = dir.join("new");
        fs::create_dir_all(&old).unwrap();
        let legacy = r#"{"mining_percent":100,"resume_mining":14,"unrelated":true}"#;
        fs::write(old.join("settings.json"), legacy).unwrap();
        let mut settings = Settings::load(&new, &old).unwrap();
        assert_eq!(settings.threads(), miner::cores());
        settings.mining_threads = Some(1);
        settings.save(&new).unwrap();
        assert_eq!(Settings::load(&new, &old).unwrap().threads(), 1);
        assert_eq!(
            fs::read_to_string(old.join("settings.json")).unwrap(),
            legacy
        );
        assert!(
            !fs::read_to_string(new.join("mining.json"))
                .unwrap()
                .contains("resume")
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
