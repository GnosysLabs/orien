//! What the marketplace pages ask the server, under /api/market.
//!
//! Email codes and linked wallet signatures both issue a session cookie
//! that keeps the browser signed in. Changes need that cookie; reading
//! listings does not.

use crate::images::{self, Folder};
use crate::mail::Mailer;
use crate::once::Mark;
use crate::screen::{Screener, Verdict};
use crate::store::{self, COOKIE_SECONDS, Draft, Store};
use crate::wallets::Payments;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Locks the store. A request that panicked while holding it leaves the
/// store usable for everyone else: the lock is taken all the same, and
/// changes it had begun and not finished are undone first.
#[track_caller]
pub(crate) fn lock_store(store: &Mutex<Store>) -> HeldStore<'_> {
    let guard = lock_aside(store);
    // Nobody lets go of the store with changes half made on purpose.
    if !guard.db.is_autocommit()
        && let Err(error) = guard.db.execute_batch("ROLLBACK")
    {
        eprintln!("marketplace error: cannot undo unfinished changes: {error}");
    }
    HeldStore { guard, since: Instant::now(), by: std::panic::Location::caller() }
}

/// Locks, and when that takes a wait, lets the server's other requests go on
/// meanwhile: a save waits for the disk, which is slow at times, and a few
/// requests waiting behind it would otherwise keep all the server's threads.
fn lock_aside(store: &Mutex<Store>) -> std::sync::MutexGuard<'_, Store> {
    use std::sync::TryLockError;
    let wait = || {
        store.lock().unwrap_or_else(|poisoned| {
            store.clear_poison();
            poisoned.into_inner()
        })
    };
    match store.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::Poisoned(poisoned)) => {
            store.clear_poison();
            poisoned.into_inner()
        }
        Err(TryLockError::WouldBlock) => match tokio::runtime::Handle::try_current() {
            Ok(runtime) if runtime.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread => tokio::task::block_in_place(wait),
            _ => wait(),
        },
    }
}

/// Connections to the database that only read. They see everything saved so
/// far, and never wait for a save under way.
struct Readers {
    stores: Vec<Mutex<Store>>,
    next: std::sync::atomic::AtomicUsize,
}

impl Readers {
    const HOW_MANY: usize = 4;

    /// None for a store kept in memory, which has the one connection.
    fn beside(store: &Store) -> anyhow::Result<Readers> {
        let stores = match store.db.path() {
            Some(path) if !path.is_empty() => {
                (0..Readers::HOW_MANY).map(|_| Store::open_to_read(std::path::Path::new(path)).map(Mutex::new)).collect::<anyhow::Result<_>>()?
            }
            _ => Vec::new(),
        };
        Ok(Readers { stores, next: Default::default() })
    }

    /// One that nobody uses now, else the next in turn.
    fn pick(&self) -> Option<std::sync::MutexGuard<'_, Store>> {
        if self.stores.is_empty() {
            return None;
        }
        let first = self.next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let in_turn = |n: usize| &self.stores[first.wrapping_add(n) % self.stores.len()];
        Some((0..self.stores.len()).find_map(|n| in_turn(n).try_lock().ok()).unwrap_or_else(|| lock_aside(in_turn(0))))
    }
}

/// The store for reading: what it says all comes from one moment, and a
/// write is refused.
pub(crate) struct ReadStore<'a> {
    guard: std::sync::MutexGuard<'a, Store>,
}

impl<'a> ReadStore<'a> {
    fn new(guard: std::sync::MutexGuard<'a, Store>) -> anyhow::Result<ReadStore<'a>> {
        // Left behind by a request that panicked.
        if !guard.db.is_autocommit() {
            guard.db.execute_batch("ROLLBACK")?;
        }
        guard.db.execute_batch("PRAGMA query_only = ON; BEGIN")?;
        Ok(ReadStore { guard })
    }
}

impl std::ops::Deref for ReadStore<'_> {
    type Target = Store;
    fn deref(&self) -> &Store {
        &self.guard
    }
}

impl Drop for ReadStore<'_> {
    fn drop(&mut self) {
        // Nothing was written, so there is nothing to undo; this only ends
        // the reading. In memory the same connection writes afterwards.
        if let Err(error) = self.guard.db.execute_batch("ROLLBACK; PRAGMA query_only = OFF") {
            eprintln!("marketplace error: cannot finish reading: {error}");
        }
    }
}

/// The store while someone holds it. Everyone else waits meanwhile, so one
/// held for long is told in the log, with the place in the code.
pub(crate) struct HeldStore<'a> {
    guard: std::sync::MutexGuard<'a, Store>,
    since: Instant,
    by: &'static std::panic::Location<'static>,
}

impl HeldStore<'_> {
    const LONG: std::time::Duration = std::time::Duration::from_secs(2);
}

impl std::ops::Deref for HeldStore<'_> {
    type Target = Store;
    fn deref(&self) -> &Store {
        &self.guard
    }
}

impl std::ops::DerefMut for HeldStore<'_> {
    fn deref_mut(&mut self) -> &mut Store {
        &mut self.guard
    }
}

impl Drop for HeldStore<'_> {
    fn drop(&mut self) {
        let held = self.since.elapsed();
        if held >= HeldStore::LONG {
            eprintln!("the database was held for {:.1} s by {}:{}; everything else waited", held.as_secs_f64(), self.by.file(), self.by.line());
        }
    }
}

/// The cookie that keeps a browser signed in.
pub const COOKIE: &str = "orien_market";

pub struct App {
    store: Mutex<Store>,
    readers: Readers,
    mailer: Arc<Mailer>,
    screener: Arc<Screener>,
    pub(crate) images: Folder,
    /// Screenshots sent with problem reports: only the dashboard shows them.
    pub(crate) report_shots: Folder,
    /// What the network says about addresses.
    payments: Arc<dyn Payments>,
    /// Bitcoin's price in dollars.
    prices: Arc<crate::prices::Prices>,
    /// The marketplace's own Orien address. Sellers once proved their
    /// wallets by paying it; the dashboard names it among the holders.
    address: String,
    /// Whether the cookie is only sent over https: everywhere but tests.
    secure: bool,
    /// The site's address, for links in emails.
    origin: String,
    /// When contact-form messages were sent, and from which address, to
    /// keep anyone from flooding the inbox.
    contacts: Mutex<Vec<(Instant, String)>>,
    /// When problem reports came from Orien Wallet, and from which
    /// internet address, to keep anyone from flooding them.
    pub(crate) app_reports_sent: Mutex<Vec<(Instant, String)>>,
    /// The website's traffic counts.
    traffic: Arc<crate::traffic::Traffic>,
    /// The oldest swap rules a buyer's wallet may take offers with.
    min_swap_version: u32,
    /// How much visitors and accounts have used of what is limited.
    pub(crate) quotas: crate::quota::Quotas,
    /// Market events waiting for the push watcher to tell phones about.
    events: Mutex<Vec<crate::push::Event>>,
    /// The last notice phones were told of; below zero until the first look.
    pub(crate) pushed_notice: std::sync::atomic::AtomicI64,
    /// Pairing mailboxes, for moving a wallet between someone's devices.
    pairs: crate::pair::Mailboxes,
    /// The App Store reviewers' email and its fixed code, if set.
    review: Option<Review>,
    /// What the explorer pages have already asked the network.
    explorer: crate::explorer::Explorer,
    /// The validators people can stake behind, as last looked up.
    validators: crate::validators::Validators,
    /// Who is writing in the group chat and each conversation right now.
    pub(crate) typing: crate::typing::Typing,
    /// Messages already sent, by the id their app gave them.
    pub(crate) sends: crate::once::Sends,
    pub(crate) writers: crate::spam::Writers,
    pub(crate) tube: Option<Arc<crate::orientube::Library>>,
    /// Who may register websites for Sign in with Orien.
    sign_in: crate::oidc::Gate,
    /// The community's leaderboards, kept current by its watcher.
    community: crate::community::Community,
    /// What sellers' wallets could spend, and when that was asked.
    spendable: Mutex<HashMap<String, (std::time::Instant, u64)>>,
    /// Wallets being asked about in the background now.
    asking: Mutex<HashSet<String>>,
    /// The KLIPY key the apps search GIFs with, from the user's own
    /// device as KLIPY requires; empty when GIFs are off.
    klipy_key: String,
    /// Problems told to the founder in Discord's #network-alerts.
    alerts: crate::alerts::Alerts,
    /// Where Orien AI Support is answered: the Discord bot's expert, such
    /// as http://127.0.0.1:7300/support. None: it isn't available.
    support: Option<String>,
    /// Solana `orien-order` reader & relayer for funded buy orders.
    order_chain: Option<Arc<dyn crate::orders::OrderChain>>,
    /// Solana `orien-book` reader & filler for buy orders that fill in parts.
    book_chain: Option<Arc<dyn crate::books::BookChain>>,
    swap_chain: Option<Arc<dyn crate::trades_goal::SwapChain>>,
    /// How SOL are taken for sellers whose ORN are locked. None: no such
    /// sell orders are taken.
    seller: Option<Arc<crate::locked::Seller>>,
    /// Who is at work on which sale of locked ORN.
    workers: crate::locked::Workers,
    /// Per-order SOL limit (in lamports) for funded buy orders.
    max_order_lamports: u64,
    /// Who translates the group chat into readers' languages.
    translator: Arc<crate::translate::Translator>,
    /// Who Oriens think with.
    pets_brain: Arc<crate::pets::Brain>,
    /// Public figures shared by pet replies on this Market.
    pub(crate) pet_live: crate::pets::Live,
    /// For tests: lookups made after a take is stored fail.
    fail_after_take: std::sync::atomic::AtomicBool,
}

/// One email, for App Store review, whose sign-in code never changes and is
/// never emailed. Wrong codes for it are counted, so it can't be guessed.
struct Review {
    email: String,
    code: String,
    misses: Mutex<Vec<Instant>>,
}

/// Wrong codes allowed for the review email in an hour.
const REVIEW_MISSES: usize = 10;

impl App {
    /// `origin` is the site's address, such as https://orien.network.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        store: Store,
        images: Folder,
        origin: &str,
        secure: bool,
        mailer: Mailer,
        screener: Screener,
        payments: Arc<dyn Payments>,
        address: &str,
    ) -> anyhow::Result<App> {
        let address = store::orien_address(address)?;
        let site = origin.trim_end_matches('/').to_string();
        anyhow::ensure!(url::Url::parse(origin)?.host_str().is_some(), "the origin has no host");
        Ok(App {
            readers: Readers::beside(&store)?,
            store: Mutex::new(store),
            mailer: Arc::new(mailer),
            screener: Arc::new(screener),
            report_shots: images.beside("report-shots")?,
            images,
            payments,
            prices: Arc::new(crate::prices::Prices::live()),
            address,
            secure,
            origin: site,
            contacts: Mutex::new(Vec::new()),
            app_reports_sent: Mutex::new(Vec::new()),
            traffic: Arc::new(crate::traffic::Traffic::in_memory()),
            min_swap_version: 0,
            quotas: crate::quota::Quotas::default(),
            events: Mutex::new(Vec::new()),
            pushed_notice: std::sync::atomic::AtomicI64::new(-1),
            pairs: crate::pair::Mailboxes::default(),
            review: None,
            explorer: crate::explorer::Explorer::default(),
            validators: crate::validators::Validators::default(),
            typing: crate::typing::Typing::default(),
            sends: crate::once::Sends::default(),
            writers: crate::spam::Writers::default(),
            tube: None,
            sign_in: crate::oidc::Gate::default(),
            community: crate::community::Community::default(),
            spendable: Mutex::new(HashMap::new()),
            asking: Mutex::new(HashSet::new()),
            klipy_key: String::new(),
            alerts: crate::alerts::Alerts::default(),
            support: None,
            order_chain: None,
            book_chain: None,
            swap_chain: None,
            seller: None,
            workers: crate::locked::Workers::default(),
            max_order_lamports: crate::orders::DEFAULT_MAX_ORDER_LAMPORTS,
            translator: Arc::new(crate::translate::Translator::Off),
            pets_brain: Arc::new(crate::pets::Brain::Off),
            pet_live: crate::pets::Live::default(),
            fail_after_take: std::sync::atomic::AtomicBool::new(false),
        })
    }

    /// Lets `email` sign in with the fixed `code`, for App Store review.
    pub fn with_review(mut self, email: &str, code: &str) -> anyhow::Result<App> {
        let code = code.trim().to_string();
        anyhow::ensure!(code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()), "the review code is 6 digits");
        self.review = Some(Review { email: store::email(email)?, code, misses: Mutex::new(Vec::new()) });
        Ok(self)
    }

    fn is_review(&self, email: &str) -> bool {
        self.review.as_ref().is_some_and(|r| r.email == email)
    }

    /// Checks a sign-in code: the review email's fixed one, or one emailed.
    fn check_code(&self, store: &Store, email: &str, visitor: &str, code: &str, consume: bool) -> Result<(), Failure> {
        let Some(review) = self.review.as_ref().filter(|r| r.email == email) else {
            return store.check_code(email, visitor, code, consume).map_err(refused);
        };
        let mut misses = review.misses.lock().unwrap();
        misses.retain(|at| at.elapsed() < std::time::Duration::from_secs(3600));
        if misses.len() >= REVIEW_MISSES {
            return Err(Failure::Refused("too many wrong codes; try again in an hour".into()));
        }
        let given = code.trim().as_bytes();
        let same = given.len() == review.code.len() && given.iter().zip(review.code.as_bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0;
        if !same {
            misses.push(Instant::now());
            return Err(Failure::Refused("that code is not right; check it and try again".into()));
        }
        Ok(())
    }

    /// Turns away takes from wallets on swap rules older than `version`.
    /// GIFs in the community composer, searched with this KLIPY key.
    /// Where to send alerts: the Discord bot's inbox, such as
    /// http://127.0.0.1:7301/alert.
    pub fn with_explorer(mut self, explorer: crate::explorer::Explorer) -> App {
        self.explorer = explorer;
        self
    }

    pub fn with_alerts(mut self, url: Option<String>) -> App {
        self.alerts = crate::alerts::Alerts::to(url);
        self
    }

    /// Where Orien AI Support is answered (see `support`).
    pub fn with_translator(mut self, translator: crate::translate::Translator) -> App {
        self.translator = Arc::new(translator);
        self
    }

    pub(crate) fn translator(&self) -> Arc<crate::translate::Translator> {
        self.translator.clone()
    }

    /// Who Oriens think with (see pets.rs).
    pub fn with_pets_brain(mut self, brain: crate::pets::Brain) -> App {
        self.pets_brain = Arc::new(brain);
        self
    }

    pub(crate) fn pets_brain(&self) -> Arc<crate::pets::Brain> {
        self.pets_brain.clone()
    }

    pub fn with_support(mut self, url: Option<String>) -> App {
        self.support = url.filter(|u| !u.trim().is_empty());
        self
    }

    pub(crate) fn support_url(&self) -> Option<String> {
        self.support.clone()
    }

    pub fn alerts(&self) -> &crate::alerts::Alerts {
        &self.alerts
    }

    pub fn with_klipy_key(mut self, key: String) -> App {
        self.klipy_key = key;
        self
    }

    pub(crate) fn klipy_key(&self) -> &str {
        &self.klipy_key
    }

    pub fn with_min_swap_version(mut self, version: u32) -> App {
        self.min_swap_version = version;
        self
    }

    pub fn with_order_chain(mut self, chain: Arc<dyn crate::orders::OrderChain>) -> App {
        self.order_chain = Some(chain);
        self
    }

    pub fn with_max_order_lamports(mut self, lamports: u64) -> App {
        self.max_order_lamports = lamports;
        self
    }

    pub fn with_book_chain(mut self, chain: Arc<dyn crate::books::BookChain>) -> App {
        self.book_chain = Some(chain);
        self
    }

    /// Where the trades goal checks that a swap's SOL were paid.
    pub fn with_swap_chain(mut self, chain: Arc<dyn crate::trades_goal::SwapChain>) -> App {
        self.swap_chain = Some(chain);
        self
    }

    /// Takes sell orders whose ORN are locked, and runs their sales.
    pub fn with_seller(mut self, seller: crate::locked::Seller) -> App {
        self.seller = Some(Arc::new(seller));
        self
    }

    /// What the secrets of the sales are sealed with. Without it no ORN can be
    /// listed; everything else goes on.
    pub fn with_sale_key(self, key: anyhow::Result<crate::locked::SaleKey>) -> App {
        if let Err(error) = key.and_then(|key| lock_store(&self.store).use_sale_key(key)) {
            eprintln!("no ORN can be listed for sale: {error:#}");
        }
        self
    }

    pub(crate) fn seller(&self) -> Option<Arc<crate::locked::Seller>> {
        self.seller.clone()
    }

    #[doc(hidden)]
    pub fn workers(&self) -> &crate::locked::Workers {
        &self.workers
    }

    pub(crate) fn swap_chain(&self) -> Option<Arc<dyn crate::trades_goal::SwapChain>> {
        self.swap_chain.clone()
    }

    pub(crate) fn book_chain(&self) -> Option<Arc<dyn crate::books::BookChain>> {
        self.book_chain.clone()
    }

    pub(crate) fn order_chain(&self) -> Option<Arc<dyn crate::orders::OrderChain>> {
        self.order_chain.clone()
    }

    #[track_caller]
    pub(crate) fn store_lock(&self) -> HeldStore<'_> {
        lock_store(&self.store)
    }

    /// Keeps the website's traffic counts in this folder.
    pub fn with_traffic(mut self, traffic: crate::traffic::Traffic) -> App {
        self.traffic = Arc::new(traffic);
        self
    }

    pub(crate) fn traffic(&self) -> &crate::traffic::Traffic {
        &self.traffic
    }

    /// Uses these prices instead of fetching them: for tests.
    pub fn with_prices(mut self, prices: crate::prices::Prices) -> App {
        self.prices = Arc::new(prices);
        self
    }

    /// Who may register websites for Sign in with Orien: everyone once it
    /// is open, else only these account names.
    pub fn with_sign_in(mut self, open: bool, developers: Vec<String>) -> App {
        self.sign_in = crate::oidc::Gate { open, developers: developers.into_iter().map(|n| n.to_lowercase()).collect() };
        self
    }

    pub(crate) fn sign_in_gate(&self) -> &crate::oidc::Gate {
        &self.sign_in
    }

    pub(crate) fn community(&self) -> &crate::community::Community {
        &self.community
    }

    pub(crate) fn origin(&self) -> &str {
        &self.origin
    }

    /// A path on this site as a whole address, such as for pictures.
    pub(crate) fn absolute(&self, path: &str) -> String {
        format!("{}{path}", self.origin.trim_end_matches('/'))
    }

    /// The folder the marketplace keeps its data in, beside its pictures.
    pub(crate) fn data_dir(&self) -> std::path::PathBuf {
        self.images.parent_dir()
    }

    #[track_caller]
    pub(crate) fn store(&self) -> HeldStore<'_> {
        lock_store(&self.store)
    }

    /// The store for a page that only reads: it never waits for a save.
    /// What decides or records a payment, an order or anything else that is
    /// then changed goes through `store`.
    pub(crate) fn reading(&self) -> anyhow::Result<ReadStore<'_>> {
        ReadStore::new(self.readers.pick().unwrap_or_else(|| lock_aside(&self.store)))
    }

    /// Ends the takes whose time ran out, if there are any, for a page that
    /// then only reads.
    pub(crate) fn lapse_swaps(&self) -> anyhow::Result<()> {
        if self.reading()?.swaps_to_lapse()? { self.store().lapse_swaps() } else { Ok(()) }
    }

    /// Saves something small that nobody waits for, such as that an app is
    /// open. Never anything about a payment or an order.
    pub(crate) fn save_later(self: &Arc<App>, what: &'static str, save: impl FnOnce(&Store) -> anyhow::Result<()> + Send + 'static) {
        let app = self.clone();
        tokio::task::spawn_blocking(move || {
            if let Err(error) = save(&app.store()) {
                eprintln!("{what}: {error:#}");
            }
        });
    }

    /// The store itself, for work that locks it only now and then.
    pub(crate) fn store_cell(&self) -> &Mutex<Store> {
        &self.store
    }

    pub(crate) fn own_address(&self) -> &str {
        &self.address
    }

    /// The Market's own Orien address.
    pub(crate) fn address(&self) -> &str {
        &self.address
    }

    pub(crate) fn screener(&self) -> Arc<Screener> {
        self.screener.clone()
    }

    pub(crate) fn images(&self) -> &Folder {
        &self.images
    }

    pub(crate) fn mailer(&self) -> &Mailer {
        &self.mailer
    }

    pub(crate) fn explorer(&self) -> &crate::explorer::Explorer {
        &self.explorer
    }

    pub(crate) fn validators(&self) -> &crate::validators::Validators {
        &self.validators
    }

    /// For tests: the next list of validators is looked up afresh.
    #[doc(hidden)]
    pub fn validators_forget_for_tests(&self) {
        self.validators.forget();
    }

    /// Whose each of these verified wallets is, as anyone may see it.
    pub(crate) fn wallet_profiles(&self, addresses: &[String]) -> anyhow::Result<Vec<(String, crate::proofs::WalletProfile)>> {
        lock_store(&self.store).wallet_profiles(addresses, None)
    }

    /// A wallet's owner as the apps are told of them.
    pub(crate) fn public_wallet_profile(&self, profile: crate::proofs::WalletProfile) -> serde_json::Value {
        public_wallet_profile(&self.origin, profile)
    }

    pub(crate) fn payments(&self) -> Arc<dyn Payments> {
        self.payments.clone()
    }

    #[doc(hidden)]
    pub fn pairs(&self) -> &crate::pair::Mailboxes {
        &self.pairs
    }

    /// Queues a notification for the phones of `event.account`.
    pub(crate) fn tell(&self, event: crate::push::Event) {
        let mut events = self.events.lock().unwrap();
        // Bounded, so a stalled watcher can't fill the memory.
        if events.len() < 10_000 {
            events.push(event);
        }
    }

    pub(crate) fn take_events(&self) -> Vec<crate::push::Event> {
        std::mem::take(&mut *self.events.lock().unwrap())
    }

    pub(crate) fn signed_in(&self, headers: &HeaderMap) -> Result<i64, Failure> {
        let token = cookie(headers).ok_or(Failure::SignIn)?;
        let (account, renew) = self.reading()?.session_as_is(&token)?.ok_or(Failure::SignIn)?;
        if renew {
            return self.store().session(&token)?.ok_or(Failure::SignIn);
        }
        Ok(account)
    }

    pub(crate) fn session_cookie(&self, token: &str, max_age: u64) -> HeaderValue {
        let secure = if self.secure { "; Secure" } else { "" };
        let value = format!("{COOKIE}={token}; Path=/api/market; HttpOnly; SameSite=Strict; Max-Age={max_age}{secure}");
        HeaderValue::from_str(&value).expect("a cookie of plain characters")
    }
}

