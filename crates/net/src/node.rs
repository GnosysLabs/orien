//! A validator.
//!
//! One thread, the core, owns the ledger state and the signing key and does
//! everything that must happen in a definite order. Connection threads do
//! the expensive, order-free work (checking signatures) and hand the core a
//! command with the result.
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

use crate::client::{connect, exchange, rpc};
use crate::closer::{Closer, Env, Pace, Wanted};
use crate::history::{History, Received};
use crate::keys::ValidatorKey;
use crate::store::{CertLog, Epochs, Journal, LeafCounter, OrderLog, sync_dir, write_replacing};
use crate::wire::{AccountView, NodeInfo, Request, Response, read_frame, write_frame};
use anyhow::{Context, Result, anyhow, bail};
use orien_crypto::keytree::{self, KeyTree, TreeSignature};
use orien_crypto::{Hash32, merkle};
use orien_ledger::close::{self, Cheat, Decided, Message, NextKey, Pin, Share, Statement};
use orien_ledger::versions::{Lag, MOST_NOTICES, Notice, Release, Version};
use orien_ledger::work::Math;
use orien_ledger::{
    Accepted, AccountId, Applied, Certificate, Committee, Confirmation, Genesis, Income, Kind, Order, Proofs, Reject,
    SignedBy, SignedOrder, State, Vote, confirmation_item,
};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::{self, BufReader};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
    /// How many of the hour's shares must carry miners' reports of the
    /// validators they reach before those reports count (see `reach`).
    pub least_reports: u64,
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
}

/// How many connections a validator takes, and how long it waits on them.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Open connections, from everyone together.
    pub total: usize,
    /// Open connections from one internet address. The addresses of the
    /// current epoch's validators are exempt.
    pub per_address: usize,
    /// A connection that sends nothing for this long is closed. Wallets
    /// reconnect by themselves.
    pub idle: Duration,
}

