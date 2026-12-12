//! Proof-of-work for an account, as `orien mine` and Orien Wallet do it: a
//! few seconds of searching at a time on several threads, each share found
//! handed to every validator, with the epoch's seed and target taken from
//! checkpoints the client checks itself.

use crate::client::Client;
use orien_crypto::Hash32;
use orien_ledger::AccountId;
use orien_ledger::close::Share;
use orien_ledger::work::{Hasher, Math, Prepared, RANDOMX_BATCH};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

mod affinity;

/// How long one round of searching lasts before the epoch is checked again.
const ROUND: Duration = Duration::from_secs(5);

/// The processor cores this computer has.
pub fn cores() -> usize {
    // Android switches cores off while the phone idles, so what's running
    // now can be fewer than it has: count the cores present ("0-7").
    #[cfg(target_os = "android")]
    if let Some(n) = std::fs::read_to_string("/sys/devices/system/cpu/present").ok().and_then(|text| {
        text.trim().split(',').map(|range| match range.split_once('-') {
            Some((a, b)) => Some(b.parse::<usize>().ok()? + 1 - a.parse::<usize>().ok()?),
            None => range.parse::<usize>().ok().map(|_| 1),
        }).sum::<Option<usize>>()
    }) {
        return n.max(1);
    }
    thread::available_parallelism().map_or(1, |n| n.get())
}

/// Threads for mining on `percent` of the processor: whole cores, at least
/// one, since a share of a core would only slow it down.
pub fn threads_for(percent: u8) -> usize {
    let cores = cores();
    ((cores * percent as usize + 50) / 100).clamp(1, cores)
}

/// Always measure the full machine. Also measure one worker per physical
/// core and the count that fits a 2 MiB scratchpad per worker in L3.
pub fn bench_counts(cores: usize) -> Vec<usize> {
    let layout = affinity::detect();
    benchmark_steps(cores, layout.physical, layout.cache_threads)
}

fn benchmark_steps(cores: usize, physical: usize, cache_threads: usize) -> Vec<usize> {
    let step = cores.div_ceil(6).max(1);
    let mut counts: Vec<usize> = (1..).map(|i| i * step).take_while(|&n| n < cores).collect();
    counts.extend([physical, cache_threads].into_iter().filter(|&n| n > 0 && n < cores));
    counts.push(cores);
    counts.sort_unstable();
    counts.dedup();
    counts
}

/// The sweet spot among (threads, tries a second) results: the fewest
/// threads within 3% of the fastest, about as much ORN for less heat and
/// power.
pub fn sweet_of(results: &[(usize, f64)]) -> Option<(usize, f64)> {
    let best = results.iter().map(|r| r.1).fold(0.0, f64::max);
    results.iter().copied().filter(|r| r.1 >= best * 0.97).min_by_key(|r| r.0)
}

/// What mining reports as it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Mining for a new epoch, at this target: about one try in
    /// `u64::MAX / target` makes a share.
    Epoch { epoch: u64, target: u64 },
    /// Getting RandomX ready for a new epoch: a few seconds to a minute,
    /// once an hour, with 2 GB of memory.
    Preparing { epoch: u64 },
    /// RandomX is ready. `light` when this computer lacked the memory for
    /// the full dataset and mines several times slower; `large_pages` when
    /// the dataset sits in large pages, which mines faster.
    Prepared { epoch: u64, light: bool, large_pages: bool },
    /// A round of searching ended. The thread count belongs to this round,
    /// even if the slider moved meanwhile. Large scratchpads are counted
    /// independently of dataset placement, anew for each set of workers.
    Round { tries_per_second: f64, sent: u64, taken: u64, threads: usize, large_threads: usize },
}

/// Mines for `account` on `threads` threads until `stop` is set, telling
/// `report` as it goes. Stops within about a fifth of a second.
pub fn run(client: &Client, account: AccountId, threads: usize, stop: &AtomicBool, report: impl FnMut(&Client, Event)) {
    run_adjustable(client, account, &AtomicUsize::new(threads), stop, report)
}

/// Pipelining is faster on some CPUs and slower on others. Compare equal
/// amounts of productive work per worker without repeating a nonce. Warm
/// up both paths, then alternate which runs first in each pair.
#[derive(Default)]
struct Pipeline {
    groups: usize,
    previous: Duration,
    wins: usize,
}

impl Pipeline {
    const PAIRS: usize = 8;
    const GROUPS: usize = 2 + 2 * Self::PAIRS;

    fn enabled(&self) -> bool {
        if self.groups < Self::GROUPS {
            matches!(self.groups % 4, 1 | 2)
        } else {
            self.wins > Self::PAIRS / 2
        }
    }

