//! The exchange against a pretend Solana (a small JSON-RPC server in this
//! process) and a pretend Market. Nothing here touches a network.
use super::*;
use orien_net::keys::Wallet;
use orien_swap::swap::{LockState, Waiting};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

const SYSTEM: &str = "11111111111111111111111111111111";
const PROGRAM: [u8; 32] = [7; 32];

fn b58(key: &[u8; 32]) -> String {
    solana::text(key)
}

// ---- A pretend Solana --------------------------------------------------------

#[derive(Default)]
struct State {
    balances: HashMap<String, u64>,
    /// Program accounts: address -> (owner, data).
    accounts: HashMap<String, ([u8; 32], Vec<u8>)>,
    sent: Vec<Vec<u8>>,
    time: i64,
}

#[derive(Clone, Default)]
struct Chain(Arc<Mutex<State>>);

impl Chain {
    fn new() -> Chain {
        let chain = Chain::default();
        chain.0.lock().unwrap().time = 1_800_000_000;
        chain
    }

    fn pay(&self, to: &[u8; 32], lamports: u64) {
        *self.0.lock().unwrap().balances.entry(b58(to)).or_default() += lamports;
    }

    fn balance(&self, of: &[u8; 32]) -> u64 {
        self.0.lock().unwrap().balances.get(&b58(of)).copied().unwrap_or(0)
    }

    fn sent(&self) -> usize {
        self.0.lock().unwrap().sent.len()
    }

    fn set_book(&self, at: &[u8; 32], data: Vec<u8>) {
        self.0.lock().unwrap().accounts.insert(b58(at), (PROGRAM, data));
    }

    /// The same chain through a new connection, as after a restart: the
    /// services' short memory of answers is per address of the server.
    fn connect(&self) -> Solana {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let state = self.0.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let state = state.clone();
                std::thread::spawn(move || serve(stream, state));
            }
        });
        Solana::with(&[&url], None)
    }
}

fn serve(mut stream: std::net::TcpStream, state: Arc<Mutex<State>>) {
    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    let (head, mut body) = loop {
        let n = stream.read(&mut buf).unwrap_or(0);
        if n == 0 {
            return;
        }
        raw.extend_from_slice(&buf[..n]);
        if let Some(at) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break (String::from_utf8_lossy(&raw[..at]).to_string(), raw[at + 4..].to_vec());
        }
    };
    let length: usize = head
        .lines()
        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0)))
        .unwrap_or(0);
    while body.len() < length {
        let n = stream.read(&mut buf).unwrap_or(0);
        if n == 0 {
            break;
        }
        body.extend_from_slice(&buf[..n]);
    }
    let request: Value = serde_json::from_slice(&body).unwrap_or_default();
    let params = &request["params"];
    let mut state = state.lock().unwrap();
    let result = match request["method"].as_str().unwrap_or("") {
        "getBalance" => {
            let who = params[0].as_str().unwrap_or("");
            serde_json::json!({ "value": state.balances.get(who).copied().unwrap_or(0) })
        }
        "getMultipleAccounts" => {
            let values: Vec<_> = params[0]
                .as_array()
                .map(|all| {
                    all.iter()
                        .map(|who| match state.balances.get(who.as_str().unwrap_or("")).filter(|l| **l > 0) {
                            Some(lamports) => serde_json::json!({ "lamports": lamports, "owner": SYSTEM, "executable": false, "data": ["", "base64"] }),
                            None => Value::Null,
                        })
                        .collect()
                })
                .unwrap_or_default();
            serde_json::json!({ "value": values })
        }
        "getAccountInfo" => {
            use base64::Engine;
            let who = params[0].as_str().unwrap_or("");
            if let Some((owner, data)) = state.accounts.get(who) {
                serde_json::json!({ "value": { "lamports": 3_000_000u64, "owner": b58(owner), "executable": false,
                    "data": [base64::engine::general_purpose::STANDARD.encode(data), "base64"] } })
            } else if let Some(lamports) = state.balances.get(who).filter(|l| **l > 0) {
                serde_json::json!({ "value": { "lamports": lamports, "owner": SYSTEM, "executable": false, "data": ["", "base64"] } })
            } else {
                serde_json::json!({ "value": null })
            }
        }
        "getSlot" => serde_json::json!(100),
        "getBlockTime" => serde_json::json!(state.time),
        "getMinimumBalanceForRentExemption" => serde_json::json!(if params[0].as_u64() == Some(0) { 890_880u64 } else { 4_500_000u64 }),
        "getLatestBlockhash" => serde_json::json!({ "value": { "blockhash": b58(&[9; 32]), "lastValidBlockHeight": 1000 } }),
        "getSignatureStatuses" => serde_json::json!({ "value": [{ "confirmationStatus": "finalized", "err": null }] }),
        "sendTransaction" => {
            use base64::Engine;
            let tx = base64::engine::general_purpose::STANDARD.decode(params[0].as_str().unwrap_or("")).unwrap_or_default();
            apply(&mut state, &tx);
            let sig = solana::signature_of(&tx);
            state.sent.push(tx);
            serde_json::json!(sig)
        }
        other => panic!("the pretend Solana does not know {other}"),
    };
    let reply = serde_json::json!({ "jsonrpc": "2.0", "id": 1, "result": result }).to_string();
    let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len());
}

/// Moves the lamports of any plain System transfers in a legacy transaction.
fn apply(state: &mut State, tx: &[u8]) {
    let signers = tx[0] as usize;
    let m = &tx[1 + 64 * signers..];
    let keys = m[3] as usize;
    let key = |i: usize| -> [u8; 32] { m[4 + 32 * i..4 + 32 * i + 32].try_into().unwrap() };
    let mut at = 4 + 32 * keys + 32;
    let instructions = m[at] as usize;
    at += 1;
    // The fee payer (the first key) pays Solana's fee.
    let payer = b58(&key(0));
    let paid = state.balances.entry(payer).or_default();
    *paid = paid.saturating_sub(FEE);
    for _ in 0..instructions {
        let program = key(m[at] as usize);
        let accounts = m[at + 1] as usize;
        let indexes: Vec<usize> = m[at + 2..at + 2 + accounts].iter().map(|i| *i as usize).collect();
        at += 2 + accounts;
        let length = m[at] as usize;
        let data = &m[at + 1..at + 1 + length];
        at += 1 + length;
        if b58(&program) == SYSTEM && data.len() == 12 && data[..4] == 2u32.to_le_bytes() {
            let lamports = u64::from_le_bytes(data[4..12].try_into().unwrap());
            let (from, to) = (b58(&key(indexes[0])), b58(&key(indexes[1])));
            let have = state.balances.entry(from).or_default();
            *have = have.checked_sub(lamports).expect("a transfer of SOL that isn't there");
            *state.balances.entry(to).or_default() += lamports;
        }
    }
}

// ---- A pretend Market and Orien ------------------------------------------------

#[derive(Default)]
struct FakeMarket {
    registered: Mutex<Vec<(String, usize)>>,
    reports: Mutex<Vec<(i64, u64)>>,
    /// What `reserve_book_part` answers with.
    part: Mutex<Value>,
    mine: Mutex<Value>,
    /// Registering fails this many times first.
    fail_register: Mutex<u32>,
    /// The listing each registration named.
    register_listing: Mutex<Vec<Option<i64>>>,
    /// Registering is refused with this.
    refuse_register: Mutex<Option<String>>,
    /// Sell orders posted: (orn, lamports, payout, wallet).
    posted: Mutex<Vec<(u64, u64, String, String)>>,
    /// Posting fails with this (before or after it reached the Market, see `post_lands`).
    post_fail: Mutex<Option<String>>,
    post_lands: Mutex<bool>,
    withdrawn: Mutex<Vec<i64>>,
    /// What `my_listings` answers with.
    listings: Mutex<Value>,
    refreshed: Mutex<u32>,
}

impl Market for FakeMarket {
    fn register_book_order(&self, order_pubkey: &str, secrets: &[String], listing: Option<i64>) -> Result<i64> {
        self.register_listing.lock().unwrap().push(listing);
        let mut fail = self.fail_register.lock().unwrap();
        if *fail > 0 {
            *fail -= 1;
            return Err("The Market can't be reached.".into());
        }
        if let Some(refusal) = self.refuse_register.lock().unwrap().clone() {
            return Err(refusal);
        }
        let mut all = self.registered.lock().unwrap();
        // The Market gives the same number to the same order asked twice.
        if let Some(at) = all.iter().position(|(pk, _)| pk == order_pubkey) {
            return Ok(41 + at as i64);
        }
        all.push((order_pubkey.to_string(), secrets.len()));
        Ok(40 + all.len() as i64)
    }
    fn post_listing(&self, orn: u64, lamports: u64, payout: &str, wallet: &str) -> Result<i64> {
        if *self.post_lands.lock().unwrap() || self.post_fail.lock().unwrap().is_none() {
            self.posted.lock().unwrap().push((orn, lamports, payout.to_string(), wallet.to_string()));
        }
        if let Some(error) = self.post_fail.lock().unwrap().clone() {
            return Err(error);
        }
        Ok(200 + self.posted.lock().unwrap().len() as i64)
    }
    fn withdraw_listing(&self, id: i64) -> Result<()> {
        self.withdrawn.lock().unwrap().push(id);
        Ok(())
    }
    fn my_listings(&self) -> Result<Value> {
        Ok(self.listings.lock().unwrap().clone())
    }
    fn refresh_listings(&self) -> Result<()> {
        *self.refreshed.lock().unwrap() += 1;
        Ok(())
    }
    fn my_book_orders(&self) -> Result<Value> {
        Ok(self.mine.lock().unwrap().clone())
    }
    fn reserve_book_part(&self, _id: i64, _seller_sol: &str, _wallet: &str, _orn: u64) -> Result<Value> {
        Ok(self.part.lock().unwrap().clone())
    }
    fn report_book_fill(&self, part: i64, _lock_from: &str, lock_seq: u64) -> Result<Value> {
        self.reports.lock().unwrap().push((part, lock_seq));
        Ok(Value::Null)
    }
}

struct FakeOrien {
    me: Hash32,
    /// Whether this one may sign (the app approved).
    signs: bool,
    locks: Mutex<Vec<u64>>,
}

impl FakeOrien {
    fn new(signs: bool) -> FakeOrien {
        FakeOrien { me: Hash32([5; 32]), signs, locks: Mutex::new(Vec::new()) }
    }
}

