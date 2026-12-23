//! Coins locked for sale: a seller locks them once, the sale's agent hands
//! out parts, buyers claim them with secrets, and whatever is not sold goes
//! back. Run with `--nocapture` to follow the coins.
//! docs/locked-sell-orders.md.

use orien_crypto::Hash32;
use orien_ledger::close::{self, Moment};
use orien_ledger::{
    Accepted, Allocation, Committee, FEES, Fees, Genesis, Income, Kind, Order, Reject, SALE_DEPTH, SALE_SECRETS,
    SignedBy, State, ValidatorInfo, address, lock_hash, secrets_root,
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

fn key(account: u32, seq: u64) -> Hash32 {
    let mut bytes = [0xaa; 32];
    bytes[..4].copy_from_slice(&account.to_le_bytes());
    bytes[4..12].copy_from_slice(&seq.to_le_bytes());
    Hash32(bytes)
}

fn spare(account: u32) -> Hash32 {
    let mut bytes = [0xbb; 32];
    bytes[..4].copy_from_slice(&account.to_le_bytes());
    Hash32(bytes)
}

fn id(account: u32) -> Hash32 {
    address(&key(account, 0), &spare(account))
}

fn order(kind: Kind, from: u32, seq: u64, to: u32, amount: u64) -> (Order, SignedBy) {
    let order = Order {
        kind,
        from: id(from),
        seq,
        to: id(to),
        amount,
        max_fee: 1_000,
        next_key: key(from, seq + 1),
        spare: spare(from),
    };
    (order, SignedBy::Key(key(from, seq)))
}

const SELLER: u32 = 1;
const AGENT: u32 = 2;
const BUYER: u32 = 3;
const OTHER: u32 = 4;

/// The sale's fees, as on the live network but in small numbers: 0.1%, at
/// least 2 and at most 50.
const FEE: Fees = Fees { min: 2, max: 50, rate: 1_000 };

/// A sale's 64 secrets, and the tree over their hashes, made here from what
/// docs/locked-sell-orders.md says rather than by the code under test.
struct Secrets {
    seed: u8,
    levels: Vec<Vec<[u8; 32]>>,
}

impl Secrets {
    fn new(seed: u8) -> Secrets {
        let leaves: Vec<[u8; 32]> = (0..SALE_SECRETS).map(|i| lock_hash(&Secrets::of(seed, i as u8))).collect();
        let mut levels = vec![leaves];
        while levels.last().unwrap().len() > 1 {
            let above = levels.last().unwrap().chunks(2).map(|pair| {
                let bytes: Vec<u8> = [&[1u8][..], &pair[0], &pair[1]].concat();
                Sha256::digest(bytes).into()
            });
            levels.push(above.collect());
        }
        Secrets { seed, levels }
    }

    fn of(seed: u8, index: u8) -> [u8; 32] {
        let mut secret = [seed; 32];
        secret[0] = index;
        secret
    }

    fn secret(&self, index: u8) -> [u8; 32] {
        Secrets::of(self.seed, index)
    }

    fn root(&self) -> [u8; 32] {
        self.levels.last().unwrap()[0]
    }

    fn proof(&self, index: u8) -> [[u8; 32]; SALE_DEPTH] {
        std::array::from_fn(|level| self.levels[level][(index as usize >> level) ^ 1])
    }

    fn part(&self, seller: u32, seq: u64, index: u8, until: u64) -> Kind {
        let (hash, proof) = (self.levels[0][index as usize], self.proof(index));
        Kind::Part { seller: id(seller), seq, index, hash, proof, until }
    }
}

type Signed = (Order, SignedBy);

fn sell(seq: u64, amount: u64, until: u64) -> Signed {
    order(Kind::Sell { root: Secrets::new(9).root(), until }, SELLER, seq, AGENT, amount)
}

/// Part `index` of the sale the seller made as its first order.
fn part(seq: u64, index: u8, amount: u64, until: u64) -> Signed {
    order(Secrets::new(9).part(SELLER, 0, index, until), AGENT, seq, BUYER, amount)
}

/// The buyer's claim of the part the agent made as order `part`.
fn claim(seq: u64, part: u64, index: u8, amount: u64) -> Signed {
    order(Kind::Claim { from: id(AGENT), seq: part, secret: Secrets::of(9, index) }, BUYER, seq, BUYER, amount)
}

fn give_back(seq: u64, amount: u64) -> Signed {
    order(Kind::Return { seq: 0 }, AGENT, seq, SELLER, amount)
}

fn withdraw(seq: u64, sale: u64) -> Signed {
    order(Kind::Withdraw { seq: sale }, SELLER, seq, SELLER, 0)
}

fn vote(state: &mut State, (order, by): &Signed) -> Result<Accepted, Reject> {
    state.check_order(order, order.digest(&Hash32([0; 32])), by)
}

fn vote_and_apply(state: &mut State, signed: &Signed) -> Result<(), Reject> {
    let total = state.total();
    assert_eq!(vote(state, signed)?, Accepted::Fresh);
    state.apply(&signed.0).unwrap();
    assert_eq!(state.total(), total, "no coin made or lost by {:?}", signed.0.kind);
    assert_eq!(state.overdrawn(), None);
    Ok(())
}

/// Whether validators would vote for it, asked without promising anything.
fn refusal(state: &State, signed: &Signed) -> Option<Reject> {
    vote(&mut state.clone(), signed).err()
}

/// The seller holds 100,000, in epoch 10; nobody else holds anything.
fn network() -> State {
    let mut genesis = Genesis::new("sales", Vec::new(), Vec::new());
    genesis.fee = FEE;
    genesis.allocations = vec![Allocation { account: id(SELLER), amount: 100_000 }];
    let mut state = State::from_genesis(&genesis);
    state.set_epoch(10);
    state.set_sales_from(10);
    state
}

/// Closes `epoch`, and moves the state to the next one.
fn close_epoch(state: &mut State, epoch: u64) {
    let total = state.total();
    state.refund_expired(epoch);
    state.set_epoch(epoch + 1);
    assert_eq!(state.total(), total, "a checkpoint makes and loses no coin");
}

fn balance(state: &State, n: u32) -> i128 {
    state.account(&id(n)).map_or(0, |a| a.balance)
}

fn left(state: &State) -> Option<i128> {
    state.sale(&id(SELLER), 0).map(|sale| sale.left)
}

#[test]
fn a_sale_is_listed_parted_and_claimed() {
    let mut state = network();
    let listed = 20_000;
    let locked = listed + FEE.reserve(listed);
    vote_and_apply(&mut state, &sell(0, locked, 100)).unwrap();
    // The seller pays the least fee to list, and the coins are out of reach.
    assert_eq!(balance(&state, SELLER), 100_000 - locked as i128 - 2);
    assert_eq!(left(&state), Some(locked as i128));
    assert_eq!(state.on_sale(), locked as i128);
    let all = order(Kind::Payment, SELLER, 1, OTHER, 100_000 - locked);
    assert!(matches!(refusal(&state, &all), Some(Reject::InsufficientFunds { .. })), "listed coins can't be sent");

    // The agent holds nothing, and was never heard of: the sale pays its fees.
    assert!(state.account(&id(AGENT)).is_none());
    vote_and_apply(&mut state, &part(0, 5, 12_000, 14)).unwrap();
    assert_eq!(balance(&state, AGENT), 0);
    assert_eq!(left(&state), Some(locked as i128 - 12_000 - 12), "0.1% of the part, from the sale");
    let escrow = state.escrow(&id(AGENT), 0).unwrap().clone();
    assert_eq!((escrow.to, escrow.amount, escrow.until), (id(BUYER), 12_000, 14));
    assert_eq!(state.part_of(&id(AGENT), 0), Some((id(SELLER), 0)));
    let (seq, _, selling) = state.sales_of(&id(SELLER))[0].clone();
    assert_eq!((seq, selling), (0, 12_000));

    // The buyer has no account either, and is paid less the claim's fee.
    vote_and_apply(&mut state, &claim(0, 0, 5, 12_000)).unwrap();
    assert_eq!(balance(&state, BUYER), 12_000 - 2);
    assert_eq!(state.part_of(&id(AGENT), 0), None);
    assert_eq!(state.revealed(&id(AGENT), 0), Some(Secrets::of(9, 5)), "the secret is there for the SOL side");
    assert_eq!(state.account(&FEES).unwrap().balance, 2 + 12 + 2);
    // The rest is still for sale, and still there next epoch.
    vote_and_apply(&mut state, &part(1, 6, 8_000, 14)).unwrap();
    vote_and_apply(&mut state, &claim(1, 1, 6, 8_000)).unwrap();
    close_epoch(&mut state, 10);
    println!("sold 20,000 of 20,000; {} of the reserve is left", left(&state).unwrap());
    assert_eq!(left(&state), Some(locked as i128 - 20_000 - 12 - 8));
}

#[test]
fn a_sale_needs_a_sensible_deadline_amount_and_agent() {
    let state = network();
    let bad = Reject::BadDeadline { earliest: 12, latest: 10 + 2_160 };
    assert_eq!(refusal(&state, &sell(0, 5_000, 0)), Some(bad.clone()));
    assert_eq!(refusal(&state, &sell(0, 5_000, 2_171)), Some(bad));
    assert_eq!(refusal(&state, &sell(0, 5_000, 12)), None);
    assert_eq!(refusal(&state, &sell(0, 5_000, 2_170)), None, "ninety days");
    assert_eq!(refusal(&state, &sell(0, 2, 100)), Some(Reject::LockTooSmall { least: 2 }));
    assert_eq!(refusal(&state, &sell(0, 0, 100)), Some(Reject::ZeroAmount));
    // Everything the seller has, with nothing over for the listing's fee.
    assert!(matches!(refusal(&state, &sell(0, 100_000, 100)), Some(Reject::InsufficientFunds { .. })));
    assert_eq!(refusal(&state, &sell(0, 99_998, 100)), None);
    let (mut to_fees, by) = sell(0, 5_000, 100);
    to_fees.to = FEES;
    assert_eq!(refusal(&state, &(to_fees, by)), Some(Reject::ReservedAccount));
}

/// A listing signed on a computer that then slept past its end. Refusing it
/// for good would leave the seller's account unable to make another order.
#[test]
fn a_sale_that_reaches_the_network_too_late_is_taken_and_goes_straight_back() {
    for until in [1, 9, 10, 11] {
        let mut state = network();
        vote_and_apply(&mut state, &sell(0, 20_000, until)).unwrap();
        for lasts in [until, 11, 12, 13] {
            assert!(matches!(refusal(&state, &part(0, 0, 1_000, lasts)), Some(Reject::BadDeadline { .. })));
        }
        close_epoch(&mut state, 10);
        assert_eq!(balance(&state, SELLER), 100_000 - 2);
        assert!(state.sales_of(&id(SELLER)).is_empty());
    }
}

#[test]
fn nothing_of_it_is_taken_before_the_network_opens_sales() {
    let mut state = network();
    vote_and_apply(&mut state, &sell(0, 5_000, 100)).unwrap();
    state.set_sales_from(11);
    let closed = Some(Reject::SalesNotYet { from: 11 });
    for signed in [sell(1, 5_000, 100), part(0, 0, 100, 14), give_back(0, 100), withdraw(1, 0)] {
        assert_eq!(refusal(&state, &signed), closed);
        assert!(signed.0.kind.is_sale() && state.opens(&signed.0.kind).is_err());
    }
    state.set_epoch(11);
    for signed in [sell(1, 5_000, 100), part(0, 0, 100, 14), give_back(0, 100), withdraw(1, 0)] {
        assert_eq!(refusal(&state, &signed), None);
    }
    // A network that names no epoch never opens them.
    let mut never = State::from_genesis(&Genesis::new("never", Vec::new(), Vec::new()));
    never.set_epoch(u64::MAX - 1);
    assert_eq!(refusal(&never, &sell(0, 5_000, 100)), Some(Reject::SalesNotYet { from: u64::MAX }));
}

#[test]
fn only_the_agent_hands_out_parts_or_gives_coins_back() {
    let mut state = network();
    vote_and_apply(&mut state, &sell(0, 20_000, 100)).unwrap();
    let (kind, _) = part(0, 0, 1_000, 14);
    for by in [SELLER, BUYER, OTHER] {
        let seq = state.seq(&id(by));
        assert_eq!(refusal(&state, &order(kind.kind.clone(), by, seq, BUYER, 1_000)), Some(Reject::NoSuchSale));
        assert_eq!(refusal(&state, &order(Kind::Return { seq: 0 }, by, seq, SELLER, 1_000)), Some(Reject::NoSuchSale));
    }
    // Nor can the agent say the sale is someone else's, or another order's.
    assert_eq!(refusal(&state, &order(Kind::Return { seq: 0 }, AGENT, 0, OTHER, 1_000)), Some(Reject::NoSuchSale));
    assert_eq!(refusal(&state, &order(Kind::Return { seq: 1 }, AGENT, 0, SELLER, 1_000)), Some(Reject::NoSuchSale));
    let elsewhere = Secrets::new(9).part(OTHER, 0, 0, 14);
    assert_eq!(refusal(&state, &order(elsewhere, AGENT, 0, BUYER, 1_000)), Some(Reject::NoSuchSale));
    assert_eq!(refusal(&state, &part(0, 0, 1_000, 14)), None);
    assert_eq!(refusal(&state, &give_back(0, 1_000)), None);
    // Being the agent gives no other hold on the coins.
    assert!(refusal(&state, &order(Kind::Payment, AGENT, 0, OTHER, 1)).is_some());
}

#[test]
fn each_secret_is_good_for_one_part_and_only_the_sales_own() {
    let mut state = network();
    vote_and_apply(&mut state, &sell(0, 20_000, 100)).unwrap();
    vote_and_apply(&mut state, &part(0, 7, 1_000, 14)).unwrap();
    let bad = Some(Reject::BadSaleHash);
    assert_eq!(refusal(&state, &part(1, 7, 1_000, 14)), bad, "used by the part before");
    assert_eq!(refusal(&state, &part(1, 63, 1_000, 14)), None, "the last one");

    let secrets = Secrets::new(9);
    let Kind::Part { hash, proof, .. } = secrets.part(SELLER, 0, 8, 14) else { unreachable!() };
    let with = |index: u8, hash: [u8; 32], proof: [[u8; 32]; SALE_DEPTH]| {
        order(Kind::Part { seller: id(SELLER), seq: 0, index, hash, proof, until: 14 }, AGENT, 1, BUYER, 1_000)
    };
    assert_eq!(refusal(&state, &with(8, hash, proof)), None);
    // At another place, with another proof, or another hash.
    assert_eq!(refusal(&state, &with(9, hash, proof)), bad);
    assert_eq!(refusal(&state, &with(8, hash, secrets.proof(9))), bad);
    assert_eq!(refusal(&state, &with(8, lock_hash(&[1; 32]), proof)), bad);
    // Past the last: the tree's walk alone would take 72 for 8, and 71 for 7.
    assert_eq!(secrets_root(&hash, 72, &proof), secrets.root());
    for index in [64, 72, 71, 128 + 8, 255] {
        assert_eq!(refusal(&state, &with(index, hash, proof)), bad, "index {index}");
    }
    // A node of the tree is not a secret's hash, however it is offered.
    let node = secrets.levels[1][0];
    assert_eq!(refusal(&state, &with(0, node, secrets.proof(0))), bad);
    // Used for good: a part that lapsed does not free its secret.
    for epoch in 10..14 {
        close_epoch(&mut state, epoch);
    }
    assert_eq!(left(&state), Some(20_000 - 2), "the part is back, less its fee");
    assert_eq!(refusal(&state, &part(1, 7, 1_000, 18)), bad);
}

#[test]
fn every_leaf_proves_to_the_root_at_its_own_place_only() {
    let secrets = Secrets::new(3);
    for index in 0..SALE_SECRETS as u8 {
        let hash = lock_hash(&secrets.secret(index));
        assert_eq!(secrets_root(&hash, index, &secrets.proof(index)), secrets.root());
        assert_ne!(secrets_root(&hash, index ^ 1, &secrets.proof(index)), secrets.root());
    }
}

#[test]
fn a_part_can_take_no_more_than_is_left_with_its_fee() {
    let mut state = network();
    vote_and_apply(&mut state, &sell(0, 10_010, 100)).unwrap();
    assert_eq!(refusal(&state, &part(0, 0, 10_001, 14)), Some(Reject::SaleTooSmall { left: 10_010, needed: 10_011 }));
    assert_eq!(refusal(&state, &part(0, 0, u64::MAX, 14)), Some(Reject::SaleTooSmall { left: 10_010, needed: u64::MAX }));
    assert_eq!(refusal(&state, &give_back(0, 10_009)), Some(Reject::SaleTooSmall { left: 10_010, needed: 10_011 }));
    assert_eq!(refusal(&state, &part(0, 0, 2, 14)), Some(Reject::LockTooSmall { least: 2 }));
    // The seller's own balance never stands in for the sale.
    assert!(balance(&state, SELLER) > 80_000);
    vote_and_apply(&mut state, &part(0, 0, 10_000, 14)).unwrap();
    assert_eq!(left(&state), Some(0));
    assert_eq!(refusal(&state, &part(1, 1, 3, 14)), Some(Reject::SaleTooSmall { left: 0, needed: 5 }));
    // Sold out: once the part is claimed, the checkpoint lets the sale go.
    vote_and_apply(&mut state, &claim(0, 0, 0, 10_000)).unwrap();
    close_epoch(&mut state, 10);
    assert!(state.sales_of(&id(SELLER)).is_empty());
    assert_eq!(state.on_sale(), 0);
}

#[test]
fn a_part_never_outlasts_its_sale() {
    let mut state = network();
    vote_and_apply(&mut state, &sell(0, 20_000, 14)).unwrap();
    let bad = Some(Reject::BadDeadline { earliest: 12, latest: 14 });
    assert_eq!(refusal(&state, &part(0, 0, 1_000, 15)), bad);
    assert_eq!(refusal(&state, &part(0, 0, 1_000, 11)), bad);
    assert_eq!(refusal(&state, &part(0, 0, 1_000, 14)), None);
    // In a sale's last epoch no part can be long enough.
    state.set_epoch(13);
    assert!(matches!(refusal(&state, &part(0, 0, 1_000, 14)), Some(Reject::BadDeadline { .. })));
    // Nor longer than a locked payment may be.
    let mut state = network();
    vote_and_apply(&mut state, &sell(0, 20_000, 2_000)).unwrap();
    assert_eq!(refusal(&state, &part(0, 0, 1_000, 731)), Some(Reject::BadDeadline { earliest: 12, latest: 730 }));
    assert_eq!(refusal(&state, &part(0, 0, 1_000, 730)), None);
}

#[test]
fn the_agent_gives_coins_back_at_once() {
    let mut state = network();
    vote_and_apply(&mut state, &sell(0, 20_000, 100)).unwrap();
    let before = balance(&state, SELLER);
    vote_and_apply(&mut state, &give_back(0, 5_000)).unwrap();
    assert_eq!(balance(&state, SELLER), before + 5_000, "spendable now, not at the checkpoint");
    assert_eq!(left(&state), Some(20_000 - 5_000 - 2), "its fee is the least, from the sale");
    // All the rest, which ends the sale.
    vote_and_apply(&mut state, &give_back(1, 14_996)).unwrap();
    assert_eq!(left(&state), Some(0));
    close_epoch(&mut state, 10);
    assert!(state.sale(&id(SELLER), 0).is_none());
    assert_eq!(refusal(&state, &give_back(2, 5)), Some(Reject::NoSuchSale));
    assert_eq!(balance(&state, SELLER), 100_000 - 2 - 2 - 2);
}

#[test]
fn a_seller_withdraws_without_the_agent() {
    let mut state = network();
    vote_and_apply(&mut state, &sell(0, 20_000, 100)).unwrap();
    assert_eq!(refusal(&state, &order(Kind::Withdraw { seq: 0 }, SELLER, 1, SELLER, 5)), Some(Reject::NamesAmount));
    assert_eq!(refusal(&state, &order(Kind::Withdraw { seq: 0 }, SELLER, 1, OTHER, 0)), Some(Reject::NotOwnAccount));
    vote_and_apply(&mut state, &withdraw(1, 0)).unwrap();
    // No new parts, though the agent may still give coins back.
    assert_eq!(refusal(&state, &part(0, 0, 1_000, 14)), Some(Reject::SaleWithdrawn));
    assert_eq!(refusal(&state, &give_back(0, 1_000)), None);
    assert_eq!(balance(&state, SELLER), 80_000 - 2, "nothing is back before the checkpoint");
    state.record_credits();
    close_epoch(&mut state, 10);
    assert_eq!(balance(&state, SELLER), 100_000 - 2, "all of it is back, for the listing's fee alone");
    assert!(state.sale(&id(SELLER), 0).is_none());
    let credits = state.take_credits().unwrap();
    assert_eq!((credits.len(), credits[0].income, credits[0].amount), (1, Income::Refund, 20_000));
    assert_eq!(credits[0].order, Some((id(SELLER), 0)));
}

#[test]
fn a_withdrawal_is_taken_whatever_became_of_the_sale() {
    let mut state = network();
    // Of a sale that never was, of an order that was a payment, and of one
    // still to come: each is taken, and ends nothing.
    vote_and_apply(&mut state, &withdraw(0, 77)).unwrap();
    vote_and_apply(&mut state, &order(Kind::Payment, SELLER, 1, OTHER, 10)).unwrap();
    vote_and_apply(&mut state, &withdraw(2, 1)).unwrap();
    vote_and_apply(&mut state, &withdraw(3, 4)).unwrap();
    vote_and_apply(&mut state, &sell(4, 20_000, 100)).unwrap();
    close_epoch(&mut state, 10);
    assert!(state.sale(&id(SELLER), 4).is_some_and(|sale| !sale.withdrawn && sale.left == 20_000));
    // Twice, and again once the sale is gone.
    vote_and_apply(&mut state, &withdraw(5, 4)).unwrap();
    vote_and_apply(&mut state, &withdraw(6, 4)).unwrap();
    close_epoch(&mut state, 11);
    assert!(state.sales_of(&id(SELLER)).is_empty());
    vote_and_apply(&mut state, &withdraw(7, 4)).unwrap();
    close_epoch(&mut state, 12);
    // Only the first withdrawal of a sale that is there costs nothing.
    assert_eq!(balance(&state, SELLER), 100_000 - 10 - 2 - 7 * 2 + 2);
}

/// Listing everything leaves nothing to pay a fee with. If the Market is
/// gone, the seller must still get the coins back within the hour, not when
/// the sale's ninety days are up.
#[test]
fn a_seller_who_listed_every_coin_can_still_withdraw() {
    let mut state = network();
    vote_and_apply(&mut state, &sell(0, 99_998, 2_000)).unwrap();
    assert_eq!(balance(&state, SELLER), 0);
    vote_and_apply(&mut state, &withdraw(1, 0)).unwrap();
    // Free once for each sale: a second needs its fee.
    assert_eq!(refusal(&state, &withdraw(2, 0)), Some(Reject::InsufficientFunds { balance: 0, needed: 2 }));
    close_epoch(&mut state, 10);
    assert_eq!(balance(&state, SELLER), 99_998);
}

/// A validator that hears of a part before the sale keeps a place for the
/// sale. A withdrawal the seller made before listing must not end it there
/// when it ends nothing elsewhere.
#[test]
fn a_withdrawal_naming_a_later_sale_ends_nothing_on_any_validator() {
    let orders = [withdraw(0, 1), sell(1, 20_000, 100), order(Secrets::new(9).part(SELLER, 1, 0, 14), AGENT, 0, BUYER, 1_000)];
    let mut voters = network();
    for signed in &orders {
        vote_and_apply(&mut voters, signed).unwrap();
    }
    let mut late = network();
    for at in [2, 0, 1] {
        late.apply(&orders[at].0).unwrap();
    }
    assert_eq!(late.root(), voters.root());
    close_epoch(&mut voters, 10);
    assert!(!voters.sale(&id(SELLER), 1).unwrap().withdrawn);
}

#[test]
fn a_part_in_progress_when_the_seller_withdraws_is_claimed_or_comes_back() {
    let mut state = network();
    vote_and_apply(&mut state, &sell(0, 20_000, 100)).unwrap();
    vote_and_apply(&mut state, &part(0, 0, 5_000, 14)).unwrap();
    vote_and_apply(&mut state, &part(1, 1, 3_000, 14)).unwrap();
    vote_and_apply(&mut state, &withdraw(1, 0)).unwrap();
    close_epoch(&mut state, 10);
    // What was in no part is back; the parts wait for their buyers.
    let before = balance(&state, SELLER);
    assert_eq!(before, 80_000 - 2 + 20_000 - 5_000 - 5 - 3_000 - 3);
    assert_eq!(left(&state), Some(0));
    assert_eq!(refusal(&state, &part(2, 2, 3, 14)), Some(Reject::SaleWithdrawn));
    // One is claimed all the same.
    vote_and_apply(&mut state, &claim(0, 0, 0, 5_000)).unwrap();
    assert_eq!(balance(&state, BUYER), 4_998);
    for epoch in 11..13 {
        close_epoch(&mut state, epoch);
        assert_eq!(balance(&state, SELLER), before);
    }
    // The other lapses, and goes to the seller at that very checkpoint.
    close_epoch(&mut state, 13);
    assert_eq!(balance(&state, SELLER), before + 3_000);
    assert!(state.sales_of(&id(SELLER)).is_empty() && state.escrowed() == 0);
}

#[test]
fn what_is_unsold_after_ninety_days_goes_back() {
    let mut state = network();
    let until = 10 + 2_160;
    vote_and_apply(&mut state, &sell(0, 20_000, until)).unwrap();
    state.set_epoch(until - 2);
    // A part that ends with the sale, never claimed.
    vote_and_apply(&mut state, &part(0, 0, 5_000, until)).unwrap();
    close_epoch(&mut state, until - 2);
    assert_eq!(left(&state), Some(20_000 - 5_005));
    close_epoch(&mut state, until - 1);
    assert_eq!(balance(&state, SELLER), 100_000 - 2 - 5, "both at the checkpoint before epoch {until}");
    assert!(state.sale(&id(SELLER), 0).is_none());
}

#[test]
fn a_lapsed_part_goes_back_on_sale_and_sells_again() {
    let mut state = network();
    let listed = 20_000;
    vote_and_apply(&mut state, &sell(0, listed + FEE.reserve(listed), 100)).unwrap();
    let locked = left(&state).unwrap();
    vote_and_apply(&mut state, &part(0, 0, listed, 12)).unwrap();
    close_epoch(&mut state, 10);
    assert_eq!(refusal(&state, &claim(0, 0, 0, listed)), None, "its last epoch");
    let seller = balance(&state, SELLER);
    close_epoch(&mut state, 11);
    assert_eq!(refusal(&state, &claim(0, 0, 0, listed)), Some(Reject::NoSuchLock));
    assert_eq!(balance(&state, SELLER), seller, "to the sale, not to the seller");
    assert_eq!(left(&state), Some(locked - 20), "the part's fee is spent");
    vote_and_apply(&mut state, &part(1, 1, listed, 16)).unwrap();
    vote_and_apply(&mut state, &claim(0, 1, 1, listed)).unwrap();
    assert_eq!(balance(&state, BUYER), listed as i128 - 2);
}

/// However a sale is cut up, into as many parts as it can have, what it
/// locked beyond the coins listed pays for all of them and for giving back
/// what is left over.
#[test]
fn the_reserve_covers_any_split_of_a_sale() {
    let mut random = Random(5);
    let rules = [FEE, Fees { min: 1_000, max: 1_000_000_000, rate: 1_000 }, Fees { min: 0, max: 0, rate: 0 }, Fees { min: 7, max: 3, rate: 999_999 }];
    for round in 0..20_000u64 {
        let fees = rules[(round % 4) as usize];
        let most = [100, 10_000, 1_000_000_000, 5_000_000_000_000_000][(round / 4 % 4) as usize];
        let listed = 1 + random.below(most);
        let mut left = listed;
        let mut paid = fees.min;
        for part in 0..SALE_SECRETS {
            let amount = match (part + 1 == SALE_SECRETS, random.below(8)) {
                (true, _) | (_, 0) => left,
                (_, 1) => left / 2,
                _ => random.below(left / 16 + 2).min(left),
            };
            if amount > 0 {
                paid += fees.on(&Secrets::new(0).part_kind(), amount);
                left -= amount;
            }
        }
        assert_eq!(left, 0);
        assert!(paid <= fees.reserve(listed), "{listed} in parts paid {paid}, and {} was kept", fees.reserve(listed));
    }
    // And through the ledger itself: 64 parts, then the rest given back.
    let mut state = network();
    let listed = 40_000;
    vote_and_apply(&mut state, &sell(0, listed + FEE.reserve(listed), 100)).unwrap();
    for index in 0..64 {
        vote_and_apply(&mut state, &part(index, index as u8, listed / 64, 14)).unwrap();
    }
    let rest = left(&state).unwrap();
    assert!(rest >= 2, "enough is left for a return's fee");
    if rest > 2 {
        vote_and_apply(&mut state, &give_back(64, rest as u64 - 2)).unwrap();
    }
    assert_eq!(refusal(&state, &part(65, 3, 10, 14)), Some(Reject::BadSaleHash), "the secrets are used up");
}

impl Secrets {
    fn part_kind(&self) -> Kind {
        Kind::Part { seller: Hash32::default(), seq: 0, index: 0, hash: [0; 32], proof: [[0; 32]; SALE_DEPTH], until: 0 }
    }
}

#[test]
fn a_seller_can_be_its_own_agent_and_an_agent_can_have_many_sales() {
    let mut state = network();
    let own = order(Kind::Sell { root: Secrets::new(9).root(), until: 100 }, SELLER, 0, SELLER, 10_000);
    vote_and_apply(&mut state, &own).unwrap();
    vote_and_apply(&mut state, &sell(1, 20_000, 100)).unwrap();
    vote_and_apply(&mut state, &sell(2, 30_000, 100)).unwrap();
    vote_and_apply(&mut state, &order(Secrets::new(9).part(SELLER, 0, 0, 14), SELLER, 3, BUYER, 1_000)).unwrap();
    vote_and_apply(&mut state, &order(Secrets::new(9).part(SELLER, 2, 0, 14), AGENT, 0, BUYER, 2_000)).unwrap();
    vote_and_apply(&mut state, &order(Secrets::new(9).part(SELLER, 2, 1, 14), AGENT, 1, BUYER, 500)).unwrap();
    let sales: Vec<(u64, i128, u64)> = state.sales_of(&id(SELLER)).iter().map(|(seq, sale, selling)| (*seq, sale.left, *selling)).collect();
    assert_eq!(sales, vec![(0, 8_998, 1_000), (1, 20_000, 0), (2, 27_496, 2_500)]);
    assert!(state.sales_of(&id(AGENT)).is_empty());
}

#[test]
fn snapshots_keep_sales_and_the_root_covers_them() {
    let mut state = network();
    let before = (state.root(), state.snapshot());
    vote_and_apply(&mut state, &sell(0, 20_000, 100)).unwrap();
    vote_and_apply(&mut state, &part(0, 5, 5_000, 14)).unwrap();
    let read = |state: &State| {
        let mut read = State::from_snapshot(&state.snapshot(), FEE).unwrap();
        read.set_epoch(state.epoch());
        read.set_sales_from(10);
        read
    };
    let mut again = read(&state);
    assert_eq!((again.root(), again.snapshot()), (state.root(), state.snapshot()));
    assert_eq!(again.sales_of(&id(SELLER)), state.sales_of(&id(SELLER)));
    assert_eq!(again.part_of(&id(AGENT), 0), Some((id(SELLER), 0)));
    // Both carry on alike, to the part's lapse.
    for epoch in 10..14 {
        close_epoch(&mut state, epoch);
        close_epoch(&mut again, epoch);
        assert_eq!(again.root(), state.root());
        again = read(&again);
    }
    // Any change to a sale changes the root.
    let roots: BTreeSet<Hash32> = [
        state.clone(),
        { let mut s = state.clone(); vote_and_apply(&mut s, &withdraw(1, 0)).unwrap(); s },
        { let mut s = state.clone(); vote_and_apply(&mut s, &give_back(1, 5)).unwrap(); s },
    ].iter().map(State::root).collect();
    assert_eq!(roots.len(), 3);
    // Proofs of locked payments and accounts hold beside sales.
    let proofs = state.proofs();
    assert!(proofs.locks().open(&state.root()).is_some());
    let (account, path) = state.prove(&id(SELLER)).unwrap();
    assert_eq!(orien_ledger::account_root(&id(SELLER), &account, &path), Some(state.root()));
    // A cut-short snapshot reads as nothing, not as a state without sales.
    let bytes = state.snapshot();
    for cut in 1..=40 {
        assert!(State::from_snapshot(&bytes[..bytes.len() - cut], FEE).is_err(), "{cut} bytes short");
    }
    // With the last sale gone, no trace of sales is left in either.
    vote_and_apply(&mut state, &withdraw(1, 0)).unwrap();
    close_epoch(&mut state, 14);
    assert!(state.sales_of(&id(SELLER)).is_empty());
    let four = 4 * 4; // Four empty lists are four bytes each.
    assert!(state.snapshot().len() < before.1.len() + 400 + four);
    assert_ne!(state.root(), before.0, "the fees and numbers it cost remain");
}

/// Numbers that only look random, the same on every run.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, self.below(i as u64 + 1) as usize);
        }
    }
}

