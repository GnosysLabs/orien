//! Orien Announcements: a channel everyone reads and only a few accounts
//! write in, like a Telegram channel. Announcements come from the channel,
//! never from a person: who wrote each is kept for the record but never
//! shown. Anyone can read, signed in or not. Signed-in readers keep how far
//! they have read on the server, so every device shows the same unread
//! count. A new announcement is told on every signed-in phone.
//!
//! Only trusted accounts write here, so announcements are not screened by
//! the model; recovery words are still refused, as in the group chat.

use crate::api::{App, Failure, refused};
use crate::community::MAX_PICTURES;
use crate::store::{Store, now};
use anyhow::{Result, bail};
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

/// The accounts, by name, that may post announcements. They are written
/// down by id the first time they are found, so a later rename can't hand
/// the privilege to someone else.
pub const ANNOUNCERS: [&str; 2] = ["cyph3r", "spaceface"];

/// What the channel is called, on phones and in the apps.
pub const CHANNEL: &str = "Orien Announcements";

/// The longest announcement, in characters.
pub const MAX_ANNOUNCEMENT: usize = 4000;
/// Announcements in one answer.
const PAGE: usize = 50;
/// How much of an announcement a phone shows.
const ON_PHONES: usize = 140;

/// `body` on one line, cut to `most` characters.
fn short(body: &str, most: usize) -> String {
    let words: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = words.chars().take(most).collect();
    if cut.chars().count() < words.chars().count() { format!("{cut}…") } else { cut }
}

/// What a phone shows for an announcement: its first words, or "Photo".
pub fn phone_text(body: &str) -> String {
    let text = short(body, ON_PHONES);
    if text.is_empty() { "Photo".to_string() } else { text }
}

/// Tidies an announcement's words, or says why they can't be posted.
fn tidy(body: &str, pictures: bool) -> Result<String> {
    let body = body.trim().replace("\r\n", "\n");
    if body.chars().count() > MAX_ANNOUNCEMENT {
        bail!("an announcement is at most {MAX_ANNOUNCEMENT} characters");
    }
    if body.chars().any(|c| c.is_control() && c != '\n') {
        bail!("an announcement can't hold control characters");
    }
    // Everyone reads the channel: recovery words posted here are as good
    // as gone.
    if crate::support::looks_like_phrase(&body) {
        bail!("that looks like recovery words, so it wasn't sent: never share them with anyone. Orien will never ask for them");
    }
    if body.is_empty() && !pictures {
        bail!("write something first");
    }
    Ok(body)
}

