//! The wire protocol: one request and one response per frame, over TCP.
//! A frame is a 4-byte little-endian length followed by that many bytes.

use borsh::{BorshDeserialize, BorshSerialize};
use orien_crypto::Hash32;
use orien_crypto::keytree::TreeSignature;
use orien_crypto::merkle;
use orien_ledger::close::{Decided, Message, Share};
use crate::history::HistoryPage;
use orien_ledger::{
    Account, AccountId, Certificate, Confirmation, Delegations, Escrow, LocksProof, Operator, Reject, Sale, SignedOrder, Signer,
    Validator, Vote,
};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const MAX_FRAME: usize = 16 << 20;

/// How long a frame may take to arrive from its first byte on: this long
/// whatever its size, and then as long as it has kept up `FRAME_PACE` on
/// average. A wait for the first byte is not counted: that is an idle
/// connection, which the socket's own timeout ends.
const FRAME_GRACE: Duration = Duration::from_secs(60);
/// Bytes a second, far below any link a validator or a wallet works over:
/// the largest frame there is may take some eighteen minutes.
const FRAME_PACE: usize = 16 << 10;

/// The part of every frame that counts against nobody's allowance. The
/// largest request a wallet, a miner or the Market sends is a certificate
/// with the votes of all 33 validators, well below this, so frames held
/// open by others can never keep an ordinary request out.
pub const FREE_FRAME: usize = 128 << 10;

/// The most bytes past `FREE_FRAME` that connections from addresses that are
/// not a validator's may have here at once, all together. Only validators
/// send frames that large to each other.
const HELD_IN_ALL: usize = 256 << 20;
/// And from one of those addresses: two frames of the largest size.
const HELD_PER_ADDRESS: usize = 2 * MAX_FRAME;
/// And from one address of a validator, which has this to itself: four frames
/// of the largest size, one from each of four validators on one server. The
/// largest thing a validator sends, a proposal, is about 4 MB at most.
const HELD_PER_VALIDATOR: usize = 4 * MAX_FRAME;

/// The most checkpoints a validator sends at once, about 8 kB each. It was
/// 64 until wallets on slow connections were found asking for the same page
/// for ever: eight of them at once took longer than a validator waits for a reader.
pub const CHECKPOINTS_PAGE: u32 = 32;

