//! The Tauri side of Orien Exchange: the session, the approval and the
//! Market calls around `exchange.rs`, which holds all the rules.
//!
//! What asks the person: placing a buy order, selling a part and finishing
//! a sale that was waiting (each opens the wallet, as sending does), and
//! "Find my funds". Everything else (reading the book, stepping orders,
//! cancelling, returning leftovers from the journal) needs no approval.
use crate::{
    authenticate, biometric, check_session,
    exchange::{self, APPROVAL, Env, KeptOrder, Market, NewBuy, OrderRole, OrderStage, View},
    messages::Network,
    money, payments,
    profile::Profile,
    send,
};
use orien_crypto::Hash32;
use orien_ledger::{Fees, Kind};
use orien_net::{
    client::Client,
    keys::{OpenError, Wallet},
    unlock::Signing,
};
use orien_swap::{
    solana::Solana,
    swap::{LockRef, LockState, Orien, Waiting},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{io::Read, sync::Mutex, time::Duration};
use tauri::AppHandle;

type Result<T> = std::result::Result<T, String>;

// ---- The Market, through the signed-in Orien Network session ----------------

struct Session(Network);

fn answer(result: std::result::Result<ureq::Response, ureq::Error>) -> Result<Value> {
    match result {
        Ok(response) => serde_json::from_reader(response.into_reader().take(1024 * 1024))
            .map_err(|_| "Orien Network sent an answer this app can't read.".to_string()),
        Err(ureq::Error::Status(401, _)) => Err("signed-out".into()),
        Err(ureq::Error::Status(_, response)) => {
            let said = serde_json::from_reader::<_, Value>(response.into_reader().take(4096)).unwrap_or_default();
            Err(said["error"].as_str().map_or_else(|| "Orien Network refused that.".to_string(), str::to_owned))
        }
        Err(_) => Err("Orien Network can't be reached. Check your internet connection.".into()),
    }
}

impl Market for Session {
    fn register_book_order(&self, order_pubkey: &str, secrets: &[String]) -> Result<i64> {
        let said = answer(self.0.request("POST", "books").send_json(json!({ "order_pubkey": order_pubkey, "secrets": secrets })))?;
        said["order"]["id"].as_i64().ok_or_else(|| "The Market did not return the order ID.".into())
    }
    fn my_book_orders(&self) -> Result<Value> {
        answer(self.0.request("GET", "books/mine").call())
    }
    fn reserve_book_part(&self, id: i64, seller_sol: &str, wallet: &str, orn: u64) -> Result<Value> {
        let said = answer(
            self.0
                .request("POST", &format!("books/{id}/reserve"))
                .send_json(json!({ "seller_sol": seller_sol, "wallet": wallet, "orn": orn })),
        )?;
        Ok(said["part"].clone())
    }
    fn report_book_fill(&self, part: i64, lock_from: &str, lock_seq: u64) -> Result<Value> {
        let said = answer(
            self.0
                .request("POST", &format!("books/parts/{part}/fill"))
                .send_json(json!({ "lock_from": lock_from, "lock_seq": lock_seq })),
        )?;
        Ok(said["part"].clone())
    }
}

// ---- Orien, as the exchange reaches it -----------------------------------------

/// This wallet on Orien: the network's client, and, once the person has
/// approved, the wallet to sign locks with. Without it, a lock is refused
/// with `APPROVAL` and the order waits to be finished.
struct Ledger<'a> {
    client: &'a Client,
    me: Hash32,
    fees: Fees,
    network: String,
    epoch_seconds: u64,
    signing: Option<Mutex<Signing>>,
}