fn cookie(headers: &HeaderMap) -> Option<String> {
    named_cookie(headers, COOKIE)
}

pub(crate) fn named_cookie(headers: &HeaderMap, key: &str) -> Option<String> {
    headers.get_all(header::COOKIE).iter().filter_map(|value| value.to_str().ok()).find_map(|cookies| {
        cookies.split(';').find_map(|pair| {
            let (name, value) = pair.trim().split_once('=')?;
            (name == key).then(|| value.to_string())
        })
    })
}

/// Why a request failed, as the pages are told.
pub enum Failure {
    /// Something the person can fix, said in plain words.
    Refused(String),
    /// Something that cannot be done right now, said in plain words.
    Unavailable(String),
    SignIn,
    /// Not allowed here at all, such as the dashboard off the tailnet.
    Forbidden(String),
    NotFound,
    Broken(anyhow::Error),
}

impl From<anyhow::Error> for Failure {
    fn from(error: anyhow::Error) -> Failure {
        Failure::Broken(error)
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Failure::Refused(message) => (StatusCode::BAD_REQUEST, message),
            Failure::Unavailable(message) => (StatusCode::SERVICE_UNAVAILABLE, message),
            Failure::SignIn => (StatusCode::UNAUTHORIZED, "sign in first".to_string()),
            Failure::Forbidden(message) => (StatusCode::FORBIDDEN, message),
            Failure::NotFound => (StatusCode::NOT_FOUND, "not found".to_string()),
            Failure::Broken(error) => {
                eprintln!("marketplace error: {error:#}");
                (StatusCode::INTERNAL_SERVER_ERROR, "something went wrong on the server".to_string())
            }
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}

/// A store refusal the person can act on, such as a title too long.
pub(crate) fn refused(error: anyhow::Error) -> Failure {
    Failure::Refused(error.to_string())
}

pub(crate) type Answer = Result<Response, Failure>;

/// What a buyer is told when their new order can't be read on Solana:
/// `not_yet` when no free service shows it yet (as when it isn't
/// finalized), else that Solana can't be reached. Never the services' own
/// words, which name them; those go to the log.
fn solana_unread(error: anyhow::Error, not_yet: &str) -> Failure {
    if crate::order_solana::not_seen_yet(&error) {
        return Failure::Refused(not_yet.into());
    }
    eprintln!("a new buy order: cannot read Solana: {}", orien_swap::solana::hidden(&format!("{error:#}")));
    Failure::Refused("Can't reach Solana right now. Try again in a moment.".into())
}

/// Runs a check by the screening model, off the async threads. Anything it
/// refuses, or cannot check, is not saved.
pub(crate) async fn screened(app: &App, what: &str, check: impl FnOnce(&Screener) -> anyhow::Result<Verdict> + Send + 'static) -> Result<(), Failure> {
    screened_with(app, what, |s| Ok((check(s)?, ()))).await
}

/// `screened`, for a check that finds out something more: given back when
/// it is allowed.
pub(crate) async fn screened_with<T: Send + 'static>(
    app: &App,
    what: &str,
    check: impl FnOnce(&Screener) -> anyhow::Result<(Verdict, T)> + Send + 'static,
) -> Result<T, Failure> {
    let screener = app.screener.clone();
    let verdict = tokio::task::spawn_blocking(move || check(&screener)).await.map_err(|e| Failure::Broken(e.into()))?;
    match &verdict {
        Ok(_) => app.alerts().fine("screening", "Content checks are working again: posts, photos, profiles and listings can be saved."),
        // Said only after ten minutes of failures in a row: OpenRouter's
        // rate limits come and go, and each check already tries again.
        Err(error) => app.alerts().trouble_after(
            "screening",
            format!("Content checks have been failing for 10 minutes, so new posts, photos, profiles and listings can't be saved.\nReason: {error:#}"),
            std::time::Duration::from_secs(10 * 60),
        ),
    }
    match verdict {
        Ok((Verdict::Allowed, more)) => Ok(more),
        Ok((Verdict::Refused(reasons), _)) => Err(Failure::Refused(format!(
            "this {what} cannot be posted, because it looks like it contains {}. If that is a mistake, change the wording and try again",
            reasons.join(", and ")
        ))),
        Err(error) => {
            eprintln!("screening failed, so nothing was saved: {error:#}");
            Err(Failure::Unavailable(format!(
                "new {what}s cannot be checked right now, so they cannot be saved. Try again in a few minutes"
            )))
        }
    }
}

/// Every 15 minutes, checks a harmless line, so a broken screening service
/// is noticed (and told in #network-alerts) before someone runs into it.
/// While checks are failing, every 5 minutes, so the alert and the all-clear
/// come in good time.
pub fn watch_screening(app: Arc<App>) {
    tokio::spawn(async move {
        loop {
            let _ = screened(&app, "self-check", |s| s.message("Good morning, miners. The network is running well today.")).await;
            let wait = if app.alerts().failing("screening") { 5 } else { 15 };
            tokio::time::sleep(std::time::Duration::from_secs(wait * 60)).await;
        }
    });
}

async fn screened_listing(app: &App, draft: Draft) -> Result<Draft, Failure> {
    let draft = draft.checked().map_err(refused)?;
    let d = draft.clone();
    screened(app, "listing", move |s| s.listing(&d.title, &d.description, &d.category, &d.unit)).await?;
    Ok(draft)
}

async fn screened_name(app: &App, name: &str) -> Result<(), Failure> {
    let name = name.trim().to_string();
    screened(app, "name", move |s| s.profile(&name, "")).await
}

pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/api/market/email/start", post(email_start))
        .route("/api/market/email/finish", post(email_finish))
        .route("/api/market/signout", post(signout))
        .route("/api/market/me", get(me).put(edit_profile))
        .route(
            "/api/market/me/picture",
            post(set_picture).layer(axum::extract::DefaultBodyLimit::max(images::MAX_UPLOAD)),
        )
        .route(
            "/api/market/me/banner",
            post(set_banner).delete(remove_banner).layer(axum::extract::DefaultBodyLimit::max(images::MAX_UPLOAD)),
        )
        .route("/api/market/me/validators/{address}", get(crate::validator_pages::mine).put(crate::validator_pages::edit))
        .route(
            "/api/market/me/validators/{address}/picture",
            post(crate::validator_pages::set_picture)
                .delete(crate::validator_pages::remove_picture)
                .layer(axum::extract::DefaultBodyLimit::max(images::MAX_UPLOAD)),
        )
        .route("/api/market/me/wallet", get(wallet).post(link_wallet))
        .route("/api/market/me/wallet/link/challenge", post(crate::chain_profile::start_link))
        .route("/api/market/me/wallet/link/confirm", post(crate::chain_profile::confirm_link))
        .route("/api/market/me/wallet/chains/challenge", post(crate::chain_profile::challenge))
        .route("/api/market/me/wallet/chains/confirm", post(crate::chain_profile::confirm))
        .route("/api/market/me/wallet/sol-devnet", axum::routing::delete(crate::sol_profile::unlink))
        .route("/api/market/me/wallet/sol-devnet/challenge", post(crate::sol_profile::challenge))
        .route("/api/market/me/wallet/sol-devnet/confirm", post(crate::sol_profile::confirm))
        .route("/api/market/me/wallet/verify", post(verify_wallet))
        .route("/api/market/me/referrals", get(crate::referrals::status).post(crate::referrals::claim))
        .route("/api/market/earn", get(crate::earn::status).post(crate::earn::claim))
        .route("/api/market/me/wheel", get(crate::wheel::status).post(crate::wheel::spin))
        .route("/api/market/me/rays", get(crate::rays::status))
        .route("/api/market/me/shop", get(crate::shop::shop))
        .route("/api/market/me/shop/buy", post(crate::shop::buy))
        .route("/api/market/me/shop/wear", post(crate::shop::wear))
        .route("/api/market/me/shop/gift/{id}", get(crate::shop::gift_for))
        // The shop takes Rays only: a new ORN order is refused, and the
        // second only finishes ORN orders made before.
        .route("/api/market/me/shop/orn", post(crate::shop::order))
        .route("/api/market/me/shop/orn/{id}", post(crate::shop::paid))
        .route("/api/market/me/spotlight", get(crate::spotlight::status).post(crate::spotlight::buy))
        .route("/api/market/me/wallet/remove", post(remove_verified_wallet))
        .route("/api/market/wallets/lookup", post(lookup_wallets).options(open_preflight))
        .route("/api/market/wallets/{address}", get(wallet_profile).options(open_preflight))
        .route("/api/market/me/wallets", get(my_wallets).put(report_wallets))
        .route("/api/market/me/delete", post(delete_me))
        .route("/api/market/profiles", get(search_profiles))
        .route("/api/market/profiles/{id}", get(profile))
        .route("/api/market/accounts/{id}/block", post(block_account))
        .route("/api/market/me/blocked", get(my_blocks))
        .route("/api/market/users/{name}", get(user))
        .route("/api/market/users/{name}/messages", post(message_person))
        .route("/api/market/listings/{id}/messages", post(message_seller))
        .route(
            "/api/market/listings/{id}/pictures",
            post(add_listing_picture).layer(axum::extract::DefaultBodyLimit::max(images::MAX_UPLOAD)),
        )
        .route("/api/market/listings/{id}/pictures/{name}", axum::routing::delete(remove_listing_picture).post(make_cover))
        .route("/api/market/swaps", get(open_swaps).post(post_swap))
        .route("/api/market/swaps/history", get(swap_history))
        .route("/api/market/swaps/history/orders", get(order_outcomes))
        .route("/api/market/swaps/goal", get(crate::trades_goal::status).post(crate::trades_goal::claim))
        .route("/api/market/swaps/mine", get(my_swaps))
        .route("/api/market/swaps/locks", get(own_locks))
        .route("/api/market/swaps/sale", get(swap_sale))
        .route("/api/market/swaps/{id}/locked", post(swap_locked))
        .route("/api/market/swaps/{id}/price", post(price_swap))
        .route("/api/market/swaps/{id}/take", post(take_swap))
        .route("/api/market/swaps/{id}/close", post(close_swap))
        .route("/api/market/swaps/{id}/release", post(release_take))
        .route("/api/market/swaps/{id}/add", post(add_to_swap))
        .route("/api/market/swaps/{id}/merge", post(merge_swaps))
        .route("/api/market/swaps/{id}/offer", post(swap_offer_code))
        .route("/api/market/swaps/{id}/run", post(run_swap))
        .route("/api/market/swaps/{id}/ready", post(ready_swap))
        .route("/api/market/swaps/{id}/reply", post(swap_reply_code))
        .route("/api/market/swaps/{id}/finish", post(finish_swap))
        .route("/api/market/orders", post(post_funded_order))
        .route("/api/market/orders/mine", get(my_funded_orders))
        .route("/api/market/orders/{id}/reserve", post(reserve_funded_order))
        .route("/api/market/orders/{id}/fill", post(fill_funded_order))
        .route("/api/market/orders/{id}/sync", post(sync_funded_order))
        .route("/api/market/books", post(post_book_order))
        .route("/api/market/books/mine", get(my_book_orders))
        .route("/api/market/books/{id}/reserve", post(reserve_book_part))
        .route("/api/market/books/{id}/cancelling", post(cancelling_book_order))
        .route("/api/market/books/parts/{id}/fill", post(fill_book_part))
        .route("/api/market/books/parts/{id}/abandon", post(abandon_book_part))
        .route("/api/market/reports", post(report))
        .route("/api/market/contact", post(contact))
        .route("/api/market/t", post(ping))
        .route("/api/market/v", get(wallet_check))
        .route("/api/market/push/register", post(crate::push::register))
        .route("/api/market/pair", post(crate::pair::open))
        .route("/api/market/pair/{code}", axum::routing::delete(crate::pair::close))
        .route("/api/market/pair/{code}/{slot}", get(crate::pair::read).put(crate::pair::write))
        .route("/api/market/push/unregister", post(crate::push::unregister))
        .route("/api/market/conversations", get(conversations))
        .route("/api/market/conversations/{id}", get(conversation))
        .route("/api/market/conversations/{id}/messages", post(reply))
        .route("/api/market/conversations/{id}/messages/{message}/react", post(react_to_message))
        .route("/api/market/conversations/{id}/messages/{message}", axum::routing::put(edit_message).delete(delete_message))
        .route("/api/market/conversations/{id}/typing", post(conversation_typing))
        .route("/api/market/conversations/{id}/block", post(block))
        .route("/api/market/conversations/{id}/delete", post(delete_conversation))
        .route("/api/market/conversations/{id}/request", post(request_payment))
        .route("/api/market/conversations/{id}/paid", post(mark_paid))
        .route("/api/market/images/{name}", get(picture))
        .route("/api/market/vault/{id}", get(read_vault).put(write_vault))
        .route(
            "/api/market/vault/{id}/pictures/{picture}",
            get(read_vault_picture)
                .put(write_vault_picture)
                .delete(delete_vault_picture)
                .layer(axum::extract::DefaultBodyLimit::max(3 * 1024 * 1024)),
        )
        .route("/api/market/listings", get(browse).post(post_listing))
        .route("/api/market/listings/{id}", get(listing).put(edit_listing))
        .route("/api/market/listings/{id}/open", post(open_listing))
        .merge(crate::oidc::routes())
        .merge(crate::nexus::routes())
        .merge(crate::orientube::routes())
        .merge(crate::wallet_signin::routes())
        .merge(crate::community::routes())
        .merge(crate::memes::routes())
        .merge(crate::collectables::routes())
        .merge(crate::social::routes())
        .merge(crate::notices::routes())
        .merge(crate::passport::routes())
        .merge(crate::room::routes())
        .merge(crate::announcements::routes())
        .merge(crate::groups::routes())
        .merge(crate::crews::routes())
        .merge(crate::envelopes::routes())
        .merge(crate::translate::routes())
        .merge(crate::pets::routes())
        .merge(crate::battle::routes())
        .merge(crate::app_reports::routes())
        .merge(crate::articles::routes())
        .merge(crate::rigs::routes())
        .merge(crate::themes::routes())
        .merge(crate::apps::routes())
        .merge(crate::app_submissions::routes())
        .merge(crate::developers::routes())
        .merge(crate::app_sync::routes())
        .merge(crate::app_scores::routes())
        .merge(crate::app_payments::routes())
        .merge(crate::app_rays::routes())
        .merge(crate::support::routes())
        .merge(crate::exchanges::routes())
        .merge(crate::solana_relay::routes())
        .route("/api/market/validators", get(crate::validators::list).options(open_preflight))
        .route("/api/market/validators/stopped", get(crate::validator_stops::list).options(open_preflight))
        .route("/api/explorer/overview", get(crate::explorer::overview))
        .route("/api/explorer/checkpoints", get(crate::explorer::checkpoints))
        .route("/api/explorer/checkpoints/{epoch}", get(crate::explorer::checkpoint))
        .route("/api/explorer/address/{address}", get(crate::explorer::address))
        .route("/api/explorer/top", get(crate::explorer::top))
        .route("/api/explorer/supply/{which}", get(crate::explorer::supply))
        .route("/api/explorer/stats", get(crate::explorer::stats))
        .with_state(app)
}

