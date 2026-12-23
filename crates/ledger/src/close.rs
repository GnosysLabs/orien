//! Closing an epoch: what a checkpoint is, and when one is acceptable.
//!
//! Validators apply payments in whatever order they hear of them, and when
//! an epoch ends each has applied a slightly different set. A checkpoint
//! settles which payments the epoch holds, for everyone.
//!
//! Each validator first stops and signs a statement that pins what it had
//! applied. A proposer gathers statements from validators holding more than
//! two thirds of the stake and builds a checkpoint from them. The epoch then
//! holds every payment in any of those validators' pinned logs. That is
//! what keeps a final payment from being lost: a final payment was
//! confirmed by more than two thirds, any two such groups share an honest
//! validator, and that validator's pinned log contains the payment.
//!
//! Whether a checkpoint is acceptable is a test that gives every validator
//! the same answer, because it depends only on the checkpoint and on signed
//! data anyone can fetch. A validator may not reject one because of
//! something only it knows. If validators could, two of them might lock on
//! a checkpoint a third will never accept, and the network would stop.
//!
//! Unfinished payments are not part of the agreement at all. A validator
//! keeps its own promises across the checkpoint. The one exception is an
//! account whose owner signed twice: the statements carry the two signed
//! orders, and the checkpoint cancels that number and moves the account to
//! a spare key.

use crate::agree::Value;
use crate::attendance;
use crate::delegation::{self, Earner};
use crate::genesis::{Committee, Member, VerifyError};
use crate::release;
use crate::state::{Applied, Checked, State};
use crate::types::{AccountId, Certificate, Kind, Order, STAKE_PROOF_LEAF, SignedOrder, Validator, Vote};
use crate::versions::{MOST_NOTICES, Release};
use crate::work::Math;
use orien_crypto::keytree::TreeSignature;
use borsh::{BorshDeserialize, BorshSerialize};
use orien_crypto::{Hash32, Tag, hash, keytree};
use std::collections::{BTreeMap, BTreeSet};

/// A commitment to the payments a validator has applied in an epoch, in the
/// order it applied them. Once signed, the list cannot be changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Pin {
    pub length: u64,
    pub hash: Hash32,
}

impl Pin {
    /// The pin of an empty log.
    pub fn start(epoch: u64) -> Pin {
        Pin { length: 0, hash: hash(Tag::Pin, &[&epoch.to_le_bytes()]) }
    }

    /// Extends the pin by one applied order.
    pub fn add(&mut self, order_digest: &Hash32) {
        self.hash = hash(Tag::Pin, &[self.hash.as_bytes(), order_digest.as_bytes()]);
        self.length += 1;
    }

    pub fn of(epoch: u64, order_digests: &[Hash32]) -> Pin {
        let mut pin = Pin::start(epoch);
        for digest in order_digests {
            pin.add(digest);
        }
        pin
    }
}

/// A key tree a validator will sign with from the next epoch on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct NextKey {
    pub root: Hash32,
    pub height: u8,
}

/// What a validator signs when it stops work on an epoch. It makes one per
/// epoch and never votes or confirms anything in that epoch afterwards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    pub epoch: u64,
    pub validator: u16,
    /// Every payment it had applied when it stopped.
    pub log: Pin,
    /// Pairs of orders showing that an owner signed twice with one key.
    pub evidence: Vec<(SignedOrder, SignedOrder)>,
    /// Set when the validator's key tree is running low. The new tree
    /// replaces the old one when this epoch closes.
    pub next_key: Option<NextKey>,
    /// Proof that validators of this epoch cheated.
    pub cheats: Vec<Cheat>,
    /// Work shares it accepted this epoch.
    pub shares: Shares,
    /// The release the validator runs, and the upgrades that release
    /// announces (see `versions`). Named from the epoch the network starts
    /// noting releases; never before, when a validator on an older release
    /// could not read it.
    pub release: Option<Release>,
}

/// The byte that says whether a statement names a next key also says
/// whether it names its release: 0 or 1 for no key or a key, as it always
/// was, and this added on when a release follows the proofs of cheating. A
/// statement that names none is written exactly as before releases were
/// named, so its digest is the one it always had. A validator built before
/// reads the mark as damage and drops the statement, as it must: such
/// statements are made only from the epoch the network starts noting
/// releases, at whose checkpoint that validator stops agreeing anyway.
const NAMES_RELEASE: u8 = 2;

impl Statement {
    /// Everything but the work shares, which a statement writes after it
    /// and a proposal in one table for all of its statements.
    fn write_head<W: std::io::Write>(&self, writer: &mut W) -> std::io::Result<()> {
        self.epoch.serialize(writer)?;
        self.validator.serialize(writer)?;
        self.log.serialize(writer)?;
        self.evidence.serialize(writer)?;
        let mark = self.next_key.is_some() as u8 + if self.release.is_some() { NAMES_RELEASE } else { 0 };
        mark.serialize(writer)?;
        if let Some(key) = &self.next_key {
            key.serialize(writer)?;
        }
        self.cheats.serialize(writer)?;
        if let Some(release) = &self.release {
            release.serialize(writer)?;
        }
        Ok(())
    }

    /// What `write_head` wrote, with no work shares yet.
    fn read_head<R: std::io::Read>(reader: &mut R) -> std::io::Result<Statement> {
        let epoch = u64::deserialize_reader(reader)?;
        let validator = u16::deserialize_reader(reader)?;
        let log = Pin::deserialize_reader(reader)?;
        let evidence = Vec::deserialize_reader(reader)?;
        let mark = u8::deserialize_reader(reader)?;
        if mark > 1 + NAMES_RELEASE {
            return Err(invalid("a statement's next key is neither there nor missing"));
        }
        let next_key = if mark & 1 == 1 { Some(NextKey::deserialize_reader(reader)?) } else { None };
        let cheats = Vec::deserialize_reader(reader)?;
        let release = if mark & NAMES_RELEASE != 0 { Some(Release::deserialize_reader(reader)?) } else { None };
        Ok(Statement { epoch, validator, log, evidence, next_key, cheats, shares: Shares::default(), release })
    }
}

impl BorshSerialize for Statement {
    fn serialize<W: std::io::Write>(&self, writer: &mut W) -> std::io::Result<()> {
        self.write_head(writer)?;
        self.shares.serialize(writer)
    }
}

