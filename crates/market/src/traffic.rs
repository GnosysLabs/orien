//! The website's own traffic counts, for the dashboard, in the manner of
//! Plausible: no cookies, nothing personal kept, no one else involved.
//!
//! Each page sends a small ping (POST /api/market/t). A visitor is a hash of
//! their address and browser with a random salt that lasts one day (UTC), so
//! nobody can be followed from one day to the next and no address is kept.
//! When a day ends its salt and hashes are dropped; only the counts remain,
//! one file a day in the traffic folder beside the database.

use crate::admin::date;
use crate::store::now;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Most different pages, sources or downloads one day keeps; the rest are "other".
const MOST_KEYS: usize = 500;
/// Pings one address may send in a minute; more are dropped.
const PINGS_PER_MINUTE: u32 = 120;
/// A wallet heard from this recently counts as open: it checks for an update
/// as it opens and then once an hour (every five minutes from 1.9.42 until
/// the hourly check came back), so the window is an hour plus a little slack.
const LIVE_WALLET: u64 = 65 * 60;
/// Most wallets kept for `wallets_now`, so made-up checks can't grow it.
const MOST_LIVE_WALLETS: usize = 100_000;
/// A visitor seen this recently is "active now".
const ACTIVE: u64 = 5 * 60;

/// One day's counts. `salt` and `seen` exist only while the day is open.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Day {
    pub date: String,
    pub pageviews: u64,
    pub visitors: u64,
    pub downloads: u64,
    pub paths: BTreeMap<String, u64>,
    pub referrers: BTreeMap<String, u64>,
    pub countries: BTreeMap<String, u64>,
    pub devices: BTreeMap<String, u64>,
    pub files: BTreeMap<String, u64>,
    /// Times play was pressed on a video on the site, by video.
    #[serde(default)]
    pub plays: BTreeMap<String, u64>,
    /// Visits that came through an ad or campaign link (`?from=NAME`), by name.
    #[serde(default)]
    pub campaigns: BTreeMap<String, Campaign>,
    /// Where visitors came from, by source ("X", "Google", "A-ADS",
    /// "Direct", a site's name…): what they did, and where they landed.
    /// Recorded from 29 November 2026 on.
    #[serde(default)]
    pub sources: BTreeMap<String, Source>,
    /// Visitor hash and campaign, for counting each visitor once a campaign.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    campaign_seen: Option<std::collections::HashSet<String>>,
    /// Visitor hash and their source today, so their later pages and
    /// downloads count for it too. Dropped with the salt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    visitor_source: Option<HashMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    salt: Option<String>,
    /// Visitor hash, and when it was last seen (seconds since 1970).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seen: Option<HashMap<String, u64>>,
}

impl Day {
    fn open(date: String) -> Day {
        let mut salt = [0u8; 16];
        getrandom::fill(&mut salt).expect("the system makes random numbers");
        Day { date, salt: Some(hex::encode(salt)), seen: Some(HashMap::new()), ..Day::default() }
    }

    /// The counts alone, as kept once the day is over.
    fn closed(&self) -> Day {
        Day { salt: None, seen: None, campaign_seen: None, visitor_source: None, ..self.clone() }
    }
}

/// One source's day: its visitors, their pages and downloads, and the
/// pages they first landed on.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
pub struct Source {
    pub visitors: u64,
    pub pageviews: u64,
    pub downloads: u64,
    pub landings: BTreeMap<String, u64>,
}

/// Most sources one day keeps, and landing pages per source.
const MOST_SOURCES: usize = 80;
const MOST_LANDINGS: usize = 40;

