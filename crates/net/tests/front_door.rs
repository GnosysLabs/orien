//! What anyone sees who connects to a validator over plain TCP: what is
//! answered and in what order, when a connection is ended, and what is
//! counted. Nothing here looks at how the connections are served, so the
//! same tests hold for any way of serving them.

use orien_crypto::keytree::{KeyTree, TreeSignature};
use orien_crypto::{Hash32, Kdf, merkle, ots, prf};
use orien_ledger::{
    AccountId, Allocation, Certificate, Genesis, Kind, Order, SPARE_HEIGHT, Signature, SignedOrder, ValidatorInfo, Vote, address,
};
use orien_net::keys::ValidatorKey;
use orien_net::node::{ConnectionStats, Limits, Node, NodeConfig};
use orien_net::wire::{FREE_FRAME, MAX_FRAME, Request, Response, read_frame, write_frame};
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// The idle time of the tests that wait for it to pass.
const IDLE: Duration = Duration::from_secs(1);
/// How long a test waits for what should come at once.
const PATIENCE: Duration = Duration::from_secs(20);
/// What every account starts with, and its place among them on top.
const START: u64 = 1000;

struct Setup {
    limits: Limits,
    /// How long the validator gathers orders before it answers them.
    window: Duration,
    /// Funded accounts.
    payers: usize,
    /// Validators the network names. Only the first is running, so with
    /// more than one nothing is ever final.
    seats: usize,
    /// Whether 127.0.0.1, which the tests come from, is a validator's
    /// address. If not, the validator's is 127.0.0.9.
    from_a_validator: bool,
    /// Whether shares are RandomX ones, with a target none ever meets.
    randomx: bool,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup {
            limits: Limits::default(),
            window: Duration::from_millis(2),
            payers: 2,
            seats: 1,
            from_a_validator: false,
            randomx: false,
        }
    }
}

/// An account that signs its orders without a wallet file.
struct Payer {
    seed: [u8; 32],
    spare: Hash32,
    account: AccountId,
}

impl Payer {
    fn new(number: u64) -> Payer {
        let mut seed = [0xd0; 32];
        seed[..8].copy_from_slice(&number.to_le_bytes());
        let spare = KeyTree::generate(prf(&seed, Kdf::WalletSpare, 0), SPARE_HEIGHT).root();
        let account = address(&Payer::key(&seed, 0).commitment(), &spare);
        Payer { seed, spare, account }
    }

    fn key(seed: &[u8; 32], index: u64) -> ots::SecretKey {
        ots::SecretKey::from_seed(prf(seed, Kdf::WalletKey, index))
    }

    /// Its first payment, of one unit.
    fn pays(&self, network: &Hash32, to: AccountId) -> SignedOrder {
        let order = Order {
            kind: Kind::Payment,
            from: self.account,
            seq: 0,
            to,
            amount: 1,
            max_fee: 0,
            next_key: Payer::key(&self.seed, 1).commitment(),
            spare: self.spare,
        };
        let digest = order.digest(network);
        SignedOrder { signature: Signature::Key(Payer::key(&self.seed, 0).sign(digest.as_bytes())), order }
    }
}

/// One running validator, and the accounts its network starts with.
struct Door {
    dir: PathBuf,
    genesis: Genesis,
    network: Hash32,
    key: ValidatorKey,
    setup: Setup,
    address: SocketAddr,
    payers: Vec<Payer>,
    node: Option<Node>,
}

impl Door {
    fn open(name: &str, setup: Setup) -> Door {
        static DOORS: AtomicU64 = AtomicU64::new(0);
        #[cfg(target_os = "linux")]
        linux::allow_many_files();
        let number = DOORS.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("orien-door-{name}-{}-{number}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let named = match setup.from_a_validator {
            true => address.to_string(),
            false => format!("127.0.0.9:{}", address.port()),
        };
        let key = ValidatorKey { seed: [7; 32], height: 9 };
        let root = KeyTree::generate(key.seed, key.height).root();
        let payers: Vec<Payer> = (0..setup.payers as u64).map(Payer::new).collect();
        let genesis = Genesis {
            network: name.into(),
            validators: (0..setup.seats)
                .map(|seat| ValidatorInfo {
                    name: format!("v{}", seat + 1),
                    root: if seat == 0 { root } else { Hash32([seat as u8; 32]) },
                    height: key.height,
                    stake: 1,
                    address: if seat == 0 { named.clone() } else { format!("127.0.0.9:{seat}") },
                })
                .collect(),
            allocations: payers
                .iter()
                .enumerate()
                .map(|(i, payer)| Allocation { account: payer.account, amount: START + i as u64 })
                .collect(),
            epoch_seconds: 24 * 3600,
            epoch_payments: 50_000,
            start_time: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(),
            min_stake: 10_000,
            max_validators: 33,
            unstake_epochs: 168,
            fee: orien_ledger::Fees::NONE,
            cap: 0,
            shares_per_epoch: 1_000,
            first_target: u64::MAX,
            bitcoin: None,
            randomx: setup.randomx.then_some(orien_ledger::RandomXFrom { epoch: 0, target: 1 }),
            seat_addresses: None,
            delegation_from: None,
            resilience_from: None,
            versions_from: None,
            stakers_25_from: None,
            sales_from: None,
            release_key: None,
        };
        let network = genesis.id();
        let mut door = Door { dir, genesis, network, key, setup, address, payers, node: None };
        door.serve(listener);
        door
    }

    fn serve(&mut self, listener: TcpListener) {
        let mut config = NodeConfig::new(self.genesis.clone(), self.key.clone(), self.dir.join("data"));
        config.batch_window = self.setup.window;
        // The other seats, where there are any, do not exist.
        config.sync_interval = Duration::ZERO;
        config.durable = false;
        config.limits = self.setup.limits;
        self.node = Some(Node::start(config, Some(listener)).unwrap());
    }

    fn stats(&self) -> ConnectionStats {
        self.node.as_ref().unwrap().connection_stats()
    }

    fn knock(&self) -> TcpStream {
        ready(TcpStream::connect(self.address).unwrap())
    }

    /// Asks over a connection of its own.
    fn ask(&self, request: &Request) -> Response {
        ask(&mut self.knock(), request)
    }

    fn payment(&self, from: usize, to: usize) -> SignedOrder {
        self.payers[from].pays(&self.network, self.payers[to].account)
    }

    fn balance(&self, payer: usize) -> i128 {
        balance(self.ask(&Request::Account(self.payers[payer].account)))
    }

    /// The order this validator has voted for that is not final yet.
    fn pending(&self, payer: usize) -> Option<SignedOrder> {
        match self.ask(&Request::Pending(self.payers[payer].account)) {
            Response::Pending(order) => order,
            other => panic!("unexpected answer: {other:?}"),
        }
    }

