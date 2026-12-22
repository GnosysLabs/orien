//! The bell's lines about trades: someone took an offer to sell that the
//! person posted, or filled a buy order of theirs. Read from the trades
//! themselves, so a line says "taken" while the swap is under way and "done"
//! once it is, and goes if the offer opens again. Only whoever posted the
//! order hears: the other side was there, taking it.

use crate::store::Store;
use anyhow::Result;
use rusqlite::params;
use serde_json::{Value, json};

impl Store {
    /// One line for each trade on `account`'s own orders since `from`,
    /// newest first. New if it happened, or finished, after `seen_at`.
    pub(crate) fn trade_notices(&self, account: i64, from: u64, seen_at: u64) -> Result<Vec<Value>> {
        // A part taken of an offer is a row of its own (`parent`), with only
        // the part's amounts; what is left stays in the offer's row.
        let mut query = self.db.prepare(
            "SELECT t.side, t.state, t.orn, t.coin, t.amount, t.at, a.name, a.picture FROM (
                 SELECT side, CASE state WHEN 'done' THEN 'done' ELSE 'taken' END AS state, orn, coin, sats AS amount,
                        CASE state WHEN 'done' THEN COALESCE(finished, updated) ELSE updated END AS at, taker AS other
                 FROM swap_offers
                 WHERE seller = ?1
                   AND (state = 'done' OR (side = 'sell' AND state IN ('held', 'swapping') AND taker IS NOT NULL))
                 UNION ALL
                 SELECT 'buy', 'done', p.orn, 'sol', p.lamports, COALESCE(p.finished, p.updated), p.seller
                 FROM book_orders o JOIN book_parts p ON p.order_id = o.id
                 WHERE o.buyer = ?1 AND p.state = 'done'
                 UNION ALL
                 SELECT 'buy', 'done', orn, 'sol', lamports, COALESCE(finished, updated), seller
                 FROM funded_orders WHERE buyer = ?1 AND state = 'done'
             ) t LEFT JOIN accounts a ON a.id = t.other
             WHERE t.at > ?2 ORDER BY t.at DESC",
        )?;
        let lines = query.query_map(params![account, from as i64], |row| {
            let time = row.get::<_, i64>(5)? as u64;
            let name: Option<String> = row.get(6)?;
            let picture: Option<String> = row.get(7)?;
            let people: Vec<Value> = name.map(|name| json!({ "name": name, "picture": picture })).into_iter().collect();
            Ok(json!({
                "kind": "trade",
                "side": row.get::<_, String>(0)?,
                "state": row.get::<_, String>(1)?,
                "orn": row.get::<_, i64>(2)? as u64,
                "coin": row.get::<_, String>(3)?,
                "amount": row.get::<_, i64>(4)? as u64,
                "text": "",
                "time": time,
                "unseen": time > seen_at,
                "people": people,
                "others": 0,
                "emojis": [],
            }))
        })?;
        Ok(lines.collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::now;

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

    #[test]
    fn a_taken_offer_rings_its_sellers_bell_and_is_done_when_the_swap_is() {
        let (store, maya, sam, wallet) = board();
        let id = offer(&store, maya);
        assert!(store.trade_notices(maya, 0, 0).unwrap().is_empty(), "nobody took it yet");
        store.take_swap(sam, id, &wallet).unwrap();
        let lines = store.trade_notices(maya, 0, 0).unwrap();
        assert_eq!(lines.len(), 1);
        let line = &lines[0];
        assert_eq!((line["kind"].as_str(), line["side"].as_str(), line["state"].as_str()), (Some("trade"), Some("sell"), Some("taken")));
        assert_eq!((line["orn"].as_u64(), line["coin"].as_str(), line["amount"].as_u64()), (Some(1000 * ORN), Some("sol"), Some(SOL / 2)));
        assert_eq!(line["people"][0]["name"], "Sam");
        assert_eq!(line["unseen"], true);
        assert!(store.trade_notices(sam, 0, 0).unwrap().is_empty(), "the taker hears nothing");

        store.db.execute("UPDATE swap_offers SET state = 'swapping' WHERE id = ?1", [id]).unwrap();
        assert_eq!(store.trade_notices(maya, 0, 0).unwrap()[0]["state"], "taken");
        store.finish_swap(sam, id, true).unwrap();
        store.finish_swap(maya, id, true).unwrap();
        let lines = store.trade_notices(maya, 0, 0).unwrap();
        assert_eq!((lines.len(), lines[0]["state"].as_str()), (1, Some("done")), "the same line, now done");
        assert!(store.trade_notices(sam, 0, 0).unwrap().is_empty());
        assert!(store.trade_notices(maya, now() + 1, 0).unwrap().is_empty(), "too old");
    }

    #[test]
    fn a_part_taken_of_an_offer_tells_only_that_part() {
        let (store, maya, sam, wallet) = board();
        let id = offer(&store, maya);
        store.take_swap_part(sam, id, &wallet, Some(400 * ORN)).unwrap();
        let lines = store.trade_notices(maya, 0, 0).unwrap();
        assert_eq!(lines.len(), 1, "the rest is still open: {lines:#?}");
        assert_eq!((lines[0]["orn"].as_u64(), lines[0]["amount"].as_u64()), (Some(400 * ORN), Some(SOL / 5)));
    }

    #[test]
    fn a_trade_that_fell_through_leaves_no_line() {
        let (store, maya, sam, wallet) = board();
        let id = offer(&store, maya);
        store.take_swap(sam, id, &wallet).unwrap();
        store.release_take(sam, id).unwrap();
        assert!(store.trade_notices(maya, 0, 0).unwrap().is_empty(), "open again");

        let id = offer(&store, maya);
        store.take_swap(sam, id, &wallet).unwrap();
        store.db.execute("UPDATE swap_offers SET state = 'swapping' WHERE id = ?1", [id]).unwrap();
        store.finish_swap(sam, id, false).unwrap();
        store.finish_swap(maya, id, false).unwrap();
        assert!(store.trade_notices(maya, 0, 0).unwrap().is_empty(), "both got their coins back");
    }

    #[test]
    fn a_buy_order_rings_for_each_part_sold_into_it() {
        let (store, maya, sam, _) = board();
        store
            .db
            .execute(
                "INSERT INTO book_orders (id, buyer, order_pubkey, secrets, buyer_orien, buyer_sol, orn_total, lamports_total, orn_left, lamports_left, expiry, state, created, updated)
                 VALUES (7, ?1, 'pk7', x'00', '', '', 9, 9, 9, 9, 1000, 'open', 1, 1)",
                [maya],
            )
            .unwrap();
        for (index, state) in ["done", "done", "filled", "released"].iter().enumerate() {
            store
                .db
                .execute(
                    "INSERT INTO book_parts (order_id, idx, hash, seller, seller_sol, orn, lamports, state, created, updated, finished)
                     VALUES (7, ?1, '', ?2, '', ?3, 5, ?4, 1, 100, ?5)",
                    params![index as i64, sam, 10 + index as i64, state, 100 + index as i64],
                )
                .unwrap();
        }
        let lines = store.trade_notices(maya, 0, 100).unwrap();
        assert_eq!(lines.iter().map(|l| l["orn"].as_u64().unwrap()).collect::<Vec<_>>(), [11, 10], "newest first, done parts only");
        assert_eq!((lines[0]["side"].as_str(), lines[0]["state"].as_str(), lines[0]["amount"].as_u64()), (Some("buy"), Some("done"), Some(5)));
        assert_eq!(lines[0]["people"][0]["name"], "Sam");
        assert_eq!((lines[0]["unseen"].as_bool(), lines[1]["unseen"].as_bool()), (Some(true), Some(false)));
        assert!(store.trade_notices(sam, 0, 0).unwrap().is_empty(), "who sold into it hears nothing");
    }

    #[test]
    fn the_bell_has_trades_only_for_apps_that_ask_until_seen() {
        let (store, maya, sam, wallet) = board();
        let id = offer(&store, maya);
        store.take_swap(sam, id, &wallet).unwrap();
        let bell = |trades| store.notices_trading(maya, true, true, true, true, None, trades).unwrap();
        assert!(bell(false).is_empty());
        assert!(store.notices(maya).unwrap().is_empty());
        assert_eq!(store.unseen_notices(maya).unwrap(), 0, "the count older apps read is left alone");
        assert_eq!((bell(true)[0]["kind"].as_str(), bell(true)[0]["unseen"].as_bool()), (Some("trade"), Some(true)));
        store.see_notices(maya).unwrap();
        assert_eq!((bell(true).len(), bell(true)[0]["unseen"].as_bool()), (1, Some(false)));
    }
}
