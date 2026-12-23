//! The website's chat: the same expert, answering visitors of orien.network
//! from its chat bubble. It listens on this computer only; nginx passes it
//! the site's /api/ask. Questions and answers are not kept or written down.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use axum::Json;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use serde::Deserialize;

use crate::expert::{Expert, Turn};

/// Most turns of a chat the model reads, and most characters of each.
const MAX_TURNS: usize = 12;
const MAX_CHARS: usize = 1500;

struct Limits {
    per_visitor: usize,
    per_day: usize,
    everyone: VecDeque<Instant>,
    visitors: HashMap<String, VecDeque<Instant>>,
}

impl Limits {
    /// Whether `visitor` may ask now, counting the question if so.
    fn allow(&mut self, visitor: &str) -> Result<(), &'static str> {
        let now = Instant::now();
        let hour = Duration::from_secs(3600);
        let day = Duration::from_secs(86_400);
        while self.everyone.front().is_some_and(|at| now - *at > day) {
            self.everyone.pop_front();
        }
        self.visitors.retain(|_, asked| {
            while asked.front().is_some_and(|at| now - *at > hour) {
                asked.pop_front();
            }
            !asked.is_empty()
        });
        if self.everyone.len() >= self.per_day {
            return Err("The assistant has answered all it can for today. Please try again tomorrow, or ask in Orien's Discord.");
        }
        let asked = self.visitors.entry(visitor.to_string()).or_default();
        if asked.len() >= self.per_visitor {
            return Err("You've asked a lot of questions in a short time. Please try again in a little while.");
        }
        asked.push_back(now);
        self.everyone.push_back(now);
        Ok(())
    }
}

struct Web {
    expert: Arc<Expert>,
    limits: Mutex<Limits>,
}

#[derive(Deserialize)]
struct Ask {
    messages: Vec<Turn>,
    /// "room" when the question was asked in Orien Wallet's group chat.
    #[serde(default)]
    place: Option<String>,
}

fn refuse(status: StatusCode, error: &str) -> Response {
    (status, Json(serde_json::json!({ "error": error }))).into_response()
}

/// The visitor's address: Cloudflare names it, and nginx passes that on.
fn visitor(headers: &HeaderMap) -> String {
    let named = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).map(|v| v.split(',').next().unwrap_or("").trim().to_string());
    let address = named("cf-connecting-ip").or_else(|| named("x-forwarded-for")).unwrap_or_default();
    one_visitor(&address)
}

/// What an address counts as in the limits: itself, or for IPv6 its /64
/// network, since one home or server usually has all of those addresses.
fn one_visitor(address: &str) -> String {
    match address.parse::<IpAddr>().map(|ip| ip.to_canonical()) {
        Ok(IpAddr::V6(ip)) => format!("{}/64", Ipv6Addr::from_bits(ip.to_bits() >> 64 << 64)),
        Ok(ip) => ip.to_string(),
        Err(_) => address.to_string(),
    }
}

async fn ask(State(web): State<Arc<Web>>, headers: HeaderMap, body: axum::body::Bytes) -> Response {
    let Ok(Ask { messages, .. }) = serde_json::from_slice::<Ask>(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "Bad request.");
    };
    let turns: Vec<Turn> = messages
        .into_iter()
        .filter(|turn| turn.role == "user" || turn.role == "assistant")
        .map(|turn| Turn { role: turn.role, content: turn.content.chars().take(MAX_CHARS).collect() })
        .collect();
    let turns: Vec<Turn> = turns[turns.len().saturating_sub(MAX_TURNS)..].to_vec();
    if turns.last().is_none_or(|last| last.role != "user" || last.content.trim().is_empty()) {
        return refuse(StatusCode::BAD_REQUEST, "Ask a question to get started.");
    }
    if let Err(why) = web.limits.lock().unwrap().allow(&visitor(&headers)) {
        return refuse(StatusCode::TOO_MANY_REQUESTS, why);
    }

    let (out, pieces) = tokio::sync::mpsc::channel::<String>(64);
    let expert = web.expert.clone();
    tokio::spawn(async move {
        let started = Instant::now();
        match expert.web_answer(&turns, out.clone()).await {
            Ok(()) => eprintln!("website: answered in {:.1}s", started.elapsed().as_secs_f32()),
            Err(error) => {
                eprintln!("website: could not answer: {error:#}");
                let _ = out.send("Sorry, I couldn't answer just now. Please try again in a moment.".to_string()).await;
            }
        }
    });
    let stream = tokio_stream::wrappers::ReceiverStream::new(pieces).map(Ok::<_, std::convert::Infallible>);
    Response::builder()
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        // Words appear as they are written: nothing in between holds them back.
        .header(header::CACHE_CONTROL, "no-store, no-transform")
        .header("X-Accel-Buffering", "no")
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| refuse(StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong."))
}

/// Orien AI Support, for the Market server only: a person's chat from Orien
/// Wallet, answered whole. nginx never passes anything here (only /api/ask),
/// and the Market server keeps the limits and the conversation. Nothing of
/// the chat is written to the log.
async fn support(State(web): State<Arc<Web>>, body: axum::body::Bytes) -> Response {
    let Ok(Ask { messages, place }) = serde_json::from_slice::<Ask>(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "Bad request.");
    };
    let room = place.as_deref() == Some("room");
    let turns: Vec<Turn> = messages
        .into_iter()
        .filter(|turn| turn.role == "user" || turn.role == "assistant")
        .map(|turn| Turn { role: turn.role, content: turn.content.chars().take(MAX_CHARS).collect() })
        .collect();
    let turns: Vec<Turn> = turns[turns.len().saturating_sub(MAX_TURNS)..].to_vec();
    if turns.last().is_none_or(|last| last.role != "user" || last.content.trim().is_empty()) {
        return refuse(StatusCode::BAD_REQUEST, "Ask a question to get started.");
    }
    let started = Instant::now();
    match web.expert.support_answer(&turns, room).await {
        Ok(answer) => {
            eprintln!("{}: answered in {:.1}s", if room { "group chat" } else { "support" }, started.elapsed().as_secs_f32());
            Json(serde_json::json!({ "answer": answer })).into_response()
        }
        Err(error) => {
            eprintln!("support: could not answer: {error:#}");
            refuse(StatusCode::BAD_GATEWAY, "Sorry, I couldn't answer just now. Please try again in a moment.")
        }
    }
}

use tokio_stream::StreamExt as _;

/// Answers the website's chat at `listen` for as long as the bot runs.
pub async fn serve(expert: Arc<Expert>, listen: String, per_visitor: usize, per_day: usize) -> Result<()> {
    let web = Arc::new(Web {
        expert,
        limits: Mutex::new(Limits { per_visitor, per_day, everyone: VecDeque::new(), visitors: HashMap::new() }),
    });
    let app = axum::Router::new().route("/api/ask", post(ask)).route("/support", post(support)).with_state(web);
    let listener = tokio::net::TcpListener::bind(&listen).await?;
    eprintln!("website chat listening on {listen}");
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv6_visitors_count_by_their_network() {
        assert_eq!(one_visitor("2001:db8:1:2::5"), one_visitor("2001:db8:1:2:ffff:0:9:1"));
        assert_ne!(one_visitor("2001:db8:1:2::5"), one_visitor("2001:db8:1:3::5"));
        assert_ne!(one_visitor("203.0.113.7"), one_visitor("203.0.113.8"));
        // An IPv4 address written as IPv6 is the same visitor.
        assert_eq!(one_visitor("::ffff:203.0.113.7"), one_visitor("203.0.113.7"));
        assert_eq!(one_visitor("not an address"), "not an address");
    }
}
