//! Messages between two accounts. A conversation is either about a listing
//! (one buyer and one listing) or direct (two people, no listing; one per
//! pair, stored with the lower account id as `buyer`).

use crate::stickers::Spot;
use crate::store::{Store, clean_text, now};
use crate::supers::{Place, Reacted};
use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

pub const MAX_MESSAGE: usize = 2000;
/// New conversations one account may start in a day.
pub const NEW_CONVERSATIONS_A_DAY: i64 = 10;
/// Messages one account may send in a day.
pub const MESSAGES_A_DAY: i64 = 300;
/// A GIF message's text, for previews, alerts and apps that don't show GIFs yet.
pub const GIF_BODY: &str = "GIF";
/// A photo message's text, for previews, alerts and apps that don't show
/// photos in messages yet.
pub const PHOTO_BODY: &str = "Photo";
/// What a message deleted for everyone says, to apps that don't know.
pub const DELETED_BODY: &str = "This message was deleted";
/// Photos one message may carry.
pub const MAX_PICTURES: usize = 4;
/// How much of an answered message is quoted.
const QUOTE: usize = 120;

const DAY: u64 = 24 * 3600;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Message {
    pub id: i64,
    pub sender: i64,
    pub body: String,
    /// "text", "request" (the seller asks to be paid `amount`) or "paid" (the
    /// buyer says they paid `amount`).
    pub kind: String,
    pub amount: Option<u64>,
    pub created: u64,
    /// A red envelope's card (kind "envelope"), as the reader sees it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub envelope: Option<serde_json::Value>,
    /// A GIF from KLIPY (kind "gif"): its id, url, preview and size. The
    /// body says "GIF", so older apps and previews still read sensibly.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gif: Option<serde_json::Value>,
    /// The message this one answers, quoted: its id, who wrote it and the
    /// start of its words. Older apps leave it out and show the answer's
    /// own words, which still read on their own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<serde_json::Value>,
    /// Emoji reactions, as the group chat has them: emoji, count, whether
    /// the reader left it (`me`), and who did (`names`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<serde_json::Value>,
    /// Photos (kind "photo"), in order: name, width and height. The body
    /// says "Photo", so older apps and previews still read sensibly.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<serde_json::Value>,
    /// When the sender last changed its words, if they did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edited: Option<u64>,
    /// The send effect the sender picked from the Rays shop (an item id,
    /// "send-confetti"), played for everyone as the message lands.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effect: Option<String>,
    /// A sticker of the sender's own Orien (stickers.rs): its pack, mood,
    /// and the Orien's seed, level and outfit when it was sent. The message
    /// is an ordinary text one whose words say what it is, so older apps
    /// and previews still read sensibly.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sticker: Option<serde_json::Value>,
}

/// What kind of message, with its amount.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Request(u64),
    Paid(u64),
    /// A red envelope holding `amount`.
    Envelope(u64),
    /// A GIF from KLIPY, kept beside the message.
    Gif,
    /// Photos, kept beside the message.
    Photo,
}

impl Kind {
    fn parts(self) -> (&'static str, Option<u64>) {
        match self {
            Kind::Text => ("text", None),
            Kind::Request(amount) => ("request", Some(amount)),
            Kind::Paid(amount) => ("paid", Some(amount)),
            Kind::Envelope(amount) => ("envelope", Some(amount)),
            Kind::Gif => ("gif", None),
            Kind::Photo => ("photo", None),
        }
    }
}

/// A conversation as one side sees it. The listing fields are null in a
/// direct conversation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Conversation {
    pub id: i64,
    pub listing: Option<i64>,
    pub listing_title: Option<String>,
    pub price: Option<u64>,
    pub unit: Option<String>,
    /// The seller's verified wallet, where payments go.
    pub pay_to: Option<String>,
    /// The other side: who this account is talking to.
    pub with: i64,
    pub with_name: String,
    pub with_picture: Option<String>,
    /// What the other side wears from the Rays shop (null: nothing).
    pub with_look: serde_json::Value,
    /// Whether this account is the buyer (always false in a direct conversation).
    pub buying: bool,
    pub last: Option<Message>,
    pub unread: bool,
    pub updated: u64,
    /// Whether this account has blocked the other side.
    pub blocked: bool,
}

/// What a sender's message needs to reach the other side by email.
pub struct Notice {
    pub to_email: String,
    pub from_name: String,
    /// None in a direct conversation.
    pub listing_title: Option<String>,
    pub conversation: i64,
}

impl Store {
    /// The other side of a conversation from `sender`, and `sender`'s name.
    pub fn other_side(&self, conversation: i64, sender: i64) -> Result<Option<(i64, String)>> {
        Ok(self
            .db
            .query_row(
                "SELECT CASE WHEN c.buyer = ?2 THEN c.seller ELSE c.buyer END, s.name
                 FROM conversations c JOIN accounts s ON s.id = ?2 WHERE c.id = ?1",
                params![conversation, sender],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?)
    }

    /// A message text tidied, or why it cannot be sent.
    pub fn message_text(text: &str) -> Result<String> {
        let body = clean_text(text);
        if body.is_empty() {
            bail!("write a message first");
        }
        if body.chars().count() > MAX_MESSAGE {
            bail!("a message is at most {MAX_MESSAGE} characters");
        }
        Ok(body)
    }

    fn sent_today(&self, account: i64) -> Result<i64> {
        Ok(self.db.query_row(
            "SELECT COUNT(*) FROM messages WHERE sender = ?1 AND created > ?2",
            params![account, now().saturating_sub(DAY)],
            |row| row.get(0),
        )?)
    }

    /// Blocks or unblocks a person for `blocker`, everywhere: no new
    /// conversations or messages either way, and their listings hidden.
    pub fn block_account(&self, blocker: i64, blocked: i64, block: bool) -> Result<()> {
        if blocker == blocked {
            bail!("you cannot block yourself");
        }
        if self.account(blocked)?.is_none() {
            bail!("there is no such person");
        }
        if block {
            self.db.execute("INSERT OR IGNORE INTO blocks (blocker, blocked, at) VALUES (?1, ?2, ?3)", params![blocker, blocked, now()])?;
        } else {
            self.db.execute("DELETE FROM blocks WHERE blocker = ?1 AND blocked = ?2", params![blocker, blocked])?;
        }
        Ok(())
    }

    /// Why `from` may not write to `to`, if they may not.
    pub fn block_between(&self, from: i64, to: i64) -> Result<Option<&'static str>> {
        Ok(if self.blocked_by(to, from)? {
            Some("this person is not taking messages from you")
        } else if self.blocked_by(from, to)? {
            Some("you have blocked this person; unblock them to write")
        } else {
            None
        })
    }

    /// Whether either of two accounts has blocked the other: then each is
    /// gone for the other.
    pub fn blocked_either(&self, one: i64, other: i64) -> Result<bool> {
        Ok(self.blocked_by(one, other)? || self.blocked_by(other, one)?)
    }