    fn record(&mut self, elapsed: Duration) {
        if self.groups >= 2 && self.groups % 2 == 1 {
            let (batch, single) = if self.enabled() { (elapsed, self.previous) } else { (self.previous, elapsed) };
            // One long scheduling pause can affect at most one vote.
            if batch < single - single / 100 {
                self.wins += 1;
            }
        }
        self.previous = elapsed;
        self.groups += 1;
    }

    fn hash(&mut self, hasher: &mut Hasher, shares: &[Share; RANDOMX_BATCH]) -> [u64; RANDOMX_BATCH] {
        let started = (self.groups < Self::GROUPS).then(Instant::now);
        let values = if self.enabled() {
            hasher.numbers(shares)
        } else {
            shares.each_ref().map(|share| hasher.number(share))
        };
        if let Some(started) = started {
            self.record(started.elapsed());
        }
        values
    }
}

/// The threads searching now, for one epoch's work at one target.
struct Workers {
    seed: Hash32,
    target: u64,
    threads: usize,
    halt: Arc<AtomicBool>,
    tries: Arc<AtomicU64>,
    large_threads: Arc<AtomicUsize>,
    handles: Vec<thread::JoinHandle<u64>>,
    shares: std::sync::mpsc::Receiver<Share>,
}

impl Workers {
    /// Starts `threads` threads searching from nonce `next`, each taking
    /// every `threads`th nonce.
    fn start(ready: &Arc<Prepared>, account: AccountId, seed: Hash32, target: u64, threads: usize, next: u64) -> Workers {
        let batch = ready.batch();
        let halt = Arc::new(AtomicBool::new(false));
        let tries = Arc::new(AtomicU64::new(0));
        let large_threads = Arc::new(AtomicUsize::new(0));
        let randomx = ready.math() == Math::RandomX;
        let placement = if randomx { affinity::placement(threads) } else { Vec::new() };
        let (found, shares) = std::sync::mpsc::channel();
        let handles = (0..threads as u64)
            .map(|offset| {
                let (halt, tries, found, ready) = (halt.clone(), tries.clone(), found.clone(), ready.clone());
                let start = next.wrapping_add(offset);
                let cpu = placement.get(offset as usize).copied();
                let large_threads = large_threads.clone();
                thread::spawn(move || {
                    if let Some(cpu) = cpu {
                        affinity::pin(cpu);
                    }
                    let mut hasher = ready.hasher();
                    let mut pipeline = Pipeline::default();
                    if hasher.scratchpad_large() {
                        large_threads.fetch_add(1, Ordering::Relaxed);
                    }
                    let mut nonce = start;
                    let mut next_share = || {
                        let share = Share { account, nonce };
                        nonce = nonce.wrapping_add(threads as u64);
                        share
                    };
                    while !halt.load(Ordering::Relaxed) {
                        if randomx {
                            let shares: [_; RANDOMX_BATCH] = std::array::from_fn(|_| next_share());
                            for (value, share) in pipeline.hash(&mut hasher, &shares).into_iter().zip(shares) {
                                if value < target && found.send(share).is_err() {
                                    return 0;
                                }
                            }
                        } else {
                            for _ in 0..batch {
                                let share = next_share();
                                if hasher.number(&share) < target && found.send(share).is_err() {
                                    return 0;
                                }
                            }
                        }
                        tries.fetch_add(batch, Ordering::Relaxed);
                    }
                    nonce.wrapping_sub(start)
                })
            })
            .collect();
        Workers { seed, target, threads, halt, tries, large_threads, handles, shares }
    }

    /// Stops the threads, and gives the nonce to carry on from and any
    /// shares they found last.
    fn stop(self, next: u64) -> (u64, Vec<Share>) {
        self.halt.store(true, Ordering::Relaxed);
        // Workers on different cores can run at different speeds. Resume
        // past the fastest one's range when changing the nonce stride.
        let advance = self.handles.into_iter().filter_map(|h| h.join().ok()).max().unwrap_or(0);
        let left = self.shares.try_iter().collect();
        (next.wrapping_add(advance), left)
    }
}