impl Orien for FakeOrien {
    fn network(&self) -> String {
        "test".into()
    }
    fn me(&self) -> Hash32 {
        self.me
    }
    fn epoch(&self) -> anyhow::Result<u64> {
        Ok(10)
    }
    fn latest_epoch(&self) -> anyhow::Result<u64> {
        Ok(10)
    }
    fn epoch_seconds(&self) -> u64 {
        3600
    }
    fn next_seq(&self) -> anyhow::Result<u64> {
        Ok(7)
    }
    fn proven(&self, lock: &LockRef) -> anyhow::Result<LockState> {
        if self.locks.lock().unwrap().contains(&lock.seq) {
            // The lock is there, as the part's own.
            return Ok(LockState { epoch: 10, waiting: Some(Waiting { to: Hash32([0xab; 32]), amount: ORN, hash: [0x33; 32], until: 14 }), secret: None });
        }
        anyhow::bail!("the validators have not proven the locked ORN yet")
    }
    fn lock(&self, seq: u64, _to: &Hash32, _amount: u64, _hash: [u8; 32], _until: u64) -> anyhow::Result<LockRef> {
        if !self.signs {
            anyhow::bail!(APPROVAL);
        }
        self.locks.lock().unwrap().push(seq);
        Ok(LockRef { from: self.me, seq })
    }
    fn claim(&self, _lock: &LockRef, _payee: &Hash32, _amount: u64, _secret: [u8; 32]) -> anyhow::Result<()> {
        Ok(())
    }
    fn still_waiting(&self, _lock: &LockRef) -> anyhow::Result<Option<bool>> {
        Ok(Some(true))
    }
}

// ---- Helpers ---------------------------------------------------------------------

const ORN: u64 = 5_000_000_000;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orien-exchange-test-{}-{name}-{}", std::process::id(), now()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn wallet(dir: &Path) -> Wallet {
    Wallet::create(&dir.join("test.wallet")).unwrap()
}

/// The program id the tests pretend `orien-book` has.
fn program() -> String {
    b58(&PROGRAM)
}

fn env<'a>(dir: &'a Path, sol: &'a Solana, market: &'a dyn Market) -> Env<'a> {
    // Safe: the tests run in one process and only ever set this one value.
    unsafe { std::env::set_var("ORIEN_BOOK_PROGRAM", program()) };
    Env { dir, sol, cluster: "mainnet", market }
}

fn buy(env: &Env, w: &Wallet, owner: &str, refund: &[u8; 32], chain: &Chain) -> String {
    chain.pay(refund, 1_000_000_000);
    let keys = |i| w.order_key(i);
    create_buy_order(
        env,
        &NewBuy {
            owner,
            wallet_file: Path::new("test.wallet"),
            orn: ORN,
            lamports: 100_000_000,
            refund: &b58(refund),
            filler: &b58(&[3; 32]),
            order_key: &keys,
            authority: w.solana_secret(),
            listing: None,
        },
    )
    .unwrap()
}

/// A book account as orien-book writes it, with these terms and parts.
fn book_bytes(order: &KeptOrder, orn_left: u64, parts: &[(u8, u8, [u8; 32], [u8; 32], u64, u64, i64)]) -> Vec<u8> {
    let mut d = vec![0u8; BOOK_LEN as usize];
    d[0] = 1;
    d[1..33].copy_from_slice(&order.hash);
    d[33..65].copy_from_slice(&solana::address(&order.buyer_sol).unwrap());
    d[65..97].copy_from_slice(&solana::address(order.authority_key.as_ref().map_or(&order.buyer_sol, |_| &order.buyer_sol)).unwrap());
    d[97..129].copy_from_slice(&[3; 32]);
    d[129..161].copy_from_slice(&Hash32::from_str(&order.buyer_orien).map_or([0xab; 32], |h| h.0));
    d[161..169].copy_from_slice(&order.orn.to_le_bytes());
    d[169..177].copy_from_slice(&order.lamports.to_le_bytes());
    d[177..185].copy_from_slice(&1_900_000_000i64.to_le_bytes());
    d[185..193].copy_from_slice(&3600i64.to_le_bytes());
    d[193..201].copy_from_slice(&MIN_PART.to_le_bytes());
    d[201..209].copy_from_slice(&orn_left.to_le_bytes());
    d[209..217].copy_from_slice(&((order.lamports as u128 * orn_left as u128 / order.orn as u128) as u64).to_le_bytes());
    let mut used = 0u64;
    for (slot, (_, index, hash, seller, orn, lamports, deadline)) in parts.iter().enumerate() {
        used |= 1 << index;
        let at = 225 + slot * 90;
        d[at] = 1;
        d[at + 1] = *index;
        d[at + 2..at + 34].copy_from_slice(hash);
        d[at + 34..at + 66].copy_from_slice(seller);
        d[at + 66..at + 74].copy_from_slice(&orn.to_le_bytes());
        d[at + 74..at + 82].copy_from_slice(&lamports.to_le_bytes());
        d[at + 82..at + 90].copy_from_slice(&deadline.to_le_bytes());
    }
    d[217..225].copy_from_slice(&used.to_le_bytes());
    d
}

fn only(dir: &Path) -> KeptOrder {
    let all = load(dir);
    assert_eq!(all.len(), 1);
    all.into_iter().next().unwrap()
}

// ---- Keys ------------------------------------------------------------------------

#[test]
fn a_buy_orders_keys_come_from_the_recovery_phrase_and_never_repeat() {
    let dir = folder("keys");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let first = buy(&env, &w, &owner, &[1; 32], &chain);
    let second = buy(&env, &w, &owner, &[1; 32], &chain);
    assert_ne!(first, second);
    let orders = load(&dir);
    assert_eq!(orders[0].key_index, Some(0));
    assert_eq!(orders[1].key_index, Some(1));
    // Every key is exactly what the phrase makes of that order's number.
    for order in &orders {
        let derived = derive(w.order_key(order.key_index.unwrap()));
        assert_eq!(order.one_time.as_deref(), Some(hex::encode(derived.one_time).as_str()));
        assert_eq!(order.order_key.as_deref(), Some(hex::encode(derived.order).as_str()));
        assert_eq!(order.secret, Some(derived.seed));
    }
    // Lose both files: the same wallet makes the same keys again.
    fs::remove_file(file(&dir)).unwrap();
    fs::remove_file(journal(&dir)).unwrap();
    let again = derive(w.order_key(1));
    assert_eq!(hex::encode(again.one_time), orders[1].one_time.clone().unwrap());
}

#[test]
fn a_lost_list_never_makes_a_number_come_up_twice() {
    let dir = folder("numbers");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let w = wallet(&dir);
    let owner = w.address().to_string();
    buy(&env, &w, &owner, &[1; 32], &chain);
    // Someone paid order 0's address, then both files were lost.
    chain.pay(&Keypair::from_secret(&w.order_key(0)).pubkey(), 5_000_000);
    fs::remove_file(file(&dir)).unwrap();
    fs::remove_file(journal(&dir)).unwrap();
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    buy(&env, &w, &owner, &[1; 32], &chain);
    assert_eq!(only(&dir).key_index, Some(1), "order 0's address holds SOL, so it is not reused");
}

// ---- Crashes -----------------------------------------------------------------------

/// The app is killed after an order is saved and before it was ever opened:
/// whoever paid it still gets the order opened on restart.
#[test]
fn a_crash_between_saving_and_opening_is_picked_up_where_it_stopped() {
    let dir = folder("kill-open");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let orien = FakeOrien::new(false);
    {
        let sol = chain.connect();
        let env = env(&dir, &sol, &market);
        buy(&env, &w, &owner, &[1; 32], &chain);
    } // killed here: saved, nothing more
    let order = only(&dir);
    assert_eq!(order.stage, OrderStage::Funding);
    let one_time = hex_key(&order);
    chain.pay(&one_time, order.to_pay);

    // Restarted: a fresh connection, the file as it was left.
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &orien, &owner, Path::new("test.wallet")).unwrap();
    let order = only(&dir);
    assert_eq!(order.stage, OrderStage::Opening, "{:?}", order.problem);
    assert_eq!(chain.sent(), 1, "the open was sent once");

    // Killed again right here (the open landed; nothing else was saved)...
    let landed = book_bytes(&order, ORN, &[]);
    chain.set_book(&solana::address(&order.order_pubkey).unwrap(), landed);
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &orien, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::Registering);
    step_all(&env, &orien, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::Open);
    assert_eq!(market.registered.lock().unwrap().len(), 1);
    assert_eq!(market.registered.lock().unwrap()[0].1, 64, "all 64 secrets");
    assert_eq!(chain.sent(), 2, "the open was not sent again; the second is the sweep of what was left");
}

/// Killed after the open was sent but before it was saved: the order is
/// still Funding in the file, and the next step finds it already open.
#[test]
fn a_crash_after_the_open_was_sent_does_not_open_it_twice() {
    let dir = folder("kill-sent");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let orien = FakeOrien::new(false);
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    buy(&env, &w, &owner, &[1; 32], &chain);
    let order = only(&dir);
    chain.pay(&hex_key(&order), order.to_pay);
    chain.set_book(&solana::address(&order.order_pubkey).unwrap(), book_bytes(&order, ORN, &[]));
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &orien, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::Registering);
    assert_eq!(chain.sent(), 0);
}

/// The Market answered the registration and the answer was lost: the order
/// is taken from the Market's own list, not registered twice.
#[test]
fn registering_again_after_a_crash_finds_the_marked_order() {
    let dir = folder("kill-registered");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let orien = FakeOrien::new(false);
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    buy(&env, &w, &owner, &[1; 32], &chain);
    change(&dir, |all| {
        all[0].stage = OrderStage::Registering;
        Ok(())
    })
    .unwrap();
    let order = only(&dir);
    chain.set_book(&solana::address(&order.order_pubkey).unwrap(), book_bytes(&order, ORN, &[]));
    *market.fail_register.lock().unwrap() = 1;
    *market.mine.lock().unwrap() = serde_json::json!({ "orders": [{ "id": 77, "order_pubkey": order.order_pubkey, "state": "open" }], "parts": [] });
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &orien, &owner, Path::new("test.wallet")).unwrap();
    let order = only(&dir);
    assert_eq!(order.stage, OrderStage::Open);
    assert_eq!(order.server_id, Some(77));
}

