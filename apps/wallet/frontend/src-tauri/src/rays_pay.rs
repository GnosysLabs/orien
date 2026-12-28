//! An app asks the person using it to pay in Rays (`window.orien.pay` with
//! currency "RAYS"). The Rays go to the app's developer, on Orien Network.
//!
//! The wallet's own window asks (desktop/AppPay.svelte) and only its yes
//! pays. The page's words are checked again here, and the Market moves the
//! Rays (crates/market/src/app_rays.rs): each question has one key, and the
//! Market never takes the same key twice, so asking again after a lost answer
//! can't pay twice.
//!
//! An app is never told a balance. When there aren't enough Rays the question
//! still comes up, with no way to pay, so an app can't find a balance out by
//! asking for one amount after another unseen.
//!
//! Payments in ORN are asked in the same window, from the same list of
//! questions (orn_pay.rs).
use crate::messages::Network;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

const MOST: u64 = 1000;
const LONGEST: usize = 120;
/// How long the person has to answer.
pub(crate) const ANSWER: Duration = Duration::from_secs(600);
/// How often a question looks whether it still stands.
const LOOK: Duration = Duration::from_millis(250);

const SIGN_IN: &str = "Sign in to Orien Network in Orien Wallet to pay with Rays.";
const NOT_REACHED: &str = "Orien Network didn't answer, so nothing was paid. Try again.";
pub(crate) const ALREADY: &str = "This app is already asking for a payment.";
pub(crate) const SAID_NO: &str = "You chose not to pay.";
const NO_ANSWER: &str = "Nobody answered in Orien Wallet, so nothing was paid.";
pub(crate) const ENDED: &str = "The payment was stopped, and nothing was paid. Try again.";
pub(crate) const NOT_DONE: &str = "The payment didn't go through. Nothing was paid.";
const UNSURE: &str = "Orien Network didn't confirm the payment. Look at your Rays activity in Orien Wallet before you pay again.";

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// What the app asks for, checked.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    rays: u64,
    item: String,
    order: String,
}

impl Asked {
    pub fn read(asked: &Value) -> Result<Asked, String> {
        let line = |name: &str| match &asked[name] {
            Value::Null => Some(String::new()),
            Value::String(text) if text.chars().count() <= LONGEST && !text.chars().any(char::is_control) => Some(text.trim().to_string()),
            _ => None,
        };
        if !asked["to"].is_null() || !asked["nonce"].is_null() {
            return Err("A payment in Rays goes to the app's developer, with no to and no nonce.".into());
        }
        let rays = asked["amount"]
            .as_str()
            .filter(|text| !text.is_empty() && text.len() <= 4 && !text.starts_with('0') && text.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|text| text.parse().ok())
            .filter(|rays| (1..=MOST).contains(rays))
            .ok_or("pay needs a whole number of Rays, from 1 to 1000.")?;
        let item = line("memo").filter(|item| !item.is_empty()).ok_or("A payment in Rays needs a memo: what it's for, up to 120 characters, on one line.")?;
        let order = line("order").ok_or("An order is up to 120 characters, on one line.")?;
        Ok(Asked { rays, item, order })
    }
}

/// The app as the question shows it.
#[derive(Clone, Serialize)]
pub struct AppShown {
    pub name: String,
    pub icon: Option<String>,
}

/// Why the person can't pay this, if they can't.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Short {
    Rays,
    Today,
    Orn,
}

