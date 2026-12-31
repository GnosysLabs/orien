//! The desktop shares the native Network session with Messages. Only these
//! operations are exposed, never a general market API, local path or cookie.
use crate::{
    Result, check_session,
    messages::{Network, decode, name_part, still_current, validate_text},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{num::NonZeroU64 as Id, time::Duration};
use tauri::AppHandle;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Gif {
    id: String,
    url: String,
    preview: String,
    width: u32,
    height: u32,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Poll {
    options: Vec<String>,
    hours: u16,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Post {
    body: String,
    parent: Option<Id>,
    reply_to: Option<Id>,
    quote: Option<Id>,
    #[serde(default)]
    pictures: Vec<String>,
    gif: Option<Gif>,
    poll: Option<Poll>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    meme: Option<Meme>,
}

/// A meme from the meme maker. The Market puts the Oriens in it.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Meme {
    template: String,
    words: Vec<String>,
    lang: String,
    moods: Vec<Option<String>>,
    friend: Option<Id>,
    from: Option<Id>,
}

impl Meme {
    fn check(&self) -> Result<()> {
        let word = |s: &str| (1..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        if !word(&self.template)
            || !word(&self.lang)
            || self.words.len() > 8
            || self.moods.len() > 8
            || !self.moods.iter().flatten().all(|mood| word(mood))
        {
            return Err("invalid");
        }
        // Read together: a phrase must not slip through split over captions.
        validate_text(self.words.join("\n").trim(), 408)
    }
}

fn on_klipy(url: &str) -> bool {
    url.len() <= 500
        && url
            .strip_prefix("https://static")
            .and_then(|s| s.split_once('/'))
            .and_then(|(host, _)| host.strip_suffix(".klipy.com"))
            .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
}

impl Post {
    pub(crate) fn check(&self) -> Result<()> {
        let photos = !self.pictures.is_empty();
        if let Some(meme) = &self.meme {
            let alone = self.body.trim().is_empty() && !photos && self.gif.is_none() && self.poll.is_none();
            if !alone || self.parent.is_some() || self.reply_to.is_some() || self.quote.is_some() {
                return Err("invalid");
            }
            return meme.check();
        }
        if self.pictures.len() > 4
            || self.pictures.iter().any(|s| {
                s.is_empty()
                    || s.len() > 100
                    || !s
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
            })
            || (photos && self.gif.is_some())
            || (self.poll.is_some() && (photos || self.gif.is_some() || self.parent.is_some()))
            || (self.quote.is_some() && self.parent.is_some())
            || (self.reply_to.is_some() && self.parent.is_none())
        {
            return Err("invalid");
        }
        if let Some(g) = &self.gif {
            if !on_klipy(&g.url)
                || !on_klipy(&g.preview)
                || g.id.len() > 40
                || g.id.is_empty()
                || !(1..=4000).contains(&g.width)
                || !(1..=4000).contains(&g.height)
            {
                return Err("invalid");
            }
        }
        let mut words = self.body.trim().to_string();
        if !words.is_empty() || self.quote.is_some() || (!photos && self.gif.is_none()) {
            validate_text(&words, 500)?;
        }
        if let Some(poll) = &self.poll {
            if !matches!(poll.hours, 24 | 72 | 168) || !(2..=4).contains(&poll.options.len()) {
                return Err("invalid");
            }
            for answer in &poll.options {
                if answer.trim().is_empty() || answer.chars().count() > 25 {
                    return Err("invalid");
                }
                words.push('\n');
                words.push_str(answer);
            }
            // Also catch a phrase split across the body and poll choices.
            validate_text(&words, 604)?;
        }
        Ok(())
    }
}

#[cfg(feature = "live")]
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StampDesign {
    picture: String,
    shape: String,
    ink: String,
    country: String,
    motto: String,
}

#[cfg(feature = "live")]
#[derive(Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum StampChange {
    Send {
        to: Id,
        design: StampDesign,
        note: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        publish: Option<bool>,
    },
    Accept {
        id: Id,
        design: StampDesign,
        note: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        publish: Option<bool>,
    },
    Decline { id: Id },
    Cancel { id: Id },
    Preference { enabled: bool },
    SavedSeal { existing: bool },
    Viewed { stamp: String },
    SaveDesign {
        design: StampDesign,
        revision: u64,
        existing: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        publish: Option<bool>,
    },
    Cover { cover: String, revision: u64 },
    NightShift { district: u32, ticket: String },
}

#[cfg(feature = "live")]
impl StampChange {
    fn check(&self) -> Result<()> {
        if let Self::NightShift { ticket, .. } = self {
            if ticket.len() != 64 || !ticket.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("invalid");
            }
        }
        let (design, note): (&StampDesign, &str) = match self {
            Self::Send { design, note, .. } | Self::Accept { design, note, .. } => (design, note),
            Self::SaveDesign { design, .. } => (design, ""),
            Self::Viewed { stamp } if stamp.is_empty() || stamp.len() > 32 || !stamp.bytes().all(|b| b.is_ascii_lowercase()) => return Err("invalid"),
            Self::Cover { cover, .. } if !matches!(cover.as_str(), "Midnight" | "Bordeaux" | "Evergreen" | "Onyx") => return Err("invalid"),
            _ => return Ok(()),
        };
        if design.country.len() > 2 || design.picture.len() > 20
            || design.shape.len() > 16 || design.ink.len() > 16
            || design.motto.encode_utf16().count() > 24 || note.encode_utf16().count() > 100
        {
            return Err("invalid");
        }
        let words = format!("{}\n{}", design.motto, note);
        if !words.trim().is_empty() {
            validate_text(words.trim(), 125)?;
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    #[cfg(feature = "live")]
    Passport { change: Option<StampChange> },
    #[cfg(feature = "live")]
    StampInbox {},
    Board {},
    Nexus {
        markets: bool,
        news: bool,
        cities: Vec<String>,
        directory: bool,
    },
    #[cfg(desktop)]
    NexusYoutube { channel: String },
    #[cfg(desktop)]
    NexusRead { source: crate::nexus_tools::Source },
    NexusArticles {},
    NexusBoard {},
    NexusSave {
        revision: u32,
        board: Value,
    },
    NexusAlert {
        symbol: String,
        above: bool,
        usd: f64,
    },
    Feed {
        only: String,
        before: Option<Id>,
        tag: Option<String>,
        about: Option<String>,
        /// For you: when its ranking was taken, in Unix seconds.
        at: Option<u64>,
        /// For you: how many of its rows are already loaded.
        skip: Option<u32>,
        /// For you: this visit's number, so no two visits read the same.
        mix: Option<u32>,
    },
    Thread {
        id: Id,
    },
    Tags {},
    Suggested {},
    Validators {},
    Search {
        term: String,
    },
    Members {
        term: String,
    },
    Profile {
        name: String,
    },
    Social {
        id: Id,
    },
    List {
        id: Id,
        which: String,
    },
    Blocked {},
    Notices {},
    Seen {},
    /// Community posts that were on screen.
    Saw {
        ids: Vec<Id>,
    },
    Rays {},
    Shop {},
    /// What someone already owns, while picking a gift for them.
    GiftFor {
        id: Id,
    },
    Buy {
        item: String,
        to: Option<Id>,
    },
    /// Spotlighting one of your posts on top of People: the price, the
    /// spots open and yours, then paying Rays for 1 to 3 hours.
    Spotlight {},
    /// Whose Oriens can be in a meme of yours.
    Troupe {},
    SpotlightBuy {
        post: Id,
        hours: u8,
    },
    Wear {
        slot: String,
        item: Option<String>,
    },
    Preference {},
    Translate {
        lang: String,
        ids: Vec<Id>,
    },
    SetTranslation {
        on: bool,
    },
    Gifs {
        term: String,
        page: u32,
    },
    Upload {
        data: String,
    },
    Publish {
        post: Post,
    },
    Delete {
        id: Id,
    },
    Vote {
        id: Id,
        option: u8,
    },
    React {
        id: Id,
        emoji: String,
        /// A super reaction: costs Rays and plays a burst for everyone.
        #[serde(default, rename = "super")]
        boost: bool,
    },
    Repost {
        id: Id,
    },
    Share {
        id: Id,
        body: String,
    },
    Follow {
        id: Id,
        on: bool,
    },
    Block {
        id: Id,
        block: bool,
    },
    Report {
        id: Id,
        target: String,
        reason: String,
    },
    Tip {
        id: Id,
        from: String,
        seq: u64,
    },
    CollectableCatalog { review: Option<bool> },
    /// The collectables of one collection: owners and prices.
    Collectables {
        collection: String,
    },
    /// The owner prices one (ORN's smallest units), or takes it off sale with none.
    CollectablePrice {
        collection: String,
        n: u32,
        orn: Option<u64>,
    },
    /// Shows one of your collectables on your profile, or none.
    CollectableFeature {
        collection: Option<String>,
        n: Option<u32>,
    },
    /// A buyer's hold: nobody else can buy it for a few minutes. The Market answers with the
    /// price and the wallet to pay.
    CollectableHold {
        collection: String,
        n: u32,
    },
    /// Names an already confirmed payment for the item. No signing here.
    CollectableBuy {
        collection: String,
        n: u32,
        from: String,
        seq: u64,
    },
    Open {
        url: String,
    },
    /// Mining crews: your crew, the public list, what an invite link opens,
    /// and the changes a member or captain makes.
    Crew {},
    Crews {
        term: String,
    },
    CrewInvite {
        code: String,
    },
    CrewStart {
        name: String,
        motto: String,
        emblem: String,
        #[serde(default)]
        colour: Option<String>,
        public: bool,
    },
    CrewJoin {
        code: Option<String>,
        crew: Option<String>,
    },
    CrewEdit {
        name: Option<String>,
        motto: Option<String>,
        emblem: Option<String>,
        public: Option<bool>,
        tag: Option<String>,
        colour: Option<String>,
    },
    CrewLeave {},
    CrewMember {
        id: Id,
        remove: bool,
        captain: Option<bool>,
    },
    SignOut {},
}

/// An invite code: 8 hex characters.
fn crew_code(code: &str) -> bool {
    code.len() == 8 && code.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A crew's address part, an emblem or a colour: plain lowercase words.
fn crew_word(word: &str) -> bool {
    !word.is_empty() && word.len() <= 40 && word.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// A crew's name, motto or tag, checked again by the Market.
fn crew_text(text: &str, limit: usize) -> Result<()> {
    if text.is_empty() { Ok(()) } else { validate_text(text, limit) }
}

fn shop_item(id: &str) -> bool {
    (1..=40).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn feed_path(
    only: &str,
    before: Option<Id>,
    tag: Option<String>,
    about: Option<String>,
    at: Option<u64>,
    skip: Option<u32>,
    mix: Option<u32>,
) -> Result<String> {
    if !matches!(only, "foryou" | "people" | "network" | "following") {
        return Err("invalid");
    }
    let mut path = format!("community/feed?only={only}&kinds=swap,supply,validator,repost");
    if let Some(id) = before {
        path.push_str(&format!("&before={id}"));
    }
    if let Some(at) = at {
        if at == 0 || at > 1 << 40 {
            return Err("invalid");
        }
        path.push_str(&format!("&at={at}"));
    }
    if let Some(skip) = skip {
        if skip > 100_000 {
            return Err("invalid");
        }
        path.push_str(&format!("&skip={skip}"));
    }
    if let Some(mix) = mix {
        path.push_str(&format!("&mix={mix}"));
    }
    if let Some(tag) = tag {
        if tag.is_empty()
            || tag.len() > 30
            || !tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err("invalid");
        }
        path.push_str(&format!("&tag={tag}"));
    }
    if let Some(name) = about {
        if !name_part(&name) {
            return Err("invalid");
        }
        path.push_str(&format!("&about={name}"));
    }
    Ok(path)
}

// Ends the Network session for this Mac. Like 1.x, tell the server, then forget the
// cookie. The cookie lives in the 1.x profile, so the 1.x wallet is signed out too.
fn sign_out(app: &AppHandle, network: &Network) -> Result<Value> {
    if !network.signed_in() {
        return Ok(Value::Null);
    }
    let _ = network.request("POST", "signout").send_json(json!({}));
    crate::device::patch(&crate::device::root(app)?.join("board.json"), |saved| {
        network.check_login(app)?;
        saved["cookie"] = Value::Null;
        Ok(())
    })?;
    Ok(Value::Null)
}

fn web_target(url: &str) -> Result<tauri::Url> {
    if url.len() > 2048 || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("invalid");
    }
    let target = tauri::Url::parse(url).map_err(|_| "invalid")?;
    if !matches!(target.scheme(), "https" | "http")
        || target.host().is_none()
        || !target.username().is_empty()
        || target.password().is_some()
    {
        return Err("invalid");
    }
    Ok(target)
}

pub(crate) fn open_link(url: &str) -> Result<Value> {
    let target = web_target(url)?;
    tauri_plugin_opener::open_url(target.as_str(), None::<&str>)
        .map(|()| Value::Null)
        .map_err(|_| "unavailable")
}

pub(crate) fn image_bytes(data: &str) -> Result<Vec<u8>> {
    crate::image_export::decode(data).map(|(_, bytes)| bytes)
}

// KLIPY requires device-side search. Never send it the Orien session or
// return the provider key to the webview.
fn gifs(network: &Network, term: &str, page: u32) -> Result<Value> {
    if page == 0 || term.len() > 500 {
        return Err("invalid");
    }
    if !term.is_empty() {
        validate_text(term, 100)?;
    }
    let auth = network.get("community/gifs/key")?;
    let key = auth["key"]
        .as_str()
        .filter(|key| {
            !key.is_empty()
                && key
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        })
        .ok_or("unavailable")?;
    let action = if term.is_empty() {
        "trending"
    } else {
        "search"
    };
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(15))
        .build();
    let mut req = agent
        .get(&format!("https://api.klipy.com/api/v1/{key}/gifs/{action}"))
        .query("page", &page.to_string())
        .query("per_page", "24")
        .query("customer_id", auth["customer_id"].as_str().unwrap_or(""))
        .query("content_filter", "high");
    if !term.is_empty() {
        req = req.query("q", term);
    }
    let result = req.call().map_err(|e| match e {
        ureq::Error::Status(429, _) => "slow-down",
        _ => "unavailable",
    })?;
    let answer = decode(Ok(result), false)?;
    let data = &answer["data"];
    let gifs: Vec<Value> = data["data"].as_array().ok_or("unavailable")?.iter().filter_map(|item| {
        let pick = |size: &str| ["webp", "gif"].iter().map(|f| &item["file"][size][*f])
            .find(|f| f["url"].as_str().is_some_and(on_klipy));
        let file = pick("md").or_else(|| pick("hd"))?;
        let preview = pick("sm").unwrap_or(file);
        let id = item["id"].as_u64().map(|n| n.to_string()).or_else(|| item["id"].as_str().or_else(|| item["slug"].as_str()).map(str::to_owned))?;
        Some(json!({"id":id,"url":file["url"],"preview":preview["url"],"width":file["width"],"height":file["height"]}))
    }).collect();
    let more = data["has_next"]
        .as_bool()
        .or_else(|| answer["has_next"].as_bool())
        .unwrap_or(gifs.len() >= 24);
    Ok(json!({"gifs":gifs, "next":if more { page.checked_add(1) } else { None }}))
}

impl Request {
    pub(crate) fn run(
        self,
        app: &AppHandle,
        generation: u64,
        viewer: Option<u64>,
        network: &Network,
    ) -> Result<Value> {
        use Request::*;
        match self {
            #[cfg(feature = "live")]
            Passport { .. } | StampInbox {} if viewer.is_none() => return Err("signed-out"),
            Board {} => return network.get("community/board"),
            NexusArticles {} => return network.get("articles"),
            Nexus {
                markets,
                news,
                cities,
                directory,
            } => {
                if cities.len() > 2 || cities.iter().any(|name| name.len() > 64) {
                    return Err("invalid");
                }
                let path = format!("nexus?markets={markets}&news={news}&directory={directory}");
                let mut req = network.request("GET", &path);
                for (key, name) in ["first", "second"].iter().zip(cities) {
                    req = req.query(key, &name);
                }
                return decode(req.call(), false);
            }
            NexusAlert { symbol, above, usd } => {
                if symbol.is_empty()
                    || symbol.len() > 24
                    || !symbol.chars().all(|c| c.is_alphanumeric() || c == '-')
                    || !usd.is_finite()
                    || usd <= 0.
                {
                    return Err("invalid");
                }
                let direction = if above { "above" } else { "below" };
                crate::alerts::tell(
                    app,
                    &format!("Nexus · {symbol} went {direction} ${usd} USD"),
                );
                return Ok(Value::Null);
            }
            SignOut {} => return sign_out(app, network),
            _ => {}
        }
        // Do not allow a stale unlocked page to act as a different 1.x user.
        if viewer.is_some()
            || matches!(
                self,
                Blocked {}
                    | Notices {}
                    | Rays {}
                    | NexusBoard {}
                    | NexusSave { .. }
                    | Shop {}
                    | GiftFor { .. }
                    | Spotlight {}
                    | Troupe {}
                    | Collectables { .. }
                    | CollectablePrice { .. }
                    | CollectableFeature { .. }
                    | CollectableHold { .. }
                    | CollectableBuy { .. }
                    | Preference {}
                    | Gifs { .. }
                    | Crew {}
            )
        {
            network.require(viewer)?;
            still_current(app, generation, network)?;
        }
        let (method, path, body) = match self {
            Feed {
                only,
                before,
                tag,
                about,
                at,
                skip,
                mix,
            } => return network.get(&feed_path(&only, before, tag, about, at, skip, mix)?),
            Thread { id } => return network.get(&format!("community/posts/{id}")),
            Tags {} => return network.get("community/tags"),
            Suggested {} => return network.get("community/suggested"),
            Validators {} => return network.get("validators"),
            Search { ref term } | Members { ref term } => {
                validate_text(term, 100)?;
                let path = if matches!(self, Members { .. }) {
                    "community/members"
                } else {
                    "community/search"
                };
                return decode(network.request("GET", path).query("q", term).call(), false);
            }
            Profile { name } if name_part(&name) => return network.get(&format!("users/{name}")),
            Social { id } => return network.get(&format!("community/people/{id}")),
            List { id, which } if matches!(which.as_str(), "followers" | "following") => {
                return network.get(&format!("community/people/{id}/{which}"));
            }
            #[cfg(feature = "live")]
            Passport { change: None } => return network.get("community/passport"),
            #[cfg(feature = "live")]
            StampInbox {} => return network.get("community/passport/incoming"),
            #[cfg(feature = "live")]
            Passport { change: Some(change) } => {
                change.check()?;
                ("POST", "community/passport".into(), json!(change))
            }
            Blocked {} => return network.get("me/blocked"),
            Notices {} => return network.get("notices?room=1&reacts=1&mentions=1&social=1&videos=1&trades=1&stakes=1"),
            Rays {} => return network.get("me/rays"),
            NexusBoard {} => return network.get("me/nexus?layout=2"),
            NexusSave { revision, board }
                if board.is_object() && board.to_string().len() <= 7800 =>
            {
                (
                    "POST",
                    "me/nexus?layout=2".into(),
                    json!({"revision": revision, "board": board}),
                )
            }
            Shop {} => return network.get("me/shop"),
            CollectableCatalog { review } => {
                if let (Some(true), Some(account)) = (review, viewer) {
                    return network.get(&format!("collectables/catalog?review={account}"));
                }
                return network.get("collectables/catalog");
            }
            Collectables { collection } if crew_word(&collection) => return network.get(&format!("collectables/{collection}")),
            GiftFor { id } => return network.get(&format!("me/shop/gift/{id}")),
            Spotlight {} => return network.get("me/spotlight"),
            Troupe {} => return network.get("community/memes/troupe"),
            Preference {} => return network.get("translation"),
            Translate { lang, ids }
                if !ids.is_empty()
                    && ids.len() <= 40
                    && lang.len() <= 10
                    && lang.bytes().all(|c| c.is_ascii_alphabetic() || c == b'-') =>
            {
                return decode(
                    network
                        .request("POST", "community/translate")
                        .send_json(json!({"lang":lang,"ids":ids})),
                    false,
                );
            }
            Gifs { term, page } => return gifs(network, &term, page),
            Crew {} => return network.get("me/crew"),
            Crews { ref term } if term.chars().count() <= 40 && !term.chars().any(char::is_control) => {
                return decode(network.request("GET", "crews").query("q", term).call(), false);
            }
            CrewInvite { code } if crew_code(&code) => return network.get(&format!("crews/invite/{code}")),
            _ if viewer.is_none() => return Err("signed-out"),
            Seen {} => ("POST", "notices/seen".into(), json!({})),
            Saw { ids } if (1..=200).contains(&ids.len()) => ("POST", "community/seen".into(), json!({"posts":ids})),
            CollectablePrice { collection, n, orn } if crew_word(&collection) && (1..=999).contains(&n) => {
                ("POST", format!("collectables/{collection}/{n}/price"), json!({"orn":orn}))
            }
            CollectableFeature { collection, n }
                if collection.as_deref().is_none_or(crew_word) && n.is_none_or(|n| (1..=999).contains(&n)) =>
            {
                ("POST", "collectables/feature".into(), json!({"collection":collection,"n":n}))
            }
            CollectableHold { collection, n } if crew_word(&collection) && (1..=999).contains(&n) => {
                ("POST", format!("collectables/{collection}/{n}/hold"), json!({}))
            }
            CollectableBuy { collection, n, from, seq }
                if crew_word(&collection)
                    && (1..=999).contains(&n)
                    && from.len() == 64
                    && from.bytes().all(|c| c.is_ascii_hexdigit()) =>
            {
                ("POST", format!("collectables/{collection}/{n}/buy"), json!({"from":from,"seq":seq}))
            }
            // Only shop item ids and slots, never art or prices: the server prices everything.
            Buy { item, to } if shop_item(&item) => {
                ("POST", "me/shop/buy".into(), json!({"item":item,"to":to}))
            }
            // Only the post and how long: the Market prices it and checks the post is yours.
            SpotlightBuy { post, hours } if (1..=3).contains(&hours) => {
                ("POST", "me/spotlight".into(), json!({"post":post,"hours":hours}))
            }
            CrewStart { name, motto, emblem, colour, public } if crew_word(&emblem) && colour.as_deref().is_none_or(crew_word) => {
                validate_text(&name, 24)?;
                crew_text(&motto, 80)?;
                ("POST", "crews".into(), json!({"name":name,"motto":motto,"emblem":emblem,"colour":colour,"public":public}))
            }
            CrewJoin { code, crew }
                if code.as_deref().is_none_or(crew_code) && crew.as_deref().is_none_or(crew_word) && (code.is_some() || crew.is_some()) =>
            {
                ("POST", "crews/join".into(), json!({"code":code,"crew":crew}))
            }
            CrewEdit { name, motto, emblem, public, tag, colour }
                if emblem.as_deref().is_none_or(crew_word) && colour.as_deref().is_none_or(crew_word) =>
            {
                if let Some(name) = &name {
                    validate_text(name, 24)?;
                }
                crew_text(motto.as_deref().unwrap_or(""), 80)?;
                crew_text(tag.as_deref().unwrap_or(""), 4)?;
                (
                    "PUT",
                    "me/crew".into(),
                    json!({"name":name,"motto":motto,"emblem":emblem,"public":public,"tag":tag,"colour":colour}),
                )
            }
            CrewLeave {} => ("POST", "me/crew/leave".into(), json!({})),
            CrewMember { id, remove: true, .. } => ("DELETE", format!("me/crew/members/{id}"), Value::Null),
            CrewMember { id, captain: Some(captain), .. } => ("PUT", format!("me/crew/members/{id}"), json!({"captain":captain})),
            Wear { slot, item }
                if matches!(
                    slot.as_str(),
                    "name" | "font" | "size" | "frame" | "bubble" | "emblem" | "effect"
                        // What your Orien wears.
                        | "hat" | "face" | "neck" | "back" | "aura"
                        // Your lucky wheel's and red envelopes' skins.
                        | "wheel" | "envelope"
                ) && item.as_deref().is_none_or(shop_item) =>
            {
                (
                    "POST",
                    "me/shop/wear".into(),
                    json!({"slot":slot,"item":item}),
                )
            }
            SetTranslation { on } => ("POST", "translation".into(), json!({"on":on})),
            Upload { data } => {
                let bytes = image_bytes(&data)?;
                still_current(app, generation, network)?;
                return decode(
                    network
                        .request("POST", "community/pictures")
                        .send_bytes(&bytes),
                    true,
                );
            }
            Publish { post } => {
                post.check()?;
                ("POST", "community/posts".into(), json!(post))
            }
            Delete { id } => ("DELETE", format!("community/posts/{id}"), Value::Null),
            Vote { id, option } if option < 4 => (
                "POST",
                format!("community/posts/{id}/vote"),
                json!({"option":option}),
            ),
            React { id, emoji, boost }
                if !emoji.is_empty() && emoji.len() <= 64 && !emoji.is_ascii() =>
            {
                (
                    "POST",
                    format!("community/posts/{id}/react"),
                    if boost {
                        json!({"emoji":emoji,"super":true})
                    } else {
                        json!({"emoji":emoji})
                    },
                )
            }
            Repost { id } => ("POST", format!("community/posts/{id}/repost"), json!({})),
            Share { id, body } => {
                if !body.is_empty() {
                    validate_text(&body, 500)?;
                }
                (
                    "POST",
                    "room/messages".into(),
                    json!({"post":id,"body":body}),
                )
            }
            Follow { id, on } => (
                if on { "POST" } else { "DELETE" },
                format!("community/people/{id}/follow"),
                json!({}),
            ),
            Block { id, block } => (
                "POST",
                format!("accounts/{id}/block"),
                json!({"block":block}),
            ),
            Report { id, target, reason }
                if matches!(target.as_str(), "account" | "post")
                    && reason.chars().count() <= 1000 =>
            {
                validate_text(reason.trim(), 1000)?;
                (
                    "POST",
                    "reports".into(),
                    json!({"kind":target,"id":id,"reason":reason}),
                )
            }
            // Only attribute an already confirmed payment. No signing here.
            Tip { id, from, seq }
                if from.len() == 64 && from.bytes().all(|c| c.is_ascii_hexdigit()) =>
            {
                (
                    "POST",
                    format!("community/posts/{id}/tips"),
                    json!({"from":from,"seq":seq}),
                )
            }
            _ => return Err("invalid"),
        };
        still_current(app, generation, network)?;
        let request = network.request(method, &path);
        let response = if method == "DELETE" {
            request.call()
        } else {
            request.send_json(body)
        };
        decode(response, true)
    }
}

#[tauri::command]
pub async fn collection_preview(
    app: AppHandle,
    generation: u64,
    asset: crate::draft_media::DraftMedia,
) -> Result<tauri::ipc::Response> {
    tauri::async_runtime::spawn_blocking(move || {
        check_session(app.clone(), generation)?;
        let cookie = crate::messages::login(&app)?.ok_or("signed-out")?;
        let response = asset.read(&cookie)?;
        check_session(app.clone(), generation)?;
        if crate::messages::login(&app)?.as_ref() != Some(&cookie) {
            return Err("account-changed");
        }
        Ok(response)
    }).await.map_err(|_| "unavailable")?
}

#[tauri::command]
pub async fn community_request(
    app: AppHandle,
    generation: u64,
    viewer: Option<u64>,
    request: Request,
) -> Result<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        check_session(app.clone(), generation)?;
        // Browser links are local actions, even when the social profile is unavailable.
        if let Request::Open { url } = request {
            return open_link(&url);
        }
        #[cfg(desktop)]
        if let Request::NexusYoutube { channel } = request {
            let feed = crate::youtube::uploads(&channel)?;
            check_session(app, generation)?;
            return Ok(feed);
        }
        #[cfg(desktop)]
        if let Request::NexusRead { source } = request {
            let result = source.read()?;
            check_session(app, generation)?;
            return Ok(result);
        }
        let network = Network::new(&app)?;
        // Signing out changes the saved session on purpose.
        let sign_out = matches!(request, Request::SignOut {});
        let answer = request.run(&app, generation, viewer, &network);
        if !sign_out {
            still_current(&app, generation, &network)?;
        }
        answer
    })
    .await
    .map_err(|_| "unavailable")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "live")]
    #[test]
    fn passport_native_requests_preserve_the_wire_format() {
        let parse = |value| serde_json::from_value::<Request>(value).unwrap();
        assert!(matches!(parse(json!({"kind":"passport"})), Request::Passport { change: None }));
        assert!(matches!(parse(json!({"kind":"stamp_inbox"})), Request::StampInbox {}));
        let design = json!({"picture":"Rabbit","shape":"Arch","ink":"Plum","country":"CA","motto":"Hello"});
        for body in [
            json!({"action":"save_design","design":design,"revision":0,"existing":false}),
            json!({"action":"save_design","design":design,"revision":1,"existing":true,"publish":true}),
            json!({"action":"saved_seal","existing":true}),
            json!({"action":"cover","cover":"Evergreen","revision":1}),
            json!({"action":"send","publish":true,"to":1,"note":"Hi","design":design}),
            json!({"action":"accept","publish":true,"id":1,"note":"Welcome","design":design}),
            json!({"action":"decline","id":1}),
            json!({"action":"cancel","id":1}),
            json!({"action":"preference","enabled":false}),
            json!({"action":"night_shift","district":1,"ticket":"a".repeat(64)}),
            json!({"action":"viewed","stamp":"dedication"}),
        ] {
            let Request::Passport { change: Some(change) } = parse(json!({"kind":"passport","change":body}))
            else { panic!("missing change") };
            change.check().unwrap();
            assert_eq!(json!(change), body);
        }
    }

    #[test]
    fn routes_and_uploads_stay_scoped() {
        assert_eq!(
            feed_path(
                "people",
                Id::new(123),
                Some("new_tag".into()),
                Some("alice".into()),
                None,
                None,
                None
            )
            .unwrap(),
            "community/feed?only=people&kinds=swap,supply,validator,repost&before=123&tag=new_tag&about=alice"
        );
        assert_eq!(
            feed_path("foryou", None, None, None, Some(1_700_000_000), Some(20), Some(7)).unwrap(),
            "community/feed?only=foryou&kinds=swap,supply,validator,repost&at=1700000000&skip=20&mix=7"
        );
        assert!(feed_path("people", None, Some("x&only=network".into()), None, None, None, None).is_err());
        assert!(feed_path("network", None, None, Some("../me".into()), None, None, None).is_err());
        assert!(feed_path("forme", None, None, None, None, None, None).is_err());
        assert!(
            serde_json::from_value::<Request>(json!({"kind":"feed","only":"foryou","skip":"1&x=2"}))
                .is_err()
        );
        assert!(serde_json::from_value::<Request>(json!({"kind":"delete","id":0})).is_err());
        assert!(
            serde_json::from_value::<Request>(json!({"kind":"feed","only":"people","path":"me"}))
                .is_err()
        );
        assert!(shop_item("frame-eclipse") && !shop_item("../me") && !shop_item(""));
        // The shop is paid in Rays only: there is no ORN order to make.
        assert!(serde_json::from_value::<Request>(json!({"kind":"shop_paid","id":1})).is_err());
        assert!(serde_json::from_value::<Request>(json!({"kind":"gift_for","id":0})).is_err());
        assert!(
            serde_json::from_value::<Request>(json!({"kind":"gift_for","id":"../me"})).is_err()
        );
        assert!(serde_json::from_value::<Request>(json!({"kind":"cash_out","rays":-5})).is_err());
        assert!(serde_json::from_value::<Request>(json!({"kind":"spotlight"})).is_ok());
        assert!(
            serde_json::from_value::<Request>(json!({"kind":"spotlight_buy","post":7,"hours":1})).is_ok()
        );
        assert!(
            serde_json::from_value::<Request>(json!({"kind":"spotlight_buy","post":0,"hours":1})).is_err()
        );
        assert!(
            serde_json::from_value::<Request>(json!({"kind":"spotlight_buy","post":7,"hours":-1})).is_err()
        );
        assert!(
            serde_json::from_value::<Request>(json!({"kind":"spotlight_buy","post":7,"hours":1,"rays":0}))
                .is_err()
        );
        assert!(on_klipy("https://static2.klipy.com/g.gif"));
        assert!(!on_klipy("https://static.klipy.com.other.com/g.gif"));
        assert!(image_bytes("file:///tmp/example").is_err());
        assert!(image_bytes("data:image/jpeg;base64,YWJj").is_err());
        assert!(web_target("https://orien.network/developers/validators/").is_ok());
        assert!(web_target("https://validator.example/").is_ok());
        assert!(web_target("https://user@validator.example/").is_err());
        assert!(web_target("file:///tmp/example").is_err());
    }

    #[test]
    fn post_guards_apply_to_replies_and_poll_text() {
        let check = |v| serde_json::from_value::<Post>(v).unwrap().check();
        assert!(check(json!({"body":"", "pictures":["a.jpg"],"parent":42})).is_ok());
        assert!(check(json!({"body":"", "quote":2})).is_err());
        assert!(
            check(json!({"body":"text","parent":42,"poll":{"options":["a","b"],"hours":24}}))
                .is_err()
        );
        assert_eq!(
            check(
                json!({"body":"abandon ".repeat(10),"poll":{"options":["abandon","abandon"],"hours":24}})
            ),
            Err("recovery")
        );
        let meme = |words: Value| json!({"body":"","meme":{"template":"the-talk","words":words,"lang":"zh-TW","moods":[null,"sad"]}});
        assert!(check(meme(json!(["One fan", ""]))).is_ok());
        assert!(check(meme(json!(["", ""]))).is_err());
        assert_eq!(check(meme(json!(["abandon ".repeat(6), "abandon ".repeat(6)]))), Err("recovery"));
        let mut both = meme(json!(["One fan", ""]));
        both["parent"] = json!(42);
        assert!(check(both).is_err());
    }
}