#[derive(Deserialize)]
struct PingBody {
    #[serde(default)]
    t: String,
    #[serde(default)]
    p: String,
    #[serde(default)]
    r: String,
    /// The campaign link the visit came through (`?from=`), if any.
    #[serde(default)]
    c: Option<String>,
}

/// A page's traffic ping. Always answers 204; anything odd is dropped.
async fn ping(State(app): State<Arc<App>>, headers: HeaderMap, body: axum::body::Bytes) -> StatusCode {
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("").trim().to_string();
    if let Ok(body) = serde_json::from_slice::<PingBody>(&body) {
        let address = [header("cf-connecting-ip"), header("x-forwarded-for").split(',').next().unwrap_or("").trim().to_string()]
            .into_iter()
            .find(|a| !a.is_empty())
            .unwrap_or_else(|| "unknown".into());
        let country = Some(header("cf-ipcountry")).filter(|c| !c.is_empty());
        app.traffic.record(crate::traffic::Ping {
            kind: body.t,
            path: body.p,
            referrer: body.r,
            address,
            browser: header("user-agent"),
            country,
            host: header("host"),
            campaign: body.c,
        });
    }
    StatusCode::NO_CONTENT
}

#[derive(Deserialize)]
struct WalletCheck {
    v: Option<String>,
    os: Option<String>,
}

/// A copy of a wallet's update check (nginx mirrors each request for
/// /wallet/latest.json here), counted by version and system.
async fn wallet_check(State(app): State<Arc<App>>, headers: HeaderMap, Query(check): Query<WalletCheck>) -> StatusCode {
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("").trim().to_string();
    if header("user-agent").starts_with("tauri-plugin-updater") {
        let address = [header("cf-connecting-ip"), header("x-forwarded-for").split(',').next().unwrap_or("").trim().to_string()]
            .into_iter()
            .find(|a| !a.is_empty())
            .unwrap_or_else(|| "unknown".into());
        app.traffic.record_wallet(&address, check.v.as_deref(), check.os.as_deref());
    }
    StatusCode::NO_CONTENT
}

/// Contact-form messages one address may send in an hour.
const CONTACTS_PER_ADDRESS: usize = 3;
/// Contact-form messages everyone together may send in an hour.
const CONTACTS_PER_HOUR: usize = 40;
/// The longest contact-form message, in characters.
const MAX_CONTACT: usize = 5000;

#[derive(Deserialize)]
struct Contact {
    name: String,
    email: String,
    message: String,
    /// The sender's business, if they gave one.
    #[serde(default)]
    business: String,
    /// A field people never see: only programs fill it in.
    #[serde(default)]
    website: String,
}

/// A message from the site's contact form, emailed to hello@orien.network.
async fn contact(State(app): State<Arc<App>>, Json(request): Json<Contact>) -> Answer {
    let name = request.name.trim().to_string();
    let message = request.message.trim().to_string();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(Failure::Refused("a name is 1 to 100 characters".into()));
    }
    let business = request.business.trim().to_string();
    if business.chars().count() > 150 {
        return Err(Failure::Refused("a business name is at most 150 characters".into()));
    }
    let email = store::email(&request.email).map_err(refused)?;
    if message.chars().count() < 10 {
        return Err(Failure::Refused("write a little more, at least 10 characters".into()));
    }
    if message.chars().count() > MAX_CONTACT {
        return Err(Failure::Refused(format!("a message is at most {MAX_CONTACT} characters")));
    }
    // A program filled in the hidden field: it is told it worked.
    if !request.website.trim().is_empty() {
        return Ok(Json(json!({ "sent": true })).into_response());
    }
    {
        let mut sent = app.contacts.lock().unwrap();
        let hour = std::time::Duration::from_secs(3600);
        sent.retain(|(at, _)| at.elapsed() < hour);
        if sent.iter().filter(|(_, from)| *from == email).count() >= CONTACTS_PER_ADDRESS || sent.len() >= CONTACTS_PER_HOUR {
            return Err(Failure::Refused("too many messages for now; try again in an hour".into()));
        }
        sent.push((Instant::now(), email.clone()));
    }
    let mailer = app.mailer.clone();
    let sent = tokio::task::spawn_blocking(move || mailer.send_contact(&name, &business, &email, &message))
        .await
        .map_err(|e| Failure::Broken(e.into()))?;
    if let Err(error) = sent {
        eprintln!("cannot send a contact message: {error:#}");
        return Err(Failure::Unavailable("the message could not be sent; try again in a few minutes".into()));
    }
    Ok(Json(json!({ "sent": true })).into_response())
}

#[derive(Deserialize)]
struct EmailStart {
    email: String,
}

/// Sends a sign-in code. Says the same whether or not the email has an
/// account, so nobody can use it to find out who is a member.
async fn email_start(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<EmailStart>) -> Answer {
    let email = store::email(&request.email).map_err(refused)?;
    // The review email's code is fixed and never sent.
    if app.is_review(&email) {
        return Ok(Json(json!({ "sent": email })).into_response());
    }
    let visitor = crate::quota::visitor(&headers);
    let Some(code) = app.store().issue_code(&email, &visitor).map_err(refused)? else {
        // One was sent a moment ago, and still works.
        return Ok(Json(json!({ "sent": email })).into_response());
    };
    let mailer = app.mailer.clone();
    let to = email.clone();
    let sent = tokio::task::spawn_blocking(move || mailer.send_code(&to, &code)).await.map_err(|e| Failure::Broken(e.into()))?;
    if let Err(error) = sent {
        eprintln!("cannot send a sign-in code: {error:#}");
        // The code was not sent, so asking again may send one at once.
        app.store().forget_code(&email, &visitor)?;
        return Err(Failure::Refused(
            "the code could not be sent to that address; check it, or try again in a few minutes".into(),
        ));
    }
    Ok(Json(json!({ "sent": email })).into_response())
}

#[derive(Deserialize)]
struct EmailFinish {
    email: String,
    code: String,
    /// The new account's name: asked only when the email has none.
    #[serde(default)]
    name: String,
}

/// Signs in with a code. For an email with no account yet, it answers
/// `needs_name` and keeps the code good, until the page sends a name too.
async fn email_finish(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<EmailFinish>) -> Answer {
    let visitor = crate::quota::visitor(&headers);
    let email = store::email(&request.email).map_err(refused)?;
    let existing = {
        let store = app.store();
        let existing = store.account_by_email(&email)?;
        if let Some(id) = existing
            && store.is_suspended(id)?
        {
            return Err(Failure::Refused("this account is suspended".into()));
        }
        if existing.is_none() {
            app.check_code(&store, &email, &visitor, &request.code, false)?;
            if request.name.trim().is_empty() {
                return Ok(Json(json!({ "needs_name": true })).into_response());
            }
            // Before the code is used up, so a taken name can be changed.
            store.new_name(&request.name, None).map_err(refused)?;
        }
        existing
    };
    if existing.is_none() {
        screened_name(&app, &request.name).await?;
    }
    let store = app.store();
    app.check_code(&store, &email, &visitor, &request.code, true)?;
    let account = match existing {
        Some(id) => store.account(id)?.ok_or(Failure::NotFound)?,
        None => store.create_account_with_email(&request.name, &email).map_err(refused)?,
    };
    let token = store.start_session(account.id)?;
    let mut response = Json(json!({ "account": account })).into_response();
    response.headers_mut().insert(header::SET_COOKIE, app.session_cookie(&token, COOKIE_SECONDS));
    Ok(response)
}

async fn signout(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    if let Some(token) = cookie(&headers) {
        app.store().end_session(&token)?;
    }
    let mut response = Json(json!({})).into_response();
    response.headers_mut().insert(header::SET_COOKIE, app.session_cookie("", 0));
    Ok(response)
}

/// The signed-in account and all its listings.
async fn me(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let id = app.signed_in(&headers)?;
    if let Err(error) = app.passport_visit(id, store::now()) {
        eprintln!("passport: could not record visit: {error:#}");
    }
    let store = app.reading()?;
    let account = store.account(id)?.ok_or(Failure::SignIn)?;
    let listings = store.listings_of(id)?;
    let unread = store.unread(id)?;
    let notices = store.unseen_notices(id)?;
    let room_read = store.room_read_past_spins(id)?;
    // Groups apart: apps from before group chats couldn't clear them.
    let group_unread = store.groups_unread(id)?;
    Ok(Json(json!({ "account": account, "listings": listings, "unread": unread, "notices": notices, "room_read": room_read, "group_unread": group_unread }))
        .into_response())
}

#[derive(Deserialize)]
struct Write {
    #[serde(default)]
    body: String,
    /// A GIF picked in KLIPY's search, sent on its own in place of words.
    #[serde(default)]
    gif: Option<crate::community::Gif>,
    /// The message of this conversation it answers, quoted above it.
    #[serde(default)]
    reply_to: Option<i64>,
    /// Photos uploaded first through /api/market/community/pictures (and
    /// screened there), sent on their own in place of words.
    #[serde(default)]
    pictures: Vec<String>,
    /// A sticker of the sender's own Orien, by mood (stickers.rs), sent on
    /// its own in place of words, photos or a GIF.
    #[serde(default)]
    sticker: Option<String>,
    /// The app's own id for this message: sending it again with the same
    /// id never posts it twice.
    #[serde(default)]
    client_id: Option<String>,
    /// A send effect from the Rays shop that the sender owns ("send-confetti"),
    /// played for both sides as the message lands.
    #[serde(default)]
    effect: Option<String>,
}

impl Write {
    /// Checks the message can be sent, before a conversation is started for
    /// it: a sticker also that `sender` may send it.
    fn check(&self, app: &App, sender: i64) -> Result<(), Failure> {
        if let Some(mood) = &self.sticker {
            crate::stickers::alone(&self.body, &self.pictures, self.gif.is_some()).map_err(refused)?;
            return app.store().sticker_check(sender, mood).map(|_| ()).map_err(refused);
        }
        app.store().send_effect(sender, self.effect.as_deref()).map_err(refused)?;
        if !self.pictures.is_empty() {
            if self.pictures.len() > crate::messages::MAX_PICTURES {
                return Err(Failure::Refused(format!("a message has at most {} photos", crate::messages::MAX_PICTURES)));
            }
            return Ok(());
        }
        match &self.gif {
            Some(gif) => gif.checked().map_err(refused),
            None => Store::message_text(&self.body).map(|_| ()).map_err(refused),
        }
    }
}

/// Sends a message once it may be sent and the model has read it, and
/// emails the other side if they should be told.
async fn deliver(app: &Arc<App>, conversation: i64, sender: i64, request: &Write) -> Answer {
    let mark = Mark::new(sender, &format!("c{conversation}"), &request.client_id);
    let again = |mark: &Mark| sent_again(app, conversation, sender, mark);
    app.sends.once(mark.clone(), again, deliver_once(app, conversation, sender, request, mark.as_ref())).await
}

/// The answer for a message of this conversation saved before with this id.
fn sent_again(app: &App, conversation: i64, sender: i64, mark: &Mark) -> Result<Option<Response>, Failure> {
    let store = app.store();
    let Some(id) = store.sent_before(mark)? else { return Ok(None) };
    // As the chat shows it now; one removed since keeps its id.
    let message = store.peek(conversation, sender).ok().and_then(|(_, all)| all.into_iter().find(|m| m.id == id));
    let message = message.map_or_else(|| json!({ "id": id }), |m| json!(m));
    Ok(Some(Json(json!({ "conversation": conversation, "message": message })).into_response()))
}

async fn deliver_once(app: &Arc<App>, conversation: i64, sender: i64, request: &Write, mark: Option<&Mark>) -> Answer {
    // A sticker's words are always the same: nothing to screen or preview.
    if let Some(mood) = &request.sticker {
        crate::stickers::alone(&request.body, &request.pictures, request.gif.is_some()).map_err(refused)?;
        let (message, notice) = app.store().send_marked(mark, |s| s.send_sticker(conversation, sender, mood, request.reply_to), |sent| sent.0.id).map_err(refused)?;
        app.typing.mark(crate::typing::Place::Conversation(conversation), sender, false);
        return Ok(sent(app, conversation, message, notice));
    }
    // Photos were screened as they were uploaded.
    if !request.pictures.is_empty() {
        let (message, notice) = app
            .store()
            .send_marked(mark, |s| s.send_photos(conversation, sender, &request.pictures, request.reply_to, request.effect.as_deref()), |sent| sent.0.id)
            .map_err(refused)?;
        app.typing.mark(crate::typing::Place::Conversation(conversation), sender, false);
        return Ok(sent(app, conversation, message, notice));
    }
    // A GIF comes from KLIPY's own filtered search: nothing to read.
    if let Some(gif) = &request.gif {
        let (message, notice) =
            app.store().send_marked(mark, |s| s.send_gif(conversation, sender, gif, request.reply_to, request.effect.as_deref()), |sent| sent.0.id).map_err(refused)?;
        return Ok(sent(app, conversation, message, notice));
    }
    let body = request.body.as_str();
    let body = Store::message_text(body).map_err(refused)?;
    {
        let store = app.store();
        store.may_send(conversation, sender).map_err(refused)?;
        store.check_reply(conversation, sender, request.reply_to).map_err(refused)?;
        store.send_effect(sender, request.effect.as_deref()).map_err(refused)?;
    }
    let checked = body.clone();
    screened(app, "message", move |s| s.message(&checked)).await?;
    let (message, notice) =
        app.store().send_marked(mark, |s| s.send_text(conversation, sender, &body, request.reply_to, request.effect.as_deref()), |sent| sent.0.id).map_err(refused)?;
    app.typing.mark(crate::typing::Place::Conversation(conversation), sender, false);
    // The first link's preview, as for a post.
    if let Some(link) = crate::links::first_link(&body)
        && app.store().link_message(message.id, &link).unwrap_or(false)
    {
        let app = app.clone();
        tokio::task::spawn_blocking(move || crate::community::preview(&app, &link));
    }
    Ok(sent(app, conversation, message, notice))
}

/// Answers with a sent message, and emails the other side if they should be told.
fn sent(app: &App, conversation: i64, message: crate::messages::Message, notice: Option<crate::messages::Notice>) -> Response {
    // The other side's phones hear about every message.
    if let Ok(Some((to, from))) = app.store().other_side(conversation, message.sender) {
        app.tell(crate::push::Event {
            account: to,
            address: None,
            body: crate::push::message_text(&from, &message.kind, &message.body, message.amount),
            kind: "message",
            open: json!({ "conversation": conversation }),
        });
    }
    if let Some(notice) = notice {
        let (mailer, origin) = (app.mailer.clone(), app.origin.clone());
        // An email that fails does not unsend the message.
        tokio::task::spawn_blocking(move || {
            if let Err(error) = mailer.send_notice(&notice, &origin) {
                eprintln!("cannot email a message notice: {error:#}");
            }
        });
    }
    Json(json!({ "conversation": conversation, "message": message })).into_response()
}

#[derive(Deserialize)]
struct Ask {
    amount: u64,
}

async fn request_payment(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(request): Json<Ask>) -> Answer {
    let seller = app.signed_in(&headers)?;
    let (message, notice) = app.store().request_payment(id, seller, request.amount).map_err(refused)?;
    Ok(sent(&app, id, message, notice))
}

#[derive(Deserialize)]
struct Paid {
    request: i64,
    /// The app's own id for this note, as for a message.
    #[serde(default)]
    client_id: Option<String>,
}

async fn mark_paid(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(request): Json<Paid>) -> Answer {
    let buyer = app.signed_in(&headers)?;
    let mark = Mark::new(buyer, &format!("c{id}"), &request.client_id);
    let note = async {
        let (message, notice) = app.store().send_marked(mark.as_ref(), |s| s.mark_paid(id, buyer, request.request), |sent| sent.0.id).map_err(refused)?;
        Ok(sent(&app, id, message, notice))
    };
    app.sends.once(mark.clone(), |mark| sent_again(&app, id, buyer, mark), note).await
}

/// The first message to a listing's seller, or the next one.
async fn message_seller(State(app): State<Arc<App>>, headers: HeaderMap, Path(listing): Path<i64>, Json(request): Json<Write>) -> Answer {
    let buyer = app.signed_in(&headers)?;
    request.check(&app, buyer)?;
    let conversation = {
        let store = app.store();
        // A block stops a conversation before it is made.
        if let Some(seller) = store.listing(listing)?.map(|l| l.seller)
            && let Some(why) = store.block_between(buyer, seller)?
        {
            return Err(Failure::Refused(why.into()));
        }
        store.conversation_about(buyer, listing).map_err(refused)?
    };
    deliver(&app, conversation, buyer, &request).await
}

/// The first message to anyone, by name, or the next one in the direct
/// conversation the two already have. Answers as `message_seller` does.
async fn message_person(State(app): State<Arc<App>>, headers: HeaderMap, Path(name): Path<String>, Json(request): Json<Write>) -> Answer {
    let sender = app.signed_in(&headers)?;
    request.check(&app, sender)?;
    let conversation = app.store().direct_conversation(sender, &name).map_err(refused)?;
    deliver(&app, conversation, sender, &request).await
}

