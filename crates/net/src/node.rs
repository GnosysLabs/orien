//! A validator.
//!
//! One thread, the core, owns the ledger state and the signing key and does
//! everything that must happen in a definite order. The expensive,
//! order-free work (checking signatures) is done on other threads, which
//! hand the core a command with the result. A few more threads look after
//! all the connections others open to this validator (`front`).
//!
//! The core gathers what it is asked to sign over a few milliseconds into a
//! batch: votes for the orders it accepts, and confirmations of the
//! certificates it applies. It writes to disk once and signs the batch once.
//! One disk sync and one signature cover however many arrived.
//!
//! Once an epoch is due to end, the core stops voting and confirming, and
//! closes the epoch with the other validators (`closer`). When a checkpoint
//! is agreed it moves, in one step, to the checkpoint's state and an empty
//! log for the next epoch. One thread per other validator keeps this one
//! caught up with it, and another sends it what this one says.

use crate::client::{connect, exchange, rpc, rpc_timed};
use crate::closer::{Closer, Env, Pace, Wanted};
use crate::history::{History, Received};
use crate::keys::ValidatorKey;
use crate::store::{CertLog, Epochs, Journal, LeafCounter, OrderLog, recovery_epochs, recovery_leaf, sync_dir, write_replacing};
use crate::wire::{AccountView, CHECKPOINTS_PAGE, FrameBudget, KeyMark, NodeInfo, Request, Response, read_frame, sender_of, write_frame};
use anyhow::{Context, Result, anyhow, bail};
use orien_crypto::keytree::{self, KeyTree, TreeSignature};
use orien_crypto::{Hash32, merkle};
use orien_ledger::close::{self, Cheat, Decided, Message, NextKey, Pin, Share, Statement};
use orien_ledger::versions::{Lag, MOST_NOTICES, Notice, Release, Version};
use orien_ledger::work::Math;
use orien_ledger::{
    Accepted, AccountId, Applied, Certificate, Committee, Confirmation, Genesis, Income, Kind, Order, Proofs, Reject,
    SignedBy, SignedOrder, State, Validator, Vote, confirmation_item, sign_stake_proof,
};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::fs;
use std::io;
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::runtime::Handle;
use tokio::sync::oneshot::{self, Sender as Reply};

mod front;
mod links;
mod restored;

use links::LinkTimes;
use restored::{Check, Marks, Outdated, Signing, Silence, Told};

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

pub struct NodeConfig {
    pub genesis: Genesis,
    pub key: ValidatorKey,
    pub data_dir: PathBuf,
    /// Address to listen on. Defaults to this validator's genesis address.
    pub listen: Option<String>,
    /// How long to gather orders before signing them as one batch.
    pub batch_window: Duration,
    pub max_batch: usize,
    /// How often to ask other validators for certificates this one missed.
    /// Zero turns syncing off.
    pub sync_interval: Duration,
    /// Force votes to disk before answering. Only tests turn this off.
    pub durable: bool,
    /// One-time keys held back from voting on payments, for the messages
    /// that close an epoch. Never more than a quarter of the key tree.
    pub key_reserve: u32,
    /// The unit of every wait while closing an epoch. A round's proposer is
    /// given six of them; later rounds get more.
    pub close_pace: Duration,
    /// How long a validator that is behind may ask this one how the same
    /// epoch ended before its answers come less and less often.
    pub catch_up_grace: Duration,
    /// How many seconds a proposed checkpoint's time may differ from this
    /// validator's clock.
    pub clock_tolerance: u64,
    /// How long a staked validator may fail to answer at the address its
    /// stake names before this one counts it as out of reach, and leaves
    /// its statement out of the checkpoints it puts forward.
    pub reach_patience: Duration,
    /// How often this validator checks, as a wallet would, that each other
    /// validator answers at its address.
    pub check_every: Duration,
    /// How long a validator that starts waits for the last of the others to
    /// say what they have seen from it, once those that have are enough (see
    /// `restored`). It signs nothing until then.
    pub vouch_patience: Duration,
    pub log: bool,
    /// Limits that keep one sender from tying a validator up.
    pub limits: Limits,
    /// For rehearsing an upgrade on a test network: the first epoch whose
    /// checkpoint applies the rules of `orien_ledger::attendance`, in place
    /// of the one the genesis file names, without changing the network's
    /// identity. So validators with and without it run one network, as
    /// releases from before and after the rules do on the live network,
    /// where it is refused.
    pub resilience_from: Option<u64>,
    /// For rehearsing an upgrade on a test network: the first epoch whose
    /// statements name their validator's release, and whose checkpoint
    /// applies the rules of `orien_ledger::versions`, in place of the one
    /// the genesis file names. Refused on the live network.
    pub versions_from: Option<u64>,
    /// For rehearsing an upgrade on a test network: the first epoch whose
    /// checkpoint gives stake 25% of the coins it releases, in place of the
    /// one the genesis file names. Refused on the live network.
    pub stakers_25_from: Option<u64>,
    /// For rehearsing an upgrade on a test network: the first epoch in which
    /// coins may be locked for sale, in place of the one the genesis file
    /// names. Refused on the live network.
    pub sales_from: Option<u64>,
    /// For rehearsing an upgrade on a test network: the release this
    /// validator says it runs, in place of this program's own version.
    /// Refused on the live network.
    pub release_version: Option<Version>,
    /// For rehearsing an upgrade on a test network: notices of upgrades this
    /// validator announces, as a newer release would. On the live network a
    /// validator announces those its release names (`LIVE_NOTICES`), and
    /// this is refused.
    pub notices: Vec<Notice>,
    /// End the whole process if a thread the validator cannot work without
    /// stops on a fault, so that the service starting it again brings it
    /// back, instead of it running on unable to answer. Off in tests.
    pub exit_on_fault: bool,
    /// Whether whoever runs this validator has it install new releases by
    /// itself. It does nothing here but answer those who ask.
    pub updates_itself: bool,
}

/// How many connections a validator takes, and how long it waits on them.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Open connections, from everyone together.
    pub total: usize,
    /// Open connections from one internet address. Each address of the
    /// current epoch's validators may have `VALIDATOR_CONNECTIONS`.
    pub per_address: usize,
    /// A connection that sends nothing for this long is closed. Wallets
    /// reconnect by themselves.
    pub idle: Duration,
}

/// How many connections one address of a validator may have open here, if
/// `Limits::per_address` is not more. A validator has five open to each other
/// one at most, some only for a moment: all 33 of them at one address would
/// have under 200. The rest is for wallets, miners and the Market, should they
/// share a validator's address.
const VALIDATOR_CONNECTIONS: usize = 1024;

impl Default for Limits {
    fn default() -> Limits {
        // Each connection takes one open file, so the service must allow
        // a few hundred more than this.
        Limits { total: 20_000, per_address: 256, idle: Duration::from_secs(30) }
    }
}

/// Local counters since node startup. Contains no peer identifiers and is
/// never serialized into statements, shares or checkpoints.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConnectionStats {
    pub open: usize,
    pub peak: usize,
    pub total_limit: u64,
    pub address_limit: u64,
    pub wallet_probe_refused: u64,
    /// Old checkpoints held back from an address that has had many.
    pub history_refused: u64,
    /// Validators behind, told to wait before they try the same again.
    pub catch_up_refused: u64,
    pub accept_errors: u64,
    pub timeouts: u64,
}

/// Counts open connections, to turn away the ones over the limits.
pub struct Admission {
    limits: Limits,
    open: HashMap<IpAddr, usize>,
    stats: ConnectionStats,
}

impl Admission {
    pub fn new(limits: Limits) -> Admission {
        Admission { limits, open: HashMap::new(), stats: ConnectionStats::default() }
    }

    pub fn stats(&self) -> ConnectionStats {
        self.stats
    }

    /// Whether a wallet connecting for the first time from an address with
    /// nothing open here would be turned away now.
    pub fn turns_away_newcomers(&self) -> bool {
        self.stats.open >= self.limits.total || self.limits.per_address == 0
    }

    /// Takes a connection from `from`, unless that would pass a limit. An
    /// address of another `validator` counts towards the total but is never
    /// turned away for it, and has a higher limit of its own.
    pub fn admit(&mut self, from: IpAddr, validator: bool) -> bool {
        let mine = self.open.get(&from).copied().unwrap_or(0);
        let most = match validator {
            true => self.limits.per_address.max(VALIDATOR_CONNECTIONS),
            false => self.limits.per_address,
        };
        if !validator && self.stats.open >= self.limits.total {
            self.stats.total_limit += 1;
            return false;
        }
        if mine >= most {
            self.stats.address_limit += 1;
            return false;
        }
        self.open.insert(from, mine + 1);
        self.stats.open += 1;
        self.stats.peak = self.stats.peak.max(self.stats.open);
        true
    }

    /// A connection from `from` has closed.
    pub fn release(&mut self, from: IpAddr) {
        if let Some(count) = self.open.get_mut(&from) {
            *count -= 1;
            if *count == 0 {
                self.open.remove(&from);
            }
            self.stats.open -= 1;
        }
    }
}

/// How often in a day one address is sent the old checkpoints. Someone new
/// to the network needs them once, and many can share an address. Wallets
/// from before 2.0.11 read them all again at every look at a balance, and a
/// few of those were most of what a validator sent.
const HISTORY_READS: u64 = 16;
/// Checkpoints newer than this many epochs are never held back: following
/// the network takes only those.
const RECENT_EPOCHS: u64 = 24;
/// How many addresses' share one address range gets in a day, asking as
/// releases before 1.13.1 did. Some of those start the whole download over
/// every few seconds, and a provider can give each try another address.
const RANGE_SHARE: u64 = 4;

/// How many old checkpoints each address has asked for today.
#[derive(Default)]
pub struct HistoryReads {
    day: u64,
    asked: HashMap<IpAddr, u64>,
    /// The same by address range, for older releases only: they ask for
    /// more than `CHECKPOINTS_PAGE` at once.
    ranges: HashMap<IpAddr, u64>,
}

/// The first `v4` or `v6` bits of an address, for counting the addresses
/// that share them together.
fn range_of(address: IpAddr, v4: u32, v6: u32) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V4(address) => IpAddr::V4((u32::from(address) >> (32 - v4) << (32 - v4)).into()),
        IpAddr::V6(address) => IpAddr::V6((u128::from(address) >> (128 - v6) << (128 - v6)).into()),
    }
}

impl HistoryReads {
    /// Whether `from` may have the checkpoints from epoch `first` on, up to
    /// `max`, on `day` (days since 1970), the network being in `epoch`. If
    /// so they count towards its day.
    pub fn allow(&mut self, from: IpAddr, first: u64, max: u32, epoch: u64, day: u64) -> bool {
        if first.saturating_add(RECENT_EPOCHS) >= epoch {
            return true;
        }
        if day != self.day {
            self.day = day;
            self.asked.clear();
            self.ranges.clear();
        }
        let share = HISTORY_READS * epoch;
        let page = u64::from(max.min(CHECKPOINTS_PAGE));
        // One home or server has a whole range of IPv6 addresses.
        let asked = self.asked.entry(range_of(from, 32, 64)).or_default();
        if *asked >= share {
            return false;
        }
        if max > CHECKPOINTS_PAGE {
            let range = self.ranges.entry(range_of(from, 16, 40)).or_default();
            if *range >= RANGE_SHARE * share {
                return false;
            }
            *range += page;
        }
        *asked += page;
        true
    }
}

/// How long a validator that is behind may ask how the same epoch ended as
/// often as it likes. One that is only catching up needs seconds.
const CATCH_UP_GRACE: Duration = Duration::from_secs(2 * 60);
/// The longest it then waits for the next answer. One whose operator has
/// just repaired it waits this long at most.
const CATCH_UP_WAIT: Duration = Duration::from_secs(5 * 60);
/// How many of these to keep in mind before the stale ones are dropped.
const CATCH_UPS_KEPT: usize = 4096;

/// Who has been asking how an epoch ended, over and over. Each answer has a
/// validator that is behind fetch every checkpoint since and the latest
/// state. One that can do nothing with them, such as one on a release from
/// before the network's rules changed, asks again at once, for ever.
pub struct CatchUps {
    grace: Duration,
    /// By address and the epoch asked about.
    asked: HashMap<(IpAddr, u64), Asked>,
}

/// When an address first and last asked about an epoch, and was last told.
struct Asked {
    first: Instant,
    last: Instant,
    told: Instant,
}

impl CatchUps {
    pub fn new(grace: Duration) -> CatchUps {
        CatchUps { grace, asked: HashMap::new() }
    }

    /// Whether `from`, still in `epoch`, may be told at `now` that the
    /// network has moved on. For `grace` it always is. From then on it waits
    /// for a quarter of the time it has been at it, so what holds back one
    /// that can't be helped costs one that can little. Asking about a later
    /// epoch, or after a long silence, starts afresh.
    pub fn allow(&mut self, from: IpAddr, epoch: u64, now: Instant) -> bool {
        let stale = |asked: &Asked| now.saturating_duration_since(asked.last) >= 2 * CATCH_UP_WAIT;
        if self.asked.len() >= CATCH_UPS_KEPT {
            self.asked.retain(|_, asked| !stale(asked));
            if self.asked.len() >= CATCH_UPS_KEPT {
                self.asked.clear();
            }
        }
        let fresh = || Asked { first: now, last: now, told: now };
        let asked = self.asked.entry((from.to_canonical(), epoch)).or_insert_with(fresh);
        if stale(asked) {
            *asked = fresh();
        }
        asked.last = now;
        let trying = now.saturating_duration_since(asked.first);
        if trying >= self.grace && now.saturating_duration_since(asked.told) < (trying / 4).min(CATCH_UP_WAIT) {
            return false;
        }
        asked.told = now;
        true
    }
}

impl NodeConfig {
    pub fn new(genesis: Genesis, key: ValidatorKey, data_dir: PathBuf) -> NodeConfig {
        NodeConfig {
            genesis,
            key,
            data_dir,
            listen: None,
            batch_window: Duration::from_millis(5),
            max_batch: 4096,
            sync_interval: Duration::from_secs(1),
            durable: true,
            key_reserve: 128,
            close_pace: Duration::from_millis(500),
            catch_up_grace: CATCH_UP_GRACE,
            clock_tolerance: 30,
            reach_patience: Duration::from_secs(15 * 60),
            check_every: Duration::from_secs(30),
            vouch_patience: Duration::from_secs(10),
            log: false,
            limits: Limits::default(),
            resilience_from: None,
            versions_from: None,
            stakers_25_from: None,
            sales_from: None,
            release_version: None,
            notices: Vec::new(),
            exit_on_fault: false,
            updates_itself: false,
        }
    }
}

/// Starts a thread the validator cannot work without. If it stops on a
/// fault and `exit` is set, the process ends, for the service to start it
/// again; otherwise the fault carries on as usual.
fn essential<F: FnOnce() + Send + 'static>(name: String, exit: bool, work: F) -> io::Result<thread::JoinHandle<()>> {
    thread::Builder::new().name(name.clone()).spawn(move || {
        if let Err(fault) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)) {
            if exit {
                eprintln!("{name} stopped on a fault; ending so the service starts this validator again");
                std::process::exit(70);
            }
            std::panic::resume_unwind(fault);
        }
    })
}

// Signatures are over a kilobyte and travel inline; these values are short-lived.
#[allow(clippy::large_enum_variant)]
enum Command {
    Order { signed: SignedOrder, digest: Hash32, signed_by: SignedBy, reply: Reply<Response> },
    /// A certificate whose votes have been checked. `signed_by` is the key
    /// its owner's signature was made with. With `confirm`, the answer is a
    /// signed confirmation.
    Certificate {
        certificate: Certificate,
        digest: Hash32,
        signed_by: SignedBy,
        confirm: bool,
        reply: Reply<Response>,
    },
    /// Sign a confirmation for a payment applied earlier.
    Confirm { order: Order, digest: Hash32, reply: Reply<Response> },
    /// Would a certificate for this payment still change anything here?
    Needs { from: AccountId, seq: u64, reply: Reply<bool> },
    Query { request: Request, reply: Reply<Response> },
    /// A message about closing `epoch`, from another validator.
    /// Answered once it has been looked at, so that whoever sends them has
    /// one waiting here at a time, however fast they come.
    Close { epoch: u64, message: Message, reply: Reply<()> },
    /// Where this validator stands, for a thread about to ask a peer.
    Standing { reply: Reply<Standing> },
    /// The orders in a statement's pinned log, fetched from a peer. The
    /// answer lists the ones this validator does not hold.
    Log { statement: Hash32, orders: Vec<Hash32>, reply: Reply<Vec<Hash32>> },
    /// The state `epoch` starts from, fetched from a validator already there.
    Snapshot { epoch: u64, bytes: Vec<u8> },
    /// The checkpoints that closed the epochs from this validator's on, and
    /// the state the last of them led to, fetched from a validator that is
    /// several epochs ahead.
    Jump { chain: Vec<Decided>, bytes: Vec<u8> },
    /// A replacement key tree is ready.
    NextKey(ValidatorKey, Box<KeyTree>),
    /// The new key tree of a validator that recovers is ready.
    FreshKey(ValidatorKey, Box<KeyTree>),
    /// A new key tree could not be written down.
    NoKey,
    /// The validator at this address has been read to the end: every
    /// certificate and closing message it holds for `epoch`. With it, the
    /// notes it keeps for this validator, by key tree.
    Read { epoch: u64, address: String, marks: Vec<(Hash32, KeyMark)> },
    /// A genuine vote of `epoch` made with key number `leaf` of `root`, which
    /// is this validator's own key tree.
    OwnVote { epoch: u64, root: Hash32, leaf: u32 },
    /// Whether nothing but this validator answers at the address the network
    /// lists it with, asked in `epoch`.
    Alone { epoch: u64, alone: bool },
    /// Votes seen in a certificate someone handed over, whether or not it
    /// holds up, to look for validators that cheated. Every one of them has
    /// been checked against the validator it names. `reused` is proof found
    /// on the way that a validator used one key twice.
    Seen { epoch: u64, order: Order, votes: Vec<Vote>, reused: Vec<(u16, Cheat)>, reply: Reply<()> },
    Share { share: Share, reply: Reply<Response> },
    Stop,
}

struct Standing {
    epoch: u64,
    /// Pinned logs it still has to fetch.
    wanted: Vec<Wanted>,
    /// The root of the state it needs next, when it knows the checkpoint
    /// that closes its epoch but not yet the state that checkpoint leads to.
    needs_state: Option<Hash32>,
    /// The key trees to ask the others about.
    asks_about: Vec<Hash32>,
    /// Whether it signs nothing until enough of the others have been read.
    checking: bool,
}

/// The first message each validator's one-time key was seen signing in an
/// epoch, with the signature, by key tree and key number. Only genuine
/// signatures are in it, so a forged one cannot stand in the way of catching
/// the real thing. It is filled in before the core hears of a vote, so that
/// no junk one ever takes the core's time.
#[derive(Default)]
struct KeyUses {
    epoch: u64,
    seen: HashMap<(Hash32, u32), (Hash32, TreeSignature)>,
}

/// The votes among `votes` that the validators they name really cast for
/// the order with this digest, and proof of any key those used twice.
fn genuine_votes(
    committee: &Committee,
    uses: &Mutex<KeyUses>,
    digest: &Hash32,
    votes: &[Vote],
) -> (Vec<Vote>, Vec<(u16, Cheat)>) {
    let (mut genuine, mut reused) = (Vec::new(), Vec::new());
    for vote in votes {
        let Some(member) = committee.members().get(vote.validator as usize) else { continue };
        let Some(batch_root) = merkle::root_from_path(digest, &vote.batch_path) else { continue };
        let message = committee.batch_message(&batch_root);
        let key = (member.root, vote.signature.leaf);
        // One signature covers a whole batch, and every certificate arrives
        // from each of the other validators: most have been checked before.
        let known = {
            let uses = uses.lock().unwrap();
            uses.epoch == committee.epoch()
                && uses.seen.get(&key).is_some_and(|(seen, signature)| *seen == message && *signature == vote.signature)
        };
        if !known {
            if !keytree::verify(&member.root, member.height, &vote.signature, message.as_bytes()) {
                continue;
            }
            let mut uses = uses.lock().unwrap();
            if uses.epoch < committee.epoch() {
                *uses = KeyUses { epoch: committee.epoch(), seen: HashMap::new() };
            }
            if uses.epoch == committee.epoch() {
                let (first, signature) = uses.seen.entry(key).or_insert_with(|| (message, vote.signature.clone()));
                if *first != message {
                    let one = (*first, signature.clone());
                    reused.push((vote.validator, Cheat::KeyReuse { one, other: (message, vote.signature.clone()) }));
                }
            }
        }
        genuine.push(vote.clone());
    }
    (genuine, reused)
}

struct Shared {
    /// What this validator calls itself in its log.
    name: String,
    /// When the log last said that the state of the validator at an address
    /// is too large to fetch.
    too_large_said: Mutex<HashMap<String, Instant>>,
    /// The validators of the current epoch. The core replaces it at each
    /// checkpoint.
    committee: Arc<RwLock<Arc<Committee>>>,
    /// The current epoch's seed, which shares are judged against.
    seed: Arc<RwLock<Hash32>>,
    data_dir: PathBuf,
    /// Set while this validator is closing its epoch.
    closing: Arc<AtomicBool>,
    commands: Sender<Command>,
    stopping: AtomicBool,
    /// The threads that look after the connections (see `front`).
    workers: Handle,
    /// Turns at the work that takes a processor for a while.
    processors: front::Processors,
    key_uses: Mutex<KeyUses>,
    share_turns: ShareTurns,
    /// Room for large frames from addresses that are not a validator's.
    frames: Arc<FrameBudget>,
    /// Room for those from the validators' addresses, each with its own.
    validator_frames: Arc<FrameBudget>,
    fee: orien_ledger::Fees,
    /// The longest log of an epoch's payments fetched from another
    /// validator.
    longest_log: u64,
    admission: Mutex<Admission>,
    history_reads: Mutex<HistoryReads>,
    catch_ups: Mutex<CatchUps>,
    idle: Duration,
    /// The addresses the current validators' names stand for, looked up
    /// every little while by `look_up_validators`, so that a validator
    /// reached by name is known when it connects.
    validator_ips: RwLock<std::collections::HashSet<IpAddr>>,
    /// Since when each other validator has not answered at its address,
    /// for those that are not answering now. Kept by `check_like_a_wallet`,
    /// which asks each of them the way a wallet does every half minute.
    failing: Mutex<HashMap<String, Instant>>,
    reach_patience: Duration,
    check_every: Duration,
    /// This validator's key tree, and the first number of a one-time key
    /// that, in a vote seen, the core is to hear of.
    own_votes: Mutex<(Hash32, u32)>,
    /// The other validators' notes of the keys they have used.
    marks: Mutex<Marks>,
    /// How its connections to the others go, for the network map.
    links: Mutex<LinkTimes>,
    /// Whether this validator may sign, and what its operator should know.
    ready: AtomicBool,
    trouble: Mutex<Option<String>>,
}

/// Fetches the current epoch's work shares from the other validators and
/// takes the ones this validator lacks, checking them on its spare cores in
/// the background. A validator started partway through an epoch, after a
/// restart or a move, so holds the whole epoch's shares well before the
/// close, instead of checking the missed ones one by one when it closes.
/// A validator that starts behind, still on an hour the others have closed,
/// asks again once it has caught up with them.
fn catch_up_shares(shared: Arc<Shared>, me: Option<u16>, name: &str, log: bool) {
    thread::sleep(Duration::from_secs(5));
    for _ in 0..3 {
        let Some(later) = catch_up_once(&shared, me, name, log) else { return };
        let waited = Instant::now();
        while shared.committee().epoch() < later {
            if shared.stopping.load(Ordering::SeqCst) || waited.elapsed() > Duration::from_secs(600) {
                return;
            }
            thread::sleep(Duration::from_secs(1));
        }
    }
}

