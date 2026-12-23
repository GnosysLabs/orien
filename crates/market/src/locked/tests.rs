//! Whole sales of locked ORN, asked for as the wallets ask: against the
//! network's own ledger rules and a pretend Solana that runs the real
//! transactions. The buyer's side is the wallet's own `SolSwap`.

use super::*;
use crate::api::{COOKIE, router, sign_in_for_tests};
use crate::images::Folder;
use crate::mail::Mailer;
use crate::prices::Prices;
use crate::screen::Screener;
use crate::wallets::Fake;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use orien_ledger::{Allocation, Genesis, State};
use orien_swap::sol::SolOffer;
use orien_swap::solana::Keypair;
use orien_swap::swap::Waiting;
use orien_swap::test_sol::TestSol;
use serde_json::{Value, json};
use tower::ServiceExt;

const ORN: u64 = 1_000_000_000;
const SOL: u64 = 1_000_000_000;
const MARKET: &str = "0000000000000000000000000000000000000000000000000000000000000abc";
const START: u64 = 10_000 * ORN;
const MORE_SELLERS: std::ops::Range<u8> = 200..220;

/// A person: their account's session, and an Orien wallet of their own.
struct Person {
    id: i64,
    session: String,
    wallet: Agent,
    orders: std::cell::Cell<u64>,
}

struct World {
    dir: PathBuf,
    app: Arc<App>,
    orien: Arc<Fake>,
    sol: TestSol,
    seller: Person,
    /// Where the seller is paid.
    payout: Keypair,
}

/// Solana as far away as the Orien network is.
struct Far(TestSol, Arc<Fake>);

impl Sol for Far {
    fn lock_program(&self) -> Option<Pubkey> {
        self.0.lock_program()
    }
    fn balance(&self, who: &Pubkey) -> Result<u64> {
        self.1.travel();
        self.0.balance(who)
    }
    fn account(&self, who: &Pubkey) -> Result<Option<solana::Account>> {
        self.1.travel();
        self.0.account(who)
    }
    fn lock(&self, at: &Pubkey) -> Result<Option<Lock>> {
        self.1.travel();
        self.0.lock(at)
    }
    fn time(&self) -> Result<i64> {
        self.1.travel();
        self.0.time()
    }
    fn rent(&self, len: u64) -> Result<u64> {
        self.0.rent(len)
    }
    fn blockhash(&self) -> Result<[u8; 32]> {
        self.1.travel();
        self.0.blockhash()
    }
    fn send(&self, transaction: &[u8]) -> Result<String> {
        self.1.travel();
        self.0.send(transaction)
    }
    fn landed(&self, signature: &str) -> Result<Option<Landed>> {
        self.1.travel();
        self.0.landed(signature)
    }
    fn secret(&self, lock: &Pubkey, hash: &[u8; 32]) -> Result<Option<[u8; 32]>> {
        self.1.travel();
        self.0.secret(lock, hash)
    }
}

fn app_at(dir: &std::path::Path, orien: &Arc<Fake>, sol: &TestSol) -> Arc<App> {
    app_with(dir, orien, sol, Ok(SaleKey::new([14; 32])))
}

fn app_with(dir: &std::path::Path, orien: &Arc<Fake>, sol: &TestSol, key: Result<SaleKey>) -> Arc<App> {
    let store = Store::open(&dir.join("market.db")).unwrap();
    let app = App::new(store, Folder::open(&dir.join("images")).unwrap(), "https://orien.network", true, Mailer::log_only(), Screener::off(), orien.clone(), MARKET)
        .unwrap()
        .with_prices(Prices::fixed_for_tests(100.0))
        .with_seller(Seller { sol: Arc::new(Far(sol.clone(), orien.clone())), fee_secret: [13; 32], cluster: "mainnet".into() })
        .with_sale_key(key);
    app.workers().never_wait();
    Arc::new(app)
}

fn person(app: &App, name: &str, seed: u8) -> Person {
    let session = sign_in_for_tests(app, name);
    let id = app.store().account_by_name(name).unwrap().unwrap();
    let wallet = Agent::from_seed([seed; 32]);
    app.store().verified_wallet_for_tests(id, &wallet.address().to_string()).unwrap();
    Person { id, session, wallet, orders: std::cell::Cell::new(0) }
}

fn world() -> World {
    let dir = std::env::temp_dir().join(format!("orien-locked-{}", hex::encode(crate::store::random::<8>().unwrap())));
    std::fs::create_dir_all(&dir).unwrap();
    let orien = Arc::new(Fake::default());
    // Maya's wallet, and more sellers'.
    let rich = [1].into_iter().chain(MORE_SELLERS).map(|seed| Allocation { account: Agent::from_seed([seed; 32]).address(), amount: START });
    let mut genesis = Genesis::new("test", Vec::new(), rich.collect());
    genesis.fee = Fees::default();
    let mut ledger = State::from_genesis(&genesis);
    ledger.set_sales_from(0);
    ledger.set_epoch(10);
    *orien.ledger.lock().unwrap() = Some(ledger);
    *orien.epoch.lock().unwrap() = 10;
    let sol = TestSol::at(now() as i64);
    let app = app_at(&dir, &orien, &sol);
    let seller = person(&app, "Maya", 1);
    World { dir, app, orien, sol, seller, payout: Keypair::from_secret(&[11; 32]) }
}

fn secrets(sale: u8) -> Vec<[u8; 32]> {
    (0..SALE_SECRETS as u8).map(|i| *blake3::hash(&[sale, i]).as_bytes()).collect()
}