const VALIDATORS: usize = 4;
const SELLERS: u32 = 4;

/// A sale as its two sides remember it.
struct Listing {
    seller: u32,
    seq: u64,
    agent: u32,
    secrets: Secrets,
    until: u64,
    /// The agent asks for anything at all, not only what the sale can give,
    /// and sometimes signs two orders under one number.
    wild: bool,
    next: u8,
}

/// One validator: what it has applied this epoch, in the order it heard of
/// it, and which orders it promised its vote to.
struct Seat {
    state: State,
    log: Vec<usize>,
    promised: BTreeMap<(u32, u64), Hash32>,
}

/// Several sellers, agents and buyers acting at once on a network of four
/// validators that each hear of everything at a different time.
struct World {
    random: Random,
    committee: Committee,
    start: State,
    seats: Vec<Seat>,
    /// Orders that have a certificate from this epoch.
    certified: Vec<(u32, Order)>,
    /// What each account has signed that is not final, oldest first. An
    /// honest account signs nothing new until that is empty.
    unfinished: BTreeMap<u32, VecDeque<Signed>>,
    /// Second orders under a number, from accounts that signed twice.
    rivals: Vec<(u32, Signed)>,
    /// The number each account signs next.
    next: BTreeMap<u32, u64>,
    listings: Vec<Listing>,
    /// The parts made: the agent, its order's number, the payee, the amount
    /// and the secret.
    parts: Vec<(u32, u64, u32, u64, [u8; 32])>,
    fresh: u32,
    /// Accounts whose next order is refused for good.
    dead: BTreeSet<u32>,
    seen: BTreeMap<String, u64>,
}

