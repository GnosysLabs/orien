//! Sell offers whose ORN are locked on the Orien network from the moment
//! they are listed (docs/locked-sell-orders.md). The wallet makes the *sale*
//! (`Kind::Sell`) and hands the Market its 64 secrets; the Market sells parts
//! of it and collects the SOL for the seller, whose wallet can be closed.
//!
//! What the wallet still does, and in which order:
//!
//! 1. Listing: the sale's secrets come from the wallet's `order_key(number)`,
//!    journaled before use. The Market makes the sale's agent account. The
//!    sale is saved with its offer (`Sale`) under the order number that will
//!    make it, and only then signed, at that number or not at all. So whatever
//!    stops in between, the next step finds it: on the network (made), signed
//!    in the wallet's file (finished, never signed again), or neither (nothing
//!    was locked, and the offer goes).
//! 2. Cancelling: the Market takes the offer down and gives the ORN back. If
//!    they are not back in a minute, or it can't be reached, the wallet
//!    withdraws the sale itself, and they come back within the hour.
//!
//! A sale's coins have left the balance: nothing here counts them as free.

use super::*;
use orien_ledger::Fees;
use orien_net::client::Selling;
use orien_swap::book::Secrets;

/// How many epochs a sale runs: 87 days, of the 90 the network allows, so a
/// sale signed long before it is final is still taken.
pub const RUNS_FOR: u64 = 2_100;
/// Seconds the Market has to give a sale's ORN back before the wallet
/// withdraws them itself.
pub const MARKET_HAS: u64 = 60;
/// The same for what an offer that sold out left of its reserve: nobody waits
/// for it, and the Market sends it back in its own time.
const LEFTOVER_HAS: u64 = 600;
/// Seconds the Market may refuse to open an offer whose ORN are locked (it
/// may not see them yet) before they come back.
const REFUSING_FOR: u64 = 600;
/// How often this wallet's sales are compared with its offers, in seconds.
const LOOK_FOR_LOST: u64 = 600;

/// Said when the network doesn't take sales yet. Nothing was listed or locked.
pub const NOT_OPEN: &str = "Selling opens soon, when the Orien network has finished updating. Nothing was listed.";
/// Said when the Market gave no account to lock the ORN to.
const NO_AGENT: &str = "The Exchange can't take sell orders just now. Nothing was listed. Try again later.";
/// Why an offer whose ORN are locked goes: the Market won't open it.
const NOT_OPENED: &str = "The Exchange couldn't open this order, so your ORN are coming back.";

/// What selling needs of Orien besides what the swaps do.
pub trait Sells: Orien {
    /// The network's fee rule.
    fn fees(&self) -> Fees {
        Fees::NONE
    }
    /// The ORN this wallet can spend now. A sale's are not in it.
    fn spendable(&self) -> Result<u64> {
        Err("no sales here".into())
    }
    /// This wallet's sales, as enough validators agree on them; an error
    /// while they don't, which says nothing about any sale.
    fn selling(&self) -> Result<Selling> {
        Err("no sales here".into())
    }
    /// Whether it is known without asking that the network takes no sales
    /// yet (its validators may be on a release that can't answer).
    fn not_open_yet(&self) -> bool {
        false
    }
    /// Locks `amount` for `agent` to sell, as order number `seq` and no
    /// other, and waits until that is final. Finishes an identical order
    /// already signed rather than signing a second.
    fn sell(&self, _seq: u64, _agent: &Hash32, _amount: u64, _root: [u8; 32], _until: u64) -> anyhow::Result<()> {
        anyhow::bail!(APPROVAL)
    }
    /// Ends the sale made as order `seq` without its agent, and waits until
    /// that is final. Its ORN come back at the next checkpoint.
    fn withdraw(&self, _seq: u64) -> anyhow::Result<()> {
        anyhow::bail!(APPROVAL)
    }
    /// The sale this wallet signed and hasn't seen final yet, from its file:
    /// its agent and root.
    fn signed_sale(&self) -> Result<Option<(Hash32, [u8; 32])>> {
        Ok(None)
    }
    /// Whether a sale saved under order number `seq`, that is neither on the
    /// network nor signed in this wallet's file, will never be made: no
    /// command that could still sign it is at work, and no validator holds
    /// an order at its number.
    fn never_made(&self, _seq: u64) -> Result<bool> {
        Err("no sales here".into())
    }
}

/// A sale on the Orien network that an offer of this wallet's sells from.
/// Saved with the offer before anything is signed for it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Sale {
    /// The account the Market made for it: the one that sells its parts.
    pub agent: String,
    /// Commits to its 64 secrets (hex).
    pub root: String,
    /// What it locks: the ORN listed, and what its parts' fees may come to.
    pub locks: u64,
    /// What is left comes back when this epoch begins.
    pub until: u64,
    /// The number of the order that makes it, saved before it is signed.
    pub seq: u64,
    /// It was seen on the network.
    #[serde(default)]
    pub made: bool,
    /// The Market has its offer on the board.
    #[serde(default)]
    pub open: bool,
    /// Since when its ORN are on their way back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returning: Option<u64>,
    /// All of it was sold: what comes back is only what its fees didn't take.
    #[serde(default)]
    pub sold: bool,
    /// The Market took its offer down, or has none.
    #[serde(default)]
    pub closed: bool,
    /// All that nobody is buying is back: only parts being bought are left.
    #[serde(default)]
    pub back: bool,
    /// Since when coins that nothing holds up have been left in it, while
    /// they are on their way back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_since: Option<u64>,
    /// When the wallet last withdrew it itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub withdrawn: Option<u64>,
    /// Since when the Market refuses to open its offer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<u64>,
    /// Why its ORN come back when the person didn't cancel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// Fields a newer build wrote that this one doesn't know.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

impl Sale {
    fn is(&self, sale: &orien_ledger::Sale) -> bool {
        sale.agent.to_string() == self.agent && (self.root.is_empty() || hex32(&sale.root) == self.root)
    }

    /// Its order's number, what it still has, and the coins in its parts in
    /// progress, when the network has it.
    fn on<'a>(&self, network: &'a Selling) -> Option<(u64, &'a orien_ledger::Sale, u64)> {
        network.sales.iter().find(|(_, sale, _)| self.is(sale)).map(|(seq, sale, parts)| (*seq, sale, *parts))
    }
}

