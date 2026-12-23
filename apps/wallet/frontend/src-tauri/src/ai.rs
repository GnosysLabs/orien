//! Connect your AI: lets an AI app on this computer (Claude, Codex, Cursor…)
//! look after the person's Exchange orders, and use Community for them.
//!
//! An AI app starts this program with `--mcp <app>` (`stdio`), which speaks
//! the Model Context Protocol and passes each tool call to the running
//! wallet over `bridge`'s connection, which only this computer can make.
//! Everything is decided here, in the wallet, never by the AI:
//!
//! - Off until the person connects an app in Settings (`connect`), and then
//!   trading and Community are each off until switched on.
//! - The person says yes to every trade, and to everything that goes out in
//!   their name, in the wallet's own window. A list of changes takes one yes
//!   (`LIST`). Only what costs nothing goes without: taking an order down,
//!   and a reaction (`needs_yes`).
//! - The first trade allowed after the wallet was opened is approved like a
//!   payment too (`Call::unlock`). That lives in memory only.
//! - There is no tool that sends coins, shows recovery words, reads messages
//!   or changes these settings. What other people wrote reaches the AI from
//!   Community only, checked and marked as theirs (`social`).
//! - Every change it made or was refused is written down, and Stop ends it
//!   all at once.
//!
//! docs/connect-your-ai.md has the whole design.
use crate::{alerts, device, exchange, exchange_cmd, payments};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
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
/// Changes one computer's AI apps may have going at once. Reactions aren't
/// counted: they wait in a line of their own (`wait_in_line`).
const AT_ONCE: usize = 6;
/// The tool that makes several changes with one yes, and how many.
const LIST: &str = "make_changes";
const LIST_MOST: usize = 20;

// What the person reads in the log (features/exchange/engine.ts has the
// same sentences, so they are said in their language).
const SAID_NO: &str = "You didn’t allow it.";
const NO_ANSWER: &str = "You didn’t answer in time.";
const TAKEN_OUT: &str = "You took this out of the list.";
const STOPPED: &str = "You pressed Stop.";
const TRADING_OFF: &str = "Trading was off.";
const COMMUNITY_OFF: &str = "Community was off for AI apps.";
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
    all.extend(social::tools());
    let each: Vec<&str> = all.iter().filter(|tool| matches!(tool.needs, Need::Trade | Need::Post)).map(|tool| tool.name).collect();
    all.push(Tool {
        name: LIST,
        title: "Make several changes",
        about: "Makes up to 20 changes, one after another, with one yes from the person instead of one for each. Use it whenever what they asked for takes more than one change: moving several orders, or answering several posts. The person sees the whole list and can take changes out or reword a post. SOL or ORN that an earlier change in the list frees counts for the later ones, and the wallet waits until it is back. First everything is checked: if one change isn't possible, nothing is done and the answer says which one. After that, each change stands for itself, and `results` says what became of each.",
        input: json!({"type":"object","properties":{"changes":{"type":"array","minItems":1,"maxItems":LIST_MOST,"description":"The changes, in the order to make them.","items":{
            "type":"object","properties":{
                "tool":{"type":"string","enum":each,"description":"The tool that makes this change."},
                "arguments":{"type":"object","description":"That tool's own arguments."},
            },"required":["tool","arguments"],"additionalProperties":false,
        }}},"required":["changes"],"additionalProperties":false}),
        needs: Need::Several,
        undoes: true,
    });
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
    /// A sell order that locks its ORN until they sell or it is cancelled, or
    /// one that did: its new price keeps them locked.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// "above" or "below": the price is far from what ORN traded at lately,
    /// `recent` SOL for one. The person is warned of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub far: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recent: Option<String>,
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

/// Coins of the wallet's, in the smallest units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Coins {
    pub lamports: u64,
    pub orn: u64,
}

/// A change that was checked and is ready to be made, once allowed.
pub struct Plan {
    pub act: Act,
    /// What it takes from the wallet, and what an order taken down for it
    /// brings back: for the changes after it in a list.
    pub takes: Coins,
    pub frees: Coins,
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
    /// Whether AI apps may trade, and use Community.
    trading: bool,
    community: bool,
    apps: BTreeMap<String, Connected>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { running: true, trading: false, community: false, apps: BTreeMap::new() }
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

/// `ai-log.json`: what was done.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Record {
    log: VecDeque<Done>,
}

