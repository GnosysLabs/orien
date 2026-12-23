//! OrienTube, for an AI: the person's own videos, uploading one from this
//! computer and changing it.
//!
//! The Market makes the video and a ticket for it, and the file goes straight
//! from here to Bunny Stream, as from the OrienTube page (upload.ts): in
//! pieces, with TUS, picking up where Bunny says it got to. That takes
//! minutes, so it runs on after the AI has its answer, and `my_videos` tells
//! how far it is.
use super::*;
use std::{
    io::{Seek, SeekFrom},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
use tauri::Url;

/// A post whose last line is this and a video's id shows the video (share.ts).
pub(super) const LINK: &str = "https://orien.network/community/?video=";
/// The languages the Market makes subtitles in.
pub(super) const LANGUAGES: [&str; 15] = ["en", "es", "zh", "zh-TW", "ja", "ko", "pt", "fr", "de", "id", "tr", "hi", "vi", "ru", "nl"];
/// The largest video, as the page has it, but for accounts without limits.
const MAX_VIDEO: u64 = 1 << 30;
/// The largest thumbnail: the Market takes 4 MB with the words, as base64.
const MAX_THUMBNAIL: u64 = 3_000_000;
/// How long a thumbnail waits for its video. A video the Market can't check
/// goes to a moderator after half an hour.
const THUMBNAIL_WAIT: Duration = Duration::from_secs(45 * 60);
const STOPPED: &str = "The upload was stopped in the wallet.";

/// A video's id, as Bunny makes them.
pub(super) fn guid(id: &str) -> bool {
    id.len() == 36 && id.bytes().enumerate().all(|(i, b)| if matches!(i, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_hexdigit() })
}

// ---- The person's videos ----

/// The person's own videos, all or the one called `id`.
fn own(member: &Member, me: &Me, id: Option<&str>) -> Result<Value> {
    let ask = match id {
        Some(id) => json!({"viewer":me.id,"id":id}),
        None => json!({"viewer":me.id,"mine":true}),
    };
    let answer = tube(&member.call.app, "feed", ask)?;
    if answer["configured"] != true {
        return Err("OrienTube isn't open right now.".into());
    }
    Ok(answer)
}

pub(super) fn mine(member: &Member) -> Result<Value> {
    let answer = own(member, &member.me()?, None)?;
    let videos = answer["videos"].as_array().ok_or_else(|| said("unavailable"))?;
    let uploads = lock(&UPLOADS);
    let shown: Vec<Value> = videos.iter().filter(|video| video["mine"] == true).take(PAGE)
        .map(|video| shape(video, uploads.iter().find(|upload| video["id"] == upload.id.as_str()), now())).collect();
    let mut out = json!({"videos":shown});
    if let Some(total) = answer["total"].as_u64().filter(|total| *total > PAGE as u64) {
        out["note"] = json!(format!("The newest {PAGE} of {total}."));
    }
    Ok(out)
}

/// A video with what an AI needs, and how its upload from here is going.
fn shape(video: &Value, upload: Option<&Upload>, now: u64) -> Value {
    let mut out = json!({"id":video["id"],"title":video["title"],"age":age(&video["created"], now),"views":video["views"]});
    let (state, why) = match video["state"].as_str().unwrap_or("") {
        "ready" => ("ready", None),
        "held" if video["takenDown"] == true => {
            let why = video["held"].as_str().filter(|why| !why.is_empty()).map(|why| format!(": {}", cut(why, 300)));
            ("held", Some(format!("A moderator took it down{}", why.unwrap_or_else(|| ".".into()))))
        }
        "held" => ("held", Some("A moderator is checking it. Nobody else can watch it yet.".into())),
        "failed" => ("failed", Some("The video didn't arrive whole, or couldn't be read. Upload it again.".into())),
        _ => match upload {
            Some(Upload { stage: Stage::Sending(percent), .. }) => {
                out["progress"] = json!(percent);
                ("uploading", None)
            }
            Some(Upload { stage: Stage::Stopped(why), .. }) => ("stopped", Some(why.clone())),
            None if video["waiting"] == true => ("waiting", Some("Not all of the file is there yet. It may be on its way from the wallet's OrienTube page.".into())),
            _ => ("processing", None),
        },
    };
    out["state"] = json!(state);
    if let Some(why) = why {
        out["why"] = json!(why);
    }
    if state == "ready" {
        out["link"] = json!(format!("{LINK}{}", video["id"].as_str().unwrap_or("")));
    }
    if let Some(seconds) = video["seconds"].as_u64() {
        out["length"] = json!(format!("{}:{:02}", seconds / 60, seconds % 60));
    }
    if let Some(about) = video["description"].as_str().filter(|about| !about.is_empty()) {
        out["description"] = json!(cut(about, 300));
    }
    if let Some(thumbnail) = upload.and_then(|upload| upload.thumbnail.as_ref()) {
        out["thumbnail"] = json!(thumbnail);
    }
    out
}

/// What the Market says when it refuses, or nothing came back. Its own words
/// are for people already; its numbers aren't.
pub(super) fn refused(status: u16, why: &str, writes: bool) -> String {
    let plain = !why.is_empty() && !why.starts_with("Market returned HTTP");
    match status {
        401 => said("signed-out"),
        403 if why.starts_with("Open OrienTube") => said("account-changed"),
        404 => "There is no such video among the person's own.".into(),
        429 => said("slow-down"),
        400..=499 | 503 if plain => {
            let why = cut(&why.replace(char::is_control, " "), 300);
            let mut letters = why.chars();
            let words: String = letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect();
            if words.ends_with(['.', '!', '?', '…']) { words } else { words + "." }
        }
        400..=499 => "OrienTube refused that.".into(),
        _ if writes => "The answer was lost, so it may have been done already. Look at the videos before trying again.".into(),
        _ => said("unavailable"),
    }
}

// ---- Uploading ----

/// A video file, open since it was checked: what the person allowed is what goes.
struct Film {
    file: File,
    size: u64,
    mime: &'static str,
    changed: Option<SystemTime>,
}

impl Film {
    /// By its name and its first bytes. Nothing else is read before the upload.
    fn open(path: &Path) -> Result<Self> {
        let shown = path.display();
        let wrong = || format!("{shown} isn't a video OrienTube takes. Use MP4, MOV, WebM, MKV, AVI, MPEG, WMV or 3GP.");
        let kinds: &[&str] = &["mp4", "m4v", "mov", "3gp", "webm", "mkv", "avi", "mpg", "mpeg", "wmv"];
        let ending = ending(path);
        if !kinds.contains(&ending.as_str()) {
            return Err(wrong());
        }
        let (mut file, size) = open(path)?;
        let mime = start(&mut file).ok().and_then(|head| kind(&ending, &head)).ok_or_else(wrong)?;
        let changed = file.metadata().and_then(|about| about.modified()).ok();
        Ok(Self { file, size, mime, changed })
    }

    fn unchanged(&self) -> bool {
        self.file.metadata().is_ok_and(|about| about.len() == self.size && about.modified().ok() == self.changed)
    }
}

/// The type of a video whose name and first bytes agree.
fn kind(ending: &str, head: &[u8]) -> Option<&'static str> {
    // MP4 and its relatives: a box's size, its name, then what the file is.
    let boxed = match head.get(4..8) {
        Some(b"ftyp") => !matches!(head.get(8..11), Some(b"hei" | b"hev" | b"mif" | b"msf" | b"avi" | b"M4A" | b"M4B")),
        Some(b"moov" | b"mdat" | b"wide" | b"free" | b"skip") => ending == "mov",
        _ => false,
    };
    match ending {
        "mp4" | "m4v" if boxed => Some("video/mp4"),
        "mov" if boxed => Some("video/quicktime"),
        "3gp" if boxed => Some("video/3gpp"),
        "webm" if head.starts_with(b"\x1a\x45\xdf\xa3") => Some("video/webm"),
        "mkv" if head.starts_with(b"\x1a\x45\xdf\xa3") => Some("video/x-matroska"),
        "avi" if head.starts_with(b"RIFF") && head.get(8..11) == Some(b"AVI") => Some("video/x-msvideo"),
        "mpg" | "mpeg" if head.starts_with(b"\0\0\x01\xba") || head.starts_with(b"\0\0\x01\xb3") => Some("video/mpeg"),
        "wmv" if head.starts_with(b"\x30\x26\xb2\x75\x8e\x66\xcf\x11") => Some("video/x-ms-wmv"),
        _ => None,
    }
}