async fn reply(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(request): Json<Write>) -> Answer {
    let sender = app.signed_in(&headers)?;
    deliver(&app, id, sender, &request).await
}

#[derive(Deserialize)]
struct Reaction {
    emoji: String,
    /// A super reaction, paid with Rays (supers.rs).
    #[serde(default, rename = "super")]
    super_: bool,
}

/// Adds an emoji to a message in one's conversation, or takes it back, as
/// in the group chat; or super reacts with it. The other side's phone hears
/// about a new one, and about one made super.
async fn react_to_message(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path((id, message)): Path<(i64, i64)>,
    Json(given): Json<Reaction>,
) -> Answer {
    let account = app.signed_in(&headers)?;
    let (reacted, sender) = app.store().message_reaction(id, account, message, &given.emoji, given.super_).map_err(refused)?;
    if reacted.on() && sender != account {
        let name = app.store().account(account)?.map(|a| a.name).unwrap_or_default();
        let did = if given.super_ { "super reacted" } else { "reacted" };
        app.tell(crate::push::Event {
            account: sender,
            address: None,
            body: format!("{name} {did} {} to your message", given.emoji),
            kind: "message",
            open: json!({ "conversation": id }),
        });
    }
    if given.super_ {
        return Ok(Json(app.store().super_answer(account)?).into_response());
    }
    Ok(Json(json!({ "on": reacted.on() })).into_response())
}

async fn conversations(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let id = app.signed_in(&headers)?;
    let conversations = app.reading()?.conversations(id)?;
    Ok(Json(json!({ "conversations": conversations })).into_response())
}

#[derive(Deserialize, Default)]
struct Peek {
    /// Set by an app loading a conversation ahead: it stays unread.
    peek: Option<u8>,
}

async fn conversation(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Query(ask): Query<Peek>) -> Answer {
    let account = app.signed_in(&headers)?;
    let store = app.store();
    let opened = if ask.peek == Some(1) { store.peek(id, account) } else { store.read(id, account) };
    let (conversation, messages) = opened.map_err(|_| Failure::NotFound)?;
    // Each with its link's preview, once there is one.
    let mut listed = Vec::with_capacity(messages.len());
    for message in messages {
        let link = store.message_link(message.id)?;
        let mut message = serde_json::to_value(message).map_err(|e| Failure::Broken(e.into()))?;
        if let Some(link) = link {
            message["link"] = link;
        }
        listed.push(message);
    }
    // Whether the other side is writing right now.
    let typing = !conversation.blocked && !app.typing.who(crate::typing::Place::Conversation(id), Some(account)).is_empty();
    // What each side wears, for chat bubble skins and frames.
    let looks = json!({ account.to_string(): store.look(account)?, conversation.with.to_string(): store.look(conversation.with)? });
    Ok(Json(json!({ "conversation": conversation, "messages": listed, "me": account, "typing": typing, "looks": looks })).into_response())
}

#[derive(Deserialize)]
struct NewWords {
    body: String,
}

/// Changes the words of one's own message; the new words are screened as
/// any message is.
async fn edit_message(State(app): State<Arc<App>>, headers: HeaderMap, Path((id, message)): Path<(i64, i64)>, Json(given): Json<NewWords>) -> Answer {
    let sender = app.signed_in(&headers)?;
    let body = app.store().check_edit(id, sender, message, &given.body).map_err(refused)?;
    let checked = body.clone();
    screened(&app, "message", move |s| s.message(&checked)).await?;
    let edited = app.store().edit_message(id, sender, message, &body).map_err(refused)?;
    if let Some(link) = crate::links::first_link(&body)
        && app.store().link_message(message, &link).unwrap_or(false)
    {
        let app = app.clone();
        tokio::task::spawn_blocking(move || crate::community::preview(&app, &link));
    }
    Ok(Json(json!({ "message": edited })).into_response())
}

/// Deletes one's own message for both sides, and its photo files.
async fn delete_message(State(app): State<Arc<App>>, headers: HeaderMap, Path((id, message)): Path<(i64, i64)>) -> Answer {
    let sender = app.signed_in(&headers)?;
    let files = {
        let store = app.store();
        let files = store.message_picture_names(message)?;
        store.delete_message(id, sender, message).map_err(refused)?;
        files
    };
    for file in files {
        app.images.remove(&file);
    }
    Ok(Json(json!({ "deleted": true })).into_response())
}

#[derive(Deserialize)]
struct TypingNow {
    /// False when they stopped (cleared the box); sending stops it too.
    #[serde(default = "yes")]
    on: bool,
}

fn yes() -> bool {
    true
}

/// The signed-in side is writing in this conversation (or stopped).
async fn conversation_typing(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(given): Json<TypingNow>) -> Answer {
    let account = app.signed_in(&headers)?;
    app.store().sides(id, account).map_err(|_| Failure::NotFound)?;
    app.typing.mark(crate::typing::Place::Conversation(id), account, given.on);
    Ok(Json(json!({})).into_response())
}

/// Deletes a conversation for the signed-in side only.
async fn delete_conversation(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    let account = app.signed_in(&headers)?;
    app.store().delete_conversation(id, account).map_err(|_| Failure::NotFound)?;
    Ok(Json(json!({})).into_response())
}

#[derive(Deserialize)]
struct Block {
    block: bool,
}

async fn block(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(request): Json<Block>) -> Answer {
    let account = app.signed_in(&headers)?;
    app.store().block(id, account, request.block).map_err(refused)?;
    Ok(Json(json!({})).into_response())
}

#[derive(Deserialize)]
struct DeleteMe {
    /// The account's name, typed again, so nobody deletes by accident.
    confirm: String,
}

/// Deletes the signed-in account and everything it made.
async fn delete_me(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<DeleteMe>) -> Answer {
    let id = app.signed_in(&headers)?;
    let files = {
        let store = app.store();
        let account = store.account(id)?.ok_or(Failure::SignIn)?;
        if request.confirm.trim() != account.name {
            return Err(Failure::Refused("type your name exactly as it shows, to confirm".into()));
        }
        store.delete_account(id).map_err(refused)?
    };
    for file in files {
        app.images.remove(&file);
    }
    let mut response = Json(json!({})).into_response();
    response.headers_mut().insert(header::SET_COOKIE, app.session_cookie("", 0));
    Ok(response)
}

#[derive(Deserialize)]
struct ReportRequest {
    kind: String,
    id: i64,
    #[serde(default)]
    reason: String,
}

/// Someone flags something for the founder to look at.
async fn report(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<ReportRequest>) -> Answer {
    let reporter = app.signed_in(&headers)?;
    // OrienTube's own route checks that the reporter can see them.
    if request.kind.starts_with("video") {
        return Err(Failure::NotFound);
    }
    app.store().report(reporter, &request.kind, request.id, &request.reason).map_err(refused)?;
    let reason: String = request.reason.trim().chars().take(300).collect();
    let why = if reason.is_empty() { String::new() } else { format!(": “{reason}”") };
    let what = if request.kind == "room" { "group chat message" } else { request.kind.as_str() };
    app.alerts().event(format!("🚩 Someone reported a {what} (#{}){why}. It's on the dashboard under Reports.", request.id));
    Ok(Json(json!({})).into_response())
}

#[derive(Deserialize)]
struct NewSwap {
    orn: u64,
    /// "sell" (default) or "buy".
    #[serde(default)]
    side: Option<String>,
    /// "sol" or "btc" (the default, for wallets from before SOL swaps).
    #[serde(default)]
    coin: Option<String>,
    /// The price of a Bitcoin offer.
    #[serde(default)]
    sats: u64,
    /// The price of a SOL offer.
    #[serde(default)]
    lamports: u64,
    /// For sell offers: the SOL or Bitcoin address to be paid at, and the
    /// wallet the ORN come from, so any of the seller's wallets can run the swap.
    #[serde(default)]
    payout: Option<String>,
    #[serde(default)]
    wallet: Option<String>,
    /// The swap rules the poster's wallet follows: 5 from the wallet that
    /// sells part of an order when someone buys part.
    #[serde(default)]
    swap_version: u32,
    /// From 6 on: the ORN are locked in a sale on the Orien network, whose
    /// secrets these are (hex), with the root they make.
    #[serde(default)]
    root: Option<String>,
    #[serde(default)]
    secrets: Vec<String>,
}

#[derive(Deserialize)]
struct OfferCode {
    code: String,
    #[serde(default)]
    device: Option<String>,
}

#[derive(Deserialize)]
struct Run {
    device: String,
}

#[derive(Deserialize)]
struct Code {
    code: String,
}

#[derive(Deserialize)]
struct Finish2 {
    done: bool,
}

#[derive(Deserialize, Default)]
struct Board {
    /// Which coins' offers, comma-separated: "sol,btc". Bitcoin only when
    /// left out, so wallets from before SOL swaps never see SOL offers.
    #[serde(default)]
    coins: Option<String>,
    /// Which sides' offers, comma-separated: "sell,buy". Sell only when left
    /// out, so wallets from before buy offers never mistake a buy offer for a
    /// sell offer.
    #[serde(default)]
    sides: Option<String>,
}

/// What each of these wallets can spend. A wallet asked about in the last
/// minute answers from memory; an older answer is used while a fresh one is
/// fetched in the background. Wallets never asked are asked all at once
/// (a lookup takes seconds); with `wait` false they are asked in the
/// background instead and left out this time, so the swap board never
/// waits. One the network doesn't answer for is left out, so it counts as
/// able, as before this check.
async fn spendable_of(app: &Arc<App>, wallets: Vec<String>, wait: bool) -> HashMap<String, u64> {
    let app = app.clone();
    tokio::task::spawn_blocking(move || {
        let ask = |app: &App, wallet: &str| -> Option<u64> {
            let n = app.payments.spendable(&wallet.parse::<orien_ledger::AccountId>().ok()?).ok()?;
            app.spendable.lock().unwrap().insert(wallet.to_string(), (std::time::Instant::now(), n));
            Some(n)
        };
        let mut found = HashMap::new();
        let mut missing = Vec::new();
        let mut stale = Vec::new();
        {
            let cache = app.spendable.lock().unwrap();
            for wallet in wallets {
                match cache.get(&wallet) {
                    Some((at, n)) => {
                        found.insert(wallet.clone(), *n);
                        if at.elapsed() >= std::time::Duration::from_secs(60) {
                            stale.push(wallet);
                        }
                    }
                    None => missing.push(wallet),
                }
            }
        }
        if !wait {
            stale.append(&mut missing);
        }
        if !stale.is_empty() {
            // Marked fresh now, so a burst of requests refreshes each once.
            let mut asking = app.asking.lock().unwrap();
            stale.retain(|wallet| asking.insert(wallet.clone()));
            drop(asking);
            let app = app.clone();
            std::thread::spawn(move || {
                std::thread::scope(|scope| {
                    for wallet in &stale {
                        let app = &app;
                        scope.spawn(move || {
                            ask(app, wallet);
                            app.asking.lock().unwrap().remove(wallet);
                        });
                    }
                });
            });
        }
        let fetched: Vec<(String, Option<u64>)> = std::thread::scope(|scope| {
            let handles: Vec<_> = missing
                .into_iter()
                .map(|wallet| {
                    let app = &app;
                    scope.spawn(move || {
                        let n = ask(app, &wallet);
                        (wallet, n)
                    })
                })
                .collect();
            handles.into_iter().filter_map(|h| h.join().ok()).collect()
        });
        for (wallet, n) in fetched {
            if let Some(n) = n {
                found.insert(wallet, n);
            }
        }
        found
    })
    .await
    .unwrap_or_default()
}

/// Whether a wallet is known to hold less than `orn`.
fn short_of(spendable: &HashMap<String, u64>, wallet: &Option<String>, orn: u64) -> bool {
    wallet.as_ref().and_then(|w| spendable.get(w)).is_some_and(|n| *n < orn)
}

/// Why a sale of `orn` into a buy order can't start: `wallet` doesn't hold
/// them and the network's fee for locking them. Asked before the buyer's SOL
/// is reserved, which stays held for hours when the ORN never come. Read
/// afresh: what the wallet held a minute ago says nothing after a sale just
/// before. None as well when no validator can say.
async fn cant_cover(app: &Arc<App>, wallet: &str, orn: u64) -> Option<String> {
    let id: orien_ledger::AccountId = wallet.parse().ok()?;
    let payments = app.payments.clone();
    let (held, fees) = tokio::task::spawn_blocking(move || Some((payments.spendable(&id).ok()?, payments.fees()))).await.ok()??;
    let most = orien_swap::sol::most_lockable(&fees, held);
    if orn <= most {
        return None;
    }
    let free = crate::store::orn(held);
    // The wallet's own words (`sales::too_much`): every wallet already has them in its languages.
    Some(match most {
        0 => format!("This wallet has {free} ORN free, too little for a sell order and the network's fees."),
        most => format!("This wallet has {free} ORN free. The most it can list is {} ORN: the rest covers the network's fees.", crate::store::orn(most)),
    })
}

/// While this file exists the exchange takes nothing new: no offers, buy
/// orders or parts. What is already under way still finishes, and open
/// orders can still be cancelled. Accounts listed in it, one account number
/// or name per line (`#` starts a comment), are let through for testing.
const EXCHANGE_CLOSED: &str = "/var/lib/orien-market/exchange-closed";

const CLOSED_MESSAGE: &str = "The exchange is closed. Open orders can still be cancelled, and anything already under way finishes.";

/// Whether `list` (the closed file's text) names this account, by number or by name.
fn on_the_list(list: &str, id: i64, name: &str) -> bool {
    list.lines().map(|line| line.split('#').next().unwrap_or("").trim()).filter(|line| !line.is_empty()).any(|line| {
        line.parse::<i64>().is_ok_and(|n| n == id) || line.eq_ignore_ascii_case(name)
    })
}

/// The closed switch at `path` for whoever `who` finds: open when the file is
/// absent, otherwise only for an account the file lists.
fn exchange_gate(path: &std::path::Path, who: impl FnOnce() -> Option<(i64, String)>) -> Result<(), Failure> {
    let list = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        // A file that cannot be read keeps the exchange closed.
        Err(_) => String::new(),
    };
    match who() {
        Some((id, name)) if on_the_list(&list, id, &name) => Ok(()),
        _ => Err(Failure::Refused(CLOSED_MESSAGE.into())),
    }
}

fn exchange_open(app: &App, headers: &HeaderMap) -> Result<(), Failure> {
    exchange_gate(std::path::Path::new(EXCHANGE_CLOSED), || {
        let id = app.signed_in(headers).ok()?;
        let name = app.store().account(id).ok().flatten()?.name;
        Some((id, name))
    })
}

async fn open_swaps(State(app): State<Arc<App>>, Query(board): Query<Board>) -> Answer {
    let wanted = board.coins.unwrap_or_else(|| "btc".into());
    let coins: Vec<&str> = wanted.split(',').map(str::trim).filter(|c| matches!(*c, "sol" | "btc")).collect();
    let wanted_sides = board.sides.unwrap_or_else(|| "sell".into());
    let sides: Vec<&str> = wanted_sides.split(',').map(str::trim).filter(|s| matches!(*s, "sell" | "buy")).collect();
    // Sell offers come from swap_offers; buy offers come ONLY from on-chain
    // funded Solana orders (never unfunded buy offers).
    let want_sells = sides.contains(&"sell");
    let want_buys = sides.contains(&"buy") && coins.contains(&"sol");
    if want_sells {
        app.lapse_swaps()?;
    }
    let (sell_offers, wallets, funded_buys) = {
        let store = app.reading()?;
        let sell_offers = if want_sells { store.open_swaps_as_is(&coins, &["sell"])? } else { Vec::new() };
        let wallets: Vec<Option<String>> = sell_offers.iter().map(|o| if o.locked { Ok(None) } else { store.offer_wallet(o.id) }).collect::<anyhow::Result<_>>()?;
        let funded_buys = if want_buys { store.open_funded_orders()? } else { Vec::new() };
        (sell_offers, wallets, funded_buys)
    };
    // Sell offers whose seller's wallet no longer holds the ORN would only hold
    // a buyer up: they leave the board until it does again.
    let mut asked: Vec<String> = wallets.iter().flatten().cloned().collect();
    asked.sort();
    asked.dedup();
    let spendable = spendable_of(&app, asked, false).await;
    let mut offers: Vec<serde_json::Value> = sell_offers
        .into_iter()
        .zip(wallets)
        // Locked ORN are there whatever the wallet holds besides.
        .filter(|(offer, wallet)| offer.locked || !short_of(&spendable, wallet, offer.orn))
        .map(|(offer, _)| serde_json::to_value(offer).expect("serialize offer"))
        .collect();
    for o in funded_buys {
        // Funded buy orders never require the buyer's app to be online.
        offers.push(json!({
            "id": o.id,
            "seller": o.buyer,
            "seller_name": o.buyer_name,
            "seller_picture": o.buyer_picture,
            "seller_done": o.buyer_done,
            "orn": o.orn,
            "coin": "sol",
            "sats": 0,
            "lamports": o.lamports,
            "state": o.state,
            "created": o.created,
            "seller_online": true,
            "side": "buy",
            "funded": true,
            "order_pubkey": o.order_pubkey,
            "hash": o.hash,
            "buyer_orien": o.buyer_orien,
            "expiry": o.expiry,
            "min_bond": o.min_bond,
            "max_fill_window": o.max_fill_window,
        }));
    }
    let prices = app.prices.clone();
    let (bitcoin, solana, rates) = tokio::task::spawn_blocking(move || {
        let (bitcoin, solana) = (prices.bitcoin(), prices.solana());
        (bitcoin, solana, prices.solana_rates())
    })
        .await
        .map_err(|e| Failure::Broken(e.into()))?;
    let usd = |price: Option<crate::prices::Price>| price.map(|p| json!({ "usd": p.usd, "at": p.at }));
    // SOL also in other currencies, for prices in people's own money.
    let mut solana = usd(solana);
    if let Some(sol) = solana.as_mut() {
        for (code, rate) in rates {
            sol[code] = json!(rate);
        }
    }
    if want_buys && let Some(chain) = app.book_chain.as_ref() {
        let books = app.reading()?.open_book_orders()?;
        let filler = chain.filler().map(|f| orien_swap::solana::text(&f));
        // Only orders that can still hold a part long enough to sell into.
        let window = crate::books::fill_window(app.payments.epoch_seconds());
        let at = store::now() as i64;
        for o in books.into_iter().filter(|o| crate::books::fillable(o.max_fill_window, o.expiry, at, window)) {
            offers.push(json!({
                "id": o.id,
                "seller": o.buyer,
                "seller_name": o.buyer_name,
                "seller_picture": o.buyer_picture,
                "seller_done": o.buyer_done,
                // What's still to fill: any part of it may be sold.
                "orn": o.orn_left,
                "lamports": o.lamports_left,
                "orn_total": o.orn_total,
                "lamports_total": o.lamports_total,
                "coin": "sol",
                "sats": 0,
                "state": o.state,
                "created": o.created,
                "seller_online": true,
                "side": "buy",
                "funded": true,
                "book": true,
                "parts": true,
                "order_pubkey": o.order_pubkey,
                "buyer_orien": o.buyer_orien,
                "expiry": o.expiry,
                "filler": filler,
            }));
        }
    }
    let order_program = app.order_chain.as_ref().map(|c| c.program_id());
    let book_program = app.book_chain.as_ref().map(|c| orien_swap::solana::text(&c.program()));
    let book_filler = app.book_chain.as_ref().and_then(|c| c.filler()).map(|f| orien_swap::solana::text(&f));
    Ok(Json(json!({
        "offers": offers,
        "bitcoin": usd(bitcoin),
        "solana": solana,
        "order_program": order_program,
        "book_program": book_program,
        "book_filler": book_filler,
        "max_order_lamports": app.max_order_lamports,
        // Whether a sell order must lock its ORN.
        "locked_sells": crate::locked::required(&app),
    }))
    .into_response())
}

