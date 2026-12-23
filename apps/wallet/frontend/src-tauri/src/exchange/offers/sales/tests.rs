//! Sell offers that lock their ORN, against a pretend network and a pretend
//! Market: whatever stops in between, ORN are never locked twice, never
//! forgotten, and never withdrawn on a guess.
use super::super::tests::{folder, wallet};
use super::*;
use crate::exchange::tests::Chain;
use anyhow::bail;
use orien_net::keys::Wallet;
use orien_swap::swap::{LockRef, LockState};
use std::sync::{Arc, Mutex, MutexGuard};

const ORN: u64 = 1_000_000_000;
const SOL: u64 = 1_000_000_000;
const FEES: Fees = Fees { min: 65_000, max: ORN, rate: 1_000 };

// ---- A pretend network ------------------------------------------------------------

#[derive(Default)]
struct Net {
    epoch: u64,
    from: u64,
    free: u64,
    next: u64,
    sales: Vec<(u64, orien_ledger::Sale, u64)>,
    /// Signed in the wallet's file and not final.
    pending: Option<(u64, Hash32, u64, [u8; 32], u64)>,
    /// Every new sale signed, by number: two would be two locks.
    signed: Vec<(u64, [u8; 32])>,
    withdrawn: Vec<u64>,
    /// Validators don't answer.
    away: bool,
    /// What is signed isn't final for now.
    slow: bool,
    /// A command holds the wallet.
    busy: bool,
}

impl Net {
    fn made(&mut self) {
        let Some((seq, agent, amount, root, until)) = self.pending.take() else { return };
        self.free -= amount + FEES.min;
        self.next = seq + 1;
        self.sales.push((seq, orien_ledger::Sale { agent, root, until, left: amount.into(), used: 0, withdrawn: false }, 0));
    }
    /// What the Market's `Return` does, and what is left of a sale withdrawn
    /// at the end of its epoch.
    fn back(&mut self, seq: u64) {
        let at = self.sales.iter().position(|(n, ..)| *n == seq).unwrap();
        self.free += self.sales[at].1.left as u64;
        self.sales[at].1.left = 0;
        if self.sales[at].2 == 0 {
            self.sales.remove(at);
        }
    }
}

/// The wallet on that network; it signs only once it is opened.
struct On {
    net: Arc<Mutex<Net>>,
    signs: bool,
}

impl On {
    fn net(&self) -> MutexGuard<'_, Net> {
        self.net.lock().unwrap()
    }
}

impl Orien for On {
    fn network(&self) -> String {
        "test".into()
    }
    fn me(&self) -> Hash32 {
        Hash32([5; 32])
    }
    fn epoch(&self) -> anyhow::Result<u64> {
        Ok(self.net().epoch)
    }
    fn latest_epoch(&self) -> anyhow::Result<u64> {
        Ok(self.net().epoch)
    }
    fn epoch_seconds(&self) -> u64 {
        3600
    }
    fn next_seq(&self) -> anyhow::Result<u64> {
        Ok(self.net().next)
    }
    fn proven(&self, _: &LockRef) -> anyhow::Result<LockState> {
        bail!("no payment is locked here")
    }
    fn lock(&self, _: u64, _: &Hash32, _: u64, _: [u8; 32], _: u64) -> anyhow::Result<LockRef> {
        panic!("ORN that are locked already are never locked again")
    }
    fn claim(&self, _: &LockRef, _: &Hash32, _: u64, _: [u8; 32]) -> anyhow::Result<()> {
        panic!("nothing is claimed here")
    }
    fn still_waiting(&self, _: &LockRef) -> anyhow::Result<Option<bool>> {
        Ok(None)
    }
}

impl Sells for On {
    fn fees(&self) -> Fees {
        FEES
    }
    fn spendable(&self) -> Result<u64> {
        Ok(self.net().free)
    }
    fn selling(&self) -> Result<Selling> {
        let net = self.net();
        if net.away {
            return Err("the validators don't answer".into());
        }
        Ok(Selling { epoch: net.epoch, from: net.from, sales: net.sales.clone() })
    }
    fn not_open_yet(&self) -> bool {
        let net = self.net();
        net.epoch < net.from
    }
    fn sell(&self, seq: u64, agent: &Hash32, amount: u64, root: [u8; 32], until: u64) -> anyhow::Result<()> {
        if !self.signs {
            bail!(APPROVAL);
        }
        let mut net = self.net();
        let order = (seq, *agent, amount, root, until);
        if net.pending != Some(order) {
            assert!(net.pending.is_none(), "another order is on its way");
            assert_eq!(seq, net.next, "signed at its own number or not at all");
            net.signed.push((seq, root));
            net.pending = Some(order);
        }
        if net.slow {
            bail!("not final yet");
        }
        net.made();
        Ok(())
    }
    fn withdraw(&self, seq: u64) -> anyhow::Result<()> {
        if !self.signs {
            bail!(APPROVAL);
        }
        let mut net = self.net();
        net.withdrawn.push(seq);
        if let Some((_, sale, _)) = net.sales.iter_mut().find(|(n, ..)| *n == seq) {
            sale.withdrawn = true;
        }
        Ok(())
    }
    fn signed_sale(&self) -> Result<Option<(Hash32, [u8; 32])>> {
        Ok(self.net().pending.map(|(_, agent, _, root, _)| (agent, root)))
    }
    fn never_made(&self, seq: u64) -> Result<bool> {
        let net = self.net();
        Ok(!net.away && !net.busy && net.pending.is_none_or(|(n, ..)| n != seq))
    }
}

// ---- A pretend Market ---------------------------------------------------------------

#[derive(Default)]
struct Board {
    owner: String,
    first: i64,
    /// Its list, as `swaps/mine` gives it.
    items: Vec<Value>,
    /// The root of every offer, whose secrets it checked.
    roots: Vec<[u8; 32]>,
    calls: Vec<String>,
    down: bool,
    /// It takes the call, and its answer never arrives.
    mute: bool,
    refuses: Option<&'static str>,
    /// It won't open an offer.
    wont_open: bool,
    /// Asked about its sales too often: it says nothing of them.
    busy: bool,
    /// It takes offers down and gives nothing back.
    keeps: bool,
    /// It has no way to lock (an older Market).
    old: bool,
    /// It doesn't answer whether an offer sells from a sale.
    wont_say: bool,
    /// A new price keeps the offer's number (an older Market).
    same_number: bool,
    /// It doesn't list the numbers a new price replaced.
    forgets: bool,
    /// What it says became of an offer that isn't on the list any more.
    outcome: Option<&'static str>,
}

struct Mkt {
    net: Arc<Mutex<Net>>,
    board: Mutex<Board>,
}

impl Mkt {
    fn board(&self) -> MutexGuard<'_, Board> {
        self.board.lock().unwrap()
    }
    fn said(&self, path: &str) -> usize {
        self.board().calls.iter().filter(|c| *c == path).count()
    }
}

fn unreached<T>() -> Result<T> {
    Err(crate::exchange_cmd::UNREACHED.into())
}

