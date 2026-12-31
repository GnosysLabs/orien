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

pub(crate) fn b58(key: &[u8; 32]) -> String {
    solana::text(key)
}

// ---- A pretend Solana --------------------------------------------------------

#[derive(Clone, Default)]
struct State {
    balances: HashMap<String, u64>,
    /// Program accounts: address -> (owner, data).
    accounts: HashMap<String, ([u8; 32], Vec<u8>)>,
    sent: Vec<Vec<u8>>,
    /// Addresses some transaction touched, as Solana's history keeps them.
    touched: std::collections::HashSet<String>,
    time: i64,
    /// Per transaction: the balances it left, as Solana records them.
    after: HashMap<String, Vec<(String, u64)>>,
    /// Methods every service answers with an error (out of credits).
    failing: std::collections::HashSet<String>,
    /// Per transaction: its status, when not "finalized, no error" (null: Solana has none).
    statuses: HashMap<String, Value>,
    /// The finalized block height.
    height: u64,
    /// The slot its answers are from.
    slot: u64,
}

/// One of several services in front of the pretend chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Service {
    Good,
    /// Can't be reached.
    Down,
    /// Stuck where the chain was when it was connected, ten minutes back.
    Behind,
    /// Answers, and says that nothing asked about is there.
    SaysMissing,
}

#[derive(Clone, Default)]
pub(crate) struct Chain(Arc<Mutex<State>>);

impl Chain {
    pub(crate) fn new() -> Chain {
        let chain = Chain::default();
        {
            let mut state = chain.0.lock().unwrap();
            state.time = 1_800_000_000;
            state.slot = 1_500;
        }
        chain
    }

    pub(crate) fn pay(&self, to: &[u8; 32], lamports: u64) {
        let mut state = self.0.lock().unwrap();
        *state.balances.entry(b58(to)).or_default() += lamports;
        state.touched.insert(b58(to));
    }

    pub(crate) fn balance(&self, of: &[u8; 32]) -> u64 {
        self.0.lock().unwrap().balances.get(&b58(of)).copied().unwrap_or(0)
    }

    pub(crate) fn empty(&self, of: &[u8; 32]) {
        self.0.lock().unwrap().balances.insert(b58(of), 0);
    }

    pub(crate) fn sent(&self) -> usize {
        self.0.lock().unwrap().sent.len()
    }

    pub(crate) fn set_book(&self, at: &[u8; 32], data: Vec<u8>) {
        self.0.lock().unwrap().accounts.insert(b58(at), (PROGRAM, data));
    }

    /// Every service answers `method` with an error from now on (or again not).
    pub(crate) fn fail(&self, method: &str, failing: bool) {
        let mut state = self.0.lock().unwrap();
        if failing {
            state.failing.insert(method.to_string());
        } else {
            state.failing.remove(method);
        }
    }

    /// What Solana says of transaction `signature` (null: it has none).
    pub(crate) fn status(&self, signature: &str, status: Value) {
        self.0.lock().unwrap().statuses.insert(signature.to_string(), status);
    }

    /// The same chain through a new connection, as after a restart: the
    /// services' short memory of answers is per address of the server.
    pub(crate) fn connect(&self) -> Solana {
        self.connect_with(None)
    }

    /// The same, with orien-lock at `program`.
    pub(crate) fn connect_with(&self, program: Option<[u8; 32]>) -> Solana {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let state = self.0.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let state = state.clone();
                std::thread::spawn(move || serve(stream, state));
            }
        });
        Solana::with(&[&url], program)
    }

    /// A chain whose time is this computer's, as the only service that
    /// answers must be close to it.
    pub(crate) fn now() -> Chain {
        let chain = Chain::new();
        chain.0.lock().unwrap().time = now() as i64;
        chain
    }

    /// The same chain through several services, in this order.
    pub(crate) fn through(&self, services: &[Service]) -> Solana {
        let urls: Vec<String> = services
            .iter()
            .map(|service| {
                let listener = TcpListener::bind("127.0.0.1:0").unwrap();
                let url = format!("http://{}", listener.local_addr().unwrap());
                let service = *service;
                let state = match service {
                    // The port stays taken: a rested service must not turn
                    // into another test's good one.
                    Service::Down => {
                        std::thread::spawn(move || listener.incoming().for_each(drop));
                        return url;
                    }
                    Service::Behind => {
                        let mut old = self.0.lock().unwrap().clone();
                        old.time -= 600;
                        old.slot = 0;
                        Arc::new(Mutex::new(old))
                    }
                    _ => self.0.clone(),
                };
                std::thread::spawn(move || {
                    for stream in listener.incoming().flatten() {
                        let state = state.clone();
                        std::thread::spawn(move || serve_as(stream, state, service));
                    }
                });
                url
            })
            .collect();
        Solana::with(&urls.iter().map(String::as_str).collect::<Vec<_>>(), None)
    }
}

fn serve(stream: std::net::TcpStream, state: Arc<Mutex<State>>) {
    serve_as(stream, state, Service::Good);
}

fn serve_as(mut stream: std::net::TcpStream, state: Arc<Mutex<State>>, service: Service) {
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
    if state.failing.contains(request["method"].as_str().unwrap_or("")) {
        let reply = serde_json::json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": -32000, "message": "this service is out of credits" } }).to_string();
        let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len());
        return;
    }
    let method = request["method"].as_str().unwrap_or("");
    let missing = service == Service::SaysMissing;
    let mut result = match method {
        "getAccountInfo" if params[0] == "SysvarC1ock11111111111111111111111111111111" => {
            use base64::Engine;
            let clock = [state.slot.to_le_bytes(), [0; 8], [0; 8], [0; 8], state.time.to_le_bytes()].concat();
            serde_json::json!({ "value": { "lamports": 1, "owner": SYSTEM, "executable": false,
                "data": [base64::engine::general_purpose::STANDARD.encode(clock), "base64"] } })
        }
        "getBalance" if missing => serde_json::json!({ "value": 0 }),
        "getAccountInfo" if missing => serde_json::json!({ "value": null }),
        "getMultipleAccounts" if missing => serde_json::json!({ "value": params[0].as_array().map(|all| vec![Value::Null; all.len()]) }),
        "getSignaturesForAddress" if missing => serde_json::json!([]),
        "getSignatureStatuses" if missing => serde_json::json!({ "value": [null] }),
        "getTransaction" if missing => Value::Null,
        // It takes a payment like any other; the chain has it once.
        "sendTransaction" if missing => {
            use base64::Engine;
            let tx = base64::engine::general_purpose::STANDARD.decode(params[0].as_str().unwrap_or("")).unwrap_or_default();
            serde_json::json!(solana::signature_of(&tx))
        }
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
        "getSignaturesForAddress" => {
            let who = params[0].as_str().unwrap_or("");
            if state.touched.contains(who) { serde_json::json!([{ "signature": "x", "err": null }]) } else { serde_json::json!([]) }
        }
        "getTransaction" => match state.after.get(params[0].as_str().unwrap_or("")) {
            Some(left) => serde_json::json!({
                "transaction": { "message": { "accountKeys": left.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>() } },
                "meta": { "postBalances": left.iter().map(|(_, v)| *v).collect::<Vec<_>>() }
            }),
            None => Value::Null,
        },
        "getSignatureStatuses" => match state.statuses.get(params[0][0].as_str().unwrap_or("")) {
            Some(status) => serde_json::json!({ "value": [status] }),
            None => serde_json::json!({ "value": [{ "confirmationStatus": "finalized", "err": null }] }),
        },
        "getBlockHeight" => serde_json::json!(state.height),
        "sendTransaction" => {
            use base64::Engine;
            let tx = base64::engine::general_purpose::STANDARD.decode(params[0].as_str().unwrap_or("")).unwrap_or_default();
            // As Solana does: a payment may empty a wallet, but not leave it
            // with some SOL below the minimum.
            let before = state.balances.clone();
            let senders = apply(&mut state, &tx);
            let below = senders.iter().any(|k| state.balances.get(k).is_some_and(|b| *b > 0 && *b < 890_880));
            if below {
                state.balances = before;
                let reply = serde_json::json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": -32002, "message": "Transaction simulation failed: insufficient funds for rent" } }).to_string();
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len());
                return;
            }
            let sig = solana::signature_of(&tx);
            let left: Vec<(String, u64)> = state.balances.iter().map(|(k, v)| (k.clone(), *v)).collect();
            state.after.insert(sig.clone(), left);
            state.sent.push(tx);
            serde_json::json!(sig)
        }
        other => panic!("the pretend Solana does not know {other}"),
    };
    if result.get("value").is_some() {
        result["context"] = serde_json::json!({ "slot": state.slot });
    }
    let reply = serde_json::json!({ "jsonrpc": "2.0", "id": 1, "result": result }).to_string();
    let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len());
}

/// Moves the lamports of any plain System transfers in a legacy transaction;
/// returns who sent SOL.
fn apply(state: &mut State, tx: &[u8]) -> Vec<String> {
    let mut senders = Vec::new();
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
            state.touched.insert(from.clone());
            state.touched.insert(to.clone());
            let have = state.balances.entry(from.clone()).or_default();
            *have = have.checked_sub(lamports).expect("a transfer of SOL that isn't there");
            *state.balances.entry(to).or_default() += lamports;
            senders.push(from);
        }
    }
    senders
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
    /// What it answers then, when it isn't that it can't be reached.
    register_error: Mutex<Option<String>>,
    /// What reporting a fill answers, when it fails.
    report_error: Mutex<Option<String>>,
    /// Paths posted to (`board_post`).
    posted: Mutex<Vec<String>>,
}

impl Market for FakeMarket {
    fn board_post(&self, path: &str, _body: Value) -> Result<Value> {
        self.posted.lock().unwrap().push(path.to_string());
        Ok(Value::Null)
    }
    fn register_book_order(&self, order_pubkey: &str, secrets: &[String]) -> Result<i64> {
        let mut fail = self.fail_register.lock().unwrap();
        if *fail > 0 {
            *fail -= 1;
            return Err(self.register_error.lock().unwrap().clone().unwrap_or_else(|| "The Market can't be reached.".into()));
        }
        let mut all = self.registered.lock().unwrap();
        all.push((order_pubkey.to_string(), secrets.len()));
        Ok(40 + all.len() as i64)
    }
    fn my_book_orders(&self) -> Result<Value> {
        Ok(self.mine.lock().unwrap().clone())
    }
    fn reserve_book_part(&self, _id: i64, _seller_sol: &str, _wallet: &str, _orn: u64) -> Result<Value> {
        Ok(self.part.lock().unwrap().clone())
    }
    fn report_book_fill(&self, part: i64, _lock_from: &str, lock_seq: u64) -> Result<Value> {
        self.reports.lock().unwrap().push((part, lock_seq));
        match self.report_error.lock().unwrap().clone() {
            Some(error) => Err(error),
            None => Ok(Value::Null),
        }
    }
}

struct FakeOrien {
    me: Hash32,
    /// Whether this one may sign (the app approved).
    signs: bool,
    locks: Mutex<Vec<u64>>,
    /// The secret shown on Orien once the buyer's ORN were claimed.
    claimed: Mutex<Option<[u8; 32]>>,
    /// The account's next order number, and whether the validators say
    /// nothing waits at an earlier one.
    next: Mutex<u64>,
    gone: Mutex<bool>,
    /// A lock this wallet signed that isn't final yet.
    pending: Mutex<Option<(u64, [u8; 32])>>,
    /// The ORN this wallet can spend.
    free: Mutex<u64>,
}