// Signatures are over a kilobyte and travel inline; these values are short-lived.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub enum Request {
    Info,
    Account(AccountId),
    /// Ask the validator to vote for an order.
    SubmitOrder(SignedOrder),
    /// Hand the validator a certificate to apply. It does not sign anything
    /// in return; `Confirm` is the request for that.
    SubmitCertificate(Certificate),
    /// A certificate applied in the current epoch.
    GetCertificate { account: AccountId, seq: u64 },
    /// The signed order this validator has voted for under the account's
    /// current payment number, if that payment is not final yet.
    Pending(AccountId),
    /// The fingerprint of every account as this validator holds them.
    Root,
    /// Two different orders signed with the account's current key under its
    /// current payment number, if this validator has seen both.
    Evidence(AccountId),
    /// Hand the validator a certificate to apply, and ask it to sign a
    /// confirmation that it has. A payment is final once validators holding
    /// more than two thirds of the stake have confirmed it.
    Confirm(Certificate),
    /// One validator catching up with another. It names its epoch, and how
    /// much of this validator's certificate log and closing messages for
    /// that epoch it has read already.
    Sync { epoch: u64, certs: u64, messages: u64, max: u32 },
    /// A message about closing `epoch`, from one validator to another.
    Close { epoch: u64, message: Message },
    /// The orders in the log that a closing statement pins, as digests,
    /// from position `from`.
    Log { epoch: u64, statement: Hash32, from: u64, max: u32 },
    /// Certificates applied in `epoch`, by the digests of their orders.
    Payments { epoch: u64, orders: Vec<Hash32> },
    /// Part of the state `epoch` started from.
    Snapshot { epoch: u64, offset: u64, max: u32 },
    /// The checkpoints that closed epochs `from` onwards, with their proofs.
    Checkpoints { from: u64, max: u32 },
    /// An account as the latest checkpoint left it, with a proof against
    /// that checkpoint's state root.
    Proof(AccountId),
    /// The current epoch's seed and work target, for mining.
    Work,
    /// A work share for the current epoch.
    SubmitShare(Share),
    /// The locked payment `from` made as order `seq`: still waiting, or the
    /// secret that claimed it.
    Locked { from: AccountId, seq: u64 },
    /// Every locked payment and revealed secret as the latest checkpoint
    /// left them, with proof against that checkpoint's state root.
    Locks,
    /// What came into `account` from epoch `from` on, as this validator
    /// recorded it: about `max` entries, in whole epochs.
    History { account: AccountId, from: u64, max: u32 },
    /// `History`, with what the account sent too (as `Income::Sent`).
    /// Validators recorded that only from release 1.7.0 on.
    Activity { account: AccountId, from: u64, max: u32 },
    /// Up to `max` of the work shares this validator holds for `epoch`, in
    /// order, from just after `after`: for a validator that started partway
    /// through the epoch to catch up on the shares it missed.
    Shares { epoch: u64, after: Option<Share>, max: u32 },
    /// What an account has staked behind validators, and the terms its own
    /// validator offers, as the latest checkpoint left them, with a proof
    /// against that checkpoint's state root. Validators answer this from
    /// the release that brought staking behind validators on.
    Delegations(AccountId),
    /// Every staked validator as the latest checkpoint left it, with what
    /// others have behind it and the commission it takes: what someone
    /// choosing a validator to stake behind looks through.
    Operators,
    /// Which release of this software the validator runs.
    Release,
    /// The coins an account has locked for sale, as this validator holds
    /// them now. Validators answer this from the release that brought sales
    /// on.
    Sales(AccountId),
    /// The validator's own proof that it backs the stake of this account, as
    /// a stake order carries it: what the account's wallet needs to add to
    /// that stake. Asked of the validator itself, which answers from release
    /// 1.13.2 on.
    StakeProof(AccountId),
    /// Whether the validator installs new releases by itself. Validators
    /// answer this from release 1.13.2 on.
    UpdatesItself,
    /// How many of its one-time keys the validator with this key tree has
    /// used: of the validator itself, its own note, for the others to keep,
    /// and of any other, the latest it was given. So a validator put back
    /// from a backup learns that its own records are old (see
    /// `node::restored`).
    KeyMark(Hash32),
    /// What the validator saw of its own connections to the others, in the
    /// minutes from `from` on (seconds since 1970, by its clock, over 60).
    /// For the network map. Validators answer this from release 1.13.6 on.
    Links { from: u64 },
}

/// A validator's note of how many of its one-time keys it has used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct KeyMark {
    pub count: u32,
    /// See `KeyTree::mark`.
    pub tag: Hash32,
}

/// What a validator says of its connections to the others. Nothing proves
/// it, and nothing but a picture may rest on it (see `node::links`).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Links {
    /// Its clock, in seconds since 1970.
    pub now: u64,
    pub links: Vec<Link>,
}

/// The connections to one other validator.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Link {
    /// Where the network lists that one.
    pub address: String,
    /// The minutes that are over, oldest first: of the last hour at most.
    pub minutes: Vec<LinkMinute>,
}

