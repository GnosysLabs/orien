//! Connect your AI: lets an AI app on this computer (Claude, Codex, Cursor…)
//! look after the person's Exchange orders, within what they allowed.
//!
//! An AI app starts this program with `--mcp <app>` (`stdio`), which speaks
//! the Model Context Protocol and passes each tool call to the running
//! wallet over `bridge`'s connection, which only this computer can make.
//! Everything is decided here, in the wallet, never by the AI:
//!
//! - Off until the person connects an app in Settings (`connect`).
//! - Trading is off, asked every time, or allowed. It is approved like a
//!   payment, for one wallet and with daily limits. The approval lives in
//!   memory only, so it ends when the wallet is closed.
//! - There is no tool that sends coins, shows recovery words, reads messages
//!   or Community, or changes these settings. Nothing another person wrote
//!   reaches the AI from here, so nobody can slip it instructions.
//! - Every change it made or was refused is written down, and Stop ends it
//!   all at once.
//!
//! docs/connect-your-ai.md has the whole design.
use crate::{alerts, device, exchange, exchange_cmd, money, payments};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Condvar, Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use tauri::AppHandle;
use zeroize::Zeroizing;

pub mod connect;
pub mod social;
pub mod stdio;

pub type Result<T> = std::result::Result<T, String>;

/// How far back the limits count.
const DAY: u64 = 24 * 60 * 60;
/// What the limits start at.
const FIRST_LIMITS: Spend = Spend { lamports: 200_000_000, orn: 1_000_000_000_000 };
/// Lines of the log kept, and shown.
const LOG_KEPT: usize = 500;
const LOG_SHOWN: usize = 100;
/// How long a call waits before it says it is still going. AI apps give up
/// on a call after a minute or so, and then may send it again.
const PATIENCE: Duration = Duration::from_secs(45);
/// How long the same change, asked again, gives what the first one came to.
const SAME: Duration = Duration::from_secs(120);
/// How long the person has to answer a question.
const ANSWER: Duration = Duration::from_secs(10 * 60);
/// Changes one computer's AI apps may have going at once.
const AT_ONCE: usize = 6;

// What the person reads in the log (features/exchange/engine.ts has the
// same sentences, so they are said in their language).
const SAID_NO: &str = "You didn’t allow it.";
const NO_ANSWER: &str = "You didn’t answer in time.";
const STOPPED: &str = "You pressed Stop.";
const TRADING_OFF: &str = "Trading was off.";
const WAITING: &str = "Trading was waiting for your approval.";
const OTHER_WALLET: &str = "Another wallet was open.";
const CLOSED: &str = "The wallet was locked or closed.";

/// What a tool needs from the person's permissions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// Reads only: any connected app may.
    Look,
    /// Places, changes or cancels orders.
    Trade,
    /// Reads what members wrote in Community.
    Community,
    /// Posts, replies, reacts or uploads there as the person.
    Post,
    /// A list of changes, each with its own need (`LIST`).
    Several,
}

/// One tool, as the AI is told about it.
pub struct Tool {
    pub name: &'static str,
    pub title: &'static str,
    /// What it does and how to use it, written for the AI.
    pub about: &'static str,
    /// The arguments' JSON Schema (an object).
    pub input: Value,
    pub needs: Need,
    /// Ends or removes something (cancel).
    pub undoes: bool,
}

/// Every tool, always in the same order.
pub fn tools() -> Vec<Tool> {
    let mut all = exchange_cmd::ai::tools();
    all.push(Tool {
        name: "check_action",
        title: "Check an action",
        about: "Says what became of a change that answered with status \"working\". Waits up to 45 seconds for it, so call it again if it is still working.",
        input: json!({"type":"object","properties":{"action":{"type":"integer","minimum":1,"description":"The action's number, from the answer that said \"working\"."}},"required":["action"],"additionalProperties":false}),
        needs: Need::Look,
        undoes: false,
    });
    all
}

/// Refuses arguments a tool doesn't have (a mistyped one must not be left
/// out in silence) and says which are missing.
fn check_args(tool: &Tool, args: &Value) -> Result<()> {
    let (name, empty) = (tool.name, Map::new());
    let given = args.as_object().ok_or_else(|| format!("{name} takes its arguments by name."))?;
    let fields = tool.input["properties"].as_object().unwrap_or(&empty);
    if let Some(odd) = given.keys().find(|key| !fields.contains_key(*key)) {
        let takes = if fields.is_empty() { "nothing".into() } else { fields.keys().map(String::as_str).collect::<Vec<_>>().join(", ") };
        return Err(format!("{name} has no \"{}\". It takes: {takes}.", odd.chars().take(40).collect::<String>()));
    }
    let missing = tool.input["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|key| given.get(*key).is_none_or(Value::is_null));
    missing.map_or(Ok(()), |key| Err(format!("{name} needs \"{key}\".")))
}

/// What a tool is about to do, or did: shown when the person is asked, and
/// kept in the log. The window writes the sentence, in the person's language.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Act {
    /// buy_order, sell_order, buy_now, sell_now, cancel or reprice; post,
    /// reply, quote, react, repost, delete_post, upload_video or edit_video.
    pub kind: String,
    /// Amounts as shown ("1,250.5").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orn: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sol: Option<String>,
    /// SOL for one ORN. For buy_now and sell_now, the worst price accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<String>,
    /// The price before a reprice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
    /// Which kind of order is repriced or cancelled: "buy" or "sell".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
    /// The words posted, or a video's title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Whose post it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pictures: Option<usize>,
    /// The pictures or the video taken from this computer: full paths.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

/// Coins an order puts at stake, in the smallest units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spend {
    #[serde(default)]
    pub lamports: u64,
    #[serde(default)]
    pub orn: u64,
}