impl BorshDeserialize for Statement {
    fn deserialize_reader<R: std::io::Read>(reader: &mut R) -> std::io::Result<Self> {
        let mut statement = Statement::read_head(reader)?;
        statement.shares = Shares::deserialize_reader(reader)?;
        Ok(statement)
    }
}

/// A statement's work shares, written compactly: each account once, then
/// the nonces of its shares, about 8 bytes a share instead of 40.
///
/// There is exactly one way to write a set of shares (accounts in rising
/// order, each account's nonces in rising order, none repeated, no account
/// without a nonce), so a statement's digest depends only on which shares it
/// holds. Bytes written any other way are refused when read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shares(Vec<(AccountId, Vec<u64>)>);

impl Shares {
    pub fn len(&self) -> usize {
        self.0.iter().map(|(_, nonces)| nonces.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = Share> + '_ {
        self.0.iter().flat_map(|(account, nonces)| nonces.iter().map(|&nonce| Share { account: *account, nonce }))
    }

    /// The groups as written: each account with its nonces.
    pub fn groups(&self) -> &[(AccountId, Vec<u64>)] {
        &self.0
    }

    fn is_canonical(groups: &[(AccountId, Vec<u64>)]) -> bool {
        groups.windows(2).all(|pair| pair[0].0 < pair[1].0)
            && groups.iter().all(|(_, nonces)| !nonces.is_empty() && nonces.windows(2).all(|pair| pair[0] < pair[1]))
    }
}

impl FromIterator<Share> for Shares {
    fn from_iter<I: IntoIterator<Item = Share>>(shares: I) -> Shares {
        let mut grouped: BTreeMap<AccountId, BTreeSet<u64>> = BTreeMap::new();
        for share in shares {
            grouped.entry(share.account).or_default().insert(share.nonce);
        }
        Shares(grouped.into_iter().map(|(account, nonces)| (account, nonces.into_iter().collect())).collect())
    }
}

impl BorshSerialize for Shares {
    fn serialize<W: std::io::Write>(&self, writer: &mut W) -> std::io::Result<()> {
        self.0.serialize(writer)
    }
}

impl BorshDeserialize for Shares {
    fn deserialize_reader<R: std::io::Read>(reader: &mut R) -> std::io::Result<Self> {
        let groups = Vec::<(AccountId, Vec<u64>)>::deserialize_reader(reader)?;
        if !Shares::is_canonical(&groups) {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "work shares not in their one written form"));
        }
        Ok(Shares(groups))
    }
}

/// A piece of proof-of-work done for an account in one epoch: a number
/// whose hash, together with the account and the epoch's seed, falls below
/// the epoch's target. Finding one takes many tries; checking it takes one
/// hash. Work only shares out new coins: it never decides payments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, BorshSerialize, BorshDeserialize)]
pub struct Share {
    pub account: AccountId,
    pub nonce: u64,
}

impl Share {
    /// Whether this is a share in the epoch with this math, seed and target.
    pub fn counts(&self, math: Math, seed: &Hash32, target: u64) -> bool {
        crate::work::judge(math, seed, self) < target
    }
}

/// When an epoch closes, and the checkpoint before it. The time says how
/// many coins have been released; the checkpoint before is the seed that
/// the epoch's work was done against, which nobody could know in advance.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub previous: Hash32,
    pub time: u64,
}

/// The work shares the merged statements hold, each counted once, with how
/// many each account earned.
pub fn tally(committee: &Committee, seed: &Hash32, statements: &[&Statement]) -> BTreeMap<AccountId, u64> {
    let work = committee.work();
    let math = work.math(committee.epoch());
    // Each share once, however many statements hold it, then judged.
    let held: BTreeSet<Share> = statements.iter().flat_map(|s| s.shares.iter()).collect();
    // Any this validator has not checked yet, as when it started partway
    // through the epoch, are checked on all its spare cores first.
    let all: Vec<Share> = held.iter().copied().collect();
    crate::work::judge_many(math, seed, &all, crate::work::spare_cores());
    let shares = held.into_iter().filter(|share| share.counts(math, seed, work.target));
    let mut counts = BTreeMap::new();
    for share in shares {
        *counts.entry(share.account).or_insert(0) += 1;
    }
    counts
}

/// The next epoch's target, moved towards the number of shares wanted: an
/// epoch with too many shares makes the next one harder, too few easier,
/// by at most a factor of four each time.
pub fn next_target(committee: &Committee, shares: u64) -> u64 {
    let work = committee.work();
    // The epoch that moves to RandomX starts from a target set for it: the
    // BLAKE3 one would make a share take thousands of times longer.
    if work.math(committee.epoch() + 1) != work.math(committee.epoch()) {
        return work.randomx_target;
    }
    let epoch = committee.epoch();
    let (target, wanted) = (work.target as u128, work.wanted(epoch) as u128);
    let moved = match shares {
        0 => target * 4,
        n => target * wanted / n as u128,
    };
    let moved = moved.clamp((target / 4).max(1), target * 4);
    // When the number aimed for changes, the target changes with it at once,
    // on top of the usual step, rather than over several epochs.
    (moved * work.wanted(epoch + 1) as u128 / wanted).clamp(1, u64::MAX as u128) as u64
}

/// Proof that a validator cheated, made of its own signatures. Nobody can
/// make it against a validator that signs each thing once.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Cheat {
    /// Votes from one validator, in one epoch, for two different orders
    /// under the same account and number. Two such orders could otherwise
    /// both become final.
    TwoVotes { one: (Order, Vote), other: (Order, Vote) },
    /// Two different messages signed with the same one-time key. Each use
    /// reveals more of the key, so a second one lets others forge with it.
    KeyReuse { one: (Hash32, TreeSignature), other: (Hash32, TreeSignature) },
}