/// The source a visit came from, by name: an ad or campaign link first
/// (`?from=` or `?ref=`), then the referring site, grouped where several
/// addresses are one place (x.com and t.co are X), else the site's name.
pub fn classify(referrer_host: &str, campaign: Option<&str>) -> String {
    if let Some(name) = campaign {
        return match name {
            "x" | "twitter" => "X".into(),
            "aads" | "a-ads" => "A-ADS".into(),
            "discord" => "Discord".into(),
            "bitcointalk" | "btctalk" => "Bitcointalk".into(),
            "reddit" => "Reddit".into(),
            "telegram" => "Telegram".into(),
            "youtube" => "YouTube".into(),
            other => format!("Link: {other}"),
        };
    }
    let host = referrer_host.trim_start_matches("www.");
    let is = |domain: &str| host == domain || host.ends_with(&format!(".{domain}"));
    if host.is_empty() || host == "Direct" {
        "Direct".into()
    } else if is("x.com") || is("t.co") || is("twitter.com") {
        "X".into()
    } else if host.starts_with("google.") || host.contains(".google.") || is("googleusercontent.com") {
        "Google".into()
    } else if is("bing.com") {
        "Bing".into()
    } else if is("duckduckgo.com") {
        "DuckDuckGo".into()
    } else if is("a-ads.com") {
        "A-ADS".into()
    } else if is("bitcointalk.org") {
        "Bitcointalk".into()
    } else if is("discord.com") || is("discordapp.com") || is("discord.gg") {
        "Discord".into()
    } else if is("reddit.com") {
        "Reddit".into()
    } else if is("t.me") || is("telegram.org") {
        "Telegram".into()
    } else if is("youtube.com") || is("youtu.be") {
        "YouTube".into()
    } else if is("github.com") {
        "GitHub".into()
    } else if is("orien.network") {
        "Orien (explorer and apps)".into()
    } else {
        host.to_string()
    }
}

/// One campaign's day: who came through its link, and what they did.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
pub struct Campaign {
    pub visitors: u64,
    pub pageviews: u64,
    pub downloads: u64,
}

/// A campaign's name as a link gives it: letters, digits, - and _ only,
/// lower case, at most 24 characters; anything else is no campaign.
fn campaign_name(raw: &str) -> Option<String> {
    let name = raw.trim().to_ascii_lowercase();
    (!name.is_empty() && name.len() <= 24 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).then_some(name)
}

/// What a page sent, and who sent it, as the request says.
pub struct Ping {
    /// "view", "download" or "play".
    pub kind: String,
    /// The page, or the file downloaded.
    pub path: String,
    pub referrer: String,
    pub address: String,
    pub browser: String,
    pub country: Option<String>,
    pub host: String,
    /// The campaign link this visit came through, if any.
    pub campaign: Option<String>,
}

struct Inner {
    day: Day,
    dirty: bool,
    saved: Instant,
    /// Pings per address this minute.
    pings: HashMap<String, u32>,
    minute: Instant,
    /// Wallet hash: its version, system, and when it last checked in.
    /// Memory only; the hash's salt is new each time the server starts.
    wallets: HashMap<String, (String, &'static str, u64)>,
    wallet_salt: String,
}

/// Wallets open right now, by version and by system.
#[derive(Default, Serialize)]
pub struct WalletsNow {
    pub total: usize,
    pub versions: BTreeMap<String, usize>,
    pub systems: BTreeMap<String, usize>,
}

pub struct Traffic {
    /// Where the days are kept; none keeps them in memory only (tests).
    dir: Option<PathBuf>,
    inner: Mutex<Inner>,
}

#[derive(Serialize)]
pub struct Stats {
    pub active_now: usize,
    /// The last days, oldest first, today last.
    pub days: Vec<Day>,
}

fn today() -> String {
    date(now() / 86_400)
}

fn bump(counts: &mut BTreeMap<String, u64>, key: &str) {
    let key = if !counts.contains_key(key) && counts.len() >= MOST_KEYS { "other" } else { key };
    *counts.entry(key.to_string()).or_default() += 1;
}

/// Link previews, crawlers and scripts, which are not people.
fn is_bot(browser: &str) -> bool {
    let b = browser.to_ascii_lowercase();
    browser.is_empty()
        || [
            "bot", "crawl", "spider", "slurp", "headless", "preview", "facebookexternalhit", "embedly", "monitor", "curl", "wget",
            "python", "axios", "node-fetch", "go-http",
        ]
        .iter()
        .any(|word| b.contains(word))
}

fn device(browser: &str) -> &'static str {
    let b = browser.to_ascii_lowercase();
    if b.contains("ipad") || b.contains("tablet") {
        "Tablet"
    } else if b.contains("mobi") || b.contains("android") || b.contains("iphone") {
        "Phone"
    } else {
        "Computer"
    }
}

