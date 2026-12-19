use super::{
    Chat, Network, Result, check_session, decode, guard_words, media, name_part, still_current,
    validate, validate_text,
};
use serde::Deserialize;
use serde_json::{Value, json};
use tauri::AppHandle;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Action {
    Contact {
        address: String,
    },
    Read {
        id: u64,
    },
    Typing {
        chat: Chat,
        on: bool,
    },
    Edit {
        chat: Chat,
        id: u64,
        body: String,
    },
    Remove {
        chat: Chat,
        id: u64,
    },
    React {
        chat: Chat,
        id: u64,
        emoji: String,
        /// A super reaction: costs Rays and plays a burst for everyone.
        #[serde(default, rename = "super")]
        boost: bool,
    },
    Report {
        target: String,
        id: u64,
        reason: String,
    },
    Block {
        id: u64,
        on: bool,
    },
    Clear {
        id: u64,
    },
    Profile {
        id: u64,
    },
    Listing {
        id: u64,
    },
    Post {
        id: u64,
    },
    Create {
        name: String,
        members: Vec<String>,
    },
    Rename {
        id: u64,
        name: String,
    },
    Add {
        id: u64,
        name: String,
    },
    Kick {
        id: u64,
        member: u64,
    },
    Admin {
        id: u64,
        member: u64,
        on: bool,
    },
    Ban {
        id: u64,
        on: bool,
    },
    Bans {},
    Translation {},
    Preference {
        on: bool,
    },
    Translate {
        chat: Chat,
        ids: Vec<u64>,
        lang: String,
    },
    Gifs {
        term: String,
        page: u32,
    },
    Upload {
        data: String,
    },
    Config {},
    Envelopes {},
    Envelope {
        id: u64,
    },
    Claim {
        id: u64,
        wallet: String,
    },
    Gift {
        chat: Chat,
        from: String,
        seq: String,
        orn: String,
        shares: u64,
    },
    Wheel {},
    Spin {},
    Link {
        url: String,
    },
    Pet {
        tz: i64,
        open: bool,
        lang: String,
    },
    PetHistory {
        before: Option<u64>,
    },
    PetSay {
        body: String,
        tz: i64,
        lang: String,
    },
    /// Paid with settled Rays, or free for the shop's own accounts. An
    /// Orien takes Rays only: no ORN wallet or payment number goes along.
    PetOrder {
        item: String,
        meals: u64,
        #[serde(default)]
        rays: bool,
        tz: i64,
    },
    PetName {
        name: String,
        tz: i64,
        lang: String,
    },
    /// Feeds the Orien in Messages, or `id`, one living at home, or `all`
    /// of them that can eat now, from the one pantry.
    PetFeed {
        tz: i64,
        lang: String,
        #[serde(default)]
        id: Option<u64>,
        #[serde(default)]
        all: bool,
    },
    /// Brings Orien `id` from home into Messages; the one there goes home.
    PetActive {
        id: u64,
    },
    WorldHelp {
        district: u32,
        project: String,
        day: u64,
    },
    PetForget {
        id: Option<u64>,
    },
    /// Orien Announcements: a page of posts, oldest first.
    Announcements {
        before: Option<u64>,
    },
    Announce {
        body: String,
        pictures: Option<Vec<String>>,
    },
    AnnounceEdit {
        id: u64,
        body: String,
    },
    AnnounceRemove {
        id: u64,
    },
    AnnounceRead {
        upto: u64,
    },
    /// The group chat's shout: whether you can shout now, and its price.
    Shout {},
    /// Shout one of your own group chat messages.
    ShoutMessage {
        id: u64,
    },
    /// End the live shout (moderators and whoever shouted it).
    ShoutEnd {},
}

fn group_name(name: &str) -> Result<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if !(1..=40).contains(&name.chars().count()) || name.chars().any(char::is_control) {
        return Err("invalid");
    }
    guard_words(&name)?;
    Ok(name)
}

fn wallet(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
}

/// Minutes behind UTC, as the page's clock gives it, and a language tag.
fn place(tz: i64, lang: &str) -> Result<String> {
    if !(-840..=720).contains(&tz)
        || lang.is_empty()
        || lang.len() > 10
        || !lang.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-')
    {
        return Err("invalid");
    }
    Ok(lang.to_string())
}