impl Cheat {
    /// The validator of this epoch that the proof convicts, if it holds.
    pub fn cheater(&self, committee: &Committee) -> Option<u16> {
        match self {
            Cheat::TwoVotes { one: (a, vote_a), other: (b, vote_b) } => {
                let network = committee.network();
                let (digest_a, digest_b) = (a.digest(network), b.digest(network));
                let conflicting = digest_a != digest_b && a.from == b.from && a.seq == b.seq;
                let same_voter = vote_a.validator == vote_b.validator;
                (conflicting
                    && same_voter
                    && committee.verify_vote(&digest_a, vote_a).is_ok()
                    && committee.verify_vote(&digest_b, vote_b).is_ok())
                .then_some(vote_a.validator)
            }
            Cheat::KeyReuse { one: (message_a, a), other: (message_b, b) } => {
                // The key kept for stake proofs signs a different message for
                // each stake it backs, by design.
                if message_a == message_b || a.leaf != b.leaf || a.leaf == STAKE_PROOF_LEAF {
                    return None;
                }
                // A signature is good under one root only, so it is worked
                // out once and looked for among the validators, instead of
                // being checked against each of them. Its path is as long as
                // its tree is high: any other length fits no validator.
                let height = a.path.len();
                if b.path.len() != height || !committee.members().iter().any(|m| m.height as usize == height) {
                    return None;
                }
                let root = keytree::recover_root(height as u8, a, message_a.as_bytes())?;
                let place = committee.members().iter().position(|m| m.root == root && m.height as usize == height)?;
                keytree::verify(&root, height as u8, b, message_b.as_bytes()).then_some(place as u16)
            }
        }
    }
}

/// The validators of this epoch that the merged statements prove cheated.
pub fn cheaters(committee: &Committee, statements: &[&Statement]) -> BTreeSet<u16> {
    statements.iter().flat_map(|s| &s.cheats).filter_map(|cheat| cheat.cheater(committee)).collect()
}

impl Statement {
    pub fn digest(&self, network: &Hash32) -> Hash32 {
        let bytes = borsh::to_vec(self).expect("writing to memory cannot fail");
        hash(Tag::Statement, &[network.as_bytes(), &bytes])
    }

    /// Whether any order it carries is of a kind delegation brought.
    pub fn names_delegation(&self) -> bool {
        self.names(Kind::is_delegation)
    }

    /// Whether any order it carries is of a kind locked sales brought.
    pub fn names_sale(&self) -> bool {
        self.names(Kind::is_sale)
    }

    fn names(&self, brought: impl Fn(&Kind) -> bool) -> bool {
        let in_evidence = self.evidence.iter().any(|(one, other)| brought(&one.order.kind) || brought(&other.order.kind));
        let in_cheats = self.cheats.iter().any(|cheat| match cheat {
            Cheat::TwoVotes { one, other } => brought(&one.0.kind) || brought(&other.0.kind),
            Cheat::KeyReuse { .. } => false,
        });
        in_evidence || in_cheats
    }
}

/// What validators agree on to close an epoch.
///
/// It is small. It does not list the payments: validators hold those
/// already, and the state root pins the result of applying them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Checkpoint {
    pub epoch: u64,
    /// The checkpoint before this one, or the network id for the first.
    /// Checkpoints form a chain back to the genesis file.
    pub previous: Hash32,
    /// Seconds since 1970 by the proposer's clock.
    pub time: u64,
    /// The root of every account's state once the epoch is closed.
    pub state: Hash32,
    /// How many payments the epoch holds.
    pub payments: u64,
    /// The statements it was built from, by validator, in validator order.
    pub merged: Vec<(u16, Hash32)>,
    /// The validators of the next epoch. Anyone who knows this epoch's
    /// validators and holds this checkpoint knows the next epoch's, which
    /// is how a newcomer follows the network forward from its genesis file.
    pub validators: Vec<Member>,
    /// How many units were released at this checkpoint.
    pub released: u64,
    /// The next epoch's work target.
    pub target: u64,
}

impl Checkpoint {
    pub fn digest(&self) -> Hash32 {
        let bytes = borsh::to_vec(self).expect("writing to memory cannot fail");
        hash(Tag::Checkpoint, &[&bytes])
    }
}

impl Value for Checkpoint {
    fn id(&self) -> Hash32 {
        self.digest()
    }
}

/// Why something offered as a checkpoint is not one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invalid {
    WrongEpoch,
    /// It does not follow the checkpoint this validator holds as the latest.
    WrongPrevious,
    /// The statements named do not cover more than two thirds of the stake,
    /// or are repeated or out of order.
    TooFewStatements,
    /// A statement named is not one this validator has from that validator.
    UnknownStatement(u16),
    /// The pinned log of a validator whose statement is named is not at
    /// hand, or is not the log its statement pins.
    MissingLog(u16),
    /// A payment in a named validator's pinned log is left out.
    MissingPayment(u16),
    /// A payment's votes or owner's signature do not check out.
    BadPayment(AccountId, u64),
    /// The payments skip one of an account's numbers, or use one twice.
    OutOfSequence(AccountId, u64),
    /// An account would end the epoch having paid out more than it holds.
    Overdrawn(AccountId),
    WrongCount,
    WrongState,
    /// The coins it says were released, or the next work target, are not
    /// what the merged statements and its time make them.
    WrongWork,
    /// The validators named for the next epoch are not the ones the merged
    /// statements lead to.
    WrongValidators,
}

/// The key tree that `validator`'s merged statement names to replace its
/// own, if it names a usable one. A key another validator already holds,
/// or a tree too tall to build, is passed over: the validator keeps the key
/// it has.
fn replacement(committee: &Committee, statements: &[&Statement], validator: u16) -> Option<NextKey> {
    let statement = statements.iter().find(|s| s.validator == validator)?;
    let key = statement.next_key?;
    let usable = key.height <= keytree::MAX_HEIGHT && committee.members().iter().all(|m| m.root != key.root);
    usable.then_some(key)
}