impl Market for Mkt {
    fn register_book_order(&self, _: &str, _: &[String]) -> Result<i64> {
        Err("no".into())
    }
    fn my_book_orders(&self) -> Result<Value> {
        Err("no".into())
    }
    fn reserve_book_part(&self, _: i64, _: &str, _: &str, _: u64) -> Result<Value> {
        Err("no".into())
    }
    fn report_book_fill(&self, _: i64, _: &str, _: u64) -> Result<Value> {
        Err("no".into())
    }
    fn board_get(&self, path: &str) -> Result<Value> {
        let board = self.board();
        if board.down {
            return unreached();
        }
        if let Some(agent) = path.strip_prefix("swaps/sale?agent=") {
            if board.wont_say {
                return Err("not found".into());
            }
            let has = board.items.iter().find(|i| i["agent"].as_str() == Some(agent) && matches!(i["offer"]["state"].as_str(), Some("open" | "locking")));
            return Ok(json!({ "offer": has.map(|i| i["offer"]["id"].clone()) }));
        }
        if let Some(offer) = path.strip_prefix("swaps/history/orders?of=sell-") {
            let said = board.outcome.map(|state| json!({ "side": "sell", "id": offer.parse::<i64>().unwrap(), "state": state }));
            return Ok(json!({ "orders": said.into_iter().collect::<Vec<_>>() }));
        }
        assert_eq!(path, "swaps/mine");
        // Taken down, it isn't on the list any more. A number that a new price
        // replaced still is, with the one it has now.
        let mine: Vec<Value> = board.items.iter().filter(|i| i["offer"]["state"] != "closed" || (!board.forgets && i["offer"]["replaced_by"].is_i64())).cloned().collect();
        Ok(json!({ "swaps": mine }))
    }
    fn board_post(&self, path: &str, body: Value) -> Result<Value> {
        let mut board = self.board();
        if board.down {
            return unreached();
        }
        board.calls.push(path.into());
        let answer = |board: &Board, said: Value| if board.mute { unreached() } else { Ok(said) };
        if path == "swaps" {
            if let Some(why) = board.refuses {
                return Err(why.into());
            }
            let id = board.first + board.items.len() as i64;
            if board.old {
                return Ok(json!({ "offer": { "id": id } }));
            }
            assert_eq!(body["swap_version"], 6);
            let secrets: Vec<[u8; 32]> = body["secrets"].as_array().unwrap().iter().map(|s| hex::decode(s.as_str().unwrap()).unwrap().try_into().unwrap()).collect();
            assert_eq!(secrets.len(), 64);
            let root = Secrets::from_secrets(&secrets).unwrap().root();
            assert_eq!(body["root"].as_str().unwrap(), hex32(&root), "the secrets are the root's");
            assert!(!board.roots.contains(&root), "a sale's secrets are its own");
            board.roots.push(root);
            let agent = Hash32(*blake3::hash(format!("agent {id}").as_bytes()).as_bytes()).to_string();
            let offer = json!({ "id": id, "coin": "sol", "side": "sell", "state": "locking", "orn": body["orn"], "lamports": body["lamports"], "created": now(), "locked": true });
            let owner = board.owner.clone();
            board.items.push(json!({ "offer": offer, "selling": true, "wallet": owner, "payout": body["payout"], "agent": agent }));
            return answer(&board, json!({ "offer": offer, "agent": agent }));
        }
        let mut parts = path.split('/').skip(1);
        let id: i64 = parts.next().unwrap().parse().unwrap();
        let does = parts.next().unwrap();
        let Some(at) = board.items.iter().position(|i| i["offer"]["id"] == id) else { return Err("no such offer".into()) };
        let agent = board.items[at]["agent"].as_str().unwrap_or_default().to_string();
        match does {
            "locked" => {
                let net = self.net.lock().unwrap();
                let there = net.sales.iter().any(|(seq, sale, _)| body["seq"] == *seq && sale.agent.to_string() == agent);
                if board.busy {
                    return Err("That was asked a lot just now. Try again in a moment.".into());
                }
                if board.wont_open || !there {
                    return Err("the ORN aren't locked".into());
                }
                board.items[at]["offer"]["state"] = "open".into();
            }
            "price" => {
                if !body["orn"].is_null() && body["orn"] != board.items[at]["offer"]["orn"] {
                    return Err("Someone just bought part of this order. Check what is left, then set the price again.".into());
                }
                if board.items[at]["offer"]["state"] != "open" {
                    return Err("That sell order isn't open any more.".into());
                }
                if !board.same_number {
                    let next = board.first + board.items.len() as i64;
                    let mut item = board.items[at].clone();
                    item["offer"]["id"] = next.into();
                    item["offer"].as_object_mut().unwrap().remove("parent");
                    item["offer"]["lamports"] = body["lamports"].clone();
                    for old in board.items.iter_mut().filter(|i| i["offer"]["id"] == id || i["offer"]["replaced_by"] == id) {
                        (old["offer"]["state"], old["offer"]["replaced_by"]) = ("closed".into(), next.into());
                    }
                    let offer = item["offer"].clone();
                    board.items.push(item);
                    return answer(&board, json!({ "offer": offer }));
                }
                board.items[at]["offer"]["lamports"] = body["lamports"].clone();
                return answer(&board, json!({ "offer": board.items[at]["offer"] }));
            }
            "close" => {
                if board.items[at]["offer"]["state"] == "swapping" {
                    return Err("only an offer of yours that nobody has taken can be withdrawn".into());
                }
                board.items[at]["offer"]["state"] = "closed".into();
                let mut net = self.net.lock().unwrap();
                let seq = net.sales.iter().find(|(_, sale, _)| sale.agent.to_string() == agent).map(|(seq, ..)| *seq);
                if let Some(seq) = seq.filter(|_| !board.keeps) {
                    net.back(seq);
                }
            }
            "ready" if board.items[at]["offer"]["locked"] != true => {}
            other => panic!("{other} is never called for a locked offer"),
        }
        answer(&board, json!({}))
    }
}

// ---- One wallet and its Market -------------------------------------------------------

struct World {
    dir: PathBuf,
    file: PathBuf,
    wallet: Wallet,
    owner: String,
    chain: Chain,
    net: Arc<Mutex<Net>>,
    market: Mkt,
}

impl World {
    /// A wallet with 100 ORN. Offers are numbered from `first`: every test has
    /// its own, as problems are kept by their numbers.
    fn new(name: &str, first: i64) -> World {
        let dir = folder(name);
        let wallet = wallet(&dir);
        let net = Arc::new(Mutex::new(Net { epoch: 50, from: 10, free: 100 * ORN, next: 7, ..Default::default() }));
        let owner = wallet.address().to_string();
        World {
            file: dir.join("test.wallet"),
            dir,
            wallet,
            chain: Chain::new(),
            market: Mkt { net: net.clone(), board: Mutex::new(Board { first, owner: owner.clone(), ..Default::default() }) },
            owner,
            net,
        }
    }