/// The connections of one minute.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct LinkMinute {
    /// When it began, in seconds since 1970 over 60.
    pub minute: u64,
    pub tried: u32,
    /// Those that never opened, or broke off before the answer was here.
    pub failed: u32,
    /// How long opening one took, in microseconds: the middle one of all.
    /// The other server's system answers that, so it is the time there and
    /// back, however busy the validator itself is.
    pub connect: Option<u32>,
    /// How long it took from the question to the first of the answer. The
    /// time there and back is part of it.
    pub answer: Option<u32>,
    /// The packets that had to be sent again, where the system tells.
    pub resent: Option<u32>,
}

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub struct NodeInfo {
    pub network: Hash32,
    /// Its place in this epoch's list of validators, if it is in it.
    pub validator: Option<u16>,
    pub name: String,
    pub accounts: u64,
    pub certificates: u64,
    pub keys_used: u32,
    pub keys_total: u32,
    pub epoch: u64,
    /// True while the validator is closing its epoch and takes no payments.
    pub closing: bool,
    /// When the current epoch began, in seconds since 1970.
    pub epoch_started: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct AccountView {
    pub balance: i128,
    pub seq: u64,
    /// The key that must sign the account's next order.
    pub signer: Signer,
    /// The root of the account's spare keys, all zeros until its first
    /// order reveals it.
    pub spare: Hash32,
    /// Digest of the order this validator has voted for at `seq`, if any.
    pub lock: Option<Hash32>,
}

#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub enum Response {
    Info(NodeInfo),
    Account(Option<AccountView>),
    Vote(Vote),
    /// The certificate is applied. `fresh` is false if it already was.
    Applied { fresh: bool },
    Certificate(Option<Certificate>),
    Certs { certs: Vec<Certificate>, total: u64 },
    /// The validator refuses to vote, for a reason the ledger rules define.
    Rejected(Reject),
    /// The request was malformed or failed verification.
    Invalid(String),
    /// The validator cannot serve the request right now.
    Unavailable(String),
    Pending(Option<SignedOrder>),
    Root(Hash32),
    Evidence(Option<(SignedOrder, SignedOrder)>),
    Confirmed(Confirmation),
    /// The validator is closing its epoch. It votes and confirms nothing
    /// until the checkpoint is agreed, which takes a few seconds.
    Closing,
    /// What was sent belongs to another epoch. This is the validator's own.
    Epoch(u64),
    Received,
    Sync {
        /// The answering validator's epoch.
        epoch: u64,
        certs: Vec<Certificate>,
        certs_total: u64,
        messages: Vec<Message>,
        messages_total: u64,
        /// The checkpoint that closed the asker's epoch, when the answering
        /// validator is already past it.
        decided: Option<Decided>,
    },
    Log(Option<Vec<Hash32>>),
    Payments(Vec<Certificate>),
    /// Some bytes of a state, and the size of the whole.
    Snapshot(Option<(Vec<u8>, u64)>),
    Checkpoints(Vec<Decided>),
    Proof { epoch: u64, account: Option<(Account, merkle::Path)> },
    Work { epoch: u64, seed: Hash32, target: u64 },
    /// The share is taken; `fresh` when this validator had not had it.
    Share { fresh: bool },
    /// A locked payment as this validator holds it now: waiting, or claimed
    /// with this secret, or neither (refunded, long claimed, or unknown).
    Locked { epoch: u64, escrow: Option<Escrow>, secret: Option<[u8; 32]> },
    Locks { epoch: u64, proof: LocksProof },
    History(HistoryPage),
    /// Shares held for `epoch`, the answering validator's current one. Empty
    /// when the asker named another epoch, or there are no more.
    Shares { epoch: u64, shares: Vec<Share> },
    /// An account's delegation record as the checkpoint before `epoch` left
    /// it, with its proof. `None` when it has none, or the validator leaves
    /// it out: that alone proves nothing.
    Delegations { epoch: u64, record: Option<(Delegations, merkle::Path)> },
    /// The staked validators as the checkpoint before `epoch` left them,
    /// and the first epoch in which this network takes orders to stake
    /// behind them. Nothing proves the list: compare several validators'.
    Operators { epoch: u64, from: u64, operators: Vec<Operator> },
    /// The validator's release, such as "1.11.0".
    Release(String),
    /// An account's sales in `epoch`: the number of the order that made each,
    /// the sale, and the coins in its parts in progress. `from` is the first
    /// epoch in which this network takes sales. Nothing proves the list:
    /// compare several validators'.
    Sales { epoch: u64, from: u64, sales: Vec<(u64, Sale, u64)> },
    /// The validator as the account's stake names it now, with its proof.
    /// `None` when that stake is not behind the validator answering.
    StakeProof(Option<(Validator, TreeSignature)>),
    UpdatesItself(bool),
    /// The count, and the tag that only that validator can make or check.
    /// `None` when there is none.
    KeyMark(Option<KeyMark>),
    Links(Links),
}

