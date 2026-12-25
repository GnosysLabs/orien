//! Keeping the network going when validators go down.
//!
//! A checkpoint needs statements from validators holding more than two
//! thirds of the vote. A validator that has gone away still counts in the
//! total, so each one that goes leaves less room for the next: with enough
//! of the vote gone at once, no checkpoint can be made at all. Three rules,
//! all switched on at one epoch, keep that room:
//!
//! 1. **No one holds too much of the vote.** Outside the launch seats, a
//!    validator's weight is cut to an eighth of the whole (12.5%), or to an
//!    equal share when fewer than eight validators have weight. Cutting one
//!    validator raises everyone else's share in proportion. While the seats
//!    sit they are not cut: they are the network's backstop, and cutting
//!    them now would hand a third of the vote to two outside validators.
//! 2. **A validator that stops signing leaves the vote.** A validator whose
//!    statement is in none of the last six checkpoints it was a validator
//!    for keeps its place but votes with a weight of one, nothing next to
//!    the rest. It earns nothing either. Once its statement is in six
//!    checkpoints in a row again, its weight comes back. Its statement is
//!    left out when it made none, or when the validator putting the
//!    checkpoint forward could not reach it where its stake says it is
//!    (see `docs/delegation.md`, "No work, no pay").
//! 3. **The seats stay until others have proven themselves.** The seats
//!    leave only once at least ten staked validators have each signed at
//!    least 22 of every 24 checkpoints for 720 checkpoints running, as well
//!    as real stake reaching what the seats weighed at launch. Until then
//!    none of them weighs less than an eighth of the vote, so together they
//!    can always stop a checkpoint that they did not agree to.
//!
//! Everything here is decided from the checkpoints themselves (which
//! statements each one merged), so every validator works out the same
//! answer. The record of who signed is kept in the state, one more leaf of
//! the state root, after everything that was there before. A state with no
//! records, as every state before the switch, has the root and the snapshot
//! it always had.

use crate::delegation::{self, Operator};
use crate::genesis::Member;
use crate::types::AccountId;
use borsh::{BorshDeserialize, BorshSerialize};
use std::collections::BTreeMap;

/// Outside the launch seats, no validator votes with more than one part in
/// this many of the whole: an eighth, 12.5%.
pub const MOST_SHARE: u64 = 8;

/// A validator whose statement is in none of this many checkpoints in a row
/// leaves the vote.
pub const MISSES_OUT: u32 = 6;

/// A validator out of the vote comes back once its statement is in this
/// many checkpoints in a row.
pub const SIGNS_BACK: u32 = 6;

/// How many of a validator's latest checkpoints are remembered.
pub const WINDOW: u8 = 24;

/// A validator is reliable while its statement is in at least this many of
/// its latest `WINDOW` checkpoints.
pub const RELIABLE: u32 = 22;

/// How many checkpoints running a validator must have been reliable to count
/// towards letting the launch seats go: 720, about thirty days.
pub const STEADY_CHECKPOINTS: u64 = 720;

/// How many such validators the launch seats wait for.
pub const STEADY_VALIDATORS: usize = 10;

/// The weight of a validator out of the vote: enough to sign a statement
/// and so come back, too little to count for anything.
pub const OUT_WEIGHT: u64 = 1;

/// Whose record it is. A launch seat by its place in the genesis file, a
/// staked validator by its operator's account: both stay the same when the
/// validator changes its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, BorshSerialize, BorshDeserialize)]
pub enum Who {
    Seat(u16),
    Staked(AccountId),
}

impl Who {
    pub fn of(member: &Member) -> Option<Who> {
        match (member.seat, member.account) {
            (Some(seat), _) => Some(Who::Seat(seat)),
            (None, Some(account)) => Some(Who::Staked(account)),
            (None, None) => None,
        }
    }
}

/// Which of its latest checkpoints a validator signed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Record {
    /// Bit `i` is set when its statement was in the checkpoint `i` before
    /// the latest it was a validator for. Only the lowest `served` count.
    pub signed: u32,
    /// How many checkpoints it has been a validator for, up to `WINDOW`.
    pub served: u8,
    /// Set when it has left the vote.
    pub out: bool,
    /// The epoch of the first checkpoint of its current run of being
    /// reliable, if it is in one.
    pub steady_since: Option<u64>,
}

fn lowest(bits: u8) -> u32 {
    if bits >= 32 { u32::MAX } else { (1u32 << bits) - 1 }
}