/// One pass of `catch_up_shares` for the hour this validator is on. Gives
/// the hour the others are on, if they are already past it.
fn catch_up_once(shared: &Arc<Shared>, me: Option<u16>, name: &str, log: bool) -> Option<u64> {
    let committee = shared.committee();
    let epoch = committee.epoch();
    let math = committee.work().math(epoch);
    let seed = *shared.seed.read().unwrap();
    if math != Math::RandomX {
        return None;
    }
    // One core fewer than at a close: shares keep arriving meanwhile.
    let threads = orien_ledger::work::spare_cores().saturating_sub(1).max(1);
    let target = committee.work().target;
    let mut taken = 0usize;
    // What was taken from one is not looked at again when the next sends it.
    let mut had = std::collections::HashSet::new();
    let outcome = gather_shares(
        &committee,
        me,
        |member, after| {
            if shared.stopping.load(Ordering::SeqCst) || *shared.seed.read().unwrap() != seed {
                return Page::Stop;
            }
            let request = Request::Shares { epoch, after, max: SHARES_ASKED as u32 };
            match rpc(&member.address, &request, Duration::from_secs(30)) {
                Ok(Response::Shares { epoch, shares }) => Page::Shares(epoch, shares),
                _ => Page::None,
            }
        },
        |shares| {
            let new: Vec<Share> = shares.iter().filter(|share| !had.contains(*share)).copied().collect();
            for some in new.chunks(256) {
                orien_ledger::work::judge_many(math, &seed, some, threads);
                if !some.iter().all(|share| share.counts(math, &seed, target)) {
                    return Taken::Junk;
                }
                for share in some {
                    match shared.finish(shared.handle(Request::SubmitShare(*share), None)) {
                        Response::Share { fresh: true } => taken += 1,
                        Response::Closing => return Taken::Stop,
                        _ => {}
                    }
                    had.insert(*share);
                }
            }
            Taken::All
        },
    );
    if log && taken > 0 {
        println!("[{name}] caught up on {taken} work share(s) of epoch {epoch} from the other validators");
    }
    match outcome {
        Gathered::Behind(later) => Some(later),
        Gathered::Done | Gathered::Stopped => None,
    }
}

/// How many shares each question of `gather_shares` asks for.
const SHARES_ASKED: usize = 10_000;

/// What a validator answered when asked for shares.
enum Page {
    /// The epoch it is on, and the shares it holds past those it was asked to
    /// go on from.
    Shares(u64, Vec<Share>),
    /// Nothing of use.
    None,
    /// There is no more need to ask.
    Stop,
}

/// What became of shares a validator sent.
enum Taken {
    All,
    /// One of them does not count.
    Junk,
    /// This validator takes no more shares this epoch.
    Stop,
}

#[derive(Debug, PartialEq, Eq)]
enum Gathered {
    Done,
    Stopped,
    /// The others are past this validator's epoch, on this one at least.
    Behind(u64),
}

/// Whether validators with `stake` between them, `count` of them, are enough
/// to take their word: more than a third of the stake, so that at least one
/// of them is honest, and never one validator alone unless it is the only
/// other one.
fn enough_to_believe(committee: &Committee, count: usize, stake: u128) -> bool {
    3 * stake > committee.total_stake() as u128 && count >= 2.min(committee.members().len().saturating_sub(1))
}

/// Asks the other validators, one after another, for the shares of the
/// committee's epoch, and hands them to `take`. No single validator ends this,
/// whatever it answers: it goes on until enough of them have sent everything
/// they hold, or have said that the epoch is over.
fn gather_shares(
    committee: &Committee,
    me: Option<u16>,
    mut ask: impl FnMut(&orien_ledger::Member, Option<Share>) -> Page,
    mut take: impl FnMut(&[Share]) -> Taken,
) -> Gathered {
    let epoch = committee.epoch();
    let (mut complete, mut complete_stake) = (0, 0u128);
    let (mut ahead, mut ahead_stake) = (Vec::new(), 0u128);
    for (index, member) in committee.members().iter().enumerate() {
        if Some(index as u16) == me {
            continue;
        }
        let (mut after, mut read) = (None::<Share>, 0u64);
        loop {
            let (theirs, shares) = match ask(member, after) {
                Page::Shares(theirs, shares) => (theirs, shares),
                Page::None => break,
                Page::Stop => return Gathered::Stopped,
            };
            if theirs > epoch {
                ahead.push(theirs);
                ahead_stake += member.stake as u128;
                break;
            }
            if theirs != epoch {
                break;
            }
            // Shares come in rising order, no more than were asked for, and
            // every one a validator holds counts. One that sends anything
            // else could go on for ever: the next one is asked instead.
            let rising = shares.first().is_none_or(|first| after.is_none_or(|after| after < *first))
                && shares.windows(2).all(|pair| pair[0] < pair[1]);
            read += shares.len() as u64;
            if !rising || shares.len() > SHARES_ASKED || read > MAX_SHARES {
                break;
            }
            match take(&shares) {
                Taken::All => {}
                Taken::Junk => break,
                Taken::Stop => return Gathered::Stopped,
            }
            // Fewer than were asked for are the last it has.
            if shares.len() < SHARES_ASKED {
                complete += 1;
                complete_stake += member.stake as u128;
                break;
            }
            after = shares.last().copied();
        }
        if enough_to_believe(committee, ahead.len(), ahead_stake) {
            // The lowest: a made-up one far ahead would be waited for in vain.
            return Gathered::Behind(ahead.into_iter().min().unwrap_or(epoch));
        }
        if enough_to_believe(committee, complete, complete_stake) {
            break;
        }
    }
    Gathered::Done
}

/// Opens the current epoch's share log, putting the shares already in it
/// into `shares` and what checking each found back in the remembered
/// judgments, as if they had just arrived.
fn open_share_log(epochs: &Epochs, seed: &Hash32, durable: bool, shares: &mut BTreeSet<Share>) -> io::Result<Journal> {
    let (log, records) = Journal::open(&epochs.shares(), durable)?;
    for record in records {
        if let Ok((share, number)) = borsh::from_slice::<(Share, u64)>(&record) {
            orien_ledger::work::remember(seed, &share, number);
            shares.insert(share);
        }
    }
    Ok(log)
}

/// The most evidence of owners signing twice that one statement carries, in
/// bytes: about 55 accounts. A proposal holds every validator's statement and
/// has to fit in one frame beside the epoch's work shares, also with 33
/// validators.
const MOST_EVIDENCE: usize = 256 << 10;

/// The pairs of orders a validator shows in its statement for `epoch`, by
/// account: all of them, or as many as fit. The rest is kept for the next
/// epochs. Which go first is different for every validator and every epoch,
/// so together they show more, and no account is passed over for good.
fn evidence_to_show(epoch: u64, validator: u16, mut pairs: Vec<(SignedOrder, SignedOrder)>) -> Vec<(SignedOrder, SignedOrder)> {
    let place = |account: &AccountId| {
        let mut seen = std::collections::hash_map::DefaultHasher::new();
        std::hash::Hash::hash(&(epoch, validator, account.as_bytes()), &mut seen);
        std::hash::Hasher::finish(&seen)
    };
    pairs.sort_by_cached_key(|(first, _)| place(&first.order.from));
    let mut room = MOST_EVIDENCE;
    pairs.retain(|pair| {
        let size = borsh::object_length(pair).expect("writing to memory cannot fail");
        let fits = size <= room;
        if fits {
            room -= size;
        }
        fits
    });
    pairs.sort_by_key(|(first, _)| first.order.from);
    pairs
}

/// The most work shares a validator takes in one epoch: about 2 MB in its
/// statement at 8 bytes a share, and about 4 MB in a proposal, where each
/// share is written once with a mark of which statements hold it.
const MAX_SHARES: u64 = 250_000;

/// How many addresses one validator's name may stand for. Each has room and
/// connections of its own here, so a name with hundreds would have hundreds of
/// times a validator's share. A validator is at one, or at two with IPv6.
const ADDRESSES_PER_NAME: usize = 4;

/// How often the validators' names are looked up again.
const LOOK_UP_EVERY: Duration = Duration::from_secs(30);

/// Keeps `validator_ips` up to date with the names the current validators
/// are reached at, until the node stops.
fn look_up_validators(shared: Arc<Shared>) {
    use std::net::ToSocketAddrs;
    while !shared.stopping.load(Ordering::SeqCst) {
        let addresses: Vec<String> = shared
            .committee()
            .members()
            .iter()
            .map(|member| member.address.clone())
            .filter(|address| address.parse::<SocketAddr>().is_err())
            .collect();
        let mut found = std::collections::HashSet::new();
        for address in addresses {
            if let Ok(resolved) = address.to_socket_addrs() {
                found.extend(resolved.map(|address| address.ip().to_canonical()).take(ADDRESSES_PER_NAME));
            }
        }
        *shared.validator_ips.write().unwrap() = found;
        let slept = Instant::now();
        while slept.elapsed() < LOOK_UP_EVERY && !shared.stopping.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(200));
        }
    }
}

/// How many RandomX shares this validator checks at once, so checking never
/// takes every processor. More wait their turn, for up to `SHARE_WAIT`.
/// Half the processors: on the launch seats' six cores, four checks at once
/// each took four times as long as one alone, so four were no faster and
/// left voting nothing (orien-3, 13 December 2026).
fn share_checks() -> usize {
    thread::available_parallelism().map_or(1, |n| n.get() / 2).max(1)
}
/// Well under the five seconds a miner waits for an answer. A miner that
/// gives up on an answer drops the connection and sends the share again on
/// a new one, while this validator still checks the first: once it fell
/// behind, every miner doing that kept it behind (orien-3, 13 December
/// 2026, with twelve times the connections of the other seats). Told it is
/// busy, a miner keeps its connection and the share still counts through
/// the other validators.
const SHARE_WAIT: Duration = Duration::from_secs(1);

/// How many checks that failed, less those that held, an address may have
/// against it before its next shares are refused unchecked for a while.
const FALSE_SHARES: u32 = 8;
/// The longest such a refusal lasts. The first is a second, and each false
/// share after it doubles the next.
const LONGEST_REFUSAL: Duration = Duration::from_secs(60);
/// False shares are held against nobody this soon after an epoch began:
/// miners hear of it a little later, and send their last shares for the one
/// before.
const NEW_SEED_GRACE: Duration = Duration::from_secs(120);
/// How many turns an address with many good shares gets, at most, for each
/// one of a known address with hardly any.
const MOST_WEIGHT: u64 = 32;

/// Shares out the turns at checking work shares.
///
/// While a turn is free, whoever asks has it. When all are taken, every
/// other turn goes to the known addresses, if any of them is waiting: those
/// with a share that was checked here and held this epoch, and the
/// validators, which pass on the shares others found. The turns between go to
/// the rest, so that however many new addresses keep coming, they take no
/// more than half.
///
/// Within each of the two, turns go round the waiting addresses rather than
/// the waiting connections, so that one address with hundreds of connections
/// cannot crowd out the rest. A mining farm is one address too: every good
/// share of its gives it more turns for each of a newer miner's, up to
/// `MOST_WEIGHT`.
struct ShareTurns {
    at_once: usize,
    turns: Mutex<Turns>,
}

#[derive(Default)]
struct Turns {
    checking: usize,
    /// Those waiting for a turn, by address, in the order they came.
    waiting: HashMap<IpAddr, VecDeque<(u64, oneshot::Sender<()>)>>,
    came: u64,
    /// The turn given last, on the scale of `Record::due`: among the
    /// addresses that are not known, and among those that are.
    clocks: [u64; 2],
    /// Whether the turn given last went to a known address.
    last_known: bool,
    /// What each address has sent this epoch.
    records: HashMap<IpAddr, Record>,
    /// The epoch's seed, and when the first share came under it.
    seed: Option<(Hash32, Instant)>,
}

#[derive(Default)]
struct Record {
    /// It is an address of one of the validators.
    validator: bool,
    /// When its next turn is due. Each turn moves it on, by less the more
    /// good shares it has sent.
    due: u64,
    good: u64,
    bad: u32,
    refused_until: Option<Instant>,
}

impl Record {
    fn known(&self) -> bool {
        self.validator || self.good > 0
    }

    /// Makes a change that may move this address in among the known ones or
    /// out from among them. It joins the others there as one that has had no
    /// turn yet: the two do not share a scale.
    fn change(&mut self, change: impl FnOnce(&mut Record)) {
        let before = self.known();
        change(self);
        if self.known() != before {
            self.due = 0;
        }
    }
}

impl Turns {
    /// Starts everyone's record afresh with a new epoch.
    fn under(&mut self, seed: &Hash32, now: Instant) {
        if self.seed.is_none_or(|(known, _)| known != *seed) {
            self.seed = Some((*seed, now));
            self.records.clear();
            self.clocks = [0; 2];
        }
    }

    fn give(&mut self, from: IpAddr) {
        let record = self.records.entry(from).or_default();
        let known = record.known();
        let clock = &mut self.clocks[usize::from(known)];
        *clock = record.due.max(*clock);
        record.due = *clock + MOST_WEIGHT / (1 + record.good).min(MOST_WEIGHT);
        self.last_known = known;
        self.checking += 1;
    }

    /// The waiting address whose turn is next. The known addresses and the
    /// rest take it in turns while both are waiting. Among either, it is the
    /// one due first, and of those the one that has waited longest.
    fn next(&self) -> Option<IpAddr> {
        self.waiting
            .iter()
            .filter_map(|(from, queue)| {
                let (known, due) = self.records.get(from).map_or((false, 0), |record| (record.known(), record.due));
                let due = due.max(self.clocks[usize::from(known)]);
                Some((known == self.last_known, due, queue.front()?.0, *from))
            })
            .min()
            .map(|(_, _, _, from)| from)
    }

    /// Gives every free turn to whoever is next.
    fn pass_on(&mut self, at_once: usize) {
        while self.checking < at_once {
            let Some(from) = self.next() else { return };
            let queue = self.waiting.get_mut(&from).expect("it is waiting");
            let (_, waiter) = queue.pop_front().expect("it is waiting");
            if queue.is_empty() {
                self.waiting.remove(&from);
            }
            if waiter.send(()).is_ok() {
                self.give(from);
            }
        }
    }
}

/// A turn at checking a share, given back when dropped.
struct ShareTurn<'a>(&'a ShareTurns);

impl Drop for ShareTurn<'_> {
    fn drop(&mut self) {
        let mut turns = self.0.lock();
        turns.checking -= 1;
        turns.pass_on(self.0.at_once);
    }
}

impl ShareTurns {
    fn new(at_once: usize) -> ShareTurns {
        ShareTurns { at_once, turns: Mutex::new(Turns::default()) }
    }

    fn lock(&self) -> MutexGuard<'_, Turns> {
        self.turns.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Waits for a turn for a share from `from`, which is a validator's
    /// address or not, for at most `patience`. None if none came, or `from`
    /// is being refused.
    async fn wait(&self, from: IpAddr, validator: bool, seed: &Hash32, patience: Duration) -> Option<ShareTurn<'_>> {
        let (place, mut turn) = {
            let mut turns = self.lock();
            let now = Instant::now();
            turns.under(seed, now);
            if validator {
                turns.records.entry(from).or_default().change(|record| record.validator = true);
            }
            if turns.records.get(&from).and_then(|record| record.refused_until).is_some_and(|until| now < until) {
                return None;
            }
            if turns.checking < self.at_once && turns.waiting.is_empty() {
                turns.give(from);
                return Some(ShareTurn(self));
            }
            let (waiter, turn) = oneshot::channel();
            turns.came += 1;
            let place = turns.came;
            turns.waiting.entry(from).or_default().push_back((place, waiter));
            (place, turn)
        };
        match tokio::time::timeout(patience, &mut turn).await {
            Ok(Ok(())) => return Some(ShareTurn(self)),
            // Its place was dropped: it is refused.
            Ok(Err(_)) => return None,
            Err(_) => {}
        }
        let mut turns = self.lock();
        if let Some(queue) = turns.waiting.get_mut(&from) {
            queue.retain(|(other, _)| *other != place);
            if queue.is_empty() {
                turns.waiting.remove(&from);
            }
        }
        // It may have come just as this one gave up.
        turn.try_recv().is_ok().then(|| ShareTurn(self))
    }

    /// Notes whether a share from `from` that took a turn held.
    fn checked(&self, from: IpAddr, seed: &Hash32, held: bool) {
        let mut turns = self.lock();
        let now = Instant::now();
        let Some(since) = turns.seed.filter(|(known, _)| known == seed).map(|(_, since)| since) else { return };
        let record = turns.records.entry(from).or_default();
        if held {
            record.change(|record| record.good += 1);
            record.bad = record.bad.saturating_sub(1);
            return;
        }
        if now.duration_since(since) < NEW_SEED_GRACE {
            return;
        }
        record.bad = record.bad.saturating_add(1);
        if record.bad >= FALSE_SHARES {
            record.change(|record| record.good = 0);
            let refusal = Duration::from_secs(1 << (record.bad - FALSE_SHARES).min(10)).min(LONGEST_REFUSAL);
            record.refused_until = Some(now + refusal);
            // Those already waiting are refused with it: dropping their
            // places tells them.
            turns.waiting.remove(&from);
        }
    }
}

fn stopped() -> Response {
    Response::Unavailable("validator is stopping".into())
}

/// Whether a closing message carries the signatures it should. Checked
/// before the message is handed to the core, so that junk costs the core
/// nothing.
fn genuine(committee: &Committee, message: &Message) -> bool {
    match message {
        Message::Statement(signed) => close::verify_statement(committee, signed),
        Message::Ballot(signed) => close::verify_ballot(committee, signed),
        Message::Proposal(signed) => close::verify_proposal(committee, signed),
        Message::Decided(decided) => close::verify_decided(committee, decided).is_ok(),
    }
}

impl Shared {
    /// Writes to the log that this validator cannot catch up from the one at
    /// `address` because its state is larger than is taken. It is asked again
    /// every round, so this is said once in a while only.
    fn say_too_large(&self, address: &str, epoch: u64, size: u64, largest: u64) {
        {
            let mut said = self.too_large_said.lock().unwrap();
            if said.get(address).is_some_and(|said| said.elapsed() < SAY_TOO_LARGE_EVERY) {
                return;
            }
            said.insert(address.to_string(), Instant::now());
        }
        eprintln!("[{}] {}", self.name, too_large(address, epoch, size, largest));
    }

    /// Whether one of the current validators is reached at this address.
    fn is_validator(&self, from: IpAddr) -> bool {
        self.committee()
            .members()
            .iter()
            .any(|m| m.address.parse::<SocketAddr>().is_ok_and(|address| address.ip().to_canonical() == from))
            || self.validator_ips.read().unwrap().contains(&from)
    }

    /// Hands the core a command and waits for its answer. `None` means the
    /// node is stopping.
    async fn ask<T>(&self, command: impl FnOnce(Reply<T>) -> Command) -> Option<T> {
        let (reply, answer) = oneshot::channel();
        self.commands.send(command(reply)).ok()?;
        answer.await.ok()
    }

    /// Waits for `work`, on one of this validator's own threads. Never on a
    /// worker.
    fn finish<T>(&self, work: impl Future<Output = T>) -> T {
        self.workers.block_on(work)
    }

    /// Does work that takes a processor for a while, for a request from
    /// `from`: on another thread, when its turn comes. This validator's own
    /// is done at once, on the thread that asks.
    async fn compute<T: Send + 'static>(
        self: &Arc<Shared>,
        from: Option<IpAddr>,
        work: impl FnOnce(&Shared) -> T + Send + 'static,
    ) -> T {
        let Some(from) = from else { return work(self) };
        let shared = self.clone();
        self.processors.run(from, self.is_validator(from), move || work(&shared)).await
    }

    fn admission(&self) -> MutexGuard<'_, Admission> {
        self.admission.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn committee(&self) -> Arc<Committee> {
        self.committee.read().unwrap().clone()
    }

    /// Notes whether the validator at `address` answered a wallet's
    /// question just now (see `check_like_a_wallet`).
    fn heard_from(&self, address: &str, answered: bool) {
        let mut failing = self.failing.lock().unwrap();
        if answered {
            failing.remove(address);
        } else {
            failing.entry(address.to_string()).or_insert_with(Instant::now);
        }
    }

    /// The staked validators of `committee` that have not answered as they
    /// would answer a wallet, at the address their stake names, for as long
    /// as this validator's patience lasts, by their place in the list. That address is the one wallets
    /// and miners are given, so a validator that cannot be reached there is
    /// no use to them, however well it votes. Launch seats are never among
    /// them: they earn nothing to begin with.
    fn unreached(&self, committee: &Committee) -> BTreeSet<u16> {
        let failing = self.failing.lock().unwrap();
        committee
            .members()
            .iter()
            .enumerate()
            .filter(|(_, member)| member.seat.is_none() && member.account.is_some())
            .filter(|(_, member)| failing.get(&member.address).is_some_and(|since| since.elapsed() >= self.reach_patience))
            .map(|(place, _)| place as u16)
            .collect()
    }

    /// Answers `request`, sent from `from`, or by this validator itself.
    async fn handle(self: &Arc<Shared>, request: Request, from: Option<IpAddr>) -> Response {
        match request {
            Request::SubmitOrder(signed) => {
                let network = *self.committee().network();
                let checked = self.compute(from, move |_| {
                    let digest = signed.order.digest(&network);
                    let signed_by = signed.signature.signed_by(&digest).ok_or(Reject::BadSignature)?;
                    match signed.order.stake_proof_holds(&network) {
                        true => Ok((signed, digest, signed_by)),
                        false => Err(Reject::BadValidator),
                    }
                });
                match checked.await {
                    Ok((signed, digest, signed_by)) => {
                        self.ask(|reply| Command::Order { signed, digest, signed_by, reply }).await.unwrap_or_else(stopped)
                    }
                    Err(reject) => Response::Rejected(reject),
                }
            }
            Request::SubmitCertificate(certificate) => {
                self.ingest(certificate, false, from).await.unwrap_or_else(stopped)
            }
            Request::Confirm(certificate) => self.ingest(certificate, true, from).await.unwrap_or_else(stopped),
            Request::SubmitShare(share) => {
                // A RandomX share takes milliseconds to check: that is done
                // before the core hears of it, a few at a time, so the
                // validator's main work never waits on it and a flood of
                // false shares only slows the shares.
                let committee = self.committee();
                let math = committee.work().math(committee.epoch());
                if math == Math::RandomX {
                    let seed = *self.seed.read().unwrap();
                    match self.check_share(share, math, seed, committee.work().target, from).await {
                        Some(true) => {}
                        Some(false) => return Response::Invalid("not a work share for this epoch".into()),
                        None => {
                            return Response::Unavailable("busy checking shares; send it again in a moment".into());
                        }
                    }
                }
                self.ask(|reply| Command::Share { share, reply }).await.unwrap_or_else(stopped)
            }
            Request::Close { epoch, message } => {
                let committee = self.committee();
                if epoch != committee.epoch() {
                    return Response::Epoch(committee.epoch());
                }
                let checked = self.compute(from, move |_| genuine(&committee, &message).then_some(message));
                if let Some(message) = checked.await {
                    let _ = self.ask(|reply| Command::Close { epoch, message, reply }).await;
                }
                Response::Received
            }
            // The core has no part in this.
            Request::Links { from } => Response::Links(self.links.lock().unwrap().since(from, unix_now())),
            request => self.ask(|reply| Command::Query { request, reply }).await.unwrap_or_else(stopped),
        }
    }

    /// Whether `share` counts. `None` if its turn to be checked did not come
    /// in time, or its sender is being refused.
    async fn check_share(
        &self,
        share: Share,
        math: Math,
        seed: Hash32,
        target: u64,
        from: Option<IpAddr>,
    ) -> Option<bool> {
        let counts = move || share.counts(math, &seed, target);
        let Some(from) = from else { return Some(counts()) };
        // One already checked, as most are once another validator has passed
        // it on, costs nothing, and so does a copy of one being checked right
        // now: it waits for that answer without taking a turn. A new one
        // waits its turn.
        while orien_ledger::work::judging(&seed, &share) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        if orien_ledger::work::judged(math, &seed, &share).is_some() {
            return Some(counts());
        }
        let sender = sender_of(from);
        let _turn = self.share_turns.wait(sender, self.is_validator(from), &seed, SHARE_WAIT).await?;
        let counted = front::on_its_own_thread(counts).await;
        self.share_turns.checked(sender, &seed, counted);
        Some(counted)
    }

    /// Verifies a certificate and applies it, signing a confirmation if
    /// `confirm` asks for one. `None` means the node is stopping.
    async fn ingest(
        self: &Arc<Shared>,
        certificate: Certificate,
        confirm: bool,
        sender: Option<IpAddr>,
    ) -> Option<Response> {
        let committee = self.committee();
        // Votes count only in the epoch they were cast in.
        if certificate.epoch != committee.epoch() {
            return Some(Response::Epoch(committee.epoch()));
        }
        let (from, seq) = (certificate.order.from, certificate.order.seq);
        let digest = certificate.order.digest(committee.network());
        // Told apart from a good one by counting: no certificate that holds
        // up is refused here.
        if !committee.plausible_votes(&certificate.votes) {
            return Some(Response::Invalid("a certificate holds at most one vote from each validator".into()));
        }
        // Every vote handed over is looked at for cheating, even in a
        // certificate that turns out to be no good. The signatures are
        // checked first: the core hears only of votes that validators really
        // cast.
        let voters = committee.clone();
        let (certificate, votes, reused) = self
            .compute(sender, move |shared| {
                let (votes, reused) = genuine_votes(&voters, &shared.key_uses, &digest, &certificate.votes);
                (certificate, votes, reused)
            })
            .await;
        // A vote with a key of its own that this validator has no record of
        // using says that its records are old.
        let (own, unknown_from) = *self.own_votes.lock().unwrap();
        let place = place_of(&self.committee(), &own);
        let unknown = votes.iter().filter(|vote| Some(vote.validator) == place && vote.signature.leaf >= unknown_from);
        if let Some(leaf) = unknown.map(|vote| vote.signature.leaf).max() {
            let _ = self.commands.send(Command::OwnVote { epoch: certificate.epoch, root: own, leaf });
        }
        let needed = self.ask(|reply| Command::Needs { from, seq, reply }).await?;
        // While nothing is applied under that number, there is no other
        // order for the votes to be at odds with. This waits for the core,
        // so each connection has one thing in its queue at most.
        if !reused.is_empty() || (!needed && !votes.is_empty()) {
            let (epoch, order) = (certificate.epoch, certificate.order.clone());
            self.ask(|reply| Command::Seen { epoch, order, votes, reused, reply }).await?;
        }
        if !needed {
            // That payment number is already applied here.
            if confirm {
                let order = certificate.order;
                return self.ask(|reply| Command::Confirm { order, digest, reply }).await;
            }
            // Say so only if it was this same order.
            let request = Request::GetCertificate { account: from, seq };
            let stored = self.ask(|reply| Command::Query { request, reply }).await?;
            return Some(match stored {
                Response::Certificate(Some(existing)) if existing.order == certificate.order => {
                    Response::Applied { fresh: false }
                }
                _ => Response::Invalid("a different payment is already final under that number".into()),
            });
        }
        let checked = self.compute(sender, move |_| {
            committee.verify_certificate(&certificate).map_err(|error| error.to_string())?;
            let signed_by = certificate
                .signature
                .signed_by(&digest)
                .ok_or("the owner's signature in this certificate is malformed")?;
            match certificate.order.stake_proof_holds(committee.network()) {
                true => Ok((certificate, signed_by)),
                false => Err(String::from("the validator named did not sign for this stake")),
            }
        });
        match checked.await {
            Ok((certificate, signed_by)) => {
                self.ask(|reply| Command::Certificate { certificate, digest, signed_by, confirm, reply }).await
            }
            Err(fault) => Some(Response::Invalid(fault)),
        }
    }
}

