//! Staking behind someone else's validator: locking coins behind it, what
//! they add to its vote, what they earn, what they lose if it cheats, and
//! getting them back. Run with `--nocapture` to see the numbers.

use orien_crypto::Hash32;
use orien_crypto::keytree::KeyTree;
use orien_crypto::merkle;
use orien_ledger::close::{self, Cheat, Pin, Share, Signed, Statement};
use orien_ledger::delegation::{MAX_BACKED, MAX_COMMISSION, MAX_WAITING, RAISE_EPOCHS};
use orien_ledger::{
    Accepted, Account, Allocation, Committee, Delegations, FEES, FORFEITED, Fees, Genesis, Income, Kind, Member, Order,
    REWARDS, Reject, Signature, SignedBy, SignedOrder, State, Validator, ValidatorInfo, Vote, account_root, address,
    delegations_root, stake_proof_item,
};

// These tests never check an owner's signature, so an account's keys are
// any values, and its address is the commitment to its first key and spare
// root.
fn key(account: u8, seq: u64) -> Hash32 {
    let mut bytes = [account; 32];
    bytes[..8].copy_from_slice(&seq.to_le_bytes());
    Hash32(bytes)
}

fn spare(account: u8) -> Hash32 {
    Hash32([account ^ 0xff; 32])
}

fn id(account: u8) -> Hash32 {
    address(&key(account, 0), &spare(account))
}

/// The key tree of the validator run by the owner of account `n`.
fn tree(n: u8) -> KeyTree {
    KeyTree::generate([n; 32], 2)
}

fn validator(n: u8) -> Validator {
    Validator { root: tree(n).root(), height: 2, address: format!("100.64.1.{n}:7001") }
}

/// A network with two launch seats of `seat` weight each, on which
/// delegation is open from the first epoch, and no fee unless a test sets
/// one. Amounts are plain units.
fn genesis(seat: u64, balances: &[(u8, u64)]) -> Genesis {
    let seats = (1..=2u8)
        .map(|n| ValidatorInfo {
            name: format!("seat-{n}"),
            root: tree(100 + n).root(),
            height: 2,
            stake: seat,
            address: format!("100.64.0.{n}:7001"),
        })
        .collect();
    let mut genesis = Genesis::new("delegation", seats, Vec::new());
    genesis.fee = Fees::NONE;
    genesis.min_stake = 10_000;
    genesis.unstake_epochs = 5;
    genesis.delegation_from = Some(0);
    genesis.allocations =
        balances.iter().map(|(account, amount)| Allocation { account: id(*account), amount: *amount }).collect();
    genesis.validate().unwrap();
    genesis
}

fn start(genesis: &Genesis) -> (Committee, State) {
    let mut state = State::from_genesis(genesis);
    state.set_delegation_from(genesis.delegation_from());
    (Committee::new(genesis), state)
}

fn order(kind: Kind, from: u8, seq: u64, to: u8, amount: u64) -> Order {
    Order { kind, from: id(from), seq, to: id(to), amount, max_fee: 100, next_key: key(from, seq + 1), spare: spare(from) }
}

fn signer(order: &Order) -> SignedBy {
    let account = (0..=255u8).find(|n| id(*n) == order.from).unwrap();
    SignedBy::Key(key(account, order.seq))
}

fn stake(network: &Hash32, from: u8, seq: u64, amount: u64) -> Order {
    let named = validator(from);
    let item = stake_proof_item(network, &id(from), &named.address);
    order(Kind::Stake { proof: tree(from).sign_with_leaf(0, item.as_bytes()), validator: named }, from, seq, from, amount)
}

fn delegate(from: u8, seq: u64, to: u8, amount: u64) -> Order {
    order(Kind::Delegate, from, seq, to, amount)
}

fn undelegate(from: u8, seq: u64, to: u8, amount: u64) -> Order {
    order(Kind::Undelegate, from, seq, to, amount)
}

fn commission(from: u8, seq: u64, rate: u32) -> Order {
    order(Kind::Commission { rate }, from, seq, from, 0)
}

fn pay(from: u8, seq: u64, to: u8, amount: u64) -> Order {
    order(Kind::Payment, from, seq, to, amount)
}

/// Votes for an order, as a validator would, and applies it as if it went
/// final.
fn vote_and_apply(state: &mut State, order: &Order) -> Result<(), Reject> {
    let digest = order.digest(&Hash32([0; 32]));
    assert_eq!(state.check_order(order, digest, &signer(order))?, Accepted::Fresh);
    state.apply(order).unwrap();
    Ok(())
}

/// Votes for each order and applies it, refusing none.
fn all(state: &mut State, orders: &[Order]) {
    for order in orders {
        vote_and_apply(state, order).unwrap_or_else(|reject| panic!("{:?} refused: {reject}", order.kind));
    }
}

/// Closes an epoch that began in state `begun` and in which `orders` went
/// final, as every validator would, at `time` seconds after the network's
/// start, with what the first seat reported. Returns the next epoch's
/// validators and the state it begins in.
fn close_with(committee: &Committee, begun: &State, time: u64, reported: Statement, orders: &[Order]) -> (Committee, State) {
    let everyone: Vec<u16> = (1..committee.members().len() as u16).collect();
    close_among(committee, begun, time, reported, &everyone, orders)
}

/// `close_with`, when only the first seat and the validators in `others`
/// (by their place in the list) have a statement in the checkpoint.
fn close_among(
    committee: &Committee,
    begun: &State,
    time: u64,
    reported: Statement,
    others: &[u16],
    orders: &[Order],
) -> (Committee, State) {
    let orders: Vec<&Order> = orders.iter().collect();
    let moment = close::Moment { previous: *committee.network(), time };
    let mut made = vec![reported];
    made.extend(others.iter().map(|place| Statement { validator: *place, ..quiet(committee) }));
    let statements: Vec<&Statement> = made.iter().collect();
    let end = close::outcome_checked(committee, begun, moment, &orders, &statements).unwrap();
    let members = close::next_validators(committee, &statements, &end);
    let mut end = end;
    end.set_delegation_from(begun.delegation_from());
    (committee.following(members), end)
}

fn quiet(committee: &Committee) -> Statement {
    statement(committee, Vec::new(), &[])
}

fn statement(committee: &Committee, cheats: Vec<Cheat>, miners: &[u8]) -> Statement {
    let epoch = committee.epoch();
    Statement {
        epoch,
        validator: 0,
        log: Pin::start(epoch),
        evidence: Vec::new(),
        next_key: None,
        cheats,
        shares: miners.iter().enumerate().map(|(nonce, miner)| Share { account: id(*miner), nonce: nonce as u64 }).collect(),
        release: None,
    }
}

/// One epoch: `orders` are voted and applied on `state`, then it closes at
/// `time` with nothing reported.
fn epoch(committee: &Committee, state: &State, time: u64, orders: &[Order]) -> (Committee, State) {
    let mut working = state.clone();
    working.set_epoch(committee.epoch());
    all(&mut working, orders);
    close_with(committee, state, time, quiet(committee), orders)
}

/// Who a member is: the number of the account that staked for it, or for a
/// launch seat 101 onwards.
fn label(member: &Member) -> u8 {
    match member.account {
        Some(account) => (0..=255).find(|n| id(*n) == account).unwrap(),
        None => 101 + member.seat.unwrap() as u8,
    }
}

