//! Orien stickers: a pack from the Rays shop ("stickers-orien") that makes
//! the owner's own Orien (pets.rs) into eight stickers, one for each mood,
//! to send in any chat: the group chat, direct messages and private groups,
//! crew chats included.
//!
//! A sticker goes out as an ordinary text message whose words say what it
//! is ("🥰 Orien sticker"), so older apps, previews, quotes and phones still
//! read it sensibly. Beside it is kept what the apps draw: the mood, and the
//! Orien as it was when sent (its seed, level and outfit), so a sticker
//! never changes once sent, whatever its Orien wears later.
//!
//! Only the pack's owner sends its stickers, and only while they have an
//! Orien: the stickers are of their own. The free accounts own the pack as
//! they own everything in the shop. Stickers can't be edited, and deleting
//! one works as for any message.

use crate::store::Store;
use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

/// The pack's item in the Rays shop.
pub const PACK: &str = "stickers-orien";

/// The moods, in the order the apps show them, each with the emoji its
/// words start with.
pub const MOODS: [(&str, &str); 8] = [
    ("happy", "😊"),
    ("love", "🥰"),
    ("haha", "😂"),
    ("sad", "😢"),
    ("angry", "😠"),
    ("wow", "😮"),
    ("sleepy", "😴"),
    ("cool", "😎"),
];

pub const NO_PACK: &str = "Get the Orien sticker pack in the Rays shop first.";
pub const NO_ORIEN: &str = "Adopt an Orien first: the stickers are of your own Orien.";
pub const NO_MOOD: &str = "That sticker isn't in the pack.";
pub const ALONE: &str = "A sticker is sent on its own, without words, photos or a GIF.";
pub const NO_EDIT: &str = "Stickers can't be edited.";

/// The emoji of `mood`, if the pack has it.
pub fn emoji(mood: &str) -> Option<&'static str> {
    MOODS.iter().find(|(id, _)| *id == mood).map(|(_, emoji)| *emoji)
}

/// The words a sticker of `mood` is sent with, for apps that don't draw
/// stickers, previews and phones.
pub fn words(mood: &str) -> Option<String> {
    emoji(mood).map(|emoji| format!("{emoji} Orien sticker"))
}

/// Checks a sticker comes on its own: no words, photos or GIF beside it.
pub fn alone(body: &str, pictures: &[String], gif: bool) -> Result<()> {
    if !body.trim().is_empty() || !pictures.is_empty() || gif {
        bail!(ALONE);
    }
    Ok(())
}

/// Which kind of chat a sticker was sent in: each keeps its own message ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// The Orien group chat (room.rs).
    Room,
    /// A direct message, or one about a listing (messages.rs).
    Dm,
    /// A private group or a crew's chat (groups.rs).
    Group,
}

impl Spot {
    fn name(self) -> &'static str {
        match self {
            Spot::Room => "room",
            Spot::Dm => "dm",
            Spot::Group => "group",
        }
    }
}

/// A sticker about to be sent: its mood, and its sender's Orien as it is now.
#[derive(Clone, Debug)]
pub struct Sticker {
    pub mood: &'static str,
    pub seed: i64,
    pub stage: &'static str,
    /// Battle evolution form when sent (0 Base, 1 Evolved, 2 Final).
    pub evo: u8,
    /// What the Orien wears (null: nothing), as the shop's `outfit` gives it.
    pub outfit: Value,
}

impl Sticker {
    /// The words its message is sent with.
    pub fn words(&self) -> String {
        words(self.mood).unwrap_or_default()
    }

    /// What the apps read beside the message.
    pub fn json(&self) -> Value {
        json!({ "pack": "orien", "mood": self.mood, "seed": self.seed, "stage": self.stage, "evo": self.evo, "outfit": self.outfit })
    }
}

