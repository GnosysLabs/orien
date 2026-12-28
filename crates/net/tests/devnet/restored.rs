//! A validator whose data folder is put back to an older copy, as happens
//! when a host restores its server from a backup. Only that folder says
//! which of its one-time keys are used and what it has voted for. So before
//! a validator signs anything it finds out from the others whether its
//! records are current, and if they are not, it stays silent until a
//! checkpoint has given it a new key tree.
//!
//! Every validator here is reached through a door of a `Witness`, which
//! reads all that passes and keeps a book of what each one-time key signed.
use super::*;
use orien_crypto::merkle;
use orien_ledger::close::{self, Ballot, Decided, Message, Signed, Statement};
use orien_ledger::{Certificate, Committee, FORFEITED, Member, STAKE_PROOF_LEAF, Vote, confirmation_item};
use std::collections::{HashMap, HashSet};
use std::net::TcpStream;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Mutex, MutexGuard};

/// What a signature was for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Thing {
    Vote { account: AccountId, seq: u64, order: Hash32 },
    Confirmation,
    Statement(Hash32),
    Ballot { precommit: bool, round: u32, id: Option<Hash32> },
    Proposal { round: u32, item: Hash32 },
}

impl Thing {
    /// What a validator may say one thing about in an epoch, and what this
    /// says about it. A confirmation can't be at odds with another.
    fn point(&self) -> Option<(Point, Hash32)> {
        match *self {
            Thing::Vote { account, seq, order } => Some((Point::Payment(account, seq), order)),
            Thing::Confirmation => None,
            Thing::Statement(digest) => Some((Point::Statement, digest)),
            Thing::Ballot { precommit, round, id } => Some((Point::Ballot(precommit, round), id.unwrap_or_default())),
            Thing::Proposal { round, item } => Some((Point::Proposal(round), item)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Point {
    Payment(AccountId, u64),
    Statement,
    Ballot(bool, u32),
    Proposal(u32),
}

/// One thing signed, and the one-time key that signed it: number `leaf` of
/// the key tree with this root.
#[derive(Clone, Copy, Debug)]
struct Use {
    root: Hash32,
    leaf: u32,
    epoch: u64,
    message: Hash32,
    thing: Thing,
}

/// What each validator's one-time keys have signed. Only genuine signatures
/// are in it.
struct Book {
    /// The validators of every epoch so far, by epoch.
    committees: Vec<Committee>,
    previous: Hash32,
    /// Signatures from an epoch whose validators aren't known here yet.
    early: Vec<(u64, Thing, Hash32, Vote)>,
    /// The first message each one-time key was seen signing.
    signed: HashMap<(Hash32, u32), Use>,
    /// Everything signed, in the order it was seen, and the same to look up.
    uses: Vec<Use>,
    seen: HashSet<(Hash32, u32, u64, Thing)>,
    said: HashMap<(Hash32, u64, Point), Use>,
    /// One-time keys that signed two messages, votes for two orders under
    /// one number, and ordinary work done with a key kept for recovering.
    faults: Vec<String>,
    /// Closing messages of one key tree that are at odds with each other.
    contradictions: Vec<String>,
}

/// The first of the one-time keys that ordinary signing never touches: the
/// last eighth of the tree.
fn kept_from(member: &Member) -> u32 {
    (1u32 << member.height) / 8 * 7
}

impl Book {
    fn new(genesis: &Genesis) -> Book {
        Book {
            committees: vec![Committee::new(genesis)],
            previous: genesis.id(),
            early: Vec::new(),
            signed: HashMap::new(),
            uses: Vec::new(),
            seen: HashSet::new(),
            said: HashMap::new(),
            faults: Vec::new(),
            contradictions: Vec::new(),
        }
    }

    /// Notes that `vote` signs `item`, in `epoch`, if it is genuine.
    fn note(&mut self, epoch: u64, thing: Thing, item: Hash32, vote: &Vote) {
        let Some(committee) = self.committees.get(epoch as usize) else {
            self.early.push((epoch, thing, item, vote.clone()));
            return;
        };
        let Some(member) = committee.members().get(vote.validator as usize) else { return };
        let Some(batch) = merkle::root_from_path(&item, &vote.batch_path) else { return };
        let message = committee.batch_message(&batch);
        let (root, leaf) = (member.root, vote.signature.leaf);
        let first = self.signed.get(&(root, leaf)).copied();
        // One signature covers a whole batch and passes many doors.
        if first.is_none_or(|first| first.message != message) && committee.verify_item(&item, vote).is_err() {
            return;
        }
        let this = Use { root, leaf, epoch, message, thing };
        match first {
            None => {
                self.signed.insert((root, leaf), this);
            }
            // The key kept for stake proofs signs one for each stake.
            Some(first) if first.message != message && leaf != STAKE_PROOF_LEAF => {
                self.faults.push(format!("one key signed two messages:\n  {first:?}\n  {this:?}"));
            }
            Some(_) => {}
        }
        if !self.seen.insert((root, leaf, epoch, thing)) {
            return;
        }
        self.uses.push(this);
        if leaf >= kept_from(member) && !matches!(thing, Thing::Statement(_)) {
            self.faults.push(format!("signed with a key kept for recovering: {this:?}"));
        }
        if let Some((point, says)) = thing.point() {
            let first = *self.said.entry((root, epoch, point)).or_insert(this);
            if first.thing.point().map(|(_, says)| says) != Some(says) {
                let fault = format!("two answers to one question:\n  {first:?}\n  {this:?}");
                match point {
                    Point::Payment(..) => self.faults.push(fault),
                    _ => self.contradictions.push(fault),
                }
            }
        }
    }

    /// Notes a vote or a confirmation that doesn't say which epoch it is
    /// from: the latest one, or one still to come.
    fn note_latest(&mut self, thing: Thing, item: Hash32, vote: &Vote) {
        let latest = self.committees.iter().rev().take(3).find(|committee| committee.verify_item(&item, vote).is_ok());
        let epoch = latest.map_or(self.committees.len() as u64, |committee| committee.epoch());
        self.note(epoch, thing, item, vote);
    }

    fn certificate(&mut self, certificate: &Certificate) {
        let order = &certificate.order;
        let digest = order.digest(self.committees[0].network());
        for vote in &certificate.votes {
            self.note(certificate.epoch, Thing::Vote { account: order.from, seq: order.seq, order: digest }, digest, vote);
        }
    }

    fn statement(&mut self, signed: &Signed<Statement>) {
        let digest = signed.body.digest(self.committees[0].network());
        self.note(signed.body.epoch, Thing::Statement(digest), digest, &signed.proof);
        if let Some(committee) = self.committees.get(signed.body.epoch as usize) {
            for cheat in &signed.body.cheats {
                if let Some(cheater) = cheat.cheater(committee) {
                    self.faults.push(format!("proof against validator {cheater} in epoch {}: {cheat:?}", signed.body.epoch));
                }
            }
        }
    }

    fn ballot(&mut self, epoch: u64, ballot: Ballot, vote: &Vote) {
        let Ballot { precommit, round, id } = ballot;
        self.note(epoch, Thing::Ballot { precommit, round, id }, ballot.item(), vote);
    }

    fn message(&mut self, epoch: u64, message: &Message) {
        match message {
            Message::Statement(signed) => self.statement(signed),
            Message::Ballot(signed) => self.ballot(epoch, signed.body, &signed.proof),
            Message::Proposal(signed) => {
                let (proposal, item) = (&signed.body, signed.body.item());
                self.note(epoch, Thing::Proposal { round: proposal.round, item }, item, &signed.proof);
                for statement in &proposal.statements {
                    self.statement(statement);
                }
                if let Some(round) = proposal.valid_round {
                    let ballot = Ballot { precommit: false, round, id: Some(proposal.checkpoint.digest()) };
                    for vote in &proposal.backers {
                        self.ballot(epoch, ballot, vote);
                    }
                }
            }
            Message::Decided(decided) => self.decided(decided),
        }
    }

    /// Notes the ballots behind a checkpoint, and follows it to the next
    /// epoch's validators if it is the next in line.
    fn decided(&mut self, decided: &Decided) {
        let checkpoint = &decided.checkpoint;
        let ballot = Ballot { precommit: true, round: decided.round, id: Some(checkpoint.digest()) };
        for vote in &decided.precommits {
            self.ballot(checkpoint.epoch, ballot, vote);
        }
        let committee = self.committees.last().expect("there is always the first");
        let next = checkpoint.epoch == committee.epoch() && checkpoint.previous == self.previous;
        if !next || close::verify_decided(committee, decided).is_err() {
            return;
        }
        self.committees.push(committee.following(checkpoint.validators.clone()).with_target(checkpoint.target));
        self.previous = checkpoint.digest();
        for (epoch, thing, item, vote) in std::mem::take(&mut self.early) {
            self.note(epoch, thing, item, &vote);
        }
    }

    /// Takes in one request that passed a door, and its answer if there was
    /// one.
    fn hear(&mut self, request: &Request, response: Option<&Response>) {
        match request {
            Request::Close { epoch, message } => self.message(*epoch, message),
            Request::SubmitCertificate(certificate) | Request::Confirm(certificate) => self.certificate(certificate),
            _ => {}
        }
        match (request, response) {
            (Request::SubmitOrder(signed), Some(Response::Vote(vote))) => {
                let (account, seq) = (signed.order.from, signed.order.seq);
                let order = signed.order.digest(self.committees[0].network());
                self.note_latest(Thing::Vote { account, seq, order }, order, vote);
            }
            (Request::Confirm(certificate), Some(Response::Confirmed(confirmation))) => {
                let item = confirmation_item(&certificate.order.digest(self.committees[0].network()));
                self.note(certificate.epoch, Thing::Confirmation, item, confirmation);
            }
            (_, Some(Response::Certificate(Some(certificate)))) => self.certificate(certificate),
            (_, Some(Response::Certs { certs, .. } | Response::Payments(certs))) => {
                certs.iter().for_each(|certificate| self.certificate(certificate));
            }
            (_, Some(Response::Sync { epoch, certs, messages, decided, .. })) => {
                certs.iter().for_each(|certificate| self.certificate(certificate));
                messages.iter().for_each(|message| self.message(*epoch, message));
                decided.iter().for_each(|decided| self.decided(decided));
            }
            (_, Some(Response::Checkpoints(chain))) => chain.iter().for_each(|decided| self.decided(decided)),
            _ => {}
        }
    }
}

/// What a door passes on to the book.
enum Heard {
    // Boxed: a certificate with its votes is large.
    Passed(Box<(Request, Option<Response>)>),
    /// Answered once all that was heard before is in the book.
    Settle(Sender<()>),
}

/// Reads everything validators, wallets and tests say to each other, and
/// keeps the book of what was signed. Each validator is known to the network
/// by the address of a door that leads to it, so nothing that leaves one
/// gets past.
struct Witness {
    heard: Sender<Heard>,
    book: Arc<Mutex<Book>>,
    /// The validators' own addresses, to ask for a checkpoint that passed
    /// no door.
    behind: Arc<Mutex<Vec<String>>>,
}

impl Witness {
    /// Puts a door in front of every validator of `net`, which must not have
    /// started: the genesis file names the doors.
    fn over(net: &mut TestNet) -> Witness {
        let (heard, hearing) = mpsc::channel();
        let doors: Vec<String> = net.direct.iter().map(|direct| door(direct.clone(), heard.clone())).collect();
        for (validator, door) in net.genesis.validators.iter_mut().zip(doors) {
            validator.address = door;
        }
        net.genesis.start_time = now();
        net.network = net.genesis.id();
        let book = Arc::new(Mutex::new(Book::new(&net.genesis)));
        let behind = Arc::new(Mutex::new(net.direct.clone()));
        let witness = Witness { heard, book: book.clone(), behind: behind.clone() };
        thread::spawn(move || {
            loop {
                match hearing.recv_timeout(Duration::from_millis(200)) {
                    Ok(Heard::Passed(passed)) => book.lock().unwrap().hear(&passed.0, passed.1.as_ref()),
                    Ok(Heard::Settle(settled)) => {
                        fetch_checkpoints(&book, &behind.lock().unwrap().clone());
                        let _ = settled.send(());
                    }
                    Err(RecvTimeoutError::Timeout) => fetch_checkpoints(&book, &behind.lock().unwrap().clone()),
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        witness
    }

    /// The address of a new door to the validator at `direct`.
    fn door(&self, direct: String) -> String {
        self.behind.lock().unwrap().push(direct.clone());
        door(direct, self.heard.clone())
    }

    /// The book, with everything in it that has passed a door until now.
    fn book(&self) -> MutexGuard<'_, Book> {
        let (settled, wait) = mpsc::channel();
        self.heard.send(Heard::Settle(settled)).unwrap();
        wait.recv().expect("the witness stopped on a fault");
        self.book.lock().unwrap()
    }

    /// How much is in the book, to look at only what comes later (`since`).
    fn so_far(&self) -> usize {
        self.book().uses.len()
    }

    /// What the key tree with this root was first seen signing after
    /// `so_far` was `from`.
    fn since(&self, from: usize, root: &Hash32) -> Vec<Use> {
        self.book().uses[from..].iter().filter(|used| used.root == *root).copied().collect()
    }

    /// Panics if any one-time key signed two messages, or any key tree
    /// voted for two orders under one number in one epoch.
    fn assert_no_reuse(&self) {
        // Not with the book in hand: a panic would close it for good.
        let faults = self.book().faults.clone();
        assert!(faults.is_empty(), "{} in all, the first: {}", faults.len(), faults[0]);
    }

    /// Panics if any key tree said two different things at one point of a
    /// close as well.
    fn assert_all_well(&self) {
        self.assert_no_reuse();
        let faults = self.book().contradictions.clone();
        assert!(faults.is_empty(), "{} in all, the first: {}", faults.len(), faults[0]);
    }
}

/// Asks for the checkpoints the book lacks, when it holds signatures from
/// an epoch whose validators it doesn't know.
fn fetch_checkpoints(book: &Mutex<Book>, behind: &[String]) {
    let lacking = |book: &Book| (!book.early.is_empty()).then(|| book.committees.len() as u64 - 1);
    for address in behind {
        let Some(from) = lacking(&book.lock().unwrap()) else { return };
        let request = Request::Checkpoints { from, max: 32 };
        if let Ok(response) = rpc(address, &request, Duration::from_secs(2)) {
            book.lock().unwrap().hear(&request, Some(&response));
        }
    }
}

/// An address that leads to the validator at `direct`. Everything that
/// passes is heard before it goes on, so that whoever has an answer can
/// already find it in the book.
fn door(direct: String, heard: Sender<Heard>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    thread::spawn(move || {
        for asker in listener.incoming().flatten() {
            let (direct, heard) = (direct.clone(), heard.clone());
            thread::spawn(move || pass_on(asker, &direct, &heard));
        }
    });
    address
}

fn pass_on(mut asker: TcpStream, direct: &str, heard: &Sender<Heard>) {
    let _ = asker.set_nodelay(true);
    let mut validator: Option<TcpStream> = None;
    while let Ok(Some(frame)) = read_frame(&mut asker) {
        let request = borsh::from_slice::<Request>(&frame).ok();
        let mut answer = None;
        // Twice: the validator closes a connection that was idle for long.
        for _ in 0..2 {
            if validator.is_none() {
                validator = TcpStream::connect(direct).ok();
            }
            let Some(open) = validator.as_mut() else { break };
            let _ = open.set_nodelay(true);
            answer = write_frame(open, &frame).and_then(|()| read_frame(open)).ok().flatten();
            if answer.is_some() {
                break;
            }
            validator = None;
        }
        // What was said counts whether or not anyone was there to hear it.
        if let Some(request) = request {
            let response = answer.as_ref().and_then(|answer| borsh::from_slice::<Response>(answer).ok());
            let _ = heard.send(Heard::Passed(Box::new((request, response))));
        }
        let Some(answer) = answer else { return };
        if write_frame(&mut asker, &answer).is_err() {
            return;
        }
    }
}

/// Epochs of `epoch` seconds, seats heavy enough that a stake doesn't push
/// them out, and validators that check each other several times a second.
fn short(epoch: u64) -> Options {
    Options {
        epoch,
        seat: 1_000,
        min_stake: 10,
        crowd: 1,
        check: Duration::from_millis(100),
        delegation_from: Some(0),
        ..Options::default()
    }
}

/// A network whose validators are all behind the doors of a witness, and
/// ready to sign.
fn watched(name: &str, options: Options) -> (TestNet, Witness) {
    let (mut net, listeners) = TestNet::prepare(name, options);
    let witness = Witness::over(&mut net);
    start_seats(&mut net, listeners, |_, _| {});
    (net, witness)
}

fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        match entry.file_type()?.is_dir() {
            true => copy_folder(&entry.path(), &to.join(entry.file_name()))?,
            false => {
                fs::copy(entry.path(), to.join(entry.file_name()))?;
            }
        }
    }
    Ok(())
}

fn root_of(key: &ValidatorKey) -> Hash32 {
    KeyTree::generate(key.seed, key.height).root()
}

impl TestNet {
    fn data(&self, v: usize) -> PathBuf {
        self.dir.join(format!("data-{v}"))
    }

    fn node(&self, v: usize) -> &Node {
        self.nodes[v].as_ref().expect("it is running")
    }

    /// The root of the key tree validator `v` signs with, by its files.
    fn root(&self, v: usize) -> Hash32 {
        let renewed = self.data(v).join("current.key");
        root_of(&if renewed.exists() { ValidatorKey::load(&renewed).unwrap() } else { self.keys[v].clone() })
    }

    /// The validator with this key tree, as the checkpoints list it now.
    fn listed(&self, client: &Client, root: &Hash32) -> Option<Member> {
        client.follow();
        client.committee().members().iter().find(|member| member.root == *root).cloned()
    }

    /// Starts a validator that is not in the genesis file and that no stake
    /// names yet. Returns its number in `net`, which looks after it like the
    /// others from then on.
    fn unstaked(&mut self) -> usize {
        let v = self.nodes.len();
        let key = ValidatorKey { seed: [90 + v as u8; 32], height: self.options.height };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        self.direct.push(listener.local_addr().unwrap().to_string());
        self.keys.push(key.clone());
        self.nodes.push(Some(Node::start(self.config(v), Some(listener)).unwrap()));
        v
    }

    /// Starts a validator that is not in the genesis file, behind a door,
    /// and has wallet `from` stake behind it.
    fn join(&mut self, witness: &Witness, from: &str, amount: u64) -> usize {
        let v = self.unstaked();
        let address = witness.door(self.direct[v].clone());
        self.join_at(v, address, from, amount);
        v
    }

    /// Has wallet `from` stake behind newcomer `v` at `address`, and waits
    /// until a checkpoint has chosen it.
    fn join_at(&self, v: usize, address: String, from: &str, amount: u64) {
        self.stake_for(from, &self.keys[v], address, amount);
        wait_until("the newcomer is chosen and may sign", || self.info(v).validator.is_some() && self.node(v).ready());
    }

    /// Waits for the next epoch to begin.
    fn wait_next_epoch(&self) -> u64 {
        let another = self.running()[0];
        let next = self.info(another).epoch + 1;
        wait_up_to(20 + 2 * self.options.epoch, "the next epoch begins", || self.info(another).epoch >= next);
        next
    }

    /// Starts one more server with validator `v`'s key, on `folder`.
    fn elsewhere(&self, witness: &Witness, v: usize, folder: &Path) -> Node {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        witness.door(listener.local_addr().unwrap().to_string());
        let config = NodeConfig { data_dir: folder.to_path_buf(), ..self.config(v) };
        Node::start(config, Some(listener)).unwrap()
    }

    /// Copies the folder of validator `v` while it runs, as a host's
    /// snapshot of its server would: all of it as it was at one moment.
    fn snapshot(&self, v: usize) -> PathBuf {
        static COPIES: AtomicU64 = AtomicU64::new(0);
        let copy = self.dir.join(format!("copy-{}", COPIES.fetch_add(1, Ordering::Relaxed)));
        wait_until("a copy is made between two changes", || {
            let _ = fs::remove_dir_all(&copy);
            let still = |info: &NodeInfo| (info.epoch, info.closing, info.keys_used, info.certificates);
            let before = self.info(v);
            let copied = copy_folder(&self.data(v), &copy).is_ok();
            copied && !before.closing && still(&self.info(v)) == still(&before)
        });
        copy
    }

    /// Stops validator `v`, does `change` to its folder, and starts it again
    /// without waiting for anything.
    fn changed(&mut self, witness: &Witness, v: usize, change: impl FnOnce(&Path)) -> Changed {
        let root = self.root(v);
        let was = self.listed(&self.client(), &root).expect("it is one of the validators");
        self.stop(v);
        // The last things it said are still on their way.
        thread::sleep(Duration::from_millis(100));
        change(&self.data(v));
        let uses = witness.so_far();
        let another = self.running()[0];
        let epoch = self.info(another).epoch;
        self.start_again(v);
        Changed { v, was, epoch, uses }
    }

    /// Stops validator `v` and starts it again with a copy of its folder
    /// from earlier.
    fn put_back(&mut self, witness: &Witness, v: usize, copy: &Path) -> Changed {
        self.changed(witness, v, |data| {
            fs::remove_dir_all(data).unwrap();
            copy_folder(copy, data).unwrap();
        })
    }

    /// Waits until `epochs` more epochs have begun.
    fn wait_epochs(&self, epochs: u64) {
        let another = self.running()[0];
        let until = self.info(another).epoch + epochs;
        wait_up_to(20 + 2 * epochs * self.options.epoch, "a few epochs go by", || self.info(another).epoch >= until);
    }

    /// Panics if any validator has lost its stake for signing twice.
    fn assert_no_stake_taken(&self) {
        let (client, alice) = (self.client(), self.address("alice"));
        let mut taken = 0;
        wait_until("the last checkpoint is read", || {
            client.follow();
            taken = client.proven(&FORFEITED).map_or(0, |account| account.balance);
            // Between two epochs the validators prove nothing.
            client.proven(&alice).is_some()
        });
        assert_eq!(taken, 0, "a stake was taken");
    }

    /// Long enough for every validator to have asked every other for the
    /// mark of its key, with the `check` of `short`.
    fn wait_for_marks(&self) {
        thread::sleep(Duration::from_millis(1500));
    }
}

/// A validator started again on a folder that is not as it left it.
struct Changed {
    v: usize,
    /// How the checkpoints listed it.
    was: Member,
    /// The epoch the network was in.
    epoch: u64,
    /// How much the witness had in its book.
    uses: usize,
}

impl Changed {
    /// Panics if its key tree has signed anything since but closing
    /// statements: none in the epoch it came back in and one at most in
    /// each later one, with keys from the last eighth of the tree.
    fn assert_silent(&self, witness: &Witness) {
        let mut epochs = HashSet::new();
        for used in witness.since(self.uses, &self.was.root) {
            assert!(matches!(used.thing, Thing::Statement(_)), "it signed {used:?}");
            assert!(used.leaf >= kept_from(&self.was), "its statement is signed with an ordinary key: {used:?}");
            assert!(used.epoch > self.epoch, "it came back in epoch {}, and signed in it: {used:?}", self.epoch);
            assert!(epochs.insert(used.epoch), "it made two statements in one epoch: {used:?}");
        }
    }

    /// Waits until it has found out that its records are old, and says so.
    fn finds_out(&self, net: &TestNet) {
        let node = net.node(self.v);
        wait_until("it finds out that its records are old", || {
            assert!(!node.ready(), "it takes its records for current");
            node.trouble().is_some()
        });
        assert!(net.data(self.v).join("restored").exists());
        println!("epoch {}: {}", self.epoch, node.trouble().unwrap());
    }

    /// Sees it through: it signs nothing it should not, a checkpoint gives
    /// it a new key tree with all else as it was, and with that it is a
    /// validator like the others again. Returns the new tree's root.
    fn recovers(&self, net: &TestNet, witness: &Witness) -> Hash32 {
        let client = net.client();
        let (node, data) = (net.node(self.v), net.data(self.v));
        let mut taken: Vec<Member> = Vec::new();
        wait_up_to(30 + 8 * net.options.epoch, "it signs with a new key tree", || {
            self.assert_silent(witness);
            let signs = node.ready();
            client.follow();
            let committee = client.committee();
            let now = committee.members().iter().find(|member| member.address == self.was.address).expect("it is listed");
            if now.root != self.was.root && taken.last() != Some(now) {
                taken.push(now.clone());
            }
            signs && taken.last().is_some_and(|now| now.root == net.root(self.v))
        });
        // Restarted before a checkpoint took the tree it had named, it makes
        // another one: the first may be in a copy's hands too. It names that
        // one the same way, and does nothing else with the first.
        let now = taken.pop().unwrap();
        for passed in &taken {
            for used in witness.since(self.uses, &passed.root) {
                assert!(matches!(used.thing, Thing::Statement(_)) && used.leaf >= kept_from(passed), "it signed {used:?}");
            }
        }
        assert_eq!(now, Member { root: now.root, ..self.was.clone() }, "only its key tree changed");
        assert!(net.listed(&client, &self.was.root).is_none(), "the old key tree is no longer listed");
        assert_eq!(node.trouble(), None);
        assert!(!data.join("restored").exists() && !data.join("fresh.key").exists());
        assert_eq!(net.root(self.v), now.root);
        // It takes part in payments and in the next close.
        let carol = net.address("carol");
        let since = || witness.since(self.uses, &now.root);
        wait_until("it votes and confirms again", || {
            net.pay_through("bob", carol, 1);
            let since = since();
            let voted = since.iter().any(|used| matches!(used.thing, Thing::Vote { .. }));
            voted && since.iter().any(|used| used.thing == Thing::Confirmation)
        });
        wait_up_to(30 + 2 * net.options.epoch, "it closes an epoch with the others", || {
            let since = since();
            let stated = since.iter().any(|used| matches!(used.thing, Thing::Statement(_)));
            stated && since.iter().any(|used| matches!(used.thing, Thing::Ballot { .. }))
        });
        if let Some(account) = now.account {
            wait_until("its stake is read", || stake_of(&client, &account).0 > 0);
            assert_eq!(stake_of(&client, &account).0, now.stake);
        }
        net.assert_no_stake_taken();
        self.assert_silent(witness);
        witness.assert_all_well();
        now.root
    }

    /// Sees that it signs nothing whatever, with any of its key trees,
    /// however long it runs, and says what is wrong.
    fn stays_silent(&self, net: &TestNet, witness: &Witness, roots: &[Hash32]) {
        let node = net.node(self.v);
        wait_until("it says what is wrong", || node.trouble().is_some());
        net.wait_epochs(4);
        for root in roots {
            let since = witness.since(self.uses, root);
            assert!(since.is_empty(), "it signed {:?}", since[0]);
        }
        assert!(!node.ready());
        println!("for good: {}", node.trouble().expect("still"));
        witness.assert_all_well();
    }
}

/// Waits until validator `v` may sign, and sees that it is the validator it
/// was, with nothing to say to its operator.
fn as_before(net: &TestNet, v: usize, root: Hash32) {
    let node = net.node(v);
    wait_until("it may sign again", || node.ready());
    assert_eq!(node.trouble(), None);
    assert!(!net.data(v).join("restored").exists());
    assert_eq!(net.root(v), root);
}

/// Pays from alice to bob, one payment after another on a thread of its own
/// whatever happens to the validators, until dropped.
struct Payer {
    stopping: Arc<AtomicBool>,
    paid: Arc<AtomicU64>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Payer {
    fn start(net: &TestNet) -> Payer {
        let (stopping, paid) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU64::new(0)));
        let (stop, count) = (stopping.clone(), paid.clone());
        let (client, mut wallet, network, bob) = (net.client(), net.wallet("alice"), net.network, net.address("bob"));
        let thread = thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                client.follow();
                let status = client.account(&wallet.address(), wallet.next_seq());
                let signed = wallet.sign_order(status.seq, bob, 1, status.signer.as_ref(), &network).unwrap();
                while client.pay(&signed, Duration::from_secs(5)).is_err()
                    && client.account(&wallet.address(), status.seq).seq == status.seq
                    && !stop.load(Ordering::SeqCst)
                {}
                if client.account(&wallet.address(), status.seq).seq == status.seq {
                    return;
                }
                wallet.confirm(status.seq).unwrap();
                count.fetch_add(1, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(150));
            }
        });
        Payer { stopping, paid, thread: Some(thread) }
    }

    /// Stops paying, and says how many payments went through.
    fn stop(mut self) -> u64 {
        self.stopping.store(true, Ordering::SeqCst);
        self.thread.take().unwrap().join().expect("the payer stopped on a fault");
        self.paid.load(Ordering::SeqCst)
    }
}

impl Drop for Payer {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::SeqCst);
    }
}

