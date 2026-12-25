//! Which validators a miner stays with.
//!
//! A miner hands its work shares to a few validators, picked at random, and
//! asks only those for new checkpoints. A few are enough: a validator passes
//! every share it takes on to all the others, and a checkpoint proves
//! itself, whoever sends it. With every miner connected to every validator,
//! each new validator carried as many connections as the ones before it, and
//! took none off them. More than one, so that a validator that keeps a share
//! to itself, or stops, loses the miner nothing.
//!
//! What a miner's shares report about validators that cannot be reached (see
//! `reach`) is still about all of them. Each is asked now and then what a
//! wallet asks first, over a connection of its own that closes right after.

use crate::client::{Client, ask_afresh};
use crate::wire::{Request, Response};
use orien_crypto::Hash32;
use orien_ledger::close::Share;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How many validators a miner stays with.
const FEW: usize = 3;
/// How many times one share is handed on to others at most, when those it
/// was handed to did not take it.
const HANDED_ON: usize = 2;
/// How long a validator that failed this miner is passed over for others.
const PASSED_OVER: Duration = Duration::from_secs(10 * 60);
/// A share refused this soon after an epoch began is held against nobody:
/// validators do not all move on in the same moment.
const NEW_EPOCH_GRACE: Duration = Duration::from_secs(2 * 60);
/// With no checkpoint this many seconds after one was due, other validators
/// are asked, in case the ones in use are behind or hold it back. A close
/// that takes long looks the same, so this happens once in as long, and with
/// a few others: every miner asking every validator would only add to it.
const OVERDUE: u64 = 60;
/// How often each validator is checked, about. As often when it failed the
/// last check as when it passed: checked sooner after one or the other, a
/// validator that answers half the time would not be reported half the time.
const CHECK_EVERY: Duration = Duration::from_secs(2 * 60);

fn random() -> u64 {
    u64::from_le_bytes(crate::keys::random_seed()[..8].try_into().expect("8 bytes"))
}

/// The validators one miner stays with, by address.
pub(crate) struct Few {
    /// The one kept longest is first.
    chosen: Vec<String>,
    /// Those that failed this miner, and when they last did.
    failed: HashMap<String, Instant>,
    /// The epoch it is on, and since when.
    epoch: (u64, Instant),
    /// When it last looked elsewhere for a checkpoint that was due.
    looked: Option<Instant>,
    /// None of the few answered when last asked: this computer may be the
    /// one that is offline.
    alone: bool,
    checks: Checks,
}

impl Few {
    pub(crate) fn new(client: &Client) -> Few {
        let mut few = Few {
            chosen: Vec::new(),
            failed: HashMap::new(),
            epoch: (client.epoch(), Instant::now()),
            looked: None,
            alone: false,
            checks: Checks::start(client),
        };
        few.settle(client);
        few
    }

    /// Catches up with the network's checkpoints, asking the few. Moving to
    /// a new epoch, one of them makes way for another, so that a validator
    /// new to the network gets its part of the miners within hours, and no
    /// miner stays with the same three for good.
    pub(crate) fn follow(&mut self, client: &Client) {
        let answered = client.follow_with(&self.chosen);
        let alone = answered.iter().all(|answered| !answered);
        if self.alone && !alone {
            // Checks that failed meanwhile say nothing about the validators.
            self.checks.afresh();
        }
        self.alone = alone;
        for (address, answered) in self.chosen.clone().into_iter().zip(answered) {
            if !answered {
                self.drop_out(&address);
            }
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |now| now.as_secs());
        let late = now.saturating_sub(client.next_checkpoint_due());
        if late > OVERDUE && self.looked.is_none_or(|at| at.elapsed().as_secs() >= OVERDUE) {
            self.looked = Some(Instant::now());
            let before = std::mem::take(&mut self.chosen);
            self.fill(client, &before);
            // Nobody new to ask, or away for so long that the validators may
            // be others by now: whoever can be found is asked.
            if late > 3 * client.epoch_seconds() || client.follow_with(&self.chosen).iter().all(|answered| !answered) {
                client.follow();
            }
        }
        if client.epoch() != self.epoch.0 {
            self.epoch = (client.epoch(), Instant::now());
            if self.chosen.len() == FEW && client.validators() > FEW {
                let longest = self.chosen.remove(0);
                self.fill(client, &[longest]);
            }
        }
        self.settle(client);
    }