/// The validators of the next epoch. A fixed result of this epoch's
/// validators, the statements merged and the state the epoch ends in, so
/// every validator computes the same list.
///
/// The launch seats come first, each with the key tree its statement names
/// swapped in. After them come the accounts with the most stake, if at
/// least the minimum, largest first and ties by address, until the limit is
/// reached. A staked validator's new key tree is already in the state (see
/// `outcome`). A key tree that a validator placed earlier holds is passed
/// over, and so is its account.
///
/// Once delegation is open, a validator's stake here is its weight: its
/// operator's own stake, which alone must reach the minimum, and the coins
/// others have behind it, up to a limit (see `delegation::weight`). Coins
/// behind an account that is not chosen count for nothing, and neither do
/// coins behind an account whose stake backs a launch seat.
///
/// The seats fade as real stake arrives. Together they weigh what their
/// stakes in the genesis file add up to, less the stake of the validators
/// chosen, shared in the genesis file's proportions. Once the real stake
/// reaches that sum the seats leave the set, and they never come back.
///
/// From the epoch the network keeps going when validators go down (see
/// `attendance`), the weights are then set by its rules: a validator that
/// stopped signing votes with next to nothing, no staked validator votes
/// with more than an eighth, and the seats leave only once ten staked
/// validators have signed reliably for 720 checkpoints. Until then no seat
/// weighs less than an eighth.
///
/// From the epoch the network notes the releases validators run (see
/// `versions`), a validator whose latest release is older than an upgrade
/// that has begun needs votes with next to nothing too, from the epoch the
/// upgrade begins at until it names a release new enough.
pub fn next_validators(committee: &Committee, statements: &[&Statement], end: &State) -> Vec<Member> {
    let mut members = chosen(committee, statements, end);
    let behind: Vec<bool> =
        members.iter().map(|member| committee.versioned() && end.versions().behind(member)).collect();
    if committee.resilient() {
        let seats_stay = !attendance::seats_may_leave(end.attendance(), committee.epoch());
        attendance::weigh(&mut members, end.attendance(), &behind, seats_stay);
    } else {
        for (member, behind) in members.iter_mut().zip(behind) {
            if behind {
                member.stake = attendance::OUT_WEIGHT;
            }
        }
    }
    members
}

/// The validators `next_validators` names, weighed by stake alone.
fn chosen(committee: &Committee, statements: &[&Statement], end: &State) -> Vec<Member> {
    let rules = committee.staking();
    // From the epoch the rules of `attendance` apply, the seats also wait
    // for enough steady validators before they leave.
    let seats_may_leave =
        !committee.resilient() || attendance::seats_may_leave(end.attendance(), committee.epoch());
    // A validator caught cheating leaves for good: a launch seat is gone,
    // and staked coins are forfeit (see `outcome`).
    let caught = cheaters(committee, statements);
    let mut banned: Vec<Hash32> = caught.iter().map(|v| committee.members()[*v as usize].root).collect();
    banned.extend(end.banned().iter().copied());
    let mut seats = Vec::new();
    for (index, member) in committee.members().iter().enumerate() {
        if member.seat.is_none() || caught.contains(&(index as u16)) {
            continue;
        }
        let mut seat = member.clone();
        // A seat whose network names a move for it is reached at its new
        // address from that epoch on.
        if let Some(address) = member.seat.and_then(|n| committee.seat_address(n, committee.epoch() + 1)) {
            seat.address = address.to_string();
        }
        if let Some(key) = replacement(committee, statements, index as u16)
            && !banned.contains(&key.root)
        {
            seat.root = key.root;
            seat.height = key.height;
        }
        seats.push(seat);
    }
    let mut stakers = end.stakers(rules.min_stake);
    stakers.retain(|(_, validator, _)| !banned.contains(&validator.root));
    if committee.delegating() {
        let delegated = end.delegated();
        for (account, validator, stake) in stakers.iter_mut() {
            let backs_a_seat = seats.iter().any(|seat| seat.root == validator.root);
            if !backs_a_seat {
                *stake = delegation::weight(*stake, delegated.get(account).copied().unwrap_or(0));
            }
        }
    }
    stakers.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
    // Stake behind a seat's own key tree comes from the seat's operator. It
    // takes no place of its own: it adds to the seat's weight, and it counts
    // as real stake.
    let mut backing = vec![0u64; seats.len()];
    let mut others = Vec::new();
    for staker in &stakers {
        match seats.iter().position(|seat| seat.root == staker.1.root) {
            Some(seat) => backing[seat] = backing[seat].saturating_add(staker.2),
            None => others.push(staker),
        }
    }
    let choose = |mut members: Vec<Member>, stakers: &[&(AccountId, &Validator, u64)]| {
        for (account, validator, stake) in stakers {
            if members.len() >= rules.max_validators as usize {
                break;
            }
            if !validator.is_usable() || members.iter().any(|m: &Member| m.root == validator.root) {
                continue;
            }
            members.push(Member {
                root: validator.root,
                height: validator.height,
                stake: *stake,
                address: validator.address.clone(),
                account: Some(*account),
                seat: None,
            });
        }
        members
    };
    let seat_count = seats.len();
    let with_seats = choose(seats, &others);
    let real: u128 = with_seats[seat_count..].iter().map(|m| m.stake as u128).sum::<u128>()
        + backing.iter().map(|stake| *stake as u128).sum::<u128>();
    let seat_total: u128 = committee.seats().iter().map(|share| *share as u128).sum();
    if seat_count == 0 || (real >= seat_total && seats_may_leave) {
        let all: Vec<_> = stakers.iter().collect();
        return choose(Vec::new(), &all);
    }
    // Real stake past what the seats weighed at launch, while they wait,
    // leaves them next to nothing here: `attendance::weigh` lifts them.
    let remaining = seat_total.saturating_sub(real);
    let mut members = with_seats;
    for (seat, own) in members[..seat_count].iter_mut().zip(&backing) {
        let share = seat.seat.and_then(|n| committee.seats().get(n as usize)).copied().unwrap_or(0);
        // Never zero while the seats remain: a seat with no weight could
        // not take part.
        let faded = ((remaining * share as u128 / seat_total) as u64).max(1);
        seat.stake = faded.saturating_add(*own);
    }
    members
}

