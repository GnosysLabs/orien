//! A crowd of mining machines, to see how many connections one validator
//! holds and how fast it stays with them. Only for throwaway validators on
//! this computer: it refuses any address outside 127.0.0.0/8. `crowd.py`,
//! next to this file, starts such a validator, sends the crowd and measures
//! the validator meanwhile.
//!
//!     cargo run --release -p orien-net --example crowd -- --to 127.0.0.1:7001 --connections 9000
//!
//! Each connection does what `orien mine` does with the one it keeps to a
//! validator (`miner::run_adjustable`): it asks for the checkpoints after its
//! epoch every five seconds, and gives up on an answer after five. One that
//! was lost or turned away is opened again at its next turn. The turns are
//! spread evenly, so the validator has the same to do at every moment.
//!
//! It goes through three stages: opening every connection, quiet, and asking.
//! Every five seconds it prints a line, and the last line is all of it as
//! JSON. A connection counts as open once it has had an answer.
//!
//! One process may have some 20,000 files open, so a larger crowd takes
//! several, each with a `--first-source` of its own (127.1.0.1, 127.2.0.1).

use anyhow::{Context, Result, anyhow, bail};
use orien_crypto::keytree::TreeSignature;
use orien_crypto::{Hash32, merkle, ots};
use orien_ledger::close::Share;
use orien_ledger::{Certificate, Kind, Order, Signature, Vote};
use orien_net::wire::{CHECKPOINTS_PAGE, NodeInfo, Request, Response, write_frame};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpSocket, TcpStream};
use tokio::sync::{Semaphore, watch};
use tokio::time::{Instant, sleep, sleep_until, timeout};

const USAGE: &str = "crowd --to 127.0.0.1:PORT --connections N, and if need be:
  --sources N          how many addresses to come from (one for every 200 connections)
  --first-source A     the first of them (127.1.0.1); the rest follow it
  --rate N             connections opened a second (1000; 0 opens them all at once)
  --quiet SECONDS      how long they stay silent once all are open (0; a validator hangs up after 30)
  --hold SECONDS       how long they then keep asking (60)
  --every SECONDS      from one request of a connection to its next (5; 0 asks again at once)
  --wait SECONDS       how long to wait for a connection or an answer (5)
  --false-shares PERCENT, --false-votes PERCENT, --junk PERCENT
                       how many of the requests are made up: work shares that do not count,
                       certificates with 33 false votes, bytes that are no request at all";

/// From one printed line to the next.
const LINE: Duration = Duration::from_secs(5);
/// How long a connection that failed waits at least before it tries again.
const AGAIN: Duration = Duration::from_secs(1);
/// The votes of a false certificate: as many as a network has validators at
/// most. A validator refuses more than its own network has without a look.
const VOTES: u16 = 33;

struct Options {
    to: SocketAddr,
    connections: usize,
    sources: usize,
    first_source: Ipv4Addr,
    rate: f64,
    quiet: Duration,
    hold: Duration,
    every: Duration,
    wait: Duration,
    false_shares: f64,
    false_votes: f64,
    junk: f64,
}