/// A question as the window shows it.
#[derive(Clone, Serialize)]
pub struct Shown {
    pub(crate) id: u64,
    pub(crate) app: AppShown,
    pub(crate) item: String,
    pub(crate) short: Option<Short>,
    #[serde(flatten)]
    pub(crate) pays: Pays,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Pays {
    Rays {
        rays: u64,
        /// `{ name, picture }` of who gets the Rays, or null.
        developer: Value,
        balance: f64,
        /// Nothing moves: the developer trying their own app.
        test: bool,
    },
    Orn(crate::orn_pay::OrnShown),
}

struct Question {
    shown: Shown,
    reply: mpsc::SyncSender<bool>,
}

static NEXT: AtomicU64 = AtomicU64::new(1);
static QUESTIONS: Mutex<BTreeMap<u64, Question>> = Mutex::new(BTreeMap::new());
static ASKED: Condvar = Condvar::new();

/// The apps with a payment under way, by window: one each.
static BUSY: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

pub(crate) struct Turn(String);

impl Turn {
    pub(crate) fn take(window: &str) -> Result<Turn, String> {
        if lock(&BUSY).insert(window.into()) { Ok(Turn(window.into())) } else { Err(ALREADY.into()) }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        lock(&BUSY).remove(&self.0);
    }
}

/// A question put to the window, there until this is dropped.
pub(crate) struct Put {
    id: u64,
    payable: bool,
    answer: mpsc::Receiver<bool>,
}

impl Put {
    pub(crate) fn new(mut shown: Shown) -> Put {
        let (reply, answer) = mpsc::sync_channel(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        shown.id = id;
        let payable = shown.short.is_none();
        lock(&QUESTIONS).insert(id, Question { shown, reply });
        ASKED.notify_all();
        Put { id, payable, answer }
    }

    /// Waits for the answer, for as long as `stands` says the question still
    /// means something. Ok(false) is a no.
    pub(crate) fn wait(&self, patience: Duration, stands: impl Fn() -> bool) -> Result<bool, &'static str> {
        let until = Instant::now() + patience;
        let answered = loop {
            match self.answer.recv_timeout(LOOK) {
                // Never a yes to what can't be paid, whatever the window says.
                Ok(yes) => break Ok(yes && self.payable),
                Err(mpsc::RecvTimeoutError::Disconnected) => break Err(ENDED),
                Err(mpsc::RecvTimeoutError::Timeout) if !stands() => break Err(ENDED),
                Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() >= until => break Err(NO_ANSWER),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        };
        // A yes in the last moment still has to mean something.
        if answered == Ok(true) && !stands() { Err(ENDED) } else { answered }
    }
}

impl Drop for Put {
    fn drop(&mut self) {
        lock(&QUESTIONS).remove(&self.id);
    }
}

/// Puts a question to the window and waits for its answer.
fn ask(shown: Shown, patience: Duration, stands: impl Fn() -> bool) -> Result<bool, &'static str> {
    Put::new(shown).wait(patience, stands)
}

fn next_question(after: u64, wait: Duration) -> Option<Shown> {
    let none = |questions: &mut BTreeMap<u64, Question>| questions.range(after.saturating_add(1)..).next().is_none();
    let (questions, _) = ASKED.wait_timeout_while(lock(&QUESTIONS), wait, none).unwrap_or_else(|poisoned| poisoned.into_inner());
    questions.range(after.saturating_add(1)..).next().map(|(_, question)| question.shown.clone())
}

/// The oldest question after `after`, if one comes within a short wait. The
/// window asks again and again, as for `prompt::password_prompt`.
#[tauri::command]
pub async fn rays_ask(after: u64) -> Option<Shown> {
    tauri::async_runtime::spawn_blocking(move || next_question(after, Duration::from_secs(25))).await.ok().flatten()
}

/// The questions still waiting, so the window can drop the others. ORN said
/// yes to stays until it's paid or has failed: the window says it's paying.
#[tauri::command]
pub fn rays_open() -> Vec<u64> {
    lock(&QUESTIONS).keys().copied().collect()
}

#[tauri::command]
pub fn rays_answer(id: u64, yes: bool) {
    let mut questions = lock(&QUESTIONS);
    let Some(question) = questions.get(&id) else { return };
    // Only the first answer is read.
    let _ = question.reply.try_send(yes);
    if !(yes && matches!(question.shown.pays, Pays::Orn(_))) {
        questions.remove(&id);
    }
}

// ---- The Market ----------------------------------------------------------------------------

/// How the Market answered.
#[derive(Debug, PartialEq)]
pub(crate) enum Heard {
    Yes(Value),
    /// It said no, in its own words: nothing was done.
    No(String),
    SignedOut,
    /// No answer, or none that says whether it was done.
    Nothing,
}

pub(crate) fn hear(answer: Result<ureq::Response, ureq::Error>) -> Heard {
    let read = |response: ureq::Response| serde_json::from_reader::<_, Value>(response.into_reader().take(1 << 20)).ok();
    match answer {
        Ok(response) if (200..300).contains(&response.status()) => read(response).map_or(Heard::Nothing, Heard::Yes),
        Err(ureq::Error::Status(401, _)) => Heard::SignedOut,
        Err(ureq::Error::Status(429, _)) => Heard::Nothing,
        Err(ureq::Error::Status(400..=499, response)) => {
            let said = read(response).and_then(|said| said["error"].as_str().map(str::to_string)).unwrap_or_default();
            Heard::No(said)
        }
        _ => Heard::Nothing,
    }
}

/// The Market's words for an app to show, on one line.
fn plain(said: &str) -> String {
    let said: String = said.chars().filter(|c| !c.is_control()).take(300).collect();
    if said.trim().is_empty() { "This app can't take Rays right now.".into() } else { said }
}

/// Pays once: the same key each time, so a lost answer is safe to ask about
/// again. Gives the receipt.
fn charge(mut send: impl FnMut() -> Heard, rays: u64, pause: Duration) -> Result<Value, &'static str> {
    // Whether an attempt went unanswered: it may have paid.
    let mut unsure = false;
    for attempt in 0..4 {
        if attempt > 0 {
            std::thread::sleep(pause * (1 << (attempt - 1)));
        }
        match send() {
            Heard::Yes(receipt) if receipt["id"].as_str().is_some_and(|id| !id.is_empty()) && receipt["rays"].as_u64() == Some(rays) => return Ok(receipt),
            // It knows this key first, so a no means it never paid. Its words
            // may say how many Rays are missing: not for the app.
            Heard::No(_) => return Err(NOT_DONE),
            Heard::SignedOut => return Err(if unsure { UNSURE } else { SIGN_IN }),
            Heard::Yes(_) | Heard::Nothing => unsure = true,
        }
    }
    Err(UNSURE)
}

