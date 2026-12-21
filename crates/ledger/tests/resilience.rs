//! Keeping the network going when validators go down: a validator that
//! stops signing leaves the vote, no staked validator holds more than an
//! eighth, and the launch seats wait for steady validators before leaving.
//! Run with `--nocapture` to see the weights.

use orien_crypto::Hash32;
use orien_crypto::keytree::KeyTree;
use orien_ledger::attendance::{self, MISSES_OUT, SIGNS_BACK, STEADY_CHECKPOINTS, Who};
use orien_ledger::close::{self, Pin, Statement};
use orien_ledger::{
    Accepted, Allocation, Committee, Fees, Genesis, Kind, Member, Order, SignedBy, State, Validator, ValidatorInfo,
    address, stake_proof_item,
};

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

fn tree(n: u8) -> KeyTree {
    KeyTree::generate([n; 32], 2)
}

fn validator(n: u8) -> Validator {
    Validator { root: tree(n).root(), height: 2, address: format!("100.64.1.{n}:7001") }
}

/// A network like the live one: four launch seats sharing three million of
/// weight, staking behind validators open from the start, and the rules
/// for validators going down from `from`.
fn genesis(from: Option<u64>, balances: &[(u8, u64)]) -> Genesis {
    let seats = (1..=4u8)
        .map(|n| ValidatorInfo {
            name: format!("seat-{n}"),
            root: tree(100 + n).root(),
            height: 2,
            stake: 750_000,
            address: format!("100.64.0.{n}:7001"),
        })
        .collect();
    let mut genesis = Genesis::new("resilience", seats, Vec::new());
    genesis.fee = Fees::NONE;
    genesis.min_stake = 10_000;
    genesis.delegation_from = Some(0);
    genesis.resilience_from = from;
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

fn stake(network: &Hash32, from: u8, seq: u64, amount: u64) -> Order {
    let named = validator(from);
    let item = stake_proof_item(network, &id(from), &named.address);
    order(Kind::Stake { proof: tree(from).sign_with_leaf(0, item.as_bytes()), validator: named }, from, seq, from, amount)
}

fn apply(state: &mut State, orders: &[Order]) {
    for order in orders {
        let account = (0..=255u8).find(|n| id(*n) == order.from).unwrap();
        let digest = order.digest(&Hash32([0; 32]));
        let accepted = state.check_order(order, digest, &SignedBy::Key(key(account, order.seq)));
        assert_eq!(accepted, Ok(Accepted::Fresh), "{:?}", order.kind);
        state.apply(order).unwrap();
    }
}

fn statement(epoch: u64, validator: u16) -> Statement {
    Statement {
        epoch,
        validator,
        log: Pin::start(epoch),
        evidence: Vec::new(),
        next_key: None,
        cheats: Vec::new(),
        shares: Default::default(),
        release: None,
    }
}

/// Closes an epoch in which `orders` went final, with statements from the
/// validators in `signers` (by place), as every validator would.
fn close(committee: &Committee, begun: &State, signers: &[u16], orders: &[Order]) -> (Committee, State) {
    let mut working = begun.clone();
    working.set_epoch(committee.epoch());
    apply(&mut working, orders);
    let orders: Vec<&Order> = orders.iter().collect();
    let made: Vec<Statement> = signers.iter().map(|place| statement(committee.epoch(), *place)).collect();
    let statements: Vec<&Statement> = made.iter().collect();
    let moment = close::Moment { previous: *committee.network(), time: 0 };
    let mut end = close::outcome_checked(committee, begun, moment, &orders, &statements).unwrap();
    let members = close::next_validators(committee, &statements, &end);
    end.set_delegation_from(begun.delegation_from());
    (committee.following(members), end)
}

/// Every validator's place.
fn everyone(committee: &Committee) -> Vec<u16> {
    (0..committee.members().len() as u16).collect()
}

/// Every validator's place but those of `away`, by label.
fn all_but(committee: &Committee, away: &[u8]) -> Vec<u16> {
    let members = committee.members();
    (0..members.len() as u16).filter(|place| !away.contains(&label(&members[*place as usize]))).collect()
}

/// Who a member is: the number of the account that staked for it, or for a
/// launch seat 101 onwards.
fn label(member: &Member) -> u8 {
    match member.account {
        Some(account) => (0..=255).find(|n| id(*n) == account).unwrap(),
        None => 101 + member.seat.unwrap() as u8,
    }
}

fn place(committee: &Committee, who: u8) -> u16 {
    committee.members().iter().position(|member| label(member) == who).unwrap() as u16
}

fn share(committee: &Committee, who: u8) -> f64 {
    committee.stake_of(place(committee, who)) as f64 / committee.total_stake() as f64
}

fn show(committee: &Committee, what: &str) {
    let named: Vec<String> = committee
        .members()
        .iter()
        .map(|member| format!("{} {:.1}%", label(member), 100.0 * member.stake as f64 / committee.total_stake() as f64))
        .collect();
    println!("epoch {:>4} {what:<40} {}", committee.epoch(), named.join(", "));
}

/// Whether the validators labelled `up` alone hold more than two thirds.
fn can_close(committee: &Committee, up: &[u8]) -> bool {
    let weight: u64 = committee.members().iter().filter(|member| up.contains(&label(member))).map(|member| member.stake).sum();
    committee.has_quorum(weight)
}

/// Today's live network: four seats, and two outside validators near 7%
/// and 2.5% of the vote. Returns it after the epoch in which they staked.
fn today(from: Option<u64>) -> (Genesis, Committee, State) {
    let genesis = genesis(from, &[(1, 210_000), (2, 75_000)]);
    let network = genesis.id();
    let (committee, state) = start(&genesis);
    let stakes = [stake(&network, 1, 0, 210_000), stake(&network, 2, 0, 75_000)];
    let (committee, state) = close(&committee, &state, &everyone(&committee), &stakes);
    (genesis, committee, state)
}

#[test]
fn before_its_epoch_nothing_changes() {
    let (_, mut old, mut old_state) = today(None);
    let (_, mut new, mut new_state) = today(Some(u64::MAX));
    // The same network with the rules from epoch 6, as a newer release
    // would see it.
    new = new.with_resilience_from(6);
    for epoch in 1..6 {
        assert_eq!(old.epoch(), epoch);
        // Seat 1 is away throughout: under the old rules it keeps its vote.
        let (a, b) = (all_but(&old, &[101]), all_but(&new, &[101]));
        (old, old_state) = close(&old, &old_state, &a, &[]);
        (new, new_state) = close(&new, &new_state, &b, &[]);
        assert_eq!(old.members(), new.members(), "epoch {epoch}");
        assert_eq!(old_state.root(), new_state.root(), "epoch {epoch}");
        assert_eq!(old_state.snapshot(), new_state.snapshot(), "epoch {epoch}");
        assert!(new_state.attendance().is_empty());
    }
    // From epoch 6 on, the newer release counts who signed. Its state root
    // differs from then on, which is where an older release stops agreeing.
    (old, old_state) = close(&old, &old_state, &all_but(&old, &[101]), &[]);
    (new, new_state) = close(&new, &new_state, &all_but(&new, &[101]), &[]);
    assert_eq!(old.members(), new.members(), "one miss changes no weight");
    assert_ne!(old_state.root(), new_state.root());
    assert_eq!(new_state.attendance().len(), 6);
}

#[test]
fn todays_weights_are_left_as_they_are() {
    let (_, committee, state) = today(Some(0));
    show(&committee, "today");
    let seat = share(&committee, 101);
    assert!((seat - 0.2262).abs() < 0.001, "{seat}");
    assert!((share(&committee, 1) - 0.07).abs() < 0.001);
    assert!((share(&committee, 2) - 0.025).abs() < 0.001);
    // With everyone signing, the rules change nothing.
    let (_, old, _) = today(None);
    let (next, _) = close(&committee, &state, &everyone(&committee), &[]);
    assert_eq!(next.members(), committee.members());
    assert_eq!(next.members(), old.members());
}

#[test]
fn a_validator_that_stops_signing_leaves_the_vote_after_six_and_comes_back_after_six() {
    let (_, mut committee, mut state) = today(Some(0));
    let full = committee.stake_of(place(&committee, 2));
    for missed in 1..=MISSES_OUT {
        (committee, state) = close(&committee, &state, &all_but(&committee, &[2]), &[]);
        let weight = committee.stake_of(place(&committee, 2));
        match missed < MISSES_OUT {
            true => assert_eq!(weight, full, "out after {missed}"),
            false => assert_eq!(weight, attendance::OUT_WEIGHT),
        }
    }
    show(&committee, "validator 2 away for six");
    // It keeps its place, so it can sign its way back.
    assert!(committee.members().iter().any(|member| label(member) == 2));
    for signed in 1..=SIGNS_BACK {
        (committee, state) = close(&committee, &state, &everyone(&committee), &[]);
        let weight = committee.stake_of(place(&committee, 2));
        match signed < SIGNS_BACK {
            true => assert_eq!(weight, attendance::OUT_WEIGHT, "back after {signed}"),
            false => assert_eq!(weight, full),
        }
    }
    show(&committee, "back after six");
}

#[test]
fn a_seat_that_goes_down_leaves_the_vote_and_a_second_seat_down_no_longer_stops_the_network() {
    let (_, mut committee, mut state) = today(Some(0));
    let (old, mut old_state) = (today(None).1, today(None).2);
    let mut old = old;
    // Seat 1 goes down: the other three seats and the outside validators
    // still hold 77% of the vote, so checkpoints go on.
    assert!(can_close(&committee, &[102, 103, 104, 1, 2]));
    for _ in 0..MISSES_OUT {
        (committee, state) = close(&committee, &state, &all_but(&committee, &[101]), &[]);
        (old, old_state) = close(&old, &old_state, &all_but(&old, &[101]), &[]);
    }
    show(&committee, "seat 1 down for six checkpoints");
    show(&old, "the same, under the old rules");
    // Under the old rules seat 1 still counts, and a second seat going down
    // stops the network: 55% is not more than two thirds.
    assert!(!can_close(&old, &[103, 104, 1, 2]));
    // Under the new rules seat 1 has left the vote, and 71% can go on.
    assert!(can_close(&committee, &[103, 104, 1, 2]));
    let mut down = committee.clone();
    for _ in 0..MISSES_OUT {
        (down, state) = close(&down, &state, &all_but(&down, &[101, 102]), &[]);
    }
    show(&down, "then seat 2 down for six as well");
    // And once seat 2 has left too, a seat and an outside validator are
    // all that remain to be lost before nothing more can be: the network
    // ran on throughout.
    assert!(can_close(&down, &[103, 104, 1, 2]));
    assert!(can_close(&down, &[103, 104, 1]));
}

#[test]
fn no_staked_validator_votes_with_more_than_an_eighth() {
    let genesis = genesis(Some(0), &[(1, 900_000), (2, 75_000)]);
    let network = genesis.id();
    let (committee, state) = start(&genesis);
    let stakes = [stake(&network, 1, 0, 900_000), stake(&network, 2, 0, 75_000)];
    let (committee, _) = close(&committee, &state, &everyone(&committee), &stakes);
    show(&committee, "a 900,000 stake");
    assert!(share(&committee, 1) <= 0.125, "{}", share(&committee, 1));
    assert!(share(&committee, 1) > 0.124);
    // Its weight for pay is cut alike, its own coins untouched.
    assert_eq!(state.account(&id(1)).map_or(0, |a| a.balance), 900_000);
    // The seats keep their faded weights; only shares moved.
    let seat = committee.stake_of(place(&committee, 101));
    assert_eq!(seat, (3_000_000 - 900_000 - 75_000) / 4);

    // Under the old rules the same stake held 30%.
    let mut old = genesis.clone();
    old.resilience_from = None;
    let network = old.id();
    let (committee, state) = start(&old);
    let stakes = [stake(&network, 1, 0, 900_000), stake(&network, 2, 0, 75_000)];
    let (committee, _) = close(&committee, &state, &everyone(&committee), &stakes);
    assert!((share(&committee, 1) - 0.3).abs() < 0.001);
}

#[test]
fn the_seats_wait_for_ten_steady_validators_and_never_drop_below_an_eighth_meanwhile() {
    // Twelve outside validators with 300,000 each: 3.6 million, more than
    // the seats weighed at launch, which used to send them away at once.
    let balances: Vec<(u8, u64)> = (1..=12).map(|n| (n, 300_000)).collect();
    let genesis = genesis(Some(0), &balances);
    let network = genesis.id();
    let (committee, state) = start(&genesis);
    let stakes: Vec<Order> = (1..=12).map(|n| stake(&network, n, 0, 300_000)).collect();
    let (mut committee, mut state) = close(&committee, &state, &everyone(&committee), &stakes);
    show(&committee, "real stake past three million");
    assert_eq!(committee.members().iter().filter(|member| member.seat.is_some()).count(), 4);
    for seat in 101..=104 {
        assert!(share(&committee, seat) >= 0.125, "seat {seat}: {}", share(&committee, seat));
    }
    for staker in 1..=12 {
        assert!(share(&committee, staker) <= 0.125);
    }
    // Together the seats can stop a checkpoint, and cannot make one alone.
    assert!(!can_close(&committee, &(1..=12).collect::<Vec<u8>>()));
    assert!(!can_close(&committee, &[101, 102, 103, 104]));

    // Two of them sign only now and then: ten are steady.
    let mut epochs = 1;
    loop {
        let flaky: &[u8] = if epochs % 3 == 0 { &[] } else { &[11, 12] };
        (committee, state) = close(&committee, &state, &all_but(&committee, flaky), &[]);
        epochs += 1;
        let seats = committee.members().iter().filter(|member| member.seat.is_some()).count();
        let steady = state
            .attendance()
            .iter()
            .filter(|(who, record)| matches!(who, Who::Staked(_)) && record.steady_since.is_some())
            .count();
        if seats == 0 {
            println!("the seats left after {epochs} checkpoints, with {steady} steady validators");
            // 24 to show a full window of signing, then 720 of being steady.
            assert_eq!(epochs, 1 + 23 + STEADY_CHECKPOINTS);
            break;
        }
        assert!(epochs < 1_000, "the seats never left");
    }
    show(&committee, "the seats have left");
    for staker in 1..=12 {
        assert!(share(&committee, staker) <= 0.125);
    }
}

#[test]
fn the_seats_stay_while_fewer_than_ten_are_steady() {
    let balances: Vec<(u8, u64)> = (1..=9).map(|n| (n, 400_000)).collect();
    let genesis = genesis(Some(0), &balances);
    let network = genesis.id();
    let (committee, state) = start(&genesis);
    let stakes: Vec<Order> = (1..=9).map(|n| stake(&network, n, 0, 400_000)).collect();
    let (mut committee, mut state) = close(&committee, &state, &everyone(&committee), &stakes);
    for _ in 0..800 {
        (committee, state) = close(&committee, &state, &everyone(&committee), &[]);
    }
    show(&committee, "nine steady validators, 800 checkpoints on");
    assert_eq!(committee.members().iter().filter(|member| member.seat.is_some()).count(), 4);
    assert_eq!(state.attendance().values().filter(|record| record.steady_since.is_some()).count(), 13);
}

#[test]
fn a_validator_that_leaves_the_list_starts_afresh() {
    let (genesis, mut committee, mut state) = today(Some(0));
    let network = genesis.id();
    let _ = network;
    for _ in 0..3 {
        (committee, state) = close(&committee, &state, &all_but(&committee, &[2]), &[]);
    }
    assert_eq!(state.attendance()[&Who::Staked(id(2))].missed_in_a_row(), 3);
    let unstake = order(Kind::Unstake, 2, 1, 2, 75_000);
    (committee, state) = close(&committee, &state, &everyone(&committee), &[unstake]);
    assert!(committee.members().iter().all(|member| label(member) != 2));
    (_, state) = close(&committee, &state, &everyone(&committee), &[]);
    assert!(!state.attendance().contains_key(&Who::Staked(id(2))));
}

#[test]
fn a_state_with_attendance_reads_back_from_its_snapshot() {
    let (_, mut committee, mut state) = today(Some(0));
    for _ in 0..3 {
        (committee, state) = close(&committee, &state, &all_but(&committee, &[101]), &[]);
    }
    assert!(!state.attendance().is_empty());
    let back = State::from_snapshot(&state.snapshot(), Fees::NONE).unwrap();
    assert_eq!(back.root(), state.root());
    assert_eq!(back.attendance(), state.attendance());
}
