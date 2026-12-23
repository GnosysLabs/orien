//! Upgrading the network without waiting for validators that don't: each
//! statement names the release its validator runs, a release that changes
//! the rules announces the epoch it changes them at with a notice signed by
//! the release key, and at the checkpoint before that epoch the validators
//! still on an older release leave the vote. Run with `--nocapture` to see
//! the weights.

use borsh::{BorshDeserialize, BorshSerialize};
use orien_crypto::keytree::KeyTree;
use orien_crypto::{Hash32, Tag, hash, merkle};
use orien_ledger::attendance::{self, MISSES_OUT, SIGNS_BACK, Who};
use orien_ledger::close::{self, Cheat, Checkpoint, NextKey, Pin, Proposal, Share, Shares, Signed, Statement};
use orien_ledger::versions::{MOST_NOTICES, Notice, Release, ReleaseKey, Version};
use orien_ledger::{
    Accepted, Allocation, Committee, Fees, Genesis, Kind, Member, Order, Signature, SignedBy, SignedOrder, State,
    Validator, ValidatorInfo, Vote, address, stake_proof_item,
};
use std::collections::BTreeMap;

const V1: Version = Version::new(1, 0, 0);
const V2: Version = Version::new(2, 0, 0);
const V3: Version = Version::new(3, 0, 0);

/// The epoch the upgrade in most of these tests begins at.
const U: u64 = 5;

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

/// The key that signs this network's notices.
fn release_tree() -> KeyTree {
    KeyTree::generate([77; 32], 4)
}

fn release_key() -> ReleaseKey {
    ReleaseKey { root: release_tree().root(), height: 4 }
}