    /// Makes one payment final, and returns a request whose answer is its
    /// certificate `copies` times over, some 3 kB each, and that answer.
    fn large_answer(&self, copies: usize) -> (Vec<u8>, Vec<u8>) {
        let order = self.payment(0, 1);
        let certificate = certificate(&order, self.ask(&Request::SubmitOrder(order.clone())));
        assert!(matches!(self.ask(&Request::Confirm(certificate.clone())), Response::Confirmed(_)));
        let digest = order.order.digest(&self.network);
        let request = framed(&Request::Payments { epoch: 0, orders: vec![digest; copies] });
        (request, borsh::to_vec(&Response::Payments(vec![certificate; copies])).unwrap())
    }

    /// Lets the validator come to rest: it gathers orders for the whole of
    /// its window only if nothing else is waiting for it.
    fn rest(&self) {
        assert!(is_info(&self.ask(&Request::Info)));
        thread::sleep(Duration::from_millis(100));
    }

    /// Waits until the validator has read everything sent to it.
    fn wait_until_read(&self) {
        #[cfg(target_os = "linux")]
        wait_until("everything sent is read", || linux::unread(self.address.port()) == 0);
        #[cfg(not(target_os = "linux"))]
        thread::sleep(Duration::from_secs(1));
        thread::sleep(Duration::from_millis(100));
    }

    fn wait_until_open(&self, connections: usize) {
        wait_until(&format!("{connections} connections are open"), || self.stats().open == connections);
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.node.take();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::net::{SocketAddr, TcpStream};
    use std::os::fd::{AsRawFd, FromRawFd};

    /// Hundreds of connections, both ends of them in this process, are more
    /// files than a process may have open to begin with.
    pub fn allow_many_files() {
        unsafe {
            let mut most: libc::rlimit = std::mem::zeroed();
            if libc::getrlimit(libc::RLIMIT_NOFILE, &mut most) == 0 {
                most.rlim_cur = most.rlim_max;
                libc::setrlimit(libc::RLIMIT_NOFILE, &most);
            }
        }
    }

    /// Connects from 127.0.0.`last`.
    pub fn knock_from(last: u8, to: SocketAddr) -> TcpStream {
        let named = |address: [u8; 4], port: u16| libc::sockaddr_in {
            sin_family: libc::AF_INET as libc::sa_family_t,
            sin_port: port.to_be(),
            sin_addr: libc::in_addr { s_addr: u32::from_ne_bytes(address) },
            sin_zero: [0; 8],
        };
        let size = size_of::<libc::sockaddr_in>() as libc::socklen_t;
        unsafe {
            let socket = libc::socket(libc::AF_INET, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0);
            assert!(socket >= 0);
            let stream = TcpStream::from_raw_fd(socket);
            let (from, to) = (named([127, 0, 0, last], 0), named([127, 0, 0, 1], to.port()));
            assert_eq!(libc::bind(socket, (&raw const from).cast(), size), 0);
            assert_eq!(libc::connect(socket, (&raw const to).cast(), size), 0);
            super::ready(stream)
        }
    }

    /// Closes a connection with a reset, as a crashed client's may be.
    pub fn reset(stream: TcpStream) {
        let now = libc::linger { l_onoff: 1, l_linger: 0 };
        let size = size_of::<libc::linger>() as libc::socklen_t;
        let set =
            unsafe { libc::setsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_LINGER, (&raw const now).cast(), size) };
        assert_eq!(set, 0);
    }

    /// How many bytes have arrived at the connections to this port, or are
    /// on their way there, that the validator has not read yet.
    pub fn unread(port: u16) -> u64 {
        let connections = std::fs::read_to_string("/proc/self/net/tcp").unwrap();
        let port = format!(":{port:04X}");
        let number = |hex: &str| u64::from_str_radix(hex, 16).unwrap();
        connections
            .lines()
            .skip(1)
            .map(|line| {
                let fields: Vec<&str> = line.split_whitespace().collect();
                let (sending, received) = fields[4].split_once(':').unwrap();
                match fields[3] {
                    // Only connections that are up, not the listening one.
                    "01" if fields[1].ends_with(&port) => number(received),
                    "01" if fields[2].ends_with(&port) => number(sending),
                    _ => 0,
                }
            })
            .sum()
    }
}

fn ready(stream: TcpStream) -> TcpStream {
    stream.set_nodelay(true).unwrap();
    stream.set_read_timeout(Some(PATIENCE)).unwrap();
    stream.set_write_timeout(Some(PATIENCE)).unwrap();
    stream
}

fn framed(request: &Request) -> Vec<u8> {
    framed_bytes(&borsh::to_vec(request).unwrap())
}

fn framed_bytes(payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::new();
    write_frame(&mut frame, payload).unwrap();
    frame
}

fn answer(stream: &mut TcpStream) -> Response {
    let frame = read_frame(stream).expect("no answer").expect("the connection ended without an answer");
    borsh::from_slice(&frame).unwrap()
}

fn ask(stream: &mut TcpStream, request: &Request) -> Response {
    stream.write_all(&framed(request)).unwrap();
    answer(stream)
}

fn is_info(response: &Response) -> bool {
    matches!(response, Response::Info(_))
}

fn is_malformed(response: &Response) -> bool {
    matches!(response, Response::Invalid(why) if why == "malformed request")
}

fn balance(response: Response) -> i128 {
    match response {
        Response::Account(Some(view)) => view.balance,
        other => panic!("unexpected answer: {other:?}"),
    }
}

fn certificate(order: &SignedOrder, voted: Response) -> Certificate {
    match voted {
        Response::Vote(vote) => Certificate::new(0, order, vec![vote]),
        other => panic!("unexpected answer: {other:?}"),
    }
}

fn was_cut(kind: ErrorKind) -> bool {
    matches!(kind, ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe)
}

/// Waits for the end of a connection on which nothing more is to be said.
fn ends(stream: &mut TcpStream) {
    match stream.read(&mut [0]) {
        Ok(0) => {}
        Ok(_) => panic!("something was sent"),
        Err(error) => assert!(was_cut(error.kind()), "the connection is still open: {error}"),
    }
}

/// The same, for one whose every byte was read: it ends as an orderly close,
/// and not as a reset, which could take an answer with it.
fn ends_in_order(stream: &mut TcpStream) {
    assert_eq!(stream.read(&mut [0]).expect("not an orderly end"), 0, "something was sent");
}