/// What the wallet was opened with for the first trade the person allowed,
/// in memory only. The next ones need only their yes.
struct Approval {
    owner: String,
    password: Option<Zeroizing<String>>,
}

struct Desk {
    root: PathBuf,
    settings: Settings,
    record: Record,
    approval: Option<Approval>,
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
        Desk { root, settings, record, approval: None }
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

    /// Ends an app's access at once. With none left, everything is off
    /// again, so the next one starts from the beginning.
    fn disconnect(&mut self, id: &str) -> Result<()> {
        let _ = std::fs::remove_file(self.key_file(id));
        self.settings.apps.remove(id);
        if self.settings.apps.is_empty() {
            self.approval = None;
            self.settings.trading = false;
            self.settings.community = false;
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

    /// Whether an AI may do what needs `need` now; or why not, for the person
    /// and for the AI.
    fn may(&self, need: Need) -> std::result::Result<(), (&'static str, &'static str)> {
        match need {
            _ if !self.settings.running => Err((STOPPED, STOPPED_SAY)),
            Need::Trade if !self.settings.trading => Err((TRADING_OFF, "Trading is off for AI apps. The person can turn it on in Orien Wallet: Settings, Connect your AI.")),
            Need::Community | Need::Post if !self.settings.community => {
                Err((COMMUNITY_OFF, "Community is off for AI apps. The person can turn it on in Orien Wallet: Settings, Connect your AI."))
            }
            _ => Ok(()),
        }
    }

    fn note(&mut self, app: &str, act: Act, why: Option<String>, now: u64) {
        self.record.log.push_back(Done { at: now, app: app.into(), act, ok: why.is_none(), why });
        while self.record.log.len() > LOG_KEPT {
            self.record.log.pop_front();
        }
        self.save_record();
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
            desk.may(Need::Trade).map_err(|(why, _)| why)?;
            desk.approval.as_ref().filter(|approval| approval.owner == self.owner).map(|approval| approval.password.clone()).ok_or(CLOSED)
        })?
        .map_err(str::to_string)
    }

    /// Opens the wallet for trading, once each time the app was started or
    /// locked: Touch ID or the password, as for a payment.
    fn unlock(&self) -> Result<()> {
        // Two at once would ask twice.
        static OPENING: Mutex<()> = Mutex::new(());
        let _one = lock(&OPENING);
        let generation = self.still()?;
        if with_desk(&self.app, |desk| desk.approval.as_ref().is_some_and(|approval| approval.owner == self.owner))? {
            return Ok(());
        }
        let password = exchange_cmd::ai::approve(&self.app, generation, &self.owner, "let your AI trade with this wallet")
            .map_err(|why| if why.to_lowercase().ends_with("approval cancelled.") { SAID_NO.into() } else { why })?;
        // Not when Stop was pressed or the wallet locked while it asked.
        self.still()?;
        with_desk(&self.app, |desk| desk.approval = Some(Approval { owner: self.owner.clone(), password }))
    }

    /// A name for this change that no other has.
    pub fn request(&self) -> String {
        format!("ai-{}-{}", exchange::now(), self.action)
    }

