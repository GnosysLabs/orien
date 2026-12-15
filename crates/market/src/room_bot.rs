//! Orien's bot in the group chat. Anyone who can talk there names it with
//! @OrienBot, or answers one of its messages, and it answers in the chat a
//! few seconds later, as a reply to them. Its answers come from the same
//! Orien expert as Orien AI Support (the Discord bot's), told that it's
//! speaking in public: it knows the User Guide, the website and the paper,
//! and can't see anyone's wallet, account or balance, or move anything.
//!
//! It is one account, made here and kept in `room_bot`: it has no email, so
//! nobody can sign in as it, and its name holds "orien", which no one else
//! may take. Limits keep it from crowding the chat or running up a bill:
//! a few answers each per ten minutes and per day, and so many in all.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

use crate::api::App;
use crate::store::{Store, now};

/// The bot's name, as @ writes it.
pub const NAME: &str = "OrienBot";
/// Answers one person may have in ten minutes, and in a day.
const PER_TEN_MINUTES: i64 = 3;
const PER_DAY: i64 = 15;
/// Answers in a day for everyone together.
const ALL_PER_DAY: i64 = 400;
/// Answers being written at once; more wait their turn by being refused.
const AT_ONCE: usize = 4;
/// Messages up the thread of answers the bot reads, its question included.
const READ: usize = 6;
/// The longest answer posted.
const MAX_ANSWER: usize = 1200;
/// What's said when the expert can't answer.
const SORRY: &str = "Sorry, I couldn't answer just now. Please try again in a minute, or ask Orien AI Support in Messages.";

static WRITING: AtomicUsize = AtomicUsize::new(0);