fn options() -> Result<Options> {
    let mut given = HashMap::new();
    let mut words = std::env::args().skip(1);
    while let Some(word) = words.next() {
        let name = word.strip_prefix("--").ok_or_else(|| anyhow!("'{word}' is no option\n{USAGE}"))?;
        given.insert(name.to_string(), words.next().ok_or_else(|| anyhow!("--{name} needs a value\n{USAGE}"))?);
    }
    let to: SocketAddr = given.remove("to").context(USAGE)?.parse().context("--to takes an address and port")?;
    let first_source = given.remove("first-source").unwrap_or("127.1.0.1".into()).parse::<Ipv4Addr>()?;
    if !to.ip().is_loopback() || !first_source.is_loopback() {
        bail!("this is for validators on this computer only: both addresses must be in 127.0.0.0/8");
    }
    let mut number = |name: &str, usual: f64| match given.remove(name) {
        Some(text) => match text.parse::<f64>() {
            Ok(number) if number >= 0.0 && number.is_finite() => Ok(number),
            _ => Err(anyhow!("--{name} takes a number, not '{text}'")),
        },
        None => Ok(usual),
    };
    let connections = number("connections", 0.0)? as usize;
    let options = Options {
        to,
        connections,
        sources: (number("sources", connections.div_ceil(200) as f64)? as usize).max(1),
        first_source,
        rate: number("rate", 1000.0)?,
        quiet: Duration::from_secs_f64(number("quiet", 0.0)?),
        hold: Duration::from_secs_f64(number("hold", 60.0)?),
        every: Duration::from_secs_f64(number("every", 5.0)?),
        wait: Duration::from_secs_f64(number("wait", 5.0)?),
        false_shares: number("false-shares", 0.0)?,
        false_votes: number("false-votes", 0.0)?,
        junk: number("junk", 0.0)?,
    };
    match given.keys().next() {
        Some(name) => bail!("there is no --{name}\n{USAGE}"),
        None if connections == 0 => bail!("--connections is missing\n{USAGE}"),
        None => Ok(options),
    }
}

/// How long things took, counted in steps of 2%.
#[derive(Default)]
struct Times {
    steps: Vec<u64>,
    longest: Duration,
}

impl Times {
    const FINENESS: f64 = 50.0;

    fn add(&mut self, took: Duration) {
        let step = ((took.as_micros().max(1) as f64).ln() * Times::FINENESS) as usize;
        if self.steps.len() <= step {
            self.steps.resize(step + 1, 0);
        }
        self.steps[step] += 1;
        self.longest = self.longest.max(took);
    }

    fn merge(&mut self, other: &Times) {
        self.steps.resize(self.steps.len().max(other.steps.len()), 0);
        for (mine, theirs) in self.steps.iter_mut().zip(&other.steps) {
            *mine += theirs;
        }
        self.longest = self.longest.max(other.longest);
    }

    fn count(&self) -> u64 {
        self.steps.iter().sum()
    }

    /// The milliseconds that `part` of them took at most.
    fn within(&self, part: f64) -> f64 {
        let longest = self.longest.as_secs_f64() * 1000.0;
        let mut left = (self.count() as f64 * part).ceil() as u64;
        for (step, count) in self.steps.iter().enumerate() {
            if *count >= left {
                return (((step as f64 + 0.5) / Times::FINENESS).exp() / 1000.0).min(longest);
            }
            left -= count;
        }
        0.0
    }

    fn json(&self) -> Value {
        let short = |ms: f64| (ms * 1000.0).round() / 1000.0;
        json!({
            "count": self.count(),
            "median_ms": short(self.within(0.5)),
            "p99_ms": short(self.within(0.99)),
            "max_ms": short(self.longest.as_secs_f64() * 1000.0),
        })
    }
}

impl std::fmt::Display for Times {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:.1}/{:.1}/{:.1}", self.within(0.5), self.within(0.99), self.longest.as_secs_f64() * 1000.0)
    }
}

/// What happened over some time.
#[derive(Default)]
struct Tally {
    /// Closed by the validator before it answered anything.
    refused: u64,
    /// No connection at all, or not in time.
    failed: u64,
    /// Closed by the validator after it had answered.
    lost: u64,
    /// No answer in time.
    late: u64,
    /// Requests of a mining machine that got their answer, and those that
    /// got another, such as that the validator is busy.
    answered: u64,
    wrong: u64,
    /// Made up requests that were turned down, and those that were not.
    turned_down: u64,
    believed: u64,
    /// From opening a connection to its first answer.
    opened: Times,
    /// From a request on an open connection to its answer.
    answers: Times,
    /// The same for made up requests.
    made_up: Times,
    /// From opening a connection to the answer to `Info`, once a second: the
    /// time a wallet has to wait. `no_info` are those that got none.
    info: Times,
    no_info: u64,
}

