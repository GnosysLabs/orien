//! The exchange end to end, on test coins only: a local solana-test-validator
//! running this repo's orien-lock and orien-book, a local Orien devnet and a
//! local Market, all started by `e2e/run.sh`, which runs this (ignored
//! otherwise). Each wallet has its own folder and steps on its own loop, as
//! the app does; buying, selling and cancelling go through the same code as
//! the app's commands (`*_with` and `step_core`), less the prompts.
use super::*;
use crate::ai::{Act, Coins, Plan};
use orien_ledger::Genesis;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

const GENERATION: u64 = 1;
/// The programs are mainnet's own, loaded at mainnet's ids on the local
/// validator (`run.sh`): the wallet picks its ids as on mainnet.
const CLUSTER: &str = "mainnet";
const LAMPORTS: u64 = 1_000_000_000;

fn var(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is set by e2e/run.sh"))
}

fn log(text: impl AsRef<str>) {
    let at = exchange::now() % 100_000;
    println!("[{at:05}] {}", text.as_ref());
}

fn units(orn: &str) -> u64 {
    money::read(orn).unwrap()
}

fn lamports(sol: &str) -> u64 {
    exchange::read_sol(sol).unwrap()
}

// ---- The Market on this computer ---------------------------------------------------------

/// Each case's own Market: its address and its log.
fn market_url(case: usize) -> String {
    format!("http://127.0.0.1:{}/api/market", var("E2E_MARKET_PORT").parse::<usize>().unwrap() + case)
}

fn market_log(case: usize) -> PathBuf {
    PathBuf::from(var("E2E_DIR")).join(format!("market-{case}.log"))
}

/// The Market, reached as the app reaches it, with this account's cookie.
#[derive(Clone)]
struct Local {
    base: String,
    cookie: Option<String>,
}

impl Local {
    fn request(&self, method: &str, path: &str) -> ureq::Request {
        let request = ureq::request(method, &format!("{}/{path}", self.base)).timeout(Duration::from_secs(60));
        match &self.cookie {
            // Each session comes from an internet address of its own, as two
            // people's do: the trades goal doesn't count one connection's trades.
            Some(cookie) => {
                let home = cookie.bytes().fold(0u32, |sum, b| sum.wrapping_mul(31).wrapping_add(b.into()));
                request
                    .set("Cookie", &format!("orien_market={cookie}"))
                    .set("X-Forwarded-For", &format!("10.{}.{}.{}", (home >> 16) & 255, (home >> 8) & 255, home & 255))
            }
            None => request,
        }
    }

    /// Signs in (making the account the first time), with the code the
    /// Market prints in its log when it has no mail key.
    fn sign_in(case: usize, email: &str, name: &str) -> Local {
        let mut local = Local { base: market_url(case), cookie: None };
        answer(local.request("POST", "email/start").send_json(json!({ "email": email }))).unwrap();
        let said = format!("sign-in code for {email}: ");
        let code = (0..40)
            .find_map(|_| {
                let log = std::fs::read_to_string(market_log(case)).unwrap_or_default();
                let code = log.lines().rev().find_map(|l| l.strip_prefix(&said).map(str::to_string));
                if code.is_none() {
                    std::thread::sleep(Duration::from_millis(250));
                }
                code
            })
            .expect("the Market printed a sign-in code");
        let response = local.request("POST", "email/finish").send_json(json!({ "email": email, "code": code, "name": name })).expect("signed in");
        let cookie = response
            .all("set-cookie")
            .into_iter()
            .find_map(|c| c.strip_prefix("orien_market=").map(|v| v.split(';').next().unwrap_or_default().to_string()))
            .expect("a session cookie");
        COOKIES.lock().unwrap().insert(email.to_string(), cookie.clone());
        local.cookie = Some(cookie);
        local
    }
}

/// Each account's session cookie, by email.
static COOKIES: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

impl Market for Local {
    fn register_book_order(&self, order_pubkey: &str, secrets: &[String]) -> Result<i64> {
        let said = answer(self.request("POST", "books").send_json(json!({ "order_pubkey": order_pubkey, "secrets": secrets })))?;
        said["order"]["id"].as_i64().ok_or_else(|| "The Market did not return the order ID.".into())
    }
    fn my_book_orders(&self) -> Result<Value> {
        answer(self.request("GET", "books/mine").call())
    }
    fn reserve_book_part(&self, id: i64, seller_sol: &str, wallet: &str, orn: u64) -> Result<Value> {
        let said = answer(self.request("POST", &format!("books/{id}/reserve")).send_json(json!({ "seller_sol": seller_sol, "wallet": wallet, "orn": orn })))?;
        Ok(said["part"].clone())
    }
    fn board_get(&self, path: &str) -> Result<Value> {
        // The local Market reads Xendris for real, where ORN costs a small
        // part of what the test trades pay: left out, so a price is judged
        // by the trades made here. ai/tests.rs covers the two together.
        if path.starts_with("nexus") {
            return Err("No other exchange's prices in the test.".into());
        }
        answer(self.request("GET", path).call())
    }
    fn board_post(&self, path: &str, body: Value) -> Result<Value> {
        answer(self.request("POST", path).send_json(body))
    }
    fn report_book_fill(&self, part: i64, lock_from: &str, lock_seq: u64) -> Result<Value> {
        let said = answer(self.request("POST", &format!("books/parts/{part}/fill")).send_json(json!({ "lock_from": lock_from, "lock_seq": lock_seq })))?;
        Ok(said["part"].clone())
    }
}

impl Board for Local {
    fn signed_in(&self) -> bool {
        self.cookie.is_some()
    }
}

// ---- Test coins --------------------------------------------------------------------------

fn local_solana() -> Solana {
    Solana::with(&[&var("E2E_SOLANA")], Some(solana::address(solana::MAINNET_LOCK_PROGRAM).unwrap()))
}

fn genesis() -> Genesis {
    serde_json::from_slice(&std::fs::read(var("E2E_GENESIS")).unwrap()).unwrap()
}