/// A vote or a confirmation waiting for the current batch to be signed.
struct Waiting {
    payment: (AccountId, u64),
    /// The item that goes into the batch: an order's digest for a vote, the
    /// confirmation item of that digest for a confirmation.
    digest: Hash32,
    confirmation: bool,
    replies: Vec<Reply<Response>>,
    /// The order to write to disk with this batch. `None` when it is
    /// already there from before a restart.
    record: Option<SignedOrder>,
}

#[allow(clippy::large_enum_variant)]
enum Issued {
    /// Position in the batch being gathered.
    Queued(usize),
    Signed(Vote),
}

/// The confirmation signed for an account's latest payment, kept so that a
/// repeated request gets the same one back and costs no further key. The
/// signature is shared by every confirmation of its batch.
struct Confirmed {
    seq: u64,
    batch_path: merkle::Path,
    signature: Arc<TreeSignature>,
}

/// Whether a recorded vote still binds: its payment number is the account's
/// next, or a later one, and it is signed with the key the account requires.
/// A number that a checkpoint cancelled is free again.
fn binds(state: &State, network: &Hash32, signed: &SignedOrder) -> bool {
    let order = &signed.order;
    let current = state.seq(&order.from);
    order.seq > current
        || (order.seq == current && signed.signed_by(network).is_some_and(|by| state.authorizes(order, &by)))
}

/// Keeps a signed order as the account's unfinished payment, unless one
/// with an earlier number is held already: that one has to finish first.
/// Of two under the same number, the one recorded later is kept.
fn hold(unfinished: &mut HashMap<AccountId, SignedOrder>, signed: SignedOrder) {
    match unfinished.get(&signed.order.from) {
        Some(held) if held.order.seq < signed.order.seq => {}
        _ => {
            unfinished.insert(signed.order.from, signed);
        }
    }
}

/// Makes the vote promised under each unfinished payment's number the vote
/// for that payment.
fn promise(state: &mut State, network: &Hash32, unfinished: &HashMap<AccountId, SignedOrder>) {
    for signed in unfinished.values() {
        let order = &signed.order;
        state.restore_lock(order.from, order.seq, order.digest(network));
    }
}

/// Signs `items` as one batch with one one-time key. Used for the messages
/// that close an epoch, which may draw on the keys held back from payments.
fn sign_batch(
    tree: &KeyTree,
    leaves: &mut LeafCounter,
    committee: &Committee,
    index: u16,
    items: &[Hash32],
) -> Option<Vec<Vote>> {
    let leaf = leaves.take().ok()??;
    Some(sign_items(tree, leaf, committee, index, items))
}

/// Signs `items` as one batch with key number `leaf`.
fn sign_items(tree: &KeyTree, leaf: u32, committee: &Committee, index: u16, items: &[Hash32]) -> Vec<Vote> {
    let batch = merkle::Tree::build(items);
    let signature = tree.sign_with_leaf(leaf, committee.batch_message(&batch.root()).as_bytes());
    let votes = (0..items.len())
        .map(|place| Vote { validator: index, batch_path: batch.path(place), signature: signature.clone() });
    votes.collect()
}

/// What a validator outside this epoch's list says when asked to vote.
const NOT_IN_THE_LIST: &str = "this validator is not one of this epoch's validators";

/// A validator's place in an epoch's list, found by the key tree it signs
/// with. Stakes can move it from one epoch to the next, or out of the list.
fn place_of(committee: &Committee, root: &Hash32) -> Option<u16> {
    committee.members().iter().position(|member| member.root == *root).map(|place| place as u16)
}

struct Core {
    name: String,
    /// See `NodeConfig::exit_on_fault`.
    exit_on_fault: bool,
    /// Its place in this epoch's list of validators, or `None` while it is
    /// not one of them: it then follows the network and signs nothing.
    index: Option<u16>,
    /// The validators of the current epoch.
    committee: Committee,
    /// The same, where connection threads read it.
    committee_cell: Arc<RwLock<Arc<Committee>>>,
    seed_cell: Arc<RwLock<Hash32>>,
    /// Tells the threads that talk to other validators that a close is on.
    closing: Arc<AtomicBool>,
    tree: KeyTree,
    leaves: LeafCounter,
    /// The last proof given that this validator backs a stake, to answer the
    /// same question again without signing (see `Core::stake_proof`).
    stake_proof: Option<(AccountId, Validator, TreeSignature)>,
    /// See `NodeConfig::updates_itself`.
    updates_itself: bool,
    /// A key tree built to replace `tree`, with its secret. It is named in
    /// this validator's closing statements until a checkpoint adopts it.
    next_key: Option<(ValidatorKey, KeyTree)>,
    /// True while a replacement tree is being built.
    building_key: bool,
    /// Whether it may sign, and what it knows of its records being old (see
    /// `restored`).
    signing: Signing,
    outdated: Option<Outdated>,
    outdated_said: Option<Instant>,
    /// The new tree a validator with old records names in its statement, and
    /// whether it was made since this validator started. One from before may
    /// be in another copy's hands too, and is not named again.
    fresh_key: Option<(ValidatorKey, KeyTree)>,
    fresh_made: bool,
    /// The epoch in which it makes that statement next, and when.
    speaks: Option<(u64, u64)>,
    /// The key for that statement, while it is being signed.
    recovery_key: Option<u32>,
    /// The epoch in which it last asked whether it is alone at its address,
    /// and the answer once it is here.
    alone: Option<(u64, Option<bool>)>,
    /// The highest count in a note of its own that each other validator, by
    /// address, has shown it for one of its key trees, where that is ahead of
    /// its records.
    notes: HashMap<(String, Hash32), u32>,
    told: Told,
    vouch_patience: Duration,
    data_dir: PathBuf,
    epochs: Epochs,
    epoch_seconds: u64,
    epoch_payments: u64,
    /// The checkpoint that closed the epoch before this one, or the network
    /// id in the first epoch, and its time.
    previous: Hash32,
    previous_time: u64,
    /// The state this epoch started from: what the last checkpoint fixed.
    start: State,
    /// Proofs of accounts against that state, built on first use.
    proofs: Option<Proofs>,
    /// The staked validators in that state, worked out on first use.
    operators: Option<Vec<orien_ledger::Operator>>,
    state: State,
    certs: CertLog,
    /// The payments applied in this epoch, in order: each order, its
    /// digest, and where to find it by digest.
    applied: Vec<Order>,
    digests: Vec<Hash32>,
    held: HashMap<Hash32, u32>,
    /// A running commitment to `digests`.
    pin: Pin,
    closer: Closer,
    pace: Pace,
    /// When closing work was last looked at.
    tended: Instant,
    /// When this node last warned that it runs a release older than an
    /// upgrade the network has noted needs (see `warn_if_behind`).
    lag_warned: Option<Instant>,
    /// The decided checkpoint of this epoch is on disk.
    checkpoint_saved: bool,
    /// Where to send what this validator says: one queue per other validator.
    /// A queue of messages to each other validator of this epoch, by
    /// address. Refreshed at every checkpoint: a validator that joins is
    /// added, and one that leaves is dropped, which ends its threads.
    /// Closing messages and payments to pass on, by other validator.
    peers: HashMap<String, Sender<Request>>,
    /// Work shares to pass on, by other validator: their own queue and
    /// connection, so that a busy hour's shares never hold up a closing
    /// message.
    share_peers: HashMap<String, Sender<Share>>,
    shared: Arc<Shared>,
    sync_interval: Duration,
    /// Proof, checked, that validators of this epoch cheated, and who.
    cheats: Vec<Cheat>,
    caught: Vec<u16>,
    /// Work shares taken this epoch.
    shares: BTreeSet<Share>,
    /// The release this validator runs and the upgrades it announces, named
    /// in its statements once the network notes releases.
    release: Release,
    /// The same shares on disk, each with what checking it found, so that
    /// a restart forgets none of them and checks none again.
    share_log: Journal,
    commands: Sender<Command>,
    orders: OrderLog,
    /// The signed order behind each vote for a payment that is not final
    /// yet: at most one per account. Anyone may ask for it, so that a
    /// payment its owner signed can be finished from anywhere.
    unfinished: HashMap<AccountId, SignedOrder>,
    /// A second, different order signed with an account's current key under
    /// its current number. With the order in `unfinished` it is proof that
    /// the owner signed twice.
    conflicts: HashMap<AccountId, SignedOrder>,
    conflict_log: OrderLog,
    /// Each account's incoming history, epoch by epoch.
    history: History,
    /// The state root, kept until the next payment changes the state.
    root: Option<Hash32>,
    key_reserve: u32,
    batch: Vec<Waiting>,
    deadline: Instant,
    /// Votes given for payments that are not final yet, so a repeated
    /// request gets the same vote back.
    issued: HashMap<(AccountId, u64), Issued>,
    /// Confirmations in the batch being gathered, by position.
    confirming: HashMap<(AccountId, u64), usize>,
    confirmed: HashMap<AccountId, Confirmed>,
    window: Duration,
    max_batch: usize,
    /// True while requests are arriving faster than batches are written.
    hurry: bool,
    durable: bool,
    log: bool,
}