impl Record {
    /// How many of its latest checkpoints in a row lack its statement.
    pub fn missed_in_a_row(&self) -> u32 {
        self.signed.trailing_zeros().min(self.served as u32)
    }

    /// How many of its latest checkpoints in a row hold its statement.
    pub fn signed_in_a_row(&self) -> u32 {
        (!self.signed).trailing_zeros().min(self.served as u32)
    }

    /// How many of its latest `WINDOW` checkpoints hold its statement.
    pub fn signed_of_latest(&self) -> u32 {
        (self.signed & lowest(self.served)).count_ones()
    }

    /// Whether it signs reliably: it has been a validator for a whole
    /// window, signed at least `RELIABLE` checkpoints of it, and is in the
    /// vote.
    pub fn reliable(&self) -> bool {
        !self.out && self.served >= WINDOW && self.signed_of_latest() >= RELIABLE
    }

    /// For how many checkpoints, up to and including the one closing
    /// `epoch`, it has been reliable without a break.
    pub fn steady_for(&self, epoch: u64) -> u64 {
        self.steady_since.map_or(0, |since| epoch.saturating_add(1).saturating_sub(since))
    }

    /// Notes the checkpoint closing `epoch`, which it was a validator for,
    /// and whether its statement was in it.
    pub fn note(&mut self, epoch: u64, signed: bool) {
        self.signed = ((self.signed << 1) | signed as u32) & lowest(WINDOW);
        self.served = self.served.saturating_add(1).min(WINDOW);
        if !self.out && self.missed_in_a_row() >= MISSES_OUT {
            self.out = true;
        } else if self.out && self.signed_in_a_row() >= SIGNS_BACK {
            self.out = false;
        }
        self.steady_since = if self.reliable() { Some(self.steady_since.unwrap_or(epoch)) } else { None };
    }
}

/// Every record, by whose it is.
pub type Attendance = BTreeMap<Who, Record>;

/// The records once the checkpoint closing `epoch` is noted: one for each
/// of `members`, the validators of that epoch, marked signed where `merged`
/// says their statement is in it. A validator that is no longer one of them
/// loses its record, and starts afresh should it come back.
pub fn noted(before: &Attendance, epoch: u64, members: &[Member], merged: impl Fn(u16) -> bool) -> Attendance {
    let mut after = Attendance::new();
    for (place, member) in members.iter().enumerate() {
        let Some(who) = Who::of(member) else { continue };
        let mut record = before.get(&who).copied().unwrap_or_default();
        record.note(epoch, merged(place as u16));
        after.insert(who, record);
    }
    after
}

/// Whether the launch seats may leave at the checkpoint closing `epoch`:
/// at least `STEADY_VALIDATORS` staked validators have been reliable for
/// `STEADY_CHECKPOINTS` checkpoints running.
pub fn seats_may_leave(attendance: &Attendance, epoch: u64) -> bool {
    let steady = attendance
        .iter()
        .filter(|(who, record)| matches!(who, Who::Staked(_)) && record.steady_for(epoch) >= STEADY_CHECKPOINTS)
        .count();
    steady >= STEADY_VALIDATORS
}

/// Whether `member` has left the vote, going by `attendance`.
pub fn is_out(attendance: &Attendance, member: &Member) -> bool {
    Who::of(member).and_then(|who| attendance.get(&who)).is_some_and(|record| record.out)
}

/// Sets each member's weight by the three rules: those out of the vote
/// weigh `OUT_WEIGHT`; while `seats_stay`, no launch seat in the vote weighs
/// less than an eighth of the whole; and no staked validator in the vote
/// weighs more than an eighth, or than an equal share where fewer than
/// eight of them carry the vote alone.
///
/// A member is out of the vote when `attendance` says so, or when `behind`
/// marks it: its release is older than an upgrade that has begun needs
/// (see `versions`).
///
/// The seats are raised before anyone is cut, and cutting only raises their
/// share, so both hold at the end.
pub fn weigh(members: &mut [Member], attendance: &Attendance, behind: &[bool], seats_stay: bool) {
    let out: Vec<bool> = members
        .iter()
        .enumerate()
        .map(|(i, member)| is_out(attendance, member) || behind.get(i).copied().unwrap_or(false))
        .collect();
    let mut weights: Vec<u64> =
        members.iter().zip(&out).map(|(member, out)| if *out { OUT_WEIGHT } else { member.stake }).collect();
    let seats: Vec<bool> = members.iter().zip(&out).map(|(member, out)| member.seat.is_some() && !out).collect();
    let staked: Vec<bool> = members.iter().zip(&out).map(|(member, out)| member.seat.is_none() && !out).collect();
    let seats_in_vote = seats.iter().any(|seat| *seat);
    if seats_stay && seats_in_vote {
        lift(&mut weights, &seats, MOST_SHARE);
    }
    // With the seats holding their eighths, an eighth is always reachable.
    // Without them, fewer than eight validators can only be made equal.
    let in_vote = staked.iter().filter(|staked| **staked).count() as u64;
    let parts = if seats_stay && seats_in_vote { MOST_SHARE } else { MOST_SHARE.min(in_vote) };
    if parts > 0 {
        cap(&mut weights, &staked, parts);
    }
    for (member, weight) in members.iter_mut().zip(weights) {
        member.stake = weight.max(1);
    }
}

