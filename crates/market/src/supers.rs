//! Super reactions: a reaction that plays a prismatic burst for everyone who
//! sees it, on a group chat message (room.rs), a direct message
//! (messages.rs), a message in a private group (groups.rs) or a Community
//! post or reply (community.rs). Each costs `SUPER_PRICE` settled Rays and
//! is used up: it is never paid back. The free accounts (shop.rs) pay
//! nothing and have no limit.
//!
//! A super reaction is a reaction too. It puts the plain one on if it isn't
//! there yet, and whoever wrote what it's on gets the Rays a plain reaction
//! gives them (rays.rs): in the group chat and on posts, never on direct
//! or group messages, and once per person, never more. A reaction already
//! there can be made super; the Rays it gave stay as they were.
//!
//! A super reaction stays: it can't be taken back, nor made twice with the
//! same emoji on the same thing. Paying takes settled Rays only, as the
//! shop does, and someone who can't earn Rays can't pay with them.
//!
//! Every reaction chip with super reactions says how many people made it
//! super, when the newest was made (apps open at the time play the burst
//! then) and whether the reader was one of them.

use anyhow::{Result, bail};
use rusqlite::params;
use serde_json::{Value, json};

use crate::community::REACTION_KINDS;
use crate::rays::RAY;
use crate::store::{Store, now};

/// What a super reaction costs, in whole Rays.
pub const SUPER_PRICE: i64 = 5;
/// Super reactions the Rays status lists, newest first.
const LISTED: i64 = 20;

/// Where a reaction is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// A message in the Orien group chat.
    Room,
    /// A direct message.
    Dm,
    /// A message in a private group.
    Group,
    /// A Community post or reply.
    Post,
}

impl Place {
    /// As the database and the apps name it.
    pub fn name(self) -> &'static str {
        match self {
            Place::Room => "room",
            Place::Dm => "dm",
            Place::Group => "group",
            Place::Post => "post",
        }
    }

    /// The table of its plain reactions, and the column naming what each is on.
    fn table(self) -> (&'static str, &'static str) {
        match self {
            Place::Room => ("room_reactions", "message"),
            Place::Dm => ("message_reactions", "message"),
            Place::Group => ("group_reactions", "message"),
            Place::Post => ("reactions", "post"),
        }
    }

    /// Why another kind of emoji can't go on, in the place's own words.
    fn full(self) -> &'static str {
        match self {
            Place::Post => "that post has as many different reactions as it can take",
            _ => "that message has as many different reactions as it can take",
        }
    }
}

/// What asking for a reaction did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reacted {
    /// It is on now, and wasn't before: plain, or super from the start.
    Added,
    /// It was on, and is taken back.
    Removed,
    /// It was on already, and is now super as well.
    Upgraded,
}

impl Reacted {
    /// Whether the reaction is on now.
    pub fn on(self) -> bool {
        self != Reacted::Removed
    }
}