/// Each staked validator's part in the payout of the epoch `committee`
/// served, which began in state `start` and is about to end in `now`.
///
/// What earns in an epoch is what counted in its vote: the weights its
/// validators were chosen with, and the coins behind each when it began.
/// Coins that joined or left during the epoch earn from the next one, or
/// until this one. The commission is the one in force as the epoch closes,
/// so a cut made during it already holds; a raise never arrives that way.
/// A validator caught cheating earns nothing, and neither do those behind
/// it. Launch seats earn nothing.
///
/// Nor does a validator whose statement the checkpoint was not built from:
/// it was not there when the epoch closed, or the validator that put the
/// checkpoint forward could not reach it where its stake says it is, and
/// left its statement out (see `Closer::propose`). An hour's pay is for an
/// hour's work, and wallets and miners need a validator they can reach.
/// Its share stays in the pot for the validators that were there.
fn earners(
    committee: &Committee,
    start: &State,
    now: &State,
    caught: &BTreeSet<u16>,
    statements: &[&Statement],
) -> Vec<Earner> {
    let mut backers = start.backers();
    committee
        .members()
        .iter()
        .enumerate()
        .filter(|(place, _)| !caught.contains(&(*place as u16)))
        .filter(|(place, _)| statements.iter().any(|statement| statement.validator == *place as u16))
        .filter_map(|(_, member)| {
            let operator = member.account?;
            let own = start.account(&operator).map_or(0, |account| account.staked);
            let backers = backers.remove(&operator).unwrap_or_default();
            let behind = backers.iter().fold(0u64, |sum, (_, amount)| sum.saturating_add(*amount));
            Some(Earner {
                operator,
                weight: member.stake,
                // The part of its weight that is not its operator's own.
                delegated: member.stake.saturating_sub(own).min(behind),
                commission: now.commission(&operator),
                backers,
            })
        })
        .collect()
}

/// The payments offered for an epoch.
#[derive(Clone, Copy)]
enum Offered<'a> {
    /// With their votes and owners' signatures, all still to be checked.
    Certificates(&'a [Certificate]),
    /// Orders whose certificates the caller checked when it applied them.
    Checked(&'a [&'a Order]),
}

impl<'a> Offered<'a> {
    fn len(&self) -> usize {
        match self {
            Offered::Certificates(payments) => payments.len(),
            Offered::Checked(orders) => orders.len(),
        }
    }

    /// Each order, with its certificate where that still needs checking.
    fn orders(&self) -> Vec<(&'a Order, Option<&'a Certificate>)> {
        match self {
            Offered::Certificates(payments) => payments.iter().map(|p| (&p.order, Some(p))).collect(),
            Offered::Checked(orders) => orders.iter().map(|order| (*order, None)).collect(),
        }
    }
}

/// The state an epoch ends in. A fixed result of the state it began in, the
/// payments it holds and the statements it was built from, so that every
/// validator computes the same one.
///
/// Payments are applied first. Then each pair of orders offered as evidence
/// is tried, statement by statement. A pair that is real evidence against
/// the account as it now stands cancels the account's current number. A
/// pair that is not, because one of its orders became final or the account
/// was already cancelled, changes nothing.
pub fn outcome(
    committee: &Committee,
    start: &State,
    moment: Moment,
    payments: &[Certificate],
    statements: &[&Statement],
) -> Result<State, Invalid> {
    outcome_of(committee, start, moment, Offered::Certificates(payments), statements)
}

/// `outcome`, for a validator that holds the payments already. It checked
/// each certificate and each owner's signature when it applied them, and
/// does not check them a second time.
pub fn outcome_checked(
    committee: &Committee,
    start: &State,
    moment: Moment,
    orders: &[&Order],
    statements: &[&Statement],
) -> Result<State, Invalid> {
    outcome_of(committee, start, moment, Offered::Checked(orders), statements)
}

fn outcome_of(
    committee: &Committee,
    start: &State,
    moment: Moment,
    offered: Offered,
    statements: &[&Statement],
) -> Result<State, Invalid> {
    let network = committee.network();
    let mut state = start.clone();
    state.set_epoch(committee.epoch());
    state.record_credits();
    // An account's payments must go in number order. Across accounts the
    // order makes no difference.
    let mut ordered = offered.orders();
    ordered.sort_by_key(|(order, _)| (order.from, order.seq));
    for (order, certificate) in ordered {
        if let Some(payment) = certificate {
            let bad = Invalid::BadPayment(order.from, order.seq);
            committee.verify_certificate(payment).map_err(|_| bad.clone())?;
            let signed_by = payment.signature.signed_by(&order.digest(network)).ok_or(bad.clone())?;
            if !order.stake_proof_holds(network) {
                return Err(bad);
            }
            if state.seq(&order.from) == order.seq && !state.authorizes(order, &signed_by) {
                return Err(bad);
            }
        }
        match state.apply(order) {
            Ok(Applied::New) => {}
            _ => return Err(Invalid::OutOfSequence(order.from, order.seq)),
        }
    }
    if let Some(account) = state.overdrawn() {
        return Err(Invalid::Overdrawn(account));
    }
    for statement in statements {
        for (one, other) in &statement.evidence {
            let checked = |signed: &'_ SignedOrder| {
                let digest = signed.order.digest(network);
                signed.signature.signed_by(&digest).map(|by| (digest, by))
            };
            if let (Some((one_digest, one_by)), Some((other_digest, other_by))) = (checked(one), checked(other)) {
                let one = Checked { order: &one.order, digest: one_digest, by: one_by };
                let other = Checked { order: &other.order, digest: other_digest, by: other_by };
                // Stale or false evidence is simply not acted on.
                let _ = state.cancel(&one, &other);
            }
        }
    }
    // Locked payments whose time is up go back to their senders. Claims made
    // in time are among the payments above, so none is refunded by mistake.
    state.refund_expired(committee.epoch());
    // A staked validator caught cheating forfeits its stake, and earns no
    // share of the fees.
    // Its key tree is barred for good, whether it held a seat or stake.
    let caught = cheaters(committee, statements);
    // Once delegation is open the penalty is a share, the same for the
    // operator's stake and for the coins others have behind it, and it
    // grows with how much of the epoch's vote was caught together.
    let caught_weight = caught.iter().fold(0u64, |sum, cheater| sum.saturating_add(committee.stake_of(*cheater)));
    let rate = delegation::penalty(caught_weight, committee.total_stake());
    for cheater in &caught {
        let member = &committee.members()[*cheater as usize];
        state.ban(member.root);
        if let Some(account) = member.account {
            match committee.delegating() {
                true => state.penalise(&account, rate),
                false => state.forfeit(&account),
            }
        }
    }
    let work = committee.work();
    let since_start = moment.time.saturating_sub(work.start_time);
    let shares: Vec<(AccountId, u64)> = tally(committee, &moment.previous, statements).into_iter().collect();
    if committee.delegating() {
        // The epoch's fees, and a share of the coins released since the
        // last checkpoint, go to the validators with real stake behind them
        // and to those whose coins are behind them. With no staked
        // validator to pay, every released coin goes to work.
        let earners = earners(committee, start, &state, &caught, statements);
        let released = state.release_up_to(release::released(since_start).min(work.cap));
        if earners.iter().any(|earner| earner.weight > 0) {
            state.share_release(released, committee.stakers_share());
        }
        state.pay_staked(&earners);
        state.pay_rewards(&shares);
    } else {
        // The epoch's fees go to the validators with real stake behind
        // them, in proportion to it. Launch seats earn none.
        let earners: Vec<(AccountId, u64)> = committee
            .members()
            .iter()
            .enumerate()
            .filter(|(place, _)| !caught.contains(&(*place as u16)))
            .filter_map(|(_, member)| member.account.map(|account| (account, member.stake)))
            .collect();
        state.pay_fees(&earners);
        // The coins released since the last checkpoint go to the epoch's
        // work, share by share. With no shares they wait for the next
        // epoch's.
        state.release_up_to(release::released(since_start).min(work.cap));
        state.pay_rewards(&shares);
    }
    // A staked validator that announced a new key tree signs with it from
    // the next epoch. Its stake names its key, so the change goes there.
    for statement in statements {
        let staker = committee.members().get(statement.validator as usize).and_then(|m| m.account);
        if let (Some(account), Some(key)) = (staker, replacement(committee, statements, statement.validator)) {
            state.rekey_validator(&account, key.root, key.height);
        }
    }
    state.settle_stakes(committee.epoch(), committee.staking().unstake_epochs);
    // Who signed this checkpoint: the validators whose statements it was
    // built from. What the next epoch's validators weigh hangs on it.
    if committee.resilient() {
        let merged: BTreeSet<u16> = statements.iter().map(|statement| statement.validator).collect();
        state.note_attendance(committee.epoch(), committee.members(), |place| merged.contains(&place));
    }
    // The release each of them named, and the upgrades their releases
    // announce. One that begins with the next epoch begins here, and the
    // next epoch's weights hang on it.
    if committee.versioned() {
        let (network, key) = (*committee.network(), committee.release_key());
        let said = |place: u16| {
            statements.iter().find(|statement| statement.validator == place).and_then(|statement| statement.release.as_ref())
        };
        let holds = |notice: &crate::versions::Notice| key.is_some_and(|key| notice.holds(&network, &key));
        state.note_versions(committee.epoch(), committee.members(), said, holds);
    }
    state.set_epoch(committee.epoch() + 1);
    Ok(state)
}

