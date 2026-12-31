//! Fixed Orien Network routes. The cookie and KLIPY key never enter the webview.
//! No wallet signing, general proxy or arbitrary local file access.
pub mod actions;
pub mod media;
use crate::{Result, check_session};
use media::{Gif, photo_name};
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
        .join(crate::profile::FOLDER)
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
    // Orien Announcements: only translated here. Its posts have their own actions.
    Announcements {},
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Query {
    Inbox {},
    Status {},
    World { district: Option<u32> },
    Thread {
        chat: Chat,
        before: Option<u64>,
        cursor: Option<Cursor>,
        #[serde(default)]
        open: bool,
    },
    /// Through all of the group chat, or of a private group.
    Search {
        chat: Chat,
        term: String,
        before: Option<u64>,
        /// The language messages are translated into, if they are.
        lang: Option<String>,
    },
    People {
        term: String,
        #[serde(default)]
        room: bool,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cursor {
    after: u64,
    changes: u64,
    /// Only what changed is wanted, not a page of what came after.
    #[serde(default)]
    few: bool,
}

pub(super) fn name_part(s: &str) -> bool {
    !s.is_empty() && s.len() <= 20 && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

impl Chat {
    fn base(&self) -> Result<String> {
        match self {
            Self::Room {} => Ok("room".into()),
            Self::Direct { id } if *id > 0 => Ok(format!("conversations/{id}")),
            Self::Group { id } if *id > 0 => Ok(format!("groups/{id}")),
            _ => Err("invalid"),
        }
    }

    fn page(&self, before: Option<u64>, cursor: Option<Cursor>, open: bool) -> Result<String> {
        let base = self.base()?;
        let older = before.map(|n| format!("&before={n}")).unwrap_or_default();
        match self {
            Self::Room {} => {
                let here = if open && before.is_none() {
                    "&here=true"
                } else {
                    ""
                };
                match cursor {
                    Some(Cursor {
                        after,
                        changes,
                        few,
                    }) if before.is_none() => Ok(format!(
                        "room/messages?limit={}&after={after}&changes={changes}{here}",
                        if few { 1 } else { 100 }
                    )),
                    None => Ok(format!("room/messages?limit=60{older}{here}")),
                    _ => Err("invalid"),
                }
            }
            Self::Direct { .. } if before.is_none() => {
                Ok(if open { base } else { format!("{base}?peek=1") })
            }
            Self::Group { .. } => Ok(if open && before.is_none() {
                base
            } else {
                format!("{base}?peek=true{older}")
            }),
            _ => Err("invalid"),
        }
    }

    fn search(&self, term: &str, before: Option<u64>, lang: Option<&str>) -> Result<String> {
        let plain = |lang: &str| (1..=10).contains(&lang.len()) && lang.bytes().all(|c| c.is_ascii_alphabetic() || c == b'-');
        if !matches!(self, Self::Room {} | Self::Group { .. }) || term.chars().count() > 200 || !lang.is_none_or(plain) {
            return Err("invalid");
        }
        // Anything but plain letters and digits is escaped, so the words
        // stay inside this one value.
        let asked: String = term
            .bytes()
            .map(|c| match c {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (c as char).to_string(),
                _ => format!("%{c:02X}"),
            })
            .collect();
        let older = before.map(|n| format!("&before={n}")).unwrap_or_default();
        let lang = lang.map(|lang| format!("&lang={lang}")).unwrap_or_default();
        Ok(format!("{}/search?q={asked}{older}{lang}", self.base()?))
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

static VERIFIED: std::sync::Mutex<Option<(String, u64, std::time::Instant)>> =
    std::sync::Mutex::new(None);

// Read the public room first. It identifies the viewer without updating
// presence, and is the only request a guest or expired login needs.
fn load_inbox(viewer: Option<u64>, get: impl Fn(&str) -> Result<Value> + Sync) -> Result<Value> {
    let room = get("room/messages?limit=60")?;
    let user = &room["you"];
    let me = user["id"].as_u64();
    if viewer.is_some() && me != viewer {
        return Err("account-changed");
    }
    let mut inbox =
        json!({"me":me, "name":user["name"], "room": room, "conversations":[], "groups":[]});
    if me.is_none() {
        return Ok(inbox);
    }

    // All five reads use the same immutable login. Keep one on the current
    // blocking worker and overlap the others, including on slow connections.
    let (conversations, groups, account, pet, news) = std::thread::scope(|scope| {
        let conversations = scope.spawn(|| get("conversations"));
        let groups = scope.spawn(|| get("groups"));
        let pet = scope.spawn(|| get("pets/summary"));
        let news = scope.spawn(|| get("announcements/summary"));
        let account = get("me");
        (
            conversations.join().unwrap_or(Err("unavailable")),
            groups.join().unwrap_or(Err("unavailable")),
            account,
            pet.join().unwrap_or(Err("unavailable")),
            news.join().unwrap_or(Err("unavailable")),
        )
    });
    let mut account = account?;
    if account["account"]["id"].as_u64() != me {
        return Err("account-changed");
    }
    inbox["roomRead"] = account["room_read"].take();
    inbox["conversations"] = conversations?["conversations"].take();
    match groups {
        Ok(mut response) => inbox["groups"] = response["groups"].take(),
        Err("not-found") => inbox["groupsOff"] = json!(true),
        Err(e) => return Err(e),
    }
    // A Market without pets yet still shows the row, closed.
    match pet {
        Ok(mut response) => inbox["pet"] = response["pet"].take(),
        Err("not-found") => inbox["petsOff"] = json!(true),
        Err(_) => {}
    }
    // Orien Announcements shows only once the Market has it.
    match news {
        Ok(summary) if summary["unread"].is_u64() => inbox["announcements"] = summary,
        _ => {}
    }
    Ok(inbox)
}

impl Network {
    pub(super) fn check_login(&self, app: &AppHandle) -> Result<()> {
        if login(app)? != self.cookie { return Err("account-changed"); }
        Ok(())
    }

    pub(super) fn signed_in(&self) -> bool {
        self.cookie.is_some()
    }

    pub(super) fn new(app: &AppHandle) -> Result<Self> {
        // One shared agent keeps connections to orien.network open between
        // requests, so each call skips a fresh TCP and TLS handshake.
        static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
        let agent = AGENT.get_or_init(|| {
            ureq::AgentBuilder::new()
                .redirects(0)
                .timeout(Duration::from_secs(25))
                .user_agent(concat!("orien-wallet/", env!("CARGO_PKG_VERSION")))
                .build()
        });
        Ok(Self {
            agent: agent.clone(),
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

    fn remember_viewer(&self, viewer: Option<u64>) {
        if let Ok(mut v) = VERIFIED.lock() {
            *v = self
                .cookie
                .as_ref()
                .zip(viewer)
                .map(|(cookie, id)| (cookie.clone(), id, std::time::Instant::now()));
        }
    }

    // Same check as `require`, for the 4-second chat refresh. The sign-in cookie
    // identifies the account, so a verified (cookie, account) pair is reused for
    // a few minutes. A new sign-in or account switch changes the cookie and
    // forces a fresh lookup; any failure drops the cached pair.
    fn require_cached(&self, viewer: Option<u64>) -> Result<()> {
        const FRESH: Duration = Duration::from_secs(300);
        if let (Some(cookie), Some(id)) = (&self.cookie, viewer) {
            let known = VERIFIED.lock().is_ok_and(|v| {
                matches!(&*v, Some((c, i, at)) if c == cookie && *i == id && at.elapsed() < FRESH)
            });
            if known {
                return Ok(());
            }
            let result = self.require(viewer);
            self.remember_viewer(result.is_ok().then_some(id));
            return result;
        }
        self.require(viewer)
    }

    fn people(&self, term: &str) -> Result<Value> {
        if !term.is_empty() && !name_part(term) {
            return Err("invalid");
        }
        self.get(&format!("groups/people?q={term}"))
    }

    fn read(&self, query: Query, viewer: Option<u64>) -> Result<Value> {
        match query {
            Query::World { district } => {
                if viewer.is_some() {
                    self.require_cached(viewer)?;
                }
                match district {
                    Some(id) => self.get(&format!("pets/world?district={id}")),
                    None => self.get("pets/world"),
                }
            }
            Query::Status {} => {
                let room = self.get("room/messages?limit=1&spins=false")?;
                let me = room["you"]["id"].as_u64();
                let account = if me.is_some() {
                    self.get("me")?
                } else {
                    Value::Null
                };
                if account["account"]["id"].as_u64() != me {
                    return Err("account-changed");
                }
                // Only identifiers for a notification. No message contents leave
                // the native reader until the user opens Messages.
                let notice = if account["unread"].as_u64().unwrap_or(0) > 0 {
                    let data = self.get("conversations")?;
                    data["conversations"].as_array().and_then(|list| {
                        list.iter()
                            .filter(|c| c["unread"] == true && c["last"]["id"].is_u64())
                            .max_by_key(|c| c["last"]["id"].as_u64())
                            .map(|c| json!({"conversation": c["id"], "message": c["last"]["id"]}))
                    })
                } else {
                    None
                };
                // Unread announcements count towards the Messages badge too.
                let news = if me.is_some() {
                    self.get("announcements/summary")
                        .ok()
                        .and_then(|summary| summary["unread"].as_u64())
                        .unwrap_or(0)
                } else {
                    0
                };
                let last = newest(&room);
                Ok(
                    json!({"me":me, "roomRead":account["room_read"].as_u64().unwrap_or(0),
                    "privateUnread":account["unread"].as_u64().unwrap_or(0) + account["group_unread"].as_u64().unwrap_or(0) + news,
                    "latest":last["id"], "mine":last["mine"], "notice":notice}),
                )
            }
            Query::Inbox {} => {
                let result = load_inbox(viewer, |path| self.get(path));
                // The inbox already checked /me. Reuse that check when the
                // first chat opens, with the same cookie and expiry as refresh.
                self.remember_viewer(result.as_ref().ok().and_then(|v| v["me"].as_u64()));
                result
            }
            Query::Thread {
                chat,
                before,
                cursor,
                open,
            } => {
                if !matches!(chat, Chat::Room {}) && viewer.is_none() {
                    return Err("signed-out");
                }
                // A visible direct/group read also advances the server's unread marker.
                // Check the account before doing that, not only on the response.
                if open && before.is_none() && viewer.is_some() {
                    self.require_cached(viewer)?;
                }
                let page = self.get(&chat.page(before, cursor, open)?)?;
                let actual = match chat {
                    Chat::Room {} => page["you"]["id"].as_u64(),
                    Chat::Direct { id } if page["conversation"]["id"] == id => page["me"].as_u64(),
                    Chat::Group { id } if page["group"]["id"] == id => page["me"].as_u64(),
                    _ => return Err("unavailable"),
                };
                if actual != viewer {
                    return Err("account-changed");
                }
                if !page["messages"].is_array() {
                    return Err("unavailable");
                }
                Ok(page)
            }
            Query::Search { chat, term, before, lang } => {
                if !matches!(chat, Chat::Room {}) && viewer.is_none() {
                    return Err("signed-out");
                }
                let found = self.get(&chat.search(&term, before, lang.as_deref())?)?;
                if !found["messages"].is_array() {
                    return Err("not-found");
                }
                if found["me"].as_u64() != viewer {
                    return Err("account-changed");
                }
                Ok(found)
            }
            Query::People { term, room } => {
                self.require(viewer)?;
                if room && (term.is_empty() || name_part(&term)) {
                    self.get(&format!("room/people?q={term}"))
                } else {
                    self.people(&term)
                }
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
        // The Market answers 503 when its content check is down and it won't
        // save a message it couldn't check. Nothing was sent, so say so.
        ureq::Error::Status(503, response) => {
            let answer = serde_json::from_reader::<_, Value>(response.into_reader().take(4096))
                .unwrap_or_default();
            let reason = answer["error"].as_str().unwrap_or("");
            if reason.contains("cannot be checked right now") {
                "checks-down"
            } else {
                pet_refusal(reason).unwrap_or(unknown)
            }
        }
        ureq::Error::Status(400..=499, response) => {
            let answer = serde_json::from_reader::<_, Value>(response.into_reader().take(4096))
                .unwrap_or_default();
            let reason = answer["error"].as_str().unwrap_or("");
            if let Some(code) = posting_refusal(reason)
                .or_else(|| super_refusal(reason))
                .or_else(|| effect_refusal(reason))
                .or_else(|| shout_refusal(reason))
                .or_else(|| shop_refusal(reason))
                .or_else(|| spotlight_refusal(reason))
                .or_else(|| envelope_refusal(reason))
                .or_else(|| pet_refusal(reason))
                .or_else(|| crew_refusal(reason))
            {
                code
            } else if reason.contains("meant to trick an AI") {
                "ai-trick"
            } else if reason.contains("cannot be posted, because it looks like") {
                "moderated"
            } else if reason == "passport stale" {
                "stamp-stale"
            } else if reason == "passport pause" {
                "stamp-pause"
            } else if reason.contains("not taking messages") {
                "declined"
            } else if reason.contains("translation is off") {
                "translation-off"
            } else if reason.contains("recovery") {
                "recovery"
            } else if reason.contains("blocked") {
                "blocked"
            } else if reason.contains("limit") || reason.contains("today") {
                "slow-down"
            } else {
                "refused"
            }
        }
        _ => unknown,
    })?;
    if !(200..300).contains(&response.status()) {
        return Err(unknown);
    }
    let mut result = serde_json::from_reader(response.into_reader().take(12 * 1024 * 1024))
        .map_err(|_| unknown)?;
    exact_units(&mut result);
    Ok(result)
}

// Both public composers use this decoder. Only pass known error codes to
// the webview, never arbitrary server text.
fn posting_refusal(reason: &str) -> Option<&'static str> {
    if reason.starts_with("You already shared something similar.") {
        return Some("posting-repeat");
    }
    if reason.starts_with("Give others a chance to respond.") {
        return Some("posting-turn");
    }
    if reason.starts_with("Give others a chance to post.") {
        return Some("posting-feed");
    }
    let minutes = reason
        .strip_prefix("Public posting paused for repeated messages. Try again in ")?
        .split_whitespace().next()?.parse::<u32>().ok()?;
    Some(match minutes {
        0..=1 => "posting-minute",
        2..=5 => "posting-five",
        6..=30 => "posting-thirty",
        _ => "posting-day",
    })
}

/// Why a shout in the group chat didn't start, or couldn't be ended, in the
/// Market's words (room.rs), so the chat can say so in the reader's language.
fn shout_refusal(reason: &str) -> Option<&'static str> {
    Some(if reason.contains("shouting right now") {
        "shout-busy"
    } else if reason.contains("more settled Rays to shout") {
        "shout-short"
    } else if reason.contains("only shout your own") {
        "shout-own"
    } else if reason.contains("That message is gone") {
        "shout-gone"
    } else if reason.contains("Shout isn't open") {
        "shout-closed"
    } else {
        return None;
    })
}

/// The Rays shop's refusals, told apart so the shop can say what went wrong
/// instead of a bare "declined". Only the shop says these.
/// Why the Market turned down a crew change, in the words of crews.rs.
fn crew_refusal(reason: &str) -> Option<&'static str> {
    Some(if reason.contains("is full: no seats left") {
        "crew-full"
    } else if reason.contains("is private: it takes new members") {
        "crew-private"
    } else if reason.contains("you can join or start another crew in") {
        "crew-wait"
    } else if reason.contains("there's already a crew called") {
        "crew-taken"
    } else if reason.contains("a crew's name") {
        "crew-name"
    } else if reason.contains("invite link isn't for a crew") || reason.contains("paste the whole invite link") {
        "crew-link"
    } else if reason.contains("your own invite link") {
        "crew-own-link"
    } else if reason.contains("leave it first") {
        "crew-in-one"
    } else if reason.contains("verify a wallet first") {
        "crew-verify"
    } else if reason.contains("crew's captains") || reason.contains("a captain can't") || reason.contains("at least one captain") {
        "crew-captain"
    } else if reason.contains("comes at Level") {
        "crew-level"
    } else {
        return None;
    })
}

/// Why a super reaction was turned down, in the words of supers.rs, so the
/// chats and Community can say why in the person's language. Too few Rays
/// is the shop's own "short".
fn super_refusal(reason: &str) -> Option<&'static str> {
    Some(if reason.contains("can't super react right now: verify a wallet") {
        "super-verify"
    } else if reason.contains("can't super react right now") {
        "super-cant"
    } else if reason.contains("already super reacted") {
        "super-again"
    } else if reason.contains("Super reactions stay") {
        "super-stays"
    } else {
        return None;
    })
}

fn shop_refusal(reason: &str) -> Option<&'static str> {
    Some(if reason.contains("They already own") {
        "they-own"
    } else if reason.contains("You already own") {
        "you-own"
    } else if reason.contains("more settled Rays for this") {
        "short"
    } else if reason.contains("most gifts you can send") {
        "gift-limit"
    } else if reason.contains("most you can buy") {
        "buy-limit"
    } else if reason.contains("take gifts") || reason.contains("send gifts to") {
        "no-gifts"
    } else if reason.contains("isn't in the shop") {
        "not-sold"
    } else if reason.contains("can't shop right now") {
        "cant-shop"
    } else if reason.contains("one of your verified wallets") {
        "pay-wallet"
    } else if reason.contains("already used for another order") {
        "order-used"
    } else if reason.contains("sticker pack in the Rays shop") {
        "sticker-pack"
    } else if reason.contains("sticker isn't in the pack") || reason.contains("Stickers can't be edited") {
        "invalid"
    } else {
        return None;
    })
}

/// A send effect the sender doesn't own, or one the shop doesn't sell. Asked
/// before the shop's own refusals: "isn't in the shop" is a sentence of both.
fn effect_refusal(reason: &str) -> Option<&'static str> {
    Some(if reason.contains("have that effect") {
        "effect-unowned"
    } else if reason.contains("That effect isn") {
        "effect-unknown"
    } else {
        return None;
    })
}

/// Why a post couldn't go in the spotlight, in the words of the Market's
/// spotlight. Short of Rays and can't shop are the shop's own (shop_refusal).
fn spotlight_refusal(reason: &str) -> Option<&'static str> {
    Some(if reason.contains("Only your own posts can be in the spotlight") {
        "spotlight-own"
    } else if reason.contains("That post isn't up any more") {
        "spotlight-gone"
    } else if reason.contains("Replies and reposts can't be in the spotlight") {
        "spotlight-kind"
    } else if reason.contains("already have a post in the spotlight") {
        "spotlight-have"
    } else if reason.contains("spotlights are taken right now") {
        "spotlight-full"
    } else if reason.contains("Pick 1 to 3 hours") {
        "spotlight-hours"
    } else {
        return None;
    })
}

/// A send effect as a message carries it: a shop id like "send-confetti".
fn effect_id(id: &str) -> bool {
    id.len() <= 40
        && id.starts_with("send-")
        && id.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
}

/// Why a red envelope wouldn't open, told apart so Messages can say why, as
/// 1.x did with the Market's own words, instead of a bare "declined".
fn envelope_refusal(reason: &str) -> Option<&'static str> {
    Some(if reason.contains("verified at least 3 days before") {
        "envelope-too-new"
    } else if reason.contains("wallets to open red envelopes") {
        "envelope-link"
    } else if reason.contains("red envelope can't be opened") {
        "envelope-cant"
    } else if reason.contains("red envelope is still arriving") {
        "envelope-settling"
    } else if reason.contains("red envelope didn't arrive") {
        "envelope-failed"
    } else if reason.contains("your own red envelope") {
        "envelope-own"
    } else if reason.contains("red envelope is for someone else") {
        "envelope-other"
    } else if reason.contains("no such red envelope") {
        "not-found"
    } else {
        return None;
    })
}

/// Why an Orien (the pet) couldn't do something, so its chat can say so
/// in the owner's language. Only the pets part of the Market says these.
fn pet_refusal(reason: &str) -> Option<&'static str> {
    Some(if reason.contains("is taken; try another") {
        "name-taken"
    } else if reason.contains("kept for Orien itself") {
        "name-kept"
    } else if reason.contains("letters, numbers or underscores") {
        "name-shape"
    } else if reason.contains("hasn't eaten today") {
        "pet-hungry"
    } else if reason.contains("has already eaten today") {
        "pet-ate"
    } else if reason.contains("only just ate") {
        "pet-soon"
    } else if reason.contains("pantry is empty") {
        "pet-empty"
    } else if reason.contains("pantry is full") {
        "pet-full"
    } else if reason.contains("dozed off") {
        "pet-dozing"
    } else if reason.contains("needs a break") {
        "pet-break"
    } else if reason.contains("already have an Orien") {
        "pet-have"
    } else if reason.contains("Adopting isn't open yet") {
        "pet-closed"
    } else if reason.contains("Name your Orien first") {
        "pet-unnamed"
    } else if reason.contains("Adopt an Orien first") || reason.contains("don't have an Orien") {
        "pet-none"
    } else if reason.contains("can't have an Orien") {
        "pet-cant"
    } else if reason.contains("can't use Rays right now") {
        "rays-cant"
    } else {
        return None;
    })
}