    fn net(&self) -> MutexGuard<'_, Net> {
        self.net.lock().unwrap()
    }

    fn with<T>(&self, dir: &Path, work: impl FnOnce(&Env) -> T) -> T {
        let sol = self.chain.connect();
        work(&Env { dir, sol: &sol, cluster: "mainnet", market: &self.market })
    }

    fn post(&self, orn: u64, lamports: u64) -> Result<i64> {
        let keys = |i: u32| self.wallet.order_key(i);
        let payout = solana::text(&Keypair::from_secret(&self.wallet.solana_devnet_secret()).pubkey());
        let approve = |id: i64, units: u64| approval::approve(&self.dir, id, units, &self.file, None);
        self.with(&self.dir, |env| post_offer(env, &On { net: self.net.clone(), signs: true }, &self.owner, &self.file, orn, lamports, &payout, &keys, &approve))
    }

    /// A background step, as every few seconds: it signs only with an
    /// approval kept, or in a wallet that opens without a password.
    fn step(&self) -> Vec<View> {
        self.step_in(&self.dir, true)
    }

    fn step_in(&self, dir: &Path, opens: bool) -> Vec<View> {
        let keys = |i: u32| self.wallet.order_key(i);
        let opener = |_: Option<&str>| -> Option<Granted<'_>> {
            opens.then(|| Granted { orien: Box::new(On { net: self.net.clone(), signs: true }), order_key: Box::new(keys), fee_secret: [1; 32], own_secret: [2; 32] })
        };
        self.with(dir, |env| step(env, &On { net: self.net.clone(), signs: false }, &self.owner, &self.file, None, Some(&opener)).unwrap().views)
    }

    /// Gives order `id`, with `left` of it unsold, a new price: its number now.
    fn price(&self, id: i64, lamports: u64, left: u64) -> Result<i64> {
        self.with(&self.dir, |env| reprice_offer(env, &self.owner, id, lamports, left))
    }

    fn cancel(&self, id: i64) -> Result<()> {
        self.with(&self.dir, |env| cancel_offer(env, &self.owner, &self.file, id))
    }

    fn link(&self, id: i64) -> Link {
        with_lists(&self.dir, |lists| Ok(lists.links.links.iter().find(|l| l.offer == id).cloned())).unwrap().expect("kept")
    }

    fn sale(&self, id: i64) -> Sale {
        self.link(id).sale.unwrap()
    }

    /// As if `seconds` had passed since the last step.
    fn later(&self, seconds: u64) {
        with_lists(&self.dir, |lists| {
            for sale in lists.links.links.iter_mut().filter_map(|l| l.sale.as_mut()) {
                for at in [&mut sale.returning, &mut sale.left_since, &mut sale.withdrawn, &mut sale.refused].into_iter().flatten() {
                    *at -= seconds;
                }
            }
            Ok(())
        })
        .unwrap();
        for at in PACE.lock().unwrap().iter_mut().filter(|(what, _)| what.contains(&self.owner)).map(|(_, at)| at) {
            *at = at.saturating_sub(seconds);
        }
        for at in LOOKED.lock().unwrap().iter_mut().filter(|(what, _)| what.contains(&self.owner)).map(|(_, at)| at) {
            *at = at.saturating_sub(seconds);
        }
    }

    /// How many sales were ever signed, and what is locked now.
    fn locks(&self) -> (usize, u64) {
        let net = self.net();
        (net.signed.len(), net.sales.iter().map(|(_, sale, _)| sale.left as u64).sum())
    }

    fn state(&self, id: i64, state: &str) {
        self.market.board().items.iter_mut().find(|i| i["offer"]["id"] == id).unwrap()["offer"]["state"] = state.into();
    }

    /// Someone takes `orn` of offer `id`: the part's number.
    fn take(&self, id: i64, orn: u64, state: &str) -> i64 {
        let mut board = self.market.board();
        let part = board.first + board.items.len() as i64;
        let whole = board.items.iter_mut().find(|i| i["offer"]["id"] == id).unwrap();
        let mut item = whole.clone();
        whole["offer"]["orn"] = (whole["offer"]["orn"].as_u64().unwrap() - orn).into();
        (item["offer"]["id"], item["offer"]["parent"], item["offer"]["orn"], item["offer"]["state"]) = (part.into(), id.into(), orn.into(), state.into());
        item["taker_wallet"] = Hash32([9; 32]).to_string().into();
        item["taker_name"] = "Maya".into();
        board.items.push(item);
        let mut net = self.net.lock().unwrap();
        let sale = net.sales.last_mut().unwrap();
        sale.1.left -= orn as i128;
        sale.2 += orn;
        part
    }
}

fn shown(views: &[View], id: i64) -> Option<(&'static str, bool, bool)> {
    views.iter().find(|v| v.offer == Some(id)).map(|v| (v.stage, v.locked, v.can_cancel))
}

fn reserved(orn: u64) -> u64 {
    orn + FEES.reserve(orn)
}

// ---- Listing ----------------------------------------------------------------------------

#[test]
fn a_sell_order_locks_its_orn_once_and_opens() {
    let w = World::new("sale-list", 10_000);
    let id = w.post(40 * ORN, SOL).unwrap();
    assert_eq!(w.locks(), (1, reserved(40 * ORN)));
    assert_eq!(w.net().free, 100 * ORN - reserved(40 * ORN) - FEES.min);
    let sale = w.sale(id);
    assert_eq!((sale.seq, sale.made, sale.open, sale.until), (7, true, true, 50 + RUNS_FOR));
    assert_eq!(sale.root, hex32(&w.net().signed[0].1));
    // Steps change nothing: no `ready`, no `run`, no approval asked.
    for _ in 0..3 {
        let views = w.step();
        assert_eq!(shown(&views, id), Some(("open", true, true)));
        let row = views.iter().find(|v| v.offer == Some(id)).unwrap();
        assert!(!row.needs_approval && !row.offline && row.problem.is_none());
        assert_eq!((row.orn.as_str(), row.sol.as_str(), row.stage_text.as_deref()), ("40", "1", Some(OPEN_TEXT)));
    }
    assert_eq!(w.market.board().calls, ["swaps".to_string(), format!("swaps/{id}/locked")]);
    assert_eq!(w.locks().0, 1);
}

#[test]
fn each_listing_is_a_sale_of_its_own_at_the_same_price_too() {
    let w = World::new("sale-two", 10_100);
    let (a, b) = (w.post(10 * ORN, SOL).unwrap(), w.post(10 * ORN, SOL).unwrap());
    assert_ne!(a, b);
    assert_ne!(w.sale(a).root, w.sale(b).root);
    assert_ne!(w.sale(a).agent, w.sale(b).agent);
    assert_eq!(w.locks(), (2, 2 * reserved(10 * ORN)));
    let used: Vec<_> = journal(&w.dir).into_iter().map(|u| (u.index, u.kind)).collect();
    assert_eq!(used, [(OFFER_BASE + 7, "sale".to_string()), (OFFER_BASE + 8, "sale".to_string())]);
}

#[test]
fn a_sales_secrets_are_never_a_buy_orders_and_never_come_up_twice() {
    let w = World::new("sale-secrets", 10_150);
    let key = w.wallet.order_key(3);
    let sale = sale_secrets(key, &[1; 32]);
    assert_eq!(sale, sale_secrets(key, &[1; 32]), "from the words and the journal alone");
    assert_eq!(sale.len(), 64);
    let buy = crate::exchange::book_secrets(&key);
    assert!(sale.iter().all(|secret| !buy.contains(secret)));
    // The same number again (a restored wallet): other secrets.
    let again = sale_secrets(key, &[2; 32]);
    assert!(sale.iter().all(|secret| !again.contains(secret)));
}