/// Where a visitor came from: another site's name, or "Direct".
fn source(referrer: &str, host: &str) -> String {
    let bare = |h: &str| h.trim_start_matches("www.").to_ascii_lowercase();
    match url::Url::parse(referrer).ok().and_then(|u| u.host_str().map(bare)) {
        Some(from) if from != bare(host) => from,
        _ => "Direct".into(),
    }
}

impl Traffic {
    /// Counts kept in `dir`, picking up today's if the server restarted.
    pub fn open(dir: PathBuf) -> Traffic {
        let _ = std::fs::create_dir_all(&dir);
        let mut traffic = Traffic::in_memory();
        let date = today();
        if let Some(day) = read(&dir, &date).filter(|day| day.salt.is_some()) {
            traffic.inner.get_mut().unwrap().day = day;
        }
        traffic.dir = Some(dir);
        traffic
    }

    pub fn in_memory() -> Traffic {
        Traffic {
            dir: None,
            inner: Mutex::new(Inner {
                day: Day::open(today()),
                dirty: false,
                saved: Instant::now(),
                pings: HashMap::new(),
                minute: Instant::now(),
                wallets: HashMap::new(),
                wallet_salt: {
                    let mut salt = [0u8; 16];
                    getrandom::fill(&mut salt).expect("the system makes random numbers");
                    hex::encode(salt)
                },
            }),
        }
    }

    /// Counts a ping from a page. Anything odd is dropped without a word.
    pub fn record(&self, ping: Ping) {
        if is_bot(&ping.browser) || !ping.path.starts_with('/') {
            return;
        }
        let mut inner = self.inner.lock().unwrap();
        if inner.minute.elapsed() > Duration::from_secs(60) {
            inner.pings.clear();
            inner.minute = Instant::now();
        }
        let pings = inner.pings.entry(ping.address.clone()).or_default();
        *pings += 1;
        if *pings > PINGS_PER_MINUTE {
            return;
        }
        self.roll(&mut inner);
        let day = &mut inner.day;
        let path: String = ping.path.split(['?', '#']).next().unwrap_or("/").chars().take(80).collect();
        let campaign = ping.campaign.as_deref().and_then(campaign_name);
        // Most campaigns one day keeps, so a flood of made-up names can't grow it.
        let campaign = campaign.filter(|name| day.campaigns.contains_key(name) || day.campaigns.len() < 50);
        match ping.kind.as_str() {
            "view" => {
                let visitor = blake3::hash(format!("{}|{}|{}", day.salt.as_deref().unwrap_or(""), ping.address, ping.browser).as_bytes())
                    .to_hex()[..20]
                    .to_string();
                if let Some(name) = &campaign {
                    let fresh = day.campaign_seen.get_or_insert_with(Default::default).insert(format!("{visitor}|{name}"));
                    let counts = day.campaigns.entry(name.clone()).or_default();
                    counts.pageviews += 1;
                    counts.visitors += u64::from(fresh);
                }
                let seen = day.seen.get_or_insert_with(HashMap::new);
                let first = seen.insert(visitor.clone(), now()).is_none();
                day.pageviews += 1;
                bump(&mut day.paths, &path);
                // The visitor's source: set on their first page today, kept
                // for the rest of their day.
                let sources = day.visitor_source.get_or_insert_with(HashMap::new);
                let new_source = !sources.contains_key(&visitor);
                let from = sources
                    .entry(visitor)
                    .or_insert_with(|| classify(&source(&ping.referrer, &ping.host), campaign.as_deref()))
                    .clone();
                if day.sources.contains_key(&from) || day.sources.len() < MOST_SOURCES {
                    let counts = day.sources.entry(from).or_default();
                    counts.pageviews += 1;
                    if new_source {
                        counts.visitors += 1;
                        if counts.landings.contains_key(&path) || counts.landings.len() < MOST_LANDINGS {
                            *counts.landings.entry(path.clone()).or_default() += 1;
                        }
                    }
                }
                if first {
                    day.visitors += 1;
                    bump(&mut day.referrers, &source(&ping.referrer, &ping.host));
                    let country = ping.country.filter(|c| c.len() == 2 && c != "XX").map(|c| c.to_ascii_uppercase());
                    bump(&mut day.countries, country.as_deref().unwrap_or("??"));
                    bump(&mut day.devices, device(&ping.browser));
                }
            }
            "download" => {
                day.downloads += 1;
                let visitor = blake3::hash(format!("{}|{}|{}", day.salt.as_deref().unwrap_or(""), ping.address, ping.browser).as_bytes())
                    .to_hex()[..20]
                    .to_string();
                let from = day
                    .visitor_source
                    .as_ref()
                    .and_then(|sources| sources.get(&visitor).cloned())
                    .unwrap_or_else(|| classify("", campaign.as_deref()));
                if day.sources.contains_key(&from) || day.sources.len() < MOST_SOURCES {
                    day.sources.entry(from).or_default().downloads += 1;
                }
                if let Some(name) = &campaign {
                    day.campaigns.entry(name.clone()).or_default().downloads += 1;
                }
                bump(&mut day.files, path.rsplit('/').next().unwrap_or(&path));
            }
            "play" => bump(&mut day.plays, path.rsplit('/').next().unwrap_or(&path)),
            _ => return,
        }
        inner.dirty = true;
        if inner.saved.elapsed() > Duration::from_secs(30) {
            self.save(&mut inner);
        }
    }

