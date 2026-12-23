//! Coins locked for sale, on real validators, and the upgrade that brings
//! them: docs/locked-sell-orders.md.
use super::*;
use orien_ledger::{Fees, Income, SALE_DEPTH, SALE_SECRETS, lock_hash};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::process::{Child, Command, Stdio};

/// 0.1%, at least 1 and at most 50.
const FEE: Fees = Fees { min: 1, max: 50, rate: 1_000 };

/// A sale's 64 secrets, and the tree over their hashes.
struct Secrets {
    seed: u8,
    levels: Vec<Vec<[u8; 32]>>,
}

impl Secrets {
    fn new(seed: u8) -> Secrets {
        let mut secrets = Secrets { seed, levels: Vec::new() };
        secrets.levels.push((0..SALE_SECRETS).map(|i| lock_hash(&secrets.secret(i))).collect());
        while secrets.levels.last().unwrap().len() > 1 {
            let above = secrets.levels.last().unwrap().chunks(2);
            let above = above.map(|pair| Sha256::digest([&[1u8][..], &pair[0], &pair[1]].concat()).into()).collect();
            secrets.levels.push(above);
        }
        secrets
    }

    fn secret(&self, index: usize) -> [u8; 32] {
        let mut secret = [self.seed; 32];
        secret[0] = index as u8;
        secret
    }

    fn sell(&self, until: u64) -> Kind {
        Kind::Sell { root: self.levels.last().unwrap()[0], until }
    }

    fn part(&self, seller: AccountId, seq: u64, index: usize, until: u64) -> Kind {
        let proof: [[u8; 32]; SALE_DEPTH] = std::array::from_fn(|level| self.levels[level][(index >> level) ^ 1]);
        Kind::Part { seller, seq, index: index as u8, hash: self.levels[0][index], proof, until }
    }
}

impl TestNet {
    /// Signs an order that accepts the network's fee, from the wallet
    /// `from`, which need not have an account yet.
    fn sign_paying(&self, from: &str, kind: Kind, to: AccountId, amount: u64) -> SignedOrder {
        let mut wallet = self.wallet(from);
        wallet.accept_fee(self.genesis.fee);
        let client = self.client();
        client.follow();
        let status = client.account(&wallet.address(), wallet.next_seq());
        wallet.sign(kind, status.seq, to, amount, status.signer.as_ref(), &self.network).unwrap()
    }

    /// Signs one and sees it through. Returns its number.
    fn place(&self, from: &str, kind: Kind, to: AccountId, amount: u64) -> u64 {
        let signed = self.sign_paying(from, kind, to, amount);
        self.settle(from, &signed);
        signed.order.seq
    }

    fn newcomer(&self, name: &str) -> AccountId {
        Wallet::create(&self.dir.join(format!("{name}.wallet"))).unwrap().address()
    }

    /// What `account` has for sale, once the validators agree on it.
    fn selling(&self, account: &AccountId) -> orien_net::client::Selling {
        let client = self.client();
        let mut found = None;
        wait_until("validators agree on what is for sale", || {
            found = client.sales(account).ok();
            found.is_some()
        });
        found.unwrap()
    }
}

