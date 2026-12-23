//! What the wallet tells the person about their exchange orders, as 1.x
//! did (`announceSwaps`, `askToFinish`): someone took their offer, a swap or
//! order finished or stopped, an offer left the board, or the wallet needs
//! them. Each is said once, kept in `exchange-told.json`, and the first look
//! after installing only learns what is already there.
//!
//! Worked out from the same rows the Orders list shows, so it says nothing
//! the window wouldn't. Holds no key.
use super::View;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// What has been told to one wallet's owner.
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Told {
    /// Each thing said, and when (seconds).
    #[serde(default)]
    pub said: BTreeMap<String, u64>,
    /// This wallet's offers on the board at the last look, by the number
    /// their rows go by: ORN and SOL, as shown.
    #[serde(default)]
    pub open: BTreeMap<i64, (String, String)>,
    /// Offers the person took down here: not news to them.
    #[serde(default)]
    pub withdrawn_here: Vec<i64>,
    /// How much ORN each buy order still going had bought at the last look,
    /// as shown. None until a build that tells of part fills looked once.
    #[serde(default)]
    pub bought: Option<BTreeMap<String, String>>,
}

/// How often what still needs the person is said again.
const REPEAT: u64 = 600;

/// A total for an alert: thousands separated, no trailing zeros.
fn amount(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text };
    let (whole, part) = text.split_once('.').map_or((text.as_str(), None), |(w, p)| (w, Some(p)));
    let mut grouped = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    part.map_or(grouped.clone(), |p| format!("{grouped}.{p}"))
}

fn number(text: &str) -> f64 {
    text.replace(',', "").trim().parse().unwrap_or(0.0)
}

fn same_price(a: &(String, String), b: &(String, String)) -> bool {
    let (ao, asol, bo, bsol) = (number(&a.0), number(&a.1), number(&b.0), number(&b.1));
    ao > 0.0 && bo > 0.0 && ((asol / ao) - (bsol / bo)).abs() <= 1e-9 * (asol / ao).abs().max(1e-12)
}

fn why(v: &View) -> String {
    let text = v.cancelled_why.clone().or_else(|| v.stage_text.clone()).unwrap_or_default();
    let text = text.trim().trim_start_matches("Stopped:").trim().trim_end_matches('.').to_string();
    if text.is_empty() { String::new() } else { format!(" {}{}.", text[..1].to_uppercase(), &text[1..]) }
}

/// The things to say about `rows`, the wallet's orders as they stand now.
/// `board_read`: the swap board answered this time (without it an offer
/// missing from the rows may only be unread). `first`: nothing was ever
/// told here, so this look only learns.
#[cfg(test)]
pub fn news(told: &mut Told, rows: &[View], board_read: bool, first: bool, now: u64) -> Vec<String> {
    news_in(told, rows, &BTreeMap::new(), board_read, first, now)
}

