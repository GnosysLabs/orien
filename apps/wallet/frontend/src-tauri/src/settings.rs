//! Explicit Settings commands. Session cookies and recovery words stay native.
use crate::{
    Result, check_session, device, linking,
    messages::{Network, decode, still_current},
};
use serde::Deserialize;
use serde_json::{Value, json};
use tauri::AppHandle;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Device {},
    Extension {
        browser: String,
    },
    Set {
        key: device::Key,
        on: bool,
    },
    Update {
        install: bool,
    },
    Pair {
        code: String,
    },
    PairSend {
        token: String,
    },
    PairCancel {},
    Email {
        email: String,
    },
    SignIn {
        email: String,
        code: String,
        name: String,
    },
    Referrals {},
    ApplyReferral {
        code: String,
        viewer: u64,
    },
    Report {
        report: Report,
    },
    Me {},
    SaveProfile {
        viewer: u64,
        profile: Profile,
    },
    Picture {
        viewer: u64,
        data: String,
        banner: bool,
    },
    RemoveBanner {
        viewer: u64,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    name: String,
    bio: String,
    telegram: String,
    x: String,
    discord: String,
    messages_from: String,
}

impl Profile {
    fn body(self) -> Result<Value> {
        let name = self.name.trim();
        let handle = |h: &str| short(h.trim(), 64) && !h.contains('\n');
        if !(3..=20).contains(&name.len())
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || !short(self.bio.trim(), 1000)
            || !handle(&self.telegram)
            || !handle(&self.x)
            || !handle(&self.discord)
            || !["everyone", "talked", "nobody"].contains(&self.messages_from.as_str())
        {
            return Err("invalid");
        }
        Ok(json!({
            "name": name,
            "bio": self.bio.trim(),
            "contact": {"telegram": self.telegram.trim(), "x": self.x.trim(), "discord": self.discord.trim()},
            "messages_from": self.messages_from,
        }))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    #[serde(rename = "where")]
    place_kind: String,
    what: String,
    place: Option<String>,
    email: Option<String>,
    app: App,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct App {
    version: String,
    system: String,
    window: String,
}

fn short(s: &str, max: usize) -> bool {
    s.chars().count() <= max && !s.chars().any(|c| c.is_control() && c != '\n')
}

impl Report {
    fn body(self) -> Result<Value> {
        let kinds = [
            "wallet",
            "send",
            "mining",
            "community",
            "messages",
            "explorer",
            "settings",
            "other",
        ];
        let what = self.what.trim();
        let place = self
            .place
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty());
        let email = self
            .email
            .as_deref()
            .map(str::trim)
            .filter(|e| !e.is_empty());
        if !kinds.contains(&self.place_kind.as_str())
            || what.is_empty()
            || !short(what, 2000)
            || (self.place_kind == "other" && place.is_none())
            || place.is_some_and(|p| !short(p, 100))
            || email.is_some_and(|e| {
                !short(e, 200) || !e.contains('@') || e.contains(char::is_whitespace)
            })
            || !short(&self.app.version, 40)
            || !short(&self.app.system, 80)
            || !short(&self.app.window, 20)
        {
            return Err("invalid");
        }
        let mut body = json!({
            "where": self.place_kind,
            "what": what,
            "app": {"version": self.app.version, "system": self.app.system, "window": self.app.window},
            "trail": [],
            "errors": [],
        });
        if let Some(place) = place {
            body["place"] = json!(place);
        }
        if let Some(email) = email {
            body["email"] = json!(email);
        }
        Ok(body)
    }
}

fn account(answer: Value) -> Result<Value> {
    let a = &answer["account"];
    if a["id"].as_u64().is_none() || a["name"].as_str().is_none() {
        return Err("unavailable");
    }
    Ok(
        json!({"id":a["id"],"name":a["name"],"bio":a["bio"],"contact":a["contact"],
        "messages_from":a["messages_from"],"picture":a["picture"],"banner":a["banner"]}),
    )
}

fn email_address(email: &str) -> Result<&str> {
    let email = email.trim();
    if !short(email, 254) || !email.contains('@') || email.contains(char::is_whitespace) {
        return Err("invalid");
    }
    Ok(email)
}

fn sign_in(
    app: &AppHandle,
    generation: u64,
    network: &Network,
    email: &str,
    code: &str,
    name: &str,
) -> Result<Value> {
    let email = email_address(email)?;
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) || !short(name, 20) {
        return Err("invalid");
    }
    let response = network
        .request("POST", "email/finish")
        .send_json(json!({"email":email,"code":code,"name":name.trim()}));
    let cookie = response.as_ref().ok().and_then(|r| {
        r.all("set-cookie").into_iter().find_map(|h| {
            h.split(';')
                .next()?
                .trim()
                .strip_prefix("orien_market=")
                .map(String::from)
        })
    });
    let result = decode(response, true)?;
    if result["needs_name"] == true {
        return Ok(json!({"needsName":true}));
    }
    let cookie = cookie
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("unconfirmed")?;
    account(result)?;
    device::patch(&device::root(app)?.join("board.json"), |obj| {
        still_current(app, generation, network)?;
        obj["cookie"] = json!(cookie);
        obj["email"] = json!(email);
        Ok(())
    })?;
    Ok(json!({"needsName":false}))
}