impl FakeOrien {
    fn new(signs: bool) -> FakeOrien {
        FakeOrien { me: Hash32([5; 32]), signs, locks: Mutex::new(Vec::new()), claimed: Mutex::new(None), next: Mutex::new(7), gone: Mutex::new(false), pending: Mutex::new(None), free: Mutex::new(100 * ORN) }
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
        Ok(*self.next.lock().unwrap())
    }
    fn proven(&self, lock: &LockRef) -> anyhow::Result<LockState> {
        if self.locks.lock().unwrap().contains(&lock.seq) {
            // The lock is there, as the part's own.
            return Ok(LockState { epoch: 10, waiting: Some(Waiting { to: Hash32([0xab; 32]), amount: ORN, hash: [0x33; 32], until: 14 }), secret: *self.claimed.lock().unwrap() });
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
        Ok(Some(!*self.gone.lock().unwrap()))
    }
    fn sol_key(&self) -> Option<[u8; 32]> {
        self.signs.then_some([22; 32])
    }
    fn pending_lock(&self) -> Option<(u64, [u8; 32])> {
        *self.pending.lock().unwrap()
    }
}

impl offers::sales::Sells for FakeOrien {
    fn fees(&self) -> orien_ledger::Fees {
        orien_ledger::Fees { rate: 1_000, min: 1_000, max: 1_000_000_000 }
    }
    fn spendable(&self) -> Result<u64> {
        Ok(*self.free.lock().unwrap())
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
            own: None,
            request: None,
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
    d[185..193].copy_from_slice(&order.max_fill_window.to_le_bytes());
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

#[test]
fn a_number_whose_address_was_used_and_emptied_is_never_used_again() {
    let dir = folder("numbers-emptied");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let w = wallet(&dir);
    let owner = w.address().to_string();
    // Order 0's address was paid once and emptied since: no SOL there now,
    // but Solana keeps its history.
    let zero = Keypair::from_secret(&derive(w.order_key(0)).one_time).pubkey();
    chain.pay(&zero, 5_000_000);
    chain.empty(&zero);
    buy(&env, &w, &owner, &[1; 32], &chain);
    assert_eq!(only(&dir).key_index, Some(1), "order 0 was used once, so it is not used again");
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
    assert_eq!(only(&dir).stage, OrderStage::Open, "found open, it goes on the order book in the same step");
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
    assert_eq!(only(&dir).stage, OrderStage::Open);
    assert_eq!(market.registered.lock().unwrap().len(), 1);
    assert_eq!(chain.sent(), 1, "not opened again: only what was left at its address goes back");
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
    assert_eq!(find_funds(&env, &owner, &keys, SCAN, None, None).unwrap_err(), "refund: needed");
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    let found = find_funds(&env, &owner, &keys, SCAN, Some(&b58(&refund)), None).unwrap();
    assert_eq!(found.scanned, 200);
    assert_eq!(found.found_sol, show_sol(300_000_000));
    assert_eq!(found.returned_sol, show_sol(300_000_000 - 2 * FEE));
    assert_eq!(found.to.as_deref(), Some(b58(&refund).as_str()));
    assert_eq!(chain.balance(&refund), 1 + 300_000_000 - 2 * FEE);
    assert_eq!(chain.balance(&Keypair::from_secret(&w.order_key(37)).pubkey()), 0);
    // Nothing left to find the second time.
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    assert_eq!(find_funds(&env, &owner, &keys, SCAN, Some(&b58(&refund)), None).unwrap().returned_sol, "0");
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
    let found = find_funds(&env, &owner, &keys, 10, None, None).unwrap();
    assert_eq!(found.returned_sol, "0");
    assert_eq!(chain.balance(&hex_key(&order)), 50_000_000);
}

#[test]
fn find_my_funds_reaches_a_number_a_restored_wallet_jumped_to() {
    // Files lost, a long history on Solana: a new order went to 1023, the
    // tenth jump (0, 1, 3, 7… 1023), far past any run of empty addresses.
    let dir = folder("find-jumped");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let keys = |i: u32| w.order_key(i);
    let at = Keypair::from_secret(&keys(1023)).pubkey();
    chain.pay(&at, 50_000_000);
    let refund = [5u8; 32];
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let found = find_funds(&env, &owner, &keys, SCAN, Some(&b58(&refund)), None).unwrap();
    assert_ne!(found.returned_sol, "0");
    assert_eq!(chain.balance(&at), 0);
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
    assert!(all[0].held.is_empty() && view(&all[0]).parts.is_empty());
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
            "buyer_sol": b58(&[1; 32]), "expiry": 1_900_000_000i64, "max_fill_window": 14_400, "created": 0 })).unwrap();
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
        book_bytes(&sample, ORN / 2, &[(0, 4, part_hash, seller_key, ORN / 2, 50_000_000, 1_800_000_000 + 4 * 3600)]),
    );
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    // Its own lock was signed at 7 and isn't final yet: the account is past
    // 7 and nothing waits there, but it is finished at 7, never signed again.
    *approving.next.lock().unwrap() = 9;
    *approving.gone.lock().unwrap() = true;
    *approving.pending.lock().unwrap() = Some((7, part_hash));
    step_all(&env, &approving, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).lock_from, 7, "its own pending lock keeps its number");
    // Another lock pending there (another sale's hash) doesn't hold it.
    *approving.pending.lock().unwrap() = Some((7, [0x44; 32]));
    // Its number went to a payment signed just before (no lock at all): a
    // new number, never a lock at a number already used.
    step_all(&env, &approving, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).lock_from, 9);
    *approving.pending.lock().unwrap() = None;
    *approving.gone.lock().unwrap() = false;
    // Without approval it stops before locking a single ORN, and says so.
    step_all(&env, &approving, &owner, Path::new("test.wallet")).unwrap();
    let held = only(&dir);
    assert_eq!(held.stage, OrderStage::LockingOrn);
    assert_eq!(held.problem.as_deref(), Some(APPROVAL));
    assert!(view(&held).needs_approval);
    // The sale says by when its ORN must go, and until when the SOL waits.
    let deadline = 1_800_000_000 + 4 * 3600;
    let told = view(&held).parts;
    assert_eq!(told.len(), 1);
    assert_eq!((told[0].state.as_deref(), told[0].send_by, told[0].back_at), (Some("waiting"), deadline - 12_600, deadline));
    assert_eq!((told[0].orn.as_str(), told[0].sol.as_str()), ("2.5", "0.05"));
    assert!(approving.locks.lock().unwrap().is_empty());

    // Approved: locks at the very next step, whatever the time of the epoch,
    // once, three epochs on (one more than Orien's least), and reports it.
    // Another sale took its number first (two sold at once): still the same
    // step, at the next number.
    let signing = FakeOrien::new(true);
    *signing.next.lock().unwrap() = 10;
    *signing.gone.lock().unwrap() = true;
    step_all(&env, &signing, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::ReportingFill);
    assert_eq!(signing.locks.lock().unwrap().as_slice(), &[10]);
    *signing.gone.lock().unwrap() = false;
    assert_eq!(only(&dir).lock_until, 13);
    assert_eq!(view(&only(&dir)).parts[0].state.as_deref(), Some("sent"));
    // The report went through but its answer was lost: the Market has it
    // already and refuses it again. Not stuck: what the Market says counts.
    *market.report_error.lock().unwrap() = Some("That part is no longer waiting for your ORN.".into());
    *market.mine.lock().unwrap() = serde_json::json!({ "orders": [], "parts": [{ "id": 9, "state": "filled" }] });
    step_all(&env, &signing, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(market.reports.lock().unwrap().as_slice(), &[(9, 10)]);
    assert!(only(&dir).reported);
    assert_eq!(only(&dir).problem, None);
    *market.report_error.lock().unwrap() = None;

    // The buyer's ORN are claimed (the secret is out) and the SOL still
    // waits on Solana: the Market pays it within moments, so at first the
    // wallet only waits.
    let before = chain.sent();
    *signing.claimed.lock().unwrap() = Some([0x44; 32]);
    *approving.claimed.lock().unwrap() = Some([0x44; 32]);
    approving.locks.lock().unwrap().push(10);
    step_all(&env, &approving, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!((chain.sent(), only(&dir).problem.clone()), (before, None));
    // Two minutes on, still not paid: the seller claims it itself, which
    // needs the wallet open (the background steps ask for the approval).
    chain.0.lock().unwrap().time += 121;
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &approving, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).problem.as_deref(), Some(APPROVAL));
    // Open, but its Solana address can't pay the fee: says so.
    step_all(&env, &signing, &owner, Path::new("test.wallet")).unwrap();
    assert!(only(&dir).problem.as_deref().is_some_and(|p| p.contains("0.00001 SOL")), "{:?}", only(&dir).problem);
    assert_eq!(chain.sent(), before);
    chain.pay(&Keypair::from_secret(&[22; 32]).pubkey(), 1_000_000);
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &signing, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(chain.sent(), before + 1, "the seller's own claim");
    step_all(&env, &signing, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(chain.sent(), before + 1, "not again until it could have landed");
    assert_eq!(only(&dir).stage, OrderStage::ReportingFill, "not Done while the SOL waits");

    // The part leaves Solana and the Market says it settled.
    chain.set_book(&book_key, book_bytes(&sample, ORN / 2, &[]));
    *market.mine.lock().unwrap() = serde_json::json!({ "orders": [], "parts": [{ "id": 9, "state": "done" }] });
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    // While Orien shows no secret out, the Market's "done" alone isn't taken
    // (this wallet's own claim not counted here: it's what's being tested).
    let blind = FakeOrien::new(true);
    let sent = only(&dir).sent.take();
    change(&dir, |all| {
        all[0].sent = None;
        Ok(())
    })
    .unwrap();
    step_all(&env, &blind, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::ReportingFill, "not sold on the Market's word alone");
    // The validators agree the secret is out, though no checkpoint proves
    // it yet (claimed this epoch): sold now, not an hour later.
    let live = FakeOrien::new(false);
    *live.gone.lock().unwrap() = true;
    step_all(&env, &live, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::Done, "done once the validators agree the ORN were claimed");
    assert!(only(&dir).held.is_empty());
    change(&dir, |all| {
        all[0].sent = sent.clone();
        Ok(())
    })
    .unwrap();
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
        "buyer_sol": b58(&[1; 32]), "expiry": 1_900_000_000i64, "max_fill_window": 14_400, "created": 0, "book": true })).unwrap();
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

    // An hour left (an order made with a one-hour window): enough to settle,
    // but the ORN lock (two epochs) could outlast it, so the buyer could take
    // the ORN after the SOL went back. Never locked.
    let dir = folder("sell-short-window");
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    chain.set_book(&book_key, book_bytes(&sample, ORN, &[]));
    let orien = FakeOrien::new(true);
    fill_book_order(&env, &orien, &owner, Path::new("test.wallet"), 12, &b58(&book_key), ORN / 2, &buyer_orien, None, &b58(&seller_pay)).unwrap();
    chain.set_book(&book_key, book_bytes(&sample, ORN / 2, &[(0, 1, part_hash, seller_pay, ORN / 2, 50_000_000, 1_800_000_000 + 3600)]));
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &orien, &owner, Path::new("test.wallet")).unwrap();
    match only(&dir).stage {
        OrderStage::Cancelled { why } => assert!(why.contains("shorter than your ORN lock"), "{why}"),
        other => panic!("{other:?}"),
    }
    assert!(orien.locks.lock().unwrap().is_empty());
    assert_eq!(market.posted.lock().unwrap().as_slice(), &["books/parts/3/abandon".to_string(), "books/parts/3/abandon".to_string()], "the Market frees each part given up");

    // An order made by an older build holds a part for only an hour: refused
    // before a part of it is held for nothing.
    let mut old = sample.clone();
    old.max_fill_window = 3600;
    chain.set_book(&book_key, book_bytes(&old, ORN, &[]));
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    let reserved = market.reports.lock().unwrap().len();
    let refused = fill_book_order(&env, &orien, &owner, Path::new("test.wallet"), 12, &b58(&book_key), ORN / 2, &buyer_orien, None, &b58(&seller_pay)).unwrap_err();
    assert_eq!(refused, "This buy order doesn't have enough time left to sell into.");
    assert_eq!(market.reports.lock().unwrap().len(), reserved);
}

