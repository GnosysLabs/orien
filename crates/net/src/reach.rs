//! What miners report about the validators they could not reach, carried in
//! the work shares they find.
//!
//! A miner asks every validator, every two minutes or so, what a wallet asks
//! first, over a connection of its own (see `few`), and so learns which of
//! them can be reached and which cannot. It writes up to three of those that
//! cannot into the top of each share's nonce. The work is done over
//! the nonce, so a report cannot be changed or attached to someone else's
//! share without redoing the work: a report counts for as much work as the
//! share it rides on, and no more.
//!
//! The reports are there to be read, not to punish. Up to release 1.13.2
//! validators tallied them at every close, and left out of the checkpoint,
//! unpaid, a staked validator that a quarter of the miners could not reach.
//! But a report says only that the two did not get through to each other,
//! not whose fault it was. In epoch 976 every miner that could be placed and
//! mostly failed one validator was with one Chinese provider, whose route to
//! that validator's host was dropping packets, while everyone else got
//! through; and about four in ten miners were in China, enough for a bad
//! route from there alone to cut a healthy validator. So from the release
//! after, they cost nobody anything. The Market still tallies them
//! (`Tally`), and the wallet shows a validator's operator how many miners
//! cannot reach it.
//!
//! The tally counts miners, not only work: a validator that lets in a few
//! connections and hangs up on the rest is reached by the miners that hold
//! a connection open and by nobody new. In epoch 785 one did that, out of
//! connections: about half the miners failed it, carrying 39% of the
//! reports, while a healthy validator is named by about 1%. Miners are
//! accounts, though, and accounts cost nothing, so a miner counts only once
//! its shares carry `MINER_REPORTS` reports this hour. Shares its own
//! account mined are left out of the count for a validator.
//!
//! The layout of a nonce that carries a report, from the top bit down:
//!
//! - 16 bits: `MARK`, which says it carries one;
//! - three 6-bit slots, each the place of a validator in the hour's list
//!   that the miner could not reach, or a place no list has, for none;
//! - 30 bits the miner counts through.
//!
//! A list holds at most 33 validators, so a slot from 40 up names nobody: 63
//! once stood for nobody alone. The order of the slots says nothing either.
//! A miner fills the slots it has spare with places nobody holds, and puts
//! them in an order, both at random (`search_prefix`). Every machine mining
//! for one account reports nearly the same thing, and 30 bits are all there
//! is to count through below a report: with one fixed top per report, the
//! machines of one account searched the same nonces and found the same
//! shares, and only one copy of each counted. One big miner's account found
//! no more shares in epoch 835 with twice the machines it had in 834. With
//! the spare slots there are thousands of tops for each report.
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
/// The first place no list of validators has: the genesis rules allow at
/// most 33 (`max_validators`). From here up to `NOBODY`, a slot names nobody.
const NO_PLACE: u64 = 40;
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

/// The places of `places` that a report holds: the first three that are
/// places in a list, in rising order, as `read` gives them back.
pub fn reported(places: &[u16]) -> Vec<u16> {
    let mut held: Vec<u16> = places.iter().copied().filter(|place| u64::from(*place) < NO_PLACE).take(SLOTS as usize).collect();
    held.sort_unstable();
    held.dedup();
    held
}