/// Cuts each weight marked in `capped` to at most one part in `parts` of
/// the total once cut, leaving the rest as they are: what is cut raises
/// everyone else's share in proportion. The largest are cut first, to one
/// level `L` where `L = (what is not cut) / (parts - how many are cut)`.
///
/// `parts` must not be more than the weights marked unless the unmarked
/// ones carry real weight: otherwise the only level is next to nothing.
pub fn cap(weights: &mut [u64], capped: &[bool], parts: u64) {
    let mut order: Vec<usize> = (0..weights.len()).filter(|i| capped[*i]).collect();
    order.sort_by(|a, b| weights[*b].cmp(&weights[*a]).then(a.cmp(b)));
    let mut rest: u128 = weights.iter().map(|w| *w as u128).sum();
    for k in 0..=order.len() {
        if k as u64 >= parts {
            return;
        }
        let level = rest / (parts - k as u64) as u128;
        if k == order.len() || weights[order[k]] as u128 <= level {
            for &i in &order[..k] {
                weights[i] = (weights[i] as u128).min(level).max(1) as u64;
            }
            return;
        }
        rest -= weights[order[k]] as u128;
    }
}

/// Raises each weight marked in `lifted` to at least one part in `parts` of
/// the total once raised, smallest first, to one level `F` where
/// `F = (what is not raised) / (parts - how many are raised)`, rounded up.
/// Nothing is raised when `parts` of them would be needed.
pub fn lift(weights: &mut [u64], lifted: &[bool], parts: u64) {
    let mut order: Vec<usize> = (0..weights.len()).filter(|i| lifted[*i]).collect();
    if order.is_empty() || order.len() as u64 >= parts {
        return;
    }
    order.sort_by(|a, b| weights[*a].cmp(&weights[*b]).then(a.cmp(b)));
    let total: u128 = weights.iter().map(|w| *w as u128).sum();
    // With none raised, the smallest needs at least an eighth of the total.
    if weights[order[0]] as u128 * parts as u128 >= total {
        return;
    }
    let mut rest = total;
    for c in 1..=order.len() {
        rest -= weights[order[c - 1]] as u128;
        let level = rest.div_ceil((parts - c as u64) as u128);
        if c == order.len() || weights[order[c]] as u128 >= level {
            let level = level.min(u64::MAX as u128) as u64;
            for &i in &order[..c] {
                weights[i] = weights[i].max(level);
            }
            return;
        }
    }
}

/// How many more coins behind `operator` would still earn in full: until
/// what others have behind it reaches `WEIGHT_CAP` times its own stake, or
/// its weight reaches the most a staked validator may have, whichever comes
/// first. Past that the validator earns no more, and what it does earn is
/// shared among more coins.
///
/// This decides nothing in the network: it is for telling people. It works
/// from what a client knows, by the rules of `close::next_validators`:
/// `operators` with what stands behind them now, the epoch's `members`
/// (one that weighs no more than `OUT_WEIGHT` is out of the vote) and the
/// weight of the launch `seats`, which make room as stake arrives. A
/// validator that is out of the vote is answered for as if it were back.
pub fn room(operator: &Operator, operators: &[Operator], members: &[Member], seats: &[u64]) -> u64 {
    let earns_in_full = uncut(operator, operators, members, seats);
    // Each coin more brings the validator closer to being cut, so the last
    // amount that is not cut can be searched for.
    most(operator.room(), earns_in_full)
}

