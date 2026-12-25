//! The validator's front door: every connection others open to it.
//!
//! A few threads, the workers, look after all of them together. A
//! connection that is only waiting, as nearly all of them are at any
//! moment, takes a few hundred bytes and no thread. What takes a processor
//! for a while, such as checking signatures, never runs on a worker, where
//! it would hold up everyone else: it goes to threads of its own, a few at
//! a time, in turns shared out by address (`Processors`).

use super::{Shared, between_validators};
use crate::wire::{Arriving, FREE_FRAME, FrameHold, Request, Response, framed, sender_of};
use orien_ledger::work::spare_cores;
use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::{IpAddr, TcpListener};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::net::TcpStream;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::oneshot;
use tokio::time::{sleep, timeout};

/// How many connections may wait at the door to be taken in. The system's
/// usual 128 fill up at once when every miner comes back after a restart,
/// and whoever finds no room tries again only a second or more later.
const WAITING_AT_THE_DOOR: i32 = 4096;

/// The most bytes taken from a connection in one go.
const PIECE: usize = 16 << 10;

/// Writing to a connection the other end has closed is an error here, and
/// not a signal: `orien` leaves that signal on, and it ends the program.
/// The standard library sees to it in every write but the one in `send`.
#[cfg(target_os = "linux")]
const NO_SIGNAL: i32 = libc::MSG_NOSIGNAL;
#[cfg(not(target_os = "linux"))]
const NO_SIGNAL: i32 = 0;

/// The workers. Looking after a connection takes them microseconds at a
/// time, so a few are enough however many connections there are.
pub(super) fn workers(name: &str) -> io::Result<Runtime> {
    let count = thread::available_parallelism().map_or(2, |n| n.get()).clamp(2, 4);
    Builder::new_multi_thread().worker_threads(count).thread_name(format!("{name}-worker")).enable_all().build()
}

/// Ends every connection and the threads behind them. Returns once they are
/// gone, so that the address is free again, or after a few seconds.
pub(super) fn close(workers: Runtime) {
    // On a thread of its own, since whoever stops a validator may itself be
    // running on workers like these, which must never wait.
    let _ = thread::spawn(move || workers.shutdown_timeout(Duration::from_secs(5))).join();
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
pub(super) fn listen(listener: TcpListener, workers: &Runtime) -> io::Result<tokio::net::TcpListener> {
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
        let sent = match stream.try_write(left) {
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
            Ok(count) => left = &left[count..],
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
    let large = frame.len() > FREE_FRAME;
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
    validators: Turns,
    others: Turns,
}

impl Processors {
    pub(super) fn new() -> Processors {
        Processors { validators: Turns::new(spare_cores()), others: Turns::new(spare_cores()) }
    }

    /// Runs `work` on a thread of its own once it is the turn of `from`. A
    /// fault in it ends the connection it is for, as one on a worker does.
    pub(super) async fn run<T: Send + 'static>(
        &self,
        from: IpAddr,
        validator: bool,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> T {
        let turns = if validator { &self.validators } else { &self.others };
        let _turn = turns.wait(sender_of(from)).await;
        on_its_own_thread(work).await
    }
}

/// Runs `work` where it holds up no worker.
pub(super) async fn on_its_own_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    match tokio::task::spawn_blocking(work).await {
        Ok(done) => done,
        Err(fault) if fault.is_panic() => std::panic::resume_unwind(fault.into_panic()),
        // The validator is stopping, and this connection goes with it.
        Err(_) => std::future::pending().await,
    }
}

struct Turns {
    at_once: usize,
    line: Mutex<Line>,
}

#[derive(Default)]
struct Line {
    taken: usize,
    /// The addresses waiting, in the order their turns come.
    order: VecDeque<IpAddr>,
    /// What each of them is waiting for, in the order it came.
    waiting: HashMap<IpAddr, VecDeque<oneshot::Sender<()>>>,
}

/// A turn, given to whoever is next when dropped.
struct Turn<'a>(&'a Turns);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.pass_on();
    }
}

