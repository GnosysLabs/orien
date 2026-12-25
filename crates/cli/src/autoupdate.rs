//! Validators keep themselves on the newest release signed with the Orien
//! release key, so that a validator run by someone nobody can reach still
//! follows the network's rules as they change.
//!
//! About once an hour a validator looks for a newer release. One it finds is
//! checked exactly as `orien update` checks it, and put in place of the
//! program. Each seat has its own turn after a checkpoint, when little work
//! has to be caught up. Other validators must answer with enough voting
//! weight to make a checkpoint without this one. This is a local readiness
//! check, never a vote. Validators sharing a file each notice the new version
//! and wait for their own turn. One that the rest have left behind, as on a
//! release from before the network's rules changed, has no turn to wait for
//! and restarts at once.
//!
//! `orien node --no-auto-update` turns it off.
//!
//! `orien mine` does the same, without waiting for a calm moment: a miner
//! that falls behind a change to the network's rules does work nobody
//! counts, so it installs a new release as soon as it finds one and carries
//! on mining on it. `orien mine --no-auto-update` turns it off.

use crate::release;
use orien_ledger::Committee;
use orien_net::client::rpc;
use orien_net::node::Node;
use orien_net::wire::{NodeInfo, Request, Response};
use std::ffi::OsString;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How often to look for a new release, before a random extra.
const CHECK_EVERY: Duration = Duration::from_secs(3600);

/// How long after a checkpoint a restart may happen, as a share of the
/// epoch: in an hour, from 15 seconds to 5 minutes in.
const EARLIEST: (u64, u64) = (1, 240);
const LATEST: (u64, u64) = (1, 12);

pub struct Updater {
    /// The program file this validator was started from, read before any
    /// update could replace it.
    pub exe: PathBuf,
    /// The arguments it was started with, to start again with.
    pub args: Vec<OsString>,
    pub node: Arc<Node>,
    pub epoch_seconds: u64,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A number from 0 to `below`, different on each validator and each time.
fn random_below(below: u64) -> u64 {
    let mut bytes = [0u8; 8];
    let _ = getrandom::fill(&mut bytes);
    u64::from_le_bytes(bytes) % below.max(1)
}

/// Each voting seat gets a distinct turn after a checkpoint. Non-voting
/// followers share the last turn. Leave a gap to tolerate slight clock skew.
fn restart_slot(info: &NodeInfo, committee: &Committee, epoch: u64) -> Option<Range<u64>> {
    if info.closing || committee.is_empty() || info.epoch != committee.epoch() || info.network != *committee.network() {
        return None;
    }
    let count = committee.len() as u64;
    let seat = info.validator.map_or(count, u64::from);
    if info.validator.is_some() && seat >= count {
        return None;
    }
    let first = epoch.saturating_mul(EARLIEST.0) / EARLIEST.1;
    let last = epoch.saturating_mul(LATEST.0) / LATEST.1;
    let boundary = |i: u64| {
        let offset = (last - first) as u128 * i as u128 / (count + 1) as u128;
        info.epoch_started.saturating_add(first + offset as u64)
    };
    let start = boundary(seat);
    let end = boundary(seat + 1);
    let gap = ((end - start) / 2).min(4);
    Some(start..end - gap)
}

/// Only count a reply for its expected seat, on our network and checkpoint.
fn current_peer(local: &NodeInfo, seat: u16, peer: &NodeInfo) -> bool {
    local.validator != Some(seat)
        && peer.validator == Some(seat)
        && peer.network == local.network
        && peer.epoch == local.epoch
        && peer.epoch_started == local.epoch_started
        && !peer.closing
}

/// Only count a reply on our network from past the epoch after ours: a
/// checkpoint we are merely late for is not enough. Its seat may have changed.
fn peer_ahead(local: &NodeInfo, peer: &NodeInfo) -> bool {
    peer.network == local.network && peer.epoch > local.epoch.saturating_add(1)
}

/// Whether validators holding more than two thirds of the vote, as this one
/// last knew it, have gone on without it. It then votes on nothing, so
/// nobody misses it while it restarts.
fn left_behind(local: &NodeInfo, committee: &Committee) -> bool {
    committee.has_quorum(info_weight(local, committee, |_, peer| peer_ahead(local, peer)))
}

/// The weight of the other validators whose answers count for a restart.
fn ready_weight(local: &NodeInfo, committee: &Committee) -> u64 {
    info_weight(local, committee, |seat, peer| current_peer(local, seat, peer))
}

/// Probe in parallel with one deadline for the whole committee. A broken
/// endpoint (including a stalled name lookup) cannot hold up a quorum.
fn info_weight(local: &NodeInfo, committee: &Committee, counts: impl Fn(u16, &NodeInfo) -> bool) -> u64 {
    let timeout = Duration::from_secs(3);
    let deadline = Instant::now() + timeout;
    let (tx, rx) = mpsc::channel();
    for (index, member) in committee.members().iter().enumerate() {
        let seat = index as u16;
        if Some(seat) == local.validator || member.stake == 0 {
            continue;
        }
        let address = member.address.clone();
        let send = tx.clone();
        // A thread or connection we cannot create contributes no weight.
        let _ = thread::Builder::new().name("update-check".into()).spawn(move || {
            if let Ok(Response::Info(peer)) = rpc(&address, &Request::Info, timeout) {
                let _ = send.send((seat, peer));
            }
        });
    }
    drop(tx);
    let mut weight = 0;
    while let Ok((seat, peer)) = rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        if counts(seat, &peer) {
            weight += committee.stake_of(seat);
            if committee.has_quorum(weight) {
                break;
            }
        }
    }
    weight
}

