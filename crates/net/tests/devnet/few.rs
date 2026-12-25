//! A miner stays with three validators, picked at random, rather than
//! holding a connection to every one, and still checks every validator now
//! and then, so that its shares can say which cannot be reached.
use super::*;
use orien_ledger::close::Share;
use orien_net::miner::{self, Event};
use orien_net::reach;
use std::collections::{BTreeMap, BTreeSet};
use std::net::{Shutdown, TcpStream};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

/// How many validators a miner stays with.
const FEW: usize = 3;

/// One try in a million makes a share: a few a second.
const TARGET: u64 = u64::MAX >> 20;

/// What a stand-in has seen so far.
#[derive(Default)]
struct Seen {
    /// The connections open now, by a number of their own.
    open: BTreeMap<u64, TcpStream>,
    connections: u64,
    /// While set, every connection is closed as soon as it is made.
    hangs_up: bool,
    /// Each share it said it took, and when.
    shares: Vec<(Instant, Share)>,
    /// When it answered `Request::Info`.
    infos: Vec<Instant>,
    /// How often it was asked for checkpoints.
    checkpoints: usize,
}

/// Stands in for a validator that takes every share, counts what it is
/// asked, and can be made to hang up on everybody.
struct StandIn(Arc<Mutex<Seen>>);

impl StandIn {
    fn start(listener: TcpListener, info: NodeInfo) -> StandIn {
        let seen = Arc::new(Mutex::new(Seen::default()));
        let shared = seen.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (seen, info) = (shared.clone(), info.clone());
                let number = {
                    let mut seen = seen.lock().unwrap();
                    if seen.hangs_up {
                        continue;
                    }
                    seen.connections += 1;
                    let number = seen.connections;
                    seen.open.insert(number, stream.try_clone().unwrap());
                    number
                };
                thread::spawn(move || {
                    Self::serve(stream, &seen, &info);
                    seen.lock().unwrap().open.remove(&number);
                });
            }
        });
        StandIn(seen)
    }

    fn serve(mut stream: TcpStream, seen: &Mutex<Seen>, info: &NodeInfo) {
        while let Ok(Some(frame)) = read_frame(&mut stream) {
            let Ok(request) = borsh::from_slice::<Request>(&frame) else { break };
            let response = match &request {
                Request::Info => Response::Info(info.clone()),
                Request::Checkpoints { .. } => Response::Checkpoints(Vec::new()),
                Request::SubmitShare(_) => Response::Share { fresh: true },
                _ => Response::Unavailable("nothing here".into()),
            };
            // The lock is held over the answer, so that one it was given is
            // always one counted, and one cut off by `hang_up` never is.
            let mut seen = seen.lock().unwrap();
            if seen.hangs_up || write_frame(&mut stream, &borsh::to_vec(&response).unwrap()).is_err() {
                break;
            }
            match request {
                Request::Info => seen.infos.push(Instant::now()),
                Request::Checkpoints { .. } => seen.checkpoints += 1,
                Request::SubmitShare(share) => seen.shares.push((Instant::now(), share)),
                _ => {}
            }
        }
    }

    /// Closes every connection, and from now on each new one at once.
    fn hang_up(&self) {
        let mut seen = self.0.lock().unwrap();
        seen.hangs_up = true;
        for stream in seen.open.values() {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    fn open(&self) -> usize {
        self.0.lock().unwrap().open.len()
    }

    fn checkpoints(&self) -> usize {
        self.0.lock().unwrap().checkpoints
    }

    /// When it was first asked who it is.
    fn first_checked(&self) -> Option<Instant> {
        self.0.lock().unwrap().infos.first().copied()
    }
}

/// A network of `count` validators that are all stand-ins.
fn stand_ins(name: &str, count: usize) -> (TestNet, Vec<StandIn>) {
    let options = Options { validators: count, first_target: TARGET, ..Options::default() };
    let (net, listeners) = TestNet::prepare(name, options);
    let started = net.genesis.start_time;
    let stands = listeners.into_iter().enumerate().map(|(v, listener)| {
        let info = NodeInfo {
            network: net.network,
            validator: Some(v as u16),
            name: format!("v{}", v + 1),
            accounts: 0,
            certificates: 0,
            keys_used: 0,
            keys_total: 512,
            epoch: 0,
            closing: false,
            epoch_started: started,
        };
        StandIn::start(listener, info)
    });
    let stands = stands.collect();
    (net, stands)
}

/// A share handed in, when a stand-in first took it, and the places of all
/// those that took it.
struct Handed {
    share: Share,
    first: Instant,
    takers: BTreeSet<usize>,
}

impl Handed {
    fn report(&self) -> Option<BTreeSet<u16>> {
        reach::read(self.share.nonce)
    }
}

/// Every share the stand-ins took, in the order they came.
fn handed(stands: &[StandIn]) -> Vec<Handed> {
    let mut all: BTreeMap<Share, Handed> = BTreeMap::new();
    for (v, stand) in stands.iter().enumerate() {
        for (at, share) in &stand.0.lock().unwrap().shares {
            let handed = all.entry(*share).or_insert_with(|| Handed { share: *share, first: *at, takers: BTreeSet::new() });
            handed.first = handed.first.min(*at);
            assert!(handed.takers.insert(v), "validator {v} was handed {share:?} twice");
        }
    }
    let mut all: Vec<Handed> = all.into_values().collect();
    all.sort_by_key(|handed| handed.first);
    all
}

/// Those of `handed` that came long enough ago to have reached everyone they
/// were going to.
fn arrived(handed: Vec<Handed>) -> Vec<Handed> {
    handed.into_iter().filter(|handed| handed.first.elapsed() > Duration::from_secs(2)).collect()
}

/// The places of all validators that took any of these.
fn takers<'a>(handed: impl IntoIterator<Item = &'a Handed>) -> BTreeSet<usize> {
    handed.into_iter().flat_map(|handed| handed.takers.iter().copied()).collect()
}