#[test]
fn nothing_is_signed_unless_the_market_takes_the_offer() {
    let w = World::new("sale-refused", 10_200);
    w.market.board().refuses = Some("the pilot takes offers up to 1 SOL");
    assert_eq!(w.post(10 * ORN, SOL).unwrap_err(), "the pilot takes offers up to 1 SOL");
    w.market.board().refuses = None;
    // Its answer lost: it has an offer that never opens, and nothing is
    // locked for it.
    w.market.board().mute = true;
    assert_eq!(w.post(10 * ORN, SOL).unwrap_err(), crate::exchange_cmd::UNREACHED);
    w.market.board().mute = false;
    // One that gives no account to lock to: its offer goes.
    w.market.board().old = true;
    w.market.board().items.clear();
    assert_eq!(w.post(10 * ORN, SOL).unwrap_err(), NO_AGENT);
    assert_eq!(w.locks(), (0, 0));
    assert!(with_lists(&w.dir, |lists| Ok(lists.links.links.is_empty())).unwrap());
}

#[test]
fn selling_waits_for_the_network_to_open_it() {
    let w = World::new("sale-closed", 10_300);
    w.net().from = 60;
    assert_eq!(w.post(10 * ORN, SOL).unwrap_err(), NOT_OPEN);
    // Validators on the release before this one don't even answer.
    w.net().away = true;
    assert_eq!(w.post(10 * ORN, SOL).unwrap_err(), NOT_OPEN);
    // Open, and only out of reach: another thing.
    w.net().from = 10;
    assert_eq!(w.post(10 * ORN, SOL).unwrap_err(), "the validators don't answer");
    assert!(w.market.board().calls.is_empty(), "the Market isn't even asked");
    assert_eq!(w.locks(), (0, 0));
}

#[test]
fn no_more_is_listed_than_the_fees_leave() {
    let w = World::new("sale-most", 10_400);
    let most = most(&FEES, 100 * ORN);
    let why = w.post(most + 1, SOL).unwrap_err();
    assert!(why.starts_with("This wallet has 100 ORN free. The most it can list is 99.8"), "{why}");
    assert!(w.market.board().calls.is_empty());
    let id = w.post(most, SOL).unwrap();
    assert!(w.net().free >= FEES.min, "enough is left to withdraw it");
    assert_eq!(w.sale(id).locks, reserved(most));
    w.net().free = 60_000;
    assert_eq!(w.post(1, SOL).unwrap_err(), "This wallet has 0.00006 ORN free, too little for a sell order and the network's fees.");
}

#[test]
fn an_approval_that_isnt_kept_doesnt_fail_an_order_that_was_placed() {
    let w = World::new("sale-unsaved", 10_450);
    let refused = |_: i64, _: u64| -> Result<()> { Err(approval::NOT_SAVED.into()) };
    let keys = |i: u32| w.wallet.order_key(i);
    let payout = solana::text(&[4; 32]);
    w.chain.pay(&[4; 32], SOL);
    let id = w.with(&w.dir, |env| post_offer(env, &On { net: w.net.clone(), signs: true }, &w.owner, &w.file, 10 * ORN, SOL, &payout, &keys, &refused)).unwrap();
    assert!(w.sale(id).open);
}

// ---- Cut off while listing -----------------------------------------------------------------

/// The sale is saved and the app stops before it is signed: nothing is locked
/// then or later, and the offer goes.
#[test]
fn a_sale_saved_and_never_signed_is_let_go() {
    let w = World::new("sale-unsigned", 10_500);
    let id = w.post(10 * ORN, SOL).unwrap();
    // As it was before the signature.
    {
        let mut net = w.net();
        (net.free, net.next) = (100 * ORN, 7);
        net.sales.clear();
        net.signed.clear();
    }
    with_lists(&w.dir, |lists| {
        let sale = lists.links.links[0].sale.as_mut().unwrap();
        (sale.made, sale.open) = (false, false);
        Ok(())
    })
    .unwrap();
    w.state(id, "locking");
    // The command may still be about to sign: left alone.
    w.net().busy = true;
    assert_eq!(shown(&w.step(), id), Some(("locking", true, true)));
    assert_eq!(w.sale(id).returning, None);
    w.net().busy = false;
    // Nor while the network can't say.
    w.net().away = true;
    w.step();
    assert_eq!(w.sale(id).returning, None);
    w.net().away = false;
    w.step();
    w.step();
    assert!(w.link(id).finished);
    assert_eq!(w.market.said(&format!("swaps/{id}/close")), 1);
    assert_eq!((w.locks(), w.net().free), ((0, 0), 100 * ORN));
}

/// Signed, and the app stops before it is final: the same order is finished,
/// once, and the Market told.
#[test]
fn a_sale_signed_and_not_final_is_finished_never_signed_again() {
    let w = World::new("sale-pending", 10_600);
    w.net().slow = true;
    let id = w.post(10 * ORN, SOL).unwrap();
    assert_eq!(w.locks(), (1, 0));
    assert_eq!(shown(&w.step(), id), Some(("locking", true, true)));
    w.net().slow = false;
    w.later(60);
    assert_eq!(shown(&w.step(), id), Some(("open", true, true)));
    assert_eq!(w.locks(), (1, reserved(10 * ORN)), "one lock");
    assert_eq!(w.market.said(&format!("swaps/{id}/locked")), 1);
}

/// The same with a wallet that needs the person: it asks, and signs nothing.
#[test]
fn finishing_a_lock_asks_when_no_approval_is_kept() {
    let w = World::new("sale-ask", 10_650);
    w.net().slow = true;
    let id = w.post(10 * ORN, SOL).unwrap();
    w.net().slow = false;
    approval::forget(&w.dir, id, None);
    let views = w.step_in(&w.dir, false);
    let row = views.iter().find(|v| v.offer == Some(id)).unwrap();
    assert!(row.needs_approval);
    assert_eq!(row.stage_text.as_deref(), Some("Approve here to finish locking your ORN."));
    assert_eq!(w.locks(), (1, 0));
    // Approved (Finish): it is final.
    let keys = |i: u32| w.wallet.order_key(i);
    let ok = Approved { order_key: &keys, fee_secret: [1; 32], own_secret: [2; 32] };
    let views = w.with(&w.dir, |env| step(env, &On { net: w.net.clone(), signs: true }, &w.owner, &w.file, Some(&ok), None)).unwrap().views;
    assert_eq!(shown(&views, id), Some(("open", true, true)));
    assert_eq!(w.locks(), (1, reserved(10 * ORN)));
}

/// Locked, and the Market out of reach: told later, by the wallet or by
/// finding the lock itself.
#[test]
fn a_lock_the_market_wasnt_told_of_is_told_or_found() {
    let w = World::new("sale-untold", 10_700);
    for found in [false, true] {
        w.market.board().wont_open = true;
        let id = w.post(10 * ORN, SOL).unwrap();
        assert_eq!(shown(&w.step(), id), Some(("locking", true, true)));
        w.market.board().wont_open = false;
        if found {
            w.state(id, "open");
        }
        let told = w.market.said(&format!("swaps/{id}/locked"));
        assert_eq!(shown(&w.step(), id), Some(("open", true, true)));
        assert_eq!(w.market.said(&format!("swaps/{id}/locked")) - told, usize::from(!found));
        assert_eq!(w.sale(id).refused, None);
    }
    assert_eq!(w.locks().0, 2);
}