    /// Notes a wallet's update check: its `version` and system as the
    /// update address carries them (none from copies before 1.9.42). Only
    /// the last check of each wallet is kept, in memory, for `wallets_now`.
    pub fn record_wallet(&self, address: &str, version: Option<&str>, system: Option<&str>) {
        let version = match version {
            None | Some("") => "older".to_string(),
            Some(v) if v.len() <= 20 && v.split('.').count() == 3 && v.split('.').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) => v.to_string(),
            Some(_) => return,
        };
        let system = match system.unwrap_or("").to_ascii_lowercase().as_str() {
            "darwin" | "macos" | "mac" => "Mac",
            "windows" => "Windows",
            "linux" => "Linux",
            "" => "Unknown",
            _ => return,
        };
        let mut inner = self.inner.lock().unwrap();
        let wallet = blake3::hash(format!("{}|{}|{}", inner.wallet_salt, address, system).as_bytes()).to_hex()[..20].to_string();
        let now = now();
        inner.wallets.retain(|_, w| now - w.2 < LIVE_WALLET);
        if inner.wallets.len() < MOST_LIVE_WALLETS || inner.wallets.contains_key(&wallet) {
            inner.wallets.insert(wallet, (version, system, now));
        }
    }

    /// Wallets open lately (heard from in the last hour), by
    /// version and by system.
    pub fn wallets_now(&self) -> WalletsNow {
        let mut inner = self.inner.lock().unwrap();
        let now = now();
        inner.wallets.retain(|_, w| now - w.2 < LIVE_WALLET);
        let mut live = WalletsNow { total: inner.wallets.len(), ..WalletsNow::default() };
        for (version, system, _) in inner.wallets.values() {
            *live.versions.entry(version.clone()).or_default() += 1;
            *live.systems.entry(system.to_string()).or_default() += 1;
        }
        live
    }

    /// The last `days` days, today included, and who is here now.
    pub fn stats(&self, days: u64) -> Stats {
        let mut inner = self.inner.lock().unwrap();
        self.roll(&mut inner);
        self.save(&mut inner);
        let today = now() / 86_400;
        let list = (0..days)
            .rev()
            .map(|back| {
                let date = date(today - back);
                if date == inner.day.date {
                    inner.day.closed()
                } else {
                    self.dir.as_ref().and_then(|dir| read(dir, &date)).map(|d| d.closed()).unwrap_or(Day { date, ..Day::default() })
                }
            })
            .collect();
        let recent = now().saturating_sub(ACTIVE);
        let active_now = inner.day.seen.as_ref().map_or(0, |seen| seen.values().filter(|&&at| at >= recent).count());
        Stats { active_now, days: list }
    }

    /// A new day: the old one is kept as counts only, and a fresh one begins.
    fn roll(&self, inner: &mut Inner) {
        let date = today();
        if inner.day.date != date {
            if let Some(dir) = &self.dir {
                write(dir, &inner.day.closed());
            }
            inner.day = Day::open(date);
            inner.dirty = true;
        }
    }

    fn save(&self, inner: &mut Inner) {
        if let (Some(dir), true) = (&self.dir, inner.dirty) {
            write(dir, &inner.day);
        }
        inner.dirty = false;
        inner.saved = Instant::now();
    }
}