    /// Hands a work share to the few, and in place of any that does not
    /// answer to another, which is kept instead. Says whether anyone took it.
    pub(crate) fn submit(&mut self, client: &Client, share: Share) -> bool {
        let request = Request::SubmitShare(share);
        let mut taken = false;
        let mut asked: Vec<String> = Vec::new();
        let mut asking = self.chosen.clone();
        for _ in 0..=HANDED_ON {
            let (mut closing, mut refused) = (false, Vec::new());
            for (address, answer) in asking.iter().zip(client.ask(&asking, &request)) {
                match answer {
                    Ok(Response::Share { .. }) => taken = true,
                    // Too busy to check it, or full.
                    Ok(Response::Unavailable(_)) => {}
                    Ok(Response::Closing) => closing = true,
                    Ok(_) => refused.push(address.clone()),
                    Err(_) => self.drop_out(address),
                }
            }
            // A share one takes is good, so whoever refuses it is behind.
            // One that all of them refuse is most likely from the epoch
            // that just ended.
            if taken && self.epoch.1.elapsed() > NEW_EPOCH_GRACE {
                refused.iter().for_each(|address| self.drop_out(address));
            }
            asked.append(&mut asking);
            asking = self.fill(client, &asked);
            if asking.is_empty() && !taken && !closing && refused.is_empty() {
                // All of them are busy: they are kept, and another is asked
                // just this once.
                asking.extend(self.pick(client, &asked));
            }
            if asking.is_empty() {
                break;
            }
        }
        client.hang_up_on_others(&self.chosen);
        taken
    }

    /// The places, in the current list of validators, of those that did not
    /// answer when last checked. None until each has been checked once.
    pub(crate) fn missed(&self, client: &Client) -> Option<Vec<u16>> {
        let state = self.checks.state();
        let mut missed = Vec::new();
        for (place, address) in client.endpoints().iter().enumerate() {
            if !state.answered.get(address)?.0 {
                missed.push(place as u16);
            }
        }
        Some(missed)
    }

    fn drop_out(&mut self, address: &str) {
        self.chosen.retain(|chosen| chosen != address);
        self.failed.insert(address.to_string(), Instant::now());
    }

    /// Fits the few to the current list of validators, and leaves no
    /// connection open to any other.
    fn settle(&mut self, client: &Client) {
        let endpoints = client.endpoints();
        self.chosen.retain(|address| endpoints.contains(address));
        self.failed.retain(|_, at| at.elapsed() < PASSED_OVER);
        self.fill(client, &[]);
        client.hang_up_on_others(&self.chosen);
        self.checks.of(endpoints);
    }

    /// Picks validators until there are a few again. Those in `not` are
    /// picked only when there is nobody else. Returns the new ones, without
    /// any of `not`.
    fn fill(&mut self, client: &Client, not: &[String]) -> Vec<String> {
        let mut new = Vec::new();
        while self.chosen.len() < FEW {
            if let Some(address) = self.pick(client, not) {
                self.chosen.push(address.clone());
                new.push(address);
            } else if let Some(address) = self.pick(client, &[]) {
                self.chosen.push(address);
            } else {
                break;
            }
        }
        new
    }

    /// One of the validators at random that is not in use nor in `not`:
    /// rather one that has not failed this miner lately, nor its last check.
    fn pick(&self, client: &Client, not: &[String]) -> Option<String> {
        let mut free = client.endpoints();
        free.retain(|address| !self.chosen.contains(address) && !not.contains(address));
        let state = self.checks.state();
        let sound = |address: &&String| {
            !self.failed.contains_key(*address) && state.answered.get(*address).is_none_or(|(answered, _)| *answered)
        };
        let good: Vec<&String> = free.iter().filter(sound).collect();
        let from = if good.is_empty() { free.iter().collect() } else { good };
        (!from.is_empty()).then(|| from[(random() % from.len() as u64) as usize].clone())
    }
}

/// Checks every validator now and then, on a thread of its own, so that one
/// that does not answer holds up no mining. Ends when dropped.
struct Checks(Arc<Mutex<CheckState>>);