impl World {
    fn new(seed: u64) -> World {
        let seat = |n: u8| ValidatorInfo {
            name: format!("seat-{n}"),
            root: Hash32([n; 32]),
            height: 2,
            stake: 1,
            address: format!("100.64.0.{n}:7001"),
        };
        let mut genesis = Genesis::new("random sales", (1..=VALIDATORS as u8).map(seat).collect(), Vec::new());
        genesis.fee = FEE;
        genesis.cap = 0;
        genesis.sales_from = Some(0);
        genesis.allocations = (1..=SELLERS).map(|n| Allocation { account: id(n), amount: 5_000 * n as u64 }).collect();
        let mut start = State::from_genesis(&genesis);
        start.set_sales_from(0);
        let seats = (0..VALIDATORS)
            .map(|_| Seat { state: start.clone(), log: Vec::new(), promised: BTreeMap::new() })
            .collect();
        World {
            random: Random(seed),
            committee: Committee::new(&genesis),
            start,
            seats,
            certified: Vec::new(),
            unfinished: BTreeMap::new(),
            rivals: Vec::new(),
            next: BTreeMap::new(),
            listings: Vec::new(),
            parts: Vec::new(),
            fresh: 1_000,
            dead: BTreeSet::new(),
            seen: BTreeMap::new(),
        }
    }

