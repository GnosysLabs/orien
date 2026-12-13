//! Native-only Orien Network session. The webview can request specific chat
//! pages and send plain text. It cannot choose a URL, headers or a payment action.
use crate::{Result, check_session};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashSet, fs, io::Read, sync::LazyLock, time::Duration};
use tauri::{AppHandle, Manager};

#[derive(Deserialize)]
struct Login {
    cookie: Option<String>,
}

pub(crate) fn login(app: &AppHandle) -> Result<Option<String>> {
    let path = app
        .path()
        .data_dir()
        .map_err(|_| "profile")?
        .join("network.orien.wallet")
        .join("board.json");
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("profile"),
    };
    let saved: Login = serde_json::from_slice(&bytes).map_err(|_| "profile")?;
    Ok(saved
        .cookie
        .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())))
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Chat {
    Room {},
    Direct { id: u64 },
    Group { id: u64 },
    Person { name: String, id: u64 },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Query {
    Inbox {},
    Thread { chat: Chat, before: Option<u64> },
    People { term: String },
}

fn name_part(s: &str) -> bool {
    !s.is_empty() && s.len() <= 20 && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

impl Chat {
    fn page(&self, before: Option<u64>) -> Result<String> {
        let older = before.map(|n| format!("&before={n}")).unwrap_or_default();
        match self {
            Self::Room {} => Ok(format!("room/messages?limit=60{older}")),
            Self::Direct { id } if *id > 0 && before.is_none() => {
                Ok(format!("conversations/{id}?peek=1"))
            }
            Self::Group { id } if *id > 0 => Ok(format!("groups/{id}?peek=true{older}")),
            _ => Err("invalid"),
        }
    }

    fn destination(&self) -> Result<String> {
        match self {
            Self::Room {} => Ok("room/messages".into()),
            Self::Direct { id } if *id > 0 => Ok(format!("conversations/{id}/messages")),
            Self::Group { id } if *id > 0 => Ok(format!("groups/{id}/messages")),
            Self::Person { name, id } if *id > 0 && name.len() >= 3 && name_part(name) => {
                Ok(format!("users/{name}/messages"))
            }
            _ => Err("invalid"),
        }
    }
}

pub(super) struct Network {
    agent: ureq::Agent,
    cookie: Option<String>,
}

impl Network {
    pub(super) fn signed_in(&self) -> bool {
        self.cookie.is_some()
    }

    pub(super) fn new(app: &AppHandle) -> Result<Self> {
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(25))
            .user_agent(concat!("orien-wallet/", env!("CARGO_PKG_VERSION")))
            .build();
        Ok(Self {
            agent,
            cookie: login(app)?,
        })
    }

    pub(super) fn request(&self, method: &str, path: &str) -> ureq::Request {
        let req = self
            .agent
            .request(method, &format!("https://orien.network/api/market/{path}"));
        if let Some(cookie) = &self.cookie {
            req.set("Cookie", &format!("orien_market={cookie}"))
        } else {
            req
        }
    }

    pub(super) fn get(&self, path: &str) -> Result<Value> {
        decode(self.request("GET", path).call(), false)
    }

    // Bind a write or a recipient lookup to the account shown in Messages.
    pub(super) fn require(&self, viewer: Option<u64>) -> Result<()> {
        if self.cookie.is_none() || viewer.is_none() {
            return Err("signed-out");
        }
        if self.get("me")?["account"]["id"].as_u64() != viewer {
            return Err("account-changed");
        }
        Ok(())
    }

    fn people(&self, term: &str) -> Result<Value> {
        if !name_part(term) {
            return Err("invalid");
        }
        self.get(&format!("groups/people?q={term}"))
    }

    fn read(&self, query: Query, viewer: Option<u64>) -> Result<Value> {
        match query {
            Query::Inbox {} => {
                // No presence update. An expired login can still read the public room.
                let room = self.get("room/messages?limit=60")?;
                let user = &room["you"];
                let me = user["id"].as_u64();
                if viewer.is_some() && me != viewer {
                    return Err("account-changed");
                }
                let mut inbox = json!({"me":me, "name":user["name"], "room": room, "conversations":[], "groups":[]});
                if me.is_some() {
                    inbox["conversations"] = self.get("conversations")?["conversations"].take();
                    inbox["groups"] = self.get("groups")?["groups"].take();
                }
                Ok(inbox)
            }
            Query::Thread { chat, before } => {
                if !matches!(chat, Chat::Room {}) && viewer.is_none() {
                    return Err("signed-out");
                }
                let mut page = self.get(&chat.page(before)?)?;
                let actual = match chat {
                    Chat::Room {} => page["you"]["id"].as_u64(),
                    Chat::Direct { id } if page["conversation"]["id"] == id => page["me"].as_u64(),
                    Chat::Group { id } if page["group"]["id"] == id => page["me"].as_u64(),
                    _ => return Err("unavailable"),
                };
                if actual != viewer {
                    return Err("account-changed");
                }
                // ORN in listing messages uses integer units, including values
                // that cannot round-trip through a JavaScript number.
                for message in page["messages"].as_array_mut().ok_or("unavailable")? {
                    if let Some(amount) = message["amount"].as_u64() {
                        message["amount"] = Value::String(amount.to_string());
                    }
                }
                Ok(page)
            }
            Query::People { term } => {
                self.require(viewer)?;
                self.people(&term)
            }
        }
    }
}

pub(super) fn decode(
    response: std::result::Result<ureq::Response, ureq::Error>,
    write: bool,
) -> Result<Value> {
    let unknown = if write { "unconfirmed" } else { "unavailable" };
    let response = response.map_err(|e| match e {
        ureq::Error::Status(401, _) => "signed-out",
        ureq::Error::Status(404, _) => "not-found",
        ureq::Error::Status(429, _) => "slow-down",
        ureq::Error::Status(400..=499, _) => "refused",
        _ => unknown,
    })?;
    if !(200..300).contains(&response.status()) {
        return Err(unknown);
    }
    serde_json::from_reader(response.into_reader().take(12 * 1024 * 1024)).map_err(|_| unknown)
}

pub(super) fn still_current(app: &AppHandle, generation: u64, network: &Network) -> Result<()> {
    check_session(app.clone(), generation)?;
    if login(app)? != network.cookie {
        return Err("account-changed");
    }
    Ok(())
}

#[tauri::command]
pub async fn read_messages(
    app: AppHandle,
    generation: u64,
    viewer: Option<u64>,
    query: Query,
) -> Result<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        check_session(app.clone(), generation)?;
        let network = Network::new(&app)?;
        let result = network.read(query, viewer);
        still_current(&app, generation, &network)?;
        result
    })
    .await
    .map_err(|_| "unavailable")?
}

