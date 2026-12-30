//! The client side: asking validators to vote, assembling the certificate,
//! and reading account state without trusting any single validator.

use crate::history::HistoryPage;
use crate::store::write_replacing;
use crate::wire::{AccountView, CHECKPOINTS_PAGE, NodeInfo, Request, Response, read_frame, write_frame};
use borsh::{BorshDeserialize, BorshSerialize};
use orien_crypto::Hash32;
use orien_ledger::close::{self, Decided, Share};
use orien_ledger::{
    Account, AccountId, Certificate, Committee, Confirmation, Delegations, Escrow, Genesis, Kind, Member, Operator, Order,
    Receipt, Reject, Sale, SignedOrder, Signer, State, Validator, Vote, account_root, authorized, delegations_root, lock_hash,
};

/// A locked payment as validators' signatures prove it, resting on no one's
/// word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProvenLock {
    /// The epoch this client has followed the network to.
    pub epoch: u64,
    /// The payment, proven made and, as far as the proof reaches, not yet
    /// claimed. Only its payee can claim it, and it goes back to its sender
    /// only when its deadline's epoch begins.
    pub made: Option<Escrow>,
    /// The secret it was claimed with, proven.
    pub secret: Option<[u8; 32]>,
    /// Whether `secret` was looked for in a proof of the state at `epoch`
    /// that carried the list of revealed secrets. Only then does `None`
    /// mean the lock was not claimed by that checkpoint; otherwise (no such
    /// proof, the answer resting on the lock's certificate) it means only
    /// that no secret was seen.
    pub checked: bool,
}

/// An account's sales, as validators holding more than two thirds of the
/// stake agree on them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selling {
    pub epoch: u64,
    /// The first epoch in which this network takes sales.
    pub from: u64,
    /// The number of the order that made each sale, the sale, and the coins
    /// in its parts in progress.
    pub sales: Vec<(u64, Sale, u64)>,
}

impl Selling {
    /// Whether the network takes sales now.
    pub fn open(&self) -> bool {
        self.epoch >= self.from
    }

    /// The sale made as order `seq`, with the coins in its parts in progress.
    pub fn sale(&self, seq: u64) -> Option<(&Sale, u64)> {
        self.sales.iter().find(|(number, _, _)| *number == seq).map(|(_, sale, selling)| (sale, *selling))
    }

    /// Every coin locked for sale: what is left of each sale, and its parts
    /// in progress.
    pub fn locked(&self) -> u64 {
        self.sales.iter().fold(0, |sum, (_, sale, selling)| sum.saturating_add(sale.left.max(0) as u64).saturating_add(*selling))
    }
}

/// Something worth telling the owner of an order the validators would take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caution {
    /// Coins behind that validator earn nothing while it is not among the
    /// epoch's validators.
    NotChosen,
    /// Only `room` more behind that validator would earn in full: past that
    /// it earns no more, and everyone behind it gets less.
    Crowded { room: u64 },
}

impl std::fmt::Display for Caution {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Caution::NotChosen => write!(
                f,
                "that validator is not among this epoch's validators: coins behind it earn nothing until it is"
            ),
            Caution::Crowded { room: 0 } => write!(f, "that validator is full"),
            Caution::Crowded { room } => {
                write!(f, "only {} ORN fits behind that validator", orien_ledger::coins(*room as i128))
            }
        }
    }
}

/// The least worth calling room behind a validator: 10 ORN, the least Orien
/// Wallet stakes at a time.
const LEAST_ROOM: u64 = 10 * orien_ledger::COIN;

/// The validators people can stake behind, as the validators report them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Operators {
    /// The epoch the answer is for: the list is as the checkpoint before it
    /// left things.
    pub epoch: u64,
    /// The first epoch in which the network takes orders to stake behind a
    /// validator: `u64::MAX` while none is set.
    pub from: u64,
    pub operators: Vec<Operator>,
    /// Whether validators holding more than two thirds of the stake gave
    /// this one answer. When not, it is the answer with the most stake
    /// behind it, to show but not to rely on.
    pub agreed: bool,
}

/// A locked payment as the validators report it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locked {
    /// The latest epoch an answering validator was in.
    pub epoch: u64,
    /// The payment, if it is still waiting to be claimed.
    pub waiting: Option<Escrow>,
    /// The secret that claimed it, checked against its lock.
    pub secret: Option<[u8; 32]>,
    /// How many validators answered.
    pub answered: usize,
    /// Whether validators holding more than two thirds of the stake gave
    /// this one answer.
    pub agreed: bool,
}
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long a name's addresses are used before they are looked up again.
const LOOK_UP_AGAIN: Duration = Duration::from_secs(60);

/// Where each name was last found, and when. A name lookup can take
/// seconds when a computer's name servers are slow, and a validator opens
/// connections all the time: looking the name up for each one made a
/// validator with slow name servers late to every close. So a name is
/// looked up once, used from memory, and looked up again in the background.
static FOUND: Mutex<Option<HashMap<String, (Vec<SocketAddr>, Instant)>>> = Mutex::new(None);

fn look_up(address: &str) -> io::Result<Vec<SocketAddr>> {
    let found: Vec<SocketAddr> = address.to_socket_addrs()?.collect();
    if found.is_empty() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "address did not resolve"));
    }
    FOUND.lock().unwrap().get_or_insert_with(HashMap::new).insert(address.to_string(), (found.clone(), Instant::now()));
    Ok(found)
}

/// The addresses behind `address`, and whether they came from memory. Never
/// waits on a lookup for a name it has found before.
fn found_at(address: &str) -> io::Result<(Vec<SocketAddr>, bool)> {
    // An address in numbers needs no looking up.
    if let Ok(numbers) = address.parse::<SocketAddr>() {
        return Ok((vec![numbers], false));
    }
    let known = {
        let mut found = FOUND.lock().unwrap();
        found.get_or_insert_with(HashMap::new).get_mut(address).map(|(addresses, at)| {
            let stale = at.elapsed() > LOOK_UP_AGAIN;
            // One lookup at a time: the next is due a while from now, whatever this one finds.
            if stale {
                *at = Instant::now();
            }
            (addresses.clone(), stale)
        })
    };
    match known {
        Some((addresses, stale)) => {
            if stale {
                let address = address.to_string();
                thread::spawn(move || {
                    let _ = look_up(&address);
                });
            }
            Ok((addresses, true))
        }
        None => Ok((look_up(address)?, false)),
    }
}

/// Connects to the first of `addresses` that answers, and says how long that
/// one took.
fn first_to_answer(addresses: &[SocketAddr], timeout: Duration) -> io::Result<(TcpStream, Duration)> {
    // A name can resolve to several addresses (IPv6 and IPv4, say). Try each.
    let mut last_error = io::Error::new(io::ErrorKind::NotFound, "address did not resolve");
    for resolved in addresses {
        let started = Instant::now();
        match TcpStream::connect_timeout(resolved, timeout) {
            Ok(stream) => return Ok((stream, started.elapsed())),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

pub(crate) fn connect(address: &str, timeout: Duration) -> io::Result<TcpStream> {
    Ok(connect_timed(address, timeout)?.0)
}

/// `connect`, and how long opening the connection took: the time to the
/// other server and back, without any lookup of its name.
fn connect_timed(address: &str, timeout: Duration) -> io::Result<(TcpStream, Duration)> {
    let (found, remembered) = found_at(address)?;
    let (stream, took) = match first_to_answer(&found, timeout) {
        Ok(opened) => opened,
        // Nobody answers where the name was last found: it may have moved.
        Err(error) if remembered => match look_up(address) {
            Ok(now) if now != found => first_to_answer(&now, timeout)?,
            _ => return Err(error),
        },
        Err(error) => return Err(error),
    };
    let configure = || -> io::Result<()> {
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))
    };
    // macOS reports "invalid argument" here when the peer has already reset
    // the connection. Report it as what it is.
    configure().map_err(|error| io::Error::new(io::ErrorKind::ConnectionReset, error))?;
    Ok((stream, took))
}

/// One request and its answer over an open connection.
pub(crate) fn exchange(stream: &mut TcpStream, request: &Request) -> io::Result<Response> {
    write_frame(stream, &borsh::to_vec(request)?)?;
    let frame = read_frame(stream)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "connection closed"))?;
    borsh::from_slice(&frame)
}

/// `exchange` for several requests at once: all are sent before the first
/// answer is read, so together they take one trip there and back.
fn exchange_all(stream: &mut TcpStream, requests: &[Request]) -> io::Result<Vec<Response>> {
    if let [request] = requests {
        return Ok(vec![exchange(stream, request)?]);
    }
    let mut frames = Vec::new();
    for request in requests {
        write_frame(&mut frames, &borsh::to_vec(request)?)?;
    }
    stream.write_all(&frames)?;
    let mut answer = || {
        let frame =
            read_frame(stream)?.ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "connection closed"))?;
        Ok(borsh::from_slice(&frame)?)
    };
    requests.iter().map(|_| answer()).collect()
}

/// Sends one request to one validator over a fresh connection.
pub fn rpc(address: &str, request: &Request, timeout: Duration) -> io::Result<Response> {
    exchange(&mut connect(address, timeout)?, request)
}

/// How one connection went.
pub(crate) struct Tried {
    /// How long it took to open, if it did.
    pub connect: Option<Duration>,
    /// How long it took from the question to the first of the answer.
    pub answer: Option<Duration>,
    /// Whether the whole answer came.
    pub answered: bool,
    /// The packets this side had to send again, where the system tells.
    pub resent: Option<u32>,
}

/// `rpc`, and how it went.
pub(crate) fn rpc_timed(address: &str, request: &Request, timeout: Duration) -> (io::Result<Response>, Tried) {
    let mut tried = Tried { connect: None, answer: None, answered: false, resent: None };
    let (mut stream, took) = match connect_timed(address, timeout) {
        Ok(opened) => opened,
        Err(error) => return (Err(error), tried),
    };
    tried.connect = Some(took);
    let mut ask = || {
        let payload = borsh::to_vec(request)?;
        let asked = Instant::now();
        write_frame(&mut stream, &payload)?;
        // Looks at the first byte and leaves it. A connection that ended
        // gives none, which `read_frame` tells apart.
        if stream.peek(&mut [0])? > 0 {
            tried.answer = Some(asked.elapsed());
        }
        let frame =
            read_frame(&mut stream)?.ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "connection closed"))?;
        borsh::from_slice(&frame)
    };
    let answer = ask();
    tried.answered = answer.is_ok();
    tried.resent = resent(&stream);
    (answer, tried)
}

/// How many packets the system had to send again on `stream`.
#[cfg(target_os = "linux")]
fn resent(stream: &TcpStream) -> Option<u32> {
    use std::os::fd::AsRawFd;
    // SAFETY: it is made of whole numbers only, for which zeros will do.
    let mut info: libc::tcp_info = unsafe { std::mem::zeroed() };
    let mut size = std::mem::size_of_val(&info) as libc::socklen_t;
    // SAFETY: the socket is open for as long as `stream` is borrowed, and the
    // system writes at most `size` bytes to `info`.
    let told = unsafe {
        libc::getsockopt(stream.as_raw_fd(), libc::IPPROTO_TCP, libc::TCP_INFO, (&raw mut info).cast(), &mut size)
    };
    // An older system tells less.
    let end = std::mem::offset_of!(libc::tcp_info, tcpi_total_retrans) + std::mem::size_of::<u32>();
    (told == 0 && size as usize >= end).then_some(info.tcpi_total_retrans)
}

#[cfg(not(target_os = "linux"))]
fn resent(_: &TcpStream) -> Option<u32> {
    None
}

/// Asks the validator at `address` what any wallet asks first, over a fresh
/// connection, and says whether it answered for `network`.
pub fn answers_wallets(address: &str, network: &Hash32, timeout: Duration) -> bool {
    let answer = rpc(address, &Request::Info, timeout);
    matches!(answer, Ok(Response::Info(info)) if info.network == *network)
}

/// True for errors that mean the connection was cut, not that the validator
/// is down or refused the request.
fn was_dropped(error: &io::Error) -> bool {
    use io::ErrorKind::*;
    matches!(error.kind(), ConnectionReset | ConnectionAborted | BrokenPipe | UnexpectedEof)
}

/// One request over a fresh connection, and the connection, to ask more on.
/// A validator whose accept queue is momentarily full drops new connections:
/// then this backs off briefly, with jitter, and tries up to `again` times
/// more.
pub(crate) fn ask_afresh(
    address: &str,
    request: &Request,
    timeout: Duration,
    again: u32,
) -> io::Result<(Response, TcpStream)> {
    let (mut answers, stream) = ask_all_afresh(address, std::slice::from_ref(request), timeout, again)?;
    Ok((answers.pop().expect("one answer for one request"), stream))
}