/// Whether the last five of these all report exactly `places`.
fn report_only(handed: &[Handed], places: &BTreeSet<u16>) -> bool {
    handed.len() >= 5 && handed[handed.len() - 5..].iter().all(|handed| handed.report().as_ref() == Some(places))
}

/// Mines for `account` until `stop`. Returns how many shares the miner says
/// it handed in, and how many of them it says someone took.
fn mine(client: &Client, account: AccountId, stop: &AtomicBool) -> (u64, u64) {
    let mut total = (0, 0);
    miner::run(client, account, 1, stop, |_, event| {
        if let Event::Round { sent, taken, .. } = event {
            total = (total.0 + sent, total.1 + taken);
        }
    });
    total
}

#[test]
fn a_miner_stays_with_three_validators_and_checks_them_all() {
    let (net, stands) = stand_ins("few", 8);
    let carol = net.address("carol");
    let client = net.client();
    let stop = AtomicBool::new(false);
    thread::scope(|scope| {
        let _stops = StopsOnDrop(&stop);
        scope.spawn(|| mine(&client, carol, &stop));
        wait_up_to(25, "every validator was checked, and the shares report that all answered", || {
            stands.iter().all(|stand| stand.first_checked().is_some())
                && report_only(&arrived(handed(&stands)), &BTreeSet::new())
        });

        let handed = arrived(handed(&stands));
        for one in &handed {
            assert_eq!(one.takers.len(), FEW, "{:?} went to {:?}", one.share, one.takers);
        }
        let used = takers(&handed);
        assert_eq!(used.len(), FEW, "the miner moved among validators that all answered: {used:?}");

        // A share says nothing of who can be reached until all were checked.
        let checked = stands.iter().filter_map(StandIn::first_checked).max().unwrap();
        for one in handed.iter().filter(|one| one.report().is_some()) {
            assert_eq!(one.report(), Some(BTreeSet::new()), "everyone could be reached");
            assert!(one.first >= checked, "a share carried a report before every validator was checked");
        }

        // The others were asked who they are, and nothing else, over
        // connections that did not stay.
        let others: Vec<&StandIn> =
            stands.iter().enumerate().filter(|(v, _)| !used.contains(v)).map(|(_, stand)| stand).collect();
        assert_eq!(others.len(), 5);
        wait_up_to(5, "no connection is left open to the validators not in use", || {
            others.iter().all(|stand| stand.open() == 0)
        });
        for stand in others {
            assert_eq!(stand.checkpoints(), 0, "a validator not in use was asked for checkpoints");
        }
        for v in &used {
            assert!(stands[*v].checkpoints() > 0, "validator {v}, in use, was not asked for checkpoints");
        }
    });
}