fn weights(committee: &Committee) -> Vec<(u8, u64)> {
    committee.members().iter().map(|member| (label(member), member.stake)).collect()
}

fn balance(state: &State, n: u8) -> i128 {
    state.account(&id(n)).map_or(0, |account| account.balance)
}

fn pot(state: &State, pot: Hash32) -> i128 {
    state.account(&pot).map_or(0, |pot| pot.balance)
}

fn record(state: &State, n: u8) -> Delegations {
    state.delegations(&id(n)).cloned().unwrap_or_default()
}

fn behind(state: &State, n: u8, operator: u8) -> u64 {
    record(state, n).behind(&id(operator))
}

#[test]
fn delegation_opens_at_its_epoch_and_not_before() {
    let mut genesis = genesis(1_500_000, &[(1, 50_000), (2, 50_000)]);
    genesis.delegation_from = Some(5);
    let (committee, mut state) = start(&genesis);
    assert_eq!(committee.delegation_from(), 5);
    all(&mut state, &[stake(&genesis.id(), 1, 0, 10_000)]);

    state.set_epoch(4);
    let not_yet = Err(Reject::DelegationNotYet { from: 5 });
    assert_eq!(vote_and_apply(&mut state, &delegate(2, 0, 1, 1_000)), not_yet);
    assert_eq!(vote_and_apply(&mut state, &undelegate(2, 0, 1, 1_000)), not_yet);
    assert_eq!(vote_and_apply(&mut state, &commission(1, 1, 100_000)), not_yet);
    // That is the answer before anything else about the order is looked
    // at: an account never heard of, a wrong number, a wrong key.
    assert_eq!(vote_and_apply(&mut state, &delegate(9, 0, 1, 1_000)), not_yet);
    assert_eq!(vote_and_apply(&mut state, &delegate(2, 7, 1, 1_000)), not_yet);
    let forged = delegate(2, 0, 1, 1_000);
    assert_eq!(state.check_order(&forged, Hash32([1; 32]), &SignedBy::Key(Hash32([9; 32]))), Err(Reject::DelegationNotYet { from: 5 }));
    // Even where the account has already voted another order under the
    // number: the validator must not take the pair for proof that its owner
    // signed twice, since a validator on the version before cannot read it.
    let paid = pay(2, 0, 1, 5);
    assert_eq!(state.check_order(&paid, paid.digest(&Hash32([0; 32])), &signer(&paid)), Ok(Accepted::Fresh));
    assert_eq!(vote_and_apply(&mut state, &delegate(2, 0, 1, 1_000)), not_yet);
    assert!(matches!(vote_and_apply(&mut state, &pay(2, 0, 1, 6)), Err(Reject::Conflict { .. })));
    state.apply(&paid).unwrap();
    assert!(state.delegations(&id(2)).is_none());

    state.set_epoch(5);
    all(&mut state, &[delegate(2, 1, 1, 1_000), commission(1, 1, 100_000), undelegate(2, 2, 1, 400)]);
    assert_eq!(behind(&state, 2, 1), 600);

    // A network that names no epoch never opens it.
    let mut never = State::from_genesis(&Genesis::new("never", Vec::new(), Vec::new()));
    never.set_epoch(u64::MAX - 1);
    assert_eq!(never.opens(&Kind::Delegate), Err(Reject::DelegationNotYet { from: u64::MAX }));
    assert_eq!(never.opens(&Kind::Payment), Ok(()));
}

#[test]
fn delegate_then_undelegate_and_wait() {
    let genesis = genesis(1_500_000, &[(1, 20_000), (2, 25_000)]);
    let wait = genesis.unstake_epochs;
    let (_, mut state) = start(&genesis);
    all(&mut state, &[stake(&genesis.id(), 1, 0, 10_000)]);
    let show = |state: &State, when: &str| {
        let record = record(state, 2);
        let waiting: u64 = record.leaving.iter().map(|(_, amount)| amount).sum::<u64>()
            + record.releases.iter().map(|(_, _, amount)| amount).sum::<u64>();
        println!("{when:<44} spendable {:>6}  behind ana {:>6}  waiting {:>6}", balance(state, 2), record.behind(&id(1)), waiting);
        (balance(state, 2), record.behind(&id(1)), waiting)
    };
    assert_eq!(show(&state, "at the start"), (25_000, 0, 0));

    all(&mut state, &[delegate(2, 0, 1, 12_000)]);
    assert_eq!(show(&state, "after staking 12,000 behind ana"), (13_000, 12_000, 0));
    all(&mut state, &[delegate(2, 1, 1, 3_000)]);
    assert_eq!(show(&state, "and 3,000 more"), (10_000, 15_000, 0));
    // Ana's own account shows nothing of it: an account reads as it always did.
    assert_eq!(state.account(&id(1)).unwrap().staked, 10_000);
    assert_eq!(state.delegated().get(&id(1)), Some(&15_000));
    assert_eq!(state.backers().get(&id(1)).unwrap(), &[(id(2), 15_000)]);

    all(&mut state, &[undelegate(2, 2, 1, 5_000)]);
    assert_eq!(show(&state, "after unstaking 5,000 in epoch 3"), (10_000, 10_000, 5_000));
    assert_eq!(state.delegated().get(&id(1)), Some(&10_000), "coins on their way back no longer count");

    state.record_credits();
    state.settle_stakes(3, wait);
    assert_eq!(show(&state, "checkpoint 3: the wait starts"), (10_000, 10_000, 5_000));
    assert_eq!(record(&state, 2).releases, [(3 + wait, id(1), 5_000)]);
    state.settle_stakes(3 + wait - 1, wait);
    assert_eq!(show(&state, "one epoch to go"), (10_000, 10_000, 5_000));
    assert!(state.take_credits().unwrap().is_empty());
    state.record_credits();
    state.settle_stakes(3 + wait, wait);
    assert_eq!(show(&state, "the wait is over"), (15_000, 10_000, 0));
    // The wallet's history shows them coming back, and from where.
    let credits = state.take_credits().unwrap();
    assert_eq!(credits.len(), 1);
    assert_eq!((credits[0].account, credits[0].income, credits[0].amount), (id(2), Income::Unstaked, 5_000));
    assert_eq!(credits[0].counterparty, Some(id(1)));

    // Everything back out: the record is gone, and so is its leaf.
    all(&mut state, &[undelegate(2, 3, 1, 10_000)]);
    state.settle_stakes(20, wait);
    state.settle_stakes(20 + wait, wait);
    assert_eq!(show(&state, "all of it back"), (25_000, 0, 0));
    assert!(state.delegations(&id(2)).is_none());
    assert_eq!(state.total(), 45_000, "delegating never creates or destroys coins");
}