/// Locked, and the Market won't open it: the ORN come back.
#[test]
fn a_lock_the_market_wont_open_brings_the_orn_back() {
    let w = World::new("sale-unopened", 10_800);
    w.market.board().wont_open = true;
    let id = w.post(10 * ORN, SOL).unwrap();
    w.step();
    assert_eq!(w.sale(id).returning, None, "it has a few minutes");
    w.later(REFUSING_FOR);
    let views = w.step();
    let row = views.iter().find(|v| v.offer == Some(id)).unwrap();
    assert_eq!((row.stage, row.problem.as_deref()), ("returning", Some(NOT_OPENED)));
    assert!(shown(&w.step(), id).is_none(), "gone once they are back");
    assert_eq!((w.locks(), w.net().free), ((1, 0), 100 * ORN - FEES.min));
    // Down is not refusing: it waits as long as it takes.
    let id = w.post(10 * ORN, SOL).unwrap();
    w.market.board().down = true;
    w.later(3600);
    with_lists(&w.dir, |lists| {
        lists.links.links.iter_mut().find(|l| l.offer == id).unwrap().sale.as_mut().unwrap().refused = None;
        Ok(())
    })
    .unwrap();
    w.step();
    assert_eq!((w.sale(id).returning, w.sale(id).refused), (None, None));
}

/// Asked too often, the Market says nothing of the sale: that is no refusal,
/// however long it goes on, and the order opens once it looks.
#[test]
fn a_market_asked_too_often_has_refused_nothing() {
    let w = World::new("sale-often", 10_850);
    w.market.board().busy = true;
    let id = w.post(10 * ORN, SOL).unwrap();
    for _ in 0..3 {
        w.step();
        w.later(REFUSING_FOR);
    }
    assert_eq!((w.sale(id).returning, w.sale(id).refused), (None, None));
    w.market.board().busy = false;
    assert_eq!(shown(&w.step(), id), Some(("open", true, true)));
    assert_eq!(w.locks().0, 1);
}

// ---- Cancelling ----------------------------------------------------------------------------

#[test]
fn cancelling_brings_the_orn_back_from_the_market() {
    let w = World::new("sale-cancel", 10_900);
    let id = w.post(10 * ORN, SOL).unwrap();
    w.cancel(id).unwrap();
    assert!(w.cancel(id).is_ok(), "pressed twice");
    assert_eq!(w.market.said(&format!("swaps/{id}/close")), 1);
    let views = w.step();
    assert!(shown(&views, id).is_none());
    assert!(w.link(id).finished);
    assert_eq!(w.net().free, 100 * ORN - FEES.min);
    assert!(w.net().withdrawn.is_empty(), "the wallet had nothing to do");
}

/// The Market takes the offer down and never gives the ORN back: the wallet
/// withdraws them, once, a minute on.
#[test]
fn a_cancelled_order_whose_orn_dont_come_back_is_withdrawn_once() {
    let w = World::new("sale-kept", 11_000);
    w.market.board().keeps = true;
    let id = w.post(10 * ORN, SOL).unwrap();
    w.cancel(id).unwrap();
    assert_eq!(shown(&w.step(), id), Some(("returning", true, false)));
    w.later(MARKET_HAS - 5);
    w.step();
    assert!(w.net().withdrawn.is_empty());
    w.later(10);
    for _ in 0..3 {
        let views = w.step();
        assert_eq!(views.iter().find(|v| v.offer == Some(id)).unwrap().stage_text.as_deref(), Some("Cancelled. Your ORN come back within the hour."));
        w.later(300);
    }
    assert_eq!(w.net().withdrawn, [7], "once");
    w.net().back(7);
    assert!(shown(&w.step(), id).is_none());
    assert_eq!(w.locks(), (1, 0));
}

/// The Market can't be reached at all: the ORN come back all the same, and
/// an approval that isn't kept is asked for.
#[test]
fn cancelling_works_with_the_market_down() {
    let w = World::new("sale-down", 11_100);
    let id = w.post(10 * ORN, SOL).unwrap();
    w.market.board().down = true;
    w.cancel(id).unwrap();
    approval::forget(&w.dir, id, None);
    // Its minute counts from the cancel.
    w.step();
    assert!(w.net().withdrawn.is_empty());
    w.later(MARKET_HAS);
    let views = w.step_in(&w.dir, false);
    let row = views.iter().find(|v| v.offer == Some(id)).unwrap();
    assert_eq!((row.stage, row.needs_approval, row.stage_text.as_deref()), ("returning", true, Some("Approve here to take your ORN back.")));
    assert!(w.net().withdrawn.is_empty());
    w.later(60);
    // Signed out of the Market, the steps bring them back too.
    let keys = |i: u32| w.wallet.order_key(i);
    let opener = |_: Option<&str>| -> Option<Granted<'_>> {
        Some(Granted { orien: Box::new(On { net: w.net.clone(), signs: true }), order_key: Box::new(keys), fee_secret: [1; 32], own_secret: [2; 32] })
    };
    let views = w.with(&w.dir, |env| step_sales(env, &On { net: w.net.clone(), signs: false }, &w.owner, &w.file, Some(&opener)));
    assert_eq!(w.net().withdrawn, [7]);
    assert!(!views.iter().find(|v| v.offer == Some(id)).unwrap().needs_approval);
}

#[test]
fn a_part_being_bought_finishes_after_a_cancel() {
    let w = World::new("sale-part", 11_200);
    let id = w.post(10 * ORN, SOL).unwrap();
    let part = w.take(id, 4 * ORN, "swapping");
    let views = w.step();
    assert_eq!(shown(&views, id), Some(("open", true, true)));
    assert_eq!(shown(&views, part), Some(("paying", true, false)));
    assert_eq!(views.iter().find(|v| v.offer == Some(id)).unwrap().orn, "6");
    w.cancel(id).unwrap();
    let views = w.step();
    // What wasn't bought is back; the part goes on without this wallet.
    assert_eq!(w.net().free, 100 * ORN - FEES.min - 4 * ORN);
    let row = views.iter().find(|v| v.offer == Some(part)).unwrap();
    assert_eq!((row.stage, row.other.as_deref(), row.needs_approval), ("paying", Some("Maya"), false));
    assert!(!w.link(id).finished, "the part may still come back");
    w.later(3600);
    w.step();
    assert!(w.net().withdrawn.is_empty(), "nothing is left to withdraw");
    // Sold.
    w.net().sales.clear();
    w.state(part, "done");
    let views = w.step();
    assert_eq!(shown(&views, part), Some(("done", true, false)));
    assert!(w.link(id).finished);
}

/// Someone is buying all of it: it can't be cancelled, and says why.
#[test]
fn an_order_being_bought_whole_isnt_cancelled() {
    let w = World::new("sale-whole", 11_300);
    let id = w.post(10 * ORN, SOL).unwrap();
    w.state(id, "swapping");
    assert!(w.cancel(id).unwrap_err().contains("nobody has taken"));
    assert_eq!(w.sale(id).returning, None);
    let views = w.step();
    assert_eq!(shown(&views, id), Some(("paying", true, false)));
}

/// Sold out: what its fees didn't take comes back in the Market's own time,
/// and the wallet only looks after it if that takes long.
#[test]
fn an_order_that_sold_out_ends_without_a_word() {
    let w = World::new("sale-out", 11_400);
    let id = w.post(10 * ORN, SOL).unwrap();
    w.state(id, "done");
    {
        let mut net = w.net();
        net.sales[0].1.left = FEES.reserve(10 * ORN).into();
    }
    let views = w.step();
    assert_eq!(shown(&views, id), Some(("done", true, false)));
    w.step();
    w.later(MARKET_HAS + 30);
    w.step();
    assert!(w.net().withdrawn.is_empty());
    w.later(LEFTOVER_HAS);
    w.step();
    assert_eq!(w.net().withdrawn, [7]);
    w.net().back(7);
    w.step();
    assert!(w.link(id).finished);
}