fn read(dir: &std::path::Path, date: &str) -> Option<Day> {
    serde_json::from_slice(&std::fs::read(dir.join(format!("{date}.json"))).ok()?).ok()
}

fn write(dir: &std::path::Path, day: &Day) {
    let file = dir.join(format!("{}.json", day.date));
    let temporary = file.with_extension("json.tmp");
    if let Ok(bytes) = serde_json::to_vec(day)
        && std::fs::write(&temporary, bytes).is_ok()
    {
        let _ = std::fs::rename(&temporary, &file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ping(kind: &str, path: &str, address: &str, browser: &str) -> Ping {
        Ping {
            kind: kind.into(),
            path: path.into(),
            referrer: "https://x.com/OrienNetwork".into(),
            address: address.into(),
            browser: browser.into(),
            country: Some("us".into()),
            host: "orien.network".into(),
            campaign: None,
        }
    }

    #[test]
    fn counts_each_campaign_s_visitors_views_and_downloads() {
        let traffic = Traffic::in_memory();
        let mac = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari/605";
        let from = |kind: &str, path: &str, address: &str, campaign: &str| Ping { campaign: Some(campaign.into()), ..ping(kind, path, address, mac) };
        traffic.record(from("view", "/mine/", "1.2.3.4", "AADS"));
        traffic.record(from("view", "/try/", "1.2.3.4", "aads"));
        traffic.record(from("download", "/wallet/Orien-Wallet.dmg", "1.2.3.4", "aads"));
        traffic.record(from("view", "/mine/", "5.6.7.8", "aads"));
        traffic.record(from("view", "/mine/", "5.6.7.8", "x"));
        traffic.record(from("view", "/", "9.9.9.9", "not ok!"));
        let day = traffic.stats(1).days.pop().unwrap();
        assert_eq!(day.campaigns["aads"], Campaign { visitors: 2, pageviews: 3, downloads: 1 });
        assert_eq!(day.campaigns["x"], Campaign { visitors: 1, pageviews: 1, downloads: 0 });
        assert_eq!(day.campaigns.len(), 2, "a name with other characters is no campaign");
        assert_eq!(day.visitors, 3);
        assert!(day.campaign_seen.is_none(), "no hashes leave the server");
    }

    #[test]
    fn counts_views_visitors_downloads_and_leaves_bots_out() {
        let traffic = Traffic::in_memory();
        let mac = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari/605";
        let phone = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0) Mobile Safari";
        traffic.record(ping("view", "/", "1.2.3.4", mac));
        traffic.record(ping("view", "/try/?x=1", "1.2.3.4", mac));
        traffic.record(ping("view", "/", "5.6.7.8", phone));
        traffic.record(ping("view", "/", "9.9.9.9", "Twitterbot/1.0"));
        traffic.record(ping("download", "/wallet/Orien-Wallet.dmg", "1.2.3.4", mac));
        traffic.record(ping("view", "not a path", "1.2.3.4", mac));
        let stats = traffic.stats(7);
        assert_eq!(stats.days.len(), 7);
        let day = stats.days.last().unwrap();
        assert_eq!((day.pageviews, day.visitors, day.downloads), (3, 2, 1));
        assert_eq!(day.paths["/"], 2);
        assert_eq!(day.paths["/try/"], 1);
        assert_eq!(day.referrers["x.com"], 2);
        assert_eq!(day.countries["US"], 2);
        assert_eq!((day.devices["Computer"], day.devices["Phone"]), (1, 1));
        assert_eq!(day.files["Orien-Wallet.dmg"], 1);
        traffic.record(ping("play", "/media/orien-introduction.mp4", "1.2.3.4", "Firefox"));
        traffic.record(ping("play", "/media/orien-introduction.mp4", "5.6.7.8", "Safari"));
        let day = traffic.stats(1).days.pop().unwrap();
        assert_eq!(day.plays["orien-introduction.mp4"], 2);
        assert_eq!(day.pageviews, 3, "a play is not a page view");
        assert_eq!(stats.active_now, 2);
        assert!(day.salt.is_none() && day.seen.is_none(), "no hashes leave the server");
    }

    #[test]
    fn a_flood_from_one_address_is_cut_off() {
        let traffic = Traffic::in_memory();
        for _ in 0..500 {
            traffic.record(ping("view", "/", "1.2.3.4", "Mozilla/5.0 Firefox"));
        }
        assert_eq!(traffic.stats(1).days[0].pageviews, u64::from(PINGS_PER_MINUTE));
    }

    #[test]
    fn days_are_kept_as_counts_in_their_folder() {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).unwrap();
        let dir = std::env::temp_dir().join(format!("orien-traffic-test-{}", hex::encode(random)));
        let traffic = Traffic::open(dir.clone());
        traffic.record(ping("view", "/", "1.2.3.4", "Mozilla/5.0 Firefox"));
        traffic.stats(1);
        let again = Traffic::open(dir.clone());
        assert_eq!(again.stats(1).days[0].pageviews, 1, "picked up after a restart");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn wallets_now_counts_each_open_wallet_once_by_its_latest_version() {
        let traffic = Traffic::in_memory();
        for _ in 0..3 {
            traffic.record_wallet("1.1.1.1", Some("1.9.42"), Some("darwin"));
        }
        traffic.record_wallet("1.1.1.1", Some("1.10.9"), Some("darwin"));
        traffic.record_wallet("2.2.2.2", Some("1.9.42"), Some("windows"));
        traffic.record_wallet("3.3.3.3", None, None);
        traffic.record_wallet("4.4.4.4", Some("1.9.42; rm -rf"), Some("linux"));
        traffic.record_wallet("4.4.4.4", Some("1.9.42"), Some("amiga"));
        let live = traffic.wallets_now();
        assert_eq!(live.total, 3);
        assert_eq!(live.versions.get("1.10.9"), Some(&1));
        assert_eq!(live.versions.get("1.9.42"), Some(&1));
        assert_eq!(live.versions.get("older"), Some(&1));
        assert_eq!(live.systems.get("Mac"), Some(&1));
        assert_eq!(live.systems.get("Windows"), Some(&1));
        assert_eq!(live.systems.get("Unknown"), Some(&1));
        traffic.inner.lock().unwrap().wallets.values_mut().for_each(|w| w.2 -= LIVE_WALLET);
        assert_eq!(traffic.wallets_now().total, 0);
    }

    #[test]
    fn each_visitor_counts_for_their_first_source_with_landing_page_and_downloads() {
        let traffic = Traffic::in_memory();
        let mac = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari/605";
        let visit = |path: &str, address: &str, referrer: &str, campaign: Option<&str>| Ping {
            referrer: referrer.into(),
            campaign: campaign.map(Into::into),
            ..ping("view", path, address, mac)
        };
        // From an X post: lands on /mine/, reads on, downloads.
        traffic.record(visit("/mine/", "1.1.1.1", "https://t.co/abc", None));
        traffic.record(visit("/try/", "1.1.1.1", "https://orien.network/mine/", None));
        traffic.record(Ping { referrer: String::new(), ..ping("download", "/wallet/Orien-Wallet.dmg", "1.1.1.1", mac) });
        // From an A-ADS ad with no ?from=, and one with it.
        traffic.record(visit("/mine/", "2.2.2.2", "https://click.a-ads.com/123", None));
        traffic.record(visit("/", "3.3.3.3", "", Some("aads")));
        // Typed in.
        traffic.record(visit("/", "4.4.4.4", "", None));
        let day = traffic.stats(1).days.pop().unwrap();
        let x = &day.sources["X"];
        assert_eq!((x.visitors, x.pageviews, x.downloads), (1, 2, 1));
        assert_eq!(x.landings, [("/mine/".to_string(), 1)].into());
        assert_eq!(day.sources["A-ADS"].visitors, 2);
        assert_eq!(day.sources["Direct"].visitors, 1);
        assert_eq!(classify("www.google.co.uk", None), "Google");
        assert_eq!(classify("bitcointalk.org", None), "Bitcointalk");
        assert_eq!(classify("", Some("x")), "X");
        assert_eq!(classify("example.com", Some("spring")), "Link: spring");
        assert_eq!(classify("news.example.com", None), "news.example.com");
    }
}