/// `ask_afresh` for several requests at once.
fn ask_all_afresh(address: &str, requests: &[Request], timeout: Duration, again: u32) -> io::Result<(Vec<Response>, TcpStream)> {
    let mut attempt = 0u32;
    loop {
        let result = connect(address, timeout).and_then(|mut stream| Ok((exchange_all(&mut stream, requests)?, stream)));
        match result {
            Err(error) if attempt < again && was_dropped(&error) => {
                attempt += 1;
                let base = 10u64 << attempt;
                let jitter =
                    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |now| now.subsec_nanos() as u64 % base);
                thread::sleep(Duration::from_millis(base + jitter));
            }
            other => return other,
        }
    }
}

/// The longest a validator's answer is waited for.
const TIME_LIMIT: Duration = Duration::from_secs(5);

/// Idle connections kept per validator.
const MAX_IDLE: usize = 8;

/// Open connections to each validator, by address, with when each was last
/// used.
type Idle = Mutex<HashMap<String, Vec<(Instant, TcpStream)>>>;

/// The connections all brisk clients (`Client::brisk`) of this process share.
/// An app makes a new client for every look at the network, and opening
/// seventeen connections for each took a trip there and back of its own.
static SHARED: std::sync::OnceLock<Arc<Idle>> = std::sync::OnceLock::new();
/// How long one of those is good for: validators close a connection nothing
/// was asked on for 30 seconds.
const GOOD_FOR: Duration = Duration::from_secs(25);
/// How long an answer on one is waited for before the question is asked again
/// on a new connection: a phone that changed networks leaves dead ones behind
/// that don't say so.
const REUSED_WAIT: Duration = Duration::from_secs(2);

/// What a client asks through, with what it shares with the questions it
/// leaves running (`Client::ask_until`).
#[derive(Clone)]
struct Wire {
    /// Reused across requests. Opening one per request does not scale: closed
    /// sockets linger in the operating system and a busy client runs out of
    /// local ports.
    idle: Arc<Idle>,
    timeout: Duration,
    brisk: bool,
}

impl Wire {
    fn all(&self) -> std::sync::MutexGuard<'_, HashMap<String, Vec<(Instant, TcpStream)>>> {
        self.idle.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn reuse(&self, address: &str) -> Option<TcpStream> {
        let mut all = self.all();
        let kept = all.get_mut(address)?;
        if self.brisk {
            kept.retain(|(used, _)| used.elapsed() < GOOD_FOR);
        }
        let (_, stream) = kept.pop()?;
        if self.brisk {
            stream.set_read_timeout(Some(REUSED_WAIT.min(self.timeout))).ok()?;
        }
        Some(stream)
    }

    fn keep(&self, address: &str, stream: TcpStream) {
        let mut all = self.all();
        let idle = all.entry(address.to_string()).or_default();
        if idle.len() < MAX_IDLE {
            idle.push((Instant::now(), stream));
        }
    }

    /// Asks the validator at `address`, over an open connection if there is
    /// one. Every request is safe to repeat (see `Client::call`).
    fn ask(&self, address: &str, requests: &[Request]) -> io::Result<Vec<Response>> {
        if let Some(mut stream) = self.reuse(address)
            && let Ok(answers) = exchange_all(&mut stream, requests)
        {
            self.keep(address, stream);
            return Ok(answers);
        }
        // One that hung up on every try lately: not asked for a while, then
        // tried once without the retries.
        let known = hung_up().get(address).copied();
        if known.is_some_and(|at| at.elapsed() < SKIP_FOR) {
            return Err(io::Error::new(io::ErrorKind::ConnectionReset, "this validator has been hanging up"));
        }
        let result = ask_all_afresh(address, requests, self.timeout, if known.is_some() { 0 } else { 5 });
        heard(address, &result);
        match &result {
            Ok(_) if known.is_some() => {
                hung_up().remove(address);
            }
            Err(error) if was_dropped(error) => {
                hung_up().insert(address.to_string(), std::time::Instant::now());
            }
            _ => {}
        }
        let (answers, stream) = result?;
        self.keep(address, stream);
        Ok(answers)
    }
}

/// What a validator last said about an account, by account and address: the
/// payment number it was at, whether it had voted for a payment under that
/// number, and when. Shared by the brisk clients of this process.
type Views = HashMap<(AccountId, String), (u64, bool, Instant)>;
static VIEWS: std::sync::OnceLock<Mutex<Views>> = std::sync::OnceLock::new();
/// How long that is good for.
const LATELY: Duration = Duration::from_secs(60);

fn views_heard() -> std::sync::MutexGuard<'static, Views> {
    VIEWS.get_or_init(Default::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Notes what the validator at `address` says about the accounts asked about.
fn note_views(address: &str, requests: &[Request], answers: &[Response]) {
    for (request, answer) in requests.iter().zip(answers) {
        let (Request::Account(id), Response::Account(view)) = (request, answer) else { continue };
        let (seq, voted) = view.as_ref().map_or((0, false), |view| (view.seq, view.lock.is_some()));
        let mut views = views_heard();
        if views.len() > 5_000 {
            views.retain(|_, (_, _, at)| at.elapsed() < LATELY);
        }
        views.insert((*id, address.to_string()), (seq, voted, Instant::now()));
    }
}

/// How long to go on waiting for answers, as `Client::ask_until` is told
/// after each one.
#[derive(Clone, Copy, PartialEq)]
enum Wait {
    /// For everyone, up to the time limit.
    All,
    /// What is needed is there: until this moment for more.
    Until(Instant),
}

/// Validators that hung up on every try, and when they last did, shared by
/// all clients in this process. One that keeps hanging up isn't busy (the
/// retries below are for busy ones) but closed to clients: waiting through
/// its retries on every request held a wallet up for many seconds at a
/// time. So for a while it isn't asked at all, then once, with no retries,
/// and it's forgotten the moment it answers.
static HUNG_UP: std::sync::OnceLock<Mutex<HashMap<String, std::time::Instant>>> = std::sync::OnceLock::new();
const SKIP_FOR: Duration = Duration::from_secs(20);

fn hung_up() -> std::sync::MutexGuard<'static, HashMap<String, std::time::Instant>> {
    HUNG_UP.get_or_init(Default::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Validators that let a question run into its whole time limit, and how many
/// questions are out to each, shared by all clients in this process. One that
/// takes the call and never answers cost the full limit at every one of the
/// seven or eight steps of a payment. So once it has, it is still asked, but
/// not waited for while the others hold a quorum (`ask_all`), until the moment
/// it answers one.
static SILENT: std::sync::OnceLock<Mutex<HashMap<String, usize>>> = std::sync::OnceLock::new();
/// The most questions out to a silent validator at once.
const MAX_UNANSWERED: usize = 8;

fn silent() -> std::sync::MutexGuard<'static, HashMap<String, usize>> {
    SILENT.get_or_init(Default::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Notes how a question to `address` ended.
fn heard<T>(address: &str, result: &io::Result<T>) {
    match result {
        Ok(_) => {
            silent().remove(address);
        }
        // Which of the two a time limit gives depends on the system.
        Err(error) if matches!(error.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) => {
            silent().entry(address.to_string()).or_default();
        }
        _ => {}
    }
}

/// Asks a silent validator without holding anyone up: whatever it answers
/// goes to `answers`, if they are still looked at, and it counts as silent no
/// longer. False, with nothing asked, when enough questions are out to it.
fn ask_aside(address: String, request: Request, timeout: Duration, index: usize, answers: mpsc::Sender<(usize, io::Result<Response>)>) -> bool {
    match silent().get_mut(&address) {
        Some(out) if *out >= MAX_UNANSWERED => return false,
        Some(out) => *out += 1,
        None => {}
    }
    thread::spawn(move || {
        let answer = ask_afresh(&address, &request, timeout, 0).map(|(response, _)| response);
        if let Some(out) = silent().get_mut(&address) {
            *out = out.saturating_sub(1);
        }
        heard(&address, &answer);
        let _ = answers.send((index, answer));
    });
    true
}

/// How far a client has followed the network: the current epoch, and what
/// the checkpoint before it fixed. Each step was checked against the one
/// before, back to the genesis file, so none of it rests on any one
/// validator's word.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Head {
    pub network: Hash32,
    pub epoch: u64,
    /// The checkpoint that closed the epoch before, or the network id.
    pub previous: Hash32,
    /// The root of every account's state as that checkpoint left it. `None`
    /// in the first epoch, whose starting state is the genesis file.
    pub state: Option<Hash32>,
    /// When the current epoch began, in seconds since 1970.
    pub time: u64,
    /// The validators, with the first epoch each set served. A new entry
    /// is added only when the set changes.
    pub validators: Vec<(u64, Vec<Member>)>,
    /// The current epoch's work target, as the checkpoint before set it.
    pub target: u64,
}

impl Head {
    /// Where a client that knows only the genesis file starts.
    pub fn genesis(genesis: &Genesis) -> Head {
        let committee = Committee::new(genesis);
        Head {
            network: *committee.network(),
            epoch: 0,
            previous: *committee.network(),
            state: None,
            time: genesis.start_time,
            validators: vec![(0, committee.members().to_vec())],
            target: genesis.first_target,
        }
    }

    /// Reads a head saved earlier, if it belongs to this network.
    pub fn load(path: &Path, genesis: &Genesis) -> Option<Head> {
        Self::read_for(path, &genesis.id())
    }

    fn read_for(path: &Path, network: &Hash32) -> Option<Head> {
        let head: Head = borsh::from_slice(&fs::read(path).ok()?).ok()?;
        (&head.network == network
            && head.validators.first()?.0 == 0
            && head.validators.last()?.0 <= head.epoch
            && head.validators.iter().all(|(_, members)| !members.is_empty())
            && head.validators.windows(2).all(|pair| pair[0].0 < pair[1].0))
            .then_some(head)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        write_replacing(path, &borsh::to_vec(self)?, false)
    }

    /// Wallet readers, signers and miners can finish in any order. Lock a
    /// stable sibling across the comparison and atomic replacement only.
    pub fn save_if_newer(&self, path: &Path) -> io::Result<()> {
        let mut name = path.as_os_str().to_owned();
        name.push(".lock");
        let lock = fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(name)?;
        lock.lock()?;
        if Self::read_for(path, &self.network).is_some_and(|saved| saved.epoch >= self.epoch) {
            return Ok(());
        }
        self.save(path)
    }

    /// The validators that served `epoch`, if this head reaches that far.
    fn members(&self, epoch: u64) -> Option<&Vec<Member>> {
        (epoch <= self.epoch)
            .then(|| self.validators.iter().rev().find(|(from, _)| *from <= epoch).map(|(_, members)| members))
            .flatten()
    }

    /// Takes one step forward, if `decided` is the checkpoint that closes
    /// this head's epoch and `committee` is that epoch's validators.
    fn advance(&mut self, committee: &Committee, decided: &Decided) -> bool {
        let checkpoint = &decided.checkpoint;
        if checkpoint.previous != self.previous || close::verify_decided(committee, decided).is_err() {
            return false;
        }
        self.epoch += 1;
        self.previous = checkpoint.digest();
        self.state = Some(checkpoint.state);
        self.time = checkpoint.time;
        self.target = checkpoint.target;
        if self.validators.last().is_none_or(|(_, members)| *members != checkpoint.validators) {
            self.validators.push((self.epoch, checkpoint.validators.clone()));
        }
        true
    }
}

pub struct Client {
    /// The validators of the genesis file, for building later sets from.
    origin: Committee,
    /// The accounts as the genesis file sets them up.
    genesis_state: State,
    head: RwLock<Head>,
    /// How long an epoch lasts, to tell when the head is far behind.
    epoch_seconds: u64,
    /// Opt-in checkpoint progress only. Account state always comes from live requests.
    checkpoint_file: Option<PathBuf>,
    /// Set when a validator answers that an epoch is closing or has closed.
    changing: AtomicBool,
    /// Where to reach the validators of the head's epoch. Replaced as the
    /// client follows the checkpoints, which name each validator's address.
    endpoints: RwLock<Vec<String>>,
    timeout: Duration,
    wire: Wire,
}

/// The addresses of the validators serving the head's epoch.
fn addresses(head: &Head) -> Vec<String> {
    head.members(head.epoch).map_or_else(Vec::new, |members| members.iter().map(|m| m.address.clone()).collect())
}

/// What the validators collectively say about an account.
pub struct AccountStatus {
    /// Each validator's answer, or `None` if it could not be reached.
    pub views: Vec<Option<AccountView>>,
    /// The payment number the account must use next. Raised above the
    /// caller's own record only on proof: the account as a checkpoint left
    /// it, or the confirmed certificate of the payment before.
    pub seq: u64,
    /// The account as the latest checkpoint left it, with proof. `None` if
    /// it held nothing then.
    pub proven: Option<Account>,
    /// The key the next order must be signed with, where a checkpoint
    /// settles it. `None` when the account has paid since the checkpoint,
    /// and its next key is simply the one its last payment named.
    pub signer: Option<Signer>,
    /// The largest amount that validators with a quorum of stake all agree
    /// the account holds, or `None` while too few of them are caught up.
    pub spendable: Option<i128>,
    /// Orders validators have voted for at `seq` that are not final.
    pub locks: Vec<Hash32>,
}

/// A payment its owner signed and validators voted for, but that is not final.
#[derive(Clone, Debug)]
pub struct Unfinished {
    pub signed: SignedOrder,
    pub digest: Hash32,
    /// Stake of the validators that have voted for it.
    pub stake: u64,
}

/// How a payment became final.
// A receipt is over a kilobyte and travels inline; these values are short-lived.
#[allow(clippy::large_enum_variant)]
pub enum Done {
    /// Validators confirmed it, which gives a receipt.
    Receipt(Final),
    /// The checkpoint that closed this epoch took it in before enough
    /// validators had confirmed it.
    InCheckpoint(u64),
}

/// A payment that became final.
pub struct Final {
    /// The proof of it, holding no more votes and confirmations than needed.
    pub receipt: Receipt,
    /// Validators that voted.
    pub votes: usize,
    /// Validators that confirmed recording the certificate.
    pub confirmations: usize,
}

#[derive(Debug)]
pub enum TransferError {
    /// Too few validators voted. Nothing happened. `closing` is set when
    /// that is because the network was closing an epoch.
    NoQuorum { stake: u64, total: u64, refusals: Vec<(usize, String)>, closing: bool },
    /// The payment has its certificate, so no other payment can take its
    /// number, but too few validators have confirmed recording it. It is
    /// not final yet, and asking again later will finish it.
    NotConfirmed { stake: u64, total: u64, refusals: Vec<(usize, String)>, closing: bool },
}

impl TransferError {
    /// True when the payment failed because an epoch was closing.
    pub fn closing(&self) -> bool {
        match self {
            TransferError::NoQuorum { closing, .. } | TransferError::NotConfirmed { closing, .. } => *closing,
        }
    }
}

impl fmt::Display for TransferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let refusals = match self {
            TransferError::NoQuorum { stake, total, refusals, .. } => {
                write!(f, "not final: votes cover {stake} of {total} stake, more than two thirds are needed")?;
                refusals
            }
            TransferError::NotConfirmed { stake, total, refusals, .. } => {
                write!(
                    f,
                    "not final yet: the payment has enough votes, but confirmations cover {stake} of \
                     {total} stake and more than two thirds are needed"
                )?;
                refusals
            }
        };
        for (validator, reason) in refusals {
            write!(f, "\n  validator {validator}: {reason}")?;
        }
        Ok(())
    }
}