/// `response` as the bytes of a frame, its length included.
pub(crate) fn framed(response: &Response) -> io::Result<Vec<u8>> {
    let mut frame = vec![0; 4];
    response.serialize(&mut frame)?;
    let length = frame.len() - 4;
    if length > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "frame too large"));
    }
    frame[..4].copy_from_slice(&(length as u32).to_le_bytes());
    Ok(frame)
}

pub fn write_frame<W: Write>(writer: &mut W, payload: &[u8]) -> io::Result<()> {
    if payload.len() > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "frame too large"));
    }
    let mut frame = Vec::with_capacity(4 + payload.len());
    frame.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    frame.extend_from_slice(payload);
    writer.write_all(&frame)?;
    writer.flush()
}

/// Whose allowance a connection from `address` counts against. Whoever has
/// one IPv6 address usually has the whole /64 around it, so that is one
/// sender.
pub fn sender_of(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(address) => {
            let mut octets = address.octets();
            octets[8..].fill(0);
            IpAddr::V6(Ipv6Addr::from(octets))
        }
        address => address,
    }
}

/// Counts the bytes of large frames received and not yet dealt with.
pub struct FrameBudget {
    in_all: usize,
    per_address: usize,
    held: Mutex<(usize, HashMap<IpAddr, usize>)>,
}

impl Default for FrameBudget {
    fn default() -> FrameBudget {
        FrameBudget::new(HELD_IN_ALL, HELD_PER_ADDRESS)
    }
}

impl FrameBudget {
    /// For the validators' addresses. Each is held to its own limit only: a
    /// limit on them all would let some of them use up the others' room.
    pub fn for_validators() -> FrameBudget {
        FrameBudget::new(usize::MAX, HELD_PER_VALIDATOR)
    }

    pub fn new(in_all: usize, per_address: usize) -> FrameBudget {
        FrameBudget { in_all, per_address, held: Mutex::new((0, HashMap::new())) }
    }

    /// The bytes one frame from `from` holds: none yet.
    pub fn hold(self: &Arc<FrameBudget>, from: IpAddr) -> FrameHold {
        FrameHold { budget: self.clone(), from: sender_of(from), bytes: 0 }
    }
}

/// What one frame holds of a `FrameBudget`, given back when dropped.
pub struct FrameHold {
    budget: Arc<FrameBudget>,
    from: IpAddr,
    bytes: usize,
}

impl FrameHold {
    /// Holds enough for a frame of which `received` bytes are here. False if
    /// the budget has no room for it.
    fn grow_to(&mut self, received: usize) -> bool {
        let more = received.saturating_sub(FREE_FRAME).saturating_sub(self.bytes);
        if more == 0 {
            return true;
        }
        let mut held = self.budget.held.lock().unwrap();
        let mine = held.1.get(&self.from).copied().unwrap_or(0);
        if held.0 + more > self.budget.in_all || mine + more > self.budget.per_address {
            return false;
        }
        held.0 += more;
        held.1.insert(self.from, mine + more);
        self.bytes += more;
        true
    }
}

impl Drop for FrameHold {
    fn drop(&mut self) {
        if self.bytes == 0 {
            return;
        }
        let mut held = self.budget.held.lock().unwrap();
        held.0 -= self.bytes;
        if let Some(mine) = held.1.get_mut(&self.from) {
            *mine -= self.bytes;
            if *mine == 0 {
                held.1.remove(&self.from);
            }
        }
    }
}

