//! What miners report about the validators they could not reach, carried in
//! the work shares they find.
//!
//! A miner hands every share to every validator, and so learns which of
//! them take its shares and which do not. It writes up to three of those
//! that did not into the top of each share's nonce. The work is done over
//! the nonce, so a report cannot be changed or attached to someone else's
//! share without redoing the work: a report counts for as much work as the
//! share it rides on, and no more.
//!
//! Every validator holds nearly every share of the hour, so every validator
//! tallies nearly the same reports. A staked validator that more than half
//! of the reports name, once there are enough of them, is out of reach of
//! the miners, and so of wallets too: whatever it answers the other
//! validators, its statement is left out of the hour's checkpoint (see
//! "No work, no pay" in docs/delegation.md). Shares its own account mined
//! are left out of the count for it.
//!
//! The layout of a nonce that carries a report, from the top bit down:
//!
//! - 16 bits: `MARK`, which says it carries one;
//! - three 6-bit slots, each the place of a validator in the hour's list
//!   that the miner could not reach, or 63 for none;
//! - 30 bits the miner counts through.
//!
//! A nonce without the mark says nothing, as every nonce from a miner older
//! than this said nothing.

use orien_ledger::AccountId;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The top 16 bits of a nonce that carries a report.
const MARK: u64 = 0x5EAC;
const SLOTS: u32 = 3;
const SLOT_BITS: u32 = 6;
/// A slot that names nobody.
const NOBODY: u64 = (1 << SLOT_BITS) - 1;
/// The bits below the report that the miner counts through.
pub const COUNT_BITS: u32 = 30;
pub const COUNT_MASK: u64 = (1 << COUNT_BITS) - 1;

/// The fixed top of every nonce reporting that the validators at `places`
/// in the hour's list could not be reached: the first three, as it can hold
/// no more. An empty `places` reports that every validator could be.
pub fn prefix(places: &[u16]) -> u64 {
    let mut named = places.iter().map(|place| u64::from(*place)).filter(|place| *place < NOBODY);
    let mut prefix = MARK << 48;
    for slot in 0..SLOTS {
        let place = named.next().unwrap_or(NOBODY);
        prefix |= place << (COUNT_BITS + SLOT_BITS * slot);
    }
    prefix
}

/// `nonce`, made to carry no report.
pub fn plain(nonce: u64) -> u64 {
    if nonce >> 48 == MARK { nonce ^ (1 << 63) } else { nonce }
}

/// The places a nonce reports could not be reached, or None when it
/// carries no report.
pub fn read(nonce: u64) -> Option<BTreeSet<u16>> {
    if nonce >> 48 != MARK {
        return None;
    }
    let named = (0..SLOTS)
        .map(|slot| (nonce >> (COUNT_BITS + SLOT_BITS * slot)) & NOBODY)
        .filter(|place| *place != NOBODY)
        .map(|place| place as u16)
        .collect();
    Some(named)
}

/// The reports in one hour's shares.
#[derive(Default)]
struct Count {
    /// Every share, with a report or without.
    shares: u64,
    /// Shares that carry a report.
    reports: u64,
    /// Of those, how many name each place.
    against: BTreeMap<u16, u64>,
}

impl Count {
    fn add(&mut self, named: Option<&BTreeSet<u16>>) {
        self.shares += 1;
        let Some(named) = named else { return };
        self.reports += 1;
        for place in named {
            *self.against.entry(*place).or_default() += 1;
        }
    }

    fn against(&self, place: u16) -> u64 {
        self.against.get(&place).copied().unwrap_or(0)
    }
}

/// The reports in the shares a validator holds for the hour under way.
#[derive(Default)]
pub struct Tally {
    all: Count,
    /// The same, for each account that mined: what its own shares say is
    /// left out when judging its own validator.
    by_account: HashMap<AccountId, Count>,
}

impl Tally {
    pub fn add(&mut self, account: &AccountId, nonce: u64) {
        let named = read(nonce);
        self.all.add(named.as_ref());
        self.by_account.entry(*account).or_default().add(named.as_ref());
    }

    pub fn clear(&mut self) {
        *self = Tally::default();
    }

    /// What the shares others mined say of the validator at `place`, staked
    /// by `account`: how many shares there are, how many carry a report, and
    /// how many of those could not reach it.
    pub fn of(&self, place: u16, account: &AccountId) -> (u64, u64, u64) {
        let empty = Count::default();
        let own = self.by_account.get(account).unwrap_or(&empty);
        (
            self.all.shares - own.shares,
            self.all.reports - own.reports,
            self.all.against(place) - own.against(place),
        )
    }

    /// Whether the validator at `place`, staked by `account`, is out of reach
    /// of the miners: named by more than half of the reports others made.
    /// Only once those reports number at least `least`, and ride on at least
    /// a quarter of the shares others mined: a few miners alone, perhaps the
    /// only ones yet on a release that reports, do not decide.
    pub fn out_of_reach(&self, place: u16, account: &AccountId, least: u64) -> bool {
        let (shares, reports, against) = self.of(place, account);
        reports >= least.max(1) && reports * 4 >= shares && against * 2 > reports
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orien_crypto::Hash32;

    #[test]
    fn a_report_reads_back_and_survives_the_count_below_it() {
        let top = prefix(&[5, 2]);
        for count in [0, 1, 12_345, COUNT_MASK] {
            assert_eq!(read(top | count), Some(BTreeSet::from([2, 5])));
        }
        assert_eq!(read(prefix(&[])), Some(BTreeSet::new()), "everyone reached");
        // Only three fit; a place past what a slot holds is left out.
        assert_eq!(read(prefix(&[1, 2, 3, 4])), Some(BTreeSet::from([1, 2, 3])));
        assert_eq!(read(prefix(&[63, 7])), Some(BTreeSet::from([7])));
        // An ordinary nonce says nothing, and is made to say nothing.
        assert_eq!(read(12_345), None);
        assert_eq!(read(plain(top)), None);
        assert_eq!(plain(12_345), 12_345);
    }

    #[test]
    fn most_of_the_reports_others_made_decide() {
        let (miner, other, owner) = (Hash32([1; 32]), Hash32([2; 32]), Hash32([9; 32]));
        let mut tally = Tally::default();
        // Ten reports reach validator 4; eleven from another miner do not.
        for count in 0..10 {
            tally.add(&miner, prefix(&[]) | count);
        }
        for count in 0..11 {
            tally.add(&other, prefix(&[4]) | count);
        }
        assert!(tally.out_of_reach(4, &owner, 20));
        assert!(!tally.out_of_reach(3, &owner, 20), "nobody named 3");
        assert!(!tally.out_of_reach(4, &owner, 22), "too few reports yet");
        assert_eq!(tally.of(4, &owner), (21, 21, 11));
        // Its owner mining and saying it is reachable changes nothing...
        for count in 0..100 {
            tally.add(&owner, prefix(&[]) | count);
        }
        assert!(tally.out_of_reach(4, &owner, 20));
        // ...but judged as someone else's, those reports count.
        assert!(!tally.out_of_reach(4, &miner, 20));
        // Reports on too small a part of the hour's shares decide nothing.
        for count in 0..1_000 {
            tally.add(&miner, plain(count));
        }
        assert!(!tally.out_of_reach(4, &owner, 20));
        tally.clear();
        assert_eq!(tally.of(4, &owner), (0, 0, 0));
    }
}
