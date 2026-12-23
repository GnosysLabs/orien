//! Staking behind a validator someone else runs.
//!
//! An account locks coins behind a validator, named by the account of the
//! person who runs it. Those coins add to the validator's weight in the
//! vote, and earn a share of what the validator earns: the epoch's fees,
//! and a share of the coins the epoch released. The person running the
//! validator keeps a commission on what the coins of others earn.
//!
//! Three kinds of order do it: `Delegate` locks coins behind a validator,
//! `Undelegate` starts their release, and `Commission` sets the share its
//! operator keeps. A network takes them from an epoch it names; before that
//! epoch nothing here is ever used, and the network is exactly what it was.
//!
//! What an account has behind other validators is kept beside the account,
//! not inside it: an account, its proof and a checkpoint read exactly as
//! they did before, so a wallet that is never updated still follows its
//! coins. The records are part of the state root once there are any.

use crate::types::AccountId;
use borsh::{BorshDeserialize, BorshSerialize};
use orien_crypto::Hash32;

/// The most an operator may keep of what coins behind its validator earn,
/// in millionths: a half. An operator that has never set a commission
/// takes this much, so the first one it sets is always a cut.
pub const MAX_COMMISSION: u32 = 500_000;

/// How many epochs pass between an operator's order to raise its
/// commission and the first epoch that pays at the new rate: a week of
/// hours, so that those behind it see the raise coming and can leave first.
pub const RAISE_EPOCHS: u64 = 168;

/// How many validators one account may have coins behind at a time.
pub const MAX_BACKED: usize = 8;

/// How many amounts one account may have on their way back at a time, the
/// releases of each validator and each epoch counted apart. It bounds what
/// the state keeps for one account.
pub const MAX_WAITING: usize = 64;

/// Coins behind a validator count towards its weight up to this many times
/// its operator's own stake, so nobody gathers a large vote while risking
/// little of their own. Coins beyond that count for nothing and thin out
/// what everyone behind that validator earns.
pub const WEIGHT_CAP: u64 = 20;

/// The share of each epoch's released coins that goes to stake rather than
/// to work, in hundredths: 7%. Nothing, in an epoch with no staked
/// validator to pay. From the network's `stakers_25_from` epoch on it is
/// `RAISED_STAKERS_SHARE` instead.
pub const STAKERS_SHARE: u64 = 7;

/// The stakers' share of each epoch's released coins, in hundredths, from
/// the network's `stakers_25_from` epoch on: 25%. The other 75% goes to work.
pub const RAISED_STAKERS_SHARE: u64 = 25;

/// The least a validator caught cheating costs its operator and those
/// behind it, in millionths of what they have at stake: a tenth.
pub const LEAST_PENALTY: u64 = 100_000;

/// The weight a validator votes with: its operator's own stake, and the
/// coins others have behind it up to `WEIGHT_CAP` times that.
pub fn weight(own: u64, behind: u64) -> u64 {
    own.saturating_add(behind.min(own.saturating_mul(WEIGHT_CAP)))
}

/// The share taken from everything staked behind a validator caught
/// cheating, in millionths, when validators holding `caught` of the epoch's
/// `total` weight were caught at the same checkpoint.
///
/// Three times their share of the vote, never less than a tenth and never
/// more than everything. One validator signing twice is nearly always a
/// mistake, and alone it can harm nobody. A third of the vote signing twice
/// is what it takes to make two conflicting payments final, so it costs
/// everything. Votes count only within their own epoch, so validators that
/// sign twice together are caught by the same checkpoint: the window is
/// the epoch.
pub fn penalty(caught: u64, total: u64) -> u64 {
    if total == 0 {
        return 1_000_000;
    }
    let scaled = caught as u128 * 3 * 1_000_000 / total as u128;
    scaled.clamp(LEAST_PENALTY as u128, 1_000_000) as u64
}