impl Spend {
    fn plus(self, other: Spend) -> Spend {
        Spend { lamports: self.lamports.saturating_add(other.lamports), orn: self.orn.saturating_add(other.orn) }
    }
    fn less(self, other: Spend) -> Spend {
        Spend { lamports: self.lamports.saturating_sub(other.lamports), orn: self.orn.saturating_sub(other.orn) }
    }
    fn least(self, other: Spend) -> Spend {
        Spend { lamports: self.lamports.min(other.lamports), orn: self.orn.min(other.orn) }
    }
}

/// A change that was checked and is ready to be made, once allowed.
pub struct Plan {
    pub act: Act,
    /// What counts against the day's limits.
    pub spends: Spend,
    /// The order this one takes the place of, and what is left of it: what
    /// an AI put there no longer counts once it is gone.
    pub replaces: Option<(String, Spend)>,
    /// Makes it, and corrects `act` to what really happened.
    #[allow(clippy::type_complexity)]
    pub run: Box<dyn FnOnce(&Call, &mut Act) -> Result<Value> + Send>,
}

/// Why a change isn't made. `say` is for the AI; with `log`, the person
/// finds what was tried in the log, and why not.
#[derive(Debug)]
pub struct Refused {
    pub say: String,
    pub log: Option<(Act, String)>,
}

impl From<String> for Refused {
    fn from(say: String) -> Refused {
        Refused { say, log: None }
    }
}

impl From<&str> for Refused {
    fn from(say: &str) -> Refused {
        say.to_string().into()
    }
}

// ---- What is kept -----------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Leave {
    #[default]
    Off,
    Ask,
    On,
}

/// An app the person connected.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Connected {
    /// blake3 of its key; the key itself is only in `ai-keys/<app>`.
    key: String,
    /// When it last asked anything (seconds), and the name it gave itself.
    seen: Option<u64>,
    client: String,
}

/// `ai.json`: what the person set.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    running: bool,
    trade: Leave,
    limits: Spend,
    /// The wallet trading was last approved for.
    wallet: Option<String>,
    apps: BTreeMap<String, Connected>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { running: true, trade: Leave::Off, limits: FIRST_LIMITS, wallet: None, apps: BTreeMap::new() }
    }
}

/// A line of the log.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Done {
    at: u64,
    /// The app's id.
    app: String,
    act: Act,
    ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    why: Option<String>,
}

/// What an AI's order counts towards the limits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Counted {
    /// When it was placed, or last seen still open: an order counts for as
    /// long as it is open and for a day after, so no 24 hours ever see more
    /// than the limit spent.
    at: u64,
    /// The order's id, as the Exchange has it.
    pub order: String,
    pub spend: Spend,
    /// It may still come to less than this.
    open: bool,
    /// Joined to an order the person placed by hand: what is left of that
    /// order says nothing of this part.
    #[serde(default)]
    shared: bool,
}

/// What became of an order an AI placed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Became {
    /// Still open or going on.
    Open,
    /// Over: this much was spent or sold.
    Ended(Spend),
    /// Can't be told now.
    Unknown,
}

/// `ai-log.json`: what was done, and what counts towards the limits.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Record {
    log: VecDeque<Done>,
    counted: Vec<Counted>,
}

/// The person's approval to trade, in memory only.
struct Approval {
    owner: String,
    password: Option<Zeroizing<String>>,
    trade: Leave,
    /// As approved: what the file says never raises them.
    limits: Spend,
}

struct Desk {
    root: PathBuf,
    settings: Settings,
    record: Record,
    approval: Option<Approval>,
    /// What changes now being made may spend, by action.
    held: BTreeMap<u64, Spend>,
}

static DESK: Mutex<Option<Desk>> = Mutex::new(None);

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Runs `work` with what is kept, read from disk the first time.
fn with_desk<T>(app: &AppHandle, work: impl FnOnce(&mut Desk) -> T) -> Result<T> {
    let mut desk = lock(&DESK);
    if desk.is_none() {
        *desk = Some(Desk::open(device::root(app).map_err(str::to_string)?));
    }
    desk.as_mut().map(work).ok_or_else(|| "profile".into())
}

fn read_file<T: serde::de::DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(raw) = std::fs::read(path) else { return T::default() };
    serde_json::from_slice(&raw).unwrap_or_else(|_| {
        // Kept for a look, never written over: starting afresh connects no
        // app and allows no trade.
        let _ = std::fs::rename(path, path.with_extension("unreadable"));
        T::default()
    })
}

fn write_file(path: &Path, value: &impl Serialize) -> Result<()> {
    serde_json::to_vec_pretty(value)
        .ok()
        .and_then(|raw| orien_net::store::write_replacing(path, &raw, true).ok())
        .ok_or_else(|| "Orien Wallet couldn't save that. Try again.".to_string())
}

