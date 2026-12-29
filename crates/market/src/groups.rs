//! Private group chats: a name, the people in it, and their messages. Anyone
//! signed in can start one with people they could message directly; admins
//! add and remove people, rename it and make others admins; anyone can
//! leave. Messages work as direct messages do: words, photos, GIFs,
//! answers, reactions, edits and deleting your own (admins may delete
//! anyone's). Only the people in a group see it. Older apps don't know
//! groups: nothing of them shows there, and the unread count they read
//! leaves groups out.

use crate::api::{App, Failure, refused, screened};
use crate::chat_search::{SearchAsk, Words};
use crate::community::{Gif, is_reaction};
use crate::once::Mark;
use crate::stickers::Spot;
use crate::store::{Store, now};
use crate::supers::{Place, Reacted};
use anyhow::{Result, bail};
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

pub const MAX_NAME: usize = 40;
pub const MAX_MEMBERS: usize = 50;
pub const MAX_MESSAGE: usize = 2000;
/// Groups one account may start in a day, and messages it may send to
/// groups in a day.
const NEW_GROUPS_A_DAY: i64 = 10;
const MESSAGES_A_DAY: i64 = 500;
/// Messages in an answer.
const PAGE: usize = 150;
const QUOTE: usize = 120;
const DAY: u64 = 24 * 3600;

impl Store {
    pub(crate) fn create_group_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS chat_groups (
                 id INTEGER PRIMARY KEY,
                 name TEXT NOT NULL,
                 creator INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
                 created INTEGER NOT NULL,
                 -- The last message's time, for the list's order.
                 updated INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS group_members (
                 grp INTEGER NOT NULL REFERENCES chat_groups(id) ON DELETE CASCADE,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 admin INTEGER NOT NULL DEFAULT 0,
                 joined INTEGER NOT NULL,
                 -- The newest message they have read. Older databases also
                 -- have a since here, from when people added later saw only
                 -- what came after; nothing reads it now.
                 read INTEGER NOT NULL DEFAULT 0,
                 PRIMARY KEY (grp, account)
             );
             CREATE INDEX IF NOT EXISTS group_members_of ON group_members(account);
             CREATE TABLE IF NOT EXISTS group_messages (
                 id INTEGER PRIMARY KEY,
                 grp INTEGER NOT NULL REFERENCES chat_groups(id) ON DELETE CASCADE,
                 -- None: said by the group itself (someone joined, left...).
                 sender INTEGER REFERENCES accounts(id) ON DELETE CASCADE,
                 body TEXT NOT NULL,
                 -- text, gif, photo, deleted, or system (body says what happened).
                 kind TEXT NOT NULL DEFAULT 'text',
                 reply_to INTEGER REFERENCES group_messages(id) ON DELETE SET NULL,
                 created INTEGER NOT NULL,
                 edited INTEGER NOT NULL DEFAULT 0,
                 -- The send effect picked from the Rays shop, played as it lands.
                 effect TEXT
             );
             CREATE INDEX IF NOT EXISTS group_messages_by_group ON group_messages(grp, id);
             CREATE INDEX IF NOT EXISTS group_messages_by_sender ON group_messages(sender, created);
             CREATE TABLE IF NOT EXISTS group_pictures (
                 name TEXT PRIMARY KEY,
                 message INTEGER NOT NULL REFERENCES group_messages(id) ON DELETE CASCADE,
                 position INTEGER NOT NULL,
                 width INTEGER NOT NULL,
                 height INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS group_pictures_by_message ON group_pictures(message, position);
             CREATE TABLE IF NOT EXISTS group_gifs (
                 message INTEGER PRIMARY KEY REFERENCES group_messages(id) ON DELETE CASCADE,
                 gif TEXT NOT NULL,
                 url TEXT NOT NULL,
                 preview TEXT NOT NULL,
                 width INTEGER NOT NULL,
                 height INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS group_reactions (
                 message INTEGER NOT NULL REFERENCES group_messages(id) ON DELETE CASCADE,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 emoji TEXT NOT NULL,
                 PRIMARY KEY (message, account, emoji)
             );
             -- Members a message names with @Name, as in the Orien group chat.
             CREATE TABLE IF NOT EXISTS group_mentions (
                 message INTEGER NOT NULL REFERENCES group_messages(id) ON DELETE CASCADE,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 PRIMARY KEY (message, account)
             );",
        )?;
        // Added for send effects, on databases from before them.
        let has_effect: bool =
            self.db.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('group_messages') WHERE name = 'effect'", [], |row| row.get(0))?;
        if !has_effect {
            self.db.execute("ALTER TABLE group_messages ADD COLUMN effect TEXT", [])?;
        }
        Ok(())
    }

    fn group_name_checked(name: &str) -> Result<String> {
        let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            bail!("give the group a name");
        }
        if name.chars().count() > MAX_NAME {
            bail!("a group's name is at most {MAX_NAME} characters");
        }
        if name.chars().any(char::is_control) {
            bail!("a group's name can't hold control characters");
        }
        Ok(name)
    }

    /// Whether `account` is in `group`, and an admin.
    fn group_role(&self, group: i64, account: i64) -> Result<Option<bool>> {
        Ok(self
            .db
            .query_row("SELECT admin FROM group_members WHERE grp = ?1 AND account = ?2", params![group, account], |row| row.get(0))
            .optional()?)
    }

    fn group_member(&self, group: i64, account: i64) -> Result<bool> {
        match self.group_role(group, account)? {
            Some(admin) => Ok(admin),
            None => bail!("there is no such group of yours"),
        }
    }

    fn group_admin(&self, group: i64, account: i64) -> Result<()> {
        if !self.group_member(group, account)? {
            bail!("only the group's admins can do that");
        }
        Ok(())
    }

    fn group_count(&self, group: i64) -> Result<usize> {
        Ok(self.db.query_row("SELECT COUNT(*) FROM group_members WHERE grp = ?1", [group], |row| row.get::<_, i64>(0))? as usize)
    }

    /// Someone `by` may put in a group: a real, unsuspended person they could
    /// write to directly (blocks and who-may-message-me choices hold).
    fn group_addable(&self, by: i64, name: &str) -> Result<(i64, String)> {
        let Some(id) = self.account_by_name(name.trim().trim_start_matches('@'))? else { bail!("there is no one called {}", name.trim()) };
        let found = self.account(id)?.map(|a| a.name).unwrap_or_default();
        if id != by && !self.takes_messages(by, id)? {
            bail!("{found} isn't taking messages from you, so they can't be added");
        }
        Ok((id, found))
    }

    fn group_say(&self, group: i64, body: &str) -> Result<i64> {
        let at = now();
        self.db.execute(
            "INSERT INTO group_messages (grp, sender, body, kind, created) VALUES (?1, NULL, ?2, 'system', ?3)",
            params![group, body, at as i64],
        )?;
        self.db.execute("UPDATE chat_groups SET updated = ?2 WHERE id = ?1", params![group, at as i64])?;
        Ok(self.db.last_insert_rowid())
    }

    fn group_last_id(&self, group: i64) -> Result<i64> {
        Ok(self.db.query_row("SELECT COALESCE(MAX(id), 0) FROM group_messages WHERE grp = ?1", [group], |row| row.get(0))?)
    }

    pub(crate) fn name_of(&self, account: i64) -> Result<String> {
        Ok(self.account(account)?.map(|a| a.name).unwrap_or_else(|| "Someone".into()))
    }