/// A network like the live one: four launch seats sharing three million of
/// weight, a quarter each, staking open from the start, the rules for
/// validators going down on, releases noted from `from`, and `key` signing
/// notices of upgrades.
fn genesis(from: Option<u64>, key: Option<ReleaseKey>, balances: &[(u8, u64)]) -> Genesis {
    let seats = (1..=4u8)
        .map(|n| ValidatorInfo {
            name: format!("seat-{n}"),
            root: tree(100 + n).root(),
            height: 2,
            stake: 750_000,
            address: format!("100.64.0.{n}:7001"),
        })
        .collect();
    let mut genesis = Genesis::new("versions", seats, Vec::new());
    genesis.fee = Fees::NONE;
    genesis.min_stake = 10_000;
    genesis.delegation_from = Some(0);
    genesis.resilience_from = Some(0);
    genesis.versions_from = from;
    genesis.release_key = key;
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

/// A validator on `version` that knows of `notices`.
fn runs(version: Version, notices: Vec<Notice>) -> Release {
    Release { version, notices }
}

/// What every validator says: nothing.
fn nothing(_: u8) -> Option<Release> {
    None
}

/// The statements of the validators in `signers` (by place), each naming
/// the release `says` gives for it by label. As a node makes them: naming
/// one only once the network notes releases.
fn statements(committee: &Committee, signers: &[u16], says: &dyn Fn(u8) -> Option<Release>) -> Vec<Statement> {
    let epoch = committee.epoch();
    signers
        .iter()
        .map(|place| Statement {
            epoch,
            validator: *place,
            log: Pin::start(epoch),
            evidence: Vec::new(),
            next_key: None,
            cheats: Vec::new(),
            shares: Default::default(),
            release: if committee.versioned() { says(label(&committee.members()[*place as usize])) } else { None },
        })
        .collect()
}

/// Closes an epoch in which `orders` went final, with statements from the
/// validators in `signers` (by place) naming what `says` gives, as every
/// validator would.
fn close(
    committee: &Committee,
    begun: &State,
    signers: &[u16],
    orders: &[Order],
    says: &dyn Fn(u8) -> Option<Release>,
) -> (Committee, State) {
    let mut working = begun.clone();
    working.set_epoch(committee.epoch());
    apply(&mut working, orders);
    let orders: Vec<&Order> = orders.iter().collect();
    let made = statements(committee, signers, says);
    let statements: Vec<&Statement> = made.iter().collect();
    let moment = close::Moment { previous: *committee.network(), time: 0 };
    let mut end = close::outcome_checked(committee, begun, moment, &orders, &statements).unwrap();
    let members = close::next_validators(committee, &statements, &end);
    end.set_delegation_from(begun.delegation_from());
    (committee.following(members), end)
}

/// Closes `epochs` epochs in a row with everyone signing, each naming what
/// `says` gives.
fn run(
    mut committee: Committee,
    mut state: State,
    epochs: u64,
    says: &dyn Fn(u8) -> Option<Release>,
) -> (Committee, State) {
    for _ in 0..epochs {
        (committee, state) = close(&committee, &state, &everyone(&committee), &[], says);
    }
    (committee, state)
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

fn weight(committee: &Committee, who: u8) -> u64 {
    committee.stake_of(place(committee, who))
}

/// The record's key for the validator labelled `who`.
fn whose(who: u8) -> Who {
    if who > 100 { Who::Seat((who - 101) as u16) } else { Who::Staked(id(who)) }
}

/// The release the validator labelled `who` last named, as the state keeps it.
fn named(state: &State, who: u8) -> Option<Version> {
    state.versions().named.get(&whose(who)).copied()
}

fn show(committee: &Committee, what: &str) {
    let named: Vec<String> = committee
        .members()
        .iter()
        .map(|member| format!("{} {:.1}%", label(member), 100.0 * member.stake as f64 / committee.total_stake() as f64))
        .collect();
    println!("epoch {:>4} {what:<44} {}", committee.epoch(), named.join(", "));
}

/// Whether the validators labelled `up` alone hold more than two thirds.
fn can_close(committee: &Committee, up: &[u8]) -> bool {
    let weight: u64 = committee.members().iter().filter(|member| up.contains(&label(member))).map(|member| member.stake).sum();
    committee.has_quorum(weight)
}

/// Seats 1 and 2 run 2.0.0 and carry `notices`; seats 3 and 4 still run
/// 1.0.0 and know of none.
fn split(notices: &[Notice]) -> impl Fn(u8) -> Option<Release> + use<> {
    let notices = notices.to_vec();
    move |who| match who {
        101 | 102 => Some(runs(V2, notices.clone())),
        _ => Some(runs(V1, vec![])),
    }
}

/// A network of four seats that notes releases from the start, closed up
/// to the epoch `U`, with seats 1 and 2 on 2.0.0 carrying `notices`
/// throughout and seats 3 and 4 on 1.0.0. Returns the validators of `U`.
fn upgrade(genesis: &Genesis, notices: &[Notice]) -> (Committee, State) {
    let (committee, state) = start(genesis);
    run(committee, state, U, &split(notices))
}

fn nobody_left(committee: &Committee) -> bool {
    committee.members().iter().all(|member| member.stake == 750_000)
}

/// A validator's signature on `item` in this epoch, with one-time key
/// `leaf` of the seat labelled `who`.
fn sign(committee: &Committee, who: u8, leaf: u32, item: Hash32) -> Vote {
    let batch = merkle::Tree::build(&[item]);
    let message = committee.batch_message(&batch.root());
    Vote { validator: place(committee, who), batch_path: batch.path(0), signature: tree(who).sign_with_leaf(leaf, message.as_bytes()) }
}

fn signed(committee: &Committee, statement: Statement, leaf: u32) -> Signed<Statement> {
    let who = label(&committee.members()[statement.validator as usize]);
    let proof = sign(committee, who, leaf, statement.digest(committee.network()));
    Signed { body: statement, proof }
}

#[test]
fn before_its_epoch_nothing_changes() {
    let genesis = genesis(None, Some(release_key()), &[]);
    let network = genesis.id();
    let (mut old, mut old_state) = start(&genesis);
    // The same network noting releases from epoch 6, as a newer release
    // would see it. Its validators run 2.0.0 and announce it for epoch 9.
    let (new, mut new_state) = start(&genesis);
    let mut new = new.with_versions_from(6);
    let notice = Notice::sign(&release_tree(), 0, &network, 9, V2);
    let says = |_: u8| Some(runs(V2, vec![notice.clone()]));
    for epoch in 0..6 {
        assert_eq!(old.epoch(), epoch);
        // Seat 1 is away throughout, so attendance is kept alike in both.
        let (a, b) = (all_but(&old, &[101]), all_but(&new, &[101]));
        let digests = |made: Vec<Statement>| made.iter().map(|s| s.digest(&network)).collect::<Vec<_>>();
        assert_eq!(digests(statements(&old, &a, &nothing)), digests(statements(&new, &b, &says)), "epoch {epoch}");
        (old, old_state) = close(&old, &old_state, &a, &[], &nothing);
        (new, new_state) = close(&new, &new_state, &b, &[], &says);
        assert_eq!(old.members(), new.members(), "epoch {epoch}");
        assert_eq!(old_state.root(), new_state.root(), "epoch {epoch}");
        assert_eq!(old_state.snapshot(), new_state.snapshot(), "epoch {epoch}");
        assert!(new_state.versions().is_empty());
    }
    // From epoch 6 on, the newer release names its release in its
    // statements and notes them at the checkpoint. Its statements and its
    // state root differ from then on, which is where an older release stops
    // agreeing.
    let (a, b) = (all_but(&old, &[101]), all_but(&new, &[101]));
    let (one, other) = (statements(&old, &a, &nothing), statements(&new, &b, &says));
    assert_ne!(one[0].digest(&network), other[0].digest(&network));
    (old, old_state) = close(&old, &old_state, &a, &[], &nothing);
    (new, new_state) = close(&new, &new_state, &b, &[], &says);
    assert_eq!(old.members(), new.members(), "nothing has begun, so no weight changes");
    assert_ne!(old_state.root(), new_state.root());
    assert!(old_state.versions().is_empty());
    // Seat 1 named nothing, so only three are recorded.
    assert_eq!(new_state.versions().named.len(), 3);
    assert_eq!(named(&new_state, 101), None);
    assert_eq!(named(&new_state, 102), Some(V2));
    assert_eq!(new_state.versions().coming, BTreeMap::from([(9, V2)]));
    assert_eq!(new_state.versions().needed, None);
}

/// A statement as validators wrote it before releases were named.
#[derive(BorshSerialize, BorshDeserialize)]
struct OldStatement {
    epoch: u64,
    validator: u16,
    log: Pin,
    evidence: Vec<(SignedOrder, SignedOrder)>,
    next_key: Option<NextKey>,
    cheats: Vec<Cheat>,
    shares: Shares,
}

fn old(statement: &Statement) -> OldStatement {
    OldStatement {
        epoch: statement.epoch,
        validator: statement.validator,
        log: statement.log,
        evidence: statement.evidence.clone(),
        next_key: statement.next_key,
        cheats: statement.cheats.clone(),
        shares: statement.shares.clone(),
    }
}

/// A statement with something in every field but its release.
fn full_statement() -> Statement {
    let mut log = Pin::start(7);
    log.add(&Hash32([5; 32]));
    let signed_order = |seq: u64| {
        let order = order(Kind::Payment, 1, seq, 2, 10);
        let signature = Signature::Spare(tree(1).sign_with_leaf(seq as u32, order.digest(&Hash32([0; 32])).as_bytes()));
        SignedOrder { order, signature }
    };
    let reused = |leaf: u32, item: Hash32| (item, tree(2).sign_with_leaf(leaf, item.as_bytes()));
    Statement {
        epoch: 7,
        validator: 2,
        log,
        evidence: vec![(signed_order(0), signed_order(1))],
        next_key: None,
        cheats: vec![Cheat::KeyReuse { one: reused(0, Hash32([1; 32])), other: reused(0, Hash32([2; 32])) }],
        shares: [Share { account: Hash32([3; 32]), nonce: 4 }, Share { account: Hash32([3; 32]), nonce: 9 }]
            .into_iter()
            .collect(),
        release: None,
    }
}

#[test]
fn a_statement_naming_no_release_is_written_exactly_as_before_and_one_naming_one_only_reads_on_a_new_release() {
    let network = Hash32([8; 32]);
    let notices: Vec<Notice> =
        (0..MOST_NOTICES as u32).map(|leaf| Notice::sign(&release_tree(), leaf, &network, 20 + leaf as u64, V2)).collect();
    for next_key in [None, Some(NextKey { root: Hash32([6; 32]), height: 3 })] {
        // With no release, the bytes, and so the digest, are those of before.
        let statement = Statement { next_key, ..full_statement() };
        let bytes = borsh::to_vec(&statement).unwrap();
        assert_eq!(bytes, borsh::to_vec(&old(&statement)).unwrap());
        assert_eq!(statement.digest(&network), hash(Tag::Statement, &[network.as_bytes(), &bytes]));
        assert_eq!(borsh::from_slice::<Statement>(&bytes).unwrap(), statement);
        assert!(borsh::from_slice::<OldStatement>(&bytes).is_ok());

        for release in [runs(V2, vec![]), runs(V1, notices[..1].to_vec()), runs(V2, notices.clone())] {
            let named = Statement { release: Some(release), ..statement.clone() };
            let bytes = borsh::to_vec(&named).unwrap();
            // A validator built before cannot read it, and drops it.
            assert!(borsh::from_slice::<OldStatement>(&bytes).is_err());
            // A newer one reads it whole.
            assert_eq!(borsh::from_slice::<Statement>(&bytes).unwrap(), named);
            assert_ne!(named.digest(&network), statement.digest(&network));
        }
    }

    // The byte that says whether a next key follows takes 0 to 3 and
    // nothing else.
    let statement = Statement { release: Some(runs(V2, vec![])), ..full_statement() };
    let mut bytes = borsh::to_vec(&statement).unwrap();
    let mark = borsh::to_vec(&(statement.epoch, statement.validator, statement.log, &statement.evidence)).unwrap().len();
    assert_eq!(bytes[mark], 2);
    bytes[mark] = 4;
    assert!(borsh::from_slice::<Statement>(&bytes).is_err());
}

#[test]
fn a_proposal_carries_the_releases_its_statements_name() {
    let genesis = genesis(Some(0), Some(release_key()), &[]);
    let network = genesis.id();
    let (committee, _) = start(&genesis);
    let notice = Notice::sign(&release_tree(), 0, &network, U, V2);
    let shares = |n: u64| -> Shares { (0..3).map(|k| Share { account: Hash32([1 + (k % 2) as u8; 32]), nonce: n + k }).collect() };
    // Two name their release with the notice, one names its release and
    // its next key, and one names none.
    let releases = [Some(runs(V2, vec![notice.clone()])), Some(runs(V2, vec![notice])), Some(runs(V1, vec![])), None];
    let made: Vec<Signed<Statement>> = (0..4u16)
        .map(|v| {
            let statement = Statement {
                epoch: 0,
                validator: v,
                log: Pin::start(0),
                evidence: Vec::new(),
                next_key: (v == 2).then_some(NextKey { root: Hash32([6; 32]), height: 3 }),
                cheats: Vec::new(),
                shares: shares(v as u64),
                release: releases[v as usize].clone(),
            };
            signed(&committee, statement, 0)
        })
        .collect();
    let checkpoint = Checkpoint {
        epoch: 0,
        previous: network,
        time: 1,
        state: Hash32([3; 32]),
        payments: 0,
        merged: made.iter().map(|s| (s.body.validator, s.body.digest(&network))).collect(),
        validators: committee.members().to_vec(),
        released: 0,
        target: 1,
    };
    let proposal = Proposal { round: 1, checkpoint, valid_round: None, backers: Vec::new(), statements: made };
    let back: Proposal = borsh::from_slice(&borsh::to_vec(&proposal).unwrap()).unwrap();
    assert_eq!(back, proposal);
    for statement in &back.statements {
        assert!(close::verify_statement(&committee, statement));
    }
}

#[test]
fn a_statement_naming_its_release_is_refused_before_the_network_notes_releases_and_with_too_many_notices() {
    let genesis = genesis(None, Some(release_key()), &[]);
    let network = genesis.id();
    let (before, _) = start(&genesis);
    let after = before.with_versions_from(0);
    let notices: Vec<Notice> =
        (0..=MOST_NOTICES as u32).map(|leaf| Notice::sign(&release_tree(), leaf, &network, 10, V2)).collect();
    let with = |release: Option<Release>| Statement { release, ..statements(&before, &[1], &nothing).remove(0) };

    let plain = with(None);
    let named = with(Some(runs(V2, notices[..MOST_NOTICES].to_vec())));
    let crowded = with(Some(runs(V2, notices)));
    // Before, only a statement naming nothing is taken.
    assert!(close::verify_statement(&before, &signed(&before, plain.clone(), 0)));
    assert!(!close::verify_statement(&before, &signed(&before, named.clone(), 1)));
    // From then on, one naming its release is taken too, unless it carries
    // more than the most notices.
    assert!(close::verify_statement(&after, &signed(&after, plain, 0)));
    assert!(close::verify_statement(&after, &signed(&after, named, 1)));
    assert!(!close::verify_statement(&after, &signed(&after, crowded, 2)));
}

#[test]
fn each_validators_latest_release_is_kept_and_one_no_longer_in_the_list_loses_its_entry() {
    let genesis = genesis(Some(0), Some(release_key()), &[(1, 210_000)]);
    let network = genesis.id();
    let (committee, state) = start(&genesis);
    let ladder = |version: Version| move |_: u8| Some(runs(version, vec![]));
    let (committee, state) =
        close(&committee, &state, &everyone(&committee), &[stake(&network, 1, 0, 210_000)], &ladder(V1));
    for seat in 101..=104 {
        assert_eq!(named(&state, seat), Some(V1));
    }
    // Validator 1 staked in that epoch: it named nothing in it.
    assert_eq!(named(&state, 1), None);
    assert!(committee.members().iter().any(|member| label(member) == 1));

    // Seat 1 moves to 1.1.0, seat 2 names nothing, seat 3 does not sign,
    // and validator 1 names 2.0.0.
    let says = |who: u8| match who {
        101 => Some(runs(Version::new(1, 1, 0), vec![])),
        102 => None,
        _ => Some(runs(V2, vec![])),
    };
    let (committee, state) = close(&committee, &state, &all_but(&committee, &[103]), &[], &says);
    assert_eq!(named(&state, 101), Some(Version::new(1, 1, 0)));
    assert_eq!(named(&state, 102), Some(V1), "naming nothing keeps the last");
    assert_eq!(named(&state, 103), Some(V1), "not signing keeps the last");
    assert_eq!(named(&state, 104), Some(V2));
    assert_eq!(named(&state, 1), Some(V2));

    // Validator 1 leaves the list: its entry goes at the checkpoint after.
    let unstake = order(Kind::Unstake, 1, 1, 1, 210_000);
    let (committee, state) = close(&committee, &state, &everyone(&committee), &[unstake], &ladder(V2));
    assert!(committee.members().iter().all(|member| label(member) != 1));
    assert_eq!(named(&state, 1), Some(V2));
    let (_, state) = close(&committee, &state, &everyone(&committee), &[], &ladder(V2));
    assert!(!state.versions().named.contains_key(&Who::Staked(id(1))));
    assert_eq!(state.versions().named.len(), 4);
}

#[test]
fn two_seats_behind_an_upgrade_leave_the_vote_at_the_checkpoint_before_it_and_the_other_two_carry_on() {
    let genesis = genesis(Some(0), Some(release_key()), &[]);
    let network = genesis.id();
    let (mut committee, mut state) = start(&genesis);
    // The same network as a release from before this one sees it.
    let (mut old, mut old_state) = (committee.with_versions_from(u64::MAX), state.clone());
    let notice = Notice::sign(&release_tree(), 0, &network, U, V2);
    let says = split(&[notice]);
    show(&committee, "four seats");
    for epoch in 0..U {
        (committee, state) = close(&committee, &state, &everyone(&committee), &[], &says);
        (old, old_state) = close(&old, &old_state, &everyone(&old), &[], &nothing);
        // The first checkpoint built from the notice notes it.
        if epoch == 0 {
            assert_eq!(state.versions().coming, BTreeMap::from([(U, V2)]));
            assert_eq!(state.versions().needed, None);
            assert_eq!(named(&state, 101), Some(V2));
            assert_eq!(named(&state, 103), Some(V1));
        }
        if epoch < U - 1 {
            assert!(nobody_left(&committee), "epoch {epoch}");
            assert_eq!(state.versions().coming, BTreeMap::from([(U, V2)]));
        }
        if epoch == U - 2 {
            show(&committee, "2.0.0 coming at epoch 5");
        }
    }
    // At the checkpoint closing the epoch before, the two on 1.0.0 left the
    // vote: they held half of it, not more than two thirds.
    assert_eq!(committee.epoch(), U);
    show(&committee, "2.0.0 needed from here");
    show(&old, "the same, under the old rules");
    assert_eq!(state.versions().needed, Some(V2));
    assert!(state.versions().coming.is_empty());
    assert_eq!(weight(&committee, 101), 750_000);
    assert_eq!(weight(&committee, 102), 750_000);
    assert_eq!(weight(&committee, 103), attendance::OUT_WEIGHT);
    assert_eq!(weight(&committee, 104), attendance::OUT_WEIGHT);
    // They keep their places, so they can come back.
    assert_eq!(committee.members().len(), 4);

    // Under the old rules the two still on 1.0.0 hold half the vote, and
    // once they stop agreeing at epoch 5 nothing more can be made.
    assert!(nobody_left(&old));
    assert!(old_state.versions().is_empty());
    assert!(!can_close(&old, &[101, 102]));
    // Under the new ones the two upgraded seats carry the vote alone.
    assert!(can_close(&committee, &[101, 102]));
    for _ in 0..3 {
        (committee, state) = close(&committee, &state, &all_but(&committee, &[103, 104]), &[], &says);
        assert!(can_close(&committee, &[101, 102]));
    }
    show(&committee, "three checkpoints on, without them");
}

#[test]
fn laggers_holding_more_than_two_thirds_call_the_upgrade_off() {
    let genesis = genesis(Some(0), Some(release_key()), &[]);
    let network = genesis.id();
    let notice = Notice::sign(&release_tree(), 0, &network, U, V2);
    // Only seat 1 runs 2.0.0: the other three, three quarters of the vote,
    // are the network.
    let says = |who: u8| match who {
        101 => Some(runs(V2, vec![notice.clone()])),
        _ => Some(runs(V1, vec![])),
    };
    let (committee, state) = start(&genesis);
    let (committee, state) = run(committee, state, U - 1, &says);
    assert_eq!(state.versions().coming, BTreeMap::from([(U, V2)]));
    let (committee, state) = close(&committee, &state, &everyone(&committee), &[], &says);
    show(&committee, "three quarters on 1.0.0");
    assert!(nobody_left(&committee));
    assert_eq!(state.versions().needed, None);
    assert!(state.versions().coming.is_empty(), "the upgrade is called off");
    // Seat 1 still carries the notice, but its epoch has come: it is not
    // noted again.
    let (committee, state) = run(committee, state, 3, &says);
    assert!(nobody_left(&committee));
    assert!(state.versions().coming.is_empty());
    assert_eq!(state.versions().needed, None);
}

#[test]
fn a_lagger_that_upgrades_has_its_weight_back_from_the_next_epoch() {
    let genesis = genesis(Some(0), Some(release_key()), &[]);
    let notice = Notice::sign(&release_tree(), 0, &genesis.id(), U, V2);
    let (committee, state) = upgrade(&genesis, &[notice]);
    assert_eq!(weight(&committee, 103), attendance::OUT_WEIGHT);
    // Seat 3 upgrades during epoch 5 and names 2.0.0; seat 4 does not.
    let says = |who: u8| match who {
        104 => Some(runs(V1, vec![])),
        _ => Some(runs(V2, vec![])),
    };
    let (committee, state) = close(&committee, &state, &everyone(&committee), &[], &says);
    show(&committee, "seat 3 upgraded");
    assert_eq!(named(&state, 103), Some(V2));
    assert_eq!(weight(&committee, 103), 750_000);
    assert_eq!(weight(&committee, 104), attendance::OUT_WEIGHT);
    // Seat 4 follows an epoch later.
    let (committee, _) = close(&committee, &state, &everyone(&committee), &[], &|_| Some(runs(V2, vec![])));
    show(&committee, "seat 4 upgraded");
    assert!(nobody_left(&committee));
}

#[test]
fn a_lagger_that_also_stopped_signing_waits_for_six_signed_checkpoints_as_before() {
    let genesis = genesis(Some(0), Some(release_key()), &[]);
    let notice = Notice::sign(&release_tree(), 0, &genesis.id(), U, V2);
    let (mut committee, mut state) = upgrade(&genesis, &[notice]);
    let up = |_: u8| Some(runs(V2, vec![]));
    // Seat 4 is down for six checkpoints, while seat 3 upgrades.
    for _ in 0..MISSES_OUT {
        (committee, state) = close(&committee, &state, &all_but(&committee, &[104]), &[], &up);
    }
    assert_eq!(weight(&committee, 103), 750_000);
    assert_eq!(weight(&committee, 104), attendance::OUT_WEIGHT);
    // It comes back on 2.0.0: no longer behind, but out for missing
    // checkpoints, so back only after six signed.
    for signed in 1..=SIGNS_BACK {
        (committee, state) = close(&committee, &state, &everyone(&committee), &[], &up);
        assert_eq!(named(&state, 104), Some(V2));
        match signed < SIGNS_BACK {
            true => assert_eq!(weight(&committee, 104), attendance::OUT_WEIGHT, "back after {signed}"),
            false => assert_eq!(weight(&committee, 104), 750_000),
        }
    }
}

#[test]
fn a_notice_that_does_not_hold_is_ignored() {
    let genesis = genesis(Some(0), Some(release_key()), &[]);
    let network = genesis.id();
    let release = release_tree();
    let good = Notice::sign(&release, 0, &network, U, V2);
    let forged = Notice::sign(&KeyTree::generate([78; 32], 4), 0, &network, U, V2);
    let elsewhere = Notice::sign(&release, 1, &Hash32([9; 32]), U, V2);
    let altered = Notice { version: V3, ..good.clone() };
    let at_once = Notice::sign(&release, 2, &network, 0, V2);
    for (bad, what) in
        [(forged, "signed by another key"), (elsewhere, "for another network"), (altered, "altered"), (at_once, "not ahead")]
    {
        let (committee, state) = upgrade(&genesis, &[bad]);
        assert!(state.versions().coming.is_empty(), "{what}");
        assert_eq!(state.versions().needed, None, "{what}");
        assert!(nobody_left(&committee), "{what}");
    }
    // The good one does what it says.
    let (committee, state) = upgrade(&genesis, &[good]);
    assert_eq!(state.versions().needed, Some(V2));
    assert!(!nobody_left(&committee));
}

#[test]
fn a_notice_is_noted_only_while_its_epoch_is_still_ahead() {
    let genesis = genesis(Some(0), Some(release_key()), &[]);
    let network = genesis.id();
    let release = release_tree();
    let (committee, state) = start(&genesis);
    let (committee, state) = run(committee, state, 3, &split(&[]));
    // Turning up at the checkpoint closing epoch 3, a notice for epoch 3 or
    // earlier is ignored...
    let late = [Notice::sign(&release, 0, &network, 3, V2), Notice::sign(&release, 1, &network, 2, V2)];
    let (next, after) = close(&committee, &state, &everyone(&committee), &[], &split(&late));
    assert!(after.versions().coming.is_empty());
    assert_eq!(after.versions().needed, None);
    assert!(nobody_left(&next));
    // ...and one for epoch 4 is noted and begins there and then.
    let just = [Notice::sign(&release, 2, &network, 4, V2)];
    let (next, after) = close(&committee, &state, &everyone(&committee), &[], &split(&just));
    assert_eq!(after.versions().needed, Some(V2));
    assert!(after.versions().coming.is_empty());
    assert_eq!(weight(&next, 103), attendance::OUT_WEIGHT);
}

#[test]
fn a_notice_no_newer_than_what_is_needed_already_is_ignored() {
    let genesis = genesis(Some(0), Some(release_key()), &[]);
    let network = genesis.id();
    let release = release_tree();
    let first = Notice::sign(&release, 0, &network, U, V2);
    let (committee, state) = upgrade(&genesis, &[first]);
    assert_eq!(state.versions().needed, Some(V2));
    // Notices for 2.0.0 again, and for 1.5.0, are ignored.
    let again = Notice::sign(&release, 1, &network, U + 3, V2);
    let older = Notice::sign(&release, 2, &network, U + 3, Version::new(1, 5, 0));
    let says = |who: u8| match who {
        101 => Some(runs(V2, vec![again.clone()])),
        102 => Some(runs(V2, vec![older.clone()])),
        _ => Some(runs(V1, vec![])),
    };
    let (committee, state) = close(&committee, &state, &everyone(&committee), &[], &says);
    assert!(state.versions().coming.is_empty());
    assert_eq!(state.versions().needed, Some(V2));
    // One for 3.0.0 is noted.
    let newer = Notice::sign(&release, 3, &network, U + 3, V3);
    let says = |who: u8| match who {
        101 => Some(runs(V3, vec![newer.clone()])),
        102 => Some(runs(V2, vec![])),
        _ => Some(runs(V1, vec![])),
    };
    let (_, state) = close(&committee, &state, &everyone(&committee), &[], &says);
    assert_eq!(state.versions().coming, BTreeMap::from([(U + 3, V3)]));
    assert_eq!(state.versions().needed, Some(V2));
}

#[test]
fn only_the_first_notices_of_a_statement_count_and_the_newest_for_an_epoch_is_kept() {
    let genesis = genesis(Some(0), Some(release_key()), &[]);
    let network = genesis.id();
    let release = release_tree();
    let forged = Notice::sign(&KeyTree::generate([78; 32], 4), 0, &network, U, V2);
    let good = Notice::sign(&release, 0, &network, U, V2);
    // A good notice after the most a statement may carry is not read.
    let mut crowded = vec![forged; MOST_NOTICES];
    crowded.push(good);
    let (committee, state) = start(&genesis);
    let (_, after) = close(&committee, &state, &everyone(&committee), &[], &split(&crowded));
    assert!(after.versions().coming.is_empty());
    // Two for the same epoch: the newer release is the one needed.
    let lesser = Notice::sign(&release, 1, &network, U, Version::new(1, 5, 0));
    let greater = Notice::sign(&release, 2, &network, U, V2);
    let (_, after) = close(&committee, &state, &everyone(&committee), &[], &split(&[lesser, greater]));
    assert_eq!(after.versions().coming, BTreeMap::from([(U, V2)]));
}

#[test]
fn a_network_with_no_release_key_ignores_every_notice() {
    let genesis = genesis(Some(0), None, &[]);
    // Signed with the key other networks use, for this one.
    let notice = Notice::sign(&release_tree(), 0, &genesis.id(), U, V2);
    let (committee, state) = upgrade(&genesis, &[notice]);
    assert!(state.versions().coming.is_empty());
    assert_eq!(state.versions().needed, None);
    assert!(nobody_left(&committee));
    // Each validator's release is still kept.
    assert_eq!(named(&state, 101), Some(V2));
    assert_eq!(named(&state, 104), Some(V1));
}

#[test]
fn without_the_rules_for_validators_going_down_the_laggers_leave_the_vote_just_the_same() {
    let mut genesis = genesis(Some(0), Some(release_key()), &[]);
    genesis.resilience_from = None;
    let notice = Notice::sign(&release_tree(), 0, &genesis.id(), U, V2);
    let (committee, state) = upgrade(&genesis, &[notice]);
    assert!(state.attendance().is_empty());
    assert_eq!(state.versions().needed, Some(V2));
    assert_eq!(weight(&committee, 101), 750_000);
    assert_eq!(weight(&committee, 103), attendance::OUT_WEIGHT);
    assert!(can_close(&committee, &[101, 102]));
}

#[test]
fn a_state_with_versions_reads_back_from_its_snapshot() {
    for resilience in [Some(0), None] {
        let mut genesis = genesis(Some(0), Some(release_key()), &[]);
        genesis.resilience_from = resilience;
        let release = release_tree();
        let notices =
            [Notice::sign(&release, 0, &genesis.id(), U, V2), Notice::sign(&release, 1, &genesis.id(), U + 4, V3)];
        let (_, state) = upgrade(&genesis, &notices);
        let versions = state.versions();
        assert!(!versions.named.is_empty() && !versions.coming.is_empty() && versions.needed.is_some());
        let back = State::from_snapshot(&state.snapshot(), Fees::NONE).unwrap();
        assert_eq!(back.root(), state.root(), "{resilience:?}");
        assert_eq!(back.versions(), state.versions());
        assert_eq!(back.attendance(), state.attendance());
        assert_eq!(back.snapshot(), state.snapshot());
    }
}

/// Sales are switched on at an epoch too. Until the first coin is locked
/// for sale, and again once the last is gone, a validator's states, their
/// roots and their snapshots must be what release 1.12.0 makes of the same
/// orders, byte for byte. The digest was recorded from that release (commit
/// 4f28592), over a history with everything a state holds by then: locked
/// payments and revealed secrets, stakes, coins behind validators, who
/// signed, and named releases with an upgrade under way.
#[test]
fn without_sales_every_state_is_as_release_1_12_0_makes_it() {
    let genesis = genesis(Some(1), Some(release_key()), &[(1, 60_000), (2, 60_000), (3, 60_000)]);
    let network = genesis.id();
    let (mut committee, mut state) = start(&genesis);
    let notice = Notice::sign(&release_tree(), 0, &network, 4, V2);
    let says = split(&[notice]);
    let locked = |until| Kind::Lock { hash: orien_ledger::lock_hash(&[5; 32]), until };
    let epochs = [
        vec![stake(&network, 1, 0, 20_000), order(locked(3), 2, 0, 3, 700), order(locked(5), 2, 1, 3, 800)],
        vec![
            order(Kind::Delegate, 2, 2, 1, 5_000),
            order(Kind::Claim { from: id(2), seq: 0, secret: [5; 32] }, 3, 0, 3, 700),
            order(Kind::Payment, 3, 1, 9, 10),
        ],
        vec![order(Kind::Commission { rate: 100_000 }, 1, 1, 1, 0), order(Kind::Undelegate, 2, 3, 1, 1_000)],
        vec![],
        vec![order(locked(50), 3, 2, 9, 40)],
        vec![],
    ];
    let mut all = Vec::new();
    for orders in &epochs {
        let up = all_but(&committee, &[104]);
        (committee, state) = close(&committee, &state, &up, orders, &says);
        all.extend_from_slice(state.root().as_bytes());
        all.extend_from_slice(&state.snapshot());
    }
    assert!(state.versions().needed.is_some() && !state.attendance().is_empty() && state.escrowed() == 40);
    assert_eq!(hash(Tag::Account, &[&all]).to_string(), RECORDED_1_12_0);
}

/// Recorded by the test above on release 1.12.0.
const RECORDED_1_12_0: &str = "af45ef8cda6f6e14ba70150f8aed42fab49ae99f5580409adc416217a219656c";

/// A validator on the release before sales cannot read a statement that
/// carries one of their orders, as evidence that its owner signed twice or
/// that a validator voted twice. So nobody takes such a statement until the
/// epoch sales open at, by which time those validators have left the vote.
#[test]
fn a_statement_carrying_sale_orders_is_refused_before_the_network_takes_them() {
    let genesis = genesis(None, None, &[(1, 60_000)]);
    let (before, _) = start(&genesis);
    let after = before.with_sales_from(0);
    let later = before.with_sales_from(1);
    let part = Kind::Part { seller: id(1), seq: 0, index: 0, hash: [1; 32], proof: [[2; 32]; 6], until: 9 };
    let kinds = [Kind::Sell { root: [1; 32], until: 9 }, part, Kind::Return { seq: 0 }, Kind::Withdraw { seq: 0 }];
    let some = |kind: &Kind| {
        // Only the shape matters here: whether the evidence is real is
        // looked at when the checkpoint is made.
        let order = order(kind.clone(), 1, 0, 1, 5);
        SignedOrder { order, signature: Signature::Spare(tree(1).sign_with_leaf(0, &[0; 32])) }
    };
    let plain = statements(&before, &[1], &nothing).remove(0);
    for (committee, takes) in [(&before, false), (&later, false), (&after, true)] {
        assert_eq!(committee.selling(), takes);
        assert!(close::verify_statement(committee, &signed(committee, plain.clone(), 0)));
        for kind in &kinds {
            let pay = some(&Kind::Payment);
            for evidence in [vec![(some(kind), pay.clone())], vec![(pay.clone(), some(kind))]] {
                let with = Statement { evidence, ..plain.clone() };
                assert!(with.names_sale() && !with.names_delegation());
                assert_eq!(close::verify_statement(committee, &signed(committee, with, 0)), takes, "{kind:?}");
            }
            let vote = sign(committee, 102, 1, Hash32([1; 32]));
            let cheats = vec![Cheat::TwoVotes { one: (pay.order.clone(), vote.clone()), other: (some(kind).order, vote) }];
            let with = Statement { cheats, ..plain.clone() };
            assert_eq!(close::verify_statement(committee, &signed(committee, with, 0)), takes, "{kind:?}");
        }
    }
    assert!(later.at_epoch(1).selling());
}