fn units(s: &str) -> Result<u64> {
    s.parse::<u64>()
        .ok()
        .filter(|v| *v > 0 && *v <= i64::MAX as u64)
        .ok_or("invalid")
}

impl Network {
    fn action(&self, action: Action) -> Result<Value> {
        use Action::*;
        let send = |method, path: String, body: Value| {
            let request = self.request(method, &path);
            decode(
                if body.is_null() {
                    request.call()
                } else {
                    request.send_json(body)
                },
                true,
            )
        };
        let post = |path: String, body| send("POST", path, body);
        let delete = |path: String| send("DELETE", path, Value::Null);
        match action {
            Read { id } if id > 0 => post("room/read".into(), json!({"id":id})),
            Typing { chat, on } => post(format!("{}/typing", chat.base()?), json!({"on":on})),
            Edit { chat, id, body } => {
                validate(&chat, body.trim())?;
                send(
                    "PUT",
                    format!("{}/messages/{id}", chat.base()?),
                    json!({"body":body.trim()}),
                )
            }
            Remove { chat, id } => delete(format!("{}/messages/{id}", chat.base()?)),
            React {
                chat,
                id,
                emoji,
                boost,
            } if !emoji.is_empty()
                && emoji.len() <= 96
                && !emoji.chars().any(char::is_control) =>
            {
                guard_words(&emoji)?;
                post(
                    format!("{}/messages/{id}/react", chat.base()?),
                    if boost {
                        json!({"emoji":emoji,"super":true})
                    } else {
                        json!({"emoji":emoji})
                    },
                )
            }
            Report { target, id, reason }
                if matches!(target.as_str(), "account" | "room")
                    && reason.chars().count() <= 1000 =>
            {
                guard_words(&reason)?;
                post(
                    "reports".into(),
                    json!({"kind":target,"id":id,"reason":reason.trim()}),
                )
            }
            Block { id, on } => post(format!("conversations/{id}/block"), json!({"block":on})),
            Clear { id } => post(format!("conversations/{id}/delete"), json!({})),
            Contact { address }
                if wallet(&address) || orien_swap::solana::address(&address).is_ok() =>
            {
                self.get(&format!("wallets/{address}"))
            }
            Profile { id } => self.get(&format!("profiles/{id}")),
            Listing { id } => self.get(&format!("listings/{id}")),
            Post { id } => self.get(&format!("community/posts/{id}")),
            Create { name, members }
                if (1..50).contains(&members.len()) && members.iter().all(|m| name_part(m)) =>
            {
                post(
                    "groups".into(),
                    json!({"name":group_name(&name)?,"members":members}),
                )
            }
            Rename { id, name } => send(
                "PUT",
                format!("groups/{id}"),
                json!({"name":group_name(&name)?}),
            ),
            Add { id, name } if name_part(&name) => {
                post(format!("groups/{id}/members"), json!({"names":[name]}))
            }
            Kick { id, member } => delete(format!("groups/{id}/members/{member}")),
            Admin { id, member, on } => send(
                "PUT",
                format!("groups/{id}/members/{member}"),
                json!({"admin":on}),
            ),
            Ban { id, on: true } => post("room/bans".into(), json!({"account":id})),
            Ban { id, on: false } => delete(format!("room/bans/{id}")),
            Bans {} => self.get("room/bans"),
            Translation {} => self.get("translation"),
            Preference { on } => post("translation".into(), json!({"on":on})),
            Translate { chat, ids, lang }
                if matches!(
                    chat,
                    Chat::Room {} | Chat::Direct { .. } | Chat::Group { .. } | Chat::Announcements {}
                ) && (1..=25).contains(&ids.len())
                    && lang.len() <= 10
                    && lang.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-') =>
            {
                let base = match chat {
                    Chat::Announcements {} => "announcements".into(),
                    _ => chat.base()?,
                };
                decode(
                    self.request("POST", &format!("{base}/translate"))
                        .send_json(json!({"ids":ids,"lang":lang})),
                    false,
                )
            }
            Gifs { term, page } => media::gifs(self, &term, page),
            Upload { data } => media::upload(self, &data),
            Config {} => self.get("envelopes/config"),
            Envelopes {} => self.get("room/envelopes"),
            Envelope { id } => self.get(&format!("envelopes/{id}")),
            Claim {
                id,
                wallet: address,
            } if wallet(&address) => {
                post(format!("envelopes/{id}/open"), json!({"wallet":address}))
            }
            Gift {
                chat,
                from,
                seq,
                orn,
                shares,
            } if wallet(&from)
                && (1..=100).contains(&shares)
                && (matches!(chat, Chat::Room {})
                    || (matches!(chat, Chat::Direct { .. }) && shares == 1)) =>
            {
                let seq = seq.parse::<u64>().map_err(|_| "invalid")?;
                post(
                    format!("{}/envelopes", chat.base()?),
                    json!({"from":from,"seq":seq,"orn":units(&orn)?,"shares":shares}),
                )
            }
            // The wheel pays Rays; without ?unit=rays the Market answers in the old ORN shape.
            Wheel {} => self.get("me/wheel?unit=rays"),
            Spin {} => post("me/wheel?unit=rays".into(), json!({})),
            Pet { tz, open, lang } => {
                let lang = place(tz, &lang)?;
                self.get(&format!("pets/me?tz={tz}&open={open}&lang={lang}"))
            }
            PetHistory { before } => self.get(&match before {
                Some(id) => format!("pets/messages?before={id}"),
                None => "pets/messages".into(),
            }),
            PetSay { body, tz, lang } => {
                let body = body.trim();
                validate_text(body, 500)?;
                post(
                    "pets/messages".into(),
                    json!({"body":body,"tz":tz,"lang":place(tz, &lang)?}),
                )
            }
            PetOrder {
                item,
                meals,
                rays,
                tz,
            } if matches!(item.as_str(), "adopt" | "food")
                && (item == "adopt" || matches!(meals, 1 | 7 | 30))
                && (-840..=720).contains(&tz) =>
            {
                let mut body = json!({"kind":item,"meals":meals,"tz":tz});
                if rays {
                    body["rays"] = json!(true);
                }
                post("pets/orders".into(), body)
            }
            PetName { name, tz, lang } if name_part(name.trim().trim_start_matches('@')) => post(
                "pets/name".into(),
                json!({"name":name.trim().trim_start_matches('@'),"tz":tz,"lang":place(tz, &lang)?}),
            ),
            PetFeed { tz, lang, id, all } => {
                let mut body = json!({"tz":tz,"lang":place(tz, &lang)?});
                match id {
                    Some(0) => return Err("invalid"),
                    Some(id) if !all => body["id"] = json!(id),
                    Some(_) => return Err("invalid"),
                    None if all => body["all"] = json!(true),
                    None => {}
                }
                post("pets/feed".into(), body)
            }
            PetActive { id } if id > 0 => post("pets/active".into(), json!({"id":id})),
            WorldHelp { district, project, day } => post(
                "pets/world/help".into(),
                json!({"district":district,"project":project,"day":day}),
            ),
            PetForget { id: Some(id) } if id > 0 => delete(format!("pets/facts/{id}")),
            PetForget { id: None } => post("pets/forget".into(), json!({})),
            Announcements { before } => self.get(&match before {
                Some(id) if id > 0 => format!("announcements?before={id}"),
                Some(_) => return Err("invalid"),
                None => "announcements".into(),
            }),
            Announce { body, pictures } => {
                let body = body.trim();
                let pictures = pictures.unwrap_or_default();
                if pictures.len() > 4 || pictures.iter().any(|name| !media::photo_name(name)) {
                    return Err("invalid");
                }
                if pictures.is_empty() || !body.is_empty() {
                    validate_text(body, 2000)?;
                }
                post(
                    "announcements".into(),
                    json!({"body":body,"pictures":pictures}),
                )
            }
            AnnounceEdit { id, body } if id > 0 => {
                let body = body.trim();
                validate_text(body, 2000)?;
                send("PUT", format!("announcements/{id}"), json!({"body":body}))
            }
            AnnounceRemove { id } if id > 0 => delete(format!("announcements/{id}")),
            AnnounceRead { upto } if upto > 0 => {
                post("announcements/read".into(), json!({"upto":upto}))
            }
            Shout {} => self.get("room/shout"),
            ShoutMessage { id } if id > 0 => post(format!("room/messages/{id}/shout"), Value::Null),
            ShoutEnd {} => delete("room/shout".into()),
            _ => Err("invalid"),
        }
    }
}

