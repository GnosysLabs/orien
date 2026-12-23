//! Buy orders through the free public Solana services: by themselves, and
//! where they stand in for a paid one that is out of credits. One that shows an order is enough; a "missing"
//! from them closes nothing until at least two say so for long enough.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use base64::Engine;
use http_body_util::BodyExt;
use orien_market::api::{App, COOKIE, router, sign_in_for_tests, store_for_tests};
use orien_market::books::{BookChain, FakeBookChain, LiveBookChain};
use orien_market::images::Folder;
use orien_market::mail::Mailer;
use orien_market::order_solana::{OrderSolana, not_seen_yet};
use orien_market::orders::{LiveOrderChain, OrderChain};
use orien_market::prices::Prices;
use orien_market::screen::Screener;
use orien_market::store::Store;
use orien_market::wallets::Fake;
use orien_swap::book::{self, BOOK_LEN, BookAccount, BookTerms, MIN_PART, Secrets};
use orien_swap::order::{self, OrderAccount, OrderTerms, STATE_OPEN};
use orien_swap::solana::{self, Account, Keypair, Pubkey};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tower::ServiceExt;

const MARKET: &str = "0000000000000000000000000000000000000000000000000000000000000abc";
const ORN: u64 = 1_000_000_000;
const SOL: u64 = 1_000_000_000;
const NOW: i64 = 1_800_000_000;
/// The Market's relayer, which fills the parts.
const RELAYER: [u8; 32] = [9; 32];

fn folder() -> Folder {
    let mut random = [0u8; 8];
    getrandom::fill(&mut random).unwrap();
    Folder::open(&std::env::temp_dir().join(format!("orien-market-test-{}", hex::encode(random)))).unwrap()
}

/// A pretend Solana service on this computer, answering each JSON-RPC call
/// with `answer(method, params)`: a result, or an HTTP status and body.
/// It keeps the methods it was asked.
struct Service {
    url: String,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Service {
    fn asked(&self, method: &str) -> usize {
        self.asked.lock().unwrap().iter().filter(|m| *m == method).count()
    }
    fn asked_at_all(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

type Answer = dyn Fn(&str, &Value) -> Result<Value, (u16, String)> + Send + Sync;

fn service(answer: impl Fn(&str, &Value) -> Result<Value, (u16, String)> + Send + Sync + 'static) -> Service {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let answer: Arc<Answer> = Arc::new(answer);
    let kept = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let (answer, kept) = (answer.clone(), kept.clone());
            std::thread::spawn(move || serve(stream, &*answer, &kept));
        }
    });
    Service { url, asked }
}

fn serve(mut stream: std::net::TcpStream, answer: &Answer, asked: &Mutex<Vec<String>>) {
    let (mut got, mut chunk) = (Vec::new(), [0u8; 4096]);
    let body_at = loop {
        if let Some(at) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => got.extend_from_slice(&chunk[..n]),
        }
    };
    let head = String::from_utf8_lossy(&got[..body_at]).to_lowercase();
    let length = head.lines().find_map(|line| line.strip_prefix("content-length:")).and_then(|n| n.trim().parse::<usize>().ok()).unwrap_or(0);
    while got.len() < body_at + length {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => got.extend_from_slice(&chunk[..n]),
        }
    }
    let request: Value = serde_json::from_slice(&got[body_at..body_at + length]).unwrap_or(Value::Null);
    let method = request["method"].as_str().unwrap_or_default().to_string();
    asked.lock().unwrap().push(method.clone());
    let (status, body) = match answer(&method, &request["params"]) {
        Ok(result) => (200, json!({ "jsonrpc": "2.0", "id": 1, "result": result }).to_string()),
        Err(refused) => refused,
    };
    let _ = write!(stream, "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
}