/// All of its ORN, with nothing left for the fee of locking them: refused
/// before the buyer's SOL is held, which would wait for hours for nothing.
#[test]
fn a_sale_that_cant_pay_the_locks_fee_holds_none_of_the_buyers_sol() {
    let dir = folder("sell-no-fee");
    let owner = wallet(&dir).address().to_string();
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let book_key = [0x77u8; 32];
    let buyer_orien = Hash32([0xab; 32]).to_string();
    let sample = serde_json::from_value::<KeptOrder>(serde_json::json!({
        "id": "x", "role": "Buyer", "stage": "Open", "cluster": "mainnet", "program": "x", "order_pubkey": "x",
        "orn": ORN, "lamports": 100_000_000u64, "hash": vec![0x11u8; 32], "buyer_orien": buyer_orien,
        "buyer_sol": b58(&[1; 32]), "expiry": 1_900_000_000i64, "max_fill_window": 14_400, "created": 0, "book": true })).unwrap();
    chain.pay(&[1; 32], 1);
    chain.pay(&[9; 32], 1);
    chain.set_book(&book_key, book_bytes(&sample, ORN, &[]));
    // The Market has no part to give: asked for one, the sale would say so instead.
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    let orien = FakeOrien::new(true);
    let sell = || fill_book_order(&env, &orien, &owner, Path::new("test.wallet"), 12, &b58(&book_key), ORN / 2, &buyer_orien, None, &b58(&[9; 32]));
    // Exactly the ORN, then one unit short of the fee, then all of it.
    let fee = ORN / 2 / 1_000;
    *orien.free.lock().unwrap() = ORN / 2;
    assert_eq!(sell().unwrap_err(), "This wallet has 2.5 ORN free. The most it can list is 2.497502498 ORN: the rest covers the network's fees.");
    *orien.free.lock().unwrap() = ORN / 2 + fee - 1;
    assert!(sell().unwrap_err().starts_with("This wallet has 2.502499999 ORN free."));
    assert!(load(&dir).is_empty());
    *orien.free.lock().unwrap() = ORN / 2 + fee;
    assert_eq!(sell().unwrap_err(), "The Market did not return the part.");
    *market.part.lock().unwrap() = serde_json::json!({ "id": 3, "hash": hex::encode([0x44u8; 32]), "lamports": 50_000_000u64, "index": 1 });
    sell().unwrap();
    assert_eq!(load(&dir).len(), 1);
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
    assert_eq!(chain.balance(&hex_key(&order)), 0);
    // Swept once Solana shows it empty, not when the send was accepted.
    assert!(!only(&dir).swept, "not marked before it is seen to land");
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    assert!(!only(&dir).swept, "watched a while after a cancel, for a payment that lands late");
    // A second payment landing late goes back too.
    chain.pay(&hex_key(&order), 30_000_000);
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(chain.balance(&hex_key(&order)), 0);
    // A quarter of an hour later, empty: done with it.
    change(&dir, |all| {
        all[0].cancelled_at = Some(now() - 901);
        Ok(())
    })
    .unwrap();
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    assert!(only(&dir).swept);
    assert_eq!(chain.sent(), 2, "each payment sent back once");
}

fn own_buy(env: &Env, w: &Wallet, owner: &str, refund: &str, lamports: u64) -> Result<String> {
    pressed_buy(env, w, owner, refund, lamports, None)
}

fn pressed_buy(env: &Env, w: &Wallet, owner: &str, refund: &str, lamports: u64, request: Option<&str>) -> Result<String> {
    let keys = |i| w.order_key(i);
    create_buy_order(
        env,
        &NewBuy {
            owner,
            wallet_file: Path::new("test.wallet"),
            orn: ORN,
            lamports,
            refund,
            filler: &b58(&[3; 32]),
            order_key: &keys,
            authority: w.solana_secret(),
            own: Some(w.solana_devnet_secret()),
            request,
        },
    )
}

fn own_address(w: &Wallet) -> [u8; 32] {
    Keypair::from_secret(&w.solana_devnet_secret()).pubkey()
}

#[test]
fn a_buy_order_is_paid_from_the_wallets_own_solana_balance_once() {
    let dir = folder("own-pay");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let own = own_address(&w);
    chain.pay(&own, 1_000_000_000);
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let id = own_buy(&env, &w, &owner, &b58(&own), 100_000_000).unwrap();
    let order = only(&dir);
    assert!(order.self_pay && order.auto_paid.is_some() && order.short_by == 0);
    assert_eq!(chain.balance(&hex_key(&order)), order.to_pay, "the order's address holds what it needs");
    assert_eq!(chain.sent(), 1);
    let shown = view(&order);
    assert!(shown.from_wallet && shown.short_by.is_none());
    // Again, and after a restart: never twice.
    pay_order(&env, &id, &w.solana_devnet_secret()).unwrap();
    let sol = chain.connect();
    pay_order(&Env { sol: &sol, ..env }, &id, &w.solana_devnet_secret()).unwrap();
    assert_eq!(chain.sent(), 1);
    // It opens by itself on the next step, with nobody sending anything.
    step_all(&Env { sol: &sol, ..env }, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::Opening);
}

/// The same press twice at once, or again after its answer was lost, is one
/// order and one payment; another press is another order.
#[test]
fn a_buy_order_pressed_twice_is_placed_once() {
    let dir = folder("own-twice");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let own = own_address(&w);
    chain.pay(&own, 1_000_000_000);
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let press = |name: &str| pressed_buy(&env, &w, &owner, &b58(&own), 100_000_000, Some(name)).unwrap();
    let ids: Vec<String> = std::thread::scope(|scope| {
        let both: Vec<_> = (0..2).map(|_| scope.spawn(|| pressed_buy(&Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &FakeMarket::default() }, &w, &owner, &b58(&own), 100_000_000, Some("one")).unwrap())).collect();
        both.into_iter().map(|t| t.join().unwrap()).collect()
    });
    assert_eq!(ids[0], ids[1]);
    assert_eq!(press("one"), ids[0]);
    assert_eq!((load(&dir).len(), chain.sent()), (1, 1));
    assert_ne!(press("two"), ids[0]);
    assert_eq!((load(&dir).len(), chain.sent()), (2, 2));
    // Cancelled, its press is spent: the same one places a new order.
    change(&dir, |all| {
        all[0].stage = OrderStage::Cancelled { why: "cancelled".into() };
        Ok(())
    })
    .unwrap();
    assert_ne!(press("one"), ids[0]);
}

/// Solana not answering, at any point before the payment goes: no order, no
/// payment, nothing left to go on by itself, and the reason said plainly.
#[test]
fn a_buy_order_solana_doesnt_answer_for_is_not_placed_and_not_tried_again() {
    for method in ["getMinimumBalanceForRentExemption", "getBalance", "getAccountInfo", "getSignaturesForAddress", "getLatestBlockhash"] {
        let dir = folder(&format!("own-silent-{method}"));
        let (chain, market) = (Chain::new(), FakeMarket::default());
        let w = wallet(&dir);
        let owner = w.address().to_string();
        let own = own_address(&w);
        chain.pay(&own, 1_000_000_000);
        let sol = chain.connect();
        let env = env(&dir, &sol, &market);
        chain.fail(method, true);
        let error = pressed_buy(&env, &w, &owner, &b58(&own), 100_000_000, Some("one")).unwrap_err();
        assert_eq!(error, NO_SOLANA, "{method}");
        assert!(load(&dir).is_empty(), "{method}");
        // Solana is back: the steps place nothing.
        chain.fail(method, false);
        step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
        assert_eq!((load(&dir).len(), chain.sent()), (0, 0), "{method}");
        // Pressed again by the person: one order.
        pressed_buy(&env, &w, &owner, &b58(&own), 100_000_000, Some("one")).unwrap();
        assert_eq!((load(&dir).len(), chain.sent()), (1, 1), "{method}");
    }
}