impl Tally {
    fn merge(&mut self, other: &Tally) {
        self.refused += other.refused;
        self.failed += other.failed;
        self.lost += other.lost;
        self.late += other.late;
        self.answered += other.answered;
        self.wrong += other.wrong;
        self.turned_down += other.turned_down;
        self.believed += other.believed;
        self.opened.merge(&other.opened);
        self.answers.merge(&other.answers);
        self.made_up.merge(&other.made_up);
        self.info.merge(&other.info);
        self.no_info += other.no_info;
    }

    /// What there is to say of these `seconds`, leaving out what did not happen.
    fn line(&self, seconds: f64) -> String {
        let mut line = String::new();
        for (what, times) in
            [("opened", &self.opened), ("answered", &self.answers), ("made up", &self.made_up), ("Info", &self.info)]
        {
            if times.count() > 0 {
                line += &format!("  {what} {:.0}/s in {times} ms", times.count() as f64 / seconds);
            }
        }
        for (what, count) in [
            ("refused", self.refused),
            ("failed", self.failed),
            ("lost", self.lost),
            ("late", self.late),
            ("wrong", self.wrong),
            ("believed", self.believed),
            ("no Info", self.no_info),
        ] {
            if count > 0 {
                line += &format!("  {what} {count}");
            }
        }
        line
    }