fn hex_key(order: &KeptOrder) -> [u8; 32] {
    Keypair::from_secret(&hex::decode(order.one_time.as_ref().unwrap()).unwrap().try_into().unwrap()).pubkey()
}

// ---- Getting SOL back ----------------------------------------------------------------

/// The list is gone, but the journal is not: the SOL at the address goes back.
#[test]
fn rescue_returns_sol_when_only_the_journal_is_left() {
    let dir = folder("rescue");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    buy(&env, &w, &owner, &[1; 32], &chain);
    let order = only(&dir);
    chain.pay(&hex_key(&order), 300_000_000);
    fs::remove_file(file(&dir)).unwrap();
    let before = chain.balance(&[1; 32]);
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    assert_eq!(rescue_now(&env), 300_000_000 - FEE);
    assert_eq!(chain.balance(&[1; 32]), before + 300_000_000 - FEE);
    assert_eq!(chain.balance(&hex_key(&order)), 0);
}

/// Both files gone: the recovery phrase alone finds it.
#[test]
fn find_my_funds_needs_nothing_but_the_wallet() {
    let dir = folder("find");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let keys = |i| w.order_key(i);
    chain.pay(&Keypair::from_secret(&w.order_key(37)).pubkey(), 200_000_000);
    chain.pay(&Keypair::from_secret(&w.order_key(90)).pubkey(), 100_000_000);
    chain.pay(&Keypair::from_secret(&w.order_key(SCAN + 5)).pubkey(), 100_000_000); // beyond the scan
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let refund = [4u8; 32];
    chain.pay(&refund, 1);
    // No file tells where to send it, and none was given.
    assert_eq!(find_funds(&env, &owner, &keys, SCAN, None).unwrap_err(), "refund: needed");
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    let found = find_funds(&env, &owner, &keys, SCAN, Some(&b58(&refund))).unwrap();
    assert_eq!(found.scanned, 200);
    assert_eq!(found.found_sol, show_sol(300_000_000));
    assert_eq!(found.returned_sol, show_sol(300_000_000 - 2 * FEE));
    assert_eq!(found.to.as_deref(), Some(b58(&refund).as_str()));
    assert_eq!(chain.balance(&refund), 1 + 300_000_000 - 2 * FEE);
    assert_eq!(chain.balance(&Keypair::from_secret(&w.order_key(37)).pubkey()), 0);
    // Nothing left to find the second time.
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    assert_eq!(find_funds(&env, &owner, &keys, SCAN, Some(&b58(&refund))).unwrap().returned_sol, "0");
}

/// An order still being paid keeps its SOL: the scan must not take it back mid-order.
#[test]
fn find_my_funds_leaves_an_order_that_is_still_being_paid() {
    let dir = folder("find-busy");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    buy(&env, &w, &owner, &[1; 32], &chain);
    let order = only(&dir);
    chain.pay(&hex_key(&order), 50_000_000);
    let keys = |i| w.order_key(i);
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    let found = find_funds(&env, &owner, &keys, 10, None).unwrap();
    assert_eq!(found.returned_sol, "0");
    assert_eq!(chain.balance(&hex_key(&order)), 50_000_000);
}

// ---- The list ----------------------------------------------------------------------------

/// Many things changing the list at once: none is lost to another's old copy.
#[test]
fn the_list_is_never_written_over_by_an_old_copy() {
    let dir = folder("list");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let orien = FakeOrien::new(false);
    let wallet_ref = &w;
    std::thread::scope(|scope| {
        for n in 0..6u8 {
            let (env, orien, chain, owner) = (&env, &orien, &chain, &owner);
            scope.spawn(move || {
                buy(env, wallet_ref, owner, &[10 + n; 32], chain);
                step_all(env, orien, owner, Path::new("test.wallet")).unwrap();
            });
        }
    });
    let all = load(&dir);
    assert_eq!(all.len(), 6);
    let mut indexes: Vec<u32> = all.iter().map(|o| o.key_index.unwrap()).collect();
    indexes.sort();
    assert_eq!(indexes, vec![0, 1, 2, 3, 4, 5], "six orders, six different keys");
    assert_eq!(journaled(&dir).len(), 6, "and every key is in the journal");
}

/// A file written by 1.x loads, with its random keys, and is the wallet's by its file.
#[test]
fn an_order_list_from_1x_still_loads() {
    let dir = folder("old");
    let old = serde_json::json!([{
        "id": "aa", "role": "Buyer", "stage": "Open", "cluster": "mainnet", "program": "x", "order_pubkey": "x",
        "orn": 1, "lamports": 1, "hash": vec![0u8; 32], "buyer_orien": "me", "buyer_sol": "x", "expiry": 0,
        "max_fill_window": 0, "created": 0, "wallet": "/w/main.wallet", "one_time": "00", "book": true
    }]);
    fs::write(file(&dir), old.to_string()).unwrap();
    let all = load(&dir);
    assert_eq!(all.len(), 1);
    assert!(all[0].belongs_to("someone", Path::new("/w/main.wallet")));
    assert!(!all[0].belongs_to("someone", Path::new("/w/other.wallet")));
    assert!(all[0].belongs_to("me", Path::new("/w/other.wallet")), "a buyer's own address also claims it");
}

#[test]
fn the_view_never_carries_a_key() {
    let dir = folder("view");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let w = wallet(&dir);
    buy(&env, &w, &w.address().to_string(), &[1; 32], &chain);
    let order = only(&dir);
    let shown = serde_json::to_string(&view(&order)).unwrap();
    for secret in [order.one_time.clone().unwrap(), order.order_key.clone().unwrap(), order.authority_key.clone().unwrap(), hex::encode(order.secret.unwrap())] {
        assert!(!shown.contains(&secret));
    }
    assert!(shown.contains("\"stage\":\"pay\""));
    assert!(shown.contains("solana:"));
}

// ---- Selling -------------------------------------------------------------------------------

#[test]
fn a_part_is_sold_from_reserving_to_done_and_waits_for_approval_when_it_must() {
    let dir = folder("sell");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    // A buy order (someone else's) open on Solana.
    let buyer_orien = Hash32([0xab; 32]).to_string();
    let book_key = [21u8; 32];
    let seller_pay = [22u8; 32];
    chain.pay(&seller_pay, 1);
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let sample = {
        let mut o = serde_json::from_value::<KeptOrder>(serde_json::json!({
            "id": "x", "role": "Buyer", "stage": "Open", "cluster": "mainnet", "program": "x", "order_pubkey": "x",
            "orn": ORN, "lamports": 100_000_000u64, "hash": vec![0x11u8; 32], "buyer_orien": buyer_orien,
            "buyer_sol": b58(&[1; 32]), "expiry": 0, "max_fill_window": 3600, "created": 0 })).unwrap();
        o.book = true;
        o
    };
    chain.pay(&[1; 32], 1);
    chain.set_book(&book_key, book_bytes(&sample, ORN, &[]));
    let part_hash = [0x33u8; 32];
    *market.part.lock().unwrap() = serde_json::json!({ "id": 9, "hash": hex::encode(part_hash), "lamports": 50_000_000u64, "index": 4 });

    let approving = FakeOrien::new(false);
    let id = fill_book_order(&env, &approving, &owner, Path::new("test.wallet"), 12, &b58(&book_key), ORN / 2, &buyer_orien, Some("Ada".into()), &b58(&seller_pay)).unwrap();
    assert_eq!(id, "part-9");
    assert_eq!(only(&dir).stage, OrderStage::Reserving);

    // The part appears on Solana, finalized, with time left.
    let seller_key = solana::address(&b58(&seller_pay)).unwrap();
    chain.set_book(
        &book_key,
        book_bytes(&sample, ORN / 2, &[(0, 4, part_hash, seller_key, ORN / 2, 50_000_000, 1_800_000_000 + 7200)]),
    );
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    // Without approval it stops before locking a single ORN, and says so.
    step_all(&env, &approving, &owner, Path::new("test.wallet")).unwrap();
    let held = only(&dir);
    assert_eq!(held.stage, OrderStage::LockingOrn);
    assert_eq!(held.problem.as_deref(), Some(APPROVAL));
    assert!(view(&held).needs_approval);
    assert!(approving.locks.lock().unwrap().is_empty());

    // Approved: locks once, reports it.
    let signing = FakeOrien::new(true);
    step_all(&env, &signing, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::ReportingFill);
    assert_eq!(signing.locks.lock().unwrap().len(), 1);
    step_all(&env, &signing, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(market.reports.lock().unwrap().as_slice(), &[(9, 7)]);
    assert!(only(&dir).reported);

    // The part leaves Solana and the Market says it settled.
    chain.set_book(&book_key, book_bytes(&sample, ORN / 2, &[]));
    *market.mine.lock().unwrap() = serde_json::json!({ "orders": [], "parts": [{ "id": 9, "state": "done" }] });
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &signing, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::Done);
    assert_eq!(signing.locks.lock().unwrap().len(), 1, "never locked twice");
}

#[test]
fn a_part_whose_time_is_nearly_up_is_never_locked() {
    let dir = folder("sell-late");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let buyer_orien = Hash32([0xab; 32]).to_string();
    let book_key = [31u8; 32];
    let seller_pay = [32u8; 32];
    chain.pay(&seller_pay, 1);
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let sample = serde_json::from_value::<KeptOrder>(serde_json::json!({
        "id": "x", "role": "Buyer", "stage": "Open", "cluster": "mainnet", "program": "x", "order_pubkey": "x",
        "orn": ORN, "lamports": 100_000_000u64, "hash": vec![0x11u8; 32], "buyer_orien": buyer_orien,
        "buyer_sol": b58(&[1; 32]), "expiry": 0, "max_fill_window": 3600, "created": 0, "book": true })).unwrap();
    chain.pay(&[1; 32], 1);
    chain.set_book(&book_key, book_bytes(&sample, ORN, &[]));
    let part_hash = [0x44u8; 32];
    *market.part.lock().unwrap() = serde_json::json!({ "id": 3, "hash": hex::encode(part_hash), "lamports": 50_000_000u64, "index": 1 });
    let orien = FakeOrien::new(true);
    fill_book_order(&env, &orien, &owner, Path::new("test.wallet"), 12, &b58(&book_key), ORN / 2, &buyer_orien, None, &b58(&seller_pay)).unwrap();
    chain.set_book(&book_key, book_bytes(&sample, ORN / 2, &[(0, 1, part_hash, seller_pay, ORN / 2, 50_000_000, 1_800_000_000 + 600)]));
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &orien, &owner, Path::new("test.wallet")).unwrap();
    assert!(matches!(only(&dir).stage, OrderStage::Cancelled { .. }));
    assert!(orien.locks.lock().unwrap().is_empty());
}