/// The usual case: a staked validator's server goes back to a backup from
/// some epochs ago.
#[test]
fn a_staked_validator_put_back_some_epochs_gets_a_new_key_and_keeps_its_stake() {
    let (mut net, witness) = watched("restored-staked", short(3));
    let v = net.join(&witness, "alice", 200);
    let carol = net.address("carol");
    net.pay_through("bob", carol, 1);
    let copy = net.snapshot(v);
    for _ in 0..2 {
        net.wait_epochs(1);
        net.pay_through("bob", carol, 1);
    }
    let changed = net.put_back(&witness, v, &copy);
    changed.finds_out(&net);
    changed.recovers(&net, &witness);
}

#[test]
fn a_launch_seat_put_back_some_epochs_gets_a_new_key_and_keeps_its_seat() {
    let (mut net, witness) = watched("restored-seat", short(3));
    let carol = net.address("carol");
    net.pay_through("bob", carol, 1);
    let copy = net.snapshot(1);
    for _ in 0..2 {
        net.wait_epochs(1);
        net.pay_through("bob", carol, 1);
    }
    let changed = net.put_back(&witness, 1, &copy);
    assert_eq!(changed.was.seat, Some(1));
    changed.finds_out(&net);
    changed.recovers(&net, &witness);
}

/// All that is left of a validator is its key file.
#[test]
fn a_validator_with_nothing_but_its_key_file_gets_a_new_key() {
    let (mut net, witness) = watched("restored-key-only", short(3));
    let v = net.join(&witness, "alice", 200);
    net.pay_through("bob", net.address("carol"), 1);
    net.wait_epochs(2);
    let changed = net.changed(&witness, v, |data| fs::remove_dir_all(data).unwrap());
    changed.finds_out(&net);
    changed.recovers(&net, &witness);
}