/// Title and description, by the Market's limits. Read together, so nothing
/// slips past the recovery-word guard split over the two.
fn described(title: &str, about: &str) -> Result<()> {
    if title.is_empty() || title.contains('\n') {
        return Err("A video needs a title, on one line.".into());
    }
    fits("The title", title, 100)?;
    fits("The description", about, 2000)?;
    fits("The text", &format!("{title}\n{about}"), 2101)
}

fn thumbnail(member: &Member, args: &Value) -> Result<Option<Attached>> {
    let Some(given) = words(args, "thumbnail")? else { return Ok(None) };
    let path = full_path(&given, home(&member.call.app).as_deref())?;
    if ending(&path) == "gif" {
        return Err("A thumbnail is a JPEG, PNG or WebP picture.".into());
    }
    let data = picture(&path, MAX_THUMBNAIL)?;
    // The Market wants it without the front of the data URL.
    Ok(data.split_once(',').map(|(_, bytes)| Attached { path: path.display().to_string(), data: bytes.to_owned() }))
}

pub(super) fn upload(member: &Member, args: &Value) -> Result<Plan> {
    let me = member.me()?;
    let title = words(args, "title")?.unwrap_or_default();
    let about = words(args, "description")?.unwrap_or_default();
    described(&title, &about)?;
    let language = words(args, "language")?;
    if language.as_deref().is_some_and(|code| !LANGUAGES.contains(&code)) {
        return Err(format!("“language” is one of {}.", LANGUAGES.join(", ")));
    }
    let path = full_path(&words(args, "file")?.unwrap_or_default(), home(&member.call.app).as_deref())?;
    let film = Film::open(&path)?;
    let thumbnail = thumbnail(member, args)?;
    let account = own(member, &me, None)?;
    if account["canUpload"] != true {
        return Err("OrienTube doesn't take videos from this account right now.".into());
    }
    if film.size > MAX_VIDEO && account["unlimited"] != true {
        return Err(format!("{} is too big: 1 GB is the most.", path.display()));
    }
    lock(&BRAKES).room(Brake::Videos, now())?;
    let files = std::iter::once(path.display().to_string()).chain(thumbnail.iter().map(|picture| picture.path.clone())).collect();
    let act = Act { kind: "upload_video".into(), text: Some(title.clone()), pictures: thumbnail.is_some().then_some(1), files, ..Act::default() };
    let thumbnail = thumbnail.map(|picture| picture.data);
    Ok(plan(act, move |call| {
        Member::open(call)?;
        if !film.unchanged() {
            return Err("The video file changed since it was checked. Start again.".into());
        }
        let hold = Hold::take(Brake::Videos)?;
        call.still()?;
        let made = tube(&call.app, "upload", json!({"viewer":me.id,"title":title,"description":about,"language":language}))?;
        hold.keep();
        let ticket: Ticket = serde_json::from_value(made).ok().filter(Ticket::sound).ok_or("OrienTube's answer couldn't be read, so nothing was uploaded.")?;
        let mut answer = json!({"video":ticket.id,"status":"uploading",
            "note":"It uploads in the background while Orien Wallet stays open. my_videos shows how far it is, and says ready once it can be watched."});
        if thumbnail.is_some() {
            answer["thumbnail"] = json!("It is set once the video is ready.");
        }
        send_off(call.app.clone(), me.id, ticket, title, film, thumbnail);
        Ok(answer)
    }))
}