    fn epoch(&self) -> u64 {
        self.committee.epoch()
    }

    fn count(&mut self, what: impl Into<String>) {
        *self.seen.entry(what.into()).or_insert(0) += 1;
    }

    fn newcomer(&mut self) -> u32 {
        self.fresh += 1;
        self.fresh
    }

    fn sign(&mut self, by: u32, kind: Kind, to: u32, amount: u64) {
        let seq = *self.next.entry(by).or_insert(0);
        let signed = order(kind, by, seq, to, amount);
        self.next.insert(by, seq + 1);
        self.unfinished.entry(by).or_default().push_back(signed);
        self.submit(by);
    }

    fn free(&self, account: u32) -> bool {
        !self.dead.contains(&account) && self.unfinished.get(&account).is_none_or(VecDeque::is_empty)
    }

    /// Asks some validators, in any order, to vote for the account's oldest
    /// unfinished order. With three votes it has its certificate.
    fn submit(&mut self, account: u32) {
        let Some(signed) = self.unfinished.get(&account).and_then(|queue| queue.front()).cloned() else { return };
        let number = signed.0.seq;
        let mut offered = vec![signed];
        offered.extend(self.rivals.iter().filter(|(by, rival)| *by == account && rival.0.seq == number).map(|(_, rival)| rival.clone()));
        let mut votes = vec![0; offered.len()];
        for seat in 0..VALIDATORS {
            if self.random.chance(15) {
                continue;
            }
            let mut order: Vec<usize> = (0..offered.len()).collect();
            self.random.shuffle(&mut order);
            for at in order {
                let seat = &mut self.seats[seat];
                if vote(&mut seat.state, &offered[at]).is_ok() {
                    votes[at] += 1;
                    let digest = offered[at].0.digest(&Hash32([0; 32]));
                    seat.promised.insert((account, offered[at].0.seq), digest);
                }
            }
        }
        assert!(votes.iter().filter(|count| **count >= 3).count() <= 1, "two orders under one number were certified");
        let Some(won) = votes.iter().position(|count| *count >= 3) else { return };
        let order = offered[won].0.clone();
        self.unfinished.get_mut(&account).unwrap().pop_front();
        self.rivals.retain(|(by, rival)| *by != account || rival.0.seq != order.seq);
        if let Kind::Part { index, .. } = &order.kind {
            let listing = self.listings.iter().find(|l| l.agent == account).unwrap();
            let payee = (1..=self.fresh).find(|n| id(*n) == order.to).unwrap();
            let part = (account, order.seq, payee, order.amount, listing.secrets.secret(*index));
            self.parts.push(part);
        }
        let name = format!("{:?}", order.kind);
        self.count(format!("certified {}", name.split([' ', '{']).next().unwrap()));
        self.certified.push((account, order));
        let at = self.certified.len() - 1;
        for seat in 0..VALIDATORS {
            if self.random.chance(40) {
                self.deliver(seat, at);
            }
        }
    }