// JSON numbers can silently round a listing price, request or envelope claim.
fn exact_units(value: &mut Value) {
    match value {
        Value::Array(list) => list.iter_mut().for_each(exact_units),
        Value::Object(fields) => {
            for (key, field) in fields {
                if matches!(
                    key.as_str(),
                    "price"
                        | "amount"
                        | "orn"
                        | "mine"
                        | "left_orn"
                        | "got"
                        | "min_orn"
                        | "min_share"
                ) && field.is_u64()
                {
                    *field = Value::String(field.to_string());
                } else {
                    exact_units(field);
                }
            }
        }
        _ => {}
    }
}

pub(super) fn still_current(app: &AppHandle, generation: u64, network: &Network) -> Result<()> {
    check_session(app.clone(), generation)?;
    network.check_login(app)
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
    validate_text(body, limit)
}

pub(super) fn validate_text(body: &str, limit: usize) -> Result<()> {
    if body.is_empty()
        || body.chars().count() > limit
        || body.chars().any(|c| c.is_control() && c != '\n')
    {
        return Err("invalid");
    }
    guard_words(body)
}

fn guard_words(body: &str) -> Result<()> {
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

/// How long a message is sent again by itself while it can't get through.
const RETRY_FOR: Duration = Duration::from_secs(5 * 60);

/// The moods of the Orien sticker pack, as the Market knows them.
const STICKERS: [&str; 8] = ["happy", "love", "haha", "sad", "angry", "wow", "sleepy", "cool"];

/// A fresh id for one message, so the Market can tell a resend from a new message.
fn message_id() -> String {
    format!("{:016x}{:016x}", getrandom::u64().unwrap_or_default(), getrandom::u64().unwrap_or_default())
}

/// An id Messages made for a message: the Market takes up to 64 letters,
/// digits, dashes and underscores.
fn given_id(id: &str) -> bool {
    (8..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[tauri::command]
pub async fn send_text(
    app: AppHandle,
    generation: u64,
    viewer: u64,
    chat: Chat,
    body: String,
    reply_to: Option<u64>,
    gif: Option<Gif>,
    pictures: Option<Vec<String>>,
    shout: Option<bool>,
    effect: Option<String>,
    sticker: Option<String>,
    client_id: Option<String>,
) -> Result<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        check_session(app.clone(), generation)?;
        let path = chat.destination()?;
        let body = body.trim();
        let pictures = pictures.unwrap_or_default();
        let media = !pictures.is_empty() || gif.is_some();
        // Only the group chat has shouts.
        let shout = shout.unwrap_or(false);
        if pictures.len() > 4
            || pictures.iter().any(|name| !photo_name(name))
            || gif
                .as_ref()
                .is_some_and(|g| !g.valid() || !pictures.is_empty())
            || (media && !body.is_empty() && !matches!(chat, Chat::Room {}))
            || (shout && !matches!(chat, Chat::Room {}))
            || effect.as_deref().is_some_and(|id| !effect_id(id))
        {
            return Err("invalid");
        }
        // A sticker of one's own Orien goes on its own: one of the pack's
        // moods, with no words, photos or GIF beside it.
        if let Some(mood) = &sticker {
            if !STICKERS.contains(&mood.as_str()) || media || !body.is_empty() {
                return Err("invalid");
            }
        } else if !media || !body.is_empty() {
            validate(&chat, body)?;
        }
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
        // The message has an id of its own, so sending it again never posts
        // it twice. While the Market can't be reached, or its content check
        // is down, it is sent again by itself (the box stays in "sending")
        // until it goes through, instead of failing.
        // Messages gives one when it may send the same message again (Try
        // again under a message that didn't go): the Market then posts it once.
        let client_id = client_id.filter(|id| given_id(id)).unwrap_or_else(message_id);
        let mut message = json!({"body":body,"reply_to":reply_to,"gif":gif,"pictures":pictures,"client_id":client_id});
        if shout {
            message["shout"] = json!(true);
        }
        if let Some(effect) = &effect {
            message["effect"] = json!(effect);
        }
        if let Some(sticker) = &sticker {
            message["sticker"] = json!(sticker);
        }
        let started = std::time::Instant::now();
        let mut wait = Duration::from_secs(2);
        let answer = loop {
            let result = decode(
                network.request("POST", &path).send_json(message.clone()),
                true,
            );
            still_current(&app, generation, &network)?;
            match result {
                Err("unconfirmed") if started.elapsed() < RETRY_FOR => {
                    std::thread::sleep(wait);
                    wait = (wait * 2).min(Duration::from_secs(15));
                    still_current(&app, generation, &network)?;
                }
                other => break other?,
            }
        };
        receipt(&chat, &answer, shout)
    })
    .await
    .map_err(|_| "unconfirmed")?
}

