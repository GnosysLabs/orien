//! Local notifications for ORN, mining and staking contain no amounts. Message
//! notifications name who wrote and show the text, as 1.x did. The first
//! observation after starting or changing accounts is a baseline.
use crate::{
    Result,
    device::{self, Prefs},
    messages::Network,
    profile::Profile,
};
use orien_ledger::Income;
use orien_net::history::MAX_ENTRIES;
use serde_json::Value;
use std::{collections::{HashMap, HashSet}, sync::Mutex, time::Duration};
use tauri::AppHandle;

#[cfg(desktop)]
mod stops;

static OWNER: Mutex<Option<String>> = Mutex::new(None);
pub fn select(owner: String) {
    *OWNER.lock().unwrap_or_else(|e| e.into_inner()) = Some(owner);
}

#[cfg(target_os = "macos")]
pub fn permission() -> Result<()> {
    use objc2_user_notifications::{UNAuthorizationOptions, UNUserNotificationCenter};
    if objc2_foundation::NSBundle::mainBundle()
        .bundleIdentifier()
        .is_none()
    {
        return Err("permission");
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let done = block2::RcBlock::new(
        move |granted: objc2::runtime::Bool, _: *mut objc2_foundation::NSError| {
            let _ = tx.send(granted.as_bool());
        },
    );
    UNUserNotificationCenter::currentNotificationCenter()
        .requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
            &done,
        );
    match rx.recv_timeout(Duration::from_secs(90)) {
        Ok(true) => Ok(()),
        _ => Err("permission"),
    }
}

#[cfg(target_os = "macos")]
fn notify_system(_app: &AppHandle, title: &str, body: &str) {
    use objc2_foundation::{NSBundle, NSString};
    use objc2_user_notifications::{
        UNMutableNotificationContent, UNNotificationRequest, UNNotificationSound,
        UNUserNotificationCenter,
    };
    if NSBundle::mainBundle().bundleIdentifier().is_none() {
        return;
    }
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(title));
    content.setBody(&NSString::from_str(body));
    content.setSound(Some(&UNNotificationSound::defaultSound()));
    let id = NSString::from_str(&format!("orien-{}", getrandom::u64().unwrap_or_default()));
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&id, &content, None);
    UNUserNotificationCenter::currentNotificationCenter()
        .addNotificationRequest_withCompletionHandler(&request, None);
}

#[cfg(not(target_os = "macos"))]
pub fn permission() -> Result<()> {
    Err("permission")
}
#[cfg(target_os = "linux")]
fn notify_system(_app: &AppHandle, title: &str, body: &str) {
    // The desktop's own notifications (freedesktop), as 1.x on Linux.
    let (title, body) = (title.to_string(), body.to_string());
    std::thread::spawn(move || {
        let Ok(bus) = zbus::blocking::Connection::session() else { return };
        let hints: std::collections::HashMap<&str, zbus::zvariant::Value> = std::collections::HashMap::new();
        let _ = bus.call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &("Orien Wallet", 0u32, "network.orien.wallet", title.as_str(), body.as_str(), Vec::<&str>::new(), hints, -1i32),
        );
    });
}
#[cfg(windows)]
fn notify_system(app: &AppHandle, title: &str, body: &str) {
    use tauri_plugin_notification::NotificationExt;
    let _ = app.notification().builder().title(title).body(body).show();
}
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn notify_system(_: &AppHandle, _: &str, _: &str) {}

/// Shows one system notification. Macs ask for permission once a run, off
/// this thread (the system's question can wait on the person); answered
/// already, the system doesn't ask again.
fn notify_as(app: &AppHandle, title: &str, body: &str) {
    #[cfg(target_os = "macos")]
    if !ASKED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        let (app, title, body) = (app.clone(), title.to_string(), body.to_string());
        std::thread::spawn(move || {
            let _ = permission();
            notify_system(&app, &title, &body);
        });
        return;
    }
    notify_system(app, title, body);
}

fn notify(app: &AppHandle, body: &str) {
    notify_as(app, "Orien Wallet", body);
}

/// The number on the Dock or taskbar icon: exchange orders that need the
/// person plus unread direct and group messages, as 1.x showed.
#[cfg(mobile)]
pub fn badge(_app: &AppHandle, _count: usize) {}
#[cfg(mobile)]
fn badge_messages(_app: &AppHandle, _count: usize) {}

#[cfg(desktop)]
static ORDERS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(desktop)]
static UNREAD: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// How many exchange orders need the person.
#[cfg(desktop)]
pub fn badge(app: &AppHandle, count: usize) {
    use std::sync::atomic::Ordering::Relaxed;
    let before = ORDERS.swap(count, Relaxed) + UNREAD.load(Relaxed);
    show_badge(app, before);
}

#[cfg(desktop)]
fn badge_messages(app: &AppHandle, count: usize) {
    use std::sync::atomic::Ordering::Relaxed;
    let before = ORDERS.load(Relaxed) + UNREAD.swap(count, Relaxed);
    show_badge(app, before);
}