#[tauri::command]
pub async fn message_action(
    app: AppHandle,
    generation: u64,
    viewer: Option<u64>,
    action: Action,
) -> Result<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        check_session(app.clone(), generation)?;
        if let Action::Link { url } = action {
            return crate::community::open_link(&url);
        }
        let network = Network::new(&app)?;
        if !matches!(
            &action,
            Action::Post { .. }
                | Action::Profile { .. }
                | Action::Translate {
                    chat: Chat::Room {} | Chat::Announcements {},
                    ..
                }
        ) {
            network.require(viewer)?;
        }
        still_current(&app, generation, &network)?;
        let answer = network.action(action);
        still_current(&app, generation, &network)?;
        answer
    })
    .await
    .map_err(|_| "unconfirmed")?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn constrain_actions() {
        assert!(
            serde_json::from_value::<Action>(
                json!({"kind":"remove","id":2,"chat":{"kind":"room"},"path":"me"})
            )
            .is_err()
        );
        assert!(group_name(" ").is_err());
        assert!(group_name(&"x".repeat(41)).is_err());
        assert_eq!(group_name(" a  b ").unwrap(), "a b");
        assert!(units("0").is_err());
        assert_eq!(units("9007199254740993").unwrap(), 9007199254740993);
        assert!(crate::community::open_link("file:///tmp/example").is_err());
        assert!(place(300, "en").is_ok());
        assert!(place(300, "en&open=1").is_err());
        assert!(place(9999, "en").is_err());
        assert!(
            serde_json::from_value::<Action>(
                json!({"kind":"petorder","item":"adopt","meals":0,"tz":0,"extra":1})
            )
            .is_err()
        );
        assert!(
            serde_json::from_value::<Action>(
                json!({"kind":"petsay","body":"hi","tz":300,"lang":"en"})
            )
            .is_ok()
        );
        assert!(
            serde_json::from_value::<Action>(
                json!({"kind":"petorder","item":"food","meals":7,"rays":true,"tz":300})
            )
            .is_ok()
        );
        // An Orien takes Rays only: no ORN wallet or payment number, and no paid ORN order to check.
        assert!(
            serde_json::from_value::<Action>(
                json!({"kind":"petorder","item":"adopt","meals":3,"from":"a","seq":"7","tz":0})
            )
            .is_err()
        );
        assert!(serde_json::from_value::<Action>(json!({"kind":"petpaid","id":4})).is_err());
        assert!(serde_json::from_value::<Action>(json!({"kind":"announceread","upto":12})).is_ok());
        assert!(
            serde_json::from_value::<Action>(
                json!({"kind":"translate","chat":{"kind":"announcements"},"ids":[3],"lang":"es"})
            )
            .is_ok()
        );
        assert!(
            serde_json::from_value::<Action>(
                json!({"kind":"announce","body":"hi","pictures":["a"],"path":"me"})
            )
            .is_err()
        );
        // Shouts: fixed routes, nothing else goes along.
        assert!(serde_json::from_value::<Action>(json!({"kind":"shout"})).is_ok());
        assert!(serde_json::from_value::<Action>(json!({"kind":"shoutend"})).is_ok());
        assert!(serde_json::from_value::<Action>(json!({"kind":"shoutmessage","id":12})).is_ok());
        assert!(serde_json::from_value::<Action>(json!({"kind":"shoutmessage"})).is_err());
        assert!(serde_json::from_value::<Action>(json!({"kind":"shout","path":"me"})).is_err());
        assert!(serde_json::from_value::<Action>(json!({"kind":"shoutend","id":"../me"})).is_err());
    }
}
