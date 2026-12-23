//! Telling the founder what needs their attention: the Discord bot posts
//! each alert in its private #network-alerts channel.
//!
//! A trouble is said once when it starts, again now and then while it lasts
//! (hourly unless said otherwise), and once more when it's over. An event,
//! such as a new report, is said once.
//!
//! The watcher looks every five minutes at the validators, checkpoints, the
//! server's disk and the email service, and hourly at the OpenRouter
//! credit, whose being low is said once a day. Short blips are let pass: a validator must miss twice in a row
//! before it's said.
//!
//! A validator down or behind is said once when it starts and once when
//! it's over, never again in between, and only for the validators that
//! matter: the launch seats, and those other people have staked behind.
//! One that holds only its operator's own stake is its operator's business,
//! however long it stays down.
//!
//! A payout that is stuck is said once ever, and once more when it is paid.
//! Unlike the rest, that is kept in the database, so a restart says nothing
//! again, and an alert the bot couldn't take waits until it can.

use crate::store::Store;
use orien_ledger::{AccountId, Member};
use rusqlite::{OptionalExtension, params};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often the same trouble is said again while it lasts, by default.
const AGAIN: Duration = Duration::from_secs(3600);
const HOUR: Duration = Duration::from_secs(3600);
const DAY: Duration = Duration::from_secs(86_400);

/// Below this many signing keys left, a validator needs new keys soon. The
/// dashboard warns at the same number.
const FEW_KEYS: u32 = 5000;
/// Below this many dollars of OpenRouter credit, it's time to top up.
const LOW_CREDIT: f64 = 10.0;
/// Below this share of the disk free, or this many bytes, the server is
/// running out of room.
const LOW_DISK_SHARE: f64 = 0.10;
const LOW_DISK_BYTES: u64 = 5_000_000_000;
/// A share of Resend's daily or monthly limit that is worth a warning.
const NEAR_LIMIT: f64 = 0.8;

#[derive(Default)]
pub struct Alerts {
    /// The bot's inbox, such as http://127.0.0.1:7301/alert; none to only
    /// write alerts to the log.
    url: Option<String>,
    /// Each trouble going on, and when it was last said.
    troubles: Mutex<HashMap<String, Instant>>,
    /// Each kind failing without a success since, and since when.
    failing: Mutex<HashMap<String, Instant>>,
}

impl Alerts {
    pub fn to(url: Option<String>) -> Alerts {
        Alerts { url, troubles: Mutex::new(HashMap::new()), failing: Mutex::new(HashMap::new()) }
    }

    /// `kind` is in trouble: says `text` now if it's new, or if it was last
    /// said an hour ago.
    pub fn trouble(&self, kind: &str, text: String) {
        self.trouble_every(kind, text, AGAIN);
    }

    /// As `trouble`, but never said again while it lasts: once now, and
    /// once more by `fine` when it's over.
    pub fn trouble_once(&self, kind: &str, text: String) {
        self.trouble_every(kind, text, Duration::MAX);
    }

    /// As `trouble`, said again only after `again`.
    pub fn trouble_every(&self, kind: &str, text: String, again: Duration) {
        let mut troubles = self.troubles.lock().unwrap();
        let now = Instant::now();
        let due = troubles.get(kind).is_none_or(|said| now.duration_since(*said) >= again);
        if due {
            troubles.insert(kind.to_string(), now);
            drop(troubles);
            self.say(format!("🔴 {text}"));
        }
    }

    /// As `trouble`, but only once `kind` has failed for `grace` with no
    /// success in between, so a passing blip says nothing.
    pub fn trouble_after(&self, kind: &str, text: String, grace: Duration) {
        let now = Instant::now();
        let since = *self.failing.lock().unwrap().entry(kind.to_string()).or_insert(now);
        if now.duration_since(since) >= grace {
            self.trouble(kind, text);
        }
    }

    /// Whether `kind` has failed with no success since.
    pub fn failing(&self, kind: &str) -> bool {
        self.failing.lock().unwrap().contains_key(kind)
    }

    /// `kind` works: says `text` if it was in trouble.
    pub fn fine(&self, kind: &str, text: &str) {
        self.failing.lock().unwrap().remove(kind);
        if self.troubles.lock().unwrap().remove(kind).is_some() {
            self.say(format!("🟢 {text}"));
        }
    }

    /// Something happened that's worth knowing, once.
    pub fn event(&self, text: String) {
        self.say(text);
    }