impl<'a> Ledger<'a> {
    fn new(client: &'a Client, profile: &Profile, signing: Option<Signing>) -> Ledger<'a> {
        Ledger {
            client,
            me: profile.address,
            fees: profile.genesis.fee,
            network: profile.genesis.id().to_string(),
            epoch_seconds: profile.genesis.epoch_seconds,
            signing: signing.map(Mutex::new),
        }
    }

    fn send(&self, kind: Kind, to: Hash32, amount: u64, at: Option<u64>) -> anyhow::Result<send::Sent> {
        let Some(signing) = &self.signing else { anyhow::bail!(APPROVAL) };
        let mut wallet = signing.lock().unwrap_or_else(|e| e.into_inner());
        let sent = send::send_order_at(self.client, &mut wallet, self.fees, kind.clone(), to, amount, at).map_err(anyhow::Error::msg)?;
        // That finished an earlier payment instead: now send this one.
        if sent.earlier {
            return send::send_order_at(self.client, &mut wallet, self.fees, kind, to, amount, at).map_err(anyhow::Error::msg);
        }
        Ok(sent)
    }
}

impl Orien for Ledger<'_> {
    fn network(&self) -> String {
        self.network.clone()
    }
    fn me(&self) -> Hash32 {
        self.me
    }
    fn epoch(&self) -> anyhow::Result<u64> {
        self.client.follow();
        Ok(self.client.epoch())
    }
    fn latest_epoch(&self) -> anyhow::Result<u64> {
        self.client.follow();
        let head = self.client.head();
        let passed = exchange::now().saturating_sub(head.time) / self.epoch_seconds.max(1);
        Ok(head.epoch + passed)
    }
    fn epoch_seconds(&self) -> u64 {
        self.epoch_seconds
    }
    fn next_seq(&self) -> anyhow::Result<u64> {
        let status = self.client.account(&self.me, 0);
        if status.views.iter().all(Option::is_none) {
            anyhow::bail!("no validator could be reached");
        }
        // A payment signed here and not yet final is finished before
        // anything new is signed, so the next order comes after it.
        let pending = self
            .signing
            .as_ref()
            .and_then(|s| s.lock().unwrap_or_else(|e| e.into_inner()).pending().map(|signed| signed.order.seq + 1));
        Ok(pending.map_or(status.seq, |after| after.max(status.seq)))
    }
    fn proven(&self, lock: &LockRef) -> anyhow::Result<LockState> {
        let proven = self
            .client
            .proven_lock(&lock.from, lock.seq)
            .ok_or_else(|| anyhow::anyhow!("the validators have not proven the locked ORN yet; trying again"))?;
        Ok(LockState {
            epoch: proven.epoch,
            waiting: proven.made.map(|e| Waiting { to: e.to, amount: e.amount, hash: e.hash, until: e.until }),
            secret: proven.secret,
        })
    }
    fn lock(&self, seq: u64, to: &Hash32, amount: u64, hash: [u8; 32], until: u64) -> anyhow::Result<LockRef> {
        let sent = self.send(Kind::Lock { hash, until }, *to, amount, Some(seq))?;
        Ok(LockRef { from: self.me, seq: sent.seq })
    }
    fn still_waiting(&self, lock: &LockRef) -> anyhow::Result<Option<bool>> {
        let now = self.client.locked(&lock.from, lock.seq, &[0; 32]);
        if now.answered == 0 {
            anyhow::bail!("no validator could be reached");
        }
        Ok(if now.secret.is_some() {
            Some(false)
        } else if now.agreed {
            Some(now.waiting.is_some())
        } else {
            None
        })
    }
    fn claim(&self, lock: &LockRef, payee: &Hash32, amount: u64, secret: [u8; 32]) -> anyhow::Result<()> {
        self.send(Kind::Claim { from: lock.from, seq: lock.seq, secret }, *payee, amount, None)?;
        Ok(())
    }
}

// ---- Shared pieces ------------------------------------------------------------------

/// What every command runs with: this wallet's profile, the Market and Solana.
struct Context {
    profile: Profile,
    market: Session,
    sol: Solana,
    cluster: &'static str,
}

impl Context {
    fn env(&self) -> Env<'_> {
        Env { dir: &self.profile.root, sol: &self.sol, cluster: self.cluster, market: &self.market }
    }
}

fn context(app: &AppHandle, generation: u64, owner: &str) -> Result<Context> {
    let profile = payments::current(app, generation, owner)?;
    let cluster = exchange::cluster();
    Ok(Context { market: Session(Network::new(app).map_err(str::to_string)?), sol: exchange::solana_for(cluster), cluster, profile })
}