#[test]
fn what_a_validator_refuses() {
    let balances: Vec<(u8, u64)> = (1..=12).map(|n| (n, 100_000)).collect();
    let mut genesis = genesis(1_500_000, &balances);
    genesis.fee = Fees { min: 3, max: 100, rate: 1_000 };
    let (_, mut state) = start(&genesis);
    let network = genesis.id();
    // Accounts 1 to 9 each run a validator.
    for n in 1..=9 {
        all(&mut state, &[stake(&network, n, 0, 10_000)]);
    }
    let refused = |state: &mut State, order: Order| vote_and_apply(state, &order).unwrap_err();

    assert_eq!(refused(&mut state, delegate(10, 0, 1, 0)), Reject::ZeroAmount);
    assert_eq!(refused(&mut state, delegate(1, 1, 1, 500)), Reject::OwnValidator);
    assert_eq!(refused(&mut state, delegate(10, 0, 11, 500)), Reject::NotAValidator, "account 11 runs none");
    assert_eq!(refused(&mut state, delegate(10, 0, 77, 500)), Reject::NotAValidator, "nor an account never heard of");
    assert_eq!(refused(&mut state, delegate(10, 0, 1, 99_998)), Reject::InsufficientFunds { balance: 100_000, needed: 100_001 });
    let mut cheap = delegate(10, 0, 1, 500);
    cheap.max_fee = 2;
    assert_eq!(refused(&mut state, cheap), Reject::FeeTooLow { fee: 3, accepted: 2 });
    assert_eq!(state.delegations(&id(10)), None);

    // Behind eight validators and no more, though more behind one of the
    // eight is fine.
    for n in 1..=8u8 {
        all(&mut state, &[delegate(10, n as u64 - 1, n, 1_000)]);
    }
    assert_eq!(record(&state, 10).behind.len(), MAX_BACKED);
    assert_eq!(refused(&mut state, delegate(10, 8, 9, 1_000)), Reject::TooManyValidators { most: 8 });
    all(&mut state, &[delegate(10, 8, 3, 1_000)]);
    assert_eq!(behind(&state, 10, 3), 2_000);
    // Leaving one makes room.
    all(&mut state, &[undelegate(10, 9, 3, 2_000), delegate(10, 10, 9, 1_000)]);
    // Each order paid the least fee, and a delegation took its amount too.
    assert_eq!(balance(&state, 10), 100_000 - 10 * 1_000 - 11 * 3);
    assert_eq!(pot(&state, FEES), 9 * 3 + 11 * 3);

    // No more can leave than is there, and coins on their way back cannot
    // leave twice.
    assert_eq!(refused(&mut state, undelegate(10, 11, 1, 1_001)), Reject::InsufficientStake { staked: 1_000, needed: 1_001 });
    assert_eq!(refused(&mut state, undelegate(10, 11, 3, 1)), Reject::InsufficientStake { staked: 0, needed: 1 });
    assert_eq!(refused(&mut state, undelegate(10, 11, 11, 1)), Reject::InsufficientStake { staked: 0, needed: 1 });
    // An undelegate order pays its fee from spendable coins.
    all(&mut state, &[delegate(12, 0, 1, 99_997)]);
    assert_eq!(balance(&state, 12), 0);
    assert_eq!(refused(&mut state, undelegate(12, 1, 1, 10)), Reject::InsufficientFunds { balance: 0, needed: 3 });

    // A commission is at most a half, names no amount and no other
    // account, and is for accounts that run a validator.
    assert_eq!(refused(&mut state, commission(1, 1, MAX_COMMISSION + 1)), Reject::BadCommission { most: 500_000 });
    assert_eq!(refused(&mut state, order(Kind::Commission { rate: 1 }, 1, 1, 1, 5)), Reject::BadCommission { most: 500_000 });
    assert_eq!(refused(&mut state, order(Kind::Commission { rate: 1 }, 1, 1, 2, 0)), Reject::NotOwnAccount);
    assert_eq!(refused(&mut state, commission(11, 0, 100_000)), Reject::NotAValidator);
    all(&mut state, &[commission(1, 1, MAX_COMMISSION), commission(1, 2, 0)]);
    assert_eq!(state.commission(&id(1)), 0);
    assert_eq!(format!("{}", Reject::BadCommission { most: MAX_COMMISSION }), "a commission is at most 50%, and its order names no amount");

    // Coins behind a validator are not spendable.
    assert_eq!(refused(&mut state, pay(12, 1, 2, 1)), Reject::InsufficientFunds { balance: 0, needed: 4 });
}

#[test]
fn only_so_many_amounts_wait_at_once() {
    let mut genesis = genesis(1_500_000, &[(1, 50_000), (2, 1_000_000)]);
    genesis.unstake_epochs = 1_000;
    let (_, mut state) = start(&genesis);
    all(&mut state, &[stake(&genesis.id(), 1, 0, 10_000), delegate(2, 0, 1, 500_000)]);
    // An amount leaves in each of 64 epochs, in two orders: the second
    // joins the first, so each epoch adds one amount to those waiting.
    let mut seq = 1;
    for epoch in 0..MAX_WAITING as u64 {
        state.set_epoch(epoch);
        all(&mut state, &[undelegate(2, seq, 1, 10), undelegate(2, seq + 1, 1, 10)]);
        seq += 2;
        state.settle_stakes(epoch, 1_000);
    }
    assert_eq!(record(&state, 2).releases.len(), MAX_WAITING);
    assert_eq!(record(&state, 2).releases[0], (1_000, id(1), 20));
    state.set_epoch(MAX_WAITING as u64);
    assert_eq!(vote_and_apply(&mut state, &undelegate(2, seq, 1, 10)), Err(Reject::TooManyWaiting { most: 64 }));
    // When one arrives there is room again.
    state.settle_stakes(1_000, 1_000);
    assert_eq!(record(&state, 2).releases.len(), MAX_WAITING - 1);
    all(&mut state, &[undelegate(2, seq, 1, 10)]);
    assert_eq!(state.total(), 1_050_000);
}

#[test]
fn coins_behind_a_validator_add_to_its_vote_up_to_twenty_times_its_own_stake() {
    let genesis = genesis(1_500_000, &[(1, 50_000), (2, 50_000), (3, 9_000), (4, 2_000_000), (5, 2_000_000)]);
    let network = genesis.id();
    let (committee, state) = start(&genesis);

    // Ana and Ben stake the minimum; Cy stakes less than it. Dee puts
    // 90,000 behind Ana and 400,000 behind Cy.
    let orders = [
        stake(&network, 1, 0, 10_000),
        stake(&network, 2, 0, 10_000),
        stake(&network, 3, 0, 9_000),
        delegate(4, 0, 1, 90_000),
        delegate(4, 1, 3, 400_000),
    ];
    let (committee, state) = epoch(&committee, &state, 0, &orders);
    println!("{:?}", weights(&committee));
    // Ana weighs her own and Dee's. Cy is not chosen, whatever is behind
    // him: an operator's own stake must reach the minimum.
    assert_eq!(weights(&committee)[2..], [(1, 100_000), (2, 10_000)]);
    // Seats and stake still add up to the seats' 3,000,000: every coin that
    // counts takes one from the seats, and coins behind Cy do not count.
    assert_eq!(committee.total_stake(), 3_000_000);
    assert_eq!(weights(&committee)[0], (101, (3_000_000 - 110_000) / 2));

    // Twenty times her own 10,000 is the most that counts behind Ana.
    let (committee, state) = epoch(&committee, &state, 0, &[delegate(5, 0, 1, 110_000)]);
    assert_eq!(weights(&committee)[2..], [(1, 210_000), (2, 10_000)]);
    let (committee, state) = epoch(&committee, &state, 0, &[delegate(5, 1, 1, 500_000)]);
    assert_eq!(weights(&committee)[2..], [(1, 210_000), (2, 10_000)]);
    assert_eq!(state.delegated().get(&id(1)), Some(&700_000));
    // More of her own makes room for more of theirs.
    let (committee, state) = epoch(&committee, &state, 0, &[stake(&network, 1, 1, 15_000)]);
    assert_eq!(weights(&committee)[2..], [(1, 25_000 + 500_000), (2, 10_000)]);
    // Coins on their way back stop counting at the next checkpoint.
    let (committee, state) = epoch(&committee, &state, 0, &[undelegate(5, 2, 1, 610_000)]);
    assert_eq!(weights(&committee)[2..], [(1, 25_000 + 90_000), (2, 10_000)]);
    // Ana unstakes below the minimum: she is out, and what is behind her
    // counts for nothing until she is back.
    let (committee, state) = epoch(&committee, &state, 0, &[order(Kind::Unstake, 1, 2, 1, 20_000)]);
    assert_eq!(weights(&committee)[2..], [(2, 10_000)]);
    assert_eq!(committee.total_stake(), 3_000_000);
    assert_eq!(behind(&state, 4, 1), 90_000, "the coins stay where their owner put them");
    assert_eq!(state.total(), 4_109_000);
}