    /// A problem report from Orien Wallet, for the bot's private
    /// #app-reports channel. Its words are never written to the log.
    pub fn app_report(&self, id: i64, text: String) {
        eprintln!("problem report {id} from Orien Wallet");
        self.post_to("report", format!("problem report {id}"), text);
    }

    /// A mini app submitted for review, or reported: to the founder, where
    /// problem reports go.
    pub fn app_submission(&self, text: String) {
        self.post_to("report", "a mini app".into(), text);
    }

    /// A newly shared theme, for the bot's private #new-themes channel.
    pub fn theme(&self, text: String) {
        self.post_to("theme", "a new theme".into(), text);
    }

    /// Hands `text` to the bot's inbox at `/path`, in the background.
    fn post_to(&self, path: &str, what: String, text: String) {
        let id = what;
        let Some(url) = self.url.as_ref().map(|url| format!("{}/{path}", url.trim_end_matches("/alert"))) else { return };
        std::thread::spawn(move || {
            let sent = ureq::post(&url)
                .config()
                .http_status_as_error(false)
                .timeout_global(Some(Duration::from_secs(20)))
                .build()
                .send_json(serde_json::json!({ "text": text }));
            match sent {
                Ok(response) if response.status().is_success() => {}
                Ok(response) => eprintln!("the bot did not post {id} ({})", response.status()),
                Err(error) => eprintln!("cannot reach the bot for {id}: {error}"),
            }
        });
    }

    /// Whether `kind` is in trouble now.
    pub fn in_trouble(&self, kind: &str) -> bool {
        self.troubles.lock().unwrap().contains_key(kind)
    }

    fn say(&self, text: String) {
        eprintln!("alert: {text}");
        let Some(url) = self.url.clone() else { return };
        // In the background: an alert never holds anything up.
        std::thread::spawn(move || {
            let sent = ureq::post(&url)
                .config()
                .http_status_as_error(false)
                .timeout_global(Some(Duration::from_secs(20)))
                .build()
                .send_json(serde_json::json!({ "text": text }));
            match sent {
                Ok(response) if response.status().is_success() => {}
                Ok(mut response) => {
                    let detail = response.body_mut().read_to_string().unwrap_or_default();
                    eprintln!("the bot did not post the alert ({}): {detail}", response.status());
                }
                Err(error) => eprintln!("cannot reach the bot for alerts: {error}"),
            }
        });
    }
}

/// Looks every five minutes at what can go wrong, and says so.
/// `openrouter_key` is for reading the credit left.
pub fn watch(app: Arc<crate::api::App>, openrouter_key: Option<String>) {
    if let Some(url) = app.alerts().url.clone() {
        let app = app.clone();
        std::thread::spawn(move || loop {
            let (mut more, mut failed) = (false, false);
            for (what, delivered) in [("referral", deliver_referral_alert(&app, &url)), ("payout", deliver_payout_alert(&app, &url))] {
                match delivered {
                    Ok(sent) => more |= sent,
                    Err(error) => {
                        eprintln!("could not deliver {what} alert, retrying: {error:#}");
                        failed = true;
                    }
                }
            }
            if failed {
                std::thread::sleep(Duration::from_secs(30));
            } else if !more {
                std::thread::sleep(Duration::from_secs(5));
            }
        });
    }
    tokio::spawn(async move {
        let mut every = tokio::time::interval(Duration::from_secs(300));
        let mut misses: HashMap<String, u32> = HashMap::new();
        let mut last_credit: Option<Instant> = None;
        loop {
            every.tick().await;
            let credit_due = last_credit.is_none_or(|at| at.elapsed() >= HOUR);
            if credit_due {
                last_credit = Some(Instant::now());
            }
            let (app2, key, held) = (app.clone(), openrouter_key.clone(), std::mem::take(&mut misses));
            misses = tokio::task::spawn_blocking(move || {
                let mut misses = held;
                look_at_network(&app2, &mut misses);
                look_at_disk(app2.alerts());
                look_at_email(&app2);
                if credit_due && let Some(key) = &key {
                    look_at_credit(app2.alerts(), key);
                }
                misses
            })
            .await
            .unwrap_or_default();
        }
    });
}