    fn json(&self, seconds: f64, open: usize) -> Value {
        json!({
            "seconds": (seconds * 10.0).round() / 10.0,
            "open_at_end": open,
            "refused": self.refused,
            "failed": self.failed,
            "lost": self.lost,
            "late": self.late,
            "answered": self.answered,
            "wrong": self.wrong,
            "turned_down": self.turned_down,
            "believed": self.believed,
            "opened": self.opened.json(),
            "answers": self.answers.json(),
            "made_up": self.made_up.json(),
            "info": self.info.json(),
            "no_info": self.no_info,
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Checkpoints,
    FalseShare,
    FalseVotes,
    Junk,
}

struct Crowd {
    options: Options,
    info: NodeInfo,
    certificate: Certificate,
    open: AtomicUsize,
    tally: Mutex<Tally>,
    /// Gains one for each connection that was tried a first time.
    tried: Semaphore,
    /// When the asking began.
    asking: watch::Sender<Option<Instant>>,
}

impl Crowd {
    /// What a connection asks at its next turn.
    fn pick(&self) -> Ask {
        let options = &self.options;
        let at = (random() % 10_000) as f64 / 100.0;
        if at < options.false_votes {
            Ask::FalseVotes
        } else if at < options.false_votes + options.false_shares {
            Ask::FalseShare
        } else if at < options.false_votes + options.false_shares + options.junk {
            Ask::Junk
        } else {
            Ask::Checkpoints
        }
    }

    /// A made up request is never the same twice: a validator remembers the
    /// shares it has checked.
    fn frame(&self, ask: Ask, epoch: u64) -> Vec<u8> {
        framed(&match ask {
            Ask::Checkpoints => Request::Checkpoints { from: epoch, max: CHECKPOINTS_PAGE },
            Ask::FalseShare => Request::SubmitShare(Share { account: somebody(), nonce: random() }),
            Ask::FalseVotes => {
                let mut certificate = self.certificate.clone();
                certificate.epoch = epoch;
                certificate.order.from = somebody();
                Request::Confirm(certificate)
            }
            Ask::Junk => return [&8u32.to_le_bytes()[..], &[0xff; 8]].concat(),
        })
    }

    /// Asks once, on a new connection if there is none.
    async fn turn(&self, place: usize, stream: &mut Option<TcpStream>, ask: Ask, epoch: &mut u64) {
        let frame = self.frame(ask, *epoch);
        let began = Instant::now();
        let fresh = stream.is_none();
        if fresh {
            match connect(&self.options, place % self.options.sources).await {
                Ok(new) => *stream = Some(new),
                Err(_) => {
                    self.tally.lock().unwrap().failed += 1;
                    return;
                }
            }
        }
        let answer = exchange(stream.as_mut().expect("opened above"), &frame, self.options.wait).await;
        let took = began.elapsed();
        // Junk ends the connection, as it should.
        if answer.is_err() || ask == Ask::Junk {
            *stream = None;
        }
        match (fresh, stream.is_some()) {
            (true, true) => _ = self.open.fetch_add(1, Ordering::Relaxed),
            (false, false) => _ = self.open.fetch_sub(1, Ordering::Relaxed),
            _ => {}
        }
        let mut tally = self.tally.lock().unwrap();
        match answer {
            Ok(answer) if ask == Ask::Checkpoints => {
                match borsh::from_slice(&answer) {
                    Ok(Response::Checkpoints(checkpoints)) => {
                        *epoch += checkpoints.len() as u64;
                        tally.answered += 1;
                    }
                    _ => tally.wrong += 1,
                }
                if fresh { &mut tally.opened } else { &mut tally.answers }.add(took);
            }
            Ok(answer) => {
                match borsh::from_slice(&answer) {
                    Ok(Response::Invalid(_) | Response::Unavailable(_)) => tally.turned_down += 1,
                    _ => tally.believed += 1,
                }
                tally.made_up.add(took);
            }
            Err(error) if error.kind() == io::ErrorKind::TimedOut => tally.late += 1,
            Err(_) if fresh => tally.refused += 1,
            Err(_) => tally.lost += 1,
        }
    }

    /// Waits for `moment`, noticing if the validator hangs up before it.
    async fn rest(&self, stream: &mut Option<TcpStream>, moment: impl Future<Output = ()>) {
        tokio::pin!(moment);
        if let Some(open) = stream {
            let mut byte = [0];
            // No answer is due, so whatever comes is the end.
            tokio::select! {
                _ = &mut moment => return,
                _ = open.read(&mut byte) => {}
            }
            *stream = None;
            self.open.fetch_sub(1, Ordering::Relaxed);
            self.tally.lock().unwrap().lost += 1;
        }
        moment.await;
    }

    /// One mining machine, until the program ends.
    async fn machine(self: Arc<Crowd>, place: usize) {
        let options = &self.options;
        let mut asking = self.asking.subscribe();
        let (mut stream, mut epoch) = (None, self.info.epoch);
        if options.rate > 0.0 {
            sleep(Duration::from_secs_f64(place as f64 / options.rate)).await;
        }
        self.turn(place, &mut stream, Ask::Checkpoints, &mut epoch).await;
        self.tried.add_permits(1);
        self.rest(&mut stream, async { _ = asking.wait_for(Option::is_some).await }).await;
        let began = asking.borrow().unwrap_or_else(Instant::now);
        let mut due = began + options.every.mul_f64(place as f64 / options.connections as f64);
        loop {
            self.rest(&mut stream, sleep_until(due)).await;
            self.turn(place, &mut stream, self.pick(), &mut epoch).await;
            due = (due + options.every).max(Instant::now());
            if stream.is_none() {
                due = due.max(Instant::now() + AGAIN);
            }
        }
    }

    /// Once a second, what a wallet does first. From an address of its own,
    /// so that no limit on connections from one address gets in the way.
    async fn wallet(self: Arc<Crowd>) {
        let mut seconds = tokio::time::interval(Duration::from_secs(1));
        seconds.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            seconds.tick().await;
            let began = Instant::now();
            let answer = info(&self.options).await;
            let mut tally = self.tally.lock().unwrap();
            match answer {
                Ok(_) => tally.info.add(began.elapsed()),
                Err(_) => tally.no_info += 1,
            }
        }
    }

    /// Prints a line every five seconds until `end`, and gives what happened.
    async fn watch(&self, stage: &str, end: impl Future<Output = ()>) -> Value {
        println!("{stage}");
        let began = Instant::now();
        let mut all = Tally::default();
        tokio::pin!(end);
        loop {
            let since = Instant::now();
            let over = timeout(LINE, &mut end).await.is_ok();
            let now = std::mem::take(&mut *self.tally.lock().unwrap());
            let open = self.open.load(Ordering::Relaxed);
            println!("{:5.0} s  open {open}{}", began.elapsed().as_secs_f64(), now.line(since.elapsed().as_secs_f64()));
            all.merge(&now);
            if over {
                return all.json(began.elapsed().as_secs_f64(), open);
            }
        }
    }
}

fn random() -> u64 {
    getrandom::u64().expect("the system gives random numbers")
}

fn somebody() -> Hash32 {
    let mut id = [0; 32];
    getrandom::fill(&mut id).expect("the system gives random numbers");
    Hash32(id)
}

/// A certificate that only checking its signatures tells from a good one.
/// `height` is that of the validators' key trees: a signature for another
/// height is refused without a look.
fn false_certificate(height: usize) -> Certificate {
    let ots = ots::Signature { pub_seed: [1; ots::N], chains: [[1; ots::N]; ots::CHAINS] };
    let signature = TreeSignature { leaf: 0, ots: ots.clone(), path: vec![Hash32([1; 32]); height] };
    let path = merkle::Path { index: 0, siblings: Vec::new() };
    let vote = |validator| Vote { validator, batch_path: path.clone(), signature: signature.clone() };
    let order = Order {
        kind: Kind::Payment,
        from: somebody(),
        seq: 0,
        to: somebody(),
        amount: 1,
        max_fee: 1,
        next_key: somebody(),
        spare: somebody(),
    };
    Certificate { epoch: 0, order, signature: Signature::Key(ots), votes: (0..VOTES).map(vote).collect() }
}

fn framed(request: &Request) -> Vec<u8> {
    let mut frame = Vec::new();
    write_frame(&mut frame, &borsh::to_vec(request).expect("a request can be written")).expect("it fits a frame");
    frame
}

/// Opens a connection from the source address with this number.
async fn connect(options: &Options, source: usize) -> io::Result<TcpStream> {
    let from = Ipv4Addr::from(u32::from(options.first_source) + source as u32);
    let socket = TcpSocket::new_v4()?;
    socket.bind((from, 0).into())?;
    let stream = timeout(options.wait, socket.connect(options.to)).await??;
    stream.set_nodelay(true)?;
    Ok(stream)
}

/// Sends a request and gives the answer, undecoded: a `Response` is
/// kilobytes large, and every connection would keep room for one.
async fn exchange(stream: &mut TcpStream, frame: &[u8], wait: Duration) -> io::Result<Vec<u8>> {
    timeout(wait, async {
        stream.write_all(frame).await?;
        let length = stream.read_u32_le().await?;
        let mut answer = vec![0; length as usize];
        stream.read_exact(&mut answer).await?;
        Ok(answer)
    })
    .await?
}

/// Asks the validator about itself, over a fresh connection.
async fn info(options: &Options) -> io::Result<NodeInfo> {
    let mut stream = connect(options, options.sources).await?;
    let answer = exchange(&mut stream, &framed(&Request::Info), options.wait).await?;
    match borsh::from_slice(&answer)? {
        Response::Info(info) => Ok(info),
        _ => Err(io::Error::other("another answer than asked for")),
    }
}

#[tokio::main(worker_threads = 2)]
async fn main() -> Result<()> {
    let options = options()?;
    let info = info(&options).await.context("the validator does not answer")?;
    println!(
        "{} connections from {} addresses to {}, in epoch {}. Times are median/99%/longest.",
        options.connections, options.sources, info.name, info.epoch
    );
    let (connections, quiet, hold) = (options.connections, options.quiet, options.hold);
    let crowd = Arc::new(Crowd {
        certificate: false_certificate(info.keys_total.trailing_zeros() as usize),
        options,
        info,
        open: AtomicUsize::new(0),
        tally: Mutex::default(),
        tried: Semaphore::new(0),
        asking: watch::Sender::new(None),
    });
    for place in 0..connections {
        tokio::spawn(crowd.clone().machine(place));
    }
    tokio::spawn(crowd.clone().wallet());
    let opening = crowd.watch("opening", async { _ = crowd.tried.acquire_many(connections as u32).await }).await;
    let silent = crowd.watch("quiet", sleep(quiet)).await;
    crowd.asking.send_replace(Some(Instant::now()));
    let asking = crowd.watch("asking", sleep(hold)).await;
    println!("{}", json!({ "connections": connections, "opening": opening, "quiet": silent, "asking": asking }));
    Ok(())
}