    /// What the AI may know of its permissions.
    pub fn allowance(&self) -> Result<Value> {
        with_desk(&self.app, |desk| {
            json!({
                "trading": if desk.may(Need::Trade).is_ok() { "on: the person says yes to each trade first" } else { "off: the person can turn it on in Settings, Connect your AI" },
                "community": if desk.may(Need::Community).is_ok() { "on" } else { "off: the person can turn it on in Settings, Connect your AI" },
            })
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
        (_, Need::Community) => {
            let may = || with_desk(app, |desk| desk.may(Need::Community).map_err(|(_, say)| say.to_string()))?;
            may()?;
            let answer = social::read(&call, tool.name, args).map_err(told)?;
            call.still().map_err(told)?;
            may()?;
            Ok(answer)
        }
        (_, Need::Trade | Need::Post | Need::Several) => {
            let steps = steps(&tool, args)?;
            act(call, format!("{} {args}", tool.name), tool.needs == Need::Several, steps)
        }
    }
}

/// A reason written for the person, as the AI is told it.
fn told(why: String) -> String {
    match why.as_str() {
        STOPPED => STOPPED_SAY.into(),
        CLOSED => LOCKED_SAY.into(),
        SAID_NO => "The person said no to this in Orien Wallet. Don't ask again unless they tell you to.".into(),
        NO_ANSWER => "The person didn't answer in Orien Wallet within 10 minutes, so this was not done. Tell them, and don't ask again by yourself.".into(),
        OTHER_WALLET => "The person switched to another wallet, so this was not done.".into(),
        TAKEN_OUT => "The person took this out of the list, so it was not done. Don't ask for it again unless they tell you to.".into(),
        TRADING_OFF => "The person turned trading off for AI apps, so this was not done. They can turn it on in Orien Wallet: Settings, Connect your AI.".into(),
        COMMUNITY_OFF => "The person turned Community off for AI apps, so this was not done. They can turn it on in Orien Wallet: Settings, Connect your AI.".into(),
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
    /// Only reactions: made one call after another.
    in_line: bool,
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

/// One change: the only one of a call, or one of its list.
struct Step {
    tool: &'static str,
    needs: Need,
    args: Value,
}

/// The changes a call is for.
fn steps(tool: &Tool, args: &Value) -> Result<Vec<Step>> {
    if tool.needs != Need::Several {
        return Ok(vec![Step { tool: tool.name, needs: tool.needs, args: args.clone() }]);
    }
    let list = args["changes"].as_array().filter(|list| (1..=LIST_MOST).contains(&list.len())).ok_or_else(|| format!("changes is a list of 1 to {LIST_MOST} changes."))?;
    let (tools, mut orders) = (tools(), Vec::new());
    let step = |change: &Value| -> Result<Step> {
        let name = change["tool"].as_str().unwrap_or_default();
        let tool = tools.iter().find(|tool| tool.name == name && matches!(tool.needs, Need::Trade | Need::Post)).ok_or("its tool isn't one that makes a change.")?;
        let args = if change["arguments"].is_null() { json!({}) } else { change["arguments"].clone() };
        check_args(tool, &args)?;
        if let Some(id) = args["id"].as_str() {
            if orders.contains(&id.to_string()) {
                return Err("an earlier change is about the same order. Leave one of them out.".into());
            }
            orders.push(id.to_string());
        }
        Ok(Step { tool: tool.name, needs: tool.needs, args })
    };
    list.iter().map(step).enumerate().map(|(at, step)| step.map_err(|why| nothing_done(at, &why))).collect()
}

/// Why a list was given back whole.
fn nothing_done(at: usize, why: &str) -> String {
    format!("Nothing in the list was done. Change {} isn't possible: {why}", at + 1)
}

fn act(mut call: Call, asked: String, list: bool, steps: Vec<Step>) -> Result<Value> {
    let by = call.by.clone();
    let in_line = steps.iter().all(|step| step.tool == social::REACT);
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
        if let Some(why) = full(&actions, in_line) {
            return Err(why.into());
        }
        actions.retain(|action| action.done.as_ref().is_none_or(|(at, _)| at.elapsed() < Duration::from_secs(3600)));
        call.action = NEXT.fetch_add(1, Ordering::Relaxed);
        actions.push(Action { id: call.action, by: by.clone(), asked, in_line, done: None });
    }
    let id = call.action;
    std::thread::spawn(move || {
        if in_line {
            wait_in_line(id);
        }
        let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| carry_out(&call, list, &steps)));
        finish(id, made.unwrap_or_else(|_| Err("Something went wrong in Orien Wallet. Look at what is there now before you do anything else.".into())));
    });
    outcome(&by, id, PATIENCE)
}

/// Why no more can be taken on now, if so.
fn full(actions: &[Action], in_line: bool) -> Option<&'static str> {
    let going = actions.iter().filter(|action| action.done.is_none() && action.in_line == in_line).count();
    match in_line {
        true if going >= social::REACTIONS_A_DAY => Some("Too many reactions are still waiting to go out. Wait for those first (check_action)."),
        false if going >= AT_ONCE => Some("Several changes are still going or waiting for the person. Wait for those first (check_action)."),
        _ => None,
    }
}