    /// Hands a validator one certificate. It takes any whose account's
    /// earlier orders it has, whatever the certificate rests on otherwise.
    fn deliver(&mut self, seat: usize, at: usize) {
        let seat = &mut self.seats[seat];
        if !seat.log.contains(&at) && seat.state.apply(&self.certified[at].1).is_ok() {
            seat.log.push(at);
        }
    }

    /// Someone does something, going by what one validator tells them.
    fn act(&mut self) {
        let view = self.seats[self.random.below(VALIDATORS as u64) as usize].state.clone();
        match self.random.below(10) {
            0..=2 => self.sellers_act(&view),
            3..=5 => self.agents_act(&view),
            6 | 7 => self.buyers_act(),
            _ => {
                let accounts: Vec<u32> = self.unfinished.keys().copied().collect();
                if !accounts.is_empty() {
                    let account = accounts[self.random.below(accounts.len() as u64) as usize];
                    self.submit(account);
                }
            }
        }
        for _ in 0..3 {
            if !self.certified.is_empty() {
                let (seat, at) = (self.random.below(VALIDATORS as u64), self.random.below(self.certified.len() as u64));
                self.deliver(seat as usize, at as usize);
            }
        }
    }

    fn sellers_act(&mut self, view: &State) {
        let seller = 1 + self.random.below(SELLERS as u64) as u32;
        let seq = self.next.get(&seller).copied().unwrap_or(0);
        if !self.free(seller) || view.seq(&id(seller)) != seq {
            return;
        }
        let has = balance(view, seller).max(0) as u64;
        let own: Vec<u64> = self.listings.iter().filter(|l| l.seller == seller).map(|l| l.seq).collect();
        match self.random.below(10) {
            0..=4 if has > 100 => {
                // Now and then everything there is, to the last unit.
                let amount = if self.random.chance(25) { has - FEE.min } else { 50 + self.random.below(has - 60) };
                let until = self.epoch() + 2 + self.random.below(7);
                let agent = self.newcomer();
                let (secrets, wild) = (Secrets::new(self.random.next() as u8), self.random.chance(40));
                self.sign(seller, Kind::Sell { root: secrets.root(), until }, agent, amount);
                self.listings.push(Listing { seller, seq, agent, secrets, until, wild, next: 0 });
            }
            5 | 6 if !own.is_empty() => {
                // The latest one, mostly; or any; or one that isn't there yet.
                let of = match self.random.below(6) {
                    0 => own[self.random.below(own.len() as u64) as usize],
                    1 => seq + self.random.below(3),
                    _ => *own.last().unwrap(),
                };
                self.sign(seller, Kind::Withdraw { seq: of }, seller, 0);
            }
            7 if has > 20 => {
                let to = 1 + self.random.below(SELLERS as u64) as u32;
                let amount = 1 + self.random.below(has / 2);
                self.sign(seller, Kind::Payment, to, amount);
            }
            _ => {}
        }
    }