/// `news`, with `batches`: which market order (one approval, several
/// offers) each row belongs to. Such an order is told once, when all its
/// parts have finished, as 1.x's `swapGroup`.
pub fn news_in(told: &mut Told, rows: &[View], batches: &BTreeMap<String, String>, board_read: bool, first: bool, now: u64) -> Vec<String> {
    let mut out = Vec::new();
    let mut say = |told: &mut Told, key: String, text: String| {
        // What still needs the person is said again every 10 minutes, as 1.x.
        let again = (key.starts_with("approve:") || key.starts_with("short:")) && told.said.get(&key).is_some_and(|at| now.saturating_sub(*at) >= REPEAT);
        if told.said.contains_key(&key) && !again {
            return;
        }
        told.said.insert(key, now);
        if !first {
            out.push(text);
        }
    };
    let mut bought: Vec<(f64, f64)> = Vec::new();
    for v in rows {
        let offer = v.kind == "offer";
        // Someone took this wallet's offer to sell.
        if offer
            && v.role == "sell"
            && let Some(id) = v.offer
            && matches!(v.stage, "approve" | "locking" | "reply" | "paying" | "claiming")
            // A locked offer is "locking" while it is listed, not taken.
            && !(v.locked && v.stage == "locking")
        {
            let who = v.other.as_deref().unwrap_or("Someone");
            let taken = format!("{who} took your offer to sell {} ORN.", v.orn);
            if v.locked {
                say(told, format!("taken:{id}"), format!("{who} is buying {} of your ORN for {} SOL. It finishes by itself.", v.orn, v.sol));
            } else if v.needs_approval {
                // Said again every 10 minutes while it waits for the person.
                say(told, format!("approve:taken:{id}"), format!("{taken} Open Orien Wallet and approve to lock your ORN for them."));
                told.said.entry(format!("taken:{id}")).or_insert(now);
            } else {
                say(told, format!("taken:{id}"), format!("{taken} Your wallet is locking the ORN for them."));
            }
        }
        // An offer of this wallet's posted before this app (or on another
        // computer), never approved here: said once, so it doesn't sit
        // there to be taken while nobody can lock for it. Never one whose ORN
        // are locked: the Market sells it with every wallet closed.
        if offer && v.role == "sell" && v.stage == "open" && v.needs_approval && !v.locked && let Some(id) = v.offer {
            say(told, format!("unapproved:{id}"), format!("Your offer to sell {} ORN needs your approval in Orien Wallet, or a buyer who takes it will wait.", v.orn));
        }
        // A part of a market order: told with the rest of it, below.
        if batch_of(batches, v).is_some() && matches!(v.stage, "done" | "cancelled") {
            if v.stage == "done" {
                told.said.entry(format!("done:{}", v.id)).or_insert(now);
            }
            continue;
        }
        match v.stage {
            "done" => {
                let text = match (v.role, offer) {
                    ("sell", _) => format!("Sold {} ORN for {} SOL. It's in your Solana balance.", v.orn, v.sol),
                    ("buy", true) if v.stage_text.as_deref().is_some_and(|t| t.contains("SOL went back")) => {
                        "Your SOL went back to your Solana balance.".to_string()
                    }
                    ("buy", true) => {
                        // Several offers bought at once (one market order) are told as one.
                        if !told.said.contains_key(&format!("done:{}", v.id)) {
                            bought.push((number(&v.orn), number(&v.sol)));
                            told.said.insert(format!("done:{}", v.id), now);
                        }
                        continue;
                    }
                    _ => format!("Your buy order is filled: {} ORN are in your wallet.", v.orn),
                };
                say(told, format!("done:{}", v.id), text);
            }
            // An offer to sell the Market took down is told as such, below.
            "cancelled" if v.role == "sell" && super::offers::offer_of(&v.id).is_some() => {}
            "cancelled" => {
                let text = if !offer && v.role == "buy" {
                    format!("Your buy order stopped.{}", why(v))
                } else {
                    format!("A swap stopped.{}", why(v))
                };
                say(told, format!("stopped:{}", v.id), text);
            }
            _ => {}
        }
        // ORN locked for a sell order that this wallet has to finish locking,
        // or bring back, without an approval kept for it.
        if v.locked && v.needs_approval && !v.finished {
            say(told, format!("approve:{}", v.id), format!("Open Orien Wallet and approve: the {} ORN of your sell order wait for it.", v.orn));
        }
        if v.needs_approval && v.role == "buy" && !v.finished {
            say(told, format!("approve:{}", v.id), format!("Approve in Orien Wallet to get your {} ORN.", v.orn));
        }
        // A sale into a buy order that still needs this wallet to lock the ORN.
        if v.needs_approval && v.role == "sell" && !offer && !v.finished {
            // Locked already: what waits is collecting the SOL itself (the
            // Market hasn't claimed it for this sale).
            let text = if v.stage == "reporting" {
                format!("Open Orien Wallet and approve to collect the {} SOL for your sale.", v.sol)
            } else {
                format!("Open Orien Wallet and approve to lock the {} ORN you sold.", v.orn)
            };
            say(told, format!("approve:{}", v.id), text);
        }
        if let Some(short) = &v.short_by
            && !v.finished
        {
            say(told, format!("short:{}", v.id), format!("Add {short} SOL to this wallet's Solana balance to pay for your {} ORN.", v.orn));
        }
    }
    // A buy order filled in part: how much more it bought since the last look.
    let filling: Vec<(&View, &String)> = rows
        .iter()
        .filter(|v| v.kind == "book" && v.role == "buy" && !v.finished)
        .filter_map(|v| Some((v, v.orn_bought.as_ref()?)))
        .collect();
    let mut parts_told = Vec::new();
    if let Some(before) = &told.bought
        && !first
    {
        for (v, bought) in &filling {
            let (so_far, more) = (number(bought), number(bought) - before.get(&v.id).map_or(0.0, |b| number(b)));
            // The last part is told as the order filled, once it is done.
            if more > 1e-9 && so_far < number(&v.orn) {
                parts_told.push(format!("Your buy order bought {} ORN. That's {bought} of {} ORN so far.", amount(more, 9), v.orn));
            }
        }
    }
    // An order missing from the rows may only be unread: what it had bought is kept.
    let mut had = told.bought.take().unwrap_or_default();
    had.retain(|id, _| !rows.iter().any(|v| v.id == *id && v.finished));
    had.extend(filling.iter().map(|(v, b)| (v.id.clone(), (*b).clone())));
    told.bought = Some(had);
    if board_read {
        // By the number its row goes by: a new price gives an order another,
        // and it is the same order still.
        let row = |v: &View| super::offers::offer_of(&v.id).or(v.offer);
        let now_open: BTreeMap<i64, (String, String)> = rows
            .iter()
            .filter(|v| v.kind == "offer" && v.role == "sell" && v.stage == "open")
            .filter_map(|v| Some((row(v)?, (v.orn.clone(), v.sol.clone()))))
            .collect();
        let before = std::mem::take(&mut told.open);
        for (id, shown) in &before {
            let gone = |v: &View| v.stage == "cancelled" && super::offers::offer_of(&v.id).is_some();
            let still = now_open.contains_key(id) || rows.iter().any(|v| (v.offer == Some(*id) || row(v) == Some(*id)) && !gone(v));
            // Two of this wallet's offers at one price are merged into one: not withdrawn.
            let merged = now_open.values().any(|other| same_price(other, shown));
            if still || merged {
                continue;
            }
            if told.withdrawn_here.contains(id) {
                continue;
            }
            say(told, format!("withdrawn:{id}"), format!("Your offer to sell {} ORN is no longer on the board.", shown.0));
        }
        told.withdrawn_here.retain(|id| now_open.contains_key(id));
        told.open = now_open;
    }
    // Market orders whose parts have all finished: one line each.
    let mut groups: Vec<&String> = batches.values().collect();
    groups.sort();
    groups.dedup();
    for batch in groups {
        let parts: Vec<&View> = rows.iter().filter(|v| batch_of(batches, v) == Some(batch)).collect();
        if parts.is_empty() || parts.iter().any(|v| !matches!(v.stage, "done" | "cancelled")) {
            continue;
        }
        let done: Vec<&&View> = parts.iter().filter(|v| v.stage == "done").collect();
        let (orn, sol) = done.iter().fold((0.0, 0.0), |(o, s), v| (o + number(&v.orn), s + number(&v.sol)));
        let text = if done.is_empty() {
            format!("Your order stopped.{}", why(parts[0]))
        } else if parts[0].role == "sell" {
            format!("Sold {} ORN for {} SOL. It's in your Solana balance.", amount(orn, 4), amount(sol, 6))
        } else {
            format!("Bought {} ORN for {} SOL. They're in your wallet.", amount(orn, 4), amount(sol, 6))
        };
        say(told, format!("group:{batch}"), text);
    }
    out.extend(parts_told);
    if !bought.is_empty() && !first {
        let (orn, sol) = bought.iter().fold((0.0, 0.0), |(o, s), (a, b)| (o + a, s + b));
        out.push(format!("Bought {} ORN for {} SOL. They're in your wallet.", amount(orn, 4), amount(sol, 6)));
    }
    // Forgotten after a month.
    told.said.retain(|_, at| now.saturating_sub(*at) < 30 * 24 * 3600);
    out
}