async fn post_swap(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<NewSwap>) -> Answer {
    exchange_open(&app, &headers)?;
    let account = app.signed_in(&headers)?;
    let side = request.side.as_deref().unwrap_or("sell");
    let coin = request.coin.as_deref().unwrap_or("btc");
    let price = if coin == "sol" { request.lamports } else { request.sats };
    if side == "buy" {
        return Err(Failure::Refused("Buy orders must be funded on Solana through /api/market/orders.".into()));
    }
    if side != "sell" {
        return Err(Failure::Refused("side must be sell or buy".into()));
    }
    // Anyone can buy part of a sell order: only a wallet that sells parts
    // may post one.
    if request.swap_version < crate::swaps::PART_SWAP_VERSION {
        return Err(Failure::Refused("Update Orien Wallet to post a sell order.".into()));
    }
    // New sell offers come from one of the seller's verified wallets, so buyers
    // know who they deal with. Offers already up stay as they are.
    let verified = match request.wallet.as_deref() {
        Some(wallet) => {
            let wallet = store::orien_address(wallet).unwrap_or_default();
            app.store().is_verified_wallet(account, &wallet)?
        }
        None => false,
    };
    if !verified {
        return Err(Failure::Refused("Verify this wallet on your Orien Network profile before offering a swap from it.".into()));
    }
    if request.swap_version >= crate::locked::LOCKED_SWAP_VERSION && let Some(root) = request.root {
        if coin != "sol" {
            return Err(Failure::Refused("Only sell orders for SOL lock their ORN.".into()));
        }
        let (payout, wallet) = (request.payout.unwrap_or_default(), store::orien_address(&request.wallet.unwrap_or_default()).map_err(refused)?);
        let (orn, secrets) = (request.orn, request.secrets);
        let (offer, agent) = with_locked(&app, move |app| crate::locked::post(app, account, orn, price, &payout, &wallet, &root, &secrets)).await?;
        return Ok((StatusCode::CREATED, Json(json!({ "offer": offer, "agent": agent }))).into_response());
    }
    if with_locked(&app, |app| Ok(crate::locked::must_lock(app))).await? {
        return Err(Failure::Refused(crate::locked::UPDATE.into()));
    }
    let offer = app.store()
        .post_offer(account, coin, request.orn, price, request.payout.as_deref(), request.wallet.as_deref())
        .map_err(refused)?;
    Ok((StatusCode::CREATED, Json(json!({ "offer": offer }))).into_response())
}

/// Asks something of the locked sales, off the async threads.
async fn with_locked<T: Send + 'static>(
    app: &Arc<App>,
    ask: impl FnOnce(&Arc<App>) -> Result<T, crate::locked::No> + Send + 'static,
) -> Result<T, Failure> {
    let app = app.clone();
    tokio::task::spawn_blocking(move || ask(&app)).await.map_err(|e| Failure::Broken(e.into()))?.map_err(|no| match no {
        crate::locked::No::Refused(why) => Failure::Refused(why),
        crate::locked::No::Later(why) => Failure::Unavailable(why),
    })
}

#[derive(Deserialize)]
struct Locked {
    /// The number of the order that locked the ORN. The sale is found by its
    /// agent, so it only has to be there.
    #[allow(dead_code)]
    seq: u64,
}

/// The seller's wallet locked the ORN of an order: it goes on the board.
async fn swap_locked(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(_): Json<Locked>) -> Answer {
    let account = app.signed_in(&headers)?;
    let offer = with_locked(&app, move |app| crate::locked::locked(app, account, id)).await?;
    Ok(Json(json!({ "offer": offer })).into_response())
}

#[derive(Deserialize)]
struct Price {
    lamports: u64,
    /// The ORN left that the price is for, so that it can't land on another
    /// amount when someone buys part of the order meanwhile.
    #[serde(default)]
    orn: Option<u64>,
}

/// Another price for what is left of an order whose ORN are locked. It gets a
/// new number, which the answer has, and the old one can't be bought any more.
async fn price_swap(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(request): Json<Price>) -> Answer {
    exchange_open(&app, &headers)?;
    let account = app.signed_in(&headers)?;
    let offer = crate::locked::price(&app, account, id, request.lamports, request.orn).map_err(refused)?;
    Ok(Json(json!({ "offer": offer })).into_response())
}

#[derive(Deserialize)]
struct SaleOf {
    agent: String,
}

/// The offer that sells from the sale with this agent, or null when this
/// server has none that isn't over. The network shows everyone the agent.
async fn swap_sale(State(app): State<Arc<App>>, Query(sale): Query<SaleOf>) -> Answer {
    let agent = store::orien_address(&sale.agent).map_err(refused)?;
    let offer = app.store().sale_by_agent(&agent)?;
    Ok(Json(json!({ "offer": offer })).into_response())
}

#[derive(Deserialize)]
struct AddToSwap {
    orn: u64,
    lamports: u64,
}

/// More ORN on one of the seller's open SOL sell orders, at its price.
async fn add_to_swap(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(request): Json<AddToSwap>) -> Answer {
    exchange_open(&app, &headers)?;
    let account = app.signed_in(&headers)?;
    // ORN added to an order that locks none would be a new sale of unlocked ORN.
    if crate::locked::required(&app) {
        return Err(Failure::Refused(crate::locked::UPDATE.into()));
    }
    let offer = app.store().add_to_offer(account, id, request.orn, request.lamports).map_err(refused)?;
    Ok(Json(json!({ "offer": offer })).into_response())
}

#[derive(Deserialize)]
struct MergeSwaps {
    from: i64,
}

/// Two of the seller's open SOL sell orders at one price made one.
async fn merge_swaps(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(request): Json<MergeSwaps>) -> Answer {
    exchange_open(&app, &headers)?;
    let account = app.signed_in(&headers)?;
    let offer = app.store().merge_offers(account, id, request.from).map_err(refused)?;
    Ok(Json(json!({ "offer": offer })).into_response())
}

async fn my_swaps(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let account = app.signed_in(&headers)?;
    // Orien Wallet asks this every few seconds while open: the seller is
    // there to lock the ORN of an offer someone takes.
    let (seen, awaited) = {
        let store = app.reading()?;
        (store.app_seen(account)?, store.app_awaited(account)?)
    };
    let at = store::now();
    if awaited || seen + crate::swaps::ONLINE_SECONDS / 2 <= at {
        app.store().saw_app(account)?;
    } else if seen + crate::swaps::SEEN_AGAIN <= at {
        app.save_later("cannot note that a wallet is open", move |store| store.saw_app(account));
    }
    crate::trades_goal::seen(&app, &headers, account);
    app.lapse_swaps()?;
    let mut swaps = app.reading()?.my_swaps_as_is(account)?;
    // The seller's open offers their wallet can no longer cover: off the
    // board, so they can withdraw it or top the wallet up.
    let asked: Vec<String> =
        swaps.iter().filter(|s| s.selling && s.offer.state == "open" && !s.offer.locked).filter_map(|s| s.wallet.clone()).collect();
    if !asked.is_empty() {
        // Waits on a first lookup: the seller's own list should be right.
        let spendable = spendable_of(&app, asked, true).await;
        for swap in swaps.iter_mut().filter(|s| s.selling && s.offer.state == "open" && !s.offer.locked) {
            swap.short_of_orn = short_of(&spendable, &swap.wallet, swap.offer.orn);
        }
    }
    Ok(Json(json!({ "swaps": swaps })).into_response())
}

#[derive(Deserialize, Default)]
struct Take {
    /// For sell offers: the Orien address to lock the ORN for. Without it,
    /// the account's verified wallet, if it has one.
    #[serde(default)]
    address: Option<String>,
    /// For buy offers: the seller's SOL or Bitcoin payout address.
    #[serde(default)]
    payout: Option<String>,
    /// For buy offers: the seller's Orien wallet address holding the ORN.
    #[serde(default)]
    wallet: Option<String>,
    /// The swap rules the taker's wallet follows: 2 from Orien Wallet 1.8.0,
    /// 3 for SOL swaps, 4 for buy offers.
    #[serde(default)]
    swap_version: u32,
    /// For sell offers: how much of it to take, in ORN units; all of it
    /// without. The rest stays on the board at the same price.
    #[serde(default)]
    orn: Option<u64>,
    /// For sell offers: the most the buyer agreed to pay for those ORN, in
    /// lamports (satoshis for a Bitcoin offer). Nothing is taken when they
    /// cost more now.
    #[serde(default)]
    most: Option<u64>,
}

async fn take_swap(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, body: Option<Json<Take>>) -> Answer {
    exchange_open(&app, &headers)?;
    let account = app.signed_in(&headers)?;
    let request = body.map(|Json(b)| b).unwrap_or_default();
    // A wallet on older swap rules would refuse a newer seller's shorter
    // lock only after the ORN were locked: turn it away before anything is.
    if request.swap_version < app.min_swap_version {
        return Err(Failure::Refused("update Orien Wallet to take this offer".into()));
    }
    let (offer, wallet) = {
        let store = app.store();
        (store.swap_offer(id)?, store.offer_wallet(id)?)
    };
    let coin = offer.as_ref().map(|o| o.coin.as_str()).unwrap_or_default();
    if coin == "sol" && request.swap_version < 3 {
        return Err(Failure::Refused("update Orien Wallet to take SOL offers".into()));
    }
    if offer.as_ref().is_some_and(|o| o.side == "buy") {
        if request.swap_version < 4 {
            return Err(Failure::Refused("update Orien Wallet to sell into buy offers".into()));
        }
        let offer = offer.unwrap();
        if !offer.seller_online {
            return Err(Failure::Refused("The buyer's Orien Wallet isn't open right now, so this swap can't start. Try again later.".into()));
        }
        let payout = request.payout.as_deref().ok_or_else(|| Failure::Refused("say the address you're paid at".into()))?;
        let seller_wallet = request
            .wallet
            .as_deref()
            .or(request.address.as_deref())
            .ok_or_else(|| Failure::Refused("give the Orien wallet you're selling from".into()))?;
        let seller_wallet = store::orien_address(seller_wallet).map_err(refused)?;
        let spendable = spendable_of(&app, vec![seller_wallet.clone()], true).await;
        if short_of(&spendable, &Some(seller_wallet.clone()), offer.orn) {
            return Err(Failure::Refused("Your wallet doesn't hold enough ORN for this swap.".into()));
        }
        let (swap, buyer_email, taker_name) = {
            let store = app.store();
            let swap = store.take_buy_swap(account, id, payout, &seller_wallet).map_err(refused)?;
            // The take is stored: nothing after it may turn it into an error.
            let email = app.after_take(id, "the buyer's email", store.email_of(swap.offer.seller)).flatten();
            let taker_name = app.after_take(id, "the taker's name", store.account(account)).flatten().map(|a| a.name).unwrap_or_default();
            (swap, email, taker_name)
        };
        app.tell(crate::push::Event {
            account: swap.offer.seller,
            address: swap.taker_wallet.clone(),
            body: format!("{taker_name} accepted your buy offer of {} ORN", crate::store::orn(swap.offer.orn)),
            kind: "swap",
            open: json!({ "swap": id }),
        });
        if let Some(to) = buyer_email {
            let (mailer, origin) = (app.mailer.clone(), app.origin.clone());
            tokio::task::spawn_blocking(move || {
                if let Err(error) = mailer.send_swap_taken(&to, &taker_name, &origin) {
                    eprintln!("cannot email a swap notice: {error:#}");
                }
            });
        }
        return Ok(Json(json!({ "swap": swap })).into_response());
    }
    let orn = offer.as_ref().map_or(0, |o| o.orn);
    // Locked ORN are sold by this server, whether or not that wallet is open.
    let locked = offer.as_ref().is_some_and(|o| o.locked);
    let online = offer.is_none_or(|o| o.seller_online);
    // Only the seller's wallet can lock the ORN: without it open, the buyer
    // would wait for nothing.
    if !online {
        if app.store().not_ready(id).unwrap_or(false) {
            return Err(Failure::Refused("The seller hasn't approved this offer in their Orien Wallet yet, so it can't be taken right now.".into()));
        }
        return Err(Failure::Refused("The seller's Orien Wallet isn't open right now, so this swap can't start. Try again later.".into()));
    }
    if let Some(w) = wallet.as_ref().filter(|_| !locked) {
        let spendable = spendable_of(&app, vec![w.clone()], true).await;
        if short_of(&spendable, &wallet, orn) {
            return Err(Failure::Refused("That offer isn't available any more: the seller's wallet no longer holds enough ORN.".into()));
        }
    }
    let (swap, seller_email, taker) = {
        let store = app.store();
        let address = match request.address {
            Some(address) => address,
            None => store.account(account)?.and_then(|a| a.wallet).ok_or_else(|| {
                Failure::Refused("take this offer in Orien Wallet, which sends where the ORN should go".into())
            })?,
        };
        let swap = store.take_swap_for(account, id, &address, request.orn, request.most).map_err(refused)?;
        // The take is stored: an error now would make the wallet drop it and
        // leave the seller locking for nobody, so the rest is best-effort.
        let email = app.after_take(id, "the seller's email", store.email_of(swap.offer.seller)).flatten();
        let taker = app.after_take(id, "the taker's name", store.account(account)).flatten().map(|a| a.name).unwrap_or_default();
        (swap, email, taker)
    };
    if locked && let Some(sale) = app.after_take(id, "its sale", app.store().sale_of(swap.offer.id)).flatten() {
        // Its ORN are locked for the buyer at once.
        crate::locked::kick(&app, sale);
    }
    app.tell(crate::push::Event {
        account: swap.offer.seller,
        address: swap.wallet.clone(),
        body: if swap.offer.id == id {
            format!("{taker} took your offer of {} ORN", crate::store::orn(swap.offer.orn))
        } else {
            format!("{taker} took {} ORN of your offer", crate::store::orn(swap.offer.orn))
        },
        kind: "swap",
        open: json!({ "swap": swap.offer.id }),
    });
    // A SOL swap runs by itself in the seller's wallet, which has just been
    // told: no email on top. Bitcoin's seller has to act, so theirs stays.
    if let Some(to) = seller_email.filter(|_| swap.offer.coin != "sol") {
        let (mailer, origin) = (app.mailer.clone(), app.origin.clone());
        tokio::task::spawn_blocking(move || {
            if let Err(error) = mailer.send_swap_taken(&to, &taker, &origin) {
                eprintln!("cannot email a swap notice: {error:#}");
            }
        });
    }
    Ok(Json(json!({ "swap": swap })).into_response())
}

#[derive(Deserialize, Default)]
struct Close {
    /// The seller's wallet could not lock a taken offer, being short of ORN.
    #[serde(default)]
    short: bool,
}

/// The buyer drops a sell offer they took, before the seller's wallet locks.
async fn release_take(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    let account = app.signed_in(&headers)?;
    let seller = {
        let store = app.store();
        let seller = store.swap_offer(id)?.map(|o| o.seller);
        store.release_take(account, id).map_err(refused)?;
        seller
    };
    if let Some(seller) = seller {
        app.tell(crate::push::Event {
            account: seller,
            address: None,
            body: "The buyer cancelled before your ORN were locked. Nothing was locked or paid.".into(),
            kind: "swap",
            open: json!({ "swap": id }),
        });
    }
    Ok(Json(json!({ "released": true })).into_response())
}

async fn close_swap(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, body: Option<Json<Close>>) -> Answer {
    let account = app.signed_in(&headers)?;
    let short = body.is_some_and(|Json(b)| b.short);
    if app.store().sale_of(id)?.is_some() {
        if let Some(sale) = crate::locked::close(&app, account, id).map_err(refused)? {
            crate::locked::kick(&app, sale);
        }
        // As it stands now, also when asked by an older number.
        let offer = {
            let store = app.store();
            store.swap_offer(store.offer_now(id)?)?
        };
        return Ok(Json(json!({ "offer": offer })).into_response());
    }
    let (side, buyer) = {
        let store = app.store();
        let side = store.swap_offer(id)?.map(|o| o.side).unwrap_or_else(|| "sell".into());
        let buyer = store.close_swap_short(account, id, short).map_err(refused)?;
        (side, buyer)
    };
    if let Some(buyer) = buyer {
        app.tell(crate::push::Event {
            account: buyer,
            address: None,
            body: if side == "buy" {
                "The seller couldn't lock the ORN, so your buy offer is back on the board. Nothing was paid.".into()
            } else {
                "The seller withdrew this offer before anything was locked. Nothing was paid.".into()
            },
            kind: "swap",
            open: json!({ "swap": id }),
        });
    }
    Ok(Json(json!({})).into_response())
}