    fn agents_act(&mut self, view: &State) {
        if self.listings.is_empty() {
            return;
        }
        // The latest sales, which are likelier to have anything left.
        let recent = self.listings.len().min(8) as u64;
        let at = self.listings.len() - 1 - self.random.below(recent) as usize;
        let epoch = self.epoch();
        let (agent, seller, seq, until, wild, next) = {
            let l = &self.listings[at];
            (l.agent, l.seller, l.seq, l.until, l.wild, l.next)
        };
        // An agent goes by its own orders: it asks a validator that has them.
        if !self.free(agent) || (!wild && view.seq(&id(agent)) != self.next.get(&agent).copied().unwrap_or(0)) {
            return;
        }
        let known = view.sale(&id(seller), seq).filter(|sale| sale.until > 0);
        let left = known.map_or(0, |sale| sale.left.max(0) as u64);
        if !wild && (left < 10 || known.is_none_or(|sale| sale.withdrawn) || until < epoch + 3) {
            return;
        }
        let most = if wild { left + left / 8 + 5 } else { left };
        let amount = if self.random.chance(30) { most } else { 3 + self.random.below(most) };
        let fee = |amount| FEE.on(&Secrets::new(0).part_kind(), amount);
        let amount = if wild { amount } else { amount.min(left - fee(left)).max(3) };
        let buyer = if self.random.chance(50) { self.newcomer() } else { 1 + self.random.below(SELLERS as u64) as u32 };
        let index = if wild && self.random.chance(20) { self.random.below(64) as u8 } else { next % 64 };
        let lasts = if wild { epoch + self.random.below(12) } else { (epoch + 3 + self.random.below(2)).min(until) };
        let twice = wild && self.random.chance(15);
        let number = self.next.get(&agent).copied().unwrap_or(0);
        if self.random.chance(20) && (wild || left > 2) {
            let amount = if wild { amount } else { amount.min(left - 2) };
            self.sign(agent, Kind::Return { seq }, seller, amount);
        } else {
            let kind = self.listings[at].secrets.part(seller, seq, index, lasts);
            if twice {
                let to = self.newcomer();
                let other = self.listings[at].secrets.part(seller, seq, (index + 1) % 64, epoch + 2);
                self.rivals.push((agent, order(other, agent, number, to, amount)));
                self.count("agent signed twice");
            }
            self.sign(agent, kind, buyer, amount);
            self.listings[at].next = next.saturating_add(1);
        }
    }