#[test]
fn a_buy_order_that_is_cancelled_while_unpaid_leaves_nothing_behind() {
    let dir = folder("cancel");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let id = buy(&env, &w, &owner, &[1; 32], &chain);
    cancel_buy_order(&env, &id).unwrap();
    let order = only(&dir);
    assert!(matches!(order.stage, OrderStage::Cancelled { .. }));
    // SOL sent after it was cancelled goes back to the buyer on the next step.
    chain.pay(&hex_key(&order), 40_000_000);
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    // A cancelled, unswept order is still looked after (it is not "finished").
    step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    assert!(only(&dir).swept);
    assert_eq!(chain.balance(&hex_key(&order)), 0);
}

#[test]
fn the_background_scan_runs_when_due_returns_the_sol_and_tells_once() {
    let dir = folder("autoscan");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let keys = |i| w.order_key(i);
    let refund = [1u8; 32];
    chain.pay(&refund, 1_000_000_000);
    // Nothing stranded: quiet, and it is not asked again for hours.
    assert!(auto_scan(&env, &owner, &keys, Some(&b58(&refund)), true).unwrap().is_none());
    assert!(take_recovered(&dir, &owner).is_none());
    // SOL lands at an old address (index 7) after a lost list.
    chain.pay(&Keypair::from_secret(&w.order_key(7)).pubkey(), 40_000_000);
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    // Too soon: left alone.
    assert!(auto_scan(&env, &owner, &keys, Some(&b58(&refund)), false).unwrap().is_none());
    assert_eq!(chain.balance(&Keypair::from_secret(&w.order_key(7)).pubkey()), 40_000_000);
    // Unlocked again (first since unlock): found and sent back.
    let found = auto_scan(&env, &owner, &keys, Some(&b58(&refund)), true).unwrap().unwrap();
    assert_eq!(found.returned_sol, show_sol(40_000_000 - FEE));
    assert_eq!(chain.balance(&refund), 1_000_000_000 + 40_000_000 - FEE);
    // Told once.
    let told = take_recovered(&dir, &owner).unwrap();
    assert_eq!(told.sol, show_sol(40_000_000 - FEE));
    assert!(take_recovered(&dir, &owner).is_none());
}

#[test]
fn a_scan_stops_after_a_run_of_empty_addresses() {
    let dir = folder("scangap");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let keys = |i| w.order_key(i);
    // Far past the gap: not looked at (a scan of 300 stops after the first hundred).
    chain.pay(&Keypair::from_secret(&w.order_key(250)).pubkey(), 40_000_000);
    let found = find_funds(&env, &owner, &keys, SCAN, Some(&b58(&[1; 32]))).unwrap();
    assert_eq!(found.scanned, 100);
    assert_eq!(found.returned_sol, "0");
    // Within reach of the last address in use: found.
    chain.pay(&Keypair::from_secret(&w.order_key(120)).pubkey(), 40_000_000);
    chain.pay(&Keypair::from_secret(&w.order_key(90)).pubkey(), 40_000_000);
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    let found = find_funds(&env, &owner, &keys, SCAN, Some(&b58(&[1; 32]))).unwrap();
    assert!(found.scanned >= 200, "{}", found.scanned);
    assert_eq!(found.returned_sol, show_sol(2 * (40_000_000 - FEE)));
}

#[test]
fn amounts_are_read_and_shown_exactly() {
    assert_eq!(read_sol("0.15").unwrap(), 150_000_000);
    assert_eq!(read_sol("2").unwrap(), 2_000_000_000);
    assert!(read_sol("0.0000000001").is_err());
    assert!(read_sol("abc").is_err());
    assert_eq!(show_sol(150_000_000), "0.15");
    assert_eq!(show_sol(2_000_000_000), "2");
}

// ---- Standing sell orders and buying from them --------------------------------------

fn ask(id: i64, orn: u64, lamports: u64) -> Ask {
    Ask { id, orn, lamports, mine: false, offline: false }
}

const ONE: u64 = 1_000_000_000;
const SOLS: u64 = LAMPORTS_PER_SOL;

#[test]
fn a_buy_takes_the_cheapest_asks_first_and_respects_every_rule_of_the_market() {
    // Prices per ORN, in SOL: a 0.002, b 0.001, c 0.003, d 0.0005 (offline), e 0.0001 (mine).
    let mut asks = vec![ask(1, 100 * ONE, SOLS / 5), ask(2, 100 * ONE, SOLS / 10), ask(3, 100 * ONE, 3 * SOLS / 10), ask(4, 100 * ONE, SOLS / 20), ask(5, 100 * ONE, SOLS / 100)];
    asks[3].offline = true;
    asks[4].mine = true;
    // 150 ORN: all 100 of the cheapest (b), then 50 of a.
    let plan = plan_buy(&asks, Budget::Orn(150 * ONE), None);
    assert_eq!(plan.takes, vec![Take { ask: 2, orn: 100 * ONE, lamports: SOLS / 10 }, Take { ask: 1, orn: 50 * ONE, lamports: SOLS / 10 }]);
    assert_eq!((plan.rest_orn, plan.unfilled), (0, 0));
    // 0.15 SOL: all of b (0.1), then 0.05 SOL of a (25 ORN).
    let plan = plan_buy(&asks, Budget::Sol(150_000_000), None);
    assert_eq!(plan.takes, vec![Take { ask: 2, orn: 100 * ONE, lamports: SOLS / 10 }, Take { ask: 1, orn: 25 * ONE, lamports: 50_000_000 }]);
    // Asking for more than the book has leaves the rest unfilled, and a market buy rests nothing.
    let plan = plan_buy(&asks, Budget::Orn(1000 * ONE), None);
    assert_eq!(plan.takes.len(), 3);
    assert_eq!((plan.rest_orn, plan.unfilled), (0, 700 * ONE));
    // Leaving under 0.01 SOL of an ask is never done: of a 0.1 SOL ask, 99.5 ORN of 100 would leave 0.0005.
    let plan = plan_buy(&[ask(1, 100 * ONE, SOLS / 10)], Budget::Orn(995 * ONE / 10), None);
    assert_eq!(plan.takes.len(), 1);
    let (orn, paid) = (plan.takes[0].orn, plan.takes[0].lamports);
    assert!(orn < 995 * ONE / 10 && SOLS / 10 - paid >= MIN_PART && paid >= MIN_PART, "{orn} {paid}");
    // Under 0.01 SOL of an ask is never taken.
    assert!(plan_buy(&[ask(1, 100 * ONE, SOLS / 10)], Budget::Sol(MIN_PART - 1), None).takes.is_empty());
    // No more than five asks a click, none of them more than a buy order may be.
    let many: Vec<Ask> = (1..=8).map(|i| ask(i, 10 * ONE, SOLS / 10 + i as u64)).collect();
    assert_eq!(plan_buy(&many, Budget::Orn(80 * ONE), None).takes.len(), MAX_TAKES);
    let big = plan_buy(&[ask(1, 1000 * ONE, 20 * SOLS)], Budget::Orn(1000 * ONE), None);
    assert_eq!(big.takes.len(), 1);
    assert!(big.takes[0].lamports <= MAX_ORDER_LAMPORTS);
}

#[test]
fn a_limit_buy_takes_asks_at_or_below_its_price_and_rests_the_remainder() {
    let asks = vec![ask(1, 100 * ONE, SOLS / 10), ask(2, 100 * ONE, SOLS / 5), ask(3, 100 * ONE, SOLS / 2)];
    // Limit 0.0015 SOL per ORN: only the first (0.001); 150 ORN wanted, 50 rest at the limit.
    let limit = Limit { lamports: 1_500_000, orn: ONE };
    let plan = plan_buy(&asks, Budget::Orn(150 * ONE), Some(limit));
    assert_eq!(plan.takes, vec![Take { ask: 1, orn: 100 * ONE, lamports: SOLS / 10 }]);
    assert_eq!((plan.rest_orn, plan.rest_lamports, plan.unfilled), (50 * ONE, 75_000_000, 0));
    // Exactly at the limit counts.
    let plan = plan_buy(&asks, Budget::Orn(100 * ONE), Some(Limit { lamports: 1_000_000, orn: ONE }));
    assert_eq!((plan.takes.len(), plan.rest_orn), (1, 0));
    // By SOL: 0.2 SOL, 0.1 spent on the ask, 0.1 rests as 66.6.. ORN at 0.0015.
    let plan = plan_buy(&asks, Budget::Sol(SOLS / 5), Some(limit));
    assert_eq!(plan.takes.len(), 1);
    assert_eq!(plan.rest_lamports, SOLS / 10);
    assert_eq!(plan.rest_orn, (SOLS / 10) * ONE / 1_500_000);
    // Nothing at that price: it all rests, as a normal buy order.
    let plan = plan_buy(&asks, Budget::Orn(200 * ONE), Some(Limit { lamports: 100_000, orn: ONE }));
    assert_eq!((plan.takes.len(), plan.rest_orn, plan.rest_lamports), (0, 200 * ONE, 20_000_000));
    // A rest under 0.01 SOL is not placed.
    let plan = plan_buy(&asks, Budget::Orn(ONE / 10), Some(Limit { lamports: 100_000, orn: ONE }));
    assert_eq!((plan.rest_orn, plan.unfilled), (0, ONE / 10));
}

/// A buy order placed as a take from sell order `listing`.
fn take(env: &Env, w: &Wallet, owner: &str, refund: &[u8; 32], chain: &Chain, listing: Option<i64>) -> String {
    chain.pay(refund, 1_000_000_000);
    let keys = |i| w.order_key(i);
    create_buy_order(
        env,
        &NewBuy {
            owner,
            wallet_file: Path::new("test.wallet"),
            orn: ORN / 2,
            lamports: 50_000_000,
            refund: &b58(refund),
            filler: &b58(&[3; 32]),
            order_key: &keys,
            authority: w.solana_secret(),
            listing,
        },
    )
    .unwrap()
}

