//! Proof-of-work for an account, as `orien mine` and Orien Wallet do it: a
//! few seconds of searching at a time on several threads, each share found
//! handed to a few validators, which pass it on to the others (see `few`),
//! with the epoch's seed and target taken from checkpoints the client checks
//! itself.

use crate::client::Client;
use crate::few::Few;
use crate::reach;
use orien_crypto::Hash32;
use orien_ledger::AccountId;
use orien_ledger::close::Share;
use orien_ledger::work::{Math, Prepared};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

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

/// The thread counts a benchmark tries: about six, evenly spread, ending at
/// every thread the computer has.
pub fn bench_counts(cores: usize) -> Vec<usize> {
    let step = cores.div_ceil(6).max(1);
    let mut counts: Vec<usize> = (1..).map(|i| i * step).take_while(|&n| n < cores).collect();
    counts.push(cores);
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
    /// once an hour, using about 2 GB per dataset.
    Preparing { epoch: u64 },
    /// RandomX is ready. `light` when this computer lacked the memory for
    /// the full dataset and mines several times slower; `large_pages` when
    /// the dataset sits in large pages, which mines faster.
    Prepared { epoch: u64, light: bool, large_pages: bool },
    /// A round of searching ended.
    Round { tries_per_second: f64, sent: u64, taken: u64 },
}

/// Mines for `account` on `threads` threads until `stop` is set, telling
/// `report` as it goes. Stops within about a fifth of a second.
pub fn run(client: &Client, account: AccountId, threads: usize, stop: &AtomicBool, report: impl FnMut(&Client, Event)) {
    run_adjustable(client, account, &AtomicUsize::new(threads), stop, report)
}

#[cfg(all(target_os = "linux", feature = "randomx"))]
mod numa;

// Keep the same share stream across all sockets. Only memory placement
// and the mapping of workers to identical datasets differ.
struct MiningMemory {
    sets: Vec<Prepared>,
    #[cfg(all(target_os = "linux", feature = "randomx"))]
    workers: Vec<numa::Placement>,
}

impl MiningMemory {
    fn prepare(math: Math, seed: &Hash32, _threads: usize) -> Self {
        #[cfg(all(target_os = "linux", feature = "randomx"))]
        if math == Math::RandomX && let Some(memory) = numa::prepare(seed, _threads) {
            return memory;
        }
        Self {
            sets: vec![Prepared::for_mining(math, seed)],
            #[cfg(all(target_os = "linux", feature = "randomx"))]
            workers: Vec::new(),
        }
    }

    fn for_worker(&self, _offset: usize) -> &Prepared {
        #[cfg(all(target_os = "linux", feature = "randomx"))]
        if let Some(w) = self.workers.get(_offset) {
            numa::pin(w.cpu);
            return &self.sets[w.set];
        }
        &self.sets[0]
    }
}

/// The threads searching now, for one epoch's work at one target.
struct Workers {
    seed: Hash32,
    target: u64,
    threads: usize,
    /// The places of the validators every nonce searched reports could not
    /// be reached (see `reach`), if it carries a report, and the nonce the
    /// search began at.
    report: Option<Vec<u16>>,
    first: u64,
    halt: Arc<AtomicBool>,
    tries: Arc<AtomicU64>,
    handles: Vec<thread::JoinHandle<()>>,
    shares: std::sync::mpsc::Receiver<Share>,
}

impl Workers {
    /// Starts `threads` threads searching from nonce `next`, each taking
    /// every `threads`th nonce.
    fn start(
        ready: &Arc<MiningMemory>,
        account: AccountId,
        seed: Hash32,
        target: u64,
        threads: usize,
        next: u64,
        report: Option<Vec<u16>>,
    ) -> Workers {
        let batch = ready.sets[0].batch();
        #[cfg(feature = "randomx")]
        let pipeline = ready.sets[0].math() == Math::RandomX
            && match std::env::var_os("ORIEN_PIPELINE") {
                Some(value) => value == "1",
                None => cfg!(all(target_os = "linux", target_arch = "x86_64")),
            };
        let halt = Arc::new(AtomicBool::new(false));
        let tries = Arc::new(AtomicU64::new(0));
        let (found, shares) = std::sync::mpsc::channel();
        let handles = (0..threads as u64)
            .map(|offset| {
                let (halt, tries, found, ready) = (halt.clone(), tries.clone(), found.clone(), ready.clone());
                let start = next.wrapping_add(offset);
                thread::spawn(move || {
                    full_speed();
                    let hasher = ready.for_worker(offset as usize).hasher();
                    let mut nonce = start;
                    #[cfg(feature = "randomx")]
                    if pipeline {
                        let mut hasher = hasher;
                        while !halt.load(Ordering::Relaxed) {
                            let results = hasher.randomx_batch(Share { account, nonce }, threads as u64);
                            for value in results {
                                if value < target && found.send(Share { account, nonce }).is_err() {
                                    return;
                                }
                                nonce = nonce.wrapping_add(threads as u64);
                            }
                            tries.fetch_add(batch, Ordering::Relaxed);
                        }
                        return;
                    }
                    while !halt.load(Ordering::Relaxed) {
                        for _ in 0..batch {
                            let share = Share { account, nonce };
                            if hasher.number(&share) < target && found.send(share).is_err() {
                                return;
                            }
                            nonce = nonce.wrapping_add(threads as u64);
                        }
                        tries.fetch_add(batch, Ordering::Relaxed);
                    }
                })
            })
            .collect();
        Workers { seed, target, threads, report, first: next, halt, tries, handles, shares }
    }