/// The Market gives the ORN back itself: cancelled on another computer, or not
/// locked as it needs. The row says so, with what is left of it.
#[test]
fn orn_the_market_gives_back_show_as_coming_back() {
    let w = World::new("sale-returning", 11_450);
    let id = w.post(10 * ORN, SOL).unwrap();
    w.take(id, 4 * ORN, "done");
    w.state(id, "returning");
    let views = w.step();
    assert_eq!(shown(&views, id), Some(("returning", true, false)));
    let row = views.iter().find(|v| v.offer == Some(id)).unwrap();
    assert_eq!((row.orn.as_str(), row.problem.as_deref()), ("6", None));
    assert_eq!(shown(&w.step_in(&folder("sale-returning-other"), true), id), Some(("returning", true, false)));
    assert_eq!(w.market.said(&format!("swaps/{id}/close")), 0);
    // One it never opened says why.
    w.market.board().wont_open = true;
    let id = w.post(10 * ORN, SOL).unwrap();
    w.state(id, "returning");
    let views = w.step();
    assert_eq!(views.iter().find(|v| v.offer == Some(id)).unwrap().problem.as_deref(), Some(NOT_OPENED));
}

/// A buyer who took all of it never paid: it is for sale again by itself, and
/// can still be cancelled.
#[test]
fn an_order_whose_buyer_never_paid_says_when_it_sells_again() {
    let w = World::new("sale-unpaid", 11_470);
    let id = w.post(10 * ORN, SOL).unwrap();
    w.state(id, "held");
    w.market.board().items[0]["coming_back"] = (10 * ORN).into();
    for views in [w.step(), w.step_in(&folder("sale-unpaid-other"), true)] {
        assert_eq!(shown(&views, id), Some(("open", true, true)));
        assert_eq!(views.iter().find(|v| v.offer == Some(id)).unwrap().stage_text.as_deref(), Some("A buyer didn't pay. 10 ORN are for sale again by themselves within a few hours."));
    }
    w.cancel(id).unwrap();
    assert!(w.sale(id).returning.is_some());
}

/// Taken down on another computer, or by the Market: this one follows it.
#[test]
fn an_order_taken_down_elsewhere_ends_here() {
    let w = World::new("sale-elsewhere", 11_500);
    let id = w.post(10 * ORN, SOL).unwrap();
    w.step();
    w.state(id, "closed");
    // Its ORN still locked: off a long list perhaps, and the Market says so.
    w.step();
    assert_eq!(w.sale(id).returning.is_some(), true, "the Market has no such offer");
    w.net().back(7);
    w.step();
    assert!(w.link(id).finished);
}

// ---- A new price ----------------------------------------------------------------------------

#[test]
fn a_new_price_keeps_the_orn_locked() {
    let w = World::new("sale-price", 11_600);
    let id = w.post(10 * ORN, SOL).unwrap();
    let now = w.price(id, 2 * SOL, 10 * ORN).unwrap();
    assert_ne!(now, id, "nobody who saw the old price can buy at this one");
    assert_eq!((w.locks(), w.link(now).lamports), ((1, reserved(10 * ORN)), 2 * SOL));
    let views = w.step();
    assert_eq!(views.iter().find(|v| v.offer == Some(now)).unwrap().sol, "2");
    let other = w.price(id, SOL, 9 * ORN).unwrap_err();
    assert!(other.contains("just bought part"), "never for another amount");
    let refused = |lamports| w.price(id, lamports, 10 * ORN).unwrap_err();
    assert!(refused(1).starts_with("Smallest sell offer"));
    w.market.board().items[1]["offer"]["locked"] = false.into();
    assert!(refused(SOL).contains("placed before ORN were locked"));
    w.state(now, "swapping");
    assert_eq!(refused(SOL), "That sell order isn't open any more.");
}

/// What the person sees of an order: its row's name, where it stands, and how
/// much of it for what.
fn rows(views: &[View]) -> Vec<(String, &'static str, String, String)> {
    views.iter().map(|v| (v.id.clone(), v.stage, v.orn.clone(), v.sol.clone())).collect()
}

fn a_row(name: i64, stage: &'static str, orn: &str, sol: &str) -> (String, &'static str, String, String) {
    (offer_id(name), stage, orn.into(), sol.into())
}

/// The Market numbers an order anew with every price. For the person it is
/// one order from listing to sold: one row, its history and its news.
#[test]
fn an_order_stays_one_row_whatever_its_price() {
    for forgets in [false, true] {
        let w = World::new(&format!("sale-one-row-{forgets}"), if forgets { 11_620 } else { 11_610 });
        w.market.board().forgets = forgets;
        let mut told = crate::exchange::news::Told::default();
        let mut news = |views: &[View], first: bool| crate::exchange::news::news(&mut told, views, true, first, 100);
        let first = w.post(10 * ORN, SOL).unwrap();
        let views = w.step();
        let listed = views[0].created;
        news(&views, true);
        let second = w.price(first, 2 * SOL, 10 * ORN).unwrap();
        let views = w.step();
        assert_eq!(rows(&views), [a_row(first, "open", "10", "2")]);
        assert_eq!((views[0].offer, views[0].created), (Some(second), listed));
        assert!(news(&views, false).is_empty(), "the same order, still up");
        // Its sale and its approval went with it: nothing is asked, or signed.
        assert_eq!((w.sale(second).agent, w.sale(second).returning), (w.market.board().items[0]["agent"].as_str().unwrap().to_string(), None));
        assert!(approval::approved(&w.dir, second, 10 * ORN, &w.file).is_some());
        assert!(approval::approved(&w.dir, first, 1, &w.file).is_none());
        // A part of it is bought, and the price changes again meanwhile.
        let part = w.take(second, 4 * ORN, "swapping");
        let third = w.price(second, SOL, 6 * ORN).unwrap();
        let views = w.step();
        let mut seen = rows(&views);
        seen.sort();
        let mut wanted = [a_row(first, "open", "6", "1"), a_row(part, "paying", "4", "2")];
        wanted.sort();
        assert_eq!(seen, wanted);
        assert_eq!(news(&views, false), ["Maya is buying 4 of your ORN for 2 SOL. It finishes by itself."]);
        // Every number it had is this order.
        let of = |number| (super::super::now_of(&w.dir, &w.owner, number), super::super::row_of(&w.dir, &w.owner, number));
        assert_eq!([first, second, third].map(of), [(third, first); 3]);
        assert_eq!(offer_for(&w.dir, &w.owner, &w.file, &offer_id(first)), Some(third));
        assert_eq!(of(part), (part, part));
        // Bought whole, and paid: the same row to its end.
        w.state(third, "swapping");
        let views = w.step();
        assert!(rows(&views).contains(&a_row(first, "paying", "6", "1")), "{:?}", rows(&views));
        assert_eq!(news(&views, false).len(), 1);
        w.state(third, "done");
        w.state(part, "done");
        let views = w.step();
        assert!(rows(&views).contains(&a_row(first, "done", "6", "1")), "{:?}", rows(&views));
        assert_eq!(news(&views, false).len(), 2, "sold, each once");
        assert!(news(&w.step(), false).is_empty());
        assert_eq!((w.locks().0, w.net().withdrawn.len()), (1, 0));
    }
}