#[test]
fn delegated_coins_fade_the_launch_seats_and_decide_who_is_chosen() {
    let mut genesis = genesis(100_000, &[(1, 50_000), (2, 50_000), (3, 50_000), (4, 2_000_000)]);
    genesis.max_validators = 4;
    genesis.validate().unwrap();
    let network = genesis.id();
    let (committee, state) = start(&genesis);
    let orders = [stake(&network, 1, 0, 10_000), stake(&network, 2, 0, 20_000), stake(&network, 3, 0, 30_000)];
    let (committee, state) = epoch(&committee, &state, 0, &orders);
    // Four places, two of them seats: the two largest stakes take the rest.
    assert_eq!(weights(&committee), [(101, 75_000), (102, 75_000), (3, 30_000), (2, 20_000)]);
    // Coins behind Ana lift her past both.
    let (committee, state) = epoch(&committee, &state, 0, &[delegate(4, 0, 1, 50_000)]);
    assert_eq!(weights(&committee), [(101, 55_000), (102, 55_000), (1, 60_000), (3, 30_000)]);
    // The weight of the validators chosen is 190,000 of the seats' 200,000:
    // the seats hold on to the last 10,000.
    let (committee, state) = epoch(&committee, &state, 0, &[delegate(4, 1, 3, 100_000)]);
    assert_eq!(weights(&committee), [(101, 5_000), (102, 5_000), (3, 130_000), (1, 60_000)]);
    // Once it reaches the seats' 200,000, the seats are gone.
    let (committee, state) = epoch(&committee, &state, 0, &[delegate(4, 2, 3, 10_000)]);
    assert_eq!(weights(&committee), [(3, 140_000), (1, 60_000), (2, 20_000)]);
    // And they stay gone when coins leave.
    let (committee, _) = epoch(&committee, &state, 0, &[undelegate(4, 3, 3, 110_000)]);
    assert_eq!(weights(&committee), [(1, 60_000), (3, 30_000), (2, 20_000)]);
}

#[test]
fn coins_behind_a_launch_seats_own_stake_count_for_nothing() {
    let genesis = genesis(1_500_000, &[(1, 50_000), (4, 500_000)]);
    let network = genesis.id();
    let (committee, state) = start(&genesis);
    // Account 1 belongs to the first seat's operator: its stake names the
    // seat's own key tree, and adds to the seat's weight.
    let seat = Validator { root: tree(101).root(), height: 2, address: "100.64.0.1:7001".into() };
    let item = stake_proof_item(&network, &id(1), &seat.address);
    let backing = order(Kind::Stake { proof: tree(101).sign_with_leaf(0, item.as_bytes()), validator: seat }, 1, 0, 1, 20_000);
    let (committee, state) = epoch(&committee, &state, 0, &[backing, delegate(4, 0, 1, 300_000)]);
    assert_eq!(weights(&committee), [(101, 1_490_000 + 20_000), (102, 1_490_000)]);
    // A seat earns nothing, so neither does anything behind it.
    let (_, after) = epoch(&committee, &state, 3_600, &[]);
    assert_eq!(balance(&after, 4), 200_000);
    assert_eq!(pot(&after, FEES), 0, "with no staked validator to pay, every released coin goes to work");
}

/// A network that releases exactly 1,000,000 units at the first checkpoint
/// after its start, and nothing after: round numbers to share out.
fn paying(balances: &[(u8, u64)]) -> Genesis {
    let mut genesis = genesis(1_500_000, balances);
    genesis.cap = 1_000_000;
    genesis.first_target = u64::MAX;
    genesis
}

#[test]
fn stake_earns_a_share_of_the_released_coins_and_those_behind_it_earn_with_it() {
    let genesis = paying(&[(1, 100_000), (2, 100_000), (3, 500_000), (4, 500_000), (6, 500_000)]);
    let network = genesis.id();
    let (committee, state) = start(&genesis);
    // Ana stakes 10,000 and takes 10%. Ben stakes 30,000 and never sets a
    // commission, which counts as the most allowed, a half. Cy puts 60,000
    // behind Ana; Dee 30,000 behind Ana and 10,000 behind Ben.
    let orders = [
        stake(&network, 1, 0, 10_000),
        commission(1, 1, 100_000),
        stake(&network, 2, 0, 30_000),
        delegate(3, 0, 1, 60_000),
        delegate(4, 0, 1, 30_000),
        delegate(4, 1, 2, 10_000),
    ];
    let (committee, state) = epoch(&committee, &state, 0, &orders);
    assert_eq!(weights(&committee)[2..], [(1, 100_000), (2, 40_000)]);
    let before: Vec<i128> = (1..=6).map(|n| balance(&state, n)).collect();

    // During the epoch Cy starts to leave and Fay joins behind Ana. What
    // counted in the epoch's vote is what earns in it: Cy still earns for
    // this epoch, and Fay earns from the next.
    let mut working = state.clone();
    working.set_epoch(1);
    let during = [undelegate(3, 1, 1, 60_000), delegate(6, 0, 1, 50_000)];
    all(&mut working, &during);
    // Account 5 mines the epoch's only work share.
    let reported = statement(&committee, Vec::new(), &[5]);
    let (committee, end) = close_with(&committee, &state, 3_600, reported, &during);
    let earned: Vec<i128> = (1..=6).map(|n| balance(&end, n) - before[n as usize - 1]).collect();
    println!("released 1,000,000: ana {}, ben {}, cy {}, dee {}, the miner {}, fay {}", earned[0], earned[1], earned[2], earned[3], earned[4], earned[5] + 50_000);

    // 7% of the release, 70,000, goes to stake: 50,000 to Ana's validator
    // and 20,000 to Ben's, by weight.
    // Ana's own tenth of her weight earns 5,000. The other 45,000 pay her
    // 10%, 4,500, and the rest goes two to one to Cy and Dee.
    assert_eq!(earned[0], 5_000 + 4_500);
    assert_eq!(earned[2], 27_000);
    // Ben's own three quarters earn 15,000. Of the other 5,000 he keeps a
    // half.
    assert_eq!(earned[1], 15_000 + 2_500);
    assert_eq!(earned[3], 13_500 + 2_500);
    // The other 93% goes to work.
    assert_eq!(earned[4], 930_000);
    assert_eq!(earned[5], -50_000, "fay earns nothing yet");
    assert_eq!((pot(&end, FEES), pot(&end, REWARDS)), (0, 0));
    assert_eq!(end.total(), 1_700_000, "new coins are a debt of the mint: the total never moves");
    assert_eq!(weights(&committee)[2..], [(1, 10_000 + 80_000), (2, 40_000)]);
}