/// A paid service once its credits are used up: 429 to everything.
fn out_of_credits() -> Service {
    service(|_, _| Err((429, r#"{"jsonrpc":"2.0","error":{"code":-32429,"message":"max usage reached"},"id":1}"#.into())))
}

/// The slot the pretend services are at, unless one is behind.
const SLOT: u64 = 300_000_000;

/// This computer's own clock.
fn here() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64
}

/// Solana's Clock account, for a service at `slot` with the time `time`.
fn clock_json(slot: u64, time: i64) -> Value {
    let mut data = vec![0u8; 40];
    data[..8].copy_from_slice(&slot.to_le_bytes());
    data[32..].copy_from_slice(&time.to_le_bytes());
    account_json(&Account { lamports: 1, owner: solana::address("Sysvar1111111111111111111111111111111111111").unwrap(), data, executable: false })
}

/// A working Solana service: Solana's time from `clock`, and the accounts
/// in `accounts` (by address), others missing.
fn solana_service(clock: Arc<AtomicI64>, accounts: HashMap<String, Value>) -> Service {
    solana_service_behind(0, clock, accounts)
}

/// The same, `behind` seconds behind the others and this computer's clock.
fn solana_service_behind(behind: i64, clock: Arc<AtomicI64>, accounts: HashMap<String, Value>) -> Service {
    let slot = SLOT - behind as u64 * 5 / 2;
    service(move |method, params| {
        Ok(match method {
            "getAccountInfo" if params[0] == "SysvarC1ock11111111111111111111111111111111" => json!({ "context": { "slot": slot }, "value": clock_json(slot, here() - 15 - behind) }),
            // The slot is the time, so each time has its own block.
            "getSlot" => json!(clock.load(Ordering::SeqCst)),
            "getBlockTime" => params[0].clone(),
            "getMultipleAccounts" => {
                let of = |who: &Value| if who == "SysvarC1ock11111111111111111111111111111111" { clock_json(slot, here() - 15 - behind + clock.load(Ordering::SeqCst) - NOW) } else { accounts.get(who.as_str().unwrap_or_default()).cloned().unwrap_or(Value::Null) };
                json!({ "context": { "slot": slot }, "value": params[0].as_array().unwrap().iter().map(of).collect::<Vec<_>>() })
            }
            "getAccountInfo" => json!({ "context": { "slot": slot }, "value": accounts.get(params[0].as_str().unwrap_or_default()).cloned().unwrap_or(Value::Null) }),
            "getLatestBlockhash" => json!({ "context": { "slot": slot }, "value": { "blockhash": solana::text(&[if behind == 0 { 7 } else { 6 }; 32]), "lastValidBlockHeight": slot + 150 } }),
            "sendTransaction" => json!(solana::text(&[8; 64])),
            "getSignatureStatuses" => json!({ "context": { "slot": slot }, "value": [null] }),
            _ => return Err((400, "not pretended".into())),
        })
    })
}

fn program() -> Pubkey {
    solana::address(book::DEVNET_BOOK_PROGRAM).unwrap()
}

fn filler() -> Pubkey {
    Keypair::from_secret(&RELAYER).pubkey()
}

fn secrets() -> Vec<[u8; 32]> {
    (0..64u8).map(|i| [i ^ 0x5a; 32]).collect()
}

/// 1,000 ORN for 0.5 SOL, filled by this Market.
fn book_order() -> BookAccount {
    BookAccount {
        terms: BookTerms {
            root: Secrets::from_secrets(&secrets()).unwrap().root(),
            buyer: [0x22; 32],
            authority: [0x22; 32],
            filler: filler(),
            buyer_orien: [0xab; 32],
            orn_total: 1000 * ORN,
            lamports_total: SOL / 2,
            expiry: NOW + 7 * 24 * 3600,
            max_fill_window: 4 * 3600,
            min_part: MIN_PART,
        },
        orn_left: 1000 * ORN,
        lamports_left: SOL / 2,
        used: 0,
        parts: Vec::new(),
    }
}

/// An `orien-book` account's bytes, as the program writes them.
fn book_account(acct: &BookAccount) -> Account {
    let mut d = vec![0u8; BOOK_LEN as usize];
    let mut put = |at: usize, bytes: &[u8]| d[at..at + bytes.len()].copy_from_slice(bytes);
    put(0, &[1]);
    put(1, &acct.terms.root);
    put(33, &acct.terms.buyer);
    put(65, &acct.terms.authority);
    put(97, &acct.terms.filler);
    put(129, &acct.terms.buyer_orien);
    put(161, &acct.terms.orn_total.to_le_bytes());
    put(169, &acct.terms.lamports_total.to_le_bytes());
    put(177, &acct.terms.expiry.to_le_bytes());
    put(185, &acct.terms.max_fill_window.to_le_bytes());
    put(193, &acct.terms.min_part.to_le_bytes());
    put(201, &acct.orn_left.to_le_bytes());
    put(209, &acct.lamports_left.to_le_bytes());
    put(217, &acct.used.to_le_bytes());
    for p in &acct.parts {
        let at = 225 + p.slot as usize * 90;
        put(at, &[1, p.index]);
        put(at + 2, &p.hash);
        put(at + 34, &p.seller);
        put(at + 66, &p.orn.to_le_bytes());
        put(at + 74, &p.lamports.to_le_bytes());
        put(at + 82, &p.deadline.to_le_bytes());
    }
    Account { lamports: acct.terms.lamports_total + 5_000_000, owner: program(), data: d, executable: false }
}

/// An account as getAccountInfo gives it.
fn account_json(account: &Account) -> Value {
    json!({
        "lamports": account.lamports,
        "owner": solana::text(&account.owner),
        "data": [base64::engine::general_purpose::STANDARD.encode(&account.data), "base64"],
        "executable": account.executable,
        "rentEpoch": 0,
    })
}

fn market(solana: Arc<OrderSolana>) -> Arc<App> {
    let book = LiveBookChain::new(solana.clone(), book::DEVNET_BOOK_PROGRAM, Some(RELAYER)).unwrap();
    let funded = LiveOrderChain::new(solana, order::DEVNET_ORDER_PROGRAM, Some(RELAYER)).unwrap();
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), Arc::new(Fake::default()), MARKET)
        .unwrap()
        .with_prices(Prices::fixed_for_tests(65_000.0))
        .with_book_chain(Arc::new(book))
        .with_order_chain(Arc::new(funded))
        .with_max_order_lamports(5 * SOL);
    Arc::new(app)
}

