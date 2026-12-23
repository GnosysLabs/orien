//! The Exchange, for an AI: reading the market and this wallet's orders,
//! and placing, repricing and cancelling them (`crate::ai`).
//!
//! Orders are made by the same code as the Exchange page's (`buy_with`,
//! `sell_with`, `post_offer_with`, `take_offer_with`, `cancel_with`). What
//! is different is the approval, given once in Settings, and what an AI is
//! refused that a person isn't: a price far from what ORN trades at, and an
//! order that would cost more than taking the one already there.
//!
//! No name or word of another person is ever in an answer: only numbers,
//! and the wallet's own sentences.
use super::*;
use crate::ai::{Act, Became, Call, Counted, Need, Plan, Refused, Spend, Tool};
use orien_swap::{book::MIN_PART, sol::MIN_LAMPORTS};
use std::path::{Path, PathBuf};

/// ORN units, and lamports, in a whole coin.
const COIN: u128 = 1_000_000_000;
/// Orders one `trade_now` may take, as the Exchange page's own.
const PARTS: usize = 5;
/// Lines of each side of the market, and trades, in one answer.
const LINES: usize = 15;
/// How long a cancelled buy order's SOL is waited for, to place the new one.
const CLOSING: Duration = Duration::from_secs(5 * 60);
/// How far from recent trades an AI may go: it buys at 1.5 times them at
/// most, and sells at half of them at least.
const TOO_HIGH: (u64, u64) = (3, 2);
const TOO_LOW: (u64, u64) = (1, 2);

const FAR: &str = "The price was too far from recent trades.";
const NO_ORDER: &str = "There is no open order with that id. Look at my_orders: an order's id changes when its price does, and one that is filled or cancelled is gone.";
const NOT_NOW: &str = "That order can't be changed or cancelled now: it is being filled, is already closing, or is over. Look at my_orders.";
// Found only while an order is being changed: the person reads these in the
// log.
const GONE: &str = "That order was filled or cancelled first.";
const FILLED: &str = "It was filled first, so nothing was left to place again.";
const NOT_TOLD: &str = "The old order was cancelled, but the Market didn't say how much of it was left.";
const BALANCE: &str = "Couldn't read this wallet's balance just now. Try again in a moment.";

pub(crate) fn tools() -> Vec<Tool> {
    let text = |about: &str| json!({"type":"string","description":about});
    let object = |fields: Value, required: &[&str]| json!({"type":"object","properties":fields,"required":required,"additionalProperties":false});
    let side = || json!({"type":"string","enum":["buy","sell"],"description":"buy ORN with SOL, or sell ORN for SOL."});
    let id = || text("The order's id, from my_orders.");
    let look = |name, title, about, input| Tool { name, title, about, input, needs: Need::Look, undoes: false };
    let trade = |name, title, about, input| Tool { name, title, about, input, needs: Need::Trade, undoes: name == "cancel_order" };
    vec![
        look("wallet_status", "Read the wallet",
            "Reads the open wallet: its name, its ORN and SOL, what a SOL is worth in dollars, whether you may trade with it, and how much of the person's limits is left for the next 24 hours.",
            object(json!({}), &[])),
        look("market", "Read the market",
            "Reads the Exchange: the open sell orders (cheapest first) and buy orders (highest first), with yours marked, the latest trades, and the price on Xendris, another exchange, when it is known. Prices are SOL for one ORN.",
            object(json!({}), &[])),
        look("my_orders", "Read my orders",
            "Reads the person's open orders and trades still going on: id, side, amount left, price, state, and whether the order can be changed or cancelled now. An order's id changes when its price is changed.",
            object(json!({}), &[])),
        look("my_trades", "Read my trades",
            "Reads what the person bought and sold lately, newest first, with how many minutes ago each trade or its order began. Use it to say what sold overnight.",
            object(json!({}), &[])),
        trade("place_order", "Place an order",
            "Puts a buy or sell order on the Exchange at a price, to wait there until someone takes it or part of it. A buy order locks its SOL (plus a deposit and fees, most of which come back) until it is filled or cancelled. A sell order waits while Orien Wallet is open. The smallest order is 0.01 SOL. To trade at once with the orders already there, use trade_now.",
            object(json!({
                "side": side(),
                "orn": text("How much ORN, such as \"250\"."),
                "price": text("SOL for one ORN, such as \"0.0000315\"."),
            }), &["side", "orn", "price"])),
        trade("trade_now", "Buy or sell now",
            "Buys ORN from the cheapest sell orders, or sells ORN into the highest buy orders, at once: up to 5 orders, none worse than worst_price. It may trade less than asked when there isn't enough at that price; the answer says how much. Look at market first.",
            object(json!({
                "side": side(),
                "orn": text("How much ORN to buy or sell, such as \"250\". Leave it out when you give sol."),
                "sol": text("To buy only: how much SOL to spend, such as \"0.05\", instead of orn."),
                "worst_price": text("SOL for one ORN: the most to pay when buying, or the least to get when selling."),
            }), &["side", "worst_price"])),
        trade("reprice_order", "Change an order's price",
            "Moves what is left of an open order to a new price: cancels it and places it again. A buy order's SOL has to come back first, which takes a minute or two. The order gets a new id. If the new order can't be placed, the old one stays cancelled and the answer says so.",
            object(json!({
                "id": id(),
                "price": text("The new price: SOL for one ORN."),
            }), &["id", "price"])),
        trade("cancel_order", "Cancel an order",
            "Takes an open order off the Exchange. A buy order's SOL comes back to the wallet by itself, usually within a minute or two.",
            object(json!({"id": id()}), &["id"])),
    ]
}

// ---- Arguments --------------------------------------------------------------------------------

/// An argument as text: some AI apps send numbers as numbers.
fn text_of(args: &Value, name: &str) -> Option<String> {
    match &args[name] {
        Value::String(text) => Some(text.trim().to_string()).filter(|text| !text.is_empty()),
        // Never "3.1e-5": written out, as people write it.
        Value::Number(number) => Some(match number.as_u64() {
            Some(whole) => whole.to_string(),
            None => format!("{:.9}", number.as_f64()?).trim_end_matches('0').trim_end_matches('.').to_string(),
        }),
        _ => None,
    }
}