/// From the network's `stakers_25_from` epoch, stake takes 25% of the coins
/// a checkpoint releases and work the other 75%. Checkpoints closing the
/// epochs before it still give stake 7%.
#[test]
fn stake_earns_a_quarter_of_the_released_coins_from_the_raise_on() {
    let earned_at = |raise_from: u64| {
        let mut genesis = paying(&[(1, 100_000)]);
        genesis.stakers_25_from = Some(raise_from);
        let network = genesis.id();
        let (committee, state) = start(&genesis);
        // Ana runs the only staked validator, with nobody behind it.
        let orders = [stake(&network, 1, 0, 10_000), commission(1, 1, 0)];
        let (committee, state) = epoch(&committee, &state, 0, &orders);
        let before = [balance(&state, 1), balance(&state, 5)];
        // Account 5 mines the epoch's only work share.
        let reported = statement(&committee, Vec::new(), &[5]);
        let (_, end) = close_with(&committee, &state, 3_600, reported, &[]);
        assert_eq!((pot(&end, FEES), pot(&end, REWARDS)), (0, 0));
        [balance(&end, 1) - before[0], balance(&end, 5) - before[1]]
    };
    // The checkpoint closing epoch 1 releases 1,000,000.
    assert_eq!(earned_at(1), [250_000, 750_000], "from the raise: a quarter to stake");
    assert_eq!(earned_at(2), [70_000, 930_000], "before the raise: 7% to stake");
    assert_eq!(earned_at(u64::MAX), [70_000, 930_000], "a network that never raises it");
}

/// An hour's pay is for an hour's work: a validator whose statement is not
/// among those the checkpoint was built from earns nothing for the epoch,
/// and neither do the coins behind it. Its share goes to those that were
/// there, and to work when none was.
#[test]
fn a_validator_with_no_statement_in_the_checkpoint_earns_nothing() {
    let genesis = paying(&[(1, 100_000), (2, 100_000), (3, 500_000)]);
    let network = genesis.id();
    let (committee, state) = start(&genesis);
    // Accounts 1 and 2 each run a validator; account 3 has coins behind 1.
    let orders = [
        stake(&network, 1, 0, 10_000),
        commission(1, 1, 0),
        stake(&network, 2, 0, 10_000),
        delegate(3, 0, 1, 10_000),
    ];
    let (committee, state) = epoch(&committee, &state, 0, &orders);
    let place = |n: u8| committee.members().iter().position(|member| member.account == Some(id(n))).unwrap() as u16;
    let held = |state: &State, n: u8| {
        balance(state, n) + state.account(&id(n)).map_or(0, |account| account.staked as i128) + record(state, n).holdings() as i128
    };
    let before = [1, 2, 3].map(|n| held(&state, n));
    let gained = |state: &State| [1, 2, 3].map(|n| held(state, n)).iter().zip(before).map(|(now, then)| now - then).collect::<Vec<_>>();

    // Everyone there: 1's validator carries twice the weight of 2's.
    let (_, all) = close_with(&committee, &state, 3_600, quiet(&committee), &[]);
    let paid = gained(&all);
    assert!(paid[0] > 0 && paid[1] > 0 && paid[2] > 0, "{paid:?}");
    assert_eq!(paid[0], paid[2], "the operator and the coins behind it, at no commission");
    let pot: i128 = paid.iter().sum();

    // Validator 1 missing: it and the coins behind it earn nothing, and
    // validator 2 takes the whole pot.
    let (_, without) = close_among(&committee, &state, 3_600, quiet(&committee), &[place(2)], &[]);
    // (Divided three ways, a unit or two of the pot is left to wait.)
    let paid = gained(&without);
    assert_eq!((paid[0], paid[2]), (0, 0));
    assert!(paid[1] >= pot && paid[1] - pot <= 2, "{paid:?} of {pot}");

    // Nobody staked there: the pot waits, and the coins go to work.
    let (_, none) = close_among(&committee, &state, 3_600, quiet(&committee), &[], &[]);
    assert_eq!(gained(&none), [0, 0, 0]);
    assert!(none.released() == all.released(), "the same coins are released either way");
}

#[test]
fn earnings_show_in_history_with_the_validator_they_came_from() {
    let genesis = paying(&[(1, 100_000), (3, 500_000)]);
    let network = genesis.id();
    let (committee, state) = start(&genesis);
    let orders = [stake(&network, 1, 0, 10_000), commission(1, 1, 0), delegate(3, 0, 1, 10_000)];
    let (committee, state) = epoch(&committee, &state, 0, &orders);
    let moment = close::Moment { previous: *committee.network(), time: 3_600 };
    // Every validator's statement is in the checkpoint: account 1's is third.
    let made: Vec<Statement> =
        (0..committee.members().len() as u16).map(|place| Statement { validator: place, ..quiet(&committee) }).collect();
    let statements: Vec<&Statement> = made.iter().collect();
    let mut end = close::outcome_checked(&committee, &state, moment, &[], &statements).unwrap();
    let credits = end.take_credits().unwrap();
    let of = |n: u8| credits.iter().find(|credit| credit.account == id(n)).unwrap();
    // The operator's earnings name nobody, as before. Cy's name Ana.
    assert_eq!((of(1).income, of(1).amount, of(1).counterparty), (Income::Fees, 35_000, None));
    assert_eq!((of(3).income, of(3).amount, of(3).counterparty), (Income::Fees, 35_000, Some(id(1))));
}

#[test]
fn coins_beyond_the_limit_thin_out_what_everyone_behind_a_validator_earns() {
    let genesis = paying(&[(1, 100_000), (3, 500_000), (4, 500_000)]);
    let network = genesis.id();
    let (committee, state) = start(&genesis);
    // 300,000 behind Ana's 10,000: only 200,000 count.
    let orders = [
        stake(&network, 1, 0, 10_000),
        commission(1, 1, 0),
        delegate(3, 0, 1, 200_000),
        delegate(4, 0, 1, 100_000),
    ];
    let (committee, state) = epoch(&committee, &state, 0, &orders);
    assert_eq!(weights(&committee)[2..], [(1, 210_000)]);
    let (_, end) = epoch(&committee, &state, 3_600, &[]);
    // Of 70,000, Ana's own 10,000 of 210,000 earn 3,333. The 66,666 the
    // 200,000 that count earned are shared over all 300,000.
    assert_eq!(balance(&end, 1), 90_000 + 3_334);
    assert_eq!(balance(&end, 3), 300_000 + 44_444);
    assert_eq!(balance(&end, 4), 400_000 + 22_222);
    // What does not divide stays in the pot for next time.
    assert_eq!(pot(&end, FEES), 70_000 - 3_334 - 44_444 - 22_222);
    assert_eq!(pot(&end, REWARDS), 930_000, "nobody mined: the miners' share waits");
}