async fn swap_offer_code(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(request): Json<OfferCode>) -> Answer {
    let seller = app.signed_in(&headers)?;
    let (swap, orn_buyer, orn_seller_name, buyer_email) = {
        let store = app.store();
        let swap = store.post_offer_code_from(seller, id, &request.code, request.device.as_deref()).map_err(refused)?;
        let (buyer_id, seller_name) = if swap.offer.side == "buy" {
            (Some(swap.offer.seller), swap.taker_name.clone().unwrap_or_else(|| "The seller".into()))
        } else {
            (swap.taker, swap.offer.seller_name.clone())
        };
        // The code is stored: the email is best-effort.
        let email = match buyer_id {
            Some(buyer) => app.after_take(id, "the buyer's email", store.email_of(buyer)).flatten(),
            None => None,
        };
        (swap, buyer_id, seller_name, email)
    };
    let price = if swap.offer.coin == "sol" {
        format!("{} SOL", trimmed(swap.offer.lamports, 9))
    } else {
        format!("{} BTC", bitcoin_amount(swap.offer.sats))
    };
    // A SOL swap is paid by the buyer's wallet itself, from its own Solana
    // balance: nothing to tell them to do, by notification or by email.
    let buyer_acts = swap.offer.coin != "sol";
    if let Some(buyer_id) = orn_buyer.filter(|_| buyer_acts) {
        app.tell(crate::push::Event {
            account: buyer_id,
            address: swap.taker_wallet.clone(),
            body: format!("{orn_seller_name} accepted your swap: pay {price} now"),
            kind: "swap",
            open: json!({ "swap": id }),
        });
    }
    // The buyer's turn: tell them, so it can't be missed.
    if let Some(to) = buyer_email.filter(|_| buyer_acts) {
        let (mailer, origin) = (app.mailer.clone(), app.origin.clone());
        let btc = if swap.offer.coin == "sol" {
            format!("{} SOL", trimmed(swap.offer.lamports, 9))
        } else {
            format!("{} BTC", bitcoin_amount(swap.offer.sats))
        };
        tokio::task::spawn_blocking(move || {
            if let Err(error) = mailer.send_swap_accepted(&to, &orn_seller_name, &btc, &origin) {
                eprintln!("cannot email a swap notice: {error:#}");
            }
        });
    }
    Ok(Json(json!({ "swap": swap })).into_response())
}

/// An amount with `places` decimals, as people write it: 0.15.
fn trimmed(units: u64, places: u32) -> String {
    let unit = 10u64.pow(places);
    let (whole, fraction) = (units / unit, units % unit);
    if fraction == 0 { whole.to_string() } else { format!("{whole}.{}", format!("{fraction:0width$}", width = places as usize).trim_end_matches('0')) }
}

/// Satoshis as BTC, as people write it: 0.00005.
fn bitcoin_amount(sats: u64) -> String {
    let (whole, fraction) = (sats / 100_000_000, sats % 100_000_000);
    if fraction == 0 { whole.to_string() } else { format!("{whole}.{}", format!("{fraction:08}").trim_end_matches('0')) }
}

#[derive(Deserialize)]
struct Ready {
    ready: bool,
    /// The device saying it, as in `run`.
    #[serde(default)]
    device: String,
}

/// The seller's wallet says whether it can lock for an open offer by itself.
async fn ready_swap(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(request): Json<Ready>) -> Answer {
    let seller = app.signed_in(&headers)?;
    app.store().set_ready(seller, id, &request.device, request.ready).map_err(refused)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

/// One of the seller's devices asks to run a taken offer: whether it may.
async fn run_swap(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(request): Json<Run>) -> Answer {
    let seller = app.signed_in(&headers)?;
    let run = app.store().run_swap(seller, id, &request.device).map_err(refused)?;
    Ok(Json(json!({ "run": run })).into_response())
}

async fn swap_reply_code(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(request): Json<Code>) -> Answer {
    let buyer = app.signed_in(&headers)?;
    let swap = app.store().post_reply_code(buyer, id, &request.code).map_err(refused)?;
    let sale = app.after_take(id, "its sale", app.store().sale_of(id)).flatten();
    if let Some(sale) = sale {
        crate::locked::kick(&app, sale);
    }
    Ok(Json(json!({ "swap": swap })).into_response())
}

/// Keeps the dollar value of swaps that just finished, at the coin's price
/// now. Called when a swap finishes and when the history is read, so swaps
/// settled by waiting are priced too.
async fn price_finished_swaps(app: &Arc<App>) {
    let Ok(unpriced) = app.reading().and_then(|store| store.unpriced_swaps()) else { return };
    if unpriced.is_empty() {
        return;
    }
    let app = app.clone();
    let _ = tokio::task::spawn_blocking(move || price_swaps(&app)).await;
}

/// `price_finished_swaps`, on this thread.
pub(crate) fn price_swaps(app: &App) {
    let Ok(unpriced) = app.store().unpriced_swaps() else { return };
    for (id, coin, amount) in unpriced {
        let (price, units) = if coin == "sol" { (app.prices.solana(), 1e9) } else { (app.prices.bitcoin(), 1e8) };
        if let Some(price) = price {
            let _ = app.store().price_swap(id, amount as f64 / units * price.usd);
        }
    }
}

/// Keeps the dollar value of finished funded buy orders, at SOL's price now.
pub(crate) async fn price_finished_orders(app: &Arc<App>) {
    let Ok(unpriced) = app.reading().and_then(|store| store.unpriced_funded_orders()) else { return };
    let parts = app.reading().and_then(|store| store.unpriced_book_parts()).unwrap_or_default();
    if unpriced.is_empty() && parts.is_empty() {
        return;
    }
    let app = app.clone();
    let _ = tokio::task::spawn_blocking(move || {
        let Some(price) = app.prices.solana() else { return };
        for (id, lamports) in unpriced {
            let _ = app.store().price_funded_order(id, lamports as f64 / 1e9 * price.usd);
        }
        let parts = app.store().unpriced_book_parts().unwrap_or_default();
        for (id, lamports) in parts {
            let _ = app.store().price_book_part(id, lamports as f64 / 1e9 * price.usd);
        }
    })
    .await;
}

#[derive(Deserialize)]
struct NewFundedOrder {
    order_pubkey: String,
    /// 64-character hex of the buyer's 32-byte secret S. Stored only in SQLite,
    /// never returned or logged, and only released after this server directly
    /// verifies the seller's ORN lock on Orien.
    secret: String,
}

async fn post_funded_order(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<NewFundedOrder>) -> Answer {
    exchange_open(&app, &headers)?;
    let buyer = app.signed_in(&headers)?;
    let Some(chain) = app.order_chain.clone() else {
        return Err(Failure::Refused("Funded buy orders are not enabled on this server yet.".into()));
    };
    let order_pk = orien_swap::solana::address(&request.order_pubkey).map_err(refused)?;
    let order_pubkey = orien_swap::solana::text(&order_pk);
    let secret_bytes = hex::decode(request.secret.trim()).map_err(|_| Failure::Refused("secret must be 64 hex characters".into()))?;
    let secret: [u8; 32] = secret_bytes.try_into().map_err(|_| Failure::Refused("secret must be 32 bytes".into()))?;
    const NOT_YET: &str = "That Solana order account isn't finalized on-chain yet. Try again in a moment.";
    let (on_chain, chain_now) = tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
        let acct = chain.read_order(&order_pk)?;
        let t = chain.now()?;
        Ok((acct, t))
    })
    .await
    .map_err(|e| Failure::Broken(e.into()))?
    .map_err(|e| solana_unread(e, NOT_YET))?;
    let Some(on_chain) = on_chain else {
        return Err(Failure::Refused(NOT_YET.into()));
    };
    if on_chain.terms.expiry <= chain_now + crate::orders::MIN_ORDER_LIFE_SECONDS {
        return Err(Failure::Refused("That order expires too soon.".into()));
    }
    let order = app
        .store()
        .post_funded_order(buyer, &order_pubkey, &on_chain, &secret, app.max_order_lamports)
        .map_err(refused)?;
    Ok((StatusCode::CREATED, Json(json!({ "order": order }))).into_response())
}

async fn my_funded_orders(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let account = app.signed_in(&headers)?;
    let orders = app.store().my_funded_orders(account)?;
    Ok(Json(json!({ "orders": orders })).into_response())
}

#[derive(Deserialize)]
struct ReserveFundedOrder {
    /// Seller's SOL payout address.
    seller_sol: String,
    /// Seller's Orien wallet address holding the ORN (checked to prevent spam).
    wallet: String,
}

async fn reserve_funded_order(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(request): Json<ReserveFundedOrder>,
) -> Answer {
    exchange_open(&app, &headers)?;
    let seller = app.signed_in(&headers)?;
    let Some(chain) = app.order_chain.clone() else {
        return Err(Failure::Refused("Funded buy orders are not enabled on this server yet.".into()));
    };
    let order = app
        .store()
        .funded_order(id)?
        .ok_or_else(|| Failure::Refused("there is no such order".into()))?;
    if order.state != "open" {
        return Err(Failure::Refused("that order is no longer open".into()));
    }
    if order.buyer == seller {
        return Err(Failure::Refused("this is your own order".into()));
    }
    let seller_sol_pk = orien_swap::solana::address(request.seller_sol.trim()).map_err(|_| Failure::Refused("That is not a SOL address.".into()))?;
    let buyer_sol_pk = orien_swap::solana::address(&order.buyer_sol).map_err(refused)?;
    if seller_sol_pk == buyer_sol_pk {
        return Err(Failure::Refused("That SOL address is the buyer's own. Give your own SOL wallet address.".into()));
    }
    let seller_wallet = store::orien_address(&request.wallet).map_err(refused)?;
    let wallet = seller_wallet;
    if let Some(why) = cant_cover(&app, &wallet, order.orn).await {
        return Err(Failure::Refused(why));
    }
    let worker = app.clone();
    let sig = tokio::task::spawn_blocking(move || crate::orders::reserve(&worker, chain.as_ref(), &order, seller, &seller_sol_pk, &wallet))
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(refused)?;
    Ok(Json(json!({ "sig": sig })).into_response())
}

#[derive(Deserialize)]
struct FillFundedOrder {
    /// Seller's Orien account ID (64 hex) that locked the ORN.
    lock_from: String,
    /// Sequence number of the Orien lock order.
    lock_seq: u64,
}

async fn fill_funded_order(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(request): Json<FillFundedOrder>,
) -> Answer {
    let seller = app.signed_in(&headers)?;
    let Some(chain) = app.order_chain.clone() else {
        return Err(Failure::Refused("Funded buy orders are not enabled on this server yet.".into()));
    };
    let order = app
        .store()
        .funded_order(id)?
        .ok_or_else(|| Failure::Refused("there is no such order".into()))?;
    if order.state != "open" {
        return Err(Failure::Refused("that order is no longer open".into()));
    }
    if order.buyer == seller {
        return Err(Failure::Refused("this is your own order".into()));
    }
    let lock_from_clean = store::orien_address(&request.lock_from).map_err(refused)?;
    let lock_from_id: orien_ledger::AccountId = lock_from_clean.parse().map_err(|_| Failure::Refused("invalid Orien address".into()))?;
    let lock_seq = request.lock_seq;

    // Both the fill on Solana and the ORN lock on Orien, read directly.
    let worker = app.clone();
    let (seller_sol, fill_deadline, until) =
        tokio::task::spawn_blocking(move || crate::orders::check_lock(&worker, chain.as_ref(), &order, seller, &lock_from_id, lock_seq))
            .await
            .map_err(|e| Failure::Broken(e.into()))?
            .map_err(refused)?;

    let filled = app
        .store()
        .mark_funded_filled(id, seller, &seller_sol, &lock_from_clean, lock_seq, fill_deadline, Some(until))
        .map_err(refused)?;

    // Kick off immediate auto-settlement in the background so seller is paid
    // in ~1 minute without waiting for the next tick.
    let app_bg = app.clone();
    tokio::spawn(async move {
        let app_inner = app_bg.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let _ = crate::orders::settle_once(&app_inner);
        })
        .await;
        price_finished_orders(&app_bg).await;
    });

    Ok(Json(json!({ "order": filled })).into_response())
}

async fn sync_funded_order(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    let account = app.signed_in(&headers)?;
    let Some(chain) = app.order_chain.clone() else {
        return Err(Failure::Refused("Funded buy orders are not enabled on this server yet.".into()));
    };
    let order = app
        .store()
        .funded_order(id)?
        .ok_or_else(|| Failure::Refused("there is no such order".into()))?;
    if order.buyer != account && order.seller != Some(account) {
        return Err(Failure::Refused("that is not your order".into()));
    }
    let order_pk = orien_swap::solana::address(&order.order_pubkey).map_err(refused)?;
    let (on_chain, chain_now) = tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
        Ok((chain.read_order(&order_pk)?, chain.now()?))
    })
    .await
    .map_err(|e| Failure::Broken(e.into()))?
    .map_err(refused)?;
    if on_chain.is_none() && order.state == "open" {
        app.store().close_funded_order(id, if chain_now >= order.expiry { "expired" } else { "cancelled" })?;
    } else if on_chain.is_none() && order.state == "filled" {
        // Whether the seller was paid is the settler's to tell.
        let worker = app.clone();
        let _ = tokio::task::spawn_blocking(move || crate::orders::settle_once(&worker)).await;
    }
    let updated = app.store().funded_order(id)?;
    Ok(Json(json!({ "order": updated })).into_response())
}

#[derive(Deserialize)]
struct NewBookOrder {
    order_pubkey: String,
    /// The order's 64 secrets, each 64 hex characters, in order. Kept only in
    /// SQLite, never returned or logged; each used only after its part's
    /// seller's ORN lock is checked on Orien.
    secrets: Vec<String>,
}

async fn post_book_order(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<NewBookOrder>) -> Answer {
    exchange_open(&app, &headers)?;
    let buyer = app.signed_in(&headers)?;
    let Some(chain) = app.book_chain.clone() else {
        return Err(Failure::Refused("Buy orders that fill in parts are not enabled on this server yet.".into()));
    };
    let Some(filler) = chain.filler() else {
        return Err(Failure::Refused("Buy orders that fill in parts are not enabled on this server yet.".into()));
    };
    let order_pk = orien_swap::solana::address(&request.order_pubkey).map_err(refused)?;
    let order_pubkey = orien_swap::solana::text(&order_pk);
    let secrets: Vec<[u8; 32]> = request
        .secrets
        .iter()
        .map(|s| hex::decode(s.trim()).ok().and_then(|b| b.try_into().ok()))
        .collect::<Option<_>>()
        .ok_or_else(|| Failure::Refused("each secret is 64 hex characters".into()))?;
    const NOT_YET: &str = "That Solana order isn't finalized yet. Try again in a moment.";
    let (on_chain, chain_now) = tokio::task::spawn_blocking(move || -> anyhow::Result<_> { Ok((chain.read(&order_pk)?, chain.now()?)) })
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(|e| solana_unread(e, NOT_YET))?;
    let Some(on_chain) = on_chain else {
        return Err(Failure::Refused(NOT_YET.into()));
    };
    if on_chain.terms.expiry <= chain_now + crate::orders::MIN_ORDER_LIFE_SECONDS {
        return Err(Failure::Refused("That order expires too soon.".into()));
    }
    let order = app
        .store()
        .post_book_order(buyer, &order_pubkey, &on_chain, &secrets, &filler, app.max_order_lamports)
        .map_err(refused)?;
    Ok((StatusCode::CREATED, Json(json!({ "order": order }))).into_response())
}

async fn my_book_orders(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let account = app.signed_in(&headers)?;
    crate::trades_goal::seen(&app, &headers, account);
    let ((orders, parts), filling) = {
        let store = app.store();
        (store.my_books(account)?, store.filling_parts(account)?)
    };
    Ok(Json(json!({ "orders": orders, "parts": parts, "filling": filling })).into_response())
}

/// The buyer's wallet just sent this order's cancel to Solana: off the board
/// and not sold into for a few minutes, while the cancel lands and is seen.
async fn cancelling_book_order(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    let buyer = app.signed_in(&headers)?;
    let order = app.store().cancelling_book_order(id, buyer).map_err(refused)?;
    Ok(Json(json!({ "order": order })).into_response())
}

#[derive(Deserialize)]
struct ReserveBookPart {
    /// Where the seller's SOL goes.
    seller_sol: String,
    /// The seller's Orien wallet holding the ORN.
    wallet: String,
    /// How many ORN (in units) the seller sells into the order.
    orn: u64,
}

async fn reserve_book_part(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(request): Json<ReserveBookPart>) -> Answer {
    exchange_open(&app, &headers)?;
    let seller = app.signed_in(&headers)?;
    let Some(chain) = app.book_chain.clone() else {
        return Err(Failure::Refused("Buy orders that fill in parts are not enabled on this server yet.".into()));
    };
    let seller_sol = orien_swap::solana::address(request.seller_sol.trim()).map_err(|_| Failure::Refused("That is not a SOL address.".into()))?;
    let wallet = store::orien_address(&request.wallet).map_err(refused)?;
    if let Some(why) = cant_cover(&app, &wallet, request.orn).await {
        return Err(Failure::Refused(why));
    }
    let worker = app.clone();
    let part = tokio::task::spawn_blocking(move || crate::books::reserve(&worker, chain.as_ref(), id, seller, &seller_sol, request.orn))
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(refused)?;
    // The part is stored and on Solana: the order is best-effort.
    let order = app.after_take(id, "the order", app.store().book_order(id)).flatten();
    Ok(Json(json!({ "part": part, "order": order })).into_response())
}

#[derive(Deserialize)]
struct FillBookPart {
    /// The seller's Orien account that locked the ORN.
    lock_from: String,
    /// The lock's sequence number.
    lock_seq: u64,
}

async fn fill_book_part(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(request): Json<FillBookPart>) -> Answer {
    let seller = app.signed_in(&headers)?;
    let Some(chain) = app.book_chain.clone() else {
        return Err(Failure::Refused("Buy orders that fill in parts are not enabled on this server yet.".into()));
    };
    let part = app.store().book_part(id)?.ok_or_else(|| Failure::Refused("there is no such part".into()))?;
    if part.seller != seller {
        return Err(Failure::Refused("that part is not yours".into()));
    }
    if !matches!(part.state.as_str(), "reserved" | "filled") {
        return Err(Failure::Refused("that part is no longer waiting for your ORN".into()));
    }
    let lock_from = store::orien_address(&request.lock_from).map_err(refused)?;
    let lock_id: orien_ledger::AccountId = lock_from.parse().map_err(|_| Failure::Refused("invalid Orien address".into()))?;
    let lock_seq = request.lock_seq;
    let worker = app.clone();
    let checked = part.clone();
    let until = tokio::task::spawn_blocking(move || crate::books::check_lock(&worker, chain.as_ref(), &checked, &lock_id, lock_seq))
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(refused)?;
    let filled = app.store().book_part_locked(id, seller, &lock_from, lock_seq, Some(until)).map_err(refused)?;
    // Settle at once rather than at the next tick.
    let background = app.clone();
    tokio::spawn(async move {
        let inner = background.clone();
        let _ = tokio::task::spawn_blocking(move || crate::books::settle_once(&inner)).await;
        price_finished_orders(&background).await;
    });
    Ok(Json(json!({ "part": filled })).into_response())
}