pub(super) fn edit(member: &Member, args: &Value) -> Result<Plan> {
    let me = member.me()?;
    let id = words(args, "video")?.filter(|id| guid(id)).ok_or("“video” is a video's id, from my_videos.")?.to_ascii_lowercase();
    let thumbnail = thumbnail(member, args)?;
    let list = own(member, &me, Some(&id))?;
    let video = list["videos"].as_array().into_iter().flatten().find(|video| video["id"] == id.as_str() && video["mine"] == true)
        .ok_or("There is no such video among the person's own.")?;
    let (title, about) = changed(video, args, thumbnail.is_some())?;
    let files = thumbnail.iter().map(|picture| picture.path.clone()).collect();
    let act = Act { kind: "edit_video".into(), text: Some(title.clone()), pictures: thumbnail.is_some().then_some(1), files, ..Act::default() };
    let thumbnail = thumbnail.map(|picture| picture.data);
    Ok(plan(act, move |call| {
        Member::open(call)?;
        let mut change = json!({"viewer":me.id,"id":id,"title":title,"description":about});
        if let Some(picture) = &thumbnail {
            change["picture"] = json!(picture);
        }
        let saved = tube(&call.app, "edit", change)?;
        let mut answer = json!({"video":id,"title":saved["title"],"description":saved["description"]});
        if thumbnail.is_some() {
            answer["thumbnail"] = json!("changed");
        }
        Ok(answer)
    }))
}

/// A video's title and description after an edit. The Market wants both every
/// time, so what the AI leaves out is sent as it is.
fn changed(video: &Value, args: &Value, thumbnail: bool) -> Result<(String, String)> {
    match video["state"].as_str() {
        Some("ready") => {}
        Some("processing") if !thumbnail => {}
        Some("processing") => return Err("The thumbnail can be changed when the video finishes processing. Look at the videos to see how far it is.".into()),
        Some("held") => return Err("A moderator has this video, so it can't be changed now.".into()),
        _ => return Err("That upload failed, so there is nothing to change.".into()),
    }
    let is = |key: &str| video[key].as_str().unwrap_or("").to_owned();
    let title = words(args, "title")?.unwrap_or_else(|| is("title"));
    // Empty takes the description away. Left out keeps it.
    let about = words(args, "description")?.unwrap_or_else(|| if args["description"].is_string() { String::new() } else { is("description") });
    if !thumbnail && title == is("title") && about == is("description") {
        return Err("Say what to change: the title, the description or the thumbnail.".into());
    }
    described(&title, &about)?;
    Ok((title, about))
}

// ---- The uploads under way ----

enum Stage {
    /// How much has arrived, in percent.
    Sending(u8),
    Sent,
    Stopped(String),
}

struct Upload {
    id: String,
    stage: Stage,
    /// What became of its thumbnail, if it was given one.
    thumbnail: Option<String>,
}