#[test]
fn takes_are_orders_with_derived_keys_a_journal_and_the_listing_they_came_from() {
    let dir = folder("take-keys");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let w = wallet(&dir);
    let owner = w.address().to_string();
    take(&env, &w, &owner, &[1; 32], &chain, Some(5));
    take(&env, &w, &owner, &[1; 32], &chain, Some(6));
    take(&env, &w, &owner, &[1; 32], &chain, None);
    let orders = load(&dir);
    assert_eq!(orders.iter().map(|o| o.listing).collect::<Vec<_>>(), vec![Some(5), Some(6), None]);
    assert_eq!(orders.iter().map(|o| o.key_index).collect::<Vec<_>>(), vec![Some(0), Some(1), Some(2)]);
    // Not random: every key is what the phrase makes of that order's number, so a lost file loses nothing.
    for order in &orders {
        let derived = derive(w.order_key(order.key_index.unwrap()));
        assert_eq!(order.one_time.as_deref(), Some(hex::encode(derived.one_time).as_str()));
        assert_eq!(order.order_key.as_deref(), Some(hex::encode(derived.order).as_str()));
    }
    // And each key was journaled before its order was listed.
    let journal = fs::read_to_string(journal(&dir)).unwrap();
    assert_eq!(journal.lines().count(), 3);
    // An old reader of the list still loads it (new fields are optional).
    let mut text: Value = serde_json::from_slice(&fs::read(file(&dir)).unwrap()).unwrap();
    for order in text.as_array_mut().unwrap() {
        order.as_object_mut().unwrap().remove("listing");
        order.as_object_mut().unwrap().remove("refused");
    }
    fs::write(file(&dir), serde_json::to_vec(&text).unwrap()).unwrap();
    assert_eq!(load(&dir).len(), 3);
}

/// An order of this wallet that is open on Solana and waiting to be registered.
fn registering(dir: &Path, chain: &Chain, market: &FakeMarket, listing: Option<i64>) -> (Wallet, String, KeptOrder) {
    let w = wallet(dir);
    let owner = w.address().to_string();
    let sol = chain.connect();
    let env = env(dir, &sol, market);
    take(&env, &w, &owner, &[1; 32], chain, listing);
    change(dir, |all| {
        all[0].stage = OrderStage::Registering;
        Ok(())
    })
    .unwrap();
    let order = only(dir);
    chain.set_book(&solana::address(&order.order_pubkey).unwrap(), book_bytes(&order, ORN / 2, &[]));
    (w, owner, order)
}

#[test]
fn a_take_registers_with_its_listing_and_a_crash_in_the_middle_registers_nothing_twice() {
    let dir = folder("take-kill");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let (_w, owner, order) = registering(&dir, &chain, &market, Some(5));
    let orien = FakeOrien::new(false);
    let list = file(&dir);
    let snapshot = fs::read(&list).unwrap();
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &orien, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::Open);
    let first = only(&dir).server_id;
    // The wallet is killed before that was saved: the list is as it was.
    fs::write(&list, snapshot).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::Registering);
    step_all(&env, &orien, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::Open);
    assert_eq!(only(&dir).server_id, first, "the Market's same order, not a second one");
    assert_eq!(market.registered.lock().unwrap().len(), 1);
    assert_eq!(market.register_listing.lock().unwrap().as_slice(), &[Some(5), Some(5)]);
    assert_eq!(order.listing, Some(5));
}

#[test]
fn a_take_the_market_refuses_is_cancelled_and_the_sol_goes_back_with_the_reason() {
    let dir = folder("take-refused");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let (_w, owner, order) = registering(&dir, &chain, &market, Some(5));
    *market.refuse_register.lock().unwrap() = Some("listing: the seller's Orien Wallet isn't open right now. Try again later".into());
    let orien = FakeOrien::new(false);
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &orien, &owner, Path::new("test.wallet")).unwrap();
    // The cancel went to Solana; the order is closing, not open to anyone.
    assert_eq!(only(&dir).stage, OrderStage::Cancelling);
    assert!(chain.sent() >= 1);
    // Solana shows it closed: cancelled, saying why.
    chain.0.lock().unwrap().accounts.remove(&order.order_pubkey);
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &orien, &owner, Path::new("test.wallet")).unwrap();
    let done = only(&dir);
    match &done.stage {
        OrderStage::Cancelled { why } => assert!(why.contains("isn't open right now") && why.contains("SOL returned"), "{why}"),
        other => panic!("{other:?}"),
    }
    // A plain network failure is not a refusal: it is tried again.
    let dir = folder("take-network");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let (_w, owner, _) = registering(&dir, &chain, &market, Some(5));
    *market.fail_register.lock().unwrap() = 1;
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &orien, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::Registering);
    assert_eq!(only(&dir).problem.as_deref(), Some("The Market can't be reached."));
    step_all(&env, &orien, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::Open);
}

#[test]
fn a_take_the_market_gave_up_on_is_cancelled_when_the_answer_was_lost() {
    let dir = folder("take-gave-up");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let (_w, owner, order) = registering(&dir, &chain, &market, Some(5));
    *market.fail_register.lock().unwrap() = 1;
    *market.mine.lock().unwrap() = serde_json::json!({ "orders": [{ "id": 77, "order_pubkey": order.order_pubkey, "state": "cancelled" }], "parts": [] });
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::Cancelling, "never adopted as an open order");
}

fn payable(chain: &Chain, key: &[u8; 32]) -> String {
    chain.pay(key, 1);
    b58(key)
}

#[test]
fn posting_a_sell_order_moves_nothing_and_is_recorded_before_the_market_is_asked() {
    let dir = folder("post");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let payout = payable(&chain, &[22; 32]);
    // Too small, or a bad address: refused before anything is written.
    assert!(post_listing(&env, "me", 10 * ONE, MIN_PART - 1, &payout, "aa").is_err());
    assert!(post_listing(&env, "me", 10 * ONE, SOLS, "nope", "aa").is_err());
    assert!(load_listings(&dir).is_empty() && market.posted.lock().unwrap().is_empty());
    // Posted: kept with the Market's number; no transaction, no lock.
    let listing = post_listing(&env, "me", 10 * ONE, SOLS, &payout, "aa").unwrap();
    assert_eq!((listing.state, listing.server_id), (ListingState::Open, Some(201)));
    assert_eq!(chain.sent(), 0);
    assert_eq!(market.posted.lock().unwrap().as_slice(), &[(10 * ONE, SOLS, payout.clone(), "aa".to_string())]);
    // A refusal (not signed in, not verified) keeps nothing.
    *market.post_fail.lock().unwrap() = Some("Verify this wallet on your Orien Network profile before offering a swap from it.".into());
    assert!(post_listing(&env, "me", 10 * ONE, SOLS, &payout, "aa").is_err());
    assert_eq!(load_listings(&dir).len(), 1);
    // The answer lost on the way: it is kept, and found again by what it says.
    *market.post_fail.lock().unwrap() = Some("Orien Network can't be reached. Check your internet connection.".into());
    *market.post_lands.lock().unwrap() = true;
    assert!(post_listing(&env, "me", 3 * ONE, SOLS / 2, &payout, "aa").is_err());
    let lost = load_listings(&dir).into_iter().find(|l| l.orn == 3 * ONE).unwrap();
    assert_eq!((lost.state, lost.server_id), (ListingState::Posting, None));
    *market.listings.lock().unwrap() = serde_json::json!({ "swaps": [
        { "selling": true, "payout": payout, "offer": { "id": 333, "orn": 3 * ONE, "lamports": SOLS / 2, "state": "open", "book": true, "paused": false, "seller_online": false } },
        { "selling": true, "payout": payout, "offer": { "id": 201, "orn": 10 * ONE, "lamports": SOLS, "state": "open", "book": true, "paused": true, "seller_online": true } },
    ] });
    let seen = reconcile(&env, "me").unwrap();
    let found = load_listings(&dir).into_iter().find(|l| l.orn == 3 * ONE).unwrap();
    assert_eq!((found.state, found.server_id), (ListingState::Open, Some(333)));
    let views = listing_views(&dir, "me", "mainnet", &seen);
    let by_orn = |orn: &str| views.iter().find(|v| v.orn == orn).unwrap();
    assert_eq!((by_orn("3").state, by_orn("3").offline), ("open", true), "the seller-offline marker");
    assert_eq!(by_orn("10").state, "paused", "a lapsed part took it off the book");
    // Withdrawn: the Market is told, nothing else is needed.
    withdraw_listing(&env, &found.id).unwrap();
    assert_eq!(market.withdrawn.lock().unwrap().as_slice(), &[333]);
    assert_eq!(load_listings(&dir).into_iter().find(|l| l.id == found.id).unwrap().state, ListingState::Withdrawn);
}

