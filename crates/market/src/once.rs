//! Sending a message once. Apps give each message an id of their own
//! (`client_id`) and send it again, with the same id, whenever they are not
//! sure it arrived: after a timeout, or while the content check is
//! unreachable. The first request does the work; any other request with
//! the same id waits for it and gets its answer, so a message is posted
//! at most once however many times Send is pressed or retried. The id is
//! also saved with the message itself, so that holds after a restart too.

use anyhow::Result;
use axum::body::Bytes;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use rusqlite::{OptionalExtension, params};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::store::{Store, now};

/// How long an answer is remembered, word for word. After that, and after a
/// restart, the saved id still finds the message it was.
const KEEP: Duration = Duration::from_secs(60 * 60);
/// How long an id is saved: a wallet left open can hold a message for days.
const SAVED_SECONDS: u64 = 30 * 24 * 3600;
/// The longest id taken; anything else is ignored (the message then goes
/// as it always did).
const MAX_ID: usize = 64;

type Slot = Arc<tokio::sync::Mutex<Option<(StatusCode, Bytes)>>>;

#[derive(Default)]
pub struct Sends {
    slots: Mutex<HashMap<Mark, (Instant, Slot)>>,
}

/// One message as its app knows it: who sends it, and where to with which id.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Mark {
    account: i64,
    key: String,
}

impl Mark {
    /// None when the app gave no id, or not one it would make. `scope` is
    /// the chat it goes to.
    pub fn new(account: i64, scope: &str, given: &Option<String>) -> Option<Mark> {
        client_id(given).map(|id| Mark { account, key: format!("{scope}:{id}") })
    }
}

/// The id as given, if it looks like one an app would make.
fn client_id(given: &Option<String>) -> Option<String> {
    given.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty() && s.len() <= MAX_ID && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).map(String::from)
}

impl Sends {
    /// Runs `send` unless this message was sent already: then its answer is
    /// given again, or, when that is no longer remembered, what `again`
    /// answers for a message saved before. Only successes are remembered, so
    /// a refused or failed send can be tried again with the same id.
    pub async fn once<A, F, E>(&self, mark: Option<Mark>, again: A, send: F) -> Result<Response, E>
    where
        A: FnOnce(&Mark) -> Result<Option<Response>, E>,
        F: std::future::Future<Output = Result<Response, E>>,
    {
        let Some(mark) = mark else { return send.await };
        let slot = {
            let mut slots = self.slots.lock().unwrap();
            slots.retain(|_, (at, _)| at.elapsed() < KEEP);
            slots.entry(mark.clone()).or_insert_with(|| (Instant::now(), Slot::default())).1.clone()
        };
        // Another request with this id waits here for the first.
        let mut done = slot.lock().await;
        if let Some((status, body)) = done.as_ref() {
            return Ok((*status, [(axum::http::header::CONTENT_TYPE, "application/json")], body.clone()).into_response());
        }
        let response = match again(&mark)? {
            Some(answer) => answer,
            None => send.await?,
        };
        let (parts, body) = response.into_parts();
        let bytes = match axum::body::to_bytes(body, 1 << 20).await {
            Ok(bytes) => bytes,
            Err(_) => Bytes::new(),
        };
        *done = Some((parts.status, bytes.clone()));
        Ok(Response::from_parts(parts, axum::body::Body::from(bytes)))
    }
}

impl Store {
    pub(crate) fn create_sent_table(&self) -> Result<()> {
        self.db.execute_batch(
            "-- The ids apps gave their messages, each saved with its message.
             CREATE TABLE IF NOT EXISTS sent_ids (
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 -- The chat it went to and the app's id.
                 key TEXT NOT NULL,
                 message INTEGER NOT NULL,
                 created INTEGER NOT NULL,
                 PRIMARY KEY (account, key)
             ) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS sent_ids_by_time ON sent_ids(created);",
        )?;
        Ok(())
    }

    /// The message sent with this id before, if one was.
    pub(crate) fn sent_before(&self, mark: &Mark) -> Result<Option<i64>> {
        Ok(self
            .db
            .query_row("SELECT message FROM sent_ids WHERE account = ?1 AND key = ?2", params![mark.account, mark.key], |row| row.get(0))
            .optional()?)
    }

    /// Runs `send`, and saves the id with the message it makes (`message`
    /// gives that one's): both are saved or neither is, whenever the server
    /// stops.
    pub(crate) fn send_marked<T>(&self, mark: Option<&Mark>, send: impl FnOnce(&Store) -> Result<T>, message: impl FnOnce(&T) -> i64) -> Result<T> {
        let Some(mark) = mark else { return send(self) };
        self.db.execute_batch("BEGIN IMMEDIATE")?;
        let done = send(self).and_then(|sent| {
            let at = now();
            self.db.execute("DELETE FROM sent_ids WHERE created < ?1", [at.saturating_sub(SAVED_SECONDS)])?;
            self.db.execute("INSERT INTO sent_ids (account, key, message, created) VALUES (?1, ?2, ?3, ?4)", params![mark.account, mark.key, message(&sent), at])?;
            self.db.execute_batch("COMMIT")?;
            Ok(sent)
        });
        if done.is_err() && !self.db.is_autocommit() {
            self.db.execute_batch("ROLLBACK")?;
        }
        done
    }
}