/// By a number it had before, which is what a page still open knows.
#[test]
fn a_repriced_order_is_cancelled_by_any_number_it_had() {
    let w = World::new("sale-price-cancel", 11_630);
    let first = w.post(10 * ORN, SOL).unwrap();
    let second = w.price(first, 2 * SOL, 10 * ORN).unwrap();
    w.cancel(first).unwrap();
    assert_eq!((w.market.said(&format!("swaps/{first}/close")), w.market.said(&format!("swaps/{second}/close"))), (0, 1));
    assert!(w.step().is_empty());
    assert_eq!(w.net().free, 100 * ORN - FEES.min);
    assert!(w.link(second).finished);
}

/// The new price went through and its answer never came, or the Market can't
/// be asked after: the order is followed all the same, and never listed twice.
#[test]
fn a_new_price_whose_answer_was_lost_is_found() {
    let w = World::new("sale-price-lost", 11_640);
    let first = w.post(10 * ORN, SOL).unwrap();
    w.market.board().mute = true;
    let second = w.price(first, 2 * SOL, 10 * ORN).unwrap();
    assert_ne!(second, first);
    w.market.board().mute = false;
    assert_eq!(rows(&w.step()), [a_row(first, "open", "10", "2")]);
    // Set by the Market's own list alone, as from another computer.
    let third = {
        let mut board = w.market.board();
        let next = board.first + board.items.len() as i64;
        let mut item = board.items.last().unwrap().clone();
        (item["offer"]["id"], item["offer"]["lamports"]) = (next.into(), (3 * SOL).into());
        for old in &mut board.items {
            (old["offer"]["state"], old["offer"]["replaced_by"]) = ("closed".into(), next.into());
        }
        board.items.push(item);
        next
    };
    let views = w.step();
    assert_eq!(rows(&views), [a_row(first, "open", "10", "3")]);
    assert_eq!((views[0].offer, w.link(third).lamports), (Some(third), 3 * SOL));
    assert_eq!((w.locks().0, w.net().withdrawn.len()), (1, 0));
}

/// A computer that only sees the Market's list keeps it one row too.
#[test]
fn another_computer_follows_a_new_price() {
    let w = World::new("sale-price-second", 11_650);
    let first = w.post(10 * ORN, SOL).unwrap();
    let other = folder("sale-price-second-other");
    assert_eq!(rows(&w.step_in(&other, true)), [a_row(first, "open", "10", "1")]);
    let second = w.price(first, 2 * SOL, 10 * ORN).unwrap();
    w.price(second, 3 * SOL, 10 * ORN).unwrap();
    assert_eq!(rows(&w.step_in(&other, true)), [a_row(first, "open", "10", "3")]);
    // One that never saw it before.
    assert_eq!(rows(&w.step_in(&folder("sale-price-second-new"), true)), [a_row(first, "open", "10", "3")]);
    w.with(&other, |env| cancel_offer(env, &w.owner, &w.file, first)).unwrap();
    assert!(w.step_in(&other, true).is_empty());
    assert_eq!(w.net().free, 100 * ORN - FEES.min);
}

#[test]
fn an_older_market_keeps_the_number_at_a_new_price() {
    let w = World::new("sale-price-older", 11_660);
    w.market.board().same_number = true;
    let id = w.post(10 * ORN, SOL).unwrap();
    assert_eq!(w.price(id, 2 * SOL, 10 * ORN), Ok(id));
    assert_eq!(rows(&w.step()), [a_row(id, "open", "10", "2")]);
}

/// Parts whose buyers never paid open as offers of their own, and parts of
/// those do too. While any of them sells or is being paid for, the sale is
/// healthy: the wallet never withdraws it, and the order goes on.
#[test]
fn a_sale_is_never_withdrawn_while_a_part_of_a_part_sells() {
    let w = World::new("sale-lapses", 11_670);
    let first = w.post(10 * ORN, SOL).unwrap();
    let part = w.take(first, 6 * ORN, "held");
    // The rest of it is sold. The part's buyer never paid: it is up by itself.
    w.state(first, "done");
    w.step();
    assert_eq!(w.sale(first).returning, None, "someone is still buying a part");
    w.state(part, "open");
    {
        let mut net = w.net();
        let sale = net.sales.last_mut().unwrap();
        (sale.1.left, sale.2) = (sale.1.left + (6 * ORN) as i128, 0);
    }
    let views = w.step();
    assert_eq!(shown(&views, part), Some(("open", true, true)));
    // The same once more: a part of it is bought, and the rest is sold.
    let again = w.take(part, 2 * ORN, "swapping");
    let last = w.price(part, SOL, 4 * ORN).unwrap();
    w.state(last, "done");
    for _ in 0..4 {
        w.later(LEFTOVER_HAS + 60);
        w.step();
    }
    assert!(w.net().withdrawn.is_empty(), "{:?}", w.net().withdrawn);
    w.state(again, "open");
    {
        let mut net = w.net();
        let sale = net.sales.last_mut().unwrap();
        (sale.1.left, sale.2) = (sale.1.left + (2 * ORN) as i128, 0);
    }
    for _ in 0..4 {
        let views = w.step();
        assert_eq!(shown(&views, again), Some(("open", true, true)));
        w.later(LEFTOVER_HAS + 60);
    }
    assert!(w.net().withdrawn.is_empty());
    // Taken down, it all comes back.
    w.cancel(again).unwrap();
    w.step();
    assert_eq!(w.locks().1, 0);
}

/// A wallet of an earlier build took such a sale for sold out, and its ORN
/// for a remainder on its way back: it goes on as the order it is.
#[test]
fn a_sale_taken_for_sold_out_goes_on() {
    let w = World::new("sale-not-out", 11_680);
    let first = w.post(10 * ORN, SOL).unwrap();
    let part = w.take(first, 6 * ORN, "open");
    w.state(first, "done");
    with_lists(&w.dir, |lists| {
        let sale = lists.links.links[0].sale.as_mut().unwrap();
        (sale.sold, sale.closed, sale.returning, sale.left_since) = (true, true, Some(now() - 5_000), Some(now() - 5_000));
        Ok(())
    })
    .unwrap();
    let views = w.step();
    assert_eq!(shown(&views, part), Some(("open", true, true)));
    assert_eq!((w.sale(part).returning, w.net().withdrawn.len()), (None, 0));
}

// ---- Orders from before ORN were locked ---------------------------------------------------------

impl World {
    /// An order placed as wallets did before ORN were locked, open on the board.
    fn post_old(&self, orn: u64, lamports: u64) -> i64 {
        let id = {
            let mut board = self.market.board();
            let id = board.first + board.items.len() as i64;
            let owner = board.owner.clone();
            let offer = json!({ "id": id, "coin": "sol", "side": "sell", "state": "open", "orn": orn, "lamports": lamports, "created": now(), "locked": false, "seller_online": true });
            board.items.push(json!({ "offer": offer, "selling": true, "wallet": owner, "payout": solana::text(&[4; 32]) }));
            id
        };
        with_lists(&self.dir, |lists| {
            let link = Link { offer: id, orn, lamports, sale: None, ..self.old_link() };
            lists.links.links.push(link);
            Ok(())
        })
        .unwrap();
        approval::approve(&self.dir, id, orn, &self.file, None).unwrap();
        id
    }
    fn old_link(&self) -> Link {
        serde_json::from_value(json!({
            "offer": 0, "selling": true, "address": solana::text(&[4; 32]), "owner": self.owner, "cluster": "mainnet", "wallet": self.file,
            "swap": null, "finished": false, "created": now(),
        }))
        .unwrap()
    }
}

