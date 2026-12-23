//! How much anyone may use what is open to all, or costs something each
//! time: so many times in an hour or a day for one visitor or account, and
//! so many for everyone together. Counts live in memory only; a restart
//! starts them again.

use axum::http::HeaderMap;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;

pub(crate) const HOUR: Duration = Duration::from_secs(3600);
pub(crate) const DAY: Duration = Duration::from_secs(24 * 3600);

/// A count that starts again every `span`.
pub(crate) struct Quota {
    span: Duration,
    /// The most for one visitor or account, and for everyone together.
    each: u32,
    all: u32,
    used: Mutex<Used>,
}

#[derive(Default)]
struct Used {
    since: Option<Instant>,
    all: u32,
    by: HashMap<String, u32>,
}

impl Quota {
    pub(crate) fn new(span: Duration, each: u32, all: u32) -> Quota {
        Quota { span, each, all, used: Mutex::default() }
    }

    /// Whether `who` may once more, counting it if so.
    pub(crate) fn take(&self, who: &str) -> bool {
        let mut used = self.used.lock().unwrap_or_else(|p| p.into_inner());
        if used.since.is_none_or(|since| since.elapsed() >= self.span) {
            *used = Used { since: Some(Instant::now()), ..Used::default() };
        }
        if used.all >= self.all || used.by.get(who).copied().unwrap_or(0) >= self.each {
            return false;
        }
        used.all += 1;
        *used.by.entry(who.to_string()).or_default() += 1;
        true
    }
}

/// Who a request is from, for counting: its internet address, or for IPv6
/// the network it is on, since one connection has countless addresses there.
pub(crate) fn visitor(headers: &HeaderMap) -> String {
    let from = crate::push::sender(headers);
    match from.parse::<std::net::Ipv6Addr>() {
        Ok(address) if address.to_ipv4_mapped().is_none() => {
            let s = address.segments();
            format!("{:x}:{:x}:{:x}:{:x}::", s[0], s[1], s[2], s[3])
        }
        _ => from,
    }
}

/// The Market's quotas.
pub(crate) struct Quotas {
    /// Vaults started. A wallet starts one, once; many people can share an
    /// internet address.
    pub(crate) vaults: Quota,
    /// Pictures written beside vaults, at most 2 MB each. A theme's picture
    /// is written once for every wallet in the app.
    pub(crate) vault_pictures: Quota,
    /// Pictures one account uploads, whatever they are for.
    pictures_hour: Quota,
    pictures_day: Quota,
    /// What the Solana relay passes on. A wallet left open asks about three
    /// questions every ten seconds, some 26,000 a day, and only while the
    /// free services turn it away. Sending is counted apart, so reading
    /// can't use up what a swap needs to finish.
    pub(crate) solana_reads: Quota,
    pub(crate) solana_sends: Quota,
    /// Solana requests under way at once.
    pub(crate) solana_busy: Arc<Semaphore>,
    /// Mini app uploads under way at once: each is up to 100 MB in memory.
    pub(crate) app_uploads: Arc<Semaphore>,
}

impl Default for Quotas {
    fn default() -> Quotas {
        Quotas {
            vaults: Quota::new(DAY, 300, 20_000),
            vault_pictures: Quota::new(DAY, 300, 3_000),
            pictures_hour: Quota::new(HOUR, 100, u32::MAX),
            pictures_day: Quota::new(DAY, 400, u32::MAX),
            solana_reads: Quota::new(DAY, 50_000, 1_000_000),
            solana_sends: Quota::new(DAY, 2_000, 50_000),
            solana_busy: Arc::new(Semaphore::new(32)),
            app_uploads: Arc::new(Semaphore::new(2)),
        }
    }
}

impl Quotas {
    /// Counts one more picture `account` uploads, or says when to try again.
    pub(crate) fn picture(&self, account: i64) -> anyhow::Result<()> {
        let who = account.to_string();
        anyhow::ensure!(self.pictures_hour.take(&who), "that's a lot of pictures in one hour; try again in an hour");
        anyhow::ensure!(self.pictures_day.take(&who), "that's a lot of pictures in one day; try again tomorrow");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quota_counts_each_and_everyone_and_starts_again() {
        let quota = Quota::new(Duration::from_millis(200), 2, 3);
        assert!(quota.take("maya") && quota.take("maya"));
        assert!(!quota.take("maya"), "her own limit");
        assert!(quota.take("sam"));
        assert!(!quota.take("ana"), "everyone's limit");
        std::thread::sleep(Duration::from_millis(250));
        assert!(quota.take("maya"));
    }

    #[test]
    fn an_account_uploads_so_many_pictures_an_hour() {
        let quotas = Quotas::default();
        for _ in 0..100 {
            quotas.picture(1).unwrap();
        }
        assert!(quotas.picture(1).unwrap_err().to_string().contains("hour"));
        quotas.picture(2).unwrap();
    }

    #[test]
    fn ipv6_visitors_are_counted_by_their_network() {
        let from = |address: &str| {
            let mut headers = HeaderMap::new();
            headers.insert("cf-connecting-ip", address.parse().unwrap());
            visitor(&headers)
        };
        assert_eq!(from("2001:db8:1:2::5"), from("2001:db8:1:2:ffff::9"));
        assert_ne!(from("2001:db8:1:2::5"), from("2001:db8:1:3::5"));
        assert_eq!(from("203.0.113.9"), "203.0.113.9");
    }
}