/// The seller's wallet gave up a part it reserved and never locked ORN for:
/// the part is freed at once here (on Solana it goes back to the order at
/// its deadline, when the settler releases it).
async fn abandon_book_part(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    let seller = app.signed_in(&headers)?;
    let part = app.store().abandon_book_part(id, seller).map_err(refused)?;
    Ok(Json(json!({ "part": part })).into_response())
}

#[derive(Deserialize)]
struct HistoryPage {
    before: Option<u64>,
    /// `mine=1`: only the signed-in account's own trades.
    mine: Option<u8>,
}

/// How many of an account's own trades it is told of: every one, in practice.
const OWN_TRADES: u32 = 1_000;

/// What ORN actually traded for: finished swaps and funded buy orders,
/// newest first, 30 a page, with no names or addresses. `last` is the latest.
/// The test trades from before `since` are left out, and a wallet that kept
/// some from an earlier answer drops them.
///
/// With `mine=1`, only the signed-in account's own of those, each saying
/// which side it was on (`mine`: "buy" or "sell"): how the wallet marks them
/// in the public list, which says nothing of who traded.
async fn swap_history(State(app): State<Arc<App>>, headers: HeaderMap, Query(page): Query<HistoryPage>) -> Answer {
    let own = if page.mine == Some(1) { Some(app.signed_in(&headers)?) } else { None };
    price_finished_swaps(&app).await;
    price_finished_orders(&app).await;
    if let Some(account) = own {
        let swaps = app.reading()?.own_trades(account, OWN_TRADES)?;
        return Ok(([(header::CACHE_CONTROL, "private, no-store")], Json(json!({ "swaps": swaps }))).into_response());
    }
    let store = app.reading()?;
    let mut combined = store.swap_history(page.before, 31)?;
    combined.extend(store.funded_order_history(page.before, 31)?);
    combined.extend(store.book_history(page.before, 31)?);
    combined.sort_by_key(|v| std::cmp::Reverse(v["at"].as_u64().unwrap_or(0)));
    let more = combined.len() > 30;
    let swaps: Vec<_> = combined.into_iter().take(30).collect();
    let mut latest = store.swap_history(None, 1)?;
    latest.extend(store.funded_order_history(None, 1)?);
    latest.extend(store.book_history(None, 1)?);
    latest.sort_by_key(|v| std::cmp::Reverse(v["at"].as_u64().unwrap_or(0)));
    let last = latest.into_iter().next();
    Ok(([(header::CACHE_CONTROL, "public, max-age=30")], Json(json!({ "last": last, "swaps": swaps, "more": more, "since": crate::swaps::TRADES_SINCE }))).into_response())
}

/// `{ agents, sold }`, for the signed-in account alone: the accounts its sell
/// orders locked ORN to, and the orders ("sender/number") that locked ORN for
/// one buyer. The network's history calls all of these "sent"; with this, the
/// wallet says on any device which were trades.
async fn own_locks(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let account = app.signed_in(&headers)?;
    let (agents, sold) = app.reading()?.own_locks(account)?;
    Ok(([(header::CACHE_CONTROL, "private, no-store")], Json(json!({ "agents": agents, "sold": sold }))).into_response())
}

#[derive(Deserialize)]
struct OutcomesOf {
    /// "sell-216,buy-21": as offers are named in shared links.
    of: Option<String>,
}

/// What became of up to 40 orders, for the cards of offers shared in chats:
/// each one's state, what it was for, and how much of it traded, when and
/// for how many dollars. Public like the history, and like it says nothing
/// of who traded: no name, account, wallet or address of either side.
/// Orders there are none of are left out.
async fn order_outcomes(State(app): State<Arc<App>>, Query(asked): Query<OutcomesOf>) -> Answer {
    let refs = crate::order_outcomes::order_refs(asked.of.as_deref().unwrap_or_default());
    if !refs.is_empty() {
        price_finished_swaps(&app).await;
        price_finished_orders(&app).await;
    }
    if refs.iter().any(|r| matches!(r, crate::order_outcomes::OrderRef::Sell(_))) {
        app.lapse_swaps()?;
    }
    let orders = app.reading()?.order_outcomes_as_is(&refs)?;
    Ok(([(header::CACHE_CONTROL, "public, max-age=10")], Json(json!({ "orders": orders }))).into_response())
}

async fn finish_swap(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(request): Json<Finish2>) -> Answer {
    let account = app.signed_in(&headers)?;
    let first_done = {
        let store = app.store();
        // For locked ORN this server is the seller's side, and knows best.
        if store.swap_offer(id)?.is_some_and(|offer| offer.locked && offer.seller == account) {
            return Ok(Json(json!({})).into_response());
        }
        store.finish_swap(account, id, request.done).map_err(refused)?
    };
    price_finished_swaps(&app).await;
    // The first wallet to finish tells both people's phones, once.
    if let Some(swap) = first_done {
        tell_swap_done(&app, id, &swap);
    }
    Ok(Json(json!({})).into_response())
}

/// Tells both sides' phones that swap `id` is done.
pub(crate) fn tell_swap_done(app: &App, id: i64, swap: &crate::swaps::MySwap) {
    let orn = crate::store::orn(swap.offer.orn);
    let (orn_buyer, orn_buyer_name, orn_seller, orn_seller_name) = if swap.offer.side == "buy" {
        (
            Some(swap.offer.seller),
            swap.offer.seller_name.clone(),
            swap.taker.unwrap_or(swap.offer.seller),
            swap.taker_name.clone().unwrap_or_else(|| "the seller".into()),
        )
    } else {
        (
            swap.taker,
            swap.taker_name.clone().unwrap_or_else(|| "the buyer".into()),
            swap.offer.seller,
            swap.offer.seller_name.clone(),
        )
    };
    if let Some(buyer_id) = orn_buyer {
        app.tell(crate::push::Event {
            account: buyer_id,
            address: swap.taker_wallet.clone(),
            body: format!("Swap done: your {orn} ORN from {orn_seller_name} are yours"),
            kind: "swap",
            open: json!({ "swap": id }),
        });
    }
    app.tell(crate::push::Event {
        account: orn_seller,
        address: swap.wallet.clone(),
        body: format!("Swap done: {orn_buyer_name} bought your {orn} ORN"),
        kind: "swap",
        open: json!({ "swap": id }),
    });
}

#[derive(Deserialize)]
struct WalletLink {
    address: String,
    /// Sent by Orien Wallet, which names its own address, so it cannot be
    /// mistyped and may be new.
    #[serde(default)]
    app: bool,
}

/// Asks the network something, off the async threads.
pub(crate) async fn network<T: Send + 'static>(
    app: &App,
    ask: impl FnOnce(&dyn Payments) -> anyhow::Result<T> + Send + 'static,
) -> Result<T, Failure> {
    let payments = app.payments.clone();
    tokio::task::spawn_blocking(move || ask(payments.as_ref()))
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(|error| {
            eprintln!("cannot reach the Orien network: {error:#}");
            Failure::Unavailable("the Orien network is not answering right now; try again in a minute".into())
        })
}

/// Links the wallet buyers pay. Nothing is proven: naming someone else's
/// wallet only pays them. An address typed on the website must have held
/// ORN before, which a mistyped one never has.
async fn link_wallet(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<WalletLink>) -> Answer {
    let id = app.signed_in(&headers)?;
    let address = store::orien_address(&request.address).map_err(refused)?;
    // Buyers pay only verified wallets: once one is, the wallet paid at can
    // only become another verified one.
    {
        let store = app.store();
        if store.wallet_verified(id)? && !store.is_verified_wallet(id, &address)? {
            return Err(Failure::Refused("verify that wallet first, then choose Get paid here".into()));
        }
    }
    if !request.app {
        let account: orien_ledger::AccountId = address.parse().map_err(|_| refused(anyhow::anyhow!("that is not an Orien address")))?;
        if !network(&app, move |p| p.has_held(&account)).await? {
            return Err(refused(anyhow::anyhow!(
                "that address has never held any ORN, so it may have a typo; check it, or link your wallet by signing in from Orien Wallet"
            )));
        }
    }
    app.store().set_wallet(id, &address).map_err(refused)?;
    Ok(Json(json!({ "wallet": address })).into_response())
}