impl std::error::Error for TransferError {}

/// What the validator behind a stake says of itself, and the order that adds
/// to the stake, or why there is none yet (see `Client::stake_again`).
#[derive(Clone, Debug)]
pub struct Backing {
    /// The release it runs; `None` when it does not answer or is older than
    /// that question.
    pub release: Option<String>,
    /// Whether it installs new releases by itself; `None` when it can't say.
    pub updates_itself: Option<bool>,
    pub kind: Result<Kind, NotReady>,
}

/// Why an account can't add to its stake just now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotReady {
    /// The account has named no validator: its first stake does that, with
    /// the validator's own key file.
    NoValidator,
    /// No validator could show the account just now, as in the moment a
    /// checkpoint closes, or it is newer than the last one.
    Unread,
    /// Its validator does not answer.
    Away,
    /// Its validator runs a release from before `Request::StakeProof`.
    OldRelease,
    /// Its validator is replacing its key tree.
    ChangingKeys,
    /// What answers at its validator's address does not back this stake.
    Refused,
}

impl Client {
    /// A client that knows only the genesis file. Call `follow` to bring
    /// it up to the network's current epoch.
    pub fn new(genesis: &Genesis) -> Client {
        Client::resume(genesis, Head::genesis(genesis))
    }

    /// A client that picks up from a head it saved earlier.
    pub fn resume(genesis: &Genesis, head: Head) -> Client {
        let endpoints = addresses(&head);
        Client {
            origin: Committee::new(genesis),
            genesis_state: State::from_genesis(genesis),
            head: RwLock::new(head),
            epoch_seconds: genesis.epoch_seconds,
            checkpoint_file: None,
            changing: AtomicBool::new(false),
            endpoints: RwLock::new(endpoints),
            timeout: TIME_LIMIT,
            wire: Wire { idle: Default::default(), timeout: TIME_LIMIT, brisk: false },
        }
    }

    /// For apps people wait in front of: a client that goes on as soon as
    /// validators holding more than two thirds of the stake have answered,
    /// wherever that settles the question, instead of waiting for the slowest
    /// of them all. That is what a payment needs, no more and no less. The
    /// questions still out finish in the background, so every validator still
    /// gets the payment; in a program that ends right after, they would not.
    ///
    /// These clients share their open connections.
    pub fn brisk(mut self) -> Client {
        self.wire.brisk = true;
        self.wire.idle = SHARED.get_or_init(Default::default).clone();
        self
    }

    /// Resume the newest local checkpoint for this network. Only the
    /// primary file is updated. The other paths are read-only migration
    /// sources from this same wallet installation.
    pub fn cached(genesis: &Genesis, path: PathBuf, sources: &[PathBuf]) -> Client {
        let network = genesis.id();
        let head = sources
            .iter()
            .chain([&path])
            .filter_map(|file| Head::read_for(file, &network))
            .max_by_key(|head| head.epoch)
            .unwrap_or_else(|| Head::genesis(genesis));
        let mut client = Client::resume(genesis, head);
        client.checkpoint_file = Some(path);
        client
    }

    pub fn head(&self) -> Head {
        self.head.read().unwrap().clone()
    }

    pub fn epoch(&self) -> u64 {
        self.head.read().unwrap().epoch
    }

    /// The validators of the current epoch, as far as this client has
    /// followed the network.
    pub fn committee(&self) -> Committee {
        let head = self.head.read().unwrap();
        let members = head.members(head.epoch).expect("a head lists its own epoch's validators");
        self.origin.with(head.epoch, members.clone())
    }

    /// The validators that served `epoch`, if this client has followed the
    /// network that far.
    pub fn committee_at(&self, epoch: u64) -> Option<Committee> {
        let head = self.head.read().unwrap();
        head.members(epoch).map(|members| self.origin.with(epoch, members.clone()))
    }

    /// Catches up with the network: asks for the checkpoints after this
    /// client's epoch and checks each against the validators of the epoch
    /// it closes. Returns how many epochs it moved forward.
    pub fn follow(&self) -> u64 {
        let mut moved = 0;
        loop {
            moved += self.follow_one();
            let head = self.head();
            let request = Request::Checkpoints { from: head.epoch, max: CHECKPOINTS_PAGE };
            let mut answers = self.ask_quorum(&request, Duration::ZERO);
            // When none of the validators this client knows of answers (a
            // new wallet whose genesis addresses have moved, or one offline
            // since before a move), it looks where the launch seats are
            // reached by name. Whatever answers there is checked like any
            // other answer, back to the genesis file, so a wrong place can
            // only fail to help.
            if answers.iter().all(|answer| answer.is_err()) {
                let known = self.endpoints();
                let names: Vec<String> =
                    self.origin.seat_names().iter().filter(|name| !known.contains(name)).cloned().collect();
                answers.extend(thread::scope(|scope| {
                    let workers: Vec<_> = names
                        .iter()
                        .map(|name| scope.spawn(|| rpc(name, &request, self.timeout)))
                        .collect();
                    workers
                        .into_iter()
                        .map(|worker| worker.join().unwrap_or_else(|_| Err(io::Error::other("request failed"))))
                        .collect::<Vec<_>>()
                }));
            }
            let best = self.furthest(&head, answers);
            if best.epoch == head.epoch {
                return moved;
            }
            moved += best.epoch - head.epoch;
            self.move_to(best);
        }
    }

    /// `follow`, asking only the validators at `addresses`: a checkpoint
    /// proves itself, so one that sends it is enough. They can all be behind
    /// or keep a new one to themselves, though, which `follow` would notice.
    /// Says which of them answered.
    pub(crate) fn follow_with(&self, addresses: &[String]) -> Vec<bool> {
        loop {
            let head = self.head();
            let answers = self.ask(addresses, &Request::Checkpoints { from: head.epoch, max: CHECKPOINTS_PAGE });
            let answered = answers.iter().map(|answer| answer.is_ok()).collect();
            let best = self.furthest(&head, answers);
            if best.epoch == head.epoch {
                return answered;
            }
            self.move_to(best);
        }
    }

    /// When the current epoch is due to end, in seconds since 1970.
    pub(crate) fn next_checkpoint_due(&self) -> u64 {
        self.head.read().unwrap().time.saturating_add(self.epoch_seconds)
    }

    pub(crate) fn epoch_seconds(&self) -> u64 {
        self.epoch_seconds
    }

    pub(crate) fn timeout(&self) -> Duration {
        self.timeout
    }

    /// How far the checkpoints in `answers` take `head`. Validators may
    /// offer different lengths: the longest run that checks out counts.
    fn furthest(&self, head: &Head, answers: Vec<io::Result<Response>>) -> Head {
        let mut best = head.clone();
        for answer in answers {
            let Ok(Response::Checkpoints(checkpoints)) = answer else { continue };
            let reached = self.advanced(head, &checkpoints);
            if reached.epoch > best.epoch {
                best = reached;
            }
        }
        best
    }

    /// `head` moved on through as many of `checkpoints` as check out.
    fn advanced(&self, head: &Head, checkpoints: &[Decided]) -> Head {
        let mut reached = head.clone();
        for decided in checkpoints {
            let members = reached.members(reached.epoch).expect("a head lists its own epoch").clone();
            if !reached.advance(&self.origin.with(reached.epoch, members), decided) {
                break;
            }
        }
        reached
    }

    /// Takes on a head that `advanced` gave. Each page checked is saved, even
    /// if the next one times out or the app is closed.
    fn move_to(&self, head: Head) {
        if let Some(path) = &self.checkpoint_file {
            let _ = head.save_if_newer(path);
        }
        let mut current = self.head.write().unwrap();
        // Another thread following too can have got further meanwhile.
        if head.epoch > current.epoch {
            *self.endpoints.write().unwrap() = addresses(&head);
            *current = head;
        }
    }

    /// Far behind, takes the checkpoints from one validator at a time: they
    /// prove themselves, so a copy from each of the others would only be
    /// thrown away. Whether there are newer ones, and what to do when nobody
    /// here helps, is for `follow`, which asks everyone. Returns how many
    /// epochs it moved forward.
    fn follow_one(&self) -> u64 {
        /// Behind by no more than this, everyone is simply asked.
        const NEAR: u64 = 3;
        /// Checkpoints at a time, about 8 kB each: few enough for a slow
        /// connection to take in before the validator gives up on it.
        const PAGE: u64 = CHECKPOINTS_PAGE as u64;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let far = |head: &Head| now.as_secs().saturating_sub(head.time) / self.epoch_seconds.max(1) > NEAR;
        let mut moved = 0;
        loop {
            let start = self.epoch();
            if !far(&self.head()) {
                return moved;
            }
            // Who is there: some addresses from long ago no longer answer,
            // and waiting for each in turn would take a while.
            let asked = self.endpoints();
            let mut ahead: Vec<usize> = self
                .info()
                .iter()
                .enumerate()
                .filter(|(_, info)| info.as_ref().is_ok_and(|info| info.network == self.network() && info.epoch > start))
                .map(|(index, _)| index)
                .collect();
            // Not everyone the same one first.
            if !ahead.is_empty() {
                let turn = now.subsec_micros() as usize % ahead.len();
                ahead.rotate_left(turn);
            }
            while let Some(index) = ahead.last().copied() {
                let head = self.head();
                // The list changed: look again who is there.
                if !far(&head) || self.endpoints() != asked {
                    break;
                }
                let request = Request::Checkpoints { from: head.epoch, max: PAGE as u32 };
                let reached = match self.call(index, &request) {
                    Ok(Response::Checkpoints(checkpoints)) => self.advanced(&head, &checkpoints),
                    _ => head.clone(),
                };
                // Less than was asked for: it has no more, or holds back.
                if reached.epoch < head.epoch + PAGE {
                    ahead.pop();
                }
                if reached.epoch > head.epoch {
                    moved += reached.epoch - head.epoch;
                    self.move_to(reached);
                }
            }
            if self.epoch() == start || ahead.is_empty() {
                return moved;
            }
        }
    }