impl Turns {
    fn new(at_once: usize) -> Turns {
        Turns { at_once, line: Mutex::default() }
    }

    fn line(&self) -> MutexGuard<'_, Line> {
        self.line.lock().unwrap_or_else(|p| p.into_inner())
    }

    async fn wait(&self, from: IpAddr) -> Turn<'_> {
        if let Some(called) = self.join(from) {
            // The turn it is called for is the last one's, passed on.
            let _ = called.await;
        }
        Turn(self)
    }

    /// Takes a turn that is free, or a place in line.
    fn join(&self, from: IpAddr) -> Option<oneshot::Receiver<()>> {
        let mut line = self.line();
        if line.taken < self.at_once {
            line.taken += 1;
            return None;
        }
        let (caller, called) = oneshot::channel();
        let Line { order, waiting, .. } = &mut *line;
        let queue = waiting.entry(from).or_default();
        if queue.is_empty() {
            order.push_back(from);
        }
        queue.push_back(caller);
        Some(called)
    }

    /// Hands a turn that is over to the next in line, or takes it back.
    fn pass_on(&self) {
        let mut line = self.line();
        while let Some(from) = line.order.pop_front() {
            let queue = line.waiting.get_mut(&from).expect("it is in line");
            let next = queue.pop_front().expect("it is waiting");
            match queue.is_empty() {
                true => drop(line.waiting.remove(&from)),
                false => line.order.push_back(from),
            }
            if next.send(()).is_ok() {
                return;
            }
        }
        line.taken -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn address(last: u8) -> IpAddr {
        IpAddr::from([10, 0, 0, last])
    }

    /// Lets everything that can go on do so.
    async fn settle() {
        for _ in 0..200 {
            tokio::task::yield_now().await;
        }
    }

    fn on_one_thread(test: impl Future<Output = ()>) {
        Builder::new_current_thread().enable_all().build().unwrap().block_on(test);
    }

    #[test]
    fn turns_go_round_the_addresses_and_come_back_when_nobody_waits() {
        on_one_thread(async {
            let turns = Arc::new(Turns::new(1));
            let first = turns.wait(address(9)).await;
            let served = Arc::new(Mutex::new(Vec::new()));
            // A crowd from one address is in line first, and then two others.
            for last in [[1; 50].as_slice(), &[2, 3]].concat() {
                let (turns, served) = (turns.clone(), served.clone());
                tokio::spawn(async move {
                    let _turn = turns.wait(address(last)).await;
                    served.lock().unwrap().push(last);
                });
                settle().await;
            }
            assert!(served.lock().unwrap().is_empty(), "the one turn is taken");
            drop(first);
            settle().await;
            let served = served.lock().unwrap();
            assert_eq!(served.len(), 52);
            assert_eq!(served[..4], [1, 2, 3, 1]);
            let line = turns.line();
            assert!(line.taken == 0 && line.order.is_empty() && line.waiting.is_empty());
        });
    }

    #[test]
    fn one_that_stops_waiting_does_not_take_a_turn_with_it() {
        on_one_thread(async {
            let turns = Turns::new(1);
            let first = turns.wait(address(1)).await;
            for _ in 0..3 {
                assert!(timeout(Duration::from_millis(1), turns.wait(address(2))).await.is_err());
            }
            drop(first);
            assert_eq!(turns.line().taken, 0);
            let _again = timeout(Duration::from_secs(5), turns.wait(address(3))).await.expect("it is free");
        });
    }

    #[test]
    fn a_crowds_work_never_keeps_the_validators_waiting_nor_runs_all_at_once() {
        let workers = workers("test").unwrap();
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
            // A fault ends what it was for, and gives its turn back.
            for _ in 0..2 * spare_cores() {
                let processors = processors.clone();
                let failed = tokio::spawn(async move { processors.run(address(1), false, || panic!("on purpose")).await });
                assert!(failed.await.unwrap_err().is_panic());
            }
            assert_eq!(processors.others.line().taken, 0);
        });
        close(workers);
    }
}
