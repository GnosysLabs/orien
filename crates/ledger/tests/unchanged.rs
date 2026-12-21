//! Delegation is switched on at an epoch. Before that epoch a network must
//! behave exactly as it did before delegation was written: the same state
//! roots, the same checkpoints, the same snapshots, byte for byte. Every
//! validator of the live network runs old and new versions side by side
//! while it is upgraded, and they agree only if this holds.
//!
//! The digests below were recorded from the code as it stood before
//! delegation (release 1.10.12). The history that makes them uses every
//! kind of order that existed then, fees, released coins paid for work, a
//! validator caught cheating and coins coming back from an unstake.

use orien_crypto::Hash32;
use orien_crypto::keytree::KeyTree;
use orien_crypto::merkle;
use orien_ledger::close::{self, Cheat, Pin, Share, Statement};
use orien_ledger::{
    Allocation, Committee, Fees, Genesis, Kind, Order, State, Validator, ValidatorInfo, Vote, address, lock_hash,
    stake_proof_item,
};

fn key(account: u8, seq: u64) -> Hash32 {
    Hash32([account.wrapping_add(seq as u8 * 16); 32])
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

/// The network the recorded history runs on.
fn genesis() -> Genesis {
    let seat = |n: u8| ValidatorInfo {
        name: format!("seat-{n}"),
        root: tree(10 + n).root(),
        height: 2,
        stake: 100_000,
        address: format!("100.64.0.{n}:7001"),
    };
    let mut genesis = Genesis::new("unchanged", vec![seat(1), seat(2)], Vec::new());
    genesis.fee = Fees { min: 1, max: 100, rate: 1_000 };
    genesis.min_stake = 10_000;
    genesis.unstake_epochs = 3;
    // Every number is a work share, so that the released coins are paid out.
    genesis.first_target = u64::MAX;
    genesis.allocations =
        (1..=5).map(|account| Allocation { account: id(account), amount: 60_000 }).collect();
    genesis.validate().unwrap();
    genesis
}

fn order(kind: Kind, from: u8, seq: u64, to: u8, amount: u64) -> Order {
    Order {
        kind,
        from: id(from),
        seq,
        to: id(to),
        amount,
        max_fee: 100,
        next_key: key(from, seq + 1),
        spare: spare(from),
    }
}

fn stake(network: &Hash32, from: u8, seq: u64, amount: u64) -> Order {
    let named = validator(from);
    let item = stake_proof_item(network, &id(from), &named.address);
    let kind = Kind::Stake { proof: tree(from).sign_with_leaf(0, item.as_bytes()), validator: named };
    order(kind, from, seq, from, amount)
}

fn vote(committee: &Committee, n: u8, place: u16, leaf: u32, item: Hash32) -> Vote {
    let batch = merkle::Tree::build(&[item]);
    let message = committee.batch_message(&batch.root());
    Vote { validator: place, batch_path: batch.path(0), signature: tree(n).sign_with_leaf(leaf, message.as_bytes()) }
}

/// The history: what went final in each epoch, and what the seats reported.
fn epochs(network: &Hash32) -> Vec<Vec<Order>> {
    let secret = [7u8; 32];
    vec![
        // Epoch 0: two accounts stake, a payment, and a locked payment.
        vec![
            stake(network, 1, 0, 40_000),
            stake(network, 2, 0, 15_000),
            order(Kind::Payment, 3, 0, 4, 20_000),
            order(Kind::Lock { hash: lock_hash(&secret), until: 3 }, 3, 1, 5, 5_000),
        ],
        // Epoch 1: the lock is claimed, a stake is partly released.
        vec![
            order(Kind::Claim { from: id(3), seq: 1, secret }, 5, 0, 5, 5_000),
            order(Kind::Unstake, 2, 1, 2, 4_000),
            order(Kind::Payment, 4, 0, 3, 33_333),
            order(Kind::Lock { hash: lock_hash(&[9u8; 32]), until: 4 }, 4, 1, 1, 1_234),
        ],
        // Epoch 2: account 1's validator is caught cheating (see `run`).
        vec![order(Kind::Payment, 5, 1, 2, 12_345), stake(network, 3, 2, 25_000)],
        // Epoch 3: the unclaimed lock goes back at this checkpoint.
        vec![order(Kind::Payment, 3, 3, 1, 999), order(Kind::Unstake, 3, 4, 3, 5_000)],
        // Epochs 4 to 6: the unstaked coins come back.
        vec![order(Kind::Payment, 2, 2, 5, 7), stake(network, 2, 3, 20_000)],
        vec![order(Kind::Payment, 1, 1, 4, 1_000)],
        vec![order(Kind::Payment, 4, 2, 5, 40_000)],
        vec![],
    ]
}

/// Runs the history on `genesis`, opening delegation at epoch `delegation`
/// if one is given, and returns, for each epoch, its checkpoint's digest,
/// the root of the state it ends in, and a digest of that state's snapshot.
fn run(genesis: &Genesis, delegation: Option<u64>) -> Vec<(String, String, String)> {
    let network = genesis.id();
    let mut committee = Committee::new(genesis);
    if let Some(epoch) = delegation {
        committee = committee.with_delegation_from(epoch);
    }
    let mut state = State::from_genesis(genesis);
    let mut previous = network;
    let mut seen = Vec::new();
    for (epoch, orders) in epochs(&network).into_iter().enumerate() {
        let epoch = epoch as u64;
        assert_eq!(committee.epoch(), epoch);
        // Both seats hold work shares for three miners, some in common.
        let shares = |nonces: std::ops::Range<u64>| -> close::Shares {
            nonces.map(|nonce| Share { account: id(1 + (nonce % 3) as u8), nonce: nonce + epoch * 100 }).collect()
        };
        let mut cheats = Vec::new();
        if epoch == 2 {
            let place = committee.members().iter().position(|m| m.account == Some(id(1))).unwrap() as u16;
            let (a, b) = (order(Kind::Payment, 5, 9, 1, 1), order(Kind::Payment, 5, 9, 2, 1));
            let one = vote(&committee, 1, place, 1, a.digest(&network));
            let other = vote(&committee, 1, place, 2, b.digest(&network));
            cheats.push(Cheat::TwoVotes { one: (a, one), other: (b, other) });
        }
        let statement = |validator: u16, nonces, cheats| Statement {
            epoch,
            validator,
            log: Pin::start(epoch),
            evidence: Vec::new(),
            next_key: None,
            cheats,
            shares: shares(nonces),
            release: None,
        };
        let statements = [statement(0, 0..7, cheats), statement(1, 4..11, Vec::new())];
        let statements: Vec<&Statement> = statements.iter().collect();
        let orders: Vec<&Order> = orders.iter().collect();
        let time = (epoch + 1) * 3600;
        let (checkpoint, end) =
            close::propose_checked(&committee, previous, time, &state, &orders, &statements).unwrap();
        assert_eq!(end.total(), 300_000, "released coins are a debt of the mint, so the total never moves");
        let snapshot = orien_crypto::hash(orien_crypto::Tag::Release, &[&end.snapshot()]);
        seen.push((checkpoint.digest().to_string(), end.root().to_string(), snapshot.to_string()));
        previous = checkpoint.digest();
        committee = committee.following(checkpoint.validators.clone()).with_target(checkpoint.target);
        state = end;
    }
    seen
}

/// Each epoch's checkpoint, state root and snapshot, as release 1.10.12
/// made them.
const RECORDED: [(&str, &str, &str); 8] = [
    ("3dc7da7ac1d2dd2aa9034973314d5ec4d737c622a37ddd5774e8bb06f95ef7ff", "fe2e875f1ce83afcb5167dd3c4b8cf0e8f76589cd5cf73296f0ab90c4f7e33ef", "bf73c807cdfbe3cfb6dc52da1bfa5ea83e9b6a907bca9b69a691c7d4f74ae389"),
    ("97ca7ab0a5be53cb9e010a8962fb86e250035afa26a1cb28f1b968ebf91d2906", "d0d91313adaa10ad6c890898dbcabd01dfa816656501f2eb42b364378650c41f", "621f45c79289c6338af740c9253360d4466b3e94ebc6216c96cda71ac835dfab"),
    ("65b276a47ddcb56f1a3a09a92c77e40bf7050e2355e54ae30c44238f897d0def", "56acdaf0497b647018279894f3c908775216ac1de8862d0c4e503069ee251c92", "7d5869dd9431b511d69936fd7e88f57eca34488e0541d9876165d8bc2e397e6a"),
    ("02f2b7bb1fc0b6e09f8f5a0bc8539fa8d327112ab0bd5017017e2f65d69a136a", "ba127a36d8683603e7d1b1b13b9359703970a0f8b1398fb3a391fb2cf8b773f3", "2f1a03ecc091d50cef580b2242e78427f92830114fec634a803bb6a67ac2c207"),
    ("bb9061bb47a03e82a433237ab93f8d68f009734c73434ebcb20c1978a44d2cef", "bea74f8ce3b9d57b536fde29eb8713b4acbef5fbf8039de51b66e71803437c28", "822ea1c6c1ee011d8081750de276fa4ecf6b7068ab5b407eec1acb92ac7d2679"),
    ("03fdd64fc0f3a49ccf2188cc2af04ce889884e58c2aef7f558b213297bc678fb", "73839332e90b9f6a3d3251e64b38797e96d0c640c22e3bf1e0237d36aa61f1fa", "0227b007b024707d13af289833c901896e7a442d6ff14089d58081c0a0237f4c"),
    ("aa26069235c8ae1c9b46b1c2e5442afc5fd9a121677311f3b08ff28ca6a2a136", "d2af9b87c606db97ca739a43537020c48c2b95d778cf06c3b8fe6f730e49fc23", "dbe57436383d442a055a1436d083707e374215a284794d33e6b246800405f98c"),
    ("7a80635a8f23e1bd45622c128c39ab53ce6adbcb80ad2bc4601bfb68170ff08b", "a1735c0a4f8128f21e3ec935e99abd1e46a4dc86d82a42b3c26a2c1747836a4e", "9da9512e7cc5c36949b0a1ae34848518bb88f8e256477852bc1e37c2f63f6d8d"),
];

fn recorded() -> Vec<(String, String, String)> {
    RECORDED.iter().map(|(checkpoint, root, snapshot)| (checkpoint.to_string(), root.to_string(), snapshot.to_string())).collect()
}

#[test]
fn a_network_that_never_opens_delegation_is_exactly_as_it_was() {
    assert_eq!(run(&genesis(), None), recorded());
}

#[test]
fn a_network_is_exactly_as_it_was_until_the_epoch_that_opens_delegation() {
    // Delegation opens at epoch 5. The checkpoints that close epochs 0 to 4
    // are made by the old rules, to the last byte.
    let seen = run(&genesis(), Some(5));
    assert_eq!(seen[..5], recorded()[..5]);
    // From epoch 5 on stake earns a share of the released coins, so the
    // states part ways, though nobody has delegated anything.
    for epoch in 5..8 {
        assert_ne!(seen[epoch].1, RECORDED[epoch].1, "epoch {epoch}");
    }
    // Opened from the start, it differs from the first checkpoint with a
    // staked validator on, which is the one closing epoch 1.
    let seen = run(&genesis(), Some(0));
    assert_eq!(seen[0], recorded()[0]);
    assert_ne!(seen[1].1, RECORDED[1].1);
}

#[test]
fn delegation_opens_only_at_the_epoch_a_network_names() {
    // The live network opens it at the epoch its release names, and not an
    // epoch sooner. A network of its own opens it only when its genesis
    // file says.
    assert_eq!(orien_ledger::work::LIVE_DELEGATION_FROM, 664);
    assert_eq!(orien_ledger::work::LIVE_RESILIENCE_FROM, 779);
    assert_eq!(genesis().delegation_from(), u64::MAX);
    assert!(!Committee::new(&genesis()).at_epoch(u64::MAX - 1).delegating());
}