impl Store {
    /// One table for all three kinds of chat, by place and message id. A
    /// message deleted for good takes its sticker with it.
    pub(crate) fn create_sticker_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS message_stickers (
                 -- room, dm or group: whose message ids these are.
                 place TEXT NOT NULL,
                 message INTEGER NOT NULL,
                 mood TEXT NOT NULL,
                 -- The Orien when it was sent: what the apps draw it from,
                 -- its level, and its outfit as JSON (null: nothing worn).
                 seed INTEGER NOT NULL,
                 stage TEXT NOT NULL,
                 outfit TEXT,
                 PRIMARY KEY (place, message)
             );
             CREATE TRIGGER IF NOT EXISTS room_messages_sticker_gone AFTER DELETE ON room_messages BEGIN
                 DELETE FROM message_stickers WHERE place = 'room' AND message = OLD.id;
             END;
             CREATE TRIGGER IF NOT EXISTS messages_sticker_gone AFTER DELETE ON messages BEGIN
                 DELETE FROM message_stickers WHERE place = 'dm' AND message = OLD.id;
             END;
             CREATE TRIGGER IF NOT EXISTS group_messages_sticker_gone AFTER DELETE ON group_messages BEGIN
                 DELETE FROM message_stickers WHERE place = 'group' AND message = OLD.id;
             END;",
        )?;
        let has_evo = self.db.prepare("SELECT 1 FROM pragma_table_info('message_stickers') WHERE name = 'evo'")?.exists([])?;
        if !has_evo {
            self.db.execute("ALTER TABLE message_stickers ADD COLUMN evo INTEGER NOT NULL DEFAULT 0", [])?;
        }
        Ok(())
    }

    /// Checks `account` may send the sticker `mood` now: it's in the pack,
    /// they own the pack and they have an Orien. Gives the sticker, with
    /// their Orien as it is now.
    pub fn sticker_check(&self, account: i64, mood: &str) -> Result<Sticker> {
        let Some((mood, _)) = MOODS.iter().find(|(id, _)| *id == mood) else { bail!(NO_MOOD) };
        if !self.shop_owns(account, PACK)? {
            bail!(NO_PACK);
        }
        let Some(pet) = self.pet(account)? else { bail!(NO_ORIEN) };
        let evo = match pet.account {
            Some(id) => self.pet_evo(id)?,
            None => 0,
        };
        Ok(Sticker { mood, seed: pet.seed, stage: crate::pets::stage(pet.fed_days).0, evo, outfit: self.outfit(account)? })
    }

    /// Keeps the sticker sent as `message`.
    pub(crate) fn sticker_keep(&self, place: Spot, message: i64, sticker: &Sticker) -> Result<()> {
        let outfit = (!sticker.outfit.is_null()).then(|| sticker.outfit.to_string());
        self.db.execute(
            "INSERT OR REPLACE INTO message_stickers (place, message, mood, seed, stage, evo, outfit) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![place.name(), message, sticker.mood, sticker.seed, sticker.stage, sticker.evo, outfit],
        )?;
        Ok(())
    }

    /// The sticker `message` is, as the apps read it, or None.
    pub(crate) fn sticker_of(&self, place: Spot, message: i64) -> Result<Option<Value>> {
        let found: Option<(String, i64, String, u8, Option<String>)> = self
            .db
            .prepare_cached("SELECT mood, seed, stage, evo, outfit FROM message_stickers WHERE place = ?1 AND message = ?2")?
            .query_row(params![place.name(), message], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)))
            .optional()?;
        Ok(found.map(|(mood, seed, stage, evo, outfit)| {
            let outfit = outfit.and_then(|o| serde_json::from_str(&o).ok()).unwrap_or(Value::Null);
            json!({ "pack": "orien", "mood": mood, "seed": seed, "stage": stage, "evo": evo, "outfit": outfit })
        }))
    }

    /// Whether `message` is a sticker.
    pub(crate) fn is_sticker(&self, place: Spot, message: i64) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM message_stickers WHERE place = ?1 AND message = ?2)",
            params![place.name(), message],
            |row| row.get(0),
        )?)
    }

    /// Forgets the sticker of a message deleted or taken down.
    pub(crate) fn sticker_drop(&self, place: Spot, message: i64) -> Result<()> {
        self.db.execute("DELETE FROM message_stickers WHERE place = ?1 AND message = ?2", params![place.name(), message])?;
        Ok(())
    }

    /// Puts `sticker` on each message of a list that is one (found by its
    /// `id`), leaving the rest as they are. Deleted messages never carry one.
    pub(crate) fn stickers_attach(&self, place: Spot, messages: &mut [Value]) -> Result<()> {
        for message in messages {
            if message["kind"] == "deleted" || message["removed"] == true {
                continue;
            }
            if let Some(id) = message["id"].as_i64()
                && let Some(sticker) = self.sticker_of(place, id)?
            {
                message["sticker"] = sticker;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// Someone who can talk in the group chat (a verified wallet).
    fn person(store: &Store, name: &str) -> i64 {
        let id = store.create_account_with_email(name, &format!("{name}@example.com")).unwrap().id;
        store.verified_wallet_for_tests(id, &format!("{:0>64}", hex::encode(name))).unwrap();
        id
    }

    /// Gives `owner` an Orien fed 40 days (a Regular), drawn from seed 123.
    fn adopt(store: &Store, owner: i64) {
        store
            .db
            .execute(
                "INSERT INTO pets (owner, seed, traits, likes, hatched, meals, fed_days, fed_day, fed_at) VALUES (?1, 123, '[]', '[]', 0, 0, 40, 0, 0)",
                [owner],
            )
            .unwrap();
    }

    fn own(store: &Store, account: i64, item: &str) {
        store
            .db
            .execute("INSERT INTO shop_owned (account, item, giver, price, at) VALUES (?1, ?2, ?1, 0, 0)", params![account, item])
            .unwrap();
    }

    /// Maya has the pack and a Regular Orien in a crown; Sam has an Orien
    /// but no pack; Ana has the pack but no Orien.
    fn people() -> (Store, i64, i64, i64) {
        let store = Store::in_memory().unwrap();
        let (maya, sam, ana) = (person(&store, "Maya"), person(&store, "Sam"), person(&store, "Ana"));
        adopt(&store, maya);
        adopt(&store, sam);
        own(&store, maya, PACK);
        own(&store, ana, PACK);
        own(&store, maya, "hat-crown");
        store.shop_wear(maya, "hat", Some("hat-crown")).unwrap();
        (store, maya, sam, ana)
    }

    fn refused<T>(result: Result<T>) -> String {
        match result {
            Ok(_) => panic!("sent, though it should have been refused"),
            Err(error) => error.to_string(),
        }
    }

    #[test]
    fn eight_moods_each_with_its_words() {
        let ids: Vec<&str> = MOODS.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, ["happy", "love", "haha", "sad", "angry", "wow", "sleepy", "cool"]);
        assert_eq!(words("love").as_deref(), Some("🥰 Orien sticker"));
        assert_eq!(words("cool").as_deref(), Some("😎 Orien sticker"));
        assert_eq!(words("dance"), None);
        assert!(alone("", &[], false).is_ok());
        assert_eq!(refused(alone("hi", &[], false)), ALONE);
        assert_eq!(refused(alone("", &["x.jpg".into()], false)), ALONE);
        assert_eq!(refused(alone("", &[], true)), ALONE);
    }

    #[test]
    fn the_checks_say_what_is_missing() {
        let (store, maya, sam, ana) = people();
        assert_eq!(refused(store.sticker_check(maya, "dance")), NO_MOOD);
        assert_eq!(refused(store.sticker_check(sam, "love")), NO_PACK);
        assert_eq!(refused(store.sticker_check(ana, "love")), NO_ORIEN);
        let sticker = store.sticker_check(maya, "love").unwrap();
        assert_eq!(
            sticker.json(),
            json!({ "pack": "orien", "mood": "love", "seed": 123, "stage": "Regular", "evo": 0, "outfit": { "hat": "hat-crown" } })
        );
    }

    #[test]
    fn in_the_group_chat_a_sticker_is_its_words_with_the_orien_as_it_was() {
        let (store, maya, sam, ana) = people();
        assert_eq!(refused(store.room_send_sticker(sam, "love", None)), NO_PACK);
        assert_eq!(refused(store.room_send_sticker(ana, "love", None)), NO_ORIEN);
        assert_eq!(refused(store.room_send_sticker(maya, "dance", None)), NO_MOOD);
        let hello = store.room_send(sam, "hello", &[], None, None).unwrap();
        let id = store.room_send_sticker(maya, "love", Some(hello)).unwrap().id;
        // Taking the crown off later doesn't change a sticker sent.
        store.shop_wear(maya, "hat", None).unwrap();
        let page = store.room_page(Some(sam), &crate::room::RoomAsk::default()).unwrap();
        let messages = page["messages"].as_array().unwrap();
        let sent = messages.iter().find(|m| m["id"] == id).unwrap();
        assert_eq!(sent["body"], "🥰 Orien sticker");
        assert_eq!(sent["reply_to"]["id"], hello);
        assert_eq!(
            sent["sticker"],
            json!({ "pack": "orien", "mood": "love", "seed": 123, "stage": "Regular", "evo": 0, "outfit": { "hat": "hat-crown" } })
        );
        assert_eq!(messages.iter().find(|m| m["id"] == hello).unwrap()["sticker"], Value::Null);
        // Never edited; deleted like any message, sticker and all.
        assert_eq!(refused(store.room_check_edit(maya, id, "changed")), NO_EDIT);
        assert!(store.room_check_edit(sam, hello, "hello all").is_ok());
        assert!(store.room_remove_own(maya, id).unwrap());
        assert!(!store.is_sticker(Spot::Room, id).unwrap());
        let page = store.room_page(Some(sam), &crate::room::RoomAsk::default()).unwrap();
        assert!(page["messages"].as_array().unwrap().iter().all(|m| m["id"] != id));
    }

    #[test]
    fn in_direct_messages_a_sticker_is_a_text_message_with_its_sticker() {
        let (store, maya, sam, ana) = people();
        let chat = store.direct_conversation(maya, "Sam").unwrap();
        assert_eq!(refused(store.send_sticker(chat, sam, "haha", None)), NO_PACK);
        let (sent, _) = store.send_sticker(chat, maya, "haha", None).unwrap();
        assert_eq!((sent.kind.as_str(), sent.body.as_str()), ("text", "😂 Orien sticker"));
        assert_eq!(sent.sticker.as_ref().unwrap()["mood"], "haha");
        let (conversation, messages) = store.read(chat, sam).unwrap();
        let read = serde_json::to_value(&messages[0]).unwrap();
        assert_eq!(read["sticker"], json!({ "pack": "orien", "mood": "haha", "seed": 123, "stage": "Regular", "evo": 0, "outfit": { "hat": "hat-crown" } }));
        assert_eq!(read["body"], "😂 Orien sticker");
        assert_eq!(conversation.last.unwrap().body, "😂 Orien sticker");
        assert_eq!(store.conversations(sam).unwrap()[0].last.as_ref().unwrap().sticker.as_ref().unwrap()["mood"], "haha");
        // Words carry none.
        let (words, _) = store.send(chat, sam, "lol", Some(sent.id)).unwrap();
        let (_, messages) = store.read(chat, maya).unwrap();
        let answer = serde_json::to_value(messages.iter().find(|m| m.id == words.id).unwrap()).unwrap();
        assert!(answer.get("sticker").is_none());
        assert_eq!(answer["reply_to"]["body"], "😂 Orien sticker");
        // Never edited; deleted like any message, and then it's no sticker.
        assert_eq!(refused(store.check_edit(chat, maya, sent.id, "changed")), NO_EDIT);
        store.delete_message(chat, maya, sent.id).unwrap();
        let (_, messages) = store.read(chat, sam).unwrap();
        assert_eq!((messages[0].kind.as_str(), messages[0].sticker.is_none()), ("deleted", true));
        // Someone with the pack but no Orien has nothing to send.
        let other = store.direct_conversation(ana, "Maya").unwrap();
        assert_eq!(refused(store.send_sticker(other, ana, "wow", None)), NO_ORIEN);
    }

    #[test]
    fn in_groups_a_sticker_is_a_text_message_with_its_sticker() {
        let (store, maya, sam, ana) = people();
        let group = store.create_group(maya, "Night shift", &["Sam".into(), "Ana".into()]).unwrap();
        assert_eq!(refused(store.group_send_sticker(group, sam, "cool", None)), NO_PACK);
        assert_eq!(refused(store.group_send_sticker(group, ana, "cool", None)), NO_ORIEN);
        let (hi, _) = store.group_send(group, sam, "hi", None, &[], None, None).unwrap();
        let (id, others, words) = store.group_send_sticker(group, maya, "cool", Some(hi)).unwrap();
        assert_eq!((others.len(), words.as_str()), (2, "😎 Orien sticker"));
        let page = store.group_page(group, sam, None, true).unwrap();
        let messages = page["messages"].as_array().unwrap();
        let sent = messages.iter().find(|m| m["id"] == id).unwrap();
        assert_eq!((sent["kind"].as_str(), sent["body"].as_str()), (Some("text"), Some("😎 Orien sticker")));
        assert_eq!(sent["reply_to"]["id"], hi);
        assert_eq!(sent["sticker"]["mood"], "cool");
        assert_eq!(sent["sticker"]["outfit"], json!({ "hat": "hat-crown" }));
        assert!(messages.iter().find(|m| m["id"] == hi).unwrap().get("sticker").is_none());
        assert_eq!(store.groups_of(ana).unwrap()[0]["last"]["sticker"]["mood"], "cool");
        assert_eq!(refused(store.group_check_edit(group, maya, id, "changed")), NO_EDIT);
        store.group_delete(group, maya, id).unwrap();
        let page = store.group_page(group, sam, None, true).unwrap();
        let gone = page["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap().clone();
        assert_eq!(gone["kind"], "deleted");
        assert!(gone.get("sticker").is_none());
    }

    #[test]
    fn the_free_accounts_send_them_without_buying() {
        let store = Store::in_memory().unwrap();
        let cypher = person(&store, "cyph3r");
        let sam = person(&store, "Sam");
        assert_eq!(refused(store.room_send_sticker(cypher, "wow", None)), NO_ORIEN, "an Orien still");
        adopt(&store, cypher);
        let id = store.room_send_sticker(cypher, "wow", None).unwrap().id;
        let page = store.room_page(Some(sam), &crate::room::RoomAsk::default()).unwrap();
        let sent = page["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap().clone();
        assert_eq!(sent["sticker"], json!({ "pack": "orien", "mood": "wow", "seed": 123, "stage": "Regular", "evo": 0, "outfit": null }));
        assert_eq!(sent["body"], "😮 Orien sticker");
    }

    #[test]
    fn a_message_gone_for_good_takes_its_sticker() {
        let (store, maya, _, _) = people();
        let id = store.room_send_sticker(maya, "sad", None).unwrap().id;
        assert!(store.is_sticker(Spot::Room, id).unwrap());
        store.db.execute("DELETE FROM room_messages WHERE id = ?1", [id]).unwrap();
        assert!(!store.is_sticker(Spot::Room, id).unwrap(), "so a new message with its id isn't one");
    }

    #[test]
    fn sent_sticker_snapshots_evolution_form() {
        let (store, maya, sam, _) = people();
        let pet_id = store.create_account("maya_pet", "maya_pet").unwrap().id;
        store.db.execute("UPDATE pets SET account = ?2 WHERE owner = ?1", params![maya, pet_id]).unwrap();
        store.db.execute("INSERT INTO pet_battle_xp (account, xp) VALUES (?1, 1200)", [pet_id]).unwrap();
        let id = store.room_send_sticker(maya, "cool", None).unwrap().id;
        // Evolving further later doesn't change the sticker already sent.
        store.db.execute("UPDATE pet_battle_xp SET xp = 2400 WHERE account = ?1", [pet_id]).unwrap();
        let page = store.room_page(Some(sam), &crate::room::RoomAsk::default()).unwrap();
        let sent = page["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap();
        assert_eq!(sent["sticker"]["evo"], 1);
        assert_eq!(store.sticker_check(maya, "cool").unwrap().evo, 2);
    }
}