async fn ask(app: &Arc<App>, method: &str, path: &str, token: &str, body: Value) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::COOKIE, format!("{COOKIE}={token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = router(app.clone()).oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[test]
fn the_pretend_book_account_reads_back_as_the_order() {
    let acct = book_order();
    assert_eq!(BookAccount::read(&book_account(&acct), &program()), Some(acct));
}

#[tokio::test]
async fn a_buy_order_registers_and_sells_through_the_free_services_while_the_paid_one_is_out_of_credits() {
    let clock = Arc::new(AtomicI64::new(NOW));
    let (shown, unfinished) = ([0x11u8; 32], [0x12u8; 32]);
    let both = HashMap::from([(solana::text(&shown), account_json(&book_account(&book_order())))]);
    let (paid, first, second) = (out_of_credits(), solana_service(clock.clone(), both.clone()), solana_service(clock.clone(), both));
    let app = market(Arc::new(OrderSolana::new(&[&paid.url], &[&first.url, &second.url])));
    let sam = sign_in_for_tests(&app, "Sam");
    let maya = sign_in_for_tests(&app, "Maya");
    let secrets = secrets_text();

    let (status, created) = ask(&app, "POST", "/api/market/books", &sam, json!({ "order_pubkey": solana::text(&shown), "secrets": secrets })).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert!(paid.asked_at_all() >= 1, "the paid service is asked first");
    assert!(first.asked("getAccountInfo") >= 1 && second.asked("getAccountInfo") >= 1, "both free services are asked");

    // A seller sells into it: the part is filled on Solana through them.
    let id = created["order"]["id"].as_i64().unwrap();
    let (status, sold) = sell_into(&app, id, &maya).await;
    assert_eq!(status, StatusCode::OK, "{sold}");
    assert_eq!(sold["part"]["state"], "reserved");
    assert!(first.asked("sendTransaction") + second.asked("sendTransaction") >= 1);

    // Neither shows an order yet: not finalized, as before.
    let (status, refused) = ask(&app, "POST", "/api/market/books", &sam, json!({ "order_pubkey": solana::text(&unfinished), "secrets": secrets })).await;
    assert_eq!((status, refused["error"].as_str()), (StatusCode::BAD_REQUEST, Some(NOT_FINALIZED)));

    // Nothing answers at all: said plainly, not in the services' words.
    let (paid, first, second) = (out_of_credits(), out_of_credits(), out_of_credits());
    let app = market(Arc::new(OrderSolana::new(&[&paid.url], &[&first.url, &second.url])));
    let sam = sign_in_for_tests(&app, "Sam");
    let (status, refused) = ask(&app, "POST", "/api/market/books", &sam, json!({ "order_pubkey": solana::text(&shown), "secrets": secrets })).await;
    assert_eq!((status, refused["error"].as_str()), (StatusCode::BAD_REQUEST, Some("Can't reach Solana right now. Try again in a moment.")));
}

/// Wallets from before Solana was read straight from the free services still
/// ask here: told it's busy, whatever they send, and never given an answer
/// they could take for Solana's.
#[tokio::test]
async fn the_address_old_wallets_ask_solana_at_only_says_busy() {
    let app = market(Arc::new(OrderSolana::new(&[], &[])));
    let asked = [r#"{"jsonrpc":"2.0","id":1,"method":"getBalance","params":["x"]}"#.to_string(), "not JSON".into(), "x".repeat(3 << 20)];
    for body in asked {
        let request = Request::builder().method("POST").uri("/api/market/solana").header(header::CONTENT_TYPE, "application/json").body(Body::from(body)).unwrap();
        let answer = router(app.clone()).oneshot(request).await.unwrap();
        assert_eq!(answer.status(), StatusCode::TOO_MANY_REQUESTS);
        assert!(answer.headers().contains_key(header::RETRY_AFTER));
        let said: Value = serde_json::from_slice(&answer.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert!(said["result"].is_null() && said["error"].is_string(), "{said}");
    }
}

const NOT_FINALIZED: &str = "That Solana order isn't finalized yet. Try again in a moment.";
const NO_SOLANA: &str = "Can't reach Solana right now. Try again in a moment.";

fn secrets_text() -> Vec<String> {
    secrets().iter().map(hex::encode).collect()
}

/// Sells 400 ORN into order `id` through the API.
async fn sell_into(app: &Arc<App>, id: i64, seller: &str) -> (StatusCode, Value) {
    ask(app, "POST", &format!("/api/market/books/{id}/reserve"), seller, json!({ "seller_sol": solana::text(&[0x33; 32]), "wallet": hex::encode([0xcd; 32]), "orn": 400 * ORN })).await
}

/// A Market that reads Solana through these two free services alone, as the
/// live one does; a "missing" counts once it held for `wait`.
fn market_on(first: &Service, second: &Service, wait: Duration) -> Arc<App> {
    market(Arc::new(OrderSolana::new(&[], &[&first.url, &second.url]).missing_confirmed_after(wait)))
}

/// Registers `order` and sells a part of it through the API: both must work.
async fn registers_and_sells(app: &Arc<App>, order: &Pubkey) -> (i64, i64) {
    let (sam, maya) = (sign_in_for_tests(app, "Sam"), sign_in_for_tests(app, "Maya"));
    let (status, created) = ask(app, "POST", "/api/market/books", &sam, json!({ "order_pubkey": solana::text(order), "secrets": secrets_text() })).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let id = created["order"]["id"].as_i64().unwrap();
    let (status, sold) = sell_into(app, id, &maya).await;
    assert_eq!(status, StatusCode::OK, "{sold}");
    (id, sold["part"]["id"].as_i64().unwrap())
}

#[tokio::test]
async fn one_free_service_is_enough_while_the_other_is_down() {
    let clock = Arc::new(AtomicI64::new(NOW));
    let order = [0x61u8; 32];
    let shows = || HashMap::from([(solana::text(&order), account_json(&book_account(&book_order())))]);
    for down_first in [true, false] {
        let (up, down) = (solana_service(clock.clone(), shows()), out_of_credits());
        let (first, second) = if down_first { (&down, &up) } else { (&up, &down) };
        let app = market_on(first, second, Duration::ZERO);
        let (id, part) = registers_and_sells(&app, &order).await;
        assert!(up.asked("sendTransaction") >= 1);
        // And settling goes on through it, with nothing closed.
        let settled = app.clone();
        tokio::task::spawn_blocking(move || orien_market::books::settle_once(&settled).unwrap()).await.unwrap();
        assert_eq!((book_state(&app, id), part_state(&app, part)), ("open".into(), "reserved".into()));
    }
}

#[tokio::test]
async fn a_free_service_far_behind_is_not_believed() {
    let clock = Arc::new(AtomicI64::new(NOW));
    let order = [0x62u8; 32];
    // What the order was, and what it is now: 400 ORN of it sold since.
    let (old, mut new) = (book_order(), book_order());
    new.orn_left = 600 * ORN;
    new.lamports_left = SOL / 10 * 3;
    new.used = 1;
    let holds = |acct: &BookAccount| HashMap::from([(solana::text(&order), account_json(&book_account(acct)))]);
    let chain = |first: &Service, second: &Service| {
        LiveBookChain::new(Arc::new(OrderSolana::new(&[], &[&first.url, &second.url])), book::DEVNET_BOOK_PROGRAM, Some(RELAYER)).unwrap()
    };
    let behind = solana_service_behind(200, clock.clone(), holds(&old));
    let up = solana_service(clock.clone(), holds(&new));
    assert_eq!(chain(&behind, &up).read(&order).unwrap(), Some(new.clone()));
    assert_eq!(chain(&up, &behind).read(&order).unwrap(), Some(new.clone()));
    // The blockhash is the up to date one's too: the other's may have run out.
    let solana = OrderSolana::new(&[], &[&behind.url, &up.url]);
    assert_eq!(solana.blockhash().unwrap(), [7; 32]);

    // One a few blocks behind differs for a moment: the newer copy counts.
    let little = solana_service_behind(4, clock.clone(), holds(&old));
    assert_eq!(chain(&little, &up).read(&order).unwrap(), Some(new));

    // Showing an order the up to date one doesn't have (closed since): not
    // believed, and not taken as missing on one service's word either.
    let without = solana_service(clock.clone(), HashMap::new());
    let read = chain(&behind, &without).read(&order);
    assert!(read.as_ref().is_err_and(not_seen_yet), "{read:?}");

    // Left by itself, the one behind is refused: nothing goes on.
    let alone = chain(&behind, &out_of_credits()).read(&order);
    assert!(alone.as_ref().is_err_and(|e| !not_seen_yet(e) && e.to_string().contains("behind")), "{alone:?}");
    let app = market_on(&behind, &out_of_credits(), Duration::ZERO);
    let sam = sign_in_for_tests(&app, "Sam");
    let (status, refused) = ask(&app, "POST", "/api/market/books", &sam, json!({ "order_pubkey": solana::text(&order), "secrets": secrets_text() })).await;
    assert_eq!((status, refused["error"].as_str()), (StatusCode::BAD_REQUEST, Some(NO_SOLANA)));
}

#[tokio::test]
async fn a_free_service_wrongly_saying_missing_neither_stops_nor_closes_an_order() {
    let clock = Arc::new(AtomicI64::new(NOW));
    let order = [0x63u8; 32];
    let shows = HashMap::from([(solana::text(&order), account_json(&book_account(&book_order())))]);
    let (wrong, right) = (solana_service(clock.clone(), HashMap::new()), solana_service(clock.clone(), shows));
    let app = market_on(&wrong, &right, Duration::ZERO);
    let (id, part) = registers_and_sells(&app, &order).await;
    for _ in 0..3 {
        let settled = app.clone();
        tokio::task::spawn_blocking(move || orien_market::books::settle_once(&settled).unwrap()).await.unwrap();
        clock.fetch_add(31, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(2_100)).await;
    }
    assert!(wrong.asked("getAccountInfo") >= 1, "it was asked, and said missing");
    assert_eq!((book_state(&app, id), part_state(&app, part)), ("open".into(), "reserved".into()));
}

#[tokio::test]
async fn one_free_service_alone_saying_missing_closes_nothing() {
    let clock = Arc::new(AtomicI64::new(NOW));
    let order = [0x64u8; 32];
    // One says the account isn't there; one, that something else is (as
    // when an order closed and its address was sent SOL): no order either.
    let other = account_json(&Account { lamports: 5, owner: [0; 32], data: Vec::new(), executable: false });
    for accounts in [HashMap::new(), HashMap::from([(solana::text(&order), other)])] {
        let only = solana_service(clock.clone(), accounts);
        let app = market_on(&only, &out_of_credits(), Duration::ZERO);
        let buyer = store_for_tests(&app, |s| s.create_account("Sam", &hex::encode([0x5a; 16])).unwrap().id);
        let id = store_for_tests(&app, |s| s.post_book_order(buyer, &solana::text(&order), &book_order(), &secrets(), &filler(), 5 * SOL).unwrap().id);
        let part = reserve_part(&app, id, &book_order(), order);
        for _ in 0..3 {
            let settled = app.clone();
            tokio::task::spawn_blocking(move || orien_market::books::settle_once(&settled).unwrap()).await.unwrap();
            clock.fetch_add(31, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(2_100)).await;
        }
        assert!(only.asked("getAccountInfo") >= 1);
        assert_eq!((book_state(&app, id), part_state(&app, part)), ("open".into(), "reserved".into()));

        // Registering one it doesn't show: not finalized yet, as before.
        let ann = sign_in_for_tests(&app, "Ann");
        let (status, refused) = ask(&app, "POST", "/api/market/books", &ann, json!({ "order_pubkey": solana::text(&[0x65; 32]), "secrets": secrets_text() })).await;
        assert_eq!((status, refused["error"].as_str()), (StatusCode::BAD_REQUEST, Some(NOT_FINALIZED)));
    }
}

/// A part reserved in order `id`, by way of a pretend Solana that holds the order.
fn reserve_part(app: &Arc<App>, id: i64, acct: &BookAccount, order_pk: Pubkey) -> i64 {
    let fake = FakeBookChain::new(NOW, filler());
    fake.orders.lock().unwrap().insert(order_pk, acct.clone());
    let seller = store_for_tests(app, |s| s.create_account(&format!("Maya_{}", order_pk[0]), &hex::encode(order_pk)).unwrap().id);
    orien_market::books::reserve(app, &fake, id, seller, &[0x33; 32], 400 * ORN).unwrap().id
}

fn book_state(app: &Arc<App>, id: i64) -> String {
    store_for_tests(app, |s| s.book_order(id).unwrap().unwrap().state)
}

fn part_state(app: &Arc<App>, id: i64) -> String {
    store_for_tests(app, |s| s.book_part(id).unwrap().unwrap().state)
}

#[test]
fn a_missing_order_from_the_free_services_closes_nothing_until_both_say_so_on_reads_30_s_apart() {
    let clock = Arc::new(AtomicI64::new(NOW));
    // `split` is shown by one free service only; `gone` by neither; `funded`
    // (an older whole-fill order) by neither.
    let (split, gone, funded) = ([0x21u8; 32], [0x22u8; 32], [0x23u8; 32]);
    let acct = book_order();
    let one = HashMap::from([(solana::text(&split), account_json(&book_account(&acct)))]);
    let (paid, first, second) = (out_of_credits(), solana_service(clock.clone(), one), solana_service(clock.clone(), HashMap::new()));
    // The free services must still say "missing" 2 s later (30 s live).
    let wait = Duration::from_secs(2);
    let solana = Arc::new(OrderSolana::new(&[&paid.url], &[&first.url, &second.url]).missing_confirmed_after(wait));
    let app = market(solana.clone());
    let buyer = store_for_tests(&app, |s| s.create_account("Sam", &hex::encode([0x5a; 16])).unwrap().id);
    let posted = |pk: &Pubkey| store_for_tests(&app, |s| s.post_book_order(buyer, &solana::text(pk), &acct, &secrets(), &filler(), 5 * SOL).unwrap().id);
    let (split_id, gone_id) = (posted(&split), posted(&gone));
    let (split_part, gone_part) = (reserve_part(&app, split_id, &acct, split), reserve_part(&app, gone_id, &acct, gone));
    let secret = [0x77u8; 32];
    let funded_acct = OrderAccount {
        state: STATE_OPEN,
        terms: OrderTerms {
            hash: orien_ledger::types::lock_hash(&secret),
            buyer: [0x22; 32],
            authority: [0x22; 32],
            buyer_orien: [0xab; 32],
            orn_amount: 100 * ORN,
            amount: SOL / 10,
            expiry: NOW + 7 * 24 * 3600,
            min_bond: 0,
            max_fill_window: 4 * 3600,
        },
        base_lamports: 2_000_000,
        seller: [0; 32],
        fill_deadline: 0,
    };
    let funded_id = store_for_tests(&app, |s| s.post_funded_order(buyer, &solana::text(&funded), &funded_acct, &secret, 5 * SOL).unwrap().id);
    let funded_state = || store_for_tests(&app, |s| s.funded_order(funded_id).unwrap().unwrap().state);
    let settle = || {
        orien_market::books::settle_once(&app).unwrap();
        orien_market::orders::settle_once(&app).unwrap();
    };

    // The first "missing", and another at once: nothing is closed or released.
    settle();
    settle();
    assert_eq!((book_state(&app, gone_id), part_state(&app, gone_part)), ("open".into(), "reserved".into()));
    assert_eq!(funded_state(), "open");
    let read = LiveBookChain::new(solana, book::DEVNET_BOOK_PROGRAM, Some(RELAYER)).unwrap().read(&gone);
    assert!(read.as_ref().is_err_and(not_seen_yet), "{read:?}");

    // Still missing from both after the wait: the funded order, closed on
    // one read before, is closed now. The book order needs two such reads
    // 30 s apart in Solana's time too, as before.
    std::thread::sleep(wait + Duration::from_millis(100));
    settle();
    assert_eq!(funded_state(), "cancelled");
    assert_eq!((book_state(&app, gone_id), part_state(&app, gone_part)), ("open".into(), "reserved".into()));

    // 31 s later on Solana (its slot is reused for 2 s): closed, and its
    // reserved part given back.
    clock.fetch_add(31, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(2_100));
    settle();
    assert_eq!((book_state(&app, gone_id), part_state(&app, gone_part)), ("cancelled".into(), "released".into()));

    // One free service never stopped showing `split`: it stays as it was.
    assert_eq!((book_state(&app, split_id), part_state(&app, split_part)), ("open".into(), "reserved".into()));
}

#[test]
fn the_free_services_time_is_not_used_when_it_is_far_behind() {
    let here = here();
    let (behind, close) = (Arc::new(AtomicI64::new(here - 1_000)), Arc::new(AtomicI64::new(here - 20)));
    let (paid, first, second) = (out_of_credits(), solana_service(behind.clone(), HashMap::new()), solana_service(behind, HashMap::new()));
    let chain = LiveBookChain::new(Arc::new(OrderSolana::new(&[&paid.url], &[&first.url, &second.url])), book::DEVNET_BOOK_PROGRAM, Some(RELAYER)).unwrap();
    assert!(chain.now().is_err(), "a deadline must never seem further off than it is");
    let (paid, first, second) = (out_of_credits(), solana_service(close.clone(), HashMap::new()), solana_service(close, HashMap::new()));
    let chain = LiveBookChain::new(Arc::new(OrderSolana::new(&[&paid.url], &[&first.url, &second.url])), book::DEVNET_BOOK_PROGRAM, Some(RELAYER)).unwrap();
    assert_eq!(chain.now().unwrap(), here - 20);
}

#[test]
fn a_working_paid_service_is_used_alone_but_its_missing_is_not_believed() {
    let clock = Arc::new(AtomicI64::new(NOW));
    let (shown, missing) = ([0x31u8; 32], [0x32u8; 32]);
    let acct = book_order();
    let paid = solana_service(clock.clone(), HashMap::from([(solana::text(&shown), account_json(&book_account(&acct)))]));
    let theirs = HashMap::from([(solana::text(&missing), account_json(&book_account(&acct)))]);
    let (first, second) = (solana_service(clock.clone(), theirs), solana_service(clock.clone(), HashMap::new()));
    let solana = Arc::new(OrderSolana::new(&[&paid.url], &[&first.url, &second.url]));
    let chain = LiveBookChain::new(solana.clone(), book::DEVNET_BOOK_PROGRAM, Some(RELAYER)).unwrap();
    assert_eq!(chain.read(&shown).unwrap(), Some(acct));
    assert_eq!(chain.now().unwrap(), NOW);
    assert_eq!(chain.look(&[shown]).unwrap().1.len(), 1);
    assert_eq!(first.asked_at_all() + second.asked_at_all(), 0, "the free services are only a fallback");
    // Its "no account" is one service's word: a free one shows it.
    assert!(chain.read(&missing).unwrap().is_some());
    assert_eq!((first.asked("getAccountInfo"), second.asked("getAccountInfo")), (1, 1));
    // One nobody shows is gone only once they all still say so later.
    let funded = LiveOrderChain::new(solana, order::DEVNET_ORDER_PROGRAM, Some(RELAYER)).unwrap();
    assert!(not_seen_yet(&funded.read_order(&[0x33; 32]).unwrap_err()));
}

#[test]
fn a_new_order_is_seen_soon_after_it_is_there() {
    let there = Arc::new(AtomicI64::new(0));
    let shown = there.clone();
    let one = service(move |method, _| match method {
        "getAccountInfo" if shown.load(Ordering::SeqCst) == 0 => Ok(json!({ "context": { "slot": SLOT }, "value": null })),
        _ => Ok(json!({ "context": { "slot": SLOT }, "value": account_json(&book_account(&book_order())) })),
    });
    let solana = OrderSolana::new(&[&one.url], &[]);
    let read = || solana.read(&[0x35; 32], |account| BookAccount::read(account, &program())).unwrap();
    assert_eq!(read(), None);
    there.store(1, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(1_200));
    assert_eq!(read(), Some(book_order()));
}

/// As a free plan answers: accounts and time, but no history.
#[test]
fn a_service_without_history_is_still_used_for_the_rest() {
    let shown = [0x36u8; 32];
    let own = service(move |method, _| match method {
        "getSignatureStatuses" | "getSignaturesForAddress" | "sendTransaction" => Err((403, r#"{"jsonrpc":"2.0","error":{"code":-32002,"message":"Archive, Debug and Trace requests are not available on your current plan"},"id":1}"#.into())),
        "getMultipleAccounts" => Ok(json!({ "context": { "slot": SLOT }, "value": [clock_json(SLOT, here() - 15), account_json(&book_account(&book_order()))] })),
        _ => Err((400, "not pretended".into())),
    });
    let free = service(|method, _| match method {
        "getSignatureStatuses" => Ok(json!({ "context": { "slot": SLOT }, "value": [{ "confirmationStatus": "finalized", "err": null }] })),
        "getSignaturesForAddress" => Ok(json!([])),
        "sendTransaction" => Ok(json!(solana::text(&[8; 64]))),
        _ => Err((400, "not pretended".into())),
    });
    let solana = OrderSolana::new(&[&own.url], &[&free.url]);
    for _ in 0..2 {
        assert!(solana.transaction_status("x").unwrap().is_some(), "refused is not the same as not landed");
        assert_eq!(solana.claimed(&program(), &[1; 32], &[2; 32]).unwrap(), None);
        assert!(solana.send(&[1, 2, 3]).is_ok());
        assert_eq!(solana.look(&[shown]).unwrap().1.len(), 1);
    }
    assert_eq!(own.asked("getMultipleAccounts"), 2, "it isn't passed over for the rest");
    assert_eq!(free.asked("getMultipleAccounts"), 0);
}

#[test]
fn a_paid_service_that_is_behind_is_passed_over() {
    let clock = Arc::new(AtomicI64::new(NOW));
    let at = [0x34u8; 32];
    let (old, mut new) = (book_order(), book_order());
    new.orn_left = 600 * ORN;
    new.lamports_left = SOL / 10 * 3;
    let holds = |acct: &BookAccount| HashMap::from([(solana::text(&at), account_json(&book_account(acct)))]);
    for batch in [true, false] {
        let (paid, free) = (solana_service_behind(600, clock.clone(), holds(&old)), solana_service(clock.clone(), holds(&new)));
        let chain = LiveBookChain::new(Arc::new(OrderSolana::new(&[&paid.url], &[&free.url])), book::DEVNET_BOOK_PROGRAM, Some(RELAYER)).unwrap();
        let seen = if batch { chain.look(&[at]).unwrap().1.remove(&at) } else { chain.read(&at).unwrap() };
        assert_eq!(seen, Some(new.clone()), "batch: {batch}");
        assert!(paid.asked_at_all() >= 1);
    }
}

#[tokio::test]
async fn waiting_orders_are_looked_at_in_one_request_and_none_takes_none() {
    let clock = Arc::new(AtomicI64::new(NOW));
    let orders: Vec<Pubkey> = (0..7u8).map(|n| [0x71 + n; 32]).collect();
    let shows: HashMap<_, _> = orders.iter().map(|at| (solana::text(at), account_json(&book_account(&book_order())))).collect();
    let (own, free) = (solana_service(clock.clone(), shows.clone()), solana_service(clock.clone(), shows));
    let app = market(Arc::new(OrderSolana::new(&[&own.url], &[&free.url])));
    let settle = || {
        let app = app.clone();
        async move {
            tokio::task::spawn_blocking(move || {
                orien_market::books::settle_once(&app).unwrap();
                orien_market::orders::settle_once(&app).unwrap();
            })
            .await
            .unwrap()
        }
    };
    settle().await;
    assert_eq!(own.asked_at_all() + free.asked_at_all(), 0, "nothing to look at");

    let sam = sign_in_for_tests(&app, "Sam");
    let mut ids = Vec::new();
    for at in &orders {
        let (status, created) = ask(&app, "POST", "/api/market/books", &sam, json!({ "order_pubkey": solana::text(at), "secrets": secrets_text() })).await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        ids.push(created["order"]["id"].as_i64().unwrap());
    }
    let before = own.asked_at_all();
    settle().await;
    assert_eq!((own.asked_at_all() - before, own.asked("getMultipleAccounts")), (1, 1), "all seven in one request");
    assert!(ids.iter().all(|id| book_state(&app, *id) == "open"));

    // One with a part under way is read by itself; the rest still together.
    let maya = sign_in_for_tests(&app, "Maya");
    let (status, sold) = sell_into(&app, ids[0], &maya).await;
    assert_eq!(status, StatusCode::OK, "{sold}");
    settle().await;
    assert_eq!(own.asked("getMultipleAccounts"), 2);
    assert_eq!(part_state(&app, sold["part"]["id"].as_i64().unwrap()), "reserved");
    assert_eq!(free.asked_at_all(), 0);
}

/// A claim of `lock` as getTransaction gives it: `paid` to `seller`.
fn claim_json(program: &Pubkey, lock: &Pubkey, seller: &Pubkey, secret: [u8; 32], paid: u64) -> Value {
    let keys: Vec<String> = [&[0x31; 32], lock, seller, &[0x32; 32], program].iter().map(|k| solana::text(*k)).collect();
    let data = [&[1u8][..], &secret].concat();
    json!({
        "transaction": { "message": { "accountKeys": keys, "instructions": [{ "programIdIndex": 4, "accounts": [1, 2, 3], "data": solana::text(&data) }] } },
        "meta": { "err": null, "preBalances": [50_000, paid, 1_000, 5, 1], "postBalances": [45_000, 0, 1_000 + paid, 5, 1] },
    })
}

#[test]
fn a_swaps_claim_tells_who_was_paid_and_how_much_from_any_service_that_has_it() {
    let program = solana::address(solana::MAINNET_LOCK_PROGRAM).unwrap();
    let (lock, seller, secret) = ([0x41; 32], [0x42; 32], [0x43; 32]);
    let hash = orien_ledger::types::lock_hash(&secret);
    let has_it = move |signature: &'static str| {
        service(move |method, params| match method {
            "getSignaturesForAddress" if params[0] == solana::text(&lock) => Ok(json!([{ "signature": "failed", "err": { "InstructionError": [0, "Custom"] } }, { "signature": signature, "err": null }])),
            "getSignaturesForAddress" => Ok(json!([{ "signature": signature, "err": null }])),
            "getTransaction" if params[0] == signature => Ok(claim_json(&program, &lock, &seller, secret, SOL)),
            _ => Err((400, "not pretended".into())),
        })
    };
    let (free, behind) = (has_it("claim"), service(|_, _| Ok(json!([]))));
    let solana = OrderSolana::new(&[], &[&behind.url, &free.url]);
    let claimed = solana.claimed(&program, &lock, &hash).unwrap().expect("one service has it");
    assert_eq!((claimed.secret, claimed.seller, claimed.paid), (secret, Some(seller), SOL));
    // Another secret's hash, another program, or an address only named in
    // the claim is not this lock's claim.
    assert_eq!(solana.claimed(&program, &lock, &[1; 32]).unwrap(), None);
    assert_eq!(solana.claimed(&[9; 32], &lock, &hash).unwrap(), None);
    assert_eq!(solana.claimed(&program, &[0x55; 32], &hash).unwrap(), None);
    let none = OrderSolana::new(&[&behind.url], &[]);
    assert_eq!(none.claimed(&program, &lock, &hash).unwrap(), None);
}
