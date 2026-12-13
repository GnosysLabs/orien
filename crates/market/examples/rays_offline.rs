//! Private, disposable Market for the native offline wallet. Only stdin/stdout,
//! no listener, validator client, mail service, payout worker or real sessions.
use anyhow::{Result, ensure};
use axum::{
    body::Body,
    http::{Request, header},
};
use http_body_util::BodyExt;
use orien_market::{
    api::{self, App, COOKIE, sign_in_for_tests, store_for_tests},
    images::Folder,
    mail::Mailer,
    screen::Screener,
    store::{Store, now},
    wallets::Fake,
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Write},
    sync::Arc,
};
use tower::ServiceExt;

const PEOPLE: [&str; 5] = ["River", "Lumi", "Kepler", "Nova", "Rowan"];

struct Offline {
    routes: axum::Router,
    sessions: Vec<String>,
    active: usize,
}

impl Offline {
    fn new() -> Result<Self> {
        let mut random = [0u8; 12];
        getrandom::fill(&mut random).unwrap();
        let key = format!("rays-{}", hex::encode(random));
        let db = format!("file:{key}?mode=memory&cache=shared");
        let folder = std::env::temp_dir().join(&key);
        let app = Arc::new(App::new(
            Store::open(db.as_ref())?,
            Folder::open(&folder.join("images"))?,
            "https://offline.invalid",
            false,
            Mailer::log_only(),
            Screener::refusing_for_tests("unused-offline-filter"),
            Arc::new(Fake::default()),
            &format!("{:064x}", 99),
        )?);
        // These routes use no uploaded images. Remove the two empty folders.
        for dir in ["images", "report-shots", ""] {
            let _ = std::fs::remove_dir(folder.join(dir));
        }
        let sessions: Vec<_> = PEOPLE
            .iter()
            .map(|name| sign_in_for_tests(&app, name))
            .collect();
        let seed = Connection::open(&db)?;
        for h in 0..12 {
            seed.execute("INSERT INTO wheel_hours(address,epoch,time) SELECT address,?1,?2 FROM verified_wallets",
                [h,now()-h*3600])?;
        }
        let people: Vec<_> = store_for_tests(&app, |s| {
            sessions
                .iter()
                .map(|token| s.session(token).unwrap().unwrap())
                .collect()
        });
        store_for_tests(&app, |s| -> Result<()> {
            for (i, body) in [
                (
                    4,
                    "Finally got my little home server running quietly. Anyone else mining on a spare machine?",
                ),
                (
                    3,
                    "The night sky was so clear yesterday. I counted nine shooting stars before I lost track.",
                ),
                (0, "What should we build for Community next?"),
                (
                    2,
                    "A week of mining on my laptop and I just got my first streak.",
                ),
                (
                    1,
                    "Is anyone else up early enough to catch the meteor shower tomorrow?",
                ),
                (
                    1,
                    "Caught the last bit of sunlight over the ridge. Perfect end to the day.",
                ),
            ] {
                s.add_post(people[i], body, None)?;
            }
            for (i, body) in [
                (2, "Good morning, everyone!"),
                (1, "Did anyone catch the eclipse?"),
                (3, "Just for a minute before the clouds came in."),
                (0, "I saw it too!"),
                (4, "Next time I'm bringing the telescope."),
            ] {
                s.room_send(people[i], body, &[], None, None)?;
            }
            s.react(people[2], 6, "🔥")?;
            s.room_react(people[2], 5, "🔥")?;
            Ok(())
        })?;
        seed.execute_batch(
            "DELETE FROM rays_events; DELETE FROM notices;
            UPDATE posts SET created=unixepoch()-(7-id)*315;
            UPDATE room_messages SET created=unixepoch()-(6-id)*90;",
        )?;
        Ok(Self {
            routes: api::router(app),
            sessions,
            active: 0,
        })
    }

    async fn request(&mut self, input: Value) -> Result<Value> {
        let method = input["method"].as_str().unwrap_or("");
        let path = input["path"].as_str().unwrap_or("");
        if method == "LOCAL" {
            match path {
                "reset" => *self = Self::new()?,
                "switch" => {
                    self.active = PEOPLE
                        .iter()
                        .position(|&n| Some(n) == input["body"].as_str())
                        .ok_or_else(|| anyhow::anyhow!("Unknown local account"))?
                }
                "accounts" => (),
                _ => anyhow::bail!("Unknown local command"),
            }
            return Ok(json!({"names":PEOPLE,"current":PEOPLE[self.active]}));
        }
        let page = path.split('?').next().unwrap_or("");
        ensure!(
            !page.contains("..")
                && !page.contains('%')
                && matches!(method, "GET" | "POST" | "DELETE" | "PUT"),
            "Offline only"
        );
        ensure!(
            page.starts_with("/community/posts")
                || page.starts_with("/community/people/")
                || page.starts_with("/room/messages")
                || matches!(page, "/room/read" | "/room/typing")
                || (method == "GET"
                    && (matches!(
                        page,
                        "/me"
                            | "/me/rays"
                            | "/community/board"
                            | "/community/feed"
                            | "/community/tags"
                            | "/community/suggested"
                            | "/community/search"
                            | "/community/members"
                            | "/room/people"
                            | "/room/envelopes"
                            | "/me/blocked"
                            | "/notices"
                            | "/groups"
                            | "/conversations"
                    ) || page.starts_with("/accounts/")
                        || page.starts_with("/profiles/")
                        || page.starts_with("/users/"))),
            "This feature is unavailable in the offline wallet."
        );
        ensure!(
            !page.ends_with("/tips"),
            "Payments are disabled in this copy."
        );
        let data = &input["body"];
        if let Some(text) = data["body"].as_str() {
            ensure!(
                orien_market::links::first_link(text).is_none(),
                "Links are disabled in this offline copy."
            );
        }
        let mut request = Request::builder()
            .method(method)
            .uri(format!("/api/market{path}"))
            .header(
                header::COOKIE,
                format!("{COOKIE}={}", self.sessions[self.active]),
            );
        let body = if data.is_null() {
            Body::empty()
        } else {
            request = request.header(header::CONTENT_TYPE, "application/json");
            Body::from(data.to_string())
        };
        let response = self.routes.clone().oneshot(request.body(body)?).await?;
        let status = response.status();
        let bytes = response.into_body().collect().await?.to_bytes();
        let reply: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        ensure!(
            status.is_success(),
            "{}",
            reply["error"].as_str().unwrap_or("Unavailable offline")
        );
        Ok(reply)
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    // Enable status just as the live worker would, with no payer or key.
    let _ = orien_market::rays::WALLET.set("offline".into());
    let mut state = Offline::new()?;
    for line in io::stdin().lock().lines() {
        let input = serde_json::from_str(&line?)?;
        let answer = match state.request(input).await {
            Ok(v) => json!({"ok":v}),
            Err(e) => json!({"error":e.to_string()}),
        };
        writeln!(io::stdout(), "{}", answer)?;
        io::stdout().flush()?;
    }
    Ok(())
}