/// The queue is written in the referral transaction. Release the database lock
/// before contacting Discord, and acknowledge only after the bot confirms delivery.
fn deliver_referral_alert(app: &crate::api::App, url: &str) -> anyhow::Result<bool> {
    let pending = app.store().next_referral_alert()?;
    let Some(alert) = pending else { return Ok(false) };
    deliver(url, &alert.message(), &alert.nonce())?;
    app.store().referral_alert_sent(&alert)?;
    Ok(true)
}

/// As `deliver_referral_alert`, for the next payout alert.
fn deliver_payout_alert(app: &crate::api::App, url: &str) -> anyhow::Result<bool> {
    let pending = app.store().next_payout_alert()?;
    let Some((id, text)) = pending else { return Ok(false) };
    deliver(url, &text, &format!("payout-{id}"))?;
    app.store().payout_alert_sent(id)?;
    Ok(true)
}

/// Posts one alert and waits for the bot to confirm it. Discord drops a
/// repeat of the same `nonce`, so trying again soon is safe.
fn deliver(url: &str, text: &str, nonce: &str) -> anyhow::Result<()> {
    let response = ureq::post(url)
        .config()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .send_json(serde_json::json!({ "text": text, "nonce": nonce }))?;
    anyhow::ensure!(response.status().is_success(), "bot returned {}", response.status());
    Ok(())
}