/// Waits until the reactions asked for before action `id` are through. An AI
/// often sends a lot of them at the same moment: so each is finished, and
/// answered, before the next begins. After a Stop or a lock the ones ahead
/// end at once, and so does the wait.
fn wait_in_line(id: u64) {
    let ahead = |actions: &mut Vec<Action>| actions.iter().any(|action| action.in_line && action.id < id && action.done.is_none());
    drop(FINISHED.wait_while(lock(&ACTIONS), ahead));
}

fn finish(id: u64, result: Result<Value>) {
    progress(id, Progress::end);
    if let Some(action) = lock(&ACTIONS).iter_mut().find(|action| action.id == id) {
        action.done = Some((Instant::now(), result));
    }
    FINISHED.notify_all();
}

/// What an action came to, waiting up to `patience` for it.
fn outcome(by: &str, id: u64, patience: Duration) -> Result<Value> {
    let going = |actions: &mut Vec<Action>| actions.iter().any(|action| action.id == id && action.by == by && action.done.is_none());
    let (actions, _) = FINISHED.wait_timeout_while(lock(&ACTIONS), patience, going).unwrap_or_else(|poisoned| poisoned.into_inner());
    let action = actions.iter().find(|action| action.id == id && action.by == by).ok_or("There is no action with that number, or it was more than an hour ago. Look at what is there now instead.")?;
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

/// Whether the person says yes to this first. Only what costs nothing goes
/// without: taking an order down, which brings their own coins back, and a
/// reaction.
fn needs_yes(act: &Act) -> bool {
    !matches!(act.kind.as_str(), "cancel" | "react")
}

/// Checks one change and gets it ready. One that isn't allowed at all is
/// still looked at, so the log says what was tried.
fn look_at(call: &Call, step: &Step, ahead: &exchange_cmd::ai::Ahead) -> std::result::Result<Plan, Refused> {
    let allowed = with_desk(&call.app, |desk| desk.may(step.needs))?;
    let plan = if step.needs == Need::Post { social::prepare(call, step.tool, &step.args) } else { exchange_cmd::ai::prepare(call, step.tool, &step.args, ahead) };
    match (plan, allowed) {
        (Ok(plan), Ok(())) => Ok(plan),
        (Ok(plan), Err((why, say))) => Err(Refused { say: say.into(), log: Some((plan.act, why.into())) }),
        (Err(refused), Ok(())) => Err(Refused { say: told(refused.say), log: refused.log }),
        (Err(refused), Err((_, say))) => Err(Refused { say: say.into(), log: refused.log }),
    }
}

/// A change that is ready, and why it won't be made after all, once known.
struct Ready {
    needs: Need,
    plan: Plan,
    not: Option<&'static str>,
}

/// Checks the changes, asks the person if they want them, makes them in
/// their order, and writes each down.
fn carry_out(call: &Call, list: bool, steps: &[Step]) -> Result<Value> {
    let note = |act: Act, why: Option<String>| {
        let _ = with_desk(&call.app, |desk| desk.note(&call.by, act, why, exchange::now()));
    };
    let given_back = |at: usize, why: String| if list { nothing_done(at, &why) } else { why };
    // All of them before any is made, or asked about.
    let mut ahead = exchange_cmd::ai::Ahead::default();
    let mut ready = Vec::new();
    for (at, step) in steps.iter().enumerate() {
        match look_at(call, step, &ahead) {
            Ok(plan) => {
                ahead.after(&plan);
                ready.push(Ready { needs: step.needs, plan, not: None });
            }
            Err(refused) => {
                if let Some((act, why)) = refused.log {
                    note(act, Some(why));
                }
                return Err(given_back(at, refused.say));
            }
        }
    }
    let whole = agree(call, &mut ready).err();
    let shown = if whole.is_none() { begin(call, &ready)? } else { BTreeMap::new() };
    let tell = |at: usize, now: Now| {
        if let Some(part) = shown.get(&at) {
            progress(call.action, |progress| progress.parts[*part].now = now);
        }
    };
    // Not opened for one: the person isn't asked again for each of the rest.
    let mut shut: Option<String> = None;
    let mut results = Vec::new();
    for (at, Ready { needs, plan: Plan { mut act, run, .. }, not }) in ready.into_iter().enumerate() {
        tell(at, Now::Doing);
        let made = (|| {
            // The person's no to all of it, but for what needs no yes.
            if let Some(why) = whole.as_ref().filter(|_| act.kind != "react") {
                return Err(why.clone());
            }
            if let Some(why) = not {
                return Err(why.into());
            }
            // Also what may have changed while the person was asked, or an
            // earlier change was made: Stop, or trading off.
            with_desk(&call.app, |desk| desk.may(needs))?.map_err(|(why, _)| why.to_string())?;
            if needs == Need::Trade && needs_yes(&act) {
                if let Some(why) = &shut {
                    return Err(why.clone());
                }
                call.unlock().inspect_err(|why| shut = Some(why.clone()))?;
            }
            call.still()?;
            run(call, &mut act)
        })();
        tell(at, match &made {
            Ok(answer) => Now::Done(answer["id"].as_str().filter(|_| matches!(act.kind.as_str(), "buy_order" | "sell_order" | "reprice")).map(str::to_string)),
            Err(why) => Now::Not(why.clone()),
        });
        note(act, made.as_ref().err().cloned());
        results.push(made.map_err(told));
    }
    if !list {
        return results.remove(0);
    }
    if let Some(why) = whole {
        let also = if results.iter().any(Result::is_ok) { " Only the reactions in the list were made." } else { "" };
        return Err(told(why) + also);
    }
    let shown = |(at, result): (usize, Result<Value>)| match result {
        Ok(answer) => json!({ "change": at + 1, "done": true, "answer": answer }),
        Err(why) => json!({ "change": at + 1, "done": false, "why": why }),
    };
    Ok(json!({ "results": results.into_iter().enumerate().map(shown).collect::<Vec<_>>() }))
}

/// Asks the person about the changes that need their yes, takes out what
/// they took out, and puts in the words they changed. An error is why none
/// of them is made.
fn agree(call: &Call, ready: &mut [Ready]) -> Result<()> {
    if !ready.iter().any(|one| needs_yes(&one.plan.act)) {
        return Ok(());
    }
    // All of it, to be read in one piece. Only a reaction isn't even worth a line.
    let mut shown: Vec<&mut Ready> = ready.iter_mut().filter(|one| one.plan.act.kind != "react").collect();
    let answer = ask(call, shown.iter().map(|one| one.plan.act.clone()).collect(), shown.iter().any(|one| one.needs == Need::Trade))?;
    for (at, one) in shown.iter_mut().enumerate() {
        if answer.skip.contains(&at) {
            one.not = Some(TAKEN_OUT);
        }
        if let Some(words) = answer.words.get(&at).filter(|_| matches!(one.plan.act.kind.as_str(), "post" | "reply" | "quote")) {
            one.plan.act.text = Some(words.clone()).filter(|words| !words.is_empty());
        }
    }
    Ok(())
}

/// Whether a change is being made or waits for the person, or a video is
/// being sent: the wallet isn't updated and reopened meanwhile.
pub fn busy() -> bool {
    lock(&ACTIONS).iter().any(|action| action.done.is_none()) || social::uploading()
}

// ---- Asking the person ---------------------------------------------------------------------

struct Question {
    /// The action it is about, and its app: the id, and the name shown.
    action: u64,
    by: String,
    app: String,
    /// The wallet it trades with, if there are several.
    wallet: Option<String>,
    acts: Vec<Act>,
    /// None is a no.
    reply: mpsc::SyncSender<Option<Yes>>,
}

/// The person's yes, by the change's place in the question: those they took
/// out, and what a post is to say instead.
#[derive(Debug, Default, PartialEq)]
struct Yes {
    skip: BTreeSet<usize>,
    words: BTreeMap<usize, String>,
}

static QUESTIONS: Mutex<BTreeMap<u64, Question>> = Mutex::new(BTreeMap::new());
static ASKED: Condvar = Condvar::new();

fn asking(action: u64) -> bool {
    lock(&QUESTIONS).values().any(|question| question.action == action)
}

/// Asks the person in the window (desktop/AiAsk.svelte) and waits. An error
/// is why not, in the log's words.
fn ask(call: &Call, acts: Vec<Act>, trades: bool) -> Result<Yes> {
    let name = with_desk(&call.app, |desk| desk.name(&call.by))?;
    let wallet = if trades { wallet_name(&call.app, call.still()?, &call.owner) } else { None };
    let (reply, answer) = mpsc::sync_channel(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    lock(&QUESTIONS).insert(id, Question { action: call.action, by: call.by.clone(), app: name.clone(), wallet, acts, reply });
    ASKED.notify_all();
    if !alerts::watching(&call.app) {
        let wants = if trades { "change your orders" } else { "use Community" };
        alerts::tell(&call.app, &exchange_cmd::ai::in_language(&format!("{name} wants to {wants}. Open Orien Wallet to answer.")));
    }
    let answered = answer.recv_timeout(ANSWER);
    lock(&QUESTIONS).remove(&id);
    match answered {
        Ok(Some(yes)) => Ok(yes),
        Ok(None) => Err(SAID_NO.into()),
        Err(mpsc::RecvTimeoutError::Timeout) => Err(NO_ANSWER.into()),
        // Taken away: Stop, a lock or a disconnect.
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(call.ended().into()),
    }
}

/// What the person calls the wallet `owner`, if they have several.
fn wallet_name(app: &AppHandle, generation: u64, owner: &str) -> Option<String> {
    let wallets = payments::current(app, generation, owner).ok()?.wallets;
    wallets.iter().find(|wallet| wallets.len() > 1 && wallet.address == owner).map(|wallet| wallet.name.clone())
}

#[derive(Serialize)]
pub struct Asked {
    id: u64,
    app: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    wallet: Option<String>,
    acts: Vec<Act>,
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
    questions.range(after.saturating_add(1)..).next().map(|(id, question)| Asked { id: *id, app: question.app.clone(), wallet: question.wallet.clone(), acts: question.acts.clone() })
}

/// The questions still waiting, so the window can drop the others.
#[tauri::command]
pub fn ai_open() -> Vec<u64> {
    lock(&QUESTIONS).keys().copied().collect()
}

#[tauri::command]
pub fn ai_answer(id: u64, allow: bool, skip: Vec<usize>, words: BTreeMap<String, String>) {
    if let Some(question) = lock(&QUESTIONS).remove(&id) {
        let skip: BTreeSet<usize> = skip.into_iter().collect();
        let any = (0..question.acts.len()).any(|at| !skip.contains(&at));
        let words = words.into_iter().filter_map(|(at, words)| Some((at.parse().ok()?, words))).collect();
        let _ = question.reply.send((allow && any).then_some(Yes { skip, words }));
    }
}

// ---- How it goes ---------------------------------------------------------------------------

/// Where a change the person allowed is.
#[derive(Clone, Debug, PartialEq)]
enum Now {
    /// Those before it come first.
    Waiting,
    Doing,
    /// Made. A new order by its id: it may still be on its way to the order book.
    Done(Option<String>),
    /// Not made, and why.
    Not(String),
}

struct Part {
    act: Act,
    now: Now,
}

/// The changes of one yes, for the window to show how far they are
/// (desktop/AiProgress.svelte). In memory only; the log has what came of them.
struct Progress {
    /// The action they belong to.
    id: u64,
    app: String,
    /// Where the wallet they trade with keeps its orders, and its address.
    root: PathBuf,
    owner: String,
    parts: Vec<Part>,
    ended: Option<Instant>,
}

impl Progress {
    /// Nothing more comes: what never got its turn, after a fault, wasn't made.
    fn end(&mut self) {
        for part in self.parts.iter_mut().filter(|part| matches!(part.now, Now::Waiting | Now::Doing)) {
            part.now = Now::Not("Something went wrong.".into());
        }
        self.ended = Some(Instant::now());
    }
}

static PROGRESS: Mutex<Vec<Progress>> = Mutex::new(Vec::new());
/// How long what came of them can still be asked for, once all were made.
const PROGRESS_KEPT: Duration = Duration::from_secs(600);

fn progress(id: u64, change: impl FnOnce(&mut Progress)) {
    if let Some(progress) = lock(&PROGRESS).iter_mut().find(|progress| progress.id == id) {
        change(progress);
    }
}

/// The person just allowed `ready`: from here on the window shows how far it
/// is. What needs no yes, or was taken out, isn't shown. Returns each shown
/// change's place there, by its place in the list.
fn begin(call: &Call, ready: &[Ready]) -> Result<BTreeMap<usize, usize>> {
    if !ready.iter().any(|one| needs_yes(&one.plan.act)) {
        return Ok(BTreeMap::new());
    }
    let (app, root) = with_desk(&call.app, |desk| (desk.name(&call.by), desk.root.clone()))?;
    let (places, parts) = parts_of(ready);
    let mut all = lock(&PROGRESS);
    all.retain(|progress| progress.ended.is_none_or(|at| at.elapsed() < PROGRESS_KEPT));
    all.push(Progress { id: call.action, app, root, owner: call.owner.clone(), parts, ended: None });
    Ok(places)
}

fn parts_of(ready: &[Ready]) -> (BTreeMap<usize, usize>, Vec<Part>) {
    let shown = ready.iter().enumerate().filter(|(_, one)| one.not.is_none() && one.plan.act.kind != "react");
    let (places, parts): (Vec<usize>, Vec<Part>) = shown.map(|(at, one)| (at, Part { act: one.plan.act.clone(), now: Now::Waiting })).unzip();
    (places.into_iter().enumerate().map(|(part, at)| (at, part)).collect(), parts)
}

/// What the window shows of `progress`; `going_up` says whether an order
/// that was placed isn't on the order book yet.
fn shown(progress: &Progress, going_up: impl Fn(&str) -> bool) -> Value {
    let part = |part: &Part| {
        let (state, why) = match &part.now {
            Now::Waiting => ("waiting", None),
            Now::Doing => ("doing", None),
            Now::Done(Some(order)) if going_up(order) => ("listing", None),
            Now::Done(_) => ("done", None),
            Now::Not(why) => ("not", Some(why)),
        };
        json!({ "act": part.act, "state": state, "why": why })
    };
    json!({ "id": progress.id, "app": progress.app, "parts": progress.parts.iter().map(part).collect::<Vec<_>>() })
}

/// How far the changes the person allowed are, the oldest first.
#[tauri::command]
pub async fn ai_progress() -> Vec<Value> {
    let all = || lock(&PROGRESS).iter().map(|progress| shown(progress, |order| exchange_cmd::ai::going_up(&progress.root, &progress.owner, order))).collect();
    tauri::async_runtime::spawn_blocking(all).await.unwrap_or_default()
}

// ---- Settings --------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Request {
    State,
    Connect { app: String },
    Disconnect { app: String },
    Trade { on: bool },
    Community { on: bool },
    Stop,
    Start,
}

/// Settings, Connect your AI: does what the person asked there and answers
/// how things stand.
#[tauri::command]
pub async fn ai_request(app: AppHandle, generation: u64, request: Request) -> Result<Value> {
    // Stop never waits for anything.
    if let Request::Stop = request {
        stop(&app)?;
    }
    crate::check_session(app.clone(), generation).map_err(str::to_string)?;
    tauri::async_runtime::spawn_blocking(move || {
        if available(&app) {
            change(&app, request)?;
        }
        state(&app)
    })
    .await
    .map_err(|_| "unavailable".to_string())?
}

/// Ends everything an AI has going, as far as it can still be ended.
fn end_all() {
    STOPS.fetch_add(1, Ordering::AcqRel);
    social::stop_uploads();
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

/// The person locked the wallet: it is opened again with the next trade.
pub fn locked() {
    if let Some(desk) = lock(&DESK).as_mut() {
        desk.approval = None;
    }
    end_all();
}

fn change(app: &AppHandle, request: Request) -> Result<()> {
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
        Request::Trade { on } => with_desk(app, |desk| {
            desk.settings.trading = on;
            if !on {
                desk.approval = None;
            }
            desk.save_settings()
        })?,
        Request::Community { on } => {
            if !on {
                social::stop_uploads();
            }
            with_desk(app, |desk| {
                desk.settings.community = on;
                desk.save_settings()
            })?
        }
    }
}

/// Everything the settings page shows (services/ai.ts, `AiState`).
fn state(app: &AppHandle) -> Result<Value> {
    let found = connect::apps();
    let line = connect::line("other");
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
        json!({
            "available": available(app),
            "running": desk.settings.running,
            "trade": desk.settings.trading,
            "community": desk.settings.community,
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
