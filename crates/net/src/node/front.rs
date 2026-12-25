//! The validator's front door: every connection others open to it.
//!
//! A few threads, the workers, look after all of them together. A
//! connection that is only waiting, as nearly all of them are at any
//! moment, takes a few hundred bytes and no thread. What takes a processor
//! for a while, such as checking signatures, never runs on a worker, where
//! it would hold up everyone else: it goes to threads of its own, a few at
//! a time, in turns shared out by address (`Processors`).

use super::{Shared, between_validators};
use crate::wire::{Arriving, FrameHold, Request, Response, framed, sender_of};
use orien_ledger::work::spare_cores;
use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::{IpAddr, TcpListener};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::net::TcpStream;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::oneshot;
use tokio::task::coop::consume_budget;
use tokio::task::yield_now;
use tokio::time::{sleep, timeout};

/// How many connections may wait at the door to be taken in. The system's
/// usual 128 fill up at once when every miner comes back after a restart,
/// and whoever finds no room tries again only a second or more later.
const WAITING_AT_THE_DOOR: i32 = 4096;

/// The most bytes taken from a connection in one go. A longer request is
/// read on another thread: one of 128 kB can unfold into megabytes.
const PIECE: usize = 16 << 10;

/// The most bytes handed to a connection in one go.
const HANDFUL: usize = 256 << 10;

/// Writing to a connection the other end has closed is an error here, and
/// not a signal: `orien` leaves that signal on, and it ends the program.
/// The standard library sees to it in every write but the one in `send`.
#[cfg(target_os = "linux")]
const NO_SIGNAL: i32 = libc::MSG_NOSIGNAL;
#[cfg(not(target_os = "linux"))]
const NO_SIGNAL: i32 = 0;

/// The workers. Looking after a connection takes them microseconds at a
/// time, so a few are enough however many connections there are.
///
/// Nothing may keep one busy for long without a pause (`yield_now`): the
/// one that hears of new bytes and connections may be that one, and then
/// nobody does until it pauses.
///
/// Dropping them ends every connection. It returns once they are gone, so
/// that the address is free again, or after a few seconds.
pub(super) struct Workers(Option<Runtime>);

impl Workers {
    pub(super) fn start(name: &str) -> io::Result<Workers> {
        let count = thread::available_parallelism().map_or(2, |n| n.get()).clamp(2, 4);
        let mut builder = Builder::new_multi_thread();
        builder.worker_threads(count).thread_name(format!("{name}-worker")).enable_all();
        Ok(Workers(Some(builder.build()?)))
    }
}

impl std::ops::Deref for Workers {
    type Target = Runtime;

    fn deref(&self) -> &Runtime {
        self.0.as_ref().expect("it is there until dropped")
    }
}

impl Drop for Workers {
    fn drop(&mut self) {
        let Some(runtime) = self.0.take() else { return };
        // On a thread of its own, since whoever stops a validator may itself
        // be running on workers like these, which must never wait.
        let stopping = move || runtime.shutdown_timeout(Duration::from_secs(5));
        if let Ok(stopping) = thread::Builder::new().spawn(stopping) {
            let _ = stopping.join();
        }
    }
}

/// A connection's place among those the limits allow, given back when
/// dropped, however the connection ended.
struct Place {
    shared: Arc<Shared>,
    from: IpAddr,
}

impl Drop for Place {
    fn drop(&mut self) {
        self.shared.admission().release(self.from);
    }
}

/// Hands `listener` over to the workers.
pub(super) fn listen(listener: TcpListener, workers: &Workers) -> io::Result<tokio::net::TcpListener> {
    // It works with the shorter queue too, if the system refuses this one.
    let _ = socket2::SockRef::from(&listener).listen(WAITING_AT_THE_DOOR);
    listener.set_nonblocking(true)?;
    let _workers = workers.enter();
    tokio::net::TcpListener::from_std(listener)
}

