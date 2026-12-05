//! Mining on Android phones: it runs only while the phone charges (unless
//! the person turns that off) and pauses while the phone is hot, then
//! carries on by itself. A notification shows while mining is on, which
//! keeps Android from stopping it with the screen off.

use crate::mining;
use orien_ledger::AccountId;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

/// Mining the person turned on, running or paused.
struct Want {
    account: AccountId,
    threads: usize,
    genesis: PathBuf,
    on_battery: bool,
}

static WANT: Mutex<Option<Want>> = Mutex::new(None);
/// Why mining is paused, while it is.
static PAUSED: Mutex<Option<Pause>> = Mutex::new(None);
static WATCHING: std::sync::Once = std::sync::Once::new();

#[derive(Clone, Copy, PartialEq)]
enum Pause {
    Charger,
    Heat,
}

impl Pause {
    fn words(self) -> &'static str {
        match self {
            Pause::Charger => "Paused until the phone charges",
            Pause::Heat => "Paused while the phone cools down",
        }
    }
}

/// Pauses at this battery temperature, in tenths of a degree Celsius, and
/// carries on once it is back down to `COOL`.
const HOT: i32 = 420;
const COOL: i32 = 380;
/// Android's thermal status from which mining pauses: 2 is "moderate",
/// when the phone starts slowing itself down.
const THERMAL_HOT: i32 = 2;

fn lock<T>(m: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The person started mining: mine now if the phone allows, and keep
/// watching.
pub fn want(account: AccountId, threads: usize, genesis: PathBuf, on_battery: bool) {
    mining::stop();
    *lock(&PAUSED) = None;
    *lock(&WANT) = Some(Want { account, threads, genesis, on_battery });
    WATCHING.call_once(|| {
        std::thread::spawn(|| loop {
            std::thread::sleep(Duration::from_secs(10));
            check(false);
        });
    });
    check(true);
}

/// The person stopped mining.
pub fn unwant() {
    *lock(&WANT) = None;
    *lock(&PAUSED) = None;
    mining::stop();
    notice(None);
}

pub fn on_battery(on: bool) {
    if let Some(want) = lock(&WANT).as_mut() {
        want.on_battery = on;
    }
    check(false);
}

/// New thread count, kept for when mining starts again after a pause.
pub fn threads(threads: usize) {
    if let Some(want) = lock(&WANT).as_mut() {
        want.threads = threads.max(1);
    }
}

pub fn paused() -> Option<String> {
    lock(&WANT).as_ref()?;
    lock(&PAUSED).map(|p| p.words().to_string())
}

/// Pauses or carries on, as the charger and the phone's warmth say.
/// Mining that stopped on its own (no connection, say) starts again only
/// after a pause, or when `fresh`ly turned on, so its reason stays shown.
fn check(fresh: bool) {
    let want = lock(&WANT);
    let Some(want) = want.as_ref() else { return };
    let power = power();
    let before = *lock(&PAUSED);
    let hot = match power {
        Some(p) if before == Some(Pause::Heat) => p.battery > COOL || p.thermal >= THERMAL_HOT,
        Some(p) => p.battery >= HOT || p.thermal >= THERMAL_HOT,
        None => false,
    };
    let charging = power.is_none_or(|p| p.charging);
    let pause = if hot {
        Some(Pause::Heat)
    } else if !want.on_battery && !charging {
        Some(Pause::Charger)
    } else {
        None
    };
    *lock(&PAUSED) = pause;
    let running = mining::status().running;
    match pause {
        Some(_) if running => mining::stop(),
        None if !running && (fresh || before.is_some()) => {
            let file = want.genesis.clone();
            mining::start(want.account, want.threads, move || crate::connect(&file), want.genesis.clone());
        }
        _ => {}
    }
    notice(Some(pause.map_or("Mining ORN", Pause::words)));
}

#[derive(Clone, Copy)]
struct Power {
    charging: bool,
    /// Battery temperature, in tenths of a degree Celsius.
    battery: i32,
    thermal: i32,
}

/// The charger, the battery's temperature and the phone's thermal status,
/// from Power.kt.
fn power() -> Option<Power> {
    let text = crate::java::with("network.orien.wallet.Power", |env, class| {
        let value = env.call_static_method(class, "state", "()Ljava/lang/String;", &[])?.l()?;
        let text: String = env.get_string(&value.into())?.into();
        Ok(text)
    })
    .ok()?;
    let mut parts = text.split(',').map(|p| p.trim().parse::<i32>().ok());
    let (charging, battery, thermal) = (parts.next()??, parts.next()??, parts.next()??);
    Some(Power { charging: charging == 1, battery, thermal })
}

/// Shows the mining notification with `text`, keeping the phone awake
/// while it mines, or takes it away with None.
fn notice(text: Option<&str>) {
    let mining = mining::status().running;
    let _ = crate::java::with("network.orien.wallet.Mine", |env, class| {
        match text {
            Some(text) => {
                let text = env.new_string(text)?;
                env.call_static_method(class, "show", "(Ljava/lang/String;Z)V", &[(&text).into(), mining.into()])?;
            }
            None => {
                env.call_static_method(class, "hide", "()V", &[])?;
            }
        }
        Ok(())
    });
}