#[test]
fn fees_are_shared_the_same_way_and_what_does_not_divide_waits() {
    let mut genesis = genesis(1_500_000, &[(1, 100_000), (3, 500_000), (4, 500_000)]);
    genesis.fee = Fees { min: 1, max: 100, rate: 1_000 };
    let network = genesis.id();
    let (committee, state) = start(&genesis);
    // In epoch 0 only seats vote, and they earn nothing: four orders' fees
    // of 1 wait in the pot.
    let orders = [stake(&network, 1, 0, 10_000), commission(1, 1, 100_000), delegate(3, 0, 1, 60_000), delegate(4, 0, 1, 30_000)];
    let (committee, state) = epoch(&committee, &state, 0, &orders);
    assert_eq!(pot(&state, FEES), 4);
    let (ana, cy, dee) = (balance(&state, 1), balance(&state, 3), balance(&state, 4));
    // A payment of 96,000 pays 96: a pot of 100 at the checkpoint.
    let (committee, state) = epoch(&committee, &state, 0, &[pay(4, 1, 3, 96_000)]);
    // Ana: 10 for her own tenth, and 10% of the other 90. Cy and Dee share
    // 81 two to one.
    assert_eq!(balance(&state, 1) - ana, 10 + 9);
    assert_eq!(balance(&state, 3) - cy - 96_000, 54);
    assert_eq!(balance(&state, 4) - dee + 96_000 + 96, 27);
    assert_eq!(pot(&state, FEES), 0);
    // A pot of 7: Ana's own tenth is 0.7, which rounds down to nothing. Of
    // the 7 the others' coins earned she keeps 0.7, also nothing, and they
    // share 7 as 4 and 2. One unit waits.
    let orders = [pay(3, 1, 4, 5), pay(3, 2, 4, 5), pay(3, 3, 4, 5), pay(3, 4, 4, 5), pay(3, 5, 4, 5), pay(3, 6, 4, 5), pay(3, 7, 4, 5)];
    let (ana, cy, dee) = (balance(&state, 1), balance(&state, 3), balance(&state, 4));
    let (_, state) = epoch(&committee, &state, 0, &orders);
    assert_eq!(balance(&state, 1) - ana, 1, "7 x 10,000 / 100,000 is 0, and the share less the others' part is 1");
    assert_eq!(balance(&state, 3) - cy + 35 + 7, 4);
    assert_eq!(balance(&state, 4) - dee - 35, 2);
    assert_eq!(pot(&state, FEES), 0);
    assert_eq!(state.total(), 1_100_000);
}

#[test]
fn a_commission_cut_holds_at_once_and_a_raise_a_week_later() {
    let mut genesis = genesis(1_500_000, &[(1, 100_000), (3, 5_000_000), (4, 100_000_000)]);
    genesis.fee = Fees { min: 0, max: 100, rate: 1_000 };
    let network = genesis.id();
    let (committee, state) = start(&genesis);
    // Ana takes 20%; Cy has 90,000 behind her 10,000.
    let orders = [stake(&network, 1, 0, 10_000), commission(1, 1, 200_000), delegate(3, 0, 1, 90_000)];
    let (mut committee, mut state) = epoch(&committee, &state, 0, &orders);
    // Each epoch a payment of 100,000 pays a fee of 100, of which 90 are
    // earned by Cy's coins. What Ana keeps of those is her commission.
    let mut seq = 0;
    let mut kept = |committee: &mut Committee, state: &mut State, extra: Option<Order>| -> i128 {
        let before = balance(state, 1);
        let mut orders = vec![pay(4, seq, 3, 100_000)];
        seq += 1;
        orders.extend(extra);
        (*committee, *state) = epoch(committee, state, 0, &orders);
        balance(state, 1) - before - 10
    };
    assert_eq!(kept(&mut committee, &mut state, None), 18);
    // A cut made during an epoch already holds at its checkpoint.
    assert_eq!(kept(&mut committee, &mut state, Some(commission(1, 2, 100_000))), 9);
    // A raise, ordered in epoch 3, pays from epoch 3 + 168.
    assert_eq!(committee.epoch(), 3);
    assert_eq!(kept(&mut committee, &mut state, Some(commission(1, 3, 300_000))), 9);
    assert_eq!(record(&state, 1).raise, Some((3 + RAISE_EPOCHS, 300_000)));
    while committee.epoch() < 3 + RAISE_EPOCHS {
        assert_eq!(kept(&mut committee, &mut state, None), 9, "epoch {}", committee.epoch() - 1);
    }
    assert_eq!(committee.epoch(), 3 + RAISE_EPOCHS);
    assert_eq!((state.commission(&id(1)), record(&state, 1).raise), (300_000, None));
    assert_eq!(kept(&mut committee, &mut state, None), 27);
    // A raise that is cut back before its time never happens.
    assert_eq!(kept(&mut committee, &mut state, Some(commission(1, 4, 500_000))), 27);
    assert_eq!(kept(&mut committee, &mut state, Some(commission(1, 5, 300_000))), 27);
    assert_eq!(record(&state, 1).raise, None);
    for _ in 0..RAISE_EPOCHS + 2 {
        assert_eq!(kept(&mut committee, &mut state, None), 27);
    }
}

/// Validator `n`'s signature with key `leaf` over a batch of one item, as a
/// vote by the validator in place `place` of `committee`.
fn vote(committee: &Committee, n: u8, place: u16, leaf: u32, item: Hash32) -> Vote {
    let batch = merkle::Tree::build(&[item]);
    let message = committee.batch_message(&batch.root());
    Vote { validator: place, batch_path: batch.path(0), signature: tree(n).sign_with_leaf(leaf, message.as_bytes()) }
}

/// Proof that the validator run by account `n` (or seat `n`, from 101)
/// voted for two different payments under one number.
fn two_votes(committee: &Committee, n: u8) -> Cheat {
    let place = committee.members().iter().position(|member| label(member) == n).unwrap() as u16;
    let network = committee.network();
    let (a, b) = (pay(200, 0, 1, 500), pay(200, 0, 2, 500));
    let one = vote(committee, n, place, 1, a.digest(network));
    let other = vote(committee, n, place, 2, b.digest(network));
    let cheat = Cheat::TwoVotes { one: (a, one), other: (b, other) };
    assert_eq!(cheat.cheater(committee), Some(place));
    cheat
}

