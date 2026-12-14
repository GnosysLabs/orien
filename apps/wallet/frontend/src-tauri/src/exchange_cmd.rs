//! The Tauri side of Orien Exchange: the session, the approval and the
//! Market calls around `exchange.rs`, which holds all the rules.
//!
//! What asks the person: placing a buy order, selling a part and finishing
//! a sale that was waiting (each opens the wallet, as sending does), and
//! "Find my funds". Everything else (reading the book, stepping orders,
//! cancelling, returning leftovers from the journal) needs no approval.
use crate::{
    approval, authenticate, check_session,
    exchange::{self, APPROVAL, Env, KeptOrder, Market, NewBuy, OrderRole, OrderStage, View, offers},
    messages::Network,
    money, payment_auth::Remember, payments,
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
    sol::FEE,
    solana::{self, Keypair, Solana},
    swap::{LockRef, LockState, Orien, Waiting},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{io::Read, sync::Mutex, time::Duration};
use tauri::AppHandle;
use zeroize::Zeroizing;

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
    fn board_get(&self, path: &str) -> Result<Value> {
        answer(self.0.request("GET", path).call())
    }
    fn board_post(&self, path: &str, body: Value) -> Result<Value> {
        answer(self.0.request("POST", path).send_json(body))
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

/// Opens the wallet to sign, with the same unlock policy as an ORN payment:
/// the person approves with the system prompt (Touch ID),
/// then the password comes from the first place that has it: typed, this
/// session's, the device's, the 1.x Touch ID entry. Only when none has it
/// and the wallet has a password does the native password prompt appear,
/// with the same "remember" choice a send offers. Nothing is signed before this.
fn open_wallet(app: &AppHandle, generation: u64, profile: &Profile, prompt: &str, password: Option<String>) -> Result<Wallet> {
    unlocked(app, generation, profile, prompt, password).map(|(wallet, _)| wallet)
}

/// One approval covers a whole market order (1.x): its parts, asked one
/// after another, follow within this long of the first, for the same wallet
/// in the same session. Kept only in memory, and only this briefly.
const ONE_ORDER: std::time::Duration = std::time::Duration::from_secs(60);
static APPROVED: std::sync::Mutex<Option<(String, u64, std::time::Instant, Option<Zeroizing<String>>)>> = std::sync::Mutex::new(None);

fn approved_just_now(file: &str, generation: u64) -> Option<Option<Zeroizing<String>>> {
    let mut guard = APPROVED.lock().unwrap_or_else(|p| p.into_inner());
    match guard.as_ref() {
        Some((f, g, at, password)) if f == file && *g == generation && at.elapsed() < ONE_ORDER => Some(password.clone()),
        Some(_) => {
            *guard = None;
            None
        }
        None => None,
    }
}

/// Like `open_wallet`, and also the password that opened it (none for a
/// wallet without one), to keep with an approval or to open a second copy.
fn unlocked(app: &AppHandle, generation: u64, profile: &Profile, prompt: &str, password: Option<String>) -> Result<(Wallet, Option<Zeroizing<String>>)> {
    if cfg!(feature = "live") {
        return Err("Open the bundled Mac app to approve this.".into());
    }
    let file = profile.file.to_string_lossy().to_string();
    if let Some(kept) = approved_just_now(&file, generation)
        && let Ok(wallet) = Wallet::open(&profile.file, kept.as_ref().map(|p| p.as_str()))
        && wallet.address() == profile.address
    {
        return Ok((wallet, kept));
    }
    let (wallet, used) = unlocked_now(app, generation, profile, prompt, password)?;
    *APPROVED.lock().unwrap_or_else(|p| p.into_inner()) = Some((file, generation, std::time::Instant::now(), used.clone()));
    Ok((wallet, used))
}

fn unlocked_now(app: &AppHandle, generation: u64, profile: &Profile, prompt: &str, password: Option<String>) -> Result<(Wallet, Option<Zeroizing<String>>)> {
    authenticate(prompt).map_err(|_| "Approval cancelled.".to_string())?;
    check_session(app.clone(), generation)?;
    let owner = profile.address.to_string();
    let typed = password.filter(|p| !p.is_empty()).map(Zeroizing::new);
    let was_typed = typed.is_some();
    let known = payments::password_sources(app, generation, profile, &owner, typed, true)?;
    check_session(app.clone(), generation)?;
    let (wallet, used) = match Wallet::open(&profile.file, known.as_ref().map(|p| p.as_str())) {
        Ok(wallet) => (wallet, known),
        Err(e) => {
            let open = e.downcast_ref::<OpenError>().ok_or_else(|| "Could not open the selected wallet.".to_string())?;
            if was_typed {
                return Err(open_error(open).into());
            }
            // Nothing remembered (or what was is out of date): ask here, in
            // the native prompt, which carries the remember choice.
            let (entered, remember) = match crate::device::payment_password(app, format!("Unlock your wallet to {prompt}.")) {
                Ok(answer) => answer,
                Err(e) if e == "unavailable" => return Err(open_error(open).into()),
                Err(_) => return Err("Approval cancelled.".into()),
            };
            let entered = Zeroizing::new(entered);
            check_session(app.clone(), generation)?;
            let wallet = Wallet::open(&profile.file, Some(&entered)).map_err(|_| "Could not unlock this wallet. Check your password.".to_string())?;
            if wallet.address() == profile.address && remember != Remember::Never && wallet.has_password() {
                payments::keep_password(app, generation, &owner, profile, remember, &entered);
            }
            (wallet, Some(entered))
        }
    };
    if wallet.address() != profile.address {
        return Err("The wallet changed. Try again.".into());
    }
    Ok((wallet, used))
}

fn open_error(e: &OpenError) -> &'static str {
    match e {
        OpenError::NeedsPassword => "password: needed",
        OpenError::WrongPassword => "password: wrong",
    }
}

/// Opens the wallet for an offer's stored approval: a signing copy for
/// Orien and a second one to read keys from. Only for the offer it was kept for.
fn open_granted<'a>(ctx: &'a Context, client: &'a Client, password: Option<&str>) -> Option<offers::Granted<'a>> {
    let open = || Wallet::open(&ctx.profile.file, password).ok().filter(|w| w.address() == ctx.profile.address);
    let (signing, reader) = (open()?, open()?);
    let fee_secret = reader.solana_secret();
    let own_secret = reader.solana_devnet_secret();
    Some(offers::Granted {
        orien: Box::new(Ledger::new(client, &ctx.profile, Some(Signing::Here(signing)))),
        order_key: Box::new(move |i| reader.order_key(i)),
        fee_secret,
        own_secret,
    })
}

/// Opens the wallet again with the password that just opened it, to read
/// its keys a second time.
fn opened(profile: &Profile, password: Option<&str>) -> Result<Wallet> {
    let wallet = Wallet::open(&profile.file, password.filter(|p| !p.is_empty())).map_err(|e| {
        e.downcast_ref::<OpenError>().map_or("Could not open the selected wallet.", open_error).to_string()
    })?;
    if wallet.address() != profile.address {
        return Err("The wallet changed. Try again.".into());
    }
    Ok(wallet)
}

/// The wallet's own Solana address and its key, as 1.x's `ensureOwnSol`:
/// refunds, payouts and payments always use it. Saved for the window too
/// when this copy hadn't saved it yet, so it is never asked for.
fn own_sol(profile: &Profile, wallet: &Wallet) -> (String, [u8; 32]) {
    let secret = wallet.solana_devnet_secret();
    let address = solana::text(&Keypair::from_secret(&secret).pubkey());
    if profile.solana_address().as_deref() != Some(address.as_str()) {
        let _ = crate::wallets::cache_address(&profile.root, wallet);
    }
    (address, secret)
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
    /// What taking one sell offer, or making one buy order, needs from this
    /// wallet's Solana balance besides the SOL for the ORN.
    take_extra_sol: Option<String>,
    order_extra_sol: Option<String>,
    /// This wallet's own Solana balance, read here too so the ticket never
    /// waits on the wallet's asset list to know what it can spend.
    own_sol: Option<String>,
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
        take_extra_sol: None,
        order_extra_sol: None,
        own_sol: None,
        filler_ready: filler.is_some(),
        offers,
        filler,
    })
}

