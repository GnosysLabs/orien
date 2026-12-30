//! The wallet's own record of payments, kept in `activity.json` in the
//! app's folder, one list per wallet address.
//!
//! Sent payments are recorded in full the moment they are final. Received
//! coins come from the validators' history of the account, one line per
//! payment and one per hour's mining reward, fee share, refund or unstaked
//! coins. Validators keep that history only from the version that added it,
//! so anything history does not explain is worked out from the balance: when
//! it rises by more than the app can explain, the difference was received.

use orien_ledger::{AccountId, COIN, Fees, Income};
use orien_net::history::Received;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Sent,
    Received,
}

/// Where received coins came from, when the validators' history says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Payment,
    Claim,
    Refund,
    Fees,
    Mining,
    Unstaked,
}

impl From<Income> for Kind {
    fn from(income: Income) -> Self {
        match income {
            Income::Payment => Kind::Payment,
            Income::Claim => Kind::Claim,
            Income::Refund => Kind::Refund,
            Income::Fees => Kind::Fees,
            Income::Mining => Kind::Mining,
            Income::Unstaked => Kind::Unstaked,
            // Shown as sent, not received: `entry` gives it no kind.
            Income::Sent => Kind::Payment,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    pub direction: Direction,
    pub amount: u64,
    /// The fee this wallet paid, for payments it sent.
    #[serde(default)]
    pub fee: u64,
    /// The other side's address, where known.
    pub counterparty: Option<String>,
    /// Seconds since 1970.
    pub time: u64,
    /// For received coins the validators' history explains.
    #[serde(default)]
    pub kind: Option<Kind>,
    /// The order behind it, as "sender/number", to match an entry seen
    /// while its hour was under way with the same entry once it closed.
    #[serde(default)]
    pub order: Option<String>,
    /// For an order this app made that was not a payment: "staked" for
    /// coins put behind a validator (the amount), "unstake" for coins asked
    /// back from behind one and "commission" for a validator's commission
    /// (both only their fee). [`SELL`] and [`SOLD`] are trades on the
    /// Exchange. [`STAKED_ELSEWHERE`] and [`STAKING_ELSEWHERE`] are orders
    /// another device made. A word rather than a kind, so that an older
    /// copy of the app reading this file shows the line as a payment
    /// instead of failing to read the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// The note of ORN locked in a sell order on the Exchange.
pub const SELL: &str = "sell";
/// The note of ORN sold into someone's buy order on the Exchange.
pub const SOLD: &str = "sold";
/// The note of coins another device staked, worked out from the balance:
/// the validators' history has no record of staking orders.
pub const STAKED_ELSEWHERE: &str = "staked-elsewhere";
/// The note of the fees of staking orders another device made that staked
/// nothing: coins asked back, or a commission set.
pub const STAKING_ELSEWHERE: &str = "staking-elsewhere";
/// The most staking orders one line is taken to be the fees of.
const MOST_ORDERS: u64 = 20;

/// The Market's answer about the signed-in account's trades
/// (`GET /api/market/swaps/locks`).
pub const TRADES: &str = "swaps/locks";

/// What is known of this wallet's trades on the Exchange. The validators'
/// history calls every order that took coins out of the balance "sent".
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Trades {
    /// The accounts its sell orders lock their ORN to: one made for each, and
    /// used for nothing else.
    pub agents: BTreeSet<String>,
    /// Orders ("sender/number") that locked ORN for one buyer.
    pub sold: BTreeSet<String>,
}

impl Trades {
    pub fn from_market(answer: &serde_json::Value) -> Trades {
        let all = |name: &str| answer[name].as_array().into_iter().flatten().filter_map(|text| text.as_str().map(str::to_owned)).collect();
        Trades { agents: all("agents"), sold: all("sold") }
    }

    pub fn add(&mut self, more: Trades) {
        self.agents.extend(more.agents);
        self.sold.extend(more.sold);
    }
}

/// What came back of coins this account had locked, by the order that locked
/// them: only the Exchange locks coins, so that order was a sell order.
fn returned(received: &[Received]) -> BTreeMap<(AccountId, u64), u64> {
    received.iter().filter(|item| item.income == Income::Refund).filter_map(|item| Some((item.order?, item.amount))).collect()
}

/// The number in "sender/number".
fn number(order: &str) -> Option<u64> {
    order.rsplit_once('/')?.1.parse().ok()
}

/// Whether the account sent an order numbered `asked` or later that may have
/// been a trade, for all that history and `trades` say. The network and the
/// Market are asked about its trades when there is one.
pub(crate) fn unexplained(account: &Account, received: &[Received], trades: &Trades, asked: u64) -> bool {
    let back = returned(received);
    let ended = |order: &str| back.keys().any(|(from, seq)| format!("{from}/{seq}") == order);
    let kept = account.entries.iter().filter(|e| e.direction == Direction::Sent && e.note.is_none()).any(|e| {
        e.order.as_deref().is_some_and(|order| number(order).is_some_and(|seq| seq >= asked) && !trades.sold.contains(order) && !ended(order))
            && !e.counterparty.as_ref().is_some_and(|to| trades.agents.contains(to))
    });
    kept || received.iter().filter(|item| item.income == Income::Sent).any(|item| {
        item.order.is_some_and(|(from, seq)| seq >= asked && !back.contains_key(&(from, seq)) && !trades.sold.contains(&format!("{from}/{seq}")))
            && !item.counterparty.is_some_and(|to| trades.agents.contains(&to.to_string()))
    })
}

/// The number after the newest order this account sent in an hour that has
/// closed: once the network and the Market were asked about its trades, none
/// up to there needs asking about again.
pub(crate) fn asked_to(account: &Account, received: &[Received]) -> u64 {
    let heard = received.iter().filter(|item| item.income == Income::Sent && item.time.is_some()).filter_map(|item| Some(item.order?.1));
    let kept = account.entries.iter().filter(|e| e.direction == Direction::Sent && e.kind.is_none()).filter_map(|e| number(e.order.as_deref()?));
    heard.chain(kept).max().map_or(0, |last| last + 1)
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Account {
    /// The balance the app can explain: the last one it saw, plus what
    /// history has added and less what this app has sent since. `None`
    /// until it has seen one.
    expected: Option<i128>,
    /// Oldest first.
    entries: Vec<Entry>,
    /// The epoch to ask the validators' history from next; `None` until
    /// a validator first answered.
    #[serde(default)]
    pub(crate) history: Option<u64>,
    /// History for the hour under way, replaced on every look until the
    /// hour closes and its entries move to `entries`.
    #[serde(default)]
    open: Vec<Entry>,
    /// A difference from the balance history has not explained yet, seen
    /// once. It is recorded when the next look sees the same difference,
    /// so a payment landing between the two questions is not counted twice.
    #[serde(default)]
    suspect: Option<i128>,
    /// The hour that just closed is not in the validators' history yet, so
    /// a rise in the balance may be its reward: wait for history rather
    /// than record it from the balance.
    #[serde(default)]
    waiting: bool,
    /// Lines worked out from the balance have been matched once against
    /// the whole of the validators' history.
    #[serde(default)]
    repaired: bool,
    /// Payments sent from another device that 1.6.0 showed three times
    /// (from the balance, from history, and a correction) are one line.
    #[serde(default)]
    collapsed: bool,
    /// The wallet's past from before this app kept a record of it has been
    /// read from history: a book started by a version before 1.6.0 began at
    /// the hour it was first opened.
    #[serde(default)]
    past_read: bool,
    /// The network and the Market were asked about this account's trades
    /// after every order with a lower number was final (see [`asked_to`]).
    #[serde(default)]
    trades_asked: u64,
    /// Everything the wallet had staked, coins on their way back included,
    /// when the balance was `expected`. `None` until the app has seen it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    staked: Option<u128>,
    /// Lines from before `staked` was kept have been told from staking once.
    #[serde(default)]
    named: bool,
}

/// How far apart a line worked out from the balance and history's record
/// of the same payment can be, in seconds.
const SAME_PAYMENT_WITHIN: u64 = 3 * 60 * 60;

/// Whether a line was worked out from the balance alone.
fn from_balance(entry: &Entry) -> bool {
    entry.kind.is_none() && entry.order.is_none() && entry.counterparty.is_none() && entry.fee == 0
}

/// Whether an amount is the fees of a few staking orders, which each pay the
/// least fee.
fn only_fees(amount: u128, least: u64) -> bool {
    least > 0 && amount.is_multiple_of(least as u128) && (1..=MOST_ORDERS as u128).contains(&(amount / least as u128))
}

/// Whether an amount is what a payment of a plain number of ORN, with two
/// decimals at most, takes with its fee: 980.02 takes 981.00002.
fn plain_payment(amount: u64, fees: &Fees) -> bool {
    let paid = (amount as u128 * 1_000_000 / (1_000_000 + fees.rate as u128)) as u64;
    paid.is_multiple_of(COIN / 100) && paid + fees.on(&orien_ledger::Kind::Payment, paid) == amount
}

/// The note of a line worked out from the balance, as far as its amount
/// tells, for a wallet with `staked` now. `None` when it may be a payment.
/// Any payment takes more than one least fee. Two or more could be a tiny
/// one, so they take a wallet that stakes, and history, which has payments.
fn by_amount(amount: u64, staked: Option<u128>, fees: &Fees, history: bool) -> Option<&'static str> {
    let staked = staked.unwrap_or(0);
    if only_fees(amount as u128, fees.min) {
        return (amount == fees.min || history && staked > 0).then_some(STAKING_ELSEWHERE);
    }
    // A payment's fee is a share of it, or a whole ORN: with it, hardly any
    // amount someone would type comes to a whole number and a few least fees.
    let (whole, rest) = (amount - amount % COIN, amount % COIN);
    (whole > 0 && staked >= whole as u128 && only_fees(rest as u128, fees.min) && !plain_payment(amount, fees)).then_some(STAKED_ELSEWHERE)
}

/// The note of a fall in the balance history doesn't explain, given what the
/// wallet had staked before it and has now.
fn fell(amount: u64, before: Option<u128>, now: Option<u128>, fees: &Fees, history: bool) -> Option<&'static str> {
    let (Some(before), Some(now)) = (before, now) else { return by_amount(amount, now, fees, history) };
    match now.checked_sub(before).filter(|rise| *rise > 0) {
        // Staked: what left the balance is there now, but for the fees.
        Some(rise) => (amount as u128).checked_sub(rise).is_some_and(|paid| only_fees(paid, fees.min)).then_some(STAKED_ELSEWHERE),
        // Nothing was staked, whatever the amount looks like.
        None => by_amount(amount, Some(now), fees, history).filter(|note| *note == STAKING_ELSEWHERE),
    }
}

/// Names the lines recorded before the app kept what is staked, once it
/// knows the wallet stakes. Only their words change.
fn name(account: &mut Account, staked: Option<u128>, fees: &Fees) {
    let history = account.history.is_some();
    for line in account.entries.iter_mut().filter(|e| e.direction == Direction::Sent && e.note.is_none() && from_balance(e)) {
        line.note = by_amount(line.amount, staked, fees, history).map(str::to_owned);
    }
    account.named = staked.is_some_and(|staked| staked > 0);
}

/// The line worked out from the balance for the payment history now
/// describes, if there is one: same direction, the same amount with the
/// fee, and recorded around the same time.
fn guessed<'a>(entries: &'a mut [Entry], line: &Entry, seen: u64) -> Option<&'a mut Entry> {
    let total = line.amount.saturating_add(line.fee);
    entries
        .iter_mut()
        .rev()
        .find(|e| e.direction == line.direction && from_balance(e) && e.amount == total && e.time.abs_diff(seen) <= SAME_PAYMENT_WITHIN)
}