/// One sell order as the person knows it: the numbers the Market gave it, the
/// first one first. A new price gives it another; its sale's agent stays.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Followed {
    pub owner: String,
    pub cluster: String,
    pub agent: String,
    pub numbers: Vec<i64>,
    /// All of it was sold. What comes back to its sale later, from a buyer
    /// who never paid, is another order.
    #[serde(default)]
    pub sold: bool,
}

/// How many orders' numbers are kept.
const FOLLOWED: usize = 400;

fn order_with<'a>(orders: &'a [Followed], owner: &str, number: i64) -> Option<&'a Followed> {
    orders.iter().rev().find(|o| o.owner == owner && o.numbers.contains(&number))
}

/// The number the order that ever had `number` has now.
pub(super) fn now_of(orders: &[Followed], owner: &str, number: i64) -> i64 {
    order_with(orders, owner, number).and_then(|o| o.numbers.last().copied()).unwrap_or(number)
}

/// The number its row goes by: the first it had.
pub(super) fn row_of(orders: &[Followed], owner: &str, number: i64) -> i64 {
    order_with(orders, owner, number).and_then(|o| o.numbers.first().copied()).unwrap_or(number)
}

/// Whether an item of the Market's list is a sell order that stands, with
/// nobody buying it: not a trade, and not a number that was replaced.
fn stands(item: &Value) -> bool {
    match item["offer"]["state"].as_str() {
        _ if item["offer"]["replaced_by"].is_i64() => false,
        Some("locking" | "open" | "returning") => true,
        Some("held") => unpaid(item).is_some(),
        _ => false,
    }
}

/// Whether the Market lists an offer besides `but` that sells from `agent`'s
/// sale: the order under another number, or a part of it somebody is buying.
fn still_sells(mine: &Value, agent: &str, but: i64) -> bool {
    mine.as_array().into_iter().flatten().any(|item| {
        (agent_of(item) == Some(agent) || item["offer"]["parent"].as_i64() == Some(but))
            && item["offer"]["id"].as_i64() != Some(but)
            && matches!(item["offer"]["state"].as_str(), Some("locking" | "open" | "held" | "swapping"))
    })
}

/// Keeps up with the numbers of this wallet's locked orders: each has one
/// row, and one sale kept here, whatever number the Market lists it under.
fn follow(env: &Env, owner: &str, lists: &mut Lists, mine: &Value) {
    let ours: Vec<(i64, &str, &Value)> = mine
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["selling"].as_bool() == Some(true) && item["wallet"].as_str() == Some(owner) && item["offer"]["coin"] == "sol")
        .filter_map(|item| Some((item["offer"]["id"].as_i64()?, agent_of(item)?, item)))
        .collect();
    let listed = |number: i64| ours.iter().any(|(id, _, item)| *id == number && item["offer"]["state"] != "closed");
    // What the Market says itself: this number became that one.
    let mut replaced: Vec<(i64, i64, &str)> = ours.iter().filter_map(|(id, agent, item)| Some((*id, item["offer"]["replaced_by"].as_i64()?, *agent))).collect();
    replaced.sort();
    for (from, to, agent) in replaced {
        went_on(env, owner, &mut lists.links.orders, agent, from, to);
    }
    let orders = &mut lists.links.orders;
    for order in orders.iter_mut().filter(|o| o.owner == owner && o.cluster == env.cluster && !o.sold) {
        order.sold = order.numbers.last().is_some_and(|last| ours.iter().any(|(id, _, item)| id == last && item["offer"]["state"] == "done"));
    }
    // One the Market says nothing of: the order of that sale whose number is gone.
    for (id, agent, _) in ours.iter().filter(|(.., item)| stands(item)) {
        if order_with(orders, owner, *id).is_none() {
            let before = orders.iter().rev().find(|o| o.owner == owner && o.agent == *agent && !o.sold && !o.numbers.last().is_some_and(|last| listed(*last)));
            let from = before.and_then(|o| o.numbers.last().copied()).unwrap_or(*id);
            went_on(env, owner, orders, agent, from, *id);
        }
    }
    let known = orders.len();
    if known > FOLLOWED {
        let mut spare = known - FOLLOWED;
        orders.retain(|o| {
            let drop = spare > 0 && !o.numbers.iter().any(|n| ours.iter().any(|(id, ..)| id == n));
            spare -= usize::from(drop);
            !drop
        });
    }
    // The sale kept with an order that isn't there under its number any more,
    // or is being bought whole: with the one that sells what is left of it.
    for li in 0..lists.links.links.len() {
        let link = &lists.links.links[li];
        let Some(sale) = link.sale.as_ref().filter(|_| link.owner == owner && link.cluster == env.cluster && !link.finished) else { continue };
        if ours.iter().any(|(id, _, item)| *id == link.offer && stands(item)) {
            continue;
        }
        // Never back to a number it had: the list may be from before.
        let had = |id: i64| order_with(&lists.links.orders, owner, link.offer).is_some_and(|o| o.numbers.contains(&id) && o.numbers.last() != Some(&id));
        let now = ours.iter().filter(|(id, agent, item)| *agent == sale.agent && stands(item) && !had(*id)).max_by_key(|(id, ..)| *id);
        if let Some((id, _, item)) = now {
            let units = |name: &str| item["offer"][name].as_u64().unwrap_or(0);
            renumber(env, lists, li, *id, units("orn"), units("lamports"));
        }
    }
}

/// Notes that the order that was `from` is `to` now: the same one, whose
/// first number its row keeps.
fn went_on(env: &Env, owner: &str, orders: &mut Vec<Followed>, agent: &str, from: i64, to: i64) {
    let with = |orders: &[Followed], number: i64| orders.iter().rposition(|o| o.owner == owner && o.numbers.contains(&number));
    match (with(orders, from), with(orders, to)) {
        (Some(_), Some(_)) => {}
        (Some(at), None) => orders[at].numbers.push(to),
        // A number between two prices, set on another computer.
        (None, Some(at)) => {
            let last = orders[at].numbers.len() - 1;
            orders[at].numbers.insert(last, from);
        }
        (None, None) => {
            let mut numbers = vec![from];
            numbers.extend((to != from).then_some(to));
            orders.push(Followed { owner: owner.into(), cluster: env.cluster.into(), agent: agent.into(), numbers, sold: false });
        }
    }
}