/// Opens the wallet to sign, as staking does: the person approves with the
/// system prompt, then the wallet opens with its password (typed, or kept
/// by Touch ID). Nothing is signed before this.
fn open_wallet(app: &AppHandle, generation: u64, profile: &Profile, prompt: &str, password: Option<String>) -> Result<Wallet> {
    if cfg!(feature = "live") {
        return Err("Open the bundled Mac app to approve this.".into());
    }
    authenticate(prompt).map_err(|_| "Approval cancelled.".to_string())?;
    check_session(app.clone(), generation)?;
    let typed = password.filter(|p| !p.is_empty());
    let saved = if typed.is_none() && biometric::enabled(&profile.file) { biometric::kept_password(&profile.file) } else { None };
    let wallet = Wallet::open(&profile.file, typed.as_deref().or(saved.as_deref())).map_err(|e| {
        match e.downcast_ref::<OpenError>() {
            Some(OpenError::NeedsPassword) => "password: needed",
            Some(OpenError::WrongPassword) => "password: wrong",
            None => "Could not open the selected wallet.",
        }
        .to_string()
    })?;
    if wallet.address() != profile.address {
        return Err("The wallet changed. Try again.".into());
    }
    Ok(wallet)
}

/// Looks quietly for SOL left at this wallet's derived buy order addresses
/// and sends it back: the first time the wallet is open in a session, then
/// every few hours. Says nothing and never fails the action it rides on; a
/// found sum is told once, by `exchange_mine`.
fn scan_quietly(ctx: &Context, owner: &str, generation: u64, wallet: &Wallet) {
    static SEEN: std::sync::Mutex<Vec<(String, u64)>> = std::sync::Mutex::new(Vec::new());
    let first = {
        let mut seen = SEEN.lock().unwrap_or_else(|p| p.into_inner());
        let key = (owner.to_string(), generation);
        if seen.contains(&key) {
            false
        } else {
            seen.retain(|(o, _)| o != owner);
            seen.push(key);
            true
        }
    };
    let keys = |i: u32| wallet.order_key(i);
    let own = ctx.profile.solana_address();
    let _ = exchange::auto_scan(&ctx.env(), owner, &keys, own.as_deref(), first);
}

async fn run<T: Send + 'static>(app: AppHandle, generation: u64, work: impl FnOnce(&AppHandle) -> Result<T> + Send + 'static) -> Result<T> {
    check_session(app.clone(), generation)?;
    let task = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || work(&task)).await.map_err(|_| "unavailable".to_string())?;
    check_session(app, generation)?;
    result
}

fn mine(ctx: &Context, owner: &str, all: Vec<KeptOrder>) -> Vec<View> {
    let mut orders: Vec<&KeptOrder> =
        all.iter().filter(|o| o.book && o.belongs_to(owner, &ctx.profile.file) && o.cluster == ctx.cluster).collect();
    orders.sort_by_key(|o| std::cmp::Reverse(o.created));
    orders.into_iter().map(exchange::view).collect()
}

// ---- The book --------------------------------------------------------------------------

fn orn_units(v: &Value) -> u64 {
    v.as_u64().unwrap_or(0)
}