impl Core {
    fn run(mut self, commands: Receiver<Command>) {
        loop {
            self.tend();
            let command = if self.batch.is_empty() {
                // Requests that queued up while the last batch was being
                // written are a batch already. Waiting to gather more would
                // only add delay, so the next batch closes as soon as the
                // queue is empty. An idle validator waits the full window,
                // to let requests sent at the same moment share a signature.
                match commands.try_recv() {
                    Ok(command) => {
                        self.hurry = true;
                        command
                    }
                    Err(TryRecvError::Disconnected) => break,
                    Err(TryRecvError::Empty) => {
                        self.hurry = false;
                        match commands.recv_timeout(self.rest()) {
                            Ok(command) => command,
                            // Time to look at the clock and the closing work.
                            Err(RecvTimeoutError::Timeout) => continue,
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    }
                }
            } else if self.batch.len() >= self.max_batch {
                self.close_batch();
                continue;
            } else if self.hurry {
                match commands.try_recv() {
                    Ok(command) => command,
                    Err(TryRecvError::Disconnected) => break,
                    Err(TryRecvError::Empty) => {
                        self.close_batch();
                        continue;
                    }
                }
            } else {
                let now = Instant::now();
                if now >= self.deadline {
                    self.close_batch();
                    continue;
                }
                match commands.recv_timeout(self.deadline - now) {
                    Ok(command) => command,
                    Err(RecvTimeoutError::Timeout) => {
                        self.close_batch();
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            };
            match command {
                Command::Order { signed, digest, signed_by, reply } => {
                    self.on_order(signed, digest, signed_by, reply)
                }
                Command::Certificate { certificate, digest, signed_by, confirm, reply } => {
                    self.on_certificate(certificate, digest, signed_by, confirm, reply)
                }
                Command::Confirm { order, digest, reply } => self.on_confirm(order, digest, reply),
                Command::Needs { from, seq, reply } => {
                    let _ = reply.send(self.state.seq(&from) <= seq);
                }
                Command::Query { request, reply } => {
                    // Answering changes nothing but caches, so a bug in an
                    // answer costs only that answer, never the core.
                    let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.on_query(request)));
                    let _ = reply.send(answer.unwrap_or_else(|_| Response::Unavailable("that question failed here".into())));
                }
                Command::Close { epoch, message, reply } => {
                    if epoch == self.committee.epoch() {
                        let said = self.close_step(|closer, env| closer.on_message(message, env));
                        self.say(said);
                        self.look_for_own_messages();
                        self.tended = Instant::now() - Duration::from_secs(1);
                    }
                    let _ = reply.send(());
                }
                Command::Standing { reply } => {
                    let checking = matches!(self.signing, Signing::Checking(_));
                    let _ = reply.send(Standing {
                        epoch: self.committee.epoch(),
                        wanted: self.closer.wanted(Instant::now()),
                        needs_state: self.closer.decided().map(|decided| decided.checkpoint.state),
                        // A tree it has only just made is nobody's business
                        // before its statement names it.
                        asks_about: if checking { self.own_roots() } else { vec![self.tree.root()] },
                        checking,
                    });
                }
                Command::Log { statement, orders, reply } => {
                    let missing = self.close_step(|closer, env| closer.on_log(statement, orders, env));
                    let _ = reply.send(missing.unwrap_or_default());
                }
                Command::Snapshot { epoch, bytes } => self.on_snapshot(epoch, &bytes),
                Command::Jump { chain, bytes } => self.on_jump(chain, &bytes),
                Command::NextKey(key, tree) => {
                    self.building_key = false;
                    self.next_key = Some((key, *tree));
                }
                Command::FreshKey(key, tree) => {
                    self.building_key = false;
                    self.fresh_key = Some((key, *tree));
                    self.fresh_made = true;
                }
                Command::NoKey => self.building_key = false,
                Command::Read { epoch, address, marks } => self.on_read(epoch, address, marks),
                Command::OwnVote { epoch, root, leaf } => self.on_own_vote(epoch, root, leaf),
                Command::Alone { epoch, alone } => {
                    if self.alone == Some((epoch, None)) {
                        self.alone = Some((epoch, Some(alone)));
                    }
                }
                Command::Seen { epoch, order, votes, reused, reply } => {
                    self.on_seen(epoch, order, votes, reused);
                    let _ = reply.send(());
                }
                Command::Share { share, reply } => {
                    let _ = reply.send(self.on_share(share));
                }
                Command::Stop => break,
            }
        }
        if !self.batch.is_empty() {
            self.close_batch();
        }
    }

    /// Warns loudly, and again every ten minutes (every minute in the last
    /// hour), while this node runs a release older than an upgrade the
    /// network has noted needs: at the switch its validator drops out of
    /// the vote and earns nothing, and so do those staking behind it. An
    /// operator who turned automatic updates off sees it in the log.
    fn warn_if_behind(&mut self, now: Instant) {
        if !self.log {
            return;
        }
        let Some(lag) = self.state.versions().lag(self.release.version) else {
            self.lag_warned = None;
            return;
        };
        let epoch = self.committee.epoch();
        let starts_in = match lag {
            Lag::Coming { from, .. } => Some(
                self.previous_time
                    .saturating_add(from.saturating_sub(epoch).saturating_mul(self.epoch_seconds))
                    .saturating_sub(unix_now()),
            ),
            Lag::Begun { .. } => None,
        };
        let every = if starts_in.is_some_and(|left| left < 3_600) { 60 } else { 600 };
        if self.lag_warned.is_some_and(|said| now.saturating_duration_since(said) < Duration::from_secs(every)) {
            return;
        }
        self.lag_warned = Some(now);
        for line in lag_warning(lag, self.release.version, starts_in, self.index.is_some()) {
            eprintln!("[{}] {line}", self.name);
        }
    }

    /// How long the core may sleep when nothing arrives.
    fn rest(&self) -> Duration {
        let tick = if self.closer.busy() { Duration::from_millis(20) } else { Duration::from_millis(200) };
        match self.closer.next_wake() {
            Some(wake) => tick.min(wake.saturating_duration_since(Instant::now())),
            None => tick,
        }
    }

    /// Runs one step of the closer, lending it what it needs from here.
    fn close_step<R>(&mut self, step: impl FnOnce(&mut Closer, &mut Env) -> R) -> R {
        let hold = matches!(self.signing, Signing::Checking(_));
        let clear = matches!(self.signing, Signing::Clear);
        let mut recovery_key = self.recovery_key.take();
        let Core { closer, committee, start, previous, previous_time, tree, leaves, index, held, applied, shared, .. } =
            self;
        let (committee, tree, held, applied): (&Committee, &KeyTree, &HashMap<Hash32, u32>, &Vec<Order>) =
            (committee, tree, held, applied);
        // What miners report about reaching validators (see `reach`) has no
        // part in this: a route that fails between them says nothing about
        // the validator, and must not cost it the hour's pay.
        let unreached = shared.unreached(committee);
        // A validator outside the list is never asked to sign. One whose
        // records are old signs once, with the key set apart for it.
        let mut sign = |items: &[Hash32]| {
            let index = index.unwrap_or(u16::MAX);
            match recovery_key.take() {
                Some(leaf) => Some(sign_items(tree, leaf, committee, index, items)),
                None if clear => sign_batch(tree, leaves, committee, index, items),
                None => None,
            }
        };
        let order = |digest: &Hash32| held.get(digest).map(|place| &applied[*place as usize]);
        let mut env = Env {
            committee,
            start,
            previous: *previous,
            previous_time: *previous_time,
            now: Instant::now(),
            unix: unix_now(),
            sign: &mut sign,
            order: &order,
            unreached: &unreached,
            hold,
        };
        let done = step(closer, &mut env);
        // What the close has been through since the last step, in the log:
        // so that a slow close or a second round explains itself.
        for note in closer.take_notes() {
            if self.log {
                println!("[{}] closing  epoch {}: {note}", self.name, committee.epoch());
            }
        }
        self.watch_own_votes();
        done
    }

    /// Opens connections to every validator of this epoch it is not yet
    /// connected to, and drops those to validators that left.
    fn connect_peers(&mut self) {
        let own = self.tree.root();
        let wanted: Vec<String> = self
            .committee
            .members()
            .iter()
            .filter(|member| member.root != own)
            .map(|member| member.address.clone())
            .collect();
        self.peers.retain(|address, _| wanted.contains(address));
        self.share_peers.retain(|address, _| wanted.contains(address));
        self.notes.retain(|(address, _), _| wanted.contains(address));
        self.shared.links.lock().unwrap().keep(|address| wanted.iter().any(|wanted| wanted == address));
        for address in wanted {
            if self.peers.contains_key(&address) {
                continue;
            }
            let (shares, sending) = mpsc::channel();
            let pushing = address.clone();
            if essential(format!("{}-shares-{address}", self.name), self.exit_on_fault, move || {
                push_shares_to_peer(pushing, sending)
            })
            .is_ok()
            {
                self.share_peers.insert(address.clone(), shares);
            }
            let (queue, sending) = mpsc::channel();
            let pushing = address.clone();
            let spawned =
                essential(format!("{}-push-{address}", self.name), self.exit_on_fault, move || push_to_peer(pushing, sending));
            if spawned.is_err() {
                continue;
            }
            if !self.sync_interval.is_zero() {
                let (shared, interval, syncing) = (self.shared.clone(), self.sync_interval, address.clone());
                let _ = essential(format!("{}-sync-{address}", self.name), self.exit_on_fault, move || {
                    sync_with_peer(shared, syncing, interval)
                });
                let (shared, fetching) = (self.shared.clone(), address.clone());
                let _ = essential(format!("{}-logs-{address}", self.name), self.exit_on_fault, move || {
                    fetch_logs_from_peer(shared, fetching, interval)
                });
                let (shared, checking) = (self.shared.clone(), address.clone());
                let _ = thread::Builder::new()
                    .name(format!("{}-check-{address}", self.name))
                    .spawn(move || check_like_a_wallet(shared, checking));
            }
            self.peers.insert(address, queue);
        }
    }

    /// Sends closing messages to every other validator.
    fn say(&self, messages: Vec<Message>) {
        let epoch = self.committee.epoch();
        for message in messages {
            for peer in self.peers.values() {
                let _ = peer.send(Request::Close { epoch, message: message.clone() });
            }
        }
    }

    /// Looks at the clock and at the closing work. Called between commands.
    fn tend(&mut self) {
        let now = Instant::now();
        if now.saturating_duration_since(self.tended) < Duration::from_millis(5) {
            return;
        }
        self.tended = now;
        self.finish_check(now);
        let mut ending = true;
        if self.index.is_some() && !self.closer.frozen() && self.closer.decided().is_none() {
            // An epoch ends when its time is up or it is full. A validator
            // also stops when others holding more than a third of the stake
            // have, which dishonest validators alone cannot bring about.
            let due = unix_now() >= self.previous_time.saturating_add(self.epoch_seconds)
                || self.applied.len() as u64 >= self.epoch_payments
                || 3 * self.closer.statement_stake() as u128 > self.closer.total_stake() as u128;
            match self.signing {
                Signing::Clear if due => self.freeze(),
                Signing::Silent if self.may_speak() => self.recover(due),
                _ => {}
            }
        } else if matches!(self.signing, Signing::Silent) {
            // A validator that recovers makes its statement ahead of time.
            // The close begins with the others'.
            ending = unix_now() >= self.previous_time.saturating_add(self.epoch_seconds);
        }
        let said = self.close_step(|closer, env| closer.tick(env));
        self.say(said);
        self.closing.store((self.closer.frozen() && ending) || self.closer.decided().is_some(), Ordering::Relaxed);
        if let Some(decided) = self.closer.decided().cloned() {
            self.look_for_own_part(&decided);
            self.save_checkpoint(&decided);
            if let Some(end) = self.closer.take_end() {
                self.switch(decided, end);
                // Each new checkpoint may have noted an upgrade, or begun
                // one: say where this node stands at once.
                self.lag_warned = None;
            }
        }
        self.warn_if_behind(now);
        self.warn_if_outdated(now);
        // Start building a new key tree in good time: a validator with no
        // keys left cannot even announce a replacement.
        let running_low = self.next_key.is_none() && self.leaves.used() >= self.tree.capacity() / 2;
        match self.signing {
            Signing::Clear if running_low => self.build_key("next.key", Command::NextKey),
            // Only once the epoch is over in which a tree made earlier, whose
            // file this one replaces, may have been named.
            Signing::Silent if self.may_speak() && !self.fresh_made && self.index.is_some() => {
                self.build_key("fresh.key", Command::FreshKey)
            }
            _ => {}
        }
    }

    /// Builds a new key tree on a thread of its own, unless one is being
    /// built already.
    fn build_key(&mut self, file: &str, ready: fn(ValidatorKey, Box<KeyTree>) -> Command) {
        if self.building_key {
            return;
        }
        let (commands, height, path) = (self.commands.clone(), self.tree.height(), self.data_dir.join(file));
        let building = thread::Builder::new().name(format!("{}-key", self.name)).spawn(move || {
            let key = ValidatorKey::generate(height);
            let tree = KeyTree::generate(key.seed, key.height);
            // The secret is on disk before its root is ever announced.
            let Err(error) = key.save(&path) else {
                let _ = commands.send(ready(key, Box::new(tree)));
                return;
            };
            eprintln!("cannot write the new signing key {}, trying again in a minute: {error:#}", path.display());
            thread::sleep(Duration::from_secs(60));
            let _ = commands.send(Command::NoKey);
        });
        self.building_key = building.is_ok();
    }

    /// The key trees this validator holds: the one it signs with, and those
    /// that may take over from it.
    fn own_roots(&self) -> Vec<Hash32> {
        let others = [&self.next_key, &self.fresh_key];
        std::iter::once(self.tree.root()).chain(others.into_iter().flatten().map(|(_, tree)| tree.root())).collect()
    }

    /// Has the connections pass on the votes with this validator's own key
    /// that the core wants to see: while it may sign, those with a key it has
    /// not used, of which there should be none, and otherwise all.
    fn watch_own_votes(&self) {
        let unknown_from = if matches!(self.signing, Signing::Clear) { self.leaves.used() } else { 0 };
        *self.shared.own_votes.lock().unwrap() = (self.tree.root(), unknown_from);
    }

    /// Changes whether this validator may sign, and tells the threads.
    fn set_signing(&mut self, signing: Signing) {
        self.signing = signing;
        self.shared.ready.store(matches!(self.signing, Signing::Clear), Ordering::SeqCst);
        self.watch_own_votes();
        self.tell_operator();
    }

    /// Why this validator does not sign at the moment, for whoever asks it to.
    fn unready(&self) -> Option<Response> {
        let why = match self.signing {
            Signing::Clear => return None,
            Signing::Checking(_) => "this validator has just started and is checking its records with the others",
            Signing::Silent => "this validator's records are old, and it votes again once it has a new key",
        };
        Some(Response::Unavailable(why.into()))
    }

    /// Another validator has been read to the end, and these are the notes it
    /// keeps for this one.
    fn on_read(&mut self, epoch: u64, address: String, marks: Vec<(Hash32, KeyMark)>) {
        for (root, mark) in marks {
            let trees = [Some(&self.tree), self.next_key.as_ref().map(|(_, tree)| tree), self.fresh_key.as_ref().map(|(_, tree)| tree)];
            let Some(tree) = trees.into_iter().flatten().find(|tree| tree.root() == root) else { continue };
            // Only this validator can have made it, and it writes down the
            // count before it gives out such a note.
            let known = if root == self.tree.root() { self.told.count } else { 0 };
            if mark.count <= known || mark.tag != tree.mark(self.committee.network(), mark.count) {
                continue;
            }
            if self.outdated.is_none() {
                self.found_outdated(epoch, mark.count - 1, "it has used more one-time keys than its records say");
            } else {
                self.used_past_records(mark.count - 1);
            }
            // The same peer was given a newer one since, and nobody has shown
            // that before: not by this copy, which gives out none while its
            // records are old.
            let most = self.notes.iter().filter(|((_, of), _)| *of == root).map(|(_, count)| *count).max();
            let before = self.notes.entry((address.clone(), root)).or_insert(mark.count);
            let grown = mark.count > *before;
            *before = mark.count.max(*before);
            if grown && most.is_some_and(|most| mark.count > most) {
                self.found_another(epoch);
            }
        }
        if epoch == self.committee.epoch()
            && let Signing::Checking(check) = &mut self.signing
        {
            check.read.insert(address);
        }
    }

    /// A vote made with this validator's own key was seen.
    fn on_own_vote(&mut self, epoch: u64, root: Hash32, leaf: u32) {
        if root != self.tree.root() || epoch != self.committee.epoch() {
            return;
        }
        // While it is silent it gives no votes: one from an epoch after its
        // last means that another copy does.
        let elsewhere = self.silence().is_some_and(|silence| epoch > silence.since && silence.another != Some(epoch));
        if leaf >= self.leaves.used() || elsewhere {
            self.found_outdated(epoch, leaf, "a payment holds a vote of its own that it has no record of");
        }
    }

    /// Looks for closing messages of this epoch made with its own key that
    /// this validator does not know of.
    fn look_for_own_messages(&mut self) {
        let epoch = self.committee.epoch();
        let noted = match self.silence() {
            Some(silence) => epoch <= silence.since || silence.another == Some(epoch),
            None => self.outdated.is_some(),
        };
        if !noted && self.closer.said_elsewhere() {
            self.found_outdated(epoch, 0, "the others hold closing messages of its own that it has no record of");
        }
    }

    /// Looks for this validator's part in the checkpoint of its own epoch,
    /// the first time it sees it.
    fn look_for_own_part(&mut self, decided: &Decided) {
        if self.checkpoint_saved {
            return;
        }
        let voted = self.closer.precommitted(decided.round, &decided.checkpoint);
        let (own, statement) = (self.own_roots(), self.closer.own_statement());
        if let Some(highest) = restored::unknown_to(&self.committee, decided, &own, statement, voted) {
            let epoch = self.committee.epoch();
            self.found_outdated(epoch, highest, "it took part in a checkpoint that it has no record of");
        }
    }

    /// This validator's records are older than something it did in `epoch`:
    /// from here on it signs nothing until it has a new key. `highest` is the
    /// number of the one-time key that showed it, if one did.
    fn found_outdated(&mut self, epoch: u64, highest: u32, why: &str) {
        let known = self.outdated.is_some();
        if !known {
            self.outdated = Some(Outdated::new(why, epoch, highest));
            // On disk at once, or a restart would forget it.
            self.save_outdated();
        }
        self.used_past_records(highest);
        // Nor may it have caught up with the others yet. Until it has, it
        // cannot tell which epoch was its last.
        if matches!(self.signing, Signing::Clear) {
            self.set_signing(Check::begin());
        }
        // It has signed nothing itself since it went silent.
        if self.silence().is_some_and(|silence| epoch > silence.since) {
            self.found_another(epoch);
        }
        if !known {
            self.outdated_said = None;
            self.warn_if_outdated(Instant::now());
        }
        self.tell_operator();
    }

    /// Key number `highest` is used, whatever the records of this validator
    /// say, which are known to be old. That goes to disk only when it makes a
    /// difference: a busy epoch can hold thousands of its votes.
    fn used_past_records(&mut self, highest: u32) {
        let could = self.can_recover();
        if let Some(outdated) = &mut self.outdated {
            outdated.highest = highest.max(outdated.highest);
        }
        if could != self.can_recover() {
            self.save_outdated();
        }
    }

    /// How long this validator has to keep silent with the key tree it has
    /// now, once that is settled.
    fn silence(&self) -> Option<&Silence> {
        self.outdated.as_ref()?.silence.as_ref().filter(|silence| silence.root == self.tree.root())
    }

    /// Signs nothing from here on but the statement that names a new key,
    /// after epoch `since`.
    fn go_silent(&mut self, since: u64) {
        let silence = Silence { root: self.tree.root(), since, another: self.silence().and_then(|silence| silence.another) };
        if let Some(outdated) = &mut self.outdated
            && outdated.silence.as_ref() != Some(&silence)
        {
            outdated.silence = Some(silence);
            self.save_outdated();
        }
        self.set_signing(Signing::Silent);
    }

    /// Another copy of this validator, whose records are old, was seen at
    /// work in `epoch`.
    fn found_another(&mut self, epoch: u64) {
        let root = self.tree.root();
        let silence = self.outdated.as_mut().and_then(|outdated| outdated.silence.as_mut());
        let Some(silence) = silence.filter(|silence| silence.root == root && silence.another.is_none_or(|seen| seen < epoch))
        else {
            return;
        };
        silence.another = Some(epoch);
        self.save_outdated();
        self.tell_operator();
    }

    /// Whether it is time for a silent validator to name its new key.
    fn may_speak(&self) -> bool {
        self.silence().is_some_and(|silence| silence.over(self.committee.epoch())) && !self.stake_moved()
    }

    /// Whether the stake behind this validator names another key by now. The
    /// next checkpoint lists that one, unless a statement of this validator
    /// named one of its own after it.
    fn stake_moved(&self) -> bool {
        let place = self.index.and_then(|index| self.committee.members().get(index as usize));
        let owner = place.and_then(|member| member.account).and_then(|account| self.state.account(&account));
        owner.and_then(|account| account.validator.as_ref()).is_some_and(|named| named.root != self.tree.root())
    }

    fn save_outdated(&self) {
        if let Some(outdated) = &self.outdated {
            outdated.save(&self.data_dir).expect("cannot record that this validator's records are old; stopping");
        }
    }

    /// Ends the check once enough of the others have been read.
    fn finish_check(&mut self, now: Instant) {
        let Signing::Checking(check) = &self.signing else { return };
        // With no syncing there is nobody to ask.
        let done = self.sync_interval.is_zero()
            || check.done(&self.committee, &self.tree.root(), self.vouch_patience, now);
        let waited = now.saturating_duration_since(check.since);
        if !done {
            let long = waited >= Duration::from_secs(60);
            if self.log && long && self.outdated_said.is_none_or(|said| now.duration_since(said) >= restored::SAY_AGAIN) {
                self.outdated_said = Some(now);
                println!(
                    "[{}] signs nothing yet: waiting for validators with more than two thirds of the vote to say what \
                     they have seen from it ({} of {} have)",
                    self.name,
                    check.read.len(),
                    self.committee.members().len().saturating_sub(self.index.is_some() as usize)
                );
            }
            return;
        }
        let read = check.read.len();
        self.outdated_said = None;
        match self.outdated {
            // One that was silent before it was started again goes on where
            // it was, unless it has already spoken in this epoch.
            Some(_) => {
                let settled = self.silence().filter(|_| self.closer.own_statement().is_none()).map(|silence| silence.since);
                self.go_silent(settled.unwrap_or(self.committee.epoch()));
            }
            None => {
                if self.log && read > 0 {
                    println!(
                        "[{}] checked   its records with {read} other validator(s) in {:.1}s: they are up to date",
                        self.name,
                        waited.as_secs_f64()
                    );
                }
                self.set_signing(Signing::Clear);
            }
        }
    }

    /// Whether the keys kept for recovery are there to use: none of them can
    /// have signed anything else, and it has not been trying for so long that
    /// their turns would come round again.
    fn can_recover(&self) -> bool {
        let Some(outdated) = &self.outdated else { return true };
        let tried = outdated.tried_since.map_or(0, |first| self.committee.epoch().saturating_sub(first));
        self.leaves.first_kept().is_some_and(|first| outdated.highest < first)
            && tried < recovery_epochs(self.tree.capacity())
    }

    /// Makes the one statement with which a validator whose records are old
    /// names its new key tree. This epoch began after the last in which it
    /// may have signed something it does not know of.
    ///
    /// It does so only if no other copy of it answers at its address. As that
    /// cannot always be told, it speaks up a little before the epoch is `due`
    /// to end, at a moment picked at random: another copy that is recovering
    /// as well has then most likely heard it before its own turn comes.
    fn recover(&mut self, due: bool) {
        let epoch = self.committee.epoch();
        let (Some((_, fresh)), true, true) = (&self.fresh_key, self.fresh_made, self.can_recover()) else { return };
        let chance = || getrandom::u32().unwrap_or(0);
        let at = match self.speaks {
            Some((planned, at)) if planned == epoch => at,
            _ => {
                let early = (self.epoch_seconds / 12).max(1);
                let end = self.previous_time.saturating_add(self.epoch_seconds);
                let at = end.saturating_sub(early / 10 + 1 + chance() as u64 % early);
                self.speaks = Some((epoch, at));
                at
            }
        };
        if !due && unix_now() < at {
            return;
        }
        let Some(member) = self.index.and_then(|index| self.committee.members().get(index as usize)) else { return };
        match self.alone {
            Some((asked, answer)) if asked == epoch => match answer {
                Some(true) => {}
                // Asked again in the next epoch.
                Some(false) | None => return,
            },
            _ => {
                self.alone = Some((epoch, None));
                // Nobody else knows the tree it has just made. So whoever
                // answers at its address and does not either is another copy
                // of it. No answer at all is none: many a server cannot reach
                // itself by its public address.
                let (root, own) = (fresh.root(), self.fresh_mark(fresh));
                let (commands, address) = (self.commands.clone(), member.address.clone());
                let _ = thread::Builder::new().name(format!("{}-alone", self.name)).spawn(move || {
                    let answer = rpc(&address, &Request::KeyMark(root), Duration::from_secs(5));
                    let alone = match answer {
                        Ok(Response::KeyMark(mark)) => mark == Some(own),
                        Ok(_) => false,
                        Err(_) => true,
                    };
                    let _ = commands.send(Command::Alone { epoch, alone });
                });
                return;
            }
        }
        let Some(leaf) = recovery_leaf(self.tree.capacity(), epoch, chance()) else { return };
        if let Some(outdated) = self.outdated.as_mut().filter(|outdated| outdated.tried_since.is_none()) {
            outdated.tried_since = Some(epoch);
            self.save_outdated();
        }
        if self.log {
            println!("[{}] recovering: names its new key in epoch {epoch}", self.name);
        }
        self.recovery_key = Some(leaf);
        self.freeze();
        self.recovery_key = None;
    }

    /// Tells the operator what is wrong, where `orien validator health` looks.
    fn tell_operator(&self) {
        let trouble = self.outdated.as_ref().map(|outdated| {
            format!("This validator's records are old: {}. It votes on nothing for now. {}", outdated.why, self.prospect())
        });
        *self.shared.trouble.lock().unwrap() = trouble;
    }

    /// What comes next for this validator, whose records are old.
    fn prospect(&self) -> String {
        let epoch = self.committee.epoch();
        let another = self.silence().and_then(|silence| silence.another);
        let answered = self.alone.filter(|(_, alone)| *alone == Some(false)).map(|(asked, _)| asked);
        if matches!(self.signing, Signing::Checking(_)) {
            restored::recovers()
        } else if self.index.is_none() {
            restored::unlisted()
        } else if self.stake_moved() && self.closer.own_statement().is_none() {
            restored::moved()
        } else if !self.can_recover() {
            restored::spent()
        } else if [another, answered].into_iter().flatten().any(|seen| epoch <= seen.saturating_add(1)) {
            restored::doubled()
        } else if self.outdated.as_ref().and_then(|outdated| outdated.tried_since).is_some_and(|first| epoch > first + 1) {
            let place = self.index.and_then(|index| self.committee.members().get(index as usize));
            restored::left_out(place.map_or("", |member| &member.address))
        } else {
            restored::recovers()
        }
    }

    fn warn_if_outdated(&mut self, now: Instant) {
        let Some(outdated) = &self.outdated else { return };
        let quiet = self.outdated_said.is_some_and(|said| now.saturating_duration_since(said) < restored::SAY_AGAIN);
        if !self.log || quiet {
            return;
        }
        for line in restored::warning(&outdated.why, &self.prospect()) {
            eprintln!("[{}] {line}", self.name);
        }
        self.outdated_said = Some(now);
    }

    /// Stops work on the epoch. From here until the checkpoint, this
    /// validator votes on no payment and confirms none.
    fn freeze(&mut self) {
        if !self.batch.is_empty() {
            self.close_batch();
        }
        // The log the statement pins must be on disk before the statement
        // leaves, or a crash could leave this validator unable to show it.
        if self.durable {
            self.certs.sync().expect("cannot sync certificates; stopping");
        }
        let pairs = self
            .conflicts
            .iter()
            .filter_map(|(account, second)| self.unfinished.get(account).map(|first| (first.clone(), second.clone())));
        let evidence = evidence_to_show(self.committee.epoch(), self.index.unwrap_or(0), pairs.collect());
        let next_key = match self.signing {
            Signing::Silent => self.fresh_key.as_ref(),
            _ => self.next_key.as_ref(),
        };
        let statement = Statement {
            epoch: self.committee.epoch(),
            validator: self.index.expect("only a validator in the list stops work"),
            log: self.pin,
            evidence,
            // None in place of the one its stake was moved to.
            next_key: next_key
                .filter(|_| !self.stake_moved())
                .map(|(_, tree)| NextKey { root: tree.root(), height: tree.height() }),
            cheats: self.cheats.clone(),
            shares: self.shares.iter().copied().collect(),
            release: self.committee.versioned().then(|| self.statement_release()),
        };
        let own_log = self.digests.clone();
        let said = self.close_step(|closer, env| closer.freeze(statement, own_log, env));
        if self.log && !said.is_empty() {
            println!(
                "[{}] closing  epoch {}: paused with {} payment(s) recorded",
                self.name,
                self.committee.epoch(),
                self.digests.len()
            );
        }
        self.say(said);
    }

    /// The release this validator names in its statement this epoch: its
    /// version, and the notices of upgrades still to begin.
    fn statement_release(&self) -> Release {
        let epoch = self.committee.epoch();
        let coming = self.release.notices.iter().filter(|notice| notice.from > epoch);
        Release { version: self.release.version, notices: coming.take(MOST_NOTICES).cloned().collect() }
    }

    fn save_checkpoint(&mut self, decided: &Decided) {
        if !self.checkpoint_saved {
            let bytes = borsh::to_vec(decided).expect("writing to memory cannot fail");
            self.epochs.save_checkpoint(self.committee.epoch(), &bytes).expect("cannot store the checkpoint; stopping");
            self.checkpoint_saved = true;
        }
    }

    /// The state the next epoch starts from, fetched from a validator that
    /// is already there. Used when this validator knows which checkpoint
    /// closed its epoch but could not work out the state itself.
    /// Catches up several epochs at once. Each checkpoint in `chain` is
    /// checked against the validators of the epoch it closes, as a wallet
    /// checks them, and the state against the last checkpoint's state root.
    /// Only then does anything change.
    fn on_jump(&mut self, chain: Vec<Decided>, bytes: &[u8]) {
        let Some(last) = chain.last() else { return };
        let (mut committee, mut previous) = (self.committee.clone(), self.previous);
        for decided in &chain {
            let checkpoint = &decided.checkpoint;
            let follows = checkpoint.epoch == committee.epoch() && checkpoint.previous == previous;
            if !follows || close::verify_decided(&committee, decided).is_err() {
                return;
            }
            previous = checkpoint.digest();
            committee = committee.following(checkpoint.validators.clone()).with_target(checkpoint.target);
        }
        let end = match State::from_snapshot(bytes, self.state.fees()) {
            Ok(end) if end.root() == last.checkpoint.state => end,
            _ => return,
        };
        if self.log {
            println!(
                "[{}] catching up from epoch {} to {} by the checkpoints",
                self.name,
                self.committee.epoch(),
                last.checkpoint.epoch + 1
            );
        }
        // None of them can hold anything of its own past what its records
        // say: it was not there. If one does, the records are old.
        let mut committee = self.committee.clone();
        for decided in &chain {
            let current = committee.epoch() == self.committee.epoch();
            let statement = self.closer.own_statement().filter(|_| current);
            let voted = current && self.closer.precommitted(decided.round, &decided.checkpoint);
            if let Some(highest) = restored::unknown_to(&committee, decided, &self.own_roots(), statement, voted) {
                self.found_outdated(committee.epoch(), highest, "it took part in checkpoints that it has no record of");
            }
            committee = committee.following(decided.checkpoint.validators.clone()).with_target(decided.checkpoint.target);
        }
        // Every checkpoint but the last is only recorded; the last one is a
        // switch like any other, straight to the state it led to.
        let (last, passed) = chain.split_last().expect("checked above");
        for decided in passed {
            self.checkpoint_saved = false;
            self.save_checkpoint(decided);
            let checkpoint = &decided.checkpoint;
            self.history.record(checkpoint.epoch, checkpoint.time, None).expect("cannot record history; stopping");
            self.committee =
                self.committee.following(checkpoint.validators.clone()).with_target(checkpoint.target);
            self.previous = checkpoint.digest();
            self.previous_time = checkpoint.time;
        }
        self.checkpoint_saved = false;
        self.save_checkpoint(last);
        self.switch(last.clone(), end);
    }

    fn on_snapshot(&mut self, epoch: u64, bytes: &[u8]) {
        let Some(decided) = self.closer.decided().cloned() else { return };
        if epoch != self.committee.epoch() + 1 {
            return;
        }
        // The checkpoint's state root is what more than two thirds agreed
        // on. A state that hashes to it is that state, whoever sent it.
        match State::from_snapshot(bytes, self.state.fees()) {
            Ok(end) if end.root() == decided.checkpoint.state => {
                self.look_for_own_part(&decided);
                self.save_checkpoint(&decided);
                self.switch(decided, end);
            }
            _ => {}
        }
    }

    /// Moves to the next epoch: the checkpoint's state, an empty log, the
    /// validators the checkpoint names. Whatever this validator had applied
    /// that the checkpoint leaves out is undone, and the signed order
    /// behind it goes back to being a promise.
    fn switch(&mut self, decided: Decided, mut end: State) {
        if !self.batch.is_empty() {
            self.close_batch();
        }
        let checkpoint = &decided.checkpoint;
        // Whether this checkpoint was built from the statement this validator
        // made, rather than one that another copy of it did.
        let own_statement = self.closer.own_statement().filter(|_| self.closer.epoch() == checkpoint.epoch);
        let heard = checkpoint.merged.iter().any(|(_, digest)| Some(*digest) == own_statement);
        // A state fetched from another validator says what the epoch
        // credited only in sum: its history stays unknown here.
        let credits = end.take_credits();
        self.history.record(checkpoint.epoch, checkpoint.time, credits).expect("cannot record history; stopping");
        let network = *self.committee.network();
        // A promise still binds if its payment number is the account's
        // next, or later, and it is signed with the key the account now
        // requires. One whose number the checkpoint cancelled no longer does.
        let open = |signed: &SignedOrder| binds(&end, &network, signed);
        let mut left_out = Vec::new();
        for (place, order) in self.applied.iter().enumerate() {
            if end.seq(&order.from) <= order.seq
                && let Ok(Some(certificate)) = self.certs.get(place)
            {
                let signed = certificate.signed();
                if open(&signed) {
                    left_out.push(signed);
                }
            }
        }
        // On disk before the switch, so that a restart afterwards still
        // knows these promises.
        let records: Vec<&SignedOrder> = left_out.iter().collect();
        self.orders.append(&records, self.durable).expect("cannot record votes; stopping");
        let snapshot = end.snapshot();
        self.epochs.advance_to(checkpoint.epoch + 1, &snapshot).expect("cannot start the next epoch; stopping");

        // From here on this validator is in the next epoch.
        let cancelled = self
            .unfinished
            .keys()
            .filter(|id| {
                let before = self.start.account(id).map_or(0, |account| account.spares_used);
                end.account(id).is_some_and(|account| account.spares_used > before)
            })
            .count();
        // Votes given first, then the payments that had been applied: where
        // both exist under one number, the payment that had its certificate
        // is the one this validator stays promised to.
        let mut promises: Vec<SignedOrder> =
            self.unfinished.drain().map(|(_, signed)| signed).filter(|signed| open(signed)).collect();
        promises.extend(left_out);
        self.conflicts.retain(|_, second| open(second));
        let state = State::from_snapshot(&snapshot, self.state.fees()).expect("a snapshot just written reads back");
        self.state = ready(state, checkpoint.epoch + 1, &network, self.committee.delegation_from(), self.committee.sales_from());
        self.start = self.state.clone();
        self.proofs = None;
        self.operators = None;
        for signed in promises {
            let order = &signed.order;
            self.state.restore_lock(order.from, order.seq, order.digest(&network));
            hold(&mut self.unfinished, signed);
        }
        promise(&mut self.state, &network, &self.unfinished);
        self.conflicts.retain(|account, _| self.unfinished.contains_key(account));

        self.committee = self.committee.following(checkpoint.validators.clone()).with_target(checkpoint.target);
        *self.committee_cell.write().unwrap() = Arc::new(self.committee.clone());
        self.previous = checkpoint.digest();
        *self.seed_cell.write().unwrap() = self.previous;
        self.previous_time = checkpoint.time;
        self.certs = CertLog::open(&self.epochs.log(), |_| {}).expect("cannot open the certificate log; stopping");
        self.applied.clear();
        self.digests.clear();
        self.held.clear();
        self.pin = Pin::start(self.committee.epoch());
        // Votes and confirmations were for the epoch that just ended.
        self.issued.clear();
        self.confirming.clear();
        self.confirmed.clear();
        // Proof of cheating counts in the epoch it happened in.
        *self.shared.key_uses.lock().unwrap() = KeyUses { epoch: self.committee.epoch(), seen: HashMap::new() };
        self.cheats.clear();
        self.caught.clear();
        // Shares are for the epoch whose seed they were found against.
        self.shares.clear();
        self.share_log = open_share_log(&self.epochs, &self.previous, self.durable, &mut BTreeSet::new())
            .expect("cannot open the share log; stopping");
        self.root = None;
        self.checkpoint_saved = false;

        // A replacement key tree named in this validator's statement takes
        // over once the checkpoint lists it.
        let adopted = |key: &Option<(ValidatorKey, KeyTree)>| {
            key.as_ref().is_some_and(|(_, tree)| place_of(&self.committee, &tree.root()).is_some())
        };
        let taken = match (adopted(&self.fresh_key), adopted(&self.next_key)) {
            (true, _) => self.fresh_key.take().map(|(_, tree)| ("fresh.key", tree)),
            (_, true) => self.next_key.take().map(|(_, tree)| ("next.key", tree)),
            _ => None,
        };
        if let Some((file, tree)) = taken {
            let counter = self.data_dir.join(format!("leaf-{}", tree.root().short()));
            self.leaves = LeafCounter::open(counter, tree.capacity(), self.durable)
                .expect("cannot open the key counter; stopping");
            self.told = Told::open(&self.data_dir, &tree.root()).expect("cannot open the key counter; stopping");
            self.tree = tree;
            self.notes.clear();
            // The key file follows. Until it does, a restart finds the new
            // key under its old name and still recognises it.
            let _ = fs::rename(self.data_dir.join(file), self.data_dir.join("current.key"));
            if self.log {
                println!("[{}] now signing with a fresh key tree ({})", self.name, self.tree.root().short());
            }
            match self.signing {
                // The tree it made itself since it started, and named itself:
                // nobody else holds it, and no key of it has been used. Its
                // records are whole again from here on.
                Signing::Silent if file == "fresh.key" && self.fresh_made && heard => {
                    self.next_key = None;
                    self.fresh_made = false;
                    let _ = fs::remove_file(self.data_dir.join("next.key"));
                    if self.durable {
                        sync_dir(&self.data_dir).expect("cannot sync the data folder; stopping");
                    }
                    Outdated::remove(&self.data_dir);
                    self.outdated = None;
                    self.set_signing(Signing::Clear);
                }
                // One that another copy of it may hold and be using, so this
                // one needs a tree of its own.
                Signing::Silent => {
                    self.fresh_made = false;
                    self.go_silent(self.committee.epoch());
                }
                _ => self.watch_own_votes(),
            }
        }
        if let Signing::Checking(check) = &mut self.signing {
            check.read.clear();
        }

        // Its place in the list, which stakes can change from one epoch to
        // the next, or none if it is not one of the validators any more.
        let place = place_of(&self.committee, &self.tree.root());
        if self.log && place.is_none() != self.index.is_none() {
            match place {
                Some(_) => println!("[{}] is one of the validators again from epoch {}", self.name, self.committee.epoch()),
                None => println!("[{}] is not one of the validators of epoch {}; following only", self.name, self.committee.epoch()),
            }
        }
        self.index = place;
        self.tell_operator();
        self.connect_peers();
        self.closer = Closer::open(
            &self.epochs.journal(),
            self.index,
            &self.committee,
            self.previous,
            self.pace,
            self.durable,
        )
        .expect("cannot open the closing journal; stopping");
        if self.durable {
            self.epochs.sync().expect("cannot sync the epoch folder; stopping");
        }
        if self.log {
            println!(
                "[{}] checkpoint {} agreed in round {}: {} payment(s), {} cancelled, state {}; epoch {} begins",
                self.name,
                checkpoint.epoch,
                decided.round,
                checkpoint.payments,
                cancelled,
                checkpoint.state.short(),
                self.committee.epoch()
            );
        }
    }

    /// Keeps the second of two different orders signed with one key.
    fn keep_evidence(&mut self, signed: SignedOrder) {
        let account = signed.order.from;
        if !self.conflicts.contains_key(&account) {
            // Its signature is good, or it would not have got this far.
            // Losing this record in a crash only delays what it is evidence
            // for, so it is not synced.
            self.conflict_log.append(&[&signed], false).expect("cannot record evidence; stopping");
            self.conflicts.insert(account, signed);
        }
    }

    fn on_order(&mut self, signed: SignedOrder, digest: Hash32, signed_by: SignedBy, reply: Reply<Response>) {
        if self.index.is_none() {
            let _ = reply.send(Response::Unavailable(NOT_IN_THE_LIST.into()));
            return;
        }
        if let Some(refusal) = self.unready() {
            let _ = reply.send(refusal);
            return;
        }
        let payment = (signed.order.from, signed.order.seq);
        if self.closer.frozen() {
            // No votes until the checkpoint. A second order signed with a
            // key this validator has already voted under is still kept, as
            // evidence for the checkpoint after this one.
            let order = &signed.order;
            // An order of a kind the network does not take yet is evidence
            // of nothing: validators still on the release before it could
            // not read a checkpoint statement that carried it.
            let conflicting = self.state.opens(&order.kind).is_ok()
                && self.state.seq(&order.from) == order.seq
                && self.state.lock(&order.from, order.seq).is_some_and(|voted| *voted != digest)
                && self.state.authorizes(order, &signed_by);
            if conflicting {
                self.keep_evidence(signed);
            }
            let _ = reply.send(Response::Closing);
            return;
        }
        match self.state.check_order(&signed.order, digest, &signed_by) {
            Ok(Accepted::Fresh) => {
                self.unfinished.insert(payment.0, signed.clone());
                self.enqueue(payment, digest, reply, Some(signed));
            }
            Ok(Accepted::Repeat) => match self.issued.get(&payment) {
                Some(Issued::Signed(vote)) => {
                    let _ = reply.send(Response::Vote(vote.clone()));
                }
                Some(Issued::Queued(position)) => self.batch[*position].replies.push(reply),
                // Voted before a restart: the vote is on disk but its
                // signature is gone. Signing the same order again is harmless.
                None => self.enqueue(payment, digest, reply, None),
            },
            Err(reject) => {
                if matches!(reject, Reject::Conflict { .. }) {
                    self.keep_evidence(signed);
                }
                if self.log {
                    println!(
                        "[{}] refused  {} #{}: {reject}",
                        self.name,
                        payment.0.short(),
                        payment.1
                    );
                }
                let _ = reply.send(Response::Rejected(reject));
            }
        }
    }

    fn enqueue(
        &mut self,
        payment: (AccountId, u64),
        digest: Hash32,
        reply: Reply<Response>,
        record: Option<SignedOrder>,
    ) {
        if self.batch.is_empty() {
            self.deadline = Instant::now() + self.window;
        }
        self.issued.insert(payment, Issued::Queued(self.batch.len()));
        self.batch.push(Waiting { payment, digest, confirmation: false, replies: vec![reply], record });
    }

    /// Queues a confirmation of the applied order with this digest.
    fn enqueue_confirmation(&mut self, payment: (AccountId, u64), digest: Hash32, reply: Reply<Response>) {
        if self.index.is_none() {
            let _ = reply.send(Response::Unavailable(NOT_IN_THE_LIST.into()));
            return;
        }
        if let Some(refusal) = self.unready() {
            let _ = reply.send(refusal);
            return;
        }
        // Two requests for the same confirmation share one place in the batch.
        if let Some(position) = self.confirming.get(&payment) {
            self.batch[*position].replies.push(reply);
            return;
        }
        if self.batch.is_empty() {
            self.deadline = Instant::now() + self.window;
        }
        self.confirming.insert(payment, self.batch.len());
        self.batch.push(Waiting {
            payment,
            digest: confirmation_item(&digest),
            confirmation: true,
            replies: vec![reply],
            record: None,
        });
    }

    /// Makes the batch durable, signs it all at once, and answers everyone
    /// who is waiting. Disk first. A vote that is not on disk must never
    /// leave this process, or a crash could let the validator vote for a
    /// conflicting order afterwards. A confirmation must never leave before
    /// the certificate it confirms is on disk, or the validator could forget
    /// a payment it said it had recorded.
    fn close_batch(&mut self) {
        let batch = std::mem::take(&mut self.batch);
        self.confirming.clear();
        // It may have found its records old since these came in.
        if let Some(refusal) = self.unready() {
            for waiting in batch {
                if !waiting.confirmation {
                    self.issued.remove(&waiting.payment);
                }
                for reply in waiting.replies {
                    let _ = reply.send(refusal.clone());
                }
            }
            return;
        }
        let records: Vec<&SignedOrder> = batch.iter().filter_map(|w| w.record.as_ref()).collect();
        // Certificates are written as they are applied and need to be on
        // disk only before a confirmation of them leaves. A certificate
        // lost in a crash before that is fetched again from the others.
        let sync_certs = self.durable && batch.iter().any(|waiting| waiting.confirmation);
        let (orders, certs, durable) = (&mut self.orders, &self.certs, self.durable);
        // The two files are synced side by side, so a batch holding both
        // votes and confirmations waits for the slower sync, not for both.
        thread::scope(|scope| {
            let certs = (sync_certs && !records.is_empty()).then(|| scope.spawn(|| certs.sync()));
            orders.append(&records, durable).expect("cannot record votes; stopping");
            match certs {
                Some(syncing) => syncing.join().expect("certificate sync panicked"),
                None if sync_certs => self.certs.sync(),
                None => Ok(()),
            }
            .expect("cannot sync certificates; stopping");
        });

        let leaf = self.leaves.take_leaving(self.key_reserve).expect("cannot reserve signing keys; stopping");
        let leaf = match leaf {
            Some(leaf) => leaf,
            None => {
                for waiting in batch {
                    if !waiting.confirmation {
                        self.issued.remove(&waiting.payment);
                    }
                    for reply in waiting.replies {
                        let _ = reply.send(Response::Unavailable(
                            "this validator has no one-time keys left for payments".into(),
                        ));
                    }
                }
                return;
            }
        };

        self.watch_own_votes();

        let digests: Vec<Hash32> = batch.iter().map(|w| w.digest).collect();
        let tree = merkle::Tree::build(&digests);
        let message = self.committee.batch_message(&tree.root());
        let signature = self.tree.sign_with_leaf(leaf, message.as_bytes());
        if self.log {
            let confirmations = batch.iter().filter(|w| w.confirmation).count();
            println!(
                "[{}] signed   {} vote(s) and {confirmations} confirmation(s) with one signature (key {leaf})",
                self.name,
                batch.len() - confirmations
            );
        }
        let shared = Arc::new(signature.clone());
        for (position, waiting) in batch.into_iter().enumerate() {
            let (account, seq) = waiting.payment;
            let vote = Vote {
                validator: self.index.unwrap_or(u16::MAX),
                batch_path: tree.path(position),
                signature: signature.clone(),
            };
            if waiting.confirmation {
                for reply in waiting.replies {
                    let _ = reply.send(Response::Confirmed(vote.clone()));
                }
                // Keep it while this is still the account's latest payment.
                if self.state.seq(&account) == seq + 1 {
                    let kept = Confirmed { seq, batch_path: vote.batch_path, signature: shared.clone() };
                    self.confirmed.insert(account, kept);
                }
                continue;
            }
            for reply in waiting.replies {
                let _ = reply.send(Response::Vote(vote.clone()));
            }
            // Keep the vote for repeat requests, unless the payment was
            // applied while the batch was open.
            if self.state.seq(&account) == seq {
                self.issued.insert(waiting.payment, Issued::Signed(vote));
            } else {
                self.issued.remove(&waiting.payment);
            }
        }
    }

    fn on_certificate(
        &mut self,
        certificate: Certificate,
        digest: Hash32,
        signed_by: SignedBy,
        confirm: bool,
        reply: Reply<Response>,
    ) {
        let order = &certificate.order;
        let payment = (order.from, order.seq);
        // It was checked against the validators of an epoch that may have
        // ended while it waited in the queue.
        if certificate.epoch != self.committee.epoch() {
            let _ = reply.send(Response::Epoch(self.committee.epoch()));
            return;
        }
        // The votes say validators checked the owner's signature on the
        // order. The copy carried in the certificate is checked here, since
        // it is what this validator would be left holding if a checkpoint
        // undid the payment.
        if self.state.seq(&order.from) == order.seq && !self.state.authorizes(order, &signed_by) {
            let _ = reply.send(Response::Invalid(
                "the owner's signature in this certificate does not verify".into(),
            ));
            return;
        }
        let answer = match self.state.apply(order) {
            Ok(Applied::New) => {
                self.certs.append(&certificate).expect("cannot store certificate; stopping");
                self.held.insert(digest, self.applied.len() as u32);
                self.applied.push(order.clone());
                self.digests.push(digest);
                self.pin.add(&digest);
                self.unfinished.remove(&order.from);
                self.conflicts.remove(&order.from);
                self.root = None;
                if !matches!(self.issued.get(&(order.from, order.seq)), Some(Issued::Queued(_))) {
                    self.issued.remove(&(order.from, order.seq));
                }
                if self.log {
                    println!(
                        "[{}] applied  {} paid {} to {} (payment #{})",
                        self.name,
                        order.from.short(),
                        order.amount,
                        order.to.short(),
                        order.seq
                    );
                }
                if confirm && self.closer.frozen() {
                    // Recorded, but nothing is confirmed until the checkpoint.
                    Response::Closing
                } else if confirm {
                    return self.enqueue_confirmation(payment, digest, reply);
                } else {
                    Response::Applied { fresh: true }
                }
            }
            // It was applied between the check and now.
            Ok(Applied::Already) if confirm => return self.on_confirm(certificate.order, digest, reply),
            Ok(Applied::Already) => Response::Applied { fresh: false },
            Err(reject) => Response::Rejected(reject),
        };
        let _ = reply.send(answer);
    }

    /// Signs a confirmation for a payment this validator applied earlier.
    fn on_confirm(&mut self, order: Order, digest: Hash32, reply: Reply<Response>) {
        if self.index.is_none() {
            let _ = reply.send(Response::Unavailable(NOT_IN_THE_LIST.into()));
            return;
        }
        let payment = (order.from, order.seq);
        // Only for the exact order that was applied.
        let answer = match self.certs.find(&order.from, order.seq) {
            Ok(Some(applied)) if applied.order == order => None,
            Ok(Some(_)) => Some(Response::Invalid(
                "a different payment is already final under that number".into(),
            )),
            Ok(None) => Some(Response::Unavailable(
                "that payment was applied in an earlier epoch and is no longer confirmed".into(),
            )),
            Err(error) => Some(Response::Unavailable(format!("cannot read certificate: {error}"))),
        };
        if let Some(answer) = answer {
            let _ = reply.send(answer);
            return;
        }
        if self.closer.frozen() {
            let _ = reply.send(Response::Closing);
            return;
        }
        if let Some(kept) = self.confirmed.get(&order.from)
            && kept.seq == order.seq
        {
            let _ = reply.send(Response::Confirmed(Confirmation {
                validator: self.index.unwrap_or(u16::MAX),
                batch_path: kept.batch_path.clone(),
                signature: (*kept.signature).clone(),
            }));
            return;
        }
        // Once an account has made a later payment, validators holding a
        // quorum must have applied this one to vote for the next, so nobody
        // needs it confirmed any more. Confirming only the latest payment
        // also bounds how many keys replayed old certificates can use up.
        if self.state.seq(&order.from) != order.seq + 1 {
            let _ = reply.send(Response::Applied { fresh: false });
            return;
        }
        self.enqueue_confirmation(payment, digest, reply);
    }

    /// Looks at votes for signs of cheating: a vote for a different order
    /// than the one applied under the same number this epoch, or proof that
    /// a key signed two things. The votes are known to be genuine, so each
    /// one that is at odds convicts its validator, and once it has, no more
    /// time is spent on it.
    fn on_seen(&mut self, epoch: u64, order: Order, votes: Vec<Vote>, reused: Vec<(u16, Cheat)>) {
        if epoch != self.committee.epoch() {
            return;
        }
        for (validator, cheat) in reused {
            if !self.caught.contains(&validator) {
                self.caught_cheating(cheat);
            }
        }
        // An order of a kind the network does not take yet is evidence of
        // nothing: every validator refuses a statement that carries one
        // (`verify_statement`), its own included.
        if self.state.opens(&order.kind).is_ok()
            && let Ok(Some(applied)) = self.certs.find(&order.from, order.seq)
            && applied.order != order
        {
            for vote in votes {
                if self.caught.contains(&vote.validator) {
                    continue;
                }
                if let Some(theirs) = applied.votes.iter().find(|theirs| theirs.validator == vote.validator) {
                    let one = (applied.order.clone(), theirs.clone());
                    self.caught_cheating(Cheat::TwoVotes { one, other: (order.clone(), vote) });
                }
            }
        }
    }

    /// Takes a work share for this epoch and passes it on to the other
    /// validators, so that it is in every statement whoever it reached.
    fn on_share(&mut self, share: Share) -> Response {
        if self.closer.frozen() || self.closer.decided().is_some() {
            return Response::Closing;
        }
        let work = self.committee.work();
        let math = work.math(self.committee.epoch());
        if !share.counts(math, &self.previous, work.target) {
            return Response::Invalid("not a work share for this epoch".into());
        }
        if self.shares.contains(&share) {
            return Response::Share { fresh: false };
        }
        // The target keeps the number near the one wanted. This only bounds a
        // statement while the target catches up, as after a sudden rise in
        // mining: ten times the number wanted, and never more than
        // `MAX_SHARES`. Validators hold nearly the same shares, and a
        // proposal writes each share once, so the bound does not shrink as
        // validators join.
        if self.shares.len() as u64 >= work.wanted(self.committee.epoch()).saturating_mul(10).min(MAX_SHARES) {
            return Response::Unavailable("this epoch has all the shares it takes".into());
        }
        self.shares.insert(share);
        let number = orien_ledger::work::judged(math, &self.previous, &share).unwrap_or(0);
        let record = borsh::to_vec(&(share, number)).expect("writing to memory cannot fail");
        // Not forced to disk share by share: a crash loses at most the last
        // moment's shares, which the other validators hold too.
        if let Err(error) = self.share_log.append(&record) {
            eprintln!("[{}] cannot record a work share: {error}", self.name);
        }
        for peer in self.share_peers.values() {
            let _ = peer.send(share);
        }
        Response::Share { fresh: true }
    }

    fn caught_cheating(&mut self, cheat: Cheat) {
        let Some(cheater) = cheat.cheater(&self.committee) else { return };
        if self.caught.contains(&cheater) {
            return;
        }
        if self.log {
            println!("[{}] caught validator {cheater} cheating; it loses its stake at the checkpoint", self.name);
        }
        self.caught.push(cheater);
        self.cheats.push(cheat);
    }

    fn on_query(&mut self, request: Request) -> Response {
        match request {
            Request::Info => Response::Info(NodeInfo {
                network: *self.committee.network(),
                validator: self.index,
                name: self.name.clone(),
                accounts: self.state.accounts() as u64,
                certificates: self.certs.len() as u64,
                keys_used: self.leaves.used(),
                keys_total: self.tree.capacity(),
                epoch: self.committee.epoch(),
                closing: self.closer.frozen(),
                epoch_started: self.previous_time,
            }),
            Request::Account(id) => Response::Account(self.state.account(&id).map(|account| {
                AccountView {
                    balance: account.balance,
                    seq: account.seq,
                    signer: account.signer.clone(),
                    spare: account.spare,
                    lock: self.state.lock(&id, account.seq).copied(),
                }
            })),
            Request::GetCertificate { account, seq } => match self.certs.find(&account, seq) {
                Ok(certificate) => Response::Certificate(certificate),
                Err(error) => Response::Unavailable(format!("cannot read certificate: {error}")),
            },
            Request::Sync { epoch, certs: from, messages, max } => {
                let mine = self.committee.epoch();
                let (mut certs, mut heard, mut decided) = (Vec::new(), Vec::new(), None);
                let (mut certs_total, mut messages_total) = (0, 0);
                if epoch == mine {
                    certs_total = self.certs.len() as u64;
                    let mut bytes = 0usize;
                    for place in from..certs_total.min(from.saturating_add(max as u64)) {
                        match self.certs.get(place as usize) {
                            Ok(Some(certificate)) => {
                                // Stay well under the frame limit.
                                bytes += 2048 * (certificate.votes.len() + 1);
                                certs.push(certificate);
                                if bytes > 4 << 20 {
                                    break;
                                }
                            }
                            _ => break,
                        }
                    }
                    let (said, total) = self.closer.messages(messages as usize, 64);
                    // Closing messages carry the statements, which list the
                    // epoch's work shares and can be large: stop well under
                    // the frame limit, always sending at least one.
                    let mut room = (12usize << 20).saturating_sub(bytes);
                    for message in said {
                        let size = borsh::to_vec(message).map_or(usize::MAX, |b| b.len());
                        if !heard.is_empty() && size > room {
                            break;
                        }
                        room = room.saturating_sub(size);
                        heard.push(message.clone());
                    }
                    messages_total = total as u64;
                } else if epoch < mine {
                    // The asker is behind. Show it how its epoch ended.
                    decided = self.checkpoint(epoch);
                }
                Response::Sync { epoch: mine, certs, certs_total, messages: heard, messages_total, decided }
            }
            Request::Log { epoch, statement, from, max } => Response::Log(
                (epoch == self.committee.epoch())
                    .then(|| self.closer.log(&statement, from as usize, max as usize).map(<[Hash32]>::to_vec))
                    .flatten(),
            ),
            Request::Payments { epoch, orders } => {
                let mut certs = Vec::new();
                let mut bytes = 0usize;
                if epoch == self.committee.epoch() {
                    for digest in orders {
                        let Some(place) = self.held.get(&digest) else { break };
                        let Ok(Some(certificate)) = self.certs.get(*place as usize) else { break };
                        bytes += 2048 * (certificate.votes.len() + 1);
                        certs.push(certificate);
                        if bytes > 4 << 20 {
                            break;
                        }
                    }
                }
                Response::Payments(certs)
            }
            Request::Snapshot { epoch, offset, max } => {
                let max = (max as usize).min(4 << 20);
                Response::Snapshot(self.epochs.state_chunk(epoch, offset, max).ok().flatten())
            }
            Request::Checkpoints { from, max } => {
                let until = self.committee.epoch().min(from.saturating_add(max.min(CHECKPOINTS_PAGE) as u64));
                Response::Checkpoints((from..until).map_while(|epoch| self.checkpoint(epoch)).collect())
            }
            Request::Locked { from, seq } => Response::Locked {
                epoch: self.committee.epoch(),
                escrow: self.state.escrow(&from, seq).cloned(),
                secret: self.state.revealed(&from, seq),
            },
            Request::History { account, from, max } | Request::Activity { account, from, max } => {
                let sent = matches!(request, Request::Activity { .. });
                let epoch = self.committee.epoch();
                let fees = self.state.fees();
                // This epoch's final payments so far, which its checkpoint
                // has yet to close.
                let pending = self
                    .applied
                    .iter()
                    .filter_map(|order| {
                        let (amount, counterparty, named) = match order.kind {
                            Kind::Payment if order.to == account => (order.amount, order.from, (order.from, order.seq)),
                            Kind::Claim { from, seq, .. } if order.to == account => {
                                (order.amount.saturating_sub(fees.on(&order.kind, order.amount)), from, (from, seq))
                            }
                            Kind::Return { seq } if order.to == account => (order.amount, order.from, (order.to, seq)),
                            Kind::Payment | Kind::Lock { .. } | Kind::Sell { .. } if order.from == account => {
                                (order.amount, order.to, (order.from, order.seq))
                            }
                            _ => return None,
                        };
                        let income = match order.kind {
                            _ if order.from == account && !matches!(order.kind, Kind::Claim { .. } | Kind::Return { .. }) => {
                                Income::Sent
                            }
                            Kind::Payment => Income::Payment,
                            Kind::Return { .. } => Income::Refund,
                            _ => Income::Claim,
                        };
                        Some(Received { epoch, time: None, income, amount, counterparty: Some(counterparty), order: Some(named) })
                    })
                    .collect();
                Response::History(self.history.page(&account, from, max, epoch, pending, sent))
            }
            Request::Sales(account) => Response::Sales {
                epoch: self.committee.epoch(),
                from: self.committee.sales_from(),
                sales: self.state.sales_of(&account),
            },
            Request::Locks => {
                let proofs = self.proofs.get_or_insert_with(|| self.start.proofs());
                Response::Locks { epoch: self.committee.epoch(), proof: proofs.locks().clone() }
            }
            Request::Shares { epoch, after, max } => {
                let shares = if epoch == self.committee.epoch() {
                    let from = match after {
                        Some(after) => std::ops::Bound::Excluded(after),
                        None => std::ops::Bound::Unbounded,
                    };
                    self.shares.range((from, std::ops::Bound::Unbounded)).take(max.min(20_000) as usize).copied().collect()
                } else {
                    Vec::new()
                };
                Response::Shares { epoch: self.committee.epoch(), shares }
            }
            Request::Work => Response::Work {
                epoch: self.committee.epoch(),
                seed: self.previous,
                target: self.committee.work().target,
            },
            Request::Proof(id) => {
                let proofs = self.proofs.get_or_insert_with(|| self.start.proofs());
                let account = self.start.account(&id).cloned().zip(proofs.path(&id));
                Response::Proof { epoch: self.committee.epoch(), account }
            }
            Request::Delegations(id) => {
                let proofs = self.proofs.get_or_insert_with(|| self.start.proofs());
                let record = self.start.delegations(&id).cloned().zip(proofs.delegations(&id));
                Response::Delegations { epoch: self.committee.epoch(), record }
            }
            Request::Operators => Response::Operators {
                epoch: self.committee.epoch(),
                from: self.committee.delegation_from(),
                operators: self.operators.get_or_insert_with(|| self.start.operators()).clone(),
            },
            Request::Release => Response::Release(env!("CARGO_PKG_VERSION").to_string()),
            Request::StakeProof(id) => self.stake_proof(&id),
            Request::UpdatesItself => Response::UpdatesItself(self.updates_itself),
            Request::KeyMark(root) if root == self.tree.root() => Response::KeyMark(self.own_mark()),
            Request::KeyMark(root) => {
                let fresh = self.fresh_key.as_ref().filter(|(_, tree)| self.fresh_made && tree.root() == root);
                let own = fresh.map(|(_, tree)| self.fresh_mark(tree));
                Response::KeyMark(own.or_else(|| self.shared.marks.lock().unwrap().get(&root)))
            }
            Request::Pending(id) => Response::Pending(self.unfinished.get(&id).cloned()),
            Request::Root => Response::Root(*self.root.get_or_insert_with(|| self.state.root())),
            Request::Evidence(id) => Response::Evidence(
                self.unfinished.get(&id).cloned().zip(self.conflicts.get(&id).cloned()),
            ),
            Request::SubmitOrder(_)
            | Request::SubmitCertificate(_)
            | Request::Confirm(_)
            | Request::SubmitShare(_)
            | Request::Close { .. }
            | Request::Links { .. } => Response::Invalid("not a query".into()),
        }
    }

    /// The note of a tree that this validator has made and not used yet.
    fn fresh_mark(&self, tree: &KeyTree) -> KeyMark {
        KeyMark { count: 0, tag: tree.mark(self.committee.network(), 0) }
    }

    /// This validator's note of how many one-time keys it has used, for the
    /// others to keep. None from one that may not sign: its count is not to
    /// be relied on.
    fn own_mark(&mut self) -> Option<KeyMark> {
        if !matches!(self.signing, Signing::Clear) {
            return None;
        }
        self.told.bring_up_to(self.leaves.used(), self.durable);
        let count = self.told.count;
        (count > 0).then(|| KeyMark { count, tag: self.tree.mark(self.committee.network(), count) })
    }

    /// The proof that this validator backs `account`'s stake, for the
    /// account's wallet to add to it. The first stake order carried the same
    /// one, for all to see, but no validator keeps an epoch's orders once the
    /// epoch is over.
    ///
    /// Safe to give to anyone: it is good for that account alone, at the
    /// address its stake already names, and is made with the one-time key set
    /// apart for it (`STAKE_PROOF_LEAF`), which gives the same signature
    /// every time. Nothing the asker sends is signed.
    fn stake_proof(&mut self, account: &AccountId) -> Response {
        let named = self.state.account(account).and_then(|account| account.validator.as_ref());
        let Some(named) = named.filter(|named| named.root == self.tree.root() && named.height == self.tree.height()) else {
            return Response::StakeProof(None);
        };
        // A stake order names the key tree, and would put this one back if it
        // became final after a checkpoint had replaced it: the validator
        // would then lose its place, signing with a key nobody lists.
        if self.next_key.is_some() || self.building_key || self.outdated.is_some() {
            return Response::Unavailable("this validator is about to change its signing keys".into());
        }
        let known = self.stake_proof.as_ref().is_some_and(|(id, validator, _)| id == account && validator == named);
        if !known {
            let proof = sign_stake_proof(&self.tree, self.committee.network(), account, &named.address);
            self.stake_proof = Some((*account, named.clone(), proof));
        }
        Response::StakeProof(self.stake_proof.clone().map(|(_, validator, proof)| (validator, proof)))
    }

    /// The checkpoint that closed `epoch`, with its proof, if it is on disk.
    fn checkpoint(&self, epoch: u64) -> Option<Decided> {
        let bytes = self.epochs.checkpoint(epoch).ok()??;
        borsh::from_slice(&bytes).ok()
    }
}

/// Whether a connection may open with `request` from a validator's address
/// that has gone past the limits wallets are held to: only what validators
/// send each other to keep up, close epochs and pass shares on. What
/// wallets, miners and the Market ask is turned away as theirs would be.
fn between_validators(request: &Request) -> bool {
    matches!(
        request,
        Request::Sync { .. }
            | Request::Close { .. }
            | Request::Log { .. }
            | Request::Payments { .. }
            | Request::Snapshot { .. }
            | Request::Checkpoints { .. }
            | Request::Shares { .. }
            | Request::SubmitShare(_)
            | Request::KeyMark(_)
    )
}

/// Checks, every `check_every` for as long as it is one of the current
/// validators, that the validator at `address` answers wallets there: over
/// a fresh connection, asking what a wallet asks first. That address is the
/// one its stake names and wallets and miners are given. The answers it
/// gives this validator over their own connections prove nothing of the
/// kind: a validator lets the others in where it may turn wallets away.
/// (One that lets in only the validators' addresses passes this check all
/// the same. Miners report that they cannot reach it, which its operator is
/// shown, but which costs it nothing: see `reach`.)
fn check_like_a_wallet(shared: Arc<Shared>, address: String) {
    const WAIT: Duration = Duration::from_secs(10);
    let member = || shared.committee().members().iter().any(|m| m.address == address);
    // What was known of it the last time it was a validator is long stale.
    shared.failing.lock().unwrap().remove(&address);
    while member() && !shared.stopping.load(Ordering::SeqCst) {
        let network = *shared.committee().network();
        let answered = crate::client::answers_wallets(&address, &network, WAIT);
        shared.heard_from(&address, answered);
        let slept = Instant::now();
        while slept.elapsed() < shared.check_every && member() && !shared.stopping.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(200));
        }
    }
}