    /// Whether the search is about to count out of the bits below its
    /// report, into the report itself.
    fn running_out(&self) -> bool {
        self.report.is_some()
            && (self.first & reach::COUNT_MASK) + self.tries.load(Ordering::Relaxed) >= reach::COUNT_MASK / 4 * 3
    }

    /// Stops the threads, and gives the nonce to carry on from and any
    /// shares they found last.
    fn stop(self, next: u64, batch: u64) -> (u64, Vec<Share>) {
        self.halt.store(true, Ordering::Relaxed);
        for handle in self.handles {
            let _ = handle.join();
        }
        let left = self.shares.try_iter().collect();
        (next.wrapping_add(self.tries.load(Ordering::Relaxed) + self.threads as u64 * batch), left)
    }
}

/// Asks Windows to run the calling thread at full speed, whether its window
/// is in front, behind others or minimized. Without it Windows 11 may move a
/// background program's threads to its slowest cores and lowest clock speed
/// (efficiency mode) and mining slows to about half until the window is
/// clicked again. This changes no priority: other programs still come
/// first, so the computer doesn't lag. The wallet already asks this for the
/// whole program; asking for each mining thread too leaves Windows nothing
/// to work out for itself from the window.
fn full_speed() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadInformation, THREAD_POWER_THROTTLING_CURRENT_VERSION,
            THREAD_POWER_THROTTLING_EXECUTION_SPEED, THREAD_POWER_THROTTLING_STATE, ThreadPowerThrottling,
        };
        // Execution speed is controlled, and not throttled.
        let state = THREAD_POWER_THROTTLING_STATE {
            Version: THREAD_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: THREAD_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: 0,
        };
        // SAFETY: the state is the size passed and lives over the call. The
        // pseudo-handle names this thread and needs no closing. Windows
        // older than 10 (1709) refuses the class, and nothing changes.
        unsafe {
            SetThreadInformation(
                GetCurrentThread(),
                ThreadPowerThrottling,
                (&state as *const THREAD_POWER_THROTTLING_STATE).cast(),
                size_of::<THREAD_POWER_THROTTLING_STATE>() as u32,
            );
        }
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
    let random = || u64::from_le_bytes(crate::keys::random_seed()[..8].try_into().expect("8 bytes"));
    let mut next = reach::plain(random());
    let mut rounds = 0u64;
    let mut shown_epoch = None;
    let mut prepared: Option<(Hash32, Arc<MiningMemory>)> = None;
    let mut workers: Option<Workers> = None;
    let mut few = Few::new(client);
    let submit = |few: &mut Few, share: Share, sent: &mut u64, taken: &mut u64| {
        *sent += 1;
        if few.submit(client, share) {
            *taken += 1;
        }
    };
    while !stop.load(Ordering::Relaxed) {
        let (mut sent, mut taken) = (0u64, 0u64);
        // The seed and target come from the checkpoints this client checks
        // itself, so nobody can send it off doing worthless work. The
        // threads keep searching meanwhile.
        few.follow(client);
        let (epoch, seed, target) = client.followed_work();
        if shown_epoch != Some(epoch) {
            report(client, Event::Epoch { epoch, target });
            shown_epoch = Some(epoch);
        }
        let math = client.committee().work().math(epoch);
        let want = threads.load(Ordering::Relaxed).clamp(1, cores());
        let fresh = prepared.as_ref().is_none_or(|(key, ready)| *key != seed || ready.sets[0].math() != math);
        // What the shares found next report: the validators that did not
        // answer when last checked, by their place in the list. Three fit;
        // when more missed, which three changes every minute or so.
        let says = few.missed(client).map(|mut missed| {
            if !missed.is_empty() {
                let turn = (rounds / 12) as usize % missed.len();
                missed.rotate_left(turn);
            }
            reach::reported(&missed)
        });
        rounds += 1;
        // Other work, another number of threads or another report: the old
        // threads stop.
        if workers.as_ref().is_some_and(|w| {
            fresh || w.seed != seed || w.target != target || w.threads != want || w.report != says || w.running_out()
        }) {
            let batch = prepared.as_ref().map_or(1, |(_, ready)| ready.sets[0].batch());
            let (carry_on, left) = workers.take().expect("checked above").stop(next, batch);
            next = carry_on;
            for share in left {
                submit(&mut few, share, &mut sent, &mut taken);
            }
        }
        if fresh {
            // Release all datasets before allocating the next epoch’s memory.
            drop(prepared.take());
            if math == Math::RandomX {
                report(client, Event::Preparing { epoch });
            }
            let ready = MiningMemory::prepare(math, &seed, want);
            if math == Math::RandomX {
                report(client, Event::Prepared {
                    epoch,
                    light: ready.sets[0].light(),
                    large_pages: ready.sets.iter().all(Prepared::large_pages),
                });
            }
            prepared = Some((seed, Arc::new(ready)));
            if stop.load(Ordering::Relaxed) {
                break;
            }
        }
        let ready = &prepared.as_ref().expect("set above").1;
        let running = workers.get_or_insert_with(|| {
            // Under a report, from a random place in the bits below it,
            // with room to spare. The report's top is picked at random too,
            // from the many that say the same: the other machines mining for
            // this account report nearly the same, and with one top they
            // went through the same nonces and found the same shares.
            next = match &says {
                Some(says) => reach::search_prefix(says, random()) | (random() & (reach::COUNT_MASK >> 2)),
                None => reach::plain(next),
            };
            Workers::start(ready, account, seed, target, want, next, says.clone())
        });
        // Search for a few seconds, then check the epoch again.
        let (started, before) = (Instant::now(), running.tries.load(Ordering::Relaxed));
        while started.elapsed() < ROUND && !stop.load(Ordering::Relaxed) {
            if let Ok(share) = running.shares.recv_timeout(Duration::from_millis(200)) {
                submit(&mut few, share, &mut sent, &mut taken);
            }
        }
        let tries = running.tries.load(Ordering::Relaxed) - before;
        let tries_per_second = tries as f64 / started.elapsed().as_secs_f64().max(0.001);
        report(client, Event::Round { tries_per_second, sent, taken });
    }
    if let Some(running) = workers.take() {
        let batch = prepared.as_ref().map_or(1, |(_, ready)| ready.sets[0].batch());
        for share in running.stop(next, batch).1 {
            let _ = few.submit(client, share);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "randomx")]
    #[test]
    #[ignore = "full dataset, offline single-worker comparison"]
    fn randomx_pipeline_comparison() {
        use orien_ledger::work::{RANDOMX_BATCH, judge};
        let seed = Hash32([71; 32]);
        let account = Hash32([3; 32]);
        let prepared = Prepared::for_mining(Math::RandomX, &seed);
        assert!(!prepared.light());
        let mut miner = prepared.hasher();
        for (nonce, stride) in [(0, 1), (123, 144), (u64::MAX - 3, 256)] {
            let first = Share { account, nonce };
            let results = miner.randomx_batch(first, stride);
            for (i, value) in results.into_iter().enumerate() {
                let share = Share { account, nonce: nonce.wrapping_add(i as u64 * stride) };
                assert_eq!(value, judge(Math::RandomX, &seed, &share));
                assert_eq!(value, miner.number(&share));
            }
        }

        // Compare the same nonces in both orders on the same VM. Keep the work
        // offline and compare every output, without including asserts in the timings.
        const GROUPS: usize = 64;
        let mut scalar = [[0; RANDOMX_BATCH]; GROUPS];
        let mut pipeline = scalar;
        for trial in 0..4 {
            for batched in [trial % 2 != 0, trial % 2 == 0] {
                let start = Instant::now();
                for i in 0..GROUPS {
                    let nonce = ((trial * GROUPS + i) * RANDOMX_BATCH) as u64;
                    if batched {
                        pipeline[i] = miner.randomx_batch(Share { account, nonce }, 1);
                    } else {
                        scalar[i] = std::array::from_fn(|j| miner.number(&Share { account, nonce: nonce + j as u64 }));
                    }
                }
                let rate = (GROUPS * RANDOMX_BATCH) as f64 / start.elapsed().as_secs_f64();
                eprintln!("trial {trial} pipeline={batched} {rate:.2} H/s");
            }
            assert_eq!(scalar, pipeline);
        }
    }

    #[test]
    fn counts_end_at_every_thread() {
        assert_eq!(bench_counts(10), vec![2, 4, 6, 8, 10]);
        assert_eq!(bench_counts(28), vec![5, 10, 15, 20, 25, 28]);
        assert_eq!(bench_counts(4), vec![1, 2, 3, 4]);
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
        // A dual-socket host with 256 logical CPUs rounds 1% to three workers.
        assert_eq!(threads_for(1), ((cores as f64 / 100.0).round() as usize).max(1));
        assert!((1..=cores).contains(&threads_for(50)));
    }
}