/// Undoes what 1.6.0 did with a payment sent from another device: a Sent
/// line from the balance, history's Sent line for the same payment, and
/// often a Received line from the balance correcting the double count. One
/// line is left, history's, at the time the balance first showed it.
fn collapse(account: &mut Account) {
    let mut index = 0;
    while index < account.entries.len() + account.open.len() {
        let line = if index < account.entries.len() { &account.entries[index] } else { &account.open[index - account.entries.len()] };
        index += 1;
        if line.direction != Direction::Sent || line.order.is_none() {
            continue;
        }
        let (total, time) = (line.amount.saturating_add(line.fee), line.time);
        let near = |e: &Entry| e.amount == total && from_balance(e) && e.time.abs_diff(time) <= SAME_PAYMENT_WITHIN;
        let Some(guess) = account.entries.iter().position(|e| e.direction == Direction::Sent && near(e)) else { continue };
        let first_seen = account.entries[guess].time;
        account.entries.remove(guess);
        match account.entries.iter().position(|e| e.direction == Direction::Received && near(e)) {
            Some(correction) => {
                account.entries.remove(correction);
            }
            // Not corrected yet: the app expects the payment taken twice.
            None => {
                if let Some(expected) = &mut account.expected {
                    *expected += total as i128;
                }
                account.suspect = None;
            }
        }
        index = 0;
        if let Some(line) = account.entries.iter_mut().chain(account.open.iter_mut()).find(|e| e.direction == Direction::Sent && e.order.is_some() && e.amount.saturating_add(e.fee) == total && e.time == time) {
            line.time = first_seen.min(line.time);
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Book(BTreeMap<String, Account>);

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

fn load(dir: &Path) -> Book {
    fs::read(dir.join("activity.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn save(dir: &Path, book: &Book) {
    if let Ok(text) = serde_json::to_string_pretty(book) {
        let temporary = dir.join("activity.json.new");
        if fs::write(&temporary, text).is_ok() {
            let _ = fs::rename(temporary, dir.join("activity.json"));
        }
    }
}

/// Records a payment this app sent, once it is final.
pub fn sent(dir: &Path, address: &str, amount: u64, fee: u64, to: &str, seq: Option<u64>) {
    sent_as(dir, address, amount, fee, to, seq, None);
}

/// Records an order this app sent, once it is final: a payment, or with a
/// `note` a staking order, whose `amount` is what left the balance (the
/// coins staked, or nothing when only a fee was paid).
pub fn sent_as(dir: &Path, address: &str, amount: u64, fee: u64, to: &str, seq: Option<u64>, note: Option<&str>) {
    let mut book = load(dir);
    let account = book.0.entry(address.to_owned()).or_default();
    account.entries.push(Entry {
        direction: Direction::Sent,
        amount,
        fee,
        counterparty: Some(to.to_owned()),
        time: now(),
        kind: None,
        order: seq.map(|seq| format!("{address}/{seq}")),
        note: note.map(str::to_owned),
    });
    if let Some(expected) = &mut account.expected {
        *expected -= amount as i128 + fee as i128;
    }
    if let Some(staked) = account.staked.as_mut().filter(|_| note == Some("staked")) {
        *staked += amount as u128;
    }
    save(dir, &book);
}

/// The epoch to ask the validators' history from, if they have answered
/// before.
pub fn history_from(dir: &Path, address: &str) -> Option<u64> {
    load(dir).0.get(address).and_then(|account| account.history)
}

/// An entry for what the validators' history says: received, or sent by
/// this account (from anywhere, this app or another), with the fee it paid.
fn entry(item: &Received, time: u64, fee_of: &dyn Fn(u64) -> u64, trades: &Trades, back: &BTreeMap<(AccountId, u64), u64>) -> Entry {
    let order = item.order.map(|(from, seq)| format!("{from}/{seq}"));
    let sent = item.income == Income::Sent;
    let note = match &order {
        Some(order) if sent && trades.sold.contains(order) => Some(SOLD),
        _ if sent && item.counterparty.is_some_and(|to| trades.agents.contains(&to.to_string())) => Some(SELL),
        _ if sent && item.order.is_some_and(|order| back.contains_key(&order)) => Some(SELL),
        _ => None,
    };
    // Placing a sell order costs the least fee, whatever it locks. Orders
    // from before ORN were locked when listed paid what a payment does, and
    // came back whole.
    let least = note == Some(SELL)
        && (item.counterparty.is_some_and(|to| trades.agents.contains(&to.to_string()))
            || item.order.and_then(|order| back.get(&order)).is_some_and(|amount| *amount != item.amount));
    Entry {
        direction: if sent { Direction::Sent } else { Direction::Received },
        amount: item.amount,
        fee: if sent { fee_of(if least { 0 } else { item.amount }) } else { 0 },
        counterparty: item.counterparty.map(|id| id.to_string()),
        time,
        kind: if sent { None } else { Some(item.income.into()) },
        order,
        note: note.map(str::to_owned),
    }
}

/// What an entry did to the balance.
fn effect(entry: &Entry) -> i128 {
    match entry.direction {
        Direction::Received => entry.amount as i128,
        Direction::Sent => -(entry.amount as i128 + entry.fee as i128),
    }
}

/// What the validators' history said, from the epoch `history_from` gave
/// (or from the start, the first time), up to `epoch`, the one under way.
/// `unknown` lists the closed epochs it has not recorded yet. `fee_of` is
/// the fee a payment of an amount paid, for what this account sent.
/// `trades` is what `trades_for` gave.
pub fn heard(dir: &Path, address: &str, epoch: u64, unknown: &[u64], received: Vec<Received>, fee_of: &dyn Fn(u64) -> u64, (trades, asked): (Trades, u64)) {
    let mut book = load(dir);
    let account = book.0.entry(address.to_owned()).or_default();
    account.trades_asked = asked;
    merge_history(account, epoch, unknown, received, fee_of, &trades);
    save(dir, &book);
}

/// What `heard` needs to know of this wallet's trades, and how far that goes.
/// `ask` asks the network and the Market, and says whether both answered; it
/// is only called when the wallet sent an order that may be a trade.
pub fn trades_for(dir: &Path, address: &str, received: &[Received], ask: &dyn Fn() -> (Trades, bool)) -> (Trades, u64) {
    let mut trades = Trades::default();
    let account = load(dir).0.remove(address).unwrap_or_default();
    let mut asked = account.trades_asked;
    if unexplained(&account, received, &trades, asked) {
        let whole;
        (trades, whole) = ask();
        if whole {
            asked = asked.max(asked_to(&account, received));
        }
    }
    (trades, asked)
}

/// Apply validator results in memory. Only the owning wallet persists the book.
pub(crate) fn merge_history(account: &mut Account, epoch: u64, unknown: &[u64], received: Vec<Received>, fee_of: &dyn Fn(u64) -> u64, trades: &Trades) {
    let back = returned(&received);
    // A sell order recorded before anything said it was one. What it did to
    // the balance was settled then, so only its words change.
    let ended: BTreeSet<String> = back.keys().map(|(from, seq)| format!("{from}/{seq}")).collect();
    for line in account.entries.iter_mut().filter(|e| e.direction == Direction::Sent && e.note.is_none()) {
        if line.order.as_ref().is_some_and(|order| trades.sold.contains(order)) {
            line.note = Some(SOLD.to_owned());
        } else if line.order.as_ref().is_some_and(|order| ended.contains(order)) || line.counterparty.as_ref().is_some_and(|to| trades.agents.contains(to)) {
            line.note = Some(SELL.to_owned());
        }
    }
    if !account.collapsed {
        collapse(account);
        account.collapsed = true;
    }
    // Just after a checkpoint, the validators may not have written the hour
    // it closed yet. Keep that hour (and later ones) open, to ask about it
    // again, rather than move past it and lose its entries. An older hour
    // still missing was never recorded: the balance explains it instead.
    let last_closed = epoch.saturating_sub(1);
    let cut = if unknown.contains(&last_closed) && last_closed > 0 { last_closed } else { epoch };
    account.waiting = cut < epoch;
    // What this app sent and recorded itself: history's record of the same
    // payment is the same line, not another. What comes back of a sell order
    // bears that order's number too, and is a line of its own.
    let known: Vec<(Direction, String)> = account.entries.iter().filter_map(|e| Some((e.direction, e.order.clone()?))).collect();
    let is_known = |line: &Entry| line.order.as_ref().is_some_and(|o| known.iter().any(|(direction, order)| *direction == line.direction && order == o));
    let seen = now();
    if account.history.is_none() {
        // The first answer, for a wallet new to this app or restored: all of
        // history from the start, so its past shows here too. Closed hours
        // are already in the balance the app sees; the hour under way is kept
        // open, and counted on top of the balance the app last saw, as it
        // came in after it.
        for item in &received {
            let line = entry(item, item.time.unwrap_or(seen), fee_of, trades, &back);
            if is_known(&line) {
                continue;
            }
            if item.epoch < cut && item.time.is_some() {
                account.entries.push(line);
            } else {
                account.open.push(line);
            }
        }
        let held: i128 = account.open.iter().map(effect).sum();
        if let Some(expected) = &mut account.expected {
            *expected += held;
        }
        account.history = Some(cut);
        account.past_read = true;
        return;
    }
    let old_open = std::mem::take(&mut account.open);
    let opened = |line: &Entry| line.order.as_ref().and_then(|order| old_open.iter().find(|e| e.direction == line.direction && e.order.as_ref() == Some(order)));
    let mut added: i128 = -old_open.iter().map(effect).sum::<i128>();
    for item in received {
        let mut line = entry(&item, item.time.unwrap_or(seen), fee_of, trades, &back);
        if is_known(&line) {
            continue;
        }
        // A payment seen while its hour was under way keeps the time it
        // was seen; the rest are dated by the checkpoint that closed them.
        let opened = opened(&line);
        if let Some(before) = opened {
            line.time = before.time;
            // Nor does it forget what it was when this look couldn't ask.
            if line.note.is_none() && before.note.is_some() {
                (line.note, line.fee) = (before.note.clone(), before.fee);
            }
        }
        // Newly heard of, but the balance already showed it: it becomes
        // that line, at the time it was first seen. The balance counted it
        // already, so it changes nothing the app expects.
        if opened.is_none()
            && let Some(guess) = guessed(&mut account.entries, &line, seen)
        {
            *guess = Entry { time: guess.time, ..line };
            continue;
        }
        added += effect(&line);
        if item.epoch < cut && item.time.is_some() {
            account.entries.push(line);
        } else {
            account.open.push(line);
        }
    }
    if let Some(expected) = &mut account.expected {
        *expected += added;
    }
    account.history = Some(account.history.map_or(cut, |from| from.max(cut)));
}

/// Whether the wallet's past, from before this app kept a record, still
/// needs reading from history.
pub fn needs_past(dir: &Path, address: &str) -> bool {
    load(dir).0.get(address).is_some_and(|account| account.history.is_some() && !account.past_read)
}

/// Adds what history holds from before the first line this app recorded:
/// the wallet's past, which the balance already includes, so nothing the
/// app expects changes. Nothing on or after that first line is touched, so
/// nothing shows twice. Done once per wallet.
pub fn past(dir: &Path, address: &str, history: Vec<Received>, fee_of: &dyn Fn(u64) -> u64) {
    let mut book = load(dir);
    let Some(account) = book.0.get_mut(address) else { return };
    let first = account.entries.iter().chain(&account.open).map(|e| e.time).min().unwrap_or(u64::MAX);
    let orders: Vec<(Direction, String)> = account.entries.iter().chain(&account.open).filter_map(|e| Some((e.direction, e.order.clone()?))).collect();
    let back = returned(&history);
    let mut earlier: Vec<Entry> = history
        .iter()
        .filter_map(|item| item.time.filter(|time| *time < first).map(|time| entry(item, time, fee_of, &Trades::default(), &back)))
        .filter(|line| !line.order.as_ref().is_some_and(|o| orders.contains(&(line.direction, o.clone()))))
        .collect();
    earlier.append(&mut account.entries);
    account.entries = earlier;
    account.past_read = true;
    save(dir, &book);
}

/// Whether lines worked out from the balance still need matching against
/// the validators' history.
pub fn needs_repair(dir: &Path, address: &str) -> bool {
    load(dir).0.get(address).is_some_and(|account| {
        !account.repaired && account.entries.iter().any(|e| e.direction == Direction::Received && e.kind.is_none())
    })
}

/// Gives a line worked out from the balance what the validators' history
/// says it was, where history has an entry of exactly that amount: such as
/// a mining reward recorded before the app read history for its hour.
/// Amounts to the last unit don't match by chance. Each history entry
/// explains one line at most, and lines history already explains are left
/// as they are. Done once per wallet.
pub fn repair(dir: &Path, address: &str, history: Vec<Received>) {
    let mut book = load(dir);
    let Some(account) = book.0.get_mut(address) else { return };
    let explained: Vec<Option<String>> = account.entries.iter().filter(|e| e.kind.is_some()).map(|e| e.order.clone()).collect();
    let mut taken = vec![false; history.len()];
    // History entries already shown as their own lines are not used again.
    for (index, item) in history.iter().enumerate() {
        let order = item.order.map(|(from, seq)| format!("{from}/{seq}"));
        if order.is_some() && explained.contains(&order) {
            taken[index] = true;
        }
    }
    for entry in account.entries.iter_mut().filter(|e| e.direction == Direction::Received && e.kind.is_none()) {
        let found = history.iter().enumerate().find(|(index, item)| !taken[*index] && item.time.is_some() && item.amount == entry.amount);
        if let Some((index, item)) = found {
            taken[index] = true;
            entry.kind = Some(item.income.into());
            entry.counterparty = item.counterparty.map(|id| id.to_string());
            entry.order = item.order.map(|(from, seq)| format!("{from}/{seq}"));
        }
    }
    account.repaired = true;
    save(dir, &book);
}

/// Compares a fresh balance with what the app expected, and records the
/// difference: more than expected was received; less was sent from
/// somewhere else, such as another copy of the wallet or the `orien` command.
/// While the validators' history is in use, a difference is only recorded
/// once two looks in a row agree on it. `staked` is everything the wallet has
/// staked, coins on their way back included, where known, and `fees` the
/// network's: they tell staking on another device from a payment, and change
/// nothing but the line's note.
pub fn observe(dir: &Path, address: &str, balance: i128, staked: Option<u128>, fees: &Fees) {
    let mut book = load(dir);
    let account = book.0.entry(address.to_owned()).or_default();
    if !account.named {
        name(account, staked, fees);
    }
    match account.expected {
        Some(expected) if balance != expected => {
            let difference = balance - expected;
            // Only for this look: `heard` sets it again on the next.
            if account.history.is_some() && std::mem::take(&mut account.waiting) {
                account.suspect = None;
                save(dir, &book);
                return;
            }
            if account.history.is_some() && account.suspect != Some(difference) {
                account.suspect = Some(difference);
                save(dir, &book);
                return;
            }
            let (direction, amount) = match difference > 0 {
                true => (Direction::Received, difference),
                false => (Direction::Sent, -difference),
            };
            let amount = amount.min(u64::MAX as i128) as u64;
            let note = match direction {
                Direction::Sent => fell(amount, account.staked, staked, fees, account.history.is_some()),
                Direction::Received => None,
            };
            account.entries.push(Entry {
                direction,
                amount,
                fee: 0,
                counterparty: None,
                time: now(),
                kind: None,
                order: None,
                note: note.map(str::to_owned),
            });
        }
        _ => {}
    }
    account.suspect = None;
    account.expected = Some(balance);
    // Kept with the balance it goes with: while a fall waits for its second
    // look, what was staked before it is still needed.
    account.staked = staked.or(account.staked);
    save(dir, &book);
}

/// Every recorded payment for an address, newest first.
pub fn list(dir: &Path, address: &str) -> Vec<Entry> {
    newest_first(load(dir).0.remove(address).unwrap_or_default())
}

pub(crate) fn newest_first(account: Account) -> Vec<Entry> {
    let mut entries: Vec<Entry> = account.entries.into_iter().chain(account.open).collect();
    // Newest first; the sort is stable, so of entries with the same time
    // the one recorded last comes first.
    entries.reverse();
    entries.sort_by_key(|entry: &Entry| std::cmp::Reverse(entry.time));
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(item: &Received, time: u64, fee_of: &dyn Fn(u64) -> u64) -> Entry {
        super::entry(item, time, fee_of, &Trades::default(), &BTreeMap::new())
    }

    fn heard(dir: &Path, address: &str, epoch: u64, unknown: &[u64], received: Vec<Received>, fee_of: &dyn Fn(u64) -> u64) {
        let trades = trades_for(dir, address, &received, &|| (Trades::default(), true));
        super::heard(dir, address, epoch, unknown, received, fee_of, trades);
    }

    fn observe(dir: &Path, address: &str, balance: i128) {
        super::observe(dir, address, balance, None, &Fees::NONE);
    }

    fn kinds(dir: &Path) -> Vec<(String, u64, bool)> {
        list(dir, "me")
            .into_iter()
            .map(|e| (format!("{:?}", matches!(e.direction, Direction::Sent)), e.amount, e.counterparty.is_some()))
            .collect()
    }

    #[test]
    fn works_out_received_and_outside_payments_from_the_balance() {
        let dir = std::env::temp_dir().join(format!("orien-activity-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let _ = fs::remove_file(dir.join("activity.json"));

        observe(&dir, "me", 1000); // first sight: nothing to record
        assert!(list(&dir, "me").is_empty());

        sent(&dir, "me", 250, 5, "them", None); // this app sends 250 with a fee of 5
        observe(&dir, "me", 745); // the balance agrees: nothing new
        observe(&dir, "me", 845); // 100 more than expected: received
        observe(&dir, "me", 795); // 50 less: sent from elsewhere
        observe(&dir, "me", 795);

        // Newest first: (is sent, amount, sender or recipient known)
        assert_eq!(
            kinds(&dir),
            vec![("true".into(), 50, false), ("false".into(), 100, false), ("true".into(), 250, true)]
        );
        assert!(list(&dir, "someone else").is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_reward_of_the_hour_history_starts_in_comes_from_history() {
        let dir = std::env::temp_dir().join(format!("orien-history-first-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let _ = fs::remove_file(dir.join("activity.json"));
        let lines = || list(&dir, "me").into_iter().map(|e| (e.direction, e.kind, e.amount)).collect::<Vec<_>>();

        // Before history: the balance, 1000.
        observe(&dir, "me", 1000);
        // The first answer, mid-epoch 16, with a payment of 25 under way.
        heard(&dir, "me", 16, &[], vec![got(16, false, Income::Payment, 25, Some(1))], &|_| 0);
        observe(&dir, "me", 1025);
        observe(&dir, "me", 1025);
        assert_eq!(lines(), vec![(Direction::Received, Some(Kind::Payment), 25)]);
        // Epoch 16 closes with a mining reward of 240: from history, labelled
        // so, with nothing from the balance and no phantom Sent.
        let closed = vec![got(16, true, Income::Payment, 25, Some(1)), got(16, true, Income::Mining, 240, None)];
        heard(&dir, "me", 17, &[], closed.clone(), &|_| 0);
        observe(&dir, "me", 1265);
        heard(&dir, "me", 17, &[], vec![], &|_| 0);
        observe(&dir, "me", 1265);
        let now = lines();
        assert_eq!(now.len(), 2, "{now:?}");
        assert!(now.contains(&(Direction::Received, Some(Kind::Mining), 240)));
        assert!(now.iter().all(|line| line.1.is_some() && line.0 == Direction::Received));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn lines_from_the_balance_take_what_history_says_they_were() {
        let dir = std::env::temp_dir().join(format!("orien-history-repair-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let _ = fs::remove_file(dir.join("activity.json"));
        // Three lines from the balance: two rewards history knows, and one
        // from before it kept any.
        observe(&dir, "me", 1000);
        for balance in [1106, 1304, 1545] {
            observe(&dir, "me", balance);
        }
        assert!(needs_repair(&dir, "me"));
        repair(&dir, "me", vec![got(15, true, Income::Mining, 198, None), got(16, true, Income::Mining, 241, None)]);
        let lines: Vec<_> = list(&dir, "me").into_iter().map(|e| (e.kind, e.amount)).collect();
        assert_eq!(lines, vec![(Some(Kind::Mining), 241), (Some(Kind::Mining), 198), (None, 106)]);
        assert!(!needs_repair(&dir, "me"), "once");
        fs::remove_dir_all(&dir).unwrap();
    }

    fn sent_item(epoch: u64, amount: u64, seq: u64) -> Received {
        let me: orien_ledger::AccountId = orien_crypto::Hash32([1; 32]);
        let them: orien_ledger::AccountId = orien_crypto::Hash32([9; 32]);
        Received { epoch, time: Some(1_000 + epoch), income: Income::Sent, amount, counterparty: Some(them), order: Some((me, seq)) }
    }

    #[test]
    fn a_restored_wallet_shows_its_past_and_nothing_twice() {
        let dir = std::env::temp_dir().join(format!("orien-history-restore-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let _ = fs::remove_file(dir.join("activity.json"));
        let me = orien_crypto::Hash32([1; 32]).to_string();
        let fee = |amount: u64| amount / 1000;
        let lines = || list(&dir, &me).into_iter().map(|e| (e.direction, e.kind, e.amount)).collect::<Vec<_>>();

        // Restored: the first answer brings the whole past, received and sent.
        heard(&dir, &me, 20, &[], vec![got(12, true, Income::Mining, 500, None), sent_item(15, 100, 1)], &fee);
        observe(&dir, &me, 399_900);
        let now = lines();
        assert_eq!(now.len(), 2, "{now:?}");
        assert!(now.contains(&(Direction::Sent, None, 100)) && now.contains(&(Direction::Received, Some(Kind::Mining), 500)));

        // This app sends 40 as payment number 2; history then reports it.
        sent(&dir, &me, 40, 1, "them", Some(2));
        observe(&dir, &me, 399_859);
        heard(&dir, &me, 21, &[], vec![sent_item(20, 40, 2)], &fee);
        observe(&dir, &me, 399_859);
        assert_eq!(lines().iter().filter(|l| l.2 == 40).count(), 1, "one line for one payment");

        // Sent from elsewhere (the orien command): from history, as sent,
        // and nothing guessed from the balance.
        heard(&dir, &me, 22, &[], vec![sent_item(21, 1000, 3)], &fee);
        observe(&dir, &me, 399_859 - 1001);
        observe(&dir, &me, 399_859 - 1001);
        let now = lines();
        assert!(now.contains(&(Direction::Sent, None, 1000)));
        assert_eq!(now.len(), 4, "{now:?}");
        fs::remove_dir_all(&dir).unwrap();
    }

    /// One payment sent from another device, 100 with a fee of 1: the
    /// balance shows it before history does. One Sent line, to its payee,
    /// dated when the balance showed it, and no correction afterwards.
    #[test]
    fn a_payment_sent_elsewhere_is_one_line() {
        let dir = std::env::temp_dir().join(format!("orien-sent-elsewhere-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let _ = fs::remove_file(dir.join("activity.json"));
        let me = orien_crypto::Hash32([1; 32]).to_string();
        let fee = |amount: u64| amount / 100;
        let look = |received: Vec<Received>, epoch: u64, balance: i128| {
            heard(&dir, &me, epoch, &[], received, &fee);
            observe(&dir, &me, balance);
        };
        let open = |seq| Received { time: None, ..sent_item(5, 100, seq) };

        observe(&dir, &me, 1000);
        look(vec![], 5, 1000);
        // Sent elsewhere: the balance drops by 101 before history has it.
        look(vec![], 5, 899);
        look(vec![], 5, 899);
        let first = list(&dir, &me);
        assert_eq!(first.len(), 1);
        let when = first[0].time;
        // History catches up, while the hour is under way, then once it closes.
        for _ in 0..3 {
            look(vec![open(3)], 5, 899);
        }
        look(vec![sent_item(5, 100, 3)], 6, 899);
        look(vec![], 6, 899);
        let now = list(&dir, &me);
        assert_eq!(now.len(), 1, "one payment, one line");
        let line = &now[0];
        assert_eq!((line.direction, line.amount, line.fee), (Direction::Sent, 100, 1));
        assert!(line.counterparty.is_some() && line.order.is_some());
        assert_eq!(line.time, when);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A book 1.6.0 left with three lines for that payment becomes one.
    #[test]
    fn three_lines_from_1_6_0_become_one() {
        let dir = std::env::temp_dir().join(format!("orien-collapse-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let me = orien_crypto::Hash32([1; 32]).to_string();
        let guess = |direction, time| Entry { direction, amount: 101, fee: 0, counterparty: None, time, kind: None, order: None, note: None };
        let t = now();
        let from_history = Entry { time: t + 700, ..entry(&sent_item(5, 100, 3), 0, &|a| a / 100) };
        let mut book = Book::default();
        book.0.insert(
            me.clone(),
            Account {
                expected: Some(899),
                entries: vec![guess(Direction::Sent, t), from_history, guess(Direction::Received, t + 760)],
                history: Some(6),
                ..Default::default()
            },
        );
        save(&dir, &book);
        heard(&dir, &me, 6, &[], vec![], &|a| a / 100);
        observe(&dir, &me, 899);
        observe(&dir, &me, 899);
        let now = list(&dir, &me);
        assert_eq!(now.len(), 1);
        assert_eq!((now[0].direction, now[0].amount, now[0].time), (Direction::Sent, 100, t));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A record started before 1.6.0 began at the hour the wallet was first
    /// opened: its past is read once, and nothing shows twice.
    #[test]
    fn an_older_record_gets_the_wallets_past_once() {
        let dir = std::env::temp_dir().join(format!("orien-past-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let _ = fs::remove_file(dir.join("activity.json"));
        let mut book = Book::default();
        let mining = |epoch, amount| Entry { kind: Some(Kind::Mining), ..entry(&got(epoch, true, Income::Mining, amount, None), 1_000 + epoch, &|_| 0) };
        book.0.insert("me".into(), Account { expected: Some(5000), entries: vec![mining(10, 300), mining(11, 310)], history: Some(12), ..Default::default() });
        save(&dir, &book);
        assert!(needs_past(&dir, "me"));
        let all: Vec<Received> = (7..12).map(|epoch| got(epoch, true, Income::Mining, 290 + epoch, None)).collect();
        past(&dir, "me", all, &|_| 0);
        let amounts: Vec<u64> = list(&dir, "me").iter().map(|e| e.amount).collect();
        assert_eq!(amounts, vec![310, 300, 299, 298, 297], "epochs 7 to 9 added, 10 and 11 not twice");
        assert!(!needs_past(&dir, "me"));
        fs::remove_dir_all(&dir).unwrap();
    }

    fn got(epoch: u64, closed: bool, income: Income, amount: u64, order: Option<u64>) -> Received {
        let payer: orien_ledger::AccountId = orien_crypto::Hash32([7; 32]);
        Received {
            epoch,
            time: closed.then_some(1_000 + epoch),
            income,
            amount,
            counterparty: order.map(|_| payer),
            order: order.map(|seq| (payer, seq)),
        }
    }

    #[test]
    fn one_line_per_payment_and_per_hours_reward_from_history() {
        let dir = std::env::temp_dir().join(format!("orien-history-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let _ = fs::remove_file(dir.join("activity.json"));
        let look = |history: Option<(u64, Vec<Received>)>, balance: i128| {
            if let Some((epoch, received)) = history {
                heard(&dir, "me", epoch, &[], received, &|_| 0);
            }
            observe(&dir, "me", balance);
        };
        let lines = || list(&dir, "me").into_iter().map(|e| (e.kind, e.amount)).collect::<Vec<_>>();

        // Before validators kept history: the balance explains it.
        look(None, 1000);
        look(None, 1100);
        assert_eq!(lines(), vec![(None, 100)]);

        // The first answer, in epoch 5 with a payment of 40 under way:
        // history starts with epoch 5, and the 40 is shown from it, once.
        look(Some((5, vec![got(5, false, Income::Payment, 40, Some(1))])), 1140);
        assert_eq!(history_from(&dir, "me"), Some(5));
        look(Some((5, vec![got(5, false, Income::Payment, 40, Some(1))])), 1140);
        assert_eq!(lines(), vec![(Some(Kind::Payment), 40), (None, 100)]);

        // Epoch 6 under way: epoch 5 closed, and a payment, shown at once.
        let epoch5 = got(5, true, Income::Payment, 40, Some(1));
        look(Some((6, vec![epoch5.clone(), got(6, false, Income::Payment, 30, Some(2))])), 1170);
        assert_eq!(lines()[0], (Some(Kind::Payment), 30));
        // Asked again in the same epoch: replaced, not doubled.
        look(Some((6, vec![got(6, false, Income::Payment, 30, Some(2))])), 1170);
        assert_eq!(lines().iter().filter(|line| line.1 == 40).count(), 1, "{:?}", lines());
        assert_eq!(lines().len(), 3);

        // Away for two hours: epochs 6 and 7 closed with mining rewards.
        look(
            Some((
                8,
                vec![
                    got(6, true, Income::Payment, 30, Some(2)),
                    got(6, true, Income::Mining, 12, None),
                    got(7, true, Income::Mining, 9, None),
                ],
            )),
            1191,
        );
        let now = lines();
        assert_eq!(now.len(), 5, "one line each, nothing guessed");
        assert!(now.contains(&(Some(Kind::Mining), 12)) && now.contains(&(Some(Kind::Mining), 9)));
        assert_eq!(now.iter().filter(|line| line.0 == Some(Kind::Payment)).count(), 2, "the 40 and the 30, once each");
        assert_eq!(history_from(&dir, "me"), Some(8));

        // A payment the balance shows before history does: not recorded
        // twice, once history catches up on the next look.
        look(Some((8, vec![])), 1201);
        look(Some((8, vec![got(8, false, Income::Payment, 10, Some(3))])), 1201);
        assert_eq!(lines().len(), 6);
        assert_eq!(lines()[0], (Some(Kind::Payment), 10));

        // Just after the checkpoint closing epoch 8, the balance has its
        // mining reward but history has not recorded the epoch yet: wait,
        // and ask about epoch 8 again rather than move past it.
        for _ in 0..3 {
            heard(&dir, "me", 9, &[8], vec![got(8, true, Income::Payment, 10, Some(3))], &|_| 0);
            observe(&dir, "me", 1221);
        }
        assert_eq!(lines().len(), 6, "nothing guessed from the balance");
        assert_eq!(history_from(&dir, "me"), Some(8));
        // Recorded now: one mining line, nothing from the balance.
        heard(&dir, "me", 9, &[], vec![got(8, true, Income::Payment, 10, Some(3)), got(8, true, Income::Mining, 20, None)], &|_| 0);
        observe(&dir, "me", 1221);
        observe(&dir, "me", 1221);
        let now = lines();
        assert_eq!(now.len(), 7);
        assert!(now.contains(&(Some(Kind::Mining), 20)));
        assert!(now.iter().all(|line| line.0.is_some() || line.1 == 40 || line.1 == 100));
        assert_eq!(history_from(&dir, "me"), Some(9));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A sell order cancelled hours later: both lines say so, each at its own
    /// time, with the fee it really paid, and the balance explains nothing
    /// more. Its return bears the same order number and was once skipped.
    #[test]
    fn sell_orders_and_what_comes_back_of_them_are_told_from_payments() {
        let dir = std::env::temp_dir().join(format!("orien-activity-sales-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let _ = fs::remove_file(dir.join("activity.json"));
        let (me, agent, friend) = (orien_crypto::Hash32([1; 32]), orien_crypto::Hash32([2; 32]), orien_crypto::Hash32([3; 32]));
        let fee = |amount: u64| (amount / 1000).max(1);
        let item = |epoch, closed: bool, income, amount, them, seq| Received {
            epoch, time: closed.then_some(1_000 + epoch), income, amount, counterparty: Some(them), order: Some((me, seq)),
        };
        let owner = me.to_string();
        let asked = std::cell::Cell::new(0);
        let look = |epoch, items: Vec<Received>, balance| {
            let trades = trades_for(&dir, &owner, &items, &|| {
                asked.set(asked.get() + 1);
                // Not reached the second time: the line keeps its words.
                match asked.get() {
                    2 => (Trades::default(), false),
                    _ => (Trades { agents: [agent.to_string()].into(), ..Trades::default() }, true),
                }
            });
            super::heard(&dir, &owner, epoch, &[], items, &fee, trades);
            for _ in 0..3 {
                observe(&dir, &owner, balance);
            }
        };
        look(20, vec![], 100_000);
        let sell = |closed| item(20, closed, Income::Sent, 50_000, agent, 1);
        let paid = |closed| item(20, closed, Income::Sent, 2_000, friend, 2);
        look(20, vec![sell(false), paid(false)], 100_000 - 50_001 - 2_002);
        look(20, vec![sell(false), paid(false)], 100_000 - 50_001 - 2_002);
        assert_eq!(list(&dir, &owner).iter().filter(|e| e.note.as_deref() == Some(SELL)).count(), 1);
        look(21, vec![sell(true), paid(true)], 100_000 - 50_001 - 2_002);
        assert_eq!(asked.get(), 3);
        look(21, vec![], 100_000 - 50_001 - 2_002);
        look(23, vec![item(22, true, Income::Refund, 49_999, agent, 1)], 100_000 - 2 - 2_002);
        assert_eq!(asked.get(), 3, "asked again about orders already looked up");
        let mut lines: Vec<_> = list(&dir, &owner).into_iter().map(|e| (e.amount, e.fee, e.kind, e.note)).collect();
        lines.sort_by_key(|line| line.0);
        assert_eq!(lines, [
            (2_000, 2, None, None),
            (49_999, 0, Some(Kind::Refund), None),
            (50_000, 1, None, Some(SELL.to_owned())),
        ]);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Without a word from the network, a return alone says what was sent.
    #[test]
    fn a_return_and_what_this_app_knows_explain_what_was_sent() {
        let (me, them) = (orien_crypto::Hash32([1; 32]), orien_crypto::Hash32([2; 32]));
        let item = |income, amount, seq| Received { epoch: 5, time: Some(9), income, amount, counterparty: Some(them), order: Some((me, seq)) };
        let received = vec![item(Income::Sent, 500, 1), item(Income::Refund, 499, 1), item(Income::Sent, 70, 2), item(Income::Sent, 30, 3)];
        let trades = Trades { agents: BTreeSet::new(), sold: [format!("{me}/2")].into() };
        let mut account = Account::default();
        assert!(unexplained(&account, &received, &trades, 3));
        assert!(!unexplained(&account, &received, &trades, asked_to(&account, &received)));
        assert!(!unexplained(&account, &received[..3], &trades, 0));
        merge_history(&mut account, 6, &[], received, &|amount| if amount == 0 { 1 } else { 9 }, &trades);
        let lines: Vec<_> = account.entries.iter().map(|e| (e.amount, e.fee, e.note.as_deref())).collect();
        assert_eq!(lines, [(500, 1, Some(SELL)), (499, 0, None), (70, 9, Some(SOLD)), (30, 9, None)]);
        // One already on record is asked about too, and takes its words later.
        assert!(unexplained(&account, &[], &Trades::default(), 3));
        assert_eq!(asked_to(&account, &[]), 4);
        let later = Trades { agents: BTreeSet::new(), sold: [format!("{me}/3")].into() };
        merge_history(&mut account, 7, &[], vec![], &|_| 9, &later);
        assert_eq!(account.entries[3].note.as_deref(), Some(SOLD));
    }

    /// The least fee, and one ORN in units.
    const LEAST: u64 = 1_000;
    const ORN: u128 = COIN as u128;

    fn payment_fee(amount: u64) -> u64 {
        Fees::default().on(&orien_ledger::Kind::Payment, amount)
    }

    /// Orders another device made: what they did to the balance and to what is
    /// staked says what they were. The balance's sums stay as they were.
    #[test]
    fn staking_on_another_device_is_told_from_a_payment() {
        let dir = std::env::temp_dir().join(format!("orien-staked-elsewhere-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let _ = fs::remove_file(dir.join("activity.json"));
        let me = orien_crypto::Hash32([1; 32]).to_string();
        let (mut balance, mut staked) = (5_000 * COIN as i128, 0u128);
        let mut look = |left: u64, more: u128| {
            balance -= left as i128;
            staked += more;
            for _ in 0..2 {
                heard(&dir, &me, 5, &[], vec![], &payment_fee);
                super::observe(&dir, &me, balance, Some(staked), &Fees::default());
            }
            let account = load(&dir).0.remove(&me).unwrap();
            assert_eq!((account.expected, account.staked), (Some(balance), Some(staked)));
            account.entries.last().map(|line| (line.amount, line.note.clone()))
        };
        let is = |amount: u64, note: Option<&str>| Some((amount, note.map(str::to_owned)));
        assert_eq!(look(0, 0), None);
        // The first stake, not a whole number; then two at once.
        assert_eq!(look(62_500_001_000, 62_500_000_000), is(62_500_001_000, Some(STAKED_ELSEWHERE)));
        assert_eq!(look(30 * COIN + 2_000, 30 * ORN), is(30 * COIN + 2_000, Some(STAKED_ELSEWHERE)));
        // Unstaking, and three such orders: what is staked counts coins on
        // their way back, so it stays.
        assert_eq!(look(LEAST, 0), is(LEAST, Some(STAKING_ELSEWHERE)));
        assert_eq!(look(3 * LEAST, 0), is(3 * LEAST, Some(STAKING_ELSEWHERE)));
        // Payments: 40 and its fee, and one no stake grew by.
        assert_eq!(look(40 * COIN + payment_fee(40 * COIN), 0), is(40_040_000_000, None));
        assert_eq!(look(10 * COIN + LEAST, 0), is(10 * COIN + LEAST, None));
        // More fees than staking orders one look would find, a fee that isn't
        // a staking order's, and a stake and a payment in one.
        assert_eq!(look(21 * LEAST, 0), is(21 * LEAST, None));
        assert_eq!(look(20 * COIN + 1_500, 20 * ORN), is(20 * COIN + 1_500, None));
        assert_eq!(look(25 * COIN + 5_005_000, 20 * ORN), is(25 * COIN + 5_005_000, None));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// What this app stakes is recorded in full, and does not hide what
    /// another device stakes before the next look.
    #[test]
    fn staking_here_and_elsewhere_between_two_looks() {
        let dir = std::env::temp_dir().join(format!("orien-staked-both-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let _ = fs::remove_file(dir.join("activity.json"));
        let start = 1_000 * COIN as i128;
        super::observe(&dir, "me", start, Some(0), &Fees::default());
        sent_as(&dir, "me", 100 * COIN, LEAST, "them", Some(1), Some("staked"));
        super::observe(&dir, "me", start - 107 * COIN as i128 - 2_000, Some(107 * ORN), &Fees::default());
        let lines: Vec<_> = list(&dir, "me").into_iter().map(|e| (e.amount, e.note)).collect();
        assert_eq!(lines, [(7 * COIN + LEAST, Some(STAKED_ELSEWHERE.to_owned())), (100 * COIN, Some("staked".to_owned()))]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_amount_alone_names_only_what_no_payment_comes_to() {
        let staked = Some(62 * ORN);
        assert_eq!(by_amount(62 * COIN + LEAST, staked, &Fees::default(), false), Some(STAKED_ELSEWHERE));
        assert_eq!(by_amount(62 * COIN + 20 * LEAST, staked, &Fees::default(), false), Some(STAKED_ELSEWHERE));
        for amount in [62 * COIN, 62 * COIN + 21 * LEAST, 62 * COIN + 1, 63 * COIN + LEAST, 62_500_001_000, 0] {
            assert_eq!(by_amount(amount, staked, &Fees::default(), true), None, "{amount}");
        }
        assert_eq!(by_amount(62 * COIN + LEAST, None, &Fees::default(), true), None, "nothing known to be staked");
        // 0.00001 ORN sent takes eleven least fees: history has to rule it out.
        assert_eq!(by_amount(11 * LEAST, staked, &Fees::default(), false), None);
        assert_eq!(by_amount(11 * LEAST, Some(0), &Fees::default(), true), None);
        assert_eq!(by_amount(LEAST, None, &Fees::default(), false), Some(STAKING_ELSEWHERE));
        // A network without fees has nothing to tell them by.
        assert_eq!(by_amount(62 * COIN, staked, &Fees::NONE, true), None);
        // Payments of every amount to 3,000 ORN with two decimals at most.
        for hundredths in 1..=300_000u64 {
            let amount = hundredths * (COIN / 100);
            assert_eq!(by_amount(amount + payment_fee(amount), Some(1_000_000 * ORN), &Fees::default(), true), None, "{amount}");
        }
    }

    /// Lines from before the app kept what is staked get their words once it
    /// knows of a stake, and nothing else about them or the balance changes.
    #[test]
    fn lines_already_recorded_are_named_once() {
        let dir = std::env::temp_dir().join(format!("orien-staked-before-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let line = |amount| Entry { direction: Direction::Sent, amount, fee: 0, counterparty: None, time: 1_000, kind: None, order: None, note: None };
        let amounts = [62 * COIN + LEAST, LEAST, 40_040_000_000, 5 * COIN + 5_000_000];
        let mut entries: Vec<Entry> = amounts.into_iter().map(line).collect();
        // Not worked out from the balance, and received: never named.
        entries.push(Entry { counterparty: Some("them".into()), ..line(62 * COIN + LEAST) });
        entries.push(Entry { direction: Direction::Received, ..line(62 * COIN + LEAST) });
        let mut book = Book::default();
        book.0.insert("me".into(), Account { expected: Some(9_000), entries, history: Some(6), collapsed: true, ..Default::default() });
        save(&dir, &book);
        let look = |staked| {
            super::observe(&dir, "me", 9_000, staked, &Fees::default());
            let account = load(&dir).0.remove("me").unwrap();
            assert_eq!(account.expected, Some(9_000));
            assert_eq!(account.entries.iter().map(|e| e.amount).take(4).collect::<Vec<_>>(), amounts);
            (account.entries.iter().map(|e| e.note.clone()).collect::<Vec<_>>(), account.named)
        };
        let fees = Some(STAKING_ELSEWHERE.to_owned());
        // The validators didn't say what is staked, or nothing yet: tried again.
        assert_eq!(look(None), (vec![None, fees.clone(), None, None, None, None], false));
        assert!(!look(Some(0)).1);
        let named = (vec![Some(STAKED_ELSEWHERE.to_owned()), fees, None, None, None, None], true);
        assert_eq!(look(Some(62 * ORN)), named);
        assert_eq!(look(Some(62 * ORN)), named);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// History's word wins: a line taken for staking that was a payment is
    /// replaced by history's line, without the note, and counted once.
    #[test]
    fn history_replaces_a_line_taken_for_staking() {
        let dir = std::env::temp_dir().join(format!("orien-staked-payment-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let me = orien_crypto::Hash32([1; 32]).to_string();
        for collapsed in [true, false] {
            let _ = fs::remove_file(dir.join("activity.json"));
            let mut book = Book::default();
            book.0.insert(me.clone(), Account { expected: Some(50_000), history: Some(5), collapsed, ..Default::default() });
            save(&dir, &book);
            // 0.00001 ORN sent elsewhere, seen before history has it.
            let look = |received| {
                heard(&dir, &me, 5, &[], received, &payment_fee);
                super::observe(&dir, &me, 39_000, Some(ORN), &Fees::default());
                list(&dir, &me)
            };
            look(vec![]);
            let guess = look(vec![]);
            assert_eq!((guess.len(), guess[0].note.as_deref()), (1, Some(STAKING_ELSEWHERE)));
            assert!(!unexplained(&load(&dir).0[&me], &[], &Trades::default(), 0), "no order to ask about");
            for _ in 0..3 {
                let lines = look(vec![Received { time: None, ..sent_item(5, 10_000, 3) }]);
                assert_eq!(lines.len(), 1);
                assert_eq!((lines[0].amount, lines[0].fee, lines[0].note.as_deref()), (10_000, 1_000, None));
                assert!(lines[0].order.is_some());
            }
        }
        // `collapse` takes a named line for the payment it was too.
        let guess = Entry { direction: Direction::Sent, amount: 11_000, fee: 0, counterparty: None, time: now(), kind: None, order: None, note: Some(STAKING_ELSEWHERE.into()) };
        let known = Entry { time: now() + 60, ..entry(&sent_item(5, 10_000, 3), 0, &payment_fee) };
        let mut account = Account { expected: Some(28_000), entries: vec![guess, known], ..Default::default() };
        collapse(&mut account);
        assert_eq!((account.entries.len(), account.expected), (1, Some(39_000)));
        assert!(account.entries[0].order.is_some() && account.entries[0].note.is_none());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A book from an app that kept none of this still reads.
    #[test]
    fn an_older_book_reads_without_what_is_staked() {
        let account: Account = serde_json::from_str(r#"{"expected":5,"entries":[]}"#).unwrap();
        assert!(account.staked.is_none() && !account.named);
    }
}