/// Solana didn't take the payment: the order is stopped, never paid later,
/// and whatever arrives all the same goes back.
#[test]
fn a_buy_order_whose_payment_is_refused_is_stopped_and_its_sol_returned() {
    let dir = folder("own-refused");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let own = own_address(&w);
    chain.pay(&own, 1_000_000_000);
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    chain.fail("sendTransaction", true);
    assert_eq!(own_buy(&env, &w, &owner, &b58(&own), 100_000_000).unwrap_err(), NOT_PAID);
    chain.fail("sendTransaction", false);
    let order = only(&dir);
    assert!(matches!(order.stage, OrderStage::Cancelled { .. }));
    pay_order(&env, &order.id, &w.solana_devnet_secret()).unwrap();
    assert_eq!(chain.sent(), 0, "never paid later");
    chain.pay(&hex_key(&order), order.to_pay);
    let before = chain.balance(&own);
    let sol = chain.connect();
    step_all(&Env { sol: &sol, ..env }, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(chain.balance(&hex_key(&order)), 0);
    assert_eq!(chain.balance(&own), before + order.to_pay - FEE);
}

#[test]
fn a_buy_order_the_wallet_cant_cover_is_refused_before_anything_is_made() {
    let dir = folder("own-short");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let own = own_address(&w);
    chain.pay(&own, 50_000_000);
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let error = own_buy(&env, &w, &owner, &b58(&own), 100_000_000).unwrap_err();
    assert!(error.contains("The most this order can be is"), "{error}");
    assert!(load(&dir).is_empty());
    assert_eq!(chain.sent(), 0);
    // A wallet with no SOL at all says so too (its address has never held SOL).
    chain.empty(&own);
    let sol = chain.connect();
    let error = own_buy(&Env { sol: &sol, ..env }, &w, &owner, &b58(&own), 100_000_000).unwrap_err();
    assert!(error.contains("This wallet has 0 SOL"), "{error}");
}

#[test]
fn a_buy_order_refunding_elsewhere_is_not_paid_by_this_wallet() {
    let dir = folder("own-other");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    chain.pay(&own_address(&w), 1_000_000_000);
    chain.pay(&[1; 32], 1_000_000_000);
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    own_buy(&env, &w, &owner, &b58(&[1; 32]), 100_000_000).unwrap();
    assert!(!only(&dir).self_pay);
    assert_eq!(chain.sent(), 0);
}

#[test]
fn the_most_a_wallet_can_order_is_worked_out_as_1x_did() {
    // Enough, with nothing left over or at least Solana's minimum left: fine.
    assert!(short_for_order(1_000_000_000, 100_000_000, 110_000_000, 890_880).is_none());
    assert!(short_for_order(110_000_000 + FEE, 100_000_000, 110_000_000, 890_880).is_none());
    // Something left, under the minimum: refused, saying the most it can be.
    assert!(short_for_order(110_000_000 + FEE + 1_000, 100_000_000, 110_000_000, 890_880).is_some());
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
    assert!(auto_scan(&env, &owner, &keys, Some(&b58(&refund)), None, true).unwrap().is_none());
    assert!(take_recovered(&dir, &owner).is_none());
    // SOL lands at an old address (index 7) after a lost list.
    chain.pay(&Keypair::from_secret(&w.order_key(7)).pubkey(), 40_000_000);
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    // Too soon: left alone.
    assert!(auto_scan(&env, &owner, &keys, Some(&b58(&refund)), None, false).unwrap().is_none());
    assert_eq!(chain.balance(&Keypair::from_secret(&w.order_key(7)).pubkey()), 40_000_000);
    // Unlocked again (first since unlock): found and sent back.
    let found = auto_scan(&env, &owner, &keys, Some(&b58(&refund)), None, true).unwrap().unwrap();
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
    let found = find_funds(&env, &owner, &keys, SCAN, Some(&b58(&[1; 32])), None).unwrap();
    assert_eq!(found.scanned, 100);
    assert_eq!(found.returned_sol, "0");
    // Within reach of the last address in use: found.
    chain.pay(&Keypair::from_secret(&w.order_key(120)).pubkey(), 40_000_000);
    chain.pay(&Keypair::from_secret(&w.order_key(90)).pubkey(), 40_000_000);
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    let found = find_funds(&env, &owner, &keys, SCAN, Some(&b58(&[1; 32])), None).unwrap();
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
    fn register_book_order(&self, order_pubkey: &str, secrets: &[String]) -> Result<i64> {
        let secrets = secrets.iter().map(|s| hex::decode(s).unwrap().try_into().unwrap()).collect();
        let mut state = self.state.lock().unwrap();
        let id = 100 + state.orders.len() as i64;
        state.orders.push((id, order_pubkey.to_string(), secrets, false));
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
        let parts: Vec<Value> = state.parts.iter().map(|p| serde_json::json!({ "id": p.0, "state": p.4 })).collect();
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
            &NewBuy { owner: &owner, wallet_file: Path::new("test.wallet"), orn: ORN, lamports, refund: &solana::text(&refund.pubkey()), filler: &solana::text(&live.filler.pubkey()), order_key: &keys, authority: w.solana_secret(), own: None, request: None },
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
    let found = find_funds(&env, &owner, &keys, SCAN, Some(&solana::text(&refund.pubkey())), None).unwrap();
    println!("  scanned {} addresses, found {} SOL, returned {} SOL to {:?}", found.scanned, found.found_sol, found.returned_sol, found.to);
    live_wait("the found SOL at the refund address", || balance(&refund) > before + 50_000_000);
    assert_eq!(balance_of(&sol, &one_time), 0);

    // What is left goes back to the funder.
    for key in payouts.iter().chain([&refund, &live.filler]) {
        let _ = send_back(&sol, key, &funder.pubkey());
    }
    println!("done; the funder has its SOL back");
}

fn balance_of(sol: &Solana, key: &Pubkey) -> u64 {
    sol.balance(key).unwrap()
}

/// A payment that landed is never paid again once its SOL moved on (into
/// the order or the swap's lock). While it still sits there untouched and
/// what's needed went up, only the difference is sent, once.
#[test]
fn a_landed_payment_is_never_paid_again() {
    let chain = Chain::new();
    let own = [61u8; 32];
    let to_key = [62u8; 32];
    let own_pub = Keypair::from_secret(&own).pubkey();
    let to = Keypair::from_secret(&to_key).pubkey();
    chain.pay(&own_pub, 500_000_000);
    let sol = chain.connect();
    let mut paid = None;
    assert_eq!(pay_once(&sol, &own, &to, 40_000_000, &mut paid, false).unwrap(), 0);
    assert_eq!(chain.sent(), 1);
    assert_eq!(chain.balance(&to), 40_000_000);
    // The lock was made and a little stayed behind (rent, fees): that
    // looks like a short payment, and is never paid again.
    chain.empty(&to);
    chain.pay(&to, 2_000_000);
    let sol = chain.connect();
    pay_once(&sol, &own, &to, 40_000_000, &mut paid, false).unwrap();
    assert_eq!(chain.sent(), 1, "never twice");
    pay_once(&sol, &own, &to, 60_000_000, &mut paid, false).unwrap();
    assert_eq!(chain.sent(), 1, "never twice");
}

/// Still untouched (no order opened from it yet): a rise in what's needed
/// after the payment landed is paid, the difference only, and once.
#[test]
fn a_landed_payment_still_untouched_is_topped_up_by_the_difference_once() {
    let chain = Chain::new();
    let own = [63u8; 32];
    let to = Keypair::from_secret(&[64u8; 32]).pubkey();
    chain.pay(&Keypair::from_secret(&own).pubkey(), 500_000_000);
    let sol = chain.connect();
    let mut paid = None;
    pay_once(&sol, &own, &to, 40_000_000, &mut paid, true).unwrap();
    let sol = chain.connect();
    assert_eq!(pay_once(&sol, &own, &to, 40_000_000, &mut paid, true).unwrap(), 0);
    assert_eq!(chain.sent(), 1, "paid in full: nothing more");
    pay_once(&sol, &own, &to, 41_000_000, &mut paid, true).unwrap();
    assert_eq!(chain.sent(), 2);
    let sol = chain.connect();
    pay_once(&sol, &own, &to, 41_000_000, &mut paid, true).unwrap();
    assert_eq!(chain.sent(), 2, "the difference once");
    assert_eq!(chain.balance(&to), 41_000_000);
    // A node behind the others shows nothing there yet: never paid on that.
    chain.empty(&to);
    let sol = chain.connect();
    pay_once(&sol, &own, &to, 41_000_000, &mut paid, true).unwrap();
    assert_eq!(chain.sent(), 2);
    // Nor on a node that still shows the amount before the top-up: what
    // Solana recorded for the payment itself counts.
    chain.pay(&to, 40_000_000);
    let sol = chain.connect();
    pay_once(&sol, &own, &to, 41_000_000, &mut paid, true).unwrap();
    assert_eq!(chain.sent(), 2, "never paid twice on a stale balance");
}

#[test]
fn a_book_order_is_gone_only_on_two_reads_30_s_apart() {
    let mut seen = None;
    assert!(!seen_gone(&mut seen, 1_000), "one read isn't believed");
    assert!(!seen_gone(&mut seen, 1_020), "20 s on: not yet");
    assert!(seen_gone(&mut seen, 1_031), "30 s on: gone");
    // A live read in between starts it again (the steps clear it).
    let mut seen = None;
    assert!(!seen_gone(&mut seen, 2_000));
    // An old read, more than five minutes before, doesn't count.
    assert!(!seen_gone(&mut seen, 2_400));
    assert!(seen_gone(&mut seen, 2_430));
}

#[test]
fn cancel_believes_an_order_gone_only_on_two_reads_30_s_apart() {
    let dir = folder("cancel-gone");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let book_key = [41u8; 32];
    let mine = serde_json::from_value::<KeptOrder>(serde_json::json!({
        "id": "b1", "role": "Buyer", "stage": "Open", "cluster": "mainnet", "program": program(), "order_pubkey": b58(&book_key),
        "orn": ORN, "lamports": 100_000_000u64, "hash": vec![0x11u8; 32], "buyer_orien": Hash32([0xab; 32]).to_string(),
        "buyer_sol": b58(&[1; 32]), "expiry": 1_900_000_000i64, "max_fill_window": 18_000, "created": 0, "book": true,
        "owner": owner, "authority_key": hex::encode([9u8; 32]) })).unwrap();
    change(&dir, |all| {
        all.push(mine.clone());
        Ok(())
    })
    .unwrap();
    // One read says the order is gone (a service behind the others): not believed.
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    cancel_buy_order(&env, "b1").unwrap();
    assert_eq!(only(&dir).stage, OrderStage::Cancelling);
    step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::Cancelling, "read again at once: still not");
    // It was live after all: the cancel is sent.
    chain.set_book(&book_key, book_bytes(&mine, ORN, &[]));
    let before = chain.sent();
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(chain.sent(), before + 1, "the cancel goes out");
    assert_eq!(only(&dir).stage, OrderStage::Cancelling);
    // Gone, and the cancel landed: cancelled.
    chain.0.lock().unwrap().accounts.remove(&b58(&book_key));
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    assert!(matches!(only(&dir).stage, OrderStage::Cancelled { .. }));

    // No cancel sent, two reads 30 s apart: cancelled too.
    change(&dir, |all| {
        all[0] = mine.clone();
        Ok(())
    })
    .unwrap();
    cancel_buy_order(&env, "b1").unwrap();
    step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::Cancelling);
    chain.0.lock().unwrap().time += 31;
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    assert!(matches!(only(&dir).stage, OrderStage::Cancelled { .. }));
}

#[test]
fn a_closing_order_waits_for_the_markets_final_word() {
    let dir = folder("closing");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let mine = serde_json::from_value::<KeptOrder>(serde_json::json!({
        "id": "b2", "role": "Buyer", "stage": "Open", "cluster": "mainnet", "program": program(), "order_pubkey": b58(&[42u8; 32]),
        "orn": ORN, "lamports": 100_000_000u64, "hash": vec![0x11u8; 32], "buyer_orien": Hash32([0xab; 32]).to_string(),
        "buyer_sol": b58(&[1; 32]), "expiry": 1_900_000_000i64, "max_fill_window": 18_000, "created": 0, "book": true,
        "owner": owner, "server_id": 5 })).unwrap();
    change(&dir, |all| {
        all.push(mine.clone());
        Ok(())
    })
    .unwrap();
    // Gone from Solana for good, but a part is still being decided.
    *market.mine.lock().unwrap() = serde_json::json!({ "orders": [{ "id": 5, "state": "closing", "orn_left": 0 }], "parts": [] });
    for _ in 0..2 {
        let sol = chain.connect();
        let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
        step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
        chain.0.lock().unwrap().time += 31;
    }
    assert_eq!(only(&dir).stage, OrderStage::Open, "nothing said until the Market's final word");
    *market.mine.lock().unwrap() = serde_json::json!({ "orders": [{ "id": 5, "state": "done", "orn_left": 0 }], "parts": [] });
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::Done);
}

#[test]
fn a_sale_drops_only_when_two_reads_30_s_apart_say_its_order_is_gone() {
    let dir = folder("sell-gone");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let buyer_orien = Hash32([0xab; 32]).to_string();
    let book_key = [51u8; 32];
    let seller_pay = [52u8; 32];
    chain.pay(&seller_pay, 1);
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let sample = serde_json::from_value::<KeptOrder>(serde_json::json!({
        "id": "x", "role": "Buyer", "stage": "Open", "cluster": "mainnet", "program": "x", "order_pubkey": "x",
        "orn": ORN, "lamports": 100_000_000u64, "hash": vec![0x11u8; 32], "buyer_orien": buyer_orien,
        "buyer_sol": b58(&[1; 32]), "expiry": 1_900_000_000i64, "max_fill_window": 18_000, "created": 0, "book": true })).unwrap();
    chain.pay(&[1; 32], 1);
    chain.pay(&[9; 32], 1);
    chain.set_book(&book_key, book_bytes(&sample, ORN, &[]));
    *market.part.lock().unwrap() = serde_json::json!({ "id": 3, "hash": hex::encode([0x44u8; 32]), "lamports": 50_000_000u64, "index": 1 });
    let orien = FakeOrien::new(false);
    fill_book_order(&env, &orien, &owner, Path::new("test.wallet"), 12, &b58(&book_key), ORN / 2, &buyer_orien, None, &b58(&seller_pay)).unwrap();
    // One read says the order is gone while the part is held: not believed.
    chain.0.lock().unwrap().accounts.remove(&b58(&book_key));
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &orien, &owner, Path::new("test.wallet")).unwrap();
    assert!(!matches!(only(&dir).stage, OrderStage::Cancelled { .. }), "one read isn't believed");
    assert!(market.posted.lock().unwrap().is_empty(), "nothing given up");
    // Thirty seconds on, still gone: the sale is dropped and the part freed.
    chain.0.lock().unwrap().time += 31;
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &orien, &owner, Path::new("test.wallet")).unwrap();
    assert!(matches!(only(&dir).stage, OrderStage::Cancelled { .. }));
}

/// A buy order of this wallet's, live on the book as the Market's number 5.
fn live_order(dir: &Path, owner: &str) -> KeptOrder {
    let mine = serde_json::from_value::<KeptOrder>(serde_json::json!({
        "id": "b5", "role": "Buyer", "stage": "Open", "cluster": "mainnet", "program": program(), "order_pubkey": b58(&[61u8; 32]),
        "orn": ORN, "lamports": 100_000_000u64, "hash": vec![0x11u8; 32], "buyer_orien": Hash32([0xab; 32]).to_string(),
        "buyer_sol": b58(&[1; 32]), "expiry": 1_900_000_000i64, "max_fill_window": 18_000, "created": 0, "book": true,
        "owner": owner, "server_id": 5 })).unwrap();
    change(dir, |all| {
        all.push(mine.clone());
        Ok(())
    })
    .unwrap();
    mine
}