/// Goes on with the sale kept in link `li` under the number `to`, which the
/// Market gave its order: with its approval, and what was said of it.
fn renumber(env: &Env, lists: &mut Lists, li: usize, to: i64, orn: u64, lamports: u64) {
    let links = &mut lists.links.links;
    let owner = links[li].owner.clone();
    if links[li].offer == to || links.iter().any(|l| l.offer == to && l.owner == owner) {
        return;
    }
    let link = &mut links[li];
    let from = std::mem::replace(&mut link.offer, to);
    (link.orn, link.lamports) = (orn, lamports);
    if let Some(sale) = link.sale.as_mut().filter(|sale| sale.sold) {
        // Not over after all: a buyer of the last of it never paid.
        (sale.sold, sale.closed, sale.returning, sale.left_since) = (false, false, None, None);
    }
    if let Some(password) = approval::approved(env.dir, from, 1, &link.wallet)
        && approval::approve(env.dir, to, orn, &link.wallet, password.as_deref()).is_ok()
    {
        approval::forget(env.dir, from, Some(&link.wallet));
    }
    say(to, said(from));
    say(from, None);
}

/// The 64 secrets of the sale numbered by `order_key`, as a buy order's are
/// made, from a seed no buy order can have. The journaled salt keeps a number
/// used twice (a restore, the wallet on two computers) from bringing back a
/// secret that is already public.
pub fn sale_secrets(order_key: [u8; 32], salt: &[u8; 32]) -> Vec<[u8; 32]> {
    let mut both = [0u8; 64];
    both[..32].copy_from_slice(&order_key);
    both[32..].copy_from_slice(salt);
    super::super::book_secrets(&blake3::derive_key("orien exchange locked sale secrets 2026-12-23", &both))
}

/// Whether a Market call that failed may have gone through all the same: it
/// wasn't reached, or its answer was lost.
fn unsure(error: &str) -> bool {
    error.contains("can't be reached") || error.contains("can't read") || error == "signed-out"
}

/// Whether the Market didn't look, as this account asked it a lot just now:
/// no word on the sale itself.
fn too_often(error: &str) -> bool {
    error.starts_with("That was asked a lot just now.")
}

/// Whether the Market says an offer, or the part of one, has its ORN locked
/// on the network.
pub fn is_locked(item: &Value) -> bool {
    item["offer"]["locked"].as_bool() == Some(true) || item["locked"].as_bool() == Some(true)
}

/// Whether an item of the Market's list sells from a locked sale: it says so,
/// or its agent's sale, or that of the offer it is a part of, is kept here. The steps
/// never lock ORN for one of these again.
pub fn sells_locked(links: &[Link], owner: &str, item: &Value) -> bool {
    is_locked(item) || sale_behind(links, owner, item).is_some()
}

/// The sale kept here that an item of the Market's list sells from.
fn sale_behind<'a>(links: &'a [Link], owner: &str, item: &Value) -> Option<&'a Sale> {
    let ids = [item["offer"]["id"].as_i64(), item["offer"]["parent"].as_i64()];
    let its = |link: &Link| match (agent_of(item), &link.sale) {
        (Some(agent), Some(sale)) => sale.agent == agent,
        _ => ids.contains(&Some(link.offer)),
    };
    links.iter().filter(|l| l.selling && l.owner == owner && its(l)).find_map(|l| l.sale.as_ref())
}

/// The account that sells an offer's parts, as the Market lists it.
fn agent_of(item: &Value) -> Option<&str> {
    item["agent"].as_str().or_else(|| item["offer"]["agent"].as_str())
}

fn item_of(items: &Value, offer: i64) -> Option<&Value> {
    items.as_array()?.iter().find(|item| item["offer"]["id"].as_i64() == Some(offer))
}

/// Changes what is kept of `offer`'s sale, under the lists' lock and only
/// that: the steps and a command may each be at work on it.
fn note(env: &Env, owner: &str, offer: i64, change: impl FnOnce(&mut Link)) -> Result<()> {
    with_lists(env.dir, |lists| {
        if let Some(link) = lists.links.links.iter_mut().find(|l| l.offer == offer && l.owner == owner && l.cluster == env.cluster) {
            change(link);
        }
        Ok(())
    })
}

fn note_sale(env: &Env, owner: &str, offer: i64, change: impl FnOnce(&mut Sale)) -> Result<()> {
    note(env, owner, offer, |link| {
        if let Some(sale) = &mut link.sale {
            change(sale);
        }
    })
}

/// The problem a sale's row shows while something of it doesn't work, in
/// memory only (`APPROVAL`: it needs the person).
fn say(offer: i64, problem: Option<String>) {
    let mut all = START_PROBLEMS.lock().unwrap_or_else(|e| e.into_inner());
    match problem {
        Some(problem) => all.insert(offer, problem),
        None => all.remove(&offer),
    };
}

fn said(offer: i64) -> Option<String> {
    START_PROBLEMS.lock().unwrap_or_else(|e| e.into_inner()).get(&offer).cloned()
}

// ---- Listing ---------------------------------------------------------------------

/// The most ORN one more sell order can list with `spendable` free.
pub fn most(fees: &Fees, spendable: u64) -> u64 {
    money::most_listed(fees, spendable.into())
}

/// Why `orn` can't be listed with `spendable` free, if it can't.
pub fn too_much(fees: &Fees, spendable: u64, orn: u64) -> Option<String> {
    over(most(fees, spendable), spendable, orn)
}

/// Why `orn` can't be sold into a buy order with `spendable` free, if it
/// can't: locking them costs the network's fee on top.
pub fn cant_lock(fees: &Fees, spendable: u64, orn: u64) -> Option<String> {
    over(money::most(fees, spendable.into()), spendable, orn)
}

fn over(most: u64, spendable: u64, orn: u64) -> Option<String> {
    if orn <= most {
        return None;
    }
    let free = money::show(spendable.into());
    Some(match most {
        0 => format!("This wallet has {free} ORN free, too little for a sell order and the network's fees."),
        most => format!("This wallet has {free} ORN free. The most it can list is {} ORN: the rest covers the network's fees.", money::show(most.into())),
    })
}