impl Desk {
    fn open(root: PathBuf) -> Desk {
        let settings = read_file(&root.join("ai.json"));
        let record = read_file(&root.join("ai-log.json"));
        Desk { root, settings, record, approval: None, held: BTreeMap::new() }
    }

    fn save_settings(&self) -> Result<()> {
        write_file(&self.root.join("ai.json"), &self.settings)
    }

    fn save_record(&self) {
        // Not saved: what is in memory still holds until the wallet closes.
        let _ = write_file(&self.root.join("ai-log.json"), &self.record);
    }

    fn key_file(&self, id: &str) -> PathBuf {
        self.root.join("ai-keys").join(id)
    }

    /// Makes a key for an app. A new one each time: an old copy stops working.
    fn connect(&mut self, id: &str) -> Result<()> {
        let mut key = [0u8; 32];
        getrandom::fill(&mut key).map_err(|_| "Orien Wallet couldn't save that. Try again.".to_string())?;
        let key = hex::encode(key);
        let file = self.key_file(id);
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        orien_net::store::write_replacing(&file, key.as_bytes(), true).map_err(|_| "Orien Wallet couldn't save that. Try again.".to_string())?;
        if self.settings.apps.is_empty() {
            self.settings.running = true;
        }
        self.settings.apps.insert(id.into(), Connected { key: fingerprint(&key), ..Default::default() });
        self.save_settings()
    }

    /// Ends an app's access at once. With none left, trading is off again,
    /// so the next one starts from the beginning.
    fn disconnect(&mut self, id: &str) -> Result<()> {
        let _ = std::fs::remove_file(self.key_file(id));
        self.settings.apps.remove(id);
        if self.settings.apps.is_empty() {
            self.approval = None;
            self.settings.trade = Leave::Off;
        }
        self.save_settings()
    }

    fn knows(&self, id: &str, key: &str) -> bool {
        self.settings.apps.get(id).is_some_and(|app| !app.key.is_empty() && app.key == fingerprint(key))
    }

    fn seen(&mut self, id: &str, client: &str, now: u64) {
        let Some(app) = self.settings.apps.get_mut(id) else { return };
        // Written once a minute at most.
        let old = app.seen.is_none_or(|at| now.saturating_sub(at) >= 60) || (!client.is_empty() && app.client != client);
        app.seen = Some(now);
        if !client.is_empty() {
            app.client = client.into();
        }
        if old {
            let _ = self.save_settings();
        }
    }

    /// Whether an AI may trade with wallet `owner` now, and whether it has to
    /// ask; or why not, for the person and for the AI.
    fn may_trade(&self, owner: &str) -> std::result::Result<Leave, (&'static str, &'static str)> {
        if !self.settings.running {
            return Err((STOPPED, STOPPED_SAY));
        }
        if self.settings.trade == Leave::Off {
            return Err((TRADING_OFF, "Trading is off for AI apps. The person can turn it on in Orien Wallet: Settings, Connect your AI."));
        }
        match &self.approval {
            None => Err((WAITING, "Trading waits for the person's approval, which ends when Orien Wallet is closed. They can give it in Orien Wallet: Settings, Connect your AI, Approve.")),
            Some(approval) if approval.owner != owner => {
                Err((OTHER_WALLET, "Trading is allowed for another of the person's wallets than the one that is open. Ask them to open that wallet, or to allow trading for this one in Settings, Connect your AI."))
            }
            Some(approval) => Ok(approval.trade),
        }
    }

    /// Brings the orders that count up to date, and drops those over for a day.
    fn recount(&mut self, now: u64, became: impl Fn(&Counted) -> Became) {
        let mut ended = false;
        for one in self.record.counted.iter_mut().filter(|one| one.open) {
            match became(one) {
                Became::Open => one.at = now,
                Became::Ended(spend) => {
                    one.spend = one.spend.least(spend);
                    one.open = false;
                    one.at = now;
                    ended = true;
                }
                Became::Unknown => {}
            }
        }
        let before = self.record.counted.len();
        self.record.counted.retain(|one| one.spend != Spend::default() && now.saturating_sub(one.at) < DAY);
        if ended || self.record.counted.len() != before {
            self.save_record();
        }
    }

    fn used(&self) -> Spend {
        self.record.counted.iter().fold(Spend::default(), |sum, one| sum.plus(one.spend))
    }

    /// The limits in force: as approved, never more than is set.
    fn limits(&self) -> Spend {
        self.approval.as_ref().map_or(self.settings.limits, |approval| approval.limits.least(self.settings.limits))
    }

    /// How much of order `id` that an AI placed stops counting once what is
    /// left of it is cancelled.
    fn freed_by(&self, id: &str, left: Spend) -> Spend {
        let ours: Vec<_> = self.record.counted.iter().filter(|one| one.order == id).collect();
        if ours.iter().any(|one| one.shared) {
            return Spend::default();
        }
        ours.iter().fold(Spend::default(), |sum, one| sum.plus(one.spend)).least(left)
    }