impl World {
    async fn ask(&self, method: &str, path: &str, who: Option<&Person>, body: Option<Value>) -> (StatusCode, Value) {
        let mut request = Request::builder().method(method).uri(format!("/api/market/{path}"));
        if let Some(who) = who {
            request = request.header(header::COOKIE, format!("{COOKIE}={}", who.session));
        }
        let body = match body {
            Some(body) => {
                request = request.header(header::CONTENT_TYPE, "application/json");
                Body::from(body.to_string())
            }
            None => Body::empty(),
        };
        let response = router(self.app.clone()).oneshot(request.body(body).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let text = String::from_utf8_lossy(&bytes);
        for sale in 1..4 {
            assert!(secrets(sale).iter().all(|s| !text.contains(&hex::encode(s))), "a secret in an answer: {text}");
        }
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    async fn post(&self, sale: u8, orn: u64, lamports: u64) -> (StatusCode, Value) {
        let secrets = secrets(sale);
        let root = Secrets::from_secrets(&secrets).unwrap().root();
        let body = json!({
            "coin": "sol", "orn": orn, "lamports": lamports, "payout": solana::text(&self.payout.pubkey()),
            "wallet": self.seller.wallet.address().to_string(), "swap_version": 6,
            "root": hex::encode(root), "secrets": secrets.iter().map(hex::encode).collect::<Vec<_>>(),
        });
        self.ask("POST", "swaps", Some(&self.seller), Some(body)).await
    }

    /// The seller's wallet signs an order of `kind`.
    fn sign(&self, who: &Person, kind: Kind, to: AccountId, amount: u64) -> u64 {
        let seq = who.orders.get();
        who.orders.set(seq + 1);
        let signed = who.wallet.sign(&self.orien.network(), &self.orien.fees(), kind, seq, to, amount);
        self.orien.send_order(&signed).unwrap();
        seq
    }

    /// Lists `orn` for `lamports`, locked, and gives the offer's number.
    async fn list(&self, sale: u8, orn: u64, lamports: u64) -> i64 {
        self.list_until(sale, orn, lamports, 2_000).await
    }

    async fn list_until(&self, sale: u8, orn: u64, lamports: u64, epochs: u64) -> i64 {
        let (status, body) = self.post(sale, orn, lamports).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let id = body["offer"]["id"].as_i64().unwrap();
        assert_eq!((body["offer"]["state"].as_str(), body["offer"]["locked"].as_bool()), (Some("locking"), Some(true)));
        let seq = self.lock(sale, orn + Fees::default().reserve(orn), body["agent"].as_str().unwrap(), epochs);
        let (status, body) = self.ask("POST", &format!("swaps/{id}/locked"), Some(&self.seller), Some(json!({ "seq": seq }))).await;
        assert_eq!((status, body["offer"]["state"].as_str()), (StatusCode::OK, Some("open")), "{body}");
        id
    }

    fn lock(&self, sale: u8, amount: u64, agent: &str, epochs: u64) -> u64 {
        let root = Secrets::from_secrets(&secrets(sale)).unwrap().root();
        let until = *self.orien.epoch.lock().unwrap() + epochs;
        self.sign(&self.seller, Kind::Sell { root, until }, agent.parse().unwrap(), amount)
    }

    /// Gives offer `id` a new price, and gives its number from then on.
    async fn reprice(&self, id: i64, lamports: u64, orn: Option<u64>) -> i64 {
        let (status, body) = self.ask("POST", &format!("swaps/{id}/price"), Some(&self.seller), Some(json!({ "lamports": lamports, "orn": orn }))).await;
        assert_eq!((status, body["offer"]["lamports"].as_u64()), (StatusCode::OK, Some(lamports)), "{body}");
        body["offer"]["id"].as_i64().unwrap()
    }

    /// A sell order that locks nothing, as wallets up to 2.6.0 post them.
    async fn post_old(&self, orn: u64, lamports: u64) -> (StatusCode, Value) {
        let wallet = self.seller.wallet.address().to_string();
        let old = json!({ "coin": "sol", "orn": orn, "lamports": lamports, "payout": solana::text(&self.payout.pubkey()), "wallet": wallet, "swap_version": 5 });
        self.ask("POST", "swaps", Some(&self.seller), Some(old)).await
    }

    async fn old_order(&self, orn: u64, lamports: u64) -> i64 {
        let (status, body) = self.post_old(orn, lamports).await;
        assert_eq!((status, body["offer"]["locked"].as_bool(), body.get("agent")), (StatusCode::CREATED, Some(false), None), "{body}");
        body["offer"]["id"].as_i64().unwrap()
    }

    /// What a shared card of offer `id` is told.
    fn card(&self, id: i64) -> Value {
        self.app.store().order_outcomes(&crate::order_outcomes::order_refs(&format!("sell-{id}"))).unwrap().remove(0)
    }

    async fn board(&self) -> Value {
        self.ask("GET", "swaps?coins=sol", None, None).await.1
    }

    /// What the board offers: each offer's number, ORN and price.
    async fn offers(&self) -> Vec<(i64, u64, u64)> {
        let of = |o: &Value, name: &str| o[name].as_u64().unwrap();
        self.board().await["offers"].as_array().unwrap().iter().map(|o| (o["id"].as_i64().unwrap(), of(o, "orn"), of(o, "lamports"))).collect()
    }

    async fn mine(&self, who: &Person, id: i64) -> Value {
        let (_, body) = self.ask("GET", "swaps/mine", Some(who), None).await;
        body["swaps"].as_array().unwrap().iter().find(|s| s["offer"]["id"] == id).cloned().unwrap_or(Value::Null)
    }

    /// The state `id` is in, whoever may see it.
    fn state(&self, id: i64) -> String {
        self.app.store().swap_offer(id).unwrap().unwrap().state
    }

    fn sale_state(&self, id: i64) -> String {
        self.app.store().sale(id).unwrap().unwrap().state
    }

    fn part_states(&self, id: i64) -> Vec<String> {
        let store = self.app.store();
        let mut statement = store.db.prepare("SELECT state FROM sell_parts WHERE sale = ?1 ORDER BY id").unwrap();
        statement.query_map([id], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
    }

    fn run(&self) {
        once(&self.app);
    }

    fn orn(&self, who: &AccountId) -> u64 {
        self.orien.ledger.lock().unwrap().as_ref().unwrap().account(who).map_or(0, |a| a.balance as u64)
    }

    /// What the network has left of the seller's sale made as order `seq`.
    fn left(&self, seq: u64) -> u64 {
        self.orien.ledger.lock().unwrap().as_ref().unwrap().sale(&self.seller.wallet.address(), seq).map_or(0, |s| s.left as u64)
    }

    fn lamports(&self, who: &Keypair) -> u64 {
        self.sol.chain().balances.get(&who.pubkey()).copied().unwrap_or(0)
    }

    fn pass(&self, epochs: u64) {
        self.orien.pass_epochs(epochs);
        self.sol.chain().time += 3_600 * epochs as i64;
    }

    /// The server stops, and another starts on the same data.
    fn restart(&mut self) {
        self.app = app_at(&self.dir, &self.orien, &self.sol);
    }

    fn buyer(&self, name: &str, seed: u8) -> Buyer {
        let person = person(&self.app, name, seed);
        let wallet = Keypair::from_secret(&[seed + 100; 32]);
        self.sol.chain().balances.insert(wallet.pubkey(), 50 * SOL);
        Buyer { me: person.wallet.address(), person, orien: self.orien.clone(), wallet, old: false }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A buyer with Orien Wallet: its half of the swap is the wallet's code.
struct Buyer {
    person: Person,
    me: AccountId,
    orien: Arc<Fake>,
    /// Their own Solana wallet.
    wallet: Keypair,
    /// On 2.6.0, which can prove a part only from the next checkpoint on.
    old: bool,
}

impl Orien for Buyer {
    fn network(&self) -> String {
        self.orien.network().to_string()
    }
    fn me(&self) -> Hash32 {
        self.me
    }
    fn epoch(&self) -> Result<u64> {
        self.orien.epoch()
    }
    fn latest_epoch(&self) -> Result<u64> {
        self.orien.epoch()
    }
    fn epoch_seconds(&self) -> u64 {
        3_600
    }
    fn next_seq(&self) -> Result<u64> {
        bail!("a buyer locks nothing")
    }
    fn proven(&self, lock: &LockRef) -> Result<LockState> {
        let epoch = self.epoch()?;
        let ledger = self.orien.ledger.lock().unwrap();
        let ledger = ledger.as_ref().unwrap();
        let (escrow, secret) = (ledger.escrow(&lock.from, lock.seq), ledger.revealed(&lock.from, lock.seq));
        let made_in = |until: u64| until - ORN_EPOCHS - SLOW_EPOCHS;
        if (escrow.is_none() && secret.is_none()) || (self.old && escrow.is_some_and(|e| made_in(e.until) == epoch)) {
            bail!("not proven yet");
        }
        Ok(LockState { epoch, waiting: escrow.map(|e| Waiting { to: e.to, amount: e.amount, hash: e.hash, until: e.until }), secret })
    }
    fn lock(&self, _: u64, _: &Hash32, _: u64, _: [u8; 32], _: u64) -> Result<LockRef> {
        bail!("a buyer locks nothing")
    }
    fn claim(&self, lock: &LockRef, payee: &Hash32, amount: u64, secret: [u8; 32]) -> Result<()> {
        self.orien.claim_lock(&lock.from, lock.seq, payee, amount, secret)
    }
    fn still_waiting(&self, lock: &LockRef) -> Result<Option<bool>> {
        self.orien.lock_waiting(&lock.from, lock.seq)
    }
}

impl Buyer {
    async fn take(&self, w: &World, id: i64, orn: Option<u64>) -> (StatusCode, Value) {
        // 2.6.0 doesn't say what its buyer agreed to pay.
        let most = (!self.old).then_some(1_000 * SOL);
        let body = json!({ "address": self.me.to_string(), "swap_version": 4, "orn": orn, "most": most });
        w.ask("POST", &format!("swaps/{id}/take"), Some(&self.person), Some(body)).await
    }

    /// Takes `orn` of offer `id`, and gives the part's number.
    async fn takes(&self, w: &World, id: i64, orn: Option<u64>) -> i64 {
        let (status, body) = self.take(w, id, orn).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["swap"]["offer"]["id"].as_i64().unwrap()
    }

    async fn code(&self, w: &World, part: i64) -> Option<String> {
        w.mine(&self.person, part).await["offer_code"].as_str().map(str::to_string)
    }

    /// Checks the offer code as the wallet does, answers, and pays.
    async fn pays(&self, w: &World, part: i64) -> SolSwap {
        let swap = self.answers(w, part).await.unwrap();
        self.send(w, &swap);
        swap
    }

    async fn answers(&self, w: &World, part: i64) -> Result<SolSwap> {
        let code = self.code(w, part).await.ok_or_else(|| anyhow!("no offer code"))?;
        let (swap, reply) = SolSwap::buy(self, &w.sol, "mainnet", &SolOffer::read(&code)?, &solana::text(&self.wallet.pubkey()))?;
        let (status, body) = w.ask("POST", &format!("swaps/{part}/reply"), Some(&self.person), Some(json!({ "code": reply.code() }))).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        Ok(swap)
    }

    fn send(&self, w: &World, swap: &SolSwap) {
        let to = solana::address(&swap.pay_address().unwrap()).unwrap();
        let tx = solana::transaction(&self.wallet, &[], &[solana::transfer(&self.wallet.pubkey(), &to, swap.to_pay)], [1; 32]).unwrap();
        w.sol.send(&tx).unwrap();
    }

    fn step(&self, w: &World, swap: &mut SolSwap) {
        for _ in 0..4 {
            let _ = swap.step(&w.sol, self);
        }
    }

    /// The whole of a buyer's side, with the server at work in between.
    async fn buys(&self, w: &World, id: i64, orn: Option<u64>) -> i64 {
        let part = self.takes(w, id, orn).await;
        w.run();
        let mut swap = self.pays(w, part).await;
        self.step(w, &mut swap);
        w.run();
        self.step(w, &mut swap);
        assert_eq!(swap.stage, SolStage::Done);
        self.finish(w, part).await;
        part
    }

    async fn finish(&self, w: &World, part: i64) {
        let (status, body) = w.ask("POST", &format!("swaps/{part}/finish"), Some(&self.person), Some(json!({ "done": true }))).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
}

fn fee(orn: u64) -> u64 {
    Fees::default().on(&Kind::Payment, orn)
}

#[test]
fn what_can_be_sold_leaves_room_for_every_fee() {
    let fees = Fees::default();
    for listed in [2_000, 999_999, 5 * ORN, 123_456_789_012, 4_000_000 * ORN] {
        // A sale made as the wallet makes it covers what it lists, exactly.
        assert_eq!(sellable(&fees, listed + fees.reserve(listed), 64), listed);
        for parts in [1, 7, 64] {
            let most = sellable(&fees, listed, parts);
            // In as many parts as it can be, evenly or not, and the rest back.
            let each = most / parts;
            let paid: u64 = if each > 0 { (parts - 1) * fee(each) + fee(most - each * (parts - 1)) } else { 0 };
            assert!(most + paid + fees.min <= listed.max(fees.min * (parts + 1)), "{listed} in {parts}");
        }
    }
    assert_eq!(sellable(&fees, 0, 64), 0);
    assert_eq!(sellable(&fees, 65_000, 64), 0);
}

#[tokio::test]
async fn a_whole_order_sells_while_its_seller_is_away() {
    let w = world();
    let sam = w.buyer("Sam", 2);
    let (status, body) = w.post(1, 500 * ORN, SOL).await;
    assert_eq!(status, StatusCode::CREATED);
    let (id, agent) = (body["offer"]["id"].as_i64().unwrap(), body["agent"].as_str().unwrap().to_string());
    assert!(w.offers().await.is_empty(), "off the board until the ORN are locked");
    let (status, body) = w.ask("POST", &format!("swaps/{id}/locked"), Some(&w.seller), Some(json!({ "seq": 0 }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(sam.take(&w, id, None).await.0, StatusCode::BAD_REQUEST, "nor can it be taken");
    assert_eq!(w.mine(&w.seller, id).await["offer"]["state"], "locking");

    // The app closed right after it locked them: the server finds them.
    let locks = 500 * ORN + Fees::default().reserve(500 * ORN);
    w.lock(1, locks, &agent, 2_000);
    w.run();
    let board = w.board().await;
    let offer = &board["offers"][0];
    assert_eq!((offer["id"].as_i64(), offer["locked"].as_bool(), offer["seller_online"].as_bool()), (Some(id), Some(true), Some(true)));
    assert_eq!(board["locked_sells"], false);
    let mine = w.mine(&w.seller, id).await;
    assert_eq!((mine["agent"].as_str(), mine["sale_seq"].as_u64(), mine["coming_back"].as_u64()), (Some(agent.as_str()), Some(0), Some(0)));
    assert_eq!(w.orn(&w.seller.wallet.address()), START - locks - 1_000);
    let (_, sale) = w.ask("GET", &format!("swaps/sale?agent={agent}"), None, None).await;
    assert_eq!(sale["offer"], id);

    let part = sam.takes(&w, id, None).await;
    assert_eq!(part, id, "all of it: the order itself");
    assert_eq!(w.mine(&sam.person, id).await["offer_code"], Value::Null);
    w.run();
    let mut swap = sam.pays(&w, part).await;
    w.run();
    assert_eq!(w.lamports(&w.payout), 0);
    assert_eq!(w.orn(&sam.me), 0);
    sam.step(&w, &mut swap);
    w.run();
    assert_eq!(w.lamports(&w.payout), SOL, "the seller is paid at their own address");
    sam.step(&w, &mut swap);
    assert_eq!(swap.stage, SolStage::Done);
    assert_eq!(w.orn(&sam.me), 500 * ORN - 1_000, "less the claim's fee");
    assert_eq!(w.state(id), "swapping", "the buyer's wallet hasn't said so yet");
    sam.finish(&w, id).await;
    assert_eq!(w.state(id), "done");

    // What the fees didn't take comes back at once, and the keys are gone.
    w.run();
    assert_eq!(w.sale_state(id), "over");
    assert_eq!(w.left(0), 0);
    assert_eq!(w.orn(&w.seller.wallet.address()), START - 1_000 - 500 * ORN - fee(500 * ORN) - 1_000);
    let sale = w.app.store().sale(id).unwrap().unwrap();
    assert!(sale.secrets.is_none() && sale.seed.is_none());
    let (_, sale) = w.ask("GET", &format!("swaps/sale?agent={agent}"), None, None).await;
    assert_eq!(sale["offer"], Value::Null);

    // As any sale: in the history with its dollars, and in the bell.
    let (_, history) = w.ask("GET", "swaps/history", None, None).await;
    assert_eq!((history["swaps"][0]["orn"].as_u64(), history["swaps"][0]["usd"].as_f64()), (Some(500 * ORN), Some(70.0)), "{history}");
    let notices = w.app.store().trade_notices(w.seller.id, 0, 0).unwrap();
    assert_eq!((notices.len(), notices[0]["state"].as_str()), (1, Some("done")));
    let outcome = &w.app.store().order_outcomes(&crate::order_outcomes::order_refs(&format!("sell-{id}"))).unwrap()[0];
    assert_eq!((outcome["state"].as_str(), outcome["filled"].as_u64()), (Some("filled"), Some(500 * ORN)));
}

#[tokio::test]
async fn an_order_sells_in_parts_to_several_buyers_at_once() {
    let w = world();
    let (sam, ivy) = (w.buyer("Sam", 2), w.buyer("Ivy", 3));
    let id = w.list(1, 500 * ORN, SOL).await;
    let (a, b) = (sam.takes(&w, id, Some(100 * ORN)).await, ivy.takes(&w, id, Some(50 * ORN)).await);
    assert_eq!(w.offers().await, vec![(id, 350 * ORN, SOL * 7 / 10)]);
    assert_eq!(w.mine(&w.seller, a).await["runner"], RUNNER, "no wallet of the seller's locks for it");
    w.run();
    // Each has a secret and an order of its own.
    let (one, other) = (sam.code(&w, a).await.unwrap(), ivy.code(&w, b).await.unwrap());
    let (one, other) = (SolOffer::read(&one).unwrap(), SolOffer::read(&other).unwrap());
    assert!(one.hash != other.hash && one.lock.from == other.lock.from && one.lock.seq != other.lock.seq);
    let (mut s, mut i) = (sam.pays(&w, a).await, ivy.pays(&w, b).await);
    w.run();
    sam.step(&w, &mut s);
    ivy.step(&w, &mut i);
    w.run();
    assert_eq!(w.lamports(&w.payout), SOL * 3 / 10);
    ivy.step(&w, &mut i);
    assert_eq!(w.orn(&ivy.me), 50 * ORN - 1_000);
    // Sam's wallet was closed: the server claims his ORN for him in a while.
    w.run();
    assert_eq!(w.orn(&sam.me), 0, "his wallet has a few minutes to do it");
    w.sol.chain().time += 301;
    w.run();
    assert_eq!(w.orn(&sam.me), 100 * ORN - 1_000);
    assert_eq!(w.offers().await, vec![(id, 350 * ORN, SOL * 7 / 10)], "the rest is still for sale");
    // The rest sells too, whole.
    let nia = w.buyer("Nia", 4);
    assert_eq!(nia.buys(&w, id, None).await, id);
    w.run();
    assert_eq!(w.lamports(&w.payout), SOL);
    assert_eq!((w.sale_state(id), w.left(0)), ("over".into(), 0));
}

#[tokio::test]
async fn a_buyer_who_never_pays_holds_their_part_until_the_network_gives_it_back() {
    let w = world();
    let (sam, ivy) = (w.buyer("Sam", 2), w.buyer("Ivy", 3));
    let id = w.list(1, 500 * ORN, SOL).await;
    let part = sam.takes(&w, id, Some(200 * ORN)).await;
    w.run();
    assert!(sam.code(&w, part).await.is_some());
    // Their time to start runs out: it counts against them, and the board
    // still offers only the rest.
    w.app.store().db.execute("UPDATE swap_offers SET due = 1 WHERE id = ?1", [part]).unwrap();
    assert_eq!(w.offers().await, vec![(id, 300 * ORN, SOL * 6 / 10)]);
    assert_eq!(w.app.store().lapses_for_tests(), 1);
    w.run();
    assert_eq!(w.part_states(id), ["lapsed"]);
    assert_eq!(w.mine(&w.seller, id).await["coming_back"], 200 * ORN);
    assert_eq!(w.mine(&w.seller, part).await, Value::Null, "shown with the order it goes back into");
    // Not for sale a moment before the network has them back.
    w.pass(3);
    w.run();
    assert_eq!(w.offers().await, vec![(id, 300 * ORN, SOL * 6 / 10)]);
    // The price changed meanwhile: they come back at the new one.
    let old = id;
    let id = w.reprice(id, SOL * 12 / 10, Some(300 * ORN)).await;
    assert_ne!(id, old);
    assert_eq!((w.mine(&w.seller, id).await["coming_back"].as_u64(), w.mine(&w.seller, part).await), (Some(200 * ORN), Value::Null), "it goes back into the new number");
    w.pass(1);
    w.run();
    let [(back, orn, lamports)] = w.offers().await[..] else { panic!("one offer") };
    // A little less than was listed: the part's fee was paid for nothing.
    assert!(back == id && orn <= 500 * ORN && orn > 499 * ORN, "{orn}");
    assert!(lamports.abs_diff((orn as u128 * 4 / 1_000) as u64) <= 1, "0.004 SOL each: {lamports}");
    assert!(w.left(0) >= orn + Fees::default().reserve(orn) - 1_000);
    assert_eq!(w.mine(&w.seller, id).await["coming_back"], 0);

    // The same with all of it taken: the order waits, then is open again.
    let whole = ivy.takes(&w, id, None).await;
    w.run();
    w.app.store().db.execute("UPDATE swap_offers SET due = 1 WHERE id = ?1", [whole]).unwrap();
    assert!(w.offers().await.is_empty());
    w.run();
    let mine = w.mine(&w.seller, id).await;
    assert_eq!((mine["offer"]["state"].as_str(), mine["taker"].as_i64(), mine["coming_back"].as_u64()), (Some("held"), None, Some(orn)));
    w.pass(4);
    w.run();
    assert_eq!((w.offers().await[0].0, w.offers().await.len()), (id, 1));
    assert_eq!(w.app.store().lapses_for_tests(), 2);
    // And it still sells.
    w.buyer("Nia", 4).buys(&w, id, None).await;
    assert!(w.lamports(&w.payout) > SOL);
}

#[tokio::test]
async fn a_buyer_who_answers_and_never_pays_gives_the_part_back_too() {
    let w = world();
    let sam = w.buyer("Sam", 2);
    let id = w.list(1, 500 * ORN, SOL).await;
    let part = sam.takes(&w, id, Some(200 * ORN)).await;
    w.run();
    sam.answers(&w, part).await.unwrap();
    w.run();
    w.pass(3);
    w.run();
    assert_eq!(w.part_states(id), ["made"], "still waited for until the part's own deadline");
    w.pass(1);
    w.run();
    assert_eq!(w.part_states(id), ["back"]);
    assert_eq!(w.offers().await.len(), 1);
    assert!(w.offers().await[0].1 > 499 * ORN);
    assert_eq!(w.state(part), "closed");
    // It counts against them, once; and the second one stops them for now.
    w.run();
    assert_eq!(w.app.store().lapses_for_tests(), 1);
    let part = sam.takes(&w, id, Some(200 * ORN)).await;
    w.run();
    sam.answers(&w, part).await.unwrap();
    w.pass(4);
    w.run();
    assert_eq!(w.app.store().lapses_for_tests(), 2);
    let (status, body) = sam.take(&w, id, Some(200 * ORN)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    w.buyer("Ivy", 3).buys(&w, id, None).await;
}

#[tokio::test]
async fn a_buyer_whose_sol_could_not_be_seen_is_not_blamed() {
    // Only one Solana service answers, which can't say that no SOL came.
    let w = world();
    let sam = w.buyer("Sam", 2);
    let id = w.list(1, 500 * ORN, SOL).await;
    let part = sam.takes(&w, id, Some(200 * ORN)).await;
    w.run();
    sam.answers(&w, part).await.unwrap();
    w.sol.chain().lone = true;
    w.run();
    let hours_ago = |hours: u64| w.app.store().db.execute("UPDATE sell_parts SET looked = ?1 WHERE offer = ?2", params![now() - hours * 3_600, part]).unwrap();
    hours_ago(4);
    w.pass(4);
    w.run();
    assert_eq!((w.part_states(id), w.app.store().lapses_for_tests()), (vec!["back".to_string()], 0));

    // Nor when it answered again only after longer than SOL stay locked.
    let part = sam.takes(&w, id, Some(200 * ORN)).await;
    w.sol.chain().lone = false;
    w.run();
    sam.answers(&w, part).await.unwrap();
    w.run();
    w.app.store().db.execute("UPDATE sell_parts SET looked = ?1 WHERE offer = ?2", params![now() - 2 * 3_600, part]).unwrap();
    w.run();
    w.pass(4);
    w.run();
    assert_eq!((w.part_states(id), w.app.store().lapses_for_tests()), (vec!["back".to_string(); 2], 0));
}

#[tokio::test]
async fn a_buyer_holds_two_unpaid_parts_of_an_order_at_most() {
    let w = world();
    let (sam, ivy) = (w.buyer("Sam", 2), w.buyer("Ivy", 3));
    let id = w.list(1, 500 * ORN, SOL).await;
    let part = sam.takes(&w, id, Some(50 * ORN)).await;
    // Under the order's new number they count all the same.
    let id = w.reprice(id, SOL, Some(450 * ORN)).await;
    let other = sam.takes(&w, id, Some(50 * ORN)).await;
    w.run();
    let third = async |what: &str| {
        let (status, body) = sam.take(&w, id, Some(50 * ORN)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{what}: {body}");
        assert!(body["error"].as_str().unwrap().contains("aren't paid yet"), "{what}: {body}");
    };
    third("both without a reply").await;
    sam.answers(&w, other).await.unwrap();
    w.run();
    third("one answered").await;
    // The rest of it counts as a part too.
    assert_eq!(sam.take(&w, id, None).await.0, StatusCode::BAD_REQUEST);
    ivy.takes(&w, id, Some(50 * ORN)).await;
    // Paid, it leaves room for another.
    let mut swap = sam.pays(&w, part).await;
    w.run();
    sam.step(&w, &mut swap);
    w.run();
    sam.takes(&w, id, Some(50 * ORN)).await;
    third("two again").await;
}

/// A seller's wallet knows the secrets too, and may take the SOL itself.
#[tokio::test]
async fn a_seller_who_takes_the_sol_first_keeps_no_orn() {
    let w = world();
    let sam = w.buyer("Sam", 2);
    let id = w.list(1, 500 * ORN, SOL).await;
    let part = sam.takes(&w, id, Some(100 * ORN)).await;
    w.run();
    let mut swap = sam.pays(&w, part).await;
    // The server looks, and finds nothing yet.
    w.run();
    w.run();
    for _ in 0..2 {
        let _ = swap.step(&w.sol, &sam);
    }
    let at = solana::address(swap.sol_lock.as_deref().unwrap()).unwrap();
    let lock = w.sol.lock(&at).unwrap().expect("the SOL are locked");
    w.sol.chain().balances.insert(w.payout.pubkey(), SOL);
    let secret = secrets(1).into_iter().find(|secret| orien_ledger::lock_hash(secret) == lock.hash).unwrap();
    let program = w.sol.lock_program().unwrap();
    let claim = solana::transaction(&w.payout, &[], &[solana::claim(&program, &at, &lock, &secret)], [1; 32]).unwrap();
    w.sol.send(&claim).unwrap();
    assert!(w.sol.lock(&at).unwrap().is_none());
    // Sam's wallet is closed. No time passes.
    w.run();
    assert_eq!(w.orn(&sam.me), 100 * ORN - 1_000);
    assert_eq!(w.part_states(id), ["done"]);
    sam.finish(&w, part).await;
    assert_eq!(w.state(part), "done");
    assert_eq!(w.app.store().lapses_for_tests(), 0);
}

#[tokio::test]
async fn old_orders_whose_orn_are_locked_now_come_down() {
    let w = world();
    let wallet = w.seller.wallet.address();
    let has = |orn: u64| *w.orien.spendable.lock().unwrap() = vec![(wallet, orn)];
    has(10_000 * ORN);
    let (first, second, third) = (w.old_order(1_000 * ORN, 2 * SOL).await, w.old_order(2_000 * ORN, 4 * SOL).await, w.old_order(3_000 * ORN, 6 * SOL).await);
    // Someone is buying the first of them already.
    w.app.store().saw_app(w.seller.id).unwrap();
    let part = w.buyer("Sam", 2).takes(&w, first, Some(100 * ORN)).await;
    // While what they have can't be read, nothing comes down.
    *w.orien.balances_unreadable.lock().unwrap() = true;
    let locked = w.list(1, 5_000 * ORN, 10 * SOL).await;
    w.run();
    let up = |w: &World| [first, second, third, locked].map(|id| w.state(id) == "open");
    assert_eq!(up(&w), [true; 4]);
    // The newest are kept as far as it goes: 3,000 and 900 of 4,000.
    *w.orien.balances_unreadable.lock().unwrap() = false;
    has(4_000 * ORN);
    w.run();
    assert_eq!(up(&w), [true, false, true, true]);
    assert_eq!(w.state(part), "held", "a trade under way goes on");
    assert!(messages(&w, w.seller.id).is_empty());
    // Only when they list: what they do with their ORN later is as before.
    has(0);
    w.run();
    assert_eq!(up(&w), [true, false, true, true]);
    // At once, when it can be read.
    w.list(2, 100 * ORN, SOL).await;
    assert_eq!(up(&w), [false, false, false, true]);
}

/// The clock and the rounds as they are live.
fn live(w: &World, latency: u64) {
    w.app.workers().eager.store(false, Ordering::Relaxed);
    *w.orien.latency.lock().unwrap() = Duration::from_millis(latency);
}

async fn within(seconds: u64, what: &str, mut done: impl AsyncFnMut() -> bool) -> Duration {
    let started = Instant::now();
    while !done().await {
        assert!(started.elapsed() < Duration::from_secs(seconds), "{what} took longer than {seconds} s");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    started.elapsed()
}

/// A trade takes seconds however many other sales are open, and however many
/// buyers of them don't pay.
#[tokio::test(flavor = "multi_thread")]
async fn a_part_someone_takes_waits_for_no_other_sale() {
    let w = world();
    let sam = w.buyer("Sam", 2);
    let payout = solana::text(&w.payout.pubkey());
    let sellers: Vec<Person> = MORE_SELLERS.map(|seed| person(&w.app, &format!("Seller{seed}"), seed)).collect();
    let mut idle = Vec::new();
    for sale in 0..200u8 {
        let seller = &sellers[sale as usize % sellers.len()];
        let (all, agent) = (secrets(sale + 10), Agent::new().unwrap());
        let root = Secrets::from_secrets(&all).unwrap().root();
        let id = w.app.store().post_locked(seller.id, 200 * ORN, SOL, &payout, &seller.wallet.address().to_string(), &root, &all, &agent).unwrap().id;
        // The last ten only ever wait for their ORN.
        if sale < 190 {
            w.sign(seller, Kind::Sell { root, until: 2_010 }, agent.address(), 200 * ORN + Fees::default().reserve(200 * ORN));
            locked(&w.app, seller.id, id).ok().unwrap();
        }
        idle.push(id);
    }
    // More of them than are worked on at once have a buyer who never pays.
    for (n, sales) in idle[..80].chunks(5).enumerate() {
        let buyer = person(&w.app, &format!("Buyer{n}"), 20 + n as u8);
        for id in sales {
            let taken = w.app.store().take_swap_part(buyer.id, *id, &buyer.wallet.address().to_string(), Some(50 * ORN));
            taken.unwrap();
        }
    }
    let id = w.list(1, 500 * ORN, SOL).await;
    live(&w, 150);
    watch(w.app.clone());
    let waiting = |w: &World| w.app.store().db.query_row("SELECT COUNT(*) FROM swap_offers WHERE offer_code IS NOT NULL", [], |r| r.get::<_, i64>(0)).unwrap();
    within(30, "80 offer codes", async || waiting(&w) == 80).await;
    // Busy ones are gone over again and again, and Sam's goes through.
    let part = sam.takes(&w, id, Some(100 * ORN)).await;
    within(10, "the offer code", async || sam.code(&w, part).await.is_some()).await;
    let mut swap = sam.pays(&w, part).await;
    within(10, "the seller's SOL", async || {
        sam.step(&w, &mut swap);
        w.lamports(&w.payout) == SOL / 5
    })
    .await;
    sam.finish(&w, part).await;
    within(10, "the sale", async || w.state(part) == "done").await;
    assert_eq!(w.offers().await.len(), 191);
    // Cancelled, the rest is back in seconds as well.
    w.sol.chain().time += 301;
    assert_eq!(w.ask("POST", &format!("swaps/{id}/close"), Some(&w.seller), None).await.0, StatusCode::OK);
    let before = w.orn(&w.seller.wallet.address());
    within(5, "the ORN of a cancelled order", async || w.orn(&w.seller.wallet.address()) > before + 399 * ORN).await;
    // And ORN locked for one that waits are seen, also when nobody says so.
    let (last, seller) = (idle[199], &sellers[199 % sellers.len()]);
    let sale = w.app.store().sale(last).unwrap().unwrap();
    w.sign(seller, Kind::Sell { root: sale.root, until: 2_010 }, sale.agent, 200 * ORN + Fees::default().reserve(200 * ORN));
    within(15, "the opening", async || w.state(last) == "open").await;
}

/// Each gets what the other owes them, whoever deletes their account then.
#[tokio::test]
async fn a_paid_part_is_finished_for_accounts_that_are_gone() {
    for seller_goes in [true, false] {
        let mut w = world();
        let sam = w.buyer("Sam", 2);
        let old = w.list(1, 500 * ORN, SOL).await;
        // The row the sale began in is closed for good.
        let id = w.reprice(old, 2 * SOL, None).await;
        let part = sam.takes(&w, id, Some(100 * ORN)).await;
        w.run();
        let mut swap = sam.pays(&w, part).await;
        w.run();
        sam.step(&w, &mut swap);
        w.app.store().delete_account(if seller_goes { w.seller.id } else { sam.person.id }).unwrap();
        w.restart();
        w.run();
        assert_eq!(w.lamports(&w.payout), 2 * SOL / 5);
        // Sam's wallet is closed: the server claims the ORN for him.
        w.sol.chain().time += 301;
        w.run();
        assert_eq!((w.orn(&sam.me), w.part_states(old)), (100 * ORN - 1_000, vec!["done".to_string()]));
        assert_eq!(w.sale_state(old), if seller_goes { "over" } else { "open" });
        if seller_goes {
            assert_eq!(w.left(0), 0, "the rest went back");
            assert!(w.orn(&w.seller.wallet.address()) > START - 101 * ORN);
        } else {
            assert_eq!(w.offers().await, vec![(id, 400 * ORN, 2 * SOL * 4 / 5)]);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn asking_again_and_again_costs_the_network_little() {
    let w = world();
    let id = w.list(1, 500 * ORN, SOL).await;
    let sam = w.buyer("Sam", 2);
    sam.takes(&w, id, Some(50 * ORN)).await;
    live(&w, 100);
    *w.app.workers().clock.lock().unwrap() = Some((Instant::now(), w.orien.clock().unwrap()));
    w.app.workers().running.store(true, Ordering::Relaxed);
    let count = |count: &std::sync::atomic::AtomicUsize| count.load(Ordering::Relaxed);
    let (sales, clocks) = (count(&w.orien.sales_read), count(&w.orien.clock_read));
    // The order is withdrawn, over and over.
    for _ in 0..40 {
        let (status, body) = w.ask("POST", &format!("swaps/{id}/close"), Some(&w.seller), None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        kick(&w.app, id);
        assert!(w.app.workers().at_work.lock().unwrap().len() <= 1, "one thread for a sale");
    }
    within(10, "the work", async || w.app.workers().at_work.lock().unwrap().is_empty()).await;
    assert!(count(&w.orien.sales_read) - sales < 12, "{} reads", count(&w.orien.sales_read) - sales);
    assert_eq!(count(&w.orien.clock_read), clocks, "the rounds read the clock");

    // Orders whose ORN were never locked, asked about without end.
    *w.orien.latency.lock().unwrap() = Duration::ZERO;
    let (_, body) = w.post(2, 100 * ORN, SOL).await;
    let new = body["offer"]["id"].as_i64().unwrap();
    let ask = async || w.ask("POST", &format!("swaps/{new}/locked"), Some(&w.seller), Some(json!({ "seq": 0 }))).await.0;
    let sales = count(&w.orien.sales_read);
    let mut answers = Vec::new();
    for _ in 0..60 {
        answers.push(ask().await);
    }
    assert_eq!((answers[0], answers[59]), (StatusCode::BAD_REQUEST, StatusCode::SERVICE_UNAVAILABLE));
    assert!(count(&w.orien.sales_read) - sales <= ASKS_A_MINUTE as usize);
    // Nobody else has to wait for that; nor do they, a minute later.
    assert!(w.app.workers().ask(sam.person.id).is_ok());
    w.app.workers().asking.lock().unwrap().get_mut(&w.seller.id).unwrap().1 -= Duration::from_secs(60);
    assert_eq!(ask().await, StatusCode::BAD_REQUEST);
    // Two at once at most.
    let (one, _two) = (w.app.workers().ask(w.seller.id).ok(), w.app.workers().ask(w.seller.id).ok().unwrap());
    assert_eq!(ask().await, StatusCode::SERVICE_UNAVAILABLE);
    drop(one);
    assert_eq!(ask().await, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn orders_that_never_lock_their_orn_have_a_limit() {
    let w = world();
    for sale in 0..20 {
        let (status, body) = w.post(sale + 10, 100 * ORN, SOL).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let id = body["offer"]["id"].as_i64().unwrap();
        w.ask("POST", &format!("swaps/{id}/close"), Some(&w.seller), None).await;
    }
    let (status, body) = w.post(50, 100 * ORN, SOL).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    w.app.store().db.execute("UPDATE sell_sales SET created = created - 3600", []).unwrap();
    assert_eq!(w.post(50, 100 * ORN, SOL).await.0, StatusCode::CREATED);
}

/// The clock is read once in a while, and moves on by itself in between.
#[test]
fn the_clock_kept_moves_on() {
    let w = world();
    let workers = w.app.workers();
    let clock = Clock { epoch: 10, latest: 10, into: 3_590, length: 3_600 };
    assert!(workers.clock_now().is_none());
    *workers.clock.lock().unwrap() = Some((Instant::now() - Duration::from_secs(15), clock));
    let now = workers.clock_now().unwrap();
    assert_eq!((now.epoch, now.latest, now.into), (10, 11, 5));
    *workers.clock.lock().unwrap() = Some((Instant::now() - Duration::from_secs(CLOCK_SECONDS), clock));
    assert!(workers.clock_now().is_none());
}

#[tokio::test]
async fn a_buyer_on_an_older_wallet_waits_for_the_checkpoint_and_then_buys() {
    let w = world();
    let mut sam = w.buyer("Sam", 2);
    sam.old = true;
    let id = w.list(1, 500 * ORN, SOL).await;
    let part = sam.takes(&w, id, Some(100 * ORN)).await;
    w.run();
    assert!(sam.answers(&w, part).await.is_err(), "it can't prove the lock yet");
    // Held for them past the next checkpoint, however long the epoch is.
    let due = w.mine(&sam.person, part).await["due"].as_u64().unwrap();
    assert!(due >= now() + 3_600, "{}", due - now());
    // Then it has to be open: it may be closed for two hours more.
    for _ in 0..3 {
        w.pass(1);
        w.run();
    }
    assert_eq!((w.part_states(id), w.app.store().lapses_for_tests()), (vec!["made".to_string()], 0));
    let mut swap = sam.pays(&w, part).await;
    sam.step(&w, &mut swap);
    w.run();
    sam.step(&w, &mut swap);
    assert_eq!((swap.stage, w.lamports(&w.payout)), (SolStage::Done, SOL / 5));
}

#[tokio::test]
async fn an_order_signed_before_a_crash_is_sent_again_and_never_signed_twice() {
    let mut w = world();
    let sam = w.buyer("Sam", 2);
    let id = w.list(1, 500 * ORN, SOL).await;
    w.orien.sent_orders.lock().unwrap().clear();
    let part = sam.takes(&w, id, Some(100 * ORN)).await;
    *w.orien.orders_fail.lock().unwrap() = true;
    w.run();
    assert_eq!(w.part_states(id), ["sent"]);
    // Another takes a part meanwhile: it waits for its turn.
    let ivy = w.buyer("Ivy", 3);
    let next = ivy.takes(&w, id, Some(50 * ORN)).await;
    w.restart();
    w.run();
    assert_eq!(w.part_states(id), ["sent", "new"]);
    assert_eq!(sam.code(&w, part).await, None);
    *w.orien.orders_fail.lock().unwrap() = false;
    // This time it arrives and its answer is lost.
    *w.orien.order_answers_lost.lock().unwrap() = true;
    w.run();
    *w.orien.order_answers_lost.lock().unwrap() = false;
    w.restart();
    w.run();
    assert_eq!(w.part_states(id), ["made", "made"]);
    assert!(sam.code(&w, part).await.is_some() && ivy.code(&w, next).await.is_some());
    // One order for each number, ever.
    let sent = w.orien.sent_orders.lock().unwrap().clone();
    assert!(sent.len() > 2);
    for one in &sent {
        assert!(sent.iter().all(|other| other.order.seq != one.order.seq || other == one));
    }
}

#[tokio::test]
async fn a_crash_right_after_the_sol_were_taken_finds_them_taken() {
    let mut w = world();
    let sam = w.buyer("Sam", 2);
    let id = w.list(1, 500 * ORN, SOL).await;
    let part = sam.takes(&w, id, Some(100 * ORN)).await;
    w.run();
    let mut swap = sam.pays(&w, part).await;
    w.run();
    sam.step(&w, &mut swap);
    let saved = |w: &World| w.app.store().db.query_row("SELECT swap FROM sell_parts", [], |r| r.get::<_, String>(0)).unwrap();
    let before = saved(&w);
    assert!(!before.contains(&hex::encode([13; 32])), "the fee key is never written down");
    assert!(before.contains("\"secret\":null") && before.contains("\"fee\":\"\""), "nor the secret, besides the sale's own");
    w.run();
    assert_eq!(w.lamports(&w.payout), SOL / 5);
    let sends = w.sol.chain().sent;
    // It stopped after sending the claim and before writing that down.
    w.app.store().db.execute("UPDATE sell_parts SET swap = ?1", [&before]).unwrap();
    w.app.store().db.execute("DELETE FROM swap_finishes", []).unwrap();
    w.restart();
    w.run();
    assert!(saved(&w).contains("\"Done\""));
    assert_eq!((w.lamports(&w.payout), w.sol.chain().sent), (SOL / 5, sends), "nothing is sent twice");
    sam.step(&w, &mut swap);
    sam.finish(&w, part).await;
    assert_eq!(w.state(part), "done");
}

#[tokio::test]
async fn the_buyer_gets_no_orn_before_the_seller_has_the_sol() {
    let w = world();
    let sam = w.buyer("Sam", 2);
    let id = w.list(1, 500 * ORN, SOL).await;
    let part = sam.takes(&w, id, Some(100 * ORN)).await;
    w.run();
    let mut swap = sam.pays(&w, part).await;
    w.run();
    sam.step(&w, &mut swap);
    // The claim never lands: nothing is shown, and no ORN move.
    w.sol.chain().lose_sends = true;
    for _ in 0..5 {
        w.run();
        w.sol.chain().time += 100;
        assert_eq!((w.orn(&sam.me), w.lamports(&w.payout)), (0, 0));
    }
    assert_eq!(w.state(part), "swapping");
    w.sol.chain().lose_sends = false;
    w.sol.chain().time += 100;
    w.run();
    w.run();
    assert_eq!(w.lamports(&w.payout), SOL / 5);
    w.sol.chain().time += 301;
    w.run();
    assert_eq!(w.orn(&sam.me), 100 * ORN - 1_000);
}

#[tokio::test]
async fn cancelling_brings_the_rest_back_at_once_and_a_trade_under_way_finishes() {
    let w = world();
    let (sam, ivy) = (w.buyer("Sam", 2), w.buyer("Ivy", 3));
    let id = w.list(1, 500 * ORN, SOL).await;
    let (paid, unpaid) = (sam.takes(&w, id, Some(100 * ORN)).await, ivy.takes(&w, id, Some(50 * ORN)).await);
    w.run();
    let mut swap = sam.pays(&w, paid).await;
    let before = w.orn(&w.seller.wallet.address());
    let someone = w.buyer("Nia", 4);
    let close = format!("swaps/{id}/close");
    assert_eq!(w.ask("POST", &close, Some(&someone.person), Some(json!({}))).await.0, StatusCode::BAD_REQUEST, "only its seller");
    let (status, body) = w.ask("POST", &close, Some(&w.seller), Some(json!({}))).await;
    assert_eq!((status, body["offer"]["state"].as_str()), (StatusCode::OK, Some("returning")));
    assert!(w.offers().await.is_empty(), "off the board at once");
    assert_eq!(someone.take(&w, id, None).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(w.mine(&w.seller, id).await["offer"]["state"], "returning");
    w.run();
    assert_eq!(w.state(id), "closed");
    let back = w.orn(&w.seller.wallet.address()) - before;
    assert!(back > 350 * ORN && back < 351 * ORN, "{back}");
    assert_eq!(w.ask("POST", &close, Some(&w.seller), Some(json!({}))).await.0, StatusCode::OK, "asked twice does no harm");
    // Sam's trade goes on; Ivy never pays, and hers comes back too.
    sam.step(&w, &mut swap);
    w.run();
    sam.step(&w, &mut swap);
    assert_eq!((swap.stage.clone(), w.lamports(&w.payout)), (SolStage::Done, SOL / 5));
    sam.finish(&w, paid).await;
    w.pass(4);
    w.run();
    assert_eq!(w.state(unpaid), "closed");
    assert_eq!((w.sale_state(id), w.left(0)), ("over".into(), 0));
    assert!(w.offers().await.is_empty());
    let after = w.orn(&w.seller.wallet.address());
    assert!(after + 100 * ORN + ORN > START && after + 100 * ORN < START, "all but what was sold and the fees: {after}");
}

#[tokio::test]
async fn a_new_price_gives_the_order_a_new_number_and_the_orn_stay_locked() {
    let w = world();
    let sam = w.buyer("Sam", 2);
    let old = w.list(1, 500 * ORN, SOL).await;
    let price = async |id: i64, body: Value| w.ask("POST", &format!("swaps/{id}/price"), Some(&w.seller), Some(body)).await;
    let sent = w.orien.sent_orders.lock().unwrap().len();
    let (status, body) = price(old, json!({ "lamports": 2 * SOL })).await;
    assert_eq!((status, body["offer"]["lamports"].as_u64(), body["offer"]["state"].as_str()), (StatusCode::OK, Some(2 * SOL), Some("open")));
    let id = body["offer"]["id"].as_i64().unwrap();
    assert!(id > old, "a number no price was ever shown under");
    assert_eq!(w.offers().await, vec![(id, 500 * ORN, 2 * SOL)]);
    assert_eq!(w.orien.sent_orders.lock().unwrap().len(), sent, "nothing is signed for it");
    // A wallet that still shows the old price: nothing is taken, whatever it
    // asks for.
    for orn in [None, Some(100 * ORN)] {
        let (status, body) = sam.take(&w, old, orn).await;
        assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some(crate::swaps::PRICE_CHANGED)));
    }
    assert_eq!((w.offers().await.len(), w.part_states(old).len()), (1, 0));
    // The old number says what became of it, to its seller and on a card.
    let was = w.mine(&w.seller, old).await;
    assert_eq!((was["offer"]["state"].as_str(), was["offer"]["replaced_by"].as_i64()), (Some("closed"), Some(id)));
    assert_eq!(w.mine(&w.seller, id).await["offer"].get("replaced_by"), None);
    let (status, body) = price(old, json!({ "lamports": 3 * SOL })).await;
    assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some("This order already has a newer price. Check it, then set the price again.")));
    let (status, body) = price(id, json!({ "lamports": MIN_LAMPORTS - 1 })).await;
    assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some("Smallest sell offer is 0.01 SOL.")));
    // The same price again is no new one.
    assert_eq!(w.reprice(id, 2 * SOL, None).await, id);
    for number in [old, id] {
        let path = format!("swaps/{number}/price");
        let (status, body) = w.ask("POST", &path, Some(&sam.person), Some(json!({ "lamports": SOL }))).await;
        assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some("That sell order isn't open any more.")), "not someone else's");
    }
    // Someone buys part of it just before the new price comes in: that price
    // was for all of it.
    let part = sam.takes(&w, id, Some(400 * ORN)).await;
    for body in [json!({ "lamports": 3 * SOL }), json!({ "lamports": 3 * SOL, "orn": 500 * ORN })] {
        let (status, body) = price(id, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body["error"].as_str().unwrap().contains("just bought part"), "{body}");
    }
    assert_eq!(w.offers().await, vec![(id, 100 * ORN, 2 * SOL / 5)]);
    let last = w.reprice(id, SOL, Some(100 * ORN)).await;
    // The part goes at the price it was taken at.
    w.run();
    let mut swap = sam.pays(&w, part).await;
    sam.step(&w, &mut swap);
    w.run();
    assert_eq!(w.lamports(&w.payout), 2 * SOL * 4 / 5);
    assert_eq!(w.offers().await, vec![(last, 100 * ORN, SOL)]);
    sam.step(&w, &mut swap);
    sam.finish(&w, part).await;
    // Every number leads to the last one, and tells of all that sold since.
    let card = w.card(old);
    assert_eq!((card["state"].as_str(), card["replaced_by"].as_i64()), (Some("open"), Some(last)));
    assert_eq!((card["orn"].as_u64(), card["filled"].as_u64(), card["filled_lamports"].as_u64()), (Some(500 * ORN), Some(400 * ORN), Some(2 * SOL * 4 / 5)));
    let now = w.card(last);
    assert_eq!((now["state"].as_str(), now.get("replaced_by"), now["orn"].as_u64(), now["filled"].as_u64()), (Some("open"), None, Some(100 * ORN), Some(0)));
    assert_eq!(w.mine(&w.seller, old).await["offer"]["replaced_by"], last);
    let agent = w.mine(&w.seller, last).await["agent"].as_str().unwrap().to_string();
    assert_eq!(w.ask("GET", &format!("swaps/sale?agent={agent}"), None, None).await.1["offer"], last);
    let (status, body) = w.ask("POST", &format!("swaps/{old}/locked"), Some(&w.seller), Some(json!({ "seq": 0 }))).await;
    assert_eq!((status, body["offer"]["id"].as_i64()), (StatusCode::OK, Some(last)));

    // The rest sells whole under the last number, and all of it is done.
    let ivy = w.buyer("Ivy", 3);
    assert_eq!(ivy.buys(&w, last, None).await, last);
    let card = w.card(old);
    assert_eq!((card["state"].as_str(), card["filled"].as_u64(), card["filled_lamports"].as_u64()), (Some("filled"), Some(500 * ORN), Some(2 * SOL * 4 / 5 + SOL)));
    let (_, history) = w.ask("GET", "swaps/history", None, None).await;
    assert_eq!(history["swaps"].as_array().unwrap().len(), 2, "two trades, whatever the numbers: {history}");
    w.run();
    assert_eq!((w.sale_state(old), w.left(0)), ("over".into(), 0));
    assert_eq!(w.ask("GET", &format!("swaps/sale?agent={agent}"), None, None).await.1["offer"], Value::Null);
    assert_eq!(w.mine(&w.seller, old).await, Value::Null, "nothing left to follow");
}

#[tokio::test]
async fn cancelling_by_an_older_number_takes_the_order_down() {
    let w = world();
    let old = w.list(1, 500 * ORN, SOL).await;
    let id = w.reprice(old, 2 * SOL, None).await;
    // The answer to the new price was lost: its wallet knows the old number.
    let (status, body) = w.ask("POST", &format!("swaps/{old}/close"), Some(&w.seller), Some(json!({}))).await;
    assert_eq!((status, body["offer"]["id"].as_i64(), body["offer"]["state"].as_str()), (StatusCode::OK, Some(id), Some("returning")));
    assert!(w.offers().await.is_empty());
    w.run();
    assert_eq!((w.sale_state(old), w.state(id), w.orn(&w.seller.wallet.address())), ("over".into(), "closed".into(), START - 2_000));
    let card = w.card(old);
    assert_eq!((card["state"].as_str(), card["replaced_by"].as_i64()), (Some("withdrawn"), Some(id)));
}

#[tokio::test]
async fn a_buyer_pays_no_more_than_they_agreed_to() {
    let w = world();
    let (sam, ivy) = (w.buyer("Sam", 2), w.buyer("Ivy", 3));
    let id = w.list(1, 500 * ORN, SOL).await;
    let take = async |who: &Buyer, id: i64, orn: Option<u64>, most: Option<u64>| {
        let body = json!({ "address": who.me.to_string(), "swap_version": 4, "orn": orn, "most": most });
        w.ask("POST", &format!("swaps/{id}/take"), Some(&who.person), Some(body)).await
    };
    let refused = |answer: (StatusCode, Value)| assert_eq!((answer.0, answer.1["error"].as_str()), (StatusCode::BAD_REQUEST, Some("The price just changed. Look at it again before you buy.")));
    refused(take(&sam, id, Some(100 * ORN), Some(SOL / 5 - 1)).await);
    refused(take(&sam, id, Some(500 * ORN), Some(SOL - 1)).await);
    refused(take(&sam, id, None, Some(SOL - 1)).await);
    assert_eq!((w.offers().await, w.part_states(id).len()), (vec![(id, 500 * ORN, SOL)], 0), "nothing was taken");
    let (status, body) = take(&sam, id, Some(100 * ORN), Some(SOL / 5)).await;
    assert_eq!((status, body["swap"]["offer"]["lamports"].as_u64()), (StatusCode::OK, Some(SOL / 5)));
    // Fewer are left than Ivy asks for: her wallet would give them back, so
    // none are held for her.
    let (status, body) = take(&ivy, id, Some(500 * ORN), Some(SOL)).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::BAD_REQUEST, Some("Someone just bought part of this order, so less of it is left. Look at it again before you buy."))
    );
    assert_eq!((w.offers().await, w.part_states(id).len()), (vec![(id, 400 * ORN, SOL * 4 / 5)], 1));
    let (status, body) = take(&ivy, id, Some(400 * ORN), Some(SOL * 4 / 5)).await;
    assert_eq!((status, body["swap"]["offer"]["lamports"].as_u64()), (StatusCode::OK, Some(SOL * 4 / 5)));

    // The same for an order that locked nothing.
    let old = w.old_order(100 * ORN, SOL).await;
    w.app.store().saw_app(w.seller.id).unwrap();
    let nia = w.buyer("Nia", 4);
    refused(take(&nia, old, Some(50 * ORN), Some(SOL / 2 - 1)).await);
    refused(take(&nia, old, None, Some(SOL - 1)).await);
    assert_eq!(take(&nia, old, Some(50 * ORN), Some(SOL / 2)).await.0, StatusCode::OK);
}

/// Prices change again and again while buyers take parts and never pay: what
/// comes back is always at the last price, under a number that never had
/// another.
#[tokio::test]
async fn what_comes_back_is_sold_at_the_price_now_under_a_number_of_its_own() {
    let w = world();
    let (sam, ivy, nia) = (w.buyer("Sam", 2), w.buyer("Ivy", 3), w.buyer("Nia", 4));
    let first = w.list(1, 500 * ORN, SOL).await;
    let part = sam.takes(&w, first, Some(200 * ORN)).await;
    w.run();
    w.pass(2);
    // Twice the price, then all that is left is taken at it.
    let second = w.reprice(first, SOL * 12 / 10, Some(300 * ORN)).await;
    let whole = ivy.takes(&w, second, None).await;
    assert_eq!(whole, second);
    w.run();
    let lapse = |row: i64| w.app.store().db.execute("UPDATE swap_offers SET due = 1 WHERE id = ?1", [row]).unwrap();
    lapse(part);
    w.run();
    let agent = w.mine(&w.seller, second).await["agent"].as_str().unwrap().to_string();
    let number = |w: &World| w.app.store().sale_by_agent(&agent).unwrap();
    assert_eq!(number(&w), Some(second), "none is open, but the sale is still going: never null");
    w.pass(2);
    w.run();
    // Sam's 200 are back with nothing open to join: at the price now, not at
    // the one he took them at, and not under his number.
    let [(third, orn, lamports)] = w.offers().await[..] else { panic!("one offer") };
    assert!(third > second && orn > 199 * ORN && lamports.abs_diff(orn * 4 / 1_000) <= 1, "{third} {orn} {lamports}");
    assert_eq!(w.app.store().swap_offer(part).unwrap().unwrap().replaced_by, Some(third));
    assert_eq!(number(&w), Some(third));
    // Half of that is taken, the price changes once more, and Ivy's come back.
    let half = nia.takes(&w, third, Some(100 * ORN)).await;
    let left = orn - 100 * ORN;
    let fourth = w.reprice(third, SOL, Some(left)).await;
    w.run();
    lapse(whole);
    lapse(half);
    w.run();
    w.pass(4);
    w.run();
    let [(last, orn, lamports)] = w.offers().await[..] else { panic!("one offer") };
    assert_eq!(last, fourth);
    assert!(orn > 499 * ORN && lamports.abs_diff(worth(orn, left, SOL)) <= 4, "all of it, at the last price: {orn} for {lamports}");
    // Every number an order had leads there, also the first card shared.
    for number in [first, second, third] {
        assert_eq!(w.app.store().swap_offer(number).unwrap().unwrap().replaced_by, Some(fourth), "{number}");
        let card = w.card(number);
        assert_eq!((card["state"].as_str(), card["replaced_by"].as_i64(), card["filled"].as_u64()), (Some("open"), Some(fourth), Some(0)), "{card}");
    }
    let mine = w.ask("GET", "swaps/mine", Some(&w.seller), None).await.1;
    let live: Vec<i64> = mine["swaps"].as_array().unwrap().iter().filter(|s| s["offer"]["state"] != "closed").map(|s| s["offer"]["id"].as_i64().unwrap()).collect();
    assert_eq!(live, [fourth]);
    // And it sells.
    let leo = w.buyer("Leo", 5);
    leo.buys(&w, fourth, None).await;
    assert_eq!(w.lamports(&w.payout), lamports);
}

#[tokio::test]
async fn too_little_to_sell_at_the_price_now_goes_back_to_the_seller() {
    let w = world();
    let (sam, ivy) = (w.buyer("Sam", 2), w.buyer("Ivy", 3));
    let id = w.list(1, 500 * ORN, SOL).await;
    let part = sam.takes(&w, id, Some(10 * ORN)).await;
    // A tenth of the price: Sam's part is worth less than a trade may be.
    let id = w.reprice(id, SOL * 98 / 1_000, Some(490 * ORN)).await;
    ivy.buys(&w, id, None).await;
    w.app.store().db.execute("UPDATE swap_offers SET due = 1 WHERE id = ?1", [part]).unwrap();
    w.run();
    w.pass(4);
    w.run();
    w.run();
    assert!(w.offers().await.is_empty());
    assert_eq!((w.sale_state(1), w.left(0)), ("over".into(), 0));
}

/// However buyers and a seller's new prices cross, a take is at the price its
/// number always had, and no more ORN are for sale than there are.
#[tokio::test(flavor = "multi_thread")]
async fn a_price_change_and_a_take_never_mix() {
    let w = world();
    let first = w.list(1, 1_000 * ORN, SOL).await;
    let buyers: Vec<Buyer> = ["Sam", "Ivy", "Nia", "Leo"].iter().zip(2..).map(|(name, seed)| w.buyer(name, seed)).collect();
    std::thread::scope(|scope| {
        let app = &w.app;
        let seller = w.seller.id;
        scope.spawn(move || {
            let mut id = first;
            for n in 0..60u64 {
                let left = app.store().swap_offer(id).unwrap().unwrap().orn;
                if let Ok(offer) = price(app, seller, id, SOL / 2 + n * 7_000_000, Some(left)) {
                    id = offer.id;
                }
            }
        });
        for buyer in &buyers {
            let (who, to) = (buyer.person.id, buyer.me.to_string());
            scope.spawn(move || {
                for _ in 0..60 {
                    let Some(seen) = app.store().open_swaps_in(&["sol"]).unwrap().first().cloned() else { continue };
                    std::thread::yield_now();
                    let orn = 30 * ORN;
                    let agreed = worth(orn, seen.orn, seen.lamports) + 1;
                    // As 2.6.0 asks: without the most they agreed to.
                    let taken = app.store().take_swap_part(who, seen.id, &to, Some(orn));
                    if let Ok(taken) = taken {
                        assert!(taken.offer.lamports <= agreed, "{} for at most {agreed}", taken.offer.lamports);
                        app.store().release_take(who, taken.offer.id).unwrap();
                    }
                }
            });
        }
    });
    let offers = w.offers().await;
    let [(last, orn, lamports)] = offers[..] else { panic!("one offer: {offers:?}") };
    assert_eq!(orn, 1_000 * ORN, "all of it is back");
    let (has, for_) = w.app.store().db.query_row("SELECT price_orn, price_lamports FROM sell_sales", [], |r| Ok((r.get::<_, u64>(0)?, r.get::<_, u64>(1)?))).unwrap();
    assert!(lamports.abs_diff(worth(orn, has, for_)) <= 200, "{lamports} of {}", worth(orn, has, for_));
    assert_eq!(w.app.store().swap_offer(first).unwrap().unwrap().replaced_by, Some(last));
}

#[tokio::test]
async fn an_offers_number_is_never_given_twice() {
    let mut w = world();
    let sam = w.buyer("Sam", 2);
    let mut last = w.list(1, 500 * ORN, SOL).await;
    // A part, a new price, an old kind of order and a buy order each have one
    // more, whatever was deleted just before.
    let gone = |w: &World| w.app.store().db.execute("DELETE FROM swap_offers WHERE id = (SELECT MAX(id) FROM swap_offers)", []).unwrap();
    // The deleted account's order had the newest number of all: the next one
    // is another, so its sale can be kept.
    w.app.store().delete_account(w.seller.id).unwrap();
    w.run();
    let orders = w.seller.orders.get();
    w.seller = person(&w.app, "Maya", 1);
    w.seller.orders.set(orders);
    let id = w.list(2, 500 * ORN, SOL).await;
    assert!(id > last, "{id} after {last}");
    last = id;
    for next in [w.reprice(id, 2 * SOL, None).await, w.old_order(100 * ORN, SOL).await] {
        assert!(next > last);
        last = next;
    }
    gone(&w);
    let next = w.old_order(100 * ORN, SOL).await;
    assert!(next > last);
    last = next;
    gone(&w);
    let current = w.offers().await.iter().map(|o| o.0).min().unwrap();
    let part = sam.takes(&w, current, Some(50 * ORN)).await;
    assert!(part > last);
    gone(&w);
    let buy = w.app.store().post_buy_offer(sam.person.id, "sol", ORN, SOL, &sam.me.to_string()).unwrap().id;
    assert!(buy > part);
    // On a server from before, which kept no such number: past those of
    // trades whose offers are gone.
    w.app.store().db.execute("DELETE FROM swap_numbers", []).unwrap();
    w.app.store().db.execute("INSERT INTO trades_goal_trades (source, ref, day, at, orn, lamports, low, high, counted) VALUES ('offer', 900, 1, 1, 1, 1, 1, 1, 1)", []).unwrap();
    w.restart();
    assert_eq!(w.old_order(100 * ORN, SOL).await, 901);
}

#[tokio::test]
async fn a_sale_nearly_out_of_time_comes_back_and_its_seller_is_told() {
    let w = world();
    let id = w.list_until(1, 500 * ORN, SOL, 30).await;
    w.pass(24);
    w.run();
    assert_eq!(w.offers().await.len(), 1, "six epochs left");
    w.pass(1);
    w.run();
    assert!(w.offers().await.is_empty());
    assert_eq!((w.state(id), w.sale_state(id)), ("closed".into(), "over".into()));
    assert_eq!(w.orn(&w.seller.wallet.address()), START - 2_000, "the ORN are back, less two fees");
    let said = messages(&w, w.seller.id);
    assert_eq!(said.len(), 1);
    assert!(said[0].contains("time is up"), "{said:?}");
}

/// What Orien wrote to an account.
fn messages(w: &World, account: i64) -> Vec<String> {
    let store = w.app.store();
    let mut statement = store.db.prepare("SELECT m.body FROM messages m JOIN conversations c ON c.id = m.conversation WHERE ?1 IN (c.buyer, c.seller) ORDER BY m.id").unwrap();
    statement.query_map([account], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
}

#[tokio::test]
async fn a_seller_who_withdraws_on_the_network_takes_the_offer_down() {
    let w = world();
    let sam = w.buyer("Sam", 2);
    let id = w.list(1, 500 * ORN, SOL).await;
    let part = sam.takes(&w, id, Some(100 * ORN)).await;
    w.run();
    w.sign(&w.seller, Kind::Withdraw { seq: 0 }, w.seller.wallet.address(), 0);
    w.run();
    assert!(w.offers().await.is_empty());
    assert!(messages(&w, w.seller.id)[0].contains("took back"));
    // The part already locked for Sam is still his to buy.
    let mut swap = sam.pays(&w, part).await;
    sam.step(&w, &mut swap);
    w.run();
    sam.step(&w, &mut swap);
    assert_eq!((swap.stage, w.lamports(&w.payout)), (SolStage::Done, SOL / 5));
    w.sol.chain().time += 301;
    w.pass(1);
    w.run();
    assert_eq!((w.sale_state(id), w.left(0)), ("over".into(), 0));

    // One taken in the same moment as the withdrawal: refused for good, so
    // the buyer is let go with nothing paid.
    let id = w.list(2, 500 * ORN, SOL).await;
    let part = sam.takes(&w, id, Some(100 * ORN)).await;
    *w.orien.orders_fail.lock().unwrap() = true;
    w.run();
    *w.orien.orders_fail.lock().unwrap() = false;
    w.sign(&w.seller, Kind::Withdraw { seq: w.seller.orders.get() - 1 }, w.seller.wallet.address(), 0);
    w.run();
    assert_eq!(w.part_states(id), ["sent"], "not in the epoch it was signed in");
    w.pass(1);
    w.run();
    assert_eq!((w.part_states(id), w.state(part)), (vec!["dropped".to_string()], "closed".into()));
    assert_eq!((w.sale_state(id), w.app.store().lapses_for_tests()), ("over".into(), 0));
}

#[tokio::test]
async fn a_sale_that_isnt_what_was_listed_never_opens_and_comes_back() {
    let w = world();
    let seller = w.seller.wallet.address();
    // Fewer ORN than listed; too short a time; another root.
    for (sale, locks, epochs, root) in [(1, 499 * ORN, 2_000, 1), (2, 501 * ORN, 20, 2), (3, 501 * ORN, 2_000, 1)] {
        let (_, body) = w.post(sale, 500 * ORN, SOL).await;
        let id = body["offer"]["id"].as_i64().unwrap();
        let before = w.orn(&seller);
        let seq = w.lock(root, locks, body["agent"].as_str().unwrap(), epochs);
        let (status, body) = w.ask("POST", &format!("swaps/{id}/locked"), Some(&w.seller), Some(json!({ "seq": seq }))).await;
        assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some(BAD_SALE)));
        w.run();
        assert!(w.offers().await.is_empty());
        if root == sale {
            assert_eq!((w.sale_state(id), w.orn(&seller)), ("over".into(), before - 2_000), "back, less two fees");
        }
    }
}

#[tokio::test]
async fn an_order_whose_orn_never_come_goes_and_orn_that_come_late_go_back() {
    let w = world();
    let (_, body) = w.post(1, 500 * ORN, SOL).await;
    let (id, agent) = (body["offer"]["id"].as_i64().unwrap(), body["agent"].as_str().unwrap().to_string());
    w.run();
    assert_eq!(w.state(id), "locking");
    w.app.store().db.execute("UPDATE sell_sales SET created = created - 1900", []).unwrap();
    w.run();
    assert_eq!((w.state(id), w.sale_state(id)), ("closed".into(), "locking".into()));
    w.lock(1, 501 * ORN, &agent, 2_000);
    w.run();
    assert_eq!((w.sale_state(id), w.orn(&w.seller.wallet.address())), ("over".into(), START - 2_000));
    // Cancelled while its ORN were being locked: the same.
    let (_, body) = w.post(2, 500 * ORN, SOL).await;
    let id = body["offer"]["id"].as_i64().unwrap();
    assert_eq!(w.ask("POST", &format!("swaps/{id}/close"), Some(&w.seller), Some(json!({}))).await.0, StatusCode::OK);
    w.lock(2, 501 * ORN, body["agent"].as_str().unwrap(), 2_000);
    w.run();
    assert_eq!((w.state(id), w.orn(&w.seller.wallet.address())), ("closed".into(), START - 4_000));
    // And one that never comes is forgotten, keys and all.
    let (_, body) = w.post(3, 500 * ORN, SOL).await;
    let id = body["offer"]["id"].as_i64().unwrap();
    w.app.store().db.execute("UPDATE sell_sales SET created = created - 200000 WHERE offer = ?1", [id]).unwrap();
    w.run();
    assert!(w.app.store().sale(id).unwrap().unwrap().seed.is_none());
}

#[tokio::test]
async fn posting_needs_the_right_secrets_an_open_network_and_a_wallet_that_can_be_paid() {
    let w = world();
    let good = secrets(1);
    let root = hex::encode(Secrets::from_secrets(&good).unwrap().root());
    let body = |secrets: &[[u8; 32]], root: &str, payout: &str| {
        json!({
            "coin": "sol", "orn": 500 * ORN, "lamports": SOL, "payout": payout, "wallet": w.seller.wallet.address().to_string(), "swap_version": 6,
            "root": root, "secrets": secrets.iter().map(hex::encode).collect::<Vec<_>>(),
        })
    };
    let payout = solana::text(&w.payout.pubkey());
    let program = [66u8; 32];
    w.sol.chain().programs.insert(program);
    let bad = [
        body(&good[1..], &root, &payout),
        body(&secrets(2), &root, &payout),
        body(&good, "zz", &payout),
        body(&good, &root, "nowhere"),
        body(&good, &root, &solana::text(&program)),
    ];
    for body in bad {
        let (status, answer) = w.ask("POST", "swaps", Some(&w.seller), Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    }
    let stranger = w.buyer("Sam", 2);
    assert_eq!(w.ask("POST", "swaps", Some(&stranger.person), Some(body(&good, &root, &payout))).await.0, StatusCode::BAD_REQUEST, "someone else's wallet");
    // Before the network takes sales.
    w.orien.ledger.lock().unwrap().as_mut().unwrap().set_sales_from(500);
    let (status, answer) = w.post(1, 500 * ORN, SOL).await;
    assert_eq!((status, answer["error"].as_str()), (StatusCode::BAD_REQUEST, Some(NOT_OPEN)));
    w.orien.ledger.lock().unwrap().as_mut().unwrap().set_sales_from(0);
    w.list(1, 500 * ORN, SOL).await;
    let (status, _) = w.post(1, 500 * ORN, SOL).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "secrets are never used twice");
    // Nothing can be added to a locked order, nor merged with it.
    let (status, answer) = w.ask("POST", "swaps/1/add", Some(&w.seller), Some(json!({ "orn": ORN, "lamports": SOL / 500 }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(answer["error"].as_str().unwrap().contains("locked"));
    let other = w.list(2, 100 * ORN, SOL / 5).await;
    assert_eq!(w.ask("POST", "swaps/1/merge", Some(&w.seller), Some(json!({ "from": other }))).await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_switch_gives_old_sell_orders_a_week_and_refuses_new_ones_at_once() {
    let mut w = world();
    let sam = w.buyer("Sam", 2);
    let ids = [w.old_order(500 * ORN, SOL).await, w.old_order(500 * ORN, SOL).await];
    let locked = w.list(1, 100 * ORN, SOL / 5).await;
    let nia = person(&w.app, "Nia", 4);
    w.app.store().post_offer(nia.id, "sol", 50 * ORN, SOL, Some(&solana::text(&w.payout.pubkey())), Some(&nia.wallet.address().to_string())).unwrap();
    let buying = w.app.store().post_buy_offer(sam.person.id, "sol", ORN, SOL, &sam.me.to_string()).unwrap().id;
    w.run();
    assert_eq!(w.offers().await.len(), 4, "without the file nothing changes");

    // The file changes nothing either until the network takes sales.
    std::fs::write(w.dir.join(SWITCH), "").unwrap();
    w.orien.ledger.lock().unwrap().as_mut().unwrap().set_sales_from(500);
    w.run();
    assert_eq!((w.board().await["locked_sells"].as_bool(), messages(&w, w.seller.id).len()), (Some(false), 0));
    w.old_order(10 * ORN, SOL).await;
    w.orien.ledger.lock().unwrap().as_mut().unwrap().set_sales_from(0);

    // From then on new ones are refused at once, and the old stay a week.
    let (status, body) = w.post_old(500 * ORN, SOL).await;
    assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some(UPDATE)));
    assert_eq!(w.board().await["locked_sells"], true);
    let more = json!({ "orn": ORN, "lamports": SOL / 500 });
    let (status, body) = w.ask("POST", &format!("swaps/{}/add", ids[0]), Some(&w.seller), Some(more)).await;
    assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some(UPDATE)), "nor can more be added to an old one");
    w.run();
    w.run();
    let started = w.app.store().switched().unwrap().unwrap();
    assert_eq!(w.offers().await.len(), 5, "they stay up");
    assert_eq!(messages(&w, w.seller.id), [staying(started + OLD_SECONDS)], "one message, however many orders");
    assert_eq!(messages(&w, nia.id).len(), 1);
    assert!(messages(&w, sam.person.id).is_empty(), "nothing to a buyer");
    let (_, talks) = w.ask("GET", "conversations", Some(&w.seller), None).await;
    assert!(talks.to_string().contains("OrienBot"), "{talks}");
    // They work as before: one is being bought, and Nia cancels hers.
    w.app.store().saw_app(w.seller.id).unwrap();
    let part = sam.takes(&w, ids[0], Some(100 * ORN)).await;
    let nias = w.offers().await.into_iter().find(|o| o.1 == 50 * ORN).unwrap().0;
    assert_eq!(w.ask("POST", &format!("swaps/{nias}/close"), Some(&nia), Some(json!({}))).await.0, StatusCode::OK);

    // Neither a restart nor taking the file away for a while starts the week
    // again.
    let back = |w: &World, seconds: u64| w.app.store().db.execute("UPDATE sell_switch SET started = started - ?1", [seconds]).unwrap();
    back(&w, OLD_SECONDS - 60);
    std::fs::remove_file(w.dir.join(SWITCH)).unwrap();
    w.run();
    assert_eq!(w.board().await["locked_sells"], false);
    std::fs::write(w.dir.join(SWITCH), "").unwrap();
    w.restart();
    w.run();
    let kept = w.app.store().switched().unwrap();
    assert_eq!((kept, w.offers().await.len()), (Some(started - OLD_SECONDS + 60), 4));
    assert_eq!(messages(&w, w.seller.id).len(), 1, "and nobody is told twice");

    back(&w, 60);
    w.run();
    w.run();
    assert_eq!(w.offers().await, vec![(locked, 100 * ORN, SOL / 5)]);
    assert_eq!(w.state(part), "held", "a trade under way goes on");
    assert_eq!(w.state(buying), "open", "buy orders are not touched");
    let said = messages(&w, w.seller.id);
    assert_eq!((said.len(), said[1].as_str()), (2, TAKEN_DOWN));
    assert_eq!(messages(&w, nia.id).len(), 1, "she had none up any more");
    // It falls through: it doesn't come back on the board.
    w.app.store().db.execute("UPDATE swap_offers SET due = 1 WHERE id = ?1", [part]).unwrap();
    w.run();
    w.run();
    assert_eq!((w.offers().await.len(), messages(&w, w.seller.id).len()), (1, 2));
    assert_eq!(w.post_old(500 * ORN, SOL).await.0, StatusCode::BAD_REQUEST);
    std::fs::remove_file(w.dir.join(SWITCH)).unwrap();
    assert_eq!(w.post_old(500 * ORN, SOL).await.0, StatusCode::CREATED, "looked at afresh each time");
}

#[test]
fn the_message_names_the_day() {
    // 2026-12-30, at noon.
    let said = staying(1_798_632_000);
    assert!(said.contains("Your old sell orders stay up until December 30. To switch,"), "{said}");
    assert!(!said.contains('\u{2014}') && !TAKEN_DOWN.contains('\u{2014}'));
}

#[tokio::test]
async fn a_sale_ends_after_64_parts_and_the_rest_comes_back() {
    let w = world();
    let sam = w.buyer("Sam", 2);
    let id = w.list(1, 5_000 * ORN, 10 * SOL).await;
    // 63 parts were taken and never paid for, long ago.
    for index in 0..63 {
        w.app
            .store()
            .db
            .execute(
                "INSERT INTO sell_parts (sale, offer, orn, lamports, buyer, payout, idx, state, created, updated) VALUES (?1, ?1, 1, 1, '', '', ?2, 'back', 0, 0)",
                params![id, index],
            )
            .unwrap();
    }
    w.run();
    assert_eq!(w.offers().await.len(), 1, "one part is left");
    let part = sam.takes(&w, id, Some(100 * ORN)).await;
    let ivy = w.buyer("Ivy", 3);
    assert_eq!(ivy.take(&w, id, None).await.0, StatusCode::BAD_REQUEST, "and it is Sam's");
    w.run();
    assert_eq!(w.state(id), "closed");
    assert!(messages(&w, w.seller.id)[0].contains("64 parts"));
    let mut swap = sam.pays(&w, part).await;
    sam.step(&w, &mut swap);
    w.run();
    sam.step(&w, &mut swap);
    assert_eq!(swap.stage, SolStage::Done);
    w.sol.chain().time += 301;
    w.run();
    assert_eq!((w.sale_state(id), w.left(0)), ("over".into(), 0));
}

#[tokio::test]
async fn a_row_that_was_changed_can_pay_nobody_else() {
    let w = world();
    let sam = w.buyer("Sam", 2);
    let id = w.list(1, 500 * ORN, SOL).await;
    let part = sam.takes(&w, id, Some(100 * ORN)).await;
    w.run();
    let mut swap = sam.pays(&w, part).await;
    sam.step(&w, &mut swap);
    let thief = solana::text(&Keypair::from_secret(&[99; 32]).pubkey());
    for (table, key) in [("swap_offers", "id"), ("sell_parts", "offer"), ("sell_sales", "offer")] {
        let row = if table == "sell_sales" { id } else { part };
        let change = |to: &str| w.app.store().db.execute(&format!("UPDATE {table} SET payout = ?1 WHERE {key} = ?2"), params![to, row]).unwrap();
        change(&thief);
        w.run();
        assert_eq!((w.lamports(&w.payout), w.sol.chain().secrets.len()), (0, 0), "{table}: stopped before anything is shown");
        change(&solana::text(&w.payout.pubkey()));
    }
    w.run();
    assert_eq!(w.lamports(&w.payout), SOL / 5, "put right, it goes on");
}

#[tokio::test]
async fn an_account_that_is_gone_or_suspended_gets_its_orn_back() {
    let w = world();
    let sam = w.buyer("Sam", 2);
    let id = w.list(1, 500 * ORN, SOL).await;
    let part = sam.takes(&w, id, Some(100 * ORN)).await;
    w.run();
    let mut swap = sam.pays(&w, part).await;
    w.run();
    w.app.store().suspend(w.seller.id, "a test").unwrap();
    sam.step(&w, &mut swap);
    w.run();
    sam.step(&w, &mut swap);
    assert_eq!((swap.stage, w.lamports(&w.payout)), (SolStage::Done, SOL / 5), "the trade under way finishes");
    w.sol.chain().time += 301;
    w.run();
    assert_eq!((w.sale_state(id), w.left(0)), ("over".into(), 0));
    assert!(w.orn(&w.seller.wallet.address()) > START - 101 * ORN);

    let w = world();
    let id = w.list(1, 500 * ORN, SOL).await;
    w.app.store().delete_account(w.seller.id).unwrap();
    w.run();
    assert_eq!((w.sale_state(id), w.orn(&w.seller.wallet.address())), ("over".into(), START - 2_000));
}

#[tokio::test]
async fn a_stop_between_two_steps_loses_neither_the_trade_nor_the_orn() {
    let mut w = world();
    let (sam, ivy) = (w.buyer("Sam", 2), w.buyer("Ivy", 3));
    let id = w.list(1, 500 * ORN, SOL).await;
    let (paid, unpaid) = (sam.takes(&w, id, Some(100 * ORN)).await, ivy.takes(&w, id, Some(50 * ORN)).await);
    w.run();
    let mut swap = sam.pays(&w, paid).await;
    ivy.answers(&w, unpaid).await.unwrap();
    sam.step(&w, &mut swap);
    w.run();
    // It stopped once the SOL were saved as paid, before the history had it.
    w.app.store().db.execute("DELETE FROM swap_finishes", []).unwrap();
    // And with the other's saved as fallen through, and its take not ended.
    let store = w.app.store();
    let saved: String = store.db.query_row("SELECT swap FROM sell_parts WHERE offer = ?1", [unpaid], |r| r.get(0)).unwrap();
    let mut other: SolSwap = serde_json::from_str(&saved).unwrap();
    other.stage = SolStage::Cancelled { why: "a test".into() };
    store.db.execute("UPDATE sell_parts SET swap = ?1 WHERE offer = ?2", params![bare(&other).unwrap(), unpaid]).unwrap();
    drop(store);
    w.restart();
    w.run();
    assert_eq!(w.part_states(id), ["made", "lapsed"]);
    sam.finish(&w, paid).await;
    assert_eq!(w.state(paid), "done");
    w.pass(4);
    w.run();
    assert!(w.offers().await[0].1 > 399 * ORN, "Ivy's part is for sale again");
}

#[tokio::test]
async fn a_buyer_can_neither_hang_a_part_nor_hide_a_sale() {
    let w = world();
    let (sam, ivy) = (w.buyer("Sam", 2), w.buyer("Ivy", 3));
    let id = w.list(1, 500 * ORN, SOL).await;
    let (part, bad) = (sam.takes(&w, id, Some(100 * ORN)).await, ivy.takes(&w, id, Some(50 * ORN)).await);
    w.run();
    // A reply whose lock is no address: refused, and harmless were it kept.
    let offer = SolOffer::read(&ivy.code(&w, bad).await.unwrap()).unwrap();
    let reply = SolReply { hash: offer.hash, refund: solana::text(&ivy.wallet.pubkey()), lock: "nowhere".into() }.code();
    let (status, body) = w.ask("POST", &format!("swaps/{bad}/reply"), Some(&ivy.person), Some(json!({ "code": reply }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    w.app.store().db.execute("UPDATE swap_offers SET reply_code = ?1, due = NULL WHERE id = ?2", params![reply, bad]).unwrap();
    w.run();
    assert_eq!(w.part_states(id), ["made", "lapsed"]);
    // A buyer who says it was cancelled, with the ORN in their wallet.
    let mut swap = sam.pays(&w, part).await;
    sam.step(&w, &mut swap);
    let finish = format!("swaps/{part}/finish");
    assert_eq!(w.ask("POST", &finish, Some(&sam.person), Some(json!({ "done": false }))).await.0, StatusCode::OK);
    assert_eq!(w.state(part), "swapping");
    w.run();
    assert_eq!((w.state(part), w.lamports(&w.payout)), ("done".into(), SOL / 5), "the seller was paid: it's a sale");
}

/// As it is live: a take starts the work by itself, and several at once
/// never sign two orders at one number.
#[tokio::test(flavor = "multi_thread")]
async fn a_take_gets_its_offer_code_at_once() {
    let w = world();
    let id = w.list(1, 500 * ORN, SOL).await;
    let buyers: Vec<Buyer> = ["Sam", "Ivy", "Nia", "Leo"].iter().zip(2..).map(|(name, seed)| w.buyer(name, seed)).collect();
    w.orien.sent_orders.lock().unwrap().clear();
    w.app.workers().running.store(true, Ordering::Relaxed);
    let started = Instant::now();
    let mut codes = Vec::new();
    for buyer in &buyers {
        let part = buyer.takes(&w, id, Some(50 * ORN)).await;
        codes.push((buyer, part));
    }
    for (buyer, part) in codes {
        while buyer.code(&w, part).await.is_none() {
            assert!(started.elapsed() < Duration::from_secs(10), "no offer code");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    let mut numbers: Vec<u64> = w.orien.sent_orders.lock().unwrap().iter().map(|signed| signed.order.seq).collect();
    numbers.sort();
    assert_eq!(numbers, [0, 1, 2, 3]);
}

#[test]
fn only_one_program_runs_the_sales() {
    let w = world();
    let held = only_one(&w.app).unwrap();
    assert!(only_one(&w.app).is_err());
    drop(held);
    only_one(&w.app).unwrap();
}

/// What the network said of all of a wallet's sales, asked just before one of
/// them was locked, doesn't end that one.
#[tokio::test]
async fn an_answer_from_before_the_orn_were_locked_ends_nothing() {
    let mut w = world();
    let wallet = w.seller.wallet.address();
    let (asked, before) = (Instant::now(), Arc::new(w.app.payments().sales(&wallet).unwrap()));
    assert!(before.sales.is_empty());
    let id = w.list(1, 500 * ORN, SOL).await;
    let given = |w: &World| {
        let cell = w.app.workers().sale(id);
        let mut local = held(&cell);
        local.given = Some((asked, before.clone()));
        work_on(&w.app, id, &mut local);
    };
    given(&w);
    // Also by a server that didn't see it open.
    w.restart();
    given(&w);
    assert_eq!((w.sale_state(id), w.offers().await), ("open".into(), vec![(id, 500 * ORN, SOL)]));
    assert!(messages(&w, w.seller.id).is_empty());
    let sam = w.buyer("Sam", 2);
    sam.buys(&w, id, Some(100 * ORN)).await;
    // Once they are gone, asked for it alone, it ends.
    w.sign(&w.seller, Kind::Withdraw { seq: 0 }, wallet, 0);
    w.run();
    assert!(w.offers().await.is_empty());
}

/// Locked SOL are taken also while nobody can say what is for sale.
#[tokio::test]
async fn sol_already_locked_do_not_wait_for_what_is_for_sale() {
    let w = world();
    let (sam, ivy) = (w.buyer("Sam", 2), w.buyer("Ivy", 3));
    let id = w.list(1, 500 * ORN, SOL).await;
    let (one, two) = (sam.takes(&w, id, Some(100 * ORN)).await, ivy.takes(&w, id, Some(100 * ORN)).await);
    w.run();
    let mut swaps = [sam.pays(&w, one).await, ivy.pays(&w, two).await];
    *w.orien.sales_unreadable.lock().unwrap() = true;
    w.pass(1);
    sam.step(&w, &mut swaps[0]);
    w.run();
    assert_eq!(w.lamports(&w.payout), SOL / 5);
    // The same for those whose wallets are read together.
    ivy.step(&w, &mut swaps[1]);
    let asked = w.orien.sales_read.load(Ordering::Relaxed);
    read_wallet(&w.app, &w.seller.wallet.address(), &[id]);
    assert_eq!((w.lamports(&w.payout), w.orien.sales_read.load(Ordering::Relaxed)), (SOL * 2 / 5, asked + 1));
}

/// SOL locked so late that they can never be taken are no payment.
#[tokio::test]
async fn sol_locked_too_late_to_be_taken_count_as_never_paid() {
    let w = world();
    let sam = w.buyer("Sam", 2);
    let id = w.list(1, 500 * ORN, SOL).await;
    let part = sam.takes(&w, id, None).await;
    w.run();
    let mut swap = sam.answers(&w, part).await.unwrap();
    w.pass(3);
    w.run();
    sam.send(&w, &swap);
    // The wallet itself wouldn't lock them any more: one that was changed does.
    let epoch = std::mem::replace(&mut *w.orien.epoch.lock().unwrap(), 10);
    sam.step(&w, &mut swap);
    *w.orien.epoch.lock().unwrap() = epoch;
    assert!(w.sol.lock(&solana::address(swap.sol_lock.as_deref().unwrap()).unwrap()).unwrap().is_some(), "they are locked");
    w.run();
    w.pass(1);
    w.run();
    assert_eq!((w.part_states(id), w.lamports(&w.payout)), (vec!["back".to_string()], 0));
    assert_eq!(w.app.store().lapses_for_tests(), 1);
}

/// A sale that is ending is read often at first, and then no more often than
/// any other.
#[tokio::test]
async fn an_ending_sale_is_not_read_every_few_seconds_for_hours() {
    let w = world();
    let sam = w.buyer("Sam", 2);
    let id = w.list(1, 500 * ORN, SOL).await;
    sam.takes(&w, id, Some(100 * ORN)).await;
    w.run();
    assert_eq!(w.ask("POST", &format!("swaps/{id}/close"), Some(&w.seller), Some(json!({}))).await.0, StatusCode::OK);
    w.run();
    let rests = |w: &World| w.app.store().rests(id).unwrap().unwrap().as_secs();
    assert_eq!((w.sale_state(id), rests(&w)), ("closing".into(), 10));
    w.app.store().db.execute("UPDATE sell_sales SET updated = updated - 200", []).unwrap();
    w.run();
    assert_eq!((w.sale_state(id), rests(&w)), ("closing".into(), READ_SECONDS));
}

/// A copy of the database alone hands out nobody's ORN; and without the key,
/// or with another, everything waits and nothing is lost.
#[tokio::test]
async fn the_secrets_are_sealed_and_wait_for_their_key() {
    let mut w = world();
    let sam = w.buyer("Sam", 2);
    let id = w.list(1, 500 * ORN, SOL).await;
    let seed = w.app.store().sale(id).unwrap().unwrap().seed.unwrap();
    let copy = w.dir.join("copy.db");
    w.app.store().db.execute("VACUUM INTO ?1", [copy.to_str().unwrap()]).unwrap();
    for file in ["copy.db", "market.db", "market.db-wal"] {
        let Ok(bytes) = std::fs::read(w.dir.join(file)) else { continue };
        for hidden in secrets(1).iter().chain([&seed]) {
            assert!(!bytes.windows(32).any(|at| at == hidden), "{file} shows a secret");
        }
    }
    let part = sam.takes(&w, id, Some(100 * ORN)).await;
    let restart = |w: &mut World, key: Result<SaleKey>| w.app = app_with(&w.dir, &w.orien, &w.sol, key);
    for key in [Err(anyhow!("no such file")), Ok(SaleKey::new([15; 32]))] {
        restart(&mut w, key);
        w.run();
        assert_eq!((w.sale_state(id), w.part_states(id)), ("open".into(), vec!["new".to_string()]));
        let (status, body) = w.post(2, 100 * ORN, SOL).await;
        assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some(NOT_OPEN)));
        let (status, _) = sam.take(&w, id, Some(50 * ORN)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    w.restart();
    w.run();
    let mut swap = sam.pays(&w, part).await;
    sam.step(&w, &mut swap);
    w.run();
    sam.step(&w, &mut swap);
    assert_eq!((swap.stage, w.lamports(&w.payout)), (SolStage::Done, SOL / 5));
}

/// An older copy of the database put back knows nothing of what was signed
/// since: nothing more is signed for that sale.
#[tokio::test]
async fn a_database_put_back_from_an_older_copy_signs_nothing_twice() {
    for cancel in [false, true] {
        let mut w = world();
        let (sam, ivy) = (w.buyer("Sam", 2), w.buyer("Ivy", 3));
        let id = w.list(1, 500 * ORN, SOL).await;
        let copy = w.dir.join("copy.db");
        w.app.store().db.execute("VACUUM INTO ?1", [copy.to_str().unwrap()]).unwrap();
        sam.buys(&w, id, Some(100 * ORN)).await;
        std::fs::create_dir_all(w.dir.join("none")).unwrap();
        w.app = app_with(&w.dir.join("none"), &w.orien, &w.sol, Err(anyhow!("not used")));
        for file in ["market.db-wal", "market.db-shm"] {
            let _ = std::fs::remove_file(w.dir.join(file));
        }
        std::fs::copy(&copy, w.dir.join("market.db")).unwrap();
        w.restart();
        w.orien.sent_orders.lock().unwrap().clear();
        if cancel {
            w.ask("POST", &format!("swaps/{id}/close"), Some(&w.seller), Some(json!({}))).await;
        } else {
            ivy.takes(&w, id, Some(100 * ORN)).await;
        }
        w.run();
        assert!(w.orien.sent_orders.lock().unwrap().is_empty());
        assert!(w.offers().await.is_empty());
        assert_eq!(w.part_states(id), if cancel { vec![] } else { vec!["dropped"] });
        assert!(messages(&w, w.seller.id)[0].contains("had to stop"));
        // Its seller's own wallet takes the rest back.
        let before = w.orn(&w.seller.wallet.address());
        w.sign(&w.seller, Kind::Withdraw { seq: 0 }, w.seller.wallet.address(), 0);
        w.pass(1);
        w.run();
        assert!(w.orn(&w.seller.wallet.address()) > before + 399 * ORN);
    }
}