/// In the week after locking starts an old order stays up as it was, beside a
/// new one of the very same ORN. The Market then takes the old one down: it
/// ends as cancelled, with nothing wrong.
#[test]
fn an_old_order_stays_up_until_the_market_takes_it_down() {
    let w = World::new("old-beside", 11_690);
    let old = w.post_old(100 * ORN, 10 * SOL);
    let views = w.step();
    let row = views.iter().find(|v| v.offer == Some(old)).unwrap();
    assert_eq!((row.stage, row.locked, row.can_cancel, row.needs_approval, row.offline), ("open", false, true, false, false));
    assert_eq!(w.market.said(&format!("swaps/{old}/ready")), 1, "its wallet still says it can lock for a buyer");
    w.market.board().items[0]["offer"]["seller_online"] = false.into();
    assert!(w.step().iter().any(|v| v.offer == Some(old) && v.offline), "and still shows when it can't");
    // More than the wallet holds: as before.
    let short = |short: bool| w.market.board().items[0]["short_of_orn"] = short.into();
    let old_row = |views: Vec<View>| views.into_iter().find(|v| v.offer == Some(old)).unwrap();
    short(true);
    assert!(old_row(w.step()).problem.is_some());
    short(false);
    // The same ORN listed again, locked.
    let new = w.post(50 * ORN, 6 * SOL).unwrap();
    let views = w.step();
    assert_eq!((shown(&views, old), shown(&views, new)), (Some(("open", false, true)), Some(("open", true, true))));
    // The Market has it off the board for that: said, and not as a problem.
    short(true);
    let row = old_row(w.step());
    assert_eq!((row.stage, row.can_cancel, row.problem, row.offline), ("open", true, None, false));
    assert_eq!(row.stage_text.as_deref(), Some("Off the Exchange, because this wallet's ORN are locked for a newer sell order. You can cancel this one."));
    // Off the list, and nothing says why: another account is signed in, or it
    // can't be asked. Nothing is made of it.
    w.state(old, "closed");
    for outcome in [None, Some("open")] {
        w.market.board().outcome = outcome;
        assert_eq!(shown(&w.step(), old), None);
        assert!(!w.link(old).finished);
        w.later(60);
        for at in PACE.lock().unwrap().iter_mut().filter(|(what, _)| what.starts_with("gone-")).map(|(_, at)| at) {
            *at = 0;
        }
    }
    w.market.board().outcome = Some("withdrawn");
    let views = w.step();
    let row = views.iter().find(|v| v.offer == Some(old)).unwrap();
    assert_eq!((row.stage, row.role, row.finished, row.problem.as_deref()), ("cancelled", "sell", true, None));
    assert_eq!(row.stage_text.as_deref(), Some("Cancelled. It is off the Exchange, and none of its ORN were locked."));
    assert_eq!(shown(&views, new), Some(("open", true, true)), "the new one goes on");
}

// ---- Another computer, and sales nobody knows -----------------------------------------------

/// The same wallet with nothing kept: the Market's list says the ORN are
/// locked, so parts never lock ORN again, and it can be cancelled there.
#[test]
fn another_computer_shows_and_cancels_a_locked_order() {
    let w = World::new("sale-second", 11_700);
    let id = w.post(10 * ORN, SOL).unwrap();
    let part = w.take(id, 4 * ORN, "held");
    let other = folder("sale-second-other");
    // `On::lock` panics if the old steps take this part for one of theirs.
    let views = w.step_in(&other, true);
    assert_eq!((shown(&views, id), shown(&views, part)), (Some(("open", true, true)), Some(("paying", true, false))));
    assert!(views.iter().all(|v| !v.needs_approval));
    w.with(&other, |env| cancel_offer(env, &w.owner, &w.file, id)).unwrap();
    assert_eq!(w.net().free, 100 * ORN - FEES.min - 4 * ORN);
    assert!(shown(&w.step_in(&other, true), id).is_none());
    assert_eq!(w.locks().0, 1);
}

/// The first computer kept the sale but the Market doesn't say `locked` (a
/// list read halfway through an update): still never locked again.
#[test]
fn a_part_of_a_sale_kept_here_never_locks_again() {
    let w = World::new("sale-unmarked", 11_800);
    let id = w.post(10 * ORN, SOL).unwrap();
    w.take(id, 4 * ORN, "held");
    for item in &mut w.market.board().items {
        item["offer"].as_object_mut().unwrap().remove("locked");
        item.as_object_mut().unwrap().remove("agent");
    }
    w.step();
    assert_eq!(w.locks().0, 1);
}

/// A wallet from before ORN were locked, open on the same folder, keeps the
/// order and its part as ones it still has to lock for: shown once each, as
/// what they are, and nobody is asked to approve anything.
#[test]
fn what_an_older_wallet_kept_of_a_locked_order_asks_for_nothing() {
    let w = World::new("sale-older-wallet", 11_850);
    let id = w.post(10 * ORN, SOL).unwrap();
    let part = w.take(id, 4 * ORN, "held");
    let shared = folder("sale-older-wallet-shared");
    with_lists(&shared, |lists| {
        lists.links.links.extend([id, part].map(|offer| Link { offer, orn: 4 * ORN, lamports: SOL, sale: None, ..w.old_link() }));
        Ok(())
    })
    .unwrap();
    let views = w.step_in(&shared, true);
    assert_eq!((shown(&views, id), shown(&views, part)), (Some(("open", true, true)), Some(("paying", true, false))));
    assert_eq!(views.len(), 2, "one row each");
    assert!(views.iter().all(|v| !v.needs_approval && v.problem.is_none()));
    assert_eq!(w.locks().0, 1);
}

#[test]
fn a_sale_nobody_knows_is_withdrawn_only_on_the_markets_word() {
    let w = World::new("sale-lost", 11_900);
    w.post(10 * ORN, SOL).unwrap();
    let other = folder("sale-lost-other");
    let step = || {
        w.later(LOOK_FOR_LOST);
        w.step_in(&other, true);
        w.net().withdrawn.len()
    };
    assert_eq!(step(), 0, "it is on the Market's list");
    // Not on the list of its last 50, and the Market still sells from it.
    w.market.board().items[0]["selling"] = false.into();
    w.market.board().items[0]["wallet"] = "someone".into();
    let agent = w.market.board().items[0]["agent"].take();
    assert_eq!(lost_sales(&On { net: w.net.clone(), signs: false }.selling().unwrap(), &[], &json!([])), [(7, agent.as_str().unwrap().to_string())]);
    w.market.board().wont_say = true;
    assert_eq!(step(), 0, "it doesn't say");
    w.market.board().wont_say = false;
    w.market.board().down = true;
    assert_eq!(step(), 0, "it can't be reached");
    w.market.board().down = false;
    w.net().away = true;
    assert_eq!(step(), 0, "the network can't be read");
    w.net().away = false;
    assert_eq!(step(), 1, "it says it has none");
    assert_eq!(step(), 1, "once");
}