/// The part of `amount` a penalty of `rate` millionths takes.
pub fn taken(amount: u64, rate: u64) -> u64 {
    (amount as u128 * rate.min(1_000_000) as u128 / 1_000_000) as u64
}

/// What one account has to do with delegation: the coins it has behind
/// other validators, and the terms on which others stake behind its own.
///
/// Each list has one written form (see `is_canonical`), so a record's place
/// in the state root depends only on what it holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Delegations {
    /// Coins locked behind validators, each named by its operator's
    /// account, in account order. Not spendable.
    pub behind: Vec<(AccountId, u64)>,
    /// Coins an undelegate order released during the current epoch, by
    /// operator. The checkpoint that closes it dates their release.
    pub leaving: Vec<(AccountId, u64)>,
    /// Coins on their way back: each amount becomes spendable at the
    /// checkpoint that closes the epoch named first. Each remembers the
    /// validator it was behind, and is as exposed to that validator's
    /// cheating as the coins still behind it. In order.
    pub releases: Vec<(u64, AccountId, u64)>,
    /// The commission this account's validator takes, in millionths, once
    /// its operator has set one.
    pub commission: Option<u32>,
    /// A raise on its way: the first epoch that pays at the new rate, and
    /// the rate.
    pub raise: Option<(u64, u32)>,
}

impl Delegations {
    /// True for a record that says nothing, which the state does not keep.
    pub fn is_empty(&self) -> bool {
        self.behind.is_empty()
            && self.leaving.is_empty()
            && self.releases.is_empty()
            && self.commission.is_none()
            && self.raise.is_none()
    }

    /// Whether the lists are in their one written form: in rising order,
    /// no validator or release named twice, no amount of zero.
    pub fn is_canonical(&self) -> bool {
        let by_operator = |list: &[(AccountId, u64)]| {
            list.windows(2).all(|pair| pair[0].0 < pair[1].0) && list.iter().all(|(_, amount)| *amount > 0)
        };
        by_operator(&self.behind)
            && by_operator(&self.leaving)
            && self.releases.windows(2).all(|pair| (pair[0].0, pair[0].1) < (pair[1].0, pair[1].1))
            && self.releases.iter().all(|(_, _, amount)| *amount > 0)
    }

    /// The coins this account has behind `operator`'s validator.
    pub fn behind(&self, operator: &AccountId) -> u64 {
        amount_for(&self.behind, operator)
    }

    /// Every coin the record holds: behind validators, or on their way back.
    pub fn holdings(&self) -> u128 {
        let sum = |list: &[(AccountId, u64)]| list.iter().map(|(_, amount)| *amount as u128).sum::<u128>();
        sum(&self.behind) + sum(&self.leaving) + self.releases.iter().map(|(_, _, amount)| *amount as u128).sum::<u128>()
    }

    /// How many amounts are on their way back.
    pub fn waiting(&self) -> usize {
        self.leaving.len() + self.releases.len()
    }

    /// The commission in force: what the operator set, or the most allowed
    /// if it never set one.
    pub fn rate(&self) -> u32 {
        self.commission.unwrap_or(MAX_COMMISSION).min(MAX_COMMISSION)
    }

    pub(crate) fn delegate(&mut self, operator: &AccountId, amount: u64) {
        add(&mut self.behind, operator, amount);
    }

    /// Moves up to `amount` of the coins behind `operator` to those leaving
    /// it. Returns how many moved.
    pub(crate) fn undelegate(&mut self, operator: &AccountId, amount: u64) -> u64 {
        let moved = take(&mut self.behind, operator, amount);
        add(&mut self.leaving, operator, moved);
        moved
    }

    /// Sets the commission as an order made in `epoch` asks. A cut, or the
    /// same rate again, holds at once and drops any raise on its way. A
    /// raise waits `RAISE_EPOCHS`, counted afresh from this order.
    pub(crate) fn set_commission(&mut self, rate: u32, epoch: u64) {
        let rate = rate.min(MAX_COMMISSION);
        if rate <= self.rate() {
            self.commission = Some(rate);
            self.raise = None;
        } else {
            self.raise = Some((epoch.saturating_add(RAISE_EPOCHS), rate));
        }
    }

