//! What became of Exchange orders: filled, withdrawn, under way and so on,
//! with how much of each really traded. An offer shared in a chat is a card
//! that outlives the offer, and this is how it can say how it ended.
//!
//! Anyone may ask, so an answer is only about the order: like the public
//! history, it names nobody. It has no account, name, wallet or address of
//! either side, nor how many people an order traded with.

use crate::store::{Store, now};
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::HashMap;

/// How many orders one question may be about.
pub const MAX_ORDERS: usize = 40;

/// Sell offers and buy orders are numbered apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderRef {
    /// A SOL sell offer: a row of `swap_offers`.
    Sell(i64),
    /// A buy order that fills in parts: a row of `book_orders`.
    Buy(i64),
}

impl OrderRef {
    /// "sell-216" or "buy-21", as in a shared offer's link.
    fn parse(text: &str) -> Option<OrderRef> {
        let (side, id) = text.split_once('-')?;
        if id.is_empty() || id.len() > 12 || id.starts_with('0') || !id.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let id = id.parse().ok()?;
        match side {
            "sell" => Some(OrderRef::Sell(id)),
            "buy" => Some(OrderRef::Buy(id)),
            _ => None,
        }
    }
}

/// The orders a comma-separated list names, each once, up to `MAX_ORDERS`.
/// Anything else in it is passed over.
pub fn order_refs(text: &str) -> Vec<OrderRef> {
    let mut refs = Vec::new();
    for found in text.split(',').filter_map(OrderRef::parse) {
        if refs.len() == MAX_ORDERS {
            break;
        }
        if !refs.contains(&found) {
            refs.push(found);
        }
    }
    refs
}

/// The trades of an order that went through, added up.
#[derive(Default)]
struct Traded {
    orn: u64,
    lamports: u64,
    /// Their dollars, and whether any of them has none kept.
    usd: f64,
    unpriced: bool,
    /// When the last one finished; None while there is none.
    at: Option<u64>,
}

impl Traded {
    fn add(&mut self, orn: u64, lamports: u64, usd: Option<f64>, at: u64) {
        self.orn += orn;
        self.lamports += lamports;
        self.usd += usd.unwrap_or(0.0);
        self.unpriced |= usd.is_none();
        self.at = self.at.max(Some(at));
    }

    /// The answer for one order. `usd` is null with no trade, or with one
    /// whose dollars weren't kept.
    fn outcome(&self, side: &str, id: i64, state: &str, orn: u64, lamports: u64) -> Value {
        json!({
            "side": side,
            "id": id,
            "state": state,
            "orn": orn,
            "lamports": lamports,
            "filled": self.orn,
            "filled_lamports": self.lamports,
            "usd": (self.at.is_some() && !self.unpriced).then_some(self.usd),
            "at": self.at,
        })
    }
}

/// A sell offer's row, or that of a part split from it.
struct Piece {
    id: i64,
    state: String,
    orn: u64,
    lamports: u64,
    usd: Option<f64>,
    at: u64,
    /// Merged into another order.
    joined: bool,
    /// A part whose ORN went back into what it was split from.
    returned: bool,
    /// The number it went on under, when it got a new price: its ORN are
    /// there.
    replaced_by: Option<i64>,
}

impl Store {
    /// What became of each of `refs`, in their order. One there is no such
    /// order for is left out.
    pub fn order_outcomes(&self, refs: &[OrderRef]) -> Result<Vec<Value>> {
        if refs.iter().any(|r| matches!(r, OrderRef::Sell(_))) {
            self.lapse_swaps()?;
        }
        self.order_outcomes_as_is(refs)
    }

    /// `order_outcomes`, only read: whoever asks sees to the takes whose time
    /// ran out.
    pub(crate) fn order_outcomes_as_is(&self, refs: &[OrderRef]) -> Result<Vec<Value>> {
        let mut outcomes = Vec::new();
        for order in refs {
            outcomes.extend(match *order {
                OrderRef::Sell(id) => self.sell_outcome(id)?,
                OrderRef::Buy(id) => self.buy_outcome(id)?,
            });
        }
        Ok(outcomes)
    }

