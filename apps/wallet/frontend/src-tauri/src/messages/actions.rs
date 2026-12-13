use super::{
    Chat, Network, Result, check_session, decode, guard_words, media, name_part, still_current,
    validate,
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
    Wallet {},
    Link {
        url: String,
    },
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

fn units(s: &str) -> Result<u64> {
    s.parse::<u64>()
        .ok()
        .filter(|v| *v > 0 && *v <= i64::MAX as u64)
        .ok_or("invalid")
}

fn open_external(url: Option<&str>) -> Result<Value> {
    let mut open = std::process::Command::new("/usr/bin/open");
    if let Some(url) = url {
        let link = tauri::Url::parse(url).map_err(|_| "invalid")?;
        if url.len() > 2048
            || !matches!(link.scheme(), "http" | "https")
            || !link.username().is_empty()
            || link.password().is_some()
            || link.host_str().is_none()
        {
            return Err("invalid");
        }
        open.arg(link.as_str());
    } else {
        open.args(["-b", "network.orien.wallet"]);
    }
    if !open.status().map_err(|_| "unavailable")?.success() {
        return Err("unavailable");
    }
    Ok(json!({}))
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
            React { chat, id, emoji }
                if !emoji.is_empty()
                    && emoji.len() <= 96
                    && !emoji.chars().any(char::is_control) =>
            {
                guard_words(&emoji)?;
                post(
                    format!("{}/messages/{id}/react", chat.base()?),
                    json!({"emoji":emoji}),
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
                if matches!(chat, Chat::Room {} | Chat::Direct { .. })
                    && (1..=25).contains(&ids.len())
                    && lang.len() <= 10
                    && lang.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-') =>
            {
                decode(
                    self.request("POST", &format!("{}/translate", chat.base()?))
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
            Wheel {} => self.get("me/wheel"),
            Spin {} => post("me/wheel".into(), json!({})),
            Wallet {} => open_external(None),
            Link { url } => open_external(Some(&url)),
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
        let network = Network::new(&app)?;
        if !matches!(
            &action,
            Action::Wallet {}
                | Action::Link { .. }
                | Action::Post { .. }
                | Action::Profile { .. }
                | Action::Translate {
                    chat: Chat::Room {},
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
        assert!(open_external(Some("file:///tmp/example")).is_err());
    }
}