#[test]
fn a_miner_replaces_a_validator_that_begins_to_hang_up_and_loses_no_share() {
    let (net, stands) = stand_ins("few-replaced", 8);
    let carol = net.address("carol");
    let client = net.client();
    let stop = AtomicBool::new(false);
    thread::scope(|scope| {
        let _stops = StopsOnDrop(&stop);
        let miner = scope.spawn(|| mine(&client, carol, &stop));
        wait_up_to(20, "the shares report that every validator answered", || {
            report_only(&handed(&stands), &BTreeSet::new())
        });
        let before = takers(&handed(&stands));
        assert_eq!(before.len(), FEW, "{before:?}");
        let gone = *before.first().unwrap();
        stands[gone].hang_up();
        let hung_up = Instant::now();

        wait_up_to(20, "ten more shares were handed in", || {
            arrived(handed(&stands)).iter().filter(|one| one.first > hung_up).count() >= 10
        });
        stop.store(true, Ordering::SeqCst);
        let (sent, taken) = miner.join().unwrap();
        assert_eq!(sent, taken, "a share was taken by nobody");

        // One on its way as the validator hung up may have reached it and
        // yet be handed to its replacement: never to fewer than three.
        let handed = handed(&stands);
        assert!(handed.len() as u64 >= sent, "{} of {sent} shares arrived", handed.len());
        for one in &handed {
            assert!(one.takers.len() >= FEW, "{:?} went only to {:?}", one.share, one.takers);
        }
        let after: Vec<&Handed> = handed.iter().filter(|one| one.first > hung_up).collect();
        for one in &after {
            assert_eq!(one.takers.len(), FEW, "{:?} went to {:?}", one.share, one.takers);
            assert!(!one.takers.contains(&gone));
        }
        // The two that kept answering are still in use, with one other.
        let now = takers(after.iter().copied());
        assert_eq!(now.len(), FEW, "only the one that hung up is replaced: {before:?} became {now:?}");
        assert_eq!(before.difference(&now).copied().collect::<Vec<_>>(), [gone]);
        // What the shares report comes from the checks alone, and the next
        // of those is minutes away.
        for report in after.iter().filter_map(|one| one.report()) {
            assert_eq!(report, BTreeSet::new(), "a share reported what no check had found");
        }
    });
}

#[test]
fn miners_report_the_one_validator_that_hangs_up_whoever_they_picked() {
    const GONE: usize = 5;
    let (net, stands) = stand_ins("few-reports", 8);
    stands[GONE].hang_up();
    // Three miners, each with its own pick, so that some are likely to have
    // picked the validator that hangs up, and some not.
    let miners = ["alice", "bob", "carol"].map(|name| (net.client(), net.address(name)));
    let stop = AtomicBool::new(false);
    thread::scope(|scope| {
        let _stops = StopsOnDrop(&stop);
        for (client, account) in &miners {
            let stop = &stop;
            scope.spawn(move || mine(client, *account, stop));
        }
        let named = BTreeSet::from([GONE as u16]);
        let of = |account: &AccountId| {
            let mut handed = arrived(handed(&stands));
            handed.retain(|one| one.share.account == *account);
            handed
        };
        wait_up_to(28, "every miner's shares report the validator that hangs up", || {
            miners.iter().all(|(_, account)| report_only(&of(account), &named))
        });
        for (_, account) in &miners {
            let handed = of(account);
            for one in &handed {
                assert_eq!(one.takers.len(), FEW, "{:?} went to {:?}", one.share, one.takers);
                assert!(one.report().is_none_or(|report| report == named), "{:?}", one.report());
            }
            assert_eq!(takers(&handed).len(), FEW);
        }
    });
}

#[test]
fn shares_handed_to_three_validators_reach_all_seven_and_are_paid() {
    let options = Options {
        validators: 7,
        epoch: 14,
        cap: orien_ledger::release::CAP,
        first_target: TARGET,
        ..Options::default()
    };
    let net = TestNet::start_with("few-of-seven", options);
    let carol = net.address("carol");
    let client = net.client();
    assert!(client.proven(&carol).is_none(), "carol starts with nothing");
    let held = |v: usize, epoch: u64| -> BTreeSet<Share> {
        match net.ask(v, &Request::Shares { epoch, after: None, max: 20_000 }) {
            Response::Shares { epoch: theirs, shares } if theirs == epoch => shares.into_iter().collect(),
            _ => BTreeSet::new(),
        }
    };

    let epoch = client.epoch();
    let stop = AtomicBool::new(false);
    let (sent, taken) = thread::scope(|scope| {
        let _stops = StopsOnDrop(&stop);
        let miner = scope.spawn(|| mine(&client, carol, &stop));
        wait_up_to(12, "a validator holds a few shares", || (0..7).any(|v| held(v, epoch).len() >= 5));
        stop.store(true, Ordering::SeqCst);
        miner.join().unwrap()
    });
    assert_eq!(sent, taken, "a share was taken by nobody");
    // Each went to three validators, which pass it on to the others.
    wait_up_to(10, "all seven hold the same shares", || {
        let first = held(0, epoch);
        first.len() as u64 >= sent && (1..7).all(|v| held(v, epoch) == first)
    });
    wait_until("carol is paid for her work", || {
        client.follow();
        client.proven(&carol).map_or(0, |account| account.balance) > 0
    });
    net.wait_until_level();
}