/// A top for one search's nonces that reads as `prefix(places)` does, but
/// with the spare slots holding places nobody has, and the slots in an
/// order, both picked by `random`. Two searches for one account, on two
/// machines or one after the other, so almost never go through the same
/// nonces: 13,824 tops say that every validator could be reached, 1,728
/// that one could not, and 144 that two could not.
pub fn search_prefix(places: &[u16], random: u64) -> u64 {
    let mut slots: Vec<u64> = reported(places).into_iter().map(u64::from).collect();
    let mut bits = random;
    let mut pick = |choices: u64| {
        let picked = bits % choices;
        bits /= choices;
        picked
    };
    while slots.len() < SLOTS as usize {
        slots.push(NO_PLACE + pick(NOBODY + 1 - NO_PLACE));
    }
    for i in (1..slots.len()).rev() {
        let j = pick(i as u64 + 1) as usize;
        slots.swap(i, j);
    }
    let mut prefix = MARK << 48;
    for (slot, place) in slots.into_iter().enumerate() {
        prefix |= place << (COUNT_BITS + SLOT_BITS * slot as u32);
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
        .filter(|place| *place < NO_PLACE)
        .map(|place| place as u16)
        .collect();
    Some(named)
}

/// Reports a miner's shares must carry this hour before it counts as one
/// of the miners: an account that found a share or two says little, and
/// accounts are free to make.
pub const MINER_REPORTS: u64 = 10;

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

/// The reports in the shares of one hour.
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

    /// What the miners other than `account` say of the validator at
    /// `place`: how many count as miners (`MINER_REPORTS`), and how many of
    /// those could not reach it in most of their reports.
    pub fn miners(&self, place: u16, account: &AccountId) -> (u64, u64) {
        let others = self.by_account.iter().filter(|(miner, _)| *miner != account);
        let miners = others.filter(|(_, count)| count.reports >= MINER_REPORTS);
        miners.fold((0, 0), |(all, cannot), (_, count)| {
            (all + 1, cannot + u64::from(count.against(place) * 2 > count.reports))
        })
    }

    /// Whether the validator at `place`, staked by `account`, is out of reach
    /// of the miners: at least a quarter of the other miners say they could
    /// not reach it, and the reports naming it are at least a quarter of all
    /// others made; or more than half of those reports name it. Only once
    /// the reports number at least `least`, and ride on at least a quarter
    /// of the shares others mined: a few miners alone, perhaps the only ones
    /// yet on a release that reports, do not decide. That is worth telling
    /// its operator. It costs the validator nothing.
    pub fn out_of_reach(&self, place: u16, account: &AccountId, least: u64) -> bool {
        let (shares, reports, against) = self.of(place, account);
        if reports < least.max(1) || reports * 4 < shares {
            return false;
        }
        if against * 2 > reports {
            return true;
        }
        let (miners, cannot) = self.miners(place, account);
        miners > 0 && cannot * 4 >= miners && against * 4 >= reports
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

    /// The numbers a run of searches would pick at random.
    fn randoms(count: usize) -> impl Iterator<Item = u64> {
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        (0..count).map(move |_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        })
    }

    #[test]
    fn a_search_reports_what_a_plain_prefix_reports() {
        for places in [vec![], vec![4], vec![5, 2], vec![7, 0, 3], vec![1, 2, 3, 4], vec![32, 6]] {
            for random in randoms(500) {
                let top = search_prefix(&places, random);
                assert_eq!(top & COUNT_MASK, 0, "the bits counted through stay free");
                for count in [0, 1, COUNT_MASK] {
                    assert_eq!(read(top | count), read(prefix(&places)), "{places:?}");
                }
            }
        }
        // Places nobody holds, in any slot, name nobody.
        assert_eq!(read(prefix(&[40, 62])), Some(BTreeSet::new()));
        assert_eq!(read(prefix(&[45, 3])), Some(BTreeSet::from([3])));
        assert_eq!(reported(&[6, 1, 6, 9, 2]), vec![1, 6]);
    }

    #[test]
    fn machines_on_one_account_search_apart() {
        // A thousand machines, or restarts, on one account that reach every
        // validator: before, all of them counted through one top.
        let tops: BTreeSet<u64> = randoms(1_000).map(|random| search_prefix(&[], random)).collect();
        assert!(tops.len() > 900, "only {} tops", tops.len());
        let one_missed: BTreeSet<u64> = randoms(1_000).map(|random| search_prefix(&[3], random)).collect();
        assert!(one_missed.len() > 600, "only {} tops", one_missed.len());
        // Three missed leave no slot spare, only their order.
        let three: BTreeSet<u64> = randoms(1_000).map(|random| search_prefix(&[3, 1, 2], random)).collect();
        assert_eq!(three.len(), 6);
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
    }

    #[test]
    fn most_miners_failing_it_put_it_out_of_reach_though_their_work_is_less() {
        // As validator 6 in epoch 785: it hangs up on newcomers, so the two
        // big miners holding a connection reach it and the many small ones
        // do not. 6 of 8 miners fail it, with 40% of the work.
        let owner = Hash32([9; 32]);
        let mut tally = Tally::default();
        for big in 0..2u8 {
            for count in 0..300 {
                tally.add(&Hash32([100 + big; 32]), prefix(&[]) | count);
            }
        }
        for small in 0..6u8 {
            for count in 0..67 {
                tally.add(&Hash32([small; 32]), prefix(&[6]) | count);
            }
        }
        let (_, reports, against) = tally.of(6, &owner);
        assert!(against * 2 < reports, "the work alone would not say so");
        assert_eq!(tally.miners(6, &owner), (8, 6));
        assert!(tally.out_of_reach(6, &owner, 500));
        assert!(!tally.out_of_reach(5, &owner, 500), "nobody named 5");
    }

    #[test]
    fn half_the_miners_failing_it_put_it_out_of_reach() {
        // Epoch 785 as it was: 37 of the 76 miners that reported enough
        // could not reach validator 5, with 39% of the reports; a few
        // miners with a bad line named healthy validators too, about 1%.
        let owner = Hash32([250; 32]);
        let mut tally = Tally::default();
        for miner in 0..39u8 {
            for count in 0..390 {
                let says = if miner == 0 && count < 150 { prefix(&[7]) } else { prefix(&[]) };
                tally.add(&Hash32([miner; 32]), says | count);
            }
        }
        for miner in 39..76u8 {
            for count in 0..260 {
                tally.add(&Hash32([miner; 32]), prefix(&[5]) | count);
            }
        }
        let (_, reports, against) = tally.of(5, &owner);
        assert_eq!((reports, against * 100 / reports), (24_830, 38));
        assert_eq!(tally.miners(5, &owner), (76, 37));
        assert!(tally.out_of_reach(5, &owner, 500));
        assert!(!tally.out_of_reach(7, &owner, 500), "one miner's bad line says little");
    }

    #[test]
    fn fake_accounts_put_nobody_out_of_reach() {
        let owner = Hash32([250; 32]);
        let honest = |tally: &mut Tally| {
            for miner in 0..5u8 {
                for count in 0..200 {
                    tally.add(&Hash32([100 + miner; 32]), prefix(&[]) | count);
                }
            }
        };
        // Fifty accounts that found a share or two each don't count as miners.
        let mut tally = Tally::default();
        honest(&mut tally);
        for fake in 0..50u8 {
            for count in 0..(MINER_REPORTS - 1) {
                tally.add(&Hash32([fake; 32]), prefix(&[2]) | count);
            }
        }
        assert_eq!(tally.miners(2, &owner), (5, 0));
        assert!(!tally.out_of_reach(2, &owner, 500));
        // Twenty that each did just enough outnumber the honest miners, but
        // their reports are under a quarter of all.
        let mut tally = Tally::default();
        honest(&mut tally);
        for fake in 0..20u8 {
            for count in 0..MINER_REPORTS {
                tally.add(&Hash32([fake; 32]), prefix(&[2]) | count);
            }
        }
        assert_eq!(tally.miners(2, &owner), (25, 20));
        assert!(!tally.out_of_reach(2, &owner, 500));
        // With a quarter of the work behind them, they are believed.
        for fake in 0..20u8 {
            for count in MINER_REPORTS..(MINER_REPORTS + 30) {
                tally.add(&Hash32([fake; 32]), prefix(&[2]) | count);
            }
        }
        let (_, reports, against) = tally.of(2, &owner);
        assert!(against * 4 >= reports && against * 2 < reports);
        assert!(tally.out_of_reach(2, &owner, 500));
    }
}