    /// Whoever holds a part's secret claims it: its buyer, or someone for it.
    fn buyers_act(&mut self) {
        if self.parts.is_empty() {
            return;
        }
        let recent = self.parts.len().min(12) as u64;
        let at = self.parts.len() - 1 - self.random.below(recent) as usize;
        let (agent, seq, payee, amount, secret) = self.parts[at];
        // The sellers stay out of it: a claim that comes second is refused
        // for good, as it was before there were sales.
        let by = if payee <= SELLERS || self.random.chance(30) { self.newcomer() } else { payee };
        if self.free(by) {
            if self.random.chance(70) {
                self.parts.remove(at);
            }
            self.sign(by, Kind::Claim { from: id(agent), seq, secret }, payee, amount);
        }
    }

    /// The epoch closes: three or four validators' logs make its checkpoint,
    /// and whatever only the fourth had is put back.
    fn close(&mut self) {
        let epoch = self.epoch();
        let total = self.start.total();
        // A validator that restarts reads its log back to the same state.
        let one = self.random.below(VALIDATORS as u64) as usize;
        let mut again = self.begin(&self.start.snapshot(), epoch);
        for at in &self.seats[one].log {
            again.apply(&self.certified[*at].1).unwrap();
        }
        assert_eq!(again.root(), self.seats[one].state.root());

        let mut merged: Vec<usize> = (0..VALIDATORS).collect();
        self.random.shuffle(&mut merged);
        merged.truncate(3 + self.random.below(2) as usize);
        let holds: BTreeSet<usize> = merged.iter().flat_map(|seat| self.seats[*seat].log.iter().copied()).collect();
        let mut orders: Vec<&Order> = holds.iter().map(|at| &self.certified[*at].1).collect();
        let moment = Moment { previous: Hash32::default(), time: 0 };
        let made = close::outcome_checked(&self.committee, &self.start, moment, &orders, &[]);
        let end = made.unwrap_or_else(|invalid| panic!("epoch {epoch} could not close: {invalid:?}"));
        assert_eq!(end.total(), total, "coins were made or lost");
        assert_eq!(end.overdrawn(), None);

        // Applied in any order its accounts' numbers allow, the epoch ends
        // the same.
        for _ in 0..2 {
            self.random.shuffle(&mut orders);
            let mut state = self.start.clone();
            let mut waiting: VecDeque<&Order> = orders.iter().copied().collect();
            while let Some(order) = waiting.pop_front() {
                if state.apply(order).is_err() {
                    waiting.push_back(order);
                }
            }
            assert_eq!((state.total(), state.overdrawn()), (total, None));
            state.refund_expired(epoch);
            assert_eq!(state.root(), end.root(), "the order of applying mattered in epoch {epoch}");
        }

        // Everyone moves on. Promises still bind, and orders whose
        // certificate the checkpoint left out are to be voted for again.
        let snapshot = end.snapshot();
        let mut left_out: BTreeMap<u32, Vec<Signed>> = BTreeMap::new();
        for (at, (account, order)) in self.certified.iter().enumerate() {
            if !holds.contains(&at) {
                left_out.entry(*account).or_default().push((order.clone(), SignedBy::Key(key(*account, order.seq))));
            }
        }
        for (account, orders) in left_out {
            self.count("certificate left out");
            let queue = self.unfinished.entry(account).or_default();
            for signed in orders.into_iter().rev() {
                assert!(signed.0.seq >= end.seq(&signed.0.from));
                queue.push_front(signed);
            }
        }
        let certified = std::mem::take(&mut self.certified);
        let next = epoch + 1;
        let state = self.begin(&snapshot, next);
        assert_eq!(state.root(), end.root());
        for seat in &mut self.seats {
            for at in seat.log.drain(..) {
                let (account, order) = &certified[at];
                seat.promised.insert((*account, order.seq), order.digest(&Hash32([0; 32])));
            }
            seat.promised.retain(|(account, seq), _| *seq >= end.seq(&id(*account)));
            seat.state = state.clone();
            for ((account, seq), digest) in &seat.promised {
                seat.state.restore_lock(id(*account), *seq, *digest);
            }
        }
        self.start = state;
        self.committee = self.committee.following(self.committee.members().to_vec());
        self.look_for_the_stuck();
    }