#[test]
fn a_validator_caught_alone_costs_a_tenth_of_everything_behind_it() {
    let genesis = genesis(1_500_000, &[(1, 50_000), (2, 50_000), (3, 500_000), (4, 500_000)]);
    let wait = genesis.unstake_epochs;
    let network = genesis.id();
    let (committee, state) = start(&genesis);
    let orders = [
        stake(&network, 1, 0, 30_000),
        stake(&network, 2, 0, 10_000),
        delegate(3, 0, 1, 70_000),
        delegate(3, 1, 2, 40_000),
        delegate(4, 0, 1, 7),
    ];
    let (committee, state) = epoch(&committee, &state, 0, &orders);
    // Cy takes 10,000 back from behind Ana, and Ana 5,000 of her own stake:
    // both start their wait at checkpoint 1.
    let (committee, state) = epoch(&committee, &state, 0, &[undelegate(3, 2, 1, 10_000), order(Kind::Unstake, 1, 1, 1, 5_000)]);
    assert_eq!(weights(&committee)[2..], [(1, 25_000 + 60_000 + 7), (2, 50_000)]);

    // In epoch 2 Cy takes another 5,000 back, and Ana's validator votes
    // twice. It holds under 3% of the vote, and nobody else is caught.
    let mut working = state.clone();
    working.set_epoch(2);
    let during = [undelegate(3, 3, 1, 5_000)];
    all(&mut working, &during);
    let reported = statement(&committee, vec![two_votes(&committee, 1)], &[]);
    let (next, end) = close_with(&committee, &state, 0, reported, &during);

    let ana = end.account(&id(1)).unwrap();
    println!("ana: staked {} unstaking {:?}; cy: {:?}; burned {}", ana.staked, ana.releases, record(&end, 3), pot(&end, FORFEITED));
    // Ana: a tenth of her 25,000 staked and of the 5,000 on their way back
    // is burned. What is left of her stake starts its own way back, since
    // her validator's key is barred for good.
    assert_eq!((ana.staked, ana.unstaking, ana.balance), (0, 0, 20_000));
    assert_eq!(ana.releases, [(1 + wait, 4_500), (2 + wait, 22_500)]);
    // Cy, behind Ana: the same tenth of the 55,000 still behind her, of the
    // 5,000 that left this epoch and of the 10,000 that left the epoch
    // before. What was behind her starts its way back. His coins behind
    // Ben are untouched.
    let cy = record(&end, 3);
    assert_eq!(cy.behind, [(id(2), 40_000)]);
    assert_eq!(cy.releases, [(1 + wait, id(1), 9_000), (2 + wait, id(1), 49_500 + 4_500)]);
    // Dee's 7 lose nothing: a tenth of 7 rounds down.
    assert_eq!(record(&end, 4).releases, [(2 + wait, id(1), 7)]);
    assert_eq!(pot(&end, FORFEITED), 2_500 + 500 + 5_500 + 500 + 1_000);
    assert_eq!(end.total(), 1_100_000, "burned coins stay counted");
    // She is out and barred; nobody can stake behind her validator again.
    assert_eq!(weights(&next)[2..], [(2, 50_000)]);
    assert!(end.banned().contains(&tree(1).root()));
    let mut later = end.clone();
    later.set_epoch(3);
    assert_eq!(vote_and_apply(&mut later, &delegate(4, 1, 1, 100)), Err(Reject::NotAValidator));
    // The coins come back when their wait is over, less what was burned.
    let (cy_before, ana_before) = (balance(&end, 3), balance(&end, 1));
    later.settle_stakes(2 + wait, wait);
    assert_eq!(balance(&later, 3) - cy_before, 9_000 + 54_000);
    assert_eq!(balance(&later, 1) - ana_before, 4_500 + 22_500);
    assert!(record(&later, 3).releases.is_empty());
}

#[test]
fn the_penalty_grows_with_the_share_of_the_vote_caught_together() {
    // Seats of 100,000 each, so that staked validators hold a large part
    // of the vote.
    let genesis = genesis(100_000, &[(1, 50_000), (2, 50_000), (3, 500_000)]);
    let network = genesis.id();
    let (committee, state) = start(&genesis);
    let orders = [stake(&network, 1, 0, 20_000), stake(&network, 2, 0, 20_000), delegate(3, 0, 2, 100)];
    let (committee, state) = epoch(&committee, &state, 0, &orders);
    assert_eq!(weights(&committee), [(101, 79_950), (102, 79_950), (2, 20_100), (1, 20_000)]);
    let caught = |cheats: Vec<Cheat>| {
        let reported = statement(&committee, cheats, &[]);
        let (next, end) = close_with(&committee, &state, 0, reported, &[]);
        let left = |n: u8| end.account(&id(n)).unwrap().holdings();
        (left(1), left(2), end.holdings(&id(3)), pot(&end, FORFEITED), weights(&next))
    };

    // Ana alone holds a tenth of the vote: three times that, 30%.
    let (ana, ben, cy, burned, next) = caught(vec![two_votes(&committee, 1)]);
    assert_eq!((ana, ben, cy, burned), (50_000 - 6_000, 50_000, 500_000, 6_000));
    assert_eq!(next[2..], [(2, 20_100)]);

    // Ana and Ben together hold 20.05%: each loses 60.15%, and so does Cy
    // behind Ben.
    let (ana, ben, cy, burned, next) = caught(vec![two_votes(&committee, 1), two_votes(&committee, 2)]);
    assert_eq!((ana, ben, cy), (50_000 - 12_030, 50_000 - 12_030, 500_000 - 60));
    assert_eq!(burned, 12_030 + 12_030 + 60);
    assert_eq!(next.len(), 2);

    // A seat has no stake to lose, but its weight counts: with a seat
    // caught beside her, Ana's share of the vote and the seat's make just
    // under a half, and she loses everything. The seat is gone for good.
    let (ana, ben, _, burned, next) = caught(vec![two_votes(&committee, 1), two_votes(&committee, 101)]);
    assert_eq!((ana, ben, burned), (30_000, 50_000, 20_000));
    assert_eq!(next.iter().map(|(who, _)| *who).collect::<Vec<_>>(), [102, 2]);
}

#[test]
fn before_delegation_opens_a_cheater_still_loses_everything() {
    let mut genesis = genesis(1_500_000, &[(1, 50_000)]);
    genesis.delegation_from = Some(3);
    let network = genesis.id();
    let (committee, state) = start(&genesis);
    let (committee, state) = epoch(&committee, &state, 0, &[stake(&network, 1, 0, 30_000)]);
    let burned = |committee: &Committee| {
        let reported = statement(committee, vec![two_votes(committee, 1)], &[]);
        let (_, end) = close_with(committee, &state, 0, reported, &[]);
        (pot(&end, FORFEITED), end.account(&id(1)).unwrap().releases.clone())
    };
    // Epochs 1 and 2 close by the old rule; epoch 3 by the new one.
    assert_eq!(burned(&committee), (30_000, vec![]));
    assert_eq!(burned(&committee.at_epoch(2)), (30_000, vec![]));
    assert_eq!(burned(&committee.at_epoch(3)), (3_000, vec![(3 + genesis.unstake_epochs, 27_000)]));
}