/// Takes connections in for as long as the validator runs.
pub(super) async fn accept(listener: tokio::net::TcpListener, shared: Arc<Shared>) {
    while !shared.stopping.load(Ordering::SeqCst) {
        let (stream, from) = match listener.accept().await {
            // An address of the old kind seen through a new-style socket is
            // the same address, and may be a validator's.
            Ok((stream, from)) => (stream, from.ip().to_canonical()),
            Err(_) => {
                shared.admission().stats.accept_errors += 1;
                sleep(Duration::from_millis(20)).await;
                continue;
            }
        };
        // The other validators are held to a limit of their own, and not to
        // the total: a flood from elsewhere must not cut them off.
        let validator = shared.is_validator(from);
        // Only for what validators say to each other, though. When a wallet
        // would be turned away, a validator's address asking what wallets
        // ask is turned away too: that is how other validators check that
        // wallets can reach this one, and a check that is let in where
        // wallets are not proves nothing.
        let (admitted, held) = {
            let mut admission = shared.admission();
            let held = validator && admission.turns_away_newcomers();
            (admission.admit(from, validator), held)
        };
        // Dropping the stream of one that is not admitted closes it.
        if admitted {
            let place = Place { shared: shared.clone(), from };
            tokio::spawn(serve(place, stream, validator, held));
        }
    }
}

/// Serves one connection. `held` is one from a validator's address that
/// would have been turned away as a wallet's: it is served only if it opens
/// with something validators ask each other. Large frames from a validator's
/// address are counted against that address's own room, not against the room
/// there is for others'.
async fn serve(place: Place, stream: TcpStream, validator: bool, held: bool) {
    let _ = stream.set_nodelay(true);
    if let Err(error) = serve_requests(&stream, &place, validator, held).await
        && error.kind() == io::ErrorKind::TimedOut
    {
        place.shared.admission().stats.timeouts += 1;
    }
    // Closed first, so that no more are ever open than are counted.
    drop(stream);
    drop(place);
}

async fn serve_requests(stream: &TcpStream, place: &Place, validator: bool, mut held: bool) -> io::Result<()> {
    let Place { shared, from } = place;
    let frames = if validator { &shared.validator_frames } else { &shared.frames };
    let mut read_ahead = Vec::new();
    loop {
        // Some requests are answered without any wait. Whoever sends one
        // after the other must not have a worker to itself.
        yield_now().await;
        // Kept until the request is dealt with, as its bytes are.
        let mut room = frames.hold(*from);
        let Some(frame) = next_frame(stream, &mut read_ahead, &mut room, shared.idle).await? else { return Ok(()) };
        // In a box, which is gone before the wait for the next request: it
        // takes several kilobytes, and nearly every connection is waiting.
        let answer = Box::pin(answer(shared, frame, room, *from, validator, &mut held)).await;
        let Some((bytes, last)) = answer? else { return Ok(()) };
        send(stream, &bytes, shared.idle).await?;
        if last {
            return Ok(());
        }
    }
}