/// Keeps this validator caught up with one other. Every round it asks the
/// peer for the certificates and closing messages it has not read yet.
/// If the peer is in a later epoch, it asks how this validator's epoch
/// ended and for the state the next one starts from.
/// Keeps up with one other validator, for as long as it is one of the
/// current epoch's validators.
fn sync_with_peer(shared: Arc<Shared>, address: String, interval: Duration) {
    // An answer can carry megabytes of closing messages, which take more
    // than a few seconds to cross an ocean on a connection starting slowly.
    const TIMEOUT: Duration = Duration::from_secs(15);
    /// How many certificates one answer is asked for, and how many closing
    /// messages every release sends in one at most.
    const CERTS_AT_ONCE: usize = 256;
    const MESSAGES_AT_ONCE: usize = 64;
    /// How long one round of reading may go on before this validator's own
    /// standing is looked at again. The next round goes on from there.
    const SYNC_ROUND: Duration = Duration::from_secs(60);
    let named: String = address.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let cursor_file = |epoch: u64| Epochs::folder_in(&shared.data_dir, epoch).join(format!("sync-{named}.cursor"));
    // Its place in the current list, if it is still in it.
    let place = || shared.committee().members().iter().position(|m| m.address == address).map(|p| p as u16);
    let stopping = || shared.stopping.load(Ordering::SeqCst) || place().is_none();
    let (mut epoch, mut certs, mut messages) = (u64::MAX, 0u64, 0u64);
    let mark_every = restored::MARK_EVERY.min(shared.check_every);
    let (mut marked, mut asked_in): (Option<Instant>, Option<u64>) = (None, None);
    loop {
        if !rest_between_rounds(&shared, interval, stopping) {
            return;
        }
        let Some(standing) = shared.finish(shared.ask(|reply| Command::Standing { reply })) else { return };
        if standing.epoch != epoch {
            epoch = standing.epoch;
            messages = 0;
            certs = fs::read_to_string(cursor_file(epoch)).ok().and_then(|text| text.trim().parse().ok()).unwrap_or(0);
        }

        let reading = Instant::now();
        // Whether it has nothing more to give for this epoch.
        let mut read = false;
        loop {
            if stopping() {
                return;
            }
            let request = Request::Sync { epoch, certs, messages, max: CERTS_AT_ONCE as u32 };
            let (answer, tried) = rpc_timed(&address, &request, TIMEOUT);
            shared.links.lock().unwrap().count(&address, &tried, unix_now());
            let Ok(Response::Sync { epoch: theirs, certs: got, certs_total, messages: heard, messages_total, decided }) =
                answer
            else {
                break;
            };
            if theirs > epoch {
                // The peer has moved on. Learn how this epoch ended, and if
                // this validator cannot work out the resulting state, take
                // it from the peer. It is checked against the checkpoint.
                if let Some(message) = decided.map(Message::Decided)
                    && genuine(&shared.committee(), &message)
                {
                    let _ = shared.finish(shared.ask(|reply| Command::Close { epoch, message, reply }));
                }
                let needs_state = shared
                    .finish(shared.ask(|reply| Command::Standing { reply }))
                    .filter(|standing| standing.epoch == epoch)
                    .and_then(|standing| standing.needs_state);
                let until = Instant::now() + CATCH_UP_TIME;
                // One epoch behind: the next epoch's state. Further behind,
                // or if that state is gone: every checkpoint since, and the
                // state of the peer's own epoch.
                let one_step = needs_state.filter(|_| theirs == epoch + 1);
                if let Some(root) = one_step
                    && let Some(bytes) = fetch_snapshot(&shared, &address, epoch + 1, &root, TIMEOUT, until)
                {
                    let _ = shared.commands.send(Command::Snapshot { epoch: epoch + 1, bytes });
                } else if (theirs > epoch + 1 || needs_state.is_some())
                    && let Some((chain, bytes)) = fetch_jump(&shared, &address, epoch, theirs, TIMEOUT, until)
                {
                    let _ = shared.commands.send(Command::Jump { chain, bytes });
                }
                break;
            }
            if theirs < epoch {
                break;
            }
            if certs > certs_total || messages > messages_total {
                // The peer's lists are shorter than what was read from them:
                // it was wiped and restarted. Read them again from the top.
                (certs, messages) = (0, 0);
                continue;
            }
            if got.is_empty() && heard.is_empty() {
                read = certs == certs_total && messages == messages_total;
                break;
            }
            if got.len() > CERTS_AT_ONCE || heard.len() > MESSAGES_AT_ONCE {
                // More than was asked for: no validator answers so.
                break;
            }
            // A validator hands over only what held up when it took it. At
            // the first thing that does not, the rest waits for the next
            // round, so one that makes up an endless list costs this thread
            // one of its entries a round.
            let mut sound = true;
            for certificate in got {
                certs += 1;
                match shared.finish(shared.ingest(certificate, false, None)) {
                    None => return,
                    Some(Response::Invalid(_)) => {
                        sound = false;
                        break;
                    }
                    Some(_) => {}
                }
            }
            if sound {
                for message in heard {
                    messages += 1;
                    if !genuine(&shared.committee(), &message) {
                        sound = false;
                        break;
                    }
                    let _ = shared.finish(shared.ask(|reply| Command::Close { epoch, message, reply }));
                }
            }
            let _ = fs::write(cursor_file(epoch), certs.to_string());
            read = sound && certs >= certs_total && messages >= messages_total;
            if !sound || reading.elapsed() > SYNC_ROUND || (certs >= certs_total && messages >= messages_total) {
                break;
            }
        }
        if !read {
            continue;
        }
        // The notes the peer keeps for this validator, now and then. While it
        // checks its records, the peer counts as heard once it has nothing
        // more to give, these included.
        let due = marked.is_none_or(|at| at.elapsed() >= mark_every);
        if due {
            marked = Some(Instant::now());
        }
        if due || (standing.checking && asked_in != Some(epoch)) {
            let ask = |root: &Hash32| Ok(ask_mark(&address, *root, TIMEOUT)?.map(|mark| (*root, mark)));
            if let Ok(notes) = standing.asks_about.iter().map(ask).collect::<Result<Vec<_>>>() {
                asked_in = Some(epoch);
                let marks = notes.into_iter().flatten().collect();
                let _ = shared.commands.send(Command::Read { epoch, address: address.clone(), marks });
            }
        }
        // And the peer's own note, to keep for it.
        if due {
            let committee = shared.committee();
            // Anyone can stake with the address of another, so there may be
            // more than one.
            for member in committee.members().iter().filter(|member| member.address == address) {
                if let Ok(Some(mark)) = ask_mark(&address, member.root, TIMEOUT) {
                    shared.marks.lock().unwrap().keep(member.root, mark, &committee);
                }
            }
        }
    }
}