/// What an operator can add to its own stake: first how much of it still
/// makes room for others, then how much still earns in full. Until its
/// weight reaches the most a staked validator may have, each coin of its own
/// makes room for `WEIGHT_CAP` more; near there it takes the place of one
/// instead, and past it it earns nothing. Reckoned as `room` is.
pub fn own_room(operator: &Operator, operators: &[Operator], members: &[Member], seats: &[u64]) -> (u64, u64) {
    let with = |more: u64| Operator { own: operator.own.saturating_add(more), ..operator.clone() };
    // More than any weight there can be.
    let all = operators.iter().map(|other| other.own as u128 + other.delegated as u128).sum::<u128>()
        + seats.iter().map(|seat| *seat as u128).sum::<u128>();
    let all = all.min(u64::MAX as u128) as u64;
    let fits = most(all, |more| uncut(&with(more), operators, members, seats)(0));
    let helps = most(fits, |more| {
        let grown = with(more);
        let room = grown.room();
        uncut(&grown, operators, members, seats)(room)
    });
    (helps, fits)
}

/// The largest amount up to `limit` that `holds`, which it does up to some
/// amount and not past it; zero when it never does.
fn most(limit: u64, holds: impl Fn(u64) -> bool) -> u64 {
    if holds(limit) {
        return limit;
    }
    let (mut fits, mut over) = (0, limit);
    while fits + 1 < over {
        let middle = fits + (over - fits) / 2;
        if holds(middle) { fits = middle } else { over = middle }
    }
    fits
}