/// What a take and a buy order need besides the SOL for the ORN, asked of
/// Solana once and kept: rents hardly change.
fn extras() -> (Option<u64>, Option<u64>) {
    static KEPT: Mutex<(Option<u64>, Option<u64>)> = Mutex::new((None, None));
    let mut kept = KEPT.lock().unwrap_or_else(|p| p.into_inner());
    if kept.0.is_none() || kept.1.is_none() {
        let sol = exchange::solana_for(exchange::cluster());
        kept.0 = kept.0.or_else(|| offers::take_extras(&sol).ok());
        kept.1 = kept.1.or_else(|| exchange::order_extras(&sol).ok());
    }
    *kept
}

/// The open buy orders sellers can fill, and what a new order needs to know.
#[tauri::command]
pub async fn exchange_book(app: AppHandle, generation: u64, owner: String) -> Result<Book> {
    run(app, generation, move |app| {
        let profile = payments::current(app, generation, &owner)?;
        let mut book = read_book(&Session(Network::new(app).map_err(str::to_string)?), &owner)?;
        let (take, order) = extras();
        book.take_extra_sol = take.map(exchange::show_sol);
        book.order_extra_sol = order.map(exchange::show_sol);
        book.own_sol = profile
            .solana_address()
            .and_then(|a| solana::address(&a).ok())
            .and_then(|key| exchange::solana_for(exchange::cluster()).balance(&key).ok())
            .map(exchange::show_sol);
        Ok(book)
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

/// Held while this wallet's orders are stepped, so the window's look and
/// the background's never step the same orders at once.
static STEPPING: Mutex<()> = Mutex::new(());
/// When the orders were last stepped (seconds).
static LAST_STEP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// What the last step found, for the window to show at once while the next
/// step is still under way: (owner, signed in, the orders).
static LATEST: Mutex<Option<(String, bool, Vec<View>)>> = Mutex::new(None);

/// Whether an order is in the middle of something (so it is stepped and
/// shown every few seconds rather than every 15).
fn moving(view: &View) -> bool {
    !matches!(view.stage, "done" | "cancelled" | "open")
}

fn latest(owner: &str) -> Option<Mine> {
    let kept = LATEST.lock().unwrap_or_else(|e| e.into_inner());
    kept.as_ref().filter(|(o, ..)| o == owner).map(|(_, signed_in, orders)| Mine { signed_in: *signed_in, orders: orders.clone(), recovered: None })
}

/// Lists this wallet's orders as they stand. Moves them a step first (nothing
/// here signs), unless a step is under way or just ran: then what it found
/// is shown at once, so the window never waits behind Solana.
#[tauri::command]
pub async fn exchange_mine(app: AppHandle, generation: u64, owner: String) -> Result<Mine> {
    run(app, generation, move |app| {
        payments::current(app, generation, &owner)?;
        let fresh = exchange::now().saturating_sub(LAST_STEP.load(std::sync::atomic::Ordering::Relaxed)) < 2;
        match STEPPING.try_lock() {
            Ok(_held) if !fresh => step_mine(app, generation, &owner),
            Ok(_held) => match latest(&owner) {
                Some(mine) => Ok(mine),
                None => step_mine(app, generation, &owner),
            },
            Err(_) => match latest(&owner) {
                Some(mine) => Ok(mine),
                None => {
                    let _held = STEPPING.lock().unwrap_or_else(|e| e.into_inner());
                    step_mine(app, generation, &owner)
                }
            },
        }
    })
    .await
}

/// One step of everything this wallet has on the exchange, and what to tell
/// the person about it.
fn step_mine(app: &AppHandle, generation: u64, owner: &str) -> Result<Mine> {
    let ctx = context(app, generation, owner)?;
    *LAST_OWNER.lock().unwrap_or_else(|e| e.into_inner()) = Some(owner.to_string());
    step_with(app, ctx, generation, owner)
}

/// The wallet last open here, stepped on while the app is locked (1.x went
/// on with swaps and refunds in the background): nothing is signed but by
/// approvals the person already gave.
static LAST_OWNER: Mutex<Option<String>> = Mutex::new(None);

fn step_locked(app: &AppHandle, owner: &str) -> Result<Mine> {
    use tauri::Manager;
    let root = app.path().data_dir().map_err(|_| "profile")?.join(crate::profile::FOLDER);
    let profile = Profile::open(&root, Some(owner)).map_err(|_| "The selected wallet is no longer available.".to_string())?;
    let cluster = exchange::cluster();
    let ctx = Context { market: Session(Network::new(app).map_err(str::to_string)?), sol: exchange::solana_for(cluster), cluster, profile };
    step_with(app, ctx, u64::MAX, owner)
}

fn step_with(app: &AppHandle, ctx: Context, generation: u64, owner: &str) -> Result<Mine> {
    LAST_STEP.store(exchange::now(), std::sync::atomic::Ordering::Relaxed);
    let owner = owner.to_string();
    let client = ctx.profile.client();
    client.follow();
    let ledger = Ledger::new(&client, &ctx.profile, None);
    let env = ctx.env();
    exchange::rescue(&env);
    let all = exchange::step_all(&env, &ledger, &owner, &ctx.profile.file)?;
    // Look for stranded SOL now: a wallet with no password opens without
    // asking; one with a password opens with an approval the person gave
    // for an exchange action still going. It only ever sends SOL home, to
    // this wallet's own Solana address.
    // Opening with a password is slow on purpose: every 5 minutes at most.
    static LAST_UNLOCKED_SCAN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let password = if Wallet::open(&ctx.profile.file, None).is_ok() {
        Some(None)
    } else if exchange::now().saturating_sub(LAST_UNLOCKED_SCAN.load(std::sync::atomic::Ordering::Relaxed)) >= 300 {
        LAST_UNLOCKED_SCAN.store(exchange::now(), std::sync::atomic::Ordering::Relaxed);
        approval::any_for(&ctx.profile.root, &ctx.profile.file)
    } else {
        None
    };
    if let Some(password) = password
        && let Ok(wallet) = Wallet::open(&ctx.profile.file, password.as_deref())
        && wallet.address() == ctx.profile.address
    {
        scan_quietly(&ctx, &owner, generation, &wallet);
    }
    // A buy order paid from this wallet whose payment hasn't arrived: paid
    // again (never twice: `pay_once` waits for one that can still land),
    // with the approval kept when it was placed.
    for order in all.iter().filter(|o| o.self_pay && o.stage == OrderStage::Funding && o.belongs_to(&owner, &ctx.profile.file)) {
        let password = match order.key_index {
            Some(index) => approval::approved(&ctx.profile.root, exchange::order_approval(index), 0, &ctx.profile.file),
            None => None,
        };
        let password = password.or_else(|| Wallet::open(&ctx.profile.file, None).ok().map(|_| None));
        if let Some(password) = password
            && let Ok(wallet) = Wallet::open(&ctx.profile.file, password.as_deref())
            && wallet.address() == ctx.profile.address
        {
            let (_, own) = own_sol(&ctx.profile, &wallet);
            let _ = exchange::pay_order(&env, &order.id, &own);
        }
    }
    // A sale whose ORN lock waits on approval: locked now with the approval
    // kept when it was sold, as 1.x, so the buyer isn't left waiting.
    let waiting: Vec<String> = all
        .iter()
        .filter(|o| o.role == OrderRole::Seller && o.problem.as_deref() == Some(APPROVAL) && !o.finished() && o.belongs_to(&owner, &ctx.profile.file))
        .map(|o| o.id.clone())
        .collect();
    let mut locked = false;
    for id in &waiting {
        let password = approval::approved(&ctx.profile.root, exchange::sale_approval(id), 0, &ctx.profile.file)
            .or_else(|| Wallet::open(&ctx.profile.file, None).ok().map(|_| None));
        if let Some(password) = password
            && let Ok(wallet) = Wallet::open(&ctx.profile.file, password.as_deref())
            && wallet.address() == ctx.profile.address
        {
            let signing = Ledger::new(&client, &ctx.profile, Some(Signing::Here(wallet)));
            let _ = exchange::step_all(&env, &signing, &owner, &ctx.profile.file);
            locked = true;
            break;
        }
    }
    let all = if locked || all.iter().any(|o| o.self_pay && o.stage == OrderStage::Funding) { exchange::load(&ctx.profile.root) } else { all };
    let recovered = exchange::take_recovered(&ctx.profile.root, &owner);
    let mut orders = mine(&ctx, &owner, all);
    let signed_in = ctx.market.0.signed_in();
    let mut board_read = false;
    // Sell offers and SOL swaps move along too; nothing here signs.
    if signed_in
        && let Ok(stepped) = offers::step(&env, &ledger, &owner, &ctx.profile.file, None, Some(&|password: Option<&str>| open_granted(&ctx, &client, password)))
    {
        board_read = stepped.board_problem.is_none();
        orders.extend(stepped.views);
        orders.sort_by_key(|o| std::cmp::Reverse(o.created));
    }
    tell(app, &ctx.profile.root, &owner, &orders, board_read);
    *LATEST.lock().unwrap_or_else(|e| e.into_inner()) = Some((owner.clone(), signed_in, orders.clone()));
    LAST_STEP.store(exchange::now(), std::sync::atomic::Ordering::Relaxed);
    Ok(Mine { signed_in, orders, recovered })
}

/// Tells the person what changed (`exchange::news`), as system notifications.
fn tell(app: &AppHandle, dir: &std::path::Path, owner: &str, orders: &[View], board_read: bool) {
    let said = exchange::news::with_told(dir, owner, |told, first| exchange::news::news(told, orders, board_read, first, exchange::now()));
    for text in said {
        crate::alerts::tell(app, &text);
    }
    // The Dock (or launcher) badge counts what needs the person, as 1.x.
    let waiting = orders.iter().filter(|v| !v.finished && (v.needs_approval || v.short_by.is_some())).count();
    crate::alerts::badge(app, waiting);
}

/// While the wallet is open: tells the swap board so every 15 seconds on its
/// own (a slow step must never make this wallet's offers look offline, as
/// 1.x's `board_here`), and moves every order along every 15 seconds, so a
/// taken offer is locked, a payment made and a swap finished with the
/// Exchange screen closed too, and the person is told.
pub fn watch(app: AppHandle) {
    let here = app.clone();
    std::thread::spawn(move || {
        loop {
            // While locked too, for the wallet last open: its offers stay
            // online and taken ones are locked (1.x's `board_here`).
            let here_owner = crate::unlocked_wallet(&here).map(|(_, o)| o).or_else(|| LAST_OWNER.lock().unwrap_or_else(|e| e.into_inner()).clone());
            if here_owner.is_some()
                && let Ok(network) = Network::new(&here)
                && network.signed_in()
            {
                let _ = network.request("GET", "swaps/mine").call();
            }
            std::thread::sleep(Duration::from_secs(15));
        }
    });
    std::thread::spawn(move || {
        loop {
            // Every 3 seconds while a swap or order is under way, so each
            // step shows as it happens; every 15 otherwise.
            let busy = LATEST.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|(_, _, orders)| orders.iter().any(moving));
            let gap = if busy { 3 } else { 15 };
            std::thread::sleep(Duration::from_secs(if busy { 3 } else { 5 }));
            let open = crate::unlocked_wallet(&app);
            let last = LAST_OWNER.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if open.is_none() && last.is_none() {
                continue;
            }
            if exchange::now().saturating_sub(LAST_STEP.load(std::sync::atomic::Ordering::Relaxed)) < gap {
                continue;
            }
            let Ok(_held) = STEPPING.try_lock() else { continue };
            let stepped = match (open, last) {
                (Some((generation, owner)), _) => step_mine(&app, generation, &owner),
                (None, Some(owner)) => step_locked(&app, &owner),
                (None, None) => continue,
            };
            if let Err(error) = stepped
                && error != "signed-out"
            {
                eprintln!("exchange: {error}");
            }
        }
    });
}

/// What a swap answers when a newer Orien Wallet is out (1.x's words).
pub const NEEDS_UPDATE: &str = "The Exchange needs the newest Orien Wallet. Update first: it takes a moment, and the app reopens by itself.";

/// When the newest version was last asked for, and whether a newer one was found.
static NEWEST: Mutex<Option<(u64, bool)>> = Mutex::new(None);

/// Swaps need the newest Orien Wallet: both sides' wallets must run a swap
/// the same way (1.x's gate). Asked again every 10 minutes; offline, or with
/// the update check unavailable, the swap goes ahead and the Market says if
/// it can't.
async fn newest_wallet(app: &AppHandle) -> Result<()> {
    let known = *NEWEST.lock().unwrap_or_else(|e| e.into_inner());
    let newer = match known {
        Some((at, newer)) if exchange::now().saturating_sub(at) < 600 => newer,
        _ => {
            let Ok(answer) = crate::device::update(app.clone(), false, None).await else { return Ok(()) };
            let newer = answer["current"].as_bool() != Some(true) && answer.get("failed").is_none();
            *NEWEST.lock().unwrap_or_else(|e| e.into_inner()) = Some((exchange::now(), newer));
            newer
        }
    };
    if newer { Err(NEEDS_UPDATE.into()) } else { Ok(()) }
}

/// Installs the newest Orien Wallet from the Exchange (1.x's "Update to
/// Latest"): the app reopens by itself.
#[tauri::command]
pub async fn exchange_update(app: AppHandle, generation: u64) -> Result<()> {
    check_session(app.clone(), generation)?;
    crate::device::update(app, true, Some(generation)).await.map(|_| ()).map_err(|e| match e {
        "busy" => "A payment or swap is still going. Try again in a minute.".to_string(),
        _ => "Update failed, try again".to_string(),
    })
}

/// Places a buy order: made and kept (with its keys) at once, then paid
/// from the pay screen. Approved like a payment.
#[tauri::command]
pub async fn exchange_buy(app: AppHandle, generation: u64, owner: String, orn: String, sol: String, _refund: String, password: Option<String>) -> Result<Value> {
    newest_wallet(&app).await?;
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        let orn = money::read(&orn)?;
        let lamports = exchange::read_sol(&sol)?;
        let book = read_book(&ctx.market, &owner)?;
        if !ctx.market.0.signed_in() {
            return Err("signed-out".into());
        }
        let filler = book.filler.ok_or("The Market has no order book open right now.")?;
        let (wallet, used) = unlocked(
            app,
            generation,
            &ctx.profile,
            &format!("place a buy order for {} ORN at {} SOL", money::show(orn as i128), exchange::show_sol(lamports)),
            password,
        )?;
        scan_quietly(&ctx, &owner, generation, &wallet);
        // Refunds go to this wallet's own Solana address, and it pays the
        // order from its balance at once (1.x): nothing to send by hand.
        let (refund, own) = own_sol(&ctx.profile, &wallet);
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
                own: Some(own),
            },
        )?;
        // Approved now for paying it from this wallet later, as for a take:
        // a payment that didn't go is tried again by the steps unattended.
        if let Some(index) = exchange::load(&ctx.profile.root).iter().find(|o| o.id == id).and_then(|o| o.key_index) {
            approval::approve(&ctx.profile.root, exchange::order_approval(index), 0, &ctx.profile.file, used.as_ref().map(|p| p.as_str()));
        }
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
    _payout: String,
    password: Option<String>,
) -> Result<Value> {
    newest_wallet(&app).await?;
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
        let (wallet, used) = unlocked(
            app,
            generation,
            &ctx.profile,
            &format!("sell {} ORN into a buy order", money::show(units as i128)),
            password,
        )?;
        scan_quietly(&ctx, &owner, generation, &wallet);
        // Paid to this wallet's own Solana address, as in 1.x.
        let (payout, _) = own_sol(&ctx.profile, &wallet);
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
        // Approved now for locking the ORN later too (1.x): a lock that
        // couldn't go in time is finished by the steps, with no click.
        approval::approve(&ctx.profile.root, exchange::sale_approval(&id), 0, &ctx.profile.file, used.as_ref().map(|p| p.as_str()));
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
        let (wallet, used) = unlocked(
            app,
            generation,
            &ctx.profile,
            &format!("lock {} ORN for the buyer to finish your sale", money::show(order.orn as i128)),
            password,
        )?;
        approval::approve(&ctx.profile.root, exchange::sale_approval(&id), 0, &ctx.profile.file, used.as_ref().map(|p| p.as_str()));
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
        // A sell offer on the swap board: taken down while nobody has taken it.
        if let Some(offer) = offers::offer_of(&id) {
        // Never at the same time as the background steps move it along.
        let _held = STEPPING.lock().unwrap_or_else(|e| e.into_inner());
            exchange::news::withdrawn_here(&ctx.profile.root, &owner, offer);
            return offers::cancel_offer(&ctx.env(), &owner, offer);
        }
        if offers::load_kept(&ctx.profile.root).iter().any(|k| k.id == id && k.belongs_to(&owner, &ctx.profile.file)) {
            return Err("A swap that is under way can't be cancelled. It ends by itself.".into());
        }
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


// ---- Sell offers on the swap board ---------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfferView {
    id: i64,
    seller: String,
    orn: String,
    sol: String,
    price: String,
    mine: bool,
    offline: bool,
    min: String,
}