/// Reads one frame. `None` if the other end closed the connection cleanly.
/// Silence for as long as `idle` is an error. What arrived past the frame's
/// end is left in `read_ahead`.
async fn next_frame(
    stream: &TcpStream,
    read_ahead: &mut Vec<u8>,
    room: &mut FrameHold,
    idle: Duration,
) -> io::Result<Option<Vec<u8>>> {
    let mut frame = Arriving::new();
    let mut used = 0;
    while used < read_ahead.len() && !frame.whole() {
        let end = read_ahead.len().min(used + frame.wants());
        frame.add(&read_ahead[used..end], Some(&mut *room))?;
        used = end;
    }
    match used == read_ahead.len() {
        // Most connections never read ahead again, so the memory goes too.
        true => *read_ahead = Vec::new(),
        false => drop(read_ahead.drain(..used)),
    }
    while !frame.whole() {
        // A pause now and then, for a large one that comes in fast.
        consume_budget().await;
        timeout(idle, stream.readable()).await.map_err(|_| io::ErrorKind::TimedOut)??;
        match read_piece(stream, &mut frame, read_ahead, room) {
            Ok(0) => return frame.cut_off().map(|()| None),
            Ok(_) => {}
            Err(error) if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(Some(frame.payload()))
}

/// Adds what has arrived to `frame`, and what is past its end to
/// `read_ahead`. Not part of `next_frame`, so that the piece is on the
/// worker's stack for this moment only and not in every connection's memory.
fn read_piece(
    stream: &TcpStream,
    frame: &mut Arriving,
    read_ahead: &mut Vec<u8>,
    room: &mut FrameHold,
) -> io::Result<usize> {
    let mut piece = [0u8; PIECE];
    let count = stream.try_read(&mut piece)?;
    let mut rest = &piece[..count];
    while !rest.is_empty() && !frame.whole() {
        let (next, after) = rest.split_at(rest.len().min(frame.wants()));
        frame.add(next, Some(&mut *room))?;
        rest = after;
    }
    read_ahead.extend_from_slice(rest);
    Ok(count)
}

/// Sends `bytes`, for as long as the other end takes some of them now and
/// then. One that takes none for as long as `idle` is given up.
async fn send(stream: &TcpStream, bytes: &[u8], idle: Duration) -> io::Result<()> {
    let mut left = bytes;
    while !left.is_empty() {
        let sent = match stream.try_write(&left[..left.len().min(HANDFUL)]) {
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                if let Ok(ready) = timeout(idle, stream.writable()).await {
                    ready?;
                    continue;
                }
                // The system says there is room only once a good part of
                // its buffer is free, which can be over a megabyte. A slow
                // reader that has made any room at all is still reading.
                match socket2::SockRef::from(stream).send_with_flags(left, NO_SIGNAL) {
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        return Err(io::ErrorKind::TimedOut.into());
                    }
                    sent => sent,
                }
            }
            sent => sent,
        };
        match sent {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(count) => {
                left = &left[count..];
                if !left.is_empty() {
                    yield_now().await;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// Deals with the request in `frame`. Gives the bytes to send back, and
/// whether the connection ends with them; `None` if it ends unanswered.
async fn answer(
    shared: &Arc<Shared>,
    frame: Vec<u8>,
    room: FrameHold,
    from: IpAddr,
    validator: bool,
    held: &mut bool,
) -> io::Result<Option<(Vec<u8>, bool)>> {
    let large = frame.len() > PIECE;
    // Lets go of the frame once it is read.
    let read = move || {
        let frame = frame;
        borsh::from_slice::<Request>(&frame)
    };
    let request = match large {
        true => shared.compute(Some(from), move |_| read()).await,
        false => read(),
    };
    let response = match request {
        // Closed unanswered, as a wallet's connection would have been.
        Ok(request) if *held && !between_validators(&request) => {
            shared.admission().stats.wallet_probe_refused += 1;
            return Ok(None);
        }
        Ok(Request::Checkpoints { from: first, max })
            if !validator && {
                let day = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |now| now.as_secs() / 86_400);
                let epoch = shared.committee().epoch();
                !shared.history_reads.lock().unwrap().allow(from, first, max, epoch, day)
            } =>
        {
            shared.admission().stats.history_refused += 1;
            Response::Unavailable("this address has had the old checkpoints many times today".into())
        }
        // The asker takes this for no answer, and fetches nothing.
        Ok(Request::Sync { epoch, .. })
            if epoch < shared.committee().epoch()
                && !shared.catch_ups.lock().unwrap().allow(from, epoch, Instant::now()) =>
        {
            shared.admission().stats.catch_up_refused += 1;
            Response::Unavailable("this epoch is over, as this address has been told many times".into())
        }
        Ok(request) => {
            *held = false;
            shared.handle(request, Some(from)).await
        }
        // Junk ends the connection: an honest client never sends it.
        Err(_) => return Ok(Some((framed(&Response::Invalid("malformed request".into()))?, true))),
    };
    drop(room);
    let bytes = match may_be_large(&response) {
        true => shared.compute(Some(from), move |_| framed(&response)).await,
        false => framed(&response),
    };
    Ok(Some((bytes?, false)))
}

/// Whether an answer can be megabytes, which take milliseconds to write out.
fn may_be_large(response: &Response) -> bool {
    match response {
        Response::Sync { certs, messages, .. } => !certs.is_empty() || !messages.is_empty(),
        Response::Shares { shares, .. } => shares.len() > 1_000,
        Response::Payments(certificates) => !certificates.is_empty(),
        Response::Log(Some(orders)) => orders.len() > 1_000,
        Response::Snapshot(Some(_)) | Response::Locks { .. } => true,
        _ => false,
    }
}

/// Shares out the processors among the requests that need one for a while.
///
/// The validators' and everyone else's each have turns of their own, so
/// that no crowd keeps a closing message waiting. Within each, turns go
/// round the addresses waiting rather than the connections, so that one
/// address with hundreds of connections counts as one.
pub(super) struct Processors {
    validators: Arc<Turns>,
    others: Arc<Turns>,
}

impl Processors {
    pub(super) fn new() -> Processors {
        let turns = || Arc::new(Turns { at_once: spare_cores(), line: Mutex::default() });
        Processors { validators: turns(), others: turns() }
    }

    /// Runs `work` on another thread once it is the turn of `from`.
    pub(super) async fn run<T: Send + 'static>(
        &self,
        from: IpAddr,
        validator: bool,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> T {
        let turns = if validator { &self.validators } else { &self.others };
        let (done, result) = oneshot::channel();
        let job: Job = Box::new(move || {
            // Nobody waits for it once the validator is stopping.
            if !done.is_closed() {
                let _ = done.send(catch_unwind(AssertUnwindSafe(work)));
            }
        });
        if let Some(job) = turns.join(sender_of(from), job) {
            let shift = Shift { turns: turns.clone(), over: false };
            tokio::task::spawn_blocking(move || shift.work(job));
        }
        match result.await {
            Ok(Ok(result)) => result,
            // A fault ends the connection it is for, as one on a worker does.
            Ok(Err(fault)) => resume_unwind(fault),
            Err(_) => gone_with_the_validator().await,
        }
    }
}

/// Runs `work` on another thread, where it holds up no worker, at once.
pub(super) async fn on_its_own_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    match tokio::task::spawn_blocking(work).await {
        Ok(result) => result,
        Err(fault) if fault.is_panic() => resume_unwind(fault.into_panic()),
        Err(_) => gone_with_the_validator().await,
    }
}

/// What a connection waits for when its work was dropped: that happens only
/// as the validator stops, which ends the connection too.
async fn gone_with_the_validator<T>() -> T {
    std::future::pending().await
}

type Job = Box<dyn FnOnce() + Send>;

struct Turns {
    at_once: usize,
    line: Mutex<Line>,
}

#[derive(Default)]
struct Line {
    /// How many threads are at work.
    working: usize,
    /// The addresses waiting, in the order their turns come.
    order: VecDeque<IpAddr>,
    /// The work of each of them, in the order it came.
    waiting: HashMap<IpAddr, VecDeque<Job>>,
}

/// A thread at work, from `Turns::join` until `Turns::next` ends it.
struct Shift {
    turns: Arc<Turns>,
    over: bool,
}

impl Shift {
    fn work(mut self, first: Job) {
        first();
        // On to the next in line, without a pause.
        while let Some(job) = self.turns.next() {
            job();
        }
        self.over = true;
    }
}

impl Drop for Shift {
    /// Makes room for another if this one never started: the system may
    /// refuse a thread.
    fn drop(&mut self) {
        if !self.over {
            self.turns.line().working -= 1;
        }
    }
}

impl Turns {
    fn line(&self) -> MutexGuard<'_, Line> {
        self.line.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Puts `job` in line, or gives it back to be done on one more thread.
    fn join(&self, from: IpAddr, job: Job) -> Option<Job> {
        let mut line = self.line();
        if line.working < self.at_once {
            line.working += 1;
            return Some(job);
        }
        let Line { order, waiting, .. } = &mut *line;
        let queue = waiting.entry(from).or_default();
        if queue.is_empty() {
            order.push_back(from);
        }
        queue.push_back(job);
        None
    }

    /// The next job in line, for a thread that is done with its last.
    /// `None` ends that thread.
    fn next(&self) -> Option<Job> {
        let mut line = self.line();
        let Some(from) = line.order.pop_front() else {
            line.working -= 1;
            return None;
        };
        let queue = line.waiting.get_mut(&from).expect("it is in line");
        let job = queue.pop_front().expect("it is waiting");
        match queue.is_empty() {
            true => drop(line.waiting.remove(&from)),
            false => line.order.push_back(from),
        }
        Some(job)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn address(last: u8) -> IpAddr {
        IpAddr::from([10, 0, 0, last])
    }

    #[test]
    fn turns_go_round_the_addresses_and_leave_nothing_behind() {
        let turns = Arc::new(Turns { at_once: 1, line: Mutex::default() });
        let served = Arc::new(Mutex::new(Vec::new()));
        let job = |last: u8| -> Job {
            let served = served.clone();
            Box::new(move || served.lock().unwrap().push(last))
        };
        let first = turns.join(address(9), job(9)).expect("the one thread is free");
        // A crowd from one address is in line before two others.
        for last in [[1; 50].as_slice(), &[2, 3]].concat() {
            assert!(turns.join(address(last), job(last)).is_none());
        }
        first();
        while let Some(job) = turns.next() {
            job();
        }
        let served = served.lock().unwrap();
        assert_eq!(served.len(), 53);
        assert_eq!(served[..5], [9, 1, 2, 3, 1]);
        {
            let line = turns.line();
            assert!(line.working == 0 && line.order.is_empty() && line.waiting.is_empty());
        }
        // Nor does a thread the system refused.
        assert!(turns.join(address(1), job(1)).is_some());
        drop(Shift { turns: turns.clone(), over: false });
        assert!(turns.join(address(1), job(1)).is_some());
    }

    #[test]
    fn a_crowds_work_never_keeps_the_validators_waiting_nor_runs_all_at_once() {
        let workers = Workers::start("test").unwrap();
        workers.block_on(async {
            let processors = Arc::new(Processors::new());
            let (running, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
            let mut crowd = Vec::new();
            for n in 0..100 {
                let (processors, running, most) = (processors.clone(), running.clone(), most.clone());
                crowd.push(tokio::spawn(async move {
                    let work = move || {
                        most.fetch_max(running.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                        thread::sleep(Duration::from_millis(50));
                        running.fetch_sub(1, Ordering::SeqCst);
                    };
                    processors.run(address(n), false, work).await;
                }));
            }
            sleep(Duration::from_millis(20)).await;
            let asked = Instant::now();
            assert_eq!(processors.run(address(200), true, || 7).await, 7);
            assert!(asked.elapsed() < Duration::from_millis(500), "waited {:?}", asked.elapsed());
            for one in crowd {
                one.await.unwrap();
            }
            assert!(most.load(Ordering::SeqCst) <= spare_cores());
            // A fault ends only what it was for.
            for _ in 0..2 * spare_cores() {
                let processors = processors.clone();
                let failed = tokio::spawn(async move { processors.run(address(1), false, || panic!("on purpose")).await });
                assert!(failed.await.unwrap_err().is_panic());
            }
            assert_eq!(processors.run(address(1), false, || 8).await, 8);
        });
    }

    #[test]
    fn stopping_waits_for_no_work_still_in_line() {
        let workers = Workers::start("test").unwrap();
        let processors = Arc::new(Processors::new());
        for n in 0..200 {
            let processors = processors.clone();
            workers.spawn(async move {
                processors.run(address(n), false, || thread::sleep(Duration::from_millis(100))).await;
            });
        }
        thread::sleep(Duration::from_millis(50));
        let stopping = Instant::now();
        drop(workers);
        assert!(stopping.elapsed() < Duration::from_secs(2), "took {:?}", stopping.elapsed());
    }

    #[test]
    fn workers_can_be_stopped_from_within_others() {
        let outer = Workers::start("outer").unwrap();
        outer.block_on(async { drop(Workers::start("inner").unwrap()) });
    }
}