/// Asks the validator at `address` for the note it keeps of the key tree
/// `root`, or its own if that is its own. An error if it gave no answer.
fn ask_mark(address: &str, root: Hash32, timeout: Duration) -> Result<Option<KeyMark>> {
    Ok(match rpc(address, &Request::KeyMark(root), timeout)? {
        Response::KeyMark(mark) => mark,
        // Validators on an older release do not know the question.
        _ => None,
    })
}

/// Waits between two rounds of asking a peer. While an epoch is closing,
/// every moment of delay is a moment in which nobody can pay. So the wait is
/// cut short as soon as a close begins, and stays short until it is over.
/// Returns false once `stopping` says to stop.
fn rest_between_rounds(shared: &Shared, interval: Duration, stopping: impl Fn() -> bool) -> bool {
    let quick = interval.min(Duration::from_millis(40));
    let slept = Instant::now();
    loop {
        if stopping() {
            return false;
        }
        let pause = if shared.closing.load(Ordering::Relaxed) { quick } else { interval };
        if slept.elapsed() >= pause {
            return true;
        }
        thread::sleep(Duration::from_millis(10).min(pause));
    }
}

/// Fetches from one other validator the pinned logs this one still needs for
/// a close, for as long as the other is one of the current epoch's
/// validators. On a thread and a connection of its own: a log is small, and
/// must not wait behind the megabytes of closing messages `sync_with_peer`
/// reads from the same peer.
fn fetch_logs_from_peer(shared: Arc<Shared>, address: String, interval: Duration) {
    /// How long the peer may be silent before it is asked again, over a new
    /// connection.
    const TIMEOUT: Duration = Duration::from_secs(15);
    /// How long a log is left to the validator it belongs to before every
    /// peer is asked for it.
    const PATIENCE: Duration = Duration::from_millis(400);
    let place = || shared.committee().members().iter().position(|m| m.address == address).map(|p| p as u16);
    let stopping = || shared.stopping.load(Ordering::SeqCst) || place().is_none();
    let mut line = None;
    while rest_between_rounds(&shared, interval, stopping) {
        let Some(standing) = shared.finish(shared.ask(|reply| Command::Standing { reply })) else { return };
        if standing.wanted.is_empty() {
            // Not kept open from one close to the next.
            line = None;
        }
        for wanted in standing.wanted {
            if stopping() {
                return;
            }
            // Each is asked of its own validator first, and of everyone once
            // that has taken too long.
            if Some(wanted.validator) == place() || wanted.age > PATIENCE {
                fetch_log(&shared, &address, &mut line, standing.epoch, &wanted, TIMEOUT);
            }
        }
    }
}

/// How long fetching the checkpoints and the state to catch up with may
/// take from one validator, all told. Long enough for a large state over a
/// slow link. Validators keep the states of their last few epochs, so the one
/// being fetched is still there when they move on to the next.
const CATCH_UP_TIME: Duration = Duration::from_secs(2 * 3600);
/// How often at most the log says that one validator's state is too large.
const SAY_TOO_LARGE_EVERY: Duration = Duration::from_secs(600);
/// The largest state fetched from another validator: millions of accounts.
/// More once this validator's own state is large (see `largest_state`).
const LARGE_STATE: u64 = 512 << 20;
/// How many times its own state's size a validator expects at most, however
/// long it was away.
const STATE_GROWTH: u64 = 16;
/// The most of a state one answer is asked to carry.
const STATE_PIECE: usize = 4 << 20;
/// The longest log of an epoch's payments fetched, on a network whose epochs
/// hold fewer than a quarter of this: 32 MB of digests, and twenty times the
/// payments that fill an epoch on the live network.
const LONG_LOG: u64 = 1_000_000;
const CHECKPOINTS_AT_ONCE: usize = 64;

/// The most bytes of state this validator takes from another.
fn largest_state(data_dir: &Path, epoch: u64) -> u64 {
    let own = fs::metadata(Epochs::folder_in(data_dir, epoch).join("state")).map_or(0, |file| file.len());
    own.saturating_mul(STATE_GROWTH).max(LARGE_STATE)
}

/// The checkpoints that closed epochs `from` to `to − 1`, and the state
/// epoch `to` started from, fetched from one peer. Each checkpoint is
/// checked against the validators of its epoch as it arrives, so a peer can
/// keep this going only with checkpoints the network really agreed on. The
/// core checks it all again before using any of it.
fn fetch_jump(
    shared: &Shared,
    address: &str,
    from: u64,
    to: u64,
    timeout: Duration,
    until: Instant,
) -> Option<(Vec<Decided>, Vec<u8>)> {
    let mut committee = Committee::clone(&shared.committee());
    // An epoch's seed is the checkpoint before it.
    let mut previous = *shared.seed.read().unwrap();
    if committee.epoch() != from {
        return None;
    }
    let mut chain: Vec<Decided> = Vec::new();
    while from + (chain.len() as u64) < to {
        if Instant::now() > until || shared.stopping.load(Ordering::SeqCst) {
            return None;
        }
        let request = Request::Checkpoints { from: from + chain.len() as u64, max: CHECKPOINTS_PAGE };
        let Ok(Response::Checkpoints(page)) = rpc(address, &request, timeout) else { return None };
        if page.is_empty() || page.len() > CHECKPOINTS_AT_ONCE {
            return None;
        }
        for decided in page {
            if from + chain.len() as u64 == to {
                break;
            }
            let checkpoint = &decided.checkpoint;
            if checkpoint.previous != previous || close::verify_decided(&committee, &decided).is_err() {
                return None;
            }
            previous = checkpoint.digest();
            committee = committee.following(checkpoint.validators.clone()).with_target(checkpoint.target);
            chain.push(decided);
        }
    }
    let root = chain.last()?.checkpoint.state;
    let bytes = fetch_snapshot(shared, address, to, &root, timeout, until)?;
    Some((chain, bytes))
}

/// Fetches the state `epoch` starts from, in pieces, and checks that it is
/// the one with this root.
fn fetch_snapshot(
    shared: &Shared,
    address: &str,
    epoch: u64,
    root: &Hash32,
    timeout: Duration,
    until: Instant,
) -> Option<Vec<u8>> {
    let largest = largest_state(&shared.data_dir, shared.committee().epoch());
    let gathered = gather_state(largest, |offset| {
        if Instant::now() > until || shared.stopping.load(Ordering::SeqCst) {
            return None;
        }
        let request = Request::Snapshot { epoch, offset, max: STATE_PIECE as u32 };
        match rpc(address, &request, timeout) {
            Ok(Response::Snapshot(piece)) => piece,
            _ => None,
        }
    });
    let bytes = match gathered {
        Ok(bytes) => bytes,
        Err(NoState::TooLarge(size)) => {
            shared.say_too_large(address, epoch, size, largest);
            return None;
        }
        Err(NoState::Broken) => return None,
    };
    // Junk stops here, on this thread, and never takes the core's time.
    let state = State::from_snapshot(&bytes, shared.fee).ok()?;
    (state.root() == *root).then_some(bytes)
}

/// What the log says when a state is too large to fetch.
fn too_large(address: &str, epoch: u64, size: u64, largest: u64) -> String {
    format!(
        "SYNC STOPPED BY THE SIZE LIMIT: the validator at {address} says the state of epoch {epoch} is {size} bytes, \
         and this validator takes at most {largest}. It cannot catch up from that validator. If the others say the \
         same, this release's limit is too low."
    )
}

/// Why a state could not be put together.
#[derive(Debug, PartialEq, Eq)]
enum NoState {
    /// It is said to be this many bytes, more than this validator takes.
    TooLarge(u64),
    /// The pieces stopped coming, or do not fit together.
    Broken,
}

/// Puts a state together from the pieces `fetch` gives for each offset, each
/// with the size of the whole. Gives up on a whole larger than `largest`,
/// one that changes size on the way, and a piece that is empty or more than
/// was asked for.
fn gather_state(largest: u64, mut fetch: impl FnMut(u64) -> Option<(Vec<u8>, u64)>) -> Result<Vec<u8>, NoState> {
    let mut bytes = Vec::new();
    let mut whole = None;
    loop {
        let (piece, total) = fetch(bytes.len() as u64).ok_or(NoState::Broken)?;
        let have = (bytes.len() + piece.len()) as u64;
        if *whole.get_or_insert(total) != total {
            return Err(NoState::Broken);
        }
        if total > largest {
            return Err(NoState::TooLarge(total));
        }
        if piece.len() > STATE_PIECE || have > total {
            return Err(NoState::Broken);
        }
        if have == total {
            bytes.extend_from_slice(&piece);
            return Ok(bytes);
        }
        if piece.is_empty() {
            return Err(NoState::Broken);
        }
        bytes.extend_from_slice(&piece);
    }
}

/// Fetches a pinned log from a peer, and then the payments in it that this
/// validator lacks, in the order the log lists them. Asks over `line`, which
/// is opened if need be and closed when it fails.
fn fetch_log(
    shared: &Arc<Shared>,
    address: &str,
    line: &mut Option<TcpStream>,
    epoch: u64,
    wanted: &Wanted,
    timeout: Duration,
) {
    const AT_ONCE: usize = 50_000;
    let mut ask = |request: &Request| -> io::Result<Response> {
        let mut open = match line.take() {
            Some(open) => open,
            None => connect(address, timeout)?,
        };
        let answer = exchange(&mut open, request)?;
        *line = Some(open);
        Ok(answer)
    };
    // The length is the word of the validator whose log it is. An honest one
    // stops work once the epoch is full, far below this.
    if wanted.pin.length > shared.longest_log {
        return;
    }
    let mut orders: Vec<Hash32> = Vec::new();
    while (orders.len() as u64) < wanted.pin.length {
        let request = Request::Log { epoch, statement: wanted.statement, from: orders.len() as u64, max: AT_ONCE as u32 };
        match ask(&request) {
            Ok(Response::Log(Some(page))) if !page.is_empty() && page.len() <= AT_ONCE => orders.extend(page),
            _ => return,
        }
    }
    let statement = wanted.statement;
    let Some(missing) = shared.finish(shared.ask(|reply| Command::Log { statement, orders, reply })) else { return };
    for wanted in missing.chunks(128) {
        let request = Request::Payments { epoch, orders: wanted.to_vec() };
        let Ok(Response::Payments(certificates)) = ask(&request) else { return };
        if certificates.len() > wanted.len() {
            return;
        }
        let complete = certificates.len() == wanted.len();
        for certificate in certificates {
            if shared.finish(shared.ingest(certificate, false, None)).is_none() {
                return;
            }
        }
        if !complete {
            return;
        }
    }
}

