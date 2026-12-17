//! Staking directory evidence only. No influence on consensus, fees or voting.
use orien_ledger::close::Share;
use orien_net::observation::Observation;
use orien_net::reach::Tally;
use orien_net::wire::Response;
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

// Shares are ordered by account and nonce. A cursor from the previous refresh
// skips new work that sorts before it. Always start over, using one source per
// attempt. The next refresh picks up insertions made during pagination.
pub fn tally(epoch: u64, mut page: impl FnMut(Option<Share>) -> Option<Response>) -> Option<Tally> {
    let mut after = None;
    let mut tally = Tally::default();
    // Nodes store at most 250k shares. Require an explicit end marker.
    for _ in 0..16 {
        let Response::Shares {
            epoch: theirs,
            shares,
        } = page(after)?
        else {
            return None;
        };
        if theirs != epoch || shares.len() > 20_000 {
            return None;
        }
        if shares.is_empty() {
            return Some(tally);
        }
        for s in shares {
            if after.is_some_and(|a| s <= a) {
                return None;
            }
            tally.add(&s.account, s.nonce);
            after = Some(s);
        }
    }
    None
}

#[derive(Clone, Copy, Default, Serialize, Debug)]
pub struct Access {
    pub tested: usize,
    pub answered: usize,
    pub current: usize,
    pub oldest: Option<u64>,
}

// Only local, trusted collector files. One slot per independent network.
// A missing, stale, wrong-chain or out-of-epoch observation casts no vote.
pub fn snapshots(network: &str, epoch: u64) -> Vec<Observation> {
    let Some(root) = std::env::var_os("ORIEN_PUBLIC_PROBES") else {
        return vec![];
    };
    let now = now();
    (1..=3)
        .filter_map(|n| {
            let path = std::path::Path::new(&root).join(format!("probe-{n}.json"));
            let meta = path.symlink_metadata().ok()?;
            if !meta.is_file() || meta.len() > 65536 {
                return None;
            }
            let sample: Observation = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
            valid(&sample, network, epoch, now).then_some(sample)
        })
        .collect()
}

fn valid(s: &Observation, network: &str, epoch: u64, now: u64) -> bool {
    // A disconnected observer says nothing about a particular validator.
    s.network == network
        && s.epoch == epoch
        && s.answers.values().any(|reply| *reply == Some(epoch))
        && now.checked_sub(s.observed_at).is_some_and(|age| age <= 120)
}

pub fn access(samples: &[Observation], address: &str) -> Access {
    let mut result = Access::default();
    for sample in samples {
        let Some(answer) = sample.answers.get(address) else {
            continue;
        };
        result.tested += 1;
        result.oldest = Some(result.oldest.unwrap_or(u64::MAX).min(sample.observed_at));
        if let Some(epoch) = answer {
            result.answered += 1;
            if *epoch == sample.epoch {
                result.current += 1;
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use orien_crypto::Hash32;
    use orien_net::reach::prefix;
    #[test]
    fn full_refresh_recounts_early_insertions_and_rejects_broken_pages() {
        let account = Hash32([7; 32]);
        let owner = Hash32([9; 32]);
        let first = Share {
            account,
            nonce: prefix(&[1]),
        };
        let later = Share {
            account,
            nonce: prefix(&[]),
        };
        assert!(first < later);
        let read = |rows: Vec<Share>| {
            tally(8, |after| {
                Some(Response::Shares {
                    epoch: 8,
                    shares: rows
                        .iter()
                        .copied()
                        .filter(|s| Some(*s) > after)
                        .take(1)
                        .collect(),
                })
            })
            .unwrap()
            .of(1, &owner)
        };
        assert_eq!(read(vec![later]), (1, 1, 0));
        assert_eq!(read(vec![first, later]), (2, 2, 1));
        assert!(
            tally(8, |_| Some(Response::Shares {
                epoch: 8,
                shares: vec![first]
            }))
            .is_none()
        );
        assert!(
            tally(8, |_| Some(Response::Shares {
                epoch: 9,
                shares: vec![]
            }))
            .is_none()
        );
        assert!(
            tally(8, |after| after.is_none().then_some(Response::Shares {
                epoch: 8,
                shares: vec![later]
            }))
            .is_none()
        );
    }
    #[test]
    fn regional_failure_and_lag_are_distinct_from_missing_data() {
        let sample = |value| Observation {
            network: "test".into(),
            epoch: 20,
            observed_at: 100,
            answers: [("node".into(), value)].into(),
        };
        let samples = [sample(None), sample(Some(20)), sample(Some(20))];
        let a = access(&samples, "node");
        assert_eq!((a.current, a.answered, a.tested), (2, 2, 3));
        assert_eq!(access(&samples, "other").tested, 0);
        let lag = access(&[sample(Some(13))], "node");
        assert_eq!((lag.answered, lag.current), (1, 0));
        assert!(!valid(&samples[0], "test", 20, 130));
        assert!(!valid(&samples[1], "other", 20, 100));
        assert!(!valid(&samples[1], "test", 21, 100));
        assert!(!valid(&samples[1], "test", 20, 221));
        assert!(!valid(&samples[1], "test", 20, 99));
        assert!(valid(&samples[1], "test", 20, 130));
    }
}