#[test]
fn a_buy_order_tells_what_each_held_part_waits_for_until_it_is_gone() {
    let dir = folder("held");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let owner = wallet(&dir).address().to_string();
    let mine = live_order(&dir, &owner);
    let t = chain.0.lock().unwrap().time;
    let deadline = t + 4 * 3600;
    let says = |answer: Value| *market.mine.lock().unwrap() = answer;
    let filling = |states: &[(u8, &str)]| {
        // Another order's part under the same number is not this one's.
        let mut parts = vec![serde_json::json!({ "id": 8, "order": 6, "index": 2, "state": "filled", "created": 1 })];
        parts.extend(states.iter().map(|(index, state)| serde_json::json!({ "id": 9, "order": 5, "index": index, "state": state, "created": t - 40 })));
        serde_json::json!({ "orders": [], "parts": [], "filling": parts })
    };
    let step = || {
        let sol = chain.connect();
        step_all(&Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market }, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
        let order = only(&dir);
        (order.stage.clone(), view(&order))
    };
    let on_chain = |left: u64, parts: &[(u8, u8, [u8; 32], [u8; 32], u64, u64, i64)]| chain.set_book(&[61; 32], book_bytes(&mine, left, parts));
    let part = |index: u8, deadline: i64| (0, index, [0x33; 32], [7; 32], ORN / 4, 25_000_000, deadline);
    let states = |view: &View| view.parts.iter().map(|p| p.state.clone()).collect::<Vec<_>>();

    on_chain(ORN, &[]);
    assert!(step().1.parts.is_empty());

    // Taken. An older Market says nothing of it: told without a guess.
    on_chain(ORN * 3 / 4, &[part(2, deadline)]);
    says(serde_json::json!({ "orders": [], "parts": [] }));
    let (stage, seen) = step();
    assert_eq!(stage, OrderStage::Settling);
    assert!(!seen.can_cancel);
    let expected = PartView { orn: "1.25".into(), sol: "0.025".into(), since: t, send_by: deadline - 3 * 3600 - 1800, back_at: deadline, state: None };
    assert_eq!(seen.parts, [expected]);
    let json = serde_json::to_value(&seen).unwrap();
    assert_eq!((json["parts"][0]["sendBy"].as_i64(), json["parts"][0]["backAt"].as_i64()), (Some(deadline - 12_600), Some(deadline)));

    // The Market's word, step by step; what it said stays while it is silent.
    says(filling(&[(2, "reserved")]));
    let (_, seen) = step();
    assert_eq!((states(&seen), seen.parts[0].since), (vec![Some("waiting".into())], t - 40));
    says(filling(&[(2, "filled")]));
    assert_eq!(states(&step().1), [Some("sent".into())]);
    says(Value::Null);
    chain.0.lock().unwrap().time += 60;
    let (_, seen) = step();
    assert_eq!((states(&seen), seen.parts[0].since), (vec![Some("sent".into())], t - 40));

    // A second seller gives up: its SOL is held all the same.
    on_chain(ORN / 2, &[part(2, deadline), part(3, deadline + 60)]);
    says(filling(&[(2, "orn_claimed"), (3, "released")]));
    assert_eq!(states(&step().1), [Some("arrived".into()), Some("dropped".into())]);
    // The first is paid out and gone.
    on_chain(ORN / 2, &[part(3, deadline + 60)]);
    assert_eq!(states(&step().1), [Some("dropped".into())]);
    // Past its time nothing is held, though Solana still lists it.
    chain.0.lock().unwrap().time = deadline + 60;
    let (stage, seen) = step();
    assert_eq!(stage, OrderStage::Open);
    assert!(seen.can_cancel && seen.parts.is_empty());
    let kept: Vec<Value> = serde_json::from_slice(&fs::read(file(&dir)).unwrap()).unwrap();
    assert!(kept[0].get("held").is_none(), "nothing kept for older builds to carry along");
}

#[test]
fn cancel_on_an_order_that_closed_by_itself_says_how_it_closed() {
    let dir = folder("cancel-done");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let mine = serde_json::from_value::<KeptOrder>(serde_json::json!({
        "id": "b3", "role": "Buyer", "stage": "Open", "cluster": "mainnet", "program": program(), "order_pubkey": b58(&[43u8; 32]),
        "orn": ORN, "lamports": 100_000_000u64, "hash": vec![0x11u8; 32], "buyer_orien": Hash32([0xab; 32]).to_string(),
        "buyer_sol": b58(&[1; 32]), "expiry": 1_900_000_000i64, "max_fill_window": 18_000, "created": 0, "book": true,
        "owner": owner, "server_id": 6, "orn_left": ORN, "authority_key": hex::encode([9u8; 32]) })).unwrap();
    change(&dir, |all| {
        all.push(mine.clone());
        Ok(())
    })
    .unwrap();
    // Fully bought a moment ago: the order closed by itself, then Cancel was pressed.
    *market.mine.lock().unwrap() = serde_json::json!({ "orders": [{ "id": 6, "state": "done", "orn_left": 0 }], "parts": [] });
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    cancel_buy_order(&env, "b3").unwrap();
    chain.0.lock().unwrap().time += 31;
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::Done, "bought, not 'cancelled'");
    assert_eq!(only(&dir).orn_left, Some(0));
}

/// The wallet's own live buy order `id` (the Market's `server_id`), at `key`.
fn live_buy(id: &str, server_id: i64, key: u8, owner: &str) -> KeptOrder {
    serde_json::from_value(serde_json::json!({
        "id": id, "role": "Buyer", "stage": "Open", "cluster": "mainnet", "program": program(), "order_pubkey": b58(&[key; 32]),
        "orn": ORN, "lamports": 100_000_000u64, "hash": vec![0x11u8; 32], "buyer_orien": Hash32([0xab; 32]).to_string(),
        "buyer_sol": b58(&[1; 32]), "expiry": 1_900_000_000i64, "max_fill_window": 18_000, "created": 0, "book": true,
        "owner": owner, "server_id": server_id, "orn_left": ORN, "authority_key": hex::encode([9u8; 32]) }))
    .unwrap()
}

#[test]
fn a_landed_cancel_ends_the_order_before_the_market_sees_it_gone() {
    let dir = folder("cancel-landed");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let mine = live_buy("b4", 7, 44, &owner);
    change(&dir, |all| {
        all.push(mine.clone());
        Ok(())
    })
    .unwrap();
    // A quarter is left of it when Cancel is pressed: the rest was bought.
    chain.set_book(&[44u8; 32], book_bytes(&mine, ORN / 4, &[]));
    let sol = chain.connect();
    cancel_buy_order(&env(&dir, &sol, &market), "b4").unwrap();
    assert_eq!(*market.posted.lock().unwrap(), ["books/7/cancelling"], "off the public book now");
    chain.0.lock().unwrap().accounts.remove(&b58(&[44u8; 32]));
    let step = |said: serde_json::Value| {
        *market.mine.lock().unwrap() = said;
        let sol = chain.connect();
        step_all(&env(&dir, &sol, &market), &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
        only(&dir)
    };
    let open = serde_json::json!([{ "id": 7, "state": "open", "orn_left": ORN / 2 }]);
    // The Market is still deciding a part, or doesn't say: waited for.
    for state in ["reserved", "filled", "orn_claimed"] {
        assert_eq!(step(serde_json::json!({ "orders": open, "parts": [], "filling": [{ "order": 7, "state": state }] })).stage, OrderStage::Cancelling);
    }
    assert_eq!(step(serde_json::json!({ "orders": open, "parts": [] })).stage, OrderStage::Cancelling);
    // Nothing left to decide (another order's part doesn't matter): ended at once.
    let order = step(serde_json::json!({ "orders": open, "parts": [], "filling": [{ "order": 7, "state": "done" }, { "order": 8, "state": "filled" }] }));
    let OrderStage::Cancelled { why } = &order.stage else { panic!("{:?}", order.stage) };
    assert!(why.contains(&money::show((ORN - ORN / 4) as i128)), "what was bought by then: {why}");
}

#[test]
fn several_orders_cancelled_at_once_all_end_even_when_solana_is_busy() {
    let dir = folder("cancel-several");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let orders: Vec<KeptOrder> = (0..4u8).map(|i| live_buy(&format!("m{i}"), 20 + i64::from(i), 50 + i, &owner)).collect();
    change(&dir, |all| {
        all.extend(orders.iter().cloned());
        Ok(())
    })
    .unwrap();
    for (i, order) in orders.iter().enumerate() {
        chain.set_book(&[50 + i as u8; 32], book_bytes(order, ORN, &[]));
    }
    let before = chain.sent();
    let press = |ids: &[&str]| {
        std::thread::scope(|s| {
            for id in ids {
                let sol = chain.connect();
                let (dir, market) = (&dir, &market);
                s.spawn(move || cancel_buy_order(&env(dir, &sol, market), id).unwrap());
            }
        })
    };
    press(&["m0", "m1"]);
    assert_eq!(chain.sent(), before + 2);
    // Solana can't be read just then: taken all the same, and sent by the steps.
    chain.fail("getAccountInfo", true);
    press(&["m2", "m3"]);
    assert!(load(&dir).iter().all(|o| o.stage == OrderStage::Cancelling));
    assert_eq!(chain.sent(), before + 2);
    chain.fail("getAccountInfo", false);
    let step = || {
        let sol = chain.connect();
        step_all(&env(&dir, &sol, &market), &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap()
    };
    step();
    assert_eq!(chain.sent(), before + 4, "each cancel once");
    for i in 0..4u8 {
        chain.0.lock().unwrap().accounts.remove(&b58(&[50 + i; 32]));
    }
    *market.mine.lock().unwrap() = serde_json::json!({ "orders": (20..24).map(|id| serde_json::json!({ "id": id, "state": "open", "orn_left": ORN })).collect::<Vec<_>>(), "parts": [], "filling": [] });
    assert!(step().iter().all(|o| matches!(o.stage, OrderStage::Cancelled { .. })));
    assert_eq!(chain.sent(), before + 4);
}

#[test]
fn a_sale_whose_lock_is_signed_is_finished_never_dropped_on_a_later_clock_check() {
    let dir = folder("sell-signed");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let buyer_orien = Hash32([0xab; 32]).to_string();
    let book_key = [61u8; 32];
    let seller_pay = [62u8; 32];
    chain.pay(&seller_pay, 1);
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let sample = serde_json::from_value::<KeptOrder>(serde_json::json!({
        "id": "x", "role": "Buyer", "stage": "Open", "cluster": "mainnet", "program": "x", "order_pubkey": "x",
        "orn": ORN, "lamports": 100_000_000u64, "hash": vec![0x11u8; 32], "buyer_orien": buyer_orien,
        "buyer_sol": b58(&[1; 32]), "expiry": 1_900_000_000i64, "max_fill_window": 18_000, "created": 0, "book": true })).unwrap();
    chain.pay(&[1; 32], 1);
    chain.set_book(&book_key, book_bytes(&sample, ORN, &[]));
    let part_hash = [0x45u8; 32];
    *market.part.lock().unwrap() = serde_json::json!({ "id": 4, "hash": hex::encode(part_hash), "lamports": 50_000_000u64, "index": 1 });
    let signing = FakeOrien::new(true);
    fill_book_order(&env, &signing, &owner, Path::new("test.wallet"), 12, &b58(&book_key), ORN / 2, &buyer_orien, None, &b58(&seller_pay)).unwrap();
    // Its lock was signed earlier this epoch, to end at epoch 13; half an
    // hour on, the part's deadline is closer than a fresh lock would need.
    let kept = only(&dir);
    change(&dir, |all| {
        all[0].lock_until = 13;
        Ok(())
    })
    .unwrap();
    *signing.pending.lock().unwrap() = Some((kept.lock_from, kept.hash));
    let seller_key = solana::address(&b58(&seller_pay)).unwrap();
    chain.set_book(&book_key, book_bytes(&sample, ORN / 2, &[(0, 1, kept.hash, seller_key, ORN / 2, 50_000_000, 1_800_000_000 + 3 * 3600 + 600)]));
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &signing, &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::ReportingFill, "finished and watched, never dropped");
    assert_eq!(signing.locks.lock().unwrap().as_slice(), &[kept.lock_from], "at its own number");
    assert!(market.posted.lock().unwrap().is_empty(), "the part isn't given up");
}

#[test]
fn a_list_an_older_build_reads_keeps_a_newer_entry_and_never_overwrites_an_unreadable_file() {
    let dir = folder("lists-keep");
    let sample = serde_json::json!({
        "id": "b1", "role": "Buyer", "stage": "Open", "cluster": "mainnet", "program": "x", "order_pubkey": "x",
        "orn": ORN, "lamports": 100_000_000u64, "hash": vec![0x11u8; 32], "buyer_orien": Hash32([0xab; 32]).to_string(),
        "buyer_sol": b58(&[1; 32]), "expiry": 1_900_000_000i64, "max_fill_window": 18_000, "created": 0, "book": true });
    // A newer build's order (a stage this build doesn't know) beside ours.
    let mut newer = sample.clone();
    newer["id"] = "b2".into();
    newer["stage"] = "SomethingNew".into();
    fs::write(dir.join("funded-orders.json"), serde_json::to_vec(&serde_json::json!([sample, newer])).unwrap()).unwrap();
    change(&dir, |all| {
        assert_eq!(all.len(), 1, "only ours is stepped");
        all[0].reported = true;
        Ok(())
    })
    .unwrap();
    let back: Vec<serde_json::Value> = serde_json::from_slice(&fs::read(dir.join("funded-orders.json")).unwrap()).unwrap();
    assert_eq!(back.len(), 2, "the newer entry is written back as it was");
    assert!(back.iter().any(|v| v["stage"] == "SomethingNew"));
    // Offers and swaps the same way.
    fs::write(dir.join("exchange-offers.json"), br#"{"device":"d1","links":[{"offer":9,"future":true}]}"#).unwrap();
    offers::with_lists(&dir, |lists| {
        assert!(lists.links.links.is_empty());
        lists.links.device = Some("d2".into());
        Ok(())
    })
    .unwrap();
    let back: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("exchange-offers.json")).unwrap()).unwrap();
    assert_eq!(back["links"][0]["future"], true);
    // A file that isn't readable at all: nothing saved over it, and the step says so.
    fs::write(dir.join("funded-orders.json"), b"[{ broken").unwrap();
    assert!(change(&dir, |_| Ok(())).unwrap_err().contains("can't read"));
    assert_eq!(fs::read(dir.join("funded-orders.json")).unwrap(), b"[{ broken");
    fs::write(dir.join("exchange-offers.json"), b"{ broken").unwrap();
    assert!(offers::with_lists(&dir, |_| Ok(())).is_err());
    assert_eq!(fs::read(dir.join("exchange-offers.json")).unwrap(), b"{ broken");
}