    /// The people `account` has blocked, most recently blocked first.
    pub fn blocked_list(&self, account: i64) -> Result<Vec<serde_json::Value>> {
        let mut statement = self.db.prepare(
            "SELECT a.id, a.name, a.picture, b.at FROM blocks b JOIN accounts a ON a.id = b.blocked
             WHERE b.blocker = ?1 ORDER BY b.at DESC, b.rowid DESC",
        )?;
        let rows = statement.query_map([account], |row| {
            Ok(serde_json::json!({
                "id": row.get::<_, i64>(0)?,
                "name": row.get::<_, String>(1)?,
                "picture": row.get::<_, Option<String>>(2)?,
                "blocked_at": row.get::<_, i64>(3)?,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn blocked_by(&self, blocker: i64, blocked: i64) -> Result<bool> {
        Ok(self
            .db
            .query_row("SELECT 1 FROM blocks WHERE blocker = ?1 AND blocked = ?2", params![blocker, blocked], |_| Ok(()))
            .optional()?
            .is_some())
    }

    /// The conversation `buyer` has about `listing`, started if need be.
    pub fn conversation_about(&self, buyer: i64, listing: i64) -> Result<i64> {
        let found: Option<(i64, bool)> = self
            .db
            .query_row("SELECT seller, open FROM listings WHERE id = ?1", [listing], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()?;
        let Some((seller, open)) = found else { bail!("there is no such listing") };
        if seller == buyer {
            bail!("this is your own listing");
        }
        let existing: Option<i64> = self
            .db
            .query_row("SELECT id FROM conversations WHERE listing = ?1 AND buyer = ?2", params![listing, buyer], |row| {
                row.get(0)
            })
            .optional()?;
        if let Some(id) = existing {
            return Ok(id);
        }
        if !open {
            bail!("this listing is closed");
        }
        self.may_start(buyer)?;
        let at = now();
        self.db.execute(
            "INSERT INTO conversations (listing, buyer, seller, created, updated, starter) VALUES (?1, ?2, ?3, ?4, ?4, ?2)",
            params![listing, buyer, seller, at],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    /// The direct conversation between `from` and the account named `to`,
    /// started if need be. Anyone signed in may write to anyone, as about a
    /// listing; blocks, suspensions and the daily limits still apply.
    pub fn direct_conversation(&self, from: i64, to: &str) -> Result<i64> {
        let Some(to) = self.account_by_name(to)? else { bail!("there is no such person") };
        if to == from {
            bail!("you cannot message yourself");
        }
        if self.is_suspended(to)? {
            bail!("this account is suspended");
        }
        if let Some(why) = self.block_between(from, to)? {
            bail!(why);
        }
        if let Some(id) = self.direct_between(from, to)? {
            return Ok(id);
        }
        if let Some(why) = self.new_messages_refused(from, to)? {
            bail!(why);
        }
        self.may_start(from)?;
        let (a, b) = (from.min(to), from.max(to));
        let at = now();
        self.db.execute(
            "INSERT INTO conversations (listing, buyer, seller, created, updated, starter) VALUES (NULL, ?1, ?2, ?3, ?3, ?4)",
            params![a, b, at, from],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    /// Writes to `to` as Orien (the bot's account), about their own account:
    /// something of theirs that Orien changed. It gets through whatever they
    /// chose about messages, and shows as unread in every version of the app.
    pub(crate) fn message_from_orien(&self, to: i64, body: &str) -> Result<()> {
        self.write_from_orien(to, &[], (0, 0), body)
    }

    /// The same with `pictures`, already saved and each of this size, in a
    /// message of their own before the words.
    pub(crate) fn photos_from_orien(&self, to: i64, pictures: &[String], size: (u32, u32), body: &str) -> Result<()> {
        if pictures.is_empty() || pictures.len() > MAX_PICTURES {
            bail!("a message has 1 to {MAX_PICTURES} photos");
        }
        self.write_from_orien(to, pictures, size, body)
    }

    fn write_from_orien(&self, to: i64, pictures: &[String], size: (u32, u32), body: &str) -> Result<()> {
        if self.account(to)?.is_none() {
            return Ok(());
        }
        let from = self.room_bot_make()?;
        let at = now();
        let conversation = match self.direct_between(from, to)? {
            Some(id) => id,
            None => {
                self.db.execute(
                    "INSERT INTO conversations (listing, buyer, seller, created, updated, starter) VALUES (NULL, ?1, ?2, ?3, ?3, ?4)",
                    params![from.min(to), from.max(to), at, from],
                )?;
                self.db.last_insert_rowid()
            }
        };
        let write = |body: &str, kind: Kind| {
            self.db.execute(
                "INSERT INTO messages (conversation, sender, body, kind, amount, created) VALUES (?1, ?2, ?3, ?4, NULL, ?5)",
                params![conversation, from, body, kind.parts().0, at],
            )
        };
        if !pictures.is_empty() {
            write(PHOTO_BODY, Kind::Photo)?;
            let message = self.db.last_insert_rowid();
            for (position, name) in pictures.iter().enumerate() {
                self.db.execute(
                    "INSERT INTO message_pictures (name, message, position, width, height) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![name, message, position as i64, size.0, size.1],
                )?;
            }
        }
        write(body, Kind::Text)?;
        let id = self.db.last_insert_rowid();
        let read = if from < to { "buyer_read" } else { "seller_read" };
        self.db.execute(&format!("UPDATE conversations SET updated = ?2, {read} = ?3 WHERE id = ?1"), params![conversation, at, id])?;
        Ok(())
    }

    /// The direct conversation two accounts have, if any.
    fn direct_between(&self, one: i64, other: i64) -> Result<Option<i64>> {
        Ok(self
            .db
            .query_row(
                "SELECT id FROM conversations WHERE listing IS NULL AND buyer = ?1 AND seller = ?2",
                params![one.min(other), one.max(other)],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Why `to`'s choice of who may message them keeps `from` from starting
    /// a direct conversation, if it does. "talked" lets in anyone they have
    /// exchanged a message with before, about a listing or not.
    fn new_messages_refused(&self, from: i64, to: i64) -> Result<Option<String>> {
        let (name, choice): (String, String) =
            self.db.query_row("SELECT name, messages_from FROM accounts WHERE id = ?1", [to], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let open = match choice.as_str() {
            "nobody" => false,
            "talked" => self.db.query_row(
                "SELECT EXISTS (SELECT 1 FROM conversations c
                     WHERE ((c.buyer = ?1 AND c.seller = ?2) OR (c.buyer = ?2 AND c.seller = ?1))
                     AND EXISTS (SELECT 1 FROM messages m WHERE m.conversation = c.id))",
                params![from, to],
                |row| row.get(0),
            )?,
            _ => true,
        };
        Ok((!open).then(|| format!("{name} isn't taking new messages")))
    }

    /// Whether `viewer` can write to `to` directly now: in the conversation
    /// they already have, or by starting one. For hiding a Message button.
    pub fn takes_messages(&self, viewer: i64, to: i64) -> Result<bool> {
        if viewer == to || self.is_suspended(to)? || self.block_between(viewer, to)?.is_some() {
            return Ok(false);
        }
        Ok(self.direct_between(viewer, to)?.is_some() || self.new_messages_refused(viewer, to)?.is_none())
    }

    /// Checks `account` may start another conversation today.
    fn may_start(&self, account: i64) -> Result<()> {
        let started: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM conversations WHERE starter = ?1 AND created > ?2",
            params![account, now().saturating_sub(DAY)],
            |row| row.get(0),
        )?;
        if started >= NEW_CONVERSATIONS_A_DAY {
            bail!("you have started {NEW_CONVERSATIONS_A_DAY} conversations today; you can start more tomorrow");
        }
        Ok(())
    }

    /// Whether a conversation is about a listing.
    fn has_listing(&self, conversation: i64) -> Result<bool> {
        Ok(self.db.query_row("SELECT listing IS NOT NULL FROM conversations WHERE id = ?1", [conversation], |row| row.get(0))?)
    }

    /// The two sides of a conversation, if `account` is one of them.
    pub(crate) fn sides(&self, conversation: i64, account: i64) -> Result<(i64, i64)> {
        let sides: Option<(i64, i64)> = self
            .db
            .query_row("SELECT buyer, seller FROM conversations WHERE id = ?1", [conversation], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()?;
        match sides {
            Some((buyer, seller)) if account == buyer || account == seller => Ok((buyer, seller)),
            _ => bail!("there is no such conversation of yours"),
        }
    }

    /// Checks `sender` may send in this conversation now.
    pub fn may_send(&self, conversation: i64, sender: i64) -> Result<()> {
        let (buyer, seller) = self.sides(conversation, sender)?;
        let other = if sender == buyer { seller } else { buyer };
        if self.blocked_by(other, sender)? {
            bail!("this person is not taking messages from you");
        }
        if self.blocked_by(sender, other)? {
            bail!("you have blocked this person; unblock them to write");
        }
        if self.sent_today(sender)? >= MESSAGES_A_DAY {
            bail!("you have sent {MESSAGES_A_DAY} messages today; you can send more tomorrow");
        }
        Ok(())
    }

    /// Adds a message, already checked by `may_send` and screened. Returns
    /// the email to send the other side, if they should be told.
    pub fn send(&self, conversation: i64, sender: i64, body: &str, reply_to: Option<i64>) -> Result<(Message, Option<Notice>)> {
        self.send_text(conversation, sender, body, reply_to, None)
    }

    /// Adds words as `send` does, with a send effect the sender owns if
    /// they picked one (see `Store::send_effect`).
    pub fn send_text(&self, conversation: i64, sender: i64, body: &str, reply_to: Option<i64>, effect: Option<&str>) -> Result<(Message, Option<Notice>)> {
        let body = Store::message_text(body)?;
        self.check_reply(conversation, sender, reply_to)?;
        let (mut message, notice) = self.post_message(conversation, sender, &body, Kind::Text, effect)?;
        self.keep_reply(&mut message, reply_to)?;
        Ok((message, notice))
    }

    /// Sends the sticker `mood` of `sender`'s own Orien, as a text message of
    /// its words with the sticker kept beside it (stickers.rs). The same
    /// checks hold as for words; the words are always the same, so there is
    /// nothing to screen.
    pub fn send_sticker(&self, conversation: i64, sender: i64, mood: &str, reply_to: Option<i64>) -> Result<(Message, Option<Notice>)> {
        let sticker = self.sticker_check(sender, mood)?;
        self.check_reply(conversation, sender, reply_to)?;
        let (mut message, notice) = self.post_message(conversation, sender, &sticker.words(), Kind::Text, None)?;
        self.keep_reply(&mut message, reply_to)?;
        self.sticker_keep(Spot::Dm, message.id, &sticker)?;
        message.sticker = Some(sticker.json());
        Ok((message, notice))
    }

    /// Adds a GIF picked in KLIPY's search, on its own, as a message.
    pub fn send_gif(
        &self,
        conversation: i64,
        sender: i64,
        gif: &crate::community::Gif,
        reply_to: Option<i64>,
        effect: Option<&str>,
    ) -> Result<(Message, Option<Notice>)> {
        gif.checked()?;
        self.check_reply(conversation, sender, reply_to)?;
        let (mut message, notice) = self.post_message(conversation, sender, GIF_BODY, Kind::Gif, effect)?;
        self.keep_reply(&mut message, reply_to)?;
        self.db.execute(
            "INSERT INTO message_gifs (message, gif, url, preview, width, height) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![message.id, gif.id_text(), gif.url, gif.preview, gif.width, gif.height],
        )?;
        message.gif = self.message_gif(message.id)?;
        Ok((message, notice))
    }

    /// Checks photos uploaded first through the Community's photo upload,
    /// before they're sent.
    pub fn check_message_pictures(&self, sender: i64, pictures: &[String]) -> Result<()> {
        if pictures.is_empty() {
            bail!("pick a photo first");
        }
        if pictures.len() > MAX_PICTURES {
            bail!("a message has at most {MAX_PICTURES} photos");
        }
        for name in pictures {
            let mine: bool = self.db.query_row(
                "SELECT COUNT(*) > 0 FROM post_pictures WHERE name = ?1 AND account = ?2 AND post IS NULL",
                params![name, sender],
                |row| row.get(0),
            )?;
            if !mine {
                bail!("a photo on this message wasn't uploaded by you, or is used already");
            }
        }
        Ok(())
    }

    /// Adds photos, uploaded (and screened) already, as one message.
    pub fn send_photos(
        &self,
        conversation: i64,
        sender: i64,
        pictures: &[String],
        reply_to: Option<i64>,
        effect: Option<&str>,
    ) -> Result<(Message, Option<Notice>)> {
        self.check_message_pictures(sender, pictures)?;
        self.check_reply(conversation, sender, reply_to)?;
        let (mut message, notice) = self.post_message(conversation, sender, PHOTO_BODY, Kind::Photo, effect)?;
        self.keep_reply(&mut message, reply_to)?;
        for (position, name) in pictures.iter().enumerate() {
            let (width, height): (i64, i64) =
                self.db.query_row("SELECT width, height FROM post_pictures WHERE name = ?1", [name], |row| Ok((row.get(0)?, row.get(1)?)))?;
            self.db.execute("DELETE FROM post_pictures WHERE name = ?1", [name])?;
            self.db.execute(
                "INSERT INTO message_pictures (name, message, position, width, height) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![name, message.id, position as i64, width, height],
            )?;
        }
        message.pictures = self.message_pictures(message.id)?;
        Ok((message, notice))
    }

    fn message_pictures(&self, message: i64) -> Result<Vec<serde_json::Value>> {
        let mut statement = self.db.prepare_cached("SELECT name, width, height FROM message_pictures WHERE message = ?1 ORDER BY position")?;
        let rows = statement.query_map([message], |row| {
            Ok(serde_json::json!({ "name": row.get::<_, String>(0)?, "width": row.get::<_, i64>(1)?, "height": row.get::<_, i64>(2)? }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The photo files a message holds, for the server to remove once it's deleted.
    pub fn message_picture_names(&self, message: i64) -> Result<Vec<String>> {
        let mut statement = self.db.prepare("SELECT name FROM message_pictures WHERE message = ?1")?;
        Ok(statement.query_map([message], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    /// One of `sender`'s own messages they can still see, with its kind.
    fn own_message(&self, conversation: i64, sender: i64, message: i64) -> Result<String> {
        let (buyer, _) = self.sides(conversation, sender)?;
        let cleared = self.cleared(conversation, sender == buyer)?;
        let kind: Option<String> = self
            .db
            .query_row(
                "SELECT kind FROM messages WHERE id = ?1 AND conversation = ?2 AND sender = ?3 AND id > ?4",
                params![message, conversation, sender, cleared],
                |row| row.get(0),
            )
            .optional()?;
        match kind {
            Some(kind) if kind == "deleted" => bail!("that message is deleted already"),
            Some(kind) => Ok(kind),
            None => bail!("that message isn't yours to change"),
        }
    }

    /// Checks `sender` may change a message of theirs to `body`, before the
    /// new words are screened. Only words can be changed. Gives them tidied.
    pub fn check_edit(&self, conversation: i64, sender: i64, message: i64, body: &str) -> Result<String> {
        let body = Store::message_text(body)?;
        if self.own_message(conversation, sender, message)? != "text" {
            bail!("only words can be edited");
        }
        if self.is_sticker(Spot::Dm, message)? {
            bail!(crate::stickers::NO_EDIT);
        }
        Ok(body)
    }

    /// Changes the words of `sender`'s own message, screened already. Both
    /// sides see the new words, marked edited.
    pub fn edit_message(&self, conversation: i64, sender: i64, message: i64, body: &str) -> Result<Message> {
        let body = self.check_edit(conversation, sender, message, body)?;
        self.db.execute("UPDATE messages SET body = ?2, edited = ?3 WHERE id = ?1", params![message, body, now()])?;
        self.db.execute("DELETE FROM message_links WHERE message = ?1", [message])?;
        self.message_by_id(message, sender)
    }

    /// Deletes `sender`'s own message for both sides: its words, photos, GIF,
    /// reactions and send effect go, and it says it was deleted. Payment
    /// requests, paid notes and red envelopes stay: they're records of money.
    pub fn delete_message(&self, conversation: i64, sender: i64, message: i64) -> Result<()> {
        let kind = self.own_message(conversation, sender, message)?;
        if !["text", "gif", "photo"].contains(&kind.as_str()) {
            bail!("payments and red envelopes can't be deleted");
        }
        self.db.execute(
            "UPDATE messages SET body = ?2, kind = 'deleted', edited = 0, effect = NULL WHERE id = ?1",
            params![message, DELETED_BODY],
        )?;
        for table in ["message_gifs", "message_pictures", "message_reactions", "message_links"] {
            self.db.execute(&format!("DELETE FROM {table} WHERE message = ?1"), [message])?;
        }
        self.sticker_drop(Spot::Dm, message)
    }

    /// One message whole, as `viewer` sees it.
    fn message_by_id(&self, message: i64, viewer: i64) -> Result<Message> {
        let (mut m, target): (Message, Option<i64>) = self.db.query_row(
            "SELECT id, sender, body, kind, amount, created, reply_to, edited, effect FROM messages WHERE id = ?1",
            [message],
            |row| Ok((Store::message_row(row)?, row.get(6)?)),
        )?;
        if let Some(target) = target {
            m.reply_to = self.message_quote(target)?;
        }
        m.reactions = self.message_reactions(m.id, viewer)?;
        m.gif = self.message_gif(m.id)?;
        m.pictures = self.message_pictures(m.id)?;
        if m.kind == "text" {
            m.sticker = self.sticker_of(Spot::Dm, m.id)?;
        }
        Ok(m)
    }

    /// A message from a row of id, sender, body, kind, amount, created, _,
    /// edited, effect.
    fn message_row(row: &rusqlite::Row) -> rusqlite::Result<Message> {
        let edited: i64 = row.get(7)?;
        Ok(Message {
            id: row.get(0)?,
            sender: row.get(1)?,
            body: row.get(2)?,
            kind: row.get(3)?,
            amount: row.get::<_, Option<i64>>(4)?.map(|a| a as u64),
            created: row.get(5)?,
            envelope: None,
            gif: None,
            reply_to: None,
            reactions: Vec::new(),
            pictures: Vec::new(),
            edited: (edited > 0).then_some(edited as u64),
            effect: row.get(8)?,
            sticker: None,
        })
    }

    /// Whether `sender` may answer `reply_to`: a message of this
    /// conversation that they can still see (not from before they deleted it).
    pub fn check_reply(&self, conversation: i64, sender: i64, reply_to: Option<i64>) -> Result<()> {
        let Some(target) = reply_to else { return Ok(()) };
        let (buyer, _) = self.sides(conversation, sender)?;
        let cleared = self.cleared(conversation, sender == buyer)?;
        let there: bool = self.db.query_row(
            "SELECT COUNT(*) > 0 FROM messages WHERE id = ?1 AND conversation = ?2 AND id > ?3 AND kind != 'deleted'",
            params![target, conversation, cleared],
            |row| row.get(0),
        )?;
        if !there {
            bail!("that message is gone");
        }
        Ok(())
    }

    fn keep_reply(&self, message: &mut Message, reply_to: Option<i64>) -> Result<()> {
        if let Some(target) = reply_to {
            self.db.execute("UPDATE messages SET reply_to = ?2 WHERE id = ?1", params![message.id, target])?;
            message.reply_to = self.message_quote(target)?;
        }
        Ok(())
    }

    /// The start of an answered message, as the group chat quotes one.
    fn message_quote(&self, target: i64) -> Result<Option<serde_json::Value>> {
        let found: Option<(String, String, String)> = self
            .db
            .query_row(
                "SELECT a.name, m.body, m.kind FROM messages m JOIN accounts a ON a.id = m.sender WHERE m.id = ?1",
                [target],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((name, body, kind)) = found else { return Ok(None) };
        let words: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut short: String = words.chars().take(QUOTE).collect();
        if short.chars().count() < words.chars().count() {
            short.push('…');
        }
        Ok(Some(serde_json::json!({ "id": target, "author_name": name, "body": short, "kind": kind })))
    }

    /// Adds `emoji` from `account` to a message of their conversation, or
    /// takes it back. Gives whether it is on, and who wrote the message.
    pub fn message_react(&self, conversation: i64, account: i64, message: i64, emoji: &str) -> Result<(bool, i64)> {
        let (reacted, sender) = self.message_reaction(conversation, account, message, emoji, false)?;
        Ok((reacted.on(), sender))
    }

    /// As `message_react`, or with `super_` a super reaction (supers.rs).
    pub fn message_reaction(&self, conversation: i64, account: i64, message: i64, emoji: &str, super_: bool) -> Result<(Reacted, i64)> {
        if !crate::community::is_reaction(emoji) {
            bail!("that reaction isn't an emoji");
        }
        let (buyer, seller) = self.sides(conversation, account)?;
        let other = if account == buyer { seller } else { buyer };
        let cleared = self.cleared(conversation, account == buyer)?;
        let sender: Option<i64> = self
            .db
            .query_row(
                "SELECT sender FROM messages WHERE id = ?1 AND conversation = ?2 AND id > ?3 AND kind != 'deleted'",
                params![message, conversation, cleared],
                |row| row.get(0),
            )
            .optional()?;
        let Some(sender) = sender else { bail!("that message is gone") };
        if self.blocked_either(account, other)? {
            bail!("you can't react in this conversation while one of you has blocked the other");
        }
        Ok((self.reaction(Place::Dm, message, account, emoji, super_)?, sender))
    }

    /// A message's reactions as `viewer` sees them, first left first.
    fn message_reactions(&self, message: i64, viewer: i64) -> Result<Vec<serde_json::Value>> {
        let mut statement = self.db.prepare_cached(
            "SELECT r.emoji, r.account, a.name FROM message_reactions r JOIN accounts a ON a.id = r.account
             WHERE r.message = ?1 ORDER BY r.rowid",
        )?;
        let rows = statement.query_map([message], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?)))?;
        let mut out: Vec<serde_json::Value> = Vec::new();
        for row in rows {
            let (emoji, account, name) = row?;
            let i = match out.iter().position(|r| r["emoji"] == emoji.as_str()) {
                Some(i) => i,
                None => {
                    out.push(serde_json::json!({ "emoji": emoji, "count": 0, "me": false, "names": [] }));
                    out.len() - 1
                }
            };
            let r = &mut out[i];
            r["count"] = serde_json::json!(r["count"].as_i64().unwrap_or(0) + 1);
            if account == viewer {
                r["me"] = serde_json::json!(true);
            }
            if let Some(names) = r["names"].as_array_mut() {
                names.push(serde_json::json!(name));
            }
        }
        self.mark_supers(Place::Dm, message, viewer, &mut out)?;
        Ok(out)
    }

    fn message_gif(&self, message: i64) -> Result<Option<serde_json::Value>> {
        Ok(self
            .db
            .query_row("SELECT gif, url, preview, width, height FROM message_gifs WHERE message = ?1", [message], |row| {
                Ok(serde_json::json!({
                    "id": row.get::<_, String>(0)?,
                    "url": row.get::<_, String>(1)?,
                    "preview": row.get::<_, String>(2)?,
                    "width": row.get::<_, i64>(3)?,
                    "height": row.get::<_, i64>(4)?,
                }))
            })
            .optional()?)
    }

    /// The seller asks the buyer to pay `amount`.
    pub fn request_payment(&self, conversation: i64, seller: i64, amount: u64) -> Result<(Message, Option<Notice>)> {
        let (_, s) = self.sides(conversation, seller)?;
        if !self.has_listing(conversation)? {
            bail!("payment requests are for conversations about a listing");
        }
        if s != seller {
            bail!("only the seller asks for payment");
        }
        if amount == 0 {
            bail!("ask for more than nothing");
        }
        let body = format!("Payment request: {} ORN", crate::store::orn(amount));
        self.post_message(conversation, seller, &body, Kind::Request(amount), None)
    }

    /// The buyer says they have paid what the seller asked.
    pub fn mark_paid(&self, conversation: i64, buyer: i64, request: i64) -> Result<(Message, Option<Notice>)> {
        let (b, _) = self.sides(conversation, buyer)?;
        if !self.has_listing(conversation)? {
            bail!("payment requests are for conversations about a listing");
        }
        if b != buyer {
            bail!("only the buyer pays");
        }
        let amount: Option<Option<i64>> = self
            .db
            .query_row(
                "SELECT amount FROM messages WHERE id = ?1 AND conversation = ?2 AND kind = 'request'",
                params![request, conversation],
                |row| row.get(0),
            )
            .optional()?;
        let Some(Some(amount)) = amount else { bail!("there is no such payment request") };
        let body = format!("Paid {} ORN", crate::store::orn(amount as u64));
        self.post_message(conversation, buyer, &body, Kind::Paid(amount as u64), None)
    }

    /// A red envelope's message in a direct conversation; gives its id.
    pub(crate) fn post_envelope_message(&self, conversation: i64, sender: i64, body: &str, total: u64) -> Result<i64> {
        Ok(self.post_message(conversation, sender, body, Kind::Envelope(total), None)?.0.id)
    }

    /// Posts a message, with the send effect `effect` if the sender owns it:
    /// checked before anything is written.
    fn post_message(&self, conversation: i64, sender: i64, body: &str, kind: Kind, effect: Option<&str>) -> Result<(Message, Option<Notice>)> {
        self.may_send(conversation, sender)?;
        let effect = self.send_effect(sender, effect)?;
        let (buyer, _) = self.sides(conversation, sender)?;
        let at = now();
        let (kind_name, amount) = kind.parts();
        self.db.execute(
            "INSERT INTO messages (conversation, sender, body, kind, amount, created, effect) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![conversation, sender, body, kind_name, amount.map(|a| a as i64), at, effect],
        )?;
        let id = self.db.last_insert_rowid();
        // The sender has read their own message.
        let (read, other_told, other) = if sender == buyer {
            ("buyer_read", "seller_told", "seller")
        } else {
            ("seller_read", "buyer_told", "buyer")
        };
        self.db.execute(&format!("UPDATE conversations SET updated = ?2, {read} = ?3 WHERE id = ?1"), params![conversation, at, id])?;
        // Email only for the first message someone sends about a listing:
        // after that, and for direct messages, the phone and the bell tell
        // them. (The told columns are no longer used.)
        let first_from_sender: bool = self.db.query_row(
            "SELECT COUNT(*) = 1 FROM messages WHERE conversation = ?1 AND sender = ?2",
            params![conversation, sender],
            |row| row.get(0),
        )?;
        let notice: Option<(String, String, Option<String>, bool)> = self
            .db
            .query_row(
                &format!(
                    "SELECT o.email, s.name, l.title, c.{other_told}
                     FROM conversations c
                     JOIN accounts o ON o.id = c.{other}
                     JOIN accounts s ON s.id = ?2
                     LEFT JOIN listings l ON l.id = c.listing
                     WHERE c.id = ?1"
                ),
                params![conversation, sender],
                |row| Ok((row.get::<_, Option<String>>(0)?.unwrap_or_default(), row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        let notice = match notice {
            Some((to_email, from_name, Some(listing_title), _)) if first_from_sender && !to_email.is_empty() => {
                Some(Notice { to_email, from_name, listing_title: Some(listing_title), conversation })
            }
            _ => None,
        };
        let message = Message {
            id,
            sender,
            body: body.to_string(),
            kind: kind_name.into(),
            amount,
            created: at,
            envelope: None,
            gif: None,
            reply_to: None,
            reactions: Vec::new(),
            pictures: Vec::new(),
            edited: None,
            effect: effect.map(String::from),
            sticker: None,
        };
        Ok((message, notice))
    }

    /// A conversation's messages, oldest first, marked read for `account`.
    pub fn read(&self, conversation: i64, account: i64) -> Result<(Conversation, Vec<Message>)> {
        self.messages_of(conversation, account, true)
    }

    /// A conversation's messages, left unread: an app loading it ahead,
    /// before anyone has looked.
    pub fn peek(&self, conversation: i64, account: i64) -> Result<(Conversation, Vec<Message>)> {
        self.messages_of(conversation, account, false)
    }

    fn messages_of(&self, conversation: i64, account: i64, mark: bool) -> Result<(Conversation, Vec<Message>)> {
        let (buyer, _) = self.sides(conversation, account)?;
        let cleared = self.cleared(conversation, account == buyer)?;
        let mut statement = self
            .db
            .prepare(
                "SELECT id, sender, body, kind, amount, created, reply_to, edited, effect FROM messages WHERE conversation = ?1 AND id > ?2 ORDER BY id",
            )?;
        let rows: Vec<(Message, Option<i64>)> = statement
            .query_map(params![conversation, cleared], |row| Ok((Store::message_row(row)?, row.get(6)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut messages = Vec::with_capacity(rows.len());
        for (mut message, target) in rows {
            // Quoted only while the reader can still see it.
            if let Some(target) = target.filter(|&t| t > cleared) {
                message.reply_to = self.message_quote(target)?;
            }
            messages.push(message);
        }
        for message in messages.iter_mut() {
            message.reactions = self.message_reactions(message.id, account)?;
        }
        for message in messages.iter_mut().filter(|m| m.kind == "envelope") {
            message.envelope = self.dm_envelope(message.id, account)?;
        }
        for message in messages.iter_mut().filter(|m| m.kind == "gif") {
            message.gif = self.message_gif(message.id)?;
        }
        for message in messages.iter_mut().filter(|m| m.kind == "photo") {
            message.pictures = self.message_pictures(message.id)?;
        }
        for message in messages.iter_mut().filter(|m| m.kind == "text") {
            message.sticker = self.sticker_of(Spot::Dm, message.id)?;
        }
        let last = messages.last().map_or(0, |m| m.id);
        if mark {
            let (read, told) = if account == buyer { ("buyer_read", "buyer_told") } else { ("seller_read", "seller_told") };
            self.db.execute(&format!("UPDATE conversations SET {read} = MAX({read}, ?2), {told} = 0 WHERE id = ?1"), params![conversation, last])?;
        }
        // Deleted, with nothing new since: gone for them.
        let Some(mut conversation) = self.conversation_rows(account)?.into_iter().find(|c| c.id == conversation) else {
            bail!("there is no such conversation of yours");
        };
        conversation.with_look = self.look(conversation.with)?;
        Ok((conversation, messages))
    }

    /// The last message one side had when they deleted the conversation.
    pub(crate) fn cleared(&self, conversation: i64, buying: bool) -> Result<i64> {
        let column = if buying { "buyer_cleared" } else { "seller_cleared" };
        Ok(self.db.query_row(&format!("SELECT {column} FROM conversations WHERE id = ?1"), [conversation], |row| row.get(0))?)
    }

    /// Deletes a conversation for `account` only: they no longer see its
    /// messages, payment requests included, and it leaves their list until
    /// a new message comes, which starts it afresh. The other side keeps
    /// theirs.
    pub fn delete_conversation(&self, conversation: i64, account: i64) -> Result<()> {
        let (buyer, _) = self.sides(conversation, account)?;
        let last: i64 =
            self.db.query_row("SELECT COALESCE(MAX(id), 0) FROM messages WHERE conversation = ?1", [conversation], |row| row.get(0))?;
        let (cleared, read, told) =
            if account == buyer { ("buyer_cleared", "buyer_read", "buyer_told") } else { ("seller_cleared", "seller_read", "seller_told") };
        // Read up to the mark too, so nothing before it counts as unread.
        self.db.execute(
            &format!("UPDATE conversations SET {cleared} = ?2, {read} = MAX({read}, ?2), {told} = 0 WHERE id = ?1"),
            params![conversation, last],
        )?;
        Ok(())
    }

    /// Every conversation of `account`, most recent first, with what each
    /// other side wears.
    pub fn conversations(&self, account: i64) -> Result<Vec<Conversation>> {
        let mut conversations = self.conversation_rows(account)?;
        for conversation in &mut conversations {
            conversation.with_look = self.look(conversation.with)?;
            // The last message's sticker, for a list that draws it.
            if let Some(last) = conversation.last.as_mut().filter(|m| m.kind == "text") {
                last.sticker = self.sticker_of(Spot::Dm, last.id)?;
            }
        }
        Ok(conversations)
    }

    /// Every conversation of `account`, most recent first, without looks.
    pub(crate) fn conversation_rows(&self, account: i64) -> Result<Vec<Conversation>> {
        let mut statement = self.db.prepare(
            "SELECT c.id, c.listing, l.title, c.buyer, c.seller, c.updated,
                    CASE WHEN c.buyer = ?1 THEN c.buyer_read ELSE c.seller_read END,
                    o.id, o.name, o.picture,
                    m.id, m.sender, m.body, m.created,
                    EXISTS (SELECT 1 FROM blocks WHERE blocker = ?1 AND blocked = o.id),
                    l.price, l.unit, l.pay_to, m.kind, m.amount,
                    CASE WHEN c.buyer = ?1 THEN c.buyer_cleared ELSE c.seller_cleared END,
                    m.effect
             FROM conversations c
             LEFT JOIN listings l ON l.id = c.listing
             JOIN accounts o ON o.id = CASE WHEN c.buyer = ?1 THEN c.seller ELSE c.buyer END
             LEFT JOIN messages m ON m.id = (SELECT MAX(id) FROM messages WHERE conversation = c.id)
             WHERE c.buyer = ?1 OR c.seller = ?1
             ORDER BY c.updated DESC, c.id DESC",
        )?;
        let rows = statement.query_map([account], |row| {
            let read: i64 = row.get(6)?;
            let last = match row.get::<_, Option<i64>>(10)? {
                Some(id) => Some(Message {
                    id,
                    sender: row.get(11)?,
                    body: row.get(12)?,
                    kind: row.get(18)?,
                    amount: row.get::<_, Option<i64>>(19)?.map(|a| a as u64),
                    created: row.get(13)?,
                    envelope: None,
                    gif: None,
                    reply_to: None,
                    reactions: Vec::new(),
                    pictures: Vec::new(),
                    edited: None,
                    effect: row.get(21)?,
                    sticker: None,
                }),
                None => None,
            };
            // Deleted by this account, with nothing new since: left out below.
            let cleared: i64 = row.get(20)?;
            let last = last.filter(|m| m.id > cleared);
            let unread = last.as_ref().is_some_and(|m| m.id > read && m.sender != account);
            let listing: Option<i64> = row.get(1)?;
            Ok(Conversation {
                id: row.get(0)?,
                listing,
                listing_title: row.get(2)?,
                price: row.get::<_, Option<i64>>(15)?.map(|p| p as u64),
                unit: row.get(16)?,
                pay_to: row.get(17)?,
                buying: listing.is_some() && row.get::<_, i64>(3)? == account,
                updated: row.get(5)?,
                with: row.get(7)?,
                with_name: row.get(8)?,
                with_picture: row.get(9)?,
                with_look: serde_json::Value::Null,
                last,
                unread,
                blocked: row.get(14)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?.into_iter().filter(|c| c.last.is_some()).collect())
    }

    /// How many conversations have messages `account` has not read.
    pub fn unread(&self, account: i64) -> Result<usize> {
        Ok(self.conversation_rows(account)?.iter().filter(|c| c.unread).count())
    }

    /// Blocks or unblocks the other side of a conversation.
    pub fn block(&self, conversation: i64, account: i64, block: bool) -> Result<()> {
        let (buyer, seller) = self.sides(conversation, account)?;
        let other = if account == buyer { seller } else { buyer };
        if block {
            self.db.execute("INSERT OR IGNORE INTO blocks (blocker, blocked, at) VALUES (?1, ?2, ?3)", params![account, other, now()])?;
        } else {
            self.db.execute("DELETE FROM blocks WHERE blocker = ?1 AND blocked = ?2", params![account, other])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::store::{Contact, Draft, Store};

    fn store_with_listing() -> (Store, i64, i64, i64) {
        let store = Store::in_memory().unwrap();
        let maya = store.create_account_with_email("Maya", "maya@example.com").unwrap().id;
        let sam = store.create_account_with_email("Sam", "sam@example.com").unwrap().id;
        store.verified_wallet_for_tests(maya, &"a".repeat(64)).unwrap();
        store.set_profile(maya, "Maya", "", &Contact::default()).unwrap();
        let draft = Draft {
            title: "Logo design".into(),
            description: String::new(),
            category: "design".into(),
            price: 1,
            unit: String::new(),
            pay_to: String::new(),
        };
        let listing = store.post(maya, &draft).unwrap().id;
        (store, maya, sam, listing)
    }

    #[test]
    fn a_buyer_and_a_seller_talk_and_each_is_emailed_only_for_the_first_message() {
        let (store, maya, sam, listing) = store_with_listing();
        assert!(store.conversation_about(maya, listing).is_err(), "not with oneself");
        let c = store.conversation_about(sam, listing).unwrap();
        assert_eq!(store.conversation_about(sam, listing).unwrap(), c, "one conversation per buyer and listing");
        assert!(store.conversations(sam).unwrap().is_empty(), "shown once it has a message");

        let (_, notice) = store.send(c, sam, "Hi! Could you do it by Friday?", None).unwrap();
        let notice = notice.expect("maya is told");
        assert_eq!((notice.to_email.as_str(), notice.from_name.as_str()), ("maya@example.com", "Sam"));
        let (_, again) = store.send(c, sam, "And in blue?", None).unwrap();
        assert!(again.is_none(), "one email per person per listing");
        assert_eq!(store.unread(maya).unwrap(), 1);
        assert_eq!(store.unread(sam).unwrap(), 0, "one's own messages are read");
        // Loaded ahead by an app, before anyone looked: still unread.
        assert_eq!(store.peek(c, maya).unwrap().1.len(), 2);
        assert_eq!(store.unread(maya).unwrap(), 1, "a peek leaves it unread");

        let (seen, messages) = store.read(c, maya).unwrap();
        assert_eq!((seen.with_name.as_str(), seen.buying, messages.len()), ("Sam", false, 2));
        assert_eq!(store.unread(maya).unwrap(), 0);
        let (_, reply) = store.send(c, maya, "Friday works.", None).unwrap();
        assert_eq!(reply.unwrap().to_email, "sam@example.com", "her first message to him is emailed too");
        let (_, later) = store.send(c, sam, "Great", None).unwrap();
        assert!(later.is_none(), "not again, even after she read: the phone and the bell tell her");

        // Asking for payment, and saying it is paid.
        assert!(store.request_payment(c, sam, 5).is_err(), "only the seller asks");
        let (request, _) = store.request_payment(c, maya, 200_000_000_000).unwrap();
        assert_eq!((request.kind.as_str(), request.amount, request.body.as_str()), ("request", Some(200_000_000_000), "Payment request: 200 ORN"));
        assert!(store.mark_paid(c, maya, request.id).is_err(), "only the buyer pays");
        let (paid, _) = store.mark_paid(c, sam, request.id).unwrap();
        assert_eq!((paid.kind.as_str(), paid.amount), ("paid", Some(200_000_000_000)));
        assert!(store.mark_paid(c, sam, paid.id).is_err(), "only a request is paid");

        let stranger = store.create_account("Eve", "eve").unwrap().id;
        assert!(store.read(c, stranger).is_err(), "only the two sides read it");
        assert!(store.send(c, stranger, "hi", None).is_err());
        assert!(store.send(c, sam, "   ", None).is_err());
    }

    #[test]
    fn a_block_stops_messages_until_lifted() {
        let (store, maya, sam, listing) = store_with_listing();
        let c = store.conversation_about(sam, listing).unwrap();
        store.send(c, sam, "Hello", None).unwrap();
        store.block(c, maya, true).unwrap();
        assert!(store.send(c, sam, "Hello?", None).is_err());
        assert!(store.send(c, maya, "Wait", None).is_err(), "a blocker unblocks to write");
        assert!(store.conversations(maya).unwrap()[0].blocked);
        store.block(c, maya, false).unwrap();
        store.send(c, sam, "Hello again", None).unwrap();
    }

    #[test]
    fn anyone_can_write_to_anyone_in_one_direct_conversation() {
        let (store, maya, sam, listing) = store_with_listing();
        assert!(store.direct_conversation(sam, "Sam").is_err(), "not to oneself");
        assert!(store.direct_conversation(sam, "nobody").is_err());
        let c = store.direct_conversation(sam, "maya").unwrap();
        assert_eq!(store.direct_conversation(maya, "Sam").unwrap(), c, "one per pair, whoever starts");
        assert_ne!(store.conversation_about(sam, listing).unwrap(), c, "apart from the listing's");

        let (_, notice) = store.send(c, sam, "Hi Maya", None).unwrap();
        assert!(notice.is_none(), "direct messages are never emailed");
        let (seen, messages) = store.read(c, maya).unwrap();
        assert_eq!((seen.listing, seen.listing_title, seen.price, seen.buying), (None, None, None, false));
        assert_eq!((seen.with_name.as_str(), messages.len()), ("Sam", 1));
        assert!(store.request_payment(c, maya, 5).is_err(), "payments need a listing");
        assert!(store.request_payment(c, sam, 5).is_err());

        store.block(c, maya, true).unwrap();
        assert!(store.send(c, sam, "Hello?", None).is_err());
        assert!(store.direct_conversation(sam, "Maya").is_err(), "a block stops it before it starts");
        store.block(c, maya, false).unwrap();
        store.suspend(maya, "test").unwrap();
        assert!(store.direct_conversation(sam, "Maya").is_err(), "not to a suspended account");
    }

    #[test]
    fn people_choose_who_may_start_a_conversation_with_them() {
        let (store, maya, sam, listing) = store_with_listing();
        let lena = store.create_account("Lena", "lena").unwrap().id;
        assert!(store.takes_messages(sam, maya).unwrap(), "everyone, by default");

        store.set_messages_from(maya, "nobody").unwrap();
        let refused = store.direct_conversation(sam, "Maya").unwrap_err().to_string();
        assert_eq!(refused, "Maya isn't taking new messages");
        assert!(!store.takes_messages(sam, maya).unwrap());
        // A listing's messages always come through.
        let about = store.conversation_about(sam, listing).unwrap();
        store.send(about, sam, "Is it still available?", None).unwrap();

        store.set_messages_from(maya, "talked").unwrap();
        assert!(store.direct_conversation(lena, "Maya").is_err(), "Lena never talked with her");
        assert!(!store.takes_messages(lena, maya).unwrap());
        let direct = store.direct_conversation(sam, "Maya").unwrap();
        assert!(store.takes_messages(sam, maya).unwrap(), "Sam wrote about her listing");
        store.send(direct, sam, "Hi", None).unwrap();

        store.set_messages_from(maya, "nobody").unwrap();
        assert_eq!(store.direct_conversation(sam, "Maya").unwrap(), direct, "an existing conversation goes on");
        store.send(direct, sam, "Still here", None).unwrap();
        assert!(store.takes_messages(sam, maya).unwrap());
        assert!(store.set_messages_from(maya, "friends").is_err());
        assert_eq!(store.account(maya).unwrap().unwrap().messages_from, "nobody");
    }

    #[test]
    fn deleting_a_conversation_clears_it_for_one_side_until_a_new_message() {
        let (store, maya, sam, listing) = store_with_listing();
        let c = store.conversation_about(sam, listing).unwrap();
        store.send(c, sam, "Hi", None).unwrap();
        let (request, _) = store.request_payment(c, maya, 5).unwrap();
        store.send(c, sam, "Paying soon", None).unwrap();
        assert_eq!(store.unread(maya).unwrap(), 1);

        store.delete_conversation(c, maya).unwrap();
        assert!(store.conversations(maya).unwrap().is_empty(), "gone from her list");
        assert_eq!(store.unread(maya).unwrap(), 0);
        assert!(store.read(c, maya).is_err(), "nothing to open");
        let (_, his) = store.read(c, sam).unwrap();
        assert_eq!(his.len(), 3, "Sam keeps his");
        assert!(store.delete_conversation(c, store.create_account("Eve", "eve").unwrap().id).is_err(), "only the two sides");

        // A new message brings it back, starting from that message.
        store.mark_paid(c, sam, request.id).unwrap();
        assert_eq!(store.unread(maya).unwrap(), 1);
        let (seen, hers) = store.read(c, maya).unwrap();
        assert_eq!((hers.len(), hers[0].kind.as_str()), (1, "paid"));
        assert_eq!(seen.last.unwrap().kind, "paid");
        let (_, his) = store.read(c, sam).unwrap();
        assert_eq!(his.len(), 4);
    }

    #[test]
    fn senders_edit_and_delete_their_own_messages_for_both_sides() {
        let (store, maya, sam, _) = store_with_listing();
        let c = store.direct_conversation(sam, "Maya").unwrap();
        let (hi, _) = store.send(c, sam, "Helo", None).unwrap();
        let (answer, _) = store.send(c, maya, "Hi!", Some(hi.id)).unwrap();
        assert!(store.edit_message(c, maya, hi.id, "mine").is_err(), "only the sender");
        let edited = store.edit_message(c, sam, hi.id, "Hello").unwrap();
        assert_eq!((edited.body.as_str(), edited.edited.is_some()), ("Hello", true));
        let (_, hers) = store.read(c, maya).unwrap();
        assert_eq!((hers[0].body.as_str(), hers[0].edited.is_some()), ("Hello", true));
        assert_eq!(hers[1].reply_to.as_ref().unwrap()["body"], "Hello", "the quote shows the new words");
        assert!(hers[1].edited.is_none());

        store.message_react(c, maya, hi.id, "👍").unwrap();
        store.delete_message(c, sam, hi.id).unwrap();
        let (_, hers) = store.read(c, maya).unwrap();
        assert_eq!((hers[0].kind.as_str(), hers[0].body.as_str()), ("deleted", super::DELETED_BODY));
        assert!(hers[0].reactions.is_empty());
        assert_eq!(hers[1].reply_to.as_ref().unwrap()["kind"], "deleted");
        assert!(store.edit_message(c, sam, hi.id, "back").is_err(), "deleted stays deleted");
        assert!(store.delete_message(c, sam, hi.id).is_err());
        assert!(store.message_react(c, maya, hi.id, "👍").is_err());
        assert!(store.send(c, maya, "re", Some(hi.id)).is_err(), "nothing to answer");
        store.delete_message(c, maya, answer.id).unwrap();

        // Payments are records of money: they stay.
        let (store, maya, sam, listing) = store_with_listing();
        let about = store.conversation_about(sam, listing).unwrap();
        store.send(about, sam, "Hi", None).unwrap();
        let (request, _) = store.request_payment(about, maya, 5).unwrap();
        assert!(store.delete_message(about, maya, request.id).is_err());
        assert!(store.edit_message(about, maya, request.id, "free").is_err());
    }

    #[test]
    fn a_message_carries_the_send_effect_its_sender_owns() {
        let (store, maya, sam, _) = store_with_listing();
        let cypher = store.create_account("cyph3r", "cyph3r").unwrap().id;
        let c = store.direct_conversation(sam, "Maya").unwrap();
        let posted = || store.db.query_row("SELECT COUNT(*) FROM messages", [], |row| row.get::<_, i64>(0)).unwrap();
        // Not bought, or not a send effect: refused, and nothing is posted.
        let refused = store.send_text(c, sam, "boom", None, Some("send-confetti")).map(|_| ()).unwrap_err().to_string();
        assert_eq!(refused, "You don't have that effect yet.");
        for id in ["send-sparkles", "frame-eclipse"] {
            assert_eq!(store.send_text(c, sam, "boom", None, Some(id)).map(|_| ()).unwrap_err().to_string(), "That effect isn't in the shop.");
        }
        store.add_post_picture(sam, "a.jpg", 800, 600).unwrap();
        assert!(store.send_photos(c, sam, &["a.jpg".into()], None, Some("send-confetti")).is_err());
        assert_eq!(posted(), 0);

        // Given one, as any item: it goes with words and photos alike.
        store.shop_buy(cypher, "send-confetti", Some(sam), crate::store::now()).unwrap();
        let (words, _) = store.send_text(c, sam, "boom", None, Some("send-confetti")).unwrap();
        assert_eq!(words.effect.as_deref(), Some("send-confetti"));
        let (photo, _) = store.send_photos(c, sam, &["a.jpg".into()], None, Some("send-confetti")).unwrap();
        store.send(c, sam, "and nothing", None).unwrap();
        let (seen, hers) = store.read(c, maya).unwrap();
        let effects: Vec<Option<&str>> = hers.iter().map(|m| m.effect.as_deref()).collect();
        assert_eq!(effects, vec![Some("send-confetti"), Some("send-confetti"), None]);
        assert_eq!(serde_json::to_value(&hers[0]).unwrap()["effect"], "send-confetti");
        assert!(serde_json::to_value(&hers[2]).unwrap().get("effect").is_none(), "left out when there is none");
        assert_eq!(seen.last.unwrap().effect, None);

        // Editing keeps it; deleting drops it.
        let edited = store.edit_message(c, sam, words.id, "BOOM").unwrap();
        assert_eq!(edited.effect.as_deref(), Some("send-confetti"));
        store.delete_message(c, sam, photo.id).unwrap();
        let (_, hers) = store.read(c, maya).unwrap();
        assert_eq!((hers[0].effect.as_deref(), hers[1].kind.as_str(), hers[1].effect.as_deref()), (Some("send-confetti"), "deleted", None));

        // The free accounts send any of them without buying.
        let theirs = store.direct_conversation(cypher, "Maya").unwrap();
        let (free, _) = store.send_text(theirs, cypher, "hi", None, Some("send-supernova")).unwrap();
        assert_eq!(free.effect.as_deref(), Some("send-supernova"));
        assert_eq!(store.conversations(maya).unwrap()[0].last.as_ref().unwrap().effect.as_deref(), Some("send-supernova"));
    }

    #[test]
    fn photos_go_in_a_message_of_their_own() {
        let (store, maya, sam, _) = store_with_listing();
        let c = store.direct_conversation(sam, "Maya").unwrap();
        store.add_post_picture(sam, "a.jpg", 800, 600).unwrap();
        store.add_post_picture(sam, "b.jpg", 600, 800).unwrap();
        store.add_post_picture(maya, "hers.jpg", 10, 10).unwrap();
        assert!(store.send_photos(c, sam, &["hers.jpg".into()], None, None).is_err(), "only one's own uploads");
        assert!(store.send_photos(c, sam, &[], None, None).is_err());
        let (sent, _) = store.send_photos(c, sam, &["a.jpg".into(), "b.jpg".into()], None, None).unwrap();
        assert_eq!((sent.kind.as_str(), sent.body.as_str(), sent.pictures.len()), ("photo", super::PHOTO_BODY, 2));
        assert!(store.send_photos(c, sam, &["a.jpg".into()], None, None).is_err(), "used already");
        let (seen, hers) = store.read(c, maya).unwrap();
        assert_eq!(hers[0].pictures[1]["name"], "b.jpg");
        assert_eq!(seen.last.unwrap().body, "Photo", "the list reads sensibly");
        assert!(store.edit_message(c, sam, sent.id, "words").is_err(), "photos aren't edited");
        assert_eq!(store.message_picture_names(sent.id).unwrap().len(), 2);
        store.delete_message(c, sam, sent.id).unwrap();
        let (_, hers) = store.read(c, maya).unwrap();
        assert!(hers[0].pictures.is_empty());
    }

    #[test]
    fn direct_conversations_count_toward_the_daily_limit() {
        let (store, _, sam, _) = store_with_listing();
        for n in 0..super::NEW_CONVERSATIONS_A_DAY {
            let name = format!("Person_{n}");
            store.create_account(&name, &format!("h{n}")).unwrap();
            store.direct_conversation(sam, &name).unwrap();
        }
        store.create_account("One_more", "h99").unwrap();
        assert!(store.direct_conversation(sam, "One_more").is_err());
    }

    #[test]
    fn new_conversations_are_limited_each_day() {
        let (store, maya, sam, _) = store_with_listing();
        let draft = |n: i64| Draft {
            title: format!("Listing {n}"),
            description: String::new(),
            category: "other".into(),
            price: 1,
            unit: String::new(),
            pay_to: String::new(),
        };
        for n in 0..super::NEW_CONVERSATIONS_A_DAY {
            let listing = store.post(maya, &draft(n)).unwrap().id;
            store.conversation_about(sam, listing).unwrap();
        }
        let one_more = store.post(maya, &draft(99)).unwrap().id;
        assert!(store.conversation_about(sam, one_more).is_err());
    }
}