    /// At the checkpoint closing `epoch`: a raise whose wait is over is the
    /// rate from the next epoch on.
    pub(crate) fn settle_commission(&mut self, epoch: u64) {
        if let Some((from, rate)) = self.raise
            && from <= epoch.saturating_add(1)
        {
            self.commission = Some(rate);
            self.raise = None;
        }
    }

    /// At the checkpoint closing `epoch`: releases whose wait is over leave
    /// the record, and coins undelegated during the epoch start a wait of
    /// `wait` epochs. Returns what became spendable, by the validator it
    /// was behind.
    pub(crate) fn settle(&mut self, epoch: u64, wait: u64) -> Vec<(AccountId, u64)> {
        let mut back = Vec::new();
        self.releases.retain(|(until, operator, amount)| {
            let due = *until <= epoch;
            if due {
                add(&mut back, operator, *amount);
            }
            !due
        });
        let until = epoch.saturating_add(wait);
        for (operator, amount) in std::mem::take(&mut self.leaving) {
            match self.releases.binary_search_by(|(at, of, _)| (*at, *of).cmp(&(until, operator))) {
                Ok(place) => self.releases[place].2 = self.releases[place].2.saturating_add(amount),
                Err(place) => self.releases.insert(place, (until, operator, amount)),
            }
        }
        back
    }

    /// `operator`'s validator was caught cheating: `rate` millionths of
    /// every coin this account has behind it, or on its way back from it,
    /// are taken, and what is left behind it starts its way back. Returns
    /// how much was taken.
    pub(crate) fn penalise(&mut self, operator: &AccountId, rate: u64) -> u64 {
        let mut burned = 0u64;
        let behind = take(&mut self.behind, operator, u64::MAX);
        let leaving = take(&mut self.leaving, operator, u64::MAX);
        for amount in [behind, leaving] {
            let lost = taken(amount, rate);
            burned += lost;
            add(&mut self.leaving, operator, amount - lost);
        }
        for (_, of, amount) in self.releases.iter_mut() {
            if of == operator {
                let lost = taken(*amount, rate);
                burned += lost;
                *amount -= lost;
            }
        }
        self.releases.retain(|(_, _, amount)| *amount > 0);
        burned
    }
}

fn amount_for(list: &[(AccountId, u64)], operator: &AccountId) -> u64 {
    list.binary_search_by(|(of, _)| of.cmp(operator)).map_or(0, |place| list[place].1)
}

/// Adds `amount` to `operator`'s entry, keeping the list in order.
fn add(list: &mut Vec<(AccountId, u64)>, operator: &AccountId, amount: u64) {
    if amount == 0 {
        return;
    }
    match list.binary_search_by(|(of, _)| of.cmp(operator)) {
        Ok(place) => list[place].1 = list[place].1.saturating_add(amount),
        Err(place) => list.insert(place, (*operator, amount)),
    }
}

/// Takes up to `amount` from `operator`'s entry. Returns how much it took.
fn take(list: &mut Vec<(AccountId, u64)>, operator: &AccountId, amount: u64) -> u64 {
    let Ok(place) = list.binary_search_by(|(of, _)| of.cmp(operator)) else { return 0 };
    let moved = amount.min(list[place].1);
    list[place].1 -= moved;
    if list[place].1 == 0 {
        list.remove(place);
    }
    moved
}

/// A validator as someone choosing one to stake behind sees it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Operator {
    /// The account of the person who runs it: what a `Delegate` order names.
    pub account: AccountId,
    /// Where its validator is reached.
    pub address: String,
    /// The root of its validator's signing key.
    pub key: Hash32,
    /// Its own stake.
    pub own: u64,
    /// Everything others have behind it, whether or not all of it counts.
    pub delegated: u64,
    /// How many accounts that is from.
    pub backers: u32,
    /// The share it keeps of what the coins of others earn, in millionths.
    pub commission: u32,
    /// A raise it has ordered: the first epoch that pays at the new rate,
    /// and the rate.
    pub raise: Option<(u64, u32)>,
}