    fn begin(&self, snapshot: &[u8], epoch: u64) -> State {
        let mut state = State::from_snapshot(snapshot, FEE).unwrap();
        state.set_epoch(epoch);
        state.set_sales_from(0);
        state
    }

    /// Every validator now holds the same state. What it refuses here of the
    /// orders already signed says who can be stuck, and why.
    fn look_for_the_stuck(&mut self) {
        let mut stuck = Vec::new();
        for (account, queue) in &self.unfinished {
            let Some(signed) = queue.front() else { continue };
            let Some(reason) = refusal(&self.start, signed) else { continue };
            if *account <= SELLERS {
                // The coins it counted on are in a certificate that was left
                // out too, and come when that has its votes again.
                assert!(matches!(reason, Reject::InsufficientFunds { .. }), "a seller is stuck: {reason:?} {:?}", signed.0.kind);
                if let Kind::Withdraw { seq } = signed.0.kind {
                    let sale = self.start.sale(&id(*account), seq);
                    assert!(sale.is_none_or(|sale| sale.withdrawn), "a sale that is there can always be withdrawn");
                }
                continue;
            }
            let listing = self.listings.iter().find(|l| l.agent == *account);
            let honest = listing.is_some_and(|l| !l.wild);
            if honest {
                // The sale is over or nearly so: whatever is left goes back
                // to the seller, and the agent has nothing more to do.
                let sale = listing.and_then(|l| self.start.sale(&id(l.seller), l.seq));
                let over = matches!(reason, Reject::NoSuchSale | Reject::BadDeadline { .. }) || sale.is_some_and(|sale| sale.withdrawn);
                assert!(over, "an agent that asked for what there was is stuck: {reason:?}");
            }
            let name = format!("{reason:?}");
            let who = if honest { "honest agent" } else if self.listings.iter().any(|l| l.agent == *account) { "wild agent" } else { "claimer" };
            stuck.push((*account, format!("{who} stuck: {}", name.split([' ', '{']).next().unwrap())));
        }
        for (account, why) in stuck {
            // Its number is used up for good. For an agent that costs one
            // sale; nobody else is held up.
            self.unfinished.remove(&account);
            self.dead.insert(account);
            self.count(why);
        }
    }

    /// Every seller takes back all it still has for sale, with no agent's
    /// help, and gets it.
    fn wind_up(&mut self) {
        for _ in 0..16 {
            for seller in 1..=SELLERS {
                for seat in 0..VALIDATORS {
                    for at in 0..self.certified.len() {
                        self.deliver(seat, at);
                    }
                }
                self.submit(seller);
                let state = self.seats[0].state.clone();
                let listed = state.sales_of(&id(seller));
                if let Some((seq, _, _)) = listed.iter().find(|(_, sale, _)| !sale.withdrawn)
                    && self.free(seller)
                {
                    self.sign(seller, Kind::Withdraw { seq: *seq }, seller, 0);
                }
            }
            self.close();
        }
        for seller in 1..=SELLERS {
            assert!(self.start.sales_of(&id(seller)).is_empty(), "coins are still for sale");
        }
        assert_eq!((self.start.on_sale(), self.start.escrowed()), (0, 0));
    }
}

/// Everyone at once, on validators that each hear of it all in an order of
/// their own. Whatever a quorum votes for, the epoch closes, every validator
/// ends in the same state, and no coin is made or lost.
#[test]
fn however_orders_cross_every_validator_ends_the_same() {
    let began = std::time::Instant::now();
    let mut seen: BTreeMap<String, u64> = BTreeMap::new();
    let mut worlds = 0;
    while worlds < 400 && (worlds < 60 || began.elapsed().as_secs() < 12) {
        let mut world = World::new(worlds);
        for _ in 0..10 {
            for _ in 0..60 {
                world.act();
            }
            world.close();
        }
        world.wind_up();
        for (what, count) in world.seen {
            *seen.entry(what).or_insert(0) += count;
        }
        worlds += 1;
    }
    println!("{worlds} networks in {:.1?}", began.elapsed());
    for (what, count) in &seen {
        println!("{count:>7} {what}");
    }
    // The runs must have reached each of the cases that matter.
    for what in ["Sell", "Part", "Return", "Withdraw", "Claim", "Payment"] {
        assert!(seen.get(&format!("certified {what}")).is_some_and(|count| *count > 100), "{what}");
    }
    assert!(seen["certificate left out"] > 50 && seen["agent signed twice"] > 20);
}
