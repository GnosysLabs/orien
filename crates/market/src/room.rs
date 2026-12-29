//! The group chat: one public room, pinned at the top of Messages in Orien
//! Wallet. Anyone can read it, signed in or not; only accounts with a
//! verified wallet send, react or reply. Every message is screened like a
//! post before anyone sees it and can be reported to the dashboard. People
//! the reader blocked, or who blocked them, are left out, and so are
//! suspended accounts.
//!
//! The app asks every few seconds for what's new: messages after the last
//! one it has, and with `changes`, the reactions and removals since its last
//! look (each change bumps a counter, `version`). It keeps what's read
//! itself, so the server keeps no read state. Someone whose message is
//! answered hears it in the bell; ordinary messages ring nothing.

use crate::api::{App, Failure, refused};
use crate::chat_search::{SearchAsk, Words};
use crate::community::{Gif, MAX_PICTURES, REACTIONS, is_reaction};
use crate::once::Mark;
use crate::stickers::{Spot, Sticker};
use crate::store::{Store, now};
use crate::supers::{Place, Reacted};
use anyhow::{Result, bail, ensure};
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

pub const MAX_MESSAGE: usize = 500;
/// Messages one account may send in a minute, and in a day.
const A_MINUTE: i64 = 10;
const A_DAY: i64 = 500;
/// Messages in an answer unless the app asks for fewer, and at most.
const PAGE: usize = 50;
const MOST: usize = 100;
/// How much of an answered message is quoted.
const QUOTE: usize = 120;
/// People one message may name with @, and the picker's longest list.
pub const MAX_MENTIONS: usize = 10;
const PEOPLE: usize = 8;
/// Someone whose app asked with `here` this many seconds ago is still
/// reading the chat (the app asks every few seconds while it's open and in
/// front), and the most of them an answer names; the rest are counted.
const HERE_FOR: u64 = 15;
/// An open chat asks every few seconds: that someone reads it is saved only
/// this often.
const HERE_AGAIN: u64 = 5;
const HERE_SHOWN: usize = 24;

/// What a message just sent named.
pub struct Sent {
    pub id: i64,
    /// Everyone it named with @, in order.
    pub named: Vec<i64>,
    /// Those to tell on their phones: named, and not the author, the bot,
    /// someone it answers (who hears that) or someone who blocked them.
    pub tell: Vec<i64>,
}

/// The names written as @Name in `body`, in order, each once: an @ at the
/// start or after something other than a letter, number or underscore (so
/// "me@example.com" names nobody), then 3 to 20 of those.
pub fn mentioned_names(body: &str) -> Vec<String> {
    let chars: Vec<char> = body.chars().collect();
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut names: Vec<String> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '@' && (i == 0 || !(word(chars[i - 1]) || chars[i - 1] == '@')) {
            let name: String = chars[i + 1..].iter().take_while(|c| word(**c)).collect();
            let length = name.chars().count();
            if (crate::store::MIN_NAME..=crate::store::MAX_NAME).contains(&length)
                && !names.iter().any(|n| n.eq_ignore_ascii_case(&name))
            {
                names.push(name);
            }
            i += 1 + length;
        } else {
            i += 1;
        }
    }
    names
}

/// `body` on one line, cut to `most` characters.
fn short(body: &str, most: usize) -> String {
    let words: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = words.chars().take(most).collect();
    if cut.chars().count() < words.chars().count() { format!("{cut}…") } else { cut }
}

/// The message `m` isn't a lucky wheel win (wheel.rs).
const NOT_A_SPIN: &str = "NOT EXISTS (SELECT 1 FROM wheel_spins s WHERE s.room_message = m.id)";

/// The people a viewer doesn't see: anyone they blocked or who blocked
/// them (?2 is the viewer, or -1 for someone not signed in), and suspended
/// accounts. For an author column `who`.
fn hidden(who: &str) -> String {
    format!(
        "({who} IN (SELECT account FROM suspended)
          OR {who} IN (SELECT blocker FROM blocks WHERE blocked = ?2 UNION SELECT blocked FROM blocks WHERE blocker = ?2))"
    )
}