    pub(crate) fn network(&self) -> Hash32 {
        self.head.read().unwrap().network
    }

    /// The account as the latest checkpoint left it, with proof. In the
    /// first epoch that is what the genesis file says.
    pub fn proven(&self, id: &AccountId) -> Option<Account> {
        self.proven_by(|request| self.ask_proof(request, id), id)
    }

    /// `proven`, asking only the validators this client has a connection
    /// open to. For a miner that shows its balance at every checkpoint: all
    /// miners do so at the same moment, and would have a connection to every
    /// validator then. `None` also when none of these shows it.
    pub fn proven_nearby(&self, id: &AccountId) -> Option<Account> {
        let open: Vec<String> = self.wire.all().keys().cloned().collect();
        self.proven_by(|request| self.ask(&open, request), id)
    }

    fn proven_by(&self, ask: impl Fn(&Request) -> Vec<io::Result<Response>>, id: &AccountId) -> Option<Account> {
        let head = self.head();
        let Some(root) = head.state else { return self.genesis_state.account(id).cloned() };
        Self::proof_in(ask(&Request::Proof(*id)), root, id)
    }

    /// The account as `answers` prove it was under the state `root`.
    fn proof_in(answers: Vec<io::Result<Response>>, root: Hash32, id: &AccountId) -> Option<Account> {
        answers.into_iter().find_map(|answer| match answer {
            Ok(Response::Proof { account: Some((account, path)), .. })
                if account_root(id, &account, &path) == Some(root) =>
            {
                Some(account)
            }
            _ => None,
        })
    }

    /// What `id` has staked behind validators, and the terms its own
    /// validator offers, as the latest checkpoint left them, with proof.
    /// `None` when it has nothing of the kind, or no validator showed it:
    /// a record can be left out but not made up. Call `follow` first.
    pub fn proven_delegations(&self, id: &AccountId) -> Option<Delegations> {
        let root = self.head().state?;
        self.ask_proof(&Request::Delegations(*id), id).into_iter().find_map(|answer| match answer {
            Ok(Response::Delegations { record: Some((record, path)), .. })
                if delegations_root(id, &record, &path) == Some(root) =>
            {
                Some(record)
            }
            _ => None,
        })
    }

    /// Whether the operator has set a commission; `None` while that isn't
    /// settled (see `settled_delegations`).
    pub fn commission_set(&self, operator: &AccountId) -> Option<bool> {
        self.settled_delegations(operator).map(|record| record.is_some_and(|record| record.commission.is_some()))
    }

    /// `proven_delegations`, telling "nothing of the kind" from "not known".
    /// A proven record settles the question. Absence has no Merkle proof,
    /// so it takes the current committee's quorum: `Some(None)`. The outer
    /// `None` when neither is at hand.
    pub fn settled_delegations(&self, id: &AccountId) -> Option<Option<Delegations>> {
        let head = self.head();
        let committee = self.origin.with(head.epoch, head.members(head.epoch)?.clone());
        let mut absent = 0;
        for (index, answer) in self.ask_proof(&Request::Delegations(*id), id).into_iter().enumerate() {
            match answer {
                Ok(Response::Delegations { record: Some((record, path)), .. })
                    if head.state.is_some() && delegations_root(id, &record, &path) == head.state =>
                {
                    return Some(Some(record));
                }
                Ok(Response::Delegations { epoch, record: None }) if epoch == head.epoch => {
                    absent += committee.members().get(index).map_or(0, |member| member.stake);
                }
                _ => {}
            }
        }
        committee.has_quorum(absent).then_some(None)
    }

    /// The orders of the hour under way, final already: this epoch's
    /// certificates as one validator logged them, each checked against the
    /// committee. The lists of validators and stakes are of the last
    /// checkpoint; these say what changed since. `None` when no validator
    /// answers for this epoch.
    pub fn epoch_orders(&self) -> Option<Vec<Order>> {
        const PAGE: u32 = 512;
        let epoch = self.epoch();
        let committee = self.committee();
        (0..self.validators()).find_map(|index| {
            let mut orders = Vec::new();
            let mut from = 0u64;
            loop {
                let request = Request::Sync { epoch, certs: from, messages: u64::MAX, max: PAGE };
                let Ok(Response::Sync { epoch: theirs, certs, certs_total, .. }) = self.call(index, &request) else {
                    return None;
                };
                if theirs != epoch {
                    return None;
                }
                let read = certs.len() as u64;
                orders.extend(
                    certs.into_iter().filter(|c| committee.verify_certificate(c).is_ok()).map(|c| c.order),
                );
                from += read;
                if read == 0 || from >= certs_total {
                    return Some(orders);
                }
            }
        })
    }

    /// A commission `operator` set since the last checkpoint, which the
    /// network applies at once but which proofs, being of the checkpoint,
    /// show only after the next one. Read back from the certificates the
    /// validators keep for the hour under way: the latest such order, if any.
    pub fn fresh_commission(&self, operator: &AccountId) -> Option<u32> {
        /// The most orders of the hour read back, to keep a look quick.
        const MOST: u64 = 16;
        let from = self.proven(operator).map_or(0, |account| account.seq);
        let mut rate = None;
        for seq in from..from.saturating_add(MOST) {
            let Some(certificate) = self.certificate(operator, seq) else { break };
            if let Kind::Commission { rate: set } = certificate.order.kind {
                rate = Some(set);
            }
        }
        rate
    }

    /// The validators people can stake behind, with what stands behind each
    /// and the commission it takes, as the validators report them. `None`
    /// when no validator answers, which those on a release from before
    /// staking behind validators do not.
    pub fn operators(&self) -> Option<Operators> {
        let committee = self.committee();
        type Said = (u64, u64, Vec<Operator>);
        let mut groups: Vec<(Said, u64)> = Vec::new();
        for (index, answer) in self.ask_all(&Request::Operators).into_iter().enumerate() {
            let Ok(Response::Operators { epoch, from, operators }) = answer else { continue };
            let stake = committee.members().get(index).map_or(0, |member| member.stake);
            let said = (epoch, from, operators);
            match groups.iter_mut().find(|(other, _)| *other == said) {
                Some((_, total)) => *total += stake,
                None => groups.push((said, stake)),
            }
        }
        // The answer with the most stake behind it; of equals, the latest.
        groups.sort_by(|(one, a), (other, b)| b.cmp(a).then(other.0.cmp(&one.0)));
        let ((epoch, from, operators), stake) = groups.into_iter().next()?;
        Some(Operators { epoch, from, operators, agreed: committee.has_quorum(stake) })
    }

    /// How many more coins behind each of `operators` would still earn in
    /// full, in their order (see `attendance::room`). Less than people stake
    /// at a time is no room. The list is the whole one, as `operators` gives
    /// it: what one has room for depends on the others.
    pub fn rooms(&self, operators: &[Operator]) -> Vec<u64> {
        let committee = self.committee();
        operators
            .iter()
            .map(|operator| {
                let room = if committee.resilient() {
                    orien_ledger::attendance::room(operator, operators, committee.members(), committee.seats())
                } else {
                    operator.room()
                };
                if room < LEAST_ROOM { 0 } else { room }
            })
            .collect()
    }

    /// What the operator `account` can still add to its own stake: how much
    /// of it makes room for others, and how much earns in full, as
    /// `attendance::own_room` reckons it. `operators` is the whole list.
    /// `None` when `account` is not one of them.
    pub fn own_room(&self, account: &AccountId, operators: &[Operator]) -> Option<(u64, u64)> {
        let operator = operators.iter().find(|operator| operator.account == *account)?;
        let committee = self.committee();
        // Without the cap on a validator's vote, every coin does both.
        Some(if committee.resilient() {
            orien_ledger::attendance::own_room(operator, operators, committee.members(), committee.seats())
        } else {
            (u64::MAX, u64::MAX)
        })
    }

    /// The validator `account`'s stake names now, this hour's orders counted.
    /// `None` inside `Ok` when it names none.
    fn named_validator(&self, account: &AccountId) -> Result<Option<Validator>, NotReady> {
        /// The most orders of the hour read back, to keep a look quick.
        const MOST: u64 = 16;
        let proven = self.proven(account);
        let from = proven.as_ref().map_or(0, |account| account.seq);
        let known = proven.is_some();
        let mut named = proven.and_then(|account| account.validator);
        for seq in from..from.saturating_add(MOST) {
            let Some(certificate) = self.certificate(account, seq) else { break };
            if let Kind::Stake { validator, .. } = certificate.order.kind {
                named = Some(validator);
            }
        }
        // Between two checkpoints validators show no proofs for a moment.
        if named.is_none() && !known { Err(NotReady::Unread) } else { Ok(named) }
    }

    /// The validator behind `account`'s stake, and what an order that adds
    /// to that stake needs. The validator itself is asked for the proof, at
    /// the address the stake names, and its answer checked: the order leaves
    /// everything but the amount as it is.
    pub fn stake_again(&self, account: &AccountId) -> Backing {
        let mut backing = Backing { release: None, updates_itself: None, kind: Err(NotReady::Away) };
        self.follow();
        let named = match self.named_validator(account).and_then(|named| named.ok_or(NotReady::NoValidator)) {
            Ok(named) => named,
            Err(reason) => {
                backing.kind = Err(reason);
                return backing;
            }
        };
        let ask = |request: &Request| rpc(&named.address, request, self.timeout);
        let (proof, release, updates) = std::thread::scope(|scope| {
            let release = scope.spawn(|| ask(&Request::Release));
            let updates = scope.spawn(|| ask(&Request::UpdatesItself));
            (ask(&Request::StakeProof(*account)), release.join().ok(), updates.join().ok())
        });
        if let Some(Ok(Response::Release(release))) = release {
            backing.release = Some(release);
        }
        if let Some(Ok(Response::UpdatesItself(updates))) = updates {
            backing.updates_itself = Some(updates);
        }
        backing.kind = match proof {
            Err(_) => Err(NotReady::Away),
            Ok(Response::StakeProof(Some((validator, proof)))) if validator == named => {
                let kind = Kind::Stake { validator, proof };
                if kind.stake_proof_holds(&self.network(), account) { Ok(kind) } else { Err(NotReady::Refused) }
            }
            // It signs with a key tree the last checkpoint does not know yet,
            // or no longer does.
            Ok(Response::Unavailable(_)) => Err(NotReady::ChangingKeys),
            Ok(Response::StakeProof(_)) => Err(NotReady::Refused),
            // What a release from before this request answers.
            Ok(Response::Invalid(_)) => Err(NotReady::OldRelease),
            Ok(_) => Err(NotReady::Refused),
        };
        backing
    }