/// `run`, on as many threads as `threads` says: changing it takes effect
/// within a few seconds, and keeps everything RandomX has prepared for the
/// epoch. The threads keep searching while the epoch is checked, and start
/// again only when the work or their number changes.
pub fn run_adjustable(
    client: &Client,
    account: AccountId,
    threads: &AtomicUsize,
    stop: &AtomicBool,
    mut report: impl FnMut(&Client, Event),
) {
    // Two machines mining for one account must not find the same shares.
    let mut next = u64::from_le_bytes(crate::keys::random_seed()[..8].try_into().expect("8 bytes"));
    let mut shown_epoch = None;
    let mut prepared: Option<(Hash32, Arc<Prepared>)> = None;
    let mut workers: Option<Workers> = None;
    let submit = |share: Share, sent: &mut u64, taken: &mut u64| {
        *sent += 1;
        if client.submit_share(share) > 0 {
            *taken += 1;
        }
    };
    while !stop.load(Ordering::Relaxed) {
        let (mut sent, mut taken) = (0u64, 0u64);
        // The seed and target come from the checkpoints this client checks
        // itself, so nobody can send it off doing worthless work. The
        // threads keep searching meanwhile.
        client.follow();
        let (epoch, seed, target) = client.followed_work();
        if shown_epoch != Some(epoch) {
            report(client, Event::Epoch { epoch, target });
            shown_epoch = Some(epoch);
        }
        let math = client.committee().work().math(epoch);
        let want = threads.load(Ordering::Relaxed).clamp(1, cores());
        let fresh = prepared.as_ref().is_none_or(|(key, ready)| *key != seed || ready.math() != math);
        // Other work, or another number of threads: the old threads stop.
        if workers.as_ref().is_some_and(|w| fresh || w.seed != seed || w.target != target || w.threads != want) {
            let (carry_on, left) = workers.take().expect("checked above").stop(next);
            next = carry_on;
            for share in left {
                submit(share, &mut sent, &mut taken);
            }
        }
        if fresh {
            // The old dataset goes first, so two never hold 4 GB at once.
            drop(prepared.take());
            if math == Math::RandomX {
                report(client, Event::Preparing { epoch });
            }
            let ready = Prepared::for_mining(math, &seed);
            if math == Math::RandomX {
                report(client, Event::Prepared { epoch, light: ready.light(), large_pages: ready.large_pages() });
            }
            prepared = Some((seed, Arc::new(ready)));
            if stop.load(Ordering::Relaxed) {
                break;
            }
        }
        let ready = &prepared.as_ref().expect("set above").1;
        let running = workers.get_or_insert_with(|| Workers::start(ready, account, seed, target, want, next));
        // Search for a few seconds, then check the epoch again.
        let (started, before) = (Instant::now(), running.tries.load(Ordering::Relaxed));
        while started.elapsed() < ROUND && !stop.load(Ordering::Relaxed) {
            if let Ok(share) = running.shares.recv_timeout(Duration::from_millis(200)) {
                submit(share, &mut sent, &mut taken);
            }
        }
        let tries = running.tries.load(Ordering::Relaxed) - before;
        let tries_per_second = tries as f64 / started.elapsed().as_secs_f64().max(0.001);
        let large_threads = running.large_threads.load(Ordering::Relaxed);
        report(client, Event::Round { tries_per_second, sent, taken, threads: running.threads, large_threads });
    }
    if let Some(running) = workers.take() {
        for share in running.stop(next).1 {
            let _ = client.submit_share(share);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipeline_requires_a_repeatable_speedup() {
        for (batch_ms, expected) in [(90, true), (99, false), (100, false), (115, false)] {
            let mut choice = Pipeline::default();
            let mut batched = 0;
            for group in 0..Pipeline::GROUPS {
                let batch = choice.enabled();
                batched += usize::from(batch);
                let elapsed = if group == 6 { 2000 } else if batch { batch_ms } else { 100 };
                choice.record(Duration::from_millis(elapsed));
            }
            assert_eq!(batched, Pipeline::GROUPS / 2);
            assert_eq!(choice.enabled(), expected);
        }
    }

    #[test]
    fn counts_end_at_every_thread() {
        assert_eq!(benchmark_steps(10, 0, 0), vec![2, 4, 6, 8, 10]);
        assert_eq!(benchmark_steps(28, 14, 16), vec![5, 10, 14, 15, 16, 20, 25, 28]);
        assert_eq!(benchmark_steps(24, 12, 24), vec![4, 8, 12, 16, 20, 24]);
        assert_eq!(benchmark_steps(4, 2, 12), vec![1, 2, 3, 4]);
        assert_eq!(bench_counts(1), vec![1]);
    }

    #[test]
    fn sweet_is_fewest_near_the_best() {
        let r = [(5, 3000.0), (10, 4900.0), (15, 5000.0), (20, 4600.0), (28, 3500.0)];
        assert_eq!(sweet_of(&r).unwrap().0, 10);
    }

    #[test]
    fn whole_cores_at_least_one() {
        let cores = cores();
        assert_eq!(threads_for(100), cores);
        assert_eq!(threads_for(1), 1);
        assert!((1..=cores).contains(&threads_for(50)));
    }
}
