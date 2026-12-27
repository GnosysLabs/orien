//! Shout: for `PRICE` Rays, a group chat message glows and stays pinned on
//! top of the chat for `FOR` seconds, for everyone reading. Only one shout
//! is live at a time across the whole network; the next one can start once
//! it ends. Each shout is used up: shouting again costs again.
//!
//! A shout is either a new message sent as one (`shout: true` on the send)
//! or one of your own messages already in the chat. It takes settled Rays
//! only, like the shop, and the free accounts (shop.rs `FREE`) shout for
//! nothing. Rays are never paid back: a shout cut short (its author or the
//! Founder ended it, the message was deleted, the author was banned or
//! suspended) is simply over.
//!
//! Every look at the chat carries the live shout, so apps learn of it with
//! their usual poll; nothing about it is kept per reader. A reader who
//! blocked the author, or was blocked by them, doesn't see it.

use std::sync::Arc;

use anyhow::{Result, bail, ensure};
use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

use crate::api::{App, Failure, refused};
use crate::rays::RAY;
use crate::store::{Store, now};

/// What a shout costs, in whole Rays.
pub const PRICE: i64 = 50;
/// How long a shout stays on top, in seconds.
pub const FOR: u64 = 5 * 60;

// The Market's words for a shout that can't start. The apps tell them apart
// by these, so keep them as they are.
pub const BUSY: &str = "Someone is shouting right now. Try again when it ends.";
pub const SHORT: &str = "You need more settled Rays to shout.";
pub const NOT_YOURS: &str = "You can only shout your own messages.";
pub const GONE: &str = "That message is gone.";

/// The shout on top of the chat now.
pub struct Live {
    pub id: i64,
    pub message: i64,
    pub author: i64,
    pub started: u64,
    pub ends: u64,
}

/// Why someone can't shout now, if they can't.
pub struct WhyNot {
    /// For the apps: signin, talk, rays, busy or short.
    pub why: &'static str,
    /// In words, in English.
    pub reason: String,
    /// Seconds until the live shout ends (busy).
    pub wait: u64,
    /// Rays still needed (short).
    pub need: i64,
}

impl WhyNot {
    fn new(why: &'static str, reason: impl Into<String>) -> Self {
        WhyNot { why, reason: reason.into(), wait: 0, need: 0 }
    }
}