/// The network's epoch, once it takes sales.
pub fn open_now(orien: &dyn Sells) -> Result<u64> {
    match orien.selling() {
        Ok(network) if network.open() => Ok(network.epoch),
        Ok(_) => Err(NOT_OPEN.into()),
        Err(_) if orien.not_open_yet() => Err(NOT_OPEN.into()),
        Err(error) => Err(error),
    }
}

/// Whether `orn` can be listed now: the network's epoch, or why not.
pub fn can_list(orien: &dyn Sells, orn: u64) -> Result<u64> {
    let epoch = open_now(orien)?;
    too_much(&orien.fees(), orien.spendable()?, orn).map_or(Ok(epoch), Err)
}

/// Locks `orn` units on the network and puts them on the board for
/// `lamports`, paid at `payout`. The Market is asked first and can refuse;
/// then nothing is signed. An offer whose lock isn't final yet, or that the
/// Market hasn't opened yet, goes on with the steps.
/// `order_key` makes the sale's secrets; `approve` keeps the approval that
/// lets the steps finish the lock, or bring the ORN back.
#[allow(clippy::too_many_arguments)]
pub fn post_offer(
    env: &Env,
    orien: &dyn Sells,
    owner: &str,
    wallet_file: &Path,
    orn: u64,
    lamports: u64,
    payout: &str,
    order_key: &(dyn Fn(u32) -> [u8; 32] + Sync),
    approve: &dyn Fn(i64, u64) -> Result<()>,
) -> Result<i64> {
    let payout = payout.trim();
    if let Some(problem) = payout_problem(env.sol, payout) {
        return Err(problem);
    }
    if orn == 0 {
        return Err("Enter an amount of ORN to sell.".into());
    }
    if lamports < MIN_LAMPORTS {
        return Err(format!("Smallest sell offer is {} SOL.", show_sol(MIN_LAMPORTS)));
    }
    let (epoch, fees) = (can_list(orien, orn)?, orien.fees());
    let seq = orien.next_seq().map_err(|e| e.to_string())?;
    // The number is journaled before the Market sees a secret made from it.
    let (index, salt) = with_lists(env.dir, |lists| allocate(env.dir, owner, env.cluster, lists, seq, None, "sale"))?;
    let secrets = sale_secrets(order_key(index), &salt);
    let root = Secrets::from_secrets(&secrets).ok_or("could not make the sale's secrets")?.root();
    let posted = env.market.board_post(
        "swaps",
        json!({
            "coin": "sol", "orn": orn, "lamports": lamports, "payout": payout, "wallet": owner, "swap_version": 6,
            "root": hex32(&root), "secrets": secrets.iter().map(hex32).collect::<Vec<_>>(),
        }),
    )?;
    let id = posted["offer"]["id"].as_i64().ok_or("The swap board did not say which offer it posted.")?;
    let Some(agent) = agent_of(&posted).and_then(|agent| Hash32::from_str(agent).ok()) else {
        // A Market that doesn't lock: its offer would need this wallet open.
        let _ = env_close(env, id);
        return Err(NO_AGENT.into());
    };
    let sale = Sale {
        agent: agent.to_string(),
        root: hex32(&root),
        locks: orn.saturating_add(fees.reserve(orn)),
        until: epoch + RUNS_FOR,
        seq,
        ..Default::default()
    };
    // Saved before anything is signed: from here on the steps know of it.
    with_lists(env.dir, |lists| {
        add_link(
            lists,
            Link {
                offer: id,
                selling: true,
                address: payout.into(),
                owner: owner.into(),
                cluster: env.cluster.into(),
                wallet: wallet_file.to_path_buf(),
                swap: None,
                finished: false,
                taken: None,
                orn,
                lamports,
                to_pay: 0,
                created: now(),
                auto: Default::default(),
                pending: false,
                cancelled: None,
                agreed: None,
                unagreed: false,
                listed: false,
                sale: Some(sale.clone()),
                extra: Default::default(),
            },
        );
        Ok(())
    })
    .inspect_err(|_| {
        // Not saved, so not signed either.
        let _ = env_close(env, id);
    })?;
    let _ = with_lists(env.dir, |lists| {
        went_on(env, owner, &mut lists.links.orders, &sale.agent, id, id);
        Ok(())
    });
    // Kept or not, the sale goes on: without it the person is asked if the
    // steps ever have to sign.
    let _ = approve(id, orn);
    if let Err(error) = orien.sell(seq, &agent, sale.locks, root, sale.until) {
        // Signed and not final yet: it keeps its number, and the steps finish
        // it. An error now would have the person list it a second time.
        if orien.signed_sale().is_ok_and(|signed| signed == Some((agent, root))) {
            return Ok(id);
        }
        // Not signed: nothing is locked, and the offer goes.
        if env_close(env, id).is_err_and(|e| unsure(&e)) {
            note_sale(env, owner, id, |sale| sale.returning = Some(now()))?;
        } else {
            note(env, owner, id, |link| link.finished = true)?;
            approval::forget(env.dir, id, Some(wallet_file));
        }
        return Err(format!("{error:#}"));
    }
    note_sale(env, owner, id, |sale| sale.made = true)?;
    // The Market reads the lock from the network itself, a moment later than
    // this wallet perhaps: asked a few times here, then by the steps.
    for wait in [0, 1, 2, 3] {
        std::thread::sleep(std::time::Duration::from_secs(wait));
        if tell_locked(env, owner, id, seq)? {
            break;
        }
    }
    Ok(id)
}

/// Tells the Market that offer `id`'s ORN are locked, as order `seq`: whether
/// it opened it. Notes since when it refuses.
fn tell_locked(env: &Env, owner: &str, id: i64, seq: u64) -> Result<bool> {
    match env.market.board_post(&format!("swaps/{id}/locked"), json!({ "seq": seq })) {
        Ok(_) => {
            say(id, None);
            note_sale(env, owner, id, |sale| (sale.made, sale.open, sale.refused) = (true, true, None))?;
            Ok(true)
        }
        Err(error) => {
            if !unsure(&error) && !too_often(&error) {
                note_sale(env, owner, id, |sale| sale.refused = sale.refused.or(Some(now())))?;
            }
            Ok(false)
        }
    }
}

// ---- A new price, and cancelling ----------------------------------------------------