fn extension(browser: &str) -> Result<Value> {
    const STORE: &str =
        "https://chromewebstore.google.com/detail/orien-wallet/oogifphigefggbdlcomcohbjfbgomcmn";
    let (bundle, url) = match browser {
        "Chrome" => ("com.google.Chrome", STORE),
        "Edge" => ("com.microsoft.edgemac", STORE),
        "Brave" => ("com.brave.Browser", STORE),
        "Firefox" => (
            "org.mozilla.firefox",
            "https://addons.mozilla.org/firefox/addon/orien-wallet/",
        ),
        _ => return Err("invalid"),
    };
    if !std::process::Command::new("/usr/bin/open")
        .args(["-b", bundle, url])
        .status()
        .is_ok_and(|s| s.success())
    {
        return Err("browser");
    }
    Ok(Value::Null)
}

fn run(app: &AppHandle, generation: u64, request: Request) -> Result<Value> {
    use Request::*;
    check_session(app.clone(), generation)?;
    match request {
        Device {} => return device::read(app),
        Extension { browser } => return extension(&browser),
        Set { key, on } => return device::set(app, generation, key, on),
        Pair { code } => return linking::begin(app, generation, code),
        PairSend { token } => return linking::send(app, generation, token),
        PairCancel {} => {
            linking::invalidate();
            return Ok(Value::Null);
        }
        _ => (),
    }
    let network = Network::new(app)?;
    let answer = match request {
        Email { email } => {
            let email = email_address(&email)?;
            decode(
                network
                    .request("POST", "email/start")
                    .send_json(json!({"email":email})),
                true,
            )
        }
        SignIn { email, code, name } => {
            return sign_in(app, generation, &network, &email, &code, &name);
        }
        Referrals {} => {
            if !network.signed_in() {
                return Err("signed-out");
            }
            let viewer = network.get("me")?["account"]["id"]
                .as_u64()
                .ok_or("signed-out")?;
            let mut data = match network.request("GET", "me/referrals").call() {
                Err(ureq::Error::Status(404, _)) => json!({"active": false, "open": false}),
                response => decode(response, false)?,
            };
            data["viewer"] = json!(viewer);
            Ok(data)
        }
        ApplyReferral { code, viewer } => {
            if code.len() != 12 || !code.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("invalid");
            }
            network.require(Some(viewer))?;
            still_current(app, generation, &network)?;
            let mut data = decode(
                network
                    .request("POST", "me/referrals")
                    .send_json(json!({"code": code})),
                true,
            )?;
            data["viewer"] = json!(viewer);
            Ok(data)
        }
        Me {} => {
            if !network.signed_in() {
                return Err("signed-out");
            }
            account(network.get("me")?)
        }
        SaveProfile { profile, viewer } => {
            let body = profile.body()?;
            network.require(Some(viewer))?;
            still_current(app, generation, &network)?;
            account(decode(network.request("PUT", "me").send_json(body), true)?)
        }
        Picture {
            data,
            banner,
            viewer,
        } => {
            let bytes = crate::community::image_bytes(&data)?;
            network.require(Some(viewer))?;
            still_current(app, generation, &network)?;
            let what = if banner { "me/banner" } else { "me/picture" };
            account(decode(
                network.request("POST", what).send_bytes(&bytes),
                true,
            )?)
        }
        RemoveBanner { viewer } => {
            network.require(Some(viewer))?;
            still_current(app, generation, &network)?;
            account(decode(network.request("DELETE", "me/banner").call(), true)?)
        }
        Report { mut report } => {
            report.app.version = format!("Wallet {}", app.package_info().version);
            report.app.system = std::env::consts::OS.to_owned();
            decode(
                network
                    .request("POST", "app-reports")
                    .send_json(report.body()?),
                true,
            )
        }
        _ => Err("invalid"),
    };
    still_current(app, generation, &network)?;
    answer
}

#[tauri::command]
pub async fn settings_request(app: AppHandle, generation: u64, request: Request) -> Result<Value> {
    check_session(app.clone(), generation)?;
    let answer = if let Request::Update { install } = request {
        device::update(app.clone(), install, Some(generation)).await
    } else {
        let handle = app.clone();
        tauri::async_runtime::spawn_blocking(move || run(&handle, generation, request))
            .await
            .map_err(|_| "unavailable")?
    };
    check_session(app, generation)?;
    answer
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projects_account_without_private_fields() {
        let me = account(json!({"account":{"id": 12,"name":"night","wallet":"private","bio":"Hello","contact":{"x":"abc"}},"listings":[1]})).unwrap();
        assert_eq!(me["name"], "night");
        assert_eq!(me["contact"]["x"], "abc");
        assert!(me.get("wallet").is_none() && me.get("listings").is_none());
        assert!(account(json!({"account":null})).is_err());
    }
    #[test]
    fn requests_stay_narrow() {
        let ok = json!({"kind":"report","report":{"where":"wallet","what":"Broken","app":{"version":"2.0","system":"macOS","window":"1200×768"}}});
        let r: Request = serde_json::from_value(ok).unwrap();
        let Request::Report { report } = r else {
            panic!()
        };
        assert!(report.body().is_ok());
        let bad = json!({"kind":"report","report":{"where":"other","what":"x","app":{"version":"2","system":"m","window":"w"}}});
        let Request::Report { report } = serde_json::from_value(bad).unwrap() else {
            panic!()
        };
        assert!(report.body().is_err());
        assert!(serde_json::from_value::<Request>(json!({"kind":"referrals","path":"x"})).is_err());
    }
}