    /// Sets aside what a change may spend, or says which limit it is over.
    fn hold(&mut self, action: u64, spends: Spend, replaces: Option<&(String, Spend)>) -> std::result::Result<(), (String, String)> {
        if spends == Spend::default() {
            return Ok(());
        }
        let freed = replaces.map_or(Spend::default(), |(id, left)| self.freed_by(id, *left));
        let used = self.held.values().fold(self.used(), |sum, held| sum.plus(*held)).less(freed);
        let (after, limits) = (used.plus(spends), self.limits());
        let left = limits.less(used);
        let over = |limit: String, left: String, coin: &str| {
            let why = format!("That would go over your limit of {limit} {coin} in 24 hours.");
            let say = format!(
                "That would go over the person's limit for AI apps: {limit} {coin} in 24 hours, of which {left} {coin} is left. Open orders count too. Only the person can raise it, in Orien Wallet: Settings, Connect your AI."
            );
            Err((why, say))
        };
        if spends.lamports > 0 && after.lamports > limits.lamports {
            return over(exchange::show_sol(limits.lamports), exchange::show_sol(left.lamports), "SOL");
        }
        if spends.orn > 0 && after.orn > limits.orn {
            return over(money::show(limits.orn.into()), money::show(left.orn.into()), "ORN");
        }
        self.held.insert(action, spends);
        Ok(())
    }

    /// An order was placed: it counts from now on.
    fn count(&mut self, action: u64, order: &str, spend: Spend, shared: bool, now: u64) {
        if let Some(held) = self.held.get_mut(&action) {
            *held = held.less(spend);
        }
        self.record.counted.push(Counted { at: now, order: order.into(), spend, open: true, shared });
        self.save_record();
    }

    /// What was left of sell order `id` was taken off the board.
    fn uncount(&mut self, id: &str, left: Spend) {
        let mut freed = self.freed_by(id, left);
        for one in self.record.counted.iter_mut().rev().filter(|one| one.order == id) {
            let part = one.spend.least(freed);
            one.spend = one.spend.less(part);
            one.open = false;
            freed = freed.less(part);
        }
        self.record.counted.retain(|one| one.spend != Spend::default());
        self.save_record();
    }

    fn note(&mut self, app: &str, act: Act, why: Option<String>, now: u64) {
        self.record.log.push_back(Done { at: now, app: app.into(), act, ok: why.is_none(), why });
        while self.record.log.len() > LOG_KEPT {
            self.record.log.pop_front();
        }
        self.save_record();
    }

    /// Whether allowing this needs Touch ID or the wallet's password: only
    /// for more than is approved now (features/settings/ai.ts, `needsPerson`).
    fn needs_person(&self, owner: &str, trade: Leave, limits: Spend) -> bool {
        trade != Leave::Off
            && self.approval.as_ref().is_none_or(|now| {
                now.owner != owner || (now.trade == Leave::Ask && trade == Leave::On) || limits.lamports > now.limits.lamports || limits.orn > now.limits.orn
            })
    }

    /// The name to show for an app.
    fn name(&self, id: &str) -> String {
        if let Some(app) = connect::known(id) {
            return app.into();
        }
        // Another app, by the name it gives itself, without its version.
        let client = self.settings.apps.get(id).map(|app| app.client.as_str()).unwrap_or_default();
        let words: Vec<&str> = client.split_whitespace().collect();
        let named = match words.as_slice() {
            [name @ .., version] if !name.is_empty() && version.trim_start_matches('v').starts_with(|c: char| c.is_ascii_digit()) => name.join(" "),
            all => all.join(" "),
        };
        if named.is_empty() { "Another app".into() } else { named.chars().take(40).collect() }
    }
}

fn fingerprint(key: &str) -> String {
    blake3::hash(key.as_bytes()).to_hex().to_string()
}

// ---- One call --------------------------------------------------------------------------

const STOPPED_SAY: &str = "The person pressed Stop in Orien Wallet, so nothing can be done from here. They can start it again in Settings, Connect your AI.";
const LOCKED_SAY: &str = "Orien Wallet is locked or has no wallet open. Ask the person to open it, then try again.";

/// Counts each Stop and lock: what began before one doesn't go on.
static STOPS: AtomicU64 = AtomicU64::new(0);

/// A tool call being answered: who asked, and the wallet that is open.
#[derive(Clone)]
pub struct Call {
    pub app: AppHandle,
    pub owner: String,
    /// The AI app's id.
    by: String,
    /// The change this is, or 0 for a look.
    action: u64,
    stops: u64,
}

impl Call {
    /// The session to go on in, or why this call must end here: Stop was
    /// pressed, or the wallet was locked, closed or switched. Checked before
    /// each step that can't be taken back.
    pub fn still(&self) -> Result<u64> {
        if STOPS.load(Ordering::Acquire) != self.stops {
            return Err(self.ended().into());
        }
        if !with_desk(&self.app, |desk| desk.settings.apps.contains_key(&self.by))? {
            return Err(STOPPED.into());
        }
        // The window names its wallet again on each refresh, which leaves a
        // moment without one.
        match open_wallet(&self.app) {
            Some((generation, owner)) if owner == self.owner => Ok(generation),
            Some(_) => Err(OTHER_WALLET.into()),
            None => Err(CLOSED.into()),
        }
    }