impl Store {
    pub(crate) fn create_super_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS super_reactions (
                 id INTEGER PRIMARY KEY,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 -- room, dm, group or post.
                 place TEXT NOT NULL,
                 -- The message or post it is on.
                 target INTEGER NOT NULL,
                 emoji TEXT NOT NULL,
                 -- Whole Rays paid; 0 for the free accounts.
                 price INTEGER NOT NULL,
                 at INTEGER NOT NULL,
                 -- Also what finds a message's or post's super reactions.
                 UNIQUE (place, target, account, emoji)
             );
             CREATE INDEX IF NOT EXISTS super_reactions_by_account ON super_reactions(account, at);",
        )?;
        Ok(())
    }

    /// Whether `account` super reacted with `emoji` on `target`.
    pub(crate) fn super_reacted(&self, place: Place, target: i64, account: i64, emoji: &str) -> Result<bool> {
        let mut query = self.db.prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM super_reactions WHERE place = ?1 AND target = ?2 AND account = ?3 AND emoji = ?4)",
        )?;
        Ok(query.query_row(params![place.name(), target, account, emoji], |r| r.get(0))?)
    }

    /// Puts `account`'s `emoji` on `target`, or takes it back; with
    /// `super_`, super reacts with it, putting it on if it isn't, paid at
    /// once. The place has made its own checks already (the message is
    /// there, who may react), and does what follows (Rays, the bell).
    pub(crate) fn reaction(&self, place: Place, target: i64, account: i64, emoji: &str, super_: bool) -> Result<Reacted> {
        let (table, column) = place.table();
        let there: bool = self.db.query_row(
            &format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE {column} = ?1 AND account = ?2 AND emoji = ?3)"),
            params![target, account, emoji],
            |r| r.get(0),
        )?;
        if !super_ {
            if there {
                if self.super_reacted(place, target, account, emoji)? {
                    bail!("Super reactions stay.");
                }
                self.db.execute(
                    &format!("DELETE FROM {table} WHERE {column} = ?1 AND account = ?2 AND emoji = ?3"),
                    params![target, account, emoji],
                )?;
                return Ok(Reacted::Removed);
            }
            self.reaction_fits(place, target, emoji)?;
            self.reaction_insert(place, target, account, emoji)?;
            return Ok(Reacted::Added);
        }
        let free = self.shop_free(account)?;
        // The free accounts spend no Rays, so earning them doesn't matter.
        if !free && let Some(reason) = self.rays_why_not(account)? {
            bail!("You can't super react right now: {reason}.");
        }
        if self.super_reacted(place, target, account, emoji)? {
            bail!("You already super reacted with this.");
        }
        if !there {
            self.reaction_fits(place, target, emoji)?;
        }
        let price = if free { 0 } else { SUPER_PRICE };
        let tx = self.db.unchecked_transaction()?;
        if price > 0 {
            let cost = price * RAY;
            // Taken only when all of it is there.
            let taken = tx.execute(
                "UPDATE rays_balances SET carry = carry - ?2 WHERE account = ?1 AND carry >= ?2",
                params![account, cost],
            )?;
            if taken == 0 {
                let balance = self.shop_balance(account)?.max(0);
                bail!("You need {} more settled Rays for this.", (cost - balance + RAY - 1) / RAY);
            }
        }
        if !there {
            self.reaction_insert(place, target, account, emoji)?;
        }
        tx.execute(
            "INSERT INTO super_reactions (account, place, target, emoji, price, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![account, place.name(), target, emoji, price, now() as i64],
        )?;
        tx.commit()?;
        Ok(if there { Reacted::Upgraded } else { Reacted::Added })
    }

    /// Refuses another kind of emoji on `target` once it has as many as it can take.
    fn reaction_fits(&self, place: Place, target: i64, emoji: &str) -> Result<()> {
        let (table, column) = place.table();
        let others: i64 = self.db.query_row(
            &format!("SELECT COUNT(DISTINCT emoji) FROM {table} WHERE {column} = ?1 AND emoji != ?2"),
            params![target, emoji],
            |r| r.get(0),
        )?;
        if others >= REACTION_KINDS {
            bail!(place.full());
        }
        Ok(())
    }

    fn reaction_insert(&self, place: Place, target: i64, account: i64, emoji: &str) -> Result<()> {
        match place {
            // Direct messages keep when.
            Place::Dm => self.db.execute(
                "INSERT INTO message_reactions (message, account, emoji, created) VALUES (?1, ?2, ?3, ?4)",
                params![target, account, emoji, now() as i64],
            )?,
            _ => {
                let (table, column) = place.table();
                self.db.execute(&format!("INSERT INTO {table} ({column}, account, emoji) VALUES (?1, ?2, ?3)"), params![target, account, emoji])?
            }
        };
        Ok(())
    }

    /// What a super reaction answers: on, super, and the settled Rays left.
    pub(crate) fn super_answer(&self, account: i64) -> Result<Value> {
        Ok(json!({ "on": true, "super": true, "balance": self.shop_balance(account)? as f64 / RAY as f64 }))
    }

    /// Marks the reaction chips of `target` that have super reactions: how
    /// many people made each super, when the newest was, and whether
    /// `viewer` is one of them. Chips without any are left as they are.
    pub(crate) fn mark_supers(&self, place: Place, target: i64, viewer: i64, chips: &mut [Value]) -> Result<()> {
        if chips.is_empty() {
            return Ok(());
        }
        let mut query = self.db.prepare_cached(
            "SELECT emoji, COUNT(*), MAX(at), MAX(account = ?3) FROM super_reactions WHERE place = ?1 AND target = ?2 GROUP BY emoji",
        )?;
        let rows = query.query_map(params![place.name(), target, viewer], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, bool>(3)?))
        })?;
        for row in rows {
            let (emoji, count, at, me) = row?;
            if let Some(chip) = chips.iter_mut().find(|chip| chip["emoji"] == emoji.as_str()) {
                chip["super"] = json!(count);
                chip["super_at"] = json!(at);
                if me {
                    chip["super_me"] = json!(true);
                }
            }
        }
        Ok(())
    }

    /// The last super reactions `account` sent, newest first, for the Rays status.
    pub(crate) fn supers_sent(&self, account: i64) -> Result<Vec<Value>> {
        let mut query = self.db.prepare_cached(
            "SELECT id, emoji, place, target, price, at FROM super_reactions WHERE account = ?1 ORDER BY at DESC, id DESC LIMIT ?2",
        )?;
        let rows = query.query_map(params![account, LISTED], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "emoji": r.get::<_, String>(1)?,
                "place": r.get::<_, String>(2)?,
                "target": r.get::<_, i64>(3)?,
                "rays": r.get::<_, i64>(4)?,
                "at": r.get::<_, i64>(5)?,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// For the dashboard: how many super reactions, by how many people, and
    /// the whole Rays they took.
    pub(crate) fn supers_board(&self) -> Result<Value> {
        let (count, people, spent): (i64, i64, i64) = self.db.query_row(
            "SELECT COUNT(*), COUNT(DISTINCT account), COALESCE(SUM(price), 0) FROM super_reactions",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        Ok(json!({ "count": count, "people": people, "spent": spent }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room::RoomAsk;

    fn signed_up(store: &Store, name: &str) -> i64 {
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

    /// Settled Rays, in hundredths.
    fn carry(store: &Store, account: i64) -> i64 {
        store.shop_balance(account).unwrap()
    }

    /// Hundredths `account` earned from `giver`'s reactions on group chat
    /// message (`room`) or post `target`.
    fn earned(store: &Store, room: bool, account: i64, giver: i64, target: i64) -> i64 {
        store
            .db
            .query_row(
                "SELECT COALESCE(SUM(amount), 0) FROM rays_events WHERE account = ?1 AND giver = ?2 AND target = ?3 AND kind = ?4",
                params![account, giver, target, if room { "chat_reaction" } else { "got_reaction" }],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn supers(store: &Store) -> i64 {
        store.db.query_row("SELECT COUNT(*) FROM super_reactions", [], |r| r.get(0)).unwrap()
    }

    fn room_chips(store: &Store, viewer: i64) -> Value {
        store.room_page(Some(viewer), &RoomAsk::default()).unwrap()["messages"][0]["reactions"].clone()
    }

    #[test]
    fn a_super_reaction_takes_five_rays_and_marks_the_chip_for_everyone() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        let ana = signed_up(&store, "ana");
        let id = store.room_send(maya, "gm", &[], None, None).unwrap();
        give(&store, sam, 12);
        store.room_react(ana, id, "❤️").unwrap();
        assert_eq!(store.room_reaction(sam, id, "🔥", true).unwrap(), Reacted::Added);
        assert_eq!(carry(&store, sam), 7 * RAY);
        let answer = store.super_answer(sam).unwrap();
        assert_eq!(answer, json!({ "on": true, "super": true, "balance": 7.0 }));

        let chips = room_chips(&store, sam);
        let fire = &chips[1];
        assert_eq!((fire["emoji"].as_str(), fire["count"].as_i64(), fire["me"].as_bool()), (Some("🔥"), Some(1), Some(true)));
        assert_eq!(fire["super"], 1);
        assert!(fire["super_at"].as_i64().unwrap() > 0);
        assert_eq!(fire["super_me"], true);
        // A plain chip says nothing of supers.
        assert!(chips[0].get("super").is_none() && chips[0].get("super_at").is_none());
        // Others see the burst, but not as theirs.
        let chips = room_chips(&store, maya);
        assert_eq!(chips[1]["super"], 1);
        assert!(chips[1].get("super_me").is_none());

        // A second person makes it two, and the newest time.
        give(&store, ana, 5);
        store.room_reaction(ana, id, "🔥", true).unwrap();
        assert_eq!(carry(&store, ana), 0);
        let chips = room_chips(&store, ana);
        assert_eq!((chips[1]["count"].as_i64(), chips[1]["super"].as_i64(), chips[1]["super_me"].as_bool()), (Some(2), Some(2), Some(true)));

        // It shows in the Rays status, newest first.
        let status = store.rays_status(sam, now(), false).unwrap();
        assert_eq!(status["super_price"], SUPER_PRICE);
        assert_eq!(status["free"], false);
        let sent = status["supers"].as_array().unwrap();
        assert_eq!(sent.len(), 1);
        assert_eq!((sent[0]["emoji"].as_str(), sent[0]["place"].as_str(), sent[0]["target"].as_i64(), sent[0]["rays"].as_i64()), (Some("🔥"), Some("room"), Some(id), Some(5)));
        assert!(sent[0]["at"].as_i64().unwrap() > 0);
        assert_eq!(store.supers_board().unwrap(), json!({ "count": 2, "people": 2, "spent": 10 }));
    }

    /// Asks the marketplace as an app does, signed in with `token`.
    async fn ask(app: &std::sync::Arc<crate::api::App>, method: &str, path: &str, token: &str, body: Option<Value>) -> (axum::http::StatusCode, Value) {
        use axum::body::Body;
        use axum::http::{Request, header};
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let mut request = Request::builder().method(method).uri(path).header(header::COOKIE, format!("{}={token}", crate::api::COOKIE));
        let body = match body {
            Some(body) => {
                request = request.header(header::CONTENT_TYPE, "application/json");
                Body::from(body.to_string())
            }
            None => Body::empty(),
        };
        let response = crate::api::router(app.clone()).oneshot(request.body(body).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    #[tokio::test]
    async fn the_apps_ask_with_super_and_hear_the_rays_left() {
        use axum::http::StatusCode;
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        let id = store.room_send(maya, "gm", &[], None, None).unwrap();
        let post = store.add_post(maya, "First block mined", None).unwrap();
        let c = store.direct_conversation(maya, "sam").unwrap();
        let (hi, _) = store.send(c, maya, "Hi Sam", None).unwrap();
        let g = store.create_group(maya, "Chat", &["sam".into()]).unwrap();
        let (said, _) = store.group_send(g, maya, "hello", None, &[], None, None).unwrap();
        let token = store.start_session(sam).unwrap();
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).unwrap();
        let folder = crate::images::Folder::open(&std::env::temp_dir().join(format!("orien-supers-test-{}", hex::encode(random)))).unwrap();
        let app = std::sync::Arc::new(
            crate::api::App::new(
                store,
                folder,
                "https://orien.network",
                true,
                crate::mail::Mailer::log_only(),
                crate::screen::Screener::off(),
                std::sync::Arc::new(crate::wallets::Fake::default()),
                "0000000000000000000000000000000000000000000000000000000000000abc",
            )
            .unwrap(),
        );
        let room = format!("/api/market/room/messages/{id}/react");
        let fire = json!({ "emoji": "🔥", "super": true });
        let (status, body) = ask(&app, "POST", &room, &token, Some(fire.clone())).await;
        assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some("You need 5 more settled Rays for this.")));
        give(&app.store(), sam, 22);
        let (status, body) = ask(&app, "POST", &room, &token, Some(fire.clone())).await;
        assert_eq!((status, body), (StatusCode::OK, json!({ "on": true, "super": true, "balance": 17.0 })));
        let (_, body) = ask(&app, "POST", &room, &token, Some(fire.clone())).await;
        assert_eq!(body["error"], "You already super reacted with this.");
        let (_, body) = ask(&app, "POST", &room, &token, Some(json!({ "emoji": "🔥" }))).await;
        assert_eq!(body["error"], "Super reactions stay.");
        // Plain ones answer as they always have.
        let (_, body) = ask(&app, "POST", &room, &token, Some(json!({ "emoji": "🚀" }))).await;
        assert_eq!(body, json!({ "on": true }));
        let (_, body) = ask(&app, "POST", &room, &token, Some(json!({ "emoji": "🚀", "super": false }))).await;
        assert_eq!(body, json!({ "on": false }));

        let (_, body) = ask(&app, "POST", &format!("/api/market/community/posts/{post}/react"), &token, Some(fire.clone())).await;
        assert_eq!(body, json!({ "on": true, "super": true, "balance": 12.0 }));
        let (_, body) = ask(&app, "POST", &format!("/api/market/conversations/{c}/messages/{}/react", hi.id), &token, Some(fire.clone())).await;
        assert_eq!(body, json!({ "on": true, "super": true, "balance": 7.0 }));
        let (_, body) = ask(&app, "POST", &format!("/api/market/groups/{g}/messages/{said}/react"), &token, Some(fire.clone())).await;
        assert_eq!(body, json!({ "on": true, "super": true, "balance": 2.0 }));
        let (_, body) = ask(&app, "POST", &format!("/api/market/groups/{g}/messages/{said}/react"), &token, Some(json!({ "emoji": "🚀", "super": true }))).await;
        assert_eq!(body["error"], "You need 3 more settled Rays for this.");

        let (_, rays) = ask(&app, "GET", "/api/market/me/rays", &token, None).await;
        assert_eq!((rays["super_price"].as_i64(), rays["free"].as_bool()), (Some(5), Some(false)));
        let places: Vec<&str> = rays["supers"].as_array().unwrap().iter().map(|s| s["place"].as_str().unwrap()).collect();
        assert_eq!(places, ["group", "dm", "post", "room"]);
        assert_eq!(rays["supers"][0]["target"], said);
    }

    #[test]
    fn too_few_settled_rays_change_nothing() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        let id = store.room_send(maya, "gm", &[], None, None).unwrap();
        let post = store.add_post(maya, "First block mined", None).unwrap();
        let error = store.room_reaction(sam, id, "🔥", true).unwrap_err().to_string();
        assert_eq!(error, "You need 5 more settled Rays for this.");
        give(&store, sam, 3);
        store.db.execute("UPDATE rays_balances SET carry = carry + 50 WHERE account = ?1", [sam]).unwrap();
        // 3.5 Rays: 1.5 short, which is 2 to find.
        assert_eq!(store.post_reaction(sam, post, "🔥", true).unwrap_err().to_string(), "You need 2 more settled Rays for this.");
        assert_eq!(carry(&store, sam), 350);
        assert_eq!(supers(&store), 0);
        assert!(room_chips(&store, sam).as_array().unwrap().is_empty(), "no reaction either");
        let reacted: i64 = store.db.query_row("SELECT COUNT(*) FROM reactions", [], |r| r.get(0)).unwrap();
        assert_eq!(reacted, 0);
        assert_eq!(earned(&store, true, maya, sam, id), 0);
    }

    #[test]
    fn the_free_accounts_pay_nothing_and_have_no_limit() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let free = signed_up(&store, "cyph3r");
        assert!(store.shop_free(free).unwrap());
        let id = store.room_send(maya, "gm", &[], None, None).unwrap();
        let post = store.add_post(maya, "First block mined", None).unwrap();
        for emoji in ["😀", "😃", "😄", "😁", "😆", "😅", "🤣", "😂", "🙂", "🙃", "😉", "😊"] {
            assert_eq!(store.room_reaction(free, id, emoji, true).unwrap(), Reacted::Added);
            store.post_reaction(free, post, emoji, true).unwrap();
        }
        assert_eq!(carry(&store, free), 0);
        assert_eq!(supers(&store), 24);
        let status = store.rays_status(free, now(), false).unwrap();
        assert_eq!(status["free"], true);
        assert_eq!(status["supers"].as_array().unwrap().len(), 20);
        assert_eq!(status["supers"][0]["rays"], 0);
        assert_eq!(store.super_answer(free).unwrap()["balance"], 0.0);
    }

    #[test]
    fn only_people_who_can_use_rays_super_react() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        let ana = store.create_account("ana", "ana").unwrap().id;
        give(&store, ana, 50);
        let post = store.add_post(maya, "First block mined", None).unwrap();
        // No verified wallet: a plain reaction on a post is fine, a super one isn't.
        assert_eq!(
            store.post_reaction(ana, post, "🔥", true).unwrap_err().to_string(),
            "You can't super react right now: verify a wallet to earn Rays."
        );
        assert!(store.react(ana, post, "🔥").unwrap());
        // The group chat refuses them first, in its own words.
        let id = store.room_send(maya, "gm", &[], None, None).unwrap();
        assert!(store.room_reaction(ana, id, "🔥", true).unwrap_err().to_string().contains("verify one of your wallets"));
        // Suspended.
        give(&store, sam, 50);
        store.suspend(sam, "test").unwrap();
        assert!(store.post_reaction(sam, post, "🔥", true).unwrap_err().to_string().starts_with("You can't super react right now: "));
        assert_eq!((carry(&store, ana), carry(&store, sam)), (50 * RAY, 50 * RAY));
        assert_eq!(supers(&store), 0);
    }

    #[test]
    fn the_receiver_gets_what_a_plain_reaction_gives_and_never_more() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        let ana = signed_up(&store, "ana");
        give(&store, sam, 50);
        give(&store, ana, 50);

        // The group chat: a chat reaction's quarter Ray, either way.
        let plain = store.room_send(maya, "one", &[], None, None).unwrap();
        let paid = store.room_send(maya, "two", &[], None, None).unwrap();
        store.room_react(ana, plain, "🔥").unwrap();
        store.room_reaction(sam, paid, "🔥", true).unwrap();
        assert_eq!(earned(&store, true, maya, ana, plain), 25);
        assert_eq!(earned(&store, true, maya, sam, paid), 25);
        // Made super later: still the one quarter.
        assert_eq!(store.room_reaction(ana, plain, "🔥", true).unwrap(), Reacted::Upgraded);
        assert_eq!(earned(&store, true, maya, ana, plain), 25);
        assert_eq!(carry(&store, ana), 45 * RAY);
        let chips = room_chips(&store, maya);
        assert_eq!((chips[0]["count"].as_i64(), chips[0]["super"].as_i64()), (Some(1), Some(1)), "one reaction, now super");

        // Posts: a reaction's half Ray, either way.
        let post = store.add_post(maya, "First block mined", None).unwrap();
        let other = store.add_post(maya, "Second block mined", None).unwrap();
        store.react(ana, post, "🔥").unwrap();
        store.post_reaction(sam, other, "🔥", true).unwrap();
        assert_eq!(earned(&store, false, maya, ana, post), 50);
        assert_eq!(earned(&store, false, maya, sam, other), 50);
        assert_eq!(store.post_reaction(ana, post, "🔥", true).unwrap(), Reacted::Upgraded);
        assert_eq!(earned(&store, false, maya, ana, post), 50);
        let shown = store.one_post(Some(ana), post).unwrap().unwrap();
        let fire = &shown["reactions"][0];
        assert_eq!((fire["count"].as_i64(), fire["super"].as_i64(), fire["super_me"].as_bool()), (Some(1), Some(1), Some(true)));

        // Your own: allowed and paid, but no Rays to yourself.
        let mine = store.room_send(sam, "three", &[], None, None).unwrap();
        store.room_reaction(sam, mine, "🔥", true).unwrap();
        assert_eq!(earned(&store, true, sam, sam, mine), 0);
        assert_eq!(carry(&store, sam), 35 * RAY, "three super reactions");
    }

    #[test]
    fn a_super_reaction_is_made_once_and_stays() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        give(&store, sam, 50);
        let id = store.room_send(maya, "gm", &[], None, None).unwrap();
        store.room_reaction(sam, id, "🔥", true).unwrap();
        assert_eq!(store.room_reaction(sam, id, "🔥", true).unwrap_err().to_string(), "You already super reacted with this.");
        assert_eq!(store.room_react(sam, id, "🔥").unwrap_err().to_string(), "Super reactions stay.");
        assert_eq!(room_chips(&store, maya)[0]["count"], 1);
        assert_eq!(carry(&store, sam), 45 * RAY);
        // Another emoji is another super reaction; plain ones still come and go.
        store.room_reaction(sam, id, "🚀", true).unwrap();
        assert!(store.room_react(sam, id, "❤️").unwrap());
        assert!(!store.room_react(sam, id, "❤️").unwrap());
        assert_eq!(carry(&store, sam), 40 * RAY);

        let post = store.add_post(maya, "First block mined", None).unwrap();
        store.post_reaction(sam, post, "🔥", true).unwrap();
        assert_eq!(store.react(sam, post, "🔥").unwrap_err().to_string(), "Super reactions stay.");
        assert_eq!(store.post_reaction(sam, post, "🔥", true).unwrap_err().to_string(), "You already super reacted with this.");
    }

    #[test]
    fn direct_and_group_messages_take_them_from_their_people_only() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        let ana = signed_up(&store, "ana");
        give(&store, sam, 50);
        give(&store, ana, 50);

        let c = store.direct_conversation(maya, "sam").unwrap();
        let (hi, _) = store.send(c, maya, "Hi Sam", None).unwrap();
        assert!(store.message_reaction(c, ana, hi.id, "🔥", true).unwrap_err().to_string().contains("no such conversation"));
        let (reacted, sender) = store.message_reaction(c, sam, hi.id, "🔥", true).unwrap();
        assert_eq!((reacted, sender), (Reacted::Added, maya));
        assert_eq!(store.message_react(c, sam, hi.id, "🔥").unwrap_err().to_string(), "Super reactions stay.");
        let (_, messages) = store.read(c, maya).unwrap();
        let fire = &messages[0].reactions[0];
        assert_eq!((fire["count"].as_i64(), fire["super"].as_i64(), fire.get("super_me")), (Some(1), Some(1), None));
        let (_, messages) = store.read(c, sam).unwrap();
        assert_eq!(messages[0].reactions[0]["super_me"], true);
        // No Rays for reactions in direct messages, super or not.
        let gave: i64 = store.db.query_row("SELECT COUNT(*) FROM rays_events WHERE giver = ?1", [sam], |r| r.get(0)).unwrap();
        assert_eq!(gave, 0);

        let g = store.create_group(maya, "Chat", &["sam".into()]).unwrap();
        let (id, _) = store.group_send(g, maya, "hello", None, &[], None, None).unwrap();
        assert!(store.group_reaction(g, ana, id, "🔥", true).unwrap_err().to_string().contains("no such group"));
        assert_eq!(store.group_reaction(g, sam, id, "🔥", true).unwrap().0, Reacted::Added);
        assert_eq!(store.group_react(g, sam, id, "🔥").unwrap_err().to_string(), "Super reactions stay.");
        let page = store.group_page(g, maya, None, false).unwrap();
        let m = page["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap().clone();
        assert_eq!((m["reactions"][0]["super"].as_i64(), m["reactions"][0].get("super_me")), (Some(1), None));
        assert_eq!(carry(&store, ana), 50 * RAY, "nothing taken from outsiders");
        assert_eq!(carry(&store, sam), 40 * RAY);
        let gave: i64 = store.db.query_row("SELECT COUNT(*) FROM rays_events WHERE giver = ?1", [sam], |r| r.get(0)).unwrap();
        assert_eq!(gave, 0);
    }

    #[test]
    fn a_full_message_refuses_a_new_emoji_before_charging() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        give(&store, sam, 50);
        let id = store.room_send(maya, "gm", &[], None, None).unwrap();
        let emojis = ["😀", "😃", "😄", "😁", "😆", "😅", "🤣", "😂", "🙂", "🙃", "😉", "😊", "😇", "🥰", "😍", "🤩", "😘", "😗", "😚", "😙"];
        for emoji in emojis {
            store.room_react(maya, id, emoji).unwrap();
        }
        assert!(store.room_reaction(sam, id, "🦊", true).unwrap_err().to_string().contains("as many different reactions"));
        assert_eq!(carry(&store, sam), 50 * RAY);
        assert_eq!(supers(&store), 0);
        // One already there still takes a super reaction.
        assert_eq!(store.room_reaction(sam, id, "😀", true).unwrap(), Reacted::Added);
        assert_eq!(carry(&store, sam), 45 * RAY);
    }

    #[test]
    fn the_bell_says_which_reactions_were_super() {
        let store = Store::in_memory().unwrap();
        let maya = signed_up(&store, "maya");
        let sam = signed_up(&store, "sam");
        let ana = signed_up(&store, "ana");
        give(&store, sam, 50);
        let id = store.room_send(maya, "gm", &[], None, None).unwrap();
        let post = store.add_post(maya, "First block mined", None).unwrap();
        let other = store.add_post(maya, "Second block mined", None).unwrap();
        store.react(ana, other, "❤️").unwrap();
        store.room_reaction(sam, id, "🔥", true).unwrap();
        store.post_reaction(sam, post, "🔥", true).unwrap();
        let lines = store.notices_with(maya, true, true).unwrap();
        let room = lines.iter().find(|l| l["kind"] == "room_react").unwrap();
        assert_eq!((room["super"].as_bool(), room["emojis"].clone()), (Some(true), json!(["🔥"])));
        let reacts: Vec<&Value> = lines.iter().filter(|l| l["kind"] == "react").collect();
        assert_eq!(reacts.len(), 2);
        assert_eq!(reacts.iter().find(|l| l["post"] == post).unwrap()["super"], true);
        assert!(reacts.iter().find(|l| l["post"] == other).unwrap().get("super").is_none());
        // Phones hear it was super.
        let (last, fresh) = store.fresh_for_phones(0, 0).unwrap();
        assert!(fresh.iter().any(|(to, said, _)| *to == maya && said == "sam super reacted 🔥 to your post"), "{fresh:?}");
        assert!(fresh.iter().any(|(to, said, _)| *to == maya && said == "ana reacted ❤️ to your post"), "{fresh:?}");

        // Made super later: the bell rings again, once, and says so.
        give(&store, ana, 5);
        store.see_notices(maya).unwrap();
        store.post_reaction(ana, other, "❤️", true).unwrap();
        let lines = store.notices(maya).unwrap();
        let line = lines.iter().find(|l| l["kind"] == "react" && l["post"] == other).unwrap();
        assert_eq!((line["super"].as_bool(), line["unseen"].as_bool(), line["emojis"].clone()), (Some(true), Some(true), json!(["❤️"])));
        let (_, fresh) = store.fresh_for_phones(last, 0).unwrap();
        assert_eq!(fresh, vec![(maya, "ana super reacted ❤️ to your post".to_string(), other)]);
        let notices: i64 = store.db.query_row("SELECT COUNT(*) FROM notices WHERE kind = 'react' AND post = ?1", [other], |r| r.get(0)).unwrap();
        assert_eq!(notices, 1);
    }
}