fn per_orn(lamports: u64, orn: u64) -> String {
    if orn == 0 {
        return "0".into();
    }
    // SOL for one whole ORN (1,000,000,000 units).
    let price = lamports as f64 / orn as f64;
    let text = format!("{price:.9}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    id: i64,
    seller: String,
    name: Option<String>,
    orn: String,
    sol: String,
    orn_total: String,
    sol_total: String,
    price: String,
    order_pubkey: String,
    expiry: i64,
    mine: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    open: bool,
    signed_in: bool,
    sol_usd: Option<f64>,
    max_order_sol: String,
    min_part_sol: String,
    filler_ready: bool,
    offers: Vec<Offer>,
    #[serde(skip)]
    filler: Option<String>,
}

fn read_book(session: &Session, owner: &str) -> Result<Book> {
    let list = answer(session.0.request("GET", "swaps?coins=sol&sides=buy").call())?;
    let offers = list["offers"]
        .as_array()
        .map(|all| {
            all.iter()
                .filter(|o| o["book"].as_bool() == Some(true) && o["order_pubkey"].is_string())
                .map(|o| {
                    let (left, left_sol) = (orn_units(&o["orn"]), orn_units(&o["lamports"]));
                    Offer {
                        id: o["id"].as_i64().unwrap_or(0),
                        seller: o["seller"].as_str().unwrap_or_default().to_string(),
                        name: o["seller_name"].as_str().map(str::to_string),
                        orn: money::show(left as i128),
                        sol: exchange::show_sol(left_sol),
                        orn_total: money::show(orn_units(&o["orn_total"]) as i128),
                        sol_total: exchange::show_sol(orn_units(&o["lamports_total"])),
                        price: per_orn(left_sol, left),
                        order_pubkey: o["order_pubkey"].as_str().unwrap_or_default().to_string(),
                        expiry: o["expiry"].as_i64().unwrap_or(0),
                        mine: o["seller"].as_str() == Some(owner),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let filler = list["book_filler"].as_str().map(str::to_string);
    Ok(Book {
        open: true,
        signed_in: session.0.signed_in(),
        sol_usd: list["solana"]["usd"].as_f64(),
        max_order_sol: exchange::show_sol(list["max_order_lamports"].as_u64().unwrap_or(exchange::MAX_ORDER_LAMPORTS)),
        min_part_sol: exchange::show_sol(orien_swap::book::MIN_PART),
        filler_ready: filler.is_some(),
        offers,
        filler,
    })
}

/// The open buy orders sellers can fill, and what a new order needs to know.
#[tauri::command]
pub async fn exchange_book(app: AppHandle, generation: u64, owner: String) -> Result<Book> {
    run(app, generation, move |app| {
        payments::current(app, generation, &owner)?;
        read_book(&Session(Network::new(app).map_err(str::to_string)?), &owner)
    })
    .await
}

// ---- This wallet's orders ----------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mine {
    signed_in: bool,
    orders: Vec<View>,
    /// SOL the background scan sent back, told once.
    recovered: Option<exchange::Recovered>,
}

/// Moves this wallet's orders a step (nothing here signs) and lists them.
#[tauri::command]
pub async fn exchange_mine(app: AppHandle, generation: u64, owner: String) -> Result<Mine> {
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        let client = ctx.profile.client();
        client.follow();
        let ledger = Ledger::new(&client, &ctx.profile, None);
        let env = ctx.env();
        exchange::rescue(&env);
        let all = exchange::step_all(&env, &ledger, &owner, &ctx.profile.file)?;
        // A wallet with no password opens without asking: look for stranded SOL now.
        if let Ok(wallet) = Wallet::open(&ctx.profile.file, None)
            && wallet.address() == ctx.profile.address
        {
            scan_quietly(&ctx, &owner, generation, &wallet);
        }
        let recovered = exchange::take_recovered(&ctx.profile.root, &owner);
        Ok(Mine { signed_in: ctx.market.0.signed_in(), orders: mine(&ctx, &owner, all), recovered })
    })
    .await
}

/// Places a buy order: made and kept (with its keys) at once, then paid
/// from the pay screen. Approved like a payment.
#[tauri::command]
pub async fn exchange_buy(app: AppHandle, generation: u64, owner: String, orn: String, sol: String, refund: String, password: Option<String>) -> Result<Value> {
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        let orn = money::read(&orn)?;
        let lamports = exchange::read_sol(&sol)?;
        let book = read_book(&ctx.market, &owner)?;
        if !ctx.market.0.signed_in() {
            return Err("signed-out".into());
        }
        let filler = book.filler.ok_or("The Market has no order book open right now.")?;
        let wallet = open_wallet(
            app,
            generation,
            &ctx.profile,
            &format!("place a buy order for {} ORN at {} SOL", money::show(orn as i128), exchange::show_sol(lamports)),
            password,
        )?;
        scan_quietly(&ctx, &owner, generation, &wallet);
        let keys = |i: u32| wallet.order_key(i);
        let id = exchange::create_buy_order(
            &ctx.env(),
            &NewBuy {
                owner: &owner,
                wallet_file: &ctx.profile.file,
                orn,
                lamports,
                refund: &refund,
                filler: &filler,
                order_key: &keys,
                authority: wallet.solana_secret(),
            },
        )?;
        Ok(json!({ "id": id }))
    })
    .await
}

/// Runs this wallet's steps with the wallet's signing at hand, until
/// `done` says the order has gone as far as signing takes it (or a minute
/// has passed), then lists it.
fn drive(ctx: &Context, owner: &str, wallet: Wallet, id: &str) -> Result<View> {
    let client = ctx.profile.client();
    client.follow();
    let ledger = Ledger::new(&client, &ctx.profile, Some(Signing::Here(wallet)));
    let env = ctx.env();
    let started = std::time::Instant::now();
    loop {
        let all = exchange::step_all(&env, &ledger, owner, &ctx.profile.file)?;
        let order = all.iter().find(|o| o.id == id).ok_or("Could not find that order.")?;
        let past_signing = !matches!(order.stage, OrderStage::Reserving | OrderStage::LockingOrn);
        let stuck = order.problem.as_deref().is_some_and(|p| p != APPROVAL) && started.elapsed() > Duration::from_secs(10);
        if past_signing || stuck || started.elapsed() > Duration::from_secs(75) {
            return Ok(exchange::view(order));
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}

/// Sells `orn` of an open buy order (any part of it). Approved like a payment.
#[tauri::command]
pub async fn exchange_sell(
    app: AppHandle,
    generation: u64,
    owner: String,
    server_id: i64,
    orn: String,
    payout: String,
    password: Option<String>,
) -> Result<Value> {
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        if !ctx.market.0.signed_in() {
            return Err("signed-out".into());
        }
        let units = money::read(&orn)?;
        // The order's details come from the Market's own list, not the window.
        let list = answer(ctx.market.0.request("GET", "swaps?coins=sol&sides=buy").call())?;
        let offer = list["offers"]
            .as_array()
            .and_then(|all| all.iter().find(|o| o["id"].as_i64() == Some(server_id) && o["book"].as_bool() == Some(true)))
            .ok_or("That buy order is no longer open.")?
            .clone();
        let _writer = payments::writer(&ctx.profile)?;
        let wallet = open_wallet(
            app,
            generation,
            &ctx.profile,
            &format!("sell {} ORN into a buy order", money::show(units as i128)),
            password,
        )?;
        scan_quietly(&ctx, &owner, generation, &wallet);
        let client = ctx.profile.client();
        client.follow();
        let id = {
            let ledger = Ledger::new(&client, &ctx.profile, None);
            exchange::fill_book_order(
                &ctx.env(),
                &ledger,
                &owner,
                &ctx.profile.file,
                server_id,
                offer["order_pubkey"].as_str().unwrap_or_default(),
                units,
                offer["buyer_orien"].as_str().unwrap_or_default(),
                offer["seller_name"].as_str().map(str::to_string),
                &payout,
            )?
        };
        let shown = drive(&ctx, &owner, wallet, &id)?;
        Ok(json!({ "id": id, "order": shown }))
    })
    .await
}

/// Finishes a sale that stopped at the approval: locks the ORN. Approved
/// like a payment.
#[tauri::command]
pub async fn exchange_finish(app: AppHandle, generation: u64, owner: String, id: String, password: Option<String>) -> Result<View> {
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        let order = exchange::load(&ctx.profile.root)
            .into_iter()
            .find(|o| o.id == id && o.role == OrderRole::Seller && o.belongs_to(&owner, &ctx.profile.file))
            .ok_or("Could not find that sale.")?;
        let _writer = payments::writer(&ctx.profile)?;
        let wallet = open_wallet(
            app,
            generation,
            &ctx.profile,
            &format!("lock {} ORN for the buyer to finish your sale", money::show(order.orn as i128)),
            password,
        )?;
        scan_quietly(&ctx, &owner, generation, &wallet);
        drive(&ctx, &owner, wallet, &id)
    })
    .await
}