impl Store {
    pub(crate) fn create_payout_alert_table(&self) -> anyhow::Result<()> {
        // One row per payout for being stuck, and one for being paid after
        // that. Rows stay for good: they are what keeps it to one alert.
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS payout_alerts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                payout TEXT NOT NULL,
                paid INTEGER NOT NULL,
                text TEXT NOT NULL,
                at INTEGER NOT NULL,
                sent INTEGER,
                UNIQUE (payout, paid)
             );",
        )?;
        Ok(())
    }

    /// Queues the alert that `payout` is stuck, unless it ever was before.
    pub(crate) fn payout_stuck(&self, payout: &str, text: &str) -> anyhow::Result<()> {
        self.queue_payout_alert(payout, false, &format!("🔴 {text}"))
    }

    /// Queues the alert that `payout` is paid, if it was said to be stuck.
    pub(crate) fn payout_unstuck(&self, payout: &str, text: &str) -> anyhow::Result<()> {
        if !self.payout_said_stuck(payout)? {
            return Ok(());
        }
        self.queue_payout_alert(payout, true, &format!("🟢 {text}"))
    }

    pub(crate) fn payout_said_stuck(&self, payout: &str) -> anyhow::Result<bool> {
        Ok(self.db.query_row("SELECT EXISTS (SELECT 1 FROM payout_alerts WHERE payout = ?1 AND paid = 0)", [payout], |r| r.get(0))?)
    }

    fn queue_payout_alert(&self, payout: &str, paid: bool, text: &str) -> anyhow::Result<()> {
        let new = self.db.execute(
            "INSERT INTO payout_alerts (payout, paid, text, at) VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO NOTHING",
            params![payout, paid, text, now() as i64],
        )?;
        if new > 0 {
            eprintln!("alert: {text}");
        }
        Ok(())
    }

    /// The oldest payout alert the bot hasn't taken yet: its id and words.
    pub(crate) fn next_payout_alert(&self) -> anyhow::Result<Option<(i64, String)>> {
        Ok(self
            .db
            .query_row("SELECT id, text FROM payout_alerts WHERE sent IS NULL ORDER BY id LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?)
    }

    pub(crate) fn payout_alert_sent(&self, id: i64) -> anyhow::Result<()> {
        self.db.execute("UPDATE payout_alerts SET sent = ?2 WHERE id = ?1", params![id, now() as i64])?;
        Ok(())
    }
}

/// Counts a bad look at `kind`, or clears it; gives whether it has now been
/// bad `times` looks in a row.
fn missed(misses: &mut HashMap<String, u32>, kind: &str, bad: bool, times: u32) -> bool {
    if bad {
        let count = misses.entry(kind.to_string()).or_default();
        *count += 1;
        *count >= times
    } else {
        misses.remove(kind);
        false
    }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A time of day in UTC, as 13:05 UTC.
fn clock(at: u64) -> String {
    format!("{:02}:{:02} UTC", (at % 86_400) / 3600, (at % 3600) / 60)
}

fn look_at_network(app: &crate::api::App, misses: &mut HashMap<String, u32>) {
    let alerts = app.alerts();
    let status = match app.payments().status() {
        Ok(status) => status,
        Err(error) => {
            if missed(misses, "network", true, 2) {
                alerts.trouble("network", format!("The Market server can't reach any validator.\nReason: {error:#}"));
            }
            return;
        }
    };
    missed(misses, "network", false, 2);
    alerts.fine("network", "The Market server reaches the validators again.");

    let members = app.payments().members();
    let backed = app.payments().operators().map(|listed| {
        listed.operators.iter().filter(|operator| operator.backers > 0).map(|operator| operator.account).collect()
    });
    for v in &status.validators {
        let name = if v.name.is_empty() { v.endpoint.clone() } else { v.name.clone() };
        // Counted for every validator, said only for those that matter. A
        // recovery is said for any, but only follows a trouble that was.
        let watched = matters(&v.endpoint, &members, backed.as_ref()) == Some(true);
        let down = format!("down {}", v.endpoint);
        if missed(misses, &down, !v.up, 2) {
            if watched {
                alerts.trouble_once(&down, format!("{name} isn't answering (for 10 minutes or more)."));
            }
        } else if v.up {
            alerts.fine(&down, &format!("{name} is answering again."));
        }
        let behind = format!("behind {}", v.endpoint);
        if missed(misses, &behind, v.up && v.epoch < status.epoch, 3) {
            if watched {
                alerts.trouble_once(
                    &behind,
                    format!("{name} is behind: at checkpoint {}, the network at {}.", v.epoch, status.epoch),
                );
            }
        } else if v.up && v.epoch >= status.epoch {
            alerts.fine(&behind, &format!("{name} has caught up."));
        }
        if v.up && v.keys_total > 0 {
            let left = v.keys_total.saturating_sub(v.keys_used);
            let keys = format!("keys {}", v.endpoint);
            if left < FEW_KEYS {
                alerts.trouble_every(
                    &keys,
                    format!("{name} has {left} signing keys left of {}. It needs new keys before they run out.", v.keys_total),
                    DAY,
                );
            } else {
                alerts.fine(&keys, &format!("{name} has signing keys to spare again ({left} left)."));
            }
        }
    }

    // A checkpoint should close at the end of each epoch; half an hour late
    // is a stalled network.
    let due = status.epoch_started + status.epoch_seconds;
    let late = now().saturating_sub(due);
    if status.epoch_seconds > 0 && late > 1800 {
        alerts.trouble(
            "checkpoints",
            format!(
                "No checkpoint has closed for {} minutes: checkpoint {} was due at {}.",
                now().saturating_sub(status.epoch_started) / 60,
                status.epoch,
                clock(due)
            ),
        );
    } else {
        alerts.fine("checkpoints", "Checkpoints are closing again.");
    }
}

/// Whether the validator reached at `endpoint` is worth an alert: a launch
/// seat, or one that other people have coins behind (`backed`, the
/// operators with backers), whose stakers earn nothing while it's out. None
/// when that can't be told this look.
fn matters(endpoint: &str, members: &[Member], backed: Option<&HashSet<AccountId>>) -> Option<bool> {
    let member = members.iter().find(|member| member.address == endpoint)?;
    match member.account {
        None => Some(true),
        Some(account) => backed.map(|backed| backed.contains(&account)),
    }
}

/// Free and total bytes of the server's disk, where df can say.
fn disk() -> Option<(u64, u64)> {
    let out = std::process::Command::new("df").args(["-B1", "--output=size,avail", "/"]).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let numbers: Vec<u64> = text.lines().nth(1)?.split_whitespace().filter_map(|n| n.parse().ok()).collect();
    Some((*numbers.get(1)?, *numbers.first()?))
}

fn look_at_disk(alerts: &Alerts) {
    let Some((free, total)) = disk() else { return };
    if total == 0 {
        return;
    }
    let gb = |bytes: u64| bytes as f64 / 1e9;
    if (free as f64) < total as f64 * LOW_DISK_SHARE || free < LOW_DISK_BYTES {
        alerts.trouble_every(
            "disk",
            format!("The server's disk is nearly full: {:.1} GB free of {:.0} GB.", gb(free), gb(total)),
            Duration::from_secs(6 * 3600),
        );
    } else {
        alerts.fine("disk", &format!("The server's disk has room again: {:.1} GB free.", gb(free)));
    }
}

fn look_at_email(app: &crate::api::App) {
    let alerts = app.alerts();
    if let Some(usage) = app.mailer().cloudflare_usage() {
        if let Some(problem) = usage.problem {
            alerts.trouble("cloudflare email", format!("{problem}. Sign-in codes may be affected."));
        } else {
            alerts.fine("cloudflare email", "Cloudflare is accepting emails again.");
        }
        return;
    }
    let Some(usage) = app.mailer().resend_usage() else { return };
    if usage.at == 0 && usage.refused.is_none() {
        return;
    }
    let midnight = now() / 86_400 * 86_400;
    let today = if usage.at >= midnight { usage.daily.unwrap_or(0) } else { 0 };
    let (daily, monthly) = (crate::mail::DAILY_LIMIT, crate::mail::MONTHLY_LIMIT);
    let refused_today = usage.refused.as_ref().is_some_and(|r| r.why.starts_with("daily") && r.at >= midnight);
    if refused_today || today as f64 >= daily as f64 * NEAR_LIMIT {
        let text = if refused_today {
            format!("Resend's daily limit is used up ({daily} emails): sign-in codes can't be sent until midnight UTC.")
        } else {
            format!("Emails today: {today} of Resend's {daily}. At {daily}, sign-in codes stop until midnight UTC.")
        };
        alerts.trouble_every("email today", text, Duration::from_secs(4 * 3600));
    } else {
        alerts.fine("email today", "Emails are back under Resend's daily limit.");
    }
    let month = usage.monthly.unwrap_or(0);
    let refused_month = usage.refused.as_ref().is_some_and(|r| r.why.starts_with("monthly") && r.at >= usage.at);
    if refused_month || month as f64 >= monthly as f64 * NEAR_LIMIT {
        let text = if refused_month {
            format!("Resend's monthly limit is used up ({monthly} emails): no emails, sign-in codes included, can be sent until it resets or the plan is upgraded.")
        } else {
            format!("Emails this month: {month} of Resend's {monthly}. At {monthly}, sign-in codes stop until the month resets.")
        };
        alerts.trouble_every("email month", text, DAY);
    } else {
        alerts.fine("email month", "Emails are back under Resend's monthly limit.");
    }
}

/// The OpenRouter account's credit left, in dollars.
fn credit(key: &str) -> anyhow::Result<f64> {
    let mut response = ureq::get("https://openrouter.ai/api/v1/credits")
        .header("Authorization", &format!("Bearer {key}"))
        .config()
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .call()?;
    let answer: serde_json::Value = serde_json::from_str(&response.body_mut().read_to_string()?)?;
    let total = answer["data"]["total_credits"].as_f64().ok_or_else(|| anyhow::anyhow!("no total_credits"))?;
    let used = answer["data"]["total_usage"].as_f64().ok_or_else(|| anyhow::anyhow!("no total_usage"))?;
    Ok(total - used)
}

fn look_at_credit(alerts: &Alerts, key: &str) {
    match credit(key) {
        Ok(left) if left < LOW_CREDIT => alerts.trouble_every(
            "credit",
            format!(
                "OpenRouter credit is low: ${left:.2} left. Content checks and the Discord bot stop when it runs out. Top up at https://openrouter.ai/settings/credits"
            ),
            DAY,
        ),
        Ok(left) => alerts.fine("credit", &format!("OpenRouter credit is topped up: ${left:.2} left.")),
        Err(error) => eprintln!("cannot read the OpenRouter credit: {error:#}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trouble_is_said_once_until_it_is_over_then_once_more() {
        let alerts = Alerts::to(None);
        assert!(!alerts.in_trouble("screening"));
        alerts.fine("screening", "fine");
        assert!(!alerts.in_trouble("screening"), "nothing to say when nothing was wrong");
        alerts.trouble("screening", "down".into());
        let first = alerts.troubles.lock().unwrap()["screening"];
        alerts.trouble("screening", "down".into());
        assert_eq!(alerts.troubles.lock().unwrap()["screening"], first, "not said again within the hour");
        alerts.fine("screening", "back");
        assert!(!alerts.in_trouble("screening"));
    }

    #[test]
    fn a_validator_trouble_is_said_once_however_long_it_lasts() {
        let alerts = Alerts::to(None);
        alerts.trouble_once("behind v", "behind".into());
        assert!(alerts.in_trouble("behind v"));
        // As if it was said two days ago: still not said again.
        let long_ago = Instant::now().checked_sub(2 * DAY).unwrap();
        alerts.troubles.lock().unwrap().insert("behind v".into(), long_ago);
        alerts.trouble_once("behind v", "behind".into());
        assert_eq!(alerts.troubles.lock().unwrap()["behind v"], long_ago, "never repeated while it lasts");
        alerts.fine("behind v", "caught up");
        assert!(!alerts.in_trouble("behind v"));
        alerts.trouble_once("behind v", "behind".into());
        assert_ne!(alerts.troubles.lock().unwrap()["behind v"], long_ago, "said again once it starts again");
    }

    #[test]
    fn a_stuck_payout_is_said_once_ever_also_across_restarts() {
        let file = std::env::temp_dir().join(format!("payout-alerts-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let store = Store::open(&file).unwrap();
        store.payout_unstuck("envelope payout 1", "paid").unwrap();
        assert!(store.next_payout_alert().unwrap().is_none(), "nothing to say when nothing was stuck");
        store.payout_stuck("envelope payout 1", "stuck").unwrap();
        // Not taken by the bot yet: still waiting after a restart.
        drop(store);
        let store = Store::open(&file).unwrap();
        let (id, text) = store.next_payout_alert().unwrap().unwrap();
        assert_eq!(text, "🔴 stuck");
        store.payout_alert_sent(id).unwrap();
        // Said: never again, however often it's found stuck or restarted.
        drop(store);
        let store = Store::open(&file).unwrap();
        store.payout_stuck("envelope payout 1", "stuck").unwrap();
        assert!(store.next_payout_alert().unwrap().is_none());
        // Another payout is said on its own.
        store.payout_stuck("envelope payout 2", "also stuck").unwrap();
        let (id, text) = store.next_payout_alert().unwrap().unwrap();
        assert_eq!(text, "🔴 also stuck");
        store.payout_alert_sent(id).unwrap();
        // Paid in the end: said once too.
        store.payout_unstuck("envelope payout 1", "paid").unwrap();
        store.payout_unstuck("envelope payout 1", "paid").unwrap();
        let (id, text) = store.next_payout_alert().unwrap().unwrap();
        assert_eq!(text, "🟢 paid");
        store.payout_alert_sent(id).unwrap();
        assert!(store.next_payout_alert().unwrap().is_none());
        drop(store);
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn only_launch_seats_and_backed_validators_matter() {
        let member = |address: &str, account: Option<AccountId>| Member {
            root: Default::default(),
            height: 0,
            stake: 10_000,
            address: address.into(),
            account,
            seat: account.is_none().then_some(0),
        };
        let (backed_one, alone) = (orien_crypto::Hash32([1; 32]), orien_crypto::Hash32([2; 32]));
        let members = [member("seat:7101", None), member("hive:7100", Some(backed_one)), member("old:7101", Some(alone))];
        let backed: HashSet<AccountId> = [backed_one].into();
        assert_eq!(matters("seat:7101", &members, Some(&backed)), Some(true), "a launch seat");
        assert_eq!(matters("seat:7101", &members, None), Some(true), "a launch seat, backers unknown");
        assert_eq!(matters("hive:7100", &members, Some(&backed)), Some(true), "others are staked behind it");
        assert_eq!(matters("old:7101", &members, Some(&backed)), Some(false), "only its operator's own stake");
        assert_eq!(matters("old:7101", &members, None), None, "backers unknown");
        assert_eq!(matters("gone:7100", &members, Some(&backed)), None, "not a validator this epoch");
    }

    #[test]
    fn a_failure_is_said_only_after_its_grace() {
        let alerts = Alerts::to(None);
        alerts.trouble_after("screening", "down".into(), Duration::from_secs(600));
        assert!(alerts.failing("screening") && !alerts.in_trouble("screening"), "a first failure is held back");
        alerts.fine("screening", "back");
        assert!(!alerts.failing("screening"), "a success starts the count again");
        alerts.trouble_after("screening", "down".into(), Duration::ZERO);
        assert!(alerts.in_trouble("screening"), "said once the grace is over");
    }

    #[test]
    fn a_blip_is_let_pass() {
        let mut misses = HashMap::new();
        assert!(!missed(&mut misses, "down a", true, 2), "one miss is a blip");
        assert!(missed(&mut misses, "down a", true, 2), "two in a row are trouble");
        assert!(!missed(&mut misses, "down a", false, 2));
        assert!(!missed(&mut misses, "down a", true, 2), "counting starts again");
    }

    #[test]
    fn times_read_as_utc_clock() {
        assert_eq!(clock(13 * 3600 + 5 * 60 + 86_400 * 3), "13:05 UTC");
    }
}