#[test]
fn a_list_that_cant_be_read_stops_the_steps_and_sweeps_nothing() {
    let dir = folder("rescue-unknown");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    buy(&env, &w, &owner, &[1; 32], &chain);
    let order = only(&dir);
    chain.pay(&hex_key(&order), 300_000_000);
    // A newer build's entry in place of ours, with a field this one doesn't know.
    let mut entry = serde_json::to_value(&order).unwrap();
    entry["stage"] = "SomethingNew".into();
    fs::write(file(&dir), serde_json::to_vec(&vec![entry]).unwrap()).unwrap();
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    assert_eq!(rescue_now(&env), 0, "an order it can't read keeps its SOL");
    assert_eq!(chain.balance(&hex_key(&order)), 300_000_000);
    // A file that isn't readable: the step says so instead of showing nothing.
    fs::write(file(&dir), b"[{ broken").unwrap();
    assert!(step_all(&env, &FakeOrien::new(true), &owner, Path::new("test.wallet")).err().unwrap().contains("can't read"));
    assert_eq!(rescue_now(&env), 0);
}

#[test]
fn a_newer_builds_fields_survive_an_older_builds_save() {
    let dir = folder("extra-fields");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    buy(&env, &w, &owner, &[1; 32], &chain);
    let mut entry = serde_json::to_value(only(&dir)).unwrap();
    entry["from_the_future"] = serde_json::json!({ "x": 1 });
    fs::write(file(&dir), serde_json::to_vec(&vec![entry]).unwrap()).unwrap();
    change(&dir, |all| {
        all[0].reported = !all[0].reported;
        Ok(())
    })
    .unwrap();
    let back: Vec<serde_json::Value> = serde_json::from_slice(&fs::read(file(&dir)).unwrap()).unwrap();
    assert_eq!(back[0]["from_the_future"]["x"], 1);
    // Offers and swaps keep theirs too.
    fs::write(dir.join("exchange-offers.json"), br#"{"links":[]}"#).unwrap();
    offers::with_lists(&dir, |lists| {
        let mut link: offers::Link = serde_json::from_value(serde_json::json!({
            "offer": 3, "selling": true, "address": "a", "owner": "o", "cluster": "mainnet", "wallet": "w", "swap": null, "finished": false, "created": 1, "new_field": [1, 2] }))
        .map_err(|e| e.to_string())?;
        link.finished = true;
        lists.links.links.push(link);
        Ok(())
    })
    .unwrap();
    let back: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("exchange-offers.json")).unwrap()).unwrap();
    assert_eq!(back["links"][0]["new_field"][1], 2);
}