/// Checks that the statements named cover more than two thirds of the
/// stake, each validator once and in order.
fn enough(committee: &Committee, validators: impl Iterator<Item = u16>) -> bool {
    let mut stake = 0u64;
    let mut previous: Option<u16> = None;
    for validator in validators {
        if previous.is_some_and(|p| validator <= p) || committee.stake_of(validator) == 0 {
            return false;
        }
        previous = Some(validator);
        stake += committee.stake_of(validator);
    }
    committee.has_quorum(stake)
}

/// Builds the checkpoint a proposer puts forward, and the state it leads
/// to. `payments` is everything the proposer has applied this epoch, which
/// must take in the pinned log of every statement it names.
pub fn propose(
    committee: &Committee,
    previous: Hash32,
    time: u64,
    start: &State,
    payments: &[Certificate],
    statements: &[&Statement],
) -> Result<(Checkpoint, State), Invalid> {
    propose_of(committee, previous, time, start, Offered::Certificates(payments), statements)
}

/// `propose`, for a validator that checked the payments when it applied them.
pub fn propose_checked(
    committee: &Committee,
    previous: Hash32,
    time: u64,
    start: &State,
    orders: &[&Order],
    statements: &[&Statement],
) -> Result<(Checkpoint, State), Invalid> {
    propose_of(committee, previous, time, start, Offered::Checked(orders), statements)
}

fn propose_of(
    committee: &Committee,
    previous: Hash32,
    time: u64,
    start: &State,
    offered: Offered,
    statements: &[&Statement],
) -> Result<(Checkpoint, State), Invalid> {
    if !enough(committee, statements.iter().map(|s| s.validator)) {
        return Err(Invalid::TooFewStatements);
    }
    let end = outcome_of(committee, start, Moment { previous, time }, offered, statements)?;
    let shares = tally(committee, &previous, statements).values().sum();
    let checkpoint = Checkpoint {
        epoch: committee.epoch(),
        previous,
        time,
        state: end.root(),
        payments: offered.len() as u64,
        merged: statements.iter().map(|s| (s.validator, s.digest(committee.network()))).collect(),
        validators: next_validators(committee, statements, &end),
        released: end.released() - start.released(),
        target: next_target(committee, shares),
    };
    Ok((checkpoint, end))
}

/// What a validator has gathered to judge a proposed checkpoint with. All
/// of it is signed or pinned by someone, and any validator can fetch it.
pub struct Gathered<'a> {
    /// Statements received, by validator, signatures already checked.
    pub statements: &'a BTreeMap<u16, Statement>,
    /// The orders in each validator's pinned log, as digests, in its order.
    pub logs: &'a BTreeMap<u16, Vec<Hash32>>,
    /// The payments the proposer says the epoch holds.
    pub payments: &'a [Certificate],
}

/// Judges a proposed checkpoint. Returns the state it leads to.
///
/// Every validator given the same checkpoint and the same gathered data
/// reaches the same verdict. The checkpoint's time is not judged here: that
/// is the one test that depends on the validator's own clock, and it is
/// asked only of a checkpoint proposed for the first time.
pub fn validate(
    committee: &Committee,
    previous: &Hash32,
    start: &State,
    checkpoint: &Checkpoint,
    gathered: &Gathered,
) -> Result<State, Invalid> {
    let logs = |validator: u16| gathered.logs.get(&validator).map(Vec::as_slice);
    let statements = |validator: u16| gathered.statements.get(&validator);
    validate_of(committee, previous, start, checkpoint, &statements, &logs, Offered::Certificates(gathered.payments))
}