/// Uploads since the app started, for `my_videos`.
static UPLOADS: Mutex<Vec<Upload>> = Mutex::new(Vec::new());
/// Goes up when they are all to stop.
static STOPS: AtomicU64 = AtomicU64::new(0);

/// Ends every upload that is still running, and thumbnails still waiting.
pub fn stop_uploads() {
    STOPS.fetch_add(1, Ordering::Relaxed);
}

/// Whether a video is being sent. An update must not restart the app then.
pub fn uploading() -> bool {
    lock(&UPLOADS).iter().any(|upload| matches!(upload.stage, Stage::Sending(_)))
}

fn note(id: &str, change: impl FnOnce(&mut Upload)) {
    if let Some(upload) = lock(&UPLOADS).iter_mut().find(|upload| upload.id == id) {
        change(upload);
    }
}

/// Sends the file from a thread of its own, then sets the thumbnail.
fn send_off(app: AppHandle, viewer: u64, ticket: Ticket, title: String, film: Film, thumbnail: Option<String>) {
    let stops = STOPS.load(Ordering::Relaxed);
    let stopped = move || STOPS.load(Ordering::Relaxed) != stops;
    let waits = thumbnail.is_some().then(|| "It is set once the video is ready.".to_owned());
    {
        let mut uploads = lock(&UPLOADS);
        uploads.push(Upload { id: ticket.id.clone(), stage: Stage::Sending(0), thumbnail: waits });
        // Only the last few matter. One still running is never the oldest of so many.
        if uploads.len() > 50 {
            uploads.remove(0);
        }
    }
    std::thread::spawn(move || {
        let id = ticket.id.clone();
        let sent = send(&Line::bunny(), &ticket, &title, &film, &stopped, &|percent| note(&id, |upload| upload.stage = Stage::Sending(percent)));
        drop(film);
        let arrived = sent.is_ok();
        note(&id, |upload| upload.stage = sent.map_or_else(Stage::Stopped, |()| Stage::Sent));
        let Some(picture) = thumbnail else { return };
        let became = if arrived { set_thumbnail(&app, viewer, &id, picture, &stopped) } else { "Not set: the video didn't arrive.".into() };
        note(&id, |upload| upload.thumbnail = Some(became));
    });
}

/// The Market takes a thumbnail only for a video that is ready, so this waits
/// for that. Says what became of it.
fn set_thumbnail(app: &AppHandle, viewer: u64, id: &str, picture: String, stopped: &dyn Fn() -> bool) -> String {
    let until = Instant::now() + THUMBNAIL_WAIT;
    while Instant::now() < until {
        std::thread::sleep(Duration::from_secs(15));
        if stopped() {
            return "Not set: it was stopped in the wallet.".into();
        }
        // Nothing read, or signed out for now: the next round may do better.
        let Ok(answer) = tube(app, "feed", json!({"viewer":viewer,"id":id})) else { continue };
        let video = answer["videos"].as_array().into_iter().flatten().find(|video| video["id"] == id);
        match video.and_then(|video| video["state"].as_str()) {
            Some("processing") => {}
            Some("ready") => {
                // Its words as they are now: they may have been edited since.
                let video = &video.unwrap_or(&Value::Null);
                let change = json!({"viewer":viewer,"id":id,"title":video["title"],"description":video["description"].as_str().unwrap_or(""),"picture":picture});
                return tube(app, "edit", change).map_or_else(|why| format!("Not set: {why}"), |_| "Set.".into());
            }
            _ => return "Not set: the video didn't become ready.".into(),
        }
    }
    "Not set: the video took too long. Use edit_video when it is ready.".into()
}

// ---- TUS ----

/// Lets one video be sent, for a couple of hours.
#[derive(serde::Deserialize)]
struct Ticket {
    id: String,
    library: u64,
    signature: String,
    expires: u64,
}

impl Ticket {
    fn sound(&self) -> bool {
        guid(&self.id) && self.library > 0 && !self.signature.is_empty() && self.signature.bytes().all(|b| b.is_ascii_alphanumeric())
    }
}

/// Where the file goes and how: Bunny, or a stand-in in the tests.
struct Line {
    endpoint: Url,
    piece: u64,
    /// The wait before the first new try; then twice and three times as long.
    pause: Duration,
}

impl Line {
    fn bunny() -> Self {
        let endpoint = Url::parse("https://video.bunnycdn.com/tusupload").expect("a fixed address");
        Self { endpoint, piece: 8 << 20, pause: Duration::from_secs(1) }
    }
}

/// One piece of the file, straight from disk. Ends early when stopped, and
/// when the file is shorter than it was: the request then fails at once.
struct Piece<'a> {
    file: File,
    left: u64,
    stopped: &'a dyn Fn() -> bool,
}

impl Read for Piece<'_> {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        if self.left == 0 || into.is_empty() {
            return Ok(0);
        }
        if (self.stopped)() {
            return Err(std::io::ErrorKind::ConnectionAborted.into());
        }
        let most = usize::try_from(self.left).unwrap_or(usize::MAX).min(into.len());
        match self.file.read(&mut into[..most])? {
            0 => Err(std::io::ErrorKind::UnexpectedEof.into()),
            n => {
                self.left -= n as u64;
                Ok(n)
            }
        }
    }
}