impl Default for Limits {
    fn default() -> Limits {
        // One thread per connection: 20,000 for each of four validators on
        // one server stays well under Linux's usual ceiling of about
        // 190,000 threads. Each connection also takes two open files, so
        // the service must allow about 45,000.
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
    pub accept_errors: u64,
    pub clone_errors: u64,
    pub thread_errors: u64,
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

    /// Takes a connection from `from`, unless that would pass a limit.
    /// `exempt` addresses, the other validators', count but are never
    /// turned away.
    pub fn admit(&mut self, from: IpAddr, exempt: bool) -> bool {
        let mine = self.open.get(&from).copied().unwrap_or(0);
        if !exempt && self.stats.open >= self.limits.total {
            self.stats.total_limit += 1;
            return false;
        }
        if !exempt && mine >= self.limits.per_address {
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
            clock_tolerance: 30,
            reach_patience: Duration::from_secs(15 * 60),
            check_every: Duration::from_secs(30),
            least_reports: 500,
            log: false,
            limits: Limits::default(),
            resilience_from: None,
            versions_from: None,
            stakers_25_from: None,
            release_version: None,
            notices: Vec::new(),
            exit_on_fault: false,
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
    Order { signed: SignedOrder, digest: Hash32, signed_by: SignedBy, reply: Sender<Response> },
    /// A certificate whose votes have been checked. `signed_by` is the key
    /// its owner's signature was made with. With `confirm`, the answer is a
    /// signed confirmation.
    Certificate {
        certificate: Certificate,
        digest: Hash32,
        signed_by: SignedBy,
        confirm: bool,
        reply: Sender<Response>,
    },
    /// Sign a confirmation for a payment applied earlier.
    Confirm { order: Order, digest: Hash32, reply: Sender<Response> },
    /// Would a certificate for this payment still change anything here?
    Needs { from: AccountId, seq: u64, reply: Sender<bool> },
    Query { request: Request, reply: Sender<Response> },
    /// A message about closing `epoch`, from another validator.
    Close { epoch: u64, message: Message },
    /// Where this validator stands, for a thread about to ask a peer.
    Standing { reply: Sender<Standing> },
    /// The orders in a statement's pinned log, fetched from a peer. The
    /// answer lists the ones this validator does not hold.
    Log { statement: Hash32, orders: Vec<Hash32>, reply: Sender<Vec<Hash32>> },
    /// The state `epoch` starts from, fetched from a validator already there.
    Snapshot { epoch: u64, bytes: Vec<u8> },
    /// The checkpoints that closed the epochs from this validator's on, and
    /// the state the last of them led to, fetched from a validator that is
    /// several epochs ahead.
    Jump { chain: Vec<Decided>, bytes: Vec<u8> },
    /// A replacement key tree is ready.
    NextKey(ValidatorKey, Box<KeyTree>),
    /// Votes seen in a certificate someone handed over, whether or not it
    /// holds up, to look for validators that cheated.
    Seen { epoch: u64, order: Order, digest: Hash32, votes: Vec<Vote> },
    Share { share: Share, reply: Sender<Response> },
    Stop,
}

struct Standing {
    epoch: u64,
    /// Pinned logs it still has to fetch.
    wanted: Vec<Wanted>,
    /// It knows the checkpoint that closes its epoch, but not yet the state
    /// that checkpoint leads to.
    needs_state: bool,
}

struct Shared {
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
    connections: Mutex<HashMap<u64, TcpStream>>,
    admission: Mutex<Admission>,
    idle: Duration,
    next_connection: AtomicU64,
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
}

/// Fetches the current epoch's work shares from another validator and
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
fn catch_up_once(shared: &Shared, me: Option<u16>, name: &str, log: bool) -> Option<u64> {
    let committee = shared.committee();
    let epoch = committee.epoch();
    let math = committee.work().math(epoch);
    let seed = *shared.seed.read().unwrap();
    if math != Math::RandomX {
        return None;
    }
    // One core fewer than at a close: shares keep arriving meanwhile.
    let threads = orien_ledger::work::spare_cores().saturating_sub(1).max(1);
    let mut taken = 0usize;
    for (index, member) in committee.members().iter().enumerate() {
        if Some(index as u16) == me {
            continue;
        }
        let (mut after, mut answered) = (None, false);
        loop {
            if shared.stopping.load(Ordering::SeqCst) || *shared.seed.read().unwrap() != seed {
                return None;
            }
            let request = Request::Shares { epoch, after, max: 10_000 };
            let Ok(Response::Shares { epoch: theirs, shares }) = rpc(&member.address, &request, Duration::from_secs(30))
            else {
                break;
            };
            if theirs > epoch && after.is_none() {
                return Some(theirs);
            }
            if theirs != epoch {
                break;
            }
            answered = true;
            if shares.is_empty() {
                break;
            }
            after = shares.last().copied();
            orien_ledger::work::judge_many(math, &seed, &shares, threads);
            for share in shares {
                match shared.handle(Request::SubmitShare(share)) {
                    Response::Share { fresh: true } => taken += 1,
                    Response::Closing => return None,
                    _ => {}
                }
            }
        }
        // One validator's shares are enough: they pass every share on.
        if answered {
            break;
        }
    }
    if log && taken > 0 {
        println!("[{name}] caught up on {taken} work share(s) of epoch {epoch} from the other validators");
    }
    None
}

/// Opens the current epoch's share log, putting the shares already in it
/// into `shares` and what checking each found back in the remembered
/// judgments, as if they had just arrived.
/// What the miners of `shares` report about reaching validators.
fn tally_of(shares: &BTreeSet<Share>) -> crate::reach::Tally {
    let mut tally = crate::reach::Tally::default();
    for share in shares {
        tally.add(&share.account, share.nonce);
    }
    tally
}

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

/// The most work shares a validator takes in one epoch: about 2 MB in its
/// statement at 8 bytes a share, and about 4 MB in a proposal, where each
/// share is written once with a mark of which statements hold it.
const MAX_SHARES: u64 = 250_000;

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
                found.extend(resolved.map(|address| address.ip()));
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

static CHECKING: Mutex<usize> = Mutex::new(0);
static CHECK_DONE: std::sync::Condvar = std::sync::Condvar::new();

/// A turn at checking a share, given back when dropped.
struct ShareCheck;

impl ShareCheck {
    /// Waits for a turn, for at most `patience`.
    fn wait(patience: Duration) -> Option<ShareCheck> {
        let checking = CHECKING.lock().unwrap_or_else(|p| p.into_inner());
        let (mut checking, waited) = CHECK_DONE
            .wait_timeout_while(checking, patience, |checking| *checking >= share_checks())
            .unwrap_or_else(|p| p.into_inner());
        if waited.timed_out() && *checking >= share_checks() {
            return None;
        }
        *checking += 1;
        Some(ShareCheck)
    }
}

impl Drop for ShareCheck {
    fn drop(&mut self) {
        *CHECKING.lock().unwrap_or_else(|p| p.into_inner()) -= 1;
        CHECK_DONE.notify_one();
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
    fn ask<T>(&self, command: impl FnOnce(Sender<T>) -> Command) -> Option<T> {
        let (reply, answer) = mpsc::channel();
        self.commands.send(command(reply)).ok()?;
        answer.recv().ok()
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

    fn handle(&self, request: Request) -> Response {
        match request {
            Request::SubmitOrder(signed) => {
                let digest = signed.order.digest(self.committee().network());
                let Some(signed_by) = signed.signature.signed_by(&digest) else {
                    return Response::Rejected(Reject::BadSignature);
                };
                if !signed.order.stake_proof_holds(self.committee().network()) {
                    return Response::Rejected(Reject::BadValidator);
                }
                self.ask(|reply| Command::Order { signed, digest, signed_by, reply })
                    .unwrap_or_else(stopped)
            }
            Request::SubmitCertificate(certificate) => {
                self.ingest(certificate, false).unwrap_or_else(stopped)
            }
            Request::Confirm(certificate) => self.ingest(certificate, true).unwrap_or_else(stopped),
            Request::SubmitShare(share) => {
                // A RandomX share takes milliseconds to check: check it here,
                // on this connection's own thread, a few at a time, so the
                // validator's main work never waits on it and a flood of
                // false shares only slows the shares.
                let committee = self.committee();
                let work = committee.work();
                let math = work.math(committee.epoch());
                if math == Math::RandomX {
                    let seed = *self.seed.read().unwrap();
                    // One already checked, as most are once another
                    // validator has passed it on, costs nothing, and so does
                    // a copy of one being checked right now: it waits for
                    // that answer without taking a turn. A new one waits its
                    // turn.
                    let free = orien_ledger::work::judged(math, &seed, &share).is_some()
                        || orien_ledger::work::judging(&seed, &share);
                    let _turn = match free {
                        true => None,
                        false => match ShareCheck::wait(SHARE_WAIT) {
                            Some(turn) => Some(turn),
                            None => return Response::Unavailable("busy checking shares; send it again in a moment".into()),
                        },
                    };
                    if !share.counts(math, &seed, work.target) {
                        return Response::Invalid("not a work share for this epoch".into());
                    }
                }
                self.ask(|reply| Command::Share { share, reply }).unwrap_or_else(stopped)
            }
            Request::Close { epoch, message } => {
                let committee = self.committee();
                if epoch != committee.epoch() {
                    return Response::Epoch(committee.epoch());
                }
                if genuine(&committee, &message) {
                    let _ = self.commands.send(Command::Close { epoch, message });
                }
                Response::Received
            }
            request => self.ask(|reply| Command::Query { request, reply }).unwrap_or_else(stopped),
        }
    }

    /// Verifies a certificate and applies it, signing a confirmation if
    /// `confirm` asks for one. `None` means the node is stopping.
    fn ingest(&self, certificate: Certificate, confirm: bool) -> Option<Response> {
        let committee = self.committee();
        // Votes count only in the epoch they were cast in.
        if certificate.epoch != committee.epoch() {
            return Some(Response::Epoch(committee.epoch()));
        }
        let (from, seq) = (certificate.order.from, certificate.order.seq);
        let digest = certificate.order.digest(committee.network());
        // Every vote handed over is looked at for cheating, even in a
        // certificate that turns out to be no good.
        let seen = Command::Seen {
            epoch: certificate.epoch,
            order: certificate.order.clone(),
            digest,
            votes: certificate.votes.clone(),
        };
        if self.commands.send(seen).is_err() {
            return None;
        }
        if !self.ask(|reply| Command::Needs { from, seq, reply })? {
            // That payment number is already applied here.
            if confirm {
                let order = certificate.order;
                return self.ask(|reply| Command::Confirm { order, digest, reply });
            }
            // Say so only if it was this same order.
            let request = Request::GetCertificate { account: from, seq };
            let stored = self.ask(|reply| Command::Query { request, reply })?;
            return Some(match stored {
                Response::Certificate(Some(existing)) if existing.order == certificate.order => {
                    Response::Applied { fresh: false }
                }
                _ => Response::Invalid("a different payment is already final under that number".into()),
            });
        }
        if let Err(error) = committee.verify_certificate(&certificate) {
            return Some(Response::Invalid(error.to_string()));
        }
        let Some(signed_by) = certificate.signature.signed_by(&digest) else {
            return Some(Response::Invalid("the owner's signature in this certificate is malformed".into()));
        };
        if !certificate.order.stake_proof_holds(committee.network()) {
            return Some(Response::Invalid("the validator named did not sign for this stake".into()));
        }
        self.ask(|reply| Command::Certificate { certificate, digest, signed_by, confirm, reply })
    }
}

/// A vote or a confirmation waiting for the current batch to be signed.
struct Waiting {
    payment: (AccountId, u64),
    /// The item that goes into the batch: an order's digest for a vote, the
    /// confirmation item of that digest for a confirmation.
    digest: Hash32,
    confirmation: bool,
    replies: Vec<Sender<Response>>,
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
    let batch = merkle::Tree::build(items);
    let signature = tree.sign_with_leaf(leaf, committee.batch_message(&batch.root()).as_bytes());
    let votes = (0..items.len())
        .map(|place| Vote { validator: index, batch_path: batch.path(place), signature: signature.clone() });
    Some(votes.collect())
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
    /// A key tree built to replace `tree`, with its secret. It is named in
    /// this validator's closing statements until a checkpoint adopts it.
    next_key: Option<(ValidatorKey, KeyTree)>,
    /// True while a replacement tree is being built.
    building_key: bool,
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
    /// The first message each validator's one-time key was seen signing
    /// this epoch, with the signature, by key tree and key number.
    key_uses: HashMap<(Hash32, u32), (Hash32, TreeSignature)>,
    /// Proof, checked, that validators of this epoch cheated, and who.
    cheats: Vec<Cheat>,
    caught: Vec<u16>,
    /// Work shares taken this epoch.
    shares: BTreeSet<Share>,
    /// The release this validator runs and the upgrades it announces, named
    /// in its statements once the network notes releases.
    release: Release,
    /// What the miners of those shares report about reaching validators.
    reach: crate::reach::Tally,
    least_reports: u64,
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
                Command::Close { epoch, message } => {
                    if epoch == self.committee.epoch() {
                        let said = self.close_step(|closer, env| closer.on_message(message, env));
                        self.say(said);
                        self.tended = Instant::now() - Duration::from_secs(1);
                    }
                }
                Command::Standing { reply } => {
                    let _ = reply.send(Standing {
                        epoch: self.committee.epoch(),
                        wanted: self.closer.wanted(Instant::now()),
                        needs_state: self.closer.decided().is_some(),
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
                Command::Seen { epoch, order, digest, votes } => self.on_seen(epoch, order, digest, votes),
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

    /// The staked validators that the miners' reports in this hour's shares
    /// say they could not reach (`reach::Tally::out_of_reach`: a quarter of
    /// the miners with a quarter of the reports, or more than half of the
    /// reports), by their place in the list. A validator that lets in only
    /// the other validators, or too few connections for everyone, answers
    /// their checks, but not the miners, nor the wallets. Launch seats are
    /// never among them: they earn nothing to begin with.
    fn miners_cannot_reach(&self) -> BTreeSet<u16> {
        self.committee
            .members()
            .iter()
            .enumerate()
            .filter(|(_, member)| member.seat.is_none())
            .filter_map(|(place, member)| Some((place as u16, member.account?)))
            .filter(|(place, account)| self.reach.out_of_reach(*place, account, self.least_reports))
            .map(|(place, _)| place)
            .collect()
    }

    /// Runs one step of the closer, lending it what it needs from here.
    fn close_step<R>(&mut self, step: impl FnOnce(&mut Closer, &mut Env) -> R) -> R {
        let miners_cannot_reach = self.miners_cannot_reach();
        let Core { closer, committee, start, previous, previous_time, tree, leaves, index, held, applied, shared, .. } =
            self;
        let (committee, tree, held, applied): (&Committee, &KeyTree, &HashMap<Hash32, u32>, &Vec<Order>) =
            (committee, tree, held, applied);
        let mut unreached = shared.unreached(committee);
        unreached.extend(miners_cannot_reach);
        // A validator outside the list is never asked to sign.
        let mut sign = |items: &[Hash32]| sign_batch(tree, leaves, committee, index.unwrap_or(u16::MAX), items);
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
        };
        let done = step(closer, &mut env);
        // What the close has been through since the last step, in the log:
        // so that a slow close or a second round explains itself.
        for note in closer.take_notes() {
            if self.log {
                println!("[{}] closing  epoch {}: {note}", self.name, committee.epoch());
            }
        }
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
        if self.index.is_some() && !self.closer.frozen() && self.closer.decided().is_none() {
            // An epoch ends when its time is up or it is full. A validator
            // also stops when others holding more than a third of the stake
            // have, which dishonest validators alone cannot bring about.
            let due = unix_now() >= self.previous_time.saturating_add(self.epoch_seconds)
                || self.applied.len() as u64 >= self.epoch_payments
                || 3 * self.closer.statement_stake() as u128 > self.closer.total_stake() as u128;
            if due {
                self.freeze();
            }
        }
        let said = self.close_step(|closer, env| closer.tick(env));
        self.say(said);
        self.closing.store(self.closer.frozen() || self.closer.decided().is_some(), Ordering::Relaxed);
        if let Some(decided) = self.closer.decided().cloned() {
            self.save_checkpoint(&decided);
            if let Some(end) = self.closer.take_end() {
                self.switch(decided, end);
                // Each new checkpoint may have noted an upgrade, or begun
                // one: say where this node stands at once.
                self.lag_warned = None;
            }
        }
        self.warn_if_behind(now);
        // Start building a new key tree in good time: a validator with no
        // keys left cannot even announce a replacement.
        if self.next_key.is_none() && !self.building_key && self.leaves.used() >= self.tree.capacity() / 2 {
            self.building_key = true;
            let (commands, height, path) = (self.commands.clone(), self.tree.height(), self.data_dir.join("next.key"));
            let _ = thread::Builder::new().name(format!("{}-key", self.name)).spawn(move || {
                let key = ValidatorKey::generate(height);
                let tree = KeyTree::generate(key.seed, key.height);
                // The secret is on disk before its root is ever announced.
                if key.save(&path).is_ok() {
                    let _ = commands.send(Command::NextKey(key, Box::new(tree)));
                }
            });
        }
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
        let mut evidence: Vec<(SignedOrder, SignedOrder)> = self
            .conflicts
            .iter()
            .filter_map(|(account, second)| self.unfinished.get(account).map(|first| (first.clone(), second.clone())))
            .collect();
        evidence.sort_by_key(|(first, _)| first.order.from);
        let statement = Statement {
            epoch: self.committee.epoch(),
            validator: self.index.expect("only a validator in the list stops work"),
            log: self.pin,
            evidence,
            next_key: self.next_key.as_ref().map(|(_, tree)| NextKey { root: tree.root(), height: tree.height() }),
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
        self.state = ready(state, checkpoint.epoch + 1, &network, self.committee.delegation_from());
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
        self.key_uses.clear();
        self.cheats.clear();
        self.caught.clear();
        // Shares are for the epoch whose seed they were found against.
        self.shares.clear();
        self.reach.clear();
        self.share_log = open_share_log(&self.epochs, &self.previous, self.durable, &mut BTreeSet::new())
            .expect("cannot open the share log; stopping");
        self.root = None;
        self.checkpoint_saved = false;

        // A replacement key tree named in this validator's statement takes
        // over once the checkpoint lists it.
        if let Some((_, tree)) = &self.next_key
            && self.committee.members().iter().any(|member| member.root == tree.root())
        {
            let (_, tree) = self.next_key.take().expect("checked above");
            let counter = self.data_dir.join(format!("leaf-{}", tree.root().short()));
            self.leaves = LeafCounter::open(counter, tree.capacity(), self.durable)
                .expect("cannot open the key counter; stopping");
            self.tree = tree;
            // The key file follows. Until it does, a restart finds the new
            // key under its old name and still recognises it.
            let _ = fs::rename(self.data_dir.join("next.key"), self.data_dir.join("current.key"));
            if self.log {
                println!("[{}] now signing with a fresh key tree ({})", self.name, self.tree.root().short());
            }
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

    fn on_order(&mut self, signed: SignedOrder, digest: Hash32, signed_by: SignedBy, reply: Sender<Response>) {
        if self.index.is_none() {
            let _ = reply.send(Response::Unavailable(NOT_IN_THE_LIST.into()));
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
        reply: Sender<Response>,
        record: Option<SignedOrder>,
    ) {
        if self.batch.is_empty() {
            self.deadline = Instant::now() + self.window;
        }
        self.issued.insert(payment, Issued::Queued(self.batch.len()));
        self.batch.push(Waiting { payment, digest, confirmation: false, replies: vec![reply], record });
    }

    /// Queues a confirmation of the applied order with this digest.
    fn enqueue_confirmation(&mut self, payment: (AccountId, u64), digest: Hash32, reply: Sender<Response>) {
        if self.index.is_none() {
            let _ = reply.send(Response::Unavailable(NOT_IN_THE_LIST.into()));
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
        reply: Sender<Response>,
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
    fn on_confirm(&mut self, order: Order, digest: Hash32, reply: Sender<Response>) {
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
    /// than the one applied under the same number this epoch, or a key
    /// already seen signing something else.
    fn on_seen(&mut self, epoch: u64, order: Order, digest: Hash32, votes: Vec<Vote>) {
        if epoch != self.committee.epoch() {
            return;
        }
        if let Ok(Some(applied)) = self.certs.find(&order.from, order.seq)
            && applied.order != order
        {
            for vote in &votes {
                if let Some(theirs) = applied.votes.iter().find(|theirs| theirs.validator == vote.validator) {
                    let one = (applied.order.clone(), theirs.clone());
                    self.caught_cheating(Cheat::TwoVotes { one, other: (order.clone(), vote.clone()) });
                }
            }
        }
        for vote in votes {
            let Some(member) = self.committee.members().get(vote.validator as usize) else { continue };
            let Some(batch_root) = merkle::root_from_path(&digest, &vote.batch_path) else { continue };
            let message = self.committee.batch_message(&batch_root);
            let use_of_key = (member.root, vote.signature.leaf);
            match self.key_uses.get(&use_of_key) {
                Some((seen, _)) if *seen == message => {}
                Some((seen, signature)) => {
                    let one = (*seen, signature.clone());
                    self.caught_cheating(Cheat::KeyReuse { one, other: (message, vote.signature) });
                }
                // Only a genuine signature is remembered, so that a forged
                // one cannot stand in the way of catching the real thing.
                None => {
                    if keytree::verify(&member.root, member.height, &vote.signature, message.as_bytes()) {
                        self.key_uses.insert(use_of_key, (message, vote.signature));
                    }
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
        self.reach.add(&share.account, share.nonce);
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
                let until = self.committee.epoch().min(from.saturating_add(max.min(64) as u64));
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
                            Kind::Payment | Kind::Lock { .. } if order.from == account => {
                                (order.amount, order.to, (order.from, order.seq))
                            }
                            _ => return None,
                        };
                        let income = match order.kind {
                            _ if order.from == account && !matches!(order.kind, Kind::Claim { .. }) => Income::Sent,
                            Kind::Payment => Income::Payment,
                            _ => Income::Claim,
                        };
                        Some(Received { epoch, time: None, income, amount, counterparty: Some(counterparty), order: Some(named) })
                    })
                    .collect();
                Response::History(self.history.page(&account, from, max, epoch, pending, sent))
            }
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
            Request::Pending(id) => Response::Pending(self.unfinished.get(&id).cloned()),
            Request::Root => Response::Root(*self.root.get_or_insert_with(|| self.state.root())),
            Request::Evidence(id) => Response::Evidence(
                self.unfinished.get(&id).cloned().zip(self.conflicts.get(&id).cloned()),
            ),
            Request::SubmitOrder(_)
            | Request::SubmitCertificate(_)
            | Request::Confirm(_)
            | Request::SubmitShare(_)
            | Request::Close { .. } => Response::Invalid("not a query".into()),
        }
    }

    /// The checkpoint that closed `epoch`, with its proof, if it is on disk.
    fn checkpoint(&self, epoch: u64) -> Option<Decided> {
        let bytes = self.epochs.checkpoint(epoch).ok()??;
        borsh::from_slice(&bytes).ok()
    }
}

fn accept_loop(listener: TcpListener, shared: Arc<Shared>) {
    for stream in listener.incoming() {
        if shared.stopping.load(Ordering::SeqCst) {
            break;
        }
        match stream {
            Ok(stream) => {
                let Ok(from) = stream.peer_addr().map(|address| address.ip()) else { continue };
                // The other validators are never turned away: a flood from
                // elsewhere must not cut them off.
                let validator = shared
                    .committee()
                    .members()
                    .iter()
                    .any(|m| m.address.parse::<SocketAddr>().is_ok_and(|address| address.ip() == from))
                    || shared.validator_ips.read().unwrap().contains(&from);
                // Only for what validators say to each other, though. When a
                // wallet would be turned away, a validator's address asking
                // what wallets ask is turned away too: that is how other
                // validators check that wallets can reach this one, and a
                // check that is let in where wallets are not proves nothing.
                let (admitted, held) = {
                    let mut admission = shared.admission.lock().unwrap();
                    let held = validator && admission.turns_away_newcomers();
                    (admission.admit(from, validator), held)
                };
                if !admitted {
                    // Dropping the stream closes it.
                    continue;
                }
                let shared = shared.clone();
                let spawned = thread::Builder::new().spawn({
                    let shared = shared.clone();
                    move || serve(stream, shared, from, held)
                });
                if spawned.is_err() {
                    let mut admission = shared.admission.lock().unwrap();
                    admission.stats.thread_errors += 1;
                    admission.release(from);
                }
            }
            Err(_) => {
                shared.admission.lock().unwrap().stats.accept_errors += 1;
                thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

/// Serves one connection. `held` is one from a validator's address that
/// would have been turned away as a wallet's: it is served only if it opens
/// with something validators ask each other.
fn serve(stream: TcpStream, shared: Arc<Shared>, from: IpAddr, held: bool) {
    let _ = stream.set_nodelay(true);
    // Silence or a reader that does not read ends the connection.
    let _ = stream.set_read_timeout(Some(shared.idle));
    let _ = stream.set_write_timeout(Some(shared.idle));
    let id = shared.next_connection.fetch_add(1, Ordering::Relaxed);
    if let Ok(handle) = stream.try_clone() {
        shared.connections.lock().unwrap().insert(id, handle);
    } else {
        shared.admission.lock().unwrap().stats.clone_errors += 1;
    }
    if let Err(error) = serve_requests(&stream, &shared, held) {
        if matches!(error.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) {
            shared.admission.lock().unwrap().stats.timeouts += 1;
        }
    }
    shared.connections.lock().unwrap().remove(&id);
    shared.admission.lock().unwrap().release(from);
}

fn serve_requests(stream: &TcpStream, shared: &Shared, mut held: bool) -> io::Result<()> {
    let mut reader = BufReader::new(stream);
    let mut writer = stream;
    while let Some(frame) = read_frame(&mut reader)? {
        let response = match borsh::from_slice::<Request>(&frame) {
            // Closed unanswered, as a wallet's connection would have been.
            Ok(request) if held && !between_validators(&request) => {
                shared.admission.lock().unwrap().stats.wallet_probe_refused += 1;
                return Ok(());
            }
            Ok(request) => {
                held = false;
                shared.handle(request)
            }
            Err(_) => {
                // Junk ends the connection: an honest client never sends it.
                let _ = write_frame(&mut writer, &borsh::to_vec(&Response::Invalid("malformed request".into()))?);
                return Ok(());
            }
        };
        write_frame(&mut writer, &borsh::to_vec(&response)?)?;
    }
    Ok(())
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
    )
}

/// Checks, every `check_every` for as long as it is one of the current
/// validators, that the validator at `address` answers wallets there: over
/// a fresh connection, asking what a wallet asks first. That address is the
/// one its stake names and wallets and miners are given. The answers it
/// gives this validator over their own connections prove nothing of the
/// kind: a validator lets the others in where it may turn wallets away.
/// (One that lets in only the validators' addresses passes this check all
/// the same; what miners report finds it out: see `MinersReach`.)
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
/// peer for the certificates and closing messages it has not read yet, and
/// fetches whatever pinned logs this validator still needs for the close.
/// If the peer is in a later epoch, it asks how this validator's epoch
/// ended and for the state the next one starts from.
/// Keeps up with one other validator, for as long as it is one of the
/// current epoch's validators.
fn sync_with_peer(shared: Arc<Shared>, address: String, interval: Duration) {
    // An answer can carry megabytes of closing messages, which take more
    // than a few seconds to cross an ocean on a connection starting slowly.
    const TIMEOUT: Duration = Duration::from_secs(15);
    /// How long a log is left to the validator it belongs to before every
    /// peer is asked for it.
    const PATIENCE: Duration = Duration::from_millis(400);
    let named: String = address.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let cursor_file = |epoch: u64| Epochs::folder_in(&shared.data_dir, epoch).join(format!("sync-{named}.cursor"));
    // Its place in the current list, if it is still in it.
    let place = || shared.committee().members().iter().position(|m| m.address == address).map(|p| p as u16);
    let stopping = || shared.stopping.load(Ordering::SeqCst) || place().is_none();
    let (mut epoch, mut certs, mut messages) = (u64::MAX, 0u64, 0u64);
    loop {
        // While an epoch is closing, every moment of delay is a moment in
        // which nobody can pay. So the wait is cut short as soon as a close
        // begins, and stays short until it is over.
        let quick = interval.min(Duration::from_millis(40));
        let slept = Instant::now();
        loop {
            if stopping() {
                return;
            }
            let pause = if shared.closing.load(Ordering::Relaxed) { quick } else { interval };
            if slept.elapsed() >= pause {
                break;
            }
            thread::sleep(Duration::from_millis(10).min(pause));
        }
        let Some(standing) = shared.ask(|reply| Command::Standing { reply }) else { return };
        if standing.epoch != epoch {
            epoch = standing.epoch;
            messages = 0;
            certs = fs::read_to_string(cursor_file(epoch)).ok().and_then(|text| text.trim().parse().ok()).unwrap_or(0);
        }

        loop {
            if stopping() {
                return;
            }
            let request = Request::Sync { epoch, certs, messages, max: 256 };
            let answer = rpc(&address, &request, TIMEOUT);
            let Ok(Response::Sync { epoch: theirs, certs: got, certs_total, messages: heard, messages_total, decided }) =
                answer
            else {
                break;
            };
            if theirs > epoch {
                // The peer has moved on. Learn how this epoch ended, and if
                // this validator cannot work out the resulting state, take
                // it from the peer. It is checked against the checkpoint.
                if let Some(decided) = decided {
                    let _ = shared.commands.send(Command::Close { epoch, message: Message::Decided(decided) });
                }
                let needs_state = shared
                    .ask(|reply| Command::Standing { reply })
                    .is_some_and(|standing| standing.epoch == epoch && standing.needs_state);
                // One epoch behind: the next epoch's state. Further behind,
                // or if that state is gone: every checkpoint since, and the
                // state of the peer's own epoch.
                let one_step = theirs == epoch + 1 && needs_state;
                if one_step && let Some(bytes) = fetch_snapshot(&address, epoch + 1, TIMEOUT) {
                    let _ = shared.commands.send(Command::Snapshot { epoch: epoch + 1, bytes });
                } else if (theirs > epoch + 1 || needs_state)
                    && let Some((chain, bytes)) = fetch_jump(&address, epoch, theirs, TIMEOUT)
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
                break;
            }
            for certificate in got {
                if shared.ingest(certificate, false).is_none() {
                    return;
                }
                certs += 1;
            }
            for message in heard {
                if genuine(&shared.committee(), &message) {
                    let _ = shared.commands.send(Command::Close { epoch, message });
                }
                messages += 1;
            }
            let _ = fs::write(cursor_file(epoch), certs.to_string());
            if certs >= certs_total && messages >= messages_total {
                break;
            }
        }

        // The logs other validators pinned. Each is asked of its own
        // validator first, and of everyone once that has taken too long.
        for wanted in standing.wanted {
            if stopping() {
                return;
            }
            if Some(wanted.validator) == place() || wanted.age > PATIENCE {
                fetch_log(&shared, &address, epoch, &wanted, TIMEOUT);
            }
        }
    }
}

/// Fetches the state `epoch` starts from, in pieces.
/// The checkpoints that closed epochs `from` to `to − 1`, and the state
/// epoch `to` started from, fetched from one peer. Nothing is checked here;
/// the core checks it all before using any of it.
fn fetch_jump(address: &str, from: u64, to: u64, timeout: Duration) -> Option<(Vec<Decided>, Vec<u8>)> {
    let mut chain: Vec<Decided> = Vec::new();
    while from + (chain.len() as u64) < to {
        let request = Request::Checkpoints { from: from + chain.len() as u64, max: 64 };
        let Ok(Response::Checkpoints(page)) = rpc(address, &request, timeout) else { return None };
        if page.is_empty() {
            return None;
        }
        chain.extend(page);
    }
    chain.truncate((to - from) as usize);
    let bytes = fetch_snapshot(address, to, timeout)?;
    Some((chain, bytes))
}

fn fetch_snapshot(address: &str, epoch: u64, timeout: Duration) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    loop {
        let request = Request::Snapshot { epoch, offset: bytes.len() as u64, max: 4 << 20 };
        let Ok(Response::Snapshot(Some((piece, total)))) = rpc(address, &request, timeout) else { return None };
        if piece.is_empty() && (bytes.len() as u64) < total {
            return None;
        }
        bytes.extend_from_slice(&piece);
        if bytes.len() as u64 >= total {
            return Some(bytes);
        }
    }
}

/// Fetches a pinned log from a peer, and then the payments in it that this
/// validator lacks, in the order the log lists them.
fn fetch_log(shared: &Shared, address: &str, epoch: u64, wanted: &Wanted, timeout: Duration) {
    let mut orders: Vec<Hash32> = Vec::new();
    while (orders.len() as u64) < wanted.pin.length {
        let request = Request::Log { epoch, statement: wanted.statement, from: orders.len() as u64, max: 50_000 };
        match rpc(address, &request, timeout) {
            Ok(Response::Log(Some(page))) if !page.is_empty() => orders.extend(page),
            _ => return,
        }
    }
    let statement = wanted.statement;
    let Some(missing) = shared.ask(|reply| Command::Log { statement, orders, reply }) else { return };
    for wanted in missing.chunks(128) {
        let request = Request::Payments { epoch, orders: wanted.to_vec() };
        let Ok(Response::Payments(certificates)) = rpc(address, &request, timeout) else { return };
        let complete = certificates.len() == wanted.len();
        for certificate in certificates {
            if shared.ingest(certificate, false).is_none() {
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
/// epochs its network opens locked payments and staking behind validators
/// at.
fn ready(mut state: State, epoch: u64, network: &Hash32, delegation_from: u64) -> State {
    state.set_epoch(epoch);
    state.set_locks_from(locks_from(network));
    state.set_open_claims_from(open_claims_from(network));
    state.set_delegation_from(delegation_from);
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

/// A running validator. Stops when dropped.
pub struct Node {
    pub addr: SocketAddr,
    /// Its place among the genesis file's validators, if it is one of them.
    pub index: Option<u16>,
    pub name: String,
    shared: Arc<Shared>,
    core: Option<JoinHandle<()>>,
    listener: Option<JoinHandle<()>>,
}

impl Node {
    pub fn connection_stats(&self) -> ConnectionStats {
        self.shared.admission.lock().unwrap().stats()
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
        let (reply, answer) = mpsc::channel();
        self.shared.commands.send(Command::Query { request: Request::Info, reply }).ok()?;
        let Response::Info(info) = answer.recv_timeout(wait).ok()? else { return None };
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
        let listed = |tree: &KeyTree| place_of(&committee, &tree.root()).is_some();
        let current = stored("current.key")?;
        let tree = if next_key.as_ref().is_some_and(|(_, tree)| listed(tree)) {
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
        let mut state = ready(state, epoch, &config.genesis.id(), config.genesis.delegation_from());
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
        let addr = listener.local_addr()?;

        let (commands, receiver) = mpsc::channel();
        let committee_cell = Arc::new(RwLock::new(Arc::new(committee.clone())));
        let seed_cell = Arc::new(RwLock::new(previous));
        let closing = Arc::new(AtomicBool::new(closer.frozen()));
        let shared = Arc::new(Shared {
            committee: committee_cell.clone(),
            seed: seed_cell.clone(),
            data_dir: data_dir.clone(),
            closing: closing.clone(),
            commands: commands.clone(),
            stopping: AtomicBool::new(false),
            connections: Mutex::new(HashMap::new()),
            admission: Mutex::new(Admission::new(config.limits)),
            idle: config.limits.idle,
            next_connection: AtomicU64::new(0),
            validator_ips: RwLock::new(std::collections::HashSet::new()),
            failing: Mutex::new(HashMap::new()),
            reach_patience: config.reach_patience,
            check_every: config.check_every,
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
            next_key,
            building_key: false,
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
            key_uses: HashMap::new(),
            cheats: Vec::new(),
            caught: Vec::new(),
            reach: tally_of(&shares),
            shares,
            release,
            least_reports: config.least_reports,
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
        let exit_on_fault = config.exit_on_fault;
        let core = essential(format!("{name}-core"), exit_on_fault, move || core.run(receiver))?;
        let catching = shared.clone();
        let catcher = name.clone();
        let _ = thread::Builder::new()
            .name(format!("{name}-catch-up"))
            .spawn(move || catch_up_shares(catching, place, &catcher, config.log));
        let accepting = shared.clone();
        let listener = essential(format!("{name}-listen"), exit_on_fault, move || accept_loop(listener, accepting))?;
        let looking = shared.clone();
        thread::Builder::new().name(format!("{name}-names")).spawn(move || look_up_validators(looking))?;

        Ok(Node { addr, index: index.map(|index| index as u16), name, shared, core: Some(core), listener: Some(listener) })
    }

    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if self.shared.stopping.swap(true, Ordering::SeqCst) {
            return;
        }
        let _ = self.shared.commands.send(Command::Stop);
        // The accept loop only notices the flag when a connection arrives.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(500));
        for (_, connection) in self.shared.connections.lock().unwrap().drain() {
            let _ = connection.shutdown(Shutdown::Both);
        }
        if let Some(core) = self.core.take() {
            let _ = core.join();
        }
        if let Some(listener) = self.listener.take() {
            // One knock can be lost on a busy computer, and the accept loop
            // would then wait for ever: knock until it has noticed.
            while !listener.is_finished() {
                let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(500));
                thread::sleep(Duration::from_millis(20));
            }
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