impl Operator {
    /// Its weight in the vote, if it is chosen: nothing while its own stake
    /// is under `min_stake`.
    pub fn weight(&self, min_stake: u64) -> u64 {
        if self.own >= min_stake.max(1) { weight(self.own, self.delegated) } else { 0 }
    }

    /// How many more coins behind it would still count towards its weight.
    /// They may not all earn in full: see `attendance::room`.
    pub fn room(&self) -> u64 {
        self.own.saturating_mul(WEIGHT_CAP).saturating_sub(self.delegated)
    }
}

/// One validator's part in an epoch's payout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Earner {
    /// The account of the person who runs it.
    pub operator: AccountId,
    /// Its weight in the epoch's vote.
    pub weight: u64,
    /// How much of that weight the coins of others brought.
    pub delegated: u64,
    /// The operator's commission on what those coins earn, in millionths.
    pub commission: u32,
    /// Who had coins behind it when the epoch began, and how many.
    pub backers: Vec<(AccountId, u64)>,
}

/// One payment out of an epoch's pot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Earned {
    pub account: AccountId,
    pub amount: u64,
    /// For coins earned behind someone else's validator, its operator.
    pub behind: Option<AccountId>,
}

/// Shares a pot among an epoch's staked validators and those behind them.
///
/// Each validator's share is in proportion to its weight. Of that share,
/// the part its delegated weight earned pays the operator's commission, and
/// the rest of that part goes to those behind it in proportion to their
/// coins. The part its own stake earned is the operator's. Every division
/// rounds down, so the payments never add up to more than the pot; what is
/// left over stays in it.
pub fn split(pot: u128, earners: &[Earner]) -> Vec<Earned> {
    let total: u128 = earners.iter().map(|earner| earner.weight as u128).sum();
    let mut paid = Vec::new();
    if pot == 0 || total == 0 {
        return paid;
    }
    for earner in earners {
        let share = pot * earner.weight as u128 / total;
        let behind: u128 = earner.backers.iter().map(|(_, amount)| *amount as u128).sum();
        // With nobody behind it, all of its weight is its own.
        let delegated = if behind == 0 { 0 } else { earner.delegated.min(earner.weight) as u128 };
        let theirs = if earner.weight == 0 { 0 } else { share * delegated / earner.weight as u128 };
        let commission = theirs * earner.commission.min(MAX_COMMISSION) as u128 / 1_000_000;
        let operator = share - theirs + commission;
        if operator > 0 {
            paid.push(Earned { account: earner.operator, amount: operator as u64, behind: None });
        }
        for (backer, amount) in &earner.backers {
            let earned = (theirs - commission) * *amount as u128 / behind;
            if earned > 0 {
                paid.push(Earned { account: *backer, amount: earned as u64, behind: Some(earner.operator) });
            }
        }
    }
    paid
}

#[cfg(test)]
mod tests {
    use super::*;
    use orien_crypto::Hash32;

    fn id(n: u8) -> AccountId {
        Hash32([n; 32])
    }

    #[test]
    fn weight_counts_delegated_coins_up_to_the_cap() {
        assert_eq!(weight(10_000, 0), 10_000);
        assert_eq!(weight(10_000, 90_000), 100_000);
        assert_eq!(weight(10_000, 200_000), 210_000);
        assert_eq!(weight(10_000, 200_001), 210_000);
        assert_eq!(weight(0, 1_000_000), 0, "coins behind an operator with nothing at stake count for nothing");
        assert_eq!(weight(u64::MAX, u64::MAX), u64::MAX);
    }