fn good(response: &ureq::Response) -> bool {
    (200..300).contains(&response.status())
}

/// How much Bunny has.
fn offset(response: &ureq::Response, size: u64) -> Result<u64> {
    response.header("Upload-Offset").filter(|n| n.bytes().all(|b| b.is_ascii_digit())).and_then(|n| n.parse().ok())
        .filter(|n| *n <= size).ok_or_else(|| "The video service lost its place, so the upload ended. Upload it again.".into())
}

/// Sends the whole file. The same steps and tries as uploadVideo in upload.ts.
fn send(line: &Line, ticket: &Ticket, title: &str, film: &Film, stopped: &dyn Fn() -> bool, progress: &dyn Fn(u8)) -> Result<()> {
    const EXPIRED: &str = "The permission to upload ran out. Upload it again.";
    const LOST: &str = "The connection was lost, so the upload ended. Upload it again.";
    // No limit for a whole piece, which a slow line may need long for: only
    // for a line on which nothing moves at all.
    let agent = ureq::AgentBuilder::new().redirects(0).timeout_connect(Duration::from_secs(30))
        .timeout_read(Duration::from_secs(120)).timeout_write(Duration::from_secs(120))
        .user_agent(concat!("orien-wallet/", env!("CARGO_PKG_VERSION"))).build();
    let ask = |method: &str, url: &Url| {
        agent.request(method, url.as_str()).set("Tus-Resumable", "1.0.0")
            .set("AuthorizationSignature", &ticket.signature).set("AuthorizationExpire", &ticket.expires.to_string())
            .set("VideoId", &ticket.id).set("LibraryId", &ticket.library.to_string())
    };
    let made = ask("POST", &line.endpoint).set("Upload-Length", &film.size.to_string())
        .set("Upload-Metadata", &format!("filetype {},title {}", STANDARD.encode(film.mime), STANDARD.encode(title)))
        .send_bytes(&[]);
    let made = match made {
        Ok(response) if good(&response) => response,
        Err(ureq::Error::Status(401 | 403, _)) => return Err(EXPIRED.into()),
        Err(ureq::Error::Transport(_)) => return Err("The video service couldn't be reached, so nothing was uploaded. Try again.".into()),
        _ => return Err("The video service couldn't start the upload. Try again.".into()),
    };
    // The ticket goes to this one address and no other, whatever it answers.
    let url = made.header("Location").and_then(|to| line.endpoint.join(to).ok())
        .filter(|url| url.origin() == line.endpoint.origin() && url.username().is_empty() && url.password().is_none() && url.path().starts_with("/tusupload/"))
        .ok_or("The video service gave a strange address, so nothing was uploaded.")?;
    let (mut at, mut tries) = (0, 0);
    while at < film.size {
        if stopped() {
            return Err(STOPPED.into());
        }
        if !film.unchanged() {
            return Err("The video file changed while it was being sent. Upload it again.".into());
        }
        let end = (at + line.piece).min(film.size);
        let mut file = film.file.try_clone().map_err(|_| "The video file can't be read any more.")?;
        file.seek(SeekFrom::Start(at)).map_err(|_| "The video file can't be read any more.")?;
        let part = ask("PATCH", &url).set("Content-Type", "application/offset+octet-stream")
            .set("Upload-Offset", &at.to_string()).set("Content-Length", &(end - at).to_string())
            .send(Piece { file, left: end - at, stopped });
        match part {
            Ok(response) if good(&response) => {
                if offset(&response, film.size)? != end {
                    return Err("The video service didn't take a whole piece, so the upload ended. Upload it again.".into());
                }
                (at, tries) = (end, 0);
            }
            _ if stopped() => return Err(STOPPED.into()),
            Err(ureq::Error::Status(401 | 403, _)) => return Err(EXPIRED.into()),
            _ => {
                tries += 1;
                if tries > 3 {
                    return Err("The upload kept breaking off. Check the connection and upload it again.".into());
                }
                // The piece may have arrived and only its answer been lost.
                std::thread::sleep(line.pause * tries);
                at = match ask("HEAD", &url).call() {
                    Ok(response) if good(&response) => offset(&response, film.size)?,
                    Err(ureq::Error::Status(401 | 403, _)) => return Err(EXPIRED.into()),
                    Err(ureq::Error::Transport(_)) => return Err(LOST.into()),
                    _ => return Err("The upload couldn't be picked up again. Upload it again.".into()),
                };
            }
        }
        progress((100 * at / film.size) as u8);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::HashMap,
        io::{BufRead, BufReader, Write},
        net::{TcpListener, TcpStream},
        sync::Arc,
    };

    const ID: &str = "12345678-1234-1234-1234-123456789abc";

    /// What the stand-in does with a piece.
    enum Piece {
        Take,
        /// Takes all of it, then breaks off before it answers.
        Lose,
        /// Takes this much, then breaks off.
        Cut(usize),
        Refuse(u16),
    }

    /// A small stand-in for Bunny: one upload, at /tusupload/one.
    struct Bunny {
        line: Line,
        got: Arc<Mutex<Vec<u8>>>,
        /// Each request: its method, and the offset it began at.
        asked: Arc<Mutex<Vec<String>>>,
    }

    fn bunny(location: &'static str, piece: impl Fn(usize) -> Piece + Send + 'static, head: u16) -> Bunny {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = Url::parse(&format!("http://{}/tusupload", listener.local_addr().unwrap())).unwrap();
        let (got, asked) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
        let line = Line { endpoint, piece: 1000, pause: Duration::from_millis(1) };
        let bunny = Bunny { line, got: got.clone(), asked: asked.clone() };
        std::thread::spawn(move || {
            let mut pieces = 0;
            for stream in listener.incoming() {
                let _ = answer(stream.unwrap(), location, &piece, head, &mut pieces, &got, &asked);
            }
        });
        bunny
    }

    fn answer(stream: TcpStream, location: &str, piece: &impl Fn(usize) -> Piece, head: u16, pieces: &mut usize, got: &Mutex<Vec<u8>>, asked: &Mutex<Vec<String>>) -> std::io::Result<()> {
        let mut from = BufReader::new(stream.try_clone()?);
        let mut to = stream;
        let mut request = String::new();
        from.read_line(&mut request)?;
        let mut headers = HashMap::new();
        loop {
            let mut row = String::new();
            from.read_line(&mut row)?;
            let Some((name, value)) = row.trim_end().split_once(": ") else { break };
            headers.insert(name.to_ascii_lowercase(), value.to_owned());
        }
        for (name, value) in [("tus-resumable", "1.0.0"), ("authorizationsignature", "abc123"), ("authorizationexpire", "99"), ("videoid", ID), ("libraryid", "12")] {
            assert_eq!(headers.get(name).map(String::as_str), Some(value), "{name}");
        }
        assert!(!headers.contains_key("cookie") && !headers.contains_key("transfer-encoding"));
        let method = request.split(' ').next().unwrap().to_owned();
        lock(asked).push(format!("{method} {}", headers.get("upload-offset").map_or("", String::as_str)));
        let mut say = |status: u16, more: &str| write!(to, "HTTP/1.1 {status} X\r\nTus-Resumable: 1.0.0\r\nContent-Length: 0\r\nConnection: close\r\n{more}\r\n");
        match method.as_str() {
            "POST" => {
                assert_eq!(headers["upload-metadata"], format!("filetype {},title {}", STANDARD.encode("video/mp4"), STANDARD.encode("Mein Rig ⛏️")));
                say(201, &format!("Location: {location}\r\n"))
            }
            "HEAD" => say(head, &format!("Upload-Offset: {}\r\n", lock(got).len())),
            _ => {
                assert_eq!(headers["content-type"], "application/offset+octet-stream");
                assert_eq!(headers["upload-offset"], lock(got).len().to_string());
                let mut body = vec![0; headers["content-length"].parse().unwrap()];
                *pieces += 1;
                match piece(*pieces) {
                    Piece::Take => {
                        from.read_exact(&mut body)?;
                        lock(got).extend(body);
                        say(204, &format!("Upload-Offset: {}\r\n", lock(got).len()))
                    }
                    Piece::Lose => {
                        from.read_exact(&mut body)?;
                        lock(got).extend(body);
                        Ok(())
                    }
                    Piece::Cut(most) => {
                        from.read_exact(&mut body[..most])?;
                        lock(got).extend(&body[..most]);
                        Ok(())
                    }
                    Piece::Refuse(status) => {
                        from.read_exact(&mut body)?;
                        say(status, "")
                    }
                }
            }
        }
    }

    /// A film of 2500 bytes, so three pieces, and what is in it.
    fn film() -> (tempfile::TempDir, Film, Vec<u8>) {
        let folder = tempfile::tempdir().unwrap();
        let mut bytes = b"\0\0\0\x18ftypmp42".to_vec();
        bytes.extend((0..2488u32).map(|n| (n * 7 % 251) as u8));
        let path = folder.path().join("rig.mp4");
        std::fs::write(&path, &bytes).unwrap();
        (folder, Film::open(&path).unwrap(), bytes)
    }

    fn try_send(bunny: &Bunny, film: &Film, stopped: &dyn Fn() -> bool) -> (Result<()>, Vec<u8>) {
        let ticket: Ticket = serde_json::from_value(json!({"id":ID,"library":12,"signature":"abc123","expires":99})).unwrap();
        assert!(ticket.sound());
        let shown = Mutex::new(Vec::new());
        let sent = send(&bunny.line, &ticket, "Mein Rig ⛏️", film, stopped, &|percent| lock(&shown).push(percent));
        (sent, shown.into_inner().unwrap())
    }

    #[test]
    fn a_video_goes_in_pieces() {
        let (_folder, film, bytes) = film();
        let bunny = bunny("/tusupload/one", |_| Piece::Take, 200);
        assert_eq!(try_send(&bunny, &film, &|| false), (Ok(()), vec![40, 80, 100]));
        assert_eq!(*lock(&bunny.got), bytes);
        assert_eq!(*lock(&bunny.asked), ["POST ", "PATCH 0", "PATCH 1000", "PATCH 2000"]);
    }

    #[test]
    fn a_last_piece_whose_answer_was_lost_is_not_sent_again() {
        let (_folder, film, bytes) = film();
        let bunny = bunny("/tusupload/one", |n| if n == 3 { Piece::Lose } else { Piece::Take }, 200);
        assert_eq!(try_send(&bunny, &film, &|| false), (Ok(()), vec![40, 80, 100]));
        assert_eq!(*lock(&bunny.got), bytes);
        assert_eq!(*lock(&bunny.asked), ["POST ", "PATCH 0", "PATCH 1000", "PATCH 2000", "HEAD "]);
    }

    #[test]
    fn an_upload_picks_up_where_it_broke_off() {
        let (_folder, film, bytes) = film();
        let bunny = bunny("/tusupload/one", |n| match n {
            2 => Piece::Cut(300),
            3 => Piece::Refuse(500),
            _ => Piece::Take,
        }, 200);
        assert_eq!(try_send(&bunny, &film, &|| false), (Ok(()), vec![40, 52, 52, 92, 100]));
        assert_eq!(*lock(&bunny.got), bytes);
        assert_eq!(*lock(&bunny.asked), ["POST ", "PATCH 0", "PATCH 1000", "HEAD ", "PATCH 1300", "HEAD ", "PATCH 1300", "PATCH 2300"]);
    }

    #[test]
    fn an_upload_gives_up_in_words() {
        let (_folder, film, _) = film();
        let ends = |bunny: Bunny| {
            let why = try_send(&bunny, &film, &|| false).0.unwrap_err();
            let asked = lock(&bunny.asked).len();
            (why, asked)
        };
        // Three new tries for one piece, as on the page.
        assert_eq!(ends(bunny("/tusupload/one", |_| Piece::Refuse(500), 200)), ("The upload kept breaking off. Check the connection and upload it again.".into(), 8));
        assert_eq!(ends(bunny("/tusupload/one", |_| Piece::Refuse(403), 200)), ("The permission to upload ran out. Upload it again.".into(), 2));
        assert_eq!(ends(bunny("/tusupload/one", |_| Piece::Refuse(500), 500)), ("The upload couldn't be picked up again. Upload it again.".into(), 3));
        // The ticket never follows the answer to another place.
        for elsewhere in ["https://example.com/tusupload/one", "/other/one", "http://me@127.0.0.1/tusupload/one"] {
            assert_eq!(ends(bunny(elsewhere, |_| Piece::Take, 200)).1, 1, "{elsewhere}");
        }
        let gone = Bunny { line: Line { endpoint: Url::parse("http://127.0.0.1:1/tusupload").unwrap(), ..bunny("/", |_| Piece::Take, 200).line }, got: Default::default(), asked: Default::default() };
        assert!(ends(gone).0.contains("couldn't be reached"));
    }

    #[test]
    fn an_upload_stops_when_told_or_when_the_file_changes() {
        let (folder, film, _) = film();
        let bunny_ = bunny("/tusupload/one", |_| Piece::Take, 200);
        let got = bunny_.got.clone();
        let stopped = move || lock(&got).len() >= 1000;
        assert_eq!(try_send(&bunny_, &film, &stopped).0.unwrap_err(), STOPPED);
        assert_eq!(lock(&bunny_.got).len(), 1000);

        assert!(film.unchanged());
        std::fs::write(folder.path().join("rig.mp4"), b"\0\0\0\x18ftypmp42 another").unwrap();
        assert!(!film.unchanged());
        assert!(try_send(&bunny("/tusupload/one", |_| Piece::Take, 200), &film, &|| false).0.unwrap_err().contains("changed while"));
    }

    #[test]
    fn only_videos_are_opened() {
        let mp4 = b"\0\0\0\x18ftypisom\0\0\0\0";
        for (ending, head, mime) in [("mp4", &mp4[..], "video/mp4"), ("mov", b"\0\0\0\x14ftypqt  ", "video/quicktime"), ("mov", b"\0\0\0\x08wide\0\0\0\0", "video/quicktime"),
            ("webm", b"\x1a\x45\xdf\xa3\0", "video/webm"), ("mkv", b"\x1a\x45\xdf\xa3\0", "video/x-matroska"), ("avi", b"RIFF\0\0\0\0AVI LIST", "video/x-msvideo")] {
            assert_eq!(kind(ending, head), Some(mime), "{ending}");
        }
        for (ending, head) in [("mp4", &b"\0\0\0\x18ftypheic"[..]), ("mp4", b"\0\0\0\x18ftypM4A "), ("mp4", b"\0\0\0\x08wide"), ("mp4", b"\x1a\x45\xdf\xa3"), ("avi", b"RIFF\0\0\0\0WEBP"), ("mp4", b""), ("txt", mp4)] {
            assert_eq!(kind(ending, head), None, "{ending} {head:?}");
        }
        let folder = tempfile::tempdir().unwrap();
        for name in ["keys.mp4", "keys.txt", "keys"] {
            let path = folder.path().join(name);
            std::fs::write(&path, "my secret words").unwrap();
            let why = Film::open(&path).err().unwrap();
            assert!(why.contains("isn't a video") && !why.contains("secret"), "{why}");
        }
        assert!(Film::open(folder.path()).is_err());
    }

    #[test]
    fn a_video_says_where_it_is() {
        let video = |state: &str| json!({"id":ID,"title":"Rig","description":"","created":100,"state":state,"seconds":null,"views":3,"mine":true,
            "poster":"https://vz.b-cdn.net/x?token=secret","creator":"Maya","waiting":true,"takenDown":false,"held":null});
        let upload = |stage| Upload { id: ID.into(), stage, thumbnail: Some("Set.".into()) };
        assert_eq!(shape(&video("processing"), Some(&upload(Stage::Sending(42))), 100),
            json!({"id":ID,"title":"Rig","age":"just now","views":3,"state":"uploading","progress":42,"thumbnail":"Set."}));
        let stopped = shape(&video("processing"), Some(&upload(Stage::Stopped("Lost.".into()))), 100);
        assert_eq!((&stopped["state"], &stopped["why"]), (&json!("stopped"), &json!("Lost.")));
        assert_eq!(shape(&video("processing"), Some(&upload(Stage::Sent)), 100)["state"], "processing");
        assert_eq!(shape(&video("processing"), None, 100)["state"], "waiting");
        let mut ready = video("ready");
        ready["seconds"] = json!(61);
        assert_eq!(shape(&ready, None, 100), json!({"id":ID,"title":"Rig","age":"just now","views":3,"state":"ready","length":"1:01","link":format!("{LINK}{ID}")}));
        let mut held = video("held");
        assert!(shape(&held, None, 100)["why"].as_str().unwrap().starts_with("A moderator is checking"));
        (held["takenDown"], held["held"]) = (json!(true), json!("Not yours to share"));
        assert_eq!(shape(&held, None, 100)["why"], "A moderator took it down: Not yours to share");
    }

    #[test]
    fn an_edit_keeps_what_is_left_out() {
        let video = |state: &str| json!({"state":state,"title":"Rig","description":"Old words"});
        assert_eq!(changed(&video("ready"), &json!({"title":" New "}), false), Ok(("New".into(), "Old words".into())));
        assert_eq!(changed(&video("processing"), &json!({"description":""}), false), Ok(("Rig".into(), String::new())));
        assert_eq!(changed(&video("ready"), &json!({}), true), Ok(("Rig".into(), "Old words".into())));
        assert!(changed(&video("ready"), &json!({"title":"Rig"}), false).unwrap_err().starts_with("Say what to change"));
        assert!(changed(&video("processing"), &json!({}), true).unwrap_err().contains("finishes processing"));
        assert!(changed(&video("held"), &json!({"title":"New"}), false).is_err());
        assert!(described("Two\nlines", "").is_err() && described("", "").is_err() && described(&"a".repeat(101), "").is_err());
        assert_eq!(described(&"abandon ".repeat(6), &"abandon ".repeat(6)).unwrap_err(), said("recovery"));
    }

    #[test]
    fn the_markets_refusals_are_passed_on_and_its_numbers_arent() {
        assert_eq!(refused(400, "You’ve reached the limit of 10 uploads in 24 hours.", true), "You’ve reached the limit of 10 uploads in 24 hours.");
        assert_eq!(refused(400, "this video cannot be posted, because it looks like it contains ads. If that is a mistake, change the wording and try again", true),
            "This video cannot be posted, because it looks like it contains ads. If that is a mistake, change the wording and try again.");
        assert_eq!(refused(401, "sign in first", false), said("signed-out"));
        assert_eq!(refused(403, "Open OrienTube in your signed-in wallet.", false), said("account-changed"));
        assert_eq!(refused(400, "Market returned HTTP 400", true), "OrienTube refused that.");
        assert!(refused(0, "https://orien.network/api: timed out", true).contains("may have been done"));
        assert!(refused(502, "Market returned HTTP 502", true).contains("may have been done"));
        assert_eq!(refused(0, "timed out", false), said("unavailable"));
        assert_eq!(refused(503, "", false), said("unavailable"));
        assert!(refused(503, "Bunny Stream is unavailable. Try again shortly.", true).starts_with("Bunny Stream"));
        assert_eq!(refused(400, "é wie", true), "É wie.");
    }
}