/// Gives an open locked offer the price `lamports` for the `orn` units left
/// of it, and for no other amount. Its ORN stay locked. The Market gives the
/// order a new number with it, so that nobody who saw the old price can buy at
/// this one: answered here. For the person it stays the same order.
pub fn reprice_offer(env: &Env, owner: &str, offer: i64, lamports: u64, orn: u64) -> Result<i64> {
    let offer = super::now_of(env.dir, owner, offer);
    if lamports < MIN_LAMPORTS {
        return Err(format!("Smallest sell offer is {} SOL.", show_sol(MIN_LAMPORTS)));
    }
    let mine = fetch_mine(env.market)?;
    let open = item_of(&mine, offer).filter(|item| item["selling"].as_bool() == Some(true) && item["wallet"].as_str() == Some(owner) && item["offer"]["state"] == "open");
    let locked = open.ok_or("That sell order isn't open any more.")?;
    if !is_locked(locked) {
        return Err("This order was placed before ORN were locked. Cancel it and place it again.".into());
    }
    let agent = agent_of(locked).unwrap_or_default().to_string();
    let now = match env.market.board_post(&format!("swaps/{offer}/price"), json!({ "lamports": lamports, "orn": orn })) {
        // An older Market keeps the number.
        Ok(answer) => answer["offer"]["id"].as_i64().unwrap_or(offer),
        // The answer was lost, not the new price perhaps: its list says.
        Err(error) if unsure(&error) => {
            let mine = fetch_mine(env.market).map_err(|_| error.clone())?;
            let set = mine.as_array().into_iter().flatten().find(|item| {
                agent_of(item) == Some(&agent) && item["offer"]["state"] == "open" && item["offer"]["orn"].as_u64() == Some(orn) && item["offer"]["lamports"].as_u64() == Some(lamports)
            });
            set.and_then(|item| item["offer"]["id"].as_i64()).ok_or(error)?
        }
        Err(error) => return Err(error),
    };
    with_lists(env.dir, |lists| {
        went_on(env, owner, &mut lists.links.orders, &agent, offer, now);
        if let Some(li) = lists.links.links.iter().position(|l| l.offer == offer && l.owner == owner && l.cluster == env.cluster) {
            lists.links.links[li].lamports = lamports;
            renumber(env, lists, li, now, orn, lamports);
        }
        Ok(now)
    })
}

/// Takes a locked offer down: the Market gives its ORN back, or, if it can't
/// be reached or doesn't, the steps withdraw them. False when `offer` isn't a
/// locked one.
pub(super) fn cancel(env: &Env, owner: &str, wallet_file: &Path, offer: i64) -> Result<bool> {
    let links = with_lists(env.dir, |lists| Ok(lists.links.links.iter().filter(|l| l.owner == owner && l.cluster == env.cluster).cloned().collect::<Vec<_>>()))?;
    let link = links.iter().find(|l| l.offer == offer && l.selling);
    let Some(sale) = link.and_then(|l| l.sale.as_ref()) else { return cancel_elsewhere(env, owner, wallet_file, offer, &links) };
    if link.is_some_and(|l| l.finished) || sale.returning.is_some() {
        return Ok(true);
    }
    let closed = match env_close(env, offer) {
        Ok(_) => true,
        // Not reached: the wallet takes the ORN back itself.
        Err(error) if unsure(&error) => false,
        // Someone is buying all of it, or the Market has no such offer (any
        // more): then the network still has the ORN, and the wallet takes
        // them back.
        Err(error) => {
            let mine = fetch_mine(env.market)?;
            if matches!(item_of(&mine, offer).and_then(|item| item["offer"]["state"].as_str()), Some("open" | "held" | "swapping" | "locking")) {
                return Err(error);
            }
            true
        }
    };
    note_sale(env, owner, offer, |sale| (sale.returning, sale.closed) = (Some(now()), closed))?;
    Ok(true)
}

/// `cancel` for an offer with no sale kept here: listed on another computer,
/// or a part whose buyer never paid, that became an offer of its own.
fn cancel_elsewhere(env: &Env, owner: &str, wallet_file: &Path, offer: i64, links: &[Link]) -> Result<bool> {
    let mine = fetch_mine(env.market)?;
    let Some(item) = item_of(&mine, offer).filter(|item| item["selling"].as_bool() == Some(true) && sells_locked(links, owner, item)) else { return Ok(false) };
    env_close(env, offer)?;
    // Followed here from now on, if it is known whose sale it is.
    let behind = sale_behind(links, owner, item);
    let Some(agent) = agent_of(item).map(str::to_string).or_else(|| behind.map(|sale| sale.agent.clone())) else { return Ok(true) };
    let units = |name: &str| item["offer"][name].as_u64().unwrap_or(0);
    let link = Link {
        offer,
        selling: true,
        address: item["payout"].as_str().unwrap_or_default().into(),
        owner: owner.into(),
        cluster: env.cluster.into(),
        wallet: wallet_file.to_path_buf(),
        swap: None,
        finished: false,
        taken: None,
        orn: units("orn"),
        lamports: units("lamports"),
        to_pay: 0,
        created: units("created"),
        auto: Default::default(),
        pending: false,
        cancelled: None,
        agreed: None,
        unagreed: false,
        listed: false,
        sale: Some(Sale { agent, made: true, open: true, closed: true, returning: Some(now()), ..Default::default() }),
        extra: Default::default(),
    };
    with_lists(env.dir, |lists| {
        add_link(lists, link);
        Ok(())
    })?;
    Ok(true)
}

// ---- The steps -------------------------------------------------------------------------

/// What the steps of this wallet's sales work with.
struct Tending<'a, 'o, 'g> {
    env: &'a Env<'a>,
    orien: &'a dyn Sells,
    owner: &'a str,
    wallet_file: &'a Path,
    /// The person just approved: `orien` signs.
    approved: bool,
    grants: &'a mut Grants<'o, 'g>,
    /// The network's answer, asked for once a step and again after a change.
    network: Option<Result<Selling>>,
}