    #[test]
    fn the_penalty_grows_with_the_share_of_the_vote_caught() {
        // One small validator: a tenth.
        assert_eq!(penalty(10_000, 3_000_000), 100_000);
        // Exactly where three times the share passes a tenth.
        assert_eq!(penalty(1, 30), 100_000);
        assert_eq!(penalty(10, 100), 300_000);
        assert_eq!(penalty(20, 100), 600_000);
        // A third of the vote or more: everything.
        assert_eq!(penalty(1, 3), 1_000_000);
        assert_eq!(penalty(1_000_000, 3_000_000), 1_000_000);
        assert_eq!(penalty(999_999, 3_000_000), 999_999);
        assert_eq!(penalty(100, 100), 1_000_000);
        assert_eq!(penalty(u64::MAX, u64::MAX), 1_000_000);
        // It never falls as more are caught.
        let mut last = 0;
        for caught in 0..=300 {
            let now = penalty(caught, 300);
            assert!(now >= last && (LEAST_PENALTY..=1_000_000).contains(&now));
            last = now;
        }
        assert_eq!(taken(1_000, 100_000), 100);
        assert_eq!(taken(9, 100_000), 0, "rounds down");
        assert_eq!(taken(u64::MAX, 1_000_000), u64::MAX);
    }

    #[test]
    fn the_example_in_the_design_splits_as_written() {
        // 10,000 own and 90,000 delegated at 10% commission earn 10 coins:
        // 0.9 commission and 8.1 to those behind it, and 1 for its own stake.
        let coin = 1_000_000_000u64;
        let earner = Earner {
            operator: id(1),
            weight: 100_000,
            delegated: 90_000,
            commission: 100_000,
            backers: vec![(id(2), 60_000), (id(3), 30_000)],
        };
        let paid = split(10 * coin as u128, &[earner]);
        assert_eq!(
            paid,
            [
                Earned { account: id(1), amount: 1_900_000_000, behind: None },
                Earned { account: id(2), amount: 5_400_000_000, behind: Some(id(1)) },
                Earned { account: id(3), amount: 2_700_000_000, behind: Some(id(1)) },
            ]
        );
    }

    #[test]
    fn a_split_never_pays_more_than_the_pot() {
        // Awkward numbers on purpose: nothing divides evenly.
        let earners = [
            Earner { operator: id(1), weight: 7, delegated: 4, commission: 333_333, backers: vec![(id(2), 3), (id(3), 5)] },
            Earner { operator: id(4), weight: 11, delegated: 0, commission: 0, backers: Vec::new() },
            Earner { operator: id(5), weight: 13, delegated: 13, commission: 500_000, backers: vec![(id(2), 1)] },
            // Over the cap: 100 behind it count for 2.
            Earner { operator: id(6), weight: 3, delegated: 2, commission: 0, backers: vec![(id(7), 100)] },
        ];
        for pot in [0u128, 1, 2, 33, 34, 35, 1_000, 999_999_999_999, u64::MAX as u128] {
            let paid = split(pot, &earners);
            let total: u128 = paid.iter().map(|earned| earned.amount as u128).sum();
            assert!(total <= pot, "{total} paid from a pot of {pot}");
            // And nearly all of it: each division loses less than one unit.
            assert!(pot - total < 12, "{} left of {pot}", pot - total);
            assert!(paid.iter().all(|earned| earned.amount > 0));
        }
        assert!(split(1_000, &[]).is_empty());
    }

    #[test]
    fn a_validator_with_delegated_weight_but_nobody_behind_it_keeps_its_share() {
        let earner = Earner { operator: id(1), weight: 100, delegated: 60, commission: 0, backers: Vec::new() };
        assert_eq!(split(50, &[earner]), [Earned { account: id(1), amount: 50, behind: None }]);
    }