/// Cancels an order. The buyer's SOL comes back by itself once Solana has it closed.
#[tauri::command]
pub async fn exchange_cancel(app: AppHandle, generation: u64, owner: String, id: String) -> Result<()> {
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        let belongs = exchange::load(&ctx.profile.root).iter().any(|o| o.id == id && o.belongs_to(&owner, &ctx.profile.file));
        if !belongs {
            return Err("Could not find that buy order.".into());
        }
        exchange::cancel_buy_order(&ctx.env(), &id)
    })
    .await
}

/// A read-only look at the Market's exchange pages (the chart's history,
/// the order book, this account's swaps), as the old Exchange drew them.
/// Only these few pages can be asked for.
#[tauri::command]
pub async fn exchange_market(app: AppHandle, generation: u64, path: String) -> Result<Value> {
    let page = path.split('?').next().unwrap_or_default();
    let query = path.split_once('?').map_or("", |(_, q)| q);
    let allowed = matches!(page, "swaps" | "swaps/history" | "swaps/mine" | "books/mine");
    if !allowed || path.len() > 300 || !query.chars().all(|c| c.is_ascii_alphanumeric() || "=&,._-".contains(c)) {
        return Err("That page isn't available here.".into());
    }
    run(app, generation, move |app| {
        let session = Session(Network::new(app).map_err(str::to_string)?);
        answer(session.0.request("GET", &path).call())
    })
    .await
}