    /// Why what was going on was ended.
    fn ended(&self) -> &'static str {
        let running = with_desk(&self.app, |desk| desk.settings.running && desk.settings.apps.contains_key(&self.by)).unwrap_or(false);
        if running { CLOSED } else { STOPPED }
    }

    /// The wallet's password as the person approved it for trading, if this
    /// call may still trade.
    pub fn password(&self) -> Result<Option<Zeroizing<String>>> {
        self.still()?;
        with_desk(&self.app, |desk| {
            desk.may_trade(&self.owner).map_err(|(why, _)| why)?;
            desk.approval.as_ref().map(|approval| approval.password.clone()).ok_or(WAITING)
        })?
        .map_err(str::to_string)
    }

    /// Order `order` was placed and counts towards the limits.
    pub fn count(&self, order: &str, spend: Spend, shared: bool) {
        let _ = with_desk(&self.app, |desk| desk.count(self.action, order, spend, shared, exchange::now()));
    }

    /// What was left of sell order `order` is off the board.
    pub fn uncount(&self, order: &str, left: Spend) {
        let _ = with_desk(&self.app, |desk| desk.uncount(order, left));
    }

    /// A name for this change that no other has.
    pub fn request(&self) -> String {
        format!("ai-{}-{}", exchange::now(), self.action)
    }

    /// What the AI may know of its permissions.
    pub fn allowance(&self) -> Result<Value> {
        recount(&self.app, &self.owner);
        with_desk(&self.app, |desk| {
            let (limits, used) = (desk.limits(), desk.used());
            let left = limits.less(used);
            let mut told = json!({
                "trading": match desk.may_trade(&self.owner) { Ok(Leave::On) => "allowed", Ok(_) => "allowed, and the person is asked each time", Err(_) => "not allowed now" },
                "limit_sol_24h": exchange::show_sol(limits.lamports),
                "limit_orn_24h": money::show(limits.orn.into()),
                "left_sol": exchange::show_sol(left.lamports),
                "left_orn": money::show(left.orn.into()),
            });
            if let Err((_, say)) = desk.may_trade(&self.owner) {
                told["why"] = say.into();
            }
            told
        })
    }
}

/// The wallet open in the window, waiting a moment for one.
fn open_wallet(app: &AppHandle) -> Option<(u64, String)> {
    for _ in 0..12 {
        if let Some(open) = crate::unlocked_wallet(app) {
            return Some(open);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    None
}

/// Brings the count up to date with what became of the orders.
fn recount(app: &AppHandle, owner: &str) {
    let _ = with_desk(app, |desk| {
        if desk.record.counted.iter().any(|one| one.open) {
            let look = exchange_cmd::ai::Ledgers::read(&desk.root, owner);
            desk.recount(exchange::now(), |one| look.became(one));
        } else {
            desk.recount(exchange::now(), |_| Became::Unknown);
        }
    });
}

/// Whether AI apps can be connected to this copy: `bridge` listens only for
/// the wallet people have, never for a preview or a development copy.
pub fn available(app: &AppHandle) -> bool {
    !cfg!(feature = "live") && crate::bridge::listens(app)
}

/// Answers `POST /ai`: `{tool, args, client}` from the program an AI app
/// started (`stdio`), named `by` and holding `key`.
pub fn answer(app: &AppHandle, by: &str, key: &str, body: &Value) -> Value {
    match answered(app, by, key, body) {
        Ok(answer) => json!({ "answer": answer }),
        Err(why) => json!({ "refused": why }),
    }
}

fn answered(app: &AppHandle, by: &str, key: &str, body: &Value) -> Result<Value> {
    let running = with_desk(app, |desk| {
        desk.knows(by, key).then(|| {
            desk.seen(by, &body["client"].as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(80).collect::<String>(), exchange::now());
            desk.settings.running
        })
    })?
    .ok_or(stdio::NOT_CONNECTED)?;
    let Some(name) = body["tool"].as_str() else { return Ok(Value::Null) };
    if !running {
        return Err(STOPPED_SAY.into());
    }
    let tool = tools().into_iter().find(|tool| tool.name == name).ok_or("There is no such tool.")?;
    let empty = json!({});
    let args = if body["args"].is_null() { &empty } else { &body["args"] };
    check_args(&tool, args)?;
    let stops = STOPS.load(Ordering::Acquire);
    let owner = open_wallet(app).ok_or(LOCKED_SAY)?.1;
    let call = Call { app: app.clone(), owner, by: by.into(), action: 0, stops };
    match (tool.name, tool.needs) {
        ("check_action", _) => {
            let id = args["action"].as_u64().or_else(|| args["action"].as_str()?.parse().ok()).ok_or("Which action? Give its number.")?;
            outcome(by, id, PATIENCE)
        }
        (_, Need::Look) => {
            let answer = exchange_cmd::ai::read(&call, tool.name).map_err(told)?;
            // Locked or stopped while it was read: no longer the AI's to see.
            call.still().map_err(told)?;
            Ok(answer)
        }
        (_, Need::Trade) => act(call, tool.name, args),
    }
}

/// A reason written for the person, as the AI is told it.
fn told(why: String) -> String {
    match why.as_str() {
        STOPPED => STOPPED_SAY.into(),
        CLOSED => LOCKED_SAY.into(),
        SAID_NO => "The person said no to this in Orien Wallet. Don't ask again unless they tell you to.".into(),
        NO_ANSWER => "The person didn't answer in Orien Wallet within 10 minutes, so nothing was done. Tell them, and don't ask again by yourself.".into(),
        OTHER_WALLET => "The person switched to another wallet, so this was not done.".into(),
        WAITING | TRADING_OFF => "Trading was turned off or needs the person's approval again, so this was not done. They can see to it in Orien Wallet: Settings, Connect your AI.".into(),
        "signed-out" => "Orien Wallet isn't signed in to Orien Network. Ask the person to sign in there first.".into(),
        "locked" => LOCKED_SAY.into(),
        _ => why,
    }
}

// ---- Changes -----------------------------------------------------------------------------

/// A change an AI asked for. It goes on by itself, however long the AI waits.
struct Action {
    id: u64,
    by: String,
    /// The tool and its arguments, to know the same call sent twice.
    asked: String,
    done: Option<(Instant, Result<Value>)>,
}

static ACTIONS: Mutex<Vec<Action>> = Mutex::new(Vec::new());
static FINISHED: Condvar = Condvar::new();
static NEXT: AtomicU64 = AtomicU64::new(1);

/// The action the same call already started: still going, or just done. An
/// AI app that stopped waiting often sends its call again; that must never
/// place a second order. One that failed did nothing, so it may be tried
/// again.
fn already(actions: &[Action], by: &str, asked: &str) -> Option<u64> {
    let same = |action: &&Action| action.by == by && action.asked == asked;
    let counts = |action: &&Action| action.done.as_ref().is_none_or(|(at, result)| result.is_ok() && at.elapsed() < SAME);
    actions.iter().rev().filter(same).find(counts).map(|action| action.id)
}

fn act(mut call: Call, tool: &'static str, args: &Value) -> Result<Value> {
    let asked = format!("{tool} {args}");
    let by = call.by.clone();
    {
        let mut actions = lock(&ACTIONS);
        if let Some(id) = already(&actions, &by, &asked) {
            drop(actions);
            let mut answer = outcome(&by, id, PATIENCE)?;
            if let Some(fields) = answer.as_object_mut().filter(|fields| !fields.contains_key("status")) {
                fields.insert("already_done".into(), "This is the same call as a moment ago, so it was not done a second time. To really do it twice, wait two minutes.".into());
            }
            return Ok(answer);
        }
        if actions.iter().filter(|action| action.done.is_none()).count() >= AT_ONCE {
            return Err("Several changes are still going or waiting for the person. Wait for those first (check_action).".into());
        }
        actions.retain(|action| action.done.as_ref().is_none_or(|(at, _)| at.elapsed() < Duration::from_secs(3600)));
        call.action = NEXT.fetch_add(1, Ordering::Relaxed);
        actions.push(Action { id: call.action, by: by.clone(), asked, done: None });
    }
    let (id, args) = (call.action, args.clone());
    std::thread::spawn(move || {
        let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| carry_out(&call, tool, &args)));
        let _ = with_desk(&call.app, |desk| desk.held.remove(&call.action));
        finish(id, made.unwrap_or_else(|_| Err("Something went wrong in Orien Wallet. Look at the orders before you do anything else.".into())));
    });
    outcome(&by, id, PATIENCE)
}