fn file(dir: &Path) -> PathBuf {
    dir.join("exchange-told.json")
}

static FILE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Loads what was told to `owner`, lets `work` change it, and keeps it.
/// The bool given to `work` is whether nothing was ever told here.
pub fn with_told<R>(dir: &Path, owner: &str, work: impl FnOnce(&mut Told, bool) -> R) -> R {
    let _held = FILE.lock().unwrap_or_else(|p| p.into_inner());
    let read: Option<BTreeMap<String, Told>> = std::fs::read(file(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let first = read.as_ref().is_none_or(|all| !all.contains_key(owner));
    let mut all = read.unwrap_or_default();
    let told = all.entry(owner.to_string()).or_default();
    let result = work(told, first);
    if let Ok(text) = serde_json::to_string(&all) {
        let _ = orien_net::store::write_replacing(&file(dir), text.as_bytes(), true);
    }
    result
}

/// The market order a row is part of: by its own id, or, for a swap over
/// a taken offer, the offer's.
fn batch_of<'a>(batches: &'a BTreeMap<String, String>, v: &View) -> Option<&'a String> {
    batches.get(&v.id).or_else(|| v.offer.and_then(|o| batches.get(&super::offers::offer_id(o))))
}

fn batches_file(dir: &Path) -> PathBuf {
    dir.join("exchange-batches.json")
}