/// `validate`, for a validator that checked the payments when it applied
/// them. `statement` and `log` give what it has gathered from a validator:
/// the statement, and the orders in that statement's pinned log.
pub fn validate_checked<'a>(
    committee: &Committee,
    previous: &Hash32,
    start: &State,
    checkpoint: &Checkpoint,
    statement: &dyn Fn(u16) -> Option<&'a Statement>,
    log: &dyn Fn(u16) -> Option<&'a [Hash32]>,
    orders: &[&Order],
) -> Result<State, Invalid> {
    validate_of(committee, previous, start, checkpoint, statement, log, Offered::Checked(orders))
}

fn validate_of<'a>(
    committee: &Committee,
    previous: &Hash32,
    start: &State,
    checkpoint: &Checkpoint,
    statement_of: &dyn Fn(u16) -> Option<&'a Statement>,
    log_of: &dyn Fn(u16) -> Option<&'a [Hash32]>,
    offered: Offered,
) -> Result<State, Invalid> {
    let network = committee.network();
    if checkpoint.epoch != committee.epoch() {
        return Err(Invalid::WrongEpoch);
    }
    if checkpoint.previous != *previous {
        return Err(Invalid::WrongPrevious);
    }
    if !enough(committee, checkpoint.merged.iter().map(|(validator, _)| *validator)) {
        return Err(Invalid::TooFewStatements);
    }
    let held: BTreeSet<Hash32> = offered.orders().iter().map(|(order, _)| order.digest(network)).collect();
    let mut merged = Vec::with_capacity(checkpoint.merged.len());
    for (validator, digest) in &checkpoint.merged {
        let statement = statement_of(*validator)
            .filter(|s| s.validator == *validator && s.epoch == checkpoint.epoch && s.digest(network) == *digest)
            .ok_or(Invalid::UnknownStatement(*validator))?;
        // Everything this validator had applied when it stopped must be in.
        let log = log_of(*validator)
            .filter(|log| Pin::of(checkpoint.epoch, log) == statement.log)
            .ok_or(Invalid::MissingLog(*validator))?;
        if !log.iter().all(|order| held.contains(order)) {
            return Err(Invalid::MissingPayment(*validator));
        }
        merged.push(statement);
    }
    if checkpoint.payments != offered.len() as u64 {
        return Err(Invalid::WrongCount);
    }
    let moment = Moment { previous: *previous, time: checkpoint.time };
    let end = outcome_of(committee, start, moment, offered, &merged)?;
    if end.root() != checkpoint.state {
        return Err(Invalid::WrongState);
    }
    if checkpoint.validators != next_validators(committee, &merged, &end) {
        return Err(Invalid::WrongValidators);
    }
    let shares = tally(committee, previous, &merged).values().sum();
    if checkpoint.released != end.released() - start.released() || checkpoint.target != next_target(committee, shares) {
        return Err(Invalid::WrongWork);
    }
    Ok(end)
}

/// Something a validator signed. The signature covers a batch, and the
/// path inside `proof` ties this item to it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Signed<T> {
    pub body: T,
    pub proof: Vote,
}

/// A vote in the agreement on a checkpoint: for the checkpoint with this
/// digest, or for nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Ballot {
    /// False for a prevote, true for a precommit.
    pub precommit: bool,
    pub round: u32,
    pub id: Option<Hash32>,
}

impl Ballot {
    /// What a validator signs to cast it. The epoch and the network are
    /// part of every batch a validator signs, so a ballot counts only in
    /// the epoch it was cast in.
    pub fn item(&self) -> Hash32 {
        let flags = [self.precommit as u8, self.id.is_some() as u8];
        hash(Tag::Ballot, &[&flags, &self.round.to_le_bytes(), self.id.unwrap_or_default().as_bytes()])
    }
}

/// A checkpoint put forward by a round's proposer, with what the others
/// need in order to judge it.
///
/// Written, it carries each work share once: the statements without their
/// shares, then one table of every share any of them holds, each marked with
/// which of the statements hold it (see `PackedShares`). Read back, every
/// statement is whole again, exactly as its validator signed it. So a
/// proposal's size follows the number of shares, not shares times
/// validators.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposal {
    pub round: u32,
    pub checkpoint: Checkpoint,
    /// Set when the checkpoint is not new: an earlier round in which more
    /// than two thirds prevoted for it.
    pub valid_round: Option<u32>,
    /// Those prevotes. The proposer's signature does not cover them: each
    /// carries its own.
    pub backers: Vec<Vote>,
    /// The statements the checkpoint was built from. Each carries its own
    /// signature too.
    pub statements: Vec<Signed<Statement>>,
}

impl Proposal {
    /// What the proposer signs.
    pub fn item(&self) -> Hash32 {
        let earlier = [self.valid_round.is_some() as u8];
        hash(
            Tag::Proposal,
            &[
                &self.round.to_le_bytes(),
                &earlier,
                &self.valid_round.unwrap_or(0).to_le_bytes(),
                self.checkpoint.digest().as_bytes(),
            ],
        )
    }
}

/// The most statements a proposal can carry: one bit each in a share's
/// mark. Far above the most validators a network may have.
pub const MAX_PACKED_STATEMENTS: usize = 64;

/// Every share the statements of a proposal hold, each once: by account in
/// rising order, then by nonce in rising order, with a mark whose bit `i` is
/// set when statement `i` holds the share. A mark is never zero and never
/// names a statement that is not there.
type PackedShares = Vec<(AccountId, Vec<(u64, u64)>)>;

fn invalid(what: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, what.to_string())
}

fn pack_shares(statements: &[Signed<Statement>]) -> std::io::Result<PackedShares> {
    if statements.len() > MAX_PACKED_STATEMENTS {
        return Err(invalid("too many statements for one proposal"));
    }
    let mut marks: BTreeMap<AccountId, BTreeMap<u64, u64>> = BTreeMap::new();
    for (i, signed) in statements.iter().enumerate() {
        for (account, nonces) in signed.body.shares.groups() {
            let entry = marks.entry(*account).or_default();
            for nonce in nonces {
                *entry.entry(*nonce).or_insert(0) |= 1u64 << i;
            }
        }
    }
    Ok(marks.into_iter().map(|(account, nonces)| (account, nonces.into_iter().collect())).collect())
}