fn orn_of(args: &Value, name: &str) -> Result<u64> {
    money::read(&text_of(args, name).ok_or_else(|| format!("Give {name}, such as \"250\"."))?)
}

/// A price: lamports for one whole ORN.
fn price_of(args: &Value, name: &str) -> Result<u64> {
    let wrong = || format!("Give {name} as SOL for one ORN, such as \"0.0000315\", with 9 decimals at most.");
    exchange::read_sol(&text_of(args, name).ok_or_else(wrong)?).ok().filter(|price| *price > 0).ok_or_else(wrong)
}

fn sells(args: &Value) -> Result<bool> {
    match args["side"].as_str() {
        Some("buy") => Ok(false),
        Some("sell") => Ok(true),
        _ => Err("side is \"buy\" or \"sell\".".into()),
    }
}

/// What `orn` comes to at `price`: a buy never pays more than its price, a
/// sale never gets less.
fn worth(orn: u64, price: u64, selling: bool) -> Result<u64> {
    let exact = orn as u128 * price as u128;
    u64::try_from(if selling { exact.div_ceil(COIN) } else { exact / COIN }).map_err(|_| "That amount is too large.".to_string())
}

fn show_orn(units: u64) -> String {
    money::show(units.into())
}

// ---- Where a call trades ------------------------------------------------------------------------

/// What a trade reports to as it goes: the call, or a stand-in on a test
/// network (`e2e`).
pub(crate) trait Going {
    /// The session to go on in, or why to end here.
    fn still(&self) -> Result<u64>;
    fn count(&self, order: &str, spend: Spend, shared: bool);
    fn uncount(&self, order: &str, left: Spend);
    /// A name for this change that no other has.
    fn request(&self) -> String;
}

impl Going for Call {
    fn still(&self) -> Result<u64> {
        Call::still(self)
    }
    fn count(&self, order: &str, spend: Spend, shared: bool) {
        Call::count(self, order, spend, shared);
    }
    fn uncount(&self, order: &str, left: Spend) {
        Call::uncount(self, order, left);
    }
    fn request(&self) -> String {
        Call::request(self)
    }
}

/// The wallet a call trades with.
pub(super) struct Trader<'a> {
    pub(super) ctx: Context,
    pub(super) owner: &'a str,
    pub(super) password: Option<Zeroizing<String>>,
    pub(super) going: &'a dyn Going,
}

fn looker(call: &Call) -> Result<Context> {
    context(&call.app, call.still()?, &call.owner)
}

fn trader(call: &Call) -> Result<Trader<'_>> {
    Ok(Trader { ctx: looker(call)?, owner: &call.owner, password: call.password()?, going: call })
}