impl Store {
    pub(crate) fn create_room_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS room_messages (
                 id INTEGER PRIMARY KEY,
                 author INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 body TEXT NOT NULL DEFAULT '',
                 -- The message this one answers.
                 reply_to INTEGER REFERENCES room_messages(id) ON DELETE SET NULL,
                 created INTEGER NOT NULL,
                 removed INTEGER NOT NULL DEFAULT 0,
                 -- Bumped on every change (sent, reacted to, removed), so
                 -- an app can ask what changed since it last looked.
                 version INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX IF NOT EXISTS room_messages_by_author ON room_messages(author, created);
             CREATE INDEX IF NOT EXISTS room_messages_by_version ON room_messages(version);
             -- Photos on messages: uploaded through the Community's photo
             -- upload, then moved here when the message is sent.
             CREATE TABLE IF NOT EXISTS room_pictures (
                 name TEXT PRIMARY KEY,
                 message INTEGER NOT NULL REFERENCES room_messages(id) ON DELETE CASCADE,
                 position INTEGER NOT NULL,
                 width INTEGER NOT NULL,
                 height INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS room_pictures_by_message ON room_pictures(message, position);
             CREATE TABLE IF NOT EXISTS room_gifs (
                 message INTEGER PRIMARY KEY REFERENCES room_messages(id) ON DELETE CASCADE,
                 gif TEXT NOT NULL,
                 url TEXT NOT NULL,
                 preview TEXT NOT NULL,
                 width INTEGER NOT NULL,
                 height INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS room_reactions (
                 message INTEGER NOT NULL REFERENCES room_messages(id) ON DELETE CASCADE,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 emoji TEXT NOT NULL,
                 PRIMARY KEY (message, account, emoji)
             );
             -- Someone answered `account`'s message: `reply` is the answer.
             -- Or, with an emoji, reacted to it: `reply` is their message.
             CREATE TABLE IF NOT EXISTS room_notices (
                 id INTEGER PRIMARY KEY,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 reply INTEGER NOT NULL REFERENCES room_messages(id) ON DELETE CASCADE,
                 actor INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 created INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS room_notices_for ON room_notices(account, created);
             -- Moderators: may take down anyone's message and ban people
             -- from sending. Set on the server, never in the code.
             CREATE TABLE IF NOT EXISTS room_moderators (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 added INTEGER NOT NULL
             );
             -- Only the Founder (account 1, matching both wallet clients)
             -- keeps the original cross-surface grant. Store chat grants
             -- separately so even an older binary cannot elevate them.
             CREATE TABLE IF NOT EXISTS room_chat_moderators (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 added INTEGER NOT NULL
             );
             INSERT OR IGNORE INTO room_chat_moderators(account, added)
                 SELECT account, added FROM room_moderators WHERE account <> 1;
             DELETE FROM room_moderators WHERE account <> 1;
             CREATE VIEW IF NOT EXISTS room_founder AS
                 SELECT account FROM room_moderators WHERE account = 1;
             CREATE VIEW IF NOT EXISTS room_staff AS
                 SELECT account FROM room_founder UNION ALL SELECT account FROM room_chat_moderators;
             -- People who can't send, reply or react until it's lifted.
             CREATE TABLE IF NOT EXISTS room_bans (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 -- The moderator, or None from the dashboard.
                 by INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
                 reason TEXT NOT NULL DEFAULT '',
                 at INTEGER NOT NULL
             );
             -- Chat bans block new uploads but never cancel paid
             -- Shouts or take away eligibility for rewards elsewhere.
             CREATE TABLE IF NOT EXISTS room_chat_bans (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 by INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
                 reason TEXT NOT NULL DEFAULT '',
                 at INTEGER NOT NULL
             );
             CREATE VIEW IF NOT EXISTS room_all_bans AS
                 SELECT account, by, reason, at FROM room_bans
                 UNION ALL SELECT account, by, reason, at FROM room_chat_bans;
             -- What moderators did, for the dashboard: remove, ban, lift.
             -- How far each person has read, on any of their devices: the
             -- newest message id they've seen.
             CREATE TABLE IF NOT EXISTS room_reads (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 last INTEGER NOT NULL,
                 at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS room_log (
                 id INTEGER PRIMARY KEY,
                 -- None: done from the dashboard.
                 moderator INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
                 action TEXT NOT NULL,
                 account INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
                 message INTEGER,
                 reason TEXT NOT NULL DEFAULT '',
                 at INTEGER NOT NULL
             );",
        )?;
        // Added for reactions ringing the bell.
        let has_emoji: bool = self.db.query_row(
            "SELECT COUNT(*) > 0 FROM pragma_table_info('room_notices') WHERE name = 'emoji'",
            [],
            |row| row.get(0),
        )?;
        if !has_emoji {
            self.db.execute("ALTER TABLE room_notices ADD COLUMN emoji TEXT NOT NULL DEFAULT ''", [])?;
        }
        // Added for @ mentions: a notice that someone named `account` in
        // their message (`reply`), rather than answered them.
        let has_mention: bool = self.db.query_row(
            "SELECT COUNT(*) > 0 FROM pragma_table_info('room_notices') WHERE name = 'mention'",
            [],
            |row| row.get(0),
        )?;
        if !has_mention {
            self.db.execute("ALTER TABLE room_notices ADD COLUMN mention INTEGER NOT NULL DEFAULT 0", [])?;
        }
        self.db.execute_batch(
            "-- The people each message names with @: found in its words when
             -- it's sent, so a later change of name doesn't move them.
             CREATE TABLE IF NOT EXISTS room_mentions (
                 message INTEGER NOT NULL REFERENCES room_messages(id) ON DELETE CASCADE,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 PRIMARY KEY (message, account)
             );
             CREATE INDEX IF NOT EXISTS room_mentions_of ON room_mentions(account);
             -- When each signed-in reader last had the chat open and in
             -- front, for who's here. Only the latest look is kept.
             CREATE TABLE IF NOT EXISTS room_presence (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 seen INTEGER NOT NULL
             );",
        )?;
        // Added for editing: when the author last changed its words (0: never).
        let has_edited: bool = self.db.query_row(
            "SELECT COUNT(*) > 0 FROM pragma_table_info('room_messages') WHERE name = 'edited'",
            [],
            |row| row.get(0),
        )?;
        if !has_edited {
            self.db.execute("ALTER TABLE room_messages ADD COLUMN edited INTEGER NOT NULL DEFAULT 0", [])?;
        }
        // Added for send effects: the one picked from the Rays shop, if any.
        let has_effect: bool = self.db.query_row(
            "SELECT COUNT(*) > 0 FROM pragma_table_info('room_messages') WHERE name = 'effect'",
            [],
            |row| row.get(0),
        )?;
        if !has_effect {
            self.db.execute("ALTER TABLE room_messages ADD COLUMN effect TEXT", [])?;
        }
        self.create_room_bot_tables()?;
        Ok(())
    }

    fn room_version(&self) -> Result<i64> {
        Ok(self.db.query_row("SELECT COALESCE(MAX(version), 0) FROM room_messages", [], |row| row.get(0))?)
    }

    /// Everything `author` wrote changed (banned, lifted, made moderator),
    /// so apps asking what changed redraw their name.
    pub(crate) fn bump_room_author(&self, author: i64) -> Result<()> {
        self.db.execute(
            "UPDATE room_messages SET version = (SELECT COALESCE(MAX(version), 0) + 1 FROM room_messages) WHERE author = ?1 AND removed = 0",
            [author],
        )?;
        Ok(())
    }

    pub(crate) fn bump_room_message(&self, id: i64) -> Result<()> {
        self.db.execute(
            "UPDATE room_messages SET version = (SELECT COALESCE(MAX(version), 0) + 1 FROM room_messages) WHERE id = ?1",
            [id],
        )?;
        Ok(())
    }

    /// The newest message `account` has read, on any device (0: none).
    pub fn room_read(&self, account: i64) -> Result<i64> {
        Ok(self
            .db
            .query_row("SELECT last FROM room_reads WHERE account = ?1", params![account], |row| row.get(0))
            .optional()?
            .unwrap_or(0))
    }

    /// How far the apps are told `account` has read: `room_read`, or the
    /// newest message when all that came since is lucky wheel wins (or their
    /// own messages). A win is told in the chat but is never news, so it puts
    /// no dot on Messages, also in apps from before `spins=false`.
    pub(crate) fn room_read_past_spins(&self, account: i64) -> Result<i64> {
        let read = self.room_read(account)?;
        // One statement, so a message landing now can't be passed over.
        Ok(self.db.query_row(
            &format!(
                "SELECT CASE WHEN EXISTS (
                     SELECT 1 FROM room_messages m
                     WHERE m.id > ?1 AND m.removed = 0 AND m.author != ?2 AND {NOT_A_SPIN} AND NOT {}
                 ) THEN ?1 ELSE MAX(?1, (SELECT COALESCE(MAX(id), 0) FROM room_messages)) END",
                hidden("m.author")
            ),
            params![read, account],
            |row| row.get(0),
        )?)
    }

    /// Notes that `account` has read up to `id`; never moves back, and
    /// never past the newest message. Answers how far they have read.
    pub fn room_mark_read(&self, account: i64, id: i64) -> Result<i64> {
        let newest: i64 = self.db.query_row("SELECT COALESCE(MAX(id), 0) FROM room_messages", [], |row| row.get(0))?;
        let id = id.clamp(0, newest);
        self.db.execute(
            "INSERT INTO room_reads (account, last, at) VALUES (?1, ?2, ?3)
             ON CONFLICT(account) DO UPDATE SET last = MAX(last, excluded.last), at = excluded.at",
            params![account, id, now()],
        )?;
        self.room_read(account)
    }

    pub fn room_moderator(&self, account: i64) -> Result<bool> {
        Ok(self.db.query_row("SELECT 1 FROM room_staff WHERE account = ?1", [account], |_| Ok(())).optional()?.is_some())
    }

    pub(crate) fn room_founder(&self, account: i64) -> Result<bool> {
        Ok(self.db.query_row("SELECT EXISTS(SELECT 1 FROM room_founder WHERE account = ?1)", [account], |r| r.get(0))?)
    }

    /// Makes `account` a moderator, or stops it being one. A new moderator's
    /// ban, if any, is lifted.
    pub fn room_set_moderator(&self, account: i64, on: bool) -> Result<()> {
        let table = if account == 1 { "room_moderators" } else { "room_chat_moderators" };
        if on {
            self.db.execute(&format!("INSERT OR IGNORE INTO {table} (account, added) VALUES (?1, ?2)"), params![account, now() as i64])?;
            self.db.execute("DELETE FROM room_bans WHERE account = ?1", [account])?;
            self.db.execute("DELETE FROM room_chat_bans WHERE account = ?1", [account])?;
        } else {
            self.db.execute(&format!("DELETE FROM {table} WHERE account = ?1"), [account])?;
        }
        self.bump_room_author(account)
    }

    pub fn room_banned(&self, account: i64) -> Result<bool> {
        Ok(self.db.query_row("SELECT EXISTS(SELECT 1 FROM room_all_bans WHERE account = ?1)", [account], |r| r.get(0))?)
    }

    // Only the Founder or dashboard can impose a restriction beyond chat.
    pub(crate) fn broadly_banned(&self, account: i64) -> Result<bool> {
        Ok(self.db.query_row("SELECT 1 FROM room_bans WHERE account = ?1", [account], |_| Ok(())).optional()?.is_some())
    }

    pub(crate) fn room_note(&self, moderator: Option<i64>, action: &str, account: Option<i64>, message: Option<i64>, reason: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO room_log (moderator, action, account, message, reason, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![moderator, action, account, message, reason, now() as i64],
        )?;
        Ok(())
    }

    /// A moderator (or the dashboard, with None) bans `account` from
    /// sending, replying and reacting until it's lifted.
    pub fn room_ban(&self, moderator: Option<i64>, account: i64, reason: &str) -> Result<()> {
        if let Some(moderator) = moderator {
            if !self.room_moderator(moderator)? {
                bail!("only moderators can ban people from the group chat");
            }
            if moderator == account {
                bail!("you can't ban yourself");
            }
        }
        if self.account(account)?.is_none() {
            bail!("there is no such account");
        }
        if self.room_moderator(account)? {
            bail!("a moderator can't be banned");
        }
        let chat_only = self.chat_ban_only(moderator, account)?;
        let table = if chat_only { "room_chat_bans" } else { "room_bans" };
        let reason: String = reason.trim().chars().take(300).collect();
        self.db.execute(
            &format!("INSERT OR REPLACE INTO {table} (account, by, reason, at) VALUES (?1, ?2, ?3, ?4)"),
            params![account, moderator, reason, now() as i64],
        )?;
        if !chat_only {
            self.db.execute("DELETE FROM room_chat_bans WHERE account = ?1", [account])?;
        }
        self.bump_room_author(account)?;
        self.room_note(moderator, "ban", Some(account), None, &reason)
    }

    fn chat_ban_only(&self, moderator: Option<i64>, account: i64) -> Result<bool> {
        let Some(id) = moderator else { return Ok(false) };
        if self.room_founder(id)? { return Ok(false); }
        if self.broadly_banned(account)? {
            bail!("only the Founder can change this ban");
        }
        Ok(true)
    }

    /// Lifts a ban. Gives whether there was one.
    pub fn room_unban(&self, moderator: Option<i64>, account: i64) -> Result<bool> {
        if let Some(moderator) = moderator
            && !self.room_moderator(moderator)?
        {
            bail!("only moderators can lift bans");
        }
        let chat_only = self.chat_ban_only(moderator, account)?;
        let mut lifted = self.db.execute("DELETE FROM room_chat_bans WHERE account = ?1", [account])? == 1;
        if !chat_only {
            lifted |= self.db.execute("DELETE FROM room_bans WHERE account = ?1", [account])? == 1;
        }
        if lifted {
            self.bump_room_author(account)?;
            self.room_note(moderator, "lift", Some(account), None, "")?;
        }
        Ok(lifted)
    }

    /// Who is banned, most recent first.
    pub fn room_bans(&self) -> Result<Vec<Value>> {
        let mut statement = self.db.prepare(
            "SELECT b.account, a.name, a.picture, b.at, m.name, b.reason
             FROM room_all_bans b JOIN accounts a ON a.id = b.account LEFT JOIN accounts m ON m.id = b.by
             ORDER BY b.at DESC, b.account",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(json!({
                "account": row.get::<_, i64>(0)?,
                "name": row.get::<_, String>(1)?,
                "picture": row.get::<_, Option<String>>(2)?,
                "banned_at": row.get::<_, i64>(3)?,
                "by": row.get::<_, Option<String>>(4)?,
                "reason": row.get::<_, String>(5)?,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What moderators did lately, newest first, for the dashboard.
    pub fn room_log(&self, limit: i64) -> Result<Vec<Value>> {
        let mut statement = self.db.prepare(
            "SELECT l.id, l.action, m.name, l.account, a.name, l.message, r.body, l.reason, l.at
             FROM room_log l LEFT JOIN accounts m ON m.id = l.moderator LEFT JOIN accounts a ON a.id = l.account
             LEFT JOIN room_messages r ON r.id = l.message
             ORDER BY l.id DESC LIMIT ?1",
        )?;
        let rows = statement.query_map([limit], |row| {
            Ok(json!({
                "id": row.get::<_, i64>(0)?,
                "action": row.get::<_, String>(1)?,
                "by": row.get::<_, Option<String>>(2)?,
                "account": row.get::<_, Option<i64>>(3)?,
                "name": row.get::<_, Option<String>>(4)?,
                "message": row.get::<_, Option<i64>>(5)?,
                "body": row.get::<_, Option<String>>(6)?,
                "reason": row.get::<_, String>(7)?,
                "at": row.get::<_, i64>(8)?,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Whether `account` may send, react or reply right now.
    pub(crate) fn may_talk(&self, account: i64) -> Result<()> {
        if self.is_suspended(account)? {
            bail!("this account is suspended");
        }
        if self.room_banned(account)? {
            bail!("you can't send in the group chat right now");
        }
        if self.verified_wallets(account)?.is_empty() {
            bail!("verify one of your wallets first: only accounts with a verified wallet can talk in the group chat");
        }
        Ok(())
    }

    /// The send limit: `A_MINUTE` a minute, `A_DAY` a day.
    pub(crate) fn room_limit(&self, account: i64) -> Result<()> {
        self.room_posting_open(account, now())?;
        let since = |seconds: u64| -> Result<i64> {
            Ok(self.db.query_row(
                "SELECT COUNT(*) FROM room_messages WHERE author = ?1 AND created > ?2",
                params![account, now().saturating_sub(seconds) as i64],
                |row| row.get(0),
            )?)
        };
        if since(60)? >= A_MINUTE {
            bail!("that's {A_MINUTE} messages in a minute; wait a moment and send again");
        }
        if since(24 * 3600)? >= A_DAY {
            bail!("that's {A_DAY} messages today; you can send more tomorrow");
        }
        Ok(())
    }

    /// Checks a message before it is screened: who sends it, the limit, and
    /// its words, photos, GIF and answer. Gives the tidied words.
    pub fn room_check(&self, author: i64, body: &str, pictures: &[String], gif: Option<&Gif>, reply_to: Option<i64>) -> Result<String> {
        self.may_talk(author)?;
        self.room_limit(author)?;
        let body = body.trim().replace("\r\n", "\n");
        if body.chars().count() > MAX_MESSAGE {
            bail!("a message is at most {MAX_MESSAGE} characters");
        }
        if body.chars().any(|c| c.is_control() && c != '\n') {
            bail!("a message can't hold control characters");
        }
        // Everyone can read the group chat: recovery words posted here are
        // as good as gone.
        if crate::support::looks_like_phrase(&body) {
            bail!("that looks like recovery words, so it wasn't sent: never share them with anyone. Orien will never ask for them");
        }
        if !pictures.is_empty() && gif.is_some() {
            bail!("a message has photos or a GIF, not both");
        }
        if pictures.len() > MAX_PICTURES {
            bail!("a message has at most {MAX_PICTURES} photos");
        }
        if body.is_empty() && pictures.is_empty() && gif.is_none() {
            bail!("write something first");
        }
        if let Some(gif) = gif {
            gif.checked()?;
        }
        if let Some(target) = reply_to {
            let open: bool = self
                .db
                .query_row("SELECT removed = 0 FROM room_messages WHERE id = ?1", [target], |row| row.get(0))
                .optional()?
                .unwrap_or(false);
            if !open {
                bail!("the message you're answering is gone");
            }
        }
        Ok(body)
    }

    /// Sends a message, checked by `room_check` and screened already.
    pub fn room_send(&self, author: i64, body: &str, pictures: &[String], gif: Option<&Gif>, reply_to: Option<i64>) -> Result<i64> {
        Ok(self.room_send_with(author, body, pictures, gif, reply_to, None)?.id)
    }

    /// Sends a message, as `room_send`, with a send effect the author owns
    /// if they picked one, and says whom it named with @ and whom to tell
    /// on their phones.
    pub fn room_send_with(
        &self,
        author: i64,
        body: &str,
        pictures: &[String],
        gif: Option<&Gif>,
        reply_to: Option<i64>,
        effect: Option<&str>,
    ) -> Result<Sent> {
        self.room_post(author, body, pictures, gif, reply_to, effect, None)
    }

    /// Sends the sticker `mood` of `author`'s own Orien, as a message of its
    /// words with the sticker kept beside it (stickers.rs). The same checks
    /// hold as for words, but for screening: the words are always the same.
    pub fn room_send_sticker(&self, author: i64, mood: &str, reply_to: Option<i64>) -> Result<Sent> {
        let sticker = self.sticker_check(author, mood)?;
        self.room_post(author, &sticker.words(), &[], None, reply_to, None, Some(&sticker))
    }

    #[allow(clippy::too_many_arguments)]
    fn room_post(
        &self,
        author: i64,
        body: &str,
        pictures: &[String],
        gif: Option<&Gif>,
        reply_to: Option<i64>,
        effect: Option<&str>,
        sticker: Option<&Sticker>,
    ) -> Result<Sent> {
        let body = self.room_check(author, body, pictures, gif, reply_to)?;
        let effect = self.send_effect(author, effect)?;
        let named = self.room_named(author, &body)?;
        let at = now() as i64;
        // Within the send's own transaction when there is one (once.rs).
        self.db.execute_batch("SAVEPOINT room_post")?;
        let done = (|| -> Result<Sent> {
            self.db.execute(
                "INSERT INTO room_messages (author, body, reply_to, created, effect) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![author, body, reply_to, at, effect],
            )?;
            let id = self.db.last_insert_rowid();
            self.bump_room_message(id)?;
            for (position, name) in pictures.iter().enumerate() {
                let found: Option<(i64, i64)> = self
                    .db
                    .query_row(
                        "SELECT width, height FROM post_pictures WHERE name = ?1 AND account = ?2 AND post IS NULL",
                        params![name, author],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .optional()?;
                let Some((width, height)) = found else {
                    bail!("a photo on this message wasn't uploaded by you, or is used already");
                };
                self.db.execute("DELETE FROM post_pictures WHERE name = ?1", [name])?;
                self.db.execute(
                    "INSERT INTO room_pictures (name, message, position, width, height) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![name, id, position as i64, width, height],
                )?;
            }
            if let Some(gif) = gif {
                self.db.execute(
                    "INSERT INTO room_gifs (message, gif, url, preview, width, height) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![id, gif.id_text(), gif.url, gif.preview, gif.width, gif.height],
                )?;
            }
            if let Some(sticker) = sticker {
                self.sticker_keep(Spot::Room, id, sticker)?;
            }
            let mut answered = None;
            if let Some(target) = reply_to {
                let owner: Option<i64> =
                    self.db.query_row("SELECT author FROM room_messages WHERE id = ?1", [target], |row| row.get(0)).optional()?;
                if let Some(owner) = owner
                    && owner != author
                    && !self.blocked_by(owner, author)?
                {
                    self.db.execute(
                        "INSERT INTO room_notices (account, reply, actor, created) VALUES (?1, ?2, ?3, ?4)",
                        params![owner, id, author, at],
                    )?;
                    answered = Some(owner);
                }
            }
            // Everyone named hears it in the bell, once: someone answered
            // already has a notice for this message.
            let bot = self.room_bot_id()?;
            let mut tell = Vec::new();
            for &(account, _) in &named {
                self.db.execute("INSERT OR IGNORE INTO room_mentions (message, account) VALUES (?1, ?2)", params![id, account])?;
                if account == author || Some(account) == bot || Some(account) == answered || self.blocked_by(account, author)? {
                    continue;
                }
                self.db.execute(
                    "INSERT INTO room_notices (account, reply, actor, created, mention) VALUES (?1, ?2, ?3, ?4, 1)",
                    params![account, id, author, at],
                )?;
                tell.push(account);
            }
            Ok(Sent { id, tell, named: named.iter().map(|&(account, _)| account).collect() })
        })();
        match done {
            Ok(sent) => {
                self.db.execute_batch("RELEASE room_post")?;
                if let Some(target) = reply_to {
                    crate::rays::quietly("chat answer", self.rays_after_chat(target, author, true));
                }
                Ok(sent)
            }
            Err(error) => {
                self.db.execute_batch("ROLLBACK TO room_post; RELEASE room_post")?;
                Err(error)
            }
        }
    }

    /// The people `body` names with @Name, as they're found in it: names are
    /// letters, numbers and underscores, and unique whatever the case. At
    /// most `MAX_MENTIONS`; suspended accounts and the author aren't named.
    pub(crate) fn room_named(&self, author: i64, body: &str) -> Result<Vec<(i64, String)>> {
        let mut named: Vec<(i64, String)> = Vec::new();
        for name in mentioned_names(body) {
            if named.len() >= MAX_MENTIONS {
                break;
            }
            if name.eq_ignore_ascii_case(crate::room_bot::NAME) {
                self.room_bot_make()?;
            }
            let Some(account) = self.account_by_name(&name)? else { continue };
            if account == author || named.iter().any(|(a, _)| *a == account) || self.is_suspended(account)? {
                continue;
            }
            named.push((account, name));
        }
        Ok(named)
    }

    /// The people a message named, as they're called now.
    fn room_mentions(&self, message: i64) -> Result<Vec<Value>> {
        let mut statement = self.db.prepare_cached(
            "SELECT a.id, a.name, a.picture FROM room_mentions r JOIN accounts a ON a.id = r.account WHERE r.message = ?1 ORDER BY a.name",
        )?;
        let rows = statement.query_map([message], |row| {
            Ok(json!({ "id": row.get::<_, i64>(0)?, "name": row.get::<_, String>(1)?, "picture": row.get::<_, Option<String>>(2)? }))
        })?;
        self.named_faces(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// People named with @, as `{id, name, picture}`, given what they wear
    /// and what sets OrienBot and Oriens apart.
    pub(crate) fn named_faces(&self, mut people: Vec<Value>) -> Result<Vec<Value>> {
        if people.is_empty() {
            return Ok(people);
        }
        let bot = self.room_bot_id()?;
        for person in &mut people {
            self.dress(person)?;
            // OrienBot and Oriens (pets) are drawn as on their own messages.
            let id = person["id"].as_i64();
            if id.is_some() && id == bot {
                person["bot"] = json!(true);
            }
            if let Some(face) = id.map(|id| self.pet_face(id)).transpose()?.flatten() {
                person["pet"] = face;
            }
        }
        Ok(people)
    }

    /// Whom `viewer` can @ in the group chat, for the picker: Orien's bot
    /// first, then the viewer's own Orien (which may never have written
    /// there), then those who wrote there lately, the latest first, whose
    /// names start with (or else hold) `query`, and last other Oriens whose
    /// names start with it.
    pub fn room_people(&self, viewer: Option<i64>, query: &str) -> Result<Vec<Value>> {
        let query: String = query.trim().trim_start_matches('@').chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(20).collect();
        let lower = query.to_ascii_lowercase();
        let mut people = Vec::new();
        if let Ok(bot) = self.room_bot_make()
            && let Some(account) = self.account(bot)?
            && account.name.to_ascii_lowercase().contains(&lower)
        {
            people.push(json!({ "id": bot, "name": account.name, "picture": account.picture, "bot": true }));
        }
        let mut statement = self.db.prepare(&format!(
            "SELECT a.id, a.name, a.picture, p.owner = ?2 FROM pets p JOIN accounts a ON a.id = p.account
             WHERE ((p.owner = ?2 AND instr(lower(a.name), ?1) > 0) OR (?1 != '' AND substr(lower(a.name), 1, length(?1)) = ?1))
               AND NOT {} AND NOT {}
             ORDER BY p.owner = ?2 DESC, lower(a.name) LIMIT ?3",
            hidden("a.id"),
            hidden("p.owner")
        ))?;
        let oriens: Vec<(Value, bool)> = statement
            .query_map(params![lower, viewer.unwrap_or(-1), PEOPLE as i64], |row| {
                Ok((
                    json!({ "id": row.get::<_, i64>(0)?, "name": row.get::<_, String>(1)?, "picture": row.get::<_, Option<String>>(2)? }),
                    row.get::<_, bool>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let (own, others): (Vec<_>, Vec<_>) = oriens.into_iter().partition(|(_, own)| *own);
        people.extend(own.into_iter().map(|(orien, _)| orien));
        let mut statement = self.db.prepare(&format!(
            "SELECT a.id, a.name, a.picture, MAX(m.id) AS latest,
                    CASE WHEN lower(a.name) LIKE ?3 || '%' THEN 0 ELSE 1 END AS rank
             FROM room_messages m JOIN accounts a ON a.id = m.author
             WHERE m.created > ?1 AND m.removed = 0 AND a.id IS NOT ?4 AND a.id IS NOT ?5
               AND instr(lower(a.name), ?3) > 0 AND NOT {}
             GROUP BY a.id ORDER BY rank, latest DESC LIMIT ?6",
            hidden("a.id")
        ))?;
        let since = now().saturating_sub(30 * 24 * 3600) as i64;
        let rows = statement.query_map(
            params![since, viewer.unwrap_or(-1), lower, viewer, self.room_bot_id()?, PEOPLE as i64],
            |row| Ok(json!({ "id": row.get::<_, i64>(0)?, "name": row.get::<_, String>(1)?, "picture": row.get::<_, Option<String>>(2)? })),
        )?;
        for row in rows {
            let row = row?;
            if !people.iter().any(|p| p["id"] == row["id"]) {
                people.push(row);
            }
        }
        for (orien, _) in others {
            if !people.iter().any(|p| p["id"] == orien["id"]) {
                people.push(orien);
            }
        }
        people.truncate(PEOPLE);
        for person in &mut people {
            self.dress(person)?;
            if let Some(face) = person["id"].as_i64().map(|id| self.pet_face(id)).transpose()?.flatten() {
                person["pet"] = face;
            }
        }
        Ok(people)
    }

    /// When `room_here_mark` last noted this account.
    fn room_here_seen(&self, account: i64) -> Result<u64> {
        Ok(self.db.query_row("SELECT seen FROM room_presence WHERE account = ?1", [account], |row| row.get(0)).optional()?.unwrap_or(0))
    }

    /// `account` has the chat open and in front right now.
    pub fn room_here_mark(&self, account: i64) -> Result<()> {
        self.db.execute(
            "INSERT INTO room_presence (account, seen) VALUES (?1, ?2) ON CONFLICT(account) DO UPDATE SET seen = excluded.seen",
            params![account, now() as i64],
        )?;
        Ok(())
    }

    /// Who's reading the chat now, as `viewer` may see them: signed-in
    /// people only, never anyone hidden from them (blocks either way,
    /// suspended accounts). Others by name, the viewer last. `count` is
    /// everyone, `people` the first `HERE_SHOWN`.
    pub fn room_here(&self, viewer: Option<i64>) -> Result<Value> {
        let since = now().saturating_sub(HERE_FOR) as i64;
        let mut statement = self.db.prepare(&format!(
            "SELECT a.id, a.name, a.picture,
                    EXISTS (SELECT 1 FROM verified_wallets v WHERE v.account = a.id AND v.proven IS NOT NULL),
                    EXISTS (SELECT 1 FROM room_staff d WHERE d.account = a.id)
             FROM room_presence p JOIN accounts a ON a.id = p.account
             WHERE p.seen >= ?1 AND NOT {}
             ORDER BY a.id = ?2, lower(a.name), a.id",
            hidden("a.id")
        ))?;
        let rows: Vec<(i64, String, Option<String>, bool, bool)> = statement
            .query_map(params![since, viewer.unwrap_or(-1)], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let count = rows.len();
        let mut people = Vec::new();
        for (id, name, picture, verified, moderator) in rows.into_iter().take(HERE_SHOWN) {
            let mut who = json!({ "id": id, "name": name, "picture": picture, "verified": verified, "badges": self.badges(id).unwrap_or_default(), "look": self.look(id).unwrap_or(Value::Null) });
            if moderator {
                who["moderator"] = json!(true);
            }
            if Some(id) == viewer {
                who["me"] = json!(true);
            }
            people.push(who);
        }
        Ok(json!({ "people": people, "count": count }))
    }

    /// Who of `typing` the viewer may see writing, by name: never anyone
    /// hidden from them, nor an Orien whose owner is. At most five.
    pub fn room_typing(&self, viewer: Option<i64>, typing: &[i64]) -> Result<Value> {
        let mut people = Vec::new();
        for &account in typing {
            let found: Option<String> = self
                .db
                .query_row(
                    &format!(
                        "SELECT a.name FROM accounts a WHERE a.id = ?1 AND NOT {}
                           AND NOT EXISTS (SELECT 1 FROM pets p WHERE p.account = a.id AND {})",
                        hidden("a.id"),
                        hidden("p.owner")
                    ),
                    params![account, viewer.unwrap_or(-1)],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(name) = found {
                people.push(json!({ "id": account, "name": name }));
            }
            if people.len() >= 5 {
                break;
            }
        }
        Ok(json!(people))
    }

    /// Red envelopes stay up: people are opening them.
    fn not_an_envelope(&self, id: i64) -> Result<()> {
        let envelope: bool = self.db.query_row("SELECT EXISTS (SELECT 1 FROM envelopes WHERE room_message = ?1)", [id], |r| r.get(0))?;
        ensure!(!envelope, "A red envelope can't be deleted");
        Ok(())
    }

    /// Takes down `author`'s own message.
    pub fn room_remove_own(&self, author: i64, id: i64) -> Result<bool> {
        self.not_an_envelope(id)?;
        let taken = self.db.execute("UPDATE room_messages SET removed = 1 WHERE id = ?1 AND author = ?2 AND removed = 0", params![id, author])?;
        if taken == 1 {
            self.sticker_drop(Spot::Room, id)?;
            self.bump_room_message(id)?;
        }
        Ok(taken == 1)
    }

    /// Checks `author` may change their message `id` to `body`, before the
    /// new words are screened: only their own words, never a red envelope,
    /// a wheel win or a shared post. Gives the tidied words.
    pub fn room_check_edit(&self, author: i64, id: i64, body: &str) -> Result<String> {
        self.room_posting_open(author, now())?;
        self.may_talk(author)?;
        let found: Option<(String, bool)> = self
            .db
            .query_row(
                "SELECT body, EXISTS (SELECT 1 FROM room_pictures WHERE message = ?1) OR EXISTS (SELECT 1 FROM room_gifs WHERE message = ?1)
                 FROM room_messages WHERE id = ?1 AND author = ?2 AND removed = 0",
                params![id, author],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((old, media)) = found else { bail!("that message isn't yours to change") };
        let special: bool = self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM envelopes WHERE room_message = ?1) OR EXISTS (SELECT 1 FROM room_posts WHERE message = ?1)",
            [id],
            |row| row.get(0),
        )?;
        if special || self.room_wheel(id)?.is_some() || (old.is_empty() && !media) {
            bail!("only words can be edited");
        }
        if self.is_sticker(Spot::Room, id)? {
            bail!(crate::stickers::NO_EDIT);
        }
        let body = body.trim().replace("\r\n", "\n");
        if body.chars().count() > MAX_MESSAGE {
            bail!("a message is at most {MAX_MESSAGE} characters");
        }
        if body.chars().any(|c| c.is_control() && c != '\n') {
            bail!("a message can't hold control characters");
        }
        if crate::support::looks_like_phrase(&body) {
            bail!("that looks like recovery words, so it wasn't sent: never share them with anyone. Orien will never ask for them");
        }
        if body.is_empty() && !media {
            bail!("write something first, or delete the message");
        }
        Ok(body)
    }

    /// Changes the words of `author`'s message, screened already. Everyone
    /// sees the new words, marked edited. The people it names are found
    /// again, but nobody is told twice: only the first words ring the bell.
    pub fn room_edit(&self, author: i64, id: i64, body: &str) -> Result<()> {
        let body = self.room_check_edit(author, id, body)?;
        let named = self.room_named(author, &body)?;
        self.db.execute("UPDATE room_messages SET body = ?2, edited = ?3 WHERE id = ?1", params![id, body, now() as i64])?;
        self.db.execute("DELETE FROM room_mentions WHERE message = ?1", [id])?;
        for (account, _) in named {
            self.db.execute("INSERT OR IGNORE INTO room_mentions (message, account) VALUES (?1, ?2)", params![id, account])?;
        }
        self.db.execute("DELETE FROM room_links WHERE message = ?1", [id])?;
        // Its translations say the old words.
        self.db.execute("DELETE FROM room_translations WHERE message = ?1", [id])?;
        self.bump_room_message(id)?;
        Ok(())
    }

    /// Takes a message down: by a moderator, or from the dashboard (None).
    pub fn room_remove(&self, moderator: Option<i64>, id: i64) -> Result<bool> {
        if let Some(moderator) = moderator
            && !self.room_moderator(moderator)?
        {
            return Ok(false);
        }
        if let Some(actor) = moderator {
            if !self.room_founder(actor)? && self.shout_live(now())?.is_some_and(|live| live.message == id) {
                bail!("only the Founder can remove an active shout");
            }
            self.not_an_envelope(id)?;
        }
        let taken = self.db.execute("UPDATE room_messages SET removed = 1 WHERE id = ?1 AND removed = 0", [id])?;
        if taken == 1 {
            self.sticker_drop(Spot::Room, id)?;
            self.bump_room_message(id)?;
            let author: Option<i64> = self.db.query_row("SELECT author FROM room_messages WHERE id = ?1", [id], |row| row.get(0)).optional()?;
            self.room_note(moderator, "remove", author, Some(id), "")?;
        }
        Ok(taken == 1)
    }

    pub fn room_removed(&self, id: i64) -> Result<bool> {
        Ok(self.db.query_row("SELECT removed = 1 FROM room_messages WHERE id = ?1", [id], |row| row.get(0)).optional()?.unwrap_or(true))
    }

    /// Adds `emoji` from `account` to a message, or takes it back. Gives
    /// whether it is on.
    pub fn room_react(&self, account: i64, id: i64, emoji: &str) -> Result<bool> {
        Ok(self.room_reaction(account, id, emoji, false)?.on())
    }

    /// As `room_react`, or with `super_` a super reaction (supers.rs).
    pub fn room_reaction(&self, account: i64, id: i64, emoji: &str, super_: bool) -> Result<Reacted> {
        self.may_talk(account)?;
        if !is_reaction(emoji) {
            bail!("that reaction isn't an emoji");
        }
        let author: Option<i64> = self
            .db
            .query_row("SELECT author FROM room_messages WHERE id = ?1 AND removed = 0", [id], |row| row.get(0))
            .optional()?;
        let Some(author) = author else { bail!("that message is gone") };
        if self.blocked_either(author, account)? {
            bail!("that message is gone");
        }
        let reacted = self.reaction(Place::Room, id, account, emoji, super_)?;
        // Taken back, its notice goes. Made super, its author hears again
        // below, now of a super reaction; the Rays it gave stay as they were.
        if reacted != Reacted::Added {
            self.db.execute(
                "DELETE FROM room_notices WHERE reply = ?1 AND actor = ?2 AND emoji = ?3",
                params![id, account, emoji],
            )?;
        }
        if reacted == Reacted::Added {
            crate::rays::quietly("chat reaction", self.rays_after_chat(id, account, false));
        }
        // Its author hears, as for an answer (unless it's their own, or
        // they blocked whoever reacted).
        if reacted.on() && author != account && !self.blocked_by(author, account)? {
            self.db.execute(
                "INSERT INTO room_notices (account, reply, actor, created, emoji) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![author, id, account, now() as i64, emoji],
            )?;
        }
        self.bump_room_message(id)?;
        Ok(reacted)
    }

    /// Messages as `viewer` sees them, oldest first: the newest page, the
    /// page `before` a message, or what came `after` one. With `changes`,
    /// also the messages up to `after` that changed since that version.
    pub fn room_page(&self, viewer: Option<i64>, ask: &RoomAsk) -> Result<Value> {
        let limit = ask.limit.unwrap_or(PAGE).clamp(1, MOST);
        let moderator = match viewer {
            Some(viewer) => self.room_moderator(viewer)?,
            None => false,
        };
        let (range, order, key) = match (ask.after, ask.before) {
            (Some(after), _) => ("m.id > ?1", "ASC", after),
            (None, Some(before)) => ("m.id < ?1", "DESC", before),
            (None, None) => ("?1 = ?1", "DESC", 0),
        };
        let kept = if ask.spins == Some(false) { NOT_A_SPIN } else { "1" };
        let mut messages = self.room_rows(viewer, moderator, &format!("{range} AND m.removed = 0 AND {kept}"), order, key, limit + 1)?;
        let more = messages.len() > limit;
        messages.truncate(limit);
        if order == "DESC" {
            messages.reverse();
        }
        let newest: i64 = self.db.query_row("SELECT COALESCE(MAX(id), 0) FROM room_messages", [], |row| row.get(0))?;
        let mut answer = json!({
            "messages": messages,
            "more": more,
            "newest": newest,
            "version": self.room_version()?,
            // The message on top of the chat for a few minutes, if any (shout.rs).
            "shout": self.shout_view(viewer, now())?,
        });
        if let (Some(since), Some(after)) = (ask.changes, ask.after) {
            // What was sent before `after` and changed since: removed ones
            // say so, the rest come whole.
            let mut statement = self.db.prepare(&format!(
                "SELECT m.id, m.removed OR {} FROM room_messages m WHERE m.version > ?1 AND m.id <= ?3 ORDER BY m.id",
                hidden("m.author")
            ))?;
            let found: Vec<(i64, bool)> = statement
                .query_map(params![since, viewer.unwrap_or(-1), after], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            let mut changed = Vec::new();
            for (id, gone) in found {
                if gone {
                    changed.push(json!({ "id": id, "removed": true }));
                } else if let Some(message) = self.room_rows(viewer, moderator, "m.id = ?1", "ASC", id, 1)?.pop() {
                    changed.push(message);
                }
            }
            answer["changed"] = json!(changed);
        }
        Ok(answer)
    }

    /// The whole chat's messages that hold what `ask` looks for, newest
    /// first, as `viewer` sees them, without lucky wheel wins. A shared
    /// post's words count too, and the kept translations of both.
    pub fn room_search(&self, viewer: Option<i64>, ask: &SearchAsk) -> Result<Value> {
        let mut answer = json!({ "me": viewer, "messages": [], "next": null });
        let Some(words) = Words::new(&ask.q) else { return Ok(answer) };
        let (found, next) = self.search_scan(
            &words,
            &format!(
                "SELECT m.id, a.name, m.body || ' ' || COALESCE(p.body, '') || ' ' || COALESCE(t.body, '') || ' ' || COALESCE(pt.body, '')
                 FROM room_messages m JOIN accounts a ON a.id = m.author
                 LEFT JOIN room_posts s ON s.message = m.id LEFT JOIN posts p ON p.id = s.post AND p.removed = 0
                 LEFT JOIN room_translations t ON t.message = m.id AND t.lang = ?3 AND t.at >= m.edited
                 LEFT JOIN post_translations pt ON pt.message = p.id AND pt.lang = ?3
                 WHERE m.id < ?1 AND m.removed = 0 AND {NOT_A_SPIN} AND NOT {}
                 ORDER BY m.id DESC",
                hidden("m.author")
            ),
            params![ask.before.unwrap_or(i64::MAX), viewer.unwrap_or(-1), ask.lang],
        )?;
        let moderator = match viewer {
            Some(viewer) => self.room_moderator(viewer)?,
            None => false,
        };
        let mut messages = Vec::with_capacity(found.len());
        for id in found {
            let Some(mut message) = self.room_rows(viewer, moderator, "m.id = ?1", "ASC", id, 1)?.pop() else { continue };
            if let Some(words) = self.kept_translation(crate::translate::Place::Room, id, &ask.lang)? {
                message["translated"] = json!(words);
            }
            if let Some(post) = message["post"]["id"].as_i64().filter(|_| message["post"]["gone"] != true)
                && let Some(words) = self.kept_translation(crate::translate::Place::Post, post, &ask.lang)?
            {
                message["post_translated"] = json!(words);
            }
            // A post by someone the viewer doesn't see is gone for them, so
            // its words must not be what found it.
            if message["post"].is_object() {
                let said = [&message["body"], &message["post"]["body"], &message["translated"], &message["post_translated"]].map(|text| text.as_str().unwrap_or_default()).join(" ");
                if !words.fit(message["author"]["name"].as_str().unwrap_or_default(), &said) {
                    continue;
                }
            }
            messages.push(message);
        }
        answer["messages"] = json!(messages);
        answer["next"] = json!(next);
        Ok(answer)
    }

    /// Messages matching `filter` (?1 is `key`, ?2 the viewer), up to `limit`.
    pub(crate) fn room_rows(&self, viewer: Option<i64>, moderator: bool, filter: &str, order: &str, key: i64, limit: usize) -> Result<Vec<Value>> {
        let viewer = viewer.unwrap_or(-1);
        let mut statement = self.db.prepare(&format!(
            "SELECT m.id, m.author, a.name, a.picture, m.body, m.reply_to, m.created,
                    EXISTS (SELECT 1 FROM verified_wallets v WHERE v.account = m.author AND v.proven IS NOT NULL),
                    EXISTS (SELECT 1 FROM room_all_bans b WHERE b.account = m.author),
                    EXISTS (SELECT 1 FROM room_staff d WHERE d.account = m.author),
                    m.edited, m.effect
             FROM room_messages m JOIN accounts a ON a.id = m.author
             WHERE {filter} AND NOT {}
             ORDER BY m.id {order} LIMIT {limit}",
            hidden("m.author")
        ))?;
        type Row = (i64, i64, String, Option<String>, String, Option<i64>, i64, bool, bool, bool, i64, Option<String>);
        let rows: Vec<Row> = statement
            .query_map(params![key, viewer], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                    row.get(9)?,
                    row.get(10)?,
                    row.get(11)?,
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut messages = Vec::with_capacity(rows.len());
        let bot = self.room_bot_id()?;
        for (id, author, name, picture, body, reply_to, created, verified, banned, is_moderator, edited, effect) in rows {
            let reply_to = match reply_to {
                Some(target) => self.room_quote(target, viewer)?,
                None => None,
            };
            let mut counts =
                self.db.prepare_cached("SELECT emoji, COUNT(*), MAX(account = ?2) FROM room_reactions WHERE message = ?1 GROUP BY emoji ORDER BY MIN(rowid)")?;
            let mut reactions: Vec<Value> = counts
                .query_map(params![id, viewer], |row| {
                    Ok(json!({ "emoji": row.get::<_, String>(0)?, "count": row.get::<_, i64>(1)?, "me": row.get::<_, bool>(2)? }))
                })?
                .collect::<rusqlite::Result<_>>()?;
            let mut names = self.reactor_names(true, id)?;
            for reaction in &mut reactions {
                let emoji = reaction["emoji"].as_str().unwrap_or_default().to_string();
                reaction["names"] = json!(names.remove(&emoji).unwrap_or_default());
            }
            self.mark_supers(Place::Room, id, viewer, &mut reactions)?;
            let badges = self.badges(author).unwrap_or_default();
            let look = self.look(author).unwrap_or(Value::Null);
            let mut who = json!({ "id": author, "name": name, "picture": picture, "verified": verified, "badges": badges, "look": look });
            if Some(author) == bot {
                who["bot"] = json!(true);
            }
            // An Orien: the apps draw its face from its seed.
            if let Some(face) = self.pet_face(author)? {
                who["pet"] = face;
            }
            // Only moderators see who is banned.
            if moderator && banned {
                who["banned"] = json!(true);
            }
            // Everyone sees who the moderators are.
            if is_moderator {
                who["moderator"] = json!(true);
            }
            let wheel = self.room_wheel(id)?;
            messages.push(json!({
                "id": id,
                "author": who,
                "body": body,
                "pictures": self.room_pictures(id)?,
                "gif": self.room_gif(id)?,
                // A sticker of its author's Orien, drawn in place of the words.
                "sticker": self.sticker_of(Spot::Room, id)?,
                "link": self.room_link(id)?,
                "reply_to": reply_to,
                "mentions": self.room_mentions(id)?,
                "reactions": reactions,
                "created": created,
                "mine": author == viewer,
                "envelope": self.room_envelope(id, viewer)?,
                "wheel": wheel.as_ref().filter(|(key, _)| *key == "wheel").map(|(_, win)| win),
                // A Rays win; apps from before only read `wheel` and show the words.
                "wheel_rays": wheel.as_ref().filter(|(key, _)| *key == "wheel_rays").map(|(_, win)| win),
                "rays": self.room_rays(id)?,
                // A crew's recruiting win, drawn as a card.
                "crew": self.room_crew(id)?,
                // What it has earned its author in Rays, shown to everyone.
                "earned": self.message_rays(id, author)?,
            }));
            if edited > 0 {
                messages.last_mut().expect("just pushed")["edited"] = json!(edited);
            }
            // The send effect its author picked, played as it lands.
            if let Some(effect) = effect {
                messages.last_mut().expect("just pushed")["effect"] = json!(effect);
            }
            // A Community post shared here: shown as a card. A message that
            // is only the post says so in words too, for apps without cards.
            if let Some(post) = self.room_shared_post(id, (viewer >= 0).then_some(viewer))? {
                let message = messages.last_mut().expect("just pushed");
                if message["body"].as_str().is_some_and(str::is_empty) {
                    message["body"] = json!(crate::social::shared_words(&post));
                    message["post_only"] = json!(true);
                }
                message["post"] = post;
            }
        }
        Ok(messages)
    }

    /// The start of an answered message, if `viewer` can still see it.
    fn room_quote(&self, target: i64, viewer: i64) -> Result<Option<Value>> {
        let found: Option<(String, String)> = self
            .db
            .query_row(
                &format!(
                    "SELECT a.name, m.body FROM room_messages m JOIN accounts a ON a.id = m.author
                     WHERE m.id = ?1 AND m.removed = 0 AND NOT {}",
                    hidden("m.author")
                ),
                params![target, viewer],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((name, body)) = found else { return Ok(None) };
        let words: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut short: String = words.chars().take(QUOTE).collect();
        if short.chars().count() < words.chars().count() {
            short.push('…');
        }
        if short.is_empty() {
            short = if self.room_gif(target)?.is_some() { "GIF".into() } else { "Photo".into() };
        }
        Ok(Some(json!({ "id": target, "author_name": name, "body": short })))
    }

    fn room_pictures(&self, message: i64) -> Result<Vec<Value>> {
        let mut statement = self.db.prepare_cached("SELECT name, width, height FROM room_pictures WHERE message = ?1 ORDER BY position")?;
        let rows = statement.query_map([message], |row| {
            Ok(json!({ "name": row.get::<_, String>(0)?, "width": row.get::<_, i64>(1)?, "height": row.get::<_, i64>(2)? }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn room_gif(&self, message: i64) -> Result<Option<Value>> {
        Ok(self
            .db
            .query_row("SELECT gif, url, preview, width, height FROM room_gifs WHERE message = ?1", [message], |row| {
                Ok(json!({
                    "id": row.get::<_, String>(0)?,
                    "url": row.get::<_, String>(1)?,
                    "preview": row.get::<_, String>(2)?,
                    "width": row.get::<_, i64>(3)?,
                    "height": row.get::<_, i64>(4)?,
                }))
            })
            .optional()?)
    }

    /// The bell's lines for answers to `account`'s messages since `from`:
    /// one per message answered, with everyone who answered it. With
    /// `reacts`, reactions to them too: one line per message, with everyone
    /// who reacted and their emoji.
    pub(crate) fn room_notices(&self, account: i64, from: u64, seen_at: u64, reacts: bool) -> Result<Vec<Value>> {
        let mut statement = self.db.prepare(&format!(
            "SELECT n.reply, r.reply_to, n.created, a.name, a.picture, r.body
             FROM room_notices n
             JOIN room_messages r ON r.id = n.reply
             JOIN accounts a ON a.id = n.actor
             WHERE n.account = ?1 AND n.created > ?3 AND r.removed = 0 AND n.emoji = '' AND n.mention = 0 AND NOT {}
             ORDER BY n.created DESC, n.id DESC",
            hidden("n.actor")
        ))?;
        let rows: Vec<(i64, Option<i64>, i64, String, Option<String>, String)> = statement
            .query_map(params![account, account, from as i64], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut lines: Vec<Value> = Vec::new();
        for (reply, answered, created, name, picture, body) in rows {
            let found = lines.iter_mut().find(|line| line["reply_to"] == json!(answered));
            match found {
                Some(line) => {
                    if created as u64 > seen_at {
                        line["unseen"] = json!(true);
                    }
                    let people = line["people"].as_array_mut().expect("a list");
                    if !people.iter().any(|p| p["name"] == name) {
                        if people.len() < 3 {
                            people.push(json!({ "name": name, "picture": picture }));
                        } else {
                            line["others"] = json!(line["others"].as_i64().unwrap_or(0) + 1);
                        }
                    }
                }
                None => {
                    let words: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
                    let cut: String = words.chars().take(90).collect();
                    let text = if cut.chars().count() < words.chars().count() { format!("{cut}…") } else { cut };
                    lines.push(json!({
                        "kind": "room_reply",
                        "message": reply,
                        "reply_to": answered,
                        "text": text,
                        "time": created,
                        "unseen": created as u64 > seen_at,
                        "people": [{ "name": name, "picture": picture }],
                        "others": 0,
                        "emojis": [],
                    }));
                }
            }
        }
        if reacts {
            lines.extend(self.room_react_notices(account, from, seen_at)?);
        }
        Ok(lines)
    }

    /// Messages naming `account` with @ since `from`, a line each.
    pub(crate) fn room_mention_notices(&self, account: i64, from: u64, seen_at: u64) -> Result<Vec<Value>> {
        let mut statement = self.db.prepare(&format!(
            "SELECT n.reply, n.created, a.name, a.picture, r.body
             FROM room_notices n
             JOIN room_messages r ON r.id = n.reply
             JOIN accounts a ON a.id = n.actor
             WHERE n.account = ?1 AND n.created > ?3 AND r.removed = 0 AND n.mention = 1 AND NOT {}
             ORDER BY n.created DESC, n.id DESC",
            hidden("n.actor")
        ))?;
        let rows: Vec<(i64, i64, String, Option<String>, String)> = statement
            .query_map(params![account, account, from as i64], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows
            .into_iter()
            .map(|(message, created, name, picture, body)| {
                json!({
                    "kind": "room_mention",
                    "message": message,
                    "text": short(&body, 90),
                    "time": created,
                    "unseen": created as u64 > seen_at,
                    "people": [{ "name": name, "picture": picture }],
                    "others": 0,
                    "emojis": [],
                })
            })
            .collect())
    }

    /// Reactions to `account`'s messages since `from`, a line per message;
    /// `super` on a line with a super reaction (supers.rs).
    fn room_react_notices(&self, account: i64, from: u64, seen_at: u64) -> Result<Vec<Value>> {
        let mut statement = self.db.prepare(&format!(
            "SELECT n.reply, n.created, n.emoji, a.name, a.picture, r.body,
                    EXISTS (SELECT 1 FROM super_reactions s
                            WHERE s.place = 'room' AND s.target = n.reply AND s.account = n.actor AND s.emoji = n.emoji)
             FROM room_notices n
             JOIN room_messages r ON r.id = n.reply
             JOIN accounts a ON a.id = n.actor
             WHERE n.account = ?1 AND n.created > ?3 AND r.removed = 0 AND n.emoji != '' AND NOT {}
             ORDER BY n.created DESC, n.id DESC",
            hidden("n.actor")
        ))?;
        // The message, when, the emoji, who (name, picture), the message's words, and whether super.
        type Row = (i64, i64, String, String, Option<String>, String, bool);
        let rows: Vec<Row> = statement
            .query_map(params![account, account, from as i64], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut lines: Vec<Value> = Vec::new();
        for (message, created, emoji, name, picture, body, super_) in rows {
            let index = match lines.iter().position(|line| line["message"] == json!(message)) {
                Some(index) => index,
                None => {
                    let words: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
                    let cut: String = words.chars().take(90).collect();
                    let text = if cut.chars().count() < words.chars().count() { format!("{cut}…") } else { cut };
                    lines.push(json!({
                        "kind": "room_react",
                        "message": message,
                        "text": text,
                        "time": created,
                        "unseen": false,
                        "people": [],
                        "others": 0,
                        "emojis": [],
                    }));
                    lines.len() - 1
                }
            };
            let line = &mut lines[index];
            if created as u64 > seen_at {
                line["unseen"] = json!(true);
            }
            if super_ {
                line["super"] = json!(true);
            }
            let people = line["people"].as_array_mut().expect("a list");
            if !people.iter().any(|p| p["name"] == name) {
                if people.len() < 3 {
                    people.push(json!({ "name": name, "picture": picture }));
                } else {
                    line["others"] = json!(line["others"].as_i64().unwrap_or(0) + 1);
                }
            }
            let emojis = line["emojis"].as_array_mut().expect("a list");
            if !emojis.iter().any(|e| e == &emoji) {
                emojis.push(json!(emoji));
            }
        }
        Ok(lines)
    }
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/room/messages", get(page).post(send))
        .route("/api/market/room/messages/{id}", axum::routing::delete(remove).put(edit))
        .route("/api/market/room/search", get(search))
        .route("/api/market/room/typing", post(typing))
        .route("/api/market/room/messages/{id}/react", post(react))
        .route("/api/market/room/read", post(mark_read))
        .route("/api/market/room/people", get(people))
        .route("/api/market/room/bans", get(bans).post(ban))
        .route("/api/market/room/bans/{account}", axum::routing::delete(lift))
        .route("/api/market/room/shout", get(crate::shout::info).delete(crate::shout::end))
        .route("/api/market/room/messages/{id}/shout", post(crate::shout::shout))
}

#[derive(Deserialize, Default)]
pub struct RoomAsk {
    after: Option<i64>,
    before: Option<i64>,
    limit: Option<usize>,
    /// The `version` of the app's last look: what changed since comes back
    /// in `changed` (only with `after`).
    changes: Option<i64>,
    /// `false` leaves lucky wheel wins out of `messages`: the newest one
    /// that is news, for the dot on Messages.
    spins: Option<bool>,
    /// The chat is open and in front: count the reader as here.
    #[serde(default)]
    here: bool,
}

async fn page(State(app): State<Arc<App>>, headers: HeaderMap, Query(ask): Query<RoomAsk>) -> Result<Response, Failure> {
    let viewer = app.signed_in(&headers).ok();
    if ask.here
        && let Some(viewer) = viewer
    {
        let (seen, at) = (app.reading()?.room_here_seen(viewer)?, now());
        if seen + HERE_FOR <= at {
            app.store().room_here_mark(viewer)?;
        } else if seen + HERE_AGAIN <= at {
            app.save_later("cannot note who is in the chat", move |store| store.room_here_mark(viewer));
        }
    }
    let store = app.reading()?;
    let mut answer = store.room_page(viewer, &ask)?;
    answer["here"] = store.room_here(viewer)?;
    answer["typing"] = store.room_typing(viewer, &app.typing.who(crate::typing::Place::Room, viewer))?;
    answer["reactions"] = json!(REACTIONS);
    answer["max"] = json!(MAX_MESSAGE);
    answer["max_pictures"] = json!(MAX_PICTURES);
    answer["you"] = match viewer {
        Some(id) => match store.account(id)? {
            Some(account) => {
                let verified = !store.verified_wallets(id)?.is_empty();
                json!({
                    "id": id,
                    "name": account.name,
                    "picture": account.picture,
                    "verified": verified,
                    "moderator": store.room_moderator(id)?,
                    "banned": store.room_banned(id)?,
                })
            }
            None => Value::Null,
        },
        None => Value::Null,
    };
    // Each reader's answer leaves out whom they blocked.
    Ok(([(axum::http::header::CACHE_CONTROL, "private, no-store")], Json(answer)).into_response())
}

/// Looks through the whole chat, for anyone who can read it.
async fn search(State(app): State<Arc<App>>, headers: HeaderMap, Query(ask): Query<SearchAsk>) -> Result<Response, Failure> {
    let viewer = app.signed_in(&headers).ok();
    let answer = app.reading()?.room_search(viewer, &ask)?;
    Ok(([(axum::http::header::CACHE_CONTROL, "private, no-store")], Json(answer)).into_response())
}

#[derive(Deserialize)]
pub struct NewMessage {
    #[serde(default)]
    body: String,
    /// Photos uploaded first through /api/market/community/pictures.
    #[serde(default)]
    pictures: Vec<String>,
    gif: Option<Gif>,
    reply_to: Option<i64>,
    /// A Community post to share, shown as a card.
    post: Option<i64>,
    /// A sticker of the sender's own Orien, by mood (stickers.rs), sent on
    /// its own in place of words, photos or a GIF.
    #[serde(default)]
    sticker: Option<String>,
    #[serde(default)]
    client_id: Option<String>,
    /// A send effect from the Rays shop that the author owns ("send-confetti"),
    /// played for everyone as the message lands. Not for a shared post.
    #[serde(default)]
    effect: Option<String>,
    /// Send it as a shout: on top of the chat for a few minutes, for Rays
    /// (shout.rs). If it can't be one, nothing is sent.
    #[serde(default)]
    shout: bool,
}

async fn send(State(app): State<Arc<App>>, headers: HeaderMap, Json(given): Json<NewMessage>) -> Result<Response, Failure> {
    let author = app.signed_in(&headers)?;
    let mark = Mark::new(author, "room", &given.client_id);
    let shout = given.shout;
    let again = |mark: &Mark| {
        let store = app.store();
        let Some(id) = store.sent_before(mark)? else { return Ok(None) };
        let mut answer = json!({ "id": id, "bot": false });
        if shout {
            start_shout(&store, author, id, &mut answer)?;
        }
        Ok(Some(Json(answer).into_response()))
    };
    app.sends.once(mark.clone(), again, send_once(app.clone(), author, given, mark)).await
}

/// Makes a message just sent the shout it was sent as, and says so in `answer`.
/// One that is a shout already isn't paid for again.
fn start_shout(store: &Store, author: i64, message: i64, answer: &mut Value) -> Result<(), Failure> {
    let at = now();
    let started = if store.was_shouted(message)? { Ok(()) } else { store.shout_start(author, message, at).map(|_| ()) };
    match started {
        Ok(()) => answer["shout"] = store.shout_view(Some(author), at)?,
        // Someone else's started in the moment between: a normal message.
        Err(error) => {
            answer["shout"] = Value::Null;
            answer["shout_error"] = json!(error.to_string());
        }
    }
    Ok(())
}

async fn send_once(app: Arc<App>, author: i64, given: NewMessage, mark: Option<Mark>) -> Result<Response, Failure> {
    let _writer = app.writers.lock(author).await;
    // A shout that can't start sends nothing, so the writer can choose.
    if given.shout
        && let Some(not) = app.store().shout_why_not(author, now())?
    {
        return Err(Failure::Refused(not.reason));
    }
    let shout = given.shout;
    let mut answer = send_message(app.clone(), author, given, mark.as_ref()).await?;
    if shout {
        let id = answer["id"].as_i64().unwrap_or_default();
        start_shout(&app.store(), author, id, &mut answer)?;
    }
    Ok(Json(answer).into_response())
}

async fn send_message(app: Arc<App>, author: i64, given: NewMessage, mark: Option<&Mark>) -> Result<Value, Failure> {
    // A sticker's words are always the same: nothing to screen or preview,
    // and nobody named in them.
    if let Some(mood) = &given.sticker {
        crate::stickers::alone(&given.body, &given.pictures, given.gif.is_some() || given.post.is_some()).map_err(refused)?;
        let sent = app.store().send_marked(mark, |s| s.room_send_sticker(author, mood, given.reply_to), |sent| sent.id).map_err(refused)?;
        app.typing.mark(crate::typing::Place::Room, author, false);
        return Ok(json!({ "id": sent.id, "bot": false }));
    }
    if let Some(post) = given.post {
        let text = given.body.trim().to_string();
        if !text.is_empty() {
            app.store().room_check(author, &text, &[], None, None).map_err(refused)?;
        }
        let nudge = crate::spam::check(&app, author, crate::spam::Place::Room(None), &text, text.clone()).await?;
        let id = app.store().send_marked(mark, |s| s.room_share_post(author, &text, post), |id| *id).map_err(refused)?;
        return Ok(crate::spam::receipt(json!({ "id": id, "bot": false }), nudge));
    }
    let text = {
        let store = app.store();
        let text = store.room_check(author, &given.body, &given.pictures, given.gif.as_ref(), given.reply_to).map_err(refused)?;
        store.send_effect(author, given.effect.as_deref()).map_err(refused)?;
        text
    };
    let nudge = crate::spam::check(&app, author, crate::spam::Place::Room(given.reply_to), &text, text.clone()).await?;
    let sent = app
        .store()
        .send_marked(mark, |s| {
            s.room_send_with(author, &given.body, &given.pictures, given.gif.as_ref(), given.reply_to, given.effect.as_deref())
        }, |sent| sent.id)
        .map_err(refused)?;
    let id = sent.id;
    app.typing.mark(crate::typing::Place::Room, author, false);
    // The first link's preview, as for a post: the message redraws once
    // it's fetched.
    if let Some(link) = crate::links::first_link(&given.body)
        && app.store().link_room_message(id, &link).unwrap_or(false)
    {
        let app = app.clone();
        tokio::task::spawn_blocking(move || crate::community::preview(&app, &link));
    }
    // Everyone named hears it on their phone, as a community notice.
    if !sent.tell.is_empty() {
        let name = app.store().account(author)?.map(|a| a.name).unwrap_or_default();
        let said = short(&given.body, 100);
        for account in &sent.tell {
            app.tell(crate::push::Event {
                account: *account,
                address: None,
                body: format!("{name} mentioned you in the Orien group chat: {said}"),
                kind: "community",
                open: json!({ "room": id }),
            });
        }
    }
    // Named Orien's bot, or answered it: it answers in a moment.
    let bot = crate::room_bot::asked(&app, author, id, &sent.named, given.reply_to);
    // Named an Orien, or answered one: on a day it was fed, it answers.
    crate::pets::room_asked(&app, author, id, &sent.named, given.reply_to);
    Ok(crate::spam::receipt(json!({ "id": id, "bot": bot }), nudge))
}

#[derive(Deserialize)]
pub struct NewWords {
    body: String,
}

/// Changes the words of one's own message; the new words are screened as
/// any message is.
async fn edit(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(given): Json<NewWords>) -> Result<Response, Failure> {
    let author = app.signed_in(&headers)?;
    let _writer = app.writers.lock(author).await;
    let text = app.store().room_check_edit(author, id, &given.body).map_err(refused)?;
    let nudge = crate::spam::check(&app, author, crate::spam::Place::Edit(id), &text, text.clone()).await?;
    app.store().room_edit(author, id, &text).map_err(refused)?;
    if let Some(link) = crate::links::first_link(&text)
        && app.store().link_room_message(id, &link).unwrap_or(false)
    {
        let app = app.clone();
        tokio::task::spawn_blocking(move || crate::community::preview(&app, &link));
    }
    Ok(Json(crate::spam::receipt(json!({ "edited": true }), nudge)).into_response())
}

#[derive(Deserialize)]
pub struct TypingNow {
    /// False when they stopped (cleared the box); sending stops it too.
    #[serde(default = "yes")]
    on: bool,
}

fn yes() -> bool {
    true
}

/// The signed-in person is writing in the group chat (or stopped).
async fn typing(State(app): State<Arc<App>>, headers: HeaderMap, Json(given): Json<TypingNow>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    app.store().may_talk(account).map_err(refused)?;
    app.typing.mark(crate::typing::Place::Room, account, given.on);
    Ok(Json(json!({})).into_response())
}

#[derive(Deserialize)]
pub struct PeopleAsk {
    #[serde(default)]
    q: String,
}

/// Whom to offer when someone types @.
async fn people(State(app): State<Arc<App>>, headers: HeaderMap, Query(ask): Query<PeopleAsk>) -> Result<Response, Failure> {
    let viewer = app.signed_in(&headers).ok();
    let people = app.store().room_people(viewer, &ask.q)?;
    Ok(([(axum::http::header::CACHE_CONTROL, "private, no-store")], Json(json!({ "people": people }))).into_response())
}

#[derive(Deserialize)]
pub struct Read {
    id: i64,
}

/// Read up to a message, on one device: the others see it in /me.
async fn mark_read(State(app): State<Arc<App>>, headers: HeaderMap, Json(given): Json<Read>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let read = app.store().room_mark_read(account, given.id)?;
    Ok(Json(json!({ "read": read })).into_response())
}

async fn remove(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Response, Failure> {
    let author = app.signed_in(&headers)?;
    let store = app.store();
    // Your own, or anyone's for a moderator.
    if !store.room_remove_own(author, id).map_err(crate::api::refused)? && !store.room_remove(Some(author), id).map_err(crate::api::refused)? {
        return Err(Failure::NotFound);
    }
    Ok(Json(json!({ "removed": true })).into_response())
}

/// Moderators only: who is banned.
async fn bans(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let me = app.signed_in(&headers)?;
    let store = app.store();
    if !store.room_moderator(me)? {
        return Err(Failure::NotFound);
    }
    Ok(([(axum::http::header::CACHE_CONTROL, "private, no-store")], Json(json!({ "bans": store.room_bans()? }))).into_response())
}

#[derive(Deserialize)]
pub struct NewBan {
    account: i64,
    #[serde(default)]
    reason: String,
}

async fn ban(State(app): State<Arc<App>>, headers: HeaderMap, Json(given): Json<NewBan>) -> Result<Response, Failure> {
    let me = app.signed_in(&headers)?;
    app.store().room_ban(Some(me), given.account, &given.reason).map_err(refused)?;
    Ok(Json(json!({ "banned": true })).into_response())
}

async fn lift(State(app): State<Arc<App>>, headers: HeaderMap, Path(account): Path<i64>) -> Result<Response, Failure> {
    let me = app.signed_in(&headers)?;
    if !app.store().room_unban(Some(me), account).map_err(refused)? {
        return Err(Failure::NotFound);
    }
    Ok(Json(json!({ "lifted": true })).into_response())
}

#[derive(Deserialize)]
pub struct Reaction {
    emoji: String,
    /// A super reaction, paid with Rays (supers.rs).
    #[serde(default, rename = "super")]
    super_: bool,
}

async fn react(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(given): Json<Reaction>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let store = app.store();
    let reacted = store.room_reaction(account, id, &given.emoji, given.super_).map_err(refused)?;
    if given.super_ {
        return Ok(Json(store.super_answer(account)?).into_response());
    }
    Ok(Json(json!({ "on": reacted.on() })).into_response())
}

#[cfg(test)]
mod tests {
    use super::RoomAsk;
    use crate::store::Store;

    fn people() -> (Store, i64, i64, i64) {
        let store = Store::in_memory().unwrap();
        let mut ids = Vec::new();
        for (i, name) in ["Maya", "Sam", "Ana"].iter().enumerate() {
            let id = store.create_account_with_email(name, &format!("{name}@example.com")).unwrap().id;
            if i < 2 {
                store.verified_wallet_for_tests(id, &format!("{i}").repeat(64)).unwrap();
            }
            ids.push(id);
        }
        (store, ids[0], ids[1], ids[2])
    }

    fn ask(after: Option<i64>, before: Option<i64>, limit: Option<usize>, changes: Option<i64>) -> RoomAsk {
        RoomAsk { after, before, limit, changes, spins: None, here: false }
    }

    #[test]
    fn reading_is_kept_for_every_device() {
        let (store, maya, sam, _ana) = people();
        assert_eq!(store.room_read(sam).unwrap(), 0);
        let first = store.room_send(maya, "one", &[], None, None).unwrap();
        let second = store.room_send(maya, "two", &[], None, None).unwrap();
        assert_eq!(store.room_mark_read(sam, second).unwrap(), second);
        // An older device catching up never moves it back, nor past the newest.
        assert_eq!(store.room_mark_read(sam, first).unwrap(), second);
        assert_eq!(store.room_mark_read(sam, second + 50).unwrap(), second);
        assert_eq!(store.room_read(maya).unwrap(), 0);
    }

    #[test]
    fn only_verified_accounts_talk_and_everyone_reads() {
        let (store, maya, _sam, ana) = people();
        let id = store.room_send(maya, "  gm everyone  ", &[], None, None).unwrap();
        assert!(store.room_send(ana, "hello", &[], None, None).unwrap_err().to_string().contains("verify"));
        assert!(store.room_react(ana, id, "🔥").is_err());
        assert!(store.room_send(maya, "   ", &[], None, None).is_err());
        assert!(store.room_send(maya, &"x".repeat(501), &[], None, None).is_err());
        let page = store.room_page(None, &RoomAsk::default()).unwrap();
        let messages = page["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0]["body"], "gm everyone");
        assert_eq!(messages[0]["author"]["name"], "Maya");
        assert_eq!(messages[0]["author"]["verified"], true);
        assert_eq!(messages[0]["mine"], false);
        assert_eq!(page["newest"], id);
    }

    fn look(store: &Store, viewer: Option<i64>, q: &str, before: Option<i64>) -> (Vec<String>, Option<i64>) {
        let answer = store.room_search(viewer, &crate::chat_search::SearchAsk { q: q.into(), before, ..Default::default() }).unwrap();
        let bodies = answer["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap().to_string()).collect();
        (bodies, answer["next"].as_i64())
    }

    #[test]
    fn a_search_reads_the_whole_chat_as_the_reader_sees_it() {
        let (store, maya, sam, _ana) = people();
        let first = store.room_send(maya, "The first checkpoint paid its rewards", &[], None, None).unwrap();
        for i in 0..120 {
            store.room_send(sam, &format!("chatter {i}"), &[], None, None).unwrap();
            store.db.execute("UPDATE room_messages SET created = created - 120", []).unwrap();
        }
        let gone = store.room_send(sam, "rewards again", &[], None, None).unwrap();
        // Any order, any case, further back than any page.
        assert_eq!(look(&store, None, "REWARDS checkpoint", None), (vec!["The first checkpoint paid its rewards".into()], None));
        assert_eq!(look(&store, Some(sam), "rewards", None).0, ["rewards again", "The first checkpoint paid its rewards"]);
        assert_eq!(look(&store, Some(sam), "@maya", None).0.len(), 1);
        assert!(look(&store, None, "", None).0.is_empty() && look(&store, None, "nothing like it", None).0.is_empty());
        // A page at a time.
        let (page, next) = look(&store, None, "chatter", None);
        assert_eq!((page.len(), page[0].as_str()), (crate::chat_search::FOUND, "chatter 119"));
        assert_eq!(look(&store, None, "chatter", next).0[0], "chatter 89");

        store.room_remove_own(sam, gone).unwrap();
        assert_eq!(look(&store, Some(sam), "rewards", None).0.len(), 1, "removed ones are gone");
        // Nor what someone who blocked the reader said, either way.
        store.block_account(maya, sam, true).unwrap();
        assert!(look(&store, Some(sam), "rewards", None).0.is_empty());
        assert_eq!(look(&store, None, "rewards", Some(first + 1)).0.len(), 1);
    }

    #[test]
    fn a_search_finds_kept_translations_in_the_readers_language() {
        let (store, maya, sam, _ana) = people();
        let id = store.room_send(sam, "\u{7248}\u{4e3b}\u{6bd4}\u{9a74}\u{90fd}\u{80fd}\u{5e72}", &[], None, None).unwrap();
        let translate = |lang: &str, body: &str| {
            store.db.execute("INSERT OR REPLACE INTO room_translations (message, lang, body, at) VALUES (?1, ?2, ?3, ?4)", rusqlite::params![id, lang, body, crate::store::now() as i64]).unwrap();
        };
        translate("en", "The admin works harder than a donkey");
        translate("de", "Der Admin arbeitet mehr als ein Esel");
        let find = |q: &str, lang: &str| {
            store.room_search(Some(maya), &crate::chat_search::SearchAsk { q: q.into(), before: None, lang: lang.into() }).unwrap()["messages"].clone()
        };
        assert_eq!(find("DONKEY admin", "en")[0]["translated"], "The admin works harder than a donkey");
        assert_eq!(find("\u{9a74}", "en").as_array().unwrap().len(), 1, "its own words still do");
        for (q, lang) in [("donkey", "de"), ("donkey", ""), ("esel", "en")] {
            assert!(find(q, lang).as_array().unwrap().is_empty(), "{q} {lang}");
        }
        store.room_edit(sam, id, "\u{4eca}\u{5929}").unwrap();
        assert!(find("donkey", "en").as_array().unwrap().is_empty(), "edited since");
    }

    #[test]
    fn an_answer_redraws_the_message_it_answers_with_its_rays() {
        let (store, maya, sam, _ana) = people();
        let asked = store.room_send(sam, "When will this be able to cross-chain?", &[], None, None).unwrap();
        let version = store.room_page(Some(maya), &ask(None, None, None, None)).unwrap()["version"].as_i64().unwrap();
        store.room_send(maya, "No cross-chain plans right now.", &[], None, Some(asked)).unwrap();
        let poll = store.room_page(Some(maya), &ask(Some(asked), None, None, Some(version))).unwrap();
        let changed = poll["changed"].as_array().unwrap();
        assert_eq!(changed.len(), 1, "{changed:#?}");
        assert_eq!(changed[0]["earned"], 0.5);
    }

    #[test]
    fn pages_come_oldest_first_and_polls_see_whats_new_and_changed() {
        let (store, maya, sam, _ana) = people();
        let mut ids = Vec::new();
        for i in 0..7 {
            let who = if i % 2 == 0 { maya } else { sam };
            ids.push(store.room_send(who, &format!("message {i}"), &[], None, None).unwrap());
            store.db.execute("UPDATE room_messages SET created = created - 120", []).unwrap();
        }
        let bodies = |page: &serde_json::Value| page["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let newest = store.room_page(Some(maya), &ask(None, None, Some(3), None)).unwrap();
        assert_eq!(bodies(&newest), ["message 4", "message 5", "message 6"]);
        assert_eq!(newest["more"], true);
        let older = store.room_page(Some(maya), &ask(None, Some(ids[4]), Some(3), None)).unwrap();
        assert_eq!(bodies(&older), ["message 1", "message 2", "message 3"]);
        let oldest = store.room_page(Some(maya), &ask(None, Some(ids[1]), Some(3), None)).unwrap();
        assert_eq!((bodies(&oldest), oldest["more"].clone()), (vec!["message 0".to_string()], serde_json::json!(false)));

        let version = newest["version"].as_i64().unwrap();
        store.room_react(sam, ids[6], "🔥").unwrap();
        store.room_remove_own(maya, ids[4]).unwrap();
        assert!(!store.room_remove_own(maya, ids[5]).unwrap(), "only your own");
        let new = store.room_send(sam, "message 7", &[], None, Some(ids[6])).unwrap();
        let poll = store.room_page(Some(maya), &ask(Some(ids[6]), None, None, Some(version))).unwrap();
        assert_eq!(bodies(&poll), ["message 7"]);
        assert_eq!(poll["messages"][0]["reply_to"]["author_name"], "Maya");
        assert_eq!(poll["messages"][0]["reply_to"]["body"], "message 6");
        let changed = poll["changed"].as_array().unwrap();
        assert_eq!(changed.len(), 2, "{changed:#?}");
        assert_eq!(changed[0], serde_json::json!({ "id": ids[4], "removed": true }));
        assert_eq!(changed[1]["reactions"], serde_json::json!([{ "emoji": "🔥", "count": 1, "me": false, "names": ["Sam"] }]));
        let again = store.room_page(Some(maya), &ask(Some(new), None, None, Some(poll["version"].as_i64().unwrap()))).unwrap();
        assert!(again["messages"].as_array().unwrap().is_empty() && again["changed"].as_array().unwrap().is_empty());
        // Reacting twice takes it back.
        assert!(!store.room_react(sam, ids[6], "🔥").unwrap());
        assert!(store.room_react(sam, ids[6], "hi").is_err());
    }

    #[test]
    fn links_in_chat_and_messages_show_their_preview_once_fetched() {
        let (store, maya, sam, _ana) = people();
        let link = "https://news.example.org/story";
        let id = store.room_send(maya, &format!("look {link}"), &[], None, None).unwrap();
        assert!(store.link_room_message(id, link).unwrap(), "the first to link it fetches it");
        let page = store.room_page(Some(sam), &RoomAsk::default()).unwrap();
        assert!(page["messages"][0]["link"].is_null(), "nothing until it's fetched");
        let version = page["version"].as_i64().unwrap();
        let found = crate::links::Page { site: "Example News".into(), title: "A story".into(), description: "What happened".into(), image: None };
        store.save_preview(link, &found, None, true).unwrap();
        // The message comes back as changed, now with its preview.
        let poll = store.room_page(Some(sam), &ask(Some(id), None, None, Some(version))).unwrap();
        let changed = poll["changed"].as_array().unwrap();
        assert_eq!(changed.len(), 1, "{poll:#}");
        assert_eq!(changed[0]["link"]["title"], "A story");
        assert_eq!(changed[0]["link"]["url"], link);
        // A message between two people, the same; a link already fetched isn't again.
        let conversation = store.direct_conversation(maya, "Sam").unwrap();
        let (message, _) = store.send(conversation, maya, &format!("this one {link}"), None).unwrap();
        assert!(!store.link_message(message.id, link).unwrap());
        assert_eq!(store.message_link(message.id).unwrap().unwrap()["site"], "Example News");
    }

    #[test]
    fn any_emoji_reacts_up_to_twenty_kinds_and_rings_the_bell() {
        let (store, maya, sam, ana) = people();
        store.verified_wallet_for_tests(ana, &"2".repeat(64)).unwrap();
        let mine = store.room_send(maya, "gm everyone", &[], None, None).unwrap();
        assert!(store.room_react(sam, mine, "🦊").unwrap());
        store.room_react(ana, mine, "🦊").unwrap();
        store.room_react(ana, mine, "🚀").unwrap();
        store.room_react(maya, mine, "🎉").unwrap();
        // Chips in the order they were first left.
        let page = store.room_page(Some(maya), &RoomAsk::default()).unwrap();
        let chips: Vec<&str> = page["messages"][0]["reactions"].as_array().unwrap().iter().map(|r| r["emoji"].as_str().unwrap()).collect();
        assert_eq!(chips, ["🦊", "🚀", "🎉"]);
        // Only apps that ask hear of reactions; one line for the message,
        // everyone but Maya herself.
        assert!(store.room_notices(maya, 0, 0, false).unwrap().is_empty());
        let lines = store.room_notices(maya, 0, 0, true).unwrap();
        assert_eq!(lines.len(), 1, "{lines:#?}");
        assert_eq!(lines[0]["kind"], "room_react");
        assert_eq!(lines[0]["message"], mine);
        assert_eq!(lines[0]["text"], "gm everyone");
        assert_eq!(lines[0]["unseen"], true);
        let mut who: Vec<&str> = lines[0]["people"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
        who.sort();
        assert_eq!(who, ["Ana", "Sam"]);
        let mut emojis: Vec<&str> = lines[0]["emojis"].as_array().unwrap().iter().map(|e| e.as_str().unwrap()).collect();
        emojis.sort();
        assert_eq!(emojis, ["🚀", "🦊"]);
        // Taken back, the bell forgets it.
        store.room_react(ana, mine, "🚀").unwrap();
        store.room_react(ana, mine, "🦊").unwrap();
        let lines = store.room_notices(maya, 0, 0, true).unwrap();
        assert_eq!(lines[0]["people"].as_array().unwrap().len(), 1);
        assert_eq!(lines[0]["emojis"], serde_json::json!(["🦊"]));
        // Twenty different emoji at most; ones already there still count up.
        let many = ["😀", "😃", "😄", "😁", "😆", "😅", "🤣", "🙂", "🙃", "😉", "😊", "😇", "🥰", "😍", "🤩", "😘", "😗", "😚"];
        for emoji in many {
            store.room_react(sam, mine, emoji).unwrap();
        }
        assert!(store.room_react(ana, mine, "😋").unwrap_err().to_string().contains("as many different reactions"));
        assert!(store.room_react(ana, mine, "🦊").unwrap());
        // The same for posts.
        let post = store.add_post(maya, "First block mined", None).unwrap();
        assert!(store.react(sam, post, "🦊").unwrap());
        assert!(store.react(sam, post, "hi").is_err());
    }

    #[test]
    fn blocks_hide_people_both_ways_and_answers_ring_the_bell() {
        let (store, maya, sam, _ana) = people();
        let mine = store.room_send(maya, "anyone mining tonight?", &[], None, None).unwrap();
        store.room_send(sam, "me!", &[], None, Some(mine)).unwrap();
        let lines = store.room_notices(maya, 0, 0, false).unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!((lines[0]["kind"].as_str(), lines[0]["text"].as_str(), lines[0]["reply_to"].as_i64()), (Some("room_reply"), Some("me!"), Some(mine)));
        assert!(store.room_notices(sam, 0, 0, false).unwrap().is_empty());
        let names = |viewer: Option<i64>| {
            store.room_page(viewer, &RoomAsk::default()).unwrap()["messages"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| m["author"]["name"].as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        };
        store.db.execute("INSERT INTO blocks (blocker, blocked, at) VALUES (?1, ?2, 0)", [maya, sam]).unwrap();
        assert_eq!(names(Some(maya)), ["Maya"]);
        assert_eq!(names(Some(sam)), ["Sam"]);
        assert_eq!(names(None), ["Maya", "Sam"]);
        assert!(store.room_notices(maya, 0, 0, false).unwrap().is_empty(), "nothing from someone blocked");
        assert!(store.room_react(sam, mine, "❤️").is_err());
    }

    #[test]
    fn former_moderators_keep_only_chat_and_cannot_override_a_founder_ban() {
        let (store, founder, chat, member) = people();
        for id in [founder, chat] {
            store.db.execute("INSERT INTO room_moderators(account, added) VALUES (?1, 123)", [id]).unwrap();
        }
        store.create_room_tables().unwrap();
        assert!(store.room_founder(founder).unwrap());
        assert!(!store.room_founder(chat).unwrap());
        assert!(store.room_moderator(chat).unwrap());
        assert_eq!(store.db.query_row("SELECT count(*) FROM room_moderators", [], |r| r.get::<_,i64>(0)).unwrap(), 1);
        store.room_ban(Some(chat), member, "chat").unwrap();
        assert!(!store.broadly_banned(member).unwrap());
        store.room_ban(Some(founder), member, "all").unwrap();
        assert!(store.room_unban(Some(chat), member).is_err());
        assert!(store.room_ban(Some(chat), member, "replace").is_err());
        assert!(store.broadly_banned(member).unwrap());
        assert!(store.room_unban(Some(founder), member).unwrap());
        assert!(!store.room_banned(member).unwrap());
        store.room_set_moderator(chat, false).unwrap();
        assert!(!store.room_moderator(chat).unwrap());
    }

    #[test]
    fn moderators_take_down_any_message_and_ban_people() {
        let (store, maya, sam, ana) = people();
        let theirs = store.room_send(sam, "buy my coin", &[], None, None).unwrap();
        assert!(!store.room_remove(Some(maya), theirs).unwrap(), "not a moderator yet");
        assert!(store.room_ban(Some(maya), sam, "").is_err());
        store.room_set_moderator(maya, true).unwrap();
        assert!(store.room_remove(Some(maya), theirs).unwrap());
        store.room_send(maya, "please don't", &[], None, None).unwrap();
        let page = store.room_page(None, &RoomAsk::default()).unwrap();
        assert_eq!(page["messages"][0]["author"]["moderator"], true, "everyone sees the tag");
        assert!(store.room_ban(Some(maya), maya, "").is_err(), "not yourself");
        let before = store.room_page(Some(maya), &RoomAsk::default()).unwrap()["version"].as_i64().unwrap();
        let shown = store.room_send(sam, "still here", &[], None, None).unwrap();
        store.room_ban(Some(maya), sam, "spam").unwrap();
        let poll = store.room_page(Some(maya), &ask(Some(shown), None, None, Some(before))).unwrap();
        assert!(poll["changed"].as_array().unwrap().iter().any(|m| m["id"] == shown && m["author"]["banned"] == true), "{poll:#?}");
        assert_eq!(store.room_send(sam, "hi", &[], None, None).unwrap_err().to_string(), "you can't send in the group chat right now");
        assert!(store.room_ban(None, maya, "").is_err(), "a moderator can't be banned");
        let bans = store.room_bans().unwrap();
        assert_eq!((bans[0]["name"].as_str(), bans[0]["by"].as_str()), (Some("Sam"), Some("Maya")));
        assert!(store.room_unban(Some(maya), sam).unwrap());
        store.room_send(sam, "sorry", &[], None, None).unwrap();
        let log: Vec<String> = store.room_log(10).unwrap().iter().map(|l| l["action"].as_str().unwrap().to_string()).collect();
        assert_eq!(log, ["lift", "ban", "remove"]);
        let _ = ana;
    }

    #[test]
    fn the_send_limit_holds() {
        let (store, maya, _sam, _ana) = people();
        for i in 0..10 {
            store.room_send(maya, &format!("{i}"), &[], None, None).unwrap();
        }
        assert!(store.room_send(maya, "one more", &[], None, None).unwrap_err().to_string().contains("a minute"));
    }

    #[test]
    fn reactions_name_who_left_them_first_to_react_first() {
        let (store, maya, sam, _ana) = people();
        let id = store.room_send(maya, "gm", &[], None, None).unwrap();
        store.room_react(sam, id, "🔥").unwrap();
        store.room_react(maya, id, "🔥").unwrap();
        let page = store.room_page(Some(maya), &RoomAsk::default()).unwrap();
        let fire = &page["messages"][0]["reactions"][0];
        assert_eq!(fire["count"], 2);
        assert_eq!(fire["names"], serde_json::json!(["Sam", "Maya"]));
        let post = store.add_post(maya, "First block mined", None).unwrap();
        store.react(sam, post, "⛏️").unwrap();
        let names = store.reactor_names(false, post).unwrap();
        assert_eq!(names["⛏️"], vec!["Sam".to_string()]);
    }

    #[test]
    fn a_removed_picture_is_gone_and_the_chat_redraws_its_author() {
        let (store, maya, _sam, _ana) = people();
        store.room_send(maya, "gm", &[], None, None).unwrap();
        store.set_picture(maya, "pic.jpg").unwrap();
        store.set_banner(maya, Some("ban.jpg")).unwrap();
        let before = store.room_version().unwrap();
        assert_eq!(store.clear_picture(maya).unwrap().as_deref(), Some("pic.jpg"));
        assert!(store.room_version().unwrap() > before);
        assert_eq!(store.account(maya).unwrap().unwrap().picture, None);
        assert_eq!(store.set_banner(maya, None).unwrap().as_deref(), Some("ban.jpg"));
        assert_eq!(store.clear_picture(maya).unwrap(), None);
    }

    #[test]
    fn authors_edit_their_own_words_and_everyone_sees_them_marked_edited() {
        let (store, maya, sam, ana) = people();
        let id = store.room_send(maya, "hello evryone", &[], None, None).unwrap();
        let version = store.room_version().unwrap();
        assert!(store.room_edit(sam, id, "mine now").is_err(), "only the author");
        assert!(store.room_edit(maya, id, "  ").is_err(), "words stay, or it's deleted");
        store.room_edit(maya, id, "hello everyone @Sam").unwrap();
        let page = store.room_page(Some(ana), &ask(Some(0), None, None, None)).unwrap();
        let m = &page["messages"][0];
        assert_eq!(m["body"], "hello everyone @Sam");
        assert!(m["edited"].as_i64().unwrap() > 0);
        assert_eq!(m["mentions"][0]["name"], "Sam");
        let poll = store.room_page(Some(ana), &ask(Some(id), None, None, Some(version))).unwrap();
        assert_eq!(poll["changed"][0]["body"], "hello everyone @Sam", "apps polling for changes get it");
        store.room_remove_own(maya, id).unwrap();
        assert!(store.room_edit(maya, id, "back").is_err(), "a deleted message stays gone");
        let plain = store.room_send(sam, "never edited", &[], None, None).unwrap();
        let page = store.room_page(Some(ana), &ask(Some(plain - 1), None, None, None)).unwrap();
        assert!(page["messages"][0].get("edited").is_none());
    }

    #[test]
    fn typing_names_only_people_the_reader_can_see() {
        let (store, maya, sam, ana) = people();
        store.block_account(ana, sam, true).unwrap();
        let shown = store.room_typing(Some(ana), &[maya, sam]).unwrap();
        assert_eq!(shown.as_array().unwrap().len(), 1);
        assert_eq!(shown[0]["name"], "Maya");
        assert_eq!(store.room_typing(None, &[maya, sam]).unwrap().as_array().unwrap().len(), 2);
    }

    #[test]
    fn at_names_are_found_in_words_and_not_in_emails() {
        assert_eq!(super::mentioned_names("@Maya hi @sam_2, @maya again"), vec!["Maya", "sam_2"]);
        assert!(super::mentioned_names("write to me@example.com or @@x or @ab").is_empty());
    }

    #[test]
    fn mentions_ring_the_bell_once_and_show_on_the_message() {
        let (store, maya, sam, ana) = people();
        let sent = store.room_send_with(maya, "gm @sam and @Ana and @nobody_here", &[], None, None, None).unwrap();
        assert_eq!(sent.named, vec![sam, ana]);
        assert_eq!(sent.tell, vec![sam, ana]);
        let lines = store.room_mention_notices(sam, 0, 0).unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0]["kind"], "room_mention");
        assert_eq!(lines[0]["people"][0]["name"], "Maya");
        assert!(store.room_notices(sam, 0, 0, true).unwrap().is_empty(), "a mention isn't an answer");
        let page = store.room_page(None, &RoomAsk::default()).unwrap();
        let names: Vec<&str> = page["messages"][0]["mentions"].as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap()).collect();
        assert_eq!(names, vec!["Ana", "Sam"]);
        // Answering and naming the same person tells them once, as an answer.
        let again = store.room_send_with(sam, "thanks @Maya", &[], None, Some(sent.id), None).unwrap();
        assert!(again.tell.is_empty());
        assert_eq!(store.room_notices(maya, 0, 0, false).unwrap().len(), 1);
        assert!(store.room_mention_notices(maya, 0, 0).unwrap().is_empty());
        // Someone who blocked you isn't told.
        store.block_account(ana, maya, true).unwrap();
        assert_eq!(store.room_send_with(maya, "@Ana @Sam", &[], None, None, None).unwrap().tell, vec![sam]);
    }

    #[test]
    fn a_send_effect_goes_with_the_message_for_everyone() {
        use serde_json::{Value, json};
        let (store, maya, sam, _ana) = people();
        let cypher = store.create_account("cyph3r", "cyph3r").unwrap().id;
        store.verified_wallet_for_tests(cypher, &"c".repeat(64)).unwrap();
        // Not hers, or not a send effect: refused, and nothing is posted.
        let refused = |id: &str| store.room_send_with(maya, "boom", &[], None, None, Some(id)).map(|_| ()).unwrap_err().to_string();
        assert_eq!(refused("send-starfall"), "You don't have that effect yet.");
        assert_eq!(refused("frame-eclipse"), "That effect isn't in the shop.");
        assert_eq!(refused("send-sparkles"), "That effect isn't in the shop.");
        assert!(store.room_page(None, &RoomAsk::default()).unwrap()["messages"].as_array().unwrap().is_empty());

        // Given one, she sends it with words or a GIF; the free accounts have them all.
        store.shop_buy(cypher, "send-starfall", Some(maya), crate::store::now()).unwrap();
        let gif: crate::community::Gif = serde_json::from_value(json!({
            "id": "g1", "url": "https://static.klipy.com/g1.gif", "preview": "https://static.klipy.com/g1.webp", "width": 200, "height": 100,
        }))
        .unwrap();
        let words = store.room_send_with(maya, "gm", &[], None, None, Some("send-starfall")).unwrap().id;
        let moving = store.room_send_with(maya, "", &[], Some(&gif), None, Some("send-starfall")).unwrap().id;
        let plain = store.room_send(sam, "gm", &[], None, None).unwrap();
        let free = store.room_send_with(cypher, "wow", &[], None, None, Some("send-supernova")).unwrap().id;
        let page = store.room_page(Some(sam), &RoomAsk::default()).unwrap();
        let effect = |page: &Value, key: &str, id: i64| page[key].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap().get("effect").cloned();
        assert_eq!(effect(&page, "messages", words), Some(json!("send-starfall")));
        assert_eq!(effect(&page, "messages", moving), Some(json!("send-starfall")));
        assert_eq!(effect(&page, "messages", plain), None, "left out when there is none");
        assert_eq!(effect(&page, "messages", free), Some(json!("send-supernova")));
        // Asking for what's new carries it too.
        let new = store.room_page(None, &ask(Some(words), None, None, None)).unwrap();
        assert_eq!(effect(&new, "messages", moving), Some(json!("send-starfall")));

        // Edited, it keeps its effect; removed, it's only said to be gone.
        let version = page["version"].as_i64().unwrap();
        store.room_edit(maya, words, "gm all").unwrap();
        assert!(store.room_remove_own(maya, moving).unwrap());
        let changes = store.room_page(Some(sam), &ask(Some(free), None, None, Some(version))).unwrap();
        assert_eq!(effect(&changes, "changed", words), Some(json!("send-starfall")));
        assert_eq!(changes["changed"].as_array().unwrap().iter().find(|m| m["id"] == moving).unwrap(), &json!({ "id": moving, "removed": true }));
    }

    #[test]
    fn recovery_words_are_never_posted() {
        let (store, maya, _sam, _ana) = people();
        let phrase = "abandon ability able about above absent absorb abstract absurd abuse access accident";
        assert!(store.room_send(maya, phrase, &[], None, None).unwrap_err().to_string().contains("recovery words"));
    }

    #[test]
    fn the_picker_offers_the_bot_then_recent_writers() {
        let (store, maya, sam, _ana) = people();
        store.room_send(maya, "hi", &[], None, None).unwrap();
        store.room_send(sam, "hey", &[], None, None).unwrap();
        let all = store.room_people(Some(maya), "").unwrap();
        let names: Vec<&str> = all.iter().map(|p| p["name"].as_str().unwrap()).collect();
        assert_eq!(names, vec!["OrienBot", "Sam"], "not yourself; the bot first");
        let some = store.room_people(Some(maya), "@sa").unwrap();
        assert_eq!(some.len(), 1);
        assert_eq!(some[0]["name"], "Sam");
    }

    #[test]
    fn a_mention_of_the_bot_says_it_is_the_bot() {
        let (store, maya, _sam, _ana) = people();
        store.room_bot_make().unwrap();
        store.room_send(maya, "@OrienBot hi, and @Sam", &[], None, None).unwrap();
        let page = store.room_page(None, &RoomAsk::default()).unwrap();
        let mentions = page["messages"][0]["mentions"].as_array().unwrap();
        assert_eq!(mentions[0]["name"], "OrienBot");
        assert_eq!(mentions[0]["bot"], true, "the apps draw it with the Orien mark");
        assert!(mentions[1].get("bot").is_none());
        assert!(mentions[1].get("pet").is_none());
    }

    #[test]
    fn whos_here_is_who_had_the_chat_open_lately_and_blocks_hide_them() {
        let (store, maya, sam, ana) = people();
        assert_eq!(store.room_here(None).unwrap()["count"], 0);
        store.room_here_mark(sam).unwrap();
        store.room_here_mark(maya).unwrap();
        store.room_here_mark(ana).unwrap();
        let here = store.room_here(Some(maya)).unwrap();
        assert_eq!(here["count"], 3);
        let names: Vec<&str> = here["people"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Ana", "Sam", "Maya"], "by name, the reader last");
        assert_eq!(here["people"][2]["me"], true);
        assert_eq!(here["people"][1]["verified"], true);
        // Someone who stepped away a while ago isn't here any more.
        store.db.execute("UPDATE room_presence SET seen = seen - 60 WHERE account = ?1", [ana]).unwrap();
        assert_eq!(store.room_here(None).unwrap()["count"], 2);
        // Blocks hide people both ways.
        store.db.execute("INSERT INTO blocks (blocker, blocked) VALUES (?1, ?2)", rusqlite::params![sam, maya]).unwrap();
        let here = store.room_here(Some(maya)).unwrap();
        assert_eq!(here["count"], 1);
        assert_eq!(store.room_here(Some(sam)).unwrap()["count"], 1);
    }
}