/// Order `id` is a part of the market order `batch`.
pub fn record_batch(dir: &Path, id: &str, batch: &str) {
    let _held = FILE.lock().unwrap_or_else(|p| p.into_inner());
    let mut all: BTreeMap<String, (String, u64)> = std::fs::read(batches_file(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let now = super::now();
    all.retain(|_, (_, at)| now.saturating_sub(*at) < 30 * 24 * 3600);
    all.insert(id.to_string(), (batch.to_string(), now));
    if let Ok(text) = serde_json::to_string(&all) {
        let _ = orien_net::store::write_replacing(&batches_file(dir), text.as_bytes(), true);
    }
}

/// Which market order each part belongs to. A batch of one isn't grouped.
pub fn batches(dir: &Path) -> BTreeMap<String, String> {
    let _held = FILE.lock().unwrap_or_else(|p| p.into_inner());
    let all: BTreeMap<String, (String, u64)> = std::fs::read(batches_file(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for (batch, _) in all.values() {
        *count.entry(batch).or_default() += 1;
    }
    all.iter().filter(|(_, (b, _))| count.get(b.as_str()).copied().unwrap_or(0) > 1).map(|(id, (b, _))| (id.clone(), b.clone())).collect()
}

/// The person took offer `id` down here: not told back to them.
pub fn withdrawn_here(dir: &Path, owner: &str, id: i64) {
    with_told(dir, owner, |told, _| {
        if !told.withdrawn_here.contains(&id) {
            told.withdrawn_here.push(id);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, kind: &'static str, role: &'static str, stage: &'static str, offer: Option<i64>) -> View {
        View {
            id: id.into(),
            role,
            stage,
            orn: "1,000".into(),
            sol: "0.5".into(),
            orn_bought: None,
            pay_address: None,
            pay_amount: None,
            pay_link: None,
            arrived: None,
            refund: None,
            payout: None,
            expiry: None,
            server_id: None,
            created: 1,
            cancelled_why: None,
            problem: None,
            needs_approval: false,
            can_cancel: false,
            finished: false,
            other: None,
            sent_sig: None,
            kind,
            stage_text: None,
            offer,
            offline: false,
            from_wallet: false,
            short_by: None,
            parts: Vec::new(),
            locked: false,
            slow: false,
        }
    }

    #[test]
    fn a_market_order_is_told_once_when_all_its_parts_are_done() {
        let mut told = Told::default();
        let batches: BTreeMap<String, String> = [("part-1".to_string(), "b".to_string()), ("part-2".to_string(), "b".to_string()), ("offer-7".to_string(), "c".to_string()), ("offer-8".to_string(), "c".to_string())].into();
        news_in(&mut told, &[], &batches, true, true, 100);
        // Sells: one part done, one still going: nothing yet.
        let (mut a, b) = (row("part-1", "book", "sell", "done", None), row("part-2", "book", "sell", "reporting", None));
        a.finished = true;
        assert!(news_in(&mut told, &[a.clone(), b], &batches, true, false, 110).is_empty());
        let mut b = row("part-2", "book", "sell", "done", None);
        b.finished = true;
        assert_eq!(news_in(&mut told, &[a.clone(), b.clone()], &batches, true, false, 120), vec!["Sold 2,000 ORN for 1 SOL. It's in your Solana balance.".to_string()]);
        assert!(news_in(&mut told, &[a, b], &batches, true, false, 130).is_empty(), "once");
        // Buys, the swaps keeping their offers' numbers; one part stopped.
        let (x, y) = (row("swap-1", "offer", "buy", "done", Some(7)), row("offer-8", "offer", "buy", "cancelled", Some(8)));
        assert_eq!(news_in(&mut told, &[x, y], &batches, true, false, 140), vec!["Bought 1,000 ORN for 0.5 SOL. They're in your wallet.".to_string()]);
    }

    #[test]
    fn each_part_of_a_buy_order_is_told_as_it_fills() {
        let part = |bought: Option<&str>| {
            let mut v = row("b1", "book", "buy", "open", None);
            v.orn_bought = bought.map(Into::into);
            v
        };
        // What was bought before this build is learned, not told.
        let mut told = Told { said: BTreeMap::from([("x".into(), 1)]), ..Default::default() };
        assert!(news(&mut told, &[part(Some("200"))], true, false, 100).is_empty());
        assert!(news(&mut told, &[part(Some("200"))], true, false, 110).is_empty());
        assert_eq!(news(&mut told, &[part(Some("450.5"))], true, false, 120), vec!["Your buy order bought 250.5 ORN. That's 450.5 of 1,000 ORN so far.".to_string()]);
        // The orders couldn't be read once: nothing is told again after.
        assert!(news(&mut told, &[], false, false, 130).is_empty());
        assert!(news(&mut told, &[part(Some("450.5"))], true, false, 140).is_empty());
        // The last part is told once, as the order filled.
        assert!(news(&mut told, &[part(Some("1,000"))], true, false, 150).is_empty());
        let mut done = row("b1", "book", "buy", "done", None);
        done.finished = true;
        assert_eq!(news(&mut told, &[done], true, false, 160), vec!["Your buy order is filled: 1,000 ORN are in your wallet.".to_string()]);
        // A new order's first part is told.
        let mut other = part(Some("10"));
        other.id = "b2".into();
        assert_eq!(news(&mut told, &[other], true, false, 170).len(), 1);
    }

    #[test]
    fn the_first_look_only_learns() {
        let mut told = Told::default();
        let rows = [row("s1", "offer", "sell", "locking", Some(7)), row("b1", "book", "buy", "done", None)];
        assert!(news(&mut told, &rows, true, true, 100).is_empty());
        assert!(news(&mut told, &rows, true, false, 101).is_empty(), "already known");
    }

    #[test]
    fn a_taken_offer_is_told_once_with_its_amount() {
        let mut told = Told::default();
        news(&mut told, &[row("offer-7", "offer", "sell", "open", Some(7))], true, true, 100);
        let said = news(&mut told, &[row("offer-7", "offer", "sell", "approve", Some(7))], true, false, 110);
        assert_eq!(said, vec!["Someone took your offer to sell 1,000 ORN. Your wallet is locking the ORN for them.".to_string()]);
        // The swap that follows keeps the offer's number: not told again.
        assert!(news(&mut told, &[row("swap-1", "offer", "sell", "reply", Some(7))], true, false, 120).is_empty());
        let mut done = row("swap-1", "offer", "sell", "done", Some(7));
        done.finished = true;
        assert_eq!(news(&mut told, &[done], true, false, 130), vec!["Sold 1,000 ORN for 0.5 SOL. It's in your Solana balance.".to_string()]);
    }

    /// A part of an offer whose ORN are locked: the Market finishes it, so
    /// nothing is asked of the person, and "locking" is only being listed.
    #[test]
    fn a_part_of_a_locked_offer_is_told_as_bought_and_as_sold() {
        let locked = |id: &str, stage: &'static str, offer: i64| View { locked: true, ..row(id, "offer", "sell", stage, Some(offer)) };
        let mut told = Told { said: BTreeMap::from([("x".into(), 1)]), ..Default::default() };
        assert!(news(&mut told, &[locked("offer-7", "locking", 7)], true, false, 100).is_empty());
        assert!(news(&mut told, &[locked("offer-7", "open", 7)], true, false, 110).is_empty());
        let mut part = locked("offer-9", "paying", 9);
        part.other = Some("Maya".into());
        let said = news(&mut told, &[locked("offer-7", "open", 7), part.clone()], true, false, 120);
        assert_eq!(said, vec!["Maya is buying 1,000 of your ORN for 0.5 SOL. It finishes by itself.".to_string()]);
        (part.stage, part.finished) = ("done", true);
        let said = news(&mut told, &[locked("offer-7", "open", 7), part], true, false, 130);
        assert_eq!(said, vec!["Sold 1,000 ORN for 0.5 SOL. It's in your Solana balance.".to_string()]);
        // Listed, it never waits for the person to lock for a buyer.
        let listed = View { needs_approval: true, ..locked("offer-8", "open", 8) };
        assert!(!news(&mut told.clone(), &[listed], true, false, 135).iter().any(|said| said.contains("a buyer who takes it will wait")));
        // One it can't bring back without the person asks for them.
        let waits = View { needs_approval: true, ..locked("offer-7", "returning", 7) };
        assert_eq!(news(&mut told, &[waits], true, false, 140), vec!["Open Orien Wallet and approve: the 1,000 ORN of your sell order wait for it.".to_string()]);
    }

    #[test]
    fn a_taken_offer_needing_the_person_says_so() {
        let mut told = Told { said: BTreeMap::from([("x".into(), 1)]), ..Default::default() };
        let mut v = row("offer-8", "offer", "sell", "approve", Some(8));
        v.needs_approval = true;
        let said = news(&mut told, &[v], true, false, 100);
        assert!(said[0].contains("approve to lock"));
    }

    #[test]
    fn a_sale_into_a_buy_order_waiting_on_its_lock_tells_the_seller() {
        let mut told = Told { said: BTreeMap::from([("x".into(), 1)]), ..Default::default() };
        let mut v = row("sale-1", "book", "sell", "locking", None);
        v.needs_approval = true;
        let said = news(&mut told, &[v.clone()], true, false, 100);
        assert_eq!(said, vec!["Open Orien Wallet and approve to lock the 1,000 ORN you sold.".to_string()]);
        assert!(news(&mut told, &[v], true, false, 110).is_empty(), "once");
        // Locked already, its SOL waiting to be collected by the wallet.
        let mut v = row("sale-3", "book", "sell", "reporting", None);
        v.needs_approval = true;
        let said = news(&mut told, &[v], true, false, 120);
        assert_eq!(said, vec![format!("Open Orien Wallet and approve to collect the {} SOL for your sale.", row("x", "book", "sell", "reporting", None).sol)]);
    }

    #[test]
    fn what_needs_the_person_is_said_again_every_ten_minutes() {
        let mut told = Told { said: BTreeMap::from([("x".into(), 1)]), ..Default::default() };
        let mut v = row("sale-2", "book", "sell", "locking", None);
        v.needs_approval = true;
        assert_eq!(news(&mut told, &[v.clone()], true, false, 1000).len(), 1);
        assert!(news(&mut told, &[v.clone()], true, false, 1000 + 599).is_empty());
        assert_eq!(news(&mut told, &[v], true, false, 1000 + 600).len(), 1, "again after 10 minutes");
    }

    #[test]
    fn several_offers_bought_at_once_are_told_as_one_purchase() {
        let mut told = Told { said: BTreeMap::from([("x".into(), 1)]), ..Default::default() };
        let done = |id: &str, orn: &str, sol: &str| {
            let mut v = row(id, "offer", "buy", "done", Some(1));
            v.orn = orn.into();
            v.sol = sol.into();
            v.finished = true;
            v
        };
        let said = news(&mut told, &[done("a", "1,000", "0.5"), done("b", "250.5", "0.125")], true, false, 100);
        assert_eq!(said, vec!["Bought 1,250.5 ORN for 0.625 SOL. They're in your wallet.".to_string()]);
        assert!(news(&mut told, &[done("a", "1,000", "0.5")], true, false, 110).is_empty(), "once");
    }

    #[test]
    fn a_taken_offer_names_who_took_it() {
        let mut told = Told { said: BTreeMap::from([("x".into(), 1)]), ..Default::default() };
        let mut v = row("offer-9", "offer", "sell", "locking", Some(9));
        v.other = Some("spaceface".into());
        assert!(news(&mut told, &[v], true, false, 100)[0].starts_with("spaceface took your offer"));
    }

    #[test]
    fn each_sale_keeps_its_own_approval_apart_from_buy_orders() {
        use crate::exchange::{order_approval, sale_approval};
        assert_ne!(sale_approval("a1"), sale_approval("a2"));
        assert_eq!(sale_approval("a1"), sale_approval("a1"));
        for id in ["a1", "a2", "x"] {
            for wallet in ["a.wallet", "/x/b.wallet", ""] {
                assert!(sale_approval(id) < order_approval(u32::MAX, std::path::Path::new(wallet)), "below every buy order's");
            }
        }
        // Two wallets' order 0 keep apart.
        assert_ne!(order_approval(0, std::path::Path::new("a.wallet")), order_approval(0, std::path::Path::new("b.wallet")));
    }

    #[test]
    fn an_offer_gone_from_the_board_is_told_unless_taken_down_here_or_merged() {
        let mut told = Told::default();
        let open = |id| row(&format!("offer-{id}"), "offer", "sell", "open", Some(id));
        news(&mut told, &[open(1), open(2), open(3)], true, true, 100);
        // The board couldn't be read: nothing is concluded.
        assert!(news(&mut told, &[], false, false, 101).is_empty());
        told.withdrawn_here.push(2);
        let mut cheaper = open(4);
        cheaper.sol = "0.4".into();
        let said = news(&mut told, &[open(3), cheaper], true, false, 102);
        // 1 at the same price as 3: merged. 2: taken down here. Nothing told.
        assert!(said.is_empty(), "{said:?}");
        let said = news(&mut told, &[], true, false, 103);
        assert_eq!(said.len(), 2, "3 and 4 left the board: {said:?}");
        assert!(said[0].contains("no longer on the board"));
    }

    /// A new price gives a sell order another number on the Market: it is the
    /// same order still, and nothing about it is news.
    #[test]
    fn a_new_price_is_no_news() {
        let mut told = Told::default();
        let at = |number, sol: &str| View { sol: sol.into(), locked: true, ..row("offer-1", "offer", "sell", "open", Some(number)) };
        news(&mut told, &[at(1, "0.5")], true, true, 100);
        for (number, sol) in [(4, "0.6"), (9, "0.7")] {
            let said = news(&mut told, &[at(number, sol)], true, false, 101);
            assert!(said.is_empty(), "{said:?}");
        }
        assert_eq!(told.open.keys().collect::<Vec<_>>(), [&1]);
        // Taken down here by the number it has, or by the one it had.
        told.withdrawn_here.push(1);
        assert!(news(&mut told, &[], true, false, 102).is_empty());
    }

    /// An old sell order the Market took down is told once, as one that is no
    /// longer up, never as a swap that stopped.
    #[test]
    fn an_old_order_taken_down_is_told_as_that() {
        let mut told = Told::default();
        news(&mut told, &[row("offer-1", "offer", "sell", "open", Some(1))], true, true, 100);
        let gone = [row("offer-1", "offer", "sell", "cancelled", Some(1))];
        let said = news(&mut told, &gone, true, false, 101);
        assert!(said.len() == 1 && said[0].contains("no longer on the board"), "{said:?}");
        assert!(news(&mut told, &gone, true, false, 102).is_empty());
    }

    #[test]
    fn orders_done_stopped_and_needing_sol() {
        let mut told = Told { said: BTreeMap::from([("x".into(), 1)]), ..Default::default() };
        let mut stopped = row("b2", "book", "buy", "cancelled", None);
        stopped.cancelled_why = Some("order expired; SOL returned to your wallet".into());
        let mut short = row("offer-9", "offer", "buy", "waiting", Some(9));
        short.short_by = Some("0.01".into());
        let said = news(&mut told, &[row("b1", "book", "buy", "done", None), stopped, short], true, false, 100);
        assert_eq!(
            said,
            vec![
                "Your buy order is filled: 1,000 ORN are in your wallet.".to_string(),
                "Your buy order stopped. Order expired; SOL returned to your wallet.".to_string(),
                "Add 0.01 SOL to this wallet's Solana balance to pay for your 1,000 ORN.".to_string(),
            ]
        );
    }
}
