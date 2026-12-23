//! The Exchange, for an AI: reading the market and this wallet's orders,
//! and placing, repricing and cancelling them (`crate::ai`).
//!
//! Orders are made by the same code as the Exchange page's (`buy_with`,
//! `sell_with`, `post_offer_with`, `take_offer_with`, `cancel_with`). What
//! is different is that the person says yes to each in the wallet's window,
//! warned when a price is far from what ORN trades at, and that an AI is
//! refused an order that would cost more than taking the one already there.
//!
//! No name or word of another person is ever in an answer: only numbers,
//! and the wallet's own sentences.
use super::*;
use crate::ai::{Act, Call, Coins, Need, Plan, Refused, Tool};
use orien_swap::{book::MIN_PART, sol::MIN_LAMPORTS};

/// ORN units, and lamports, in a whole coin.
const COIN: u128 = 1_000_000_000;
/// Orders one `trade_now` may take, as the Exchange page's own.
const PARTS: usize = 5;
/// Lines of each side of the market, and trades, in one answer.
const LINES: usize = 15;
/// How long a cancelled buy order's SOL is waited for, to place the new one.
/// The same for ORN of a cancelled sell order.
const CLOSING: Duration = Duration::from_secs(5 * 60);
/// From where a price is far from recent trades: half as much again to buy,
/// half to sell. The person is warned then.
const TOO_HIGH: (u64, u64) = (3, 2);
const TOO_LOW: (u64, u64) = (1, 2);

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
            "Reads the open wallet: its name, the ORN free to use, the ORN locked in its sell orders (not part of the free ones), its SOL, what a SOL is worth in dollars, and whether trading and Community are on for you.",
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
            "Puts a buy or sell order on the Exchange at a price, to wait there until someone takes it or part of it. A buy order locks its SOL (plus a deposit and fees, most of which come back) until it is filled or cancelled. SOL still on its way back from an order just cancelled counts, and the wallet waits for it. A sell order locks its ORN until they sell or it is cancelled, and it sells with Orien Wallet closed too. The smallest order is 0.01 SOL. To trade at once with the orders already there, use trade_now.",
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
            "Moves what is left of an open order to a new price. The order gets a new id with it, which is in the answer: use that one from then on. A sell order's ORN stay locked all along. A buy order is cancelled and placed again: its SOL has to come back first, which the wallet waits for (a minute or two). If the new order can't be placed, the old one stays cancelled and the answer says so.",
            object(json!({
                "id": id(),
                "price": text("The new price: SOL for one ORN."),
            }), &["id", "price"])),
        trade("cancel_order", "Cancel an order",
            "Takes an open order off the Exchange. A buy order's SOL comes back to the wallet by itself, usually within a minute or two. A sell order's ORN come back by themselves too, usually within a minute, and within the hour at the latest.",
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
    /// A name for this change that no other has.
    fn request(&self) -> String;
}

impl Going for Call {
    fn still(&self) -> Result<u64> {
        Call::still(self)
    }
    fn request(&self) -> String {
        Call::request(self)
    }
}

/// What the changes before this one in a list will have done to the wallet's
/// balances once they are made.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Ahead {
    lamports: i128,
    orn: i128,
    /// ORN no order offers any more that never left the balance: of sell
    /// orders from before they were locked.
    unoffered: i128,
    /// New buy orders, each with its own deposit and fees.
    buys: u64,
}

impl Ahead {
    pub(crate) fn after(&mut self, plan: &Plan) {
        self.lamports += plan.frees.lamports as i128 - plan.takes.lamports as i128;
        self.orn -= plan.takes.orn as i128;
        *if plan.act.locked { &mut self.orn } else { &mut self.unoffered } += plan.frees.orn as i128;
        self.buys += u64::from(plan.takes.lamports > 0 && plan.frees.lamports == 0);
    }
}

/// `units` with what is ahead, never below nothing.
fn with(units: u64, ahead: i128) -> u64 {
    (units as i128 + ahead).clamp(0, u64::MAX as i128) as u64
}

/// The wallet a call trades with.
pub(super) struct Trader<'a> {
    pub(super) ctx: Context,
    pub(super) owner: &'a str,
    pub(super) password: Option<Zeroizing<String>>,
    pub(super) going: &'a dyn Going,
    pub(super) ahead: Ahead,
}

fn looker(call: &Call) -> Result<Context> {
    context(&call.app, call.still()?, &call.owner)
}