// Apply the server's recovery-word guard locally, before any text leaves the Mac.
static WORDS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    include_str!("../../../../../crates/net/src/words.txt")
        .lines()
        .collect()
});

fn validate(chat: &Chat, body: &str) -> Result<()> {
    let limit = if matches!(chat, Chat::Room {}) {
        500
    } else {
        2000
    };
    if body.is_empty()
        || body.chars().count() > limit
        || body.chars().any(|c| c.is_control() && c != '\n')
    {
        return Err("invalid");
    }
    let mut run = 0;
    for word in body
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|s| !s.is_empty())
    {
        if WORDS.contains(word.to_ascii_lowercase().as_str()) {
            run += 1;
            if run >= 12 {
                return Err("recovery");
            }
        } else {
            run = 0;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn send_text(
    app: AppHandle,
    generation: u64,
    viewer: u64,
    chat: Chat,
    body: String,
    reply_to: Option<u64>,
) -> Result<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        check_session(app.clone(), generation)?;
        let path = chat.destination()?;
        let body = body.trim();
        validate(&chat, body)?;
        let network = Network::new(&app)?;
        network.require(Some(viewer))?;
        if let Chat::Person { name, id } = &chat {
            let found = network.people(name)?;
            if !found["people"]
                .as_array()
                .is_some_and(|people| people.iter().any(|p| p["id"] == *id && p["name"] == *name))
            {
                return Err("not-found");
            }
        }
        still_current(&app, generation, &network)?;
        let result = decode(
            network
                .request("POST", &path)
                .send_json(json!({"body":body,"reply_to":reply_to})),
            true,
        );
        check_session(app, generation)?;
        let answer = result?;
        let (id, conversation) = match chat {
            Chat::Direct { .. } | Chat::Person { .. } => (
                answer["message"]["id"].as_u64(),
                Some(answer["conversation"].as_u64().ok_or("unconfirmed")?),
            ),
            _ => (answer["id"].as_u64(), None),
        };
        Ok(json!({"id":id.ok_or("unconfirmed")?, "conversation":conversation}))
    })
    .await
    .map_err(|_| "unconfirmed")?
}

// Only Orien-hosted profile and chat pictures. Never fetch a URL in message text.
#[tauri::command]
pub async fn chat_picture(app: AppHandle, generation: u64, name: String) -> Result<String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    check_session(app.clone(), generation)?;
    if name.is_empty()
        || name.len() > 100
        || name.starts_with('.')
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        return Err("invalid");
    }
    let data = tauri::async_runtime::spawn_blocking(move || {
        const LIMIT: u64 = 5 * 1024 * 1024;
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(12))
            .user_agent(concat!("orien-wallet/", env!("CARGO_PKG_VERSION")))
            .build();
        let response = agent
            .get(&format!("https://orien.network/api/market/images/{name}"))
            .call()
            .map_err(|_| "unavailable")?;
        if response.status() != 200 {
            return Err("unavailable");
        }
        let mut bytes = Vec::new();
        response
            .into_reader()
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "unavailable")?;
        if bytes.len() as u64 > LIMIT {
            return Err("invalid");
        }
        let kind = if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            "jpeg"
        } else if bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]) {
            "png"
        } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(&b"WEBP"[..]) {
            "webp"
        } else {
            return Err("invalid");
        };
        Ok(format!(
            "data:image/{kind};base64,{}",
            STANDARD.encode(bytes)
        ))
    })
    .await
    .map_err(|_| "unavailable")?;
    check_session(app, generation)?;
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_routes_and_message_constraints() {
        let direct = Chat::Direct { id: 7 };
        assert_eq!(direct.page(None).unwrap(), "conversations/7?peek=1");
        assert_eq!(
            Chat::Group { id: 7 }.page(Some(9)).unwrap(),
            "groups/7?peek=true&before=9"
        );
        assert!(
            Chat::Person {
                name: "../users".into(),
                id: 3
            }
            .destination()
            .is_err()
        );
        let long = "a".repeat(501);
        assert!(validate(&Chat::Room {}, &long).is_err());
        assert!(validate(&direct, &long).is_ok());
        assert!(validate(&direct, "one\ntwo").is_ok());
        assert!(validate(&direct, "a\0b").is_err());
    }
}