#[derive(Default)]
struct CheckState {
    /// The current validators' addresses.
    of: Vec<String>,
    /// Whether each answered when last checked, and when the next is due.
    answered: HashMap<String, (bool, Instant)>,
    /// How often the checks began afresh.
    begun: u64,
    stop: bool,
}

impl Checks {
    fn start(client: &Client) -> Checks {
        let state = Arc::new(Mutex::new(CheckState::default()));
        let (checking, network, timeout) = (state.clone(), client.network(), client.timeout());
        thread::spawn(move || {
            loop {
                let next = {
                    let state = lock(&checking);
                    if state.stop {
                        return;
                    }
                    let now = Instant::now();
                    let due = |address: &&String| state.answered.get(*address).is_none_or(|(_, due)| *due <= now);
                    state.of.iter().find(due).cloned().map(|address| (address, state.begun))
                };
                let Some((address, begun)) = next else {
                    thread::sleep(Duration::from_millis(200));
                    continue;
                };
                let answered = answers(&address, &network, timeout);
                // Not in step with other miners started at the same moment.
                let wait = CHECK_EVERY.mul_f64(0.75 + (random() % 1000) as f64 / 2000.0);
                let mut state = lock(&checking);
                if state.begun == begun {
                    state.answered.insert(address, (answered, Instant::now() + wait));
                }
            }
        });
        Checks(state)
    }

    fn state(&self) -> MutexGuard<'_, CheckState> {
        lock(&self.0)
    }

    /// Checks the validators at `addresses` from now on.
    fn of(&self, addresses: Vec<String>) {
        let mut state = self.state();
        state.answered.retain(|address, _| addresses.contains(address));
        state.of = addresses;
    }

    /// Forgets what the checks so far found, and checks everyone again.
    fn afresh(&self) {
        let mut state = self.state();
        state.answered.clear();
        state.begun += 1;
    }
}

impl Drop for Checks {
    fn drop(&mut self) {
        self.state().stop = true;
    }
}

fn lock(state: &Mutex<CheckState>) -> MutexGuard<'_, CheckState> {
    state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether the validator at `address` answers what a wallet asks first, over