impl Store {
    pub(crate) fn create_shout_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS room_shouts (
                 id INTEGER PRIMARY KEY,
                 message INTEGER NOT NULL REFERENCES room_messages(id) ON DELETE CASCADE,
                 author INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 -- Whole Rays paid; 0 for the free accounts.
                 rays INTEGER NOT NULL,
                 started INTEGER NOT NULL,
                 ends INTEGER NOT NULL,
                 -- Ended early: when, and by whom (its author or the Founder).
                 ended INTEGER,
                 ended_by INTEGER REFERENCES accounts(id) ON DELETE SET NULL
             );
             CREATE INDEX IF NOT EXISTS room_shouts_by_end ON room_shouts(ends);
             CREATE INDEX IF NOT EXISTS room_shouts_by_author ON room_shouts(author, started);",
        )?;
        Ok(())
    }

    /// The shout on top of the chat at `at`, if one is: not ended early,
    /// its message still there, and its author still allowed to talk.
    pub fn shout_live(&self, at: u64) -> Result<Option<Live>> {
        Ok(self
            .db
            .prepare_cached(
                "SELECT s.id, s.message, s.author, s.started, s.ends FROM room_shouts s
                 JOIN room_messages m ON m.id = s.message
                 WHERE s.ended IS NULL AND s.ends > ?1 AND m.removed = 0
                   AND s.author NOT IN (SELECT account FROM suspended)
                   AND s.author NOT IN (SELECT account FROM room_bans)
                 ORDER BY s.id DESC LIMIT 1",
            )?
            .query_row([at as i64], |r| {
                Ok(Live {
                    id: r.get(0)?,
                    message: r.get(1)?,
                    author: r.get(2)?,
                    started: r.get::<_, i64>(3)? as u64,
                    ends: r.get::<_, i64>(4)? as u64,
                })
            })
            .optional()?)
    }

    /// The live shout as `viewer` sees it, with its whole message as the
    /// chat draws it, or null: none, or its author is hidden from them.
    pub fn shout_view(&self, viewer: Option<i64>, at: u64) -> Result<Value> {
        let Some(live) = self.shout_live(at)? else { return Ok(Value::Null) };
        let moderator = match viewer {
            Some(viewer) => self.room_founder(viewer)?,
            None => false,
        };
        let Some(message) = self.room_rows(viewer, moderator, "m.id = ?1", "ASC", live.message, 1)?.pop() else {
            return Ok(Value::Null);
        };
        Ok(json!({
            "id": live.id,
            "message": message,
            "started": live.started,
            "ends": live.ends,
            // Counted from the server's clock, so a phone set wrong still
            // shows the right time left.
            "left": live.ends.saturating_sub(at),
        }))
    }

    /// Why `account` can't shout at `at`, if it can't.
    pub fn shout_why_not(&self, account: i64, at: u64) -> Result<Option<WhyNot>> {
        if let Err(error) = self.may_talk(account) {
            return Ok(Some(WhyNot::new("talk", error.to_string())));
        }
        let free = self.shop_free(account)?;
        if !free && let Some(reason) = self.rays_why_not(account)? {
            return Ok(Some(WhyNot::new("rays", reason)));
        }
        if let Some(live) = self.shout_live(at)? {
            return Ok(Some(WhyNot { wait: live.ends.saturating_sub(at), ..WhyNot::new("busy", BUSY) }));
        }
        if !free {
            let balance = self.shop_balance(account)?;
            if balance < PRICE * RAY {
                let need = (PRICE * RAY - balance.max(0) + RAY - 1) / RAY;
                return Ok(Some(WhyNot { need, ..WhyNot::new("short", SHORT) }));
            }
        }
        Ok(None)
    }

    /// What the app needs before shouting: the live shout, the price, and
    /// whether `viewer` can shout now (and why not).
    pub fn shout_info(&self, viewer: Option<i64>, at: u64) -> Result<Value> {
        let mut info = json!({
            "shout": self.shout_view(viewer, at)?,
            "price": PRICE,
            "minutes": FOR / 60,
            "free": false,
            "balance": 0.0,
            "can": false,
            "why": Value::Null,
            "reason": Value::Null,
            "wait": 0,
            "need": 0,
        });
        let Some(account) = viewer else {
            info["why"] = json!("signin");
            info["reason"] = json!("Sign in to shout.");
            return Ok(info);
        };
        info["free"] = json!(self.shop_free(account)?);
        info["balance"] = json!(self.shop_balance(account)? as f64 / RAY as f64);
        match self.shout_why_not(account, at)? {
            None => info["can"] = json!(true),
            Some(not) => {
                info["why"] = json!(not.why);
                info["reason"] = json!(not.reason);
                info["wait"] = json!(not.wait);
                info["need"] = json!(not.need);
            }
        }
        Ok(info)
    }

    /// Puts `account`'s message `message` on top of the chat until `at` +
    /// `FOR`, taking `PRICE` settled Rays (none from the free accounts).
    /// Gives the shout's id.
    pub fn shout_start(&self, account: i64, message: i64, at: u64) -> Result<i64> {
        self.room_posting_open(account, at)?;
        let found: Option<(i64, bool)> = self
            .db
            .query_row("SELECT author, removed = 1 FROM room_messages WHERE id = ?1", [message], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let Some((author, removed)) = found else { bail!(GONE) };
        ensure!(!removed, GONE);
        ensure!(author == account, NOT_YOURS);
        // Checked once outside, to say why in full, and again inside, so two
        // people can't start one each at the same moment.
        if let Some(not) = self.shout_why_not(account, at)? {
            bail!(not.reason);
        }
        let price = if self.shop_free(account)? { 0 } else { PRICE };
        self.db.execute("BEGIN IMMEDIATE", [])?;
        let done = (|| -> Result<i64> {
            ensure!(self.shout_live(at)?.is_none(), BUSY);
            if price > 0 {
                ensure!(self.shop_balance(account)? >= price * RAY, SHORT);
                self.db.execute("UPDATE rays_balances SET carry = carry - ?2 WHERE account = ?1", params![account, price * RAY])?;
            }
            self.db.execute(
                "INSERT INTO room_shouts (message, author, rays, started, ends) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![message, account, price, at as i64, (at + FOR) as i64],
            )?;
            Ok(self.db.last_insert_rowid())
        })();
        match done {
            Ok(id) => {
                self.db.execute("COMMIT", [])?;
                // Apps asking what changed redraw the message, glowing.
                self.bump_room_message(message)?;
                Ok(id)
            }
            Err(error) => {
                self.db.execute("ROLLBACK", [])?;
                Err(error)
            }
        }
    }

    /// Whether this message was ever a shout, live or over.
    pub(crate) fn was_shouted(&self, message: i64) -> Result<bool> {
        Ok(self.db.query_row("SELECT EXISTS (SELECT 1 FROM room_shouts WHERE message = ?1)", [message], |row| row.get(0))?)
    }

    /// Ends the live shout early: by its author, or by the Founder (written
    /// in the moderators' log). Gives whether one was ended.
    pub fn shout_end(&self, account: i64, at: u64) -> Result<bool> {
        let Some(live) = self.shout_live(at)? else { return Ok(false) };
        let moderator = self.room_founder(account)?;
        if live.author != account && !moderator {
            return Ok(false);
        }
        let ended = self.db.execute(
            "UPDATE room_shouts SET ended = ?2, ended_by = ?3 WHERE id = ?1 AND ended IS NULL",
            params![live.id, at as i64, account],
        )?;
        if ended == 1 {
            self.bump_room_message(live.message)?;
            if live.author != account {
                self.room_note(Some(account), "end shout", Some(live.author), Some(live.message), "")?;
            }
        }
        Ok(ended == 1)
    }

    /// `account`'s shouts, newest first, for the Rays activity.
    pub(crate) fn shout_activity(&self, account: i64) -> Result<Vec<Value>> {
        let mut query = self.db.prepare_cached(
            "SELECT s.id, s.started, s.rays, s.message, s.ended IS NOT NULL, m.body
             FROM room_shouts s LEFT JOIN room_messages m ON m.id = s.message
             WHERE s.author = ?1 ORDER BY s.id DESC LIMIT 20",
        )?;
        let rows = query.query_map([account], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "at": r.get::<_, i64>(1)?,
                "rays": r.get::<_, i64>(2)?,
                "message": r.get::<_, i64>(3)?,
                // Ended early, by its author or the Founder.
                "ended": r.get::<_, bool>(4)?,
                "body": r.get::<_, Option<String>>(5)?.unwrap_or_default(),
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

/// Whether the signed-in reader can shout now, the price, and the live shout.
pub(crate) async fn info(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let viewer = app.signed_in(&headers).ok();
    let info = app.store().shout_info(viewer, now())?;
    Ok(([(header::CACHE_CONTROL, "private, no-store")], Json(info)).into_response())
}

/// Shouts one of the reader's own messages already in the chat.
pub(crate) async fn shout(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let store = app.store();
    let at = now();
    store.shout_start(account, id, at).map_err(refused)?;
    Ok(Json(json!({ "shout": store.shout_view(Some(account), at)? })).into_response())
}

/// Ends the live shout: its author, or the Founder.
pub(crate) async fn end(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    if !app.store().shout_end(account, now())? {
        return Err(Failure::NotFound);
    }
    Ok(Json(json!({ "ended": true })).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room::RoomAsk;

    fn talker(store: &Store, name: &str) -> i64 {
        let id = store.create_account(name, name).unwrap().id;
        let wallet = format!("{:0>64}", hex::encode(name));
        store
            .db
            .execute(
                "INSERT INTO verified_wallets (account, address, amount, epoch, created, proven) VALUES (?1, ?2, 1, 1, 1, 1)",
                params![id, wallet],
            )
            .unwrap();
        store.note_referral_wallet(id, &wallet, 1).unwrap();
        id
    }

    fn give(store: &Store, account: i64, rays: i64) {
        store
            .db
            .execute(
                "INSERT INTO rays_balances (account, carry, total) VALUES (?1, ?2, ?2)
                 ON CONFLICT(account) DO UPDATE SET carry = carry + ?2, total = total + ?2",
                params![account, rays * RAY],
            )
            .unwrap();
    }

    fn balance(store: &Store, account: i64) -> i64 {
        store.shop_balance(account).unwrap() / RAY
    }

    #[test]
    fn a_shout_takes_fifty_rays_and_stays_on_top_for_five_minutes() {
        let store = Store::in_memory().unwrap();
        let maya = talker(&store, "maya");
        let sam = talker(&store, "sam");
        let at = now();
        let hello = store.room_send(maya, "hello everyone", &[], None, None).unwrap();
        // Not enough Rays: says how many more, and nothing is taken.
        give(&store, maya, 30);
        let info = store.shout_info(Some(maya), at).unwrap();
        assert_eq!((info["can"].as_bool(), info["why"].as_str(), info["need"].as_i64()), (Some(false), Some("short"), Some(20)));
        assert_eq!(store.shout_start(maya, hello, at).unwrap_err().to_string(), SHORT);
        give(&store, maya, 30);
        assert_eq!(store.shout_info(Some(maya), at).unwrap()["can"], true);
        store.shout_start(maya, hello, at).unwrap();
        assert_eq!(balance(&store, maya), 10);
        // Everyone sees it, with the whole message, even signed out.
        for viewer in [Some(sam), Some(maya), None] {
            let view = store.shout_view(viewer, at + 60).unwrap();
            assert_eq!(view["message"]["id"], hello);
            assert_eq!(view["message"]["body"], "hello everyone");
            assert_eq!(view["left"], FOR - 60);
        }
        let page = store.shout_view(Some(sam), at).unwrap();
        assert_eq!(page["message"]["author"]["name"], "maya");
        // Gone after five minutes.
        assert!(store.shout_view(Some(sam), at + FOR - 1).unwrap().is_object());
        assert_eq!(store.shout_view(Some(sam), at + FOR).unwrap(), Value::Null);
        // The Rays activity lists it.
        let shouts = store.shout_activity(maya).unwrap();
        assert_eq!((shouts.len(), shouts[0]["rays"].as_i64(), shouts[0]["message"].as_i64()), (1, Some(PRICE), Some(hello)));
    }

    #[test]
    fn one_shout_at_a_time_across_the_network() {
        let store = Store::in_memory().unwrap();
        let maya = talker(&store, "maya");
        let sam = talker(&store, "sam");
        give(&store, maya, 100);
        give(&store, sam, 100);
        let at = now();
        let first = store.room_send(maya, "first", &[], None, None).unwrap();
        let second = store.room_send(sam, "second", &[], None, None).unwrap();
        store.shout_start(maya, first, at).unwrap();
        let info = store.shout_info(Some(sam), at + 100).unwrap();
        assert_eq!((info["why"].as_str(), info["wait"].as_u64()), (Some("busy"), Some(FOR - 100)));
        assert_eq!(store.shout_start(sam, second, at + 100).unwrap_err().to_string(), BUSY);
        assert_eq!(balance(&store, sam), 100, "nothing taken");
        // Maya can't stack a second one either.
        assert_eq!(store.shout_start(maya, first, at + 100).unwrap_err().to_string(), BUSY);
        // Once it ends, the next can start.
        store.shout_start(sam, second, at + FOR).unwrap();
        assert_eq!(store.shout_view(None, at + FOR).unwrap()["message"]["id"], second);
    }

    #[test]
    fn only_your_own_open_messages_and_only_if_you_can_talk() {
        let store = Store::in_memory().unwrap();
        let maya = talker(&store, "maya");
        let sam = talker(&store, "sam");
        give(&store, maya, 200);
        give(&store, sam, 200);
        let at = now();
        let theirs = store.room_send(sam, "sam's", &[], None, None).unwrap();
        assert_eq!(store.shout_start(maya, theirs, at).unwrap_err().to_string(), NOT_YOURS);
        let deleted = store.room_send(maya, "oops", &[], None, None).unwrap();
        store.room_remove_own(maya, deleted).unwrap();
        assert_eq!(store.shout_start(maya, deleted, at).unwrap_err().to_string(), GONE);
        assert_eq!(store.shout_start(maya, 99_999, at).unwrap_err().to_string(), GONE);
        // No verified wallet: can't talk, so can't shout.
        let quiet = store.create_account("quiet", "quiet").unwrap().id;
        assert_eq!(store.shout_info(Some(quiet), at).unwrap()["why"], "talk");
        // Signed out.
        assert_eq!(store.shout_info(None, at).unwrap()["why"], "signin");
        assert_eq!(balance(&store, maya), 200);
    }

    #[test]
    fn only_the_founder_and_the_author_can_end_a_shout() {
        let store = Store::in_memory().unwrap();
        let mod_ = talker(&store, "moddy");
        let maya = talker(&store, "maya");
        let sam = talker(&store, "sam");
        store.room_set_moderator(sam, true).unwrap();
        store.room_set_moderator(mod_, true).unwrap();
        give(&store, maya, 200);
        let at = now();
        let hello = store.room_send(maya, "hello", &[], None, None).unwrap();
        store.shout_start(maya, hello, at).unwrap();
        assert!(!store.shout_end(sam, at + 10).unwrap(), "not sam's");
        assert!(store.room_remove(Some(sam), hello).is_err());
        store.room_ban(Some(sam), maya, "chat only").unwrap();
        assert!(store.room_banned(maya).unwrap());
        assert!(!store.broadly_banned(maya).unwrap());
        assert!(store.shout_view(None, at + 10).unwrap().is_object());
        assert!(store.room_unban(Some(sam), maya).unwrap());
        assert!(store.shout_end(mod_, at + 10).unwrap());
        assert_eq!(store.shout_view(None, at + 10).unwrap(), Value::Null);
        assert!(store.room_log(10).unwrap().iter().any(|l| l["action"] == "end shout"), "logged for the dashboard");
        assert!(!store.shout_end(mod_, at + 11).unwrap(), "nothing left to end");
        assert_eq!(balance(&store, maya), 150, "no Rays back");
        // Its author can end their own; and a new one can start straight away.
        store.shout_start(maya, hello, at + 20).unwrap();
        assert!(store.shout_end(maya, at + 30).unwrap());
        assert_eq!(store.shout_info(Some(maya), at + 30).unwrap()["can"], true);
    }

    #[test]
    fn deleting_the_message_or_banning_the_author_ends_it() {
        let store = Store::in_memory().unwrap();
        let mod_ = talker(&store, "moddy");
        let maya = talker(&store, "maya");
        store.room_set_moderator(mod_, true).unwrap();
        give(&store, maya, 200);
        let at = now();
        let one = store.room_send(maya, "one", &[], None, None).unwrap();
        store.shout_start(maya, one, at).unwrap();
        store.room_remove(Some(mod_), one).unwrap();
        assert_eq!(store.shout_view(None, at).unwrap(), Value::Null);
        let two = store.room_send(maya, "two", &[], None, None).unwrap();
        store.shout_start(maya, two, at).unwrap();
        store.room_ban(Some(mod_), maya, "spam").unwrap();
        assert_eq!(store.shout_view(None, at).unwrap(), Value::Null);
        assert!(store.shout_live(at).unwrap().is_none(), "free for someone else");
    }

    #[test]
    fn people_who_blocked_each_other_dont_see_it() {
        let store = Store::in_memory().unwrap();
        let maya = talker(&store, "maya");
        let sam = talker(&store, "sam");
        give(&store, maya, 100);
        let at = now();
        let hello = store.room_send(maya, "hello", &[], None, None).unwrap();
        store.shout_start(maya, hello, at).unwrap();
        store.block_account(sam, maya, true).unwrap();
        assert_eq!(store.shout_view(Some(sam), at).unwrap(), Value::Null);
        // Still live for everyone else, so Sam can't start one either.
        assert!(store.shout_view(None, at).unwrap().is_object());
    }

    #[test]
    fn the_free_accounts_shout_for_nothing() {
        let store = Store::in_memory().unwrap();
        let cypher = talker(&store, "cyph3r");
        let _face = talker(&store, "spaceface");
        let at = now();
        let info = store.shout_info(Some(cypher), at).unwrap();
        assert_eq!((info["free"].as_bool(), info["can"].as_bool()), (Some(true), Some(true)));
        let hello = store.room_send(cypher, "gm", &[], None, None).unwrap();
        store.shout_start(cypher, hello, at).unwrap();
        assert_eq!(store.shout_activity(cypher).unwrap()[0]["rays"], 0);
        assert_eq!(balance(&store, cypher), 0);
    }

    #[test]
    fn every_look_at_the_chat_carries_the_shout() {
        let store = Store::in_memory().unwrap();
        let maya = talker(&store, "maya");
        give(&store, maya, 100);
        let hello = store.room_send(maya, "hello", &[], None, None).unwrap();
        let before = store.room_page(None, &RoomAsk::default()).unwrap()["version"].as_i64().unwrap();
        store.shout_start(maya, hello, now()).unwrap();
        // The message itself redraws, for apps that only ask what changed.
        let page = store.room_page(None, &RoomAsk::default()).unwrap();
        assert!(page["version"].as_i64().unwrap() > before);
        assert_eq!(page["shout"]["message"]["id"], hello);
    }
}