#[test]
fn sell_orders_are_never_written_over_by_an_old_copy() {
    let dir = folder("post-threads");
    let handles: Vec<_> = (0..8)
        .map(|n| {
            let dir = dir.clone();
            std::thread::spawn(move || {
                listings::change_listings(&dir, |all| {
                    std::thread::sleep(Duration::from_millis(5));
                    all.push(Listing { id: format!("l{n}"), owner: "me".into(), cluster: "mainnet".into(), server_id: Some(n), orn: 1, lamports: 1, payout: "p".into(), wallet: "w".into(), created: 0, state: ListingState::Open, why: None });
                    Ok(())
                })
                .unwrap();
                // And the orders list shares the lock: neither loses the other's change.
                change(&dir, |_| Ok(())).unwrap();
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(load_listings(&dir).len(), 8);
}

/// A listing of this wallet's, a buyer's order open on Solana, and a part of it reserved for this seller.
struct Sale {
    dir: PathBuf,
    chain: Chain,
    market: FakeMarket,
    owner: String,
    payout: String,
    part_hash: [u8; 32],
    sample: KeptOrder,
    book_key: [u8; 32],
    seller: [u8; 32],
}

fn sale(name: &str) -> Sale {
    let dir = folder(name);
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let seller = [22u8; 32];
    let payout = payable(&chain, &seller);
    let buyer_orien = Hash32([0xab; 32]).to_string();
    let sample = serde_json::from_value::<KeptOrder>(serde_json::json!({
        "id": "x", "role": "Buyer", "stage": "Open", "cluster": "mainnet", "program": "x", "order_pubkey": "x",
        "orn": ORN / 2, "lamports": 50_000_000u64, "hash": vec![0x11u8; 32], "buyer_orien": buyer_orien,
        "buyer_sol": b58(&[1; 32]), "expiry": 0, "max_fill_window": 3600, "created": 0, "book": true })).unwrap();
    chain.pay(&[1; 32], 1);
    let book_key = [21u8; 32];
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    // 5 ORN for 0.1 SOL, up on the book.
    post_listing(&env, &owner, ORN, 100_000_000, &payout, &owner).unwrap();
    Sale { dir, chain, market, owner, payout, part_hash: [0x33; 32], sample, book_key, seller }
}

impl Sale {
    /// The Market reserved a part (the whole of a 2.5 ORN buy order for 0.05 SOL) from listing 201.
    fn reserved(&self, listing: i64, orn: u64, lamports: u64, payout: &str) {
        *self.market.mine.lock().unwrap() = serde_json::json!({ "orders": [], "parts": [{
            "id": 9, "order": 12, "index": 4, "hash": hex::encode(self.part_hash), "seller_sol": payout, "orn": orn, "lamports": lamports,
            "state": "reserved", "listing": listing, "order_pubkey": b58(&self.book_key), "buyer_orien": self.sample.buyer_orien, "buyer_name": "Ada" }] });
    }
    fn on_chain(&self, deadline: i64) {
        self.chain.set_book(&self.book_key, book_bytes(&self.sample, 0, &[(0, 4, self.part_hash, self.seller, ORN / 2, 50_000_000, deadline)]));
    }
    fn step(&self, orien: &FakeOrien) -> Vec<KeptOrder> {
        let sol = self.chain.connect();
        let env = Env { dir: &self.dir, sol: &sol, cluster: "mainnet", market: &self.market };
        step_all(&env, orien, &self.owner, Path::new("test.wallet")).unwrap()
    }
}

#[test]
fn a_part_bought_from_my_sell_order_waits_for_my_approval_and_is_never_locked_without_it() {
    let sale = sale("adopt");
    sale.on_chain(1_800_000_000 + 3600);
    sale.reserved(201, ORN / 2, 50_000_000, &sale.payout);
    // Background stepping adopts it and stops at the approval, with nothing locked.
    let background = FakeOrien::new(false);
    let all = sale.step(&background);
    let part = all.iter().find(|o| o.id == "part-9").expect("adopted");
    assert_eq!((part.role, part.listing, part.stage.clone()), (OrderRole::Seller, Some(201), OrderStage::LockingOrn));
    assert_eq!(part.problem.as_deref(), Some(APPROVAL));
    assert!(view(part).needs_approval && view(part).listing == Some(201));
    assert_eq!(part.seller_sol.as_deref(), Some(sale.payout.as_str()));
    assert!(background.locks.lock().unwrap().is_empty(), "background stepping never signs");
    // Stepping again adopts nothing new.
    sale.step(&background);
    assert_eq!(load(&sale.dir).len(), 1);
    // The person approves (Finish): one lock, reported once.
    let signing = FakeOrien::new(true);
    sale.step(&signing);
    assert_eq!(only(&sale.dir).stage, OrderStage::ReportingFill);
    sale.step(&signing);
    sale.step(&signing);
    assert_eq!(signing.locks.lock().unwrap().len(), 1, "locked once");
    assert_eq!(sale.market.reports.lock().unwrap().as_slice(), &[(9, 7)]);
    // Settled by the Market.
    sale.chain.set_book(&sale.book_key, book_bytes(&sale.sample, 0, &[]));
    *sale.market.mine.lock().unwrap() = serde_json::json!({ "orders": [], "parts": [{ "id": 9, "state": "done", "listing": 201 }] });
    sale.step(&signing);
    assert_eq!(only(&sale.dir).stage, OrderStage::Done);
    assert_eq!(signing.locks.lock().unwrap().len(), 1);
}

#[test]
fn only_parts_that_my_own_records_explain_are_taken_up() {
    let sale = sale("adopt-not");
    sale.on_chain(1_800_000_000 + 3600);
    let background = FakeOrien::new(false);
    let other = payable(&sale.chain, &[77; 32]);
    // Paid to someone else's address; cheaper than my price; from a sell order that isn't mine;
    // more ORN than I offered; not reserved any more.
    sale.reserved(201, ORN / 2, 50_000_000, &other);
    sale.step(&background);
    sale.reserved(201, ORN / 2, 49_000_000, &sale.payout);
    sale.step(&background);
    sale.reserved(999, ORN / 2, 50_000_000, &sale.payout);
    sale.step(&background);
    sale.reserved(201, 2 * ORN, 400_000_000, &sale.payout);
    sale.step(&background);
    let mut mine = sale.market.mine.lock().unwrap().clone();
    mine["parts"][0]["listing"] = serde_json::json!(201);
    mine["parts"][0]["orn"] = serde_json::json!(ORN / 2);
    mine["parts"][0]["lamports"] = serde_json::json!(50_000_000u64);
    mine["parts"][0]["state"] = serde_json::json!("released");
    *sale.market.mine.lock().unwrap() = mine;
    sale.step(&background);
    assert!(load(&sale.dir).is_empty(), "nothing taken up: {:?}", load(&sale.dir).iter().map(|o| &o.id).collect::<Vec<_>>());
    // Better than my price is fine.
    sale.reserved(201, ORN / 2, 51_000_000, &sale.payout);
    sale.step(&background);
    assert_eq!(load(&sale.dir).len(), 1);
}

#[test]
fn a_part_the_seller_never_locks_lapses_and_nothing_is_locked_late() {
    let sale = sale("adopt-lapse");
    sale.reserved(201, ORN / 2, 50_000_000, &sale.payout);
    // Reserved with 20 minutes left: too late to lock safely, so it is given up on, never locked.
    sale.on_chain(1_800_000_000 + 1200);
    let signing = FakeOrien::new(true);
    sale.step(&signing);
    assert!(matches!(only(&sale.dir).stage, OrderStage::Cancelled { .. }));
    assert!(signing.locks.lock().unwrap().is_empty());
    // A part that left Solana unlocked (released after its deadline) is a lapse too.
    let sale = self::sale("adopt-lapse2");
    sale.on_chain(1_800_000_000 + 3600);
    sale.reserved(201, ORN / 2, 50_000_000, &sale.payout);
    let background = FakeOrien::new(false);
    sale.step(&background);
    let mut data = book_bytes(&sale.sample, ORN / 2, &[]);
    data[217..225].copy_from_slice(&(1u64 << 4).to_le_bytes());
    sale.chain.set_book(&sale.book_key, data);
    let mut mine = sale.market.mine.lock().unwrap().clone();
    mine["parts"][0]["state"] = serde_json::json!("released");
    *sale.market.mine.lock().unwrap() = mine;
    sale.step(&background);
    match &only(&sale.dir).stage {
        OrderStage::Cancelled { why } => assert!(why.contains("lapsed"), "{why}"),
        other => panic!("{other:?}"),
    }
    assert!(background.locks.lock().unwrap().is_empty());
}

// ---- Live on Solana devnet (by hand) -------------------------------------------------
//
//   ORIEN_DEVNET_FUNDER=~/.config/orien/solana-devnet.json \
//     cargo test --bin orien-wallet exchange::tests::devnet -- --ignored --nocapture
//
// Every key the run uses is made fresh (a throwaway wallet, filler, refund
// address and sellers); the funder only pays them devnet SOL (the public
// faucet is closed) and gets what is left back. The Market is played here by
// a filler key that sends the same `fill` and `claim` transactions it does.

use orien_swap::book::Secrets as LiveSecrets;
use std::thread::sleep;
use std::time::Duration;

fn live_send(sol: &Solana, payer: &Keypair, ixs: &[solana::Instruction]) -> std::result::Result<String, String> {
    let tx = solana::transaction(payer, &[], ixs, sol.blockhash().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let sig = sol.send(&tx).map_err(|e| e.to_string())?;
    for _ in 0..90 {
        if let Ok(Some(Landed::Finalized)) = sol.landed(&sig) {
            return Ok(sig);
        }
        sleep(Duration::from_secs(1));
    }
    Err(format!("{sig} did not finalize"))
}

#[derive(Default)]
struct LiveState {
    /// (Market number, account, secrets, cancelled by the buyer)
    orders: Vec<(i64, String, Vec<[u8; 32]>, bool)>,
    /// (part number, order account, index, seller, state)
    parts: Vec<(i64, String, u8, Pubkey, &'static str)>,
    /// (number, orn, lamports, payout, wallet): sell orders posted.
    listings: Vec<(i64, u64, u64, String, String)>,
    /// Parts the Market reserved out of a sell order: (part, listing, order number, order account, index).
    taken: Vec<(i64, i64, i64, String, u8)>,
}

struct Live<'a> {
    sol: &'a Solana,
    program: Pubkey,
    filler: Keypair,
    window: Mutex<i64>,
    state: Mutex<LiveState>,
}

impl Live<'_> {
    fn book(&self, order: &str) -> Option<orien_swap::book::BookAccount> {
        self.sol.book(&self.program, &solana::address(order).unwrap()).ok().flatten()
    }
    fn cancelled(&self, order: &str) {
        for o in self.state.lock().unwrap().orders.iter_mut().filter(|o| o.1 == order) {
            o.3 = true;
        }
    }
    /// Gives a lapsed part back, as the Market's settle loop does.
    fn release(&self, order: &str, index: u8) {
        for _ in 0..30 {
            if let Some(slot) = self.book(order).and_then(|a| a.parts.iter().find(|p| p.index == index).map(|p| p.slot)) {
                live_send(self.sol, &self.filler, &[books::release(&self.program, &solana::address(order).unwrap(), slot)]).unwrap();
                for p in self.state.lock().unwrap().parts.iter_mut().filter(|p| p.1 == order && p.2 == index) {
                    p.4 = "released";
                }
                return;
            }
            sleep(Duration::from_secs(2));
        }
        panic!("no part {index} to release");
    }
}

impl Market for Live<'_> {
    fn post_listing(&self, orn: u64, lamports: u64, payout: &str, wallet: &str) -> Result<i64> {
        let mut state = self.state.lock().unwrap();
        let id = 900 + state.listings.len() as i64;
        state.listings.push((id, orn, lamports, payout.to_string(), wallet.to_string()));
        Ok(id)
    }
    fn withdraw_listing(&self, id: i64) -> Result<()> {
        self.state.lock().unwrap().listings.retain(|l| l.0 != id);
        Ok(())
    }
    fn my_listings(&self) -> Result<Value> {
        let state = self.state.lock().unwrap();
        let swaps: Vec<Value> = state
            .listings
            .iter()
            .map(|l| serde_json::json!({ "selling": true, "payout": l.3, "offer": { "id": l.0, "orn": l.1, "lamports": l.2, "state": "open", "book": true, "paused": false, "seller_online": true } }))
            .collect();
        Ok(serde_json::json!({ "swaps": swaps }))
    }
    fn refresh_listings(&self) -> Result<()> {
        Ok(())
    }
    fn register_book_order(&self, order_pubkey: &str, secrets: &[String], listing: Option<i64>) -> Result<i64> {
        let secrets = secrets.iter().map(|s| hex::decode(s).unwrap().try_into().unwrap()).collect();
        let id = {
            let mut state = self.state.lock().unwrap();
            if let Some(known) = state.orders.iter().find(|o| o.1 == order_pubkey) {
                return Ok(known.0);
            }
            let id = 100 + state.orders.len() as i64;
            state.orders.push((id, order_pubkey.to_string(), secrets, false));
            id
        };
        // Bought from a sell order: the Market takes the ORN from it and reserves
        // the whole order, on Solana, for that sell order's seller.
        if let Some(listing) = listing {
            let (payout, wallet) = {
                let state = self.state.lock().unwrap();
                let l = state.listings.iter().find(|l| l.0 == listing).ok_or("listing: that sell order is gone")?;
                (l.3.clone(), l.4.clone())
            };
            let acct = self.book(order_pubkey).ok_or("listing: that order is not on Solana")?;
            let part = self.reserve_book_part(id, &payout, &wallet, acct.terms.orn_total).inspect_err(|e| eprintln!("  the Market could not reserve the take: {e}"))?;
            let mut state = self.state.lock().unwrap();
            state.listings.retain(|l| l.0 != listing);
            state.taken.push((part["id"].as_i64().unwrap(), listing, id, order_pubkey.to_string(), part["index"].as_u64().unwrap() as u8));
        }
        Ok(id)
    }
    fn my_book_orders(&self) -> Result<Value> {
        let state = self.state.lock().unwrap();
        let orders: Vec<Value> = state
            .orders
            .iter()
            .map(|(id, pk, _, cancelled)| {
                let open = self.book(pk).is_some();
                let word = if open { "open" } else if *cancelled { "cancelled" } else { "done" };
                serde_json::json!({ "id": id, "order_pubkey": pk, "state": word })
            })
            .collect();
        let parts: Vec<Value> = state
            .parts
            .iter()
            .map(|p| {
                let mut part = serde_json::json!({ "id": p.0, "state": p.4 });
                if let Some(t) = state.taken.iter().find(|t| t.0 == p.0) {
                    // As the Market tells the seller of a part bought from their sell order.
                    let acct = self.book(&p.1);
                    let secrets = &state.orders.iter().find(|o| o.1 == p.1).unwrap().2;
                    let tree = LiveSecrets::from_secrets(secrets).unwrap();
                    let payout = state.listings.iter().find(|l| l.0 == t.1).map(|l| l.3.clone());
                    part["listing"] = t.1.into();
                    part["order"] = t.2.into();
                    part["index"] = p.2.into();
                    part["hash"] = hex::encode(tree.hash(p.2 as usize)).into();
                    part["order_pubkey"] = p.1.clone().into();
                    part["seller_sol"] = solana::text(&p.3).into();
                    if let Some(acct) = acct {
                        part["buyer_orien"] = hex::encode(acct.terms.buyer_orien).into();
                        part["orn"] = acct.terms.orn_total.into();
                        part["lamports"] = acct.terms.lamports_total.into();
                    }
                    let _ = payout;
                }
                part
            })
            .collect();
        Ok(serde_json::json!({ "orders": orders, "parts": parts }))
    }
    fn reserve_book_part(&self, id: i64, seller_sol: &str, _wallet: &str, orn: u64) -> Result<Value> {
        let (pk, secrets) = {
            let state = self.state.lock().unwrap();
            let o = state.orders.iter().find(|o| o.0 == id).ok_or("no such order")?;
            (o.1.clone(), o.2.clone())
        };
        let order = solana::address(&pk).unwrap();
        let acct = self.book(&pk).ok_or("that order is closed")?;
        let index = (0..64u8).find(|i| acct.used & (1 << i) == 0).ok_or("no free secret")?;
        let share = acct.share(orn).ok_or("no share")?;
        let tree = LiveSecrets::from_secrets(&secrets).unwrap();
        let seller = solana::address(seller_sol).unwrap();
        let window = *self.window.lock().unwrap();
        let fill = books::fill(&self.program, &order, &self.filler.pubkey(), index as usize, &tree.hash(index as usize), &tree.proof(index as usize), &seller, orn, window);
        live_send(self.sol, &self.filler, &[fill])?;
        let mut state = self.state.lock().unwrap();
        let part = 500 + state.parts.len() as i64;
        state.parts.push((part, pk, index, seller, "reserved"));
        Ok(serde_json::json!({ "id": part, "hash": hex::encode(tree.hash(index as usize)), "lamports": share, "index": index }))
    }
    fn report_book_fill(&self, part: i64, _lock_from: &str, _lock_seq: u64) -> Result<Value> {
        let (pk, index, seller) = {
            let state = self.state.lock().unwrap();
            let p = state.parts.iter().find(|p| p.0 == part).ok_or("no such part")?;
            (p.1.clone(), p.2, p.3)
        };
        let secret = self.state.lock().unwrap().orders.iter().find(|o| o.1 == pk).map(|o| o.2[index as usize]).unwrap();
        for _ in 0..30 {
            if let Some(acct) = self.book(&pk) {
                if let Some(slot) = acct.parts.iter().find(|p| p.index == index).map(|p| p.slot) {
                    let claim = books::claim(&self.program, &solana::address(&pk).unwrap(), slot, &seller, &acct.terms.buyer, &secret);
                    live_send(self.sol, &self.filler, &[claim])?;
                    for p in self.state.lock().unwrap().parts.iter_mut().filter(|p| p.0 == part) {
                        p.4 = "done";
                    }
                    return Ok(Value::Null);
                }
            }
            sleep(Duration::from_secs(2));
        }
        Err("the part never showed on Solana".into())
    }
}

fn live_drive(env: &Env, orien: &dyn Orien, owner: &str, id: &str, label: &str, want: impl Fn(&OrderStage) -> bool) -> KeptOrder {
    for _ in 0..60 {
        let all = step_all(env, orien, owner, Path::new("test.wallet")).unwrap();
        let o = all.into_iter().find(|o| o.id == id).unwrap();
        println!("  {label}: {:?}{}", o.stage, o.problem.as_deref().map(|p| format!(" ({p})")).unwrap_or_default());
        if want(&o.stage) {
            return o;
        }
        sleep(Duration::from_secs(4));
    }
    panic!("{label}: never got there");
}

fn live_wait(what: &str, mut ok: impl FnMut() -> bool) {
    for _ in 0..45 {
        if ok() {
            return;
        }
        sleep(Duration::from_secs(2));
    }
    panic!("{what}: never happened");
}

#[test]
#[ignore = "live: needs devnet and a funded key"]
fn devnet_end_to_end() {
    let Ok(path) = std::env::var("ORIEN_DEVNET_FUNDER") else { return };
    // Safe: only this test runs (by hand, with --ignored).
    unsafe { std::env::remove_var("ORIEN_BOOK_PROGRAM") };
    let bytes: Vec<u8> = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    let funder = Keypair::from_secret(bytes[..32].try_into().unwrap());
    let sol = Solana::devnet();
    let program = book_program_id("devnet").unwrap();
    let (refund, filler) = (Keypair::random(), Keypair::random());
    let payouts: Vec<Keypair> = (0..3).map(|_| Keypair::random()).collect();
    let pay = |to: &Pubkey, lamports: u64| {
        live_send(&sol, &funder, &[solana::transfer(&funder.pubkey(), to, lamports)]).unwrap();
    };
    pay(&refund.pubkey(), 10_000_000);
    pay(&filler.pubkey(), 20_000_000);
    println!("program {} · refund {} · filler {}", solana::text(&program), solana::text(&refund.pubkey()), solana::text(&filler.pubkey()));

    let live = Live { sol: &sol, program, filler, window: Mutex::new(3000), state: Mutex::new(LiveState::default()) };
    let dir = folder("devnet-buyer");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let env = Env { dir: &dir, sol: &sol, cluster: "devnet", market: &live };
    let keys = |i| w.order_key(i);
    let new_order = |lamports: u64| {
        let id = create_buy_order(
            &env,
            &NewBuy { owner: &owner, wallet_file: Path::new("test.wallet"), orn: ORN, lamports, refund: &solana::text(&refund.pubkey()), filler: &solana::text(&live.filler.pubkey()), order_key: &keys, authority: w.solana_secret(), listing: None },
        )
        .unwrap();
        let kept = load(&dir).into_iter().find(|o| o.id == id).unwrap();
        pay(&key_from_hex(kept.one_time.as_deref().unwrap()).unwrap().pubkey(), kept.to_pay);
        (id, kept)
    };
    let balance = |k: &Keypair| sol.balance(&k.pubkey()).unwrap();
    let buyer_orien = FakeOrien::new(true);
    let sells = |orien: &FakeOrien, tag: &str, server: i64, order: &str, orn: u64, payout: &Keypair| {
        let sdir = folder(&format!("devnet-{tag}"));
        let senv = Env { dir: &sdir, sol: &sol, cluster: "devnet", market: &live };
        let id = fill_book_order(&senv, orien, tag, Path::new("test.wallet"), server, order, orn, &owner, None, &solana::text(&payout.pubkey())).unwrap();
        (sdir, id)
    };
    let _ = &buyer_orien;

    println!("1. open a buy order (0.05 SOL for 5 ORN) and fill it in parts");
    let (id1, k1) = new_order(50_000_000);
    println!("  keys: index {:?}, order account {}", k1.key_index, k1.order_pubkey);
    let open = live_drive(&env, &buyer_orien, &owner, &id1, "buyer", |s| *s == OrderStage::Open);
    let server = open.server_id.unwrap();
    let after_open = balance(&refund);
    println!("  refund address now {after_open} (was 10000000); the one-time address is empty");
    assert!(after_open > 10_000_000, "the leftover SOL was not swept to the refund address");

    println!("2. fill one part (2 of 5 ORN) and settle it");
    let seller_a = FakeOrien::new(true);
    let (da, ida) = sells(&seller_a, "sellerA", server, &open.order_pubkey, 2_000_000_000, &payouts[0]);
    let senv_a = Env { dir: &da, sol: &sol, cluster: "devnet", market: &live };
    live_drive(&senv_a, &seller_a, "sellerA", &ida, "seller A", |s| *s == OrderStage::Done);
    live_wait("seller A paid", || balance(&payouts[0]) == 20_000_000);
    println!("  seller A was paid {} lamports", balance(&payouts[0]));

    println!("3. a part nobody locks lapses and is released");
    *live.window.lock().unwrap() = 5;
    let seller_b = FakeOrien::new(true);
    let (db, idb) = sells(&seller_b, "sellerB", server, &open.order_pubkey, 2_000_000_000, &payouts[1]);
    let senv_b = Env { dir: &db, sol: &sol, cluster: "devnet", market: &live };
    live_drive(&senv_b, &seller_b, "sellerB", &idb, "seller B", |s| matches!(s, OrderStage::Cancelled { .. }));
    sleep(Duration::from_secs(20));
    live.release(&open.order_pubkey, 1);
    live_wait("the lapsed part back in the order", || live.book(&open.order_pubkey).is_some_and(|a| a.parts.is_empty() && a.orn_left == 3_000_000_000));
    println!("  order has 3 of 5 ORN left again");
    assert_eq!(balance(&payouts[1]), 0);

    println!("4. fill the rest");
    *live.window.lock().unwrap() = 3000;
    let seller_c = FakeOrien::new(true);
    let (dc, idc) = sells(&seller_c, "sellerC", server, &open.order_pubkey, 3_000_000_000, &payouts[2]);
    let senv_c = Env { dir: &dc, sol: &sol, cluster: "devnet", market: &live };
    live_drive(&senv_c, &seller_c, "sellerC", &idc, "seller C", |s| *s == OrderStage::Done);
    live_wait("seller C paid", || balance(&payouts[2]) == 30_000_000);
    let done = live_drive(&env, &buyer_orien, &owner, &id1, "buyer", |s| *s == OrderStage::Done);
    assert_eq!(done.orn_left, Some(0));
    println!("  sellers got {} + {} = 50000000; the order is Done", balance(&payouts[0]), balance(&payouts[2]));

    println!("5. cancel an open order");
    let before = balance(&refund);
    let (id2, k2) = new_order(50_000_000);
    let open2 = live_drive(&env, &buyer_orien, &owner, &id2, "buyer", |s| *s == OrderStage::Open);
    live.cancelled(&k2.order_pubkey);
    cancel_buy_order(&env, &id2).unwrap();
    live_drive(&env, &buyer_orien, &owner, &id2, "buyer", |s| matches!(s, OrderStage::Cancelled { .. }));
    live_wait("the cancelled order's SOL back", || balance(&refund) > before + 45_000_000);
    println!("  refund address got {} back", balance(&refund) - before);
    let _ = open2;

    println!("6. kill in the middle of opening, then carry on");
    let (id3, _) = new_order(50_000_000);
    let list = dir.join("funded-orders.json");
    // Until the funding shows on Solana a step does nothing; the step that sends the open is the one to kill.
    let mut snapshot = fs::read(&list).unwrap();
    for _ in 0..30 {
        snapshot = fs::read(&list).unwrap();
        step_all(&env, &buyer_orien, &owner, Path::new("test.wallet")).unwrap();
        if matches!(load(&dir).iter().find(|o| o.id == id3).unwrap().stage, OrderStage::Opening) {
            break;
        }
        sleep(Duration::from_secs(3));
    }
    assert!(matches!(load(&dir).iter().find(|o| o.id == id3).unwrap().stage, OrderStage::Opening));
    // The process dies before the new state was saved: the list is as it was before the step.
    fs::write(&list, snapshot).unwrap();
    live_drive(&env, &buyer_orien, &owner, &id3, "buyer after the kill", |s| *s == OrderStage::Open);
    assert_eq!(live.state.lock().unwrap().orders.iter().filter(|o| o.1 == load(&dir).iter().find(|k| k.id == id3).unwrap().order_pubkey).count(), 1, "registered twice");
    cancel_buy_order(&env, &id3).unwrap();
    live.cancelled(&load(&dir).iter().find(|k| k.id == id3).unwrap().order_pubkey);
    live_drive(&env, &buyer_orien, &owner, &id3, "buyer", |s| matches!(s, OrderStage::Cancelled { .. }));

    println!("7. lose the list and the journal, then Find my funds");
    let (_, k4) = new_order(50_000_000);
    let one_time = key_from_hex(k4.one_time.as_deref().unwrap()).unwrap().pubkey();
    live_wait("the funding arrived", || balance_of(&sol, &one_time) > 50_000_000);
    fs::remove_file(&list).unwrap();
    let _ = fs::remove_file(dir.join("funded-orders-keys.jsonl"));
    let before = balance(&refund);
    let found = find_funds(&env, &owner, &keys, SCAN, Some(&solana::text(&refund.pubkey()))).unwrap();
    println!("  scanned {} addresses, found {} SOL, returned {} SOL to {:?}", found.scanned, found.found_sol, found.returned_sol, found.to);
    live_wait("the found SOL at the refund address", || balance(&refund) > before + 50_000_000);
    assert_eq!(balance_of(&sol, &one_time), 0);


    println!("8. a sell order is taken by a buy order and its part delivered by the seller's wallet");
    *live.window.lock().unwrap() = 3000;
    let lister = Keypair::random();
    let lister_dir = folder("devnet-lister");
    let lister_env = Env { dir: &lister_dir, sol: &sol, cluster: "devnet", market: &live };
    let lister_orien = FakeOrien::new(true);
    let listing = post_listing(&lister_env, "lister", ORN, 50_000_000, &solana::text(&lister.pubkey()), "lister-wallet").unwrap();
    let listing_id = listing.server_id.unwrap();
    assert_eq!(live.state.lock().unwrap().listings.len(), 1, "posted, with no transaction");
    let take_order = |listing: Option<i64>| {
        let id = create_buy_order(
            &env,
            &NewBuy { owner: &owner, wallet_file: Path::new("test.wallet"), orn: ORN, lamports: 50_000_000, refund: &solana::text(&refund.pubkey()), filler: &solana::text(&live.filler.pubkey()), order_key: &keys, authority: w.solana_secret(), listing },
        )
        .unwrap();
        let kept = load(&dir).into_iter().find(|o| o.id == id).unwrap();
        pay(&key_from_hex(kept.one_time.as_deref().unwrap()).unwrap().pubkey(), kept.to_pay);
        (id, kept)
    };
    let (take_id, take_kept) = take_order(Some(listing_id));
    live_drive(&env, &buyer_orien, &owner, &take_id, "buyer (take)", |s| matches!(s, OrderStage::Open | OrderStage::Settling));
    assert!(live.state.lock().unwrap().listings.is_empty(), "the Market took the ORN out of the sell order");
    let lister_part = {
        let mut found = None;
        live_wait("the seller's wallet finds its part", || {
            step_all(&lister_env, &FakeOrien::new(false), "lister", Path::new("test.wallet")).unwrap();
            found = load(&lister_dir).into_iter().next();
            found.is_some()
        });
        found.unwrap()
    };
    assert_eq!((lister_part.role, lister_part.listing), (OrderRole::Seller, Some(listing_id)));
    live_drive(&lister_env, &lister_orien, "lister", &lister_part.id, "seller (listing)", |s| *s == OrderStage::Done);
    live_wait("the lister paid", || balance(&lister) == 50_000_000);
    live_drive(&env, &buyer_orien, &owner, &take_id, "buyer (take)", |s| *s == OrderStage::Done);
    println!("  the lister was paid {} lamports at its payout address", balance(&lister));
    let _ = take_kept;

    println!("9. a take whose seller doesn't deliver in time lapses and nothing is locked late");
    *live.window.lock().unwrap() = 5;
    let late_dir = folder("devnet-lister-late");
    let late_env = Env { dir: &late_dir, sol: &sol, cluster: "devnet", market: &live };
    post_listing(&late_env, "lister2", ORN, 50_000_000, &solana::text(&payouts[1].pubkey()), "lister-wallet").unwrap();
    let late_id = live.state.lock().unwrap().listings.last().unwrap().0;
    let (late_take, late_kept) = take_order(Some(late_id));
    live_drive(&env, &buyer_orien, &owner, &late_take, "buyer (late take)", |s| matches!(s, OrderStage::Open | OrderStage::Settling));
    let late_orien = FakeOrien::new(true);
    live_wait("the seller's wallet finds the late part", || {
        step_all(&late_env, &FakeOrien::new(false), "lister2", Path::new("test.wallet")).unwrap();
        !load(&late_dir).is_empty()
    });
    let late_part = load(&late_dir).into_iter().next().unwrap();
    live_drive(&late_env, &late_orien, "lister2", &late_part.id, "seller (late)", |s| matches!(s, OrderStage::Cancelled { .. }));
    assert!(late_orien.locks.lock().unwrap().is_empty(), "never locked late");
    sleep(Duration::from_secs(20));
    let late_index = live.state.lock().unwrap().taken.last().unwrap().4;
    live.release(&late_kept.order_pubkey, late_index);
    live_wait("the lapsed take's SOL back in the order", || live.book(&late_kept.order_pubkey).is_some_and(|a| a.parts.is_empty() && a.orn_left == ORN));
    cancel_buy_order(&env, &late_take).unwrap();
    live.cancelled(&late_kept.order_pubkey);
    live_drive(&env, &buyer_orien, &owner, &late_take, "buyer (late take)", |s| matches!(s, OrderStage::Cancelled { .. }));
    assert_eq!(balance(&payouts[1]), 0, "the lapsed seller was not paid");

    // What is left goes back to the funder.
    for key in payouts.iter().chain([&refund, &live.filler, &lister]) {
        let _ = send_back(&sol, key, &funder.pubkey());
    }
    println!("done; the funder has its SOL back");
}

fn balance_of(sol: &Solana, key: &Pubkey) -> u64 {
    sol.balance(key).unwrap()
}