fn trader(call: &Call) -> Result<Trader<'_>> {
    Ok(Trader { ctx: looker(call)?, owner: &call.owner, password: call.password()?, going: call, ahead: Ahead::default() })
}

/// The wallet a call takes orders down with, which needs none of its keys.
fn canceller(call: &Call) -> Result<Trader<'_>> {
    Ok(Trader { ctx: looker(call)?, owner: &call.owner, password: None, going: call, ahead: Ahead::default() })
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
        Ok(placed["id"].as_str().unwrap_or_default().to_string())
    }

    fn place_sell(&self, orn: u64, lamports: u64) -> Result<String> {
        let ctx = &self.ctx;
        let _writer = self.writer()?;
        let wallet = self.wallet()?;
        let generation = self.going.still()?;
        Ok(offers::offer_id(post_offer_with(ctx, self.owner, generation, wallet, self.used(), orn, lamports)?))
    }

    /// The order `id`, if it is open and can be changed.
    pub(super) fn open_order(&self, id: &str) -> Result<Open> {
        if let Some(offer) = offers::offer_of(id) {
            let own = own_offers(&*self.ctx.market, self.owner)?;
            if let Some(own) = own.iter().find(|own| own.id == offer) {
                return Ok(Open { selling: true, orn: own.orn, lamports: own.lamports, locked: own.locked });
            }
            // It got a new price since, and a new number with it.
            let now = self.number_now(offer);
            return Err(if now != offer && own.iter().any(|own| own.id == now) { format!("That order's price was changed. Its id is now {}.", offers::offer_id(now)) } else { NO_ORDER.into() });
        }
        let order = exchange::load(&self.ctx.profile.root)
            .into_iter()
            .find(|order| order.id == id && order.book && order.role == OrderRole::Buyer && order.belongs_to(self.owner, &self.ctx.profile.file))
            .ok_or(NO_ORDER)?;
        if !exchange::view(&order).can_cancel {
            return Err(NOT_NOW.into());
        }
        let left = order.orn_left.unwrap_or(order.orn);
        Ok(Open { selling: false, orn: left, lamports: part(order.lamports, left, order.orn), locked: false })
    }

    /// The number that sell order `offer` has now: as this wallet followed
    /// it, or as the Market says for one repriced on another computer.
    fn number_now(&self, offer: i64) -> i64 {
        let now = offers::now_of(&self.ctx.profile.root, self.owner, offer);
        if now != offer {
            return now;
        }
        let mine = self.ctx.market.board_get("swaps/mine").unwrap_or_default();
        let items = mine["swaps"].as_array().into_iter().flatten();
        items.map(|item| &item["offer"]).find(|item| item["id"].as_i64() == Some(offer)).and_then(|item| item["replaced_by"].as_i64()).unwrap_or(offer)
    }

    /// Takes an open order off the Exchange: what was left of it. A buy
    /// order's SOL is then on its way back (`coming`).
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

    /// Gives a sell order whose ORN are locked a new price, as it stands: its
    /// new id, and what it is for.
    fn reprice_locked(&self, id: &str, price: u64) -> Result<(String, u64, u64)> {
        let offer = offers::offer_of(id).ok_or(NO_ORDER)?;
        let look = || self.open_order(id).map_err(|why| if why == NO_ORDER { GONE.into() } else { why });
        let mut open = look()?;
        loop {
            self.going.still()?;
            let lamports = worth(open.orn, price, true)?;
            let why = match reprice_with(&self.ctx, self.owner, offer, lamports, open.orn) {
                Ok(now) => return Ok((offers::offer_id(now), open.orn, lamports)),
                Err(why) => why,
            };
            // Part of it was bought meanwhile: the same price for the rest.
            let now = look()?;
            if now.orn == open.orn {
                return Err(why);
            }
            open = now;
        }
    }

    /// Moves what is left of an order to `price`. Returns the order's id, a
    /// new one, and what it is for.
    pub(super) fn reprice(&self, id: &str, price: u64) -> Result<(String, u64, u64)> {
        // Only an order read as one whose ORN aren't locked is ever cancelled
        // for it. When the Market can't be read, nothing is changed.
        if offers::offer_of(id).is_some() && self.open_order(id).map_err(|why| if why == NO_ORDER { GONE.into() } else { why })?.locked {
            return self.reprice_locked(id, price);
        }
        let open = self.cancel(id)?;
        let again = || -> Result<(String, u64, u64)> {
            let orn = if open.selling { open.orn } else { self.closed(id)? };
            let lamports = worth(orn, price, open.selling)?;
            self.wait_for(open.selling, orn, lamports)?;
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

    /// SOL on its way back from buy orders that were cancelled.
    pub(super) fn coming(&self) -> u64 {
        exchange::load(&self.ctx.profile.root)
            .into_iter()
            .filter(|order| order.role == OrderRole::Buyer && order.stage == OrderStage::Cancelling && order.belongs_to(self.owner, &self.ctx.profile.file))
            .map(|order| part(order.lamports, order.orn_left.unwrap_or(order.orn), order.orn))
            .fold(0, u64::saturating_add)
    }

    /// ORN on their way back from sell orders that were cancelled.
    pub(super) fn orn_coming(&self) -> u64 {
        let client = self.ctx.profile.client();
        client.follow();
        client.sales(&self.ctx.profile.address).map_or(0, |network| offers::orn_coming(&self.ctx.profile.root, self.owner, &network, &self.ctx.profile.genesis.fee))
    }

    pub(super) fn wait_for_sol(&self, lamports: u64) -> Result<()> {
        self.wait_for(false, 0, lamports)
    }

    /// Waits for coins that are on their way back, SOL for a buy order or ORN
    /// for a sell order: as long as an order takes to close, and then a little
    /// for them to show in the balance.
    pub(super) fn wait_for(&self, selling: bool, orn: u64, lamports: u64) -> Result<()> {
        let started = std::time::Instant::now();
        let mut closed = started;
        while let Err(why) = if selling { self.can_list(orn, 0) } else { self.can_buy(lamports, 0) } {
            let coming = if selling { self.orn_coming() } else { self.coming() };
            if coming > 0 && selling && started.elapsed() >= CLOSING {
                return Err(format!("{} ORN are still on their way back. Place the order again once they are here.", show_orn(coming)));
            }
            if coming > 0 && started.elapsed() < CLOSING {
                closed = std::time::Instant::now();
            }
            if closed.elapsed() > Duration::from_secs(60) {
                return Err(why);
            }
            std::thread::sleep(Duration::from_secs(3));
            self.going.still()?;
        }
        Ok(())
    }

    /// Whether the wallet's SOL covers a buy order of `lamports`, once
    /// `back` has come back from the order it replaces.
    pub(super) fn can_buy(&self, lamports: u64, back: u64) -> Result<()> {
        let sol = &self.ctx.sol;
        let own = match self.ctx.profile.solana_address() {
            Some(address) => address,
            None => match self.wallet() {
                Ok(wallet) => own_sol(&self.ctx.profile, &wallet).0,
                // Not known before the wallet is opened, which is once the
                // person said yes: looked at again then.
                Err(_) if self.password.is_none() => return Ok(()),
                Err(why) => return Err(why),
            },
        };
        let key = solana::address(&own).map_err(|_| BALANCE.to_string())?;
        let balance = sol.balance(&key).map_err(|e| format!("Could not reach Solana: {e}"))?;
        let free = balance.saturating_sub(offers::owed(&self.ctx.profile.root, self.owner, self.ctx.cluster)).saturating_add(back);
        let each = exchange::order_extras(sol)?;
        let (free, extras) = (with(free, self.ahead.lamports), each.saturating_mul(1 + self.ahead.buys));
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

    /// The wallet's ORN, and how much of it no sell order offers. ORN locked
    /// for sale have left the balance: only orders placed before that offer
    /// what is still in it.
    fn unoffered(&self) -> Result<(u64, u64)> {
        let held = spendable(&self.ctx).ok_or(BALANCE)?;
        let offered: u64 = own_offers(&*self.ctx.market, self.owner)?.iter().filter(|offer| !offer.locked).map(|offer| offer.orn).sum();
        Ok((held, held.saturating_sub(offered)))
    }

    /// Whether a sell order of `orn` can lock it, and the network's fees, once
    /// `back` has come back from the orders cancelled before it. As on the
    /// Exchange page, ORN that only an order from before locking offers are
    /// free: the Market takes that one down when they are locked for another.
    pub(super) fn can_list(&self, orn: u64, back: u64) -> Result<()> {
        let client = self.ctx.profile.client();
        client.follow();
        sales::open_now(&Ledger::new(&client, &self.ctx.profile, None))?;
        let held = spendable(&self.ctx).ok_or(BALANCE)?;
        let free = with(held.saturating_add(back), self.ahead.orn);
        sales::too_much(&self.ctx.profile.genesis.fee, free, orn).map_or(Ok(()), Err)
    }

    /// Whether the wallet holds `orn` more than its other sell orders offer.
    pub(super) fn can_sell(&self, orn: u64) -> Result<()> {
        let (held, free) = self.unoffered()?;
        let free = with(free, self.ahead.orn + self.ahead.unoffered);
        if free >= orn {
            return Ok(());
        }
        Err(format!("This wallet has {} ORN, and {} ORN of it is free after its other sell orders.", show_orn(held), show_orn(free)))
    }

    /// Buys at once from the cheapest sell orders.
    pub(super) fn buy_now(&self, by: &str, amount: &str, worst: u64, most: u64) -> Result<Traded> {
        // Planned again: the market may have moved while the person was asked.
        // The deposits are read from the network it trades on.
        let each = offers::take_extras(&self.ctx.sol).ok();
        let planned = plan_buy_with(&self.ctx, self.owner, by, amount, Some(exchange::show_sol(worst)), None, each)?;
        if planned.parts.is_empty() {
            return Err("The sell orders at that price were gone.".into());
        }
        let batch = self.going.request();
        let mut done = Traded::default();
        // Each part's price is rounded to a lamport: by one more, it is still
        // what the person saw.
        let most = most.saturating_add(planned.parts.len() as u64);
        for one in &planned.parts {
            let (orn, sol) = (money::read(&one.orn)?, exchange::read_sol(&one.sol)?);
            if done.sol.saturating_add(sol) > most {
                return done.stopped("The rest costs more than when this was allowed.".into()).map_err(|_| "The price went up before it could be bought.".into());
            }
            let taken = (|| {
                let _writer = self.writer()?;
                let wallet = self.wallet()?;
                let generation = self.going.still()?;
                take_offer_with(&self.ctx, self.owner, generation, &wallet, self.used(), one.offer, offers::Agreed::shown(orn, sol), Some(&batch))
            })();
            match taken {
                Ok(taken) => done.add(taken.id, money::read(&taken.orn)?, exchange::read_sol(&taken.sol)?),
                Err(why) => return done.stopped(why),
            }
        }
        Ok(done)
    }

    /// Sells at once into the highest buy orders, as `buy_now`.
    pub(super) fn sell_now(&self, orn: u64, worst: u64) -> Result<Traded> {
        let parts = plan_sale(&bids(&*self.ctx.market, self.owner)?, orn, worst);
        if parts.is_empty() {
            return Err("The buy orders at that price were gone.".into());
        }
        let batch = self.going.request();
        let mut done = Traded::default();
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
                (Some(sale), _) => done.add(sale.id, units, sale.lamports),
                (None, Ok(_)) => done.add(String::new(), units, lamports),
                (None, Err(why)) => return done.stopped(why),
            }
        }
        Ok(done)
    }
}