/// The open sell offers (asks) for SOL, as (view, ask for planning).
fn read_offers(session: &Session) -> Result<Vec<(OfferView, offers::Ask)>> {
    let list = answer(session.0.request("GET", "swaps?coins=sol&sides=sell").call())?;
    // The offers of this account: the list names sellers by account, not by wallet.
    let mine_ids: Vec<i64> = if session.0.signed_in() {
        answer(session.0.request("GET", "swaps/mine").call())
            .ok()
            .and_then(|m| {
                m["swaps"].as_array().map(|all| {
                    all.iter().filter(|i| i["selling"].as_bool() == Some(true)).filter_map(|i| i["offer"]["id"].as_i64()).collect()
                })
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    Ok(list["offers"]
        .as_array()
        .map(|all| {
            all.iter()
                .filter(|o| o["side"].as_str() == Some("sell") && o["coin"].as_str() == Some("sol") && o["state"].as_str() == Some("open"))
                .filter(|o| o["book"].as_bool() != Some(true) && o["order_pubkey"].is_null())
                // As in 1.x: a seller whose wallet is closed is left off the board (their own offers stay listed).
                .filter(|o| o["seller_online"].as_bool() != Some(false) || mine_ids.contains(&o["id"].as_i64().unwrap_or(0)))
                .map(|o| {
                    let id = o["id"].as_i64().unwrap_or(0);
                    let (orn, lamports) = (orn_units(&o["orn"]), orn_units(&o["lamports"]));
                    let mine = mine_ids.contains(&id);
                    (
                        OfferView {
                            id,
                            seller: o["seller_name"].as_str().unwrap_or_default().to_string(),
                            orn: money::show(orn as i128),
                            sol: exchange::show_sol(lamports),
                            price: per_orn(lamports, orn),
                            mine,
                            offline: o["seller_online"].as_bool() == Some(false),
                            min: money::show(offers::min_part(orn, lamports) as i128),
                        },
                        offers::Ask { id, orn, lamports, mine },
                    )
                })
                .collect()
        })
        .unwrap_or_default())
}

/// The sell offers on the swap board (asks): SOL for ORN.
#[tauri::command]
pub async fn exchange_offers(app: AppHandle, generation: u64, owner: String) -> Result<Vec<OfferView>> {
    run(app, generation, move |app| {
        payments::current(app, generation, &owner)?;
        Ok(read_offers(&Session(Network::new(app).map_err(str::to_string)?))?.into_iter().map(|(v, _)| v).collect())
    })
    .await
}

/// Puts a sell offer on the board (any part of it can be bought). Approved
/// like a payment; nothing is locked until someone takes it.
#[tauri::command]
pub async fn exchange_post_offer(app: AppHandle, generation: u64, owner: String, orn: String, sol: String, _payout: String, password: Option<String>) -> Result<()> {
    newest_wallet(&app).await?;
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        if !ctx.market.0.signed_in() {
            return Err("signed-out".into());
        }
        let (units, lamports) = (money::read(&orn)?, exchange::read_sol(&sol)?);
        let _writer = payments::writer(&ctx.profile)?;
        let (wallet, used) = unlocked(
            app,
            generation,
            &ctx.profile,
            &format!("offer {} ORN for {} SOL", money::show(units as i128), exchange::show_sol(lamports)),
            password,
        )?;
        scan_quietly(&ctx, &owner, generation, &wallet);
        // Paid to this wallet's own Solana address, as in 1.x.
        let (payout, _) = own_sol(&ctx.profile, &wallet);
        // Approved here once, as in 1.x: later steps of this offer (locking
        // the ORN when someone takes it) go ahead with this approval.
        let kept_password = used.as_ref().map(|p| p.to_string());
        let approve = |offer: i64, total: u64| approval::approve(&ctx.profile.root, offer, total, &ctx.profile.file, kept_password.as_deref());
        offers::post_offer(&ctx.env(), &owner, &ctx.profile.file, units, lamports, &payout, &approve).map(|_| ())
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TakeStarted {
    id: String,
    pay_address: String,
    pay_link: String,
    sol: String,
    pay_amount: String,
    orn: String,
    /// The wallet paid it from its own Solana balance: nothing to send.
    paid_from_wallet: bool,
    /// SOL the wallet's Solana balance is short by (it then waits for the QR or link).
    short_by: Option<String>,
}

/// Takes `orn` of an offer (all or part). The buyer pays from their own SOL
/// wallet to the address returned. Needs the wallet open (its keys make the
/// address), so with a password it asks for one, like placing a buy order.
#[tauri::command]
pub async fn exchange_take_offer(app: AppHandle, generation: u64, owner: String, offer: i64, orn: String, _refund: String, password: Option<String>) -> Result<TakeStarted> {
    newest_wallet(&app).await?;
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        if !ctx.market.0.signed_in() {
            return Err("signed-out".into());
        }
        let units = money::read(&orn)?;
        let _writer = payments::writer(&ctx.profile)?;
        let (wallet, used) = unlocked(app, generation, &ctx.profile, &format!("buy {} ORN from a sell offer", money::show(units as i128)), password)?;
        scan_quietly(&ctx, &owner, generation, &wallet);
        // Paid from, and refunded to, this wallet's own Solana address (1.x).
        // Too little SOL there: said now, before the offer is held for nothing.
        let (refund, own) = own_sol(&ctx.profile, &wallet);
        if let Some((_, ask)) = read_offers(&ctx.market)?.into_iter().find(|(v, _)| v.id == offer) {
            let need = offers::estimate_to_pay(&ctx.sol, offers::cost_of(&ask, units.min(ask.orn)))? + FEE;
            let balance = ctx.sol.balance(&Keypair::from_secret(&own).pubkey()).map_err(|e| format!("Could not reach Solana: {e}"))?;
            // Solana keeps a minimum in any wallet it doesn't empty.
            let minimum = ctx.sol.rent(0).map_err(|e| format!("Could not reach Solana: {e}"))?;
            if balance.checked_sub(need).is_none_or(|left| left != 0 && left < minimum) {
                return Err(format!(
                    "This wallet's Solana balance is {} SOL, and buying this needs about {} SOL, with {} SOL left in the wallet as Solana requires. Add SOL to this wallet's Solana address, then try again.",
                    exchange::show_sol(balance),
                    exchange::show_sol(need),
                    exchange::show_sol(minimum)
                ));
            }
        }
        let keys = |i: u32| wallet.order_key(i);
        let started = offers::take_offer(&ctx.env(), &owner, &ctx.profile.file, offer, units, &refund, &keys)?;
        // Approved at taking, as in 1.x: claiming the ORN later needs no prompt.
        approval::approve(&ctx.profile.root, started.offer, started.orn, &ctx.profile.file, used.as_ref().map(|p| p.as_str()));
        // Paid from this wallet's own Solana balance by the steps, as in
        // 1.x: once the seller's ORN are locked and checked.
        Ok(TakeStarted {
            paid_from_wallet: true,
            short_by: None,
            id: offers::offer_id(started.offer),
            pay_address: started.pay_address,
            pay_link: started.pay_link,
            sol: exchange::show_sol(started.lamports),
            pay_amount: exchange::show_sol(started.pay_amount),
            orn: money::show(started.orn as i128),
        })
    })
    .await
}

/// Takes down this wallet's open offer.
#[tauri::command]
pub async fn exchange_cancel_offer(app: AppHandle, generation: u64, owner: String, offer: i64, _password: Option<String>) -> Result<()> {
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        // Never at the same time as the background steps move it along.
        let _held = STEPPING.lock().unwrap_or_else(|e| e.into_inner());
        exchange::news::withdrawn_here(&ctx.profile.root, &owner, offer);
        offers::cancel_offer(&ctx.env(), &owner, offer)
    })
    .await
}