/// a new connection. One that hangs up is tried again a few times, as it is
/// for everything else: it may only be busy.
fn answers(address: &str, network: &Hash32, timeout: Duration) -> bool {
    match ask_afresh(address, &Request::Info, timeout, 5) {
        Ok((Response::Info(info), _)) => info.network == *network,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{read_frame, write_frame};
    use orien_ledger::{Genesis, ValidatorInfo};
    use std::net::TcpListener;

    /// What a stand-in for a validator says to a share.
    #[derive(Clone, Copy, PartialEq)]
    enum Says {
        Takes,
        Busy,
        Refuses,
    }

    /// A client of a network of `count` stand-ins that began `ago` seconds
    /// ago, what each says to a share, and how many shares each has been
    /// handed.
    fn network(count: usize, ago: u64) -> (Client, Arc<Mutex<Vec<(Says, u32)>>>) {
        let state = Arc::new(Mutex::new(vec![(Says::Takes, 0); count]));
        let validators = (0..count).map(|place| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap().to_string();
            let state = state.clone();
            thread::spawn(move || {
                for mut stream in listener.incoming().flatten() {
                    let state = state.clone();
                    thread::spawn(move || {
                        while let Ok(Some(frame)) = read_frame(&mut stream) {
                            let answer = match borsh::from_slice(&frame).unwrap() {
                                Request::SubmitShare(_) => {
                                    let mut state = state.lock().unwrap();
                                    state[place].1 += 1;
                                    match state[place].0 {
                                        Says::Takes => Response::Share { fresh: true },
                                        Says::Busy => Response::Unavailable("busy".into()),
                                        Says::Refuses => Response::Invalid("not a share".into()),
                                    }
                                }
                                Request::Checkpoints { .. } => Response::Checkpoints(Vec::new()),
                                _ => Response::Unavailable("nothing here".into()),
                            };
                            if write_frame(&mut stream, &borsh::to_vec(&answer).unwrap()).is_err() {
                                break;
                            }
                        }
                    });
                }
            });
            ValidatorInfo { name: String::new(), root: Hash32([place as u8 + 1; 32]), height: 4, stake: 1, address }
        });
        let mut genesis = Genesis::new("few-test", validators.collect(), Vec::new());
        genesis.start_time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() - ago;
        (Client::new(&genesis), state)
    }

    fn share(nonce: u64) -> Share {
        Share { account: Hash32([7; 32]), nonce }
    }

    /// The places of the few, in the order they are kept.
    fn places(few: &Few, client: &Client) -> Vec<usize> {
        let endpoints = client.endpoints();
        few.chosen.iter().map(|address| endpoints.iter().position(|other| other == address).unwrap()).collect()
    }

    #[test]
    fn a_share_the_few_are_too_busy_for_goes_to_another_and_they_are_kept() {
        let (client, state) = network(6, 0);
        let mut few = Few::new(&client);
        let kept = places(&few, &client);
        kept.iter().for_each(|place| state.lock().unwrap()[*place].0 = Says::Busy);
        assert!(few.submit(&client, share(1)));
        assert_eq!(places(&few, &client), kept);
        let handed: u32 = state.lock().unwrap().iter().map(|(_, handed)| handed).sum();
        assert_eq!(handed, 4, "one more than the few was enough");
        // With everyone busy it is given up after a few tries.
        state.lock().unwrap().iter_mut().for_each(|one| *one = (Says::Busy, 0));
        assert!(!few.submit(&client, share(2)));
        let handed: u32 = state.lock().unwrap().iter().map(|(_, handed)| handed).sum();
        assert_eq!(handed as usize, FEW + HANDED_ON);
        assert_eq!(places(&few, &client), kept);
    }

    #[test]
    fn one_that_refuses_what_another_takes_is_replaced_but_not_just_after_an_epoch_began() {
        let (client, state) = network(6, 0);
        let mut few = Few::new(&client);
        let kept = places(&few, &client);
        state.lock().unwrap()[kept[1]].0 = Says::Refuses;
        assert!(few.submit(&client, share(1)));
        assert_eq!(places(&few, &client), kept, "the epoch has only just begun");
        few.epoch.1 = Instant::now().checked_sub(NEW_EPOCH_GRACE * 2).unwrap();
        assert!(few.submit(&client, share(2)));
        let now = places(&few, &client);
        assert_eq!(now[..2], [kept[0], kept[2]]);
        assert!(!kept.contains(&now[2]));
        assert_eq!(state.lock().unwrap()[now[2]].1, 1, "the new one was handed the share too");
        // A share all of them refuse is at fault itself: nobody is replaced,
        // nor is it handed around.
        state.lock().unwrap().iter_mut().for_each(|one| *one = (Says::Refuses, 0));
        assert!(!few.submit(&client, share(3)));
        assert_eq!(places(&few, &client), now);
        assert_eq!(state.lock().unwrap().iter().map(|(_, handed)| handed).sum::<u32>() as usize, FEW);
    }

    #[test]
    fn the_one_kept_longest_makes_way_at_each_epoch() {
        let (client, _state) = network(6, 0);
        let mut few = Few::new(&client);
        let kept = places(&few, &client);
        few.follow(&client);
        assert_eq!(places(&few, &client), kept);
        few.epoch.0 += 1;
        few.follow(&client);
        let now = places(&few, &client);
        assert_eq!(now[..2], kept[1..]);
        assert!(!kept.contains(&now[2]));
    }

    #[test]
    fn a_checkpoint_long_overdue_is_looked_for_elsewhere_once_a_minute() {
        let (client, _state) = network(6, 3600 + 2 * OVERDUE);
        assert_eq!(client.epoch_seconds(), 3600);
        let mut few = Few::new(&client);
        let kept = places(&few, &client);
        few.follow(&client);
        let now = places(&few, &client);
        assert!(now.iter().all(|place| !kept.contains(place)), "{kept:?} became {now:?}");
        few.follow(&client);
        assert_eq!(places(&few, &client), now);
    }

    #[test]
    fn a_small_network_is_used_whole() {
        let (client, state) = network(2, 0);
        let mut few = Few::new(&client);
        assert!(few.submit(&client, share(1)));
        few.epoch.0 += 1;
        few.follow(&client);
        assert!(few.submit(&client, share(2)));
        assert!(state.lock().unwrap().iter().all(|(_, handed)| *handed == 2));
    }
}