fn finish(id: u64, result: Result<Value>) {
    if let Some(action) = lock(&ACTIONS).iter_mut().find(|action| action.id == id) {
        action.done = Some((Instant::now(), result));
    }
    FINISHED.notify_all();
}

/// What an action came to, waiting up to `patience` for it.
fn outcome(by: &str, id: u64, patience: Duration) -> Result<Value> {
    let going = |actions: &mut Vec<Action>| actions.iter().any(|action| action.id == id && action.by == by && action.done.is_none());
    let (actions, _) = FINISHED.wait_timeout_while(lock(&ACTIONS), patience, going).unwrap_or_else(|poisoned| poisoned.into_inner());
    let action = actions.iter().find(|action| action.id == id && action.by == by).ok_or("There is no action with that number, or it was more than an hour ago. Look at the orders instead.")?;
    match &action.done {
        Some((_, result)) => result.clone(),
        None => Ok(json!({
            "status": "working",
            "action": id,
            "what_now": if asking(id) {
                "The person has to say yes in Orien Wallet. Tell them, then call check_action with this number. Don't send the same call again."
            } else {
                "Still going. Call check_action with this number. Don't send the same call again."
            },
        })),
    }
}

/// Checks a change, asks the person if they want that, makes it, and writes
/// it down.
fn carry_out(call: &Call, tool: &str, args: &Value) -> Result<Value> {
    // Not allowed at all: still looked at, so the log says what was tried.
    let allowed = with_desk(&call.app, |desk| desk.may_trade(&call.owner))?;
    let note = |act: Act, why: Option<String>| {
        let _ = with_desk(&call.app, |desk| desk.note(&call.by, act, why, exchange::now()));
    };
    let plan = match (exchange_cmd::ai::prepare(call, tool, args), allowed) {
        (Ok(plan), Ok(_)) => plan,
        (Ok(plan), Err((why, say))) => {
            note(plan.act, Some(why.into()));
            return Err(say.into());
        }
        (Err(refused), allowed) => {
            if let Some((act, why)) = refused.log {
                note(act, Some(why));
            }
            return Err(allowed.err().map_or_else(|| told(refused.say), |(_, say)| say.into()));
        }
    };
    recount(&call.app, &call.owner);
    let Plan { mut act, spends, replaces, run } = plan;
    if let Err((why, say)) = with_desk(&call.app, |desk| desk.hold(call.action, spends, replaces.as_ref()))? {
        note(act, Some(why));
        return Err(say);
    }
    let made = (|| {
        if let Ok(Leave::Ask) = allowed {
            ask(call, &act)?;
        }
        // Also what may have changed while the person was asked: Stop, a lower
        // limit, trading off.
        with_desk(&call.app, |desk| {
            desk.may_trade(&call.owner).map_err(|(why, _)| why.to_string())?;
            let held = desk.held.remove(&call.action);
            held.map_or(Ok(()), |_| desk.hold(call.action, spends, replaces.as_ref()).map_err(|(why, _)| why))
        })??;
        call.still()?;
        run(call, &mut act)
    })();
    note(act, made.as_ref().err().cloned());
    made.map_err(told)
}