/// Reads whatever comes until the connection ends.
fn read_to_the_end(stream: &mut TcpStream) -> usize {
    let (mut read, mut piece) = (0, vec![0; 1 << 20]);
    loop {
        match stream.read(&mut piece) {
            Ok(0) => return read,
            Ok(count) => read += count,
            Err(error) if was_cut(error.kind()) => return read,
            Err(error) => panic!("the connection is still open: {error}"),
        }
    }
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting until {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Whether a connection silent since `since` that has just ended did so
/// about when it should. The upper bound leaves room for a busy computer.
fn ended_after_idle(since: Instant) {
    let took = since.elapsed();
    assert!(took >= IDLE.mul_f32(0.9), "ended after {took:?} already");
    assert!(took < IDLE * 5, "ended only after {took:?}");
}

/// Middle, 95th of 100 and longest.
fn spread(mut times: Vec<Duration>) -> (Duration, Duration, Duration) {
    times.sort();
    (times[times.len() / 2], times[times.len() * 95 / 100], times[times.len() - 1])
}

#[test]
fn requests_sent_together_are_all_answered_in_order() {
    // The orders among them take the validator longest.
    let door = Door::open("in-order", Setup { payers: 20, window: Duration::from_millis(50), ..Setup::default() });
    let mut together = Vec::new();
    for round in 0..200 {
        together.extend(framed(&Request::Account(door.payers[round * 7 % 20].account)));
        if round % 20 == 0 {
            together.extend(framed(&Request::SubmitOrder(door.payment(round / 20, 19))));
        }
        together.extend(framed(&Request::Info));
    }
    let mut client = door.knock();
    client.write_all(&together).unwrap();
    for round in 0..200 {
        assert_eq!(balance(answer(&mut client)), (START as usize + round * 7 % 20) as i128);
        if round % 20 == 0 {
            assert!(matches!(answer(&mut client), Response::Vote(_)));
        }
        assert!(is_info(&answer(&mut client)));
    }
    // And the connection goes on as before.
    assert!(is_info(&ask(&mut client, &Request::Info)));
}

/// Each request is dealt with before the next one on its connection is.
#[test]
fn a_request_sees_what_the_ones_before_it_did() {
    let door = Door::open("one-by-one", Setup { window: Duration::from_millis(50), ..Setup::default() });
    let order = door.payment(0, 1);
    let (from, to) = (door.payers[0].account, door.payers[1].account);
    let mut client = door.knock();
    let voting = [Request::Pending(from), Request::SubmitOrder(order.clone()), Request::Pending(from)];
    client.write_all(&voting.map(|request| framed(&request)).concat()).unwrap();
    assert!(matches!(answer(&mut client), Response::Pending(None)));
    let certificate = certificate(&order, answer(&mut client));
    assert!(matches!(answer(&mut client), Response::Pending(Some(voted)) if voted == order));

    let paying = [Request::Account(to), Request::Confirm(certificate), Request::Account(to), Request::Pending(from)];
    client.write_all(&paying.map(|request| framed(&request)).concat()).unwrap();
    let before = balance(answer(&mut client));
    assert!(matches!(answer(&mut client), Response::Confirmed(_)));
    assert_eq!(balance(answer(&mut client)), before + 1);
    assert!(matches!(answer(&mut client), Response::Pending(None)));
}

#[test]
fn a_request_that_comes_a_byte_at_a_time_is_answered() {
    let door = Door::open("trickle", Setup { limits: Limits { idle: IDLE, ..Limits::default() }, ..Setup::default() });
    let mut client = door.knock();
    let start = Instant::now();
    // No pause is near the idle time, and all of them together are past it.
    for byte in framed(&Request::Account(door.payers[1].account)) {
        client.write_all(&[byte]).unwrap();
        thread::sleep(Duration::from_millis(60));
    }
    assert!(start.elapsed() > 2 * IDLE);
    assert_eq!(balance(answer(&mut client)), START as i128 + 1);
    assert!(is_info(&ask(&mut client, &Request::Info)));
    assert_eq!(door.stats().timeouts, 0);
}

#[test]
fn requests_cut_into_pieces_anywhere_are_put_back_together() {
    let door = Door::open("pieces", Setup::default());
    let requests = 60;
    let together: Vec<u8> = (0..requests)
        .flat_map(|i| [framed(&Request::Account(door.payers[i % 2].account)), framed(&Request::Info)].concat())
        .collect();
    let mut client = door.knock();
    let (mut left, mut size) = (&together[..], 1);
    while !left.is_empty() {
        let (piece, rest) = left.split_at(size.min(left.len()));
        client.write_all(piece).unwrap();
        thread::sleep(Duration::from_millis(2));
        (left, size) = (rest, size % 47 + 1);
    }
    for i in 0..requests {
        assert_eq!(balance(answer(&mut client)), START as i128 + (i % 2) as i128);
        assert!(is_info(&answer(&mut client)));
    }
}

#[test]
fn a_client_that_has_finished_sending_still_gets_its_answers() {
    let door = Door::open("half-closed", Setup { window: Duration::from_millis(500), ..Setup::default() });
    let mut client = door.knock();
    let requests = [Request::Info, Request::Account(door.payers[1].account), Request::Info];
    client.write_all(&requests.map(|request| framed(&request)).concat()).unwrap();
    client.shutdown(Shutdown::Write).unwrap();
    assert!(is_info(&answer(&mut client)));
    assert_eq!(balance(answer(&mut client)), START as i128 + 1);
    assert!(is_info(&answer(&mut client)));
    ends_in_order(&mut client);

    // Here the end of what it sends is there long before the answer is.
    door.rest();
    let mut client = door.knock();
    client.write_all(&framed(&Request::SubmitOrder(door.payment(0, 1)))).unwrap();
    client.shutdown(Shutdown::Write).unwrap();
    assert!(matches!(answer(&mut client), Response::Vote(_)));
    ends_in_order(&mut client);

    // One that finishes without asking anything is let go at once.
    let mut client = door.knock();
    client.shutdown(Shutdown::Write).unwrap();
    ends_in_order(&mut client);
    door.wait_until_open(0);
    assert_eq!(door.stats().timeouts, 0);
}

/// The second of two answers does not wait until the client's computer has
/// acknowledged the first, which it takes its time over.
#[test]
fn answers_leave_as_soon_as_they_are_there() {
    let door = Door::open("no-delay", Setup::default());
    let mut client = door.knock();
    let two = framed(&Request::Info).repeat(2);
    let times = (0..100)
        .map(|_| {
            let asked = Instant::now();
            client.write_all(&two).unwrap();
            assert!(is_info(&answer(&mut client)) && is_info(&answer(&mut client)));
            asked.elapsed()
        })
        .collect();
    let (middle, _, longest) = spread(times);
    println!("two answers took {middle:?}, {longest:?} at most");
    assert!(middle < Duration::from_millis(30), "{middle:?} for two answers");
}

/// A client may hang up as soon as it has handed something over. What it
/// sent counts all the same.
#[test]
fn a_request_sent_just_before_hanging_up_is_carried_out() {
    let door = Door::open("hang-up", Setup { payers: 11, ..Setup::default() });
    for payer in 0..10 {
        let order = door.payment(payer, 10);
        let mut client = door.knock();
        client.write_all(&framed(&Request::SubmitOrder(order.clone()))).unwrap();
        drop(client);
        wait_until("the order is voted for", || door.pending(payer).is_some());
        // Asked for the same vote again, the validator gives it.
        let certificate = certificate(&order, door.ask(&Request::SubmitOrder(order.clone())));
        let mut client = door.knock();
        client.write_all(&framed(&Request::SubmitCertificate(certificate))).unwrap();
        drop(client);
        wait_until("the payment is made", || door.pending(payer).is_none());
    }
    assert_eq!(door.balance(10), START as i128 + 20);
    door.wait_until_open(0);
}

#[test]
fn a_silent_connection_is_closed_and_one_that_keeps_asking_is_kept() {
    let door = Door::open("idle", Setup { limits: Limits { idle: IDLE, ..Limits::default() }, ..Setup::default() });
    thread::scope(|scope| {
        let keeper = scope.spawn(|| {
            let mut client = door.knock();
            let start = Instant::now();
            while start.elapsed() < 5 * IDLE {
                assert!(is_info(&ask(&mut client, &Request::Info)));
                thread::sleep(IDLE / 5);
            }
        });
        // One that never says anything, and one that stops asking.
        let silent = scope.spawn(|| {
            let start = Instant::now();
            ends_in_order(&mut door.knock());
            ended_after_idle(start);
        });
        let mut client = door.knock();
        assert!(is_info(&ask(&mut client, &Request::Info)));
        thread::sleep(IDLE / 2);
        let asked = Instant::now();
        assert!(is_info(&ask(&mut client, &Request::Info)));
        ends_in_order(&mut client);
        ended_after_idle(asked);
        silent.join().unwrap();
        keeper.join().unwrap();
        assert_eq!(door.stats().timeouts, 2);
    });
    door.wait_until_open(0);
    assert_eq!(door.stats(), ConnectionStats { peak: door.stats().peak, timeouts: 2, ..ConnectionStats::default() });
}

/// The time the validator takes over an answer does not count as silence.
#[test]
fn a_client_waiting_for_its_answer_is_not_silent() {
    let limits = Limits { idle: IDLE, ..Limits::default() };
    let door = Door::open("waiting", Setup { limits, window: 5 * IDLE / 2, payers: 6, ..Setup::default() });
    let mut client = door.knock();
    // One that comes while the validator is busy is answered sooner.
    let waited = (0..5).any(|payer| {
        door.rest();
        let asked = Instant::now();
        assert!(matches!(ask(&mut client, &Request::SubmitOrder(door.payment(payer, 5))), Response::Vote(_)));
        asked.elapsed() >= 2 * IDLE
    });
    assert!(waited, "no answer took long");
    // It has its whole idle time from here on.
    thread::sleep(IDLE / 2);
    assert!(is_info(&ask(&mut client, &Request::Info)));
    assert_eq!(door.stats().timeouts, 0);
}

#[test]
fn going_silent_inside_a_frame_ends_the_connection() {
    let door = Door::open("mid-frame", Setup { limits: Limits { idle: IDLE, ..Limits::default() }, ..Setup::default() });
    let request = framed(&Request::Account(door.payers[0].account));
    // Inside the length, right after it, and inside the payload.
    let cuts = [1, 3, 4, 5, request.len() - 1];
    thread::scope(|scope| {
        for (i, cut) in cuts.into_iter().enumerate() {
            let (door, request) = (&door, &request);
            scope.spawn(move || {
                let mut client = door.knock();
                // Some of them had an answer first.
                if i % 2 == 0 {
                    assert!(is_info(&ask(&mut client, &Request::Info)));
                }
                let start = Instant::now();
                client.write_all(&request[..cut]).unwrap();
                ends_in_order(&mut client);
                ended_after_idle(start);
            });
        }
    });
    door.wait_until_open(0);
    assert_eq!(door.stats().timeouts, cuts.len() as u64);
}

#[test]
fn hanging_up_inside_a_frame_ends_the_connection_unanswered() {
    let door = Door::open("cut-short", Setup::default());
    let request = framed(&Request::Info);
    let account = framed(&Request::Account(door.payers[0].account));
    for cut in [&request[..2], &request[..4], &account[..20]] {
        let mut client = door.knock();
        client.write_all(cut).unwrap();
        client.shutdown(Shutdown::Write).unwrap();
        ends_in_order(&mut client);
    }
    door.wait_until_open(0);
    assert_eq!(door.stats().timeouts, 0, "nobody was waited for");
}

/// A frame may take a minute whatever its size, and then as long as 16 kB
/// a second come in. Neither a byte now and then nor a busy line is silence.
#[test]
#[ignore = "takes over a minute"]
fn a_frame_that_dribbles_in_is_given_up_after_a_minute_and_a_slow_steady_one_is_not() {
    let door = Door::open("dribble", Setup { limits: Limits { idle: 3 * IDLE, ..Limits::default() }, ..Setup::default() });
    thread::scope(|scope| {
        let steady = scope.spawn(|| {
            let mut client = door.knock();
            let frame = framed_bytes(&vec![0xff; 70 * (24 << 10)]);
            let start = Instant::now();
            for (i, piece) in frame.chunks(6 << 10).enumerate() {
                thread::sleep((start + Duration::from_millis(250) * i as u32).saturating_duration_since(Instant::now()));
                client.write_all(piece).unwrap();
            }
            assert!(start.elapsed() > Duration::from_secs(65));
            assert!(is_malformed(&answer(&mut client)));
        });
        let mut client = door.knock();
        client.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
        client.write_all(&1000u32.to_le_bytes()).unwrap();
        let start = Instant::now();
        loop {
            assert!(start.elapsed() < Duration::from_secs(75), "a byte now and then keeps a frame open");
            match client.read(&mut [0]) {
                Ok(count) => {
                    assert_eq!(count, 0, "half a frame was answered");
                    break;
                }
                Err(error) if was_cut(error.kind()) => break,
                Err(_) => {}
            }
            // It may be closed by now, which the next read will tell.
            let _ = client.write_all(&[0]);
        }
        let took = start.elapsed();
        assert!(took >= Duration::from_secs(59), "given up after {took:?} already");
        steady.join().unwrap();
    });
    door.wait_until_open(0);
    assert_eq!(door.stats().timeouts, 1);
}

#[test]
fn junk_is_answered_once_and_ends_the_connection() {
    let door = Door::open("junk", Setup::default());
    let account = borsh::to_vec(&Request::Account(door.payers[0].account)).unwrap();
    let info = borsh::to_vec(&Request::Info).unwrap();
    // Words, nothing at all, too little for what it names, and more than it
    // should hold.
    for junk in [&b"this is not a request"[..], &[], &account[..20], &[&info[..], &[0]].concat()] {
        let mut client = door.knock();
        client.write_all(&framed_bytes(junk)).unwrap();
        assert!(is_malformed(&answer(&mut client)));
        ends_in_order(&mut client);
    }
    door.wait_until_open(0);
    assert_eq!(door.stats().timeouts, 0);
}

#[test]
fn requests_before_junk_are_answered_and_none_after_it_is_looked_at() {
    let door = Door::open("then-junk", Setup { payers: 3, ..Setup::default() });
    let together = [
        framed(&Request::Info),
        framed(&Request::SubmitOrder(door.payment(0, 2))),
        framed_bytes(b"this is not a request"),
        framed(&Request::SubmitOrder(door.payment(1, 2))),
    ];
    let mut client = door.knock();
    client.write_all(&together.concat()).unwrap();
    assert!(is_info(&answer(&mut client)));
    assert!(matches!(answer(&mut client), Response::Vote(_)));
    assert!(is_malformed(&answer(&mut client)));
    ends(&mut client);
    assert!(door.pending(0).is_some());
    assert!(door.pending(1).is_none(), "what follows junk is not carried out");
}

#[test]
fn a_length_past_the_largest_frame_ends_the_connection_unanswered() {
    let door = Door::open("too-long", Setup::default());
    for length in [MAX_FRAME as u32 + 1, u32::MAX] {
        let mut client = door.knock();
        client.write_all(&[&framed(&Request::Info)[..], &length.to_le_bytes()].concat()).unwrap();
        assert!(is_info(&answer(&mut client)));
        ends_in_order(&mut client);
    }
    door.wait_until_open(0);
    assert_eq!(door.stats().timeouts, 0);
}

#[test]
fn past_the_total_a_connection_is_closed_unanswered_and_counted() {
    let limits = Limits { total: 5, ..Limits::default() };
    let door = Door::open("total", Setup { limits, ..Setup::default() });
    let mut within: Vec<TcpStream> = (0..5).map(|_| door.knock()).collect();
    door.wait_until_open(5);
    for _ in 0..3 {
        ends(&mut door.knock());
    }
    // From wherever they come.
    #[cfg(target_os = "linux")]
    ends(&mut linux::knock_from(2, door.address));
    #[cfg(not(target_os = "linux"))]
    ends(&mut door.knock());
    for client in &mut within {
        assert!(is_info(&ask(client, &Request::Info)), "those within it are served");
    }
    let counted = ConnectionStats { open: 5, peak: 5, total_limit: 4, ..ConnectionStats::default() };
    assert_eq!(door.stats(), counted);
}

#[test]
fn past_what_one_address_may_have_a_connection_is_closed_unanswered_and_counted() {
    let limits = Limits { per_address: 3, ..Limits::default() };
    let door = Door::open("per-address", Setup { limits, ..Setup::default() });
    let mut within: Vec<TcpStream> = (0..3).map(|_| door.knock()).collect();
    door.wait_until_open(3);
    for _ in 0..4 {
        ends(&mut door.knock());
    }
    // Another address has a share of its own, and a validator's far more.
    #[cfg(target_os = "linux")]
    {
        within.extend((0..3).map(|_| linux::knock_from(2, door.address)));
        ends(&mut linux::knock_from(2, door.address));
        within.extend((0..20).map(|_| linux::knock_from(9, door.address)));
    }
    for client in &mut within {
        assert!(is_info(&ask(client, &Request::Info)));
    }
    let turned_away = if cfg!(target_os = "linux") { 5 } else { 4 };
    let counted =
        ConnectionStats { open: within.len(), peak: within.len(), address_limit: turned_away, ..ConnectionStats::default() };
    assert_eq!(door.stats(), counted);
}

#[test]
fn a_closed_connection_gives_its_place_back_at_once() {
    // Were it to wait for silence instead, this would take ten minutes.
    let limits = Limits { per_address: 1, ..Limits::default() };
    let door = Door::open("place-back", Setup { limits, ..Setup::default() });
    let mut longest = Duration::ZERO;
    for _ in 0..20 {
        let closed = Instant::now();
        wait_until("the next one is let in", || {
            let mut client = door.knock();
            let sent = client.write_all(&framed(&Request::Info));
            sent.is_ok() && matches!(read_frame(&mut client), Ok(Some(_)))
        });
        longest = longest.max(closed.elapsed());
    }
    assert!(longest < Duration::from_secs(5), "one place came back only after {longest:?}");
}

#[test]
fn however_connections_end_none_is_counted_as_open_after() {
    let limits = Limits { idle: IDLE, per_address: 100, ..Limits::default() };
    let door = Door::open("all-gone", Setup { limits, window: Duration::from_millis(300), payers: 4, ..Setup::default() });
    let (large, _) = door.large_answer(1000);
    let mut left: Vec<TcpStream> = Vec::new();
    for round in 0..5 {
        // Closed by the client, before and after asking.
        drop(door.knock());
        assert!(is_info(&ask(&mut door.knock(), &Request::Info)));
        // Closed for junk, and for a length no frame has.
        let mut junk = door.knock();
        junk.write_all(&framed_bytes(b"junk")).unwrap();
        let mut long = door.knock();
        long.write_all(&[0xff; 4]).unwrap();
        left.extend([junk, long]);
        // Closed with an answer unread, which is a reset.
        let mut unread = door.knock();
        unread.write_all(&framed(&Request::Info)).unwrap();
        assert_eq!(unread.peek(&mut [0]).unwrap(), 1);
        drop(unread);
        // Closed inside a frame, inside an answer, and before the answer.
        let mut inside = door.knock();
        inside.write_all(&large[..1000]).unwrap();
        let mut answering = door.knock();
        answering.write_all(&large.repeat(3)).unwrap();
        assert_eq!(answering.peek(&mut [0]).unwrap(), 1);
        let mut waiting = door.knock();
        waiting.write_all(&framed(&Request::SubmitOrder(door.payment(1 + round % 3, 0)))).unwrap();
        #[cfg(target_os = "linux")]
        {
            linux::reset(door.knock());
            let mut inside = door.knock();
            inside.write_all(&large[..1000]).unwrap();
            linux::reset(inside);
        }
        drop((inside, answering, waiting));
        // Left to fall silent.
        left.push(door.knock());
    }
    door.wait_until_open(0);
    assert_eq!(door.stats().timeouts, 5, "only the silent ones were waited for");
    for client in &mut left {
        read_to_the_end(client);
    }
    let after = door.stats();
    assert_eq!(after, ConnectionStats { peak: after.peak, timeouts: 5, ..ConnectionStats::default() });
    // Their places are all free again.
    let mut again = Vec::new();
    for _ in 0..limits.per_address {
        let mut client = door.knock();
        assert!(is_info(&ask(&mut client, &Request::Info)));
        again.push(client);
    }
}

#[test]
fn a_client_that_never_reads_is_closed_and_holds_nobody_up() {
    let limits = Limits { idle: IDLE, ..Limits::default() };
    let door = Door::open("never-reads", Setup { limits, ..Setup::default() });
    let (large, whole) = door.large_answer(1000);
    let mut other = door.knock();
    assert!(is_info(&ask(&mut other, &Request::Info)));
    let mut deaf = door.knock();
    let start = Instant::now();
    deaf.write_all(&large.repeat(20)).unwrap();
    let mut waits = Vec::new();
    while door.stats().timeouts == 0 {
        assert!(start.elapsed() < PATIENCE, "it is still being waited for");
        let asked = Instant::now();
        assert!(is_info(&ask(&mut other, &Request::Info)));
        waits.push(asked.elapsed());
        thread::sleep(Duration::from_millis(20));
    }
    let took = start.elapsed();
    let (middle, most, longest) = spread(waits);
    println!("given up after {took:?}; others meanwhile waited {middle:?}, 95% under {most:?}, {longest:?} at most");
    assert!(took >= IDLE, "given up after {took:?} already");
    assert!(took < 8 * IDLE);
    assert!(middle < Duration::from_millis(200) && longest < Duration::from_secs(2));
    door.wait_until_open(1);
    // It can still have what had been sent by then, and nothing more.
    let got = read_to_the_end(&mut deaf);
    assert!(got < 10 * whole.len(), "{got} bytes were sent to a client that did not read");
}

/// While it takes no answers, a client is not read from either, so it
/// cannot make the validator hold more and more for it.
#[test]
fn a_client_that_never_reads_can_only_send_so_much() {
    let door = Door::open("no-room", Setup::default());
    let (large, _) = door.large_answer(1000);
    let mut deaf = door.knock();
    deaf.set_write_timeout(Some(Duration::from_secs(1))).unwrap();
    let mut sent = 0;
    let most = 64 << 20;
    while sent < most {
        match deaf.write(&large[sent % large.len()..]) {
            Ok(count) => sent += count,
            Err(error) => {
                assert!(matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut), "{error}");
                break;
            }
        }
    }
    println!("{sent} bytes were taken from a client that did not read");
    assert!(sent < most, "everything was taken from a client that did not read");
    assert_eq!(door.stats().open, 1);
    // Hanging up in the middle of it all frees the place without any wait.
    let closed = Instant::now();
    drop(deaf);
    door.wait_until_open(0);
    assert!(closed.elapsed() < Duration::from_secs(5));
    assert_eq!(door.stats().timeouts, 0);
}

/// What counts is that it goes on reading, not how long an answer takes.
#[test]
fn a_slow_but_steady_reader_gets_every_byte() {
    let idle = 2 * IDLE;
    let door = Door::open("slow-reader", Setup { limits: Limits { idle, ..Limits::default() }, ..Setup::default() });
    let (large, whole) = door.large_answer(1000);
    let whole = framed_bytes(&whole);
    let answers = 3;
    let expected = whole.repeat(answers);
    let mut client = door.knock();
    client.write_all(&large.repeat(answers)).unwrap();
    // At this pace one answer takes half as long again as the idle time. The
    // last one is in the buffers between the two before it is read.
    let pace = whole.len() as f64 / (1.5 * idle.as_secs_f64());
    let slowly = 2 * whole.len();
    let mut got = Vec::with_capacity(expected.len());
    let mut piece = vec![0; 32 << 10];
    let start = Instant::now();
    while got.len() < expected.len() {
        let count = client.read(&mut piece).expect("a steady reader was given up");
        assert!(count > 0, "ended after {} of {} bytes", got.len(), expected.len());
        got.extend_from_slice(&piece[..count]);
        if got.len() < slowly {
            let due = start + Duration::from_secs_f64(got.len() as f64 / pace);
            thread::sleep(due.saturating_duration_since(Instant::now()));
        }
    }
    assert!(start.elapsed() > 2 * idle);
    assert!(got == expected, "what arrived is not what was sent");
    assert!(is_info(&ask(&mut client, &Request::Info)));
    assert_eq!(door.stats().timeouts, 0);
}

/// The system says there is room for more only once a good part of its
/// buffer is free, which takes a reader this slow longer than the idle time.
#[test]
fn a_reader_too_slow_to_empty_the_buffer_in_time_is_not_given_up() {
    let door = Door::open("slower", Setup { limits: Limits { idle: IDLE, ..Limits::default() }, ..Setup::default() });
    let (large, whole) = door.large_answer(1000);
    let expected = framed_bytes(&whole).repeat(6);
    let mut client = door.knock();
    client.write_all(&large.repeat(6)).unwrap();
    let mut got = Vec::with_capacity(expected.len());
    let mut piece = vec![0; 10_000];
    let start = Instant::now();
    while start.elapsed() < 4 * IDLE {
        let count = client.read(&mut piece).expect("a slow reader was given up");
        assert!(count > 0, "ended after {} of {} bytes", got.len(), expected.len());
        got.extend_from_slice(&piece[..count]);
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(door.stats().timeouts, 0);
    let read = got.len();
    got.resize(expected.len(), 0);
    client.read_exact(&mut got[read..]).expect("a slow reader was given up");
    assert!(got == expected, "what arrived is not what was sent");
}

#[test]
fn stopping_ends_every_connection_and_the_address_can_be_served_again() {
    let window = Duration::from_secs(10);
    let mut door = Door::open("stop", Setup { payers: 12, ..Setup::default() });
    let (large, _) = door.large_answer(1000);
    // Orders now wait for longer than anything here takes.
    door.node.take().unwrap().stop();
    door.setup.window = window;
    door.serve(TcpListener::bind(door.address).unwrap());
    for round in 0..3 {
        let mut clients = Vec::new();
        for i in 0..10 {
            let mut idle = door.knock();
            assert!(is_info(&ask(&mut idle, &Request::Info)));
            let mut inside = door.knock();
            inside.write_all(&large[..[2, 4, 1000][i % 3]]).unwrap();
            let mut answering = door.knock();
            answering.write_all(&large.repeat(5)).unwrap();
            assert_eq!(answering.peek(&mut [0]).unwrap(), 1);
            clients.extend([door.knock(), idle, inside, answering]);
            if round == 0 {
                let mut waiting = door.knock();
                waiting.write_all(&framed(&Request::SubmitOrder(door.payment(i + 1, 0)))).unwrap();
                clients.push(waiting);
            }
        }
        door.wait_until_open(clients.len());
        thread::sleep(Duration::from_millis(200));
        let start = Instant::now();
        door.node.take().unwrap().stop();
        let stopped = start.elapsed();
        // Clients still hold their ends of the old connections open.
        let listener = TcpListener::bind(door.address).expect("the address is free again");
        for client in &mut clients {
            read_to_the_end(client);
        }
        let ended = start.elapsed();
        println!("stopped in {stopped:?}, the last of {} connections ended after {ended:?}", clients.len());
        assert!(stopped < Duration::from_secs(2), "stopping took {stopped:?}");
        assert!(ended < Duration::from_secs(5), "the last connection ended after {ended:?}");
        door.serve(listener);
        assert!(is_info(&door.ask(&Request::Info)));
        assert_eq!(door.balance(1), START as i128 + 2, "it carries on where it stopped");
    }
}

#[test]
fn a_large_frame_of_junk_is_read_whole_and_answered() {
    let door = Door::open("large-junk", Setup::default());
    for size in [FREE_FRAME, FREE_FRAME + 1, 200 << 10, MAX_FRAME] {
        let mut client = door.knock();
        client.write_all(&framed_bytes(&vec![0xff; size])).unwrap();
        assert!(is_malformed(&answer(&mut client)), "{size} bytes of junk");
        ends_in_order(&mut client);
    }
}

/// Holds `most` frames of the largest size open from 127.0.0.1, which is as
/// many as it may, and sees what becomes of others.
fn holds_large_frames(door: &Door, most: usize) {
    // A real question of the largest size, about payments nobody made.
    let nobody = Hash32([0xee; 32]);
    let question = |bytes: usize| framed(&Request::Payments { epoch: 0, orders: vec![nobody; (bytes - 13) / 32] });
    let largest = question(MAX_FRAME);
    let answered = |client: &mut TcpStream| matches!(answer(client), Response::Payments(found) if found.is_empty());
    let (all_but_one, last) = largest.split_at(largest.len() - 1);
    let mut holding: Vec<TcpStream> = (0..most).map(|_| door.knock()).collect();
    for client in &mut holding {
        client.write_all(all_but_one).unwrap();
    }
    door.wait_until_read();
    for _ in 0..2 {
        let mut client = door.knock();
        // It is cut off while it is still sending.
        let _ = client.write_all(&largest);
        ends(&mut client);
    }
    // What anyone may send always has room, whatever is held open.
    let mut ordinary = door.knock();
    assert!(is_info(&ask(&mut ordinary, &Request::Info)));
    ordinary.write_all(&question(FREE_FRAME)).unwrap();
    assert!(answered(&mut ordinary));
    door.wait_until_open(most + 1);
    // Nothing that was let in is cut off for it. Once a frame is dealt with
    // there is room for the next, again and again.
    holding[0].write_all(last).unwrap();
    assert!(answered(&mut holding[0]));
    for _ in 0..3 {
        ordinary.write_all(&largest).unwrap();
        assert!(answered(&mut ordinary));
    }
    // One that hangs up inside its frame gives its room back too.
    drop(holding.pop());
    door.wait_until_open(most);
    let mut both = [door.knock(), door.knock()];
    for client in &mut both {
        client.write_all(all_but_one).unwrap();
    }
    door.wait_until_read();
    for client in &mut both {
        client.write_all(last).unwrap();
        assert!(answered(client));
    }
    assert_eq!(door.stats().timeouts, 0);
}

#[test]
fn an_address_may_hold_two_of_the_largest_frames_open_and_no_more() {
    holds_large_frames(&Door::open("large-frames", Setup::default()), 2);
}

#[test]
fn a_validators_address_may_hold_four_of_the_largest_frames_open_and_no_more() {
    holds_large_frames(&Door::open("validators-frames", Setup { from_a_validator: true, ..Setup::default() }), 4);
}

/// Past the limits wallets are held to, a validator's address is let in for
/// what validators ask each other. What it opens with shows which it is.
#[test]
fn past_the_limits_a_validators_address_has_to_open_as_a_validator_does() {
    let limits = Limits { total: 1, ..Limits::default() };
    let door = Door::open("held", Setup { limits, from_a_validator: true, ..Setup::default() });
    let checkpoints = Request::Checkpoints { from: u64::MAX, max: 0 };
    let mut within = door.knock();
    door.wait_until_open(1);

    // Whoever opens as a validator does may ask anything from then on.
    let mut validator = door.knock();
    validator.write_all(&[framed(&checkpoints), framed(&Request::Info)].concat()).unwrap();
    assert!(matches!(answer(&mut validator), Response::Checkpoints(_)));
    assert!(is_info(&answer(&mut validator)));
    assert!(is_info(&ask(&mut validator, &Request::Info)));

    // Whoever opens as a wallet does is closed unanswered, whatever it has
    // asked after that.
    let mut wallet = door.knock();
    wallet.write_all(&[framed(&Request::Info), framed(&checkpoints)].concat()).unwrap();
    ends(&mut wallet);
    wait_until("it is counted", || door.stats().wallet_probe_refused == 1);
    door.wait_until_open(2);
    // Junk is answered as it is from anyone.
    let mut junk = door.knock();
    junk.write_all(&framed_bytes(b"junk")).unwrap();
    assert!(is_malformed(&answer(&mut junk)));
    ends_in_order(&mut junk);
    door.wait_until_open(2);

    // The one that came while there was room was never held to this, and one
    // that came when there was none still is once there is.
    let mut late = door.knock();
    door.wait_until_open(3);
    assert!(is_info(&ask(&mut within, &Request::Info)));
    drop((within, validator));
    door.wait_until_open(1);
    late.write_all(&framed(&Request::Info)).unwrap();
    ends(&mut late);
    door.wait_until_open(0);
    let counted = ConnectionStats { peak: 3, wallet_probe_refused: 2, ..ConnectionStats::default() };
    assert_eq!(door.stats(), counted);
}

/// Asks for `Info` for a while, over one connection and over a new one each
/// time, and prints and returns how long the answers took.
fn waits_meanwhile(door: &Door, what: &str, during: Duration) -> [(Duration, Duration, Duration); 2] {
    let mut kept = door.knock();
    let (mut over_one, mut over_new) = (Vec::new(), Vec::new());
    let start = Instant::now();
    while start.elapsed() < during {
        let asked = Instant::now();
        assert!(is_info(&ask(&mut kept, &Request::Info)));
        over_one.push(asked.elapsed());
        let asked = Instant::now();
        assert!(is_info(&door.ask(&Request::Info)));
        over_new.push(asked.elapsed());
        thread::sleep(Duration::from_millis(10));
    }
    let times = [spread(over_one), spread(over_new)];
    for (over, (middle, most, longest)) in ["one connection", "new connections"].iter().zip(&times) {
        println!("{what}: Info over {over} took {middle:?}, 95% under {most:?}, {longest:?} at most");
    }
    times
}

/// Every vote in these certificates has to be looked at, and none is real.
#[test]
fn hundreds_of_connections_sending_false_certificates_keep_nobody_waiting_long() {
    const SEATS: usize = 33;
    const SENDERS: usize = 240;
    let door = Door::open("false-votes", Setup { seats: SEATS, ..Setup::default() });
    let quiet = waits_meanwhile(&door, "before", Duration::from_millis(300));
    let votes = (0..SEATS as u16)
        .map(|validator| Vote {
            validator,
            batch_path: merkle::Path { index: 0, siblings: Vec::new() },
            signature: TreeSignature {
                leaf: 5,
                ots: ots::Signature { pub_seed: [1; ots::N], chains: [[2; ots::N]; ots::CHAINS] },
                path: vec![Hash32([3; 32]); door.key.height as usize],
            },
        })
        .collect();
    let certificate = Certificate::new(0, &door.payment(0, 1), votes);
    let costly = [framed(&Request::SubmitCertificate(certificate.clone())), framed(&Request::Confirm(certificate))];
    let (stop, refused) = (AtomicBool::new(false), AtomicU64::new(0));
    let clients: Vec<TcpStream> = (0..SENDERS).map(|_| door.knock()).collect();
    let (times, during) = thread::scope(|scope| {
        for (i, mut client) in clients.into_iter().enumerate() {
            let (costly, stop, refused) = (&costly[i % 2], &stop, &refused);
            scope.spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    client.write_all(costly).unwrap();
                    assert!(matches!(answer(&mut client), Response::Invalid(_)));
                    refused.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
        let _stop = StopsOnDrop(&stop);
        let start = Instant::now();
        let times = waits_meanwhile(&door, "under false certificates", Duration::from_secs(3));
        (times, start.elapsed())
    });
    let refused = refused.into_inner();
    println!("{refused} false certificates were refused, {:.0} a second", refused as f64 / during.as_secs_f64());
    assert!(refused >= SENDERS as u64, "each of them had an answer");
    for (middle, _, longest) in quiet.into_iter().chain(times) {
        assert!(middle < Duration::from_secs(1) && longest < Duration::from_secs(5));
    }
    assert_eq!(door.balance(0), START as i128);
}

/// Sets its flag when dropped, panicking or not, so that the threads a test
/// started stop with the test.
struct StopsOnDrop<'a>(&'a AtomicBool);

impl Drop for StopsOnDrop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// A few shares are checked at a time, and the rest wait up to a second for
/// their turn. Nobody else waits with them.
#[test]
#[cfg(feature = "randomx")]
fn hundreds_of_shares_waiting_to_be_checked_keep_nobody_waiting_long() {
    const SENDERS: usize = 200;
    let door = Door::open("false-shares", Setup { randomx: true, ..Setup::default() });
    let account = door.payers[0].account;
    let share = |nonce| Request::SubmitShare(orien_ledger::close::Share { account, nonce });
    // The first check is slow: it makes the epoch's cache.
    assert!(matches!(door.ask(&share(u64::MAX)), Response::Invalid(_)));
    let mut clients: Vec<TcpStream> = (0..SENDERS).map(|_| door.knock()).collect();
    let start = Instant::now();
    // Several each, so that they go on for long enough to measure.
    for (i, client) in clients.iter_mut().enumerate() {
        client.write_all(&(0..3).flat_map(|n| framed(&share((3 * i + n) as u64))).collect::<Vec<u8>>()).unwrap();
    }
    let times = waits_meanwhile(&door, "with shares waiting", Duration::from_secs(1));
    let mut checked = 0;
    for client in &mut clients {
        for _ in 0..3 {
            match answer(client) {
                Response::Invalid(why) => {
                    assert_eq!(why, "not a work share for this epoch");
                    checked += 1;
                }
                Response::Unavailable(why) => assert!(why.starts_with("busy checking shares"), "{why}"),
                other => panic!("unexpected answer: {other:?}"),
            }
        }
    }
    println!("{checked} of {} shares were checked in {:?}", 3 * SENDERS, start.elapsed());
    assert!(checked > 0);
    for (middle, _, longest) in times {
        assert!(middle < Duration::from_millis(500) && longest < Duration::from_secs(3));
    }
}

/// A share known to be false is refused at once, without a wait for
/// anything. Clients that send such requests without a pause, and read every
/// answer, always have more to do for whoever serves them.
#[test]
#[cfg(feature = "randomx")]
fn clients_that_never_pause_keep_nobody_waiting_long() {
    for greedy in [1, 8] {
        let mut door = Door::open("greedy", Setup { randomx: true, ..Setup::default() });
        let account = door.payers[0].account;
        let share = Request::SubmitShare(orien_ledger::close::Share { account, nonce: 1 });
        assert!(matches!(door.ask(&share), Response::Invalid(_)));
        let many = framed(&share).repeat(500);
        let answers = Arc::new(AtomicU64::new(0));
        let clients: Vec<_> = (0..greedy)
            .flat_map(|_| {
                let mut sending = door.knock();
                let mut reading = sending.try_clone().unwrap();
                let (many, answers) = (many.clone(), answers.clone());
                [
                    thread::spawn(move || while sending.write_all(&many).is_ok() {}),
                    thread::spawn(move || {
                        while let Ok(Some(_)) = read_frame(&mut reading) {
                            answers.fetch_add(1, Ordering::Relaxed);
                        }
                    }),
                ]
            })
            .collect();
        wait_until("they are being answered", || answers.load(Ordering::Relaxed) > 1000);
        let times = waits_meanwhile(&door, &format!("beside {greedy} that never pause"), Duration::from_secs(1));
        for (middle, _, longest) in times {
            assert!(middle < Duration::from_millis(500) && longest < Duration::from_secs(3));
        }
        println!("they had {} answers", answers.load(Ordering::Relaxed));
        // Nor do they keep the validator from stopping.
        let start = Instant::now();
        door.node.take().unwrap().stop();
        assert!(start.elapsed() < Duration::from_secs(3), "stopped only after {:?}", start.elapsed());
        clients.into_iter().for_each(|client| client.join().unwrap());
    }
}

/// The validator gathers orders for a while and answers them together, so
/// all of these wait at the same time. That must not take one turn after
/// another, nor keep anyone else from an answer.
#[test]
fn two_hundred_payments_at_once_all_go_through() {
    const CLIENTS: usize = 200;
    let window = Duration::from_millis(1500);
    let door = Door::open("crowd", Setup { payers: CLIENTS + 1, window, ..Setup::default() });
    let orders: Vec<SignedOrder> = (0..CLIENTS).map(|payer| door.payment(payer, CLIENTS)).collect();
    let mut clients: Vec<TcpStream> = (0..CLIENTS).map(|_| door.knock()).collect();
    let mut other = door.knock();
    door.rest();
    let start = Instant::now();
    for (client, order) in clients.iter_mut().zip(&orders) {
        client.write_all(&framed(&Request::SubmitOrder(order.clone()))).unwrap();
    }
    assert!(is_info(&ask(&mut other, &Request::Info)));
    let asked = start.elapsed();
    assert!(asked < window, "Info waited {asked:?}, as long as the orders");
    let certificates: Vec<Certificate> =
        clients.iter_mut().zip(&orders).map(|(client, order)| certificate(order, answer(client))).collect();
    let voted = start.elapsed();
    for (client, certificate) in clients.iter_mut().zip(certificates) {
        client.write_all(&framed(&Request::Confirm(certificate))).unwrap();
    }
    for client in &mut clients {
        assert!(matches!(answer(client), Response::Confirmed(_)));
    }
    let confirmed = start.elapsed();
    println!("Info after {asked:?}, {CLIENTS} votes after {voted:?}, {CLIENTS} confirmations after {confirmed:?}");
    assert!(confirmed < 6 * window, "they waited one after another");
    assert_eq!(door.balance(CLIENTS), (START as usize + 2 * CLIENTS) as i128);
}