/// The whole life of a sale: listed with everything the seller has, a part
/// taken by a buyer with no account, proven to them the moment it is made,
/// claimed; a part made while a validator is down; coins given back at once;
/// and the seller, with not one coin left to pay with, withdrawing the rest.
#[test]
fn a_locked_sale_is_sold_in_parts_given_back_and_withdrawn() {
    let net_options = Options { epoch: 4, sales_from: Some(0), fee: FEE, ..Options::default() };
    let mut net = TestNet::start_with("sale", net_options);
    let client = net.client();
    let (alice, carol) = (net.address("alice"), net.address("carol"));
    let (agent, dora) = (net.newcomer("agent"), net.newcomer("dora"));
    let secrets = Secrets::new(5);
    client.follow();
    let until = client.epoch() + 100;

    // Everything alice has: 1 for the listing's own fee, and 999 locked.
    let sale = net.place("alice", secrets.sell(until), agent, START - 1);
    let selling = net.selling(&alice);
    assert!(selling.open() && selling.locked() == START - 1);
    let (listed, in_parts) = selling.sale(sale).unwrap();
    assert_eq!((listed.left, listed.agent, listed.until, in_parts), (999, agent, until, 0));
    assert!(net.selling(&carol).sales.is_empty());

    // The agent, with no coins and no account, hands 300 to carol, who has
    // none either. Her wallet can prove it at once, in the same epoch, and
    // still can when the checkpoint has passed.
    client.follow();
    let lasts = client.epoch() + 6;
    let part = net.place("agent", secrets.part(alice, sale, 0, lasts), carol, 300);
    let proven = client.proven_lock_checked(&agent, part).expect("proven at once");
    let made = proven.made.expect("the part is there");
    assert_eq!((made.to, made.amount, made.hash, made.until), (carol, 300, lock_hash(&secrets.secret(0)), lasts));
    let selling = net.selling(&alice);
    assert_eq!(selling.sale(sale).map(|(sale, in_parts)| (sale.left, in_parts)), Some((698, 300)));
    let epoch = client.epoch();
    net.wait_for_epoch(epoch + 1);
    let proven = client.proven_lock_checked(&agent, part).expect("proven by the checkpoint");
    assert!(proven.epoch > epoch && proven.made.is_some_and(|made| made.amount == 300));
    net.place("carol", Kind::Claim { from: agent, seq: part, secret: secrets.secret(0) }, carol, 300);
    net.wait_until_level();
    assert_eq!(net.view(0, &carol).balance, 299, "less the claim's fee");
    assert_eq!(client.locked(&agent, part, &[0; 32]).secret, Some(secrets.secret(0)));

    // Validator 3 is down while a second part is made, then comes back and
    // catches up; validator 1 restarts with sales and a part in its files.
    net.stop(2);
    client.follow();
    let lapses = client.epoch() + 4;
    let second = net.place("agent", secrets.part(alice, sale, 1, lapses), dora, 200);
    net.restart(2);
    net.stop(0);
    net.restart(0);
    net.wait_until_level();
    for validator in 0..4 {
        let Response::Sales { sales, .. } = net.ask(validator, &Request::Sales(alice)) else { panic!("no answer") };
        assert_eq!(sales.iter().map(|(seq, sale, in_parts)| (*seq, sale.left, *in_parts)).collect::<Vec<_>>(), [(sale, 497, 200)]);
    }

    // The agent gives 100 back: alice can spend them straight away.
    net.place("agent", Kind::Return { seq: sale }, alice, 100);
    net.wait_until_level();
    assert_eq!(net.view(0, &alice).balance, 100);
    net.pay_paying("alice", carol, 99);
    net.wait_until_level();
    assert_eq!(net.view(1, &alice).balance, 0);

    // With nothing left to pay a fee, she withdraws the rest without the
    // agent. It is back at the checkpoint, and no further part is made.
    net.place("alice", Kind::Withdraw { seq: sale }, alice, 0);
    let refused = net.sign_paying("agent", secrets.part(alice, sale, 2, lapses + 3), dora, 50);
    let answers: Vec<Response> = (0..4).map(|v| net.ask(v, &Request::SubmitOrder(refused.clone()))).collect();
    let refused = |answer: &Response| {
        matches!(answer, Response::Rejected(Reject::SaleWithdrawn | Reject::NoSuchSale) | Response::Closing)
    };
    assert!(answers.iter().all(refused), "{answers:?}");
    wait_until("the rest is back with alice", || net.view(0, &alice).balance == 497 - 101);
    // The part nobody paid for follows at its own deadline.
    net.wait_for_epoch(lapses);
    net.wait_until_level();
    for validator in 0..4 {
        assert_eq!(net.view(validator, &alice).balance, 497 - 101 + 200);
    }
    assert!(net.selling(&alice).sales.is_empty());
    let gone = client.proven_lock_checked(&agent, second).expect("a proof that it is not there");
    assert!(gone.checked && gone.made.is_none() && gone.secret.is_none());

    // Her history says where the coins went, and what came back.
    let page = client.activity(&alice, 0, 100).expect("history is kept");
    let named: Vec<(Income, u64)> = page.entries.iter().map(|entry| (entry.income, entry.amount)).collect();
    println!("alice: {named:?}");
    assert!(named.contains(&(Income::Sent, 999)));
    assert!(named.contains(&(Income::Refund, 100)));
    assert!(named.contains(&(Income::Refund, 396)) && named.contains(&(Income::Refund, 200)));
}