/// Reads one frame. Returns `None` if the peer closed the connection cleanly.
pub fn read_frame<R: Read>(reader: &mut R) -> io::Result<Option<Vec<u8>>> {
    read_paced(reader, None, FRAME_GRACE, FRAME_PACE)
}

/// Reads one frame, taking up memory only as its bytes arrive, whatever
/// length it says it has. Each single read is bounded by the socket's
/// timeout; `grace` and `pace` bound them all together, so that a byte now
/// and then cannot hold a frame open.
fn read_paced<R: Read>(
    reader: &mut R,
    mut hold: Option<&mut FrameHold>,
    grace: Duration,
    pace: usize,
) -> io::Result<Option<Vec<u8>>> {
    let mut frame = Arriving::paced(grace, pace);
    let mut piece = [0u8; 16 << 10];
    while !frame.whole() {
        let wanted = frame.wants().min(piece.len());
        let count = match reader.read(&mut piece[..wanted]) {
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        if count == 0 {
            return frame.cut_off().map(|()| None);
        }
        frame.add(&piece[..count], hold.as_deref_mut())?;
    }
    Ok(Some(frame.payload))
}

/// One frame on its way in, put together from its bytes as they arrive.
/// It takes up memory only for those that have, whatever length it says it
/// has.
pub(crate) struct Arriving {
    grace: Duration,
    pace: usize,
    /// When its first byte was here.
    started: Option<Instant>,
    length: [u8; 4],
    /// How many bytes of `length` are here.
    have: usize,
    /// How many bytes of the payload are still to come, once `length` says.
    left: usize,
    payload: Vec<u8>,
}

impl Arriving {
    pub(crate) fn new() -> Arriving {
        Arriving::paced(FRAME_GRACE, FRAME_PACE)
    }

    fn paced(grace: Duration, pace: usize) -> Arriving {
        Arriving { grace, pace, started: None, length: [0; 4], have: 0, left: 0, payload: Vec::new() }
    }

    /// Whether all of it is here.
    pub(crate) fn whole(&self) -> bool {
        self.have == self.length.len() && self.left == 0
    }

    /// The most bytes it takes next: up to the end of its length, and then
    /// up to its own end.
    pub(crate) fn wants(&self) -> usize {
        match self.length.len() - self.have {
            0 => self.left,
            length => length,
        }
    }

    /// Adds the next bytes, at least one and no more than it `wants`. An
    /// error if it is too large or too slow, or `hold` has no room for it.
    pub(crate) fn add(&mut self, bytes: &[u8], hold: Option<&mut FrameHold>) -> io::Result<()> {
        let started = *self.started.get_or_insert_with(Instant::now);
        let length_known = self.have == self.length.len();
        let received = if length_known { self.payload.len() } else { self.have } + bytes.len();
        if started.elapsed() > self.grace + Duration::from_secs_f64(received as f64 / self.pace as f64) {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "frame took too long to arrive"));
        }
        if !length_known {
            self.length[self.have..received].copy_from_slice(bytes);
            self.have = received;
            if self.have == self.length.len() {
                self.left = u32::from_le_bytes(self.length) as usize;
                if self.left > MAX_FRAME {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "frame too large"));
                }
            }
            return Ok(());
        }
        if let Some(hold) = hold
            && !hold.grow_to(received)
        {
            return Err(io::Error::other("too many large frames at once"));
        }
        if self.payload.capacity() < received {
            // At most double what is here, and never past the frame's end.
            self.payload.reserve_exact(self.payload.len().max(bytes.len()).min(self.left));
        }
        self.payload.extend_from_slice(bytes);
        self.left -= bytes.len();
        Ok(())
    }

    /// What the end of the connection means now: an error within a frame's
    /// payload, and otherwise that there is no further frame.
    pub(crate) fn cut_off(&self) -> io::Result<()> {
        match self.have == self.length.len() {
            true => Err(io::Error::new(io::ErrorKind::UnexpectedEof, "connection closed within a frame")),
            false => Ok(()),
        }
    }

    pub(crate) fn payload(self) -> Vec<u8> {
        self.payload
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orien_crypto::keytree::{MAX_HEIGHT, TreeSignature};
    use orien_crypto::ots;
    use orien_ledger::{Kind, Order, Signature, Validator};

    /// Gives one byte at a time, each after a pause.
    struct Trickle {
        bytes: Vec<u8>,
        at: usize,
        pause: Duration,
    }

    impl Read for Trickle {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            std::thread::sleep(self.pause);
            into[0] = self.bytes[self.at];
            self.at += 1;
            Ok(1)
        }
    }

    fn framed(payload: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        write_frame(&mut bytes, payload).unwrap();
        bytes
    }

    #[test]
    fn frames_read_back_as_written() {
        for size in [0, 1, 5, 16 << 10, (16 << 10) + 1, 1_000_000, MAX_FRAME] {
            let payload: Vec<u8> = (0..size).map(|i| i as u8).collect();
            let mut bytes = framed(&payload);
            bytes.extend(framed(b"next"));
            let mut reader = &bytes[..];
            let read = read_frame(&mut reader).unwrap().unwrap();
            assert!(read == payload && read.capacity() <= size);
            assert_eq!(read_frame(&mut reader).unwrap().unwrap(), b"next");
            assert!(read_frame(&mut reader).unwrap().is_none());
        }
        assert!(read_frame(&mut &((MAX_FRAME as u32) + 1).to_le_bytes()[..]).is_err());
        assert!(read_frame(&mut &framed(b"cut short")[..8]).is_err());
    }

    #[test]
    fn a_trickled_frame_is_given_up_and_a_slow_steady_one_is_not() {
        let (pause, grace) = (Duration::from_millis(5), Duration::from_millis(60));
        let mut trickle = Trickle { bytes: framed(&[7; 4096]), at: 0, pause };
        let error = read_paced(&mut trickle, None, grace, 1 << 20).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(trickle.at < 60, "given up soon after the grace, not at the end");
        // The length alone, trickled, is no way round it.
        let mut trickle = Trickle { bytes: framed(&[7; 4096]), at: 0, pause: Duration::from_millis(40) };
        assert!(read_paced(&mut trickle, None, grace, 1 << 20).is_err());
        assert!(trickle.at <= 4);
        // Past the grace, but at the pace asked for.
        let mut steady = Trickle { bytes: framed(&[7; 40]), at: 0, pause };
        assert_eq!(read_paced(&mut steady, None, grace, 50).unwrap().unwrap(), [7; 40]);
    }

    #[test]
    fn large_frames_from_strangers_are_bounded_and_ordinary_ones_always_fit() {
        let (one, two, three): (IpAddr, IpAddr, IpAddr) =
            ("10.0.0.1".parse().unwrap(), "10.0.0.2".parse().unwrap(), "10.0.0.3".parse().unwrap());
        let large = framed(&vec![1; FREE_FRAME + 1000]);
        let ordinary = framed(&vec![1; FREE_FRAME]);
        let budget = Arc::new(FrameBudget::new(3000, 2000));
        let read = |from: IpAddr, bytes: &[u8]| {
            let mut hold = budget.hold(from);
            read_paced(&mut &bytes[..], Some(&mut hold), FRAME_GRACE, FRAME_PACE).map(|_| hold)
        };
        let first = read(one, &large).unwrap();
        let _second = read(one, &large).unwrap();
        assert!(read(one, &large).is_err(), "one address has its share");
        let _third = read(two, &large).unwrap();
        assert!(read(three, &large).is_err(), "everyone together has theirs");
        for from in [one, two, three] {
            assert!(read(from, &ordinary).is_ok(), "an ordinary request is never kept out");
        }
        drop(first);
        assert!(read(three, &large).is_ok(), "room comes back once a frame is dealt with");
        drop((_second, _third));
        let held = budget.held.lock().unwrap();
        assert!(held.0 == 0 && held.1.is_empty());
    }

    #[test]
    fn a_validators_address_has_room_of_its_own_and_no_more() {
        let budget = Arc::new(FrameBudget::for_validators());
        let (one, two): (IpAddr, IpAddr) = ("10.0.0.1".parse().unwrap(), "10.0.0.2".parse().unwrap());
        let largest = |from: IpAddr| {
            let mut hold = budget.hold(from);
            hold.grow_to(MAX_FRAME).then_some(hold)
        };
        let held: Vec<_> = (0..4).map(|_| largest(one).expect("four of the largest fit")).collect();
        assert!(largest(one).is_none(), "a fifth does not");
        assert!(largest(two).is_some(), "another validator is not affected");
        drop(held);
        assert!(largest(one).is_some());
    }

    #[test]
    fn neighbours_in_one_ipv6_network_are_one_sender() {
        let of = |text: &str| sender_of(text.parse().unwrap());
        assert_eq!(of("2001:db8:1:2:3::4"), of("2001:db8:1:2:9::9"));
        assert_ne!(of("2001:db8:1:2::4"), of("2001:db8:1:3::4"));
        assert_eq!(of("::ffff:10.0.0.1"), of("10.0.0.1"));
        assert_ne!(of("10.0.0.1"), of("10.0.0.2"));
    }

    /// The network map reads and writes these bytes by itself, in Python.
    #[test]
    fn the_map_finds_the_connections_where_it_looks() {
        let request = borsh::to_vec(&Request::Links { from: 2 }).unwrap();
        assert_eq!(request, [30, 2, 0, 0, 0, 0, 0, 0, 0]);
        let minute = LinkMinute { minute: 3, tried: 4, failed: 1, connect: Some(5), answer: None, resent: Some(6) };
        let links = vec![Link { address: "a:1".into(), minutes: vec![minute] }];
        let answer = borsh::to_vec(&Response::Links(Links { now: 7, links })).unwrap();
        let mut expected = vec![35, 7, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 3, 0, 0, 0, b'a', b':', b'1', 1, 0, 0, 0];
        expected.extend([3, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 1, 0, 0, 0, 1, 5, 0, 0, 0, 0, 1, 6, 0, 0, 0]);
        assert_eq!(answer, expected);
    }

    /// Every field as large as the rules allow.
    #[test]
    fn the_largest_request_an_ordinary_client_sends_is_free() {
        let ots = ots::Signature { pub_seed: [1; ots::N], chains: [[1; ots::N]; ots::CHAINS] };
        let signature = |height: u8| TreeSignature { leaf: 0, ots: ots.clone(), path: vec![Hash32([1; 32]); height as usize] };
        let path = merkle::Path { index: 0, siblings: vec![Hash32([1; 32]); merkle::MAX_DEPTH] };
        let votes = (0..33)
            .map(|validator| Vote { validator, batch_path: path.clone(), signature: signature(MAX_HEIGHT) })
            .collect();
        let validator = Validator { root: Hash32([1; 32]), height: MAX_HEIGHT, address: "x".repeat(255) };
        let order = Order {
            from: Hash32([1; 32]),
            seq: u64::MAX,
            to: Hash32([1; 32]),
            amount: u64::MAX,
            max_fee: u64::MAX,
            kind: Kind::Stake { validator, proof: signature(MAX_HEIGHT) },
            next_key: Hash32([1; 32]),
            spare: Hash32([1; 32]),
        };
        let certificate = Certificate { epoch: 1, order, signature: Signature::Spare(signature(MAX_HEIGHT)), votes };
        let size = borsh::to_vec(&Request::Confirm(certificate)).unwrap().len();
        println!("the largest certificate is {size} bytes");
        assert!(size <= FREE_FRAME);
    }
}