    /// The coins `account` has locked for sale, as validators holding more
    /// than two thirds of the stake agree they are now. An error when they
    /// don't agree yet, as in the moment a sale is changing, or too few
    /// answer: those on a release from before sales do not.
    pub fn sales(&self, account: &AccountId) -> Result<Selling, &'static str> {
        self.follow();
        let committee = self.committee();
        type Said = (u64, u64, Vec<(u64, Sale, u64)>);
        let mut groups: Vec<(Said, u64)> = Vec::new();
        for (index, answer) in self.ask_all(&Request::Sales(*account)).into_iter().enumerate() {
            let Ok(Response::Sales { epoch, from, sales }) = answer else { continue };
            let stake = committee.members().get(index).map_or(0, |member| member.stake);
            let said = (epoch, from, sales);
            match groups.iter_mut().find(|(other, _)| *other == said) {
                Some((_, total)) => *total += stake,
                None => groups.push((said, stake)),
            }
        }
        let agreed = groups.into_iter().find(|(_, stake)| committee.has_quorum(*stake));
        let ((epoch, from, sales), _) = agreed.ok_or("validators do not agree yet on what is for sale")?;
        Ok(Selling { epoch, from, sales })
    }

    /// Why validators would refuse an order to stake behind a validator,
    /// to release coins from behind one, or to set a commission, as far as
    /// the last checkpoint shows. A wallet asks before it signs: an order's
    /// one-time key cannot sign another in its place, so an order that is
    /// refused holds the account up. `Ok` carries a caution worth showing
    /// the owner, when there is one.
    pub fn before_delegating(
        &self,
        from: &AccountId,
        kind: &Kind,
        to: &AccountId,
        amount: u64,
    ) -> Result<Option<Caution>, String> {
        use orien_ledger::delegation::{MAX_BACKED, MAX_COMMISSION, MAX_WAITING};
        self.follow();
        let listed = self.operators();
        // What two thirds of the vote say; failing that, what this release
        // knows of the network.
        let opens = listed.as_ref().filter(|listed| listed.agreed).map_or(self.origin.delegation_from(), |l| l.from);
        let epoch = self.epoch();
        if epoch < opens {
            return Err(match opens {
                u64::MAX => "this network does not take orders to stake behind validators yet".into(),
                from => format!(
                    "the network takes orders to stake behind validators from epoch {from}; this is epoch {epoch}"
                ),
            });
        }
        let record = self.proven_delegations(from).unwrap_or_default();
        let coins = |amount: u64| orien_ledger::coins(amount as i128);
        match kind {
            Kind::Delegate => {
                if to == from {
                    return Err("an account stakes behind its own validator with a stake order".into());
                }
                let operators = listed.map(|listed| listed.operators).unwrap_or_default();
                let Some(place) = operators.iter().position(|operator| operator.account == *to) else {
                    return Err("that account ran no validator at the last checkpoint".into());
                };
                if record.behind(to) == 0 && record.behind.len() >= MAX_BACKED {
                    return Err(format!("an account can have coins behind at most {MAX_BACKED} validators at a time"));
                }
                if !self.committee().members().iter().any(|member| member.account == Some(*to)) {
                    return Ok(Some(Caution::NotChosen));
                }
                let room = self.rooms(&operators)[place];
                if room < amount {
                    return Ok(Some(Caution::Crowded { room }));
                }
            }
            Kind::Undelegate => {
                let behind = record.behind(to);
                if behind < amount {
                    return Err(format!(
                        "the last checkpoint shows {} behind that validator. Coins staked since then can \
                         be released after the next one.",
                        coins(behind)
                    ));
                }
                if record.waiting() >= MAX_WAITING && !record.leaving.iter().any(|(operator, _)| operator == to) {
                    return Err(format!("an account can have at most {MAX_WAITING} amounts on their way back at a time"));
                }
            }
            Kind::Commission { rate } => {
                if *rate > MAX_COMMISSION {
                    return Err(format!("a commission is at most {}%", MAX_COMMISSION / 10_000));
                }
                if !self.proven(from).is_some_and(|account| account.validator.is_some()) {
                    return Err("this account had no validator of its own at the last checkpoint".into());
                }
            }
            _ => {}
        }
        Ok(None)
    }

    /// The current epoch as far as this client has followed the network,
    /// with the seed and work target of that epoch, taken from checked
    /// checkpoints rather than anyone's word. Call `follow` first.
    pub fn followed_work(&self) -> (u64, Hash32, u64) {
        let head = self.head.read().unwrap();
        (head.epoch, head.previous, head.target)
    }

    /// The current epoch, its seed and its work target, as most of the
    /// validators that answer give them. Nothing checks these: a miner
    /// should use `followed_work`.
    pub fn work(&self) -> Option<(u64, Hash32, u64)> {
        let mut answers: Vec<(u64, Hash32, u64)> = self
            .ask_all(&Request::Work)
            .into_iter()
            .filter_map(|answer| match answer {
                Ok(Response::Work { epoch, seed, target }) => Some((epoch, seed, target)),
                _ => None,
            })
            .collect();
        answers.sort();
        // The answer given most often; validators in the same epoch agree.
        let mut best: Option<((u64, Hash32, u64), usize)> = None;
        for answer in &answers {
            let count = answers.iter().filter(|other| *other == answer).count();
            if best.is_none_or(|(_, most)| count > most) {
                best = Some((*answer, count));
            }
        }
        best.map(|(answer, _)| answer)
    }

    /// A locked payment, as validators holding more than two thirds of the
    /// stake agree on it now. `agreed` is false when no such majority gives
    /// one answer: then nothing should be concluded. A secret is kept only
    /// if it opens `hash` (any secret, when `hash` is all zeros).
    pub fn locked(&self, from: &AccountId, seq: u64, hash: &[u8; 32]) -> Locked {
        let committee = self.committee();
        let answers = self.ask_all(&Request::Locked { from: *from, seq });
        type Said = (Option<Escrow>, Option<[u8; 32]>);
        let mut groups: Vec<(Said, u64)> = Vec::new();
        let (mut epoch, mut answered) = (0, 0);
        for (index, answer) in answers.into_iter().enumerate() {
            let Ok(Response::Locked { epoch: at, escrow, secret }) = answer else { continue };
            answered += 1;
            epoch = epoch.max(at);
            let secret = secret.filter(|secret| *hash == [0; 32] || lock_hash(secret) == *hash);
            let stake = committee.members().get(index).map_or(0, |member| member.stake);
            match groups.iter_mut().find(|(said, _)| *said == (escrow.clone(), secret)) {
                Some((_, total)) => *total += stake,
                None => groups.push(((escrow, secret), stake)),
            }
        }
        let agreed = groups.into_iter().find(|(_, stake)| committee.has_quorum(*stake));
        Locked {
            epoch,
            agreed: agreed.is_some(),
            waiting: agreed.as_ref().and_then(|((escrow, _), _)| escrow.clone()),
            secret: agreed.and_then(|((_, secret), _)| secret),
            answered,
        }
    }

    /// A locked payment, proven: by the latest checkpoint's state, checked
    /// against the checkpoint this client followed, or, for one made in the
    /// current epoch, by its certificate confirmed final by validators
    /// holding more than two thirds of the stake. `None` when nothing could
    /// be proven, which means only that: ask again later.
    pub fn proven_lock(&self, from: &AccountId, seq: u64) -> Option<ProvenLock> {
        self.proven_lock_in(from, seq, false)
    }

    /// As `proven_lock`, but also answers when a proof of the state at the
    /// head epoch was read (`checked`) and showed neither the lock nor its
    /// secret, and its certificate can't be had: as for a lock refunded,
    /// or one whose secret was let go long ago. Then `made` and `secret`
    /// are both `None`.
    pub fn proven_lock_checked(&self, from: &AccountId, seq: u64) -> Option<ProvenLock> {
        self.proven_lock_in(from, seq, true)
    }

    fn proven_lock_in(&self, from: &AccountId, seq: u64, keep_checked: bool) -> Option<ProvenLock> {
        self.follow();
        let head = self.head();
        let mut proven = ProvenLock { epoch: head.epoch, made: None, secret: None, checked: false };
        if let Some(root) = head.state {
            for answer in self.ask_all(&Request::Locks) {
                let Ok(Response::Locks { epoch, proof }) = answer else { continue };
                if epoch != head.epoch {
                    continue;
                }
                // What a proof shows is so; a validator can only leave
                // things out. So every answer's findings count.
                let Some((escrows, revealed)) = proof.open(&root) else { continue };
                // A proof that leaves the revealed list out proves no
                // secret absent: only one carrying it does.
                if proof.revealed.is_some() {
                    proven.checked = true;
                }
                if let Some(escrow) = escrows.get(&(*from, seq)) {
                    proven.made = Some(escrow.clone());
                }
                if let Some((secret, _)) = revealed.get(&(*from, seq)) {
                    proven.secret = Some(*secret);
                    proven.checked = true;
                }
            }
            if proven.made.is_some() || proven.secret.is_some() {
                return Some(proven);
            }
        }
        let kept = (keep_checked && proven.checked).then(|| proven.clone());
        let Some(certificate) = self.certificate(from, seq) else { return kept };
        // A part of a sale is a locked payment like any other.
        let (Kind::Lock { hash, until } | Kind::Part { hash, until, .. }) = certificate.order.kind else { return None };
        let escrow = Escrow { to: certificate.order.to, amount: certificate.order.amount, hash, until };
        // Final: confirmed afresh, or, for a lock that is no longer the
        // account's newest payment (validators confirm only the newest),
        // certified and recorded by a quorum.
        if self.finish(certificate.clone(), 0).is_err() && !self.recorded(&certificate) {
            return kept;
        }
        proven.made = Some(escrow);
        Some(proven)
    }

    /// Whether validators holding a quorum of the stake have recorded
    /// `certificate`, itself a quorum's signed votes for the order (checked
    /// by `certificate`). They confirm afresh only an account's newest
    /// payment; an older one they answer as already applied.
    fn recorded(&self, certificate: &Certificate) -> bool {
        let committee = self.committee();
        if committee.verify_certificate(certificate).is_err() {
            return false;
        }
        let digest = certificate.order.digest(committee.network());
        let stake: u64 = self
            .ask_all(&Request::Confirm(certificate.clone()))
            .into_iter()
            .enumerate()
            .filter(|(_, answer)| match answer {
                Ok(Response::Applied { .. }) => true,
                Ok(Response::Confirmed(confirmation)) => committee.verify_confirmation(&digest, confirmation).is_ok(),
                _ => false,
            })
            .map(|(seat, _)| committee.stake_of(seat as u16))
            .sum();
        committee.has_quorum(stake)
    }

    /// What came into `account` from epoch `from` on: payments, claimed
    /// and refunded locked payments, fee shares, mining rewards and
    /// unstaked coins, one entry each, about `max` at a time in whole
    /// epochs (`next` says where to go on). Every validator that answers is
    /// asked, and the fullest answer wins: the one that knows the most
    /// epochs, then has the most entries.
    ///
    /// History is each validator's own record, for showing only: balances
    /// come from `account` and `proven`, which validators prove. `None` when
    /// no validator keeps history yet.
    pub fn history(&self, account: &AccountId, from: u64, max: u32) -> Option<HistoryPage> {
        self.history_of(Request::History { account: *account, from, max }, from)
    }

    /// `history`, with what the account sent too, from validators that
    /// record it (release 1.7.0 on). `None` when none does.
    pub fn activity(&self, account: &AccountId, from: u64, max: u32) -> Option<HistoryPage> {
        self.history_of(Request::Activity { account: *account, from, max }, from)
    }

    fn history_of(&self, request: Request, from: u64) -> Option<HistoryPage> {
        // The fullest answer counts. A brisk client goes on once a quorum has
        // answered and one of them has a record of every epoch asked about: a
        // validator that joined later knows nothing of the time before.
        let answers = if self.wire.brisk {
            let (epoch, mut full, mut quorum, mut heard) = (self.epoch(), false, self.counting(), false);
            self.ask_one_until(
                &request,
                |index, answer| {
                    full |= matches!(answer, Response::History(page) if page.epoch >= epoch && page.since <= from && page.unknown.is_empty());
                    heard |= quorum(index);
                    full && heard
                },
                Duration::from_millis(100),
            )
        } else {
            self.ask_all(&request)
        };
        answers
            .into_iter()
            .filter_map(|answer| match answer {
                Ok(Response::History(page)) => Some(page),
                _ => None,
            })
            .max_by_key(|page| {
                // Epochs before a validator kept history are unknown to it.
                let until = page.next.unwrap_or(page.epoch);
                let before = page.since.min(until).saturating_sub(from);
                let unknown = before + page.unknown.len() as u64;
                (std::cmp::Reverse(unknown), page.entries.len(), page.epoch)
            })
    }

    /// The secret most answering validators report for a locked payment,
    /// unchecked: for showing only. Use `locked`, which checks it against the
    /// lock, for anything that relies on it.
    pub fn reported_secret(&self, from: &AccountId, seq: u64) -> Option<[u8; 32]> {
        let secrets: Vec<[u8; 32]> = self
            .ask_all(&Request::Locked { from: *from, seq })
            .into_iter()
            .filter_map(|answer| match answer {
                Ok(Response::Locked { secret, .. }) => secret,
                _ => None,
            })
            .collect();
        secrets.iter().max_by_key(|secret| secrets.iter().filter(|other| other == secret).count()).copied()
    }

    /// Hands a work share to every validator. Returns how many took it. A
    /// miner hands its own to a few only (see `few`).
    pub fn submit_share(&self, share: Share) -> usize {
        let answers = self.ask_all(&Request::SubmitShare(share));
        answers.into_iter().filter(|answer| matches!(answer, Ok(Response::Share { .. }))).count()
    }

    pub fn validators(&self) -> usize {
        self.endpoints.read().unwrap().len()
    }

    /// Where the validators of the current epoch are reached, in their
    /// order in the list.
    pub fn endpoints(&self) -> Vec<String> {
        self.endpoints.read().unwrap().clone()
    }

    /// Sends a request to validator `index`.
    ///
    /// Every request is safe to repeat (a validator answers a repeated order
    /// with the same vote and applies a certificate once), so a request that
    /// fails on a reused connection is simply sent again on a fresh one.
    pub fn call(&self, index: usize, request: &Request) -> io::Result<Response> {
        let address = self.endpoints.read().unwrap().get(index).cloned();
        let Some(address) = address else { return Err(io::Error::other("the validator list changed")) };
        self.call_at(&address, request)
    }

    /// `call`, by the validator's address.
    fn call_at(&self, address: &str, request: &Request) -> io::Result<Response> {
        let mut answers = self.wire.ask(address, std::slice::from_ref(request))?;
        answers.pop().ok_or_else(|| io::Error::other("no answer"))
    }

    /// Closes the connections open to validators other than those at
    /// `addresses`.
    pub(crate) fn hang_up_on_others(&self, addresses: &[String]) {
        self.wire.all().retain(|address, _| addresses.contains(address));
    }

    /// Sends `requests` to every validator at once and hears the answers as
    /// they come, until `enough` says that the rest needn't be waited for.
    /// Those left out count as not answering; what was sent to them goes on in
    /// the background. For brisk clients.
    ///
    /// `enough` is given the answers so far, by validator, each time one more
    /// is there, and once more when the moment it named has come.
    fn ask_until(
        &self,
        requests: &[Request],
        mut enough: impl FnMut(&[Option<io::Result<Vec<Response>>>]) -> Wait,
    ) -> Vec<io::Result<Vec<Response>>> {
        let addresses = self.endpoints();
        let mut answers: Vec<Option<io::Result<Vec<Response>>>> = addresses.iter().map(|_| None).collect();
        let (sender, heard) = mpsc::channel();
        let requests: Arc<[Request]> = requests.into();
        let ask = |index: usize, address: String, sender: &mpsc::Sender<_>, anyway: bool| {
            let counted = match silent().get_mut(&address) {
                Some(out) if *out >= MAX_UNANSWERED && !anyway => return false,
                Some(out) => {
                    *out += 1;
                    true
                }
                None => false,
            };
            let (wire, requests, sender) = (self.wire.clone(), requests.clone(), sender.clone());
            thread::spawn(move || {
                let answer = wire.ask(&address, &requests);
                if let Ok(answers) = &answer {
                    note_views(&address, &requests, answers);
                }
                if counted && let Some(out) = silent().get_mut(&address) {
                    *out = out.saturating_sub(1);
                }
                let _ = sender.send((index, answer));
            });
            true
        };
        // A silent one is asked still, but not while many questions are out to
        // it, unless the others can't settle it.
        let mut unasked: Vec<(usize, String)> =
            addresses.into_iter().enumerate().filter(|(index, address)| !ask(*index, address.clone(), &sender, false)).collect();
        let mut sender = Some(sender);
        let mut wait = enough(&answers);
        loop {
            if answers.iter().filter(|answer| answer.is_none()).count() == unasked.len() && wait == Wait::All {
                for (index, address) in std::mem::take(&mut unasked) {
                    ask(index, address, sender.as_ref().expect("dropped only once all are asked"), true);
                }
            }
            if unasked.is_empty() {
                sender = None;
            }
            let next = match wait {
                Wait::All => heard.recv().ok(),
                Wait::Until(moment) => heard.recv_timeout(moment.saturating_duration_since(Instant::now())).ok(),
            };
            let over = next.is_none();
            if let Some((index, answer)) = next {
                answers[index] = Some(answer);
            }
            let next = enough(&answers);
            // Nothing more comes, or what was waited for is there.
            if over && (wait == Wait::All || next == wait || matches!(next, Wait::Until(moment) if moment <= Instant::now())) {
                break;
            }
            if answers.iter().all(Option::is_some) {
                break;
            }
            wait = next;
        }
        let none = || Err(io::Error::new(io::ErrorKind::TimedOut, "not waited for"));
        answers.into_iter().map(|answer| answer.unwrap_or_else(none)).collect()
    }

    /// `ask_until` for one request.
    fn ask_one_until(&self, request: &Request, mut enough: impl FnMut(usize, &Response) -> bool, more: Duration) -> Vec<io::Result<Response>> {
        let mut looked = vec![false; self.validators()];
        let mut until = None;
        let answers = self.ask_until(std::slice::from_ref(request), |answers| {
            for (index, answer) in answers.iter().enumerate() {
                let Some(answer) = answer else { continue };
                if looked.get(index).is_some_and(|looked| *looked) {
                    continue;
                }
                if let Some(looked) = looked.get_mut(index) {
                    *looked = true;
                }
                if let Ok(answer) = answer
                    && let Some(answer) = answer.first()
                    && enough(index, answer)
                {
                    until.get_or_insert_with(|| Instant::now() + more);
                }
            }
            until.map_or(Wait::All, Wait::Until)
        });
        answers.into_iter().map(|answer| answer?.pop().ok_or_else(|| io::Error::other("no answer"))).collect()
    }

    /// Whether the stake of the validators counted so far is a quorum, one
    /// validator at a time.
    fn counting(&self) -> impl FnMut(usize) -> bool + use<> {
        let committee = self.committee();
        let mut stake = 0u64;
        move |index| {
            stake += committee.stake_of(index as u16);
            committee.has_quorum(stake)
        }
    }

    /// `ask_all`, by a brisk client only until a quorum has answered, and for
    /// `more` after.
    fn ask_quorum(&self, request: &Request, more: Duration) -> Vec<io::Result<Response>> {
        if !self.wire.brisk {
            return self.ask_all(request);
        }
        let mut quorum = self.counting();
        self.ask_one_until(request, |index, _| quorum(index), more)
    }

    /// `ask_all` for a record of `id` that proves itself: a brisk client goes
    /// on with the first that does, or once a quorum says there is none.
    fn ask_proof(&self, request: &Request, id: &AccountId) -> Vec<io::Result<Response>> {
        if !self.wire.brisk {
            return self.ask_all(request);
        }
        let mut proves = self.proving(id);
        self.ask_one_until(request, |index, answer| proves(index, answer), Duration::ZERO)
    }

    /// Whether an answer settles what the latest checkpoint says of `id`: by
    /// proving it, or as the last one needed for a quorum that has nothing.
    fn proving(&self, id: &AccountId) -> impl FnMut(usize, &Response) -> bool + use<> {
        let id = *id;
        let (root, epoch) = {
            let head = self.head.read().unwrap();
            (head.state, head.epoch)
        };
        let mut without = self.counting();
        move |index, answer| match answer {
            Response::Proof { account: Some((account, path)), .. } => root.is_some() && account_root(&id, account, path) == root,
            Response::Delegations { record: Some((record, path)), .. } => root.is_some() && delegations_root(&id, record, path) == root,
            Response::Proof { epoch: at, account: None } | Response::Delegations { epoch: at, record: None } => {
                *at == epoch && without(index)
            }
            _ => false,
        }
    }

    /// Sends the same request to every validator at once, and waits for all of
    /// them, except those that didn't answer lately (`SILENT`): once the others
    /// answered with more than two thirds of the stake, these soon count as
    /// not answering, as they would when the time limit is up.
    fn ask_all(&self, request: &Request) -> Vec<io::Result<Response>> {
        let addresses = self.endpoints();
        let (aside, asked): (Vec<usize>, Vec<usize>) = {
            let silent = silent();
            (0..addresses.len()).partition(|index| silent.contains_key(&addresses[*index]))
        };
        if aside.is_empty() {
            return self.ask(&addresses, request);
        }
        let started = Instant::now();
        let deadline = started + self.timeout;
        let (sender, late) = mpsc::channel();
        let unasked: Vec<usize> = aside
            .into_iter()
            .filter(|index| !ask_aside(addresses[*index].clone(), request.clone(), self.timeout, *index, sender.clone()))
            .collect();
        drop(sender);
        let mut answers: Vec<io::Result<Response>> =
            addresses.iter().map(|_| Err(io::Error::new(io::ErrorKind::TimedOut, "this validator hasn't been answering"))).collect();
        let wait_for = |answers: &mut Vec<io::Result<Response>>, those: Vec<usize>| {
            let there: Vec<String> = those.iter().map(|index| addresses[*index].clone()).collect();
            for (index, answer) in those.into_iter().zip(self.ask(&there, request)) {
                answers[index] = answer;
            }
        };
        wait_for(&mut answers, asked);
        let committee = self.committee();
        let enough = |answers: &[io::Result<Response>]| {
            let answered = answers.iter().enumerate().filter(|(_, answer)| answer.is_ok());
            committee.has_quorum(answered.map(|(index, _)| committee.stake_of(index as u16)).sum())
        };
        // Without a quorum every answer counts: these are waited for too.
        if !unasked.is_empty() && !enough(&answers) {
            wait_for(&mut answers, unasked);
        }
        let mut until = deadline;
        loop {
            // With one, they get as long again as the others took, up to half
            // a second: one that is back is heard here, as after this
            // computer's own connection was gone.
            if until == deadline && enough(&answers) {
                until = deadline.min(Instant::now() + started.elapsed().min(Duration::from_millis(500)));
            }
            let Ok((index, answer)) = late.recv_timeout(until.saturating_duration_since(Instant::now())) else { return answers };
            answers[index] = answer;
        }
    }

    /// Sends the same request to the validators at `addresses` at once.
    pub(crate) fn ask(&self, addresses: &[String], request: &Request) -> Vec<io::Result<Response>> {
        thread::scope(|scope| {
            let workers: Vec<_> =
                addresses.iter().map(|address| scope.spawn(move || self.call_at(address, request))).collect();
            workers
                .into_iter()
                .map(|worker| worker.join().unwrap_or_else(|_| Err(io::Error::other("request failed"))))
                .collect()
        })
    }

    pub fn info(&self) -> Vec<io::Result<NodeInfo>> {
        self.ask_all(&Request::Info)
            .into_iter()
            .map(|response| match response? {
                Response::Info(info) => Ok(info),
                other => Err(io::Error::other(format!("unexpected answer: {other:?}"))),
            })
            .collect()
    }

    /// Each validator's fingerprint of all accounts, or `None` where it
    /// could not be had. Validators that have applied the same payments
    /// report the same value.
    pub fn roots(&self) -> Vec<Option<Hash32>> {
        self.ask_all(&Request::Root)
            .into_iter()
            .map(|response| match response {
                Ok(Response::Root(root)) => Some(root),
                _ => None,
            })
            .collect()
    }

    /// Each validator's view of an account, or `None` if it did not answer.
    fn views(&self, id: &AccountId) -> Vec<Option<AccountView>> {
        if self.wire.brisk {
            return self.look(id, false).2;
        }
        Self::views_in(self.ask_all(&Request::Account(*id)))
    }

    fn views_in(answers: Vec<io::Result<Response>>) -> Vec<Option<AccountView>> {
        answers
            .into_iter()
            .map(|response| match response {
                Ok(Response::Account(Some(view))) => Some(view),
                // An account a validator has never seen is an empty one.
                Ok(Response::Account(None)) => {
                    Some(AccountView {
                        balance: 0,
                        seq: 0,
                        signer: Signer::First,
                        spare: Hash32::default(),
                        lock: None,
                    })
                }
                _ => None,
            })
            .collect()
    }

    /// For brisk clients: what the validators say of an account, asked in one
    /// trip, with the checkpoints after this client's and the account's proof
    /// under this client's when `all`.
    ///
    /// Goes on without the slowest only when it knows what they'd say. A
    /// wallet must hear of a payment that another copy of it signed under the
    /// same number, as signing a second one would give its key away. A quorum
    /// knows of any payment that could still become final; of one that only a
    /// few voted for, only those few know. So one that hasn't answered is left
    /// out only if, within the last minute, it said that it had voted for none
    /// under the number the account is at now, or if it is a silent one
    /// (`SILENT`), which isn't waited for either way.
    fn look(&self, id: &AccountId, all: bool) -> (Vec<io::Result<Response>>, Vec<io::Result<Response>>, Vec<Option<AccountView>>) {
        /// For those that are about to answer.
        const MORE: Duration = Duration::from_millis(100);
        let addresses = self.endpoints();
        let committee = self.committee();
        let mut requests = vec![Request::Account(*id)];
        if all {
            requests.push(Request::Proof(*id));
            requests.push(Request::Checkpoints { from: self.epoch(), max: CHECKPOINTS_PAGE });
        }
        let mut proves = self.proving(id);
        let mut looked = vec![false; addresses.len()];
        let (mut proven, mut until) = (!all || self.head.read().unwrap().state.is_none(), None);
        let answers = self.ask_until(&requests, |answers| {
            // Those at the furthest payment number: whether they are a quorum
            // and agree on the balance. If not, the others may yet settle it.
            let (mut stake, mut seq, mut balance, mut agree) = (0, 0, None, true);
            for (index, answer) in answers.iter().enumerate() {
                let Some(Ok(answer)) = answer else { continue };
                let Some(Response::Account(view)) = answer.first() else { continue };
                let (at, holds) = view.as_ref().map_or((0, 0), |view| (view.seq, view.balance));
                if at > seq {
                    (stake, seq, balance, agree) = (0, at, None, true);
                }
                if at == seq {
                    stake += committee.stake_of(index as u16);
                    agree &= *balance.get_or_insert(holds) == holds;
                }
                if !proven && !std::mem::replace(&mut looked[index], true) {
                    proven = answer.get(1).is_some_and(|answer| proves(index, answer));
                }
            }
            if !proven || !agree || !committee.has_quorum(stake) {
                return Wait::All;
            }
            let (silent, views) = (silent(), views_heard());
            let known = answers.iter().zip(&addresses).all(|(answer, address)| {
                answer.is_some()
                    || silent.contains_key(address)
                    || views.get(&(*id, address.clone())).is_some_and(|(at, voted, when)| *at == seq && !voted && when.elapsed() < LATELY)
            });
            match known {
                true => Wait::Until(*until.get_or_insert_with(|| Instant::now() + MORE)),
                false => Wait::All,
            }
        });
        let (mut views, mut proofs, mut news) = (Vec::new(), Vec::new(), Vec::new());
        for answer in answers {
            let mut answer = answer.map(|answers| answers.into_iter());
            let mut next = || match &mut answer {
                Ok(answers) => answers.next().ok_or_else(|| io::Error::other("no answer")),
                Err(error) => Err(io::Error::new(error.kind(), error.to_string())),
            };
            views.push(next());
            proofs.push(next());
            news.push(next());
        }
        (news, proofs, Self::views_in(views))
    }

    /// `follow`, `proven` and `views` for a brisk client, in one trip when no
    /// checkpoint came in between.
    fn follow_and_look(&self, id: &AccountId) -> (Option<Account>, Vec<Option<AccountView>>) {
        self.follow_one();
        for _ in 0..3 {
            let before = self.head();
            let (news, proofs, views) = self.look(id, true);
            // Nobody there: `follow` knows where else to look.
            if news.iter().all(|answer| answer.is_err()) {
                break;
            }
            let best = self.furthest(&before, news);
            if best.epoch == before.epoch && self.epoch() == before.epoch {
                let proven = match before.state {
                    Some(root) => Self::proof_in(proofs, root, id),
                    None => self.genesis_state.account(id).cloned(),
                };
                return (proven, views);
            }
            // A checkpoint came: what was proven is of the one before it.
            self.move_to(best);
        }
        self.follow();
        (self.proven(id), self.views(id))
    }

    /// `account` for several, a few at a time.
    pub fn accounts(&self, of: &[(AccountId, u64)]) -> Vec<AccountStatus> {
        const AT_ONCE: usize = 4;
        let mut read = Vec::with_capacity(of.len());
        for some in of.chunks(AT_ONCE) {
            thread::scope(|scope| {
                let asked: Vec<_> = some.iter().map(|(id, seq)| scope.spawn(move || self.account(id, *seq))).collect();
                read.extend(asked.into_iter().map(|one| one.join().expect("reading an account doesn't panic")));
            });
        }
        read
    }

    /// How many validators are there, by what they said of `id` now or
    /// within the last minute: a brisk client doesn't wait to hear from each
    /// at every look.
    pub fn answering(&self, id: &AccountId, status: &AccountStatus) -> usize {
        let heard = views_heard();
        let lately = |address: &String| {
            self.wire.brisk && heard.get(&(*id, address.clone())).is_some_and(|(_, _, when)| when.elapsed() < LATELY)
        };
        status.views.iter().zip(&self.endpoints()).filter(|(view, address)| view.is_some() || lately(address)).count()
    }

    /// Reads an account from every validator. `known_seq` is the payment
    /// number the caller already knows the account has reached (0 if none).
    pub fn account(&self, id: &AccountId, known_seq: u64) -> AccountStatus {
        // What the latest checkpoint settled about the account.
        let (proven, mut views) = match self.wire.brisk {
            true => self.follow_and_look(id),
            false => {
                self.follow();
                (self.proven(id), Vec::new())
            }
        };
        let settled = proven.as_ref().map_or(0, |account| account.seq);
        let known_seq = known_seq.max(settled);
        if !self.wire.brisk {
            views = self.views(id);
        }

        // A validator claiming a higher payment number must back it with the
        // certificate of the payment before. Otherwise a lying validator
        // could trick a wallet into signing with a key meant for later.
        let mut seq = known_seq;
        let mut claims: Vec<(u64, usize)> = views
            .iter()
            .enumerate()
            .filter_map(|(index, view)| view.as_ref().map(|view| (view.seq, index)))
            .filter(|(claimed, _)| *claimed > known_seq)
            .collect();
        claims.sort_unstable_by_key(|claim| std::cmp::Reverse(*claim));
        for (claimed, index) in claims {
            if claimed <= seq {
                break;
            }
            if self.proves_seq(index, id, claimed) {
                seq = claimed;
            }
        }
        // Proving a number hands the certificate to every validator, which
        // brings lagging ones up to date. Look again, so that the balance
        // reported is the one they agree on now.
        if seq > known_seq {
            views = self.views(id);
        }

        let committee = self.committee();
        let mut current: Vec<(i128, u64)> = Vec::new();
        let mut locks: Vec<Hash32> = Vec::new();
        for (index, view) in views.iter().enumerate() {
            let Some(view) = view else { continue };
            if view.seq != seq {
                continue;
            }
            current.push((view.balance, committee.stake_of(index as u16)));
            if let Some(lock) = view.lock
                && !locks.contains(&lock)
            {
                locks.push(lock);
            }
        }
        current.sort_unstable_by_key(|entry| std::cmp::Reverse(entry.0));
        let mut stake = 0u64;
        let mut spendable = None;
        for (balance, weight) in current {
            stake += weight;
            if committee.has_quorum(stake) {
                spendable = Some(balance);
                break;
            }
        }
        // Only a checkpoint can change which kind of key an account must
        // use. If the account has not paid since, the checkpoint's word on
        // the key stands.
        let signer = match &proven {
            Some(account) if account.seq == seq => Some(account.signer.clone()),
            None if seq == 0 => Some(Signer::First),
            _ => None,
        };
        AccountStatus { views, seq, proven, signer, spendable, locks }
    }

    /// Whether validator `index` can back its claim that `id` has reached
    /// payment number `claimed`. A certificate for the payment before is not
    /// enough, since a certificate alone is not final. Validators holding
    /// more than two thirds of the stake must confirm it. They can, because
    /// it is the account's latest payment.
    fn proves_seq(&self, index: usize, id: &AccountId, claimed: u64) -> bool {
        let request = Request::GetCertificate { account: *id, seq: claimed - 1 };
        let Ok(Response::Certificate(Some(certificate))) = self.call(index, &request) else {
            return false;
        };
        certificate.order.from == *id
            && certificate.order.seq == claimed - 1
            && self.committee().verify_certificate(&certificate).is_ok()
            && self.finish(certificate, 0).is_ok()
    }

    /// A certificate from the current epoch for this payment number.
    ///
    /// Tries one validator first (the common hit), then all the others at
    /// once. A lookup is often a miss (a payment not made yet, the end of an
    /// account's orders), and one round trip per validator to learn that took
    /// many seconds. A single empty reply never ends the search.
    pub fn certificate(&self, id: &AccountId, seq: u64) -> Option<Certificate> {
        let request = Request::GetCertificate { account: *id, seq };
        let committee = self.committee();
        let verified = |answer| match answer {
            Ok(Response::Certificate(Some(certificate)))
                if certificate.order.from == *id
                    && certificate.order.seq == seq
                    && committee.verify_certificate(&certificate).is_ok() =>
            {
                Some(certificate)
            }
            _ => None,
        };
        // Those that didn't answer lately come last, and only when the others
        // hold no quorum: one by one, each would cost its whole time limit.
        let addresses = self.endpoints();
        let (aside, mut order): (Vec<usize>, Vec<usize>) = {
            let silent = silent();
            (0..self.validators()).partition(|index| addresses.get(*index).is_some_and(|address| silent.contains_key(address)))
        };
        if !committee.has_quorum(order.iter().map(|index| committee.stake_of(*index as u16)).sum()) {
            order.extend(aside);
        }
        let mut indices = order.into_iter();
        let first = verified(self.call(indices.next()?, &request));
        if first.is_some() {
            return first;
        }
        thread::scope(|scope| {
            let request = &request;
            let rest: Vec<_> = indices.map(|index| scope.spawn(move || self.call(index, request))).collect();
            rest.into_iter().find_map(|worker| verified(worker.join().ok()?))
        })
    }

    /// The signed orders behind the locks in `status`, most votes first.
    ///
    /// Validators keep every order they vote for until its payment is final
    /// and give it to anyone who asks. A payment that was signed but never
    /// finished can therefore be finished from anywhere: by another copy of
    /// the wallet that signed it, say.
    ///
    /// Each order returned is correctly signed with the key the validator
    /// holding it reports for the account. A wallet must still check the
    /// order against its own key before relying on it.
    pub fn unfinished(&self, id: &AccountId, status: &AccountStatus) -> Vec<Unfinished> {
        let mut found: Vec<Unfinished> = Vec::new();
        let committee = self.committee();
        // A validator that holds an unfinished payment under the account's
        // number has voted for it, and said so.
        if self.wire.brisk && status.locks.is_empty() {
            return found;
        }
        let answers = self.ask_all(&Request::Pending(*id));
        for (index, (view, answer)) in status.views.iter().zip(answers).enumerate() {
            let (Some(view), Ok(Response::Pending(Some(signed)))) = (view, answer) else { continue };
            let digest = signed.order.digest(committee.network());
            let genuine = signed.order.from == *id
                && signed.order.seq == status.seq
                && view.seq == status.seq
                && signed
                    .signature
                    .signed_by(&digest)
                    .is_some_and(|by| authorized(id, &view.signer, &view.spare, &signed.order, &by));
            if !genuine {
                continue;
            }
            let stake = committee.stake_of(index as u16);
            match found.iter_mut().find(|known| known.digest == digest) {
                Some(known) => known.stake += stake,
                None => found.push(Unfinished { signed, digest, stake }),
            }
        }
        found.sort_unstable_by_key(|payment| (std::cmp::Reverse(payment.stake), payment.digest.0));
        found
    }

    /// Whether `one` could still gather a quorum, given the votes already
    /// cast for the other unfinished payments under the same number.
    pub fn can_still_finish(&self, all: &[Unfinished], one: &Unfinished) -> bool {
        let elsewhere: u64 =
            all.iter().filter(|other| other.digest != one.digest).map(|other| other.stake).sum();
        let committee = self.committee();
        committee.has_quorum(committee.total_stake().saturating_sub(elsewhere))
    }

    /// Brings validator `behind` up to date on `account`'s payments numbered
    /// `from..to`, using certificates held by the other validators.
    fn catch_up(&self, behind: usize, account: &AccountId, from: u64, to: u64) -> bool {
        if to.saturating_sub(from) > 1024 {
            return false; // Far behind: leave it to validator-to-validator sync.
        }
        for seq in from..to {
            let Some(certificate) = self.certificate(account, seq) else { return false };
            match self.call(behind, &Request::SubmitCertificate(certificate)) {
                Ok(Response::Applied { .. }) => {}
                _ => return false,
            }
        }
        true
    }

    /// Sends `request` to all validators. Any that turn out to be behind on
    /// this account are caught up and asked once more.
    ///
    /// A brisk client needs no more than a quorum of `signatures`, checked.
    /// With one it goes on, and leaves those behind to the other validators.
    fn ask_all_synced(&self, request: &Request, account: &AccountId, seq: u64, signature: impl Fn(&Response) -> Option<u16>) -> Vec<io::Result<Response>> {
        let mut responses = if self.wire.brisk {
            let committee = self.committee();
            let mut signers = std::collections::BTreeSet::new();
            let mut there = false;
            let responses = self.ask_one_until(
                request,
                |_, answer| {
                    signers.extend(signature(answer));
                    there = committee.has_quorum(signers.iter().map(|validator| committee.stake_of(*validator)).sum());
                    there
                },
                Duration::ZERO,
            );
            if there {
                return responses;
            }
            responses
        } else {
            self.ask_all(request)
        };
        for (index, response) in responses.iter_mut().enumerate() {
            if let Ok(Response::Rejected(Reject::FutureSeq { current })) = response
                && self.catch_up(index, account, *current, seq)
            {
                *response = self.call(index, request);
            }
        }
        responses
    }

    /// Collects votes for an order without finishing the payment.
    /// Notes that a validator is closing its epoch or has moved to another.
    fn pausing(&self, index: usize, refusals: &mut Vec<(usize, String)>, epoch: Option<u64>) {
        self.changing.store(true, Ordering::Relaxed);
        refusals.push((
            index,
            match epoch {
                Some(epoch) => format!("is in epoch {epoch}"),
                None => "is closing the epoch and takes no payments for a few seconds".into(),
            },
        ));
    }

    pub fn collect_votes(&self, signed: &SignedOrder) -> (BTreeMap<u16, Vote>, Vec<(usize, String)>) {
        let committee = self.committee();
        let digest = signed.order.digest(committee.network());
        let request = Request::SubmitOrder(signed.clone());
        let mut votes = BTreeMap::new();
        let mut refusals = Vec::new();
        let responses = self.ask_all_synced(&request, &signed.order.from, signed.order.seq, |answer| match answer {
            Response::Vote(vote) => committee.verify_vote(&digest, vote).is_ok().then_some(vote.validator),
            _ => None,
        });
        for (index, response) in responses.into_iter().enumerate() {
            match response {
                Ok(Response::Vote(vote)) => {
                    // A vote names its validator by place in this epoch's
                    // list, which need not be its place among the addresses
                    // asked. Its signature is checked against that
                    // validator's key, so it cannot be passed off.
                    if committee.verify_vote(&digest, &vote).is_ok() {
                        votes.insert(vote.validator, vote);
                    } else {
                        refusals.push((index, "returned a vote that does not verify".into()));
                    }
                }
                Ok(Response::Closing) => self.pausing(index, &mut refusals, None),
                Ok(Response::Epoch(epoch)) => self.pausing(index, &mut refusals, Some(epoch)),
                Ok(Response::Rejected(reject)) => refusals.push((index, reject.to_string())),
                Ok(Response::Invalid(reason)) | Ok(Response::Unavailable(reason)) => {
                    refusals.push((index, reason))
                }
                Ok(other) => refusals.push((index, format!("unexpected answer: {other:?}"))),
                Err(error) => refusals.push((index, format!("unreachable ({error})"))),
            }
        }
        (votes, refusals)
    }

    /// Hands a certificate to every validator and collects the
    /// confirmations they sign for it.
    pub fn confirm(&self, certificate: &Certificate) -> (BTreeMap<u16, Confirmation>, Vec<(usize, String)>) {
        let order = &certificate.order;
        let committee = self.committee();
        let digest = order.digest(committee.network());
        let request = Request::Confirm(certificate.clone());
        let mut confirmations = BTreeMap::new();
        let mut refusals = Vec::new();
        let responses = self.ask_all_synced(&request, &order.from, order.seq, |answer| match answer {
            Response::Confirmed(confirmation) => committee.verify_confirmation(&digest, confirmation).is_ok().then_some(confirmation.validator),
            _ => None,
        });
        for (index, response) in responses.into_iter().enumerate() {
            match response {
                Ok(Response::Confirmed(confirmation)) => {
                    if committee.verify_confirmation(&digest, &confirmation).is_ok() {
                        confirmations.insert(confirmation.validator, confirmation);
                    } else {
                        refusals.push((index, "returned a confirmation that does not verify".into()));
                    }
                }
                Ok(Response::Applied { .. }) => {
                    refusals.push((index, "recorded it, but no longer confirms a payment this old".into()))
                }
                Ok(Response::Closing) => self.pausing(index, &mut refusals, None),
                Ok(Response::Epoch(epoch)) => self.pausing(index, &mut refusals, Some(epoch)),
                Ok(Response::Rejected(reject)) => refusals.push((index, reject.to_string())),
                Ok(Response::Invalid(reason)) | Ok(Response::Unavailable(reason)) => {
                    refusals.push((index, reason))
                }
                Ok(other) => refusals.push((index, format!("unexpected answer: {other:?}"))),
                Err(error) => refusals.push((index, format!("unreachable ({error})"))),
            }
        }
        (confirmations, refusals)
    }

    /// The smallest set of signatures, in validator order, whose stake is
    /// more than two thirds. Fewer signatures, smaller proof.
    fn just_enough(&self, signatures: BTreeMap<u16, Vote>) -> Vec<Vote> {
        let committee = self.committee();
        let mut chosen = Vec::new();
        let mut covered = 0u64;
        for (validator, signature) in signatures {
            if committee.has_quorum(covered) {
                break;
            }
            covered += committee.stake_of(validator);
            chosen.push(signature);
        }
        chosen
    }

    fn stake(&self, signatures: &BTreeMap<u16, Vote>) -> u64 {
        let committee = self.committee();
        signatures.keys().map(|validator| committee.stake_of(*validator)).sum()
    }

    /// Gathers votes from more than two thirds of the stake into a
    /// certificate. Returns it with the number of validators that voted.
    fn certify(&self, signed: &SignedOrder) -> Result<(Certificate, usize), TransferError> {
        let committee = self.committee();
        let (votes, refusals) = self.collect_votes(signed);
        let stake = self.stake(&votes);
        if !committee.has_quorum(stake) {
            // Validators that have already applied this payment will not
            // vote for it again. If its certificate is out there, all the
            // payment lacks is confirmations.
            let order = &signed.order;
            if let Some(existing) = self.certificate(&order.from, order.seq)
                && existing.order == *order
            {
                return Ok((existing, votes.len()));
            }
            let closing = self.changing.load(Ordering::Relaxed);
            return Err(TransferError::NoQuorum { stake, total: committee.total_stake(), refusals, closing });
        }
        let voters = votes.len();
        let certificate = Certificate::new(committee.epoch(), signed, self.just_enough(votes));
        Ok((certificate, voters))
    }

    /// Takes a certificate the rest of the way: gathers confirmations from
    /// more than two thirds of the stake.
    pub fn finish(&self, certificate: Certificate, votes: usize) -> Result<Final, TransferError> {
        let (confirmations, refusals) = self.confirm(&certificate);
        let stake = self.stake(&confirmations);
        let committee = self.committee();
        if !committee.has_quorum(stake) {
            return Err(TransferError::NotConfirmed {
                stake,
                total: committee.total_stake(),
                refusals,
                closing: self.changing.load(Ordering::Relaxed),
            });
        }
        let confirmed = confirmations.len();
        let receipt = Receipt { certificate, confirmations: self.just_enough(confirmations) };
        Ok(Final { receipt, votes, confirmations: confirmed })
    }

    /// Makes a payment final. First validators holding more than two thirds
    /// of the stake vote for the order, which gives it a certificate. Then
    /// as many confirm that they have recorded the certificate.
    pub fn transfer(&self, signed: &SignedOrder) -> Result<Final, TransferError> {
        self.changing.store(false, Ordering::Relaxed);
        let (certificate, votes) = self.certify(signed)?;
        self.finish(certificate, votes)
    }

    /// Makes a payment final, waiting out a checkpoint if one gets in the
    /// way. Payments pause for a few seconds while an epoch closes; this
    /// keeps trying for up to `patience`.
    ///
    /// The signed order is the same throughout. Votes do not carry over
    /// from one epoch to the next, but the validators' promises do, so the
    /// order simply gathers its votes again.
    pub fn pay(&self, signed: &SignedOrder, patience: Duration) -> Result<Done, TransferError> {
        let deadline = Instant::now() + patience;
        let order = &signed.order;
        loop {
            let epoch = self.epoch();
            self.changing.store(false, Ordering::Relaxed);
            let (certified, error) = match self.certify(signed) {
                Ok((certificate, votes)) => match self.finish(certificate, votes) {
                    Ok(done) => return Ok(Done::Receipt(done)),
                    Err(error) => (true, error),
                },
                Err(error) => (false, error),
            };
            let paused = self.changing.load(Ordering::Relaxed);
            // Wait for the checkpoint, if one is being made.
            while self.follow() == 0 && self.epoch() == epoch && paused && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(100));
            }
            if self.epoch() == epoch || Instant::now() >= deadline {
                return Err(error);
            }
            // The payment had its certificate in the epoch that just
            // closed. If the checkpoint moved the account past this payment
            // number, this is the payment it took in: no other order under
            // the number could have had a certificate in the same epoch.
            if certified
                && self.epoch() == epoch + 1
                && self.proven(&order.from).is_some_and(|account| account.seq > order.seq)
            {
                return Ok(Done::InCheckpoint(epoch));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orien_crypto::keytree::KeyTree;
    use orien_crypto::merkle;
    use orien_ledger::ValidatorInfo;
    use orien_ledger::close::{Ballot, Checkpoint};

    #[test]
    fn a_head_moves_forward_only_on_a_checkpoint_that_checks_out() {
        let trees: Vec<KeyTree> = (0..4).map(|v| KeyTree::generate([70 + v as u8; 32], 4)).collect();
        let validators = trees
            .iter()
            .map(|tree| ValidatorInfo { name: String::new(), root: tree.root(), height: 4, stake: 1, address: String::new() })
            .collect();
        let genesis = Genesis::new("head-test", validators, Vec::new());
        let origin = Committee::new(&genesis);
        let network = *origin.network();
        // Signs a checkpoint with these validators' keys, as its precommits.
        let decide = |committee: &Committee, leaf: u32, checkpoint: &Checkpoint, signers: &[usize]| {
            let item = Ballot { precommit: true, round: 0, id: Some(checkpoint.digest()) }.item();
            let batch = merkle::Tree::build(&[item]);
            let message = committee.batch_message(&batch.root());
            let precommits = signers
                .iter()
                .map(|v| Vote {
                    validator: *v as u16,
                    batch_path: batch.path(0),
                    signature: trees[*v].sign_with_leaf(leaf, message.as_bytes()),
                })
                .collect();
            Decided { checkpoint: checkpoint.clone(), round: 0, precommits }
        };
        let mut rekeyed = origin.members().to_vec();
        rekeyed[3].root = Hash32([9; 32]);
        let checkpoint = Checkpoint {
            epoch: 0,
            previous: network,
            time: 50,
            state: Hash32([3; 32]),
            payments: 0,
            merged: Vec::new(),
            validators: rekeyed.clone(),
            released: 0,
            target: u64::MAX,
        };

        let start = Head::genesis(&genesis);
        let refused = |decided: &Decided| !start.clone().advance(&origin, decided);
        assert!(refused(&decide(&origin, 0, &checkpoint, &[0, 1])), "two of four validators are not enough");
        let elsewhere = Checkpoint { previous: Hash32([1; 32]), ..checkpoint.clone() };
        assert!(refused(&decide(&origin, 1, &elsewhere, &[0, 1, 2])), "it does not follow what this head knows");
        let later = Checkpoint { epoch: 1, ..checkpoint.clone() };
        assert!(refused(&decide(&origin, 2, &later, &[0, 1, 2])), "it closes a different epoch");
        let mut tampered = decide(&origin, 3, &checkpoint, &[0, 1, 2]);
        tampered.checkpoint.state = Hash32([4; 32]);
        assert!(refused(&tampered), "it was changed after it was signed");

        let mut head = start.clone();
        assert!(head.advance(&origin, &decide(&origin, 4, &checkpoint, &[0, 1, 2])));
        assert_eq!((head.epoch, head.previous, head.state, head.time), (1, checkpoint.digest(), Some(Hash32([3; 32])), 50));
        // It remembers who the validators were in each epoch.
        assert_eq!(head.members(0), Some(&origin.members().to_vec()));
        assert_eq!(head.members(1), Some(&rekeyed));
        assert_eq!(head.members(2), None);
        // The same checkpoint cannot be used for a second step.
        assert!(!head.clone().advance(&origin, &decide(&origin, 5, &checkpoint, &[0, 1, 2])));

        // The next step is signed by the next epoch's validators. Validator
        // 4 changed its key, so the other three sign.
        let next = origin.with(1, rekeyed.clone());
        let second = Checkpoint { epoch: 1, previous: checkpoint.digest(), time: 60, ..checkpoint.clone() };
        assert!(!head.clone().advance(&origin, &decide(&origin, 6, &second, &[0, 1, 2])), "signed for the wrong epoch");
        assert!(head.advance(&next, &decide(&next, 7, &second, &[0, 1, 2])));
        assert_eq!(head.epoch, 2);
        assert_eq!(head.validators.len(), 2, "the validators did not change again");

        // A late writer cannot undo progress. Stale, corrupt and foreign
        // caches must not mask a newer checkpoint from this wallet.
        let dir = std::env::temp_dir().join(format!("orien-head-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("wallet.head");
        let seeds = [dir.join("old.head")];
        start.save(&seeds[0]).unwrap();
        let resume = || Client::cached(&genesis, path.clone(), &seeds).head();
        head.save_if_newer(&path).unwrap();
        start.save_if_newer(&path).unwrap();
        assert_eq!(resume(), head);
        assert_eq!(Head::load(&seeds[0], &genesis).unwrap(), start);
        head.save(&seeds[0]).unwrap();
        fs::write(&path, b"partial").unwrap();
        assert_eq!(resume(), head);
        Head { network: Hash32([5; 32]), epoch: 99, ..head.clone() }.save(&path).unwrap();
        assert_eq!(resume(), head);
        fs::remove_file(&seeds[0]).unwrap();
        assert_eq!(resume(), start);
        fs::remove_dir_all(dir).unwrap();
    }
}