impl Updater {
    pub fn spawn(self) {
        let _ = thread::Builder::new().name(format!("{}-update", self.node.name)).spawn(move || self.run());
    }

    fn say(&self, text: &str) {
        println!("[{}] {text}", self.node.name);
    }

    fn run(self) {
        let running = env!("CARGO_PKG_VERSION");
        // Validators started together do not all ask at once. A test build
        // can be told to hurry, to try updates on a local network.
        let soon = cfg!(debug_assertions) && std::env::var_os("ORIEN_AUTOUPDATE_SOON").is_some();
        let (first, every) = if soon { (2, Duration::from_secs(10)) } else { (60 + random_below(600), CHECK_EVERY) };
        thread::sleep(Duration::from_secs(first));
        let mut told_cannot = String::new();
        loop {
            match self.ready(running, &mut told_cannot) {
                Some(version) => {
                    self.restart_when_calm(&version, soon);
                }
                None => thread::sleep(every + Duration::from_secs(if soon { 0 } else { random_below(600) })),
            }
        }
    }

    /// The newer version now in the program file, installing it first if a
    /// newer release is out. None when there is nothing newer, or it cannot
    /// be installed here.
    fn ready(&self, running: &str, told_cannot: &mut String) -> Option<String> {
        // Another validator sharing this file, or its operator, may have
        // installed one already.
        if let Some(installed) = release::installed_version(&self.exe)
            && release::version(&installed) > release::version(running)
        {
            return Some(installed);
        }
        let (base, root) = release::source().ok()?;
        let work = std::env::temp_dir().join(format!("orien-autoupdate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work).ok()?;
        let found = release::newer_release(&base, &root, running, &work);
        let outcome = match found {
            Ok(Some((version, program))) => match release::install(&program, &self.exe) {
                Ok(()) => {
                    self.say(&format!("installed orien {version}; restarting on it at a calm moment"));
                    Some(version)
                }
                Err(error) => {
                    if *told_cannot != version {
                        self.say(&format!(
                            "orien {version} is out, but this validator cannot update itself ({error:#}); \
                             run `orien update` as a user who may write {}",
                            self.exe.display()
                        ));
                        *told_cannot = version;
                    }
                    None
                }
            },
            Ok(None) => None,
            Err(error) => {
                self.say(&format!("could not check for a new version: {error:#}"));
                None
            }
        };
        let _ = std::fs::remove_dir_all(&work);
        outcome
    }

    fn restart_when_calm(&self, version: &str, soon: bool) {
        let epoch = self.epoch_seconds.max(60);
        // Poll before even the first seat starts its turn in a new epoch.
        let poll = if soon { 1 } else { 10 };
        let mut delay = 0;
        let mut announced = None;
        let mut warned = None;
        loop {
            thread::sleep(Duration::from_secs(delay));
            delay = poll;
            let Some((info, committee)) = self.node.local_status(Duration::from_secs(1)) else { continue };
            let late = now().saturating_sub(info.epoch_started) > 2 * epoch;
            if late && left_behind(&info, &committee) {
                self.say(&format!(
                    "the network has gone on without this validator since epoch {}; restarting on orien {version}",
                    info.epoch
                ));
                self.start_again();
                delay = epoch / 2;
                continue;
            }
            let Some(slot) = restart_slot(&info, &committee, epoch) else { continue };
            if announced != Some(info.epoch) {
                self.say(&format!(
                    "orien {version} ready. Restart window for epoch {} is {} to {} seconds after the checkpoint",
                    info.epoch,
                    slot.start - info.epoch_started,
                    slot.end - info.epoch_started
                ));
                announced = Some(info.epoch);
            }
            let at = now();
            if at < slot.start {
                delay = (slot.start - at).min(poll);
                continue;
            }
            if at >= slot.end {
                continue;
            }
            delay = 1;
            let weight = ready_weight(&info, &committee);
            if !committee.has_quorum(weight) {
                if warned != Some(info.epoch) {
                    self.say(&format!(
                        "deferring restart: current peers without us answered with {weight}/{} voting weight, need more than two thirds",
                        committee.total_stake()
                    ));
                    warned = Some(info.epoch);
                }
                delay = 4;
                continue;
            }
            // The core may have advanced or started closing while peers replied.
            let Some((fresh, current)) = self.node.local_status(Duration::from_secs(1)) else { continue };
            if !Arc::ptr_eq(&committee, &current)
                || fresh.validator != info.validator
                || fresh.epoch_started != info.epoch_started
                || fresh.closing
                || !slot.contains(&now())
            {
                continue;
            }
            self.say(&format!("restarting on orien {version} with a quorum of other validators answering"));
            self.start_again();
            delay = epoch / 2;
        }
    }

    fn start_again(&self) {
        if let Err(error) = start_again(&self.exe, &self.args) {
            self.say(&format!("could not restart on the new version: {error}"));
        }
    }
}

/// Runs `exe` with `args` in place of this process. Returns only if that
/// failed.
#[cfg(unix)]
fn start_again(exe: &std::path::Path, args: &[OsString]) -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;
    // Replaces this process; files and sockets close as it does.
    Err(std::process::Command::new(exe).args(args).exec())
}

#[cfg(not(unix))]
fn start_again(exe: &std::path::Path, args: &[OsString]) -> std::io::Result<()> {
    // The new program carries on in this console; this one leaves at once,
    // its own work with it.
    std::process::Command::new(exe).args(args).spawn()?;
    std::process::exit(0);
}

/// Keeps `orien mine` on the newest release, on the live network: about
/// once an hour it looks for one, installs it, and mines on with it,
/// started again with `args`.
pub fn keep_mining_current(genesis_file: &std::path::Path, args: Vec<OsString>) {
    let Ok(genesis) = orien_net::keys::load_genesis(genesis_file) else { return };
    let live = orien_net::node::is_live(&genesis.id())
        || (cfg!(debug_assertions) && std::env::var_os("ORIEN_AUTOUPDATE_ANY_NETWORK").is_some());
    if !live {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let soon = cfg!(debug_assertions) && std::env::var_os("ORIEN_AUTOUPDATE_SOON").is_some();
    let _ = thread::Builder::new().name("mine-update".into()).spawn(move || {
        let running = env!("CARGO_PKG_VERSION");
        // The first look comes soon after starting: a miner started on an
        // old version should not mine long on rules that have changed.
        thread::sleep(Duration::from_secs(if soon { 2 } else { 30 + random_below(90) }));
        let mut told_cannot = String::new();
        loop {
            if let Some(version) = install_newer(&exe, running, &mut told_cannot) {
                println!("installed orien {version}; mining on with it");
                if let Err(error) = start_again(&exe, &args) {
                    println!("could not start orien {version}: {error}; carrying on with {running}");
                }
            }
            thread::sleep(if soon {
                Duration::from_secs(10)
            } else {
                CHECK_EVERY + Duration::from_secs(random_below(600))
            });
        }
    });
}

/// Installs a newer signed release over `exe`, returning its version.
/// Says once per version when it cannot.
fn install_newer(exe: &std::path::Path, running: &str, told_cannot: &mut String) -> Option<String> {
    if let Some(installed) = release::installed_version(exe)
        && release::version(&installed) > release::version(running)
    {
        return Some(installed);
    }
    let (base, root) = release::source().ok()?;
    let work = std::env::temp_dir().join(format!("orien-mine-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).ok()?;
    let found = match release::newer_release(&base, &root, running, &work) {
        Ok(Some((version, program))) => match release::install(&program, exe) {
            Ok(()) => Some(version),
            Err(error) => {
                if *told_cannot != version {
                    println!(
                        "orien {version} is out, but mining cannot update itself ({error:#}); \
                         stop it and run `orien update` as a user who may write {}",
                        exe.display()
                    );
                    *told_cannot = version;
                }
                None
            }
        },
        _ => None,
    };
    let _ = std::fs::remove_dir_all(&work);
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use orien_crypto::Hash32;
    use orien_ledger::{Genesis, ValidatorInfo};
    use orien_net::wire::{read_frame, write_frame};
    use std::net::TcpListener;

    fn fixture(weights: &[u64]) -> (Committee, NodeInfo) {
        let members = weights
            .iter()
            .enumerate()
            .map(|(i, &stake)| ValidatorInfo {
                name: format!("v{i}"),
                root: Hash32([i as u8; 32]),
                height: 8,
                stake,
                address: "127.0.0.1:0".into(),
            })
            .collect();
        let committee = Committee::new(&Genesis::new("restart", members, vec![])).at_epoch(7);
        let info = NodeInfo {
            network: *committee.network(),
            validator: Some(0),
            name: "v0".into(),
            accounts: 0,
            certificates: 0,
            keys_used: 0,
            keys_total: 256,
            epoch: 7,
            closing: false,
            epoch_started: 1_000_000,
        };
        (committee, info)
    }

    #[test]
    fn current_seats_have_separate_turns_even_at_capacity() {
        for n in [4, 8, 33] {
            let (committee, mut info) = fixture(&vec![1; n]);
            let mut last = info.epoch_started + 14;
            for seat in 0..=n {
                info.validator = (seat < n).then_some(seat as u16);
                let slot = restart_slot(&info, &committee, 3600).unwrap();
                assert!(slot.start > last && slot.end <= info.epoch_started + 300);
                assert!(slot.end - slot.start >= 4);
                assert!(!slot.contains(&slot.end));
                last = slot.end;
            }
            info.closing = true;
            assert!(restart_slot(&info, &committee, 3600).is_none());
            info.closing = false;
            info.validator = Some(n as u16);
            assert!(restart_slot(&info, &committee, 3600).is_none());
            info.validator = Some(0);
            info.epoch += 1;
            assert!(restart_slot(&info, &committee, 3600).is_none());
        }
    }

    #[test]
    fn stale_foreign_closing_duplicate_and_self_replies_do_not_count() {
        let (_, local) = fixture(&[1; 4]);
        assert!(!current_peer(&local, 0, &local));
        let mut peer = local.clone();
        peer.validator = Some(1);
        assert!(current_peer(&local, 1, &peer));
        assert!(!current_peer(&local, 2, &peer));
        for bad in [
            NodeInfo { epoch: 6, ..peer.clone() },
            NodeInfo { epoch_started: 1, ..peer.clone() },
            NodeInfo { network: Hash32([0; 32]), ..peer.clone() },
            NodeInfo { closing: true, ..peer.clone() },
            NodeInfo { validator: None, ..peer },
        ] {
            assert!(!current_peer(&local, 1, &bad));
        }
    }

    #[test]
    fn only_a_network_that_has_gone_on_counts_as_leaving_us_behind() {
        let (_, local) = fixture(&[1; 4]);
        let at = |epoch: u64| NodeInfo { epoch, ..local.clone() };
        assert!(!peer_ahead(&local, &at(7)));
        assert!(!peer_ahead(&local, &at(8)), "one checkpoint late is not left behind");
        assert!(peer_ahead(&local, &at(9)));
        assert!(!peer_ahead(&local, &NodeInfo { network: Hash32([0; 32]), ..at(9) }));

        // Real sockets: the other three have moved on, or only one has.
        for (epochs, behind) in [([47, 47, 47], true), ([47, 7, 7], false)] {
            let (base, local) = fixture(&[1; 4]);
            let mut members = base.members().to_vec();
            let mut threads = vec![];
            for (member, epoch) in members.iter_mut().skip(1).zip(epochs) {
                let listener = TcpListener::bind("127.0.0.1:0").unwrap();
                member.address = listener.local_addr().unwrap().to_string();
                let peer = NodeInfo { epoch, ..local.clone() };
                threads.push(thread::spawn(move || {
                    let (mut socket, _) = listener.accept().unwrap();
                    socket.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
                    read_frame(&mut socket).unwrap().unwrap();
                    write_frame(&mut socket, &borsh::to_vec(&Response::Info(peer)).unwrap()).unwrap();
                }));
            }
            let committee = base.with(local.epoch, members);
            assert_eq!(left_behind(&local, &committee), behind, "{epochs:?}");
            for t in threads {
                t.join().unwrap();
            }
        }
    }

    // Answer on two real loopback sockets. The final seat accepts a connection
    // but closes it without replying, as observed during the rollout.
    fn with_one_peer_down(weights: [u64; 4]) -> bool {
        let (base, local) = fixture(&weights);
        let mut members = base.members().to_vec();
        let mut threads = vec![];
        for (index, member) in members.iter_mut().enumerate().skip(1) {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            member.address = listener.local_addr().unwrap().to_string();
            let mut peer = local.clone();
            peer.validator = Some(index as u16);
            threads.push(thread::spawn(move || {
                let (mut socket, _) = listener.accept().unwrap();
                socket.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
                let req = read_frame(&mut socket).unwrap().unwrap();
                assert!(matches!(borsh::from_slice(&req), Ok(Request::Info)));
                if index != 3 {
                    write_frame(&mut socket, &borsh::to_vec(&Response::Info(peer)).unwrap()).unwrap();
                }
            }));
        }
        let committee = base.with(local.epoch, members);
        let weight = ready_weight(&local, &committee);
        for t in threads {
            t.join().unwrap();
        }
        committee.has_quorum(weight)
    }

    #[test]
    fn only_other_responders_with_strictly_more_than_two_thirds_allow_restart() {
        assert!(with_one_peer_down([20, 40, 39, 1]));
        assert!(!with_one_peer_down([29, 30, 30, 1])); // exactly two thirds
        assert!(!with_one_peer_down([40, 29, 30, 1])); // cannot count our own weight
        assert!(!with_one_peer_down([5, 25, 25, 45])); // heavy seat missing
    }
}