fn airdrop(sol: &Solana, to: &solana::Pubkey, amount: u64) {
    let before = sol.balance(to).unwrap_or(0);
    let there = || sol.balance(to).unwrap_or(0) >= before + amount;
    // On a busy computer the validator can be slow, or lose one: asked for
    // again only once nothing came of the last, so nobody gets it twice.
    for _ in 0..4 {
        if !there() {
            let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "requestAirdrop", "params": [solana::text(to), amount] });
            if let Err(e) = ureq::post(&var("E2E_SOLANA")).send_json(body) {
                log(format!("an airdrop was refused: {e}"));
            }
        }
        // Final, too: a buy asks for the finalized account, some seconds behind
        // the balance.
        let asked = Instant::now();
        while asked.elapsed() < Duration::from_secs(90) {
            let settled = matches!(orien_swap::sol::payable(sol, to), Ok(Some(lamports)) if lamports >= before + amount);
            if settled && there() {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    panic!("the airdrop never arrived");
}

/// Sends `amount` ORN units from `from` (opened) to `to`, and waits until final.
fn pay_orn(client: &Client, from: Wallet, fees: Fees, to: &str, amount: u64) {
    let mut signing = Signing::Here(from);
    send::send_order_at(client, &mut signing, fees, Kind::Payment, to.parse().unwrap(), amount, None).expect("an ORN payment");
}

// ---- A wallet, as one copy of the app runs it --------------------------------------------

struct Party {
    name: String,
    /// The Market account's sign-in email.
    email: String,
    /// The case it is in (its Market).
    case: usize,
    ctx: Context,
    owner: String,
    password: String,
    own: solana::Pubkey,
    fee_key: solana::Pubkey,
    /// The app's `STEPPING`: steps and cancels never at once.
    stepping: Mutex<()>,
    /// An AI trades with it: its steps hold the app's own `STEPPING` too,
    /// as cancelling does.
    ai: AtomicBool,
    /// Its loop steps while this is set (the app is open).
    online: AtomicBool,
    /// What its last step showed.
    views: Mutex<Vec<View>>,
    steps: std::sync::atomic::AtomicU64,
}

impl Party {
    fn new(case: usize, name: &str, alice: &Mutex<Wallet>) -> Party {
        let root = PathBuf::from(var("E2E_DIR")).join("wallets").join(name);
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let tag = exchange::now() % 1_000_000;
        let email = format!("{name}-{tag}@e2e.test");
        let market = Local::sign_in(case, &email, &format!("{}{tag}", name.replace('-', "_")));
        Party::with_new_wallet(case, name, &root, &root.join("wallet.orien"), email, market, alice, true)
    }

    /// A new wallet in `root`, signed in to the Market as `market`, given
    /// test coins and verified on the account.
    fn with_new_wallet(case: usize, name: &str, root: &Path, file: &Path, email: String, market: Local, alice: &Mutex<Wallet>, link: bool) -> Party {
        let password = format!("pw-{name}-{}", std::process::id());
        let mut wallet = Wallet::create(file).unwrap();
        wallet.set_password(Some(&password)).unwrap();
        let party = Party::assemble(case, name, root, file, &password, email, market);
        // Test coins: 40 SOL, 5,000 ORN.
        airdrop(&party.ctx.sol, &party.own, 40 * LAMPORTS);
        let client = party.ctx.profile.client();
        client.follow();
        let alice = alice.lock().unwrap();
        let fees = party.ctx.profile.genesis.fee;
        pay_orn(&client, Wallet::open(alice.path(), None).unwrap(), fees, &party.owner, units("5000"));
        drop(alice);
        party.verify(link);
        log(format!("{name}: {} (Solana {})", party.owner, solana::text(&party.own)));
        party
    }

    fn assemble(case: usize, name: &str, root: &Path, file: &Path, password: &str, email: String, market: Local) -> Party {
        let wallet = Wallet::open(file, Some(password)).unwrap();
        crate::wallets::cache_address(root, &wallet).unwrap();
        let profile = Profile::for_tests(root, file, genesis()).unwrap();
        Party {
            name: name.into(),
            email,
            case,
            owner: wallet.address().to_string(),
            own: Keypair::from_secret(&wallet.solana_devnet_secret()).pubkey(),
            fee_key: Keypair::from_secret(&wallet.solana_secret()).pubkey(),
            ctx: Context { profile, market: Box::new(market), sol: local_solana(), cluster: CLUSTER },
            password: password.into(),
            stepping: Mutex::new(()),
            ai: AtomicBool::new(false),
            online: AtomicBool::new(true),
            views: Mutex::new(Vec::new()),
            steps: Default::default(),
        }
    }

    /// The same wallet on a second computer: its file copied to a data
    /// folder of its own (no approvals, its own device id), signed in to
    /// the same account there.
    fn second_device(&self, name: &str) -> Party {
        let root = PathBuf::from(var("E2E_DIR")).join("wallets").join(name);
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("wallet.orien");
        std::fs::copy(&self.ctx.profile.file, &file).unwrap();
        let market = Local::sign_in(self.case, &self.email, "unused");
        Party::assemble(self.case, name, &root, &file, &self.password, self.email.clone(), market)
    }

    /// Another wallet of the same person, in the same data folder and the
    /// same Market session (the app's wallet switcher).
    fn other_wallet(&self, name: &str, alice: &Mutex<Wallet>) -> Party {
        let root = self.ctx.profile.root.clone();
        let local = Local { base: market_url(self.case), cookie: Some(self.local_cookie()) };
        Party::with_new_wallet(self.case, name, &root, &root.join(format!("{name}.orien")), self.email.clone(), local, alice, false)
    }

    fn local_cookie(&self) -> String {
        // The session cookie, read back the way the Market reads it.
        COOKIES.lock().unwrap().get(&self.email).cloned().expect("signed in")
    }

    fn open(&self) -> Wallet {
        Wallet::open(&self.ctx.profile.file, Some(&self.password)).unwrap()
    }

    fn market(&self) -> &dyn Board {
        &*self.ctx.market
    }

    /// Proves the wallet on the Market by paying its small amount, as on
    /// the profile page; sellers need it.
    fn verify(&self, link: bool) {
        if link {
            self.market().board_post("me/wallet", json!({ "address": self.owner, "app": true })).unwrap();
        }
        let proof = self.market().board_post("me/wallet/verify", json!({ "address": self.owner })).unwrap();
        let (amount, to) = (proof["proof"]["amount"].as_u64().unwrap(), proof["proof"]["to"].as_str().unwrap().to_string());
        let client = self.ctx.profile.client();
        client.follow();
        pay_orn(&client, self.open(), self.ctx.profile.genesis.fee, &to, amount);
        for _ in 0..60 {
            let me = self.market().board_get("me/wallet").unwrap();
            let proven = me["wallets"].as_array().into_iter().flatten().any(|w| w["address"].as_str() == Some(&self.owner) && w["verified"].as_bool() == Some(true));
            if (link && me["verified"].as_bool() == Some(true)) || proven {
                return;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        panic!("{}: the Market never saw the proof payment", self.name);
    }

    fn step(&self) -> Result<Stepped> {
        let _held = self.stepping.lock().unwrap_or_else(|e| e.into_inner());
        let _app = self.ai.load(Ordering::Relaxed).then(|| STEPPING.lock().unwrap_or_else(|e| e.into_inner()));
        let stepped = step_core(&self.ctx, GENERATION, &self.owner)?;
        *self.views.lock().unwrap() = stepped.orders.clone();
        self.steps.fetch_add(1, Ordering::Relaxed);
        Ok(stepped)
    }

    /// An order or take as the app shows it. A take's id (`offer-N`) is
    /// shown under its swap's id once the swap starts: found by its offer.
    fn view(&self, id: &str) -> Option<View> {
        let views = self.views.lock().unwrap();
        let offer = offers::offer_of(id);
        let swap = views.iter().find(|v| v.id != id && offer.is_some() && v.offer == offer && v.kind == "offer");
        swap.or_else(|| views.iter().find(|v| v.id == id)).cloned()
    }

    /// Its sell orders and sales as the app shows them: the row's name, where
    /// it stands, and how much for what.
    fn sells(&self) -> Vec<(String, &'static str, String, String)> {
        self.views.lock().unwrap().iter().filter(|v| v.role == "sell").map(|v| (v.id.clone(), v.stage, v.orn.clone(), v.sol.clone())).collect()
    }

    fn sol_total(&self) -> u64 {
        self.ctx.sol.balance(&self.own).unwrap() + self.ctx.sol.balance(&self.fee_key).unwrap()
    }

    /// ORN it can spend.
    fn free(&self) -> u64 {
        let client = self.ctx.profile.client();
        client.follow();
        client.account(&self.ctx.profile.address, 0).spendable.unwrap_or(0).max(0) as u64
    }

    /// ORN its sell orders hold on the network, the parts being bought too.
    fn locked(&self) -> u64 {
        let client = self.ctx.profile.client();
        client.follow();
        (0..20)
            .find_map(|_| {
                let sales = client.sales(&self.ctx.profile.address).ok();
                if sales.is_none() {
                    std::thread::sleep(Duration::from_millis(500));
                }
                sales
            })
            .expect("the network says what is locked")
            .locked()
    }

    /// All its ORN, listed or not: only trades and fees change it.
    fn orn(&self) -> u64 {
        self.free() + self.locked()
    }

    /// Waits until the sell orders that were cancelled gave their ORN back.
    fn wait_locked(&self, locked: u64, limit: Duration) -> Option<Duration> {
        let started = Instant::now();
        while started.elapsed() < limit {
            if self.locked() == locked {
                return Some(started.elapsed());
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        None
    }

    fn post(&self, orn: &str, sol: &str) -> Result<i64> {
        let _writer = payments::lock_profile(&self.ctx.profile.root)?;
        let wallet = self.open();
        post_offer_with(&self.ctx, &self.owner, GENERATION, wallet, Some(&self.password), units(orn), lamports(sol))
    }

    /// A sell order as wallets placed them before ORN were locked: one still
    /// open, or being bought, when this app came.
    fn post_old(&self, orn: &str, sol: &str) -> Result<i64> {
        let payout = solana::text(&self.own);
        offers::post_unlocked(&self.ctx.env(), &self.owner, &self.ctx.profile.file, units(orn), lamports(sol), &payout, Some(&self.password))
    }

    fn plan(&self, by: &str, amount: &str) -> Result<Planned> {
        plan_buy_with(&self.ctx, &self.owner, by, amount, None, None, offers::take_extras(&self.ctx.sol).ok())
    }

    /// Takes `orn` of an offer at the price it has now.
    fn take(&self, offer: i64, orn: &str, batch: &str) -> Result<TakeStarted> {
        let asks = read_offers(&*self.ctx.market)?;
        let sol = asks.iter().find(|(v, _)| v.id == offer).map_or(0, |(_, ask)| offers::cost_of(ask, units(orn)));
        self.take_at(offer, orn, sol, batch)
    }

    /// Takes `orn` of an offer for the `sol` lamports the person was shown.
    fn take_at(&self, offer: i64, orn: &str, sol: u64, batch: &str) -> Result<TakeStarted> {
        let _writer = payments::lock_profile(&self.ctx.profile.root)?;
        let wallet = self.open();
        take_offer_with(&self.ctx, &self.owner, GENERATION, &wallet, Some(&self.password), offer, offers::Agreed::shown(units(orn), sol), Some(batch))
    }

    /// A market buy as the ticket makes it: planned, then each part taken
    /// in one batch, on past a part that fails.
    fn market_buy(&self, by: &str, amount: &str) -> (Planned, Vec<String>, Vec<String>) {
        let planned = self.plan(by, amount).expect("a plan");
        let batch = format!("batch-{}", exchange::now());
        let (mut taken, mut failed) = (Vec::new(), Vec::new());
        for part in &planned.parts {
            match self.take_at(part.offer, &part.orn, lamports(&part.sol), &batch) {
                Ok(started) => taken.push(started.id),
                Err(e) => failed.push(format!("offer {}: {e}", part.offer)),
            }
        }
        (planned, taken, failed)
    }

    fn cancel(&self, id: &str) -> Result<()> {
        let _held = self.stepping.lock().unwrap_or_else(|e| e.into_inner());
        let offer = offers::offer_of(id).ok_or("not an offer")?;
        offers::cancel_offer(&self.ctx.env(), &self.owner, &self.ctx.profile.file, offer)?;
        exchange::news::withdrawn_here(&self.ctx.profile.root, &self.owner, offers::row_of(&self.ctx.profile.root, &self.owner, offer));
        Ok(())
    }

    /// Takes down every open sell offer of this wallet's (between cases).
    fn take_down_all(&self) {
        let Ok(mine) = self.market().board_get("swaps/mine") else { return };
        for item in mine["swaps"].as_array().into_iter().flatten() {
            let offer = &item["offer"];
            if item["selling"].as_bool() == Some(true) && offer["state"].as_str() == Some("open") && offer["side"].as_str() == Some("sell")
                && let Some(id) = offer["id"].as_i64()
            {
                let _ = self.cancel(&offers::offer_id(id));
            }
        }
    }

    fn buy_order(&self, orn: &str, sol: &str) -> Result<String> {
        self.press_buy(orn, sol, None)
    }

    /// Place Buy Order, as the press `request` names it.
    fn press_buy(&self, orn: &str, sol: &str, request: Option<&str>) -> Result<String> {
        let filler = read_book(self.market(), &self.owner)?.filler.ok_or("no filler")?;
        let wallet = self.open();
        let made = buy_with(&self.ctx, &self.owner, GENERATION, &wallet, Some(&self.password), units(orn), lamports(sol), &filler, request)?;
        Ok(made["id"].as_str().unwrap_or_default().to_string())
    }

    fn sell_into(&self, server_id: i64, orn: &str, batch: &str) -> Result<String> {
        let offer = book_offer(&self.ctx, server_id)?;
        let _writer = payments::lock_profile(&self.ctx.profile.root)?;
        let wallet = self.open();
        let sold = sell_with(&self.ctx, &self.owner, GENERATION, wallet, Some(&self.password), &offer, server_id, units(orn), Some(batch))?;
        Ok(sold["id"].as_str().unwrap_or_default().to_string())
    }
}

impl Party {
    /// This wallet as an AI app trades with it, told to `going`.
    fn trader<'a>(&'a self, going: &'a dyn ai::Going) -> ai::Trader<'a> {
        self.ai.store(true, Ordering::Relaxed);
        let profile = Profile::for_tests(&self.ctx.profile.root, &self.ctx.profile.file, genesis()).unwrap();
        let market = Local { base: market_url(self.case), cookie: Some(self.local_cookie()) };
        let ctx = Context { profile, market: Box::new(market), sol: local_solana(), cluster: CLUSTER };
        ai::Trader { ctx, owner: &self.owner, password: Some(Zeroizing::new(self.password.clone())), going, ahead: Default::default() }
    }
}

/// Every wallet's loop: a step every few seconds while it is online.
fn start_loops(parties: &[Arc<Party>], stop: &Arc<AtomicBool>) -> Vec<std::thread::JoinHandle<()>> {
    parties
        .iter()
        .map(|p| {
            let (p, stop) = (p.clone(), stop.clone());
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    if p.online.load(Ordering::Relaxed)
                        && let Err(e) = p.step()
                    {
                        log(format!("{}: step: {e}", p.name));
                    }
                    for _ in 0..8 {
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(500));
                    }
                }
            })
        })
        .collect()
}

/// Waits until `party` shows every one of `ids` finished (done or
/// cancelled), or `limit` passes; their last views.
fn wait_finished(party: &Party, ids: &[String], limit: Duration) -> BTreeMap<String, Option<View>> {
    let started = Instant::now();
    let mut last_said = String::new();
    loop {
        let seen: BTreeMap<String, Option<View>> = ids.iter().map(|id| (id.clone(), party.view(id))).collect();
        let finished = seen.values().all(|v| v.as_ref().is_some_and(|v| matches!(v.stage, "done" | "cancelled")));
        let said = seen
            .iter()
            .map(|(id, v)| format!("{id}={}", v.as_ref().map_or("?".to_string(), |v| format!("{}{}", v.stage, v.problem.as_ref().map(|p| format!("({p})")).unwrap_or_default()))))
            .collect::<Vec<_>>()
            .join(" ");
        if said != last_said {
            log(format!("{}: {said}", party.name));
            last_said = said;
        }
        if finished || started.elapsed() > limit {
            return seen;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

fn stages(seen: &BTreeMap<String, Option<View>>) -> String {
    seen.values().map(|v| v.as_ref().map_or("missing", |v| v.stage)).collect::<Vec<_>>().join(",")
}

fn all_done(seen: &BTreeMap<String, Option<View>>) -> bool {
    !seen.is_empty() && seen.values().all(|v| v.as_ref().is_some_and(|v| v.stage == "done"))
}

// ---- Balances ------------------------------------------------------------------------------

struct Snapshot(Vec<(u64, u64)>);

fn snapshot(parties: &[Arc<Party>]) -> Snapshot {
    Snapshot(parties.iter().map(|p| (p.sol_total(), p.orn())).collect())
}

/// Checks each wallet's change against what should have moved: ORN exactly
/// (less the network's fees on what it sent, at most `ORN_FEE` of it plus
/// a small fixed fee), SOL within `sol_slack` lamports (Solana's fees, a
/// lock's rent that comes back, the seller's fee key's top-up).
fn check_balances(parties: &[Arc<Party>], before: &Snapshot, expect: &[(i128, i128)], sol_slack: &[i128]) -> (bool, String) {
    let after = snapshot(parties);
    let mut ok = true;
    let mut said = Vec::new();
    for (i, p) in parties.iter().enumerate() {
        let (sol0, orn0) = before.0[i];
        let (sol1, orn1) = after.0[i];
        let (dsol, dorn) = (sol1 as i128 - sol0 as i128, orn1 as i128 - orn0 as i128);
        let (want_sol, want_orn) = expect[i];
        // ORN: a sender pays the network's fee on top (0.1%, at least a little).
        let orn_fee_room = want_orn.abs() / 500 + units("0.01") as i128;
        let orn_ok = if want_orn >= 0 { dorn <= want_orn && dorn >= want_orn - orn_fee_room } else { dorn <= want_orn && dorn >= want_orn - orn_fee_room };
        let sol_ok = (dsol - want_sol).abs() <= sol_slack[i];
        ok &= orn_ok && sol_ok;
        said.push(format!(
            "{}: SOL {:+.6} (want {:+.6}, off {:+.6}{}), ORN {} (want {}{})",
            p.name,
            dsol as f64 / LAMPORTS as f64,
            want_sol as f64 / LAMPORTS as f64,
            (dsol - want_sol) as f64 / LAMPORTS as f64,
            if sol_ok { "" } else { " TOO FAR" },
            money::show(dorn),
            money::show(want_orn),
            if orn_ok { "" } else { " WRONG" }
        ));
    }
    (ok, said.join("; "))
}

/// The SOL a plan part costs, in lamports.
fn part_cost(planned: &Planned) -> Vec<(i64, u64, u64)> {
    planned.parts.iter().map(|p| (p.offer, units(&p.orn), lamports(&p.sol))).collect()
}

// ---- The run ---------------------------------------------------------------------------------

struct Outcome {
    case: &'static str,
    pass: bool,
    detail: String,
}

struct World {
    alice: Mutex<Wallet>,
    sellers: Vec<Arc<Party>>,
    buyer: Arc<Party>,
    results: Vec<Outcome>,
}

impl World {
    /// Case `n`'s own people: a bank wallet funded once from alice (so
    /// alice's payments, one at a time, are few), then 5 sellers and a
    /// buyer made side by side, each paid from the bank.
    fn new(n: usize, alice: &Mutex<Wallet>) -> World {
        let root = PathBuf::from(var("E2E_DIR")).join("wallets").join(format!("c{n}-bank"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("bank.orien");
        drop(Wallet::create(&file).unwrap());
        let bank = Wallet::open(&file, None).unwrap();
        let client = Profile::for_tests(&root, &file, genesis()).unwrap().client();
        client.follow();
        {
            let alice = alice.lock().unwrap();
            pay_orn(&client, Wallet::open(alice.path(), None).unwrap(), genesis().fee, &bank.address().to_string(), units("36000"));
        }
        let bank = Mutex::new(bank);
        let names: Vec<String> = (1..=5).map(|i| format!("c{n}-seller{i}")).chain([format!("c{n}-buyer")]).collect();
        let mut parties: Vec<Arc<Party>> = std::thread::scope(|scope| {
            let made: Vec<_> = names.iter().map(|name| scope.spawn(|| Arc::new(Party::new(n, name, &bank)))).collect();
            made.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let buyer = parties.pop().unwrap();
        World { alice: bank, sellers: parties, buyer, results: Vec::new() }
    }

    fn all(&self) -> Vec<Arc<Party>> {
        self.sellers.iter().chain(std::iter::once(&self.buyer)).cloned().collect()
    }

    fn record(&mut self, case: &'static str, pass: bool, detail: String) {
        log(format!("== {case}: {} {detail}", if pass { "PASS" } else { "FAIL" }));
        self.results.push(Outcome { case, pass, detail });
    }

    /// Between cases: every open offer taken down, and the loops given a
    /// moment so no case sees another's offers.
    fn tidy(&self) {
        for s in &self.sellers {
            s.online.store(true, Ordering::Relaxed);
            s.take_down_all();
        }
        // A case that failed early may leave swaps going: they finish
        // first, so the next case starts from a quiet board (the Market
        // lets a buyer have 5 swaps under way at most).
        let started = Instant::now();
        while started.elapsed() < SWAP_LIMIT {
            let busy = self.all().iter().any(|p| p.views.lock().unwrap().iter().any(|v| !v.finished && !matches!(v.stage, "open" | "done" | "cancelled")));
            if !busy {
                break;
            }
            std::thread::sleep(Duration::from_secs(5));
        }
        std::thread::sleep(Duration::from_secs(6));
    }

    /// Waits until every seller in `who` has stepped since now (its offers
    /// are marked ready and its wallet online).
    fn settle(&self, who: &[&Arc<Party>]) {
        let at: Vec<u64> = who.iter().map(|p| p.steps.load(Ordering::Relaxed)).collect();
        for _ in 0..60 {
            if who.iter().zip(&at).all(|(p, a)| p.steps.load(Ordering::Relaxed) >= a + 2) {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}

const SWAP_LIMIT: Duration = Duration::from_secs(600);
/// How long what a sale's fees didn't take may stay locked: the Market gives
/// it back once its last part is all done, minutes after the buyer has it.
const LEFT_OVER: Duration = Duration::from_secs(900);

/// Sell offers posted for a case: board id -> the seller's index.
type Posted = BTreeMap<i64, usize>;

fn post_all(w: &World, offers: &[(usize, &str, &str)]) -> std::result::Result<Posted, String> {
    post_each(w, offers, Party::post)
}

/// The same with orders that locked nothing when they were placed.
fn post_all_old(w: &World, offers: &[(usize, &str, &str)]) -> std::result::Result<Posted, String> {
    post_each(w, offers, Party::post_old)
}

fn post_each(w: &World, offers: &[(usize, &str, &str)], post: fn(&Party, &str, &str) -> Result<i64>) -> std::result::Result<Posted, String> {
    let mut posted = Posted::new();
    for (seller, orn, sol) in offers {
        let s = &w.sellers[*seller];
        let id = post(s, orn, sol).map_err(|e| format!("{} could not post {orn} ORN for {sol} SOL: {e}", s.name))?;
        posted.insert(id, *seller);
    }
    w.settle(&w.sellers.iter().collect::<Vec<_>>());
    Ok(posted)
}

/// What each wallet should gain from `parts` that finished: (SOL, ORN) per
/// seller, then the buyer's. Slack: Solana's fees, per part, for each side.
fn expected(w: &World, posted: &Posted, parts: &[(i64, u64, u64)]) -> (Vec<(i128, i128)>, Vec<i128>) {
    let mut expect = vec![(0i128, 0i128); w.sellers.len() + 1];
    let mut count = vec![0i128; w.sellers.len() + 1];
    let buyer = w.sellers.len();
    for (offer, orn, cost) in parts {
        let seller = posted[offer];
        expect[seller].0 += *cost as i128;
        expect[seller].1 -= *orn as i128;
        expect[buyer].0 -= *cost as i128;
        expect[buyer].1 += *orn as i128;
        count[seller] += 1;
        count[buyer] += 1;
    }
    // A seller pays a few Solana fees per sale from its fee key, a buyer the
    // lock's and the payment's (the lock's rent comes back).
    let slack = count.iter().map(|n| 1_000_000 + n * SLACK_PER_PART).collect();
    (expect, slack)
}

const SLACK_PER_PART: i128 = 3_000_000;

/// A market buy into `offers`, all of which should finish alone.
fn buy_case(w: &mut World, name: &'static str, offers: &[(usize, &str, &str)], by: &str, amount: &str, parts_wanted: usize, why: Option<&str>) {
    let posted = post_all(w, offers);
    buy_posted(w, name, posted, by, amount, parts_wanted, why);
}

fn buy_posted(w: &mut World, name: &'static str, posted: std::result::Result<Posted, String>, by: &str, amount: &str, parts_wanted: usize, why: Option<&str>) {
    let posted = match posted {
        Ok(p) => p,
        Err(e) => return w.record(name, false, e),
    };
    let everyone = w.all();
    let before = snapshot(&everyone);
    let (planned, taken, failed) = w.buyer.market_buy(by, amount);
    let parts = part_cost(&planned);
    let sellers: std::collections::BTreeSet<usize> = parts.iter().filter_map(|p| posted.get(&p.0)).copied().collect();
    log(format!("planned {} parts from {} sellers, why {:?}, {} ORN for {} SOL; failed {failed:?}", parts.len(), sellers.len(), planned.why, planned.orn, planned.sol));
    if parts.len() != parts_wanted || planned.why != why || !failed.is_empty() || parts.iter().any(|p| !posted.contains_key(&p.0)) {
        return w.record(name, false, format!("planned {} parts (wanted {parts_wanted}), why {:?} (wanted {why:?}); failed {failed:?}", parts.len(), planned.why));
    }
    let seen = wait_finished(&w.buyer, &taken, SWAP_LIMIT);
    // The sellers' side settles a step later.
    std::thread::sleep(Duration::from_secs(12));
    let (expect, slack) = expected(w, &posted, &parts);
    let (ok, said) = check_balances(&everyone, &before, &expect, &slack);
    w.record(name, all_done(&seen) && ok, format!("{} parts from {} sellers, why {:?}; stages {}; {said}", parts.len(), sellers.len(), planned.why, stages(&seen)));
}

/// 1: a market buy into five sell offers from five sellers.
fn case_1(w: &mut World) {
    let offers: Vec<(usize, &str, String)> = (0..5).map(|i| (i, "10", format!("0.{}", 200 + i))).collect();
    let offers: Vec<(usize, &str, &str)> = offers.iter().map(|(i, o, s)| (*i, *o, s.as_str())).collect();
    buy_case(w, "1 market buy into 5 offers from 5 sellers", &offers, "orn", "50", 5, None);
}

/// 2: a market buy into five sell offers, all from one seller.
fn case_2(w: &mut World) {
    let offers = [(0, "4", "0.080"), (0, "4", "0.0801"), (0, "4", "0.0802"), (0, "4", "0.0803"), (0, "4", "0.0804")];
    buy_case(w, "2 market buy into 5 offers from 1 seller", &offers, "orn", "20", 5, None);
}

/// 3: 12 ORN taken whole and part of a 472.85 ORN offer, the rest being
/// under what that offer sells at least: the plan says "small".
fn case_3(w: &mut World) {
    let offers = [(1, "12", "0.010522"), (1, "472.85", "0.94")];
    buy_case(w, "3 12 ORN whole + part of 472.85 ORN, why small", &offers, "sol", "0.945522", 2, Some("small"));
}

/// 4: one take cancelled at once while the others go on, of sell orders placed
/// before their ORN were locked (the Market locks a part of one of today's at
/// once, and then the take goes on).
fn case_4(w: &mut World) {
    let name = "4 cancel one take, others go on";
    let posted = match post_all_old(w, &[(2, "6", "0.12"), (3, "6", "0.1201"), (4, "6", "0.1202")]) {
        Ok(p) => p,
        Err(e) => return w.record(name, false, e),
    };
    let everyone = w.all();
    let before = snapshot(&everyone);
    // The cheapest offer's seller doesn't step until the cancel (its wallet
    // locks the ORN within seconds otherwise): the take is at its first step.
    let slow = 2;
    w.sellers[slow].online.store(false, Ordering::Relaxed);
    let (planned, taken, failed) = w.buyer.market_buy("orn", "18");
    let parts = part_cost(&planned);
    if parts.len() != 3 || !failed.is_empty() {
        w.sellers[slow].online.store(true, Ordering::Relaxed);
        return w.record(name, false, format!("planned {} parts; failed {failed:?}", parts.len()));
    }
    // That take, cancelled before anything is paid, while the others go on.
    let at = parts.iter().position(|p| posted[&p.0] == slow).unwrap();
    let cancelled = taken[at].clone();
    let refused = w.buyer.cancel(&cancelled).err();
    w.sellers[slow].online.store(true, Ordering::Relaxed);
    if let Some(e) = refused {
        return w.record(name, false, format!("cancel refused: {e}"));
    }
    let at_once = w.buyer.step().ok().and_then(|s| s.orders.into_iter().find(|v| v.id == cancelled)).map(|v| v.stage);
    let rest: Vec<String> = taken.iter().filter(|t| **t != cancelled).cloned().collect();
    let seen = wait_finished(&w.buyer, &rest, SWAP_LIMIT);
    let gone = wait_finished(&w.buyer, std::slice::from_ref(&cancelled), Duration::from_secs(120));
    std::thread::sleep(Duration::from_secs(12));
    let done: Vec<(i64, u64, u64)> = parts.iter().filter(|p| posted[&p.0] != slow).copied().collect();
    let (expect, slack) = expected(w, &posted, &done);
    let (ok, said) = check_balances(&everyone, &before, &expect, &slack);
    w.record(
        name,
        at_once == Some("cancelled") && stages(&gone) == "cancelled" && all_done(&seen) && ok,
        format!("cancelled take shows {at_once:?} at once, then {}; others {}; {said}", stages(&gone), stages(&seen)),
    );
}

/// 5: a seller's app closed (its loop stopped) just as its old offer, with
/// nothing locked, is taken: that take ends cleanly, the rest finish.
fn case_5(w: &mut World) {
    let name = "5 one seller offline";
    let posted = match post_all_old(w, &[(0, "6", "0.13"), (1, "6", "0.1301"), (2, "6", "0.1302")]) {
        Ok(p) => p,
        Err(e) => return w.record(name, false, e),
    };
    let offline = 1;
    w.sellers[offline].online.store(false, Ordering::Relaxed);
    let everyone = w.all();
    let before = snapshot(&everyone);
    let (planned, taken, failed) = w.buyer.market_buy("orn", "18");
    let parts = part_cost(&planned);
    if parts.len() != 3 || !failed.is_empty() {
        w.sellers[offline].online.store(true, Ordering::Relaxed);
        return w.record(name, false, format!("planned {} parts; failed {failed:?}", parts.len()));
    }
    let stalled_at = parts.iter().position(|p| posted[&p.0] == offline).unwrap();
    let stalled = taken[stalled_at].clone();
    let rest: Vec<String> = taken.iter().filter(|t| **t != stalled).cloned().collect();
    let seen = wait_finished(&w.buyer, &rest, SWAP_LIMIT);
    // Left alone a while: does the take lapse by itself?
    let lapsed = wait_finished(&w.buyer, std::slice::from_ref(&stalled), Duration::from_secs(420));
    let by_itself = stages(&lapsed) == "cancelled";
    if !by_itself {
        log("the stalled take did not lapse in 7 minutes: the buyer cancels it");
        if let Err(e) = w.buyer.cancel(&stalled) {
            log(format!("cancel refused: {e}"));
        }
    }
    let ended = wait_finished(&w.buyer, std::slice::from_ref(&stalled), Duration::from_secs(120));
    w.sellers[offline].online.store(true, Ordering::Relaxed);
    std::thread::sleep(Duration::from_secs(12));
    let done: Vec<(i64, u64, u64)> = parts.iter().filter(|p| posted[&p.0] != offline).copied().collect();
    let (expect, slack) = expected(w, &posted, &done);
    let (ok, said) = check_balances(&everyone, &before, &expect, &slack);
    w.record(
        name,
        stages(&ended) == "cancelled" && all_done(&seen) && ok,
        format!("offline seller's take: {} ({}); others {}; {said}", stages(&ended), if by_itself { "lapsed by itself" } else { "cancelled by the buyer" }, stages(&seen)),
    );
}

/// The book's buy orders as the Market lists them: (id, ORN left, buyer).
fn bids(w: &World) -> Vec<(i64, u64, String)> {
    let list = w.buyer.market().board_get("swaps?coins=sol&sides=buy").unwrap_or_default();
    list["offers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|o| o["book"].as_bool() == Some(true))
        .filter_map(|o| Some((o["id"].as_i64()?, orn_units(&o["orn"]), o["buyer_orien"].as_str().unwrap_or_default().to_string())))
        .collect()
}

/// Waits until the buyer's orders `ids` are open on the book.
fn wait_open(w: &World, ids: &[String]) -> bool {
    for _ in 0..90 {
        let open = ids.iter().all(|id| w.buyer.view(id).is_some_and(|v| v.stage == "open"));
        if open {
            return true;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    false
}

/// 6: buy orders that fill in parts: a sell into five bids at once, and
/// one order filled by three sellers.
fn case_6(w: &mut World) {
    let name_a = "6a sell into 5 buy orders at once";
    let name_b = "6b one buy order filled by 3 sellers";
    let everyone = w.all();
    let before = snapshot(&everyone);
    let mut orders = Vec::new();
    for i in 0..5 {
        match w.buyer.buy_order("4", &format!("0.{}", 100 + i)) {
            Ok(id) => orders.push(id),
            Err(e) => return w.record(name_a, false, format!("buy order {i} refused: {e}")),
        }
    }
    if !wait_open(w, &orders) {
        let stages: Vec<_> = orders.iter().map(|id| w.buyer.view(id).map(|v| (v.stage, v.problem))).collect();
        return w.record(name_a, false, format!("the buy orders never opened: {stages:?}"));
    }
    let open = bids(w);
    let mine: Vec<(i64, u64)> = open.iter().filter(|b| b.2 == w.buyer.owner).map(|b| (b.0, b.1)).collect();
    let seller = &w.sellers[3];
    let batch = format!("sell-{}", exchange::now());
    let mut sales = Vec::new();
    let mut failed = Vec::new();
    let mut paid = 0u64;
    for (id, left) in mine.iter().take(5) {
        match seller.sell_into(*id, &money::show(*left as i128), &batch) {
            Ok(sale) => sales.push(sale),
            Err(e) => failed.push(format!("{id}: {e}")),
        }
        paid += 0;
    }
    let _ = paid;
    let sold = wait_finished(seller, &sales, SWAP_LIMIT);
    let bought = wait_finished(&w.buyer, &orders, Duration::from_secs(300));
    std::thread::sleep(Duration::from_secs(12));
    let sol_sum: u64 = (0..5).map(|i| lamports(&format!("0.{}", 100 + i))).sum();
    let mut expect = vec![(0i128, 0i128); 6];
    expect[3] = (sol_sum as i128, -(units("20") as i128));
    expect[5] = (-(sol_sum as i128), units("20") as i128);
    // Each buy order's account rent comes back; each part pays the filler's fee.
    let slack = vec![1_000_000, 1_000_000, 1_000_000, 1_000_000 + 5 * SLACK_PER_PART, 1_000_000, 1_000_000 + 5 * SLACK_PER_PART];
    let (ok, said) = check_balances(&everyone, &before, &expect, &slack);
    w.record(
        name_a,
        mine.len() == 5 && failed.is_empty() && all_done(&sold) && all_done(&bought) && ok,
        format!("{} bids, {} sales ({failed:?}); sales {}; orders {}; {said}", mine.len(), sales.len(), stages(&sold), stages(&bought)),
    );

    let before = snapshot(&everyone);
    let order = match w.buyer.buy_order("12", "0.24") {
        Ok(id) => id,
        Err(e) => return w.record(name_b, false, format!("buy order refused: {e}")),
    };
    if !wait_open(w, std::slice::from_ref(&order)) {
        return w.record(name_b, false, "the buy order never opened".into());
    }
    let Some((server_id, _, _)) = bids(w).into_iter().find(|b| b.2 == w.buyer.owner) else {
        return w.record(name_b, false, "the buy order is not on the book".into());
    };
    let mut sales = Vec::new();
    let mut failed = Vec::new();
    for s in 0..3 {
        match w.sellers[s].sell_into(server_id, "4", &format!("b-{s}")) {
            Ok(sale) => sales.push((s, sale)),
            Err(e) => failed.push(format!("{}: {e}", w.sellers[s].name)),
        }
    }
    let sold: Vec<_> = sales.iter().map(|(s, sale)| wait_finished(&w.sellers[*s], std::slice::from_ref(sale), SWAP_LIMIT)).collect();
    let bought = wait_finished(&w.buyer, std::slice::from_ref(&order), Duration::from_secs(300));
    std::thread::sleep(Duration::from_secs(12));
    let mut expect = vec![(0i128, 0i128); 6];
    for (s, _) in &sales {
        expect[*s] = (lamports("0.08") as i128, -(units("4") as i128));
    }
    expect[5] = (-(lamports("0.24") as i128), units("12") as i128);
    let slack = vec![1_000_000 + SLACK_PER_PART, 1_000_000 + SLACK_PER_PART, 1_000_000 + SLACK_PER_PART, 1_000_000, 1_000_000, 1_000_000 + 3 * SLACK_PER_PART];
    let (ok, said) = check_balances(&everyone, &before, &expect, &slack);
    w.record(
        name_b,
        failed.is_empty() && sold.iter().all(all_done) && all_done(&bought) && ok,
        format!("{} sellers ({failed:?}); sales {}; order {}; {said}", sales.len(), sold.iter().map(stages).collect::<Vec<_>>().join(","), stages(&bought)),
    );
}

/// 7: two market buys one right after the other.
fn case_7(w: &mut World) {
    let name = "7 two market buys in a row";
    let posted = match post_all(w, &[(0, "10", "0.21"), (1, "10", "0.2101"), (2, "10", "0.2102")]) {
        Ok(p) => p,
        Err(e) => return w.record(name, false, e),
    };
    let everyone = w.all();
    let before = snapshot(&everyone);
    let (first, taken_a, failed_a) = w.buyer.market_buy("orn", "10");
    let (second, taken_b, failed_b) = w.buyer.market_buy("orn", "10");
    let mut parts = part_cost(&first);
    parts.extend(part_cost(&second));
    let offers: std::collections::BTreeSet<i64> = parts.iter().map(|p| p.0).collect();
    let taken: Vec<String> = taken_a.into_iter().chain(taken_b).collect();
    let seen = wait_finished(&w.buyer, &taken, SWAP_LIMIT);
    std::thread::sleep(Duration::from_secs(12));
    let (expect, slack) = expected(w, &posted, &parts);
    let (ok, said) = check_balances(&everyone, &before, &expect, &slack);
    w.record(
        name,
        parts.len() == 2 && offers.len() == 2 && failed_a.is_empty() && failed_b.is_empty() && all_done(&seen) && ok,
        format!("{} parts into {} offers ({failed_a:?} {failed_b:?}); stages {}; {said}", parts.len(), offers.len(), stages(&seen)),
    );
}

/// 8: old offers (posted, then their approvals gone from this computer).
/// a: approvals kept: two parts in one market buy finish alone. b: never
/// approved here: off the board and not takeable until the seller
/// approves; then two parts finish alone.
fn case_8(w: &mut World) {
    let old = post_all_old(w, &[(4, "5", "0.11"), (4, "5", "0.1101")]);
    buy_posted(w, "8a old offers, approval kept: 2 parts finish alone", old, "orn", "10", 2, None);
    w.tidy();

    let name = "8b old offers never approved here";
    let seller = w.sellers[4].clone();
    let posted = match post_all_old(w, &[(4, "5", "0.111"), (4, "5", "0.1111")]) {
        Ok(p) => p,
        Err(e) => return w.record(name, false, e),
    };
    // As if posted before this app: no approval kept on this computer.
    let _ = std::fs::remove_file(seller.ctx.profile.root.join("offer-approvals.json"));
    w.settle(&[&seller]);
    w.settle(&[&seller]);
    let asked = posted.keys().all(|id| seller.views.lock().unwrap().iter().any(|v| v.offer == Some(*id) && v.needs_approval));
    let planned = w.buyer.plan("orn", "10");
    let skipped = planned.as_ref().is_ok_and(|p| p.parts.iter().all(|part| !posted.contains_key(&part.offer)));
    let first = *posted.keys().next().unwrap();
    let refused = w.buyer.take(first, "5", "direct");
    let refused_ok = refused.is_err();
    if let Ok(started) = &refused {
        let _ = w.buyer.cancel(&started.id);
    }
    log(format!("never approved: seller asked {asked}, plan skips them {skipped}, direct take refused {refused_ok} ({:?})", refused.as_ref().err()));
    // The seller approves (Finish), as the app's button does.
    for id in posted.keys() {
        let _writer = payments::lock_profile(&seller.ctx.profile.root).unwrap();
        if let Err(e) = finish_offer_with(&seller.ctx, &seller.owner, GENERATION, seller.open(), Some(&seller.password), *id) {
            log(format!("finish {id}: {e}"));
        }
    }
    w.settle(&[&seller]);
    let everyone = w.all();
    let before = snapshot(&everyone);
    let (planned, taken, failed) = w.buyer.market_buy("orn", "10");
    let parts = part_cost(&planned);
    let seen = wait_finished(&w.buyer, &taken, SWAP_LIMIT);
    std::thread::sleep(Duration::from_secs(12));
    let (expect, slack) = expected(w, &posted, &parts);
    let (ok, said) = check_balances(&everyone, &before, &expect, &slack);
    w.record(
        name,
        asked && skipped && refused_ok && parts.len() == 2 && parts.iter().all(|p| posted.contains_key(&p.0)) && failed.is_empty() && all_done(&seen) && ok,
        format!("asked {asked}, skipped {skipped}, take refused {refused_ok}; after approval {} parts ({failed:?}), stages {}; {said}", parts.len(), stages(&seen)),
    );
}

/// Whether a buyer sees offer `id` on the board (as the app lists it).
fn offered(w: &World, id: i64) -> bool {
    read_offers(w.buyer.market()).is_ok_and(|list| list.iter().any(|(v, _)| v.id == id))
}

/// Waits until offer `id` is (or isn't) on the board; how long it took.
fn wait_offered(w: &World, id: i64, shown: bool, limit: Duration) -> Option<Duration> {
    let started = Instant::now();
    while started.elapsed() < limit {
        if offered(w, id) == shown {
            return Some(started.elapsed());
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    None
}

/// A newer build's entry in each list file (an order stage, a swap, a link
/// and an approval this build can't read), and how to find it again.
const NEWER: [(&str, &str); 4] = [
    ("funded-orders.json", "e2e-newer-order"),
    ("sol-swaps.json", "e2e-newer-swap"),
    ("exchange-offers.json", "e2e-newer-link"),
    ("offer-approvals.json", "e2e-newer-approval"),
];

fn add_newer(root: &Path) {
    for (file, marker) in NEWER {
        let path = root.join(file);
        let mut all: Value = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
        match file {
            "funded-orders.json" | "sol-swaps.json" => {
                if !all.is_array() {
                    all = json!([]);
                }
                all.as_array_mut().unwrap().push(json!({ "id": marker, "stage": "SomethingNew", "swap": { "stage": { "Teleporting": {} } } }));
            }
            "exchange-offers.json" => {
                if !all.is_object() {
                    all = json!({ "links": [] });
                }
                all["links"].as_array_mut().unwrap().push(json!({ "offer": 987654, "future": marker }));
            }
            _ => {
                if !all.is_object() {
                    all = json!({});
                }
                all.as_object_mut().unwrap().insert(format!("987654@{marker}"), json!({ "orn": "lots", "wallet": 3, "kind": marker }));
            }
        }
        std::fs::write(&path, serde_json::to_vec_pretty(&all).unwrap()).unwrap();
    }
}

/// 9: rollback safety. Every list file holds an entry of a newer build's;
/// a full round of buying and selling keeps them all. A file of garbage
/// is never written over, and the steps that need it stop with an error.
fn case_9(w: &mut World) {
    let parties = [w.buyer.clone(), w.sellers[0].clone()];
    for p in &parties {
        let _held = p.stepping.lock().unwrap();
        add_newer(&p.ctx.profile.root);
    }
    // An approval of an offer long gone (trimmed by a normal step), and SOL
    // at a one-time address whose order isn't listed (swept back by a
    // normal rescue): with a newer entry present, neither may happen.
    let seller = w.sellers[0].clone();
    let _ = approval::approve(&seller.ctx.profile.root, 999_999, 1, &seller.ctx.profile.file, Some(&seller.password));
    let orphan = Keypair::from_secret(&[0x5a; 32]);
    {
        let root = &w.buyer.ctx.profile.root;
        let line = json!({ "id": "e2e-orphan", "cluster": CLUSTER, "one_time": hex::encode([0x5a; 32]), "refund": solana::text(&w.buyer.own), "created": exchange::now() });
        let mut text = std::fs::read_to_string(root.join("funded-orders-keys.jsonl")).unwrap_or_default();
        text.push_str(&format!("{line}\n"));
        std::fs::write(root.join("funded-orders-keys.jsonl"), text).unwrap();
    }
    airdrop(&w.buyer.ctx.sol, &orphan.pubkey(), LAMPORTS / 20);
    buy_case(w, "9a newer-format entries survive a full round", &[(0, "5", "0.1")], "orn", "5", 1, None);
    let kept_approval = approval::approved(&seller.ctx.profile.root, 999_999, 1, &seller.ctx.profile.file).is_some();
    let swept = exchange::rescue_now(&w.buyer.ctx.env());
    let left = w.buyer.ctx.sol.balance(&orphan.pubkey()).unwrap_or(0);
    let mut lost = Vec::new();
    for p in &parties {
        for (file, marker) in NEWER {
            let text = std::fs::read_to_string(p.ctx.profile.root.join(file)).unwrap_or_default();
            if !text.contains(marker) {
                lost.push(format!("{}/{file}", p.name));
            }
        }
    }
    // The control: without the newer order, the same rescue sends it back.
    {
        let _held = w.buyer.stepping.lock().unwrap();
        let path = w.buyer.ctx.profile.root.join("funded-orders.json");
        let all: Vec<Value> = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let mine: Vec<Value> = all.into_iter().filter(|o| o["id"] != NEWER[0].1).collect();
        std::fs::write(&path, serde_json::to_vec(&mine).unwrap()).unwrap();
    }
    let control = exchange::rescue_now(&w.buyer.ctx.env());
    if let Some(last) = w.results.last_mut() {
        last.pass &= lost.is_empty() && kept_approval && swept == 0 && left == LAMPORTS / 20 && control > 0;
        last.detail = format!(
            "newer entries lost: {lost:?}; old approval kept: {kept_approval}; one-time SOL swept: {swept} (left {left}), swept once the newer order is gone: {control}; {}",
            last.detail
        );
    }

    // A copy of the buyer's wallet whose lists are garbage.
    let name = "9b an unreadable file is left untouched and the step stops";
    let root = PathBuf::from(var("E2E_DIR")).join("wallets").join(format!("{}-garbage", w.buyer.name));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("wallet.orien");
    std::fs::copy(&w.buyer.ctx.profile.file, &file).unwrap();
    let garbage: Vec<u8> = (0..300u32).map(|i| (i * 37 % 251) as u8).collect();
    for f in ["funded-orders.json", "sol-swaps.json", "exchange-offers.json", "offer-approvals.json"] {
        std::fs::write(root.join(f), &garbage).unwrap();
    }
    let local = Local { base: market_url(w.buyer.case), cookie: Some(w.buyer.local_cookie()) };
    let g = Party::assemble(w.buyer.case, &format!("{}-garbage", w.buyer.name), &root, &file, &w.buyer.password, w.buyer.email.clone(), local);
    // The step says why: an error, or (the board's part carried on) its problem.
    let whole = match g.step() {
        Err(e) => Some(e),
        Ok(stepped) => stepped.problem,
    };
    let client = g.ctx.profile.client();
    let ledger = Ledger::new(&client, &g.ctx.profile, None);
    let offers_step = offers::step(&g.ctx.env(), &ledger, &g.owner, &g.ctx.profile.file, None, None).err();
    // An approval asked for meanwhile: none, and the file stays.
    let asked = approval::approved(&root, 1, 1, &file);
    let refused_approval = approval::approve(&root, 5, 5, &file, Some("x")).is_err();
    let changed: Vec<&str> =
        ["funded-orders.json", "sol-swaps.json", "exchange-offers.json", "offer-approvals.json"].into_iter().filter(|f| std::fs::read(root.join(f)).ok() != Some(garbage.clone())).collect();
    w.record(
        name,
        whole.is_some() && offers_step.is_some() && asked.is_none() && refused_approval && changed.is_empty(),
        format!("step: {whole:?}; offers step: {offers_step:?}; approving refused: {refused_approval}; files changed: {changed:?}"),
    );
}

/// 10: one wallet on two computers, with an old offer. The second (no approvals, its own
/// device id) says not ready; the first says ready, so the offer stays
/// takeable. With the first closed for over 2 minutes, it is hidden.
fn case_10(w: &mut World) {
    let name = "10 two devices, one wallet";
    let one = w.sellers[2].clone();
    let two = Arc::new(one.second_device(&format!("{}-device2", one.name)));
    let stop = Arc::new(AtomicBool::new(false));
    let loops = start_loops(std::slice::from_ref(&two), &stop);
    let id = match one.post_old("6", "0.14") {
        Ok(id) => id,
        Err(e) => {
            stop.store(true, Ordering::Relaxed);
            return w.record(name, false, format!("could not post: {e}"));
        }
    };
    w.settle(&[&one, &two]);
    std::thread::sleep(Duration::from_secs(10));
    let device_two = two.views.lock().unwrap().iter().find(|v| v.offer == Some(id)).map(|v| v.needs_approval);
    let both = offered(w, id);
    one.online.store(false, Ordering::Relaxed);
    let hidden_after = wait_offered(w, id, false, Duration::from_secs(200));
    let at_two_min = hidden_after.is_some_and(|d| d >= Duration::from_secs(100));
    one.online.store(true, Ordering::Relaxed);
    let back = wait_offered(w, id, true, Duration::from_secs(90));
    stop.store(true, Ordering::Relaxed);
    for l in loops {
        let _ = l.join();
    }
    w.record(
        name,
        both && hidden_after.is_some() && at_two_min && back.is_some(),
        format!(
            "device 2 asks approval: {device_two:?}; takeable with both stepping: {both}; device 1 closed: hidden after {hidden_after:?}; device 1 back: shown after {back:?}"
        ),
    );
}

/// 11: the Market unreachable for one step right after the seller
/// approves an old offer: it is takeable within about a minute after.
fn case_11(w: &mut World) {
    let name = "11 one failed ready call";
    let seller = w.sellers[3].clone();
    let id = match seller.post_old("6", "0.15") {
        Ok(id) => id,
        Err(e) => return w.record(name, false, format!("could not post: {e}")),
    };
    // An old offer: its approval gone, so it is off the board.
    let _ = std::fs::remove_file(seller.ctx.profile.root.join("offer-approvals.json"));
    let hidden = wait_offered(w, id, false, Duration::from_secs(90)).is_some();
    seller.online.store(false, Ordering::Relaxed);
    let approved = {
        let _held = seller.stepping.lock().unwrap();
        offers::approve_open(&seller.ctx.env(), &seller.owner, &seller.ctx.profile.file, id, Some(&seller.password))
    };
    let dir = var("E2E_DIR");
    let stopped = std::process::Command::new("bash").arg(format!("{dir}/market-stop.sh")).arg(seller.case.to_string()).status().is_ok_and(|s| s.success());
    let blip = seller.step().map(|_| ()).err();
    std::thread::sleep(Duration::from_secs(10));
    let started = std::process::Command::new("bash").arg(format!("{dir}/market-start.sh")).arg(seller.case.to_string()).status().is_ok_and(|s| s.success());
    let at = Instant::now();
    seller.online.store(true, Ordering::Relaxed);
    let shown = wait_offered(w, id, true, Duration::from_secs(120)).map(|_| at.elapsed());
    w.record(
        name,
        hidden && approved.is_ok() && stopped && started && shown.is_some_and(|d| d <= Duration::from_secs(75)),
        format!("hidden before approval: {hidden}; approve_open: {approved:?}; Market stopped {stopped}, step meanwhile: {blip:?}, restarted {started}; takeable after {shown:?}"),
    );
}

/// 12: an old open offer of the account's other wallet, which the app doesn't
/// step while wallet A is the one open: hidden, a direct take refused;
/// once wallet B is the one stepping (its approval kept), it is taken.
fn case_12(w: &mut World) {
    let name = "12 offer of a wallet that isn't selected";
    let a = w.sellers[4].clone();
    let b = Arc::new(a.other_wallet(&format!("{}-walletB", a.name), &w.alice));
    let id = match b.post_old("6", "0.16") {
        Ok(id) => id,
        Err(e) => return w.record(name, false, format!("wallet B could not post: {e}")),
    };
    // Only wallet A steps (the app's selected wallet).
    let hidden = wait_offered(w, id, false, Duration::from_secs(90)).is_some();
    let take = w.buyer.take(id, "6", "direct-12");
    let refused = match &take {
        Err(e) => e.clone(),
        Ok(started) => {
            let _ = w.buyer.cancel(&started.id);
            String::new()
        }
    };
    let says = refused.to_lowercase().contains("approv");
    // The person switches to wallet B: it steps, A doesn't.
    a.online.store(false, Ordering::Relaxed);
    let stop = Arc::new(AtomicBool::new(false));
    let loops = start_loops(std::slice::from_ref(&b), &stop);
    let shown = wait_offered(w, id, true, Duration::from_secs(150));
    let everyone = w.all();
    let before_b = (b.sol_total(), b.orn());
    let before = snapshot(&everyone);
    let (planned, taken, failed) = w.buyer.market_buy("orn", "6");
    let into_b = planned.parts.len() == 1 && planned.parts[0].offer == id;
    let seen = wait_finished(&w.buyer, &taken, SWAP_LIMIT);
    std::thread::sleep(Duration::from_secs(12));
    let after_b = (b.sol_total(), b.orn());
    let mut expect = vec![(0i128, 0i128); 6];
    expect[5] = (-(lamports("0.16") as i128), units("6") as i128);
    let slack = vec![1_000_000, 1_000_000, 1_000_000, 1_000_000, 1_000_000, 1_000_000 + SLACK_PER_PART];
    let (ok, said) = check_balances(&everyone, &before, &expect, &slack);
    let b_sol = after_b.0 as i128 - before_b.0 as i128 - lamports("0.16") as i128;
    let b_orn = before_b.1 as i128 - after_b.1 as i128 - units("6") as i128;
    let b_ok = b_sol.abs() <= 4_000_000 && (0..=units("0.03") as i128).contains(&b_orn);
    stop.store(true, Ordering::Relaxed);
    for l in loops {
        let _ = l.join();
    }
    a.online.store(true, Ordering::Relaxed);
    w.record(
        name,
        hidden && says && shown.is_some() && into_b && failed.is_empty() && all_done(&seen) && ok && b_ok,
        format!(
            "hidden while A steps: {hidden}; direct take: {refused:?}; shown once B steps after {shown:?}; bought from B: {into_b} ({failed:?}), stages {}; B: SOL off {:+.6}, ORN fee {}; {said}",
            stages(&seen),
            b_sol as f64 / LAMPORTS as f64,
            money::show(b_orn)
        ),
    );
}

/// 13: Place Buy Order clicked twice at once, and once more when it is
/// already open: one order, paid once. It is then sold into and finishes.
fn case_13(w: &mut World) {
    let name = "13 double click on Place Buy Order";
    let everyone = w.all();
    let before = snapshot(&everyone);
    let clicks: Vec<Result<String>> = std::thread::scope(|scope| {
        let made: Vec<_> = (0..2).map(|_| scope.spawn(|| w.buyer.press_buy("5", "0.1", Some("press-13")))).collect();
        made.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let order = match (&clicks[0], &clicks[1]) {
        (Ok(a), Ok(b)) if a == b => a.clone(),
        _ => return w.record(name, false, format!("the two clicks answered {clicks:?}")),
    };
    if !wait_open(w, std::slice::from_ref(&order)) {
        return w.record(name, false, format!("the order never opened: {:?}", w.buyer.view(&order).map(|v| (v.stage, v.problem))));
    }
    let late = w.buyer.press_buy("5", "0.1", Some("press-13"));
    // Long enough for a second order to be paid and listed, if there was one.
    std::thread::sleep(Duration::from_secs(20));
    let orders = w.buyer.views.lock().unwrap().iter().filter(|v| !v.finished).count();
    let mine: Vec<(i64, u64)> = bids(w).into_iter().filter(|b| b.2 == w.buyer.owner).map(|b| (b.0, b.1)).collect();
    let spent = before.0[5].0 as i128 - w.buyer.sol_total() as i128;
    // Once: 0.1 SOL and the order's rent and fees. Twice would be over 0.2.
    let once = (lamports("0.1") as i128..lamports("0.15") as i128).contains(&spent);
    if mine.len() != 1 || orders != 1 || !once || late.as_ref().ok() != Some(&order) {
        return w.record(name, false, format!("{} bids and {orders} orders, {spent} lamports spent; a later click answered {late:?}", mine.len()));
    }
    let sale = match w.sellers[0].sell_into(mine[0].0, "5", "sell-13") {
        Ok(id) => id,
        Err(e) => return w.record(name, false, format!("could not sell into it: {e}")),
    };
    let sold = wait_finished(&w.sellers[0], std::slice::from_ref(&sale), SWAP_LIMIT);
    let bought = wait_finished(&w.buyer, std::slice::from_ref(&order), Duration::from_secs(300));
    std::thread::sleep(Duration::from_secs(12));
    let mut expect = vec![(0i128, 0i128); 6];
    expect[0] = (lamports("0.1") as i128, -(units("5") as i128));
    expect[5] = (-(lamports("0.1") as i128), units("5") as i128);
    let mut slack = vec![1_000_000; 6];
    slack[0] += SLACK_PER_PART;
    slack[5] += SLACK_PER_PART;
    let (ok, said) = check_balances(&everyone, &before, &expect, &slack);
    w.record(
        name,
        all_done(&sold) && all_done(&bought) && ok,
        format!("3 clicks made 1 order, {spent} lamports spent placing it; sale {}, order {}; {said}", stages(&sold), stages(&bought)),
    );
}

/// The day's trades goal, as `party`'s app reads it.
fn goal(party: &Party) -> Value {
    party.market().board_get("swaps/goal").unwrap_or_default()
}

/// Waits until `count` trades fill the goal's circles; the goal then.
fn wait_goal(party: &Party, count: u64) -> Value {
    let started = Instant::now();
    loop {
        let now = goal(party);
        if now["count"].as_u64().is_some_and(|n| n >= count) || started.elapsed() > Duration::from_secs(180) {
            return now;
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}

/// 14: finished sell offers fill the trades goal's circles, once a day for
/// the same two people; the goal met, someone who didn't trade claims.
/// (The goal's day is UTC's: not to be run across midnight UTC.)
fn case_14(w: &mut World) {
    let name = "14 sell offers fill the trades goal";
    let start = goal(&w.buyer);
    if start["on"].as_bool() != Some(true) || start["count"].as_u64() != Some(0) || start["goal"].as_u64() != Some(3) {
        return w.record(name, false, format!("the goal starts as {start}"));
    }
    // A buy from one seller's offer, to its end.
    let trade = |w: &World, seller: usize| -> std::result::Result<(), String> {
        post_all(w, &[(seller, "3", "0.06")])?;
        let (planned, taken, failed) = w.buyer.market_buy("orn", "3");
        if planned.parts.len() != 1 || !failed.is_empty() {
            return Err(format!("planned {} parts; failed {failed:?}", planned.parts.len()));
        }
        let seen = wait_finished(&w.buyer, &taken, SWAP_LIMIT);
        if all_done(&seen) { Ok(()) } else { Err(format!("the trade ended {}", stages(&seen))) }
    };
    if let Err(e) = trade(w, 0) {
        return w.record(name, false, format!("first trade: {e}"));
    }
    let first = wait_goal(&w.buyer, 1);
    let filled = first["count"].as_u64() == Some(1) && first["trades"][0]["lamports"].as_u64() == Some(lamports("0.06")) && first["trades"][0]["orn"].as_u64() == Some(units("3"));
    if !filled {
        return w.record(name, false, format!("the finished sell offer didn't fill a circle: {first}"));
    }
    // The same two people again: no second circle.
    if let Err(e) = trade(w, 0) {
        return w.record(name, false, format!("second trade: {e}"));
    }
    std::thread::sleep(Duration::from_secs(60));
    let again = goal(&w.buyer)["count"].as_u64();
    for seller in [1, 2] {
        if let Err(e) = trade(w, seller) {
            return w.record(name, false, format!("trade with seller {}: {e}", seller + 1));
        }
    }
    let met = wait_goal(&w.buyer, 3);
    // Seller 5 never traded; it claims, and a second claim adds nothing.
    let other = w.sellers[4].market();
    let claim = other.board_post("swaps/goal", json!({}));
    let twice = other.board_post("swaps/goal", json!({}));
    let claimed = claim.as_ref().is_ok_and(|c| c["claimed"].as_bool() == Some(true));
    w.record(
        name,
        again == Some(1) && met["met"].as_bool() == Some(true) && met["count"].as_u64() == Some(3) && claimed,
        format!("circles after 1 trade: 1; after the same two traded again: {again:?}; after 2 more sellers: {}, met {}; claim by someone who didn't trade: {claimed} ({}); again: {}", met["count"], met["met"], claim.map_or_else(|e| e, |c| c["reward"].to_string()), twice.map_or_else(|e| e, |c| c["claimed"].to_string())),
    );
}

// ---- An AI app's trades ----------------------------------------------------------------------

/// An AI's trades with nobody to stop them.
#[derive(Default)]
struct Alone(std::sync::atomic::AtomicU64);

impl ai::Going for Alone {
    fn still(&self) -> Result<u64> {
        Ok(GENERATION)
    }
    fn request(&self) -> String {
        format!("ai-{}-{}", exchange::now(), self.0.fetch_add(1, Ordering::Relaxed))
    }
}

fn sol(amount: &str) -> Coins {
    Coins { lamports: lamports(amount), orn: 0 }
}

fn orn(amount: &str) -> Coins {
    Coins { lamports: 0, orn: units(amount) }
}

/// What a case checks, and what it saw: it goes on past a wrong one, so
/// one run says all that is wrong.
#[derive(Default)]
struct Checks {
    wrong: Vec<String>,
    said: Vec<String>,
}

impl Checks {
    fn is<T: PartialEq + std::fmt::Debug>(&mut self, what: &str, got: T, want: T) {
        if got == want {
            log(format!("ok: {what}: {got:?}"));
            self.said.push(what.into());
        } else {
            log(format!("WRONG: {what}: {got:?}, not {want:?}"));
            self.wrong.push(format!("{what}: {got:?}, not {want:?}"));
        }
    }

    fn note(&mut self, text: String) {
        log(&text);
        self.said.push(text);
    }

    fn balances(&mut self, w: &World, before: &Snapshot, expect: &[(i128, i128)], parts: &[i128]) {
        std::thread::sleep(Duration::from_secs(12));
        let slack: Vec<i128> = parts.iter().map(|n| 1_000_000 + n * SLACK_PER_PART).collect();
        let (ok, said) = check_balances(&w.all(), before, expect, &slack);
        if ok { self.note(said) } else { self.wrong.push(said) }
    }

    fn record(mut self, w: &mut World, name: &'static str, ran: Result<()>) {
        if let Err(why) = ran {
            self.wrong.push(format!("stopped: {why}"));
        }
        let wrong = if self.wrong.is_empty() { String::new() } else { format!("WRONG: {} | ", self.wrong.join(" | ")) };
        w.record(name, self.wrong.is_empty(), format!("{wrong}{}", self.said.join("; ")));
    }
}

/// What a tool call would do, as the person is asked, and what it takes
/// from the wallet; or why it is refused.
fn planned(prepared: std::result::Result<crate::ai::Plan, crate::ai::Refused>) -> Result<(String, Coins)> {
    let said = |act: crate::ai::Act| [Some(act.kind), act.side, act.orn, act.sol, act.was, act.price, act.far, act.recent].into_iter().flatten().collect::<Vec<_>>().join(" ");
    prepared.map(|plan| (said(plan.act), plan.takes)).map_err(|refused| refused.say)
}

/// Waits until `party`'s buy order `id` is open on the book.
fn opened(party: &Party, id: &str) -> Result<()> {
    for _ in 0..90 {
        if party.view(id).is_some_and(|v| v.stage == "open") {
            return Ok(());
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    Err(format!("buy order {id} never opened: {:?}", party.view(id).map(|v| (v.stage, v.problem))))
}

/// `party`'s buy orders as the Market lists them: (number, ORN left, SOL left).
fn bids_of(party: &Party) -> Vec<(i64, u64, u64)> {
    let all = ai::bids(party.market(), &party.owner).unwrap_or_default();
    all.iter().filter(|bid| bid.mine).map(|bid| (bid.id, bid.orn, bid.lamports)).collect()
}

/// Sell offer `id` as buyers see it: ORN and SOL left.
fn ask(w: &World, id: &str) -> Option<(u64, u64)> {
    let offer = offers::offer_of(id)?;
    read_offers(w.buyer.market()).ok()?.into_iter().find(|(_, ask)| ask.id == offer).map(|(_, ask)| (ask.orn, ask.lamports))
}

/// 15: an AI's buy order repriced before anyone sells into it, then
/// cancelled: its SOL is back each time, and can be used at once.
fn case_15(w: &mut World) {
    let mut checks = Checks::default();
    let ran = ai_reprices_then_cancels(w, &mut checks);
    checks.record(w, "15 AI buy order repriced, then cancelled", ran);
}

fn ai_reprices_then_cancels(w: &World, c: &mut Checks) -> Result<()> {
    let buyer = &w.buyer;
    let alone = Alone::default();
    let ai = buyer.trader(&alone);
    let before = snapshot(&w.all());
    let spent = || before.0[5].0 as i128 - buyer.sol_total() as i128;

    let first = ai.place(false, units("10"), lamports("0.2"))?;
    opened(buyer, &first)?;
    c.note(format!("placed: {} lamports out", spent()));
    let open = ai.open_order(&first)?;
    c.is("the order as the AI sees it", (open.selling, open.orn, open.lamports), (false, units("10"), lamports("0.2")));
    let started = Instant::now();
    let (second, orn_left, cost) = ai.reprice(&first, lamports("0.03"))?;
    c.note(format!("repriced in {} s", started.elapsed().as_secs()));
    c.is("a new id", first != second, true);
    c.is("placed again for", (orn_left, cost), (units("10"), lamports("0.3")));
    c.is("the old order", buyer.view(&first).map(|v| v.stage), Some("cancelled"));
    opened(buyer, &second)?;
    let out = spent();
    c.is(&format!("only the new order's SOL is out ({out} lamports)"), (lamports("0.3") as i128..lamports("0.32") as i128).contains(&out), true);
    c.is("on the book", bids_of(buyer).iter().map(|b| (b.1, b.2)).collect::<Vec<_>>(), vec![(units("10"), lamports("0.3"))]);

    // More than is free now, less than with the order's SOL back.
    let free = buyer.ctx.sol.balance(&buyer.own).map_err(|e| e.to_string())?;
    let more = free - exchange::order_extras(&buyer.ctx.sol)? + lamports("0.2");
    c.is("SOL in the order can't be spent", ai.can_buy(more, 0).is_err(), true);
    c.is("but counts when that order is replaced", ai.can_buy(more, lamports("0.3")), Ok(()));
    let started = Instant::now();
    let open = ai.cancel(&second)?;
    c.is("cancelled with", (open.orn, open.lamports), (units("10"), lamports("0.3")));
    c.is("its SOL is on its way back", ai.coming(), lamports("0.3"));
    // The last one of a list whose earlier changes use up all but 5 SOL of it.
    let mut last = buyer.trader(&alone);
    last.ahead.after(&Plan { act: Act::default(), takes: Coins { lamports: more - lamports("5"), orn: 0 }, frees: Coins::default(), run: Box::new(|_, _| Ok(Value::Null)) });
    c.is("which a list counts with", (last.can_buy(lamports("5"), 0).is_err(), last.can_buy(lamports("5"), last.coming())), (true, Ok(())));
    let ahead = planned(ai::prepare_place(&last, &json!({ "side": "buy", "orn": "10", "price": "0.5" }))).map(|(_, takes)| takes);
    c.is("a new order with it is taken already", ahead, Ok(sol("5")));
    ai.wait_for_sol(more)?;
    c.is(&format!("and it is there after the wait ({} s)", started.elapsed().as_secs()), ai.can_buy(more, 0), Ok(()));
    c.is("what was left once closed", (ai.closed(&second), ai.coming()), (Ok(units("10")), 0));

    for (id, what) in [(&*first, "repriced"), (&*second, "cancelled"), ("nonsense", "unknown"), ("offer-999999", "unknown sell")] {
        let said = ai.cancel(id).map(|open| format!("{open:?}"));
        c.is(&format!("cancelling the {what} one again fails ({said:?})"), said.is_err(), true);
    }
    c.is("repricing the cancelled one fails", ai.reprice(&second, lamports("0.02")).is_err(), true);
    c.balances(w, &before, &[(0, 0); 6], &[0, 0, 0, 0, 0, 2]);
    Ok(())
}

/// 16: an AI's buy order partly filled, then repriced: only what is left is
/// placed again. While a seller is filling it, it is left as it is.
fn case_16(w: &mut World) {
    let mut checks = Checks::default();
    let ran = ai_reprices_the_rest(w, &mut checks);
    checks.record(w, "16 AI buy order partly filled, then repriced", ran);
}

fn ai_reprices_the_rest(w: &World, c: &mut Checks) -> Result<()> {
    let buyer = &w.buyer;
    let alone = Alone::default();
    let ai = buyer.trader(&alone);
    let before = snapshot(&w.all());
    let sell = |seller: usize, orn: &str| -> Result<String> {
        let id = bids_of(buyer).first().ok_or("the buy order is not on the book")?.0;
        w.sellers[seller].sell_into(id, orn, "")
    };
    let ended = |seller: usize, sale: String| stages(&wait_finished(&w.sellers[seller], &[sale], SWAP_LIMIT));
    // Until the buyer's wallet shows `bought` of it, and nothing under way.
    let shows = |id: &str, bought: &str| -> Result<()> {
        for _ in 0..90 {
            if buyer.view(id).is_some_and(|v| v.stage == "open" && v.orn_bought.as_deref() == Some(bought)) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        Err(format!("the order never showed {bought} ORN bought: {:?}", buyer.view(id).map(|v| (v.stage, v.orn_bought, v.problem))))
    };

    let first = ai.place(false, units("12"), lamports("0.24"))?;
    opened(buyer, &first)?;
    c.is("a part sold into it", ended(0, sell(0, "4")?), "done".into());
    shows(&first, "4")?;
    let open = ai.open_order(&first)?;
    c.is("left of it", (open.orn, open.lamports), (units("8"), lamports("0.16")));
    let (second, left, cost) = ai.reprice(&first, lamports("0.021"))?;
    c.is("placed again for", (left, cost), (units("8"), lamports("0.168")));
    opened(buyer, &second)?;
    c.is("on the book", bids_of(buyer).iter().map(|b| (b.1, b.2)).collect::<Vec<_>>(), vec![(units("8"), lamports("0.168"))]);

    // A seller is filling part of it, which the buyer's wallet hasn't seen.
    buyer.online.store(false, Ordering::Relaxed);
    let sale = sell(1, "3");
    let unseen = ai.reprice(&second, lamports("0.022"));
    buyer.online.store(true, Ordering::Relaxed);
    c.is(&format!("not repriced while being filled ({unseen:?})"), unseen.is_err(), true);
    c.is("that sale", ended(1, sale?), "done".into());
    shows(&second, "3")?;
    c.is("nothing was placed", bids_of(buyer).len(), 1);
    let (third, left, cost) = ai.reprice(&second, lamports("0.022"))?;
    c.is("placed again for", (left, cost), (units("5"), lamports("0.11")));
    opened(buyer, &third)?;
    c.is("the last sale", ended(2, sell(2, "5")?), "done".into());
    c.is("the last order", stages(&wait_finished(buyer, std::slice::from_ref(&third), SWAP_LIMIT)), "done".into());
    c.is("repricing a filled order fails", ai.reprice(&third, lamports("0.02")).is_err(), true);
    let got = |sol: &str, orn: &str| (lamports(sol) as i128, -(units(orn) as i128));
    let expect = [got("0.08", "4"), got("0.063", "3"), got("0.11", "5"), (0, 0), (0, 0), (-(lamports("0.253") as i128), units("12") as i128)];
    c.balances(w, &before, &expect, &[1, 1, 1, 0, 0, 3]);
    Ok(())
}

/// 17: an AI's sell order partly bought, repriced and bought; one next to the
/// person's own order of that price; and one repriced, then cancelled, just
/// as part of it is bought. Its ORN are locked all along.
fn case_17(w: &mut World) {
    let mut checks = Checks::default();
    let ran = ai_sells(w, &mut checks);
    checks.record(w, "17a AI sell order repriced and bought, and one beside the person's own", ran);
    let mut checks = Checks::default();
    let ran = ai_reprices_as_it_sells(w, &mut checks);
    checks.record(w, "17b AI sell order repriced and cancelled just as parts of it are bought", ran);
}

fn ai_sells(w: &World, c: &mut Checks) -> Result<()> {
    let seller = &w.sellers[0];
    let alone = Alone::default();
    let ai = seller.trader(&alone);
    let before = snapshot(&w.all());

    let first = ai.place(true, units("10"), lamports("0.2"))?;
    w.settle(&[seller]);
    c.is("on the board", ask(w, &first), Some((units("10"), lamports("0.2"))));
    let free = seller.free();
    c.is("the ORN it offers left the balance once", (ai.can_sell(free), ai.can_sell(free + 1).is_err()), (Ok(()), true));
    let most = money::most_listed(&seller.ctx.profile.genesis.fee, free.into());
    c.is("the most one more can list", (ai.can_list(most, 0), ai.can_list(most + 1, 0).is_err()), (Ok(()), true));
    let locked = seller.locked();
    let taken = w.buyer.take(offers::offer_of(&first).unwrap_or_default(), "4", "ai-17")?.id;
    c.is("a part bought", stages(&wait_finished(&w.buyer, &[taken], SWAP_LIMIT)), "done".into());
    let open = ai.open_order(&first)?;
    c.is("left of it", (open.selling, open.orn, open.lamports), (true, units("6"), lamports("0.12")));

    let asked = ai::prepare_reprice(&ai, &json!({ "id": first, "price": "0.025" }));
    c.is("the person is asked", planned(asked), Ok(("reprice sell 6 0.15 0.02 0.025".into(), Coins::default())));
    c.is("and to cancel it", planned(ai::prepare_cancel(&ai, &json!({ "id": first }))), Ok(("cancel sell 6 0.12 0.02".into(), Coins::default())));
    c.is("the same price is refused", planned(ai::prepare_reprice(&ai, &json!({ "id": first, "price": "0.02" }))).is_err(), true);
    let (second, left, cost) = ai.reprice(&first, lamports("0.025"))?;
    c.is("a new id", first == second, false);
    c.is("its new price is for", (left, cost), (units("6"), lamports("0.15")));
    c.is("the board", (ask(w, &first), ask(w, &second)), (None, Some((units("6"), lamports("0.15")))));
    c.is("the old id names the new one", ai.open_order(&first).err(), Some(format!("That order's price was changed. Its id is now {second}.")));
    c.is("nothing is changed by the old id", ai.reprice(&first, lamports("0.03")).is_err(), true);
    c.is("nothing more was locked", seller.locked() < locked, true);
    let (planned, taken, failed) = w.buyer.market_buy("orn", "6");
    c.is("bought", (planned.parts.iter().map(|p| offers::offer_id(p.offer)).collect::<Vec<_>>(), failed), (vec![second.clone()], vec![]));
    c.is("that buy", stages(&wait_finished(&w.buyer, &taken, SWAP_LIMIT)), "done".into());
    c.is("cancelling a sold order fails", ai.cancel(&second).is_err(), true);

    // The person's own order, and the AI's of the same price.
    let own = offers::offer_id(seller.post("5", "0.15")?);
    let beside = ai.place(true, units("4"), lamports("0.12"))?;
    c.is("two orders on the board", (ask(w, &own), ask(w, &beside)), (Some((units("5"), lamports("0.15"))), Some((units("4"), lamports("0.12")))));
    // Cancelled, and all of its ORN listed again at once: that waits for them.
    let open = ai.cancel(&own)?;
    c.is("cancelled with", (open.orn, open.lamports), (units("5"), lamports("0.15")));
    c.is("off the board", ask(w, &own), None);
    let most = money::most_listed(&seller.ctx.profile.genesis.fee, (seller.free() + ai.orn_coming()).into());
    let last = ai.wait_for(true, most, 0).and_then(|()| ai.place(true, most, lamports("40")));
    c.is(&format!("their ORN can be listed again ({last:?})"), last.is_ok(), true);
    for id in [Ok(beside), last].into_iter().flatten() {
        ai.cancel(&id)?;
    }
    c.is("all of it came back", seller.wait_locked(0, LEFT_OVER).is_some(), true);
    let expect = [(lamports("0.23") as i128, -(units("10") as i128)), (0, 0), (0, 0), (0, 0), (0, 0), (-(lamports("0.23") as i128), units("10") as i128)];
    c.balances(w, &before, &expect, &[2, 0, 0, 0, 0, 2]);
    Ok(())
}

fn ai_reprices_as_it_sells(w: &World, c: &mut Checks) -> Result<()> {
    let seller = &w.sellers[1];
    let alone = Alone::default();
    let ai = seller.trader(&alone);
    let first = ai.place(true, units("10"), lamports("0.2"))?;
    w.settle(&[seller]);
    let before = snapshot(&w.all());
    // A step of the wallet's is under way: the cancel waits for it, and
    // someone buys a part meanwhile.
    let (repriced, taken) = std::thread::scope(|scope| {
        let step = STEPPING.lock().unwrap_or_else(|e| e.into_inner());
        let repricing = scope.spawn(|| {
            // Its own trader: one is never used from two threads.
            seller.trader(&alone).reprice(&first, lamports("0.025"))
        });
        std::thread::sleep(Duration::from_secs(4));
        let taken = w.buyer.take(offers::offer_of(&first).unwrap_or_default(), "4", "ai-17b");
        drop(step);
        (repricing.join().unwrap(), taken)
    });
    let taken = taken?.id;
    let (second, left, cost) = repriced?;
    c.is("its new price is for what was left", (first == second, left, cost), (false, units("6"), lamports("0.15")));
    c.is("on the board", ask(w, &second), Some((units("6"), lamports("0.15"))));
    // Another part bought, which no step of the wallet's sees before the
    // cancel: it is sold all the same.
    seller.online.store(false, Ordering::Relaxed);
    drop(seller.stepping.lock().unwrap_or_else(|e| e.into_inner()));
    let unseen = w.buyer.take(offers::offer_of(&second).unwrap_or_default(), "2", "ai-17c");
    let open = ai.cancel(&second);
    seller.online.store(true, Ordering::Relaxed);
    c.is("cancelled with what was left", open.map(|open| (open.orn, open.lamports)), Ok((units("4"), lamports("0.1"))));
    c.is("the parts bought", stages(&wait_finished(&w.buyer, &[taken, unseen?.id], SWAP_LIMIT)), "done,done".into());
    let expect = [(0, 0), (lamports("0.13") as i128, -(units("6") as i128)), (0, 0), (0, 0), (0, 0), (-(lamports("0.13") as i128), units("6") as i128)];
    c.balances(w, &before, &expect, &[0, 2, 0, 0, 0, 2]);
    Ok(())
}

/// 18: an AI trading at once: buying from several sell orders, by ORN, by
/// SOL and up to what was allowed, and selling into two buy orders.
fn case_18(w: &mut World) {
    let mut checks = Checks::default();
    let ran = ai_trades_now(w, &mut checks);
    checks.record(w, "18 AI trades at once, both ways", ran);
}

fn ai_trades_now(w: &World, c: &mut Checks) -> Result<()> {
    let buyer = &w.buyer;
    let alone = Alone::default();
    let ai = buyer.trader(&alone);
    post_all(w, &[(0, "5", "0.1"), (1, "5", "0.105"), (2, "10", "0.22"), (1, "5", "0.2")])?;
    let before = snapshot(&w.all());
    c.is("the best sell order", ai::best(buyer.market(), &buyer.owner, false), Ok(Some(lamports("0.02"))));
    c.is("the best but one's own", ai::best(w.sellers[0].market(), &w.sellers[0].owner, false), Ok(Some(lamports("0.021"))));
    let now = |side: &str, by: &str, amount: &str, worst: &str| planned(ai::prepare_now(&ai, &json!({ "side": side, by: amount, "worst_price": worst })));
    let place = |side: &str, orn: &str, price: &str| planned(ai::prepare_place(&ai, &json!({ "side": side, "orn": orn, "price": price })));
    c.is("a buy as it is asked", now("buy", "orn", "13", "0.022"), Ok(("buy_now 13 0.271 0.022".into(), sol("0.271"))));
    c.is("a buy by SOL as it is asked", now("buy", "sol", "0.1", "0.02"), Ok(("buy_now 5 0.1 0.02".into(), sol("0.1"))));
    c.is("nothing at that price", now("buy", "orn", "5", "0.019").is_err_and(|say| say.contains("The best price now is 0.02 SOL")), true);
    c.is("nobody buys", now("sell", "orn", "5", "0.001").is_err_and(|say| say.contains("no buy orders")), true);
    c.is("an order below the best", place("buy", "5", "0.019"), Ok(("buy_order 5 0.095 0.019".into(), sol("0.095"))));
    c.is("one that would cost more than taking", place("buy", "5", "0.02").is_err_and(|say| say.contains("Use trade_now")), true);
    c.is("more ORN than there are", place("sell", "9000", "0.03").is_err_and(|say| say.contains("The most it can list is")), true);
    let none = ai.buy_now("orn", "5", lamports("0.019"), lamports("1"));
    c.is(&format!("nothing to buy below the best ({none:?})"), none.is_err(), true);

    let started = Instant::now();
    let bought = ai.buy_now("orn", "13", lamports("0.022"), lamports("1"))?;
    c.note(format!("took 3 orders in {} s", started.elapsed().as_secs()));
    c.is("bought by ORN", (bought.orn, bought.sol, &bought.early), (units("13"), lamports("0.271"), &None));
    let by_sol = ai.buy_now("sol", "0.1", lamports("0.022"), lamports("0.1"))?;
    c.is("bought by SOL", (by_sol.orn, by_sol.sol, &by_sol.early), (units("4.545454545"), lamports("0.1"), &None));
    // The Market lets a buyer hold two parts of one order that aren't paid.
    let first = [bought.ids, by_sol.ids].concat();
    c.is("the first buys", stages(&wait_finished(buyer, &first, SWAP_LIMIT)), "done,done,done,done".into());
    let some = ai.buy_now("orn", "5", lamports("0.04"), lamports("0.1"))?;
    c.is(&format!("stopped at what was allowed ({:?})", some.early), (some.orn, some.sol, some.early.is_some()), (units("2.454545455"), lamports("0.054"), true));
    let none = ai.buy_now("orn", "5", lamports("0.04"), lamports("0.1"));
    c.is(&format!("an order that costs more than was allowed is left ({none:?})"), none.is_err(), true);
    let takes = [first, some.ids].concat();
    c.is("the buys", stages(&wait_finished(buyer, &takes, SWAP_LIMIT)), "done,done,done,done,done".into());

    let bids = [(3, "4", "0.1"), (4, "6", "0.12")];
    let mut orders = Vec::new();
    for (seller, orn, sol) in bids {
        orders.push(w.sellers[seller].buy_order(orn, sol)?);
    }
    for ((seller, ..), order) in bids.iter().zip(&orders) {
        opened(&w.sellers[*seller], order)?;
    }
    let (theirs, own) = (ai::bids(buyer.market(), &buyer.owner)?, ai::bids(buyer.market(), &w.sellers[3].owner)?);
    c.is("whose buy orders", (theirs.iter().filter(|b| b.mine).count(), own.iter().filter(|b| b.mine).count(), own.len()), (0, 1, 2));
    c.is("the best buy order", ai::best(buyer.market(), &buyer.owner, true), Ok(Some(lamports("0.025"))));
    c.is("the best but one's own", ai::best(buyer.market(), &w.sellers[3].owner, true), Ok(Some(lamports("0.02"))));
    c.is("a sale as it is asked", now("sell", "orn", "7", "0.02"), Ok(("sell_now 7 0.16 0.02".into(), orn("7"))));
    c.is("one that would get less than selling now", place("sell", "5", "0.025").is_err_and(|say| say.contains("Use trade_now")), true);
    // It traded at 0.02 to 0.022 just now. The Market lists a trade once it
    // knows SOL's price in dollars, which it asks Coinbase for.
    if ai::trades_at(buyer.market())?.is_some() {
        c.is("warned of a low price", now("sell", "orn", "5", "0.009").is_ok_and(|(act, _)| act.contains(" below 0.02")), true);
        c.is("warned of a high price", now("buy", "orn", "5", "0.04").is_ok_and(|(act, _)| act.contains(" above 0.02")), true);
    } else {
        c.note("NOT CHECKED: prices too far from recent trades, as the Market can't reach Coinbase here".into());
    }
    let none = ai.sell_now(units("5"), lamports("0.026"));
    c.is(&format!("nobody to sell to above the best ({none:?})"), none.is_err(), true);
    let sold = ai.sell_now(units("7"), lamports("0.02"))?;
    c.is("sold", (sold.orn, sold.sol, &sold.early), (units("7"), lamports("0.16"), &None));
    c.is("the sales", stages(&wait_finished(buyer, &sold.ids, SWAP_LIMIT)), "done,done".into());
    c.note(format!("ORN trades at {:?}", ai::trades_at(buyer.market())));

    // What is left of the second buy order comes back to its owner.
    let other = Alone::default();
    let theirs = w.sellers[4].trader(&other);
    for _ in 0..60 {
        if w.sellers[4].view(&orders[1]).is_some_and(|v| v.stage == "open" && v.orn_bought.as_deref() == Some("3")) {
            break;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    theirs.cancel(&orders[1])?;
    c.is("left of the second buy order", theirs.closed(&orders[1]), Ok(units("3")));
    let of = |sol: &str, orn: &str, sells: i128| (sells * lamports(sol) as i128, -sells * units(orn) as i128);
    let expect = [of("0.1", "5", 1), of("0.105", "5", 1), of("0.22", "10", 1), of("0.1", "4", -1), of("0.06", "3", -1), of("0.265", "13", -1)];
    c.balances(w, &before, &expect, &[1, 1, 3, 1, 2, 7]);
    Ok(())
}

// ---- Sell orders that lock their ORN ---------------------------------------------------------

/// 19: ORN leave the balance when they are listed and can't be sent; with the
/// seller's wallet closed, a buyer buys part of them and then the rest, and
/// the SOL is there when it opens again.
fn case_19(w: &mut World) {
    let mut checks = Checks::default();
    let ran = sells_while_closed(w, &mut checks);
    checks.record(w, "19 a sell order fills with the seller's wallet closed", ran);
}

fn sells_while_closed(w: &World, c: &mut Checks) -> Result<()> {
    let seller = &w.sellers[0];
    let fees = seller.ctx.profile.genesis.fee;
    let before = snapshot(&w.all());
    let free = seller.free();
    let most = money::most_listed(&fees, free.into());
    let shown = sellable(&seller.ctx.profile)?;
    c.is("what can be sold", (shown.free, shown.locked, shown.most), (money::show(free.into()), "0".into(), money::show(most.into())));
    c.is("more than that is refused", seller.post(&money::show((most + 1).into()).replace(',', ""), "40").is_err(), true);

    let started = Instant::now();
    let listed = free / 2;
    let id = offers::offer_id(seller.post(&money::show(listed.into()).replace(',', ""), "25")?);
    c.note(format!("listed in {} s", started.elapsed().as_secs()));
    let locks = listed + fees.reserve(listed);
    c.is("the ORN left the balance", (seller.free(), seller.locked()), (free - locks - fees.min, locks));
    seller.step()?;
    c.is("the order", seller.view(&id).map(|v| (v.stage, v.locked, v.needs_approval)), Some(("open", true, false)));

    // Listed ORN can't be sent.
    let client = seller.ctx.profile.client();
    client.follow();
    let sent = send::send_order_at(&client, &mut Signing::Here(seller.open()), fees, Kind::Payment, w.buyer.ctx.profile.address, seller.free() + 1, None);
    c.is(&format!("sending listed ORN is refused ({:?})", sent.as_ref().err()), sent.is_err(), true);

    seller.online.store(false, Ordering::Relaxed);
    drop(seller.stepping.lock().unwrap_or_else(|e| e.into_inner()));
    let sol = seller.sol_total();
    let offer = offers::offer_of(&id).unwrap_or_default();
    let started = Instant::now();
    let part = w.buyer.take(offer, "400", "locked-19")?.id;
    c.is("a part bought", stages(&wait_finished(&w.buyer, &[part], SWAP_LIMIT)), "done".into());
    c.note(format!("in {} s", started.elapsed().as_secs()));
    let (left, cost) = ask(w, &id).ok_or("the rest isn't on the board")?;
    c.is("the rest is for sale", left, listed - units("400"));
    let rest = w.buyer.take(offer, &money::show(left.into()).replace(',', ""), "locked-19b")?.id;
    c.is("the rest bought", stages(&wait_finished(&w.buyer, &[rest], SWAP_LIMIT)), "done".into());
    c.is("off the board", ask(w, &id), None);
    let paid = lamports("25");
    c.is(&format!("the SOL came with the wallet closed ({cost} for the rest)"), seller.sol_total() - sol, paid);

    seller.online.store(true, Ordering::Relaxed);
    w.settle(&[seller]);
    // The Market notes the trade some seconds after the buyer has the ORN:
    // until then the last part is still being paid.
    let shown = || seller.view(&id).map(|v| (v.stage, v.needs_approval));
    let opened = Instant::now();
    while shown() == Some(("paying", false)) && opened.elapsed() < Duration::from_secs(120) {
        std::thread::sleep(Duration::from_secs(1));
    }
    c.is("the order when it opens", shown(), Some(("done", false)));
    c.is("what its fees left over came back", seller.wait_locked(0, LEFT_OVER).is_some(), true);
    let sold = listed as i128;
    let expect = [(paid as i128, -sold), (0, 0), (0, 0), (0, 0), (0, 0), (-(paid as i128), sold)];
    c.balances(w, &before, &expect, &[1, 0, 0, 0, 0, 2]);
    Ok(())
}

/// 20: a cancelled order's ORN come back at once from the Market; one with a
/// part being bought gives the rest back and the part finishes; and with the
/// Market away the wallet withdraws them itself.
fn case_20(w: &mut World) {
    let mut checks = Checks::default();
    let ran = cancelled_orn_come_back(w, &mut checks);
    checks.record(w, "20 cancelled sell orders give their ORN back", ran);
}

fn cancelled_orn_come_back(w: &World, c: &mut Checks) -> Result<()> {
    let before = snapshot(&w.all());
    let seller = &w.sellers[0];
    let id = offers::offer_id(seller.post("100", "2")?);
    seller.cancel(&id)?;
    c.is("off the board", ask(w, &id), None);
    let back = seller.wait_locked(0, Duration::from_secs(60));
    c.is(&format!("the ORN came back ({back:?})"), back.is_some(), true);
    w.settle(&[seller]);
    c.is("the row went", seller.view(&id).map(|v| v.stage), None);

    // A part under way.
    let second = &w.sellers[1];
    let id = offers::offer_id(second.post("100", "2")?);
    let free = second.free();
    let part = w.buyer.take(offers::offer_of(&id).unwrap_or_default(), "30", "locked-20")?.id;
    second.cancel(&id)?;
    let mut back = false;
    for _ in 0..60 {
        back = second.free() >= free + units("69");
        if back {
            break;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    c.is("what nobody was buying came back", back, true);
    c.is("the part goes on", stages(&wait_finished(&w.buyer, &[part], SWAP_LIMIT)), "done".into());
    c.is("nothing stays locked", second.wait_locked(0, LEFT_OVER).is_some(), true);

    // The Market gone.
    let third = &w.sellers[2];
    let id = offers::offer_id(third.post("100", "2")?);
    let script = |name: &str| std::process::Command::new("bash").arg(format!("{}/{name}", var("E2E_DIR"))).arg(third.case.to_string()).status().is_ok_and(|s| s.success());
    c.is("the Market stopped", script("market-stop.sh"), true);
    c.is("cancelled all the same", third.cancel(&id), Ok(()));
    let started = Instant::now();
    let mut said = None;
    while started.elapsed() < Duration::from_secs(150) {
        said = third.view(&id).and_then(|v| v.stage_text);
        if said.as_deref() == Some("Cancelled. Your ORN come back within the hour.") {
            break;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    c.note(format!("withdrawn by the wallet after {} s", started.elapsed().as_secs()));
    c.is("the order says", said.as_deref(), Some("Cancelled. Your ORN come back within the hour."));
    let client = third.ctx.profile.client();
    client.follow();
    let sales = client.sales(&third.ctx.profile.address)?.sales;
    c.is("the network has it withdrawn", sales.iter().map(|(_, sale, _)| sale.withdrawn).collect::<Vec<_>>(), vec![true]);
    c.is("the Market started again", script("market-start.sh"), true);
    let expect = [(0, 0), (lamports("0.6") as i128, -(units("30") as i128)), (0, 0), (0, 0), (0, 0), (-(lamports("0.6") as i128), units("30") as i128)];
    c.balances(w, &before, &expect, &[0, 1, 0, 0, 0, 1]);
    Ok(())
}

/// 21: a new price keeps the ORN locked and is what a buyer pays; another
/// computer with the same wallet shows the order, and never locks for it.
fn case_21(w: &mut World) {
    let mut checks = Checks::default();
    let ran = repriced_and_sold(w, &mut checks);
    checks.record(w, "21 a new price for locked ORN, and a second computer", ran);
}

fn repriced_and_sold(w: &World, c: &mut Checks) -> Result<()> {
    let before = snapshot(&w.all());
    let seller = &w.sellers[0];
    let id = seller.post("50", "1")?;
    let (free, locked) = (seller.free(), seller.locked());
    let now = reprice_with(&seller.ctx, &seller.owner, id, lamports("1.5"), units("50"))?;
    c.is("the board", (ask(w, &offers::offer_id(id)), ask(w, &offers::offer_id(now))), (None, Some((units("50"), lamports("1.5")))));
    c.is("nothing was signed", (seller.free(), seller.locked()), (free, locked));
    let other = Arc::new(seller.second_device(&format!("{}-device2", seller.name)));
    let stop = Arc::new(AtomicBool::new(false));
    let loops = start_loops(std::slice::from_ref(&other), &stop);
    w.settle(&[seller, &other]);
    // One order on both, under the name it had from the start.
    for party in [&**seller, &*other] {
        let rows = party.sells();
        c.is(&format!("on {}", party.name), rows, vec![(offers::offer_id(id), "open", "50".to_string(), "1.5".to_string())]);
    }
    let taken = w.buyer.take(now, "50", "locked-21")?.id;
    let ended = stages(&wait_finished(&w.buyer, &[taken], SWAP_LIMIT));
    stop.store(true, Ordering::Relaxed);
    for l in loops {
        let _ = l.join();
    }
    c.is("bought at the new price", ended, "done".into());
    c.is("nothing stays locked", seller.wait_locked(0, LEFT_OVER).is_some(), true);
    let expect = [(lamports("1.5") as i128, -(units("50") as i128)), (0, 0), (0, 0), (0, 0), (0, 0), (-(lamports("1.5") as i128), units("50") as i128)];
    c.balances(w, &before, &expect, &[1, 0, 0, 0, 0, 1]);
    Ok(())
}

/// 22: the price changes between what a buyer was shown and their take: not
/// a lamport is paid, by whichever number they ask, and they can buy at the
/// new price once it is shown to them.
fn case_22(w: &mut World) {
    let mut checks = Checks::default();
    let ran = price_changed_before_the_take(w, &mut checks);
    checks.record(w, "22 a price that changes before the take is never paid", ran);
}

fn price_changed_before_the_take(w: &World, c: &mut Checks) -> Result<()> {
    let (seller, buyer) = (&w.sellers[0], &w.buyer);
    let id = seller.post("50", "1")?;
    w.settle(&[seller]);
    let before = snapshot(&w.all());
    let shown = buyer.plan("orn", "20")?;
    c.is("shown", part_cost(&shown), vec![(id, units("20"), lamports("0.4"))]);
    let now = reprice_with(&seller.ctx, &seller.owner, id, lamports("10"), units("50"))?;
    c.is("a new number", now == id, false);
    let had = (buyer.sol_total(), buyer.orn());
    // The number they were shown, the new one, and the new one as a wallet
    // that didn't look at the board again would ask for it.
    let part = &shown.parts[0];
    let refused = |said: Result<TakeStarted>| said.map(|t| t.id).err();
    c.is("the old number", refused(buyer.take_at(part.offer, &part.orn, lamports(&part.sol), "price-22")).is_some(), true);
    c.is("the new number at the old price", refused(buyer.take_at(now, &part.orn, lamports(&part.sol), "price-22b")), Some(offers::PRICE_CHANGED.into()));
    let blind = {
        let wallet = buyer.open();
        let agreed = offers::Agreed::shown(units(&part.orn), lamports(&part.sol));
        offers::take_offer(&buyer.ctx.env(), &buyer.owner, &buyer.ctx.profile.file, now, agreed, &solana::text(&buyer.own), lamports("0.5"), &|i| wallet.order_key(i))
    };
    c.is("the Market refuses it too", blind.map(|t| t.offer).err(), Some(offers::PRICE_CHANGED.into()));
    let asked = buyer.market().board_get("swaps/mine")?;
    c.is("nothing is held for them", asked["swaps"].as_array().map_or(0, |all| all.iter().filter(|i| i["offer"]["state"] != "closed").count()), 0);
    w.settle(&[seller, buyer]);
    c.is("nothing was paid, or is owed", (buyer.sol_total(), buyer.orn(), offers::owed(&buyer.ctx.profile.root, &buyer.owner, CLUSTER)), (had.0, had.1, 0));
    c.is("the board", ask(w, &offers::offer_id(now)), Some((units("50"), lamports("10"))));
    // Shown the new price, they buy.
    let (planned, taken, failed) = buyer.market_buy("orn", "5");
    c.is("shown now", (part_cost(&planned), failed), (vec![(now, units("5"), lamports("1"))], vec![]));
    c.is("bought at it", stages(&wait_finished(buyer, &taken, SWAP_LIMIT)), "done".into());
    let expect = [(lamports("1") as i128, -(units("5") as i128)), (0, 0), (0, 0), (0, 0), (0, 0), (-(lamports("1") as i128), units("5") as i128)];
    c.balances(w, &before, &expect, &[1, 0, 0, 0, 0, 1]);
    Ok(())
}

/// 23: a new price while a part is being bought: that part goes on at the
/// price it was taken at, the rest sells at the new one, and it is one order
/// for its seller from the first listing to the last sale.
fn case_23(w: &mut World) {
    let mut checks = Checks::default();
    let ran = repriced_while_a_part_sells(w, &mut checks);
    checks.record(w, "23 a new price while a part is being bought", ran);
}

fn repriced_while_a_part_sells(w: &World, c: &mut Checks) -> Result<()> {
    let (seller, buyer) = (&w.sellers[0], &w.buyer);
    let before = snapshot(&w.all());
    let first = seller.post("100", "2")?;
    w.settle(&[seller]);
    let locked = seller.locked();
    let part = buyer.take(first, "40", "price-23")?;
    let second = reprice_with(&seller.ctx, &seller.owner, first, lamports("1.8"), units("60"))?;
    let third = reprice_with(&seller.ctx, &seller.owner, second, lamports("2.4"), units("60"))?;
    w.settle(&[seller]);
    let rows = seller.sells();
    let order = (offers::offer_id(first), "open", "60".to_string(), "2.4".to_string());
    c.is(&format!("one order ({rows:?})"), rows.iter().filter(|row| row.1 == "open").collect::<Vec<_>>(), vec![&order]);
    c.is("the part goes on", stages(&wait_finished(buyer, std::slice::from_ref(&part.id), SWAP_LIMIT)), "done".into());
    w.settle(&[seller]);
    c.is("its price", buyer.view(&part.id).map(|v| (v.orn, v.sol)), Some(("40".into(), "0.8".into())));
    c.is("the board", ask(w, &offers::offer_id(third)), Some((units("60"), lamports("2.4"))));
    c.is("locked once", seller.locked() < locked, true);
    let (planned, taken, failed) = buyer.market_buy("orn", "60");
    c.is("the rest as shown", (part_cost(&planned), failed), (vec![(third, units("60"), lamports("2.4"))], vec![]));
    c.is("bought", stages(&wait_finished(buyer, &taken, SWAP_LIMIT)), "done".into());
    c.is("nothing stays locked", seller.wait_locked(0, LEFT_OVER).is_some(), true);
    w.settle(&[seller]);
    let rows = seller.sells();
    c.is(&format!("the order, sold ({rows:?})"), rows.contains(&(offers::offer_id(first), "done", "60".into(), "2.4".into())), true);
    c.is("and nothing else but the part", rows.len(), 2);
    let expect = [(lamports("3.2") as i128, -(units("100") as i128)), (0, 0), (0, 0), (0, 0), (0, 0), (-(lamports("3.2") as i128), units("100") as i128)];
    c.balances(w, &before, &expect, &[1, 0, 0, 0, 0, 2]);
    Ok(())
}

/// 24: in the week after locking starts, an old order whose ORN aren't locked
/// stays up beside a locked one of the same ORN, and both sell. Once the ORN
/// are all locked, the old one is off the board and nothing is wrong with it.
fn case_24(w: &mut World) {
    let mut checks = Checks::default();
    let ran = old_order_beside_a_locked_one(w, &mut checks);
    checks.record(w, "24 an old order beside a locked one", ran);
}

fn old_order_beside_a_locked_one(w: &World, c: &mut Checks) -> Result<()> {
    let (seller, buyer) = (&w.sellers[0], &w.buyer);
    let before = snapshot(&w.all());
    let old = seller.post_old("100", "2")?;
    let new = seller.post("100", "3")?;
    w.settle(&[seller]);
    let state = |id: i64| seller.view(&offers::offer_id(id)).map(|v| (v.stage, v.locked, v.problem, v.needs_approval));
    c.is("both are up", (state(old), state(new)), (Some(("open", false, None, false)), Some(("open", true, None, false))));
    let (planned, taken, failed) = buyer.market_buy("orn", "130");
    c.is("a buy of both", (part_cost(&planned), failed), (vec![(old, units("100"), lamports("2")), (new, units("30"), lamports("0.9"))], vec![]));
    c.is("bought", stages(&wait_finished(buyer, &taken, SWAP_LIMIT)), "done,done".into());
    // An old order of the ORN that are free, and then those locked.
    let free = seller.free();
    let old = seller.post_old(&money::show((free / 2).into()).replace(',', ""), "40")?;
    let most = money::most_listed(&seller.ctx.profile.genesis.fee, free.into());
    let all = seller.post(&money::show(most.into()).replace(',', ""), "120")?;
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(60) && ask(w, &offers::offer_id(old)).is_some() {
        std::thread::sleep(Duration::from_secs(2));
    }
    w.settle(&[seller]);
    c.is("only the locked one is on the board", (ask(w, &offers::offer_id(old)), ask(w, &offers::offer_id(all)).is_some()), (None, true));
    // Off the board, or taken down by the Market, which leaves no row when
    // the wallet hadn't looked at the board before: never a problem.
    let row = state(old);
    c.is(&format!("nothing is wrong with the old one ({row:?})"), matches!(row, None | Some(("open" | "cancelled", false, None, false))), true);
    if row.is_some_and(|row| row.0 == "open") {
        seller.cancel(&offers::offer_id(old))?;
    }
    for id in [new, all] {
        seller.cancel(&offers::offer_id(id))?;
    }
    w.settle(&[seller]);
    c.is("no order is left", seller.sells().iter().filter(|row| row.1 == "open").count(), 0);
    let expect = [(lamports("2.9") as i128, -(units("130") as i128)), (0, 0), (0, 0), (0, 0), (0, 0), (-(lamports("2.9") as i128), units("130") as i128)];
    c.balances(w, &before, &expect, &[2, 0, 0, 0, 0, 2]);
    Ok(())
}

/// 25: a seller who sells everything it has into a buy order, with nothing
/// left for the network's fee. Refused, and none of the buyer's SOL is held;
/// the most it can sell then goes through, down to its last ORN.
fn case_25(w: &mut World) {
    let mut checks = Checks::default();
    let ran = sells_everything(w, &mut checks);
    checks.record(w, "25 selling everything into a buy order", ran);
}

fn sells_everything(w: &World, c: &mut Checks) -> Result<()> {
    let (big, small, buyer) = (&w.sellers[0], &w.sellers[1], &w.buyer);
    let plain = |orn: u64| money::show(orn.into()).replace(',', "");
    // The balance and amount of a real sale that got stuck on 2026-12-31.
    let kept = units("131.507933248");
    {
        let _writer = payments::lock_profile(&small.ctx.profile.root)?;
        let client = small.ctx.profile.client();
        client.follow();
        let away = small.free() - kept - units("1");
        pay_orn(&client, small.open(), small.ctx.profile.genesis.fee, &w.sellers[4].owner, away);
    }
    c.is("the small seller's balance", small.free(), kept);
    let fees = big.ctx.profile.genesis.fee;
    let (all, most) = (big.free(), money::most(&fees, big.free().into()));
    let small_most = money::most(&fees, kept.into());
    c.note(format!("the big seller has {} and can sell {}, the small one {} and {}", plain(all), plain(most), plain(kept), plain(small_most)));
    let before = snapshot(&w.all());
    let total = most + small_most;
    let price = lamports("9.9");
    let order = buyer.buy_order(&plain(total), "9.9")?;
    if !wait_open(w, std::slice::from_ref(&order)) {
        return Err("the buy order never opened".into());
    }
    let (id, _, _) = bids(w).into_iter().find(|b| b.2 == buyer.owner).ok_or("the buy order is not on the book")?;
    let on_solana = || -> Result<(u64, u64, usize)> {
        let key = solana::address(book_offer(&buyer.ctx, id)?["order_pubkey"].as_str().unwrap_or_default()).map_err(|e| e.to_string())?;
        let held = buyer.ctx.sol.book(&exchange::book_program_id(CLUSTER)?, &key).map_err(|e| e.to_string())?.ok_or("no order on Solana")?;
        Ok((held.orn_left, held.lamports_left, held.parts.len()))
    };
    c.is("the order on Solana", on_solana()?, (total, price, 0));
    for (who, orn) in [(big, all), (small, units("131.5079")), (small, small_most + 1)] {
        let refused = who.sell_into(id, &plain(orn), "all").err().unwrap_or_default();
        c.is(&format!("{} ORN refused for the fee ({refused})", plain(orn)), refused.contains("the rest covers the network's fee"), true);
        c.is("no sale is kept", who.views.lock().unwrap().iter().filter(|v| v.id.starts_with("part-")).count(), 0);
    }
    std::thread::sleep(Duration::from_secs(20));
    c.is("none of the buyer's SOL is held", on_solana()?, (total, price, 0));
    let first = (price as u128 * small_most as u128 / total as u128) as u64;
    let sale = small.sell_into(id, &plain(small_most), "most-small")?;
    c.is("the small one's most is sold", stages(&wait_finished(small, &[sale], SWAP_LIMIT)), "done".into());
    let sale = big.sell_into(id, &plain(most), "most-big")?;
    c.is("the big one's most is sold", stages(&wait_finished(big, &[sale], SWAP_LIMIT)), "done".into());
    c.is("the order is filled", stages(&wait_finished(buyer, &[order], SWAP_LIMIT)), "done".into());
    c.note(format!("left over: {} and {} ORN", plain(big.free()), plain(small.free())));
    let expect = [((price - first) as i128, -(most as i128)), (first as i128, -(small_most as i128)), (0, 0), (0, 0), (0, 0), (-(price as i128), total as i128)];
    c.balances(w, &before, &expect, &[1, 1, 0, 0, 0, 2]);
    Ok(())
}

#[test]
#[ignore = "needs the local networks e2e/run.sh starts"]
fn exchange_end_to_end() {
    let wanted: Vec<usize> = var("E2E_CASES").split_whitespace().map(|c| c.parse().unwrap()).collect();
    let alice = Arc::new(Mutex::new(Wallet::open(Path::new(&var("E2E_ALICE")), None).unwrap()));
    let cases: [fn(&mut World); 25] =
        [case_1, case_2, case_3, case_4, case_5, case_6, case_7, case_8, case_9, case_10, case_11, case_12, case_13, case_14, case_15, case_16, case_17, case_18, case_19, case_20, case_21, case_22, case_23, case_24, case_25];
    log(format!("cases {wanted:?} side by side, each with its own Market, 5 sellers and a buyer"));
    let started = Instant::now();
    let runs: Vec<_> = wanted
        .iter()
        .map(|&n| {
            let (alice, case) = (alice.clone(), cases[n - 1]);
            std::thread::Builder::new()
                .name(format!("case-{n}"))
                .spawn(move || {
                    // Opening a wallet takes 64 MB for a moment, and these are
                    // 7 each: a few cases at a time, or it doesn't fit.
                    static MAKING: [Mutex<()>; 4] = [const { Mutex::new(()) }; 4];
                    let turn = MAKING[n % 4].lock().unwrap_or_else(|e| e.into_inner());
                    let mut world = World::new(n, &alice);
                    drop(turn);
                    let stop = Arc::new(AtomicBool::new(false));
                    let loops = start_loops(&world.all(), &stop);
                    std::thread::sleep(Duration::from_secs(5));
                    log(format!("== case {n} (set up after {}s)", started.elapsed().as_secs()));
                    case(&mut world);
                    stop.store(true, Ordering::Relaxed);
                    for l in loops {
                        let _ = l.join();
                    }
                    log(format!("== case {n} ended after {}s", started.elapsed().as_secs()));
                    world.results
                })
                .unwrap()
        })
        .collect();
    let mut results = Vec::new();
    for (n, run) in wanted.iter().zip(runs) {
        match run.join() {
            Ok(r) => results.extend(r),
            Err(e) => {
                let why = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                results.push(Outcome { case: Box::leak(format!("{n} (crashed)").into_boxed_str()), pass: false, detail: why })
            }
        }
    }
    println!("RESULTS ({} s)", started.elapsed().as_secs());
    for o in &results {
        println!("{} | {} | {}", if o.pass { "PASS" } else { "FAIL" }, o.case, o.detail);
    }
    println!("END RESULTS");
    assert!(results.iter().all(|o| o.pass));
}