/// What Messages learns from a message sent. One sent as a shout comes back
/// with `shout`: the shout it started, or null with `shout_error` when someone
/// else's started first and it went out as a normal message. An older Market,
/// which can't shout yet, leaves `shout` out altogether.
fn receipt(chat: &Chat, answer: &Value, shout: bool) -> Result<Value> {
    let (id, conversation) = match chat {
        Chat::Direct { .. } | Chat::Person { .. } => (
            answer["message"]["id"].as_u64(),
            Some(answer["conversation"].as_u64().ok_or("unconfirmed")?),
        ),
        _ => (answer["id"].as_u64(), None),
    };
    let mut sent = json!({"id":id.ok_or("unconfirmed")?, "conversation":conversation,"bot":answer["bot"]});
    if answer["consolidate"] == true {
        sent["consolidate"] = json!(true);
    }
    if shout {
        if let Some(live) = answer.get("shout") {
            sent["shout"] = live.clone();
        }
        if let Some(why) = answer["shout_error"].as_str() {
            sent["shout_error"] = json!(why);
        }
    }
    Ok(sent)
}

/// The group chat's newest message that is news, null when there is none. A
/// lucky wheel win never is; a Market from before `spins=false` still sends one.
fn newest(room: &Value) -> &Value {
    let last = &room["messages"][0];
    if last["wheel"].is_null() && last["wheel_rays"].is_null() {
        last
    } else {
        &Value::Null
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Opt in explicitly. This never reads the wallet or an account session.
    #[cfg(feature = "live")]
    #[test]
    #[ignore = "read-only deployment check against orien.network"]
    fn passport_market_requires_login() {
        let network = Network {
            agent: ureq::AgentBuilder::new().redirects(0).timeout(Duration::from_secs(15)).build(),
            cookie: None,
        };
        for path in ["community/passport", "community/passport/incoming"] {
            assert_eq!(network.get(path).unwrap_err(), "signed-out", "{path}");
        }
    }


    #[test]
    fn a_lucky_wheel_win_is_never_the_newest_message() {
        let said = json!({"messages":[{"id":5, "mine":false, "wheel":null, "wheel_rays":null}]});
        assert_eq!(newest(&said)["id"], 5);
        for win in [json!({"id":6, "wheel":{"orn":"1"}}), json!({"id":6, "wheel_rays":{"rays":20}})] {
            assert_eq!(newest(&json!({"messages":[win]})), &Value::Null);
        }
        assert_eq!(newest(&json!({"messages":[]}))["id"], Value::Null);
    }

    #[test]
    fn a_message_id_from_messages_is_kept_only_when_the_market_takes_it() {
        assert!(given_id("out-1702900000000-ab12cd"));
        assert!(given_id(&message_id()));
        assert!(!given_id("short"));
        assert!(!given_id("has space in it"));
        assert!(!given_id(&"x".repeat(65)));
    }

    #[test]
    fn inbox_overlaps_private_reads_after_identifying_the_viewer() {
        // Withhold every private response until all four requests have
        // started. A serial implementation must time out rather than hang.
        let started = std::sync::Mutex::new(0);
        let ready = std::sync::Condvar::new();
        let inbox = load_inbox(None, |path| {
            if path == "room/messages?limit=60" {
                assert_eq!(*started.lock().unwrap(), 0);
                return Ok(json!({"you":{"id":7, "name":"test"}, "messages":[]}));
            }
            let mut count = started.lock().unwrap();
            *count += 1;
            ready.notify_all();
            let (count, _) = ready
                .wait_timeout_while(count, Duration::from_secs(2), |n| *n < 5)
                .unwrap();
            if *count != 5 {
                return Err("unavailable");
            }
            match path {
                "me" => Ok(json!({"account":{"id":7}, "room_read":12})),
                "conversations" => Ok(json!({"conversations":[{"id":8}]})),
                "groups" => Err("not-found"),
                "pets/summary" => Err("not-found"),
                "announcements/summary" => Ok(json!({"latest":null, "unread":2, "can_post":false})),
                _ => panic!("unexpected request"),
            }
        })
        .unwrap();
        assert_eq!(inbox["roomRead"], 12);
        assert_eq!(inbox["conversations"][0]["id"], 8);
        assert_eq!(inbox["groups"], json!([]));
        assert_eq!(inbox["groupsOff"], true);
        assert_eq!(inbox["petsOff"], true);
        assert_eq!(inbox["announcements"]["unread"], 2);
    }

    #[test]
    fn inbox_keeps_guest_and_switched_accounts_separate() {
        let guest = |path: &str| {
            assert_eq!(path, "room/messages?limit=60");
            Ok(json!({"you":null, "messages":[]}))
        };
        assert_eq!(load_inbox(None, guest).unwrap()["me"], Value::Null);
        assert_eq!(load_inbox(Some(7), guest), Err("account-changed"));
        let result = load_inbox(Some(7), |path| match path {
            "room/messages?limit=60" => Ok(json!({"you":{"id":7}})),
            "me" => Ok(json!({"account":{"id":8}})),
            _ => Ok(json!({})),
        });
        assert_eq!(result, Err("account-changed"));
    }

    #[test]
    fn pet_refusals_are_told_apart() {
        assert_eq!(
            pet_refusal("Momo hasn't eaten today. Feed it to chat."),
            Some("pet-hungry")
        );
        assert_eq!(
            pet_refusal("the name momo is taken; try another"),
            Some("name-taken")
        );
        assert_eq!(
            pet_refusal("Momo dozed off. Every Orien naps until 00:00 UTC on very busy days."),
            Some("pet-dozing")
        );
        assert_eq!(pet_refusal("You already have an Orien."), Some("pet-have"));
        assert_eq!(
            pet_refusal("You can't use Rays right now: verify a wallet to earn Rays."),
            Some("rays-cant")
        );
        assert_eq!(
            shop_refusal("You need 6 more settled Rays for this. Rays settle 3 days after you earn them."),
            Some("short")
        );
        assert_eq!(pet_refusal("something else"), None);
    }

    #[test]
    fn super_refusals_are_told_apart() {
        // The Market's own words (crates/market/src/supers.rs).
        for (said, code) in [
            ("You can't super react right now: verify a wallet to earn Rays.", "super-verify"),
            ("You can't super react right now: this account can't earn Rays right now.", "super-cant"),
            ("You already super reacted with this.", "super-again"),
            ("Super reactions stay.", "super-stays"),
        ] {
            assert_eq!(super_refusal(said), Some(code), "{said}");
        }
        assert_eq!(super_refusal("You need 3 more settled Rays for this."), None);
        assert_eq!(shop_refusal("You need 3 more settled Rays for this."), Some("short"));
    }

    #[test]
    fn spotlight_refusals_are_told_apart() {
        // The Market's own words for the spotlight.
        for (said, code) in [
            ("Only your own posts can be in the spotlight.", "spotlight-own"),
            ("That post isn't up any more.", "spotlight-gone"),
            ("Replies and reposts can't be in the spotlight.", "spotlight-kind"),
            ("You already have a post in the spotlight.", "spotlight-have"),
            ("All 3 spotlights are taken right now.", "spotlight-full"),
            ("Pick 1 to 3 hours.", "spotlight-hours"),
        ] {
            assert_eq!(spotlight_refusal(said), Some(code), "{said}");
            for other in [shop_refusal, envelope_refusal, pet_refusal, crew_refusal] {
                assert_eq!(other(said), None, "{said}");
            }
        }
        assert_eq!(shop_refusal("You need 100 more settled Rays for this."), Some("short"));
        assert_eq!(
            shop_refusal("You can't shop right now: verify a wallet to earn Rays."),
            Some("cant-shop")
        );
        assert_eq!(spotlight_refusal("listing is blocked"), None);
    }

    #[test]
    fn crew_refusals_are_told_apart() {
        assert_eq!(crew_refusal("Night Owls is full: no seats left"), Some("crew-full"));
        assert_eq!(crew_refusal("Night Owls is private: it takes new members by invite link only"), Some("crew-private"));
        assert_eq!(crew_refusal("you left Night Owls lately: you can join or start another crew in 6 days"), Some("crew-wait"));
        assert_eq!(crew_refusal("you're in Night Owls: leave it first to join another crew"), Some("crew-in-one"));
        assert_eq!(crew_refusal("a crew tag comes at Level 2"), Some("crew-level"));
        assert_eq!(crew_refusal("this crew name cannot be posted, because it looks like spam"), None);
    }

    #[test]
    fn send_effects_are_shop_ids_and_their_refusals_are_told_apart() {
        assert!(effect_id("send-confetti"));
        assert!(effect_id("send-supernova"));
        let long = format!("send-{}", "a".repeat(40));
        for id in [
            "",
            "send",
            "effect-confetti",
            "send-Confetti",
            "send-1",
            "send-confetti ",
            long.as_str(),
        ] {
            assert!(!effect_id(id), "{id}");
        }
        assert_eq!(
            effect_refusal("You don't have that effect yet."),
            Some("effect-unowned")
        );
        assert_eq!(
            effect_refusal("That effect isn't in the shop."),
            Some("effect-unknown")
        );
        assert_eq!(effect_refusal("That item isn't in the shop."), None);
        assert_eq!(
            shop_refusal("That item isn't in the shop."),
            Some("not-sold")
        );
    }

    #[test]
    fn shout_refusals_are_told_apart() {
        // The Market's own words for a shout that can't start or end.
        for (said, code) in [
            ("Someone is shouting right now. Try again when it ends.", "shout-busy"),
            ("You need more settled Rays to shout.", "shout-short"),
            ("You can only shout your own messages.", "shout-own"),
            ("That message is gone.", "shout-gone"),
            ("Shout isn't open on Orien Network yet.", "shout-closed"),
        ] {
            assert_eq!(shout_refusal(said), Some(code), "{said}");
            assert_eq!(shop_refusal(said), None, "{said}");
        }
        assert_eq!(shout_refusal("You need 6 more settled Rays for this."), None);
        assert_eq!(shout_refusal("This red envelope is for someone else"), None);
    }

    #[test]
    fn a_shout_receipt_says_whether_the_market_shouted() {
        let live = json!({"id":4, "left":300, "message":{"id":12}});
        let room = Chat::Room {};
        let sent = receipt(&room, &json!({"id":12, "bot":null, "shout":live}), true).unwrap();
        assert_eq!(sent["id"], 12);
        assert_eq!(sent["shout"]["id"], 4);
        // Someone else's shout started first: a normal message, and why.
        let raced = receipt(&room, &json!({"id":13, "shout":null, "shout_error":"Someone is shouting right now."}), true).unwrap();
        assert_eq!(raced["shout"], Value::Null);
        assert!(raced.get("shout").is_some());
        assert_eq!(raced["shout_error"], "Someone is shouting right now.");
        // An older Market leaves `shout` out: it didn't shout.
        let old = receipt(&room, &json!({"id":14}), true).unwrap();
        assert!(old.get("shout").is_none());
        // A normal message says nothing about shouts.
        let normal = receipt(&room, &json!({"id":15, "shout":null}), false).unwrap();
        assert!(normal.get("shout").is_none());
        let direct = receipt(&Chat::Direct { id: 3 }, &json!({"message":{"id":9}, "conversation":3}), false).unwrap();
        assert_eq!(direct["conversation"], 3);
        assert_eq!(receipt(&room, &json!({}), true), Err("unconfirmed"));
    }

    #[test]
    fn shop_refusals_are_told_apart() {
        assert_eq!(shop_refusal("They already own this."), Some("they-own"));
        assert_eq!(shop_refusal("You already own this."), Some("you-own"));
        assert_eq!(
            shop_refusal("Pay from one of your verified wallets."),
            Some("pay-wallet")
        );
        assert_eq!(
            shop_refusal("That payment is already used for another order. Review the payment again."),
            Some("order-used")
        );
        assert_eq!(
            shop_refusal("That's the most gifts you can send today. Try again tomorrow."),
            Some("gift-limit")
        );
        assert_eq!(
            shop_refusal("you can't send gifts to this person"),
            Some("no-gifts")
        );
        assert_eq!(
            shop_refusal("Get the Orien sticker pack in the Rays shop first."),
            Some("sticker-pack")
        );
        assert_eq!(
            pet_refusal("Adopt an Orien first: the stickers are of your own Orien."),
            Some("pet-none")
        );
        assert_eq!(shop_refusal("listing is blocked"), None);
    }
    #[test]
    fn envelope_refusals_are_told_apart() {
        // The Market's own words (crates/market/src/envelopes.rs).
        for (said, code) in [
            (
                "Only wallets verified at least 3 days before this red envelope was sent can open it",
                "envelope-too-new",
            ),
            (
                "Link one of your wallets to open red envelopes",
                "envelope-link",
            ),
            ("This red envelope can't be opened", "envelope-cant"),
            (
                "This red envelope is still arriving; try again in a moment",
                "envelope-settling",
            ),
            ("This red envelope didn't arrive", "envelope-failed"),
            ("You can't open your own red envelope", "envelope-own"),
            ("This red envelope is for someone else", "envelope-other"),
            ("There is no such red envelope", "not-found"),
        ] {
            assert_eq!(envelope_refusal(said), Some(code), "{said}");
            assert_eq!(shop_refusal(said), None, "{said}");
        }
        assert_eq!(envelope_refusal("This account is suspended"), None);
    }
    #[test]
    fn fixed_routes_and_message_constraints() {
        let direct = Chat::Direct { id: 7 };
        assert_eq!(
            direct.page(None, None, false).unwrap(),
            "conversations/7?peek=1"
        );
        assert_eq!(
            Chat::Group { id: 7 }.page(Some(9), None, true).unwrap(),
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
        assert_eq!(direct.page(None, None, true).unwrap(), "conversations/7");
        assert!(direct.page(Some(3), None, true).is_err());
        assert_eq!(
            Chat::Room {}.search("@Maya a&b/é", Some(9), Some("zh-TW")).unwrap(),
            "room/search?q=%40Maya%20a%26b%2F%C3%A9&before=9&lang=zh-TW"
        );
        assert_eq!(
            Chat::Group { id: 7 }.search("train", None, None).unwrap(),
            "groups/7/search?q=train"
        );
        assert!(direct.search("train", None, None).is_err());
        assert!(Chat::Room {}.search(&"a".repeat(201), None, None).is_err());
        assert!(Chat::Room {}.search("train", None, Some("en&x=1")).is_err());
        assert_eq!(
            Chat::Group { id: 7 }.page(None, None, true).unwrap(),
            "groups/7"
        );
        assert!(
            Chat::Room {}
                .page(None, None, true)
                .unwrap()
                .ends_with("here=true")
        );
        let mut units = json!({"mine":true,"amount":u64::MAX,"claims":[{"orn":1}]});
        exact_units(&mut units);
        assert_eq!(
            units,
            json!({"mine":true,"amount":"18446744073709551615","claims":[{"orn":"1"}]})
        );
        let long = "a".repeat(501);
        assert!(validate(&Chat::Room {}, &long).is_err());
        assert!(validate(&direct, &long).is_ok());
        assert!(validate(&direct, "one\ntwo").is_ok());
        assert!(validate(&direct, "a\0b").is_err());
    }
}