/// Sends this validator's closing messages to one other, in order. A
/// message that cannot be delivered is dropped: the other validator also
/// asks for what it has missed.
/// The most shares passed on to a validator in one go.
const SHARES_AT_ONCE: usize = 500;

/// Passes work shares on to one other validator, many at a time: every
/// share waiting is written before any answer is read, so a far-away
/// validator gets a whole batch in one round trip instead of one share per
/// round trip. One at a time, a link of 150 ms carries under seven shares a
/// second, fewer than a busy hour brings.
fn push_shares_to_peer(address: String, queue: Receiver<Share>) {
    use std::io::Write;
    let mut stream: Option<TcpStream> = None;
    while let Ok(first) = queue.recv() {
        let mut batch = vec![first];
        batch.extend(queue.try_iter().take(SHARES_AT_ONCE - 1));
        for _ in 0..2 {
            if stream.is_none() {
                // Patient: a share new to that validator waits its turn
                // to be checked there.
                stream = connect(&address, Duration::from_secs(10)).ok();
            }
            let Some(open) = stream.as_mut() else { continue };
            let sent = (|| -> io::Result<()> {
                let mut bytes = Vec::new();
                for share in &batch {
                    let request = borsh::to_vec(&Request::SubmitShare(*share))?;
                    write_frame(&mut bytes, &request)?;
                }
                open.write_all(&bytes)?;
                for _ in &batch {
                    read_frame(open)?.ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "connection closed"))?;
                }
                Ok(())
            })();
            if sent.is_ok() {
                break;
            }
            stream = None;
        }
    }
}

/// How long a closing message or payment may take to reach another
/// validator and be answered. A proposal for a busy hour is about a
/// megabyte; over a 150 ms link, on a connection idle since the last close
/// and so starting slowly again, it takes over a second. With a one-second
/// limit it failed twice and was dropped, and a validator on another
/// continent heard the close only by asking for it, seconds later.
const PUSH_PATIENCE: Duration = Duration::from_secs(15);

fn push_to_peer(address: String, queue: Receiver<Request>) {
    let mut stream: Option<TcpStream> = None;
    for request in queue {
        for _ in 0..2 {
            if stream.is_none() {
                stream = connect(&address, PUSH_PATIENCE).ok();
            }
            let sent = stream.as_mut().is_some_and(|open| exchange(open, &request).is_ok());
            if sent {
                break;
            }
            stream = None;
        }
    }
}

/// The layout and encoding of a validator's files. Raised whenever either
/// changes in a way an older or newer version would misread.
const DATA_FORMAT: &str = "7";

/// Formats this version reads as they are and upgrades in place: format 6
/// differs only in state snapshots, which now also hold locked payments and
/// revealed secrets, and a format 6 snapshot reads as one with none.
const UPGRADES_FROM: &[&str] = &["6"];

/// The Orien network that went live on 2026-11-14.
const LIVE_NETWORK: &str = "8f1833742a76431b7e0912ebbab49f3669dd423fb2fbbf0612b8ade911ac1452";

/// The first epoch in which locked payments may be made on the live
/// network: epoch 15, which begins at 2026-11-15 12:11:05 UTC, a few hours
/// after the release that opens them, so every validator runs it first.
const LIVE_LOCKS_FROM: u64 = 15;

/// The first epoch on the live network in which anyone may claim a locked
/// payment for its payee: epoch 23, which begins at 2026-11-15 20:11 UTC,
/// after release 1.6.0 has reached every validator.
const LIVE_OPEN_CLAIMS_FROM: u64 = 23;

/// The first epoch in which a network lets anyone claim a locked payment
/// for its payee: on the live network the one set above, and from the start
/// on any other network.
pub fn open_claims_from(network: &Hash32) -> u64 {
    if network.to_string() == LIVE_NETWORK { LIVE_OPEN_CLAIMS_FROM } else { 0 }
}

/// Whether `network` is the live Orien network, the one releases are for.
pub fn is_live(network: &Hash32) -> bool {
    network.to_string() == LIVE_NETWORK
}

/// The notices of upgrades this release announces to the live network, as
/// `orien_ledger::work::LIVE_NOTICES` writes them.
pub fn live_notices() -> Vec<Notice> {
    orien_ledger::work::LIVE_NOTICES
        .iter()
        .map(|(from, version, signature)| {
            let version = Version::parse(version).expect("a live notice names a version as three numbers");
            let bytes = hex::decode(signature).expect("a live notice's signature is hexadecimal");
            let signature = borsh::from_slice(&bytes).expect("a live notice's signature is a key tree signature");
            Notice { from: *from, version, signature }
        })
        .collect()
}

/// The first epoch in which a network takes locked payments: on the live
/// network the one set above, and from the start on any other network.
pub fn locks_from(network: &Hash32) -> u64 {
    if network.to_string() == LIVE_NETWORK { LIVE_LOCKS_FROM } else { 0 }
}

/// A state as the node works with it: set to the epoch it is in, and to the
/// epochs its network opens locked payments, staking behind validators and
/// sales at.
fn ready(mut state: State, epoch: u64, network: &Hash32, delegation_from: u64, sales_from: u64) -> State {
    state.set_epoch(epoch);
    state.set_locks_from(locks_from(network));
    state.set_open_claims_from(open_claims_from(network));
    state.set_delegation_from(delegation_from);
    state.set_sales_from(sales_from);
    state
}

/// A data directory belongs to one network and is written in one format.
/// Refuse to reuse it for another network, or to read a format this version
/// does not write: misreading old records could make a validator forget
/// payments it applied or votes it promised.
fn claim_data_dir(dir: &Path, network: &Hash32) -> Result<()> {
    fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let (marker, format) = (dir.join("network"), dir.join("format"));
    match fs::read_to_string(&marker) {
        Ok(existing) if existing.trim() == network.to_string() => {
            // Directories from before the marker existed count as format 1.
            let found = fs::read_to_string(&format).unwrap_or_else(|_| "1".into());
            if UPGRADES_FROM.contains(&found.trim()) {
                write_replacing(&format, DATA_FORMAT.as_bytes(), true)
                    .with_context(|| format!("cannot upgrade {}", dir.display()))?;
            } else if found.trim() != DATA_FORMAT {
                bail!(
                    "{} was written in data format {}, and this version reads and writes format \
                     {DATA_FORMAT}. Use a fresh data directory, and only if the whole network is \
                     starting over.",
                    dir.display(),
                    found.trim()
                );
            }
            Ok(())
        }
        Ok(_) => bail!(
            "{} holds data from a different network; use another data directory",
            dir.display()
        ),
        Err(_) => {
            fs::write(&format, DATA_FORMAT)?;
            Ok(fs::write(&marker, network.to_string())?)
        }
    }
}

/// The highest number among the one-time keys of `root` that final votes in
/// this validator's latest stored checkpoints were made with.
fn highest_final_vote(epochs: &Epochs, genesis: &Genesis, root: &Hash32) -> Result<Option<u32>> {
    let read = |epoch: u64| -> Result<Option<Decided>> {
        Ok(epochs.checkpoint(epoch)?.and_then(|bytes| borsh::from_slice(&bytes).ok()))
    };
    let first = epochs.current().saturating_sub(restored::LOOK_BACK);
    // Which place this validator had in each epoch's list.
    let mut place = match first {
        0 => genesis.validators.iter().position(|validator| validator.root == *root),
        _ => read(first - 1)?.and_then(|before| before.checkpoint.validators.iter().position(|m| m.root == *root)),
    };
    let mut highest = None;
    for epoch in first..epochs.current() {
        let Some(decided) = read(epoch)? else {
            place = None;
            continue;
        };
        let own = decided.precommits.iter().filter(|vote| Some(vote.validator as usize) == place);
        highest = own.map(|vote| vote.signature.leaf).max().max(highest);
        place = decided.checkpoint.validators.iter().position(|member| member.root == *root);
    }
    Ok(highest)
}

/// A running validator. Stops when dropped.
pub struct Node {
    pub addr: SocketAddr,
    /// Its place among the genesis file's validators, if it is one of them.
    pub index: Option<u16>,
    pub name: String,
    shared: Arc<Shared>,
    core: Option<JoinHandle<()>>,
    /// Waits on the task that takes connections in, as nothing works
    /// without it.
    listener: Option<JoinHandle<()>>,
    /// The threads that look after the connections (see `front`).
    workers: Option<front::Workers>,
}

impl Node {
    pub fn connection_stats(&self) -> ConnectionStats {
        self.shared.admission().stats()
    }

    /// Read the core's current position without opening a wallet connection.
    /// Node::index is the original launch seat, not the current member index.
    pub fn local_membership(&self, wait: Duration) -> Option<(u64, Option<orien_ledger::Member>)> {
        let (info, committee) = self.local_status(wait)?;
        let member = info.validator.and_then(|i| committee.members().get(usize::from(i))).cloned();
        Some((info.epoch, member))
    }

    /// Pair the core's current seat and closing status with the committee it
    /// actually follows. A checkpoint during the read makes the caller retry.
    pub fn local_status(&self, wait: Duration) -> Option<(NodeInfo, Arc<Committee>)> {
        let asked = self.shared.ask(|reply| Command::Query { request: Request::Info, reply });
        let answer = self.shared.finish(async { tokio::time::timeout(wait, asked).await });
        let Response::Info(info) = answer.ok()?? else { return None };
        let committee = self.shared.committee();
        (info.epoch == committee.epoch() && info.network == *committee.network()).then_some((info, committee))
    }

    /// Starts a validator. Pass a listener to use a socket that is already
    /// bound; otherwise the configured or genesis address is bound.
    pub fn start(config: NodeConfig, listener: Option<TcpListener>) -> Result<Node> {
        config.genesis.validate().map_err(|e| anyhow!("invalid genesis: {e}"))?;
        let mut genesis_committee = Committee::new(&config.genesis);
        let network = *genesis_committee.network();
        if let Some(epoch) = config.resilience_from {
            if is_live(&network) {
                bail!("the live network applies its own rules; a rehearsal setting is refused there");
            }
            genesis_committee = genesis_committee.with_resilience_from(epoch);
        }
        let rehearsing = config.versions_from.is_some()
            || config.stakers_25_from.is_some()
            || config.sales_from.is_some()
            || config.release_version.is_some()
            || !config.notices.is_empty();
        if rehearsing && is_live(&network) {
            bail!("the live network applies its own rules; a rehearsal setting is refused there");
        }
        if let Some(epoch) = config.versions_from {
            genesis_committee = genesis_committee.with_versions_from(epoch);
        }
        if let Some(epoch) = config.stakers_25_from {
            genesis_committee = genesis_committee.with_stakers_25_from(epoch);
        }
        if let Some(epoch) = config.sales_from {
            genesis_committee = genesis_committee.with_sales_from(epoch);
        }
        // What this validator's statements say about its release, once the
        // network notes releases.
        let release = Release {
            version: config.release_version.unwrap_or_else(Version::this_build),
            notices: match is_live(&network) {
                true => live_notices(),
                false => config.notices.clone(),
            },
        };
        let original = KeyTree::generate(config.key.seed, config.key.height);
        // A launch seat is named in the genesis file. Any other validator
        // starts outside the list, follows the checkpoints, and takes part
        // once a stake gets it chosen.
        let index = config
            .genesis
            .validators
            .iter()
            .position(|v| v.root == original.root() && v.height == config.key.height);
        let info = index.map(|index| &config.genesis.validators[index]);
        let name = info.map_or_else(|| format!("new-{}", original.root().short()), |info| info.name.clone());
        let genesis_address = info.map(|info| info.address.clone());
        if genesis_address.is_none() && config.listen.is_none() && listener.is_none() {
            bail!("this validator is not in the genesis file, so it needs an address to listen on (--listen)");
        }
        let data_dir = config.data_dir.clone();

        claim_data_dir(&data_dir, &network)?;
        let epochs = Epochs::open(&data_dir, config.durable)?;
        let epoch = epochs.current();
        // The validators of the current epoch, and the checkpoint before it.
        let (committee, previous, previous_time) = match epoch {
            0 => (genesis_committee, network, config.genesis.start_time),
            _ => {
                let bytes = epochs
                    .checkpoint(epoch - 1)?
                    .ok_or_else(|| anyhow!("the checkpoint that closed epoch {} is missing", epoch - 1))?;
                let decided: Decided = borsh::from_slice(&bytes).context("a stored checkpoint is corrupt")?;
                let checkpoint = decided.checkpoint;
                let committee = genesis_committee
                    .at_epoch(epoch - 1)
                    .following(checkpoint.validators.clone())
                    .with_target(checkpoint.target);
                (committee, checkpoint.digest(), checkpoint.time)
            }
        };

        // Which key tree this validator signs with now: the one it was
        // given, or a replacement it built later and a checkpoint adopted.
        let stored = |file: &str| -> Result<Option<(ValidatorKey, KeyTree)>> {
            let path = data_dir.join(file);
            if !path.exists() {
                return Ok(None);
            }
            let key = ValidatorKey::load(&path)?;
            let tree = KeyTree::generate(key.seed, key.height);
            Ok(Some((key, tree)))
        };
        let mut next_key = stored("next.key")?;
        let mut fresh_key = stored("fresh.key")?;
        let listed = |tree: &KeyTree| place_of(&committee, &tree.root()).is_some();
        let current = stored("current.key")?;
        let tree = if fresh_key.as_ref().is_some_and(|(_, tree)| listed(tree)) {
            fs::rename(data_dir.join("fresh.key"), data_dir.join("current.key"))?;
            fresh_key.take().expect("checked above").1
        } else if next_key.as_ref().is_some_and(|(_, tree)| listed(tree)) {
            // It took over just before a restart; the file was not renamed.
            fs::rename(data_dir.join("next.key"), data_dir.join("current.key"))?;
            next_key.take().expect("checked above").1
        } else if let Some((_, tree)) = current {
            // A replacement adopted earlier, whether or not this validator
            // is in this epoch's list.
            tree
        } else {
            original
        };
        let place = place_of(&committee, &tree.root());

        let state = match epochs.snapshot()? {
            Some(snapshot) => {
                State::from_snapshot(&snapshot, config.genesis.fee).context("the state snapshot is corrupt")?
            }
            None => State::from_genesis(&config.genesis),
        };
        let mut state = ready(state, epoch, &config.genesis.id(), config.genesis.delegation_from(), committee.sales_from());
        let start = state.clone();
        let (mut applied, mut digests, mut held) = (Vec::new(), Vec::new(), HashMap::new());
        let mut pin = Pin::start(epoch);
        let certs = CertLog::open(&epochs.log(), |certificate| {
            let order = &certificate.order;
            let _ = state.apply(order);
            let digest = order.digest(&network);
            held.insert(digest, applied.len() as u32);
            applied.push(order.clone());
            digests.push(digest);
            pin.add(&digest);
        })?;
        let mut unfinished = HashMap::new();
        let orders = OrderLog::open(&data_dir.join("orders.log"), config.durable, |signed| {
            let order = &signed.order;
            let live = binds(&state, &network, signed);
            if live {
                state.restore_lock(order.from, order.seq, order.digest(&network));
                hold(&mut unfinished, signed.clone());
            }
            live
        })?;
        promise(&mut state, &network, &unfinished);
        let mut conflicts = HashMap::new();
        let conflict_log = OrderLog::open(&data_dir.join("conflicts.log"), config.durable, |signed| {
            let order = &signed.order;
            let live = order.seq == state.seq(&order.from)
                && unfinished.contains_key(&order.from)
                && binds(&state, &network, signed);
            if live {
                conflicts.entry(order.from).or_insert_with(|| signed.clone());
            }
            live
        })?;
        let history = History::open(&data_dir.join("history.log"), epoch, config.durable)?;
        let tree_capacity = tree.capacity();
        let counter = data_dir.join(format!("leaf-{}", tree.root().short()));
        let leaves = LeafCounter::open(counter, tree_capacity, config.durable)?;
        let told = Told::open(&data_dir, &tree.root())?;

        let mut shares = BTreeSet::new();
        let share_log = open_share_log(&epochs, &previous, config.durable, &mut shares)?;

        let pace = Pace { unit: config.close_pace, clock_tolerance: config.clock_tolerance };
        let mut closer = Closer::open(&epochs.journal(), place, &committee, previous, pace, config.durable)?;
        if let Some(pinned) = closer.own_pin() {
            // It had stopped work on this epoch before the restart.
            let own_log = digests[..digests.len().min(pinned.length as usize)].to_vec();
            if !closer.restore_own_log(own_log) {
                bail!(
                    "{} no longer holds the payments this validator said it had recorded when it \
                     stopped work on epoch {epoch}",
                    data_dir.display()
                );
            }
        }
        let checkpoint_saved = epochs.checkpoint(epoch)?.is_some();
        // Whether its records are known to be old, or the count of its keys
        // is behind its other records, as when that one file was lost.
        let mut outdated = Outdated::load(&data_dir)?;
        let first_kept = leaves.first_kept().unwrap_or(tree_capacity);
        let recorded = closer.highest_key().filter(|key| *key < first_kept).map_or(0, |key| key + 1);
        let recorded = recorded.max(highest_final_vote(&epochs, &config.genesis, &tree.root())?.map_or(0, |key| key + 1));
        let recorded = recorded.max(told.count);
        if outdated.is_none() && recorded > leaves.used() {
            let why = "its count of used one-time keys is behind its other records";
            outdated = Some(Outdated::new(why, epoch, recorded - 1));
        }
        if config.durable {
            // Make sure the log files themselves exist on disk before any
            // vote relies on them.
            epochs.sync()?;
            sync_dir(&data_dir)?;
        }

        let listener = match listener {
            Some(listener) => listener,
            None => {
                let address = config.listen.clone().or(genesis_address).expect("checked above");
                TcpListener::bind(&address).with_context(|| format!("cannot listen on {address}"))?
            }
        };
        // Only now: a second one started by mistake on the folder of one that
        // runs reads files that change under it, and gets no further than this.
        if let Some(outdated) = &outdated {
            outdated.save(&data_dir)?;
        }
        let addr = listener.local_addr()?;
        let workers = front::Workers::start(&name)?;
        let listener = front::listen(listener, &workers)?;

        let (commands, receiver) = mpsc::channel();
        let committee_cell = Arc::new(RwLock::new(Arc::new(committee.clone())));
        let seed_cell = Arc::new(RwLock::new(previous));
        let closing = Arc::new(AtomicBool::new(closer.frozen()));
        let shared = Arc::new(Shared {
            name: name.clone(),
            too_large_said: Mutex::new(HashMap::new()),
            committee: committee_cell.clone(),
            seed: seed_cell.clone(),
            data_dir: data_dir.clone(),
            closing: closing.clone(),
            commands: commands.clone(),
            stopping: AtomicBool::new(false),
            workers: workers.handle().clone(),
            processors: front::Processors::new(),
            key_uses: Mutex::new(KeyUses::default()),
            share_turns: ShareTurns::new(share_checks()),
            frames: Arc::new(FrameBudget::default()),
            validator_frames: Arc::new(FrameBudget::for_validators()),
            fee: config.genesis.fee,
            longest_log: config.genesis.epoch_payments.saturating_mul(4).max(LONG_LOG),
            admission: Mutex::new(Admission::new(config.limits)),
            history_reads: Mutex::default(),
            catch_ups: Mutex::new(CatchUps::new(config.catch_up_grace)),
            idle: config.limits.idle,
            validator_ips: RwLock::new(std::collections::HashSet::new()),
            failing: Mutex::new(HashMap::new()),
            reach_patience: config.reach_patience,
            check_every: config.check_every,
            own_votes: Mutex::new((tree.root(), 0)),
            marks: Mutex::new(Marks::open(&data_dir)),
            links: Mutex::default(),
            ready: AtomicBool::new(false),
            trouble: Mutex::new(None),
        });
        let mut core = Core {
            name: name.clone(),
            index: place,
            committee,
            committee_cell,
            seed_cell,
            closing,
            tree,
            leaves,
            stake_proof: None,
            updates_itself: config.updates_itself,
            next_key,
            building_key: false,
            signing: Check::begin(),
            outdated,
            outdated_said: None,
            fresh_key,
            fresh_made: false,
            speaks: None,
            recovery_key: None,
            alone: None,
            notes: HashMap::new(),
            told,
            vouch_patience: config.vouch_patience,
            data_dir,
            epochs,
            epoch_seconds: config.genesis.epoch_seconds,
            epoch_payments: config.genesis.epoch_payments,
            previous,
            previous_time,
            start,
            proofs: None,
            operators: None,
            state,
            certs,
            applied,
            digests,
            held,
            pin,
            closer,
            pace,
            tended: Instant::now(),
            lag_warned: None,
            checkpoint_saved,
            peers: HashMap::new(),
            share_peers: HashMap::new(),
            cheats: Vec::new(),
            caught: Vec::new(),
            shares,
            release,
            share_log,
            shared: shared.clone(),
            sync_interval: config.sync_interval,
            commands,
            orders,
            unfinished,
            conflicts,
            conflict_log,
            history,
            root: None,
            key_reserve: config.key_reserve.min(tree_capacity / 4),
            batch: Vec::new(),
            deadline: Instant::now(),
            issued: HashMap::new(),
            confirming: HashMap::new(),
            confirmed: HashMap::new(),
            window: config.batch_window,
            max_batch: config.max_batch.max(1),
            hurry: false,
            durable: config.durable,
            log: config.log,
            exit_on_fault: config.exit_on_fault,
        };
        core.connect_peers();
        core.tell_operator();
        core.look_for_own_messages();
        // At once where there is nobody to ask.
        core.finish_check(Instant::now());
        let exit_on_fault = config.exit_on_fault;
        let core = essential(format!("{name}-core"), exit_on_fault, move || core.run(receiver))?;
        let catching = shared.clone();
        let catcher = name.clone();
        let _ = thread::Builder::new()
            .name(format!("{name}-catch-up"))
            .spawn(move || catch_up_shares(catching, place, &catcher, config.log));
        let accepting = workers.spawn(front::accept(listener, shared.clone()));
        let waiting = workers.handle().clone();
        let listener = essential(format!("{name}-listen"), exit_on_fault, move || match waiting.block_on(accepting) {
            Err(fault) if fault.is_panic() => std::panic::resume_unwind(fault.into_panic()),
            _ => {}
        })?;
        let looking = shared.clone();
        thread::Builder::new().name(format!("{name}-names")).spawn(move || look_up_validators(looking))?;

        Ok(Node {
            addr,
            index: index.map(|index| index as u16),
            name,
            shared,
            core: Some(core),
            listener: Some(listener),
            workers: Some(workers),
        })
    }

    /// Whether this validator may sign: it has checked with the others that
    /// its records hold everything it has signed.
    pub fn ready(&self) -> bool {
        self.shared.ready.load(Ordering::SeqCst)
    }

    /// What whoever runs this validator should know, when its records turned
    /// out to be old.
    pub fn trouble(&self) -> Option<String> {
        self.shared.trouble.lock().unwrap().clone()
    }

    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if self.shared.stopping.swap(true, Ordering::SeqCst) {
            return;
        }
        let _ = self.shared.commands.send(Command::Stop);
        drop(self.workers.take());
        if let Some(core) = self.core.take() {
            let _ = core.join();
        }
        if let Some(listener) = self.listener.take() {
            let _ = listener.join();
        }
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// "about 3 hours", "about 40 minutes": how long until an upgrade begins.
fn about(seconds: u64) -> String {
    match seconds {
        0..120 => "a minute or two".into(),
        120..5_400 => format!("about {} minutes", seconds.div_ceil(60)),
        _ => format!("about {} hours", (seconds + 1_800) / 3_600),
    }
}

/// The lines a node behind an upgrade writes to its log, loud enough to be
/// seen scrolling past: what it runs, what the network needs and from when,
/// what happens if it is not updated, and how to update it.
fn lag_warning(lag: Lag, running: Version, starts_in: Option<u64>, validator: bool) -> Vec<String> {
    let bar = "!".repeat(76);
    let mut lines = vec![bar.clone()];
    match lag {
        Lag::Coming { from, version } => {
            let when = starts_in.map_or(String::new(), |left| format!(", in {}", about(left)));
            lines.push(format!("!! UPDATE NEEDED: this node runs orien {running}; the network needs {version} from epoch {from}{when}."));
            if validator {
                lines.push(format!("!! If it is not on {version} by then, this validator drops out of the vote at the checkpoint"));
                lines.push(format!("!! before epoch {from} (weight 1). It earns nothing, and neither does anyone staking behind it,"));
                lines.push(format!("!! until it runs {version}."));
            } else {
                lines.push(format!("!! If it is not on {version} by then, it stops agreeing with the network from epoch {from}."));
            }
        }
        Lag::Begun { version } => {
            lines.push(format!("!! OUT OF DATE: this node runs orien {running}; the network has needed {version} since an upgrade began."));
            if validator {
                lines.push("!! This validator is out of the vote (weight 1). It earns nothing, and neither does anyone".into());
                lines.push(format!("!! staking behind it, until it runs {version}."));
            } else {
                lines.push(format!("!! It no longer agrees with the network, and will not until it runs {version}."));
            }
        }
    }
    lines.push("!! Update it now: orien update".into());
    lines.push(bar);
    lines
}

#[cfg(test)]
mod tests {
    fn address(last: u8) -> IpAddr {
        IpAddr::from([10, 0, 0, last])
    }