#[test]
fn find_my_funds_sweeps_nothing_while_a_list_has_entries_it_cant_read() {
    let dir = folder("find-unknown");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let keys = |i| w.order_key(i);
    let at = Keypair::from_secret(&w.order_key(37)).pubkey();
    chain.pay(&at, 200_000_000);
    let refund = [4u8; 32];
    chain.pay(&refund, 1);
    // A newer build's swap the scan can't see may be using that address.
    fs::write(dir.join("sol-swaps.json"), br#"[{"something":"new"}]"#).unwrap();
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    assert!(find_funds(&env, &owner, &keys, SCAN, Some(&b58(&refund)), None).err().unwrap().contains("can't read"));
    assert_eq!(chain.balance(&at), 200_000_000, "left where it is");
    // Gone: swept home as before.
    fs::remove_file(dir.join("sol-swaps.json")).unwrap();
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    assert_eq!(find_funds(&env, &owner, &keys, SCAN, Some(&b58(&refund)), None).unwrap().returned_sol, show_sol(200_000_000 - FEE));
}

// ---- New buy orders, followed -------------------------------------------------------

/// The follower steps new buy orders and nothing else, asks nothing of an
/// open that can't be final yet, and is done once they are on the order book.
#[test]
fn new_buy_orders_are_followed_alone_until_they_are_on_the_order_book() {
    let dir = folder("follow");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let own = own_address(&w);
    chain.pay(&own, 1_000_000_000);
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let id = own_buy(&env, &w, &owner, &b58(&own), 100_000_000).unwrap();
    // An older one, open: the ordinary steps look after it. It isn't on
    // the pretend Solana, so a step would note that.
    change(&dir, |all| {
        all.push(live_buy("older", 9, 77, &owner));
        Ok(())
    })
    .unwrap();
    let find = |id: &str| load(&dir).into_iter().find(|o| o.id == id).unwrap();
    let mut opened = HashMap::new();
    let follow = |opened: &mut HashMap<String, std::time::Instant>| {
        let sol = chain.connect();
        let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
        step_placed(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet"), opened).unwrap().1
    };
    assert!(follow(&mut opened));
    let order = find(&id);
    assert_eq!((order.stage.clone(), chain.sent()), (OrderStage::Opening, 2), "{:?}", order.problem);
    // Already there, but it is too soon to ask.
    chain.set_book(&solana::address(&order.order_pubkey).unwrap(), book_bytes(&order, ORN, &[]));
    assert!(follow(&mut opened));
    assert_eq!(find(&id).stage, OrderStage::Opening);
    *opened.get_mut(&id).unwrap() -= FINAL_AFTER;
    assert!(!follow(&mut opened), "none is on its way any more");
    assert!(opened.is_empty());
    assert_eq!(find(&id).stage, OrderStage::Open);
    assert_eq!(market.registered.lock().unwrap().len(), 1);
    assert_eq!(chain.sent(), 3, "paid once, opened once, and the rest sent back");
    let older = find("older");
    assert!(older.stage == OrderStage::Open && older.gone_seen.is_none() && older.problem.is_none());
}

/// Orders placed while others are stepped (which holds the list) never share
/// a number, and none is lost.
#[test]
fn orders_placed_at_once_while_others_are_stepped_never_share_a_number() {
    let dir = folder("numbers");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let own = own_address(&w);
    chain.pay(&own, 5_000_000_000);
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    std::thread::scope(|scope| {
        let (env, w, owner, own) = (&env, &w, &owner, &own);
        for _ in 0..4 {
            scope.spawn(move || own_buy(env, w, owner, &b58(own), 100_000_000).unwrap());
        }
        scope.spawn(move || {
            for _ in 0..8 {
                step_all(env, &FakeOrien::new(false), owner, Path::new("test.wallet")).unwrap();
            }
        });
    });
    let all = load(&dir);
    let numbers: std::collections::BTreeSet<_> = all.iter().map(|o| o.key_index.unwrap()).collect();
    assert_eq!((all.len(), numbers.len()), (4, 4));
}

// ---- When Solana can't be read ------------------------------------------------------
// (The free public services are busy, or can't be reached.)

/// A buy order paid and opened: its open sent, the order Opening.
fn opening(dir: &Path, chain: &Chain, market: &FakeMarket, w: &Wallet) -> (String, KeptOrder) {
    let owner = w.address().to_string();
    let sol = chain.connect();
    let env = env(dir, &sol, market);
    let id = buy(&env, w, &owner, &[1; 32], chain);
    let order = only(dir);
    chain.pay(&hex_key(&order), order.to_pay);
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    let order = only(dir);
    assert_eq!(order.stage, OrderStage::Opening, "{:?}", order.problem);
    assert!(order.open_sent);
    (id, order)
}

#[test]
fn an_open_that_is_final_goes_on_even_when_its_order_cant_be_read() {
    let dir = folder("open-final");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    opening(&dir, &chain, &market, &w);
    // The open is final, but no service will read the order's account. Nor
    // does the Market show it as final yet, which is no trouble so soon.
    chain.fail("getAccountInfo", true);
    let not_yet = "That Solana order isn't finalized yet. Try again in a moment.";
    change(&dir, |all| {
        all[0].sent.as_mut().unwrap().1 = now() as i64;
        Ok(())
    })
    .unwrap();
    *market.register_error.lock().unwrap() = Some(not_yet.into());
    *market.fail_register.lock().unwrap() = 1;
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
    step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    let order = only(&dir);
    assert_eq!(order.stage, OrderStage::Registering, "{:?}", order.problem);
    assert_eq!(order.problem, None);
    assert_eq!(chain.sent(), 2, "the open once, then what was left at its address goes back");
    // Minutes later it still isn't: said on the order, not a silent wait.
    change(&dir, |all| {
        all[0].sent.as_mut().unwrap().1 -= 200;
        Ok(())
    })
    .unwrap();
    *market.fail_register.lock().unwrap() = 1;
    step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(view(&only(&dir)).problem.as_deref(), Some(not_yet));
    // And anything else the Market says, at once.
    *market.register_error.lock().unwrap() = None;
    *market.fail_register.lock().unwrap() = 1;
    step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    let shown = view(&only(&dir));
    assert_eq!((shown.stage, shown.problem.as_deref()), ("registering", Some("The Market can't be reached.")));
    assert!(shown.can_cancel);
}

#[test]
fn an_open_is_never_taken_as_lost_while_solana_cant_say_how_it_went() {
    let dir = folder("open-unknown");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (_, order) = opening(&dir, &chain, &market, &w);
    let open = order.sent.clone().unwrap().0;
    let step = || {
        let sol = chain.connect();
        let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
        step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
        only(&dir)
    };
    // Long past the time to send it again, Solana can't say how the open went.
    chain.fail("getSignatureStatuses", true);
    chain.0.lock().unwrap().time += RESEND_SECONDS + 1;
    let order = step();
    assert_eq!((order.stage.clone(), order.problem.clone()), (OrderStage::Opening, None), "the order isn't there yet: waits");
    // Nor the order: the order says so.
    chain.fail("getAccountInfo", true);
    let order = step();
    assert_eq!(order.stage, OrderStage::Opening);
    assert!(order.problem.as_deref().is_some_and(|p| p.starts_with("Could not check Solana: ")), "{:?}", order.problem);
    assert!(view(&order).problem.is_some());
    assert_eq!(chain.sent(), 1, "never opened again on a read that failed");
    // Solana answers, and has no such transaction: opened again.
    chain.fail("getSignatureStatuses", false);
    chain.fail("getAccountInfo", false);
    chain.status(&open, Value::Null);
    let order = step();
    assert_eq!((order.stage.clone(), order.problem.clone()), (OrderStage::Funding, None));
    // (The pretend open took its fees and top-up: what's needed is there again.)
    chain.pay(&hex_key(&order), order.to_pay);
    let order = step();
    assert_eq!(order.stage, OrderStage::Opening, "{:?}", order.problem);
    assert_eq!(chain.sent(), 2);
    // Refused: opened again at once.
    chain.status(&order.sent.clone().unwrap().0, serde_json::json!({ "confirmationStatus": "processed", "err": { "InstructionError": [0, "Custom"] } }));
    assert_eq!(step().stage, OrderStage::Funding);
}

#[test]
fn a_payment_solana_cant_say_anything_about_is_never_sent_again() {
    let chain = Chain::new();
    let own = [65u8; 32];
    let to = Keypair::from_secret(&[66u8; 32]).pubkey();
    chain.pay(&Keypair::from_secret(&own).pubkey(), 500_000_000);
    let sol = chain.connect();
    let mut paid = None;
    pay_once(&sol, &own, &to, 40_000_000, &mut paid, true).unwrap();
    assert_eq!(chain.sent(), 1);
    // Nothing shows at the address, the payment couldn't land any more if
    // it hadn't, and Solana can't say whether it did.
    chain.empty(&to);
    chain.0.lock().unwrap().height = 2_000;
    chain.fail("getSignatureStatuses", true);
    let sol = chain.connect();
    for untouched in [true, false] {
        assert_eq!(pay_once(&sol, &own, &to, 40_000_000, &mut paid, untouched).unwrap(), 0);
    }
    assert_eq!(chain.sent(), 1, "never paid again on a read that failed");
    assert!(paid.is_some(), "still waited for");
    // Solana answers: it has no such payment. Only now is it paid again.
    chain.fail("getSignatureStatuses", false);
    chain.status(&paid.clone().unwrap().0, Value::Null);
    let sol = chain.connect();
    pay_once(&sol, &own, &to, 40_000_000, &mut paid, true).unwrap();
    assert_eq!(chain.sent(), 2);
}

#[test]
fn an_order_whose_open_was_sent_is_never_paid_from_the_wallet_again() {
    let dir = folder("own-pay-opened");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let own = own_address(&w);
    chain.pay(&own, 1_000_000_000);
    let sol = chain.connect();
    let env = env(&dir, &sol, &market);
    let id = own_buy(&env, &w, &owner, &b58(&own), 100_000_000).unwrap();
    let payment = only(&dir).auto_paid.clone().unwrap().0;
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    let order = only(&dir);
    assert_eq!(order.stage, OrderStage::Opening);
    assert_eq!(chain.sent(), 2, "paid, then opened");
    // The open landed (its SOL is in the order) but no service shows it or
    // the order: back to Funding. Nor the payment, which can't land now.
    chain.status(&order.sent.clone().unwrap().0, Value::Null);
    chain.status(&payment, Value::Null);
    chain.empty(&hex_key(&order));
    chain.0.lock().unwrap().time += RESEND_SECONDS + 1;
    chain.0.lock().unwrap().height = 2_000;
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    assert_eq!(only(&dir).stage, OrderStage::Funding);
    for _ in 0..2 {
        pay_order(&env, &id, &w.solana_devnet_secret()).unwrap();
        step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
    }
    assert_eq!(chain.sent(), 2, "never paid again from the wallet once an open was sent");
    assert_eq!(only(&dir).auto_paid.map(|p| p.0), Some(payment));
}

#[test]
fn an_order_cancelled_while_opening_is_cancelled_on_solana_once_solana_answers() {
    let dir = folder("cancel-opening");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (id, order) = opening(&dir, &chain, &market, &w);
    assert!(view(&order).can_cancel, "an order still opening can be cancelled");
    let order_pk = solana::address(&order.order_pubkey).unwrap();
    let step = || {
        let sol = chain.connect();
        let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
        step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
        only(&dir)
    };
    // The open landed (its SOL is in the order), and Solana can't be read.
    chain.empty(&hex_key(&order));
    chain.set_book(&order_pk, book_bytes(&order, ORN, &[]));
    chain.fail("getAccountInfo", true);
    chain.fail("getSignatureStatuses", true);
    assert!(step().problem.is_some_and(|p| p.starts_with("Could not check Solana: ")));
    let sol = chain.connect();
    cancel_buy_order(&Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market }, &id).unwrap();
    assert!(matches!(only(&dir).stage, OrderStage::Cancelled { .. }));
    // A quarter of an hour on, still not: kept, and it says why.
    change(&dir, |all| {
        all[0].cancelled_at = Some(now() - 901);
        Ok(())
    })
    .unwrap();
    chain.0.lock().unwrap().time += RESEND_SECONDS + 1;
    let before = chain.sent();
    step();
    let order = step();
    assert!(!order.finished(), "kept while its order may still hold the SOL");
    assert!(order.problem.as_deref().is_some_and(|p| p.starts_with("Could not check Solana: ")), "{:?}", order.problem);
    assert_eq!(chain.sent(), before);
    // Solana answers: the order is there, so it is cancelled, once.
    chain.fail("getAccountInfo", false);
    chain.fail("getSignatureStatuses", false);
    assert_eq!(step().stage, OrderStage::Cancelling);
    assert_eq!(chain.sent(), before + 1, "the cancel");
    step();
    assert_eq!(chain.sent(), before + 1, "not again before it could have landed");
    // It landed: the order is gone for sure, and let go of.
    chain.0.lock().unwrap().accounts.remove(&b58(&order_pk));
    let order = step();
    assert!(matches!(order.stage, OrderStage::Cancelled { .. }));
    assert!(order.finished());
    assert_eq!(order.problem, None);
    assert_eq!(chain.sent(), before + 1);
}

#[test]
fn a_cancelled_order_is_watched_only_until_its_expiry_and_never_if_the_market_has_it() {
    let dir = folder("cancel-bounds");
    let (chain, market) = (Chain::new(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let book_key = [44u8; 32];
    let t = chain.0.lock().unwrap().time;
    // Cancelled before it went live, a while ago, with an open sent.
    let place = |server_id: Option<i64>, expiry: i64| {
        let order = serde_json::from_value::<KeptOrder>(serde_json::json!({
            "id": "b4", "role": "Buyer", "stage": { "Cancelled": { "why": "cancelled" } }, "cluster": "mainnet",
            "program": program(), "order_pubkey": b58(&book_key), "orn": ORN, "lamports": 100_000_000u64,
            "hash": vec![0x11u8; 32], "buyer_orien": Hash32([0xab; 32]).to_string(), "buyer_sol": b58(&[1; 32]),
            "expiry": expiry, "max_fill_window": 18_000, "created": 0, "book": true, "owner": owner,
            "authority_key": hex::encode([9u8; 32]), "cancelled_at": now() - 1_000, "server_id": server_id }))
        .unwrap();
        change(&dir, |all| {
            all.clear();
            all.push(order);
            Ok(())
        })
        .unwrap();
    };
    let step = || {
        let sol = chain.connect();
        let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &market };
        step_all(&env, &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
        only(&dir)
    };
    // On the Market (it has its number): never cancelled by this step.
    let live = serde_json::from_value::<KeptOrder>(serde_json::json!({
        "id": "x", "role": "Buyer", "stage": "Open", "cluster": "mainnet", "program": "x", "order_pubkey": "x",
        "orn": ORN, "lamports": 100_000_000u64, "hash": vec![0x11u8; 32], "buyer_orien": Hash32([0xab; 32]).to_string(),
        "buyer_sol": b58(&[1; 32]), "expiry": 0, "max_fill_window": 18_000, "created": 0 }))
    .unwrap();
    chain.set_book(&book_key, book_bytes(&live, ORN, &[]));
    place(Some(5), t + 1_000);
    assert!(step().finished());
    assert_eq!(chain.sent(), 0);
    // Solana can't be read: watched until the order's expiry, then let go.
    chain.fail("getAccountInfo", true);
    place(None, t + 1_000);
    let order = step();
    assert!(!order.finished() && order.problem.is_some());
    place(None, t - 1);
    let order = step();
    assert!(order.finished() && order.problem.is_none());
    assert_eq!(chain.sent(), 0);
    // Solana answers that it isn't there: believed on two reads 30 s apart.
    chain.fail("getAccountInfo", false);
    chain.0.lock().unwrap().accounts.clear();
    place(None, t + 1_000);
    assert!(!step().finished(), "one read isn't believed");
    chain.0.lock().unwrap().time += 31;
    let order = step();
    assert!(order.finished() && order.problem.is_none());
    assert_eq!(chain.sent(), 0);
}

// ---- Several services, one of them no good -------------------------------------------
// One good answer is enough; only "it isn't there" takes a second one.

use Service::{Behind, Down, Good, SaysMissing};

/// The services as the wallet has them (two free ones and Orien's own), with
/// one that is good and the rest not.
const ONE_GOOD: [[Service; 3]; 5] = [[Good, Down, Down], [Down, Good, Down], [Behind, Good, Down], [SaysMissing, Good, Down], [Good, SaysMissing, Behind]];

/// Placed, paid once, opened, put on the board, left alone while it is
/// live, and cancelled, all on one good service.
#[test]
fn a_buy_order_goes_all_the_way_on_one_good_service() {
    std::thread::scope(|scope| {
        for (n, services) in ONE_GOOD.into_iter().enumerate() {
            scope.spawn(move || {
                let dir = folder(&format!("one-good-{n}"));
                let (chain, market) = (Chain::now(), FakeMarket::default());
                let w = wallet(&dir);
                let owner = w.address().to_string();
                let own = own_address(&w);
                chain.pay(&own, 1_000_000_000);
                let sol = chain.through(&services);
                let id = own_buy(&env(&dir, &sol, &market), &w, &owner, &b58(&own), 100_000_000).unwrap_or_else(|e| panic!("{services:?}: {e}"));
                let order = only(&dir);
                assert_eq!((chain.sent(), order.short_by), (1, 0), "{services:?}");
                assert_eq!(chain.balance(&hex_key(&order)), order.to_pay, "{services:?}");
                let step = || {
                    let sol = chain.through(&services);
                    step_all(&env(&dir, &sol, &market), &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
                    let order = only(&dir);
                    assert_eq!(order.problem, None, "{services:?}");
                    order
                };
                assert_eq!(step().stage, OrderStage::Opening, "{services:?}");
                let order_pk = solana::address(&order.order_pubkey).unwrap();
                chain.set_book(&order_pk, book_bytes(&order, ORN, &[]));
                assert_eq!(step().stage, OrderStage::Open, "{services:?}");
                // Live, however long a service says it isn't there.
                let before = chain.sent();
                for _ in 0..3 {
                    chain.0.lock().unwrap().time += 31;
                    assert_eq!(step().stage, OrderStage::Open, "{services:?}");
                }
                assert_eq!(chain.sent(), before, "{services:?}");
                // Cancelled: known gone from the cancel itself.
                let sol = chain.through(&services);
                cancel_buy_order(&env(&dir, &sol, &market), &id).unwrap();
                assert_eq!(chain.sent(), before + 1, "{services:?}");
                chain.0.lock().unwrap().accounts.remove(&b58(&order_pk));
                assert!(matches!(step().stage, OrderStage::Cancelled { .. }), "{services:?}");
            });
        }
    });
}

/// A service that is behind is no good by itself, nor is one that answers
/// nothing: no order, no payment.
#[test]
fn a_buy_order_is_not_placed_on_a_service_that_is_behind() {
    for services in [[Behind, Down, Down], [Down, Down, Down]] {
        let dir = folder("only-behind");
        let (chain, market) = (Chain::now(), FakeMarket::default());
        let w = wallet(&dir);
        let own = own_address(&w);
        chain.pay(&own, 1_000_000_000);
        let sol = chain.through(&services);
        assert_eq!(own_buy(&env(&dir, &sol, &market), &w, &w.address().to_string(), &b58(&own), 100_000_000).unwrap_err(), NO_SOLANA);
        assert_eq!((load(&dir).len(), chain.sent()), (0, 0));
    }
}

/// The only service that answers wrongly says a live order is gone: it stays
/// as it is and says nothing, until the Market or a second service agrees.
#[test]
fn one_service_never_closes_a_live_order() {
    let dir = folder("one-says-gone");
    let (chain, market) = (Chain::now(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let live = serde_json::from_value::<KeptOrder>(serde_json::json!({
        "id": "b9", "role": "Buyer", "stage": "Open", "cluster": "mainnet", "program": program(), "order_pubkey": b58(&[45u8; 32]),
        "orn": ORN, "lamports": 100_000_000u64, "hash": vec![0x11u8; 32], "buyer_orien": Hash32([0xab; 32]).to_string(),
        "buyer_sol": b58(&[1; 32]), "expiry": 1_900_000_000i64, "max_fill_window": 18_000, "created": 0, "book": true,
        "owner": owner, "server_id": 5, "orn_left": ORN, "authority_key": hex::encode([9u8; 32]) }))
    .unwrap();
    let place = || {
        change(&dir, |all| {
            *all = vec![live.clone()];
            Ok(())
        })
        .unwrap()
    };
    let step = |services: &[Service]| {
        let sol = chain.through(services);
        step_all(&env(&dir, &sol, &market), &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
        chain.0.lock().unwrap().time += 31;
        only(&dir)
    };
    place();
    for _ in 0..3 {
        let order = step(&[Down, SaysMissing, Down]);
        assert_eq!((order.stage, order.problem), (OrderStage::Open, None));
    }
    // Cancel pressed meanwhile: not taken as cancelled either.
    let sol = chain.through(&[SaysMissing, Down, Down]);
    cancel_buy_order(&env(&dir, &sol, &market), "b9").unwrap();
    for _ in 0..3 {
        assert_eq!(step(&[SaysMissing, Down, Down]).stage, OrderStage::Cancelling);
    }
    // The good service is back and shows it: the cancel goes out.
    chain.set_book(&[45u8; 32], book_bytes(&live, ORN, &[]));
    let before = chain.sent();
    step(&[SaysMissing, Good, Down]);
    assert_eq!(chain.sent(), before + 1);

    // The Market says it closed too: that is the second one.
    place();
    chain.0.lock().unwrap().accounts.clear();
    *market.mine.lock().unwrap() = serde_json::json!({ "orders": [{ "id": 5, "state": "done", "orn_left": 0 }], "parts": [] });
    assert_eq!(step(&[SaysMissing, Down, Down]).stage, OrderStage::Done);
    // Or two services do, 30 s apart, as before.
    place();
    *market.mine.lock().unwrap() = serde_json::json!({ "orders": [], "parts": [] });
    assert_eq!(step(&[SaysMissing, Good, Down]).stage, OrderStage::Open);
    assert!(matches!(step(&[SaysMissing, Good, Down]).stage, OrderStage::Cancelled { .. }));
}

/// A payment is made again only once two services say it never landed.
#[test]
fn one_service_never_makes_a_payment_go_twice() {
    let chain = Chain::now();
    let own = [71u8; 32];
    let to = Keypair::from_secret(&[72u8; 32]).pubkey();
    chain.pay(&Keypair::from_secret(&own).pubkey(), 500_000_000);
    let mut paid = None;
    pay_once(&chain.through(&[Good, Down, Down]), &own, &to, 40_000_000, &mut paid, true).unwrap();
    assert_eq!(chain.sent(), 1);
    // It landed and moved on. One service has never heard of it, and it is
    // past its time.
    chain.empty(&to);
    chain.0.lock().unwrap().height = 2_000;
    for services in [[SaysMissing, Down, Down], [SaysMissing, Good, Down], [SaysMissing, Behind, Good], [Behind, SaysMissing, Down]] {
        for untouched in [true, false] {
            pay_once(&chain.through(&services), &own, &to, 40_000_000, &mut paid, untouched).unwrap();
            assert_eq!(chain.sent(), 1, "{services:?}");
        }
    }
    // One that is behind doesn't have it because its time isn't over there.
    chain.status(&paid.clone().unwrap().0, Value::Null);
    let behind = {
        chain.0.lock().unwrap().height = 900;
        let sol = chain.through(&[Behind, SaysMissing, Down]);
        chain.0.lock().unwrap().height = 2_000;
        sol
    };
    pay_once(&behind, &own, &to, 40_000_000, &mut paid, true).unwrap();
    assert_eq!(chain.sent(), 1);
    // Two say so: paid again, once.
    pay_once(&chain.through(&[SaysMissing, Good, Down]), &own, &to, 40_000_000, &mut paid, true).unwrap();
    assert_eq!(chain.sent(), 2);
}

/// This wallet's files are lost, and the only service that answers doesn't
/// have the address of its first order: the Market knows it.
#[test]
fn a_number_only_one_service_calls_free_is_checked_with_the_market() {
    let dir = folder("one-says-free");
    let (chain, market) = (Chain::now(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let keys = |i| w.order_key(i);
    let first = solana::text(&Keypair::from_secret(&derive(w.order_key(0)).order).pubkey());
    let next = |services: &[Service]| {
        let sol = chain.through(services);
        next_index(&env(&dir, &sol, &market), &owner, &PROGRAM, &keys).unwrap()
    };
    assert_eq!(next(&[SaysMissing, Down, Down]), 0);
    *market.mine.lock().unwrap() = serde_json::json!({ "orders": [{ "id": 5, "state": "done", "order_pubkey": first }], "parts": [] });
    assert_eq!(next(&[SaysMissing, Down, Down]), 1);
    // A service that has the address in its history settles it as well.
    *market.mine.lock().unwrap() = serde_json::json!({ "orders": [], "parts": [] });
    chain.pay(&solana::address(&first).unwrap(), 1);
    assert_eq!(next(&[SaysMissing, Good, Down]), 1);
}

/// Selling into a buy order on one good service: the ORN are locked once,
/// for a part that service shows, and the sale is done once it is paid.
#[test]
fn a_sale_goes_all_the_way_on_one_good_service() {
    std::thread::scope(|scope| {
        for (n, services) in ONE_GOOD.into_iter().enumerate() {
            scope.spawn(move || {
                let dir = folder(&format!("one-good-sale-{n}"));
                let (chain, market) = (Chain::now(), FakeMarket::default());
                let w = wallet(&dir);
                let owner = w.address().to_string();
                let (buyer_orien, book_key, seller_pay) = (Hash32([0xab; 32]).to_string(), [81u8; 32], [82u8; 32]);
                let order = serde_json::from_value::<KeptOrder>(serde_json::json!({
                    "id": "x", "role": "Buyer", "stage": "Open", "cluster": "mainnet", "program": "x", "order_pubkey": "x",
                    "orn": ORN, "lamports": 100_000_000u64, "hash": vec![0x11u8; 32], "buyer_orien": buyer_orien,
                    "buyer_sol": b58(&[1; 32]), "expiry": 1_900_000_000i64, "max_fill_window": 18_000, "created": 0, "book": true })).unwrap();
                chain.set_book(&book_key, book_bytes(&order, ORN, &[]));
                let hash = [0x33u8; 32];
                *market.part.lock().unwrap() = serde_json::json!({ "id": 9, "hash": hex::encode(hash), "lamports": 50_000_000u64, "index": 4 });
                let orien = FakeOrien::new(true);
                let sol = chain.through(&services);
                fill_book_order(&env(&dir, &sol, &market), &orien, &owner, Path::new("test.wallet"), 12, &b58(&book_key), ORN / 2, &buyer_orien, None, &b58(&seller_pay))
                    .unwrap_or_else(|e| panic!("{services:?}: {e}"));
                let step = || {
                    let sol = chain.through(&services);
                    step_all(&env(&dir, &sol, &market), &orien, &owner, Path::new("test.wallet")).unwrap();
                    let order = only(&dir);
                    assert_eq!(order.problem, None, "{services:?}");
                    order.stage
                };
                // Not reserved on Solana yet: no ORN are locked.
                assert_eq!(step(), OrderStage::Reserving, "{services:?}");
                assert!(orien.locks.lock().unwrap().is_empty());
                let deadline = chain.0.lock().unwrap().time + 5 * 3_600;
                chain.set_book(&book_key, book_bytes(&order, ORN / 2, &[(0, 4, hash, seller_pay, ORN / 2, 50_000_000, deadline)]));
                assert_eq!(step(), OrderStage::ReportingFill, "{services:?}");
                assert_eq!(orien.locks.lock().unwrap().len(), 1, "{services:?}");
                assert_eq!(step(), OrderStage::ReportingFill, "{services:?}");
                // The Market gives the part up by mistake while it is there.
                *market.mine.lock().unwrap() = serde_json::json!({ "orders": [], "parts": [{ "id": 9, "state": "released" }] });
                assert_eq!(step(), OrderStage::ReportingFill, "{services:?}");
                // Paid, and the whole order closed with it.
                chain.0.lock().unwrap().accounts.clear();
                *orien.claimed.lock().unwrap() = Some([0x44; 32]);
                *market.mine.lock().unwrap() = serde_json::json!({ "orders": [], "parts": [{ "id": 9, "state": "done" }] });
                assert_eq!(step(), OrderStage::Done, "{services:?}");
            });
        }
    });
}

/// The only service that answers doesn't show a part the seller's ORN are
/// locked for: never given up on its word, whatever the Market says.
#[test]
fn one_service_never_makes_a_seller_give_a_part_up() {
    let dir = folder("one-says-no-part");
    let (chain, market) = (Chain::now(), FakeMarket::default());
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let sale = serde_json::from_value::<KeptOrder>(serde_json::json!({
        "id": "part-9", "role": "Seller", "stage": "ReportingFill", "cluster": "mainnet", "program": program(), "order_pubkey": b58(&[83u8; 32]),
        "orn": ORN, "lamports": 100_000_000u64, "hash": vec![0x11u8; 32], "buyer_orien": Hash32([0xab; 32]).to_string(),
        "buyer_sol": b58(&[1; 32]), "seller_sol": b58(&[82; 32]), "expiry": 1_900_000_000i64, "max_fill_window": 18_000, "created": 0, "book": true,
        "owner": owner, "part_id": 9, "index": 4, "lock_seq": 7, "reported": true }))
    .unwrap();
    change(&dir, |all| {
        all.push(sale);
        Ok(())
    })
    .unwrap();
    *market.mine.lock().unwrap() = serde_json::json!({ "orders": [], "parts": [{ "id": 9, "state": "released" }] });
    let step = |services: &[Service]| {
        let sol = chain.through(services);
        step_all(&env(&dir, &sol, &market), &FakeOrien::new(false), &owner, Path::new("test.wallet")).unwrap();
        only(&dir).stage
    };
    assert_eq!(step(&[SaysMissing, Down, Down]), OrderStage::ReportingFill);
    assert!(matches!(step(&[SaysMissing, Good, Down]), OrderStage::Cancelled { .. }), "two say so");
}