/// Moves this wallet's sales along: finishes a lock that was cut off, tells
/// the Market, and brings the ORN of cancelled offers back. `mine` is the
/// Market's list, or null when it couldn't be read. Holds no list while it
/// waits on the network.
pub fn tend(env: &Env, orien: &dyn Sells, owner: &str, wallet_file: &Path, mine: &Value, approved: bool, grants: &mut Grants<'_, '_>) {
    let Ok(links) = with_lists(env.dir, |lists| {
        follow(env, owner, lists, mine);
        Ok(lists.links.links.iter().filter(|l| l.owner == owner && l.cluster == env.cluster && l.sale.is_some()).cloned().collect::<Vec<_>>())
    }) else {
        return;
    };
    let mut at = Tending { env, orien, owner, wallet_file, approved, grants, network: None };
    for link in links.iter().filter(|l| !l.finished) {
        if let Err(error) = at.one(link, mine) {
            eprintln!("sale of offer {}: {error}", link.offer);
        }
    }
    if let Err(error) = at.lost(&links, mine) {
        eprintln!("sales with no offer: {error}");
    }
}

impl Tending<'_, '_, '_> {
    fn network(&mut self) -> Result<Selling> {
        let orien = self.orien;
        self.network.get_or_insert_with(|| orien.selling()).clone()
    }

    /// Signs with the approval kept for `offer`: false when there is none
    /// and the person has to be asked.
    fn sign(&mut self, offer: i64, work: impl FnOnce(&dyn Sells) -> anyhow::Result<()>) -> Result<bool> {
        self.network = None;
        let done = if self.approved {
            work(self.orien)
        } else {
            // None kept: a wallet with no password opens without one.
            let password = approval::approved(self.env.dir, offer, 1, self.wallet_file).unwrap_or(None);
            match self.grants.get(&password) {
                Some(granted) => work(granted.orien.as_ref()),
                None => {
                    say(offer, Some(APPROVAL.into()));
                    return Ok(false);
                }
            }
        };
        say(offer, done.as_ref().err().map(|e| format!("{e:#}")));
        done.map(|_| true).map_err(|e| format!("{e:#}"))
    }

    fn end(&self, offer: i64) -> Result<()> {
        say(offer, None);
        note(self.env, self.owner, offer, |link| link.finished = true)?;
        approval::forget(self.env.dir, offer, Some(self.wallet_file));
        Ok(())
    }

    fn one(&mut self, link: &Link, mine: &Value) -> Result<()> {
        let Some(sale) = &link.sale else { return Ok(()) };
        let id = link.offer;
        if sale.returning.is_some() {
            return self.bring_back(link, sale, mine);
        }
        let state = item_of(mine, id).and_then(|item| item["offer"]["state"].as_str());
        match state {
            Some("open" | "held" | "swapping") => {
                if !sale.open {
                    // The Market found the lock by itself.
                    say(id, None);
                    note_sale(self.env, self.owner, id, |sale| (sale.made, sale.open, sale.refused) = (true, true, None))?;
                }
                Ok(())
            }
            // The Market gives them back: cancelled on another computer, or
            // not locked as it needs.
            Some("returning") => note_sale(self.env, self.owner, id, |sale| {
                sale.why = (!sale.open).then(|| NOT_OPENED.into());
                (sale.made, sale.closed, sale.returning) = (true, true, Some(now()));
            }),
            // Sold, but not all of its sale: someone is still paying for a part.
            Some("done") if still_sells(mine, &sale.agent, id) => Ok(()),
            Some("done") => note_sale(self.env, self.owner, id, |sale| (sale.made, sale.sold, sale.closed, sale.returning) = (true, true, true, Some(now()))),
            _ if !sale.open => self.settle(link, sale),
            // Not listed any more: taken down elsewhere, or run out, or only
            // cut off a long list. The network says which.
            _ if mine.is_array() => {
                let network = self.network()?;
                match sale.on(&network) {
                    None => self.end(id),
                    Some((_, there, _)) if there.withdrawn || state == Some("cancelled") => {
                        note_sale(self.env, self.owner, id, |sale| (sale.closed, sale.returning) = (true, Some(now())))
                    }
                    Some(_) if now_and_then(&format!("offer-{}-{id}", self.owner)) && self.unknown(&sale.agent)? => {
                        note_sale(self.env, self.owner, id, |sale| (sale.closed, sale.returning, sale.why) = (true, Some(now()), Some(NOT_OPENED.into())))
                    }
                    Some(_) => Ok(()),
                }
            }
            _ => Ok(()),
        }
    }

    /// Whether the Market says itself that it has no offer selling from
    /// `agent`'s sale. An error when it doesn't say, which is never a yes.
    fn unknown(&self, agent: &str) -> Result<bool> {
        let said = self.env.market.board_get(&format!("swaps/sale?agent={agent}"))?;
        Ok(said.get("offer").is_some_and(Value::is_null))
    }

    /// Finishes a listing that was cut off, wherever that was.
    fn settle(&mut self, link: &Link, sale: &Sale) -> Result<()> {
        let id = link.offer;
        let network = self.network()?;
        let mut made = sale.on(&network).map(|(seq, ..)| seq);
        if made.is_none() && self.finish(link, sale)? {
            made = Some(sale.seq);
        }
        let Some(seq) = made else {
            // Neither there nor signed: nothing was locked, and nothing will
            // be. A sale that was there and is gone ends the same way.
            if self.signed(sale)? || !self.never_made(sale)? {
                return Ok(());
            }
            return note_sale(self.env, self.owner, id, |sale| sale.returning = Some(now()));
        };
        if tell_locked(self.env, self.owner, id, seq)? {
            return Ok(());
        }
        if sale.refused.is_some_and(|since| now().saturating_sub(since) >= REFUSING_FOR) {
            note_sale(self.env, self.owner, id, |sale| (sale.returning, sale.why) = (Some(now()), Some(NOT_OPENED.into())))?;
        }
        Ok(())
    }

    /// Whether a sale that is nowhere will stay so. The network is asked again
    /// after: a command may have made it, and ended, since it was last asked.
    fn never_made(&mut self, sale: &Sale) -> Result<bool> {
        if !self.orien.never_made(sale.seq)? {
            return Ok(false);
        }
        self.network = None;
        Ok(sale.on(&self.network()?).is_none())
    }

    /// Whether the wallet's file has this sale's order, signed and not final.
    fn signed(&self, sale: &Sale) -> Result<bool> {
        Ok(self.orien.signed_sale()?.is_some_and(|(agent, root)| agent.to_string() == sale.agent && hex32(&root) == sale.root))
    }

    /// Finishes this sale's order if it is signed already: whether it is final
    /// now. The same order at the same number, so never a second lock.
    fn finish(&mut self, link: &Link, sale: &Sale) -> Result<bool> {
        if !self.signed(sale)? || !(self.approved || once_a_minute(&format!("sell-{}-{}", self.owner, link.offer))) {
            return Ok(false);
        }
        let agent = Hash32::from_str(&sale.agent).map_err(|_| "a saved sale is damaged".to_string())?;
        let root = hex::decode(&sale.root).ok().and_then(|b| <[u8; 32]>::try_from(b).ok()).ok_or("a saved sale is damaged")?;
        if !self.sign(link.offer, |orien| orien.sell(sale.seq, &agent, sale.locks, root, sale.until))? {
            return Ok(false);
        }
        note_sale(self.env, self.owner, link.offer, |sale| sale.made = true)?;
        Ok(true)
    }

    /// Brings a sale's ORN back: the Market first, then the wallet itself.
    fn bring_back(&mut self, link: &Link, sale: &Sale, mine: &Value) -> Result<()> {
        let id = link.offer;
        let mut closed = sale.closed;
        if !closed {
            // Refused, there is nothing more to ask of it: it has no such
            // offer, or someone is buying all of it. The network goes on.
            closed = !env_close(self.env, id).is_err_and(|e| unsure(&e));
            if closed {
                // It has its minute from now.
                note_sale(self.env, self.owner, id, |sale| (sale.closed, sale.left_since) = (true, None))?;
                self.network = None;
            }
        }
        let network = self.network()?;
        let Some((seq, there, parts)) = sale.on(&network) else {
            if !sale.made {
                // A lock signed and not final would still take the ORN: it is
                // finished first, and comes back after.
                if self.signed(sale)? {
                    self.finish(link, sale)?;
                    return Ok(());
                }
                if !self.never_made(sale)? {
                    return Ok(());
                }
            }
            return if closed || sale.made { self.end(id) } else { Ok(()) };
        };
        if !sale.made {
            note_sale(self.env, self.owner, id, |sale| sale.made = true)?;
        }
        // Less than the fee of giving it back is nothing.
        let left = u64::try_from(there.left).unwrap_or(0);
        if left <= self.orien.fees().min {
            if parts == 0 {
                return self.end(id);
            }
            // Someone is buying the rest: it finishes, or comes back here.
            return if sale.back { Ok(()) } else { note_sale(self.env, self.owner, id, |sale| (sale.back, sale.left_since) = (true, None)) };
        }
        if sale.back {
            note_sale(self.env, self.owner, id, |sale| sale.back = false)?;
        }
        if there.withdrawn {
            if sale.withdrawn.is_none() {
                note_sale(self.env, self.owner, id, |sale| sale.withdrawn = Some(now()))?;
            }
            return Ok(());
        }
        let Some(since) = sale.left_since.filter(|_| sale.closed == closed) else {
            let since = if closed { now() } else { sale.returning.unwrap_or_else(now) };
            return note_sale(self.env, self.owner, id, |sale| sale.left_since = Some(since));
        };
        // A part whose buyer never paid can become an offer of its own, that
        // sells from the same sale, and so can a part of that one.
        let still_sells = still_sells(mine, &sale.agent, id);
        let has = if sale.sold { LEFTOVER_HAS } else { MARKET_HAS };
        if now().saturating_sub(since) < has || (sale.sold && (still_sells || parts > 0 || !mine.is_array())) {
            return Ok(());
        }
        // Withdrawn a moment ago, and the network hasn't said so yet.
        if sale.withdrawn.is_some_and(|at| now().saturating_sub(at) < 120) || !(self.approved || once_a_minute(&format!("withdraw-{}-{id}", self.owner))) {
            return Ok(());
        }
        if self.sign(id, |orien| orien.withdraw(seq))? {
            note_sale(self.env, self.owner, id, |sale| sale.withdrawn = Some(now()))?;
        }
        Ok(())
    }

    /// Withdraws sales of this wallet's that no offer sells from: a list lost
    /// here, and an offer the Market doesn't have either. Only on its own
    /// word that it has none; never because it couldn't be asked.
    fn lost(&mut self, links: &[Link], mine: &Value) -> Result<()> {
        if !mine.is_array() || !now_and_then(&format!("{}-{}", self.env.dir.display(), self.owner)) {
            return Ok(());
        }
        let network = self.network()?;
        for (seq, agent) in lost_sales(&network, links, mine) {
            if !self.unknown(&agent)? {
                continue;
            }
            // As for SOL left at the wallet's own addresses: with any approval
            // still kept for the wallet, or with none if it has no password.
            let password = approval::any_for(self.env.dir, self.wallet_file).unwrap_or(None);
            let Some(granted) = self.grants.get(&password) else { return Ok(()) };
            granted.orien.withdraw(seq).map_err(|e| format!("{e:#}"))?;
        }
        Ok(())
    }
}