struct Quote {
    developer: Value,
    balance: f64,
    test: bool,
    short: Option<Short>,
}

fn quote(network: &Network, id: &str) -> Result<Value, String> {
    match hear(network.request("GET", &format!("me/apps/{id}/rays")).call()) {
        Heard::Yes(quote) => Ok(quote),
        Heard::No(said) => Err(plain(&said)),
        Heard::SignedOut => Err(SIGN_IN.into()),
        Heard::Nothing => Err(NOT_REACHED.into()),
    }
}

fn read_quote(quote: &Value, rays: u64) -> Result<Quote, String> {
    if let Some(reason) = quote["reason"].as_str() {
        return Err(plain(reason));
    }
    let (Some(balance), Some(test), Some(left)) = (quote["balance"].as_f64(), quote["test"].as_bool(), quote["left_today"].as_i64()) else {
        return Err(NOT_REACHED.into());
    };
    let developer = quote["developer"].clone();
    // Never a payment to nobody.
    if !test && developer["name"].as_str().is_none() {
        return Err(plain(""));
    }
    let short = if test {
        None
    } else if balance < rays as f64 {
        Some(Short::Rays)
    } else if left < rays as i64 {
        Some(Short::Today)
    } else {
        None
    };
    Ok(Quote { developer, balance, test, short })
}

/// Asks the person to pay `asked` to the app `id`, open in `window`, and
/// pays. Blocks until it's settled: never on the main thread.
pub fn pay(app: &AppHandle, network: &Network, id: &str, window: &str, shown: AppShown, asked: Asked) -> Result<Value, String> {
    if !network.signed_in() {
        return Err(SIGN_IN.into());
    }
    let _turn = Turn::take(window)?;
    let generation = crate::session(app).generation;
    let stands = || {
        crate::session(app).check(generation).is_ok() && app.get_webview_window(window).is_some() && network.check_login(app).is_ok()
    };
    if !stands() {
        return Err(ENDED.into());
    }
    let Quote { developer, balance, test, short } = read_quote(&quote(network, id)?, asked.rays)?;
    if !stands() {
        return Err(ENDED.into());
    }
    crate::device::show(app);
    let answered = ask(
        Shown { id: 0, app: shown, item: asked.item.clone(), short, pays: Pays::Rays { rays: asked.rays, developer, balance, test } },
        ANSWER,
        stands,
    );
    // Back to the app, once the person has answered.
    if answered.is_ok() && let Some(window) = app.get_webview_window(window) {
        let _ = window.set_focus();
    }
    if !answered? {
        return Err(if short.is_some() { NOT_DONE } else { SAID_NO }.into());
    }
    let key = format!("{:016x}{:016x}", getrandom::u64().map_err(|_| NOT_DONE)?, getrandom::u64().map_err(|_| NOT_DONE)?);
    let body = json!({ "rays": asked.rays, "item": asked.item, "order": asked.order, "key": key, "test": test });
    let path = format!("me/apps/{id}/rays");
    let receipt = charge(|| hear(network.request("POST", &path).send_json(body.clone())), asked.rays, Duration::from_secs(1))?;
    let mut paid = told(&receipt);
    paid["currency"] = json!("RAYS");
    Ok(paid)
}

/// A receipt as `window.orien` gives it.
fn told(receipt: &Value) -> Value {
    json!({
        "id": receipt["id"],
        "amount": receipt["rays"].as_u64().unwrap_or(0).to_string(),
        "memo": receipt["item"],
        "order": receipt["order"],
        "test": receipt["test"].as_bool().unwrap_or(false),
        "at": receipt["at"],
    })
}

/// What the person has paid the app `id`, newest first.
pub fn payments(network: &Network, id: &str) -> Result<Value, String> {
    if !network.signed_in() {
        return Ok(json!({ "payments": [] }));
    }
    match hear(network.request("GET", &format!("me/apps/{id}/rays")).call()) {
        Heard::Yes(quote) => Ok(listed(&quote)),
        Heard::SignedOut => Ok(json!({ "payments": [] })),
        Heard::No(said) => Err(plain(&said)),
        Heard::Nothing => Err("Orien Network didn't answer. Try again.".into()),
    }
}

fn listed(quote: &Value) -> Value {
    let payments: Vec<Value> = quote["payments"].as_array().into_iter().flatten().map(told).collect();
    json!({ "payments": payments })
}

#[cfg(test)]
mod tests;