/// The step of an offer's swap that needs the person: starting a sale when
/// someone took the offer (locks the ORN) or claiming a purchase's ORN.
/// Approved like a payment.
#[tauri::command]
pub async fn exchange_finish_offer(app: AppHandle, generation: u64, owner: String, id: String, password: Option<String>) -> Result<()> {
    run(app, generation, move |app| {
        let ctx = context(app, generation, &owner)?;
        let offer = offers::offer_for(&ctx.profile.root, &owner, &ctx.profile.file, &id).ok_or("Could not find that swap.")?;
        let _writer = payments::writer(&ctx.profile)?;
        let (wallet, used) = unlocked(app, generation, &ctx.profile, "finish your swap on the swap board", password)?;
        scan_quietly(&ctx, &owner, generation, &wallet);
        // The same wallet, read again for the keys: only the first one signs.
        let reader = opened(&ctx.profile, used.as_ref().map(|p| p.as_str()))?;
        let order_key = |i: u32| reader.order_key(i);
        let approved = offers::Approved { order_key: &order_key, fee_secret: reader.solana_secret(), own_secret: reader.solana_devnet_secret() };
        let client = ctx.profile.client();
        client.follow();
        let ledger = Ledger::new(&client, &ctx.profile, Some(Signing::Here(wallet)));
        let env = ctx.env();
        let started = std::time::Instant::now();
        for round in 0.. {
            let stepped = offers::step(&env, &ledger, &owner, &ctx.profile.file, Some(&approved), None)?;
            let view = stepped.views.into_iter().find(|v| v.offer == Some(offer)).ok_or("Could not find that swap.")?;
            let past = !view.needs_approval && !matches!(view.stage, "locking" | "claim" | "approve") && round >= 1;
            let stuck = view.problem.is_some() && started.elapsed() > Duration::from_secs(10);
            if past || stuck || started.elapsed() > Duration::from_secs(75) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_secs(3));
        }
        Ok(())
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedPart {
    offer: i64,
    orn: String,
    sol: String,
    seller: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Planned {
    parts: Vec<PlannedPart>,
    orn: String,
    sol: String,
    capped: bool,
    /// Made smaller so this wallet's Solana balance also covers the deposit
    /// and fees of each offer taken.
    fitted: bool,
}

/// How a market buy would be spread over the cheapest offers: by ORN
/// (`by` "orn", `amount` in ORN) or by SOL ("sol"), with an optional price
/// limit in SOL per ORN. Nothing is taken.
#[tauri::command]
pub async fn exchange_plan_buy(app: AppHandle, generation: u64, owner: String, by: String, amount: String, limit: Option<String>) -> Result<Planned> {
    run(app, generation, move |app| {
        let profile = payments::current(app, generation, &owner)?;
        let (by, amount) = match by.as_str() {
            "orn" => (offers::By::Orn, money::read(&amount)?),
            "sol" => (offers::By::Sol, exchange::read_sol(&amount)?),
            _ => return Err("Choose ORN or SOL.".into()),
        };
        let limit = limit.filter(|l| !l.trim().is_empty()).map(|l| exchange::read_sol(&l)).transpose()?;
        let list = read_offers(&Session(Network::new(app).map_err(str::to_string)?))?;
        let asks: Vec<offers::Ask> = list.iter().map(|(_, a)| a.clone()).collect();
        // A buy by SOL spends at most what this wallet's own Solana balance
        // can pay once each offer's deposit and fees are counted (1.x).
        let own = profile.solana_address().and_then(|a| solana::address(&a).ok());
        let balance = match (by, own, extras().0) {
            (offers::By::Sol, Some(key), Some(each)) => exchange::solana_for(exchange::cluster()).balance(&key).ok().map(|b| (b, each)),
            _ => None,
        };
        let (plan, fitted) = match balance {
            Some((balance, each)) => {
                let (plan, fitted) = offers::fit_plan(&asks, amount, limit, balance, each);
                if plan.parts.is_empty() && fitted {
                    return Err(format!(
                        "This wallet's Solana balance is {} SOL, and taking an offer needs about {} SOL besides the ORN. Add SOL to this wallet's Solana address, then try again.",
                        exchange::show_sol(balance),
                        exchange::show_sol(each)
                    ));
                }
                (plan, fitted)
            }
            None => (offers::plan(&asks, by, amount, limit), false),
        };
        let parts = plan
            .parts
            .iter()
            .map(|(id, orn)| {
                let ask = asks.iter().find(|a| a.id == *id);
                let sol = ask.map_or(0, |a| offers::cost_of(a, *orn));
                PlannedPart {
                    offer: *id,
                    orn: money::show(*orn as i128),
                    sol: exchange::show_sol(sol),
                    seller: list.iter().find(|(v, _)| v.id == *id).map(|(v, _)| v.seller.clone()).unwrap_or_default(),
                }
            })
            .collect();
        Ok(Planned { parts, orn: money::show(plan.orn as i128), sol: exchange::show_sol(plan.lamports), capped: plan.capped, fitted })
    })
    .await
}

#[cfg(test)]
mod unlock_tests {
    use super::*;

    #[test]
    fn open_errors_ask_for_the_password() {
        assert_eq!(open_error(&OpenError::NeedsPassword), "password: needed");
        assert_eq!(open_error(&OpenError::WrongPassword), "password: wrong");
    }
}
