//! Local notifications contain no amounts, names or message bodies. The
//! first observation after starting or changing accounts is a baseline.
use crate::{
    Result,
    device::{self, Prefs},
    messages::Network,
    profile::Profile,
};
use orien_ledger::Income;
use orien_net::history::MAX_ENTRIES;
use std::{collections::HashSet, sync::Mutex, time::Duration};
use tauri::AppHandle;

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
fn notify(body: &str) {
    use objc2_foundation::{NSBundle, NSString};
    use objc2_user_notifications::{
        UNMutableNotificationContent, UNNotificationRequest, UNNotificationSound,
        UNUserNotificationCenter,
    };
    if NSBundle::mainBundle().bundleIdentifier().is_none() {
        return;
    }
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str("Orien Wallet"));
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
fn notify(body: &str) {
    // The desktop's own notifications (freedesktop), as 1.x on Linux.
    let body = body.to_string();
    std::thread::spawn(move || {
        let Ok(bus) = zbus::blocking::Connection::session() else { return };
        let hints: std::collections::HashMap<&str, zbus::zvariant::Value> = std::collections::HashMap::new();
        let _ = bus.call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &("Orien Wallet", 0u32, "network.orien.wallet", "Orien Wallet", body.as_str(), Vec::<&str>::new(), hints, -1i32),
        );
    });
}
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn notify(_: &str) {}

/// The app icon's badge: how many exchange orders need the person (none: no badge).
#[cfg(mobile)]
pub fn badge(_app: &AppHandle, _count: usize) {}

#[cfg(desktop)]
pub fn badge(app: &AppHandle, count: usize) {
    use tauri::Manager;
    static LAST: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let before = LAST.swap(count, std::sync::atomic::Ordering::Relaxed);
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

static ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Tells the person something about their exchange orders, as 1.x did:
/// the system's notification (on Macs its own notification centre), and the
/// Dock or taskbar icon asks for attention, which shows even where
/// notifications are off.
pub fn tell(app: &AppHandle, body: &str) {
    use tauri::Manager;
    if let Some(window) = app.get_webview_window("main") {
        #[cfg(desktop)]
        let _ = window.request_user_attention(Some(tauri::UserAttentionType::Informational));
        #[cfg(mobile)]
        let _ = window;
    }
    #[cfg(target_os = "macos")]
    {
        // Asked once a run, off this thread (the system's question can wait
        // on the person); answered already, the system doesn't ask again.
        if !ASKED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            let body = body.to_string();
            std::thread::spawn(move || {
                let _ = permission();
                notify(&body);
            });
        } else {
            notify(body);
        }
    }
    #[cfg(windows)]
    {
        use tauri_plugin_notification::NotificationExt;
        let _ = ASKED.swap(true, std::sync::atomic::Ordering::Relaxed);
        let _ = app.notification().builder().title("Orien Wallet").body(body).show();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = ASKED.swap(true, std::sync::atomic::Ordering::Relaxed);
        notify(body);
    }
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    let _ = (body, &ASKED);
}

#[derive(Default)]
struct Watch {
    social: Option<(u64, u64, u64)>,
    owner: String,
    epoch: Option<u64>,
    payments: HashSet<(u64, String)>,
    rewards: HashSet<u64>,
}

impl Watch {
    fn network(&mut self, app: &AppHandle, prefs: Prefs) -> Result<()> {
        if !(prefs.messages || prefs.community) {
            self.social = None;
            return Ok(());
        }
        let network = Network::new(app)?;
        if !network.signed_in() {
            self.social = None;
            return Ok(());
        }
        let me = network.get("me")?;
        let id = me["account"]["id"].as_u64().ok_or("unavailable")?;
        let unread = me["unread"]
            .as_u64()
            .unwrap_or_default()
            .saturating_add(me["group_unread"].as_u64().unwrap_or_default());
        let notices = me["notices"].as_u64().unwrap_or_default();
        let saved = device::prefs(app)?;
        if let Some((old, messages, community)) = self.social.replace((id, unread, notices))
            && old == id
        {
            if prefs.messages && saved.messages && unread > messages {
                notify("You have new messages.");
            }
            if prefs.community && saved.community && notices > community {
                notify("New activity in Community.");
            }
        }
        Ok(())
    }

    fn history(&mut self, app: &AppHandle, prefs: Prefs) -> Result<()> {
        if !(prefs.received || prefs.mining) {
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
                    notify("You received ORN.");
                }
                if prefs.mining && saved.mining && !rewards.is_subset(&self.rewards) {
                    notify("You earned a mining reward.");
                }
            } else {
                self.payments.clear();
                self.rewards.clear();
            }
            self.owner = owner;
            self.epoch = Some(page.epoch);
            self.payments.extend(payments);
            self.rewards.extend(rewards);
            self.payments
                .retain(|(epoch, _)| *epoch >= page.epoch.saturating_sub(1));
            self.rewards
                .retain(|epoch| *epoch >= page.epoch.saturating_sub(1));
            return Ok(());
        }
        Err("unavailable")
    }
}

pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let mut watch = Watch::default();
        loop {
            if let Ok(options) = device::prefs(&app) {
                let _ = watch.network(&app, options);
                let _ = watch.history(&app, options);
            }
            std::thread::sleep(Duration::from_secs(30));
        }
    });
}