/// Whether a change is being made or waits for the person: the wallet isn't
/// updated and reopened meanwhile.
pub fn busy() -> bool {
    lock(&ACTIONS).iter().any(|action| action.done.is_none())
}

// ---- Asking the person ---------------------------------------------------------------------

struct Question {
    /// The action it is about, and its app: the id, and the name shown.
    action: u64,
    by: String,
    app: String,
    act: Act,
    reply: mpsc::SyncSender<bool>,
}

static QUESTIONS: Mutex<BTreeMap<u64, Question>> = Mutex::new(BTreeMap::new());
static ASKED: Condvar = Condvar::new();

fn asking(action: u64) -> bool {
    lock(&QUESTIONS).values().any(|question| question.action == action)
}

/// Asks the person in the window (desktop/AiAsk.svelte) and waits. An error
/// is why not, in the log's words.
fn ask(call: &Call, act: &Act) -> Result<()> {
    let name = with_desk(&call.app, |desk| desk.name(&call.by))?;
    let (reply, answer) = mpsc::sync_channel(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    lock(&QUESTIONS).insert(id, Question { action: call.action, by: call.by.clone(), app: name.clone(), act: act.clone(), reply });
    ASKED.notify_all();
    if !alerts::watching(&call.app) {
        alerts::tell(&call.app, &exchange_cmd::ai::in_language(&format!("{name} wants to change your orders. Open Orien Wallet to answer.")));
    }
    let answered = answer.recv_timeout(ANSWER);
    lock(&QUESTIONS).remove(&id);
    match answered {
        Ok(true) => Ok(()),
        Ok(false) => Err(SAID_NO.into()),
        Err(mpsc::RecvTimeoutError::Timeout) => Err(NO_ANSWER.into()),
        // Taken away: Stop, a lock or a disconnect.
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(call.ended().into()),
    }
}

#[derive(Serialize)]
pub struct Asked {
    id: u64,
    app: String,
    act: Act,
}

/// The oldest question after `after`, if one comes within a short wait. The
/// window asks again and again, as for `prompt::password_prompt`.
#[tauri::command]
pub async fn ai_ask(after: u64) -> Option<Asked> {
    tauri::async_runtime::spawn_blocking(move || next_question(after, Duration::from_secs(25))).await.ok().flatten()
}

fn next_question(after: u64, wait: Duration) -> Option<Asked> {
    let none = |questions: &mut BTreeMap<u64, Question>| questions.range(after.saturating_add(1)..).next().is_none();
    let (questions, _) = ASKED.wait_timeout_while(lock(&QUESTIONS), wait, none).unwrap_or_else(|poisoned| poisoned.into_inner());
    questions.range(after.saturating_add(1)..).next().map(|(id, question)| Asked { id: *id, app: question.app.clone(), act: question.act.clone() })
}

/// The questions still waiting, so the window can drop the others.
#[tauri::command]
pub fn ai_open() -> Vec<u64> {
    lock(&QUESTIONS).keys().copied().collect()
}

#[tauri::command]
pub fn ai_answer(id: u64, allow: bool) {
    if let Some(question) = lock(&QUESTIONS).remove(&id) {
        let _ = question.reply.send(allow);
    }
}

// ---- Settings --------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Request {
    State,
    Connect { app: String },
    Disconnect { app: String },
    Allow { trade: Leave, sol_day: String, orn_day: String },
    Stop,
    Start,
}

/// Settings, Connect your AI: does what the person asked there and answers
/// how things stand.
#[tauri::command]
pub async fn ai_request(app: AppHandle, generation: u64, owner: String, request: Request) -> Result<Value> {
    // Stop never waits for anything.
    if let Request::Stop = request {
        stop(&app)?;
    }
    crate::check_session(app.clone(), generation).map_err(str::to_string)?;
    tauri::async_runtime::spawn_blocking(move || {
        if available(&app) {
            change(&app, generation, &owner, request)?;
        }
        state(&app, generation, &owner)
    })
    .await
    .map_err(|_| "unavailable".to_string())?
}

/// Ends everything an AI has going, as far as it can still be ended, and
/// the approval to trade with it.
fn end_all() {
    STOPS.fetch_add(1, Ordering::AcqRel);
    // Dropped unanswered: whoever waits is told.
    lock(&QUESTIONS).clear();
}

fn stop(app: &AppHandle) -> Result<()> {
    let saved = with_desk(app, |desk| {
        desk.settings.running = false;
        desk.approval = None;
        desk.save_settings()
    })?;
    end_all();
    saved
}