fn env_close(env: &Env, offer: i64) -> Result<Value> {
    env.market.board_post(&format!("swaps/{offer}/close"), json!({}))
}

/// When each thing paced by `now_and_then` was last done, in memory.
static LOOKED: std::sync::Mutex<std::collections::BTreeMap<String, u64>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// True every ten minutes at most for `what`.
fn now_and_then(what: &str) -> bool {
    let mut last = LOOKED.lock().unwrap_or_else(|e| e.into_inner());
    let at = now();
    if last.get(what).is_some_and(|&before| at < before + LOOK_FOR_LOST) {
        return false;
    }
    last.insert(what.to_string(), at);
    true
}

/// This wallet's sales on the network that nothing here or on the Market's
/// list of its offers sells from: each one's order number and agent.
pub fn lost_sales(network: &Selling, links: &[Link], mine: &Value) -> Vec<(u64, String)> {
    network
        .sales
        .iter()
        .filter(|(_, sale, _)| !sale.withdrawn && sale.left > 0)
        .map(|(seq, sale, _)| (*seq, sale.agent.to_string()))
        .filter(|(_, agent)| !links.iter().any(|l| l.sale.as_ref().is_some_and(|s| s.agent == *agent && !l.finished)))
        .filter(|(_, agent)| !mine.as_array().into_iter().flatten().any(|item| agent_of(item) == Some(agent)))
        .collect()
}