/// What trading at once came to.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Traded {
    pub(super) orn: u64,
    pub(super) sol: u64,
    /// The trades under way.
    pub(super) ids: Vec<String>,
    /// Why it ended before all of it was traded.
    pub(super) early: Option<String>,
}

impl Traded {
    fn add(&mut self, id: String, orn: u64, sol: u64) {
        self.orn += orn;
        self.sol += sol;
        self.ids.push(id);
    }

    /// Ended by `why`: an error if nothing was traded before it.
    fn stopped(self, why: String) -> Result<Traded> {
        if self.orn > 0 { Ok(Traded { early: Some(why), ..self }) } else { Err(why) }
    }
}

/// An open order: what is left of it, and its price for that.
#[derive(Clone, Copy, Debug)]
pub(super) struct Open {
    pub(super) selling: bool,
    pub(super) orn: u64,
    pub(super) lamports: u64,
    /// A sell order whose ORN are locked on the network.
    pub(super) locked: bool,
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
            locked: self.locked,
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
    /// Its ORN left the balance when it was listed.
    locked: bool,
}

fn own_offers(market: &dyn Board, owner: &str) -> Result<Vec<Own>> {
    let mine = market.board_get("swaps/mine")?;
    Ok(mine["swaps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["selling"].as_bool() == Some(true) && item["wallet"].as_str() == Some(owner))
        .map(|item| (&item["offer"], sales::is_locked(item)))
        .filter(|(offer, _)| offer["coin"] == "sol" && offer["state"] == "open")
        .filter_map(|(offer, locked)| Some(Own { id: offer["id"].as_i64()?, orn: offer["orn"].as_u64()?, lamports: offer["lamports"].as_u64()?, locked }))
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

/// Whether `price` is far from `known` trades, to the person's cost: on
/// which side of them, and the nearest of them.
fn far(price: u64, selling: bool, known: Option<(u64, u64)>) -> Option<(&'static str, u64)> {
    let (low, high) = known?;
    let times = |of: u64, (up, down): (u64, u64)| (of as u128 * up as u128, price as u128 * down as u128);
    if selling {
        let (least, price) = times(low, TOO_LOW);
        (price < least).then_some(("below", low))
    } else {
        let (most, price) = times(high, TOO_HIGH);
        (price > most).then_some(("above", high))
    }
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
    let client = profile.client();
    client.follow();
    let locked = match client.sales(&profile.address) {
        Ok(network) => Some(network.locked()),
        // The network takes no sales yet, so none can hold any.
        Err(_) => (!client.committee().selling()).then_some(0),
    };
    let usd = ctx.market.board_get("swaps?coins=sol&sides=buy").ok().and_then(|list| list["solana"]["usd"].as_f64());
    Ok(json!({
        "wallet": profile.wallets.iter().find(|wallet| wallet.address == own).map(|wallet| wallet.name.clone()),
        "orn": spendable(ctx).map(show_orn),
        "orn_locked": locked.map(show_orn),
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
        "cancelling" | "returning" => "closing",
        "locking" => "being placed",
        "pay" | "opening" | "registering" if view.kind == "book" => "being placed",
        _ => "trading now",
    };
    // A locked sell order's row keeps its first number, whatever its price: an
    // AI gets the one it has on the Market now.
    let id = view.offer.filter(|_| view.locked).map_or_else(|| view.id.clone(), offers::offer_id);
    let mut told = json!({
        "id": id,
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
pub(crate) fn prepare(call: &Call, tool: &str, args: &Value, ahead: &Ahead) -> std::result::Result<Plan, Refused> {
    let ctx = looker(call)?;
    if !ctx.market.signed_in() {
        return Err("signed-out".into());
    }
    if tool != "cancel_order" {
        tauri::async_runtime::block_on(newest_wallet(&call.app))?;
    }
    // The wallet may not be opened yet, or trading not allowed (that is told
    // after this): it is looked at as far as that goes without its password.
    let trader = Trader { ctx, owner: &call.owner, password: call.password().unwrap_or_default(), going: call, ahead: *ahead };
    match tool {
        "place_order" => prepare_place(&trader, args),
        "trade_now" => prepare_now(&trader, args),
        "reprice_order" => prepare_reprice(&trader, args),
        _ => prepare_cancel(&trader, args),
    }
}

/// Marks a price far from recent trades, for the person to be warned. That
/// it can't be told now keeps no one from trading.
fn warn(market: &dyn Board, price: u64, selling: bool, act: Act) -> Act {
    match far(price, selling, trades_at(market).unwrap_or_default()) {
        Some((side, recent)) => Act { far: Some(side.into()), recent: Some(exchange::show_sol(recent)), ..act },
        None => act,
    }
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
        "note": if side == "buy" { "Placed. Its SOL is on its way into the order, and it is on the Exchange within a minute or two." } else { "Placed. Its ORN are locked until they sell or the order is cancelled. It is on the Exchange within a minute, and sells with Orien Wallet closed too." },
    })
}

/// Whether order `id`, placed for this wallet, isn't on the order book yet.
pub(crate) fn going_up(root: &std::path::Path, owner: &str, id: &str) -> bool {
    match offers::offer_of(id) {
        Some(offer) => offers::going_up(root, owner, offer),
        None => exchange::load(root).iter().any(|order| order.id == id && exchange::being_placed(order)),
    }
}

pub(super) fn prepare_place(trader: &Trader, args: &Value) -> std::result::Result<Plan, Refused> {
    let (selling, orn, price) = (sells(args)?, orn_of(args, "orn")?, price_of(args, "price")?);
    let lamports = worth(orn, price, selling)?;
    check_size(selling, lamports)?;
    let kind = if selling { "sell_order" } else { "buy_order" };
    let act = Act { side: None, price: Some(exchange::show_sol(price)), ..Open { selling, orn, lamports, locked: selling }.act(kind) };
    let market = &*trader.ctx.market;
    let act = warn(market, price, selling, act);
    worse_than_taking(price, selling, best(market, trader.owner, selling)?)?;
    if selling { trader.can_list(orn, trader.orn_coming())? } else { trader.can_buy(lamports, trader.coming())? }
    let fees = trader.ctx.profile.genesis.fee;
    Ok(Plan {
        act,
        takes: if selling { Coins { lamports: 0, orn: orn.saturating_add(fees.reserve(orn)).saturating_add(fees.min) } } else { Coins { lamports, orn: 0 } },
        frees: Coins::default(),
        run: Box::new(move |call, _| {
            let trader = self::trader(call)?;
            trader.wait_for(selling, orn, lamports)?;
            let id = trader.place(selling, orn, lamports)?;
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
    let act = warn(market, price, open.selling, act);
    worse_than_taking(price, open.selling, best(market, trader.owner, open.selling)?)?;
    let (takes, frees) = if open.locked {
        // The same ORN, locked all along.
        (Coins::default(), Coins::default())
    } else if open.selling {
        // Placed before sell orders locked their ORN: the new one does.
        trader.can_list(open.orn, 0)?;
        (Coins { lamports: 0, orn: open.orn }, Coins { lamports: 0, orn: open.orn })
    } else {
        trader.can_buy(lamports, open.lamports)?;
        (Coins { lamports, orn: 0 }, Coins { lamports: open.lamports, orn: 0 })
    };
    Ok(Plan {
        act,
        takes,
        frees,
        run: Box::new(move |call, act| {
            let (new, orn, lamports) = self::trader(call)?.reprice(&id, price)?;
            act.orn = Some(show_orn(orn));
            act.sol = Some(exchange::show_sol(lamports));
            let mut told = placed(&new, if open.selling { "sell" } else { "buy" }, orn, lamports);
            if open.locked {
                told["note"] = "It has the new price, and this id from now on. Its ORN stay locked.".into();
            }
            if new != id {
                told["old_id"] = id.into();
            }
            Ok(told)
        }),
    })
}

pub(super) fn prepare_cancel(trader: &Trader, args: &Value) -> std::result::Result<Plan, Refused> {
    let id = id_of(args)?;
    let open = trader.open_order(&id)?;
    Ok(Plan {
        act: open.act("cancel"),
        takes: Coins::default(),
        frees: if open.selling { Coins { lamports: 0, orn: open.orn } } else { Coins { lamports: open.lamports, orn: 0 } },
        run: Box::new(move |call, act| {
            let open = self::canceller(call)?.cancel(&id)?;
            *act = open.act("cancel");
            Ok(json!({
                "id": id,
                "orn_left": show_orn(open.orn),
                "note": if open.locked { "Cancelled. It is off the Exchange. Its ORN come back to the wallet by themselves, usually within a minute, and within the hour at the latest." } else if open.selling { "Cancelled. It is off the Exchange." } else { "Cancelled. Its SOL comes back to the wallet by itself, usually within a minute or two." },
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
    let act = Act { side: None, price: Some(exchange::show_sol(worst)), ..Open { selling, orn, lamports, locked: false }.act(kind) };
    let act = warn(market, worst, selling, act);
    if selling {
        trader.can_sell(orn)?;
    }
    Ok(Plan {
        act,
        takes: if selling { Coins { lamports: 0, orn } } else { Coins { lamports, orn: 0 } },
        frees: Coins::default(),
        run: Box::new(move |call, act| {
            let trader = self::trader(call)?;
            if !selling && trader.coming() > 0 {
                // Best effort: buying says by itself what it is short of.
                let _ = trader.wait_for_sol(lamports);
            }
            let done = if selling { trader.sell_now(orn, worst)? } else { trader.buy_now(by, &amount, worst, lamports)? };
            act.orn = Some(show_orn(done.orn));
            act.sol = Some(exchange::show_sol(done.sol));
            let mut told = json!({
                "side": if selling { "sell" } else { "buy" },
                "orn": show_orn(done.orn),
                "sol": exchange::show_sol(done.sol),
                "price": per_orn(done.sol, done.orn),
                "note": "Agreed. The coins change hands by themselves over the next minutes while Orien Wallet stays open; my_orders shows how far it is.",
            });
            if let Some(why) = done.early {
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

#[cfg(test)]
mod tests;