impl Store {
    pub(crate) fn create_room_bot_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "-- The account Orien's bot speaks as in the group chat.
             CREATE TABLE IF NOT EXISTS room_bot (
                 id INTEGER PRIMARY KEY CHECK (id = 1),
                 account INTEGER NOT NULL REFERENCES accounts(id)
             );
             -- Each answer asked of it, for the limits; a day is kept.
             CREATE TABLE IF NOT EXISTS room_bot_asks (
                 account INTEGER NOT NULL,
                 at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS room_bot_asks_by ON room_bot_asks(account, at);
             CREATE INDEX IF NOT EXISTS room_bot_asks_at ON room_bot_asks(at);",
        )?;
        Ok(())
    }

    /// The bot's account, made the first time someone looks for it.
    pub fn room_bot_make(&self) -> Result<i64> {
        if let Some(bot) = self.room_bot_id()? {
            return Ok(bot);
        }
        {
            // Straight in: the name is one kept back from everyone else. A
            // name already taken long ago gets an underscore.
            let taken = |name: &str| -> Result<bool> {
                Ok(self.db.query_row("SELECT COUNT(*) > 0 FROM accounts WHERE lower(name) = lower(?1)", [name], |r| r.get(0))?)
            };
            let name = if taken(NAME)? { "Orien_Bot" } else { NAME };
            let handle = hex::encode(crate::store::random::<16>()?);
            self.db.execute(
                "INSERT INTO accounts (name, handle, email, bio, created) VALUES (?1, ?2, NULL, ?3, ?4)",
                params![name, handle, "Orien's bot. Name it with @ in the group chat and it answers questions about Orien.", now() as i64],
            )?;
            let account = self.db.last_insert_rowid();
            self.db.execute("INSERT INTO room_bot (id, account) VALUES (1, ?1)", [account])?;
            Ok(account)
        }
    }

    /// The bot's account.
    pub fn room_bot_id(&self) -> Result<Option<i64>> {
        Ok(self.db.query_row("SELECT account FROM room_bot WHERE id = 1", [], |r| r.get(0)).optional()?)
    }

    fn room_bot_asked(&self, account: i64, seconds: u64) -> Result<i64> {
        let since = now().saturating_sub(seconds) as i64;
        Ok(if account == 0 {
            self.db.query_row("SELECT COUNT(*) FROM room_bot_asks WHERE at > ?1", [since], |r| r.get(0))?
        } else {
            self.db.query_row("SELECT COUNT(*) FROM room_bot_asks WHERE account = ?1 AND at > ?2", params![account, since], |r| r.get(0))?
        })
    }

    /// Takes one of `account`'s answers, if they have one left.
    fn room_bot_take(&self, account: i64) -> Result<bool> {
        if self.room_bot_asked(account, 600)? >= PER_TEN_MINUTES
            || self.room_bot_asked(account, 86_400)? >= PER_DAY
            || self.room_bot_asked(0, 86_400)? >= ALL_PER_DAY
        {
            return Ok(false);
        }
        let at = now() as i64;
        self.db.execute("INSERT INTO room_bot_asks (account, at) VALUES (?1, ?2)", params![account, at])?;
        self.db.execute("DELETE FROM room_bot_asks WHERE at < ?1", [at - 86_400])?;
        Ok(true)
    }

    /// Whether message `id` was the bot's.
    fn room_by_bot(&self, id: i64) -> Result<bool> {
        let Some(bot) = self.room_bot_id()? else { return Ok(false) };
        Ok(self.db.query_row("SELECT author = ?2 FROM room_messages WHERE id = ?1", params![id, bot], |r| r.get(0)).optional()?.unwrap_or(false))
    }

    /// What the bot answers for message `id`: the message it answers, when
    /// `id` says nothing but @OrienBot and answers someone else's message
    /// (not the bot's own); otherwise `id` itself.
    pub(crate) fn room_bot_target(&self, id: i64) -> Result<i64> {
        let found: Option<(String, Option<i64>)> = self
            .db
            .query_row("SELECT body, reply_to FROM room_messages WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let Some((body, Some(to))) = found else { return Ok(id) };
        let pictures: bool = self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM room_pictures WHERE message = ?1) OR EXISTS (SELECT 1 FROM room_gifs WHERE message = ?1)",
            [id],
            |r| r.get(0),
        )?;
        let open: bool = self.db.query_row("SELECT removed = 0 FROM room_messages WHERE id = ?1", [to], |r| r.get(0)).optional()?.unwrap_or(false);
        if without_bot(&body).is_empty() && !pictures && open && !self.room_by_bot(to)? { Ok(to) } else { Ok(id) }
    }

    /// The thread the bot answers: message `id` and what it answers, and so
    /// on up, oldest first, as turns for the expert. Others' messages carry
    /// their names, since many people talk here.
    pub(crate) fn room_bot_turns(&self, id: i64) -> Result<Vec<Value>> {
        let bot = self.room_bot_id()?.unwrap_or(-1);
        let mut turns: Vec<(bool, String)> = Vec::new();
        let mut next = Some(id);
        while let Some(at) = next {
            if turns.len() >= READ {
                break;
            }
            let found: Option<(i64, String, String, Option<i64>)> = self
                .db
                .query_row(
                    "SELECT m.author, a.name, m.body, m.reply_to FROM room_messages m JOIN accounts a ON a.id = m.author
                     WHERE m.id = ?1 AND m.removed = 0",
                    [at],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?;
            let Some((author, name, body, reply_to)) = found else { break };
            if author == bot {
                turns.push((true, body));
            } else {
                let words = without_bot(&body);
                turns.push((false, format!("{name}: {}", if words.is_empty() { "(says hello to you)" } else { &words })));
            }
            next = reply_to;
        }
        turns.reverse();
        // Turns in a row from the same side read as one.
        let mut merged: Vec<(bool, String)> = Vec::new();
        for (mine, text) in turns {
            match merged.last_mut() {
                Some((was, kept)) if *was == mine => {
                    kept.push('\n');
                    kept.push_str(&text);
                }
                _ => merged.push((mine, text)),
            }
        }
        Ok(merged
            .into_iter()
            .map(|(mine, text)| json!({ "role": if mine { "assistant" } else { "user" }, "content": text }))
            .collect())
    }

    /// Posts the bot's answer to message `to`, which rings its writer's bell
    /// as any answer does.
    pub(crate) fn room_bot_post(&self, to: i64, answer: &str) -> Result<Option<i64>> {
        let Some(bot) = self.room_bot_id()? else { return Ok(None) };
        let asker: Option<i64> =
            self.db.query_row("SELECT author FROM room_messages WHERE id = ?1 AND removed = 0", [to], |r| r.get(0)).optional()?;
        // Taken down while the bot was writing: nothing to answer.
        let Some(asker) = asker else { return Ok(None) };
        let at = now() as i64;
        let body = cut(answer.trim(), MAX_ANSWER);
        self.db.execute("INSERT INTO room_messages (author, body, reply_to, created) VALUES (?1, ?2, ?3, ?4)", params![bot, body, to, at])?;
        let id = self.db.last_insert_rowid();
        self.bump_room_message(id)?;
        self.db.execute("INSERT INTO room_notices (account, reply, actor, created) VALUES (?1, ?2, ?3, ?4)", params![asker, id, bot, at])?;
        Ok(Some(id))
    }
}