#[cfg(desktop)]
fn show_badge(app: &AppHandle, before: usize) {
    use std::sync::atomic::Ordering::Relaxed;
    use tauri::Manager;
    let count = ORDERS.load(Relaxed) + UNREAD.load(Relaxed);
    if count == before {
        return;
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_badge_count((count > 0).then_some(count as i64));
        // Windows has no number on the taskbar button: it flashes instead
        // when something new needs the person, and stops once nothing does.
        if cfg!(windows) {
            if count > before {
                let _ = window.request_user_attention(Some(tauri::UserAttentionType::Informational));
            } else if count == 0 && before > 0 {
                let _ = window.request_user_attention(None);
            }
        }
    }
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
static ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Tells the person something about their exchange orders, as 1.x did:
/// the system's notification (on Macs its own notification centre), and the
/// Dock or taskbar icon asks for attention, which shows even where
/// notifications are off.
pub fn tell(app: &AppHandle, body: &str) {
    tell_as(app, body, "orien-exchange-alert");
}

/// `tell`, naming the window's event, which decides the page a click opens
/// (TradeAlert.svelte).
fn tell_as(app: &AppHandle, body: &str, event: &str) {
    use tauri::Manager;
    if let Some(window) = app.get_webview_window("main") {
        #[cfg(desktop)]
        let _ = window.request_user_attention(Some(tauri::UserAttentionType::Informational));
        #[cfg(mobile)]
        let _ = window;
        // A Mac shows no notification of the app in front, so the window says
        // it itself (TradeAlert.svelte). Windows and Linux show theirs anyway.
        if cfg!(target_os = "macos")
            && watching(app)
            && let Ok(text) = serde_json::to_string(body)
            && window.eval(format!("window.dispatchEvent(new CustomEvent('{event}',{{detail:{text}}}))")).is_ok()
        {
            return;
        }
    }
    notify(app, body);
}

#[derive(Default)]
struct Watch {
    social: Option<(u64, u64)>,
    /// The newest message already told about, per direct chat (false) and group (true).
    heard: HashMap<(bool, u64), u64>,
    owner: String,
    epoch: Option<u64>,
    payments: HashSet<(u64, String)>,
    rewards: HashSet<u64>,
    /// The epochs that paid staking rewards.
    staked: HashSet<u64>,
}

impl Watch {
    fn network(&mut self, app: &AppHandle, prefs: Prefs) -> Result<()> {
        let network = Network::new(app)?;
        if !network.signed_in() {
            self.social = None;
            self.heard.clear();
            badge_messages(app, 0);
            return Ok(());
        }
        let me = network.get("me")?;
        let id = me["account"]["id"].as_u64().ok_or("unavailable")?;
        let unread = me["unread"].as_u64().unwrap_or_default();
        let groups = me["group_unread"].as_u64().unwrap_or_default();
        let notices = me["notices"].as_u64().unwrap_or_default();
        badge_messages(app, unread.saturating_add(groups) as usize);
        let saved = device::prefs(app)?;
        let (old, community) = match self.social.replace((id, notices)) {
            Some((old, community)) if old == id => (true, community),
            _ => (false, 0),
        };
        if !old {
            self.heard.clear();
        }
        if prefs.community && saved.community && old && notices > community {
            notify(app, "New activity in Community.");
        }
        if !prefs.messages {
            self.heard.clear();
            return Ok(());
        }
        // The first look only learns what is already there. After that each
        // chat with something new says who wrote and what, once.
        let mut fresh = Vec::new();
        let mut seen = |key: (bool, u64), last: &Value, from: String, body: String| {
            let Some(last_id) = last["id"].as_u64() else { return };
            if self.heard.insert(key, last_id).is_some_and(|before| before >= last_id) || !old {
                return;
            }
            fresh.push((from, body));
        };
        if unread > 0 || !old {
            for c in network.get("conversations")?["conversations"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|c| c["unread"] == true)
            {
                let last = &c["last"];
                let what = match last["kind"].as_str() {
                    Some("request") => format!("asks you to pay {} ORN", orn(&last["amount"])),
                    Some("paid") => format!("says they paid {} ORN", orn(&last["amount"])),
                    Some("envelope") => "sent you a red envelope".to_string(),
                    Some("gif") => "sent you a GIF".to_string(),
                    Some("photo") => "sent you a photo".to_string(),
                    _ => last["body"].as_str().unwrap_or_default().to_string(),
                };
                seen((false, c["id"].as_u64().unwrap_or_default()), last,
                    c["with_name"].as_str().unwrap_or("Orien Wallet").to_string(), what);
            }
        }
        if groups > 0 || !old {
            // A group chat may be off for this account (not-found): not an error.
            if let Ok(list) = network.get("groups") {
                for g in list["groups"].as_array().into_iter().flatten().filter(|g| g["unread"] == true) {
                    let last = &g["last"];
                    let who = last["author"]["name"].as_str();
                    let what = match last["kind"].as_str() {
                        Some("gif") => "sent a GIF",
                        Some("photo") => "sent a photo",
                        _ => last["body"].as_str().unwrap_or_default(),
                    };
                    let body = match who {
                        Some(who) => format!("{who}: {what}"),
                        None => what.to_string(),
                    };
                    seen((true, g["id"].as_u64().unwrap_or_default()), last,
                        g["name"].as_str().unwrap_or("Group chat").to_string(), body);
                }
            }
        }
        // Looking at the app already shows what is new.
        if saved.messages && !watching(app) {
            for (from, body) in fresh {
                notify_as(app, &from, &clip(&body));
            }
        }
        Ok(())
    }

    fn history(&mut self, app: &AppHandle, prefs: Prefs) -> Result<()> {
        if !(prefs.received || prefs.mining || prefs.staking) {
            self.epoch = None;
            return Ok(());
        }
        let selected = || {
            OWNER
                .lock()
                .map_err(|_| "profile")?
                .clone()
                .ok_or("missing")
        };
        let owner = selected()?;
        let profile = Profile::open(&device::root(app)?, Some(&owner))?;
        let client = profile.client();
        let baseline = self.owner != owner || self.epoch.is_none();
        let mut from = if baseline {
            client.epoch()
        } else {
            self.epoch.unwrap_or_default()
        }
        .saturating_sub(1);
        let mut payments = HashSet::new();
        let mut rewards = HashSet::new();
        let mut staked = HashSet::new();
        // Complete pages only. Epoch and order remain stable when a payment
        // gains a timestamp at checkpoint close.
        for _ in 0..32 {
            let page = client
                .activity(&profile.address, from, MAX_ENTRIES)
                .ok_or("unavailable")?;
            if page.epoch < from || (!baseline && Some(page.epoch) < self.epoch) {
                return Err("unavailable");
            }
            if baseline && page.epoch > from + 2 {
                from = page.epoch - 1;
                continue;
            }
            for item in page.entries {
                match item.income {
                    Income::Mining => {
                        rewards.insert(item.epoch);
                    }
                    Income::Fees => {
                        staked.insert(item.epoch);
                    }
                    Income::Payment | Income::Claim => {
                        if let Some((sender, seq)) = item.order {
                            payments.insert((item.epoch, format!("{sender}/{seq}")));
                        }
                    }
                    _ => (),
                }
            }
            if let Some(next) = page.next {
                if next <= from {
                    return Err("unavailable");
                }
                from = next;
                continue;
            }
            if selected()? != owner {
                return Err("changed");
            }
            let saved = device::prefs(app)?;
            if !baseline {
                if prefs.received && saved.received && !payments.is_subset(&self.payments) {
                    notify(app, "You received ORN.");
                }
                if prefs.mining && saved.mining && !rewards.is_subset(&self.rewards) {
                    notify(app, "You earned a mining reward.");
                }
                if prefs.staking && saved.staking && !staked.is_subset(&self.staked) {
                    notify(app, "You earned a staking reward.");
                }
            } else {
                self.payments.clear();
                self.rewards.clear();
                self.staked.clear();
            }
            self.owner = owner;
            self.epoch = Some(page.epoch);
            self.payments.extend(payments);
            self.rewards.extend(rewards);
            self.staked.extend(staked);
            self.payments
                .retain(|(epoch, _)| *epoch >= page.epoch.saturating_sub(1));
            self.rewards
                .retain(|epoch| *epoch >= page.epoch.saturating_sub(1));
            self.staked
                .retain(|epoch| *epoch >= page.epoch.saturating_sub(1));
            return Ok(());
        }
        Err("unavailable")
    }
}

/// Whether the person is looking at the wallet right now.
pub(crate) fn watching(app: &AppHandle) -> bool {
    use tauri::Manager;
    #[cfg(desktop)]
    return app.get_webview_window("main").is_some_and(|w| {
        w.is_focused().unwrap_or(false) && w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false)
    });
    #[cfg(mobile)]
    return {
        let _ = app;
        true
    };
}

fn orn(amount: &Value) -> String {
    amount.as_u64().map_or_else(|| amount.to_string(), |a| a.to_string())
}

/// One line of a message, short enough for a notification.
fn clip(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() > 120 {
        format!("{}…", text.chars().take(117).collect::<String>())
    } else {
        text
    }
}

pub fn start(app: AppHandle) {
    #[cfg(desktop)]
    stops::start(app.clone());
    std::thread::spawn(move || {
        let mut watch = Watch::default();
        let mut tick = 0u32;
        loop {
            if let Ok(options) = device::prefs(&app) {
                // Messages and the count on the icon every 10 seconds, the
                // heavier payment history every 30.
                let _ = watch.network(&app, options);
                if tick % 3 == 0 {
                    let _ = watch.history(&app, options);
                }
            }
            tick = tick.wrapping_add(1);
            std::thread::sleep(Duration::from_secs(10));
        }
    });
}