/// Copied and put back within one epoch, with no checkpoint in between that
/// could show anything, and no other validator asking for marks: the votes
/// in the payments' certificates tell.
#[test]
fn a_validator_put_back_within_an_epoch_is_told_by_its_votes() {
    let options = Options { check: Duration::from_secs(3600), ..short(12) };
    let (mut net, witness) = watched("restored-votes", options);
    let carol = net.address("carol");
    net.pay_through("bob", carol, 1);
    // A certificate holds the votes of the first validators in the list.
    let copy = net.snapshot(0);
    // Each takes two signatures of every validator, so these pass the end of
    // the few keys it sets aside on disk at a time.
    for _ in 0..15 {
        net.pay_through("bob", carol, 1);
    }
    let changed = net.put_back(&witness, 0, &copy);
    assert_eq!(changed.epoch, 0, "the epoch was over before the test got going");
    changed.finds_out(&net);
    assert_eq!(net.info(1).epoch, 0, "it was a checkpoint that told");
    net.pay_through("bob", carol, 1);
    changed.recovers(&net, &witness);
}

/// The same with a single vote in between, which no certificate holds. The
/// others have only the mark they asked for since. It must not vote again
/// under that number.
#[test]
fn a_validator_put_back_past_one_vote_is_told_by_its_mark() {
    let (mut net, witness) = watched("restored-mark", short(12));
    let v = net.join(&witness, "w0", 200);
    // Not at an epoch's end.
    net.wait_epochs(1);
    let (bob, carol) = (net.address("bob"), net.address("carol"));
    let (to_bob, to_carol) = (net.raw_order("alice", 0, bob, 5), net.raw_order("alice", 0, carol, 5));
    net.pay_through("bob", carol, 1);
    net.wait_for_marks();
    let copy = net.snapshot(v);
    let door = net.listed(&net.client(), &net.root(v)).unwrap().address;
    let submit = |order: &SignedOrder| rpc(&door, &Request::SubmitOrder(order.clone()), Duration::from_secs(5)).unwrap();
    assert!(matches!(submit(&to_bob), Response::Vote(_)));
    net.wait_for_marks();

    let changed = net.put_back(&witness, v, &copy);
    let node = net.node(v);
    let until = Instant::now() + Duration::from_secs(4);
    while Instant::now() < until {
        let answer = submit(&to_carol);
        assert!(matches!(answer, Response::Unavailable(_)), "it answered {answer:?}");
        assert!(!node.ready());
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(net.info(0).epoch, changed.epoch, "the epoch was over before the test was");
    changed.finds_out(&net);
    changed.recovers(&net, &witness);
}

/// Only the file that counts its one-time keys is gone.
fn loses_its_count(name: &str, epoch: u64, wait: impl Fn(&TestNet)) {
    let (mut net, witness) = watched(name, short(epoch));
    net.pay_through("bob", net.address("carol"), 1);
    wait(&net);
    let changed = net.changed(&witness, 2, |data| {
        let counts = fs::read_dir(data).unwrap().map(|entry| entry.unwrap().path());
        let counts: Vec<PathBuf> =
            counts.filter(|path| path.file_name().unwrap().to_str().unwrap().starts_with("leaf-")).collect();
        assert!(!counts.is_empty(), "there is no such file");
        counts.iter().for_each(|count| fs::remove_file(count).unwrap());
    });
    changed.finds_out(&net);
    changed.recovers(&net, &witness);
}

#[test]
fn a_validator_that_lost_its_key_count_is_told_by_its_own_checkpoints() {
    loses_its_count("restored-count", 3, |net| net.wait_epochs(2));
}

#[test]
fn a_validator_that_lost_its_key_count_within_an_epoch_is_told_by_its_own_mark() {
    loses_its_count("restored-count-within", 10, |net| net.wait_for_marks());
}

/// Pays until `done`, which takes a validator past half of its keys or so.
fn pay_until(net: &TestNet, what: &str, mut done: impl FnMut() -> bool) {
    let bob = net.address("bob");
    wait_up_to(120, what, || {
        done() || {
            net.pay_through("alice", bob, 1);
            false
        }
    });
}

/// The backup is from before the validator replaced its key tree, and holds
/// only a key the network no longer lists. There is nothing it can sign.
#[test]
fn a_backup_with_only_a_replaced_key_is_silent_for_good_and_says_so() {
    let (mut net, witness) = watched("restored-replaced", short(3));
    let first = net.root(3);
    net.pay_through("alice", net.address("bob"), 1);
    let copy = net.snapshot(3);
    pay_until(&net, "the validator replaces its key tree", || net.root(3) != first);
    let second = net.root(3);
    net.wait_epochs(1);
    let changed = net.put_back(&witness, 3, &copy);
    assert_eq!(changed.was.root, second);
    changed.stays_silent(&net, &witness, &[first, second]);
    // Starting it again changes nothing.
    net.stop(3);
    net.start_again(3);
    changed.stays_silent(&net, &witness, &[first, second]);
    // The others go on without it.
    net.pay_through("bob", net.address("carol"), 1);
}

/// The backup is from after the validator made its next key tree and before
/// a checkpoint adopted it, so it does hold the key the network now lists.
#[test]
fn a_backup_with_the_next_key_in_it_recovers_with_that_key() {
    let (mut net, witness) = watched("restored-next", short(4));
    let mut copied = None;
    for _ in 0..4 {
        let next = net.data(3).join("next.key");
        pay_until(&net, "the validator makes its next key tree", || next.exists());
        let (copy, first) = (net.snapshot(3), net.root(3));
        // Not if a checkpoint got in between.
        if copy.join("next.key").exists() {
            copied = Some((copy, first));
            break;
        }
    }
    let (copy, first) = copied.expect("a copy with the next key in it");
    let next = root_of(&ValidatorKey::load(&copy.join("next.key")).unwrap());
    wait_until("a checkpoint adopts it", || net.root(3) == next);
    net.pay_through("bob", net.address("carol"), 1);
    net.wait_epochs(1);
    let changed = net.put_back(&witness, 3, &copy);
    assert_eq!(changed.was.root, next);
    changed.finds_out(&net);
    let fresh = changed.recovers(&net, &witness);
    assert!(fresh != first && fresh != next);
    assert!(witness.since(changed.uses, &first).is_empty());
}

/// Nothing is wrong with a validator that is stopped and started again,
/// however often, while payments go on.
#[test]
fn a_validator_restarted_time_and_again_while_paying_is_as_before() {
    // Keys enough that it doesn't get to replacing them.
    let (mut net, witness) = watched("restored-not-restarts", Options { height: 10, ..short(3) });
    let v = net.join(&witness, "w0", 200);
    let payer = Payer::start(&net);
    for victim in [v, 0] {
        let root = net.root(victim);
        for round in 0..5 {
            net.stop(victim);
            thread::sleep(Duration::from_millis(100 * round));
            net.start_again(victim);
            as_before(&net, victim, root);
            thread::sleep(Duration::from_millis(300));
        }
    }
    let paid = payer.stop();
    println!("{paid} payments");
    assert!(paid > 10);
    witness.assert_all_well();
}

#[test]
fn a_validator_away_for_several_epochs_is_as_before() {
    let (mut net, witness) = watched("restored-not-away", short(2));
    let v = net.join(&witness, "w0", 200);
    let (bob, root) = (net.address("bob"), net.root(v));
    net.pay_through("alice", bob, 1);
    net.stop(v);
    for _ in 0..4 {
        net.pay_through("alice", bob, 1);
        net.wait_epochs(1);
    }
    let uses = witness.so_far();
    net.start_again(v);
    as_before(&net, v, root);
    wait_until("it votes again", || {
        net.pay_through("alice", bob, 1);
        witness.since(uses, &root).iter().any(|used| matches!(used.thing, Thing::Vote { .. }))
    });
    net.wait_epochs(2);
    as_before(&net, v, root);
    assert!(net.listed(&net.client(), &root).is_some());
    witness.assert_all_well();
}

/// The whole network goes down and comes back: nobody is there to vouch for
/// anyone but validators that are waiting for the same.
#[test]
fn a_network_that_was_down_altogether_starts_again_as_before() {
    let (mut net, witness) = watched("restored-not-down", short(4));
    let bob = net.address("bob");
    let roots: Vec<Hash32> = (0..4).map(|v| net.root(v)).collect();
    // For a moment, and past the end of an epoch.
    for down in [0, 6] {
        net.pay_through("alice", bob, 1);
        (0..4).for_each(|v| net.stop(v));
        thread::sleep(Duration::from_secs(down));
        (0..4).for_each(|v| net.start_again(v));
        (0..4).for_each(|v| as_before(&net, v, roots[v]));
        net.pay_through("alice", bob, 1);
        net.wait_epochs(2);
        net.wait_until_level();
    }
    (0..4).for_each(|v| as_before(&net, v, roots[v]));
    assert_eq!(net.view(0, &bob).balance, START as i128 + 4);
    witness.assert_all_well();
}

#[test]
fn a_validator_restarted_in_the_middle_of_a_close_is_as_before() {
    let (mut net, witness) = watched("restored-not-closing", short(2));
    let bob = net.address("bob");
    let mut within = 0;
    for round in 0..6 {
        let v = round % 4;
        let root = net.root(v);
        net.pay_through("alice", bob, 1);
        let deadline = Instant::now() + Duration::from_secs(20);
        while !net.info(v).closing {
            assert!(Instant::now() < deadline, "no close began");
            thread::sleep(Duration::from_millis(1));
        }
        // At different points of it.
        thread::sleep(Duration::from_millis(5 * round as u64));
        within += usize::from(net.info(v).closing);
        net.stop(v);
        net.start_again(v);
        as_before(&net, v, root);
    }
    println!("{within} of 6 were stopped within a close");
    net.wait_until_level();
    witness.assert_all_well();
}

/// A validator that is recovering is stopped and started again itself: in
/// the epoch it sits out, and right after the statement that names its new
/// key.
#[test]
fn a_restored_validator_that_is_restarted_recovers_all_the_same() {
    let (mut net, witness) = watched("restored-twice", short(4));
    let v = net.join(&witness, "alice", 200);
    let carol = net.address("carol");
    net.pay_through("bob", carol, 1);
    let copy = net.snapshot(v);
    net.wait_epochs(2);
    net.pay_through("bob", carol, 1);
    let changed = net.put_back(&witness, v, &copy);
    changed.finds_out(&net);
    for _ in 0..2 {
        net.stop(v);
        net.start_again(v);
        changed.finds_out(&net);
        net.pay_through("bob", carol, 1);
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    while witness.since(changed.uses, &changed.was.root).is_empty() {
        assert!(Instant::now() < deadline, "it made no statement");
        thread::sleep(Duration::from_millis(1));
    }
    net.stop(v);
    net.start_again(v);
    changed.recovers(&net, &witness);
}

/// A host that restarts its server again and again puts a recovering
/// validator off only for as long as it is down: it goes on from where it was.
#[test]
fn a_restored_validator_that_is_restarted_every_epoch_recovers_on_time() {
    let (mut net, witness) = watched("restored-hourly", short(5));
    let v = net.join(&witness, "w0", 200);
    let carol = net.address("carol");
    net.pay_through("bob", carol, 1);
    let copy = net.snapshot(v);
    net.wait_epochs(2);
    net.pay_through("bob", carol, 1);
    net.wait_next_epoch();
    let changed = net.put_back(&witness, v, &copy);
    changed.finds_out(&net);
    // It is held up while the epoch lasts in which it was put back, and
    // restarted when each of the next ones begins.
    let mut begun = 0;
    while !net.node(v).ready() {
        begun = net.wait_next_epoch();
        if net.node(v).ready() {
            break;
        }
        assert!(begun < changed.epoch + 4, "put back in epoch {}, it still has no new key", changed.epoch);
        net.stop(v);
        net.start_again(v);
        thread::sleep(Duration::from_millis(500));
    }
    println!("put back in epoch {}, it signs again in epoch {begun}", changed.epoch);
    changed.recovers(&net, &witness);
}

/// The stake moves to a new key on a new server in the very epoch in which
/// the old server, back from a backup, would have named a new key of its own.
#[test]
fn a_stake_moved_to_another_key_stays_there_when_the_old_server_comes_back() {
    let (mut net, witness) = watched("restored-moved", short(6));
    let v = net.join(&witness, "w0", 200);
    let (carol, old) = (net.address("carol"), net.root(v));
    net.pay_through("bob", carol, 1);
    let copy = net.snapshot(v);
    net.wait_epochs(1);
    net.pay_through("bob", carol, 1);
    let new = net.unstaked();
    let address = witness.door(net.direct[new].clone());
    let changed = net.put_back(&witness, v, &copy);
    changed.finds_out(&net);
    // The epoch in which it recovers if nothing else happens.
    net.wait_next_epoch();
    net.join_at(new, address.clone(), "w0", 1);
    let (client, root) = (net.client(), net.root(new));
    let listed = net.listed(&client, &root).expect("the new key is listed");
    assert_eq!((listed.address, listed.stake), (address, 201));
    assert!(net.listed(&client, &old).is_none());
    changed.stays_silent(&net, &witness, &[old]);
    assert!(net.node(v).trouble().unwrap().contains("stop this one for good"));
    as_before(&net, new, root);
    assert!(net.listed(&client, &root).is_some());
    net.assert_no_stake_taken();
}

/// The same with a validator that is well, and about to renew its key tree
/// when its stake moves to another one.
#[test]
fn a_stake_moved_to_another_key_stays_there_when_the_old_one_is_due_for_renewal() {
    let (mut net, witness) = watched("restored-moved-renewal", short(6));
    let v = net.join(&witness, "w0", 200);
    let new = net.unstaked();
    let address = witness.door(net.direct[new].clone());
    let next = net.data(v).join("next.key");
    // It makes one when half of its keys are used: early in an epoch here, so
    // that the stake moves in the same one.
    let half = (1 << net.options.height) / 2;
    pay_until(&net, "it has used nearly half of its keys", || net.info(v).keys_used + 40 >= half);
    let epoch = net.wait_next_epoch();
    let mut renewed = None;
    pay_until(&net, "it has its next key tree ready", || {
        renewed = ValidatorKey::load(&next).ok().map(|key| root_of(&key));
        renewed.is_some()
    });
    let (old, renewed) = (net.root(v), renewed.unwrap());
    net.stake_for("w0", &net.keys[new], address.clone(), 1);
    assert_eq!((net.info(0).epoch, net.info(v).keys_used < 2 * half), (epoch, true), "the epoch was too short");
    wait_until("the newcomer is chosen and may sign", || net.info(new).validator.is_some() && net.node(new).ready());
    assert_eq!(net.root(v), old, "it was renewed");
    let (client, root) = (net.client(), net.root(new));
    let listed = net.listed(&client, &root).expect("the new key is listed");
    assert_eq!((listed.address, listed.stake), (address, 201));
    net.wait_epochs(2);
    assert!(net.listed(&client, &old).is_none() && net.listed(&client, &renewed).is_none());
    assert!(net.listed(&client, &root).is_some());
    as_before(&net, new, root);
    witness.assert_all_well();
}

/// A validator goes on asking for the notes the others keep for it once it
/// may sign. Nothing is paid here, so nothing else could tell.
#[test]
fn a_validator_goes_on_reading_its_notes_while_it_runs() {
    let (mut net, witness) = watched("restored-goes-on", short(5));
    let v = net.join(&witness, "w0", 200);
    let root = net.root(v);
    net.pay_through("bob", net.address("carol"), 1);
    net.wait_next_epoch();
    net.stop(v);
    let folder = net.dir.join("elsewhere");
    copy_folder(&net.data(v), &folder).unwrap();
    net.start_again(v);
    let second = net.elsewhere(&witness, v, &folder);
    wait_up_to(4, "it stops signing within the epoch", || second.trouble().is_some());
    net.wait_epochs(4);
    println!("for good: {}", second.trouble().expect("still"));
    assert!(!second.ready());
    second.stop();
    as_before(&net, v, root);
    net.assert_no_stake_taken();
    witness.assert_all_well();
}

/// An address that leads to the validator at `direct`, and hangs up on
/// whoever asks there about a key tree that is not one of `known`.
fn hangs_up(direct: String, known: Vec<Hash32>) -> String {
    in_front_of(direct, move |request| match request {
        Request::KeyMark(asked) if !known.contains(asked) => Answer::HangUp,
        _ => Answer::PassOn,
    })
}

/// While its own notes keep growing, a restored validator names no key, even
/// if it gets no answer at its address. Once they stop, it does.
#[test]
fn a_restored_validator_waits_for_as_long_as_its_notes_grow() {
    let (mut net, witness) = watched("restored-grows", short(4));
    let v = net.unstaked();
    let root = net.root(v);
    let known = (0..=v).map(|v| net.root(v)).collect();
    let address = hangs_up(witness.door(net.direct[v].clone()), known);
    net.join_at(v, address, "w0", 200);
    net.pay_through("bob", net.address("carol"), 1);
    let copy = net.snapshot(v);
    net.wait_epochs(2);
    net.wait_for_marks();
    let uses = witness.so_far();
    let second = net.elsewhere(&witness, v, &copy);
    wait_until("it finds out that its records are old", || second.trouble().is_some());
    // Nothing is paid, so the first one signs only when an epoch closes.
    let kept = (1 << net.options.height) / 8 * 7;
    let recovers = |used: &Use| used.leaf >= kept;
    for _ in 0..6 {
        net.wait_epochs(1);
        assert!(!second.ready() && !witness.since(uses, &root).iter().any(recovers), "it named a key");
        as_before(&net, v, root);
    }
    println!("meanwhile: {}", second.trouble().expect("still"));
    net.stop(v);
    wait_up_to(40, "it names a key", || witness.since(uses, &root).iter().any(recovers));
    second.stop();
    witness.assert_all_well();
}

/// All that is left is the key file of a renewed key tree, put into an
/// empty folder: the one the network lists.
#[test]
fn a_validator_with_nothing_but_its_renewed_key_gets_a_new_one() {
    let (mut net, witness) = watched("restored-renewed-only", short(3));
    let first = net.root(3);
    pay_until(&net, "the validator replaces its key tree", || net.root(3) != first);
    let second = net.root(3);
    net.wait_epochs(1);
    let changed = net.changed(&witness, 3, |data| {
        let key = fs::read(data.join("current.key")).unwrap();
        fs::remove_dir_all(data).unwrap();
        fs::create_dir_all(data).unwrap();
        fs::write(data.join("current.key"), key).unwrap();
    });
    assert_eq!(changed.was.root, second);
    changed.finds_out(&net);
    changed.recovers(&net, &witness);
    assert!(witness.since(changed.uses, &first).is_empty());
}

/// The validator runs on where it is, and a second server is started from a
/// backup of it: the same key in two places. The second must notice, and
/// votes on nothing with that key.
#[test]
fn a_second_copy_started_from_a_backup_votes_on_nothing_with_the_same_key() {
    let (mut net, witness) = watched("restored-second", short(4));
    let v = net.join(&witness, "w0", 200);
    let (bob, carol, root) = (net.address("bob"), net.address("carol"), net.root(v));
    net.pay_through("bob", carol, 1);
    let copy = net.snapshot(v);
    net.pay_through("bob", carol, 1);
    net.wait_for_marks();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let door = witness.door(listener.local_addr().unwrap().to_string());
    let config = NodeConfig { data_dir: copy, ..net.config(v) };
    let second = Node::start(config, Some(listener)).unwrap();

    let client = net.client();
    let until = net.info(0).epoch + 5;
    let mut asked = 0;
    while net.info(0).epoch < until {
        let signed = net.sign("alice", Kind::Payment, bob, 1);
        // The second is asked first, for everything the others are asked.
        let answer = rpc(&door, &Request::SubmitOrder(signed.clone()), Duration::from_secs(5)).unwrap();
        if let Response::Vote(vote) = answer {
            client.follow();
            let committee = client.committee();
            let digest = signed.order.digest(&net.network);
            let old = committee.members().iter().any(|member| member.root == root);
            let valid = committee.verify_vote(&digest, &vote).is_ok();
            assert!(!old && valid, "the second copy voted with the first one's key");
        }
        asked += 1;
        net.settle("alice", &signed);
        witness.assert_no_reuse();
        thread::sleep(Duration::from_millis(50));
    }
    println!("asked {asked} times; the second: {:?}; the first: {:?}", second.trouble(), net.node(v).trouble());
    net.assert_no_stake_taken();
    second.stop();
    witness.assert_no_reuse();
}

/// Two servers are started from the same backup, and the first is stopped
/// for good. Both find that their records are old. Only the one that answers
/// at the validator's address names a new key; the other says nothing at all.
#[test]
fn of_two_copies_put_back_only_the_one_at_its_address_recovers() {
    let (mut net, witness) = watched("restored-both", short(4));
    let v = net.join(&witness, "w0", 200);
    let copy = net.snapshot(v);
    let (elsewhere, first) = (net.dir.join("elsewhere"), net.root(v));
    copy_folder(&copy, &elsewhere).unwrap();
    net.wait_epochs(2);
    let changed = net.put_back(&witness, v, &copy);
    let second = net.elsewhere(&witness, v, &elsewhere);

    let new = changed.recovers(&net, &witness);
    assert_ne!(new, first);
    net.wait_epochs(3);
    assert!(net.node(v).ready() && !second.ready());
    let made = root_of(&ValidatorKey::load(&elsewhere.join("fresh.key")).unwrap());
    assert!(net.listed(&net.client(), &made).is_none() && net.listed(&net.client(), &new).is_some());
    println!("the second, for good: {}", second.trouble().expect("still"));
    second.stop();
    witness.assert_all_well();
}

/// Put back on a server that the others cannot reach at its address, a
/// validator names its new key and is left out of every checkpoint. It says
/// so, and stops before the keys kept for this come round again.
#[test]
fn a_restored_validator_the_others_cannot_reach_stops_before_its_keys_run_out() {
    let options = Options { height: 9, patience: Duration::from_millis(500), ..short(2) };
    let (mut net, witness) = watched("restored-unreached", options);
    let v = net.join(&witness, "w0", 200);
    let (copy, root) = (net.snapshot(v), net.root(v));
    net.wait_epochs(2);
    net.stop(v);
    thread::sleep(Duration::from_millis(100));
    fs::remove_dir_all(net.data(v)).unwrap();
    copy_folder(&copy, &net.data(v)).unwrap();
    let uses = witness.so_far();
    // Its door leads to where it was before.
    let moved = TcpListener::bind("127.0.0.1:0").unwrap();
    net.nodes[v] = Some(Node::start(net.config(v), Some(moved)).unwrap());

    let trouble = || net.node(v).trouble().unwrap_or_default();
    wait_up_to(60, "it says that the others must reach it", || trouble().contains("reach this validator at"));
    wait_up_to(90, "it gives up", || trouble().contains("no signatures left to spare"));
    // A height 9 tree has recovery keys for eight epochs.
    let tried = witness.since(uses, &root);
    net.wait_epochs(3);
    let statements: HashSet<u64> = witness.since(uses, &root).iter().map(|used| used.epoch).collect();
    assert!(tried.len() == statements.len() && (4..=8).contains(&statements.len()), "it named a key in {statements:?}");
    assert!(!net.node(v).ready() && net.listed(&net.client(), &root).is_some());
    witness.assert_all_well();
}

/// What happens to a request on its way to a validator.
enum Answer {
    PassOn,
    HangUp,
    Say(Box<Response>),
}

/// An address that leads to the validator at `direct`, where `rule` decides
/// about every request.
fn in_front_of(direct: String, rule: impl Fn(&Request) -> Answer + Send + Sync + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let rule = Arc::new(rule);
    thread::spawn(move || {
        for mut asker in listener.incoming().flatten() {
            let (direct, rule) = (direct.clone(), rule.clone());
            thread::spawn(move || {
                while let Ok(Some(frame)) = read_frame(&mut asker) {
                    let request = borsh::from_slice(&frame).unwrap();
                    let answer = match rule(&request) {
                        Answer::Say(answer) => *answer,
                        Answer::HangUp => return,
                        Answer::PassOn => match rpc(&direct, &request, Duration::from_secs(10)) {
                            Ok(answer) => answer,
                            Err(_) => return,
                        },
                    };
                    if write_frame(&mut asker, &borsh::to_vec(&answer).unwrap()).is_err() {
                        return;
                    }
                }
            });
        }
    });
    address
}

/// The address of a validator that tells the truth in everything but the
/// notes it keeps for the others: of each it says that it has used nearly
/// all of its keys, with a tag it cannot know.
fn liar(direct: String) -> String {
    in_front_of(direct, |request| match request {
        Request::KeyMark(root) => {
            let mark = KeyMark { count: u32::MAX - root.0[0] as u32, tag: *root };
            Answer::Say(Box::new(Response::KeyMark(Some(mark))))
        }
        _ => Answer::PassOn,
    })
}

/// Nobody can make a validator believe that its records are old, or the
/// others could stop it whenever they liked.
#[test]
fn a_validator_that_makes_up_notes_stops_nobody() {
    let (mut net, listeners) = TestNet::prepare("restored-liar", short(4));
    net.genesis.validators[3].address = liar(net.direct[3].clone());
    net.genesis.start_time = now();
    net.network = net.genesis.id();
    start_seats(&mut net, listeners, |_, _| {});
    let (bob, roots) = (net.address("bob"), (0..4).map(|v| net.root(v)).collect::<Vec<_>>());
    for v in 0..3 {
        net.pay_through("alice", bob, 1);
        // Long enough for the others to have heard the liar out.
        net.wait_for_marks();
        net.stop(v);
        net.start_again(v);
        as_before(&net, v, roots[v]);
    }
    net.wait_epochs(2);
    net.pay_through("alice", bob, 1);
    for (v, root) in roots.into_iter().enumerate() {
        as_before(&net, v, root);
    }
}

/// Nor can one of the others hold a restored validator up by showing it
/// older notes of its own, one after another, as if they were still growing.
#[test]
fn old_notes_shown_again_do_not_hold_up_a_restored_validator() {
    let (mut net, listeners) = TestNet::prepare("restored-replay", short(4));
    // What to answer about which key tree, once that is settled.
    type Shows = Box<dyn Fn() -> KeyMark + Send>;
    let shows: Arc<Mutex<Option<(Hash32, Shows)>>> = Arc::default();
    let shown = shows.clone();
    let direct = net.direct[3].clone();
    net.direct[3] = in_front_of(direct.clone(), move |request| match (request, &*shown.lock().unwrap()) {
        (Request::KeyMark(asked), Some((root, show))) if asked == root => {
            Answer::Say(Box::new(Response::KeyMark(Some(show()))))
        }
        _ => Answer::PassOn,
    });
    let witness = Witness::over(&mut net);
    net.direct[3] = direct;
    start_seats(&mut net, listeners, |_, _| {});

    let v = net.join(&witness, "w0", 200);
    let (bob, copy, from) = (net.address("bob"), net.snapshot(v), net.info(v).keys_used);
    pay_until(&net, "it has used many more keys", || net.info(v).keys_used > from + 60);
    net.wait_epochs(1);
    net.wait_for_marks();
    let (tree, network, began) = (KeyTree::generate(net.keys[v].seed, net.keys[v].height), net.network, Instant::now());
    let root = tree.root();
    let show = move || {
        let count = from + 2 + began.elapsed().as_secs() as u32;
        KeyMark { count, tag: tree.mark(&network, count) }
    };
    *shows.lock().unwrap() = Some((root, Box::new(show)));
    let changed = net.put_back(&witness, v, &copy);
    changed.finds_out(&net);
    wait_until("it signs again", || net.node(v).ready());
    let epoch = net.info(0).epoch;
    assert!(epoch <= changed.epoch + 3, "put back in epoch {}, it signs again in epoch {epoch}", changed.epoch);
    changed.recovers(&net, &witness);
    net.pay_through("alice", bob, 1);
}

/// Numbers that look random and are the same in every run.
struct Dice(u64);

impl Dice {
    /// One of the numbers below `sides`.
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

/// Copies, restarts, restores and payments in whatever order they come.
/// `seed` settles the order.
fn random_steps(name: &str, seed: u64) {
    println!("seed {seed}");
    let mut dice = Dice(seed);
    let (mut net, witness) = watched(name, short(2));
    let v = net.join(&witness, "w0", 200);
    let carol = net.address("carol");
    let client = net.client();
    let address = net.listed(&client, &net.root(v)).unwrap().address;
    let mut copies = vec![net.snapshot(v)];
    for step in 0..10 {
        let at = net.info(0).epoch;
        match dice.roll(6) {
            0 | 1 => {
                let payments = 1 + dice.roll(12);
                println!("step {step}, epoch {at}: {payments} payment(s)");
                (0..payments).for_each(|_| {
                    net.pay_through("bob", carol, 1);
                });
            }
            2 => {
                println!("step {step}, epoch {at}: copy {}", copies.len());
                copies.push(net.snapshot(v));
            }
            3 => {
                let copy = dice.roll(copies.len() as u64) as usize;
                println!("step {step}, epoch {at}: back to copy {copy}");
                // A server is not restored within a second of its last vote.
                net.wait_for_marks();
                net.stop(v);
                fs::remove_dir_all(net.data(v)).unwrap();
                copy_folder(&copies[copy], &net.data(v)).unwrap();
                net.start_again(v);
            }
            4 => {
                println!("step {step}, epoch {at}: restart");
                net.stop(v);
                thread::sleep(Duration::from_millis(dice.roll(500)));
                net.start_again(v);
            }
            _ => {
                let epochs = 1 + dice.roll(2);
                println!("step {step}, epoch {at}: {epochs} epoch(s) go by");
                net.wait_epochs(epochs);
            }
        }
        net.pay_through("bob", carol, 1);
        witness.assert_all_well();
    }
    // In the end it signs again, unless its folder is from before a key
    // tree the network lists it with.
    wait_up_to(60, "it signs again or can't", || {
        let node = net.node(v);
        client.follow();
        let listed = client.committee().members().iter().find(|member| member.address == address).map(|member| member.root);
        let held = ["current.key", "next.key", "fresh.key"].map(|file| net.data(v).join(file));
        let held = held.iter().filter_map(|path| ValidatorKey::load(path).ok()).chain([net.keys[v].clone()]);
        let holds = held.map(|key| root_of(&key)).any(|root| Some(root) == listed);
        node.ready() || (node.trouble().is_some() && !holds)
    });
    println!("in the end: {:?}", net.node(v).trouble());
    net.pay_through("bob", carol, 1);
    net.wait_epochs(2);
    net.assert_no_stake_taken();
    witness.assert_all_well();
}

#[test]
fn a_validator_is_safe_whatever_order_things_happen_in() {
    random_steps("restored-random", 7);
}

#[test]
fn a_validator_is_safe_in_another_order_too() {
    random_steps("restored-random-too", 20_261_227);
}
