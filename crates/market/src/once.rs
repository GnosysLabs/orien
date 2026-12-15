//! Sending a message once. Apps give each message an id of their own
//! (`client_id`) and send it again, with the same id, whenever they are not
//! sure it arrived: after a timeout, or while the content check is
//! unreachable. The first request does the work; any other request with
//! the same id waits for it and gets its answer, so a message is posted
//! at most once however many times Send is pressed or retried.

use axum::body::Bytes;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long an answer is remembered.
const KEEP: Duration = Duration::from_secs(60 * 60);
/// The longest id taken; anything else is ignored (the message then goes
/// as it always did).
const MAX_ID: usize = 64;

type Slot = Arc<tokio::sync::Mutex<Option<(StatusCode, Bytes)>>>;

#[derive(Default)]
pub struct Sends {
    slots: Mutex<HashMap<(i64, String), (Instant, Slot)>>,
}

/// The id as given, if it looks like one an app would make.
pub fn client_id(given: &Option<String>) -> Option<String> {
    given.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty() && s.len() <= MAX_ID && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).map(String::from)
}

impl Sends {
    /// Runs `send` unless `account` already sent a message with this id:
    /// then its answer is given again. Only successes are remembered, so a
    /// refused or failed send can be tried again with the same id.
    pub async fn once<F, E>(&self, account: i64, id: Option<String>, scope: &str, send: F) -> Result<Response, E>
    where
        F: std::future::Future<Output = Result<Response, E>>,
    {
        let Some(id) = id else { return send.await };
        let slot = {
            let mut slots = self.slots.lock().unwrap();
            slots.retain(|_, (at, _)| at.elapsed() < KEEP);
            slots.entry((account, format!("{scope}:{id}"))).or_insert_with(|| (Instant::now(), Slot::default())).1.clone()
        };
        // Another request with this id waits here for the first.
        let mut done = slot.lock().await;
        if let Some((status, body)) = done.as_ref() {
            return Ok((*status, [(axum::http::header::CONTENT_TYPE, "application/json")], body.clone()).into_response());
        }
        let response = send.await?;
        let (parts, body) = response.into_parts();
        let bytes = match axum::body::to_bytes(body, 1 << 20).await {
            Ok(bytes) => bytes,
            Err(_) => Bytes::new(),
        };
        *done = Some((parts.status, bytes.clone()));
        Ok(Response::from_parts(parts, axum::body::Body::from(bytes)))
    }
}