// ---- What the window sees --------------------------------------------------------------

/// What an offer being cancelled still brings back: what is left of its sale,
/// less the fee of giving it back.
pub fn coming(link: &Link, network: &Selling, fees: &Fees) -> u64 {
    let on = link.sale.as_ref().filter(|sale| sale.returning.is_some()).and_then(|sale| sale.on(network));
    on.map_or(0, |(_, there, _)| (there.left.max(0) as u64).saturating_sub(fees.min))
}

/// Where an offer of this wallet's stands, when its ORN are locked: "locking",
/// "open" or "returning".
pub fn stage_of(link: &Link) -> Option<&'static str> {
    let sale = link.sale.as_ref().filter(|sale| !link.finished && !sale.back)?;
    Some(match (sale.returning, sale.open) {
        (Some(_), _) => "returning",
        (None, true) => "open",
        (None, false) => "locking",
    })
}

/// This wallet's locked offers, and the parts of them being bought or sold, as
/// the Market lists them.
pub fn views(cluster: &str, owner: &str, lists: &Lists, mine: &Value) -> Vec<View> {
    let mut out = Vec::new();
    let mut seen = Vec::new();
    for link in lists.links.links.iter().filter(|l| l.owner == owner && l.cluster == cluster && l.sale.is_some()) {
        let (Some(sale), Some(stage)) = (&link.sale, stage_of(link)) else { continue };
        let item = item_of(mine, link.offer);
        let state = item.and_then(|i| i["offer"]["state"].as_str()).unwrap_or_default();
        let unpaid = item.and_then(unpaid);
        if sale.sold || (matches!(state, "held" | "swapping") && unpaid.is_none()) {
            continue; // shown below, as what is being bought or was sold
        }
        seen.push(link.offer);
        // While it goes back the Market may say nothing of it any more.
        let units = |name: &str, kept: u64| item.filter(|_| matches!(state, "open" | "returning")).and_then(|i| i["offer"][name].as_u64()).unwrap_or(kept);
        let text = match stage {
            "locking" => "Locking your ORN. It is on the Exchange in a moment.",
            "open" => unpaid.as_deref().unwrap_or(OPEN_TEXT),
            _ if sale.withdrawn.is_some() => "Cancelled. Your ORN come back within the hour.",
            _ => "Cancelled. Your ORN come back in a moment.",
        };
        let mut v = row(row_of(&lists.links.orders, owner, link.offer), link.offer, stage, units("orn", link.orn), units("lamports", link.lamports), link.created, text);
        v.can_cancel = stage != "returning";
        v.payout = Some(link.address.clone());
        v.slow = sale.withdrawn.is_some();
        match said(link.offer) {
            Some(problem) if problem == APPROVAL => {
                v.needs_approval = true;
                v.stage_text = Some(if stage == "returning" { "Approve here to take your ORN back." } else { "Approve here to finish locking your ORN." }.into());
            }
            problem => v.problem = problem.or(sale.why.clone()),
        }
        out.push(v);
    }
    for item in mine.as_array().into_iter().flatten() {
        let Some(id) = item["offer"]["id"].as_i64() else { continue };
        let ours = item["selling"].as_bool() == Some(true) && item["wallet"].as_str() == Some(owner) && item["offer"]["coin"] == "sol";
        if !ours || seen.contains(&id) || !sells_locked(&lists.links.links, owner, item) {
            continue;
        }
        // Its ORN came back since the list was read.
        let its = |l: &&Link| l.owner == owner && l.sale.as_ref().is_some_and(|sale| l.offer == id || agent_of(item) == Some(&sale.agent));
        let mut kept = lists.links.links.iter().filter(its).peekable();
        let over = kept.peek().is_some() && kept.all(|l| l.finished || l.sale.as_ref().is_some_and(|sale| sale.back));
        if over && matches!(item["offer"]["state"].as_str(), Some("locking" | "open" | "returning")) {
            continue;
        }
        let units = |name: &str| item["offer"][name].as_u64().unwrap_or(0);
        let sol = show_sol(units("lamports"));
        let (stage, text) = match item["offer"]["state"].as_str() {
            Some("locking") => ("locking", "Locking your ORN. It is on the Exchange in a moment.".to_string()),
            Some("open") => ("open", unpaid(item).unwrap_or_else(|| OPEN_TEXT.into())),
            Some("returning") => ("returning", "Cancelled. Your ORN come back in a moment.".into()),
            Some("held") if unpaid(item).is_some() => ("open", unpaid(item).unwrap_or_default()),
            Some("held" | "swapping") => ("paying", format!("A buyer is paying {sol} SOL. It arrives by itself, also with this app closed.")),
            Some("done") => ("done", format!("Done: {sol} SOL is in your SOL wallet.")),
            _ => continue,
        };
        // Never two rows under one name.
        let name = Some(row_of(&lists.links.orders, owner, id)).filter(|name| !out.iter().any(|v: &View| v.id == offer_id(*name))).unwrap_or(id);
        let mut v = row(name, id, stage, units("orn"), units("lamports"), units("created"), &text);
        v.can_cancel = matches!(stage, "locking" | "open");
        v.finished = stage == "done";
        v.payout = item["payout"].as_str().map(str::to_string);
        v.other = item["taker_name"].as_str().filter(|n| !n.is_empty()).map(str::to_string);
        out.push(v);
    }
    out
}

/// Said of an order part or all of which was held for a buyer who never paid.
fn unpaid(item: &Value) -> Option<String> {
    let units = item["coming_back"].as_u64().filter(|units| *units > 0)?;
    Some(format!("A buyer didn't pay. {} ORN are for sale again by themselves within a few hours.", money::show(units.into())))
}

const OPEN_TEXT: &str = "On the Exchange. Your ORN are locked until they sell or you cancel. You can close the wallet.";

/// The row of the order that is offer `offer` now, under the `name` it keeps.
fn row(name: i64, offer: i64, stage: &'static str, orn: u64, lamports: u64, created: u64, text: &str) -> View {
    View { locked: true, offer: Some(offer), ..blank(offer_id(name), "sell", stage, orn, lamports, created, text.into()) }
}

#[cfg(test)]
mod tests;