/// The person locked the wallet: trading waits for a new approval.
pub fn locked() {
    if let Some(desk) = lock(&DESK).as_mut() {
        desk.approval = None;
    }
    end_all();
}

fn change(app: &AppHandle, generation: u64, owner: &str, request: Request) -> Result<()> {
    match request {
        Request::State | Request::Stop => Ok(()),
        Request::Start => with_desk(app, |desk| {
            desk.settings.running = true;
            desk.save_settings()
        })?,
        Request::Connect { app: id } => {
            if id != "other" && connect::known(&id).is_none() {
                return Err("Orien Wallet doesn't know that app.".into());
            }
            with_desk(app, |desk| desk.connect(&id))??;
            if id != "other"
                && let Err(why) = connect::add(&id)
            {
                // Not in its settings: it couldn't use the key.
                let _ = with_desk(app, |desk| desk.disconnect(&id));
                return Err(why);
            }
            Ok(())
        }
        Request::Disconnect { app: id } => {
            // Its access ends first, whatever its settings file says.
            with_desk(app, |desk| desk.disconnect(&id))??;
            lock(&QUESTIONS).retain(|_, question| question.by != id);
            if id == "other" { Ok(()) } else { connect::remove(&id) }
        }
        Request::Allow { trade, sol_day, orn_day } => {
            let limits = Spend { lamports: exchange::read_sol(&sol_day.replace(',', ""))?, orn: orien_ledger::parse_coins(&orn_day.replace(',', "")).map_err(|_| "Enter an amount, such as 12 or 0.25.".to_string())? };
            allow(app, generation, owner, trade, limits)
        }
    }
}

fn allow(app: &AppHandle, generation: u64, owner: &str, trade: Leave, limits: Spend) -> Result<()> {
    let password = if with_desk(app, |desk| desk.needs_person(owner, trade, limits))? {
        let stops = STOPS.load(Ordering::Acquire);
        let prompt = format!("let your AI use up to {} SOL and {} ORN in 24 hours", exchange::show_sol(limits.lamports), money::show(limits.orn.into()));
        let password = exchange_cmd::ai::approve(app, generation, owner, &prompt).map_err(|why| if why.ends_with("approval cancelled.") || why == "Approval cancelled." { "cancelled".into() } else { why })?;
        if STOPS.load(Ordering::Acquire) != stops {
            return Err("cancelled".into());
        }
        Some(password)
    } else {
        None
    };
    with_desk(app, |desk| {
        match password {
            Some(password) => {
                desk.approval = Some(Approval { owner: owner.into(), password, trade, limits });
                desk.settings.wallet = Some(owner.into());
            }
            None if trade == Leave::Off => desk.approval = None,
            None => {
                if let Some(approval) = &mut desk.approval {
                    approval.trade = trade;
                    approval.limits = limits;
                }
            }
        }
        desk.settings.trade = trade;
        desk.settings.limits = limits;
        desk.save_settings()
    })?
}

/// Everything the settings page shows (services/ai.ts, `AiState`).
fn state(app: &AppHandle, generation: u64, owner: &str) -> Result<Value> {
    recount(app, owner);
    let found = connect::apps();
    let line = connect::line("other");
    let wallets = payments::current(app, generation, owner)?.wallets;
    with_desk(app, |desk| {
        let apps = &desk.settings.apps;
        let mut listed: Vec<Value> = found
            .iter()
            .map(|one| {
                let ours = apps.get(one.id);
                json!({ "id": one.id, "name": one.name, "note": one.note, "found": one.found, "connected": ours.is_some(), "lastSeen": ours.and_then(|app| app.seen) })
            })
            .collect();
        if let Some(other) = apps.get("other") {
            listed.push(json!({ "id": "other", "name": desk.name("other"), "found": true, "connected": true, "lastSeen": other.seen }));
        }
        let (limits, used) = (desk.settings.limits, desk.used());
        let wallet = desk.settings.wallet.as_ref().filter(|_| desk.settings.trade != Leave::Off);
        json!({
            "available": available(app),
            "running": desk.settings.running,
            "needsApproval": desk.settings.trade != Leave::Off && desk.approval.is_none(),
            "trade": desk.settings.trade,
            "solDay": exchange::show_sol(limits.lamports),
            "ornDay": money::show(limits.orn.into()),
            "solUsed": exchange::show_sol(used.lamports),
            "ornUsed": money::show(used.orn.into()),
            "wallet": wallet.and_then(|address| wallets.iter().find(|known| &known.address == address)).map(|known| json!({ "address": known.address, "name": known.name })),
            "apps": listed,
            "line": { "command": line.0, "args": line.1 },
            "log": desk.record.log.iter().rev().take(LOG_SHOWN).collect::<Vec<_>>(),
        })
    })
}

/// At launch: the AI apps' settings still name this program, if it moved.
pub fn start(app: &AppHandle) {
    if !available(app) {
        return;
    }
    let connected = with_desk(app, |desk| desk.settings.apps.keys().filter(|id| *id != "other").cloned().collect::<Vec<_>>()).unwrap_or_default();
    if !connected.is_empty() {
        std::thread::spawn(move || connect::refresh(&connected));
    }
}

#[cfg(test)]
mod tests;