    /// Sell offer `id`: open, trading, filled, refunded (a trade fell
    /// through, and both sides got their coins back), withdrawn, or joined
    /// (merged into another order). A part's own number is no order's.
    ///
    /// A new price gives an offer a new number. What the old one's says is
    /// then of the whole order, with `replaced_by`, the number it has now, so
    /// that a card shared before can go on to it.
    fn sell_outcome(&self, id: i64) -> Result<Option<Value>> {
        // A part taken is a row of its own and the offer's row has the rest.
        // A part whose take ended goes back into an offer still open, and
        // its row closes no later than the offer's last change. Any other
        // closed part never went back: it ended after the offer closed; or
        // it had opened by itself (which clears `taker_address`), the rest
        // being taken by then, and was withdrawn; or its seller was short of
        // ORN (which leaves `due`). One that opened by itself can be split
        // again, so parts have parts.
        let mut query = self.db.prepare_cached(
            "WITH RECURSIVE pieces(id) AS (
                 SELECT id FROM swap_offers WHERE id = ?1 AND side = 'sell' AND coin = 'sol'
                    AND (parent IS NULL OR EXISTS (SELECT 1 FROM swap_offers r WHERE r.replaced_by = ?1))
                 UNION
                 SELECT c.id FROM pieces JOIN swap_offers c ON c.parent = pieces.id
                 UNION
                 SELECT r.replaced_by FROM pieces JOIN swap_offers r ON r.id = pieces.id WHERE r.replaced_by IS NOT NULL
             )
             SELECT o.id, o.replaced_by, o.state, o.orn, o.sats, o.usd, COALESCE(o.finished, o.updated), o.joined IS NOT NULL,
                    CASE WHEN o.sale IS NOT NULL THEN o.returned IS NOT NULL
                         ELSE p.id IS NOT NULL AND o.state = 'closed' AND o.due IS NULL AND o.taker_address IS NOT NULL AND o.updated <= p.updated END
             FROM pieces JOIN swap_offers o ON o.id = pieces.id LEFT JOIN swap_offers p ON p.id = o.parent
             ORDER BY o.id = ?1 DESC",
        )?;
        let pieces: Vec<Piece> = query
            .query_map([id], |r| {
                Ok(Piece {
                    id: r.get(0)?,
                    replaced_by: r.get(1)?,
                    state: r.get(2)?,
                    orn: r.get::<_, i64>(3)? as u64,
                    lamports: r.get::<_, i64>(4)? as u64,
                    usd: r.get(5)?,
                    at: r.get::<_, i64>(6)? as u64,
                    joined: r.get(7)?,
                    returned: r.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let Some(mut offer) = pieces.first() else { return Ok(None) };
        // The order as it stands now, under its last number.
        let by_id: HashMap<i64, &Piece> = pieces.iter().map(|p| (p.id, p)).collect();
        while let Some(next) = offer.replaced_by.and_then(|next| by_id.get(&next)) {
            offer = next;
        }
        let (mut orn, mut lamports, mut traded) = (0, 0, Traded::default());
        for piece in pieces.iter().filter(|p| !p.returned && p.replaced_by.is_none()) {
            orn += piece.orn;
            lamports += piece.lamports;
            if piece.state == "done" {
                traded.add(piece.orn, piece.lamports, piece.usd, piece.at);
            }
        }
        let any = |states: &[&str]| pieces.iter().any(|p| states.contains(&p.state.as_str()));
        let state = if matches!(offer.state.as_str(), "open" | "locking") {
            "open"
        } else if any(&["held", "swapping"]) {
            "trading"
        } else if any(&["open"]) {
            // A part of it is for sale by itself.
            "open"
        } else if matches!(offer.state.as_str(), "closed" | "returning") {
            if offer.joined { "joined" } else { "withdrawn" }
        } else if traded.orn == orn {
            "filled"
        } else if any(&["cancelled"]) {
            "refunded"
        } else {
            // The rest sold, but a part was withdrawn.
            "withdrawn"
        };
        let mut outcome = traded.outcome("sell", id, state, orn, lamports);
        if offer.id != id {
            outcome["replaced_by"] = json!(offer.id);
        }
        Ok(Some(outcome))
    }

    /// Buy order `id`: open, trading, filled, withdrawn or expired.
    fn buy_outcome(&self, id: i64) -> Result<Option<Value>> {
        let order: Option<(i64, i64, i64, i64, String)> = self
            .db
            .query_row("SELECT orn_total, lamports_total, orn_left, expiry, state FROM book_orders WHERE id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .optional()?;
        let Some((orn, lamports, left, expiry, stored)) = order else { return Ok(None) };
        let (orn, lamports) = (orn as u64, lamports as u64);
        let mut query = self.db.prepare_cached(
            "SELECT state = 'done', orn, lamports, usd, COALESCE(finished, updated) FROM book_parts
             WHERE order_id = ?1 AND state IN ('reserved', 'filled', 'orn_claimed', 'done')",
        )?;
        let mut rows = query.query(params![id])?;
        let (mut pending, mut traded) = (false, Traded::default());
        while let Some(r) = rows.next()? {
            if r.get(0)? {
                traded.add(r.get::<_, i64>(1)? as u64, r.get::<_, i64>(2)? as u64, r.get(3)?, r.get::<_, i64>(4)? as u64);
            } else {
                pending = true;
            }
        }
        if stored == "done" && traded.orn < orn {
            // All of it was bought, but a part goes with its seller's
            // account when that is deleted, and its dollars with it.
            traded.unpriced = true;
            (traded.orn, traded.lamports) = (orn, lamports);
        }
        traded.orn = traded.orn.min(orn);
        traded.lamports = traded.lamports.min(lamports);
        let over = now() as i64 >= expiry;
        let state = if traded.orn >= orn {
            // Even before Solana says the order is gone.
            "filled"
        } else if stored == "closing" || (pending && (stored != "open" || left == 0 || over)) {
            // Nobody can sell into it any more, but a part is undecided.
            "trading"
        } else {
            match stored.as_str() {
                "cancelled" => "withdrawn",
                "open" if !over => "open",
                _ => "expired",
            }
        };
        Ok(Some(traded.outcome("buy", id, state, orn, lamports)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORN: u64 = 1_000_000_000;
    const SOL: u64 = 1_000_000_000;

    /// Maya, who posts; Sam, who takes; and Sam's wallet.
    fn board() -> (Store, i64, i64, String) {
        let store = Store::in_memory().unwrap();
        let mut ids = Vec::new();
        for (i, name) in ["Maya", "Sam"].iter().enumerate() {
            let id = store.create_account_with_email(name, &format!("{name}@example.com")).unwrap().id;
            store.verified_wallet_for_tests(id, &format!("{i}").repeat(64)).unwrap();
            ids.push(id);
        }
        (store, ids[0], ids[1], "1".repeat(64))
    }

    /// An open offer of Maya's: 1,000 ORN for 0.5 SOL.
    fn offer(store: &Store, seller: i64) -> i64 {
        store
            .db
            .execute(
                "INSERT INTO swap_offers (seller, orn, sats, state, created, updated, coin, side) VALUES (?1, ?2, ?3, 'open', ?4, ?4, 'sol', 'sell')",
                params![seller, (1000 * ORN) as i64, (SOL / 2) as i64, now()],
            )
            .unwrap();
        store.db.last_insert_rowid()
    }

    /// Sam takes `orn` of offer `id`: the swap's own number.
    fn take(store: &Store, sam: i64, id: i64, orn: u64) -> i64 {
        store.take_swap_part(sam, id, &"1".repeat(64), Some(orn * ORN)).unwrap().offer.id
    }

    /// Swap `id` ends, both sides saying how.
    fn finish(store: &Store, id: i64, done: bool) {
        store.db.execute("UPDATE swap_offers SET state = 'swapping' WHERE id = ?1", [id]).unwrap();
        let (seller, taker) = store.db.query_row("SELECT seller, taker FROM swap_offers WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        store.finish_swap(taker, id, done).unwrap();
        store.finish_swap(seller, id, done).unwrap();
    }

    /// Swap `id`'s time is up.
    fn lapse(store: &Store, id: i64) {
        store.db.execute("UPDATE swap_offers SET due = 1 WHERE id = ?1", [id]).unwrap();
        store.lapse_swaps().unwrap();
    }

    /// A minute passes.
    fn wait(store: &Store) {
        store.db.execute("UPDATE swap_offers SET updated = updated - 60", []).unwrap();
    }

    fn sell(store: &Store, id: i64) -> Value {
        store.order_outcomes(&[OrderRef::Sell(id)]).unwrap().pop().expect("a known order")
    }

    /// Its state, with the ORN of it that traded and that it was for.
    fn said(outcome: &Value) -> (&str, u64, u64) {
        (outcome["state"].as_str().unwrap(), outcome["filled"].as_u64().unwrap() / ORN, outcome["orn"].as_u64().unwrap() / ORN)
    }

    #[test]
    fn only_order_numbers_are_read_each_once_and_forty_at_most() {
        use OrderRef::{Buy, Sell};
        assert_eq!(order_refs("sell-216,buy-21,sell-216,sell-21"), [Sell(216), Buy(21), Sell(21)]);
        assert!(order_refs("").is_empty());
        assert!(order_refs("sell,sell-,sell-0,sell-07,sell--1,sell-+1,sell-1x,sell- 1,SELL-1,swap-1,-1,sell-1234567890123,buy-1;drop").is_empty());
        assert_eq!(order_refs("nonsense,,buy-999999999999"), [Buy(999_999_999_999)]);
        let many = (1..100).map(|i| format!("x,sell-{i},sell-{i}")).collect::<Vec<_>>().join(",");
        assert_eq!(order_refs(&many), (1..=40).map(Sell).collect::<Vec<_>>());
    }

    #[test]
    fn a_whole_offer_goes_from_open_to_filled_and_says_nothing_of_who_traded() {
        let (store, maya, sam, wallet) = board();
        let id = offer(&store, maya);
        let open = sell(&store, id);
        assert_eq!(
            open,
            json!({ "side": "sell", "id": id, "state": "open", "orn": 1000 * ORN, "lamports": SOL / 2, "filled": 0, "filled_lamports": 0, "usd": null, "at": null })
        );
        store.take_swap(sam, id, &wallet).unwrap();
        assert_eq!(said(&sell(&store, id)), ("trading", 0, 1000));
        finish(&store, id, true);
        let filled = sell(&store, id);
        assert_eq!((said(&filled), filled["usd"].as_f64()), (("filled", 1000, 1000), None), "not priced yet");
        store.price_swap(id, 40.0).unwrap();
        let filled = sell(&store, id);
        assert_eq!((filled["filled_lamports"].as_u64(), filled["usd"].as_f64()), (Some(SOL / 2), Some(40.0)));
        assert!(filled["at"].as_u64().unwrap() + 60 > now());
        // Exactly these, none of them about either side.
        let mut keys: Vec<_> = filled.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, ["at", "filled", "filled_lamports", "id", "lamports", "orn", "side", "state", "usd"]);
        let text = filled.to_string();
        assert!(!text.contains("Maya") && !text.contains("Sam") && !text.contains(&wallet));
    }

    #[test]
    fn an_offer_bought_in_parts_is_filled_once_all_of_it_is() {
        let (store, maya, sam, _) = board();
        let id = offer(&store, maya);
        let first = take(&store, sam, id, 400);
        assert_eq!(said(&sell(&store, id)), ("open", 0, 1000), "the rest is for sale");
        finish(&store, first, true);
        store.price_swap(first, 16.0).unwrap();
        assert_eq!(said(&sell(&store, id)), ("open", 400, 1000));
        let second = take(&store, sam, id, 100);
        take(&store, sam, id, 500);
        finish(&store, id, true);
        assert_eq!(said(&sell(&store, id)), ("trading", 900, 1000), "one part is still under way");
        finish(&store, second, true);
        store.price_swap(id, 20.0).unwrap();
        assert_eq!(sell(&store, id)["usd"], Value::Null, "one trade has no dollars kept");
        store.price_swap(second, 4.0).unwrap();
        let filled = sell(&store, id);
        assert_eq!((said(&filled), filled["usd"].as_f64(), filled["filled_lamports"].as_u64()), (("filled", 1000, 1000), Some(40.0), Some(SOL / 2)));
        assert!(store.order_outcomes(&[OrderRef::Sell(first)]).unwrap().is_empty(), "a part is no order of its own");
    }

    #[test]
    fn a_trade_that_fell_through_is_refunded() {
        let (store, maya, sam, _) = board();
        let whole = offer(&store, maya);
        take(&store, sam, whole, 1000);
        finish(&store, whole, false);
        assert_eq!(said(&sell(&store, whole)), ("refunded", 0, 1000));
        let id = offer(&store, maya);
        let part = take(&store, sam, id, 400);
        finish(&store, part, false);
        assert_eq!(said(&sell(&store, id)), ("open", 0, 1000));
        take(&store, sam, id, 600);
        finish(&store, id, true);
        assert_eq!(said(&sell(&store, id)), ("refunded", 600, 1000));
    }

    #[test]
    fn a_withdrawn_offer_says_how_much_of_it_sold_first() {
        let (store, maya, sam, _) = board();
        let id = offer(&store, maya);
        let sold = take(&store, sam, id, 300);
        finish(&store, sold, true);
        let part = take(&store, sam, id, 200);
        store.close_swap(maya, id).unwrap();
        assert_eq!(said(&sell(&store, id)), ("trading", 300, 1000));
        wait(&store);
        lapse(&store, part);
        assert_eq!(said(&sell(&store, id)), ("withdrawn", 300, 1000), "that part had no open offer to go back into");
    }

    #[test]
    fn a_part_that_went_back_into_its_offer_is_counted_once() {
        let (store, maya, sam, _) = board();
        let id = offer(&store, maya);
        let part = take(&store, sam, id, 400);
        lapse(&store, part);
        assert_eq!(said(&sell(&store, id)), ("open", 0, 1000));
        let part = take(&store, sam, id, 300);
        store.release_take(sam, part).unwrap();
        wait(&store);
        take(&store, sam, id, 1000);
        finish(&store, id, true);
        assert_eq!(said(&sell(&store, id)), ("filled", 1000, 1000));
    }

    #[test]
    fn a_part_that_opened_by_itself_still_belongs_to_its_offer() {
        let (store, maya, sam, _) = board();
        let id = offer(&store, maya);
        let part = take(&store, sam, id, 400);
        take(&store, sam, id, 600);
        lapse(&store, part);
        assert_eq!(said(&sell(&store, id)), ("trading", 0, 1000));
        finish(&store, id, true);
        assert_eq!(said(&sell(&store, id)), ("open", 600, 1000), "the part is for sale by itself");
        // It sells in parts too.
        let again = take(&store, sam, part, 100);
        finish(&store, again, true);
        assert_eq!(said(&sell(&store, id)), ("open", 700, 1000));
        store.close_swap(maya, part).unwrap();
        assert_eq!(said(&sell(&store, id)), ("withdrawn", 700, 1000));
    }

    #[test]
    fn a_part_its_seller_was_short_of_never_went_back() {
        let (store, maya, sam, _) = board();
        let id = offer(&store, maya);
        let part = take(&store, sam, id, 400);
        store.close_swap_short(maya, part, true).unwrap();
        wait(&store);
        take(&store, sam, id, 600);
        finish(&store, id, true);
        assert_eq!(said(&sell(&store, id)), ("withdrawn", 600, 1000));
    }

    #[test]
    fn a_merged_offer_says_so() {
        let (store, maya, sam, _) = board();
        let (into, from) = (offer(&store, maya), offer(&store, maya));
        let sold = take(&store, sam, from, 400);
        finish(&store, sold, true);
        store.merge_offers(maya, into, from).unwrap();
        assert_eq!(said(&sell(&store, from)), ("joined", 400, 1000));
        assert_eq!(said(&sell(&store, into)), ("open", 0, 1600));
    }

    #[test]
    fn only_sol_sell_offers_and_known_orders_are_answered_for() {
        let (store, maya, _, _) = board();
        let (bitcoin, buying, known) = (offer(&store, maya), offer(&store, maya), offer(&store, maya));
        store.db.execute("UPDATE swap_offers SET coin = 'btc' WHERE id = ?1", [bitcoin]).unwrap();
        store.db.execute("UPDATE swap_offers SET side = 'buy' WHERE id = ?1", [buying]).unwrap();
        let refs = [OrderRef::Sell(999), OrderRef::Sell(bitcoin), OrderRef::Sell(buying), OrderRef::Buy(known), OrderRef::Sell(known)];
        let outcomes = store.order_outcomes(&refs).unwrap();
        assert_eq!(outcomes.iter().map(|o| o["id"].as_i64().unwrap()).collect::<Vec<_>>(), [known]);
        assert!(store.order_outcomes(&[]).unwrap().is_empty());
    }

    #[test]
    fn parts_are_found_without_reading_every_offer() {
        let (store, ..) = board();
        let plan: String = store.db.query_row("EXPLAIN QUERY PLAN SELECT id FROM swap_offers WHERE parent = 5", [], |r| r.get(3)).unwrap();
        assert!(plan.contains("swap_offers_parent"), "{plan}");
    }

    #[test]
    fn a_buy_order_says_how_much_of_it_was_filled_and_how_it_ended() {
        let (store, maya, sam, _) = board();
        let at = now() as i64;
        // What it says for an order of 1,000 ORN stored like this, with 400
        // ORN parts in these states.
        let buy = |state: &str, left: u64, expiry: i64, parts: &[&str]| {
            store.db.execute("DELETE FROM book_orders", []).unwrap();
            store
                .db
                .execute(
                    "INSERT INTO book_orders (id, buyer, order_pubkey, secrets, buyer_orien, buyer_sol, orn_total, lamports_total, orn_left, lamports_left, expiry, state, created, updated)
                     VALUES (7, ?1, 'pk7', x'5ec2e7', 'maya-orien', 'maya-sol', ?2, ?3, ?4, 0, ?5, ?6, 1, 1)",
                    params![maya, (1000 * ORN) as i64, SOL as i64, (left * ORN) as i64, expiry, state],
                )
                .unwrap();
            for (index, part) in parts.iter().enumerate() {
                store
                    .db
                    .execute(
                        "INSERT INTO book_parts (order_id, idx, hash, seller, seller_sol, orn, lamports, state, created, updated, finished, usd)
                         VALUES (7, ?1, 'hash', ?2, 'sam-sol', ?3, ?4, ?5, 1, 100, ?6, 30.5)",
                        params![index as i64, sam, (400 * ORN) as i64, (SOL * 2 / 5) as i64, part, 100 + index as i64],
                    )
                    .unwrap();
            }
            store.order_outcomes(&[OrderRef::Buy(7)]).unwrap().pop().unwrap()
        };
        let (ahead, past) = (at + 3600, at - 1);
        assert_eq!(said(&buy("open", 1000, ahead, &["released", "failed"])), ("open", 0, 1000));
        assert_eq!(said(&buy("open", 200, ahead, &["done", "reserved"])), ("open", 400, 1000), "some of it is still wanted");
        for part in ["reserved", "filled", "orn_claimed"] {
            assert_eq!(said(&buy("open", 0, ahead, &["done", part])), ("trading", 400, 1000));
            assert_eq!(said(&buy("open", 200, past, &["done", part])), ("trading", 400, 1000), "too late for anyone else");
        }
        assert_eq!(said(&buy("closing", 600, ahead, &["done", "filled"])), ("trading", 400, 1000));
        assert_eq!(said(&buy("expired", 600, past, &["done", "filled"])), ("trading", 400, 1000), "stored before orders waited as closing");
        assert_eq!(said(&buy("open", 600, past, &["done"])), ("expired", 400, 1000), "over before Solana gives it back");
        assert_eq!(said(&buy("expired", 600, past, &["done"])), ("expired", 400, 1000));
        assert_eq!(said(&buy("cancelled", 1000, ahead, &["released"])), ("withdrawn", 0, 1000));
        assert_eq!(said(&buy("open", 0, ahead, &["done", "done", "done"])), ("filled", 1000, 1000), "before the order is known to be gone, and never more than it was for");

        let part = buy("cancelled", 200, ahead, &["done", "done"]);
        assert_eq!(
            part,
            json!({ "side": "buy", "id": 7, "state": "withdrawn", "orn": 1000 * ORN, "lamports": SOL, "filled": 800 * ORN, "filled_lamports": SOL * 4 / 5, "usd": 61.0, "at": 101 }),
            "and nothing of who, where or under which hash"
        );
        // A seller's deleted account takes its parts with it.
        let gone = buy("done", 0, ahead, &["done"]);
        assert_eq!((said(&gone), &gone["usd"]), (("filled", 1000, 1000), &Value::Null));
    }
}