impl Store {
    pub(crate) fn create_announcement_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS announcements (
                 id INTEGER PRIMARY KEY,
                 -- Who wrote it, for the record; never shown.
                 author INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
                 body TEXT NOT NULL DEFAULT '',
                 created INTEGER NOT NULL,
                 -- When its words last changed (0: never).
                 edited INTEGER NOT NULL DEFAULT 0
             );
             -- Photos on announcements: uploaded through the Community's
             -- photo upload, then moved here when it's posted.
             CREATE TABLE IF NOT EXISTS announcement_pictures (
                 name TEXT PRIMARY KEY,
                 announcement INTEGER NOT NULL REFERENCES announcements(id) ON DELETE CASCADE,
                 position INTEGER NOT NULL,
                 width INTEGER NOT NULL,
                 height INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS announcement_pictures_by_announcement ON announcement_pictures(announcement, position);
             -- How far each person has read, on any of their devices: the
             -- newest announcement they've seen.
             CREATE TABLE IF NOT EXISTS announcement_reads (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 last INTEGER NOT NULL,
                 at INTEGER NOT NULL
             );
             -- Who may post, by id.
             CREATE TABLE IF NOT EXISTS announcers (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE
             );
             CREATE TABLE IF NOT EXISTS announcement_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )?;
        self.seed_announcers()
    }

    /// Writes down each announcer by id, once, from their name when first
    /// found. Each name is done on its own, so while one hasn't been made
    /// yet (a fresh database), another account taking the name of one
    /// already found gains nothing.
    fn seed_announcers(&self) -> Result<()> {
        for name in ANNOUNCERS {
            let key = format!("announcer:{}", name.to_lowercase());
            let done: bool =
                self.db.query_row("SELECT EXISTS(SELECT 1 FROM announcement_meta WHERE key = ?1)", [&key], |r| r.get(0))?;
            if done {
                continue;
            }
            let found = self.db.execute(
                "INSERT OR IGNORE INTO announcers (account) SELECT id FROM accounts WHERE lower(name) = lower(?1)",
                [name],
            )?;
            if found > 0 {
                self.db.execute("INSERT OR IGNORE INTO announcement_meta (key, value) VALUES (?1, '1')", [&key])?;
            }
        }
        Ok(())
    }

    /// Whether `account` may post, change and delete announcements.
    pub fn announcer(&self, account: i64) -> Result<bool> {
        self.seed_announcers()?;
        self.is_announcer(account)
    }

    /// Whether `seed_announcers` has someone to add.
    fn announcers_to_seed(&self) -> Result<bool> {
        for name in ANNOUNCERS {
            let to_add: bool = self.db.query_row(
                "SELECT NOT EXISTS (SELECT 1 FROM announcement_meta WHERE key = ?1) AND EXISTS (SELECT 1 FROM accounts WHERE lower(name) = lower(?2))",
                [&format!("announcer:{}", name.to_lowercase()), name],
                |r| r.get(0),
            )?;
            if to_add {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn is_announcer(&self, account: i64) -> Result<bool> {
        if self.is_suspended(account)? {
            return Ok(false);
        }
        Ok(self.db.query_row("SELECT EXISTS(SELECT 1 FROM announcers WHERE account = ?1)", [account], |r| r.get(0))?)
    }

    fn may_announce(&self, account: i64) -> Result<()> {
        if !self.announcer(account)? {
            bail!("only Orien can post in {CHANNEL}");
        }
        Ok(())
    }

    /// Posts an announcement with photos uploaded by `author`. Gives its id.
    pub fn announce(&self, author: i64, body: &str, pictures: &[String]) -> Result<i64> {
        self.may_announce(author)?;
        if pictures.len() > MAX_PICTURES {
            bail!("an announcement has at most {MAX_PICTURES} photos");
        }
        let body = tidy(body, !pictures.is_empty())?;
        self.db.execute("BEGIN IMMEDIATE", [])?;
        let done = (|| -> Result<i64> {
            self.db.execute("INSERT INTO announcements (author, body, created) VALUES (?1, ?2, ?3)", params![author, body, now() as i64])?;
            let id = self.db.last_insert_rowid();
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
                    bail!("a photo on this announcement wasn't uploaded by you, or is used already");
                };
                self.db.execute("DELETE FROM post_pictures WHERE name = ?1", [name])?;
                self.db.execute(
                    "INSERT INTO announcement_pictures (name, announcement, position, width, height) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![name, id, position as i64, width, height],
                )?;
            }
            Ok(id)
        })();
        match done {
            Ok(id) => {
                self.db.execute("COMMIT", [])?;
                Ok(id)
            }
            Err(error) => {
                self.db.execute("ROLLBACK", [])?;
                Err(error)
            }
        }
    }

    /// Changes an announcement's words; it shows as edited. Gives false
    /// when there is no such announcement.
    pub fn edit_announcement(&self, account: i64, id: i64, body: &str) -> Result<bool> {
        self.may_announce(account)?;
        let pictures: Option<bool> = self
            .db
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM announcement_pictures WHERE announcement = ?1) FROM announcements WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(pictures) = pictures else { return Ok(false) };
        let body = tidy(body, pictures)?;
        self.db.execute("UPDATE announcements SET body = ?2, edited = ?3 WHERE id = ?1", params![id, body, now() as i64])?;
        // New words: their translations are made again.
        self.db.execute("DELETE FROM announcement_translations WHERE message = ?1", [id])?;
        Ok(true)
    }

    /// Deletes an announcement for good. Gives false when there was none.
    pub fn delete_announcement(&self, account: i64, id: i64) -> Result<bool> {
        self.may_announce(account)?;
        self.db.execute("DELETE FROM announcement_pictures WHERE announcement = ?1", [id])?;
        self.db.execute("DELETE FROM announcement_translations WHERE message = ?1", [id])?;
        Ok(self.db.execute("DELETE FROM announcements WHERE id = ?1", [id])? == 1)
    }

    /// The newest announcement `account` has read, on any device (0: none).
    pub fn announcements_read(&self, account: i64) -> Result<i64> {
        Ok(self
            .db
            .query_row("SELECT last FROM announcement_reads WHERE account = ?1", [account], |row| row.get(0))
            .optional()?
            .unwrap_or(0))
    }

    /// Notes that `account` has read up to `id`; never moves back, and
    /// never past the newest announcement. Answers how far they have read.
    pub fn mark_announcements_read(&self, account: i64, id: i64) -> Result<i64> {
        let newest: i64 = self.db.query_row("SELECT COALESCE(MAX(id), 0) FROM announcements", [], |row| row.get(0))?;
        let id = id.clamp(0, newest);
        self.db.execute(
            "INSERT INTO announcement_reads (account, last, at) VALUES (?1, ?2, ?3)
             ON CONFLICT(account) DO UPDATE SET last = MAX(last, excluded.last), at = excluded.at",
            params![account, id, now() as i64],
        )?;
        self.announcements_read(account)
    }

    /// Announcements matching `filter` (?1 is `key`), newest first.
    fn announcement_rows(&self, filter: &str, key: i64, limit: usize) -> Result<Vec<Value>> {
        let mut statement =
            self.db.prepare(&format!("SELECT id, body, created, edited FROM announcements WHERE {filter} ORDER BY id DESC LIMIT {limit}"))?;
        let rows: Vec<(i64, String, i64, i64)> =
            statement.query_map([key], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut pictures = self.db.prepare_cached("SELECT name FROM announcement_pictures WHERE announcement = ?1 ORDER BY position")?;
        let mut found = Vec::with_capacity(rows.len());
        for (id, body, created, edited) in rows {
            let names: Vec<String> = pictures.query_map([id], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
            found.push(json!({ "id": id, "body": body, "pictures": names, "created": created, "edited": edited > 0 }));
        }
        Ok(found)
    }

    /// The newest page of announcements, or the page `before` one, oldest
    /// first, as `viewer` sees it.
    pub fn announcements_page(&self, viewer: Option<i64>, before: Option<i64>) -> Result<Value> {
        let mut messages = match before {
            Some(before) => self.announcement_rows("id < ?1", before, PAGE + 1)?,
            None => self.announcement_rows("?1 = ?1", 0, PAGE + 1)?,
        };
        let more = messages.len() > PAGE;
        messages.truncate(PAGE);
        messages.reverse();
        let latest: Option<i64> = self.db.query_row("SELECT MAX(id) FROM announcements", [], |row| row.get(0))?;
        let (can_post, read) = match viewer {
            Some(viewer) => (self.announcer(viewer)?, self.announcements_read(viewer)?),
            None => (false, 0),
        };
        Ok(json!({ "messages": messages, "more": more, "can_post": can_post, "read": read, "latest": latest }))
    }

    /// The newest announcement, and how many `viewer` hasn't read.
    pub fn announcements_summary(&self, viewer: Option<i64>) -> Result<Value> {
        let latest = self.announcement_rows("?1 = ?1", 0, 1)?.pop();
        let (can_post, unread) = match viewer {
            Some(viewer) => {
                let read = self.announcements_read(viewer)?;
                let unread: i64 = self.db.query_row("SELECT COUNT(*) FROM announcements WHERE id > ?1", [read], |row| row.get(0))?;
                (self.is_announcer(viewer)?, unread)
            }
            None => (false, 0),
        };
        Ok(json!({ "latest": latest, "unread": unread, "can_post": can_post }))
    }
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/announcements", get(page).post(post_one))
        .route("/api/market/announcements/summary", get(summary))
        .route("/api/market/announcements/read", post(mark_read))
        .route("/api/market/announcements/{id}", axum::routing::put(edit).delete(remove))
}

const NO_STORE: (axum::http::HeaderName, &str) = (axum::http::header::CACHE_CONTROL, "private, no-store");

/// Refused unless the signed-in person may post.
fn announcer(app: &App, headers: &HeaderMap) -> Result<i64, Failure> {
    let account = app.signed_in(headers)?;
    if !app.store().announcer(account)? {
        return Err(Failure::Forbidden(format!("only Orien can post in {CHANNEL}")));
    }
    Ok(account)
}

#[derive(Deserialize)]
pub struct PageAsk {
    before: Option<i64>,
}

async fn page(State(app): State<Arc<App>>, headers: HeaderMap, Query(ask): Query<PageAsk>) -> Result<Response, Failure> {
    let viewer = app.signed_in(&headers).ok();
    let answer = app.store().announcements_page(viewer, ask.before)?;
    Ok(([NO_STORE], Json(answer)).into_response())
}

async fn summary(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let viewer = app.signed_in(&headers).ok();
    if viewer.is_some() && app.reading()?.announcers_to_seed()? {
        app.store().seed_announcers()?;
    }
    let answer = app.reading()?.announcements_summary(viewer)?;
    Ok(([NO_STORE], Json(answer)).into_response())
}

#[derive(Deserialize)]
pub struct NewAnnouncement {
    #[serde(default)]
    body: String,
    #[serde(default)]
    pictures: Vec<String>,
}

/// Posts an announcement, then tells every signed-in phone. The phones are
/// told by the push watcher, off this request.
async fn post_one(State(app): State<Arc<App>>, headers: HeaderMap, Json(given): Json<NewAnnouncement>) -> Result<Response, Failure> {
    let author = announcer(&app, &headers)?;
    let id = app.store().announce(author, &given.body, &given.pictures).map_err(refused)?;
    app.tell(crate::push::Event {
        account: author,
        address: None,
        body: phone_text(&given.body),
        kind: "announcement",
        open: json!({ "announcement": id }),
    });
    Ok(Json(json!({ "id": id })).into_response())
}

#[derive(Deserialize)]
pub struct NewWords {
    body: String,
}

async fn edit(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(given): Json<NewWords>) -> Result<Response, Failure> {
    let account = announcer(&app, &headers)?;
    if !app.store().edit_announcement(account, id, &given.body).map_err(refused)? {
        return Err(Failure::NotFound);
    }
    Ok(Json(json!({ "edited": true })).into_response())
}

async fn remove(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Response, Failure> {
    let account = announcer(&app, &headers)?;
    if !app.store().delete_announcement(account, id).map_err(refused)? {
        return Err(Failure::NotFound);
    }
    Ok(Json(json!({ "removed": true })).into_response())
}

#[derive(Deserialize)]
pub struct Read {
    upto: i64,
}

/// Read up to an announcement, on one device: the others see it too.
async fn mark_read(State(app): State<Arc<App>>, headers: HeaderMap, Json(given): Json<Read>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let read = app.store().mark_announcements_read(account, given.upto)?;
    Ok(Json(json!({ "read": read })).into_response())
}

#[cfg(test)]
mod tests {
    use crate::store::Store;

    fn people() -> (Store, i64, i64) {
        let store = Store::in_memory().unwrap();
        let orien = store.create_account_with_email("cyph3r", "cyph3r@example.com").unwrap().id;
        let maya = store.create_account_with_email("Maya", "maya@example.com").unwrap().id;
        (store, orien, maya)
    }

    #[test]
    fn only_announcers_post_and_a_rename_passes_nothing_on() {
        let (store, orien, maya) = people();
        assert!(store.announcer(orien).unwrap());
        assert!(!store.announcer(maya).unwrap());
        assert!(store.announce(maya, "free coins", &[]).unwrap_err().to_string().contains("only Orien"));
        let id = store.announce(orien, "  Mainnet is live  ", &[]).unwrap();
        assert!(store.edit_announcement(maya, id, "mine now").is_err());
        assert!(store.delete_announcement(maya, id).is_err());
        // cyph3r renamed, and someone else taking the name, changes nothing.
        store.db.execute("UPDATE accounts SET name = 'cyph3r_old' WHERE id = ?1", [orien]).unwrap();
        store.db.execute("UPDATE accounts SET name = 'cyph3r' WHERE id = ?1", [maya]).unwrap();
        assert!(store.announcer(orien).unwrap());
        assert!(!store.announcer(maya).unwrap());
    }

    #[test]
    fn words_are_checked_and_edits_and_deletes_show() {
        let (store, orien, _maya) = people();
        assert!(store.announce(orien, "   ", &[]).is_err(), "nothing to say");
        assert!(store.announce(orien, &"x".repeat(4001), &[]).is_err());
        assert!(store.announce(orien, "bad \u{7} bell", &[]).is_err());
        let phrase = "abandon ability able about above absent absorb abstract absurd abuse access accident";
        assert!(store.announce(orien, phrase, &[]).unwrap_err().to_string().contains("recovery words"));
        assert!(store.announce(orien, "", &["nobody.jpg".into()]).is_err(), "a photo must be one's own upload");
        store.add_post_picture(orien, "launch.jpg", 800, 600).unwrap();
        let photo = store.announce(orien, "", &["launch.jpg".into()]).unwrap();
        let id = store.announce(orien, "line one\r\nline two", &[]).unwrap();
        assert!(store.edit_announcement(orien, id, "line one, fixed").unwrap());
        assert!(store.edit_announcement(orien, id, " ").is_err());
        assert!(store.edit_announcement(orien, photo, "").unwrap(), "a photo can stand alone");
        assert!(!store.edit_announcement(orien, 999, "gone").unwrap());
        let page = store.announcements_page(None, None).unwrap();
        assert_eq!(page["messages"][0]["pictures"], serde_json::json!(["launch.jpg"]));
        assert_eq!(page["messages"][1]["body"], "line one, fixed");
        assert_eq!(page["messages"][1]["edited"], true);
        assert!(page["messages"][1].get("author").is_none(), "the channel speaks, not a person");
        assert!(store.delete_announcement(orien, id).unwrap());
        assert!(!store.delete_announcement(orien, id).unwrap());
        assert_eq!(store.announcements_page(None, None).unwrap()["latest"], photo);
    }

    #[test]
    fn pages_come_oldest_first_and_reading_never_moves_back() {
        let (store, orien, maya) = people();
        let empty = store.announcements_page(None, None).unwrap();
        assert_eq!((empty["latest"].clone(), empty["more"].clone()), (serde_json::Value::Null, serde_json::json!(false)));
        let ids: Vec<i64> = (0..55).map(|i| store.announce(orien, &format!("news {i}"), &[]).unwrap()).collect();
        let page = store.announcements_page(Some(maya), None).unwrap();
        let messages = page["messages"].as_array().unwrap();
        assert_eq!((messages.len(), page["more"].as_bool()), (50, Some(true)));
        assert_eq!((messages[0]["body"].as_str(), messages[49]["body"].as_str()), (Some("news 5"), Some("news 54")));
        assert_eq!((page["can_post"].as_bool(), page["read"].as_i64(), page["latest"].as_i64()), (Some(false), Some(0), Some(ids[54])));
        let older = store.announcements_page(Some(maya), Some(ids[5])).unwrap();
        assert_eq!((older["messages"].as_array().unwrap().len(), older["more"].as_bool()), (5, Some(false)));

        assert_eq!(store.announcements_summary(Some(maya)).unwrap()["unread"], 55);
        assert_eq!(store.mark_announcements_read(maya, ids[49]).unwrap(), ids[49]);
        assert_eq!(store.mark_announcements_read(maya, ids[10]).unwrap(), ids[49], "never back");
        assert_eq!(store.mark_announcements_read(maya, ids[54] + 100).unwrap(), ids[54], "never past the newest");
        store.mark_announcements_read(orien, ids[50]).unwrap();
        let summary = store.announcements_summary(Some(orien)).unwrap();
        assert_eq!((summary["unread"].as_i64(), summary["can_post"].as_bool()), (Some(4), Some(true)));
        assert_eq!(summary["latest"]["body"], "news 54");
        let signed_out = store.announcements_summary(None).unwrap();
        assert_eq!((signed_out["unread"].as_i64(), signed_out["can_post"].as_bool()), (Some(0), Some(false)));
    }

    #[test]
    fn an_edit_or_delete_drops_kept_translations() {
        let (store, orien, _maya) = people();
        let id = store.announce(orien, "Mainnet is live", &[]).unwrap();
        let kept = |store: &Store| -> i64 {
            store.db.query_row("SELECT COUNT(*) FROM announcement_translations WHERE message = ?1", [id], |r| r.get(0)).unwrap()
        };
        let keep = |store: &Store| {
            for lang in ["zh", "ja"] {
                store.db.execute("INSERT INTO announcement_translations (message, lang, body, at) VALUES (?1, ?2, 'x', 0)", rusqlite::params![id, lang]).unwrap();
            }
        };
        keep(&store);
        assert_eq!(kept(&store), 2);
        assert!(store.edit_announcement(orien, id, "Mainnet is live, finally").unwrap());
        assert_eq!(kept(&store), 0, "new words are translated again");
        keep(&store);
        assert!(store.delete_announcement(orien, id).unwrap());
        assert_eq!(kept(&store), 0);
    }

    #[test]
    fn a_phone_shows_the_first_words_or_photo() {
        assert_eq!(super::phone_text("  Big\n news  "), "Big news");
        assert_eq!(super::phone_text(""), "Photo");
        let long = super::phone_text(&"a".repeat(300));
        assert_eq!(long.chars().count(), 141);
        assert!(long.ends_with('…'));
    }
}