    /// Starts a group named `name` with `creator` as its admin and the people
    /// named in `members`. Gives its id.
    pub fn create_group(&self, creator: i64, name: &str, members: &[String]) -> Result<i64> {
        let name = Store::group_name_checked(name)?;
        if self.is_suspended(creator)? {
            bail!("this account is suspended");
        }
        let started: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM chat_groups WHERE creator = ?1 AND created > ?2",
            params![creator, now().saturating_sub(DAY) as i64],
            |row| row.get(0),
        )?;
        if started >= NEW_GROUPS_A_DAY {
            bail!("you have started {NEW_GROUPS_A_DAY} groups today; you can start more tomorrow");
        }
        let mut people: Vec<(i64, String)> = Vec::new();
        for member in members {
            let (id, found) = self.group_addable(creator, member)?;
            if id != creator && !people.iter().any(|(p, _)| *p == id) {
                people.push((id, found));
            }
        }
        if people.is_empty() {
            bail!("add at least one person");
        }
        if people.len() + 1 > MAX_MEMBERS {
            bail!("a group has at most {MAX_MEMBERS} people");
        }
        let at = now() as i64;
        self.db.execute("INSERT INTO chat_groups (name, creator, created, updated) VALUES (?1, ?2, ?3, ?3)", params![name, creator, at])?;
        let group = self.db.last_insert_rowid();
        self.db.execute("INSERT INTO group_members (grp, account, admin, joined) VALUES (?1, ?2, 1, ?3)", params![group, creator, at])?;
        for (id, _) in &people {
            self.db.execute("INSERT INTO group_members (grp, account, admin, joined) VALUES (?1, ?2, 0, ?3)", params![group, id, at])?;
        }
        let who = self.name_of(creator)?;
        let id = self.group_say(group, &format!("{who} created the group \u{201c}{name}\u{201d}"))?;
        self.db.execute("UPDATE group_members SET read = ?2 WHERE grp = ?1 AND account = ?3", params![group, id, creator])?;
        Ok(group)
    }

    /// An admin adds people. Each sees the group's whole history, none of
    /// it as unread.
    pub fn group_add(&self, group: i64, by: i64, names: &[String]) -> Result<Vec<i64>> {
        self.group_admin(group, by)?;
        self.not_a_crew(group)?;
        let mut added = Vec::new();
        for name in names {
            let (id, found) = self.group_addable(by, name)?;
            if self.group_role(group, id)?.is_some() {
                continue;
            }
            if self.group_count(group)? >= MAX_MEMBERS {
                bail!("a group has at most {MAX_MEMBERS} people");
            }
            let last = self.group_last_id(group)?;
            self.db.execute(
                "INSERT INTO group_members (grp, account, admin, joined, read) VALUES (?1, ?2, 0, ?3, ?4)",
                params![group, id, now() as i64, last],
            )?;
            let who = self.name_of(by)?;
            self.group_say(group, &format!("{who} added {found}"))?;
            added.push(id);
        }
        Ok(added)
    }

    /// `by` takes `account` out: an admin removing someone, or anyone
    /// leaving. The last admin to go hands over to whoever joined first; the
    /// last person to go ends the group.
    pub fn group_remove(&self, group: i64, by: i64, account: i64) -> Result<()> {
        let admin = self.group_member(group, by)?;
        self.not_a_crew(group)?;
        if account != by && !admin {
            bail!("only the group's admins can remove people");
        }
        if self.group_role(group, account)?.is_none() {
            bail!("they aren't in this group");
        }
        self.db.execute("DELETE FROM group_members WHERE grp = ?1 AND account = ?2", params![group, account])?;
        if self.group_count(group)? == 0 {
            self.db.execute("DELETE FROM chat_groups WHERE id = ?1", [group])?;
            return Ok(());
        }
        let gone = self.name_of(account)?;
        if account == by {
            self.group_say(group, &format!("{gone} left"))?;
        } else {
            let who = self.name_of(by)?;
            self.group_say(group, &format!("{who} removed {gone}"))?;
        }
        let admins: i64 = self.db.query_row("SELECT COUNT(*) FROM group_members WHERE grp = ?1 AND admin = 1", [group], |row| row.get(0))?;
        if admins == 0 {
            self.db.execute(
                "UPDATE group_members SET admin = 1 WHERE grp = ?1 AND account =
                     (SELECT account FROM group_members WHERE grp = ?1 ORDER BY joined, rowid LIMIT 1)",
                [group],
            )?;
        }
        Ok(())
    }

    /// An admin makes someone an admin, or not. An admin can step down
    /// only while another admin stays.
    pub fn group_set_admin(&self, group: i64, by: i64, account: i64, on: bool) -> Result<()> {
        self.group_admin(group, by)?;
        self.not_a_crew(group)?;
        if self.group_role(group, account)?.is_none() {
            bail!("they aren't in this group");
        }
        if !on {
            let others: i64 = self.db.query_row(
                "SELECT COUNT(*) FROM group_members WHERE grp = ?1 AND admin = 1 AND account != ?2",
                params![group, account],
                |row| row.get(0),
            )?;
            if others == 0 {
                bail!("a group needs at least one admin");
            }
        }
        self.db.execute("UPDATE group_members SET admin = ?3 WHERE grp = ?1 AND account = ?2", params![group, account, on])?;
        Ok(())
    }

    /// An admin renames the group.
    pub fn group_rename(&self, group: i64, by: i64, name: &str) -> Result<()> {
        self.group_admin(group, by)?;
        self.not_a_crew(group)?;
        let name = Store::group_name_checked(name)?;
        self.db.execute("UPDATE chat_groups SET name = ?2 WHERE id = ?1", params![group, name])?;
        let who = self.name_of(by)?;
        self.group_say(group, &format!("{who} renamed the group \u{201c}{name}\u{201d}"))?;
        Ok(())
    }

    /// A crew's chat has its people, name and captains from Crew.
    fn not_a_crew(&self, group: i64) -> Result<()> {
        if self.group_is_crew(group)? {
            bail!("this is a crew's chat: its members and name are managed from Crew");
        }
        Ok(())
    }

    /// Starts a crew's chat with only its founder, an admin.
    pub(crate) fn crew_group_start(&self, founder: i64, name: &str, at: u64) -> Result<i64> {
        self.db.execute("INSERT INTO chat_groups (name, creator, created, updated) VALUES (?1, ?2, ?3, ?3)", params![name, founder, at as i64])?;
        let group = self.db.last_insert_rowid();
        self.db.execute("INSERT INTO group_members (grp, account, admin, joined) VALUES (?1, ?2, 1, ?3)", params![group, founder, at as i64])?;
        let who = self.name_of(founder)?;
        let id = self.group_say(group, &format!("{who} started the crew \u{201c}{name}\u{201d}"))?;
        self.db.execute("UPDATE group_members SET read = ?2 WHERE grp = ?1 AND account = ?3", params![group, id, founder])?;
        Ok(group)
    }

    /// Share the entire Crew history without marking old messages unread.
    pub(crate) fn crew_group_join(&self, group: i64, account: i64, at: u64) -> Result<()> {
        let last = self.group_last_id(group)?;
        self.db.execute(
            "INSERT OR IGNORE INTO group_members (grp, account, admin, joined, read) VALUES (?1, ?2, 0, ?3, ?4)",
            params![group, account, at as i64, last],
        )?;
        Ok(())
    }

    pub(crate) fn crew_group_leave(&self, group: i64, account: i64) -> Result<()> {
        self.db.execute("DELETE FROM group_members WHERE grp = ?1 AND account = ?2", params![group, account])?;
        Ok(())
    }

    pub(crate) fn crew_group_admin(&self, group: i64, account: i64, on: bool) -> Result<()> {
        self.db.execute("UPDATE group_members SET admin = ?3 WHERE grp = ?1 AND account = ?2", params![group, account, on])?;
        Ok(())
    }

    pub(crate) fn crew_group_rename(&self, group: i64, name: &str) -> Result<()> {
        self.db.execute("UPDATE chat_groups SET name = ?2 WHERE id = ?1", params![group, name])?;
        Ok(())
    }

    /// A line from the crew itself in its chat.
    pub(crate) fn crew_group_say(&self, group: i64, body: &str) -> Result<i64> {
        self.group_say(group, body)
    }

    /// Checks `sender` may send in `group` now. Gives the other members.
    pub fn group_may_send(&self, group: i64, sender: i64) -> Result<Vec<i64>> {
        self.group_member(group, sender)?;
        if self.is_suspended(sender)? {
            bail!("this account is suspended");
        }
        let sent: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM group_messages WHERE sender = ?1 AND created > ?2",
            params![sender, now().saturating_sub(DAY) as i64],
            |row| row.get(0),
        )?;
        if sent >= MESSAGES_A_DAY {
            bail!("you have sent {MESSAGES_A_DAY} group messages today; you can send more tomorrow");
        }
        let mut statement = self.db.prepare("SELECT account FROM group_members WHERE grp = ?1 AND account != ?2")?;
        Ok(statement.query_map(params![group, sender], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    /// Checks a message's words before they're screened. Gives them tidied.
    pub fn group_text(body: &str) -> Result<String> {
        let body = body.trim().replace("\r\n", "\n");
        if body.is_empty() {
            bail!("write a message first");
        }
        if body.chars().count() > MAX_MESSAGE {
            bail!("a message is at most {MAX_MESSAGE} characters");
        }
        if body.chars().any(|c| c.is_control() && c != '\n') {
            bail!("a message can't hold control characters");
        }
        Ok(body)
    }

    fn group_check_reply(&self, group: i64, reply_to: Option<i64>) -> Result<()> {
        let Some(target) = reply_to else { return Ok(()) };
        let there: bool = self.db.query_row(
            "SELECT COUNT(*) > 0 FROM group_messages WHERE id = ?1 AND grp = ?2 AND kind NOT IN ('deleted', 'system')",
            params![target, group],
            |row| row.get(0),
        )?;
        if !there {
            bail!("that message is gone");
        }
        Ok(())
    }

    /// Sends words, a GIF or photos (uploaded and screened already) as one
    /// message, with a send effect the sender owns if they picked one.
    /// Gives its id and the other members, to tell.
    #[allow(clippy::too_many_arguments)]
    pub fn group_send(
        &self,
        group: i64,
        sender: i64,
        body: &str,
        gif: Option<&Gif>,
        pictures: &[String],
        reply_to: Option<i64>,
        effect: Option<&str>,
    ) -> Result<(i64, Vec<i64>)> {
        let others = self.group_may_send(group, sender)?;
        self.group_check_reply(group, reply_to)?;
        let (body, kind) = if !pictures.is_empty() {
            self.check_message_pictures(sender, pictures)?;
            (crate::messages::PHOTO_BODY.to_string(), "photo")
        } else if let Some(gif) = gif {
            gif.checked()?;
            (crate::messages::GIF_BODY.to_string(), "gif")
        } else {
            (Store::group_text(body)?, "text")
        };
        let effect = self.send_effect(sender, effect)?;
        let at = now() as i64;
        self.db.execute(
            "INSERT INTO group_messages (grp, sender, body, kind, reply_to, created, effect) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![group, sender, body, kind, reply_to, at, effect],
        )?;
        let id = self.db.last_insert_rowid();
        for (position, name) in pictures.iter().enumerate() {
            let (width, height): (i64, i64) =
                self.db.query_row("SELECT width, height FROM post_pictures WHERE name = ?1", [name], |row| Ok((row.get(0)?, row.get(1)?)))?;
            self.db.execute("DELETE FROM post_pictures WHERE name = ?1", [name])?;
            self.db.execute(
                "INSERT INTO group_pictures (name, message, position, width, height) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![name, id, position as i64, width, height],
            )?;
        }
        if let (Some(gif), true) = (gif, pictures.is_empty()) {
            self.db.execute(
                "INSERT INTO group_gifs (message, gif, url, preview, width, height) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, gif.id_text(), gif.url, gif.preview, gif.width, gif.height],
            )?;
        }
        if kind == "text" {
            self.group_mention_set(group, sender, id, &body)?;
        }
        self.db.execute("UPDATE chat_groups SET updated = ?2 WHERE id = ?1", params![group, at])?;
        self.db.execute("UPDATE group_members SET read = ?3 WHERE grp = ?1 AND account = ?2", params![group, sender, id])?;
        Ok((id, others))
    }

    /// Sends the sticker `mood` of `sender`'s own Orien, as a text message of
    /// its words with the sticker kept beside it (stickers.rs). The same
    /// checks hold as for words. Gives its id, the other members, to tell,
    /// and the words.
    pub fn group_send_sticker(&self, group: i64, sender: i64, mood: &str, reply_to: Option<i64>) -> Result<(i64, Vec<i64>, String)> {
        let sticker = self.sticker_check(sender, mood)?;
        let others = self.group_may_send(group, sender)?;
        self.group_check_reply(group, reply_to)?;
        let body = sticker.words();
        let at = now() as i64;
        self.db.execute(
            "INSERT INTO group_messages (grp, sender, body, kind, reply_to, created) VALUES (?1, ?2, ?3, 'text', ?4, ?5)",
            params![group, sender, body, reply_to, at],
        )?;
        let id = self.db.last_insert_rowid();
        self.sticker_keep(Spot::Group, id, &sticker)?;
        self.db.execute("UPDATE chat_groups SET updated = ?2 WHERE id = ?1", params![group, at])?;
        self.db.execute("UPDATE group_members SET read = ?3 WHERE grp = ?1 AND account = ?2", params![group, sender, id])?;
        Ok((id, others, body))
    }

    /// The members `body` names with @Name, as the Orien group chat finds
    /// names: each once whatever the case, never the author, at most
    /// `MAX_MENTIONS`. Only people in the group can be named.
    fn group_named(&self, group: i64, author: i64, body: &str) -> Result<Vec<i64>> {
        let mut named: Vec<i64> = Vec::new();
        for name in crate::room::mentioned_names(body) {
            if named.len() >= crate::room::MAX_MENTIONS {
                break;
            }
            let found: Option<i64> = self
                .db
                .query_row(
                    "SELECT a.id FROM group_members m JOIN accounts a ON a.id = m.account
                     WHERE m.grp = ?1 AND lower(a.name) = lower(?2)",
                    params![group, name],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(account) = found
                && account != author
                && !named.contains(&account)
            {
                named.push(account);
            }
        }
        Ok(named)
    }

    /// Keeps who `message`'s words name, in place of any named before.
    fn group_mention_set(&self, group: i64, author: i64, message: i64, body: &str) -> Result<()> {
        self.db.execute("DELETE FROM group_mentions WHERE message = ?1", [message])?;
        for account in self.group_named(group, author, body)? {
            self.db.execute("INSERT OR IGNORE INTO group_mentions (message, account) VALUES (?1, ?2)", params![message, account])?;
        }
        Ok(())
    }

    /// The members `message` names who should hear they were named: not
    /// anyone who blocked its author.
    pub fn group_mentioned(&self, message: i64) -> Result<Vec<i64>> {
        let mut statement = self.db.prepare(
            "SELECT r.account FROM group_mentions r JOIN group_messages m ON m.id = r.message
             WHERE r.message = ?1 AND NOT EXISTS (SELECT 1 FROM blocks b WHERE b.blocker = r.account AND b.blocked = m.sender)",
        )?;
        Ok(statement.query_map([message], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    /// The people a message named, as they're called and dressed now.
    fn group_mentions(&self, message: i64) -> Result<Vec<Value>> {
        let mut statement = self.db.prepare_cached(
            "SELECT a.id, a.name, a.picture FROM group_mentions r JOIN accounts a ON a.id = r.account WHERE r.message = ?1 ORDER BY a.name",
        )?;
        let rows = statement.query_map([message], |row| {
            Ok(json!({ "id": row.get::<_, i64>(0)?, "name": row.get::<_, String>(1)?, "picture": row.get::<_, Option<String>>(2)? }))
        })?;
        let mut people: Vec<Value> = rows.collect::<rusqlite::Result<_>>()?;
        for person in &mut people {
            self.dress(person)?;
        }
        Ok(people)
    }

    /// One of `account`'s own messages in `group` (or, for an admin deleting,
    /// anyone's), with its kind and sender.
    fn group_message_of(&self, group: i64, account: i64, message: i64, any: bool) -> Result<String> {
        let admin = self.group_member(group, account)?;
        let found: Option<(Option<i64>, String)> = self
            .db
            .query_row("SELECT sender, kind FROM group_messages WHERE id = ?1 AND grp = ?2", params![message, group], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()?;
        match found {
            Some((_, kind)) if kind == "deleted" => bail!("that message is deleted already"),
            Some((Some(sender), kind)) if sender == account || (any && admin && kind != "system") => Ok(kind),
            _ => bail!("that message isn't yours to change"),
        }
    }

    pub fn group_check_edit(&self, group: i64, account: i64, message: i64, body: &str) -> Result<String> {
        let body = Store::group_text(body)?;
        if self.group_message_of(group, account, message, false)? != "text" {
            bail!("only words can be edited");
        }
        if self.is_sticker(Spot::Group, message)? {
            bail!(crate::stickers::NO_EDIT);
        }
        Ok(body)
    }

    /// Changes the words of `account`'s own message, screened already.
    pub fn group_edit(&self, group: i64, account: i64, message: i64, body: &str) -> Result<()> {
        let body = self.group_check_edit(group, account, message, body)?;
        self.db.execute("UPDATE group_messages SET body = ?2, edited = ?3 WHERE id = ?1", params![message, body, now() as i64])?;
        self.db.execute("DELETE FROM group_translations WHERE message = ?1", [message])?;
        // Names are found again; nobody is told twice.
        self.group_mention_set(group, account, message, &body)?;
        Ok(())
    }

    /// Deletes a message for everyone: one's own, or anyone's for an admin.
    /// Gives the photo files it held, for the server to remove.
    pub fn group_delete(&self, group: i64, account: i64, message: i64) -> Result<Vec<String>> {
        let kind = self.group_message_of(group, account, message, true)?;
        if kind == "system" {
            bail!("that message can't be deleted");
        }
        let files: Vec<String> = {
            let mut statement = self.db.prepare("SELECT name FROM group_pictures WHERE message = ?1")?;
            statement.query_map([message], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?
        };
        self.db.execute(
            "UPDATE group_messages SET body = ?2, kind = 'deleted', edited = 0, effect = NULL WHERE id = ?1",
            params![message, crate::messages::DELETED_BODY],
        )?;
        for table in ["group_pictures", "group_gifs", "group_reactions", "group_mentions"] {
            self.db.execute(&format!("DELETE FROM {table} WHERE message = ?1"), [message])?;
        }
        self.sticker_drop(Spot::Group, message)?;
        Ok(files)
    }

    /// Adds `emoji` from `account` to a message, or takes it back. Gives
    /// whether it's on, and who wrote the message.
    pub fn group_react(&self, group: i64, account: i64, message: i64, emoji: &str) -> Result<(bool, Option<i64>)> {
        let (reacted, sender) = self.group_reaction(group, account, message, emoji, false)?;
        Ok((reacted.on(), sender))
    }

    /// As `group_react`, or with `super_` a super reaction (supers.rs).
    pub fn group_reaction(&self, group: i64, account: i64, message: i64, emoji: &str, super_: bool) -> Result<(Reacted, Option<i64>)> {
        if !is_reaction(emoji) {
            bail!("that reaction isn't an emoji");
        }
        self.group_member(group, account)?;
        let sender: Option<Option<i64>> = self
            .db
            .query_row(
                "SELECT sender FROM group_messages WHERE id = ?1 AND grp = ?2 AND kind NOT IN ('deleted', 'system')",
                params![message, group],
                |row| row.get(0),
            )
            .optional()?;
        let Some(sender) = sender else { bail!("that message is gone") };
        Ok((self.reaction(Place::Group, message, account, emoji, super_)?, sender))
    }

    /// The groups `account` is in, most recent first, each with its last
    /// message and whether it has unread ones.
    pub fn groups_of(&self, account: i64) -> Result<Vec<Value>> {
        let mut statement = self.db.prepare(
            "SELECT g.id, g.name, g.updated, m.read, m.admin,
                    (SELECT COUNT(*) FROM group_members x WHERE x.grp = g.id)
             FROM chat_groups g JOIN group_members m ON m.grp = g.id AND m.account = ?1
             ORDER BY g.updated DESC, g.id DESC",
        )?;
        let rows: Vec<(i64, String, i64, i64, bool, i64)> = statement
            .query_map([account], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut out = Vec::with_capacity(rows.len());
        for (id, name, updated, read, admin, count) in rows {
            let last = self.group_rows(id, account, "m.id = (SELECT MAX(id) FROM group_messages WHERE grp = ?1)", 0, 1, false)?.pop();
            let unread: i64 = self.db.query_row(
                "SELECT COUNT(*) FROM group_messages WHERE grp = ?1 AND id > ?2 AND (sender IS NULL OR sender != ?3)",
                params![id, read, account],
                |row| row.get(0),
            )?;
            out.push(json!({
                "id": id,
                "name": name,
                "updated": updated,
                "admin": admin,
                "count": count,
                "faces": self.group_faces(id, account)?,
                "crew": self.crew_emblem_of_group(id)?,
                "last": last,
                "unread": unread > 0,
            }));
        }
        Ok(out)
    }

    /// How many groups have messages `account` hasn't read.
    pub fn groups_unread(&self, account: i64) -> Result<usize> {
        Ok(self.groups_of(account)?.iter().filter(|g| g["unread"] == true).count())
    }

    /// Up to three other members, for the group's picture.
    fn group_faces(&self, group: i64, viewer: i64) -> Result<Vec<Value>> {
        let mut statement = self.db.prepare(
            "SELECT a.id, a.name, a.picture FROM group_members m JOIN accounts a ON a.id = m.account
             WHERE m.grp = ?1 AND m.account != ?2 ORDER BY m.joined, m.rowid LIMIT 3",
        )?;
        let rows = statement.query_map(params![group, viewer], |row| {
            Ok(json!({ "id": row.get::<_, i64>(0)?, "name": row.get::<_, String>(1)?, "picture": row.get::<_, Option<String>>(2)? }))
        })?;
        let mut faces = Value::Array(rows.collect::<rusqlite::Result<_>>()?);
        self.dress(&mut faces)?;
        let Value::Array(faces) = faces else { unreachable!("an array stays one") };
        Ok(faces)
    }

    /// The group as `viewer` sees it: its name, members and the latest
    /// messages (or those `before` one), read up to the newest unless peeking.
    pub fn group_page(&self, group: i64, viewer: i64, before: Option<i64>, mark: bool) -> Result<Value> {
        let admin = self.group_member(group, viewer)?;
        let (name, created): (String, i64) =
            self.db.query_row("SELECT name, created FROM chat_groups WHERE id = ?1", [group], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let mut messages = match before {
            Some(before) => self.group_rows(group, viewer, "m.id < ?2", before, PAGE + 1, true)?,
            None => self.group_rows(group, viewer, "m.id > ?2", 0, PAGE + 1, true)?,
        };
        let more = messages.len() > PAGE;
        messages.truncate(PAGE);
        messages.reverse();
        if mark && before.is_none() {
            let last = self.group_last_id(group)?;
            self.db.execute("UPDATE group_members SET read = MAX(read, ?3) WHERE grp = ?1 AND account = ?2", params![group, viewer, last])?;
        }
        let mut statement = self.db.prepare(
            "SELECT a.id, a.name, a.picture, m.admin FROM group_members m JOIN accounts a ON a.id = m.account
             WHERE m.grp = ?1 ORDER BY m.admin DESC, lower(a.name)",
        )?;
        let mut members: Vec<Value> = statement
            .query_map([group], |row| {
                Ok(json!({ "id": row.get::<_, i64>(0)?, "name": row.get::<_, String>(1)?, "picture": row.get::<_, Option<String>>(2)?, "admin": row.get::<_, bool>(3)? }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        // What each member wears, for their frame and name.
        for member in &mut members {
            self.dress(member)?;
        }
        Ok(json!({
            "group": { "id": group, "name": name, "created": created, "admin": admin, "count": members.len(), "max": MAX_MEMBERS, "crew": self.crew_emblem_of_group(group)? },
            "members": members,
            "messages": messages,
            "more": more,
            "me": viewer,
        }))
    }

    /// The group's messages that hold what `ask` looks for, newest first, as
    /// `viewer`, one of its members, sees them. Nothing is marked read.
    pub fn group_search(&self, group: i64, viewer: i64, ask: &SearchAsk) -> Result<Value> {
        self.group_member(group, viewer)?;
        let mut answer = json!({ "me": viewer, "messages": [], "next": null });
        let Some(words) = Words::new(&ask.q) else { return Ok(answer) };
        // A photo's or GIF's body only says that it is one.
        let (found, next) = self.search_scan(
            &words,
            "SELECT m.id, a.name, CASE m.kind WHEN 'text' THEN m.body || ' ' || COALESCE(t.body, '') ELSE '' END
             FROM group_messages m JOIN accounts a ON a.id = m.sender
             LEFT JOIN group_translations t ON t.message = m.id AND t.lang = ?4
               AND NOT EXISTS (SELECT 1 FROM translation_off o WHERE o.account = m.sender)
             WHERE m.grp = ?1 AND m.id < ?2 AND m.kind NOT IN ('deleted', 'system')
               AND m.sender NOT IN (SELECT blocked FROM blocks WHERE blocker = ?3)
             ORDER BY m.id DESC",
            params![group, ask.before.unwrap_or(i64::MAX), viewer, ask.lang],
        )?;
        let mut messages = Vec::with_capacity(found.len());
        for id in found {
            for mut message in self.group_rows(group, viewer, "m.id = ?2", id, 1, true)? {
                if let Some(words) = self.kept_translation(crate::translate::Place::Group { id: group }, id, &ask.lang)? {
                    message["translated"] = json!(words);
                }
                messages.push(message);
            }
        }
        answer["messages"] = json!(messages);
        answer["next"] = json!(next);
        Ok(answer)
    }

    /// Messages matching `filter` (?1 the group, ?2 `key`), newest first, as
    /// `viewer`, one of its members, sees them. People the viewer blocked
    /// are left out.
    fn group_rows(&self, group: i64, viewer: i64, filter: &str, key: i64, limit: usize, newest_first: bool) -> Result<Vec<Value>> {
        let mut statement = self.db.prepare(&format!(
            "SELECT m.id, m.sender, a.name, a.picture, m.body, m.kind, m.reply_to, m.created, m.edited, m.effect
             FROM group_messages m LEFT JOIN accounts a ON a.id = m.sender
             WHERE m.grp = ?1 AND {filter}
               AND (m.sender IS NULL OR m.sender NOT IN (SELECT blocked FROM blocks WHERE blocker = ?3))
             ORDER BY m.id {} LIMIT {limit}",
            if newest_first { "DESC" } else { "ASC" }
        ))?;
        type Row = (i64, Option<i64>, Option<String>, Option<String>, String, String, Option<i64>, i64, i64, Option<String>);
        let rows: Vec<Row> = statement
            .query_map(params![group, key, viewer], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?, row.get(7)?, row.get(8)?, row.get(9)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut out = Vec::with_capacity(rows.len());
        for (id, sender, name, picture, body, kind, reply_to, created, edited, effect) in rows {
            let mut m = json!({
                "id": id,
                "author": sender.map(|s| json!({ "id": s, "name": name, "picture": picture, "badges": self.badges(s).unwrap_or_default(), "look": self.look(s).unwrap_or(serde_json::Value::Null) })),
                "body": body,
                "kind": kind,
                "created": created,
                "mine": sender == Some(viewer),
            });
            if edited > 0 {
                m["edited"] = json!(edited);
            }
            // The send effect its sender picked, played as it lands.
            if let Some(effect) = effect {
                m["effect"] = json!(effect);
            }
            if let Some(target) = reply_to {
                m["reply_to"] = self.group_quote(target)?;
            }
            match kind.as_str() {
                "photo" => {
                    let mut pics = self.db.prepare_cached("SELECT name, width, height FROM group_pictures WHERE message = ?1 ORDER BY position")?;
                    let list: Vec<Value> = pics
                        .query_map([id], |row| Ok(json!({ "name": row.get::<_, String>(0)?, "width": row.get::<_, i64>(1)?, "height": row.get::<_, i64>(2)? })))?
                        .collect::<rusqlite::Result<_>>()?;
                    m["pictures"] = json!(list);
                }
                "gif" => {
                    m["gif"] = self
                        .db
                        .query_row("SELECT gif, url, preview, width, height FROM group_gifs WHERE message = ?1", [id], |row| {
                            Ok(json!({ "id": row.get::<_, String>(0)?, "url": row.get::<_, String>(1)?, "preview": row.get::<_, String>(2)?, "width": row.get::<_, i64>(3)?, "height": row.get::<_, i64>(4)? }))
                        })
                        .optional()?
                        .unwrap_or(Value::Null);
                }
                _ => {}
            }
            m["reactions"] = json!(self.group_reactions(id, viewer)?);
            // Always there, so apps know these words were read for names.
            m["mentions"] = json!(if kind == "text" { self.group_mentions(id)? } else { Vec::new() });
            out.push(m);
        }
        // A sticker of its sender's Orien, drawn in place of the words.
        self.stickers_attach(Spot::Group, &mut out)?;
        Ok(out)
    }

    fn group_quote(&self, target: i64) -> Result<Value> {
        let found: Option<(Option<String>, String, String)> = self
            .db
            .query_row(
                "SELECT a.name, m.body, m.kind FROM group_messages m LEFT JOIN accounts a ON a.id = m.sender WHERE m.id = ?1",
                [target],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((name, body, kind)) = found else { return Ok(Value::Null) };
        let words: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut short: String = words.chars().take(QUOTE).collect();
        if short.chars().count() < words.chars().count() {
            short.push('…');
        }
        Ok(json!({ "id": target, "author_name": name.unwrap_or_default(), "body": short, "kind": kind }))
    }

    fn group_reactions(&self, message: i64, viewer: i64) -> Result<Vec<Value>> {
        let mut statement = self.db.prepare_cached(
            "SELECT r.emoji, r.account, a.name FROM group_reactions r JOIN accounts a ON a.id = r.account WHERE r.message = ?1 ORDER BY r.rowid",
        )?;
        let rows = statement.query_map([message], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?)))?;
        let mut out: Vec<Value> = Vec::new();
        for row in rows {
            let (emoji, account, name) = row?;
            let i = match out.iter().position(|r| r["emoji"] == emoji.as_str()) {
                Some(i) => i,
                None => {
                    out.push(json!({ "emoji": emoji, "count": 0, "me": false, "names": [] }));
                    out.len() - 1
                }
            };
            let r = &mut out[i];
            r["count"] = json!(r["count"].as_i64().unwrap_or(0) + 1);
            if account == viewer {
                r["me"] = json!(true);
            }
            if let Some(names) = r["names"].as_array_mut() {
                names.push(json!(name));
            }
        }
        self.mark_supers(Place::Group, message, viewer, &mut out)?;
        Ok(out)
    }

    /// People `viewer` might put in a group: those they've talked with
    /// first, then anyone whose name matches, never anyone blocked either
    /// way or suspended. At most ten.
    pub fn group_people(&self, viewer: i64, query: &str) -> Result<Vec<Value>> {
        let query: String = query.trim().trim_start_matches('@').chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(20).collect();
        let lower = query.to_ascii_lowercase();
        let hidden = "a.id IN (SELECT account FROM suspended)
             OR a.id IN (SELECT blocker FROM blocks WHERE blocked = ?1 UNION SELECT blocked FROM blocks WHERE blocker = ?1)";
        let mut statement = self.db.prepare(&format!(
            "SELECT a.id, a.name, a.picture, 0 AS rank, MAX(c.updated) AS recent
             FROM conversations c JOIN accounts a ON a.id = CASE WHEN c.buyer = ?1 THEN c.seller ELSE c.buyer END
             WHERE (c.buyer = ?1 OR c.seller = ?1) AND EXISTS (SELECT 1 FROM messages m WHERE m.conversation = c.id)
               AND instr(lower(a.name), ?2) > 0 AND NOT ({hidden})
             GROUP BY a.id
             UNION ALL
             SELECT a.id, a.name, a.picture, 1, 0 FROM accounts a
             WHERE ?2 != '' AND lower(a.name) LIKE ?2 || '%' AND a.id != ?1 AND NOT ({hidden})
             ORDER BY 4, 5 DESC, 2 COLLATE NOCASE LIMIT 30"
        ))?;
        let rows: Vec<(i64, String, Option<String>)> =
            statement.query_map(params![viewer, lower], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut out: Vec<Value> = Vec::new();
        for (id, name, picture) in rows {
            if out.len() >= 10 || out.iter().any(|p| p["id"] == id) || !self.takes_messages(viewer, id)? {
                continue;
            }
            out.push(json!({ "id": id, "name": name, "picture": picture, "look": self.look(id)? }));
        }
        Ok(out)
    }

    /// Who of `typing` are in the group and not blocked by `viewer`, by name.
    pub fn group_typing(&self, group: i64, viewer: i64, typing: &[i64]) -> Result<Value> {
        let mut people = Vec::new();
        for &account in typing.iter().take(5) {
            if self.group_role(group, account)?.is_some() && !self.blocked_by(viewer, account)? {
                people.push(json!({ "id": account, "name": self.name_of(account)? }));
            }
        }
        Ok(json!(people))
    }
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/groups", get(list).post(create))
        .route("/api/market/groups/people", get(people))
        .route("/api/market/groups/{id}", get(page).put(rename))
        .route("/api/market/groups/{id}/search", get(search))
        .route("/api/market/groups/{id}/messages", post(send))
        .route("/api/market/groups/{id}/messages/{message}", put(edit).delete(delete))
        .route("/api/market/groups/{id}/messages/{message}/react", post(react))
        .route("/api/market/groups/{id}/members", post(add))
        .route("/api/market/groups/{id}/members/{account}", axum::routing::delete(remove).put(set_admin))
        .route("/api/market/groups/{id}/typing", post(typing))
}

fn private(answer: Value) -> Response {
    ([(axum::http::header::CACHE_CONTROL, "private, no-store")], Json(answer)).into_response()
}

async fn list(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    Ok(private(json!({ "groups": app.reading()?.groups_of(account)? })))
}

#[derive(Deserialize)]
pub struct PeopleAsk {
    #[serde(default)]
    q: String,
}

async fn people(State(app): State<Arc<App>>, headers: HeaderMap, Query(ask): Query<PeopleAsk>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    Ok(private(json!({ "people": app.store().group_people(account, &ask.q)? })))
}

#[derive(Deserialize)]
pub struct NewGroup {
    name: String,
    #[serde(default)]
    members: Vec<String>,
}

async fn create(State(app): State<Arc<App>>, headers: HeaderMap, Json(given): Json<NewGroup>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let name = Store::group_name_checked(&given.name).map_err(refused)?;
    let words = name.clone();
    screened(&app, "group name", move |s| s.message(&words)).await?;
    let id = app.store().create_group(account, &name, &given.members).map_err(refused)?;
    Ok(Json(json!({ "id": id })).into_response())
}

#[derive(Deserialize, Default)]
pub struct PageAsk {
    before: Option<i64>,
    /// Loading ahead: leave it unread.
    #[serde(default)]
    peek: bool,
}

async fn page(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Query(ask): Query<PageAsk>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let typing = app.typing.who(crate::typing::Place::Group(id), Some(account));
    let store = app.store();
    let mut answer = store.group_page(id, account, ask.before, !ask.peek).map_err(|_| Failure::NotFound)?;
    answer["typing"] = store.group_typing(id, account, &typing)?;
    Ok(private(answer))
}

async fn search(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Query(ask): Query<SearchAsk>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    Ok(private(app.reading()?.group_search(id, account, &ask).map_err(|_| Failure::NotFound)?))
}

#[derive(Deserialize)]
pub struct Rename {
    name: String,
}

async fn rename(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(given): Json<Rename>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let name = Store::group_name_checked(&given.name).map_err(refused)?;
    let words = name.clone();
    screened(&app, "group name", move |s| s.message(&words)).await?;
    app.store().group_rename(id, account, &name).map_err(refused)?;
    Ok(Json(json!({})).into_response())
}

#[derive(Deserialize)]
pub struct NewMessage {
    #[serde(default)]
    body: String,
    gif: Option<Gif>,
    #[serde(default)]
    pictures: Vec<String>,
    reply_to: Option<i64>,
    /// A sticker of the sender's own Orien, by mood (stickers.rs), sent on
    /// its own in place of words, photos or a GIF.
    #[serde(default)]
    sticker: Option<String>,
    #[serde(default)]
    client_id: Option<String>,
    /// A send effect from the Rays shop that the sender owns ("send-confetti"),
    /// played for everyone in the group as the message lands.
    #[serde(default)]
    effect: Option<String>,
}

async fn send(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(given): Json<NewMessage>) -> Result<Response, Failure> {
    let sender = app.signed_in(&headers)?;
    let mark = Mark::new(sender, &format!("g{id}"), &given.client_id);
    let again = |mark: &Mark| Ok(app.store().sent_before(mark)?.map(|message| Json(json!({ "id": message })).into_response()));
    app.sends.once(mark.clone(), again, send_once(app.clone(), sender, id, given, mark)).await
}

async fn send_once(app: Arc<App>, sender: i64, id: i64, given: NewMessage, mark: Option<Mark>) -> Result<Response, Failure> {
    // A sticker's words are always the same: nothing to screen, and nobody
    // named in them.
    let (message, others, words) = if let Some(mood) = &given.sticker {
        crate::stickers::alone(&given.body, &given.pictures, given.gif.is_some()).map_err(refused)?;
        app.store().send_marked(mark.as_ref(), |s| s.group_send_sticker(id, sender, mood, given.reply_to), |sent| sent.0).map_err(refused)?
    } else {
        // Photos were screened as they were uploaded; a GIF comes from
        // KLIPY's filtered search. Words are read first.
        if given.pictures.is_empty() && given.gif.is_none() {
            let text = Store::group_text(&given.body).map_err(refused)?;
            {
                let store = app.store();
                store.group_may_send(id, sender).map_err(refused)?;
                store.send_effect(sender, given.effect.as_deref()).map_err(refused)?;
            }
            screened(&app, "message", move |s| s.message(&text)).await?;
        }
        let (message, others) = app
            .store()
            .send_marked(mark.as_ref(), |s| {
                s.group_send(id, sender, &given.body, given.gif.as_ref(), &given.pictures, given.reply_to, given.effect.as_deref())
            }, |sent| sent.0)
            .map_err(refused)?;
        (message, others, given.body.clone())
    };
    app.typing.mark(crate::typing::Place::Group(id), sender, false);
    let (name, group) = {
        let store = app.store();
        let name = store.account(sender)?.map(|a| a.name).unwrap_or_default();
        let group: String = store.db.query_row("SELECT name FROM chat_groups WHERE id = ?1", [id], |row| row.get(0)).map_err(anyhow::Error::from)?;
        (name, group)
    };
    let kind = if !given.pictures.is_empty() { "photo" } else if given.gif.is_some() { "gif" } else { "text" };
    let said = crate::push::message_text(&name, kind, &words, None);
    // Members named with @ hear that they were, as in the Orien group chat.
    let named = if kind == "text" { app.store().group_mentioned(message)? } else { Vec::new() };
    for account in others {
        let body = if named.contains(&account) {
            format!("{name} mentioned you in {group}: {}", crate::push::message_text("", kind, &words, None).trim_start_matches(": "))
        } else {
            format!("{group}: {said}")
        };
        app.tell(crate::push::Event { account, address: None, body, kind: "message", open: json!({ "group": id }) });
    }
    Ok(Json(json!({ "id": message })).into_response())
}

#[derive(Deserialize)]
pub struct NewWords {
    body: String,
}

async fn edit(State(app): State<Arc<App>>, headers: HeaderMap, Path((id, message)): Path<(i64, i64)>, Json(given): Json<NewWords>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let body = app.store().group_check_edit(id, account, message, &given.body).map_err(refused)?;
    let words = body.clone();
    screened(&app, "message", move |s| s.message(&words)).await?;
    app.store().group_edit(id, account, message, &body).map_err(refused)?;
    Ok(Json(json!({ "edited": true })).into_response())
}

async fn delete(State(app): State<Arc<App>>, headers: HeaderMap, Path((id, message)): Path<(i64, i64)>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let files = app.store().group_delete(id, account, message).map_err(refused)?;
    for file in files {
        app.images.remove(&file);
    }
    Ok(Json(json!({ "deleted": true })).into_response())
}

#[derive(Deserialize)]
pub struct Reaction {
    emoji: String,
    /// A super reaction, paid with Rays (supers.rs).
    #[serde(default, rename = "super")]
    super_: bool,
}

async fn react(State(app): State<Arc<App>>, headers: HeaderMap, Path((id, message)): Path<(i64, i64)>, Json(given): Json<Reaction>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let store = app.store();
    let (reacted, _) = store.group_reaction(id, account, message, &given.emoji, given.super_).map_err(refused)?;
    if given.super_ {
        return Ok(Json(store.super_answer(account)?).into_response());
    }
    Ok(Json(json!({ "on": reacted.on() })).into_response())
}

#[derive(Deserialize)]
pub struct People {
    names: Vec<String>,
}

async fn add(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(given): Json<People>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let added = app.store().group_add(id, account, &given.names).map_err(refused)?;
    Ok(Json(json!({ "added": added })).into_response())
}

async fn remove(State(app): State<Arc<App>>, headers: HeaderMap, Path((id, member)): Path<(i64, i64)>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    app.store().group_remove(id, account, member).map_err(refused)?;
    Ok(Json(json!({})).into_response())
}

#[derive(Deserialize)]
pub struct Admin {
    admin: bool,
}

async fn set_admin(State(app): State<Arc<App>>, headers: HeaderMap, Path((id, member)): Path<(i64, i64)>, Json(given): Json<Admin>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    app.store().group_set_admin(id, account, member, given.admin).map_err(refused)?;
    Ok(Json(json!({})).into_response())
}

#[derive(Deserialize)]
pub struct TypingNow {
    #[serde(default = "yes")]
    on: bool,
}

fn yes() -> bool {
    true
}

async fn typing(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(given): Json<TypingNow>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    app.store().group_member(id, account).map_err(|_| Failure::NotFound)?;
    app.typing.mark(crate::typing::Place::Group(id), account, given.on);
    Ok(Json(json!({})).into_response())
}

#[cfg(test)]
mod tests {
    use crate::store::Store;

    fn people() -> (Store, i64, i64, i64, i64) {
        let store = Store::in_memory().unwrap();
        let ids: Vec<i64> =
            ["Maya", "Sam", "Ana", "Joe"].iter().map(|n| store.create_account_with_email(n, &format!("{n}@example.com")).unwrap().id).collect();
        (store, ids[0], ids[1], ids[2], ids[3])
    }

    #[test]
    fn a_group_is_started_with_people_and_only_they_see_it() {
        let (store, maya, sam, ana, joe) = people();
        assert!(store.create_group(maya, " ", &["Sam".into()]).is_err(), "a name");
        assert!(store.create_group(maya, "Trip", &[]).is_err(), "someone else");
        assert!(store.create_group(maya, "Trip", &["nobody".into()]).is_err());
        let g = store.create_group(maya, "Weekend   trip", &["Sam".into(), "@ana".into(), "Maya".into()]).unwrap();
        let page = store.group_page(g, sam, None, true).unwrap();
        assert_eq!(page["group"]["name"], "Weekend trip");
        assert_eq!(page["members"].as_array().unwrap().len(), 3);
        assert_eq!(page["messages"][0]["kind"], "system");
        assert!(store.group_page(g, joe, None, true).is_err(), "not in it");
        assert!(store.groups_of(joe).unwrap().is_empty());

        let (id, others) = store.group_send(g, sam, "hi all", None, &[], None, None).unwrap();
        assert_eq!(others.len(), 2);
        assert!(store.group_send(g, joe, "me too", None, &[], None, None).is_err());
        let list = store.groups_of(ana).unwrap();
        assert_eq!((list[0]["unread"].as_bool(), list[0]["last"]["body"].as_str()), (Some(true), Some("hi all")));
        assert_eq!(store.groups_unread(ana).unwrap(), 1);
        store.group_page(g, ana, None, true).unwrap();
        assert_eq!(store.groups_unread(ana).unwrap(), 0, "read once opened");
        assert_eq!(store.groups_unread(sam).unwrap(), 0, "one's own message is read");

        store.group_send(g, ana, "yo", None, &[], Some(id), None).unwrap();
        let page = store.group_page(g, maya, None, true).unwrap();
        let last = page["messages"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(last["reply_to"]["body"], "hi all");
    }

    #[test]
    fn a_groups_search_is_its_members_own() {
        let (store, maya, sam, ana, joe) = people();
        let g = store.create_group(maya, "Trip", &["Sam".into(), "Ana".into()]).unwrap();
        let other = store.create_group(joe, "Else", &["Ana".into()]).unwrap();
        store.group_send(other, joe, "the train elsewhere", None, &[], None, None).unwrap();
        let (gone, _) = store.group_send(g, sam, "a slow train", None, &[], None, None).unwrap();
        store.group_send(g, maya, "The night Train to Oslo", None, &[], None, None).unwrap();
        store.group_send(g, sam, "see you there", None, &[], None, None).unwrap();
        let look = |viewer: i64, q: &str| -> Vec<String> {
            let answer = store.group_search(g, viewer, &crate::chat_search::SearchAsk { q: q.into(), before: None, ..Default::default() }).unwrap();
            answer["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap().to_string()).collect()
        };
        assert_eq!(look(ana, "train"), ["The night Train to Oslo", "a slow train"]);
        assert_eq!(look(ana, "oslo night"), ["The night Train to Oslo"]);
        assert_eq!(look(ana, "@sam"), ["see you there", "a slow train"]);
        assert_eq!(store.groups_unread(ana).unwrap(), 2, "searching reads nothing");
        assert!(store.group_search(g, joe, &crate::chat_search::SearchAsk { q: "train".into(), before: None, ..Default::default() }).is_err(), "not in it");
        // A kept translation counts, unless its writer turned translating off.
        store.db.execute("INSERT INTO group_translations (message, lang, body, at) VALUES (?1, 'de', 'ein langsamer Zug', 1)", [gone]).unwrap();
        let german = |lang: &str| store.group_search(g, ana, &crate::chat_search::SearchAsk { q: "zug".into(), before: None, lang: lang.into() }).unwrap()["messages"].clone();
        assert_eq!(german("de")[0]["translated"], "ein langsamer Zug");
        assert!(german("en").as_array().unwrap().is_empty());
        store.set_translation(sam, false).unwrap();
        assert!(german("de").as_array().unwrap().is_empty());
        store.group_delete(g, sam, gone).unwrap();
        assert_eq!(look(ana, "train").len(), 1);
        store.block_account(ana, maya, true).unwrap();
        assert!(look(ana, "train").is_empty());
    }

    #[test]
    fn the_picker_offers_people_talked_with_then_names() {
        let (store, maya, sam, ana, joe) = people();
        let c = store.direct_conversation(maya, "Joe").unwrap();
        store.send(c, maya, "hi", None).unwrap();
        let all: Vec<String> = store.group_people(maya, "").unwrap().iter().map(|p| p["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(all, vec!["Joe"], "with nothing typed, those talked with");
        let a: Vec<String> = store.group_people(maya, "a").unwrap().iter().map(|p| p["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(a, vec!["Ana"]);
        store.block_account(sam, maya, true).unwrap();
        assert!(store.group_people(maya, "sa").unwrap().is_empty(), "not someone who blocked you");
        let _ = (ana, joe);
    }

    #[test]
    fn admins_add_remove_rename_and_hand_over() {
        let (store, maya, sam, ana, joe) = people();
        let g = store.create_group(maya, "Team", &["Sam".into()]).unwrap();
        store.group_send(g, sam, "before Ana", None, &[], None, None).unwrap();
        assert!(store.group_add(g, sam, &["Ana".into()]).is_err(), "only admins add");
        store.group_add(g, maya, &["Ana".into()]).unwrap();
        let hers = store.group_page(g, ana, None, true).unwrap();
        let before = hers["messages"].as_array().unwrap().iter().find(|m| m["body"] == "before Ana").expect("newcomers see the history")["id"].as_i64().unwrap();
        assert!(store.group_react(g, ana, before, "👍").unwrap().0, "and answer or react to it");
        store.group_send(g, ana, "hi Sam", None, &[], Some(before), None).unwrap();
        assert!(store.group_rename(g, sam, "Mine").is_err());
        store.group_rename(g, maya, "Team two").unwrap();
        assert!(store.group_remove(g, sam, ana).is_err(), "only admins remove others");
        store.group_set_admin(g, maya, sam, true).unwrap();
        store.group_remove(g, sam, ana).unwrap();
        assert!(store.group_page(g, ana, None, true).is_err());
        assert!(store.group_set_admin(g, maya, maya, false).is_ok(), "Sam stays admin");
        assert!(store.group_set_admin(g, sam, sam, false).is_err(), "the last admin can't step down");
        store.group_remove(g, sam, sam).unwrap();
        let page = store.group_page(g, maya, None, true).unwrap();
        assert_eq!(page["group"]["admin"], true, "the last admin left: the first to join takes over");
        store.block_account(joe, maya, true).unwrap();
        assert!(store.group_add(g, maya, &["Joe".into()]).is_err(), "not someone who blocked you");
        store.group_remove(g, maya, maya).unwrap();
        assert!(store.groups_of(maya).unwrap().is_empty(), "the last one out ends it");
    }

    #[test]
    fn people_added_before_history_was_shared_see_it_now() {
        let (store, maya, sam, ana, joe) = people();
        // A database from then: the column is there, and Ana was added late.
        store.db.execute("ALTER TABLE group_members ADD COLUMN since INTEGER NOT NULL DEFAULT 0", []).unwrap();
        let g = store.create_group(maya, "Old", &["Sam".into()]).unwrap();
        let (first, _) = store.group_send(g, sam, "first", None, &[], None, None).unwrap();
        store.group_add(g, maya, &["Ana".into()]).unwrap();
        store.group_page(g, ana, None, true).unwrap();
        store.db.execute("UPDATE group_members SET since = ?1 WHERE grp = ?2 AND account = ?3", [first, g, ana]).unwrap();
        store.create_group_tables().unwrap();
        let sees = |who: i64| store.group_page(g, who, None, false).unwrap()["messages"].as_array().unwrap().iter().any(|m| m["id"] == first);
        assert!(sees(ana));
        assert_eq!(store.groups_unread(ana).unwrap(), 0, "old messages don't turn unread");
        store.group_add(g, maya, &["Joe".into()]).unwrap();
        assert!(sees(joe));
        // Only those in the group: once out, none of it.
        store.group_remove(g, maya, joe).unwrap();
        assert!(store.group_page(g, joe, None, false).is_err());
    }

    #[test]
    fn messages_are_edited_deleted_and_reacted_to() {
        let (store, maya, sam, ana, _) = people();
        let g = store.create_group(maya, "Chat", &["Sam".into(), "Ana".into()]).unwrap();
        let (id, _) = store.group_send(g, sam, "helo", None, &[], None, None).unwrap();
        assert!(store.group_edit(g, ana, id, "mine").is_err());
        store.group_edit(g, sam, id, "hello").unwrap();
        assert!(store.group_react(g, ana, id, "👍").unwrap().0);
        let page = store.group_page(g, ana, None, true).unwrap();
        let m = page["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap().clone();
        assert_eq!((m["body"].as_str(), m["edited"].is_number(), m["reactions"][0]["count"].as_i64()), (Some("hello"), true, Some(1)));
        assert!(store.group_delete(g, ana, id).is_err(), "not someone else's");
        store.group_delete(g, maya, id).unwrap();
        let page = store.group_page(g, ana, None, true).unwrap();
        let m = page["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap().clone();
        assert_eq!(m["kind"], "deleted");
        assert!(store.group_react(g, ana, id, "👍").is_err());

        store.add_post_picture(ana, "x.jpg", 10, 20).unwrap();
        let (photo, _) = store.group_send(g, ana, "", None, &["x.jpg".into()], None, None).unwrap();
        let page = store.group_page(g, sam, None, true).unwrap();
        let m = page["messages"].as_array().unwrap().iter().find(|m| m["id"] == photo).unwrap().clone();
        assert_eq!((m["kind"].as_str(), m["pictures"][0]["height"].as_i64()), (Some("photo"), Some(20)));
        assert_eq!(store.group_delete(g, ana, photo).unwrap(), vec!["x.jpg".to_string()]);
    }

    #[test]
    fn a_send_effect_goes_with_a_group_message_until_it_is_deleted() {
        use serde_json::{Value, json};
        let (store, maya, sam, ana, _joe) = people();
        let cypher = store.create_account("cyph3r", "cyph3r").unwrap().id;
        let g = store.create_group(maya, "Trip", &["Sam".into(), "Ana".into(), "cyph3r".into()]).unwrap();
        let count = || store.group_page(g, maya, None, false).unwrap()["messages"].as_array().unwrap().len();
        let before = count();
        // Not his, or not a send effect: refused, and nothing is posted.
        let refused = |id: &str| store.group_send(g, sam, "boom", None, &[], None, Some(id)).unwrap_err().to_string();
        assert_eq!(refused("send-supernova"), "You don't have that effect yet.");
        assert_eq!(refused("frame-eclipse"), "That effect isn't in the shop.");
        assert_eq!(count(), before);

        // Given one, he sends it with words and photos alike; the free accounts have them all.
        store.shop_buy(cypher, "send-supernova", Some(sam), crate::store::now()).unwrap();
        let (boom, _) = store.group_send(g, sam, "boom", None, &[], None, Some("send-supernova")).unwrap();
        store.add_post_picture(sam, "x.jpg", 10, 20).unwrap();
        let (photo, _) = store.group_send(g, sam, "", None, &["x.jpg".into()], None, Some("send-supernova")).unwrap();
        let (plain, _) = store.group_send(g, ana, "hi", None, &[], None, None).unwrap();
        let (free, _) = store.group_send(g, cypher, "party", None, &[], None, Some("send-confetti")).unwrap();
        let effect = |page: &Value, id: i64| page["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap().get("effect").cloned();
        let page = store.group_page(g, maya, None, true).unwrap();
        assert_eq!(effect(&page, boom), Some(json!("send-supernova")));
        assert_eq!(effect(&page, photo), Some(json!("send-supernova")));
        assert_eq!(effect(&page, plain), None, "left out when there is none");
        assert_eq!(effect(&page, free), Some(json!("send-confetti")));
        assert_eq!(store.groups_of(ana).unwrap()[0]["last"]["effect"], "send-confetti", "the list's last message too");

        // Editing keeps it; deleting drops it.
        store.group_edit(g, sam, boom, "BOOM").unwrap();
        store.group_delete(g, sam, photo).unwrap();
        let page = store.group_page(g, maya, None, true).unwrap();
        assert_eq!(effect(&page, boom), Some(json!("send-supernova")));
        assert_eq!(effect(&page, photo), None);
    }

    #[test]
    fn members_are_named_with_at_and_hear_it() {
        let (store, maya, sam, ana, joe) = people();
        let g = store.create_group(maya, "Night Shift", &["Sam".into(), "Ana".into()]).unwrap();
        let names = |page: &serde_json::Value, id: i64| -> Vec<String> {
            let m = page["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap().clone();
            m["mentions"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_string()).collect()
        };
        // Only members, each once, never yourself; Joe isn't in the group.
        let (id, _) = store.group_send(g, sam, "@ana and @MAYA, @Joe @Sam @ana", None, &[], None, None).unwrap();
        assert_eq!(names(&store.group_page(g, ana, None, false).unwrap(), id), vec!["Ana", "Maya"]);
        let mut told = store.group_mentioned(id).unwrap();
        told.sort();
        assert_eq!(told, { let mut both = vec![maya, ana]; both.sort(); both });
        assert!(!told.contains(&joe));
        // Someone who blocked the author keeps the pill but hears nothing.
        store.block_account(ana, sam, true).unwrap();
        assert_eq!(store.group_mentioned(id).unwrap(), vec![maya]);
        // An edit finds the names again.
        store.group_edit(g, sam, id, "just @maya").unwrap();
        assert_eq!(names(&store.group_page(g, maya, None, false).unwrap(), id), vec!["Maya"]);
        // Words without names, and deleted messages, name nobody.
        let (plain, _) = store.group_send(g, maya, "email me@example.com", None, &[], None, None).unwrap();
        assert!(names(&store.group_page(g, sam, None, false).unwrap(), plain).is_empty());
        store.group_delete(g, sam, id).unwrap();
        assert!(names(&store.group_page(g, maya, None, false).unwrap(), id).is_empty());
        assert!(store.group_mentioned(id).unwrap().is_empty());
    }
}