#[test]
fn records_are_in_the_state_root_and_each_has_its_own_proof() {
    let genesis = genesis(1_500_000, &[(1, 50_000), (2, 50_000), (3, 50_000)]);
    let network = genesis.id();
    let (_, mut state) = start(&genesis);
    all(&mut state, &[stake(&network, 1, 0, 10_000)]);
    let without = state.root();
    let old_snapshot = state.snapshot();

    all(&mut state, &[delegate(2, 0, 1, 1_000), delegate(3, 0, 1, 2_000), commission(1, 1, 50_000)]);
    let root = state.root();
    assert_ne!(root, without, "the root covers the records");

    // Every account still proves as it did, and so does each record.
    let proofs = state.proofs();
    for n in 1..=3 {
        let account: &Account = state.account(&id(n)).unwrap();
        assert_eq!(account_root(&id(n), account, &proofs.path(&id(n)).unwrap()), Some(root));
        let (record, path) = state.prove_delegations(&id(n)).unwrap();
        assert_eq!(path, proofs.delegations(&id(n)).unwrap());
        assert_eq!(delegations_root(&id(n), &record, &path), Some(root));
        // Not another account's record, nor a changed one.
        assert_ne!(delegations_root(&id(n % 3 + 1), &record, &path), Some(root));
        let mut more = record.clone();
        more.commission = Some(1);
        assert_ne!(delegations_root(&id(n), &more, &path), Some(root));
    }
    assert!(proofs.delegations(&id(9)).is_none());

    // A snapshot carries the records, and reads back to the same state.
    let snapshot = state.snapshot();
    let restored = State::from_snapshot(&snapshot, genesis.fee).unwrap();
    assert_eq!(restored.root(), root);
    assert_eq!(restored.delegations(&id(2)), state.delegations(&id(2)));
    assert_eq!(restored.total(), state.total());
    // A snapshot from before there were any still reads, as a state with
    // none; and a state with none is written exactly as it was before.
    let before = State::from_snapshot(&old_snapshot, genesis.fee).unwrap();
    assert_eq!((before.root(), before.each_delegations().count()), (without, 0));
    assert_eq!(before.snapshot(), old_snapshot);
    assert!(snapshot.len() > old_snapshot.len());

    // When the last record is gone, the root is what it would have been
    // had there never been one.
    let mut never = State::from_snapshot(&old_snapshot, genesis.fee).unwrap();
    never.set_delegation_from(0);
    all(&mut never, &[pay(2, 0, 3, 1), pay(3, 0, 2, 1), pay(1, 1, 2, 5), pay(2, 1, 1, 5)]);
    let mut emptied = state.clone();
    all(&mut emptied, &[undelegate(2, 1, 1, 1_000), undelegate(3, 1, 1, 2_000)]);
    emptied.settle_stakes(0, 1);
    emptied.settle_stakes(1, 1);
    assert_eq!(emptied.each_delegations().count(), 1, "ana's commission stays on record");
    assert_ne!(emptied.root(), never.root());
}

#[test]
fn a_snapshot_with_a_record_out_of_order_is_refused() {
    let genesis = genesis(1_500_000, &[(1, 50_000), (2, 50_000), (3, 50_000)]);
    let network = genesis.id();
    let (_, mut state) = start(&genesis);
    all(&mut state, &[stake(&network, 1, 0, 10_000), stake(&network, 3, 0, 10_000), delegate(2, 0, 1, 1_000), delegate(2, 1, 3, 1_000)]);
    let good = state.snapshot();
    assert!(State::from_snapshot(&good, genesis.fee).is_ok());
    // The same record with its two validators the other way round: find
    // the two entries in the bytes and swap them.
    let written = borsh::to_vec(&record(&state, 2)).unwrap();
    let mut swapped = record(&state, 2);
    swapped.behind.reverse();
    let at = good.windows(written.len()).position(|window| window == written).unwrap();
    let mut bad = good.clone();
    bad[at..at + written.len()].copy_from_slice(&borsh::to_vec(&swapped).unwrap());
    assert!(State::from_snapshot(&bad, genesis.fee).is_err());
}

#[test]
fn orders_of_different_accounts_can_be_applied_in_any_order() {
    // Validators apply an epoch's orders as they hear of them, each in a
    // different order, and must all arrive at one state.
    let genesis = genesis(1_500_000, &[(1, 100_000), (2, 100_000), (3, 100_000), (4, 100_000)]);
    let network = genesis.id();
    let (_, state) = start(&genesis);
    let by_account: Vec<Vec<Order>> = vec![
        vec![stake(&network, 1, 0, 10_000), commission(1, 1, 400_000), commission(1, 2, 100_000), delegate(1, 3, 2, 500), order(Kind::Unstake, 1, 4, 1, 100)],
        vec![stake(&network, 2, 0, 10_000), delegate(2, 1, 1, 5_000), undelegate(2, 2, 1, 5_000), commission(2, 3, 0)],
        vec![delegate(3, 0, 1, 700), delegate(3, 1, 2, 800), undelegate(3, 2, 1, 300), pay(3, 3, 4, 10), delegate(3, 4, 1, 1)],
        vec![pay(4, 0, 1, 1_000), delegate(4, 1, 2, 9_000), undelegate(4, 2, 2, 9_000), delegate(4, 3, 1, 50)],
    ];
    let apply = |pick: &dyn Fn(usize, &[usize]) -> usize| {
        let mut state = state.clone();
        let mut next = vec![0usize; by_account.len()];
        for step in 0.. {
            let ready: Vec<usize> = (0..by_account.len()).filter(|a| next[*a] < by_account[*a].len()).collect();
            if ready.is_empty() {
                break;
            }
            let account = ready[pick(step, &ready) % ready.len()];
            state.apply(&by_account[account][next[account]]).unwrap();
            next[account] += 1;
        }
        state.root()
    };
    let first = apply(&|_, _| 0);
    assert_eq!(apply(&|_, ready| ready.len() - 1), first);
    for seed in 1..200usize {
        assert_eq!(apply(&|step, _| (step * 7 + 3) * seed + step / 3), first, "seed {seed}");
    }
}

#[test]
fn until_delegation_opens_a_statement_naming_its_orders_is_refused() {
    let mut genesis = genesis(1_500_000, &[(1, 50_000)]);
    genesis.delegation_from = Some(2);
    let (committee, _) = start(&genesis);
    let committee = committee.at_epoch(1);
    let signed = |committee: &Committee, statement: Statement| {
        let proof = vote(committee, 101, 0, 1, statement.digest(committee.network()));
        Signed { body: statement, proof }
    };
    let unsigned = |order: Order| SignedOrder { order, signature: Signature::Spare(tree(1).sign_with_leaf(0, b"")) };
    let plain = statement(&committee, Vec::new(), &[]);
    let mut evidence = plain.clone();
    evidence.evidence.push((unsigned(pay(1, 0, 2, 5)), unsigned(delegate(1, 0, 2, 5))));
    let mut cheats = plain.clone();
    let voted = vote(&committee, 101, 0, 2, Hash32([5; 32]));
    cheats.cheats.push(Cheat::TwoVotes { one: (commission(1, 0, 5), voted.clone()), other: (pay(1, 0, 2, 5), voted) });
    assert!(!plain.names_delegation() && evidence.names_delegation() && cheats.names_delegation());

    // In epoch 1 a validator on the version before could not read either.
    assert!(close::verify_statement(&committee, &signed(&committee, plain.clone())));
    assert!(!close::verify_statement(&committee, &signed(&committee, evidence.clone())));
    assert!(!close::verify_statement(&committee, &signed(&committee, cheats.clone())));
    // From epoch 2 every validator reads them.
    let open = committee.at_epoch(2);
    for mut statement in [plain, evidence, cheats] {
        statement.epoch = 2;
        assert!(close::verify_statement(&open, &signed(&open, statement)));
    }
}