/// Each statement's own shares, from the table, in their one written form.
fn unpack_shares(table: &PackedShares, statements: usize) -> std::io::Result<Vec<Shares>> {
    let allowed = if statements >= 64 { u64::MAX } else { (1u64 << statements) - 1 };
    if table.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
        return Err(invalid("share table accounts out of order"));
    }
    let mut each: Vec<Vec<(AccountId, Vec<u64>)>> = vec![Vec::new(); statements];
    for (account, entries) in table {
        if entries.is_empty() || entries.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return Err(invalid("share table nonces out of order"));
        }
        for &(nonce, mark) in entries {
            if mark == 0 || mark & !allowed != 0 {
                return Err(invalid("share marked for no statement, or one not there"));
            }
            for (i, groups) in each.iter_mut().enumerate() {
                if mark & (1u64 << i) != 0 {
                    match groups.last_mut() {
                        Some((last, nonces)) if last == account => nonces.push(nonce),
                        _ => groups.push((*account, vec![nonce])),
                    }
                }
            }
        }
    }
    Ok(each.into_iter().map(Shares).collect())
}

impl BorshSerialize for Proposal {
    fn serialize<W: std::io::Write>(&self, writer: &mut W) -> std::io::Result<()> {
        self.round.serialize(writer)?;
        self.checkpoint.serialize(writer)?;
        self.valid_round.serialize(writer)?;
        self.backers.serialize(writer)?;
        let table = pack_shares(&self.statements)?;
        (self.statements.len() as u32).serialize(writer)?;
        for signed in &self.statements {
            signed.body.write_head(writer)?;
            signed.proof.serialize(writer)?;
        }
        table.serialize(writer)
    }
}

impl BorshDeserialize for Proposal {
    fn deserialize_reader<R: std::io::Read>(reader: &mut R) -> std::io::Result<Self> {
        let round = u32::deserialize_reader(reader)?;
        let checkpoint = Checkpoint::deserialize_reader(reader)?;
        let valid_round = Option::<u32>::deserialize_reader(reader)?;
        let backers = Vec::<Vote>::deserialize_reader(reader)?;
        let count = u32::deserialize_reader(reader)? as usize;
        if count > MAX_PACKED_STATEMENTS {
            return Err(invalid("too many statements for one proposal"));
        }
        let mut heads = Vec::with_capacity(count);
        for _ in 0..count {
            let statement = Statement::read_head(reader)?;
            heads.push(Signed { body: statement, proof: Vote::deserialize_reader(reader)? });
        }
        let table = PackedShares::deserialize_reader(reader)?;
        for (signed, shares) in heads.iter_mut().zip(unpack_shares(&table, count)?) {
            signed.body.shares = shares;
        }
        Ok(Proposal { round, checkpoint, valid_round, backers, statements: heads })
    }
}

/// A checkpoint with the precommits that decided it, from validators
/// holding more than two thirds of the stake. Anyone who knows the epoch's
/// validators can check it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Decided {
    pub checkpoint: Checkpoint,
    pub round: u32,
    /// In validator order.
    pub precommits: Vec<Vote>,
}

/// What validators send each other to close an epoch.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Message {
    Statement(Signed<Statement>),
    Proposal(Signed<Proposal>),
    Ballot(Signed<Ballot>),
    Decided(Decided),
}

/// Whether this statement was signed by the validator it names, in the
/// committee's epoch.
///
/// Before the epoch that opens delegation, a statement that carries one of
/// its kinds of order, as evidence or as proof of cheating, is refused. A
/// validator still on the version before cannot read such a statement, and
/// drops it; while a network is being upgraded both must treat it alike,
/// or the two versions could stop agreeing on which statements exist. For
/// the same reason a statement that names its release is refused before the
/// epoch the network starts noting releases, and one carrying more than
/// `MOST_NOTICES` notices always is.
pub fn verify_statement(committee: &Committee, signed: &Signed<Statement>) -> bool {
    let statement = &signed.body;
    let release_fits = match &statement.release {
        None => true,
        Some(release) => committee.versioned() && release.notices.len() <= MOST_NOTICES,
    };
    statement.epoch == committee.epoch()
        && statement.validator == signed.proof.validator
        && (committee.delegating() || !statement.names_delegation())
        && (committee.selling() || !statement.names_sale())
        && release_fits
        && committee.verify_item(&statement.digest(committee.network()), &signed.proof).is_ok()
}

pub fn verify_ballot(committee: &Committee, signed: &Signed<Ballot>) -> bool {
    committee.verify_item(&signed.body.item(), &signed.proof).is_ok()
}

/// Whether the proposer's own signature on a proposal is good. The prevotes
/// and statements it carries are checked separately.
pub fn verify_proposal(committee: &Committee, signed: &Signed<Proposal>) -> bool {
    signed.body.checkpoint.epoch == committee.epoch()
        && committee.verify_item(&signed.body.item(), &signed.proof).is_ok()
}

/// The validators who cast `ballot`, going by these signatures. `None` if
/// any signature is bad or any validator appears twice.
pub fn voters(committee: &Committee, ballot: &Ballot, signatures: &[Vote]) -> Option<Vec<u16>> {
    let item = ballot.item();
    let mut seen = BTreeSet::new();
    for signature in signatures {
        committee.verify_item(&item, signature).ok()?;
        if !seen.insert(signature.validator) {
            return None;
        }
    }
    Some(seen.into_iter().collect())
}

/// Checks that a checkpoint was decided: that validators of this epoch
/// holding more than two thirds of the stake precommitted to it.
pub fn verify_decided(committee: &Committee, decided: &Decided) -> Result<(), VerifyError> {
    let checkpoint = &decided.checkpoint;
    if checkpoint.epoch != committee.epoch() {
        return Err(VerifyError::WrongEpoch { found: checkpoint.epoch, current: committee.epoch() });
    }
    let item = Ballot { precommit: true, round: decided.round, id: Some(checkpoint.digest()) }.item();
    let mut stake = 0u64;
    let mut previous: Option<u16> = None;
    for precommit in &decided.precommits {
        if previous.is_some_and(|p| precommit.validator <= p) {
            return Err(VerifyError::VotesOutOfOrder);
        }
        previous = Some(precommit.validator);
        stake += committee.verify_item(&item, precommit)?;
    }
    if !committee.has_quorum(stake) {
        return Err(VerifyError::NoQuorum { stake, total: committee.total_stake() });
    }
    Ok(())
}
