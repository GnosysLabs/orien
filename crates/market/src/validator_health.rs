//! Staking directory evidence only. No influence on consensus, fees or voting.
use crate::store::Store;
use crate::wallets::MinersSay;
use orien_ledger::AccountId;
use orien_ledger::close::Share;
use orien_net::observation::Observation;
use orien_net::reach::Tally;
use orien_net::wire::Response;
use rusqlite::params;
use serde::Serialize;
use std::collections::HashMap;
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

impl Store {
    pub(crate) fn create_miners_say_table(&self) -> anyhow::Result<()> {
        self.db.execute_batch(
            "-- What miners said of reaching each validator, this hour and the
             -- one before. Validators only hand out the shares of the hour under
             -- way, so the last count made in an hour is kept from here on.
             CREATE TABLE IF NOT EXISTS validator_miners_say (
                 epoch INTEGER NOT NULL,
                 account TEXT NOT NULL,
                 shares INTEGER NOT NULL,
                 said TEXT NOT NULL,
                 PRIMARY KEY (epoch, account)
             );",
        )?;
        Ok(())
    }

    /// Keeps what miners say in `epoch`, the hour under way, and gives what
    /// they said of each validator in the hour before it. This hour's count
    /// is given where it already rests on more shares, or where there is none
    /// of the hour before.
    pub(crate) fn miners_said(&self, epoch: u64, fresh: &HashMap<AccountId, MinersSay>) -> anyhow::Result<HashMap<AccountId, MinersSay>> {
        let tx = self.db.unchecked_transaction()?;
        for (account, say) in fresh {
            tx.execute(
                "INSERT INTO validator_miners_say (epoch, account, shares, said) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (epoch, account) DO UPDATE SET shares = excluded.shares, said = excluded.said
                 WHERE excluded.shares >= shares",
                params![epoch as i64, account.to_string(), say.shares as i64, serde_json::to_string(say)?],
            )?;
        }
        tx.execute("DELETE FROM validator_miners_say WHERE epoch < ?1 - 1 OR epoch > ?1", [epoch as i64])?;
        let kept: Vec<(String, String)> = tx
            .prepare("SELECT account, said FROM validator_miners_say ORDER BY epoch")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        tx.commit()?;
        let mut said: HashMap<AccountId, MinersSay> = HashMap::new();
        for (account, say) in kept {
            let (Ok(account), Ok(say)) = (account.parse(), serde_json::from_str::<MinersSay>(&say)) else { continue };
            if said.get(&account).is_none_or(|before| say.shares > before.shares) {
                said.insert(account, say);
            }
        }
        Ok(said)
    }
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
    fn the_last_full_hour_shows_until_this_one_has_seen_as_much() {
        let store = Store::in_memory().unwrap();
        let (one, two) = (Hash32([1; 32]), Hash32([2; 32]));
        let say = |shares, miners, miners_against| MinersSay { shares, reports: shares, miners, miners_against, ..Default::default() };
        let look = |epoch, seen: &[(AccountId, MinersSay)]| {
            let said = store.miners_said(epoch, &seen.iter().copied().collect()).unwrap();
            let of = |account| said.get(&account).map(|say: &MinersSay| (say.miners_against, say.miners));
            (of(one), of(two))
        };
        // Nothing of an hour before: what there is.
        assert_eq!(look(8, &[(one, say(900, 23, 0))]), (Some((0, 23)), None));
        assert_eq!(look(8, &[(one, say(50_000, 79, 5))]), (Some((5, 79)), None));
        // The hour is over: its last count stays, also when no validator
        // hands over the new one's shares.
        assert_eq!(look(9, &[(one, say(900, 23, 0)), (two, say(900, 23, 1))]), (Some((5, 79)), Some((1, 23))));
        assert_eq!(look(9, &[]), (Some((5, 79)), Some((1, 23))));
        // This hour has seen more than the last one did.
        assert_eq!(look(9, &[(one, say(51_000, 81, 2))]), (Some((2, 81)), Some((1, 23))));
        // A validator that holds fewer shares takes nothing away.
        assert_eq!(look(9, &[(one, say(40_000, 70, 0))]), (Some((2, 81)), Some((1, 23))));
        // Only the hour just over counts, not one long past.
        assert_eq!(look(12, &[(one, say(10, 1, 0))]), (Some((0, 1)), None));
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