    #[test]
    fn commission_cuts_hold_at_once_and_raises_wait() {
        let mut record = Delegations::default();
        assert_eq!(record.rate(), MAX_COMMISSION, "unset counts as the most allowed");
        record.set_commission(100_000, 5);
        assert_eq!((record.rate(), record.raise), (100_000, None));
        // A raise waits a week of epochs.
        record.set_commission(200_000, 10);
        assert_eq!((record.rate(), record.raise), (100_000, Some((10 + RAISE_EPOCHS, 200_000))));
        record.settle_commission(10 + RAISE_EPOCHS - 2);
        assert_eq!(record.rate(), 100_000);
        // The checkpoint before the epoch named makes it the rate.
        record.settle_commission(10 + RAISE_EPOCHS - 1);
        assert_eq!((record.rate(), record.raise), (200_000, None));
        // A second raise starts its own wait; a cut drops it.
        record.set_commission(300_000, 300);
        record.set_commission(400_000, 301);
        assert_eq!(record.raise, Some((301 + RAISE_EPOCHS, 400_000)));
        record.set_commission(150_000, 302);
        assert_eq!((record.rate(), record.raise), (150_000, None));
        // Nothing above the most allowed.
        record.set_commission(900_000, 303);
        assert_eq!(record.raise, Some((303 + RAISE_EPOCHS, MAX_COMMISSION)));
    }

    #[test]
    fn a_record_keeps_its_one_written_form() {
        let mut record = Delegations::default();
        for operator in [9, 3, 7, 3] {
            record.delegate(&id(operator), 100);
        }
        assert_eq!(record.behind, [(id(3), 200), (id(7), 100), (id(9), 100)]);
        assert_eq!(record.undelegate(&id(3), 500), 200, "no more than is there");
        assert_eq!(record.undelegate(&id(4), 500), 0);
        record.undelegate(&id(9), 40);
        assert_eq!(record.behind, [(id(7), 100), (id(9), 60)]);
        assert_eq!(record.leaving, [(id(3), 200), (id(9), 40)]);
        assert!(record.settle(5, 10).is_empty());
        assert_eq!(record.releases, [(15, id(3), 200), (15, id(9), 40)]);
        record.undelegate(&id(9), 10);
        record.undelegate(&id(7), 100);
        record.settle(6, 10);
        assert_eq!(record.releases, [(15, id(3), 200), (15, id(9), 40), (16, id(7), 100), (16, id(9), 10)]);
        assert!(record.is_canonical());
        assert_eq!(record.holdings(), 400);
        assert_eq!(record.settle(15, 10), [(id(3), 200), (id(9), 40)]);
        assert_eq!(record.settle(16, 10), [(id(7), 100), (id(9), 10)]);
        assert_eq!(record.behind, [(id(9), 50)]);
        assert!(!record.is_empty());
        record.undelegate(&id(9), 50);
        record.settle(17, 1);
        record.settle(18, 1);
        assert!(record.is_empty());
    }

    #[test]
    fn a_penalty_takes_the_same_share_of_coins_behind_and_on_their_way_back() {
        let mut record = Delegations::default();
        record.delegate(&id(1), 1_000);
        record.delegate(&id(2), 1_000);
        record.undelegate(&id(1), 300);
        record.settle(4, 10);
        record.undelegate(&id(1), 200);
        // 500 behind validator 1, 200 leaving it this epoch, 300 waiting.
        assert_eq!(record.penalise(&id(1), 100_000), 50 + 20 + 30);
        assert_eq!(record.behind, [(id(2), 1_000)], "other validators' coins are untouched");
        assert_eq!(record.leaving, [(id(1), 450 + 180)], "what is left starts its way back");
        assert_eq!(record.releases, [(14, id(1), 270)]);
        assert_eq!(record.holdings(), 2_000 - 100);
        // Everything, when a third of the vote cheated together.
        assert_eq!(record.penalise(&id(1), 1_000_000), 630 + 270);
        assert_eq!((record.leaving.len(), record.releases.len()), (0, 0));
        assert!(record.is_canonical());
    }
}