impl TestNet {
    fn pay_paying(&self, from: &str, to: AccountId, amount: u64) {
        self.place(from, Kind::Payment, to, amount);
    }
}

/// The real program of an older release, running as a validator of the
/// test network.
struct Program(Child);

impl Program {
    fn start(binary: &Path, net: &TestNet, key: &ValidatorKey, address: &str, data: &Path) -> Program {
        let file = |name: &str| net.dir.join(name);
        key.save(&file("old.key")).unwrap();
        fs::write(file("genesis.json"), serde_json::to_string_pretty(&net.genesis).unwrap()).unwrap();
        let log = fs::File::create(file("old.log")).unwrap();
        let child = Command::new(binary)
            .arg("node")
            .args([Path::new("--key"), &file("old.key"), Path::new("--genesis"), &file("genesis.json"), Path::new("--data"), data])
            .args(["--listen", address, "--no-auto-update"])
            .stdout(Stdio::from(log.try_clone().unwrap()))
            .stderr(Stdio::from(log))
            .spawn()
            .expect("the old release starts");
        Program(child)
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Before sales open, a validator that votes for a second order under a
/// number already final, one that would lock coins for sale, stops nobody.
/// Kept as evidence, that order would be in everyone's statement, which
/// everyone refuses (`verify_statement`), and no epoch could close again.
/// Its key signed two batches, which is evidence enough against it.
#[test]
fn a_vote_for_a_sale_before_sales_open_stops_nobody() {
    let options = Options { crowd: 0, epoch: 2, min_stake: 10, ..Options::default() };
    let net = TestNet::start_with("sale-too-soon", options);
    net.stake("alice", 0, 100);
    net.stake("bob", 1, 200);
    let places = || -> Vec<Option<u16>> { net.running().iter().map(|v| net.info(*v).validator).collect() };
    wait_until("only v1 and v2 are validators", || places() == [Some(1), Some(0), None, None]);
    let client = net.client();
    let tree = KeyTree::generate(net.keys[0].seed, net.keys[0].height);
    let (agent, carol) = (net.address("carol"), net.address("carol"));
    let secrets = Secrets::new(9);

    let mut handed_in = None;
    wait_until("v1 votes twice", || {
        let Done::Receipt(done) = net.pay_through("bob", carol, 1) else { return false };
        let real = done.receipt.certificate;
        client.follow();
        let committee = client.committee();
        let Some(vote) = real.votes.iter().find(|vote| vote.validator == 1) else { return false };
        if real.epoch != committee.epoch() {
            return false;
        }
        let sale = Order { kind: secrets.sell(real.epoch + 100), to: agent, ..real.order.clone() };
        let batch = orien_crypto::merkle::Tree::build(&[sale.digest(&net.network), Hash32([7; 32])]);
        let message = committee.batch_message(&batch.root());
        let signature = tree.sign_with_leaf(vote.signature.leaf, message.as_bytes());
        let forged = orien_ledger::Vote { validator: 1, batch_path: batch.path(0), signature };
        let handed = orien_ledger::Certificate { order: sale, votes: vec![forged], ..real };
        for validator in 0..2 {
            let _ = net.ask(validator, &Request::SubmitCertificate(handed.clone()));
        }
        handed_in = Some(committee.epoch());
        true
    });

    // The epoch it was handed in closes, and so do the next ones, now
    // without v1.
    net.wait_for_epoch(handed_in.unwrap() + 3);
    assert_eq!(places()[..2], [None, Some(0)], "v1 is out for using its key twice");
}

/// The upgrade that opens sales, on a network weighted like the live one:
/// four updated seats hold about 97% of the vote, and two outside
/// validators are behind. One, with about 3%, is still on release 1.12.0.
/// The other, with next to nothing, is on 1.11.7, which cannot read the
/// others' statements since they name their releases: it signs nothing, and
/// here it is simply off. `old` is the program of release 1.12.0, or none to
/// have this one act like it.
fn rehearse(name: &str, old: Option<PathBuf>) {
    const UPGRADE_AT: u64 = 16;
    let release_key = KeyTree::generate([77; 32], 4);
    let options = Options {
        epoch: 1,
        fee: FEE,
        min_stake: 10,
        seat: 750,
        crowd: 1,
        delegation_from: Some(0),
        versions_from: Some(0),
        resilience_from: Some(0),
        release_key: Some(ReleaseKey { root: release_key.root(), height: 4 }),
        ..Options::default()
    };
    let (mut net, listeners) = TestNet::prepare(name, options);
    let (new, before) = (Version::new(1, 13, 0), Version::new(1, 12, 0));
    let notice = Notice::sign(&release_key, 0, &net.network, UPGRADE_AT, new);
    let updated = |config: &mut NodeConfig| {
        config.release_version = Some(new);
        config.notices = vec![notice.clone()];
        config.sales_from = Some(UPGRADE_AT);
    };
    start_seats(&mut net, listeners, |_, config| updated(config));

    // The two behind: bob's on 1.12.0, w0's on 1.11.7.
    let outside = |seed: u8, set: &dyn Fn(&mut NodeConfig)| {
        let mut config = net.config(0);
        config.key = ValidatorKey { seed: [seed; 32], height: net.options.height };
        config.data_dir = net.dir.join(format!("data-outside-{seed}"));
        set(&mut config);
        config
    };
    let behind = outside(80, &|config| config.release_version = Some(before));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let (mut program, mut node) = (None, None);
    match &old {
        Some(binary) => {
            drop(listener);
            program = Some(Program::start(binary, &net, &behind.key, &address, &behind.data_dir));
        }
        None => node = Some(Node::start(outside(80, &|config| config.release_version = Some(before)), Some(listener)).unwrap()),
    }
    let nowhere = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
    net.stake_for("bob", &behind.key, address.clone(), 95);
    net.stake_for("w0", &ValidatorKey { seed: [81; 32], height: net.options.height }, nowhere, 10);

    let client = net.client();
    let (alice, bob, carol) = (net.address("alice"), net.address("bob"), net.address("carol"));
    let stakers = [("1.12.0", bob), ("1.11.7", net.address("w0"))];
    let now = || weights_now(&net, &client, &stakers);
    wait_up_to(60, "both are chosen", || weight_of(&now(), "1.12.0") == 95 && weight_of(&now(), "1.11.7") > 0);
    println!("epoch {}: {}", client.epoch(), percent(&now()));
    // The one on 1.12.0 keeps its weight: it signs every checkpoint.
    let agent = net.newcomer("agent");
    let secrets = Secrets::new(6);

    // Too early, a listing is refused, but not for good: its account's
    // number is not used up, and the same order goes through later.
    assert!(epoch_now(&client) < UPGRADE_AT - 3, "the switch came before the test got going");
    let early = net.selling(&alice);
    assert_eq!((early.open(), early.from), (false, UPGRADE_AT), "the updated ones say when");
    // The real 1.12.0 cannot read that question. It says so, and still takes
    // every other from the same wallet.
    for _ in 0..3 {
        let _ = client.sales(&alice);
        assert_eq!(client.info().iter().filter(|info| info.is_ok()).count(), 5, "all but the one that is off");
    }
    let sell = net.sign_paying("alice", secrets.sell(UPGRADE_AT + 500), agent, 600);
    let answer = net.ask(0, &Request::SubmitOrder(sell.clone()));
    assert!(matches!(answer, Response::Rejected(Reject::SalesNotYet { from: UPGRADE_AT }) | Response::Closing), "{answer:?}");

    wait_up_to(120, "the network is about to switch", || epoch_now(&client) >= UPGRADE_AT - 2);
    println!("epoch {}: {}", client.epoch(), percent(&now()));
    if client.epoch() < UPGRADE_AT {
        assert_eq!(weight_of(&now(), "1.12.0"), 95, "it votes until the switch");
    }
    wait_up_to(120, "the network reaches the switch", || epoch_now(&client) >= UPGRADE_AT);
    let switched = Instant::now();
    println!("epoch {}: {}", client.epoch(), percent(&now()));
    assert_eq!((weight_of(&now(), "1.12.0"), weight_of(&now(), "1.11.7")), (1, 1), "both have left the vote");
    assert!((1..=4).all(|seat| weight_of(&now(), &format!("seat {seat}")) > 700));

    // Selling works at once: listed, handed out, proven and claimed.
    net.settle("alice", &sell);
    let sale = sell.order.seq;
    let lasts = epoch_now(&client) + 20;
    let part = net.place("agent", secrets.part(alice, sale, 9, lasts), carol, 400);
    let proven = client.proven_lock_checked(&agent, part).expect("proven at once");
    assert_eq!(proven.made.map(|made| (made.to, made.amount)), Some((carol, 400)));
    net.place("carol", Kind::Claim { from: agent, seq: part, secret: secrets.secret(9) }, carol, 400);
    println!("listed, sold and claimed {:.1?} after the switch, in epoch {}", switched.elapsed(), epoch_now(&client));
    assert!(client.epoch() <= UPGRADE_AT + 6);

    // Checkpoints keep coming with sales in the state, and none was late.
    wait_up_to(60, "the network goes on", || epoch_now(&client) >= UPGRADE_AT + 8);
    net.wait_until_level();
    assert_eq!(net.view(0, &carol).balance, 399);
    assert_eq!(net.selling(&alice).sale(sale).map(|(sale, _)| sale.left), Some(199));
    let theirs = checkpoints_at(&net.direct[0]);
    let gaps: Vec<u64> = theirs.windows(2).map(|pair| pair[1].checkpoint.time - pair[0].checkpoint.time).collect();
    println!("seconds between checkpoints: {gaps:?}");
    assert!(gaps.iter().all(|gap| *gap <= 12), "a checkpoint was held up");

    // The one behind holds nothing the others did not decide.
    let its = checkpoints_at(&address);
    let at = info_at(&address).map(|info| info.epoch);
    println!("1.12.0 holds {} of {} checkpoints, and says it is in epoch {at:?}", its.len(), theirs.len());
    for decided in &its {
        let same = theirs.iter().find(|other| other.checkpoint.epoch == decided.checkpoint.epoch);
        assert_eq!(same.map(|other| other.checkpoint.digest()), Some(decided.checkpoint.digest()));
    }
    if program.is_some() {
        assert!(its.len() as u64 >= UPGRADE_AT && its.len() < theirs.len(), "it goes no further than the first epoch with a sale");
        let log = fs::read_to_string(net.dir.join("old.log")).unwrap();
        println!("what 1.12.0 said last, of {} lines:", log.lines().count());
        for line in log.lines().rev().take(30).collect::<Vec<_>>().into_iter().rev() {
            println!("  {line}");
        }
    }

    // It installs the new release over its old files, catches up, and has
    // its weight back.
    drop(program);
    if let Some(node) = node {
        node.stop();
    }
    let mut config = behind;
    updated(&mut config);
    let mut listener = None;
    wait_until("its address is free again", || {
        listener = TcpListener::bind(&address).ok();
        listener.is_some()
    });
    let node = Node::start(config, listener).unwrap();
    wait_up_to(120, "the one that was on 1.12.0 is back in the vote", || weight_of(&now(), "1.12.0") == 95);
    println!("epoch {}, updated: {}", client.epoch(), percent(&now()));
    let mut its = Vec::new();
    wait_until("it holds the sale made while it was behind", || {
        if let Ok(Response::Sales { sales, .. }) = rpc(&address, &Request::Sales(alice), Duration::from_secs(5)) {
            its = sales;
        }
        its.len() == 1
    });
    assert_eq!(its[0].1.left, 199);
    net.place("alice", Kind::Withdraw { seq: sale }, alice, 0);
    wait_until("the rest is back with alice", || net.view(0, &alice).balance == START as i128 - 600 - 1 + 199);
    node.stop();
}

#[test]
fn sales_open_with_one_validator_left_on_the_release_before_and_one_on_an_older_one() {
    rehearse("sales-upgrade", None);
}

/// The same with the real program of release 1.12.0, which cannot read the
/// new orders at all. Build it from commit 4f28592 and name it in
/// ORIEN_OLD_BINARY:
/// `ORIEN_OLD_BINARY=... cargo test -p orien-net --test devnet real_release_1_12_0 -- --ignored --nocapture`
#[test]
#[ignore = "needs the program of release 1.12.0"]
fn sales_open_beside_the_real_release_1_12_0() {
    let binary = std::env::var("ORIEN_OLD_BINARY").expect("ORIEN_OLD_BINARY names the program of release 1.12.0");
    rehearse("sales-real", Some(PathBuf::from(binary)));
}