#[derive(Deserialize)]
struct ReportedWallet {
    address: String,
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
struct ReportedWallets {
    device: String,
    #[serde(default)]
    wallets: Vec<ReportedWallet>,
}

/// Orien Wallet says which wallets this device holds, by name.
async fn report_wallets(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<ReportedWallets>) -> Answer {
    let id = app.signed_in(&headers)?;
    let wallets: Vec<(String, String)> = request.wallets.into_iter().map(|w| (w.address, w.name)).collect();
    let kept = app.store().report_wallets(id, &request.device, &wallets).map_err(refused)?;
    Ok(Json(json!({ "wallets": kept })).into_response())
}

/// The account's wallets, by name, for "Sell from".
async fn my_wallets(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let id = app.signed_in(&headers)?;
    let (wallets, reported) = {
        let store = app.store();
        (store.account_wallets(id)?, store.reported_wallets(id)?)
    };
    // Only wallets new enough to report themselves can run an offer posted
    // here, so the website offers posting only when one has.
    Ok(Json(json!({ "wallets": wallets, "reported": reported })).into_response())
}

/// The linked wallet, whether it is verified, and what verifying it takes
/// if that was asked for.
async fn wallet(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let id = app.signed_in(&headers)?;
    let store = app.reading()?;
    let account = store.account(id)?.ok_or(Failure::SignIn)?;
    let wallets = store.proofs(id, &app.address)?;
    let proof = wallets.iter().find(|p| Some(&p.address) == account.wallet.as_ref()).cloned();
    Ok(Json(json!({ "wallet": account.wallet, "verified": account.wallet_verified, "proof": proof, "wallets": wallets })).into_response())
}

#[derive(Deserialize, Default)]
struct WalletChoice {
    #[serde(default)]
    address: Option<String>,
}

/// Starts verifying the linked wallet: what to send, from it, to the
/// Market's wallet. Asking again gives the same amount until it is paid.
async fn verify_wallet(State(app): State<Arc<App>>, headers: HeaderMap, body: axum::body::Bytes) -> Answer {
    let id = app.signed_in(&headers)?;
    // Which wallet: the one buyers pay when the body names none.
    let choice: WalletChoice = if body.is_empty() {
        WalletChoice::default()
    } else {
        serde_json::from_slice(&body).map_err(|_| Failure::Refused("that request is not understood".into()))?
    };
    let epoch = network(&app, |p| p.epoch()).await?;
    let proof = app.store().start_proof(id, choice.address.as_deref(), epoch, &app.address).map_err(refused)?;
    let proof = proof.ok_or_else(|| Failure::Refused("link your Orien wallet first, under Your profile".into()))?;
    Ok(Json(json!({ "proof": proof })).into_response())
}

/// Stops a wallet being named as this account's, verified or waiting.
async fn remove_verified_wallet(State(app): State<Arc<App>>, headers: HeaderMap, Json(choice): Json<WalletChoice>) -> Answer {
    let id = app.signed_in(&headers)?;
    let address = choice.address.ok_or_else(|| Failure::Refused("say which wallet".into()))?;
    app.store().remove_proof(id, &address).map_err(refused)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

#[derive(Deserialize)]
struct ProfileSearch {
    #[serde(default)]
    q: String,
}

/// People to pay, found by name: profiles with verified wallets, at most
/// ten, and none for under two letters.
async fn search_profiles(State(app): State<Arc<App>>, headers: HeaderMap, Query(search): Query<ProfileSearch>) -> Answer {
    let viewer = app.signed_in(&headers).ok();
    let profiles = app.store().search_payable(&search.q, viewer)?;
    Ok(([(header::CACHE_CONTROL, "private, no-store")], Json(json!({ "profiles": profiles }))).into_response())
}

/// The public profile of the account whose verified wallet this is. Any
/// website may read it from a visitor's browser, as for "Sign in with Orien
/// Wallet".
async fn wallet_profile(State(app): State<Arc<App>>, headers: HeaderMap, Path(address): Path<String>) -> Answer {
    let viewer = app.signed_in(&headers).ok();
    let found = app.reading()?.wallet_profiles(&[address], viewer);
    let (_, profile) = found?.into_iter().next().ok_or(Failure::NotFound)?;
    // The badges too, as in the lookup of many wallets.
    let badges = app.reading()?.badges(profile.id).unwrap_or_default();
    let look = app.reading()?.look(profile.id).unwrap_or(serde_json::Value::Null);
    let mut profile = public_wallet_profile(app.origin(), profile);
    profile["badges"] = json!(badges);
    profile["look"] = look;
    Ok(([(header::CACHE_CONTROL, cache_for(viewer, 60)), (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*".to_string())], Json(profile)).into_response())
}

/// How long an answer may be kept: by anyone, or only by the signed-in
/// viewer's own browser, whose answer leaves out who blocked them.
fn cache_for(viewer: Option<i64>, seconds: u32) -> String {
    match viewer {
        Some(_) => format!("private, max-age={seconds}"),
        None => format!("public, max-age={seconds}"),
    }
}

/// The browser's question before another website sends JSON to a public
/// endpoint: yes, from anywhere.
async fn open_preflight() -> Response {
    (
        StatusCode::NO_CONTENT,
        [
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
            (header::ACCESS_CONTROL_ALLOW_METHODS, "GET, POST"),
            (header::ACCESS_CONTROL_ALLOW_HEADERS, "content-type"),
            (header::ACCESS_CONTROL_MAX_AGE, "86400"),
        ],
    )
        .into_response()
}

/// A verified wallet's profile as websites see it: the fields the apps read
/// (`picture` is a file name under /api/market/images/), plus full addresses
/// for the picture, banner and profile page, and the usernames the person
/// shows on their profile.
fn public_wallet_profile(origin: &str, profile: crate::proofs::WalletProfile) -> serde_json::Value {
    let image = |name: &Option<String>| name.as_ref().map(|name| format!("{origin}/api/market/images/{name}"));
    let contact = &profile.contact;
    let mut links = Vec::new();
    if !contact.x.is_empty() {
        links.push(json!({ "kind": "x", "handle": contact.x, "url": format!("https://x.com/{}", contact.x) }));
    }
    if !contact.telegram.is_empty() {
        links.push(json!({ "kind": "telegram", "handle": contact.telegram, "url": format!("https://t.me/{}", contact.telegram) }));
    }
    if !contact.discord.is_empty() {
        links.push(json!({ "kind": "discord", "handle": contact.discord, "url": null }));
    }
    json!({
        "id": profile.id,
        "name": profile.name,
        "picture": profile.picture,
        "wallet_name": profile.wallet_name,
        "bio": profile.bio,
        "picture_url": image(&profile.picture),
        "banner_url": image(&profile.banner),
        "profile_url": format!("{origin}/u/{}/", profile.name),
        "links": links,
    })
}

#[derive(Deserialize)]
struct Lookup {
    addresses: Vec<String>,
}

/// Public profiles for the verified wallets among up to 100 addresses, by
/// address. Any website may ask, from a visitor's browser.
async fn lookup_wallets(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<Lookup>) -> Answer {
    let viewer = app.signed_in(&headers).ok();
    if request.addresses.len() > crate::proofs::MAX_LOOKUP {
        return Err(Failure::Refused(format!("at most {} addresses at a time", crate::proofs::MAX_LOOKUP)));
    }
    let found = app.reading()?.wallet_profiles(&request.addresses, viewer)?;
    let profiles: serde_json::Map<String, serde_json::Value> = {
        let store = app.reading()?;
        found
            .into_iter()
            .map(|(address, profile)| {
                let badges = store.badges(profile.id).unwrap_or_default();
                let look = store.look(profile.id).unwrap_or(serde_json::Value::Null);
                let mut shown = public_wallet_profile(app.origin(), profile);
                shown["badges"] = json!(badges);
                shown["look"] = look;
                (address, shown)
            })
            .collect()
    };
    // The explorer's nicknames, for the wallets without a profile.
    let orien: Vec<String> = request
        .addresses
        .iter()
        .filter(|a| a.len() == 64 && a.bytes().all(|b| b.is_ascii_hexdigit()) && !profiles.contains_key(a.as_str()))
        .cloned()
        .collect();
    let nicknames = app.reading()?.nicknames(&orien).unwrap_or_default();
    Ok(([(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")], Json(json!({ "profiles": profiles, "nicknames": nicknames }))).into_response())
}

/// A wallet's vault: sealed bytes, base64.
async fn read_vault(State(app): State<Arc<App>>, Path(id): Path<String>) -> Answer {
    let found = app.reading()?.vault(&id).map_err(refused)?.ok_or(Failure::NotFound)?;
    // Started by a picture, not yet written: nothing to give.
    if found.0.is_empty() {
        return Err(Failure::NotFound);
    }
    use base64::Engine;
    let blob = base64::engine::general_purpose::STANDARD.encode(&found.0);
    Ok(Json(json!({ "blob": blob, "updated": found.1 })).into_response())
}

#[derive(Deserialize)]
struct VaultWrite {
    token: String,
    blob: String,
}

/// Counts a vault about to be started, if `id` is a new one.
fn count_new_vault(app: &App, headers: &HeaderMap, id: &str) -> Result<(), Failure> {
    if app.store().vault(id).map_err(refused)?.is_none() && !app.quotas.vaults.take(&crate::quota::visitor(headers)) {
        return Err(Failure::Refused("too many new vaults for now; try again tomorrow".into()));
    }
    Ok(())
}

async fn write_vault(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>, Json(body): Json<VaultWrite>) -> Answer {
    use base64::Engine;
    let blob = base64::engine::general_purpose::STANDARD
        .decode(body.blob.as_bytes())
        .map_err(|_| Failure::Refused("the vault's contents are not base64".into()))?;
    count_new_vault(&app, &headers, &id)?;
    app.store().put_vault(&id, &body.token, &blob).map_err(refused)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

#[derive(Deserialize)]
struct VaultToken {
    token: String,
}

/// A sealed picture beside a wallet's vault, base64: for its token's holder.
async fn read_vault_picture(
    State(app): State<Arc<App>>,
    Path((id, picture)): Path<(String, String)>,
    Query(given): Query<VaultToken>,
) -> Answer {
    let found = app.store().vault_picture(&id, &given.token, &picture).map_err(refused)?.ok_or(Failure::NotFound)?;
    use base64::Engine;
    Ok(Json(json!({ "blob": base64::engine::general_purpose::STANDARD.encode(&found) })).into_response())
}

async fn write_vault_picture(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path((id, picture)): Path<(String, String)>,
    Json(body): Json<VaultWrite>,
) -> Answer {
    use base64::Engine;
    let blob = base64::engine::general_purpose::STANDARD
        .decode(body.blob.as_bytes())
        .map_err(|_| Failure::Refused("the picture is not base64".into()))?;
    count_new_vault(&app, &headers, &id)?;
    if !app.quotas.vault_pictures.take(&crate::quota::visitor(&headers)) {
        return Err(Failure::Refused("too many pictures kept for now; try again tomorrow".into()));
    }
    app.store().put_vault_picture(&id, &body.token, &picture, &blob).map_err(refused)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn delete_vault_picture(
    State(app): State<Arc<App>>,
    Path((id, picture)): Path<(String, String)>,
    Json(body): Json<VaultToken>,
) -> Answer {
    let gone = app.store().delete_vault_picture(&id, &body.token, &picture).map_err(refused)?;
    Ok(Json(json!({ "deleted": gone })).into_response())
}

#[derive(Deserialize)]
struct ProfileText {
    name: String,
    #[serde(default)]
    bio: String,
    #[serde(default)]
    contact: store::Contact,
    /// Who may message the account; left as it is when absent (older apps).
    #[serde(default)]
    messages_from: Option<String>,
}

async fn edit_profile(State(app): State<Arc<App>>, headers: HeaderMap, Json(request): Json<ProfileText>) -> Answer {
    let id = app.signed_in(&headers)?;
    let (name, bio) = store::profile_text(&request.name, &request.bio).map_err(refused)?;
    let contact = request.contact.checked().map_err(refused)?;
    if let Some(choice) = &request.messages_from
        && !store::MESSAGES_FROM.contains(&choice.as_str())
    {
        return Err(Failure::Refused("who can message you is everyone, talked or nobody".into()));
    }
    // The usernames are public too, so they are read with the bio.
    let handles = format!("{bio}\n\nTelegram: {}\nX: {}\nDiscord: {}", contact.telegram, contact.x, contact.discord);
    let n = name.clone();
    screened(&app, "profile", move |s| s.profile(&n, &handles)).await?;
    let account = {
        let store = app.store();
        if let Some(choice) = &request.messages_from {
            store.set_messages_from(id, choice).map_err(refused)?;
        }
        store.set_profile(id, &name, &bio, &contact).map_err(refused)?
    };
    Ok(Json(json!({ "account": account })).into_response())
}

/// A new profile picture, sent as the request's whole body.
async fn set_picture(State(app): State<Arc<App>>, headers: HeaderMap, body: axum::body::Bytes) -> Answer {
    let id = app.signed_in(&headers)?;
    app.quotas.picture(id).map_err(refused)?;
    let jpeg = tokio::task::spawn_blocking(move || images::profile_picture(&body))
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(refused)?;
    let checked = jpeg.clone();
    screened(&app, "picture", move |s| s.picture(&checked)).await?;
    let name = app.images.save(&jpeg)?;
    let old = app.store().set_picture(id, &name)?;
    if let Some(old) = old {
        app.images.remove(&old);
    }
    let account = app.store().account(id)?.ok_or(Failure::SignIn)?;
    Ok(Json(json!({ "account": account })).into_response())
}

/// A new banner for the profile, sent as the request's whole body. Checked
/// like a profile picture.
async fn set_banner(State(app): State<Arc<App>>, headers: HeaderMap, body: axum::body::Bytes) -> Answer {
    let id = app.signed_in(&headers)?;
    app.quotas.picture(id).map_err(refused)?;
    let jpeg = tokio::task::spawn_blocking(move || images::banner(&body))
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(refused)?;
    let checked = jpeg.clone();
    screened(&app, "picture", move |s| s.picture(&checked)).await?;
    let name = app.images.save(&jpeg)?;
    if let Some(old) = app.store().set_banner(id, Some(&name))? {
        app.images.remove(&old);
    }
    let account = app.store().account(id)?.ok_or(Failure::SignIn)?;
    Ok(Json(json!({ "account": account })).into_response())
}

async fn remove_banner(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let id = app.signed_in(&headers)?;
    if let Some(old) = app.store().set_banner(id, None)? {
        app.images.remove(&old);
    }
    let account = app.store().account(id)?.ok_or(Failure::SignIn)?;
    Ok(Json(json!({ "account": account })).into_response())
}

/// A new picture for a listing, sent as the request's whole body.
async fn add_listing_picture(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, body: axum::body::Bytes) -> Answer {
    let seller = app.signed_in(&headers)?;
    let listing = app.store().listing(id)?.filter(|l| l.seller == seller).ok_or(Failure::NotFound)?;
    if listing.pictures.len() as i64 >= store::MAX_LISTING_PICTURES {
        return Err(Failure::Refused(format!("a listing has at most {} pictures", store::MAX_LISTING_PICTURES)));
    }
    app.quotas.picture(seller).map_err(refused)?;
    let jpeg = tokio::task::spawn_blocking(move || images::listing_picture(&body))
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(refused)?;
    let (checked, title) = (jpeg.clone(), listing.title.clone());
    screened(&app, "picture", move |s| s.listing_picture(&checked, &title)).await?;
    let name = app.images.save(&jpeg)?;
    if let Err(error) = app.store().add_listing_picture(seller, id, &name) {
        app.images.remove(&name);
        return Err(refused(error));
    }
    let listing = app.store().listing(id)?.ok_or(Failure::NotFound)?;
    Ok(Json(json!({ "listing": listing })).into_response())
}

async fn remove_listing_picture(State(app): State<Arc<App>>, headers: HeaderMap, Path((id, name)): Path<(i64, String)>) -> Answer {
    let seller = app.signed_in(&headers)?;
    app.store().remove_listing_picture(seller, id, &name).map_err(refused)?;
    app.images.remove(&name);
    let listing = app.store().listing(id)?.ok_or(Failure::NotFound)?;
    Ok(Json(json!({ "listing": listing })).into_response())
}

async fn make_cover(State(app): State<Arc<App>>, headers: HeaderMap, Path((id, name)): Path<(i64, String)>) -> Answer {
    let seller = app.signed_in(&headers)?;
    app.store().make_cover(seller, id, &name).map_err(refused)?;
    let listing = app.store().listing(id)?.ok_or(Failure::NotFound)?;
    Ok(Json(json!({ "listing": listing })).into_response())
}

/// A seller's public profile: who they are and what they offer.
async fn profile(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    let viewer = app.signed_in(&headers).ok();
    let store = app.reading()?;
    // A block either way makes them nobody to each other, as for an unknown name.
    if store.is_suspended(id)? || viewer.is_some_and(|v| store.blocked_either(id, v).unwrap_or(false)) {
        return Err(Failure::NotFound);
    }
    let account = store.account(id)?.ok_or(Failure::NotFound)?;
    let listings = store.open_listings_of(id)?;
    let swaps_done = store.swaps_done(id)?;
    let wallets = store.verified_wallets(id)?;
    let mining = app.community().stats_of(id);
    let mut answer = json!({ "account": account, "listings": listings, "swaps_done": swaps_done, "wallets": wallets, "mining": mining });
    answer["account"]["look"] = store.look(id)?;
    answer["account"]["passportPages"] = store.passport_pages(id)?;
    if let Some((cover, stamp)) = store.passport_front(id)? {
        answer["account"]["passportCover"] = json!(cover);
        if let Some(stamp) = stamp {
            answer["account"]["passportStamp"] = stamp;
        }
    }
    if let Some((collection, n)) = store.featured_collectable(id, crate::store::now())? {
        answer["featured"] = json!({ "collection": collection, "n": n });
    }
    let owned = store.owned_collectables(id, crate::store::now())?;
    if !owned.is_empty() {
        answer["collectables"] = json!(owned.iter().map(|(c, n)| json!({ "collection": c, "n": n })).collect::<Vec<_>>());
    }
    // Signed in: whether you've blocked this person.
    if let Some(viewer) = viewer {
        answer["blocked"] = json!(store.blocked_by(viewer, id)?);
        // Whether a Message button would work: their choice, blocks, yourself.
        answer["takes_messages"] = json!(store.takes_messages(viewer, id)?);
    }
    Ok(Json(answer).into_response())
}

/// A profile by its name, as /u/NAME shows it.
async fn user(State(app): State<Arc<App>>, headers: HeaderMap, Path(name): Path<String>) -> Answer {
    let id = app.reading()?.account_by_name(&name)?.ok_or(Failure::NotFound)?;
    profile(State(app), headers, Path(id)).await
}

/// The people the signed-in account has blocked, most recent first.
async fn my_blocks(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let account = app.signed_in(&headers)?;
    let blocked = app.store().blocked_list(account)?;
    Ok(Json(json!({ "blocked": blocked })).into_response())
}

/// Blocks or unblocks a person, everywhere, for the signed-in account.
async fn block_account(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(request): Json<Block>) -> Answer {
    let account = app.signed_in(&headers)?;
    app.store().block_account(account, id, request.block).map_err(refused)?;
    Ok(Json(json!({ "blocked": request.block })).into_response())
}

async fn picture(State(app): State<Arc<App>>, Path(name): Path<String>) -> Answer {
    let bytes = app.images.read(&name).ok_or(Failure::NotFound)?;
    let kind = if name.ends_with(".gif") { "image/gif" } else { "image/jpeg" };
    // Names are never reused, so a picture can be kept for good.
    Ok((
        [(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "public, max-age=31536000, immutable")],
        bytes,
    )
        .into_response())
}

#[derive(Deserialize)]
struct Browse {
    category: Option<String>,
    q: Option<String>,
    #[serde(default)]
    offset: u32,
}

/// Listings a page shows at a time.
const PAGE: u32 = 30;

async fn browse(State(app): State<Arc<App>>, headers: HeaderMap, Query(query): Query<Browse>) -> Answer {
    let category = query.category.as_deref().filter(|c| !c.is_empty());
    let viewer = app.signed_in(&headers).ok();
    let listings = app.store().browse_for(viewer, category, query.q.as_deref(), PAGE, query.offset)?;
    let more = listings.len() as u32 == PAGE;
    Ok(Json(json!({ "listings": listings, "more": more })).into_response())
}

/// One listing. A closed one is shown only to its seller.
async fn listing(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    let viewer = app.signed_in(&headers).ok();
    let store = app.store();
    let listing = store.listing(id)?.ok_or(Failure::NotFound)?;
    if !listing.open && viewer != Some(listing.seller) {
        return Err(Failure::NotFound);
    }
    if let Some(viewer) = viewer
        && store.blocked_either(listing.seller, viewer)?
    {
        return Err(Failure::NotFound);
    }
    let seller = store.account(listing.seller)?.ok_or(Failure::NotFound)?;
    let mine = viewer == Some(listing.seller);
    Ok(Json(json!({ "listing": listing, "seller": seller, "mine": mine, "signed_in": viewer.is_some() })).into_response())
}

async fn post_listing(State(app): State<Arc<App>>, headers: HeaderMap, Json(draft): Json<Draft>) -> Answer {
    let seller = app.signed_in(&headers)?;
    let draft = screened_listing(&app, draft).await?;
    let listing = app.store().post(seller, &draft).map_err(refused)?;
    Ok((StatusCode::CREATED, Json(json!({ "listing": listing }))).into_response())
}

async fn edit_listing(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(draft): Json<Draft>,
) -> Answer {
    let seller = app.signed_in(&headers)?;
    let draft = screened_listing(&app, draft).await?;
    let listing = app.store().edit(seller, id, &draft).map_err(refused)?;
    Ok(Json(json!({ "listing": listing })).into_response())
}

#[derive(Deserialize)]
struct Open {
    open: bool,
}

async fn open_listing(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(request): Json<Open>,
) -> Answer {
    let seller = app.signed_in(&headers)?;
    app.store().set_open(seller, id, request.open).map_err(refused)?;
    Ok(Json(json!({})).into_response())
}

impl App {
    /// A step after a take (or reserve) is stored: its failure is logged and
    /// never answered as an error, which the wallet would read as a refusal.
    fn after_take<T>(&self, id: i64, what: &str, step: anyhow::Result<T>) -> Option<T> {
        let step = if self.fail_after_take.load(std::sync::atomic::Ordering::Relaxed) {
            Err(anyhow::anyhow!("failing for tests"))
        } else {
            step
        };
        match step {
            Ok(value) => Some(value),
            Err(e) => {
                eprintln!("swap #{id}: stored, but cannot read {what}: {e:#}");
                None
            }
        }
    }

    /// For tests: makes every lookup after a take is stored fail.
    #[doc(hidden)]
    pub fn fail_lookups_after_take_for_tests(&self, on: bool) {
        self.fail_after_take.store(on, std::sync::atomic::Ordering::Relaxed);
    }

    /// For tests: a fresh sign-in code for `email`, as if it had been sent.
    #[doc(hidden)]
    pub fn code_for_tests(&self, email: &str) -> String {
        let store = lock_store(&self.store);
        store.forget_codes_for_tests();
        store.issue_code(email, "tests").unwrap().unwrap()
    }

    /// For tests: a code after the last, as if its minute had passed, with
    /// the day's counts kept.
    #[doc(hidden)]
    pub fn another_code_for_tests(&self, email: &str) -> String {
        let store = lock_store(&self.store);
        store.db.execute("DELETE FROM codes WHERE email = ?1", [email]).unwrap();
        store.issue_code(email, "tests").unwrap().unwrap()
    }
}

/// For tests: signs an account in without a passkey.
#[doc(hidden)]
/// For tests: a signed-in account with no wallet yet.
#[doc(hidden)]
/// For tests: reads or changes the store directly.
#[doc(hidden)]
pub fn store_for_tests<T>(app: &App, work: impl FnOnce(&Store) -> T) -> T {
    work(&app.store())
}

pub fn sign_in_without_wallet_for_tests(app: &App, name: &str) -> String {
    let store = app.store();
    let account = store.create_account(name, &hex::encode(rand_bytes())).unwrap();
    store.start_session(account.id).unwrap()
}

pub fn sign_in_for_tests(app: &App, name: &str) -> String {
    let store = app.store();
    let account = store.create_account(name, &hex::encode(rand_bytes())).unwrap();
    // A verified wallet of its own and a way to be reached, so it can post listings.
    let wallet = hex::encode(rand_bytes()).repeat(2);
    store.set_wallet(account.id, &wallet).unwrap();
    store.start_proof(account.id, Some(&wallet), 0, "to").unwrap();
    store.mark_proven(account.id, &wallet).unwrap();
    let reach = store::Contact { discord: name.to_lowercase().replace(' ', "_"), ..Default::default() };
    store.set_profile(account.id, name, "", &reach).unwrap();
    store.start_session(account.id).unwrap()
}

/// Sixteen random bytes, for tests.
fn rand_bytes() -> [u8; 16] {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("the system makes random numbers");
    bytes
}

#[cfg(test)]
mod closed_tests {
    use super::*;

    fn temp(name: &str, text: Option<&str>) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("orien-closed-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        if let Some(text) = text {
            std::fs::write(&path, text).unwrap();
        }
        path
    }

    #[test]
    fn no_file_means_open_for_everyone() {
        let path = temp("none", None);
        assert!(exchange_gate(&path, || None).is_ok());
        assert!(exchange_gate(&path, || Some((5, "anyone".into()))).is_ok());
    }

    #[test]
    fn an_empty_file_closes_it_for_everyone() {
        let path = temp("empty", Some(""));
        assert!(exchange_gate(&path, || Some((5, "anyone".into()))).is_err());
        assert!(exchange_gate(&path, || None).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn listed_accounts_get_through_by_number_or_name_and_others_do_not() {
        let path = temp("list", Some("# testers\n42\n  Alice  # the founder\n\nbob\n"));
        assert!(exchange_gate(&path, || Some((42, "x".into()))).is_ok());
        assert!(exchange_gate(&path, || Some((7, "alice".into()))).is_ok());
        assert!(exchange_gate(&path, || Some((8, "BOB".into()))).is_ok());
        assert!(exchange_gate(&path, || Some((43, "carol".into()))).is_err());
        // Part of a name or a number is not enough, and nobody signed in is refused.
        assert!(exchange_gate(&path, || Some((4, "ali".into()))).is_err());
        assert!(exchange_gate(&path, || Some((2, "x".into()))).is_err());
        assert!(exchange_gate(&path, || None).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_file_that_cannot_be_read_keeps_it_closed() {
        // A directory where the file should be: reading it fails, so nobody gets in.
        let dir = std::env::temp_dir().join(format!("orien-closed-{}-dir", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(exchange_gate(&dir, || Some((1, "anyone".into()))).is_err());
        let _ = std::fs::remove_dir(&dir);
    }
}

#[cfg(test)]
mod store_lock_tests {
    use super::*;

    #[test]
    fn a_panic_halfway_through_a_change_leaves_the_store_working_and_unchanged() {
        let store = Mutex::new(Store::in_memory().unwrap());
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let store = lock_store(&store);
            store.db.execute("BEGIN IMMEDIATE", []).unwrap();
            store.create_account("Maya", "maya").unwrap();
            panic!("halfway");
        }));
        assert!(panicked.is_err() && store.is_poisoned());
        assert!(lock_store(&store).account_by_name("Maya").unwrap().is_none(), "undone");
        assert!(!store.is_poisoned() && lock_store(&store).db.is_autocommit());
        let kept = lock_store(&store).create_account("Maya", "maya").unwrap().id;
        assert_eq!(lock_store(&store).account_by_name("Maya").unwrap(), Some(kept));
    }
}