impl Trader<'_> {
    fn used(&self) -> Option<&str> {
        self.password.as_ref().map(|password| password.as_str())
    }

    fn wallet(&self) -> Result<Wallet> {
        opened(&self.ctx.profile, self.used())
    }

    /// The wallet's lock, waiting ten seconds for another payment.
    fn writer(&self) -> Result<std::fs::File> {
        for _ in 0..40 {
            if let Ok(held) = payments::writer(&self.ctx.profile) {
                return Ok(held);
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        payments::writer(&self.ctx.profile)
    }

    pub(super) fn place(&self, selling: bool, orn: u64, lamports: u64) -> Result<String> {
        if selling { self.place_sell(orn, lamports) } else { self.place_buy(orn, lamports) }
    }

    fn place_buy(&self, orn: u64, lamports: u64) -> Result<String> {
        let ctx = &self.ctx;
        let book = read_book(&*ctx.market, self.owner).map_err(|e| if e == UNREACHED { exchange::NO_NETWORK.into() } else { e })?;
        let filler = book.filler.ok_or("The Market has no order book open right now.")?;
        let wallet = self.wallet()?;
        let generation = self.going.still()?;
        let placed = buy_with(ctx, self.owner, generation, &wallet, self.used(), orn, lamports, &filler, Some(&self.going.request()))?;
        let id = placed["id"].as_str().unwrap_or_default().to_string();
        self.going.count(&id, Spend { lamports, orn: 0 }, false);
        Ok(id)
    }

    fn place_sell(&self, orn: u64, lamports: u64) -> Result<String> {
        let ctx = &self.ctx;
        // An order of the same price takes this one in: told apart, since
        // what is left of the person's own says nothing of ours.
        let before: Vec<i64> = own_offers(&*ctx.market, self.owner)?.into_iter().map(|offer| offer.id).collect();
        let _writer = self.writer()?;
        let wallet = self.wallet()?;
        let generation = self.going.still()?;
        let offer = post_offer_with(ctx, self.owner, generation, &wallet, self.used(), orn, lamports)?;
        let id = offers::offer_id(offer);
        self.going.count(&id, Spend { lamports: 0, orn }, before.contains(&offer));
        Ok(id)
    }

    /// The order `id`, if it is open and can be changed.
    pub(super) fn open_order(&self, id: &str) -> Result<Open> {
        if let Some(offer) = offers::offer_of(id) {
            let own = own_offers(&*self.ctx.market, self.owner)?.into_iter().find(|own| own.id == offer);
            return own.map(|own| Open { selling: true, orn: own.orn, lamports: own.lamports }).ok_or_else(|| NO_ORDER.into());
        }
        let order = exchange::load(&self.ctx.profile.root)
            .into_iter()
            .find(|order| order.id == id && order.book && order.role == OrderRole::Buyer && order.belongs_to(self.owner, &self.ctx.profile.file))
            .ok_or(NO_ORDER)?;
        if !exchange::view(&order).can_cancel {
            return Err(NOT_NOW.into());
        }
        let left = order.orn_left.unwrap_or(order.orn);
        Ok(Open { selling: false, orn: left, lamports: part(order.lamports, left, order.orn) })
    }

    /// Takes an open order off the Exchange. What was left of a sell order
    /// stops counting at once; a buy order counts until its SOL is back.
    pub(super) fn cancel(&self, id: &str) -> Result<Open> {
        let offer = offers::offer_of(id);
        // The parts bought of a sell order, read before what is left of it:
        // one bought from here on isn't left any more, however long the
        // cancel waits for a step of the wallet's.
        let before = offer.map_or(Ok(Vec::new()), |offer| bought_of(&*self.ctx.market, offer))?;
        // Read again: part of it may have gone since it was looked at.
        let mut open = self.open_order(id).map_err(|why| if why == NO_ORDER || why == NOT_NOW { GONE.into() } else { why })?;
        self.going.still()?;
        cancel_with(&self.ctx, self.owner, id)?;
        if let Some(offer) = offer {
            let since = self.bought_since(offer, &before)?;
            let left = open.orn.saturating_sub(since);
            open = Open { orn: left, lamports: part(open.lamports, left, open.orn), ..open };
            self.going.uncount(id, Spend { lamports: 0, orn: left });
        }
        Ok(open)
    }

    /// How much of sell order `offer`, now cancelled, was bought since
    /// `before`: without it, more could be placed again than was left.
    fn bought_since(&self, offer: i64, before: &[(i64, u64)]) -> Result<u64> {
        for wait in [1, 2, 4, 0] {
            if let Ok(now) = bought_of(&*self.ctx.market, offer) {
                return Ok(now.iter().filter(|(id, _)| !before.iter().any(|(old, _)| old == id)).map(|(_, orn)| orn).sum());
            }
            std::thread::sleep(Duration::from_secs(wait));
        }
        Err(NOT_TOLD.into())
    }

    /// Moves what is left of an order to `price`. Returns the new order's id
    /// and what it is for.
    pub(super) fn reprice(&self, id: &str, price: u64) -> Result<(String, u64, u64)> {
        let open = self.cancel(id)?;
        let again = || -> Result<(String, u64, u64)> {
            let orn = if open.selling { open.orn } else { self.closed(id)? };
            let lamports = worth(orn, price, open.selling)?;
            if !open.selling {
                self.wait_for_sol(lamports)?;
            }
            Ok((self.place(open.selling, orn, lamports)?, orn, lamports))
        };
        again().map_err(|why| format!("The old order was cancelled, but the new one was not placed. {why}"))
    }

    /// Waits until a cancelled buy order is closed: how much of it was left.
    pub(super) fn closed(&self, id: &str) -> Result<u64> {
        let started = std::time::Instant::now();
        loop {
            let order = exchange::load(&self.ctx.profile.root).into_iter().find(|order| order.id == id).ok_or("Could not find that buy order.")?;
            match order.stage {
                OrderStage::Cancelled { .. } => {
                    return Some(order.orn_left.unwrap_or(order.orn)).filter(|left| *left > 0).ok_or_else(|| FILLED.into());
                }
                OrderStage::Done => return Err(FILLED.into()),
                _ => {}
            }
            self.going.still()?;
            if started.elapsed() > CLOSING {
                return Err("Its SOL is still on the way back. Place the order again once it is here.".into());
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }

    /// Waits a little for SOL that is on its way back.
    pub(super) fn wait_for_sol(&self, lamports: u64) -> Result<()> {
        let started = std::time::Instant::now();
        loop {
            match self.can_buy(lamports, 0) {
                Err(why) if started.elapsed() > Duration::from_secs(60) => return Err(why),
                Ok(()) => return Ok(()),
                Err(_) => std::thread::sleep(Duration::from_secs(3)),
            }
            self.going.still()?;
        }
    }

    /// Whether the wallet's SOL covers a buy order of `lamports`, once
    /// `back` has come back from the order it replaces.
    pub(super) fn can_buy(&self, lamports: u64, back: u64) -> Result<()> {
        let sol = &self.ctx.sol;
        let own = match self.ctx.profile.solana_address() {
            Some(address) => address,
            None => own_sol(&self.ctx.profile, &self.wallet()?).0,
        };
        let key = solana::address(&own).map_err(|_| BALANCE.to_string())?;
        let balance = sol.balance(&key).map_err(|e| format!("Could not reach Solana: {e}"))?;
        let free = balance.saturating_sub(offers::owed(&self.ctx.profile.root, self.owner, self.ctx.cluster)).saturating_add(back);
        let extras = exchange::order_extras(sol)?;
        if free >= lamports.saturating_add(extras) {
            return Ok(());
        }
        Err(format!(
            "This wallet has {} SOL free. That order needs about {} SOL: {} SOL for the ORN, and a deposit and fees, most of which come back.",
            exchange::show_sol(free),
            exchange::show_sol(lamports.saturating_add(extras)),
            exchange::show_sol(lamports)
        ))
    }

    /// Whether the wallet holds `orn` more than its other sell orders offer.
    pub(super) fn can_sell(&self, orn: u64, replacing: u64) -> Result<()> {
        let held = spendable(&self.ctx).ok_or(BALANCE)?;
        let offered: u64 = own_offers(&*self.ctx.market, self.owner)?.iter().map(|offer| offer.orn).sum();
        let free = held.saturating_sub(offered.saturating_sub(replacing));
        if free >= orn {
            return Ok(());
        }
        Err(format!("This wallet has {} ORN, and {} ORN of it is free after its other sell orders.", show_orn(held), show_orn(free)))
    }

    /// Buys at once from the cheapest sell orders. Returns the ORN bought,
    /// the SOL it cost, and why it stopped early, if it did.
    pub(super) fn buy_now(&self, by: &str, amount: &str, worst: u64, most: u64) -> Result<(u64, u64, Option<String>)> {
        // Planned again: the market may have moved while the person was asked.
        // The deposits are read from the network it trades on.
        let each = offers::take_extras(&self.ctx.sol).ok();
        let planned = plan_buy_with(&self.ctx, self.owner, by, amount, Some(exchange::show_sol(worst)), None, each)?;
        if planned.parts.is_empty() {
            return Err("The sell orders at that price were gone.".into());
        }
        let batch = self.going.request();
        let (mut bought, mut cost) = (0u64, 0u64);
        for one in &planned.parts {
            let (orn, sol) = (money::read(&one.orn)?, exchange::read_sol(&one.sol)?);
            if cost.saturating_add(sol) > most {
                let why = "The rest costs more than when this was allowed.".to_string();
                return if bought > 0 { Ok((bought, cost, Some(why))) } else { Err("The price went up before it could be bought.".into()) };
            }
            let taken = (|| {
                let _writer = self.writer()?;
                let wallet = self.wallet()?;
                let generation = self.going.still()?;
                take_offer_with(&self.ctx, self.owner, generation, &wallet, self.used(), one.offer, orn, Some(&batch))
            })();
            match taken {
                Ok(taken) => {
                    let sol = exchange::read_sol(&taken.sol)?;
                    self.going.count(&taken.id, Spend { lamports: sol, orn: 0 }, false);
                    bought += money::read(&taken.orn)?;
                    cost += sol;
                }
                Err(why) => {
                    // Its answer was lost: it may be under way after all, so
                    // it counts until that is known. An earlier one that is
                    // still waited for counts already.
                    if why != offers::TAKE_WAITING && offers::waiting_take(&self.ctx.profile.root, self.owner, one.offer) {
                        self.going.count(&offers::offer_id(one.offer), Spend { lamports: sol, orn: 0 }, true);
                    }
                    return if bought > 0 { Ok((bought, cost, Some(why))) } else { Err(why) };
                }
            }
        }
        Ok((bought, cost, None))
    }

    /// Sells at once into the highest buy orders, as `buy_now`.
    pub(super) fn sell_now(&self, orn: u64, worst: u64) -> Result<(u64, u64, Option<String>)> {
        let parts = plan_sale(&bids(&*self.ctx.market, self.owner)?, orn, worst);
        if parts.is_empty() {
            return Err("The buy orders at that price were gone.".into());
        }
        let batch = self.going.request();
        let (mut sold, mut got) = (0u64, 0u64);
        for (id, units, lamports) in parts {
            let known: Vec<String> = exchange::load(&self.ctx.profile.root).into_iter().map(|order| order.id).collect();
            let made = (|| {
                let offer = book_offer(&self.ctx, id)?;
                let _writer = self.writer()?;
                let wallet = self.wallet()?;
                let generation = self.going.still()?;
                sell_with(&self.ctx, self.owner, generation, wallet, self.used(), &offer, id, units, Some(&batch))
            })();
            // Kept before its first step: a sale whose step failed goes on.
            let sale = exchange::load(&self.ctx.profile.root).into_iter().find(|order| order.role == OrderRole::Seller && order.server_id == Some(id) && !known.contains(&order.id));
            match (sale, made) {
                (Some(sale), _) => {
                    self.going.count(&sale.id, Spend { lamports: 0, orn: units }, false);
                    sold += units;
                    got += sale.lamports;
                }
                (None, Err(why)) => return if sold > 0 { Ok((sold, got, Some(why))) } else { Err(why) },
                (None, Ok(_)) => {
                    self.going.count(&format!("part-of-{id}"), Spend { lamports: 0, orn: units }, true);
                    sold += units;
                    got += lamports;
                }
            }
        }
        Ok((sold, got, None))
    }
}

/// An open order: what is left of it, and its price for that.
#[derive(Clone, Copy, Debug)]
pub(super) struct Open {
    pub(super) selling: bool,
    pub(super) orn: u64,
    pub(super) lamports: u64,
}

impl Open {
    fn side(&self) -> String {
        if self.selling { "sell" } else { "buy" }.into()
    }
    fn act(&self, kind: &str) -> Act {
        Act {
            kind: kind.into(),
            orn: Some(show_orn(self.orn)),
            sol: Some(exchange::show_sol(self.lamports)),
            price: Some(per_orn(self.lamports, self.orn)),
            side: Some(self.side()),
            ..Default::default()
        }
    }
}

/// `part` of `whole`'s lamports, rounded up.
fn part(lamports: u64, part: u64, whole: u64) -> u64 {
    if whole == 0 { lamports } else { (lamports as u128 * part.min(whole) as u128).div_ceil(whole as u128) as u64 }
}

/// This wallet's ORN that can be spent.
fn spendable(ctx: &Context) -> Option<u64> {
    let profile = &ctx.profile;
    profile.client().account(&profile.address, profile.next()).spendable.map(|units| units.clamp(0, u64::MAX.into()) as u64)
}

/// One of this wallet's sell orders, open on the board.
struct Own {
    id: i64,
    orn: u64,
    lamports: u64,
}

fn own_offers(market: &dyn Board, owner: &str) -> Result<Vec<Own>> {
    let mine = market.board_get("swaps/mine")?;
    Ok(mine["swaps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["selling"].as_bool() == Some(true) && item["wallet"].as_str() == Some(owner))
        .map(|item| &item["offer"])
        .filter(|offer| offer["coin"] == "sol" && offer["state"] == "open")
        .filter_map(|offer| Some(Own { id: offer["id"].as_i64()?, orn: offer["orn"].as_u64()?, lamports: offer["lamports"].as_u64()? }))
        .collect())
}

/// The parts bought of a sell order, done or under way: their ids and ORN.
fn bought_of(market: &dyn Board, offer: i64) -> Result<Vec<(i64, u64)>> {
    let mine = market.board_get("swaps/mine")?;
    let parts = mine["swaps"].as_array().into_iter().flatten().map(|item| &item["offer"]).filter(|part| part["parent"].as_i64() == Some(offer));
    Ok(parts.filter_map(|part| Some((part["id"].as_i64()?, part["orn"].as_u64()?))).collect())
}

/// An open buy order, as a sale into it sees it.
#[derive(Clone, Debug)]
pub(super) struct Bid {
    pub(super) id: i64,
    pub(super) orn: u64,
    pub(super) lamports: u64,
    /// The whole order's, whose price each part is paid at.
    orn_total: u64,
    lamports_total: u64,
    pub(super) mine: bool,
}

impl Bid {
    /// What `orn` of it pays, if it may be sold: a part and what it leaves
    /// are each worth the least part (`orien_swap::book::Book::share`).
    fn pays(&self, orn: u64) -> Option<u64> {
        if orn == 0 || orn > self.orn {
            return None;
        }
        if orn == self.orn {
            return Some(self.lamports);
        }
        let paid = (self.lamports_total as u128 * orn as u128 / self.orn_total.max(1) as u128) as u64;
        (paid >= MIN_PART && self.lamports.checked_sub(paid)? >= MIN_PART).then_some(paid)
    }
}

pub(super) fn bids(market: &dyn Board, owner: &str) -> Result<Vec<Bid>> {
    let list = market.board_get("swaps?coins=sol&sides=buy")?;
    Ok(list["offers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|offer| offer["book"].as_bool() == Some(true) && offer["order_pubkey"].is_string())
        .filter_map(|offer| {
            let (orn, lamports) = (offer["orn"].as_u64()?, offer["lamports"].as_u64()?);
            Some(Bid {
                id: offer["id"].as_i64()?,
                orn,
                lamports,
                orn_total: offer["orn_total"].as_u64().unwrap_or(orn),
                lamports_total: offer["lamports_total"].as_u64().unwrap_or(lamports),
                mine: offer["buyer_orien"].as_str() == Some(owner),
            })
        })
        .filter(|bid| bid.orn > 0 && bid.lamports > 0)
        .collect())
}

/// Whether `a` pays more for an ORN than `b`: lamports and ORN of each.
fn dearer(a: (u64, u64), b: (u64, u64)) -> std::cmp::Ordering {
    (a.0 as u128 * b.1 as u128).cmp(&(b.0 as u128 * a.1 as u128))
}

/// Lamports for one whole ORN, rounded down.
fn price(lamports: u64, orn: u64) -> u64 {
    if orn == 0 { 0 } else { u64::try_from(lamports as u128 * COIN / orn as u128).unwrap_or(u64::MAX) }
}

/// Selling `orn` into buy orders at `worst` or better, dearest first, each
/// whole or in a part it allows (market.ts, `sellPlan`): (order, ORN, SOL).
fn plan_sale(bids: &[Bid], orn: u64, worst: u64) -> Vec<(i64, u64, u64)> {
    let mut open: Vec<&Bid> = bids.iter().filter(|bid| !bid.mine && bid.lamports as u128 * COIN >= worst as u128 * bid.orn as u128).collect();
    open.sort_by(|a, b| dearer((b.lamports, b.orn), (a.lamports, a.orn)).then(a.id.cmp(&b.id)));
    let mut left = orn;
    let mut parts = Vec::new();
    for bid in open {
        if left == 0 || parts.len() == PARTS {
            break;
        }
        // As much as is wanted, or as leaves enough of the order.
        let spared = bid.lamports.saturating_sub(MIN_PART) as u128 * bid.orn_total as u128 / bid.lamports_total.max(1) as u128;
        let some = left.min(u64::try_from(spared).unwrap_or(u64::MAX));
        let fit = [left.min(bid.orn), some].into_iter().find_map(|orn| Some((orn, bid.pays(orn)?)));
        if let Some((orn, lamports)) = fit {
            parts.push((bid.id, orn, lamports));
            left -= orn;
        }
    }
    parts
}

// ---- Prices an AI may use ---------------------------------------------------------------------------

/// What ORN trades at, in lamports for one: the lowest and highest of what
/// is known. None when nothing traded lately.
pub(super) fn trades_at(market: &dyn Board) -> Result<Option<(u64, u64)>> {
    let history = market.board_get("swaps/history")?;
    let ours = middle(&recent(&history, exchange::now()));
    let there = xendris(market);
    let known: Vec<u64> = ours.into_iter().chain(there).filter(|price| *price > 0).collect();
    Ok(known.iter().min().zip(known.iter().max()).map(|(low, high)| (*low, *high)))
}

/// The latest trades' prices, newest first, of the last 30 days.
fn recent(history: &Value, now: u64) -> Vec<u64> {
    history["swaps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["coin"] == "sol" && row["at"].as_u64().is_some_and(|at| now.saturating_sub(at) < 30 * 86_400))
        .filter_map(|row| Some(price(row["lamports"].as_u64()?, row["orn"].as_u64()?)))
        .filter(|price| *price > 0)
        .take(9)
        .collect()
}

/// The one in the middle, so a single odd trade moves nothing.
fn middle(prices: &[u64]) -> Option<u64> {
    let mut sorted = prices.to_vec();
    sorted.sort_unstable();
    sorted.get(sorted.len() / 2).copied()
}

/// The last price on Xendris, in lamports, when the Market knows it.
fn xendris(market: &dyn Board) -> Option<u64> {
    let dollars = market.board_get("nexus?markets=true").ok()?["xendris"]["data"]["last"].as_f64()?;
    let sol = market.board_get("swaps?coins=sol&sides=buy").ok()?["solana"]["usd"].as_f64().filter(|usd| *usd > 0.)?;
    Some((dollars / sol * COIN as f64).round() as u64)
}

/// Whether an AI may trade at `price`, going by `known` trades.
fn near(price: u64, selling: bool, known: Option<(u64, u64)>) -> std::result::Result<(), String> {
    let Some((low, high)) = known else { return Ok(()) };
    let bound = if selling { (low as u128 * TOO_LOW.0 as u128).div_ceil(TOO_LOW.1 as u128) } else { high as u128 * TOO_HIGH.0 as u128 / TOO_HIGH.1 as u128 };
    if if selling { price as u128 >= bound } else { price as u128 <= bound } {
        return Ok(());
    }
    let bound = exchange::show_sol(u64::try_from(bound).unwrap_or(u64::MAX));
    Err(if selling {
        format!("That is too far below what ORN trades at. Orien Wallet doesn't let an AI sell below {bound} SOL for one ORN now. The person can do it by hand in the Exchange.")
    } else {
        format!("That is too far above what ORN trades at. Orien Wallet doesn't let an AI buy above {bound} SOL for one ORN now. The person can do it by hand in the Exchange.")
    })
}

/// Whether an order at `price` would only cost more than taking what is
/// there: `best`, the other side's best price, not this account's own.
fn worse_than_taking(price: u64, selling: bool, best: Option<u64>) -> Result<()> {
    match best {
        Some(best) if selling && price <= best => {
            Err(format!("Someone already offers to buy at {} SOL for one ORN. Use trade_now to sell to them, or ask for more.", exchange::show_sol(best)))
        }
        Some(best) if !selling && price >= best => {
            Err(format!("Someone already sells at {} SOL for one ORN. Use trade_now to buy from them, or offer less.", exchange::show_sol(best)))
        }
        _ => Ok(()),
    }
}

pub(super) fn best(market: &dyn Board, owner: &str, selling: bool) -> Result<Option<u64>> {
    Ok(if selling {
        bids(market, owner)?.iter().filter(|bid| !bid.mine).map(|bid| price(bid.lamports, bid.orn)).max()
    } else {
        read_offers(market)?.iter().filter(|(_, ask)| !ask.mine).map(|(_, ask)| price(ask.lamports, ask.orn)).min()
    })
}

// ---- Looking --------------------------------------------------------------------------------------------

/// Answers a tool that only reads.
pub(crate) fn read(call: &Call, tool: &str) -> Result<Value> {
    let ctx = looker(call)?;
    match tool {
        "wallet_status" => status(call, &ctx),
        "market" => market(&*ctx.market, &call.owner),
        "my_orders" => Ok(json!({ "orders": listed(call)?.iter().filter(|view| open_or_going(view)).map(order).collect::<Vec<_>>() })),
        _ => Ok(json!({ "trades": listed(call)?.iter().filter_map(trade).take(50).collect::<Vec<_>>() })),
    }
}

fn status(call: &Call, ctx: &Context) -> Result<Value> {
    let profile = &ctx.profile;
    let own = profile.address.to_string();
    let sol = profile.solana_address().and_then(|address| solana::address(&address).ok()).and_then(|key| ctx.sol.balance(&key).ok());
    let usd = ctx.market.board_get("swaps?coins=sol&sides=buy").ok().and_then(|list| list["solana"]["usd"].as_f64());
    Ok(json!({
        "wallet": profile.wallets.iter().find(|wallet| wallet.address == own).map(|wallet| wallet.name.clone()),
        "orn": spendable(ctx).map(show_orn),
        "sol": sol.map(exchange::show_sol),
        "sol_in_usd": usd,
        "signed_in": ctx.market.signed_in(),
        "you": call.allowance()?,
    }))
}

fn market(market: &dyn Board, owner: &str) -> Result<Value> {
    let line = |orn: u64, lamports: u64, mine: bool| {
        let mut line = json!({ "price": per_orn(lamports, orn), "orn": show_orn(orn), "sol": exchange::show_sol(lamports) });
        if mine {
            line["yours"] = true.into();
        }
        line
    };
    let mut asks: Vec<offers::Ask> = read_offers(market)?.into_iter().map(|(_, ask)| ask).filter(|ask| ask.orn > 0).collect();
    asks.sort_by(|a, b| dearer((a.lamports, a.orn), (b.lamports, b.orn)));
    let mut bids = bids(market, owner)?;
    bids.sort_by(|a, b| dearer((b.lamports, b.orn), (a.lamports, a.orn)));
    let now = exchange::now();
    let history = market.board_get("swaps/history")?;
    let trades: Vec<Value> = history["swaps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["coin"] == "sol")
        .filter_map(|row| {
            let mut one = line(row["orn"].as_u64()?, row["lamports"].as_u64()?, false);
            one["minutes_ago"] = (now.saturating_sub(row["at"].as_u64()?) / 60).into();
            Some(one)
        })
        .take(LINES)
        .collect();
    Ok(json!({
        "sell_orders": asks.iter().take(LINES).map(|ask| line(ask.orn, ask.lamports, ask.mine)).collect::<Vec<_>>(),
        "buy_orders": bids.iter().take(LINES).map(|bid| line(bid.orn, bid.lamports, bid.mine)).collect::<Vec<_>>(),
        "latest_trades": trades,
        "xendris_price": xendris(market).map(exchange::show_sol),
        "sol_in_usd": market.board_get("swaps?coins=sol&sides=buy").ok().and_then(|list| list["solana"]["usd"].as_f64()),
    }))
}

fn listed(call: &Call) -> Result<Vec<View>> {
    let mine = mine_now(&call.app, call.still()?, &call.owner)?;
    if !mine.signed_in {
        return Err("signed-out".into());
    }
    Ok(mine.orders)
}

fn units(view: &View) -> (u64, u64) {
    (money::read(&view.orn).unwrap_or(0), exchange::read_sol(&view.sol).unwrap_or(0))
}

/// A cancelled buy order isn't finished for a while: the wallet still looks
/// after SOL that may come to it late. It is over all the same.
fn open_or_going(view: &View) -> bool {
    !view.finished && view.stage != "cancelled"
}

/// An open order or a trade going on, without anyone's name.
fn order(view: &View) -> Value {
    let (orn, lamports) = units(view);
    let bought = view.orn_bought.as_deref().and_then(|text| money::read(text).ok()).unwrap_or(0);
    let state = match view.stage {
        "open" => "open",
        "cancelling" => "closing",
        "pay" | "opening" | "registering" if view.kind == "book" => "being placed",
        _ => "trading now",
    };
    let mut told = json!({
        "id": view.id,
        "side": view.role,
        "price": per_orn(lamports, orn),
        "orn_left": show_orn(orn.saturating_sub(bought)),
        "sol_left": exchange::show_sol(part(lamports, orn.saturating_sub(bought), orn)),
        "state": state,
        "can_change": view.can_cancel && (view.stage == "open" || view.kind == "book"),
        "placed_minutes_ago": exchange::now().saturating_sub(view.created) / 60,
    });
    if bought > 0 {
        told["orn_bought"] = show_orn(bought).into();
    }
    // The wallet's own words: why it waits, or what is wrong.
    if let Some(note) = view.problem.as_ref().or(view.stage_text.as_ref()) {
        told["note"] = note.clone().into();
    }
    if view.needs_approval {
        told["note"] = "It waits for the person to approve it in the Exchange.".into();
    }
    told
}

/// Something bought or sold: a finished trade, or the filled part of a buy
/// order.
fn trade(view: &View) -> Option<Value> {
    let (orn, lamports) = units(view);
    let bought = view.orn_bought.as_deref().and_then(|text| money::read(text).ok()).unwrap_or(0);
    let (traded, paid) = match (view.kind, view.role, view.stage) {
        ("book", "buy", _) if bought > 0 => (bought, part(lamports, bought, orn)),
        // An offer taken whose SOL came back ends as "done" too, and says so.
        (_, _, "done") if view.stage_text.as_deref() != Some("Done: your SOL went back to your SOL wallet.") => (orn, lamports),
        _ => return None,
    };
    Some(json!({
        "side": view.role,
        "orn": show_orn(traded),
        "sol": exchange::show_sol(paid),
        "price": per_orn(paid, traded),
        "began_minutes_ago": exchange::now().saturating_sub(view.created) / 60,
        "finished": view.finished,
    }))
}

// ---- Trading ----------------------------------------------------------------------------------------------

/// Checks a change and gets it ready. Changes nothing.
pub(crate) fn prepare(call: &Call, tool: &str, args: &Value) -> std::result::Result<Plan, Refused> {
    let ctx = looker(call)?;
    if !ctx.market.signed_in() {
        return Err("signed-out".into());
    }
    if tool != "cancel_order" {
        tauri::async_runtime::block_on(newest_wallet(&call.app))?;
    }
    // Trading may not be allowed (that is told after this): then the wallet
    // is only looked at, as far as that goes without its password.
    let trader = Trader { ctx, owner: &call.owner, password: call.password().unwrap_or_default(), going: call };
    match tool {
        "place_order" => prepare_place(&trader, args),
        "trade_now" => prepare_now(&trader, args),
        "reprice_order" => prepare_reprice(&trader, args),
        _ => prepare_cancel(&trader, args),
    }
}

/// Refuses a price far from recent trades, and has the log say so.
fn check_price(market: &dyn Board, price: u64, selling: bool, act: &Act) -> std::result::Result<(), Refused> {
    let known = trades_at(market)?;
    near(price, selling, known).map_err(|say| Refused { say, log: Some((act.clone(), FAR.into())) })
}

fn check_size(selling: bool, lamports: u64) -> Result<()> {
    if lamports < MIN_LAMPORTS {
        return Err(format!("That order is worth {} SOL. The smallest is {} SOL.", exchange::show_sol(lamports), exchange::show_sol(MIN_LAMPORTS)));
    }
    if !selling && lamports > exchange::MAX_ORDER_LAMPORTS {
        return Err(format!("Buy orders are limited to {} SOL per order for now.", exchange::show_sol(exchange::MAX_ORDER_LAMPORTS)));
    }
    Ok(())
}

fn id_of(args: &Value) -> Result<String> {
    text_of(args, "id").ok_or_else(|| "Give the order's id, from my_orders.".into())
}

fn placed(id: &str, side: &str, orn: u64, lamports: u64) -> Value {
    json!({
        "id": id,
        "side": side,
        "orn": show_orn(orn),
        "price": per_orn(lamports, orn),
        "sol": exchange::show_sol(lamports),
        "note": if side == "buy" { "Placed. Its SOL is on its way into the order, and it is on the Exchange within a minute or two." } else { "Placed. It can be taken while Orien Wallet is open." },
    })
}

pub(super) fn prepare_place(trader: &Trader, args: &Value) -> std::result::Result<Plan, Refused> {
    let (selling, orn, price) = (sells(args)?, orn_of(args, "orn")?, price_of(args, "price")?);
    let lamports = worth(orn, price, selling)?;
    check_size(selling, lamports)?;
    let kind = if selling { "sell_order" } else { "buy_order" };
    let act = Act { side: None, price: Some(exchange::show_sol(price)), ..Open { selling, orn, lamports }.act(kind) };
    let market = &*trader.ctx.market;
    check_price(market, price, selling, &act)?;
    worse_than_taking(price, selling, best(market, trader.owner, selling)?)?;
    if selling { trader.can_sell(orn, 0)? } else { trader.can_buy(lamports, 0)? }
    Ok(Plan {
        act,
        spends: if selling { Spend { lamports: 0, orn } } else { Spend { lamports, orn: 0 } },
        replaces: None,
        run: Box::new(move |call, _| {
            let id = self::trader(call)?.place(selling, orn, lamports)?;
            Ok(placed(&id, if selling { "sell" } else { "buy" }, orn, lamports))
        }),
    })
}

pub(super) fn prepare_reprice(trader: &Trader, args: &Value) -> std::result::Result<Plan, Refused> {
    let (id, price) = (id_of(args)?, price_of(args, "price")?);
    let open = trader.open_order(&id)?;
    let lamports = worth(open.orn, price, open.selling)?;
    let was = per_orn(open.lamports, open.orn);
    if was == exchange::show_sol(price) {
        return Err("The order is already at that price.".into());
    }
    let act = Act { price: Some(exchange::show_sol(price)), was: Some(was), ..Open { lamports, ..open }.act("reprice") };
    check_size(open.selling, lamports)?;
    let market = &*trader.ctx.market;
    check_price(market, price, open.selling, &act)?;
    worse_than_taking(price, open.selling, best(market, trader.owner, open.selling)?)?;
    let (spends, left) = if open.selling {
        trader.can_sell(open.orn, open.orn)?;
        (Spend { lamports: 0, orn: open.orn }, Spend { lamports: 0, orn: open.orn })
    } else {
        trader.can_buy(lamports, open.lamports)?;
        (Spend { lamports, orn: 0 }, Spend { lamports: open.lamports, orn: 0 })
    };
    Ok(Plan {
        act,
        spends,
        replaces: Some((id.clone(), left)),
        run: Box::new(move |call, act| {
            let (new, orn, lamports) = self::trader(call)?.reprice(&id, price)?;
            act.orn = Some(show_orn(orn));
            act.sol = Some(exchange::show_sol(lamports));
            let mut told = placed(&new, if open.selling { "sell" } else { "buy" }, orn, lamports);
            told["old_id"] = id.into();
            Ok(told)
        }),
    })
}

pub(super) fn prepare_cancel(trader: &Trader, args: &Value) -> std::result::Result<Plan, Refused> {
    let id = id_of(args)?;
    let open = trader.open_order(&id)?;
    Ok(Plan {
        act: open.act("cancel"),
        spends: Spend::default(),
        replaces: None,
        run: Box::new(move |call, act| {
            let open = self::trader(call)?.cancel(&id)?;
            *act = open.act("cancel");
            Ok(json!({
                "id": id,
                "orn_left": show_orn(open.orn),
                "note": if open.selling { "Cancelled. It is off the Exchange." } else { "Cancelled. Its SOL comes back to the wallet by itself, usually within a minute or two." },
            }))
        }),
    })
}

pub(super) fn prepare_now(trader: &Trader, args: &Value) -> std::result::Result<Plan, Refused> {
    let (selling, worst) = (sells(args)?, price_of(args, "worst_price")?);
    let (orn, sol) = (text_of(args, "orn"), text_of(args, "sol"));
    let (by, amount) = match (orn, sol) {
        (Some(orn), None) => ("orn", orn),
        (None, Some(sol)) if !selling => ("sol", sol),
        (None, Some(_)) => return Err("Selling goes by ORN: give orn, not sol.".into()),
        _ => return Err("Give orn, or sol to buy for that much. Not both.".into()),
    };
    let market = &*trader.ctx.market;
    let nothing = |best: Option<u64>| -> Refused {
        match best {
            Some(best) => format!("Nothing can be traded at {} SOL for one ORN. The best price now is {} SOL. The smallest trade is {} SOL.", exchange::show_sol(worst), exchange::show_sol(best), exchange::show_sol(MIN_PART)),
            None => format!("There are no {} orders on the Exchange now.", if selling { "buy" } else { "sell" }),
        }
        .into()
    };
    let (orn, lamports) = if selling {
        let wanted = money::read(&amount)?;
        let parts = plan_sale(&bids(market, trader.owner)?, wanted, worst);
        if parts.is_empty() {
            return Err(nothing(best(market, trader.owner, true)?));
        }
        parts.iter().fold((0u64, 0u64), |(orn, sol), part| (orn + part.1, sol + part.2))
    } else {
        let planned = plan_buy_with(&trader.ctx, trader.owner, by, &amount, Some(exchange::show_sol(worst)), None, offers::take_extras(&trader.ctx.sol).ok())?;
        if planned.parts.is_empty() {
            return Err(nothing(best(market, trader.owner, false)?));
        }
        (money::read(&planned.orn)?, exchange::read_sol(&planned.sol)?)
    };
    let kind = if selling { "sell_now" } else { "buy_now" };
    let act = Act { side: None, price: Some(exchange::show_sol(worst)), ..Open { selling, orn, lamports }.act(kind) };
    check_price(market, worst, selling, &act)?;
    if selling {
        trader.can_sell(orn, 0)?;
    }
    Ok(Plan {
        act,
        spends: if selling { Spend { lamports: 0, orn } } else { Spend { lamports, orn: 0 } },
        replaces: None,
        run: Box::new(move |call, act| {
            let trader = self::trader(call)?;
            let (done, paid, stopped) = if selling { trader.sell_now(orn, worst)? } else { trader.buy_now(by, &amount, worst, lamports)? };
            act.orn = Some(show_orn(done));
            act.sol = Some(exchange::show_sol(paid));
            let mut told = json!({
                "side": if selling { "sell" } else { "buy" },
                "orn": show_orn(done),
                "sol": exchange::show_sol(paid),
                "price": per_orn(paid, done),
                "note": "Agreed. The coins change hands by themselves over the next minutes while Orien Wallet stays open; my_orders shows how far it is.",
            });
            if let Some(why) = stopped {
                told["stopped_early"] = why.into();
            }
            Ok(told)
        }),
    })
}

// ---- For the core ---------------------------------------------------------------------------------------------

/// Opens the wallet as a payment does (Touch ID or its password), to trade
/// on its own from then on: its password, if it has one.
pub(crate) fn approve(app: &AppHandle, generation: u64, owner: &str, prompt: &str) -> Result<Option<Zeroizing<String>>> {
    let profile = payments::current(app, generation, owner)?;
    let (_, password) = unlocked(app, generation, &profile, prompt, None)?;
    Ok(password)
}

/// One of the engine's sentences in the person's language.
pub(crate) fn in_language(text: &str) -> String {
    alert_text(text)
}

/// What this wallet's files, and its last look at the board, say of orders
/// an AI placed.
pub(crate) struct Ledgers {
    orders: Vec<KeptOrder>,
    swaps: Vec<offers::Kept>,
    /// Offers taken that came to nothing before a swap was made.
    lapsed: Vec<i64>,
    /// Sell orders seen open just now; None before the board was read.
    open: Option<Vec<i64>>,
}

impl Ledgers {
    pub fn read(root: &Path, owner: &str) -> Ledgers {
        let root: PathBuf = root.into();
        Ledgers {
            orders: exchange::load(&root),
            swaps: offers::load_kept(&root),
            lapsed: offers::lapsed_takes(&root, owner),
            open: latest(owner).filter(|mine| mine.signed_in).map(|mine| mine.orders.iter().filter(|view| view.role == "sell" && view.stage == "open").filter_map(|view| view.offer).collect()),
        }
    }

    pub fn became(&self, one: &Counted) -> Became {
        let nothing = Became::Ended(Spend::default());
        let Some(offer) = offers::offer_of(&one.order) else {
            let Some(order) = self.orders.iter().find(|order| order.id == one.order) else { return Became::Unknown };
            return match (&order.stage, order.role == OrderRole::Buyer) {
                (OrderStage::Done, _) => Became::Ended(one.spend),
                (OrderStage::Cancelled { .. }, true) => {
                    let bought = order.orn.saturating_sub(order.orn_left.unwrap_or(order.orn));
                    Became::Ended(Spend { lamports: part(order.lamports, bought, order.orn), orn: 0 })
                }
                // A sale that ended without going through: the ORN come back.
                (OrderStage::Cancelled { .. }, false) => nothing,
                _ => Became::Open,
            };
        };
        if one.spend.orn > 0 {
            // A sell order counts whole until it is cancelled or gone a day.
            return if self.open.as_ref().is_none_or(|open| open.contains(&offer)) { Became::Open } else { Became::Unknown };
        }
        // Sell orders taken: paid, or the SOL came back.
        if let Some(swap) = self.swaps.iter().find(|swap| swap.board == Some(offer)) {
            return match swap.ended() {
                Some(true) => Became::Ended(one.spend),
                Some(false) => nothing,
                None => Became::Open,
            };
        }
        if self.lapsed.contains(&offer) { nothing } else { Became::Unknown }
    }
}

#[cfg(test)]
mod tests;