/// Whether `operator`'s validator would keep all of its weight with so many
/// more coins behind it (see `room`).
fn uncut<'a>(operator: &'a Operator, operators: &'a [Operator], members: &'a [Member], seats: &'a [u64]) -> impl Fn(u64) -> bool + use<'a> {
    let of = |account: &AccountId| operators.iter().find(|other| other.account == *account);
    let own = delegation::weight(operator.own, operator.delegated);
    // The other staked validators: what each weighs before any cut, which
    // the seats make room for, and whether it is in the vote.
    let others: Vec<(u64, bool)> = members
        .iter()
        .filter(|member| member.seat.is_none() && member.account != Some(operator.account))
        .map(|member| {
            let listed = member.account.as_ref().and_then(of);
            let wanted = listed.map_or(member.stake, |other| delegation::weight(other.own, other.delegated));
            (wanted, member.stake > OUT_WEIGHT)
        })
        .collect();
    let seated: Vec<(u64, bool)> = members
        .iter()
        .filter_map(|member| Some((*seats.get(member.seat? as usize)?, member.stake > OUT_WEIGHT)))
        .collect();
    let seats_total: u128 = seats.iter().map(|seat| *seat as u128).sum();
    let seats_in_vote = seated.iter().any(|(_, votes)| *votes);
    let in_vote = 1 + others.iter().filter(|(_, votes)| *votes).count() as u64;
    let parts = if seats_in_vote { MOST_SHARE } else { MOST_SHARE.min(in_vote) };

    move |more: u64| {
        let wanted = own.saturating_add(more);
        let real = others.iter().fold(wanted as u128, |sum, (weight, _)| sum + *weight as u128);
        let left = seats_total.saturating_sub(real);
        let mut weights = vec![wanted];
        weights.extend(others.iter().map(|(weight, votes)| if *votes { *weight } else { OUT_WEIGHT }));
        weights.extend(seated.iter().map(|(share, votes)| {
            if *votes { ((left * *share as u128 / seats_total.max(1)) as u64).max(1) } else { OUT_WEIGHT }
        }));
        let mut staked = vec![true];
        staked.extend(others.iter().map(|(_, votes)| *votes));
        staked.resize(weights.len(), false);
        let mut seat = vec![false; 1 + others.len()];
        seat.extend(seated.iter().map(|(_, votes)| *votes));
        lift(&mut weights, &seat, MOST_SHARE);
        cap(&mut weights, &staked, parts);
        weights[0] >= wanted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orien_crypto::Hash32;

    const COIN: u64 = 1_000_000_000;

    fn id(byte: u8) -> AccountId {
        format!("{byte:02x}").repeat(32).parse().expect("an address")
    }

    fn operator(byte: u8, own: u64, delegated: u64) -> Operator {
        Operator {
            account: id(byte),
            address: String::new(),
            key: Hash32([0; 32]),
            own: own * COIN,
            delegated: delegated * COIN,
            backers: 1,
            commission: 200_000,
            raise: None,
        }
    }

    fn member(account: Option<u8>, seat: Option<u16>, stake: u64) -> Member {
        Member { root: Hash32([0; 32]), height: 10, stake, address: String::new(), account: account.map(id), seat }
    }

    /// The live network in epoch 937: four launch seats of 750,000 ORN, two
    /// validators with others behind them, one with none, and one that is
    /// out of the vote.
    fn live(hornets: u64) -> (Vec<Operator>, Vec<Member>, Vec<u64>) {
        let operators =
            vec![operator(1, 10_000, 118_718), operator(2, 20_000, hornets), operator(3, 90_000, 0), operator(4, 73_600, 0)];
        let mut members: Vec<Member> = (0..4).map(|n| member(None, Some(n), 590_000 * COIN)).collect();
        members.extend((1..=3).map(|n| member(Some(n), None, 100_000 * COIN)));
        members.push(member(Some(4), None, OUT_WEIGHT));
        (operators, members, vec![750_000 * COIN; 4])
    }

    #[test]
    fn room_ends_at_twenty_times_the_own_stake_or_at_an_eighth_of_the_vote() {
        let (operators, members, seats) = live(331_575);
        let room = |n: usize| room(&operators[n], &operators, &members, &seats) / COIN;
        // An eighth of the 2,926,400 ORN that vote is 365,800.
        assert_eq!(room(0), 81_282, "20 times its own stake comes first");
        assert_eq!(room(1), 14_225, "the eighth comes first: 20 times its own would leave 68,425");
        assert_eq!(room(2), 275_800);
        // Out of the vote now. Back in it, 3,000,000 ORN vote again.
        assert_eq!(room(3), 301_400);
    }

    #[test]
    fn own_stake_makes_room_until_it_takes_it() {
        // Full at 20 times its own 10,000. An eighth of the 2,926,400 ORN
        // that vote is 365,800: from 17,419 of its own, 20 times that is
        // past what is left of the eighth.
        let (mut operators, members, seats) = live(331_575);
        operators[0].delegated = 200_000 * COIN;
        let (helps, fits) = own_room(&operators[0], &operators, &members, &seats);
        assert_eq!(helps / COIN, 7_419);
        assert_eq!(fits / COIN, 155_800);
        let left = |more: u64| {
            let mut operators = operators.clone();
            operators[0].own += more;
            room(&operators[0], &operators, &members, &seats)
        };
        assert_eq!(left(0), 0);
        assert_eq!(left(1_000 * COIN) / COIN, 20_000);
        let most = left(helps);
        assert!(most / COIN >= 148_370, "{most}");
        for other in [helps - 10 * COIN, helps + 10 * COIN, 20_000 * COIN, 100_000 * COIN] {
            assert!(left(other) < most, "{other}");
        }
        assert_eq!(left(fits + COIN), 0);
        // One already held back by the eighth gains nothing from more.
        let (operators, members, seats) = live(331_575);
        assert_eq!(own_room(&operators[1], &operators, &members, &seats).0, 0);
        assert_eq!(own_room(&operators[1], &operators, &members, &seats).1 / COIN, 14_225);
    }

    #[test]
    fn a_validator_at_an_eighth_has_no_room() {
        for behind in [345_800, 350_000, 400_000, 500_000] {
            let (operators, members, seats) = live(behind);
            assert_eq!(room(&operators[1], &operators, &members, &seats), 0, "{behind}");
        }
    }

    #[test]
    fn room_agrees_with_the_weights_the_network_sets() {
        let (mut operators, mut members, seats) = live(331_575);
        let left = room(&operators[1], &operators, &members, &seats);
        for (more, cut) in [(left, false), (left + COIN, true)] {
            operators[1].delegated = 331_575 * COIN + more;
            let real: u64 = operators.iter().map(|o| delegation::weight(o.own, o.delegated)).sum();
            for member in members.iter_mut() {
                member.stake = match member.account {
                    Some(account) => operators.iter().find(|o| o.account == account).map(|o| o.own + o.delegated).unwrap(),
                    None => (3_000_000 * COIN - real) / 4,
                };
            }
            let gone: Vec<bool> = members.iter().map(|member| member.account == Some(id(4))).collect();
            let wanted = members[5].stake;
            weigh(&mut members, &Attendance::default(), &gone, true);
            assert_eq!(members[5].stake < wanted, cut, "{more}");
        }
    }

    fn share(weights: &[u64], i: usize) -> f64 {
        weights[i] as f64 / weights.iter().sum::<u64>() as f64
    }

    #[test]
    fn nothing_changes_while_nobody_is_over_an_eighth() {
        // Today's live network: four seats at about 22.6% each, outside
        // validators at about 7% and 2.5%.
        let mut weights = vec![678_000, 678_000, 678_000, 678_000, 210_000, 75_000];
        let before = weights.clone();
        cap(&mut weights, &[false, false, false, false, true, true], 8);
        assert_eq!(weights, before);
    }

    #[test]
    fn a_large_validator_is_cut_to_an_eighth_and_the_rest_rise_in_proportion() {
        let mut weights = vec![500, 500, 3_000, 100, 100];
        cap(&mut weights, &[false, false, true, true, true], 8);
        assert!(share(&weights, 2) <= 0.125);
        assert!(share(&weights, 2) > 0.12);
        assert_eq!(weights[0], 500);
        assert_eq!(weights[3], 100);
    }

    #[test]
    fn several_are_cut_together() {
        let mut weights = vec![1_000; 4];
        weights.extend([5_000, 4_000, 3_000, 10, 10]);
        let capped = [false, false, false, false, true, true, true, true, true];
        cap(&mut weights, &capped, 8);
        for i in 4..7 {
            assert!(share(&weights, i) <= 0.125, "{i}: {}", share(&weights, i));
        }
        assert_eq!(weights[4], weights[5]);
        assert_eq!(weights[5], weights[6]);
    }

    #[test]
    fn with_fewer_than_eight_everyone_ends_at_most_an_equal_share() {
        let mut weights = vec![9_000, 3_000, 2_000, 1_000];
        cap(&mut weights, &[true; 4], 4);
        for i in 0..4 {
            assert!(share(&weights, i) <= 0.25 + 1e-9, "{weights:?}");
        }
        assert!(weights.iter().all(|w| *w >= 1));
    }

    #[test]
    fn ten_equal_validators_are_left_alone() {
        let mut weights = vec![50_000; 10];
        cap(&mut weights, &[true; 10], 10);
        assert_eq!(weights, vec![50_000; 10]);
    }

    #[test]
    fn seats_never_sink_below_an_eighth_while_they_stay() {
        let mut weights = vec![10, 10, 10, 10, 1_000, 1_000, 1_000, 1_000, 1_000, 1_000];
        let seats = [true, true, true, true, false, false, false, false, false, false];
        lift(&mut weights, &seats, 8);
        for i in 0..4 {
            assert!(share(&weights, i) >= 0.125, "{weights:?}");
        }
        // Together they can stop any checkpoint, and cannot make one alone.
        let seats_share: f64 = (0..4).map(|i| share(&weights, i)).sum();
        assert!(seats_share > 1.0 / 3.0 && seats_share < 2.0 / 3.0, "{seats_share}");
    }

    #[test]
    fn seats_already_above_an_eighth_are_not_touched() {
        let mut weights = vec![678_000, 678_000, 678_000, 678_000, 210_000, 75_000];
        let before = weights.clone();
        lift(&mut weights, &[true, true, true, true, false, false], 8);
        assert_eq!(weights, before);
    }

    #[test]
    fn six_misses_take_a_validator_out_and_six_signatures_bring_it_back() {
        let mut record = Record::default();
        for epoch in 0..30 {
            record.note(epoch, true);
        }
        assert!(record.reliable());
        assert_eq!(record.steady_since, Some(23));
        for epoch in 30..35 {
            record.note(epoch, false);
            assert!(!record.out, "out after only {} misses", epoch - 29);
        }
        assert!(!record.reliable(), "five misses in 24 is not reliable");
        assert_eq!(record.steady_since, None);
        record.note(35, false);
        assert!(record.out);
        for epoch in 36..41 {
            record.note(epoch, true);
            assert!(record.out, "back after only {} signatures", epoch - 35);
        }
        record.note(41, true);
        assert!(!record.out);
    }

    #[test]
    fn a_new_validator_that_never_signs_is_out_after_six() {
        let mut record = Record::default();
        for epoch in 0..5 {
            record.note(epoch, false);
        }
        assert!(!record.out);
        record.note(5, false);
        assert!(record.out);
    }

    #[test]
    fn two_misses_in_twenty_four_keep_a_validator_reliable() {
        let mut record = Record::default();
        for epoch in 0..100u64 {
            record.note(epoch, epoch % 12 != 5);
        }
        assert!(record.reliable());
        assert_eq!(record.steady_since, Some(23));
        assert_eq!(record.steady_for(99), 77);
    }
}