/// `body` with every @OrienBot taken out, tidied.
fn without_bot(body: &str) -> String {
    let mut out = String::new();
    for word in body.split(' ') {
        let bare = word.trim_start_matches('@');
        let named = word.starts_with('@')
            && bare.trim_end_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).eq_ignore_ascii_case(NAME);
        if !named {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(word);
        }
    }
    out.trim().to_string()
}

/// `text` cut to `most` characters, at a space where it can be.
fn cut(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    let head: String = text.chars().take(most).collect();
    let at = head.rfind(char::is_whitespace).filter(|&i| i > most / 2).unwrap_or(head.len());
    format!("{}…", head[..at].trim_end())
}

/// After message `id` is sent: if it names the bot or answers it, the bot
/// answers. Says "thinking" when it will, "busy" when a limit holds it
/// back, and nothing otherwise.
pub(crate) fn asked(app: &Arc<App>, author: i64, id: i64, named: &[i64], reply_to: Option<i64>) -> Option<&'static str> {
    let store = app.store();
    let bot = store.room_bot_id().ok().flatten()?;
    let wanted = named.contains(&bot) || reply_to.is_some_and(|to| store.room_by_bot(to).unwrap_or(false));
    if !wanted || author == bot {
        return None;
    }
    let url = app.support_url()?;
    if WRITING.load(Ordering::SeqCst) >= AT_ONCE || !store.room_bot_take(author).unwrap_or(false) {
        return Some("busy");
    }
    // A bare "@OrienBot" in answer to someone's message asks the bot to
    // answer that message: it reads and answers the question itself.
    let to = store.room_bot_target(id).unwrap_or(id);
    let turns = store.room_bot_turns(to).ok()?;
    drop(store);
    WRITING.fetch_add(1, Ordering::SeqCst);
    // Everyone in the chat sees it typing until its answer is up.
    let typing = app.typing.hold(crate::typing::Place::Room, bot);
    let app = app.clone();
    tokio::task::spawn_blocking(move || {
        let answer = crate::support::ask_helper(&url, turns, Some("room")).unwrap_or_else(|error| {
            eprintln!("room bot: no answer: {error:#}");
            SORRY.to_string()
        });
        if let Err(error) = app.store().room_bot_post(to, &answer) {
            eprintln!("room bot: couldn't post: {error:#}");
        }
        drop(typing);
        WRITING.fetch_sub(1, Ordering::SeqCst);
    });
    Some("thinking")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn people() -> (Store, i64, i64) {
        let store = Store::in_memory().unwrap();
        let maya = store.create_account_with_email("Maya", "maya@example.com").unwrap().id;
        let sam = store.create_account_with_email("Sam", "sam@example.com").unwrap().id;
        store.verified_wallet_for_tests(maya, &"0".repeat(64)).unwrap();
        store.verified_wallet_for_tests(sam, &"1".repeat(64)).unwrap();
        (store, maya, sam)
    }

    #[test]
    fn the_bot_is_one_account_nobody_can_sign_in_to_or_copy() {
        let (store, _maya, _sam) = people();
        assert_eq!(store.room_bot_id().unwrap(), None);
        let bot = store.room_bot_make().unwrap();
        assert_eq!(store.account(bot).unwrap().unwrap().name, NAME);
        assert_eq!(store.email_of(bot).unwrap(), None);
        assert_eq!(store.room_bot_make().unwrap(), bot, "made once");
        assert!(store.new_name("OrienBot", None).is_err(), "nobody else may take its name");
    }

    #[test]
    fn it_reads_the_thread_it_answers_with_names() {
        let (store, maya, sam) = people();
        let first = store.room_send(maya, "@OrienBot how do I mine?", &[], None, None).unwrap();
        let answer = store.room_bot_post(first, "Open Mining and press Start.").unwrap().unwrap();
        let follow = store.room_send(sam, "and on a phone?", &[], None, Some(answer)).unwrap();
        let turns = store.room_bot_turns(follow).unwrap();
        assert_eq!(turns.len(), 3);
        assert_eq!(turns[0]["content"], "Maya: how do I mine?");
        assert_eq!(turns[1]["role"], "assistant");
        assert_eq!(turns[2]["content"], "Sam: and on a phone?");
        // The answer rings the asker's bell, as an answer does.
        let lines = store.room_notices(maya, 0, 0, false).unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0]["people"][0]["name"], NAME);
        let page = store.room_page(None, &Default::default()).unwrap();
        let bot_message = page["messages"].as_array().unwrap().iter().find(|m| m["id"] == answer).unwrap().clone();
        assert_eq!(bot_message["author"]["bot"], true);
    }

    #[test]
    fn a_bare_mention_in_answer_sends_the_bot_to_the_question() {
        let (store, maya, sam) = people();
        let question = store.room_send(maya, "how do I stake behind a validator?", &[], None, None).unwrap();
        let summon = store.room_send(sam, "@OrienBot", &[], None, Some(question)).unwrap();
        assert_eq!(store.room_bot_target(summon).unwrap(), question);
        let turns = store.room_bot_turns(question).unwrap();
        assert_eq!(turns.len(), 1);
        assert_eq!(turns[0]["content"], "Maya: how do I stake behind a validator?");
        // The answer goes to Maya's question, and rings her bell.
        let answer = store.room_bot_post(question, "Open Staking.").unwrap().unwrap();
        assert_eq!(store.room_notices(maya, 0, 0, false).unwrap()[0]["message"], answer);
        // Words of their own, or a bare mention answering the bot, ask as usual.
        let asked = store.room_send(sam, "@OrienBot what about this?", &[], None, Some(question)).unwrap();
        assert_eq!(store.room_bot_target(asked).unwrap(), asked);
        let again = store.room_send(sam, "@OrienBot", &[], None, Some(answer)).unwrap();
        assert_eq!(store.room_bot_target(again).unwrap(), again);
        let alone = store.room_send(sam, "@OrienBot", &[], None, None).unwrap();
        assert_eq!(store.room_bot_target(alone).unwrap(), alone);
    }

    #[test]
    fn its_limits_hold_per_person() {
        let (store, maya, sam) = people();
        for _ in 0..PER_TEN_MINUTES {
            assert!(store.room_bot_take(maya).unwrap());
        }
        assert!(!store.room_bot_take(maya).unwrap());
        assert!(store.room_bot_take(sam).unwrap());
    }

    #[test]
    fn long_answers_are_cut_and_its_name_left_out_of_questions() {
        assert_eq!(without_bot("@OrienBot, what is ORN? @orienbot"), "what is ORN?");
        assert_eq!(without_bot("hi @Maya"), "hi @Maya");
        let long = "word ".repeat(400);
        let short = cut(&long, MAX_ANSWER);
        assert!(short.chars().count() <= MAX_ANSWER + 1 && short.ends_with('…'));
    }
}