    /// Waits for a turn as a connection does, but on this thread.
    fn wait<'a>(
        turns: &'a ShareTurns,
        from: IpAddr,
        validator: bool,
        seed: &Hash32,
        patience: Duration,
    ) -> Option<ShareTurn<'a>> {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        runtime.block_on(turns.wait(from, validator, seed, patience))
    }

    /// One waiter's address is reported when its turn comes, and its turn
    /// is given back at once.
    fn waiter(turns: &Arc<ShareTurns>, from: IpAddr, served: &Sender<Option<IpAddr>>) -> JoinHandle<()> {
        let (waiting, served) = (turns.clone(), served.clone());
        let before = turns.lock().came;
        let handle = thread::spawn(move || {
            let turn = wait(&waiting, from, false, &Hash32([1; 32]), Duration::from_secs(20));
            served.send(turn.as_ref().map(|_| from)).unwrap();
        });
        while turns.lock().came == before {
            thread::yield_now();
        }
        handle
    }

    #[test]
    fn a_statement_shows_as_much_evidence_as_fits_and_others_show_the_rest() {
        let network = orien_crypto::hash(orien_crypto::Tag::Order, &[b"evidence"]);
        let pair = |n: u16| {
            let path = std::env::temp_dir().join(format!("orien-evidence-{}-{n}.wallet", std::process::id()));
            let wallet = crate::keys::Wallet::create(&path).unwrap();
            let _ = fs::remove_file(&path);
            let order = wallet.order(0, wallet.address(), 1);
            let signature = orien_ledger::Signature::Key(wallet.key(0).sign(order.digest(&network).as_bytes()));
            let signed = SignedOrder { order, signature };
            (signed.clone(), signed)
        };
        let all: Vec<_> = (0..200).map(pair).collect();
        let few = evidence_to_show(7, 0, all[..20].to_vec());
        assert_eq!(few.len(), 20, "all of it when it fits");
        assert!(few.windows(2).all(|two| two[0].0.order.from < two[1].0.order.from));
        let mut shown = std::collections::HashSet::new();
        for epoch in 7..12 {
            for validator in 0..4 {
                let some = evidence_to_show(epoch, validator, all.clone());
                assert!(some.len() > 40 && borsh::object_length(&some).unwrap() <= MOST_EVIDENCE + 4);
                assert_eq!(some, evidence_to_show(epoch, validator, all.clone()));
                shown.extend(some.iter().map(|(first, _)| first.order.from));
            }
        }
        assert!(shown.len() > 190, "{} of 200", shown.len());
    }

    #[test]
    fn a_crowd_at_one_address_does_not_keep_others_from_their_turn() {
        let (seed, turns) = (Hash32([1; 32]), Arc::new(ShareTurns::new(1)));
        // Alone, one address has every turn it asks for.
        for _ in 0..50 {
            assert!(wait(&turns, address(1), false, &seed, Duration::ZERO).is_some());
        }
        let taken = wait(&turns, address(9), false, &seed, Duration::ZERO).unwrap();
        assert!(wait(&turns, address(1), false, &seed, Duration::from_millis(5)).is_none(), "all taken");
        assert!(turns.lock().waiting.is_empty(), "one that gave up leaves no trace");
        let (served, order) = mpsc::channel();
        let mut handles: Vec<_> = (0..40).map(|_| waiter(&turns, address(1), &served)).collect();
        handles.extend([2, 3].map(|last| waiter(&turns, address(last), &served)));
        drop(taken);
        handles.into_iter().for_each(|handle| handle.join().unwrap());
        let order: Vec<_> = order.try_iter().map(|from| from.unwrap()).collect();
        assert_eq!(order.len(), 42);
        for last in [2, 3] {
            assert!(order.iter().position(|from| *from == address(last)).unwrap() < 6, "{order:?}");
        }
        let state = turns.lock();
        assert!(state.checking == 0 && state.waiting.is_empty());
    }

    #[test]
    fn a_farm_gets_more_turns_for_each_of_a_small_miners() {
        let (seed, turns) = (Hash32([1; 32]), Arc::new(ShareTurns::new(1)));
        for _ in 0..40 {
            let _turn = wait(&turns, address(1), false, &seed, Duration::ZERO).unwrap();
            turns.checked(address(1), &seed, true);
        }
        turns.lock().records.entry(address(2)).or_default().good = 1;
        let taken = wait(&turns, address(9), false, &seed, Duration::ZERO).unwrap();
        let (served, order) = mpsc::channel();
        let handles: Vec<_> =
            (0..40).map(|n| waiter(&turns, address(if n % 2 == 0 { 2 } else { 1 }), &served)).collect();
        drop(taken);
        handles.into_iter().for_each(|handle| handle.join().unwrap());
        let first: Vec<_> = order.try_iter().take(20).map(|from| from.unwrap()).collect();
        let farm = first.iter().filter(|from| **from == address(1)).count();
        assert!((17..20).contains(&farm), "the farm goes first, and the small miner is not shut out: {farm}");
    }

    #[test]
    fn a_stream_of_new_addresses_does_not_keep_known_miners_or_validators_from_their_turn() {
        let (seed, turns) = (Hash32([1; 32]), Arc::new(ShareTurns::new(1)));
        turns.checked(address(1), &seed, true);
        drop(wait(&turns, address(1), false, &seed, Duration::ZERO));
        turns.checked(address(1), &seed, true);
        drop(wait(&turns, address(2), true, &seed, Duration::ZERO));
        let taken = wait(&turns, address(9), false, &seed, Duration::ZERO).unwrap();
        let (served, order) = mpsc::channel();
        // Sixty addresses never seen before are all in line first.
        let mut handles: Vec<_> = (100..160).map(|last| waiter(&turns, address(last), &served)).collect();
        for last in [1, 2] {
            handles.extend((0..5).map(|_| waiter(&turns, address(last), &served)));
        }
        drop(taken);
        handles.into_iter().for_each(|handle| handle.join().unwrap());
        let order: Vec<_> = order.try_iter().map(|from| from.unwrap()).collect();
        assert_eq!(order.len(), 70);
        let known = |from: &&IpAddr| **from == address(1) || **from == address(2);
        // The two take every other turn between them, and the new ones the
        // rest, in the order they came.
        assert_eq!(order[..20].iter().filter(known).count(), 10, "{order:?}");
        for last in [1, 2] {
            assert!(order[..8].contains(&address(last)), "{order:?}");
        }
    }

    #[test]
    fn no_single_validator_ends_the_fetching_of_shares() {
        let genesis: Genesis = serde_json::from_str(include_str!("../../../web/public/network/genesis.json")).unwrap();
        let committee_of = |stakes: &[u64]| {
            let members = stakes.iter().enumerate().map(|(n, stake)| orien_ledger::Member {
                root: Hash32([n as u8 + 1; 32]),
                height: 3,
                stake: *stake,
                address: n.to_string(),
                account: None,
                seat: None,
            });
            Committee::new(&genesis).following(members.collect())
        };
        let committee = committee_of(&[1; 7]);
        let epoch = committee.epoch();
        let shares: Vec<Share> =
            (0..SHARES_ASKED as u64 + 5).map(|nonce| Share { account: Hash32([1; 32]), nonce }).collect();
        // Validator 0 asks. `liars` answer as they are told, the rest honestly.
        let gather = |committee: &Committee, theirs: u64, liars: &[(usize, u64, usize)]| {
            let mut held = BTreeSet::new();
            let outcome = gather_shares(
                committee,
                Some(0),
                |member, after| {
                    let n: usize = member.address.parse().unwrap();
                    if let Some((_, epoch, count)) = liars.iter().find(|liar| liar.0 == n) {
                        return Page::Shares(*epoch, shares[..*count].to_vec());
                    }
                    let left = shares.iter().filter(|share| after.is_none_or(|after| after < **share));
                    Page::Shares(theirs, left.take(SHARES_ASKED).copied().collect())
                },
                |some| {
                    held.extend(some.iter().copied());
                    Taken::All
                },
            );
            (outcome, held.len())
        };
        let all = shares.len();
        assert_eq!(gather(&committee, epoch, &[]), (Gathered::Done, all));
        // One far ahead, one with nothing, one with a few of them, one that
        // sends the same for ever: each alone, and two at once.
        for lie in [(u64::MAX, 0), (epoch, 0), (epoch, 3), (epoch, SHARES_ASKED)] {
            assert_eq!(gather(&committee, epoch, &[(1, lie.0, lie.1)]), (Gathered::Done, all));
            assert_eq!(gather(&committee, epoch, &[(1, lie.0, lie.1), (2, lie.0, lie.1)]), (Gathered::Done, all));
        }
        // When the others really are past it, it hears so, and one that makes
        // up an epoch does not decide which.
        assert_eq!(gather(&committee, epoch + 2, &[(1, u64::MAX, 0)]), (Gathered::Behind(epoch + 2), 0));
        // Many with hardly any stake are no better than one.
        let uneven = committee_of(&[100, 1, 1, 1, 1, 100, 100]);
        let liars: Vec<_> = (1..5).map(|n| (n, u64::MAX, 0)).collect();
        assert_eq!(gather(&uneven, epoch, &liars), (Gathered::Done, all));
        // One with most of the stake is still one.
        let heavy = committee_of(&[1, 100, 1]);
        assert_eq!(gather(&heavy, epoch, &[(1, u64::MAX, 0)]), (Gathered::Done, all));
        // With a single other validator, its word is all there is.
        assert_eq!(gather(&committee_of(&[1, 1]), epoch + 1, &[]), (Gathered::Behind(epoch + 1), 0));
    }

    #[test]
    fn a_state_past_the_size_limit_is_named_in_the_log() {
        let said = too_large("10.0.0.1:4100", 7, 600, 512);
        for part in ["SIZE LIMIT", "10.0.0.1:4100", "epoch 7", "600 bytes", "at most 512"] {
            assert!(said.contains(part), "{said}");
        }
    }

    #[test]
    fn an_address_that_sends_false_shares_is_refused_for_a_while() {
        let (seed, turns) = (Hash32([1; 32]), Arc::new(ShareTurns::new(1)));
        let served = |last| wait(&turns, address(last), false, &seed, Duration::ZERO).is_some();
        assert!(served(1));
        // Just after an epoch began, shares for the last one are no offence.
        for _ in 0..100 {
            turns.checked(address(1), &seed, false);
        }
        assert!(served(1));
        turns.lock().seed = Some((seed, Instant::now() - NEW_SEED_GRACE));
        // One broken machine among good ones does no harm.
        for _ in 0..100 {
            turns.checked(address(1), &seed, false);
            turns.checked(address(1), &seed, true);
            turns.checked(address(1), &seed, true);
        }
        assert!(served(1));
        for _ in 0..FALSE_SHARES - 1 {
            turns.checked(address(2), &seed, false);
        }
        assert!(served(2), "a few are forgiven");
        // One more, and those waiting are refused with it.
        let taken = wait(&turns, address(9), false, &seed, Duration::ZERO).unwrap();
        let (told, answer) = mpsc::channel();
        let waiting = waiter(&turns, address(2), &told);
        turns.checked(address(2), &seed, false);
        waiting.join().unwrap();
        assert_eq!(answer.recv().unwrap(), None);
        drop(taken);
        assert!(!served(2));
        assert!(served(1), "others are not");
        // Each further one makes it longer, up to a limit.
        for _ in 0..100 {
            turns.checked(address(2), &seed, false);
        }
        let until = turns.lock().records[&address(2)].refused_until.unwrap();
        let left = until.saturating_duration_since(Instant::now());
        assert!(left <= LONGEST_REFUSAL && left > LONGEST_REFUSAL / 2);
        turns.lock().records.get_mut(&address(2)).unwrap().refused_until = Some(Instant::now());
        assert!(served(2), "and then it may try again");
        // A new epoch starts everyone afresh.
        turns.checked(address(2), &seed, false);
        assert!(!served(2));
        assert!(wait(&turns, address(2), false, &Hash32([2; 32]), Duration::ZERO).is_some());
    }

    #[test]
    fn a_state_that_grows_without_end_or_past_the_limit_is_given_up() {
        let whole: Vec<u8> = (0..STATE_PIECE + 10).map(|i| i as u8).collect();
        let honest = |offset: u64| {
            let from = offset as usize;
            Some((whole[from..whole.len().min(from + STATE_PIECE)].to_vec(), whole.len() as u64))
        };
        assert!(gather_state(whole.len() as u64, honest).unwrap() == whole);
        assert!(gather_state(whole.len() as u64 - 1, honest) == Err(NoState::TooLarge(whole.len() as u64)), "larger than is taken");
        let mut asked = 0;
        assert!(gather_state(1 << 40, |offset| { asked += 1; Some((vec![0; 10], offset + 20)) }) == Err(NoState::Broken));
        assert_eq!(asked, 2, "its size may not move on");
        assert!(gather_state(1 << 40, |_| Some((Vec::new(), 20))) == Err(NoState::Broken), "nothing more comes");
        assert!(gather_state(1 << 40, |_| Some((vec![0; 30], 20))) == Err(NoState::Broken), "more than there is");
        assert!(gather_state(1 << 40, |_| Some((vec![0; STATE_PIECE + 1], 1 << 30))) == Err(NoState::Broken), "more than asked");
    }

    #[test]
    fn only_votes_really_cast_reach_the_core_and_a_forged_one_hides_nothing() {
        let trees: Vec<KeyTree> = (0..3).map(|n| KeyTree::generate([n + 1; 32], 3)).collect();
        let members = trees
            .iter()
            .map(|tree| orien_ledger::Member {
                root: tree.root(),
                height: 3,
                stake: 1,
                address: String::new(),
                account: None,
                seat: None,
            })
            .collect();
        let genesis: Genesis = serde_json::from_str(include_str!("../../../web/public/network/genesis.json")).unwrap();
        let committee = Committee::new(&genesis).following(members);
        let uses = Mutex::new(KeyUses::default());
        let (one, other) = (Hash32([1; 32]), Hash32([2; 32]));
        let vote = |validator: u16, leaf: u32, digest: Hash32| {
            let batch = merkle::Tree::build(&[digest]);
            let message = committee.batch_message(&batch.root());
            let signature = trees[validator as usize].sign_with_leaf(leaf, message.as_bytes());
            Vote { validator, batch_path: batch.path(0), signature }
        };
        // Junk under the very key a validator is about to use, junk naming
        // another validator, and a validator that does not exist.
        let mut forged = vote(0, 2, one);
        forged.signature.ots.pub_seed[0] ^= 1;
        let stolen = Vote { validator: 1, ..vote(0, 2, one) };
        let nobody = Vote { validator: 9, ..vote(0, 2, one) };
        let (genuine, reused) = genuine_votes(&committee, &uses, &one, &[forged.clone(), stolen, nobody]);
        assert!(genuine.is_empty() && reused.is_empty() && uses.lock().unwrap().seen.is_empty());
        // The real vote is taken, again when it comes again, and among junk.
        let real = vote(0, 2, one);
        for _ in 0..2 {
            let (genuine, reused) = genuine_votes(&committee, &uses, &one, &[forged.clone(), real.clone()]);
            assert!(genuine == [real.clone()] && reused.is_empty());
        }
        // The same key on another order is caught, whatever surrounds it.
        let second = vote(0, 2, other);
        let (genuine, reused) = genuine_votes(&committee, &uses, &other, &[vote(1, 0, one), second.clone()]);
        assert_eq!(genuine, [second]);
        assert_eq!(reused.len(), 1);
        assert!(reused[0].0 == 0 && reused[0].1.cheater(&committee) == Some(0));
        // In the next epoch nothing is held over.
        let next = committee.following(committee.members().to_vec());
        let batch = merkle::Tree::build(&[one]);
        let message = next.batch_message(&batch.root());
        let vote = Vote { validator: 1, batch_path: batch.path(0), signature: trees[1].sign_with_leaf(1, message.as_bytes()) };
        assert_eq!(genuine_votes(&next, &uses, &one, &[vote]).0.len(), 1);
        assert_eq!(uses.lock().unwrap().seen.len(), 1);
    }

    #[test]
    fn old_checkpoints_are_sent_to_one_address_only_so_often_in_a_day() {
        let mut reads = HistoryReads::default();
        let (one, two): (IpAddr, IpAddr) = ("10.0.0.1".parse().unwrap(), "10.0.0.2".parse().unwrap());
        let epoch = 10 * u64::from(CHECKPOINTS_PAGE);
        let mut read = |from: IpAddr, day: u64| {
            (0..epoch).step_by(CHECKPOINTS_PAGE as usize).all(|first| reads.allow(from, first, 64, epoch, day))
        };
        for _ in 0..HISTORY_READS {
            assert!(read(one, 1));
        }
        // The recent ones did not count, so a little is left over.
        read(one, 1);
        read(one, 1);
        read(one, 1);
        assert!(!read(one, 1), "one address has had its share");
        assert!(read(two, 1), "another has not");
        assert!(read(one, 2), "and the next day it starts again");
        // Following the network from close behind is never held back.
        while reads.allow(one, 0, 64, epoch, 2) {}
        assert!(reads.allow(one, epoch - RECENT_EPOCHS, 64, epoch, 2));
        assert!(reads.allow(one, u64::MAX, 64, epoch, 2));
        // All of one home's IPv6 addresses count as one.
        while reads.allow("2001:db8::1".parse().unwrap(), 0, 64, epoch, 2) {}
        assert!(!reads.allow("2001:db8::2".parse().unwrap(), 0, 64, epoch, 2));
        assert!(reads.allow("2001:db8:0:1::1".parse().unwrap(), 0, 64, epoch, 2));
    }

    #[test]
    fn older_releases_changing_addresses_share_what_their_range_gets() {
        let mut reads = HistoryReads::default();
        let epoch = 10 * u64::from(CHECKPOINTS_PAGE);
        let address = |n: u32| IpAddr::from([112, 64, (n >> 8) as u8, n as u8]);
        // A new address for every page.
        let mut pages = 0;
        while reads.allow(address(pages), 0, 64, epoch, 1) {
            pages += 1;
        }
        assert_eq!(u64::from(pages), RANGE_SHARE * HISTORY_READS * 10);
        assert!(!reads.allow(address(60_000), 0, 64, epoch, 1));
        // Following the network, a current release there, an older one
        // elsewhere and the next day are as ever.
        assert!(reads.allow(address(60_000), epoch - RECENT_EPOCHS, 64, epoch, 1));
        assert!(reads.allow(address(60_000), 0, CHECKPOINTS_PAGE, epoch, 1));
        assert!(reads.allow("112.65.0.1".parse().unwrap(), 0, 64, epoch, 1));
        assert!(reads.allow(address(60_000), 0, 64, epoch, 2));
    }

    #[test]
    fn a_validator_stuck_in_one_epoch_is_answered_less_and_less_often() {
        let mut catch_ups = CatchUps::new(CATCH_UP_GRACE);
        let (stuck, other): (IpAddr, IpAddr) = ("10.0.0.1".parse().unwrap(), "10.0.0.2".parse().unwrap());
        let start = Instant::now();
        // It asks once a second for a day.
        let told: Vec<u64> =
            (0..86_400).filter(|at| catch_ups.allow(stuck, 932, start + Duration::from_secs(*at))).collect();
        let grace = CATCH_UP_GRACE.as_secs();
        assert!(told[..grace as usize].iter().copied().eq(0..grace), "at first it is always told");
        assert!(told.len() < grace as usize + 300, "{} answers", told.len());
        // Never longer than this, so once repaired it is soon back.
        assert!(told.windows(2).all(|pair| pair[1] - pair[0] <= CATCH_UP_WAIT.as_secs()));
        // Nor long next to the time it has been trying.
        assert!(told.windows(2).all(|pair| pair[1] - pair[0] <= pair[1] / 4 + 1));
        let now = start + Duration::from_secs(told.last().unwrap() + 1);
        assert!(!catch_ups.allow(stuck, 932, now));
        // Another validator, and this one once it has got further, are not
        // held back.
        assert!(catch_ups.allow(other, 932, now));
        assert!(catch_ups.allow(stuck, 933, now));
        // One that was off for a while starts afresh.
        let later = now + 2 * CATCH_UP_WAIT;
        assert!((0..grace).all(|at| catch_ups.allow(stuck, 932, later + Duration::from_secs(at))));
        // Made-up epochs do not pile up.
        for epoch in 0..3 * CATCH_UPS_KEPT as u64 {
            catch_ups.allow(other, epoch, later);
        }
        assert!(catch_ups.asked.len() <= CATCH_UPS_KEPT);
    }

    #[test]
    fn a_node_behind_an_upgrade_says_so_loudly() {
        use orien_ledger::versions::{Lag, Version};
        let (old, new) = (Version::new(1, 12, 0), Version::new(1, 13, 0));
        let text = super::lag_warning(Lag::Coming { from: 950, version: new }, old, Some(4 * 3_600 + 100), true).join("\n");
        assert!(text.contains("UPDATE NEEDED: this node runs orien 1.12.0; the network needs 1.13.0 from epoch 950, in about 4 hours."), "{text}");
        assert!(text.contains("drops out of the vote") && text.contains("anyone staking behind it"), "{text}");
        assert!(text.contains("orien update"), "{text}");
        let text = super::lag_warning(Lag::Coming { from: 950, version: new }, old, Some(30 * 60), false).join("\n");
        assert!(text.contains("in about 30 minutes") && text.contains("stops agreeing with the network from epoch 950"), "{text}");
        let text = super::lag_warning(Lag::Begun { version: new }, old, None, true).join("\n");
        assert!(text.contains("OUT OF DATE") && text.contains("out of the vote (weight 1)"), "{text}");
        assert!(!text.contains('\u{2014}'), "no em dashes");
        assert_eq!(super::about(90), "a minute or two");
        assert_eq!(super::about(5_399), "about 90 minutes");
        assert_eq!(super::about(5 * 3_600 + 1_700), "about 5 hours");
    }

    use super::*;

    /// A notice pasted into `LIVE_NOTICES` wrongly would be dropped by every
    /// validator, and the upgrade would leave nobody behind out of the vote.
    #[test]
    fn every_live_notice_is_signed_by_the_release_key_for_the_live_network() {
        let network: Hash32 = LIVE_NETWORK.parse().unwrap();
        let key = orien_ledger::work::live_release_key();
        for notice in live_notices() {
            assert!(notice.holds(&network, &key), "the notice for epoch {} does not hold", notice.from);
        }
        let mut epochs: Vec<u64> = live_notices().iter().map(|notice| notice.from).collect();
        epochs.dedup();
        assert_eq!(epochs.len(), live_notices().len(), "two notices for one epoch");
        assert!(live_notices().len() <= MOST_NOTICES);
    }

    #[test]
    fn an_essential_thread_that_is_not_told_to_exit_fails_as_before() {
        let fine = essential("fine".into(), false, || {}).unwrap();
        assert!(fine.join().is_ok());
        let faulty = essential("faulty".into(), false, || panic!("a fault")).unwrap();
        assert!(faulty.join().is_err());
    }

    #[test]
    fn an_essential_thread_told_to_exit_ends_the_process_for_the_service_to_restart() {
        if std::env::var_os("ORIEN_TEST_ESSENTIAL_EXIT").is_some() {
            let faulty = essential("faulty".into(), true, || panic!("a fault")).unwrap();
            let _ = faulty.join();
            return;
        }
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "node::tests::an_essential_thread_told_to_exit_ends_the_process_for_the_service_to_restart"])
            .env("ORIEN_TEST_ESSENTIAL_EXIT", "1")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(70));
    }
}
