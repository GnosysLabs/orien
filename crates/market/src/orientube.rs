//! OrienTube only handles metadata. The wallet uploads directly to Bunny
//! using a signature for one video. Only Bunny can confirm it is playable.
mod captions;
mod comments;
mod review;
pub(crate) use review::Decision;
use crate::api::{Answer, App, Failure, refused, screened};
use crate::images;
use crate::store::{Store, clean_text, now};
use crate::translate::{Place, translate_in};
use anyhow::{Context, Result, ensure};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, header},
    response::IntoResponse,
    routing::post,
};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};

const UPLOAD_SECONDS: u64 = 7200;
/// For creators without limits: a very large file over a slow line.
const LONG_UPLOAD_SECONDS: u64 = 86400;
/// How often Bunny is asked for everyone's view counts.
const COUNT_VIEWS: Duration = Duration::from_secs(300);
/// Videos in one answer. A creator's own list continues with `before`.
const PAGE: usize = 200;
const DAILY_UPLOADS: i64 = 10;
/// An edit may carry a new thumbnail, as base64.
const EDIT_LIMIT: usize = 4 << 20;
static HTTP: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .new_agent()
});

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Library {
    library_id: u64,
    api_key: String,
    token_key: String,
    cdn_token_key: Option<String>,
    cdn_hostname: String,
    /// Who was invited while uploads were by invitation. Still read, so the
    /// file stays good for an older Market.
    #[serde(default, rename = "creator_codes")]
    _creator_codes: Vec<String>,
    /// The codes of creators without upload limits.
    #[serde(skip)]
    unlimited: Vec<String>,
}

impl App {
    pub fn with_orientube(
        mut self,
        path: Option<&std::path::Path>,
        unlimited: Vec<String>,
    ) -> Result<Self> {
        if let Some(path) = path {
            let mut config: Library = serde_json::from_slice(
                &std::fs::read(path).context("cannot read OrienTube settings")?,
            )
            .map_err(|_| anyhow::anyhow!("invalid OrienTube settings"))?;
            ensure!(
                config.library_id > 0
                    && !config.token_key.is_empty()
                    && config.token_key.bytes().all(|b| b.is_ascii_graphic())
                    && config.cdn_token_key.as_ref().is_none_or(|s| !s.is_empty()
                        && s != &config.api_key
                        && s.bytes().all(|b| b.is_ascii_graphic()))
                    && config.token_key != config.api_key
                    && !config.api_key.trim().is_empty()
                    && config.api_key.bytes().all(|b| b.is_ascii_graphic())
                    && config.cdn_hostname.ends_with(".b-cdn.net")
                    && config
                        .cdn_hostname
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-')),
                "check the Bunny library ID, key and default CDN hostname"
            );
            config.unlimited = unlimited;
            self.tube = Some(Arc::new(config));
        }
        Ok(self)
    }

    /// OrienTube's library, where it is set up.
    pub(crate) fn orientube_library(&self) -> Option<u64> {
        self.tube.as_ref().map(|library| library.library_id)
    }
}

fn guid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

impl Library {
    fn url(&self) -> String {
        format!(
            "https://video.bunnycdn.com/library/{}/videos",
            self.library_id
        )
    }

    fn create(&self, title: &str) -> Result<String> {
        let video: Value = HTTP
            .post(self.url())
            .header("AccessKey", &self.api_key)
            .send_json(json!({"title":title}))?
            .body_mut()
            .read_json()?;
        let id = video["guid"]
            .as_str()
            .filter(|id| guid(id))
            .context("missing video id")?;
        Ok(id.to_owned())
    }

    fn ticket(&self, id: &str, expires: u64) -> Value {
        // Bunny TUS requires these four fields concatenated in this order.
        let signed = format!("{}{}{expires}{id}", self.library_id, self.api_key);
        json!({"id":id,"library":self.library_id,"expires":expires,
               "signature":hex::encode(openssl::sha::sha256(signed.as_bytes()))})
    }

    // Embed view tokens and direct CDN asset tokens use different Bunny formats.
    fn player(&self, id: &str, expires: u64, description: String) -> Value {
        let signed = format!("{}{id}{expires}", self.token_key);
        json!({"library":self.library_id,"expires":expires,"description":description,"token":hex::encode(openssl::sha::sha256(signed.as_bytes()))})
    }

    fn poster(&self, id: &str, file: &str, expires: u64) -> Result<String> {
        let path = format!("/{id}/{file}");
        let key = openssl::pkey::PKey::hmac(
            self.cdn_token_key
                .as_ref()
                .unwrap_or(&self.token_key)
                .as_bytes(),
        )?;
        let mut signer = openssl::sign::Signer::new(openssl::hash::MessageDigest::sha256(), &key)?;
        signer.update(format!("{path}{expires}").as_bytes())?;
        let token = URL_SAFE_NO_PAD.encode(signer.sign_to_vec()?);
        Ok(format!(
            "https://{}{path}?token=HS256-{token}&expires={expires}",
            self.cdn_hostname
        ))
    }

    fn status(&self, id: &str) -> Result<VideoStatus> {
        let video: VideoStatus = HTTP
            .get(format!("{}/{id}", self.url()))
            .header("AccessKey", &self.api_key)
            .call()?
            .body_mut()
            .read_json()?;
        ensure!(
            video.guid == id && video.video_library_id == self.library_id,
            "unexpected video"
        );
        Ok(video)
    }

    /// Every video's view count, as Bunny's player counts them.
    fn views(&self) -> Result<Vec<Views>> {
        let mut found = Vec::new();
        for page in 1..=100 {
            let answer: ViewsPage = HTTP
                .get(format!(
                    "{}?page={page}&itemsPerPage=100&orderBy=date",
                    self.url()
                ))
                .header("AccessKey", &self.api_key)
                .call()?
                .body_mut()
                .read_json()?;
            let last = answer.items.len() < 100;
            found.extend(answer.items);
            if last {
                break;
            }
        }
        Ok(found)
    }

    // Bunny keeps the picture under a new file name. Read it back afterwards.
    fn set_poster(&self, id: &str, jpeg: &[u8]) -> Result<Option<String>> {
        HTTP.post(format!("{}/{id}/thumbnail", self.url()))
            .header("AccessKey", &self.api_key)
            .header("Content-Type", "application/octet-stream")
            .send(jpeg)?;
        Ok(poster_file(self.status(id)?.thumbnail_file_name))
    }

    fn rename(&self, id: &str, title: &str) -> Result<()> {
        HTTP.post(format!("{}/{id}", self.url()))
            .header("AccessKey", &self.api_key)
            .send_json(json!({"title":title}))?;
        Ok(())
    }

    fn remove(&self, id: &str) -> Result<()> {
        let result = HTTP
            .delete(format!("{}/{id}", self.url()))
            .header("AccessKey", &self.api_key)
            .config()
            .http_status_as_error(false)
            .build()
            .call()?;
        ensure!(
            result.status().is_success() || result.status().as_u16() == 404,
            "could not remove video"
        );
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VideoStatus {
    guid: String,
    video_library_id: u64,
    status: u8,
    length: Option<u64>,
    thumbnail_file_name: Option<String>,
}

#[derive(Deserialize)]
struct Views {
    guid: String,
    views: i64,
}

#[derive(Deserialize)]
struct ViewsPage {
    items: Vec<Views>,
}

fn poster_file(name: Option<String>) -> Option<String> {
    name.filter(|s| {
        !s.is_empty()
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
    })
}

/// Which videos to list: everyone's newest, one account's, or a single one.
#[derive(Default)]
struct Pick<'a> {
    owner: Option<i64>,
    /// Only finished ones, also of the viewer's own.
    finished: bool,
    /// Only by people the viewer follows.
    following: bool,
    id: Option<&'a str>,
    /// Older than this video.
    before: Option<&'a str>,
}

struct Listed {
    videos: Vec<Value>,
    more: bool,
}

/// What `viewer` (?2) may see in the list of library ?1, from account ?3 if given.
/// ?4 leaves out the viewer's own unfinished ones, ?5 everyone they don't follow.
const LISTED: &str = "FROM tube_video v JOIN accounts a ON a.id=v.owner
    WHERE v.library=?1 AND (v.state='ready' OR (NOT ?4 AND v.owner=?2 AND v.state IN ('processing','failed','held')))
    AND (?3 IS NULL OR v.owner=?3)
    AND (NOT ?5 OR EXISTS (SELECT 1 FROM follows WHERE follower=?2 AND followed=v.owner))
    AND a.id NOT IN (SELECT account FROM suspended)
    AND NOT EXISTS (SELECT 1 FROM blocks WHERE (blocker=?2 AND blocked=a.id) OR (blocked=?2 AND blocker=a.id))";

struct OwnVideo {
    title: String,
    description: String,
    ready: bool,
}

impl Store {
    /// Every member may, unless they are banned from group chat
    /// or their posting is paused.
    fn may_upload(&self, account: i64) -> Result<()> {
        ensure!(!self.room_banned(account)?, "You can’t upload videos right now.");
        self.posting_open(account, now())
    }

    // Numeric account IDs may be reused after deletion. Limits must not be.
    fn creator_code(&self, owner: i64) -> Result<String> {
        let handle = self.handle_of(owner)?;
        // The provisioning helper can derive this in the server's Python standard
        // library without sending the internal account handle off the server.
        let digest = openssl::sha::sha256(format!("orientube/{handle}").as_bytes());
        Ok(hex::encode(&digest[..10]))
    }

    pub(crate) fn create_video_table(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS tube_video (
          id INTEGER PRIMARY KEY AUTOINCREMENT, library INTEGER NOT NULL,
          owner INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
          guid TEXT UNIQUE, title TEXT NOT NULL, description TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL,
          state TEXT NOT NULL DEFAULT 'creating', seconds INTEGER, poster TEXT,
          checked INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS tube_owner ON tube_video(owner,created);
        CREATE INDEX IF NOT EXISTS tube_pending ON tube_video(library,state,checked);
        CREATE TABLE IF NOT EXISTS tube_cleanup(library INTEGER NOT NULL,guid TEXT PRIMARY KEY,checked INTEGER DEFAULT 0);
        CREATE TRIGGER IF NOT EXISTS tube_deleted AFTER DELETE ON tube_video
        WHEN OLD.guid IS NOT NULL AND OLD.state!='removed' BEGIN
          INSERT OR IGNORE INTO tube_cleanup(library,guid) VALUES(OLD.library,OLD.guid);
        END;",
        )?;
        self.db.execute_batch(comments::SCHEMA)?;
        self.db.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS tube_clear_words AFTER UPDATE OF state ON tube_video
            WHEN NEW.state='removed' BEGIN
              DELETE FROM tube_title_translations WHERE message=NEW.id;
              DELETE FROM tube_description_translations WHERE message=NEW.id;
            END;",
        )?;
        // Titles translated before 2026-12-21 left song names in English:
        // each is made again, once, the next time someone reads it.
        self.db.execute_batch(
            "DELETE FROM tube_title_translations
             WHERE NOT EXISTS (SELECT 1 FROM translation_repairs WHERE name = 'song-names-2026-12-21');
             INSERT OR IGNORE INTO translation_repairs (name) VALUES ('song-names-2026-12-21');",
        )?;
        let has_description: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('tube_video') WHERE name='description')",
            [],
            |row| row.get(0),
        )?;
        if !has_description {
            self.db.execute(
                "ALTER TABLE tube_video ADD COLUMN description TEXT NOT NULL DEFAULT ''",
                [],
            )?;
        }
        // When a video could first be watched. Ones from before this was kept
        // have none, so they never ring a bell.
        let has_published: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('tube_video') WHERE name='published')",
            [],
            |row| row.get(0),
        )?;
        if !has_published {
            self.db
                .execute("ALTER TABLE tube_video ADD COLUMN published INTEGER", [])?;
        }
        for (name, column) in [
            // Whether Bunny has the whole file. Until then nothing is processing.
            ("arrived", "arrived INTEGER NOT NULL DEFAULT 0"),
            // When the permission to upload it ends.
            ("expires", "expires INTEGER"),
            ("views", "views INTEGER NOT NULL DEFAULT 0"),
        ] {
            let there: bool = self.db.query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('tube_video') WHERE name=?1)",
                [name],
                |row| row.get(0),
            )?;
            if !there {
                self.db
                    .execute(&format!("ALTER TABLE tube_video ADD COLUMN {column}"), [])?;
            }
        }
        self.create_review_columns()?;
        self.create_caption_tables()
    }

    /// The bell's lines for videos by people `account` follows: each one
    /// finished since they followed its creator, and since `from`.
    pub(crate) fn video_notices(
        &self,
        library: u64,
        account: i64,
        from: u64,
        seen_at: u64,
    ) -> Result<Vec<Value>> {
        let mut query = self.db.prepare(
            "SELECT v.guid,v.title,v.published,a.name,a.picture
            FROM follows f JOIN tube_video v ON v.owner=f.followed JOIN accounts a ON a.id=v.owner
            WHERE f.follower=?1 AND v.library=?2 AND v.state='ready' AND v.published>=f.at AND v.published>?3
            AND a.id NOT IN (SELECT account FROM suspended)
            AND NOT EXISTS (SELECT 1 FROM blocks WHERE (blocker=?1 AND blocked=a.id) OR (blocked=?1 AND blocker=a.id))
            ORDER BY v.published DESC,v.id DESC LIMIT 40",
        )?;
        let rows = query.query_map(params![account, library, from], |row| {
            let time: i64 = row.get(2)?;
            Ok(
                json!({"kind":"video","video":row.get::<_,String>(0)?,"text":row.get::<_,String>(1)?,
                "time":time,"unseen":time > seen_at as i64,"others":0,"emojis":[],
                "people":[{"name":row.get::<_,String>(3)?,"picture":row.get::<_,Option<String>>(4)?}]}),
            )
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // Called under the store lock, including the count, before any network call.
    fn reserve_video(
        &self,
        owner: i64,
        library: u64,
        title: &str,
        description: &str,
        at: u64,
        daily: i64,
    ) -> Result<Option<i64>> {
        let n = self.db.execute(
            "INSERT INTO tube_video(owner,library,title,description,created)
          SELECT ?1,?2,?3,?4,?5 WHERE (SELECT count(*) FROM tube_video WHERE owner=?1 AND created>?5-86400) < ?6",
            params![owner, library, title, description, at, daily],
        )?;
        Ok((n == 1).then(|| self.db.last_insert_rowid()))
    }

    fn videos(&self, library: &Library, viewer: i64, pick: &Pick) -> Result<Listed> {
        let mut query = self.db.prepare(&format!(
            "SELECT v.guid,v.title,v.created,v.state,v.seconds,v.poster,a.name,a.id,v.description,v.state='processing' AND NOT v.arrived,v.views,v.held,v.held_by,coalesce(v.spoken,v.language)
            {LISTED}
            AND (?6 IS NULL OR v.guid=?6)
            AND (?7 IS NULL OR v.id<(SELECT id FROM tube_video WHERE guid=?7))
            ORDER BY v.id DESC LIMIT ?8"
        ))?;
        // One more than fits tells whether there are older ones.
        let picked = params![
            library.library_id,
            viewer,
            pick.owner,
            pick.finished,
            pick.following,
            pick.id,
            pick.before,
            PAGE + 1
        ];
        let rows = query.query_map(picked, |row| {
            let id: String = row.get(0)?;
            let poster = row
                .get::<_, Option<String>>(5)?
                .and_then(|file| library.poster(&id, &file, now() + 900).ok());
            let mine = row.get::<_, i64>(7)? == viewer;
            // Everyone else gets the description with playback.
            let description = if mine { Some(row.get::<_, String>(8)?) } else { None };
            Ok(json!({"id":id, "title":row.get::<_,String>(1)?, "description":description, "created":row.get::<_,i64>(2)?,
                "state":row.get::<_,String>(3)?, "seconds":row.get::<_,Option<u64>>(4)?, "poster":poster,
                "creator":row.get::<_,String>(6)?, "mine":mine, "waiting":row.get::<_,bool>(9)?, "views":row.get::<_,i64>(10)?,
                "language":if mine { row.get::<_,Option<String>>(13)? } else { None },
                // Its owner is told a moderator's words, not the checker's.
                "takenDown":mine && row.get::<_,bool>(12)?,
                "held":if mine && row.get::<_,bool>(12)? { row.get::<_,Option<String>>(11)? } else { None }}))
        })?;
        let mut videos = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        let more = videos.len() > PAGE;
        videos.truncate(PAGE);
        Ok(Listed { videos, more })
    }

    fn count_videos(&self, library: u64, viewer: i64, pick: &Pick) -> Result<i64> {
        Ok(self.db.query_row(
            &format!("SELECT count(*) {LISTED}"),
            params![library, viewer, pick.owner, pick.finished, pick.following],
            |row| row.get(0),
        )?)
    }

    fn update_video(&self, video: VideoStatus) -> Result<()> {
        let state = match video.status {
            4 => "ready",
            5 | 6 => "failed",
            // Bunny has no complete file, and the permission to send one is over.
            // Ten minutes more for a last piece still on its way.
            0 => {
                self.db.execute(
                    "UPDATE tube_video SET state='failed'
                    WHERE guid=?1 AND library=?2 AND state='processing'
                        AND ifnull(expires,created+?3)+600<?4",
                    params![video.guid, video.video_library_id, UPLOAD_SECONDS, now()],
                )?;
                return Ok(());
            }
            _ => {
                self.db.execute(
                    "UPDATE tube_video SET arrived=1 WHERE guid=?1 AND library=?2 AND state='processing'",
                    params![video.guid, video.video_library_id],
                )?;
                return Ok(());
            }
        };
        let poster =
            poster_file(video.thumbnail_file_name).unwrap_or_else(|| "thumbnail.jpg".into());
        self.db.execute(
            "UPDATE tube_video SET state=?1,seconds=?2,poster=?3,published=CASE WHEN ?1='ready' THEN ?6 END
            WHERE guid=?4 AND library=?5 AND state='processing'",
            params![state, video.length, poster, video.guid, video.video_library_id, now()],
        )?;
        Ok(())
    }

    fn own_video(&self, library: u64, id: &str, owner: i64) -> Result<Option<OwnVideo>> {
        Ok(self
            .db
            .query_row(
                "SELECT title,description,state='ready' FROM tube_video
            WHERE guid=?1 AND library=?2 AND owner=?3 AND state IN ('processing','ready')",
                params![id, library, owner],
                |row| {
                    Ok(OwnVideo {
                        title: row.get(0)?,
                        description: row.get(1)?,
                        ready: row.get(2)?,
                    })
                },
            )
            .optional()?)
    }

    // Keeps the current poster unless there is a new one. Gives the poster now
    // in use, or nothing when the video has gone since it was read.
    fn edit_video(
        &self,
        library: u64,
        id: &str,
        owner: i64,
        title: &str,
        description: &str,
        poster: Option<&str>,
    ) -> Result<Option<Option<String>>> {
        Ok(self
            .db
            .query_row(
                "UPDATE tube_video SET title=?4,description=?5,poster=coalesce(?6,poster)
            WHERE guid=?1 AND library=?2 AND owner=?3 AND state IN ('processing','ready')
            RETURNING poster",
                params![id, library, owner, title, description, poster],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// The words of an edited video that no longer match their translations.
    fn forget_words(&self, id: &str, title: bool, description: bool) -> Result<()> {
        for (changed, table) in [(title, "title"), (description, "description")] {
            if changed {
                self.db.execute(
                    &format!("DELETE FROM tube_{table}_translations WHERE message=(SELECT id FROM tube_video WHERE guid=?1)"),
                    [id],
                )?;
            }
        }
        Ok(())
    }

    fn next_cleanup(&self, library: u64, at: u64) -> Result<Option<String>> {
        Ok(self
            .db
            .query_row(
                "UPDATE tube_cleanup SET checked=?2 WHERE guid=(
            SELECT guid FROM tube_cleanup WHERE library=?1 AND checked<?2-300 ORDER BY checked LIMIT 1)
            RETURNING guid",
                params![library, at],
                |row| row.get(0),
            )
            .optional()?)
    }

    fn count_views(&self, library: u64, counts: &[Views]) -> Result<()> {
        let all = self.db.unchecked_transaction()?;
        for video in counts {
            all.execute(
                "UPDATE tube_video SET views=?1 WHERE guid=?2 AND library=?3 AND views!=?1",
                params![video.views, video.guid, library],
            )?;
        }
        Ok(all.commit()?)
    }

    fn next_video(&self, library: u64, at: u64) -> Result<Option<(String, String)>> {
        self.db.execute(
            "UPDATE tube_video SET state='failed' WHERE state='processing' AND library=?1 AND created<?2-90000",
            params![library, at],
        )?;
        Ok(self
            .db
            .query_row(
                "UPDATE tube_video SET checked=?2 WHERE id=(
            SELECT id FROM tube_video WHERE library=?1 AND state='processing' AND checked<?2-CASE WHEN created<?2-1800 THEN 300 WHEN created<?2-300 THEN 60 ELSE 10 END
            ORDER BY checked,id LIMIT 1) RETURNING guid,title",
                params![library, at],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?)
    }
}

// One bounded worker, independent of the number of viewers. Pending uploads
// survive closing the wallet and restarting Market. No client can mark one ready.
pub fn watch(app: Arc<App>) {
    let Some(library) = app.tube.clone() else {
        return;
    };
    captions::watch(app.clone(), library.clone());
    tokio::spawn(async move {
        let mut counted: Option<Instant> = None;
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            if counted.is_none_or(|at| at.elapsed() >= COUNT_VIEWS) {
                counted = Some(Instant::now());
                let provider = library.clone();
                match tokio::task::spawn_blocking(move || provider.views()).await {
                    Ok(Ok(counts)) => {
                        if let Err(e) = app.store().count_views(library.library_id, &counts) {
                            eprintln!("OrienTube views: {e}")
                        }
                    }
                    Ok(Err(e)) => eprintln!("OrienTube views: {e}"),
                    Err(_) => {}
                }
            }
            let cleanup = app.store().next_cleanup(library.library_id, now());
            if let Ok(Some(id)) = cleanup {
                let provider = library.clone();
                let target = id.clone();
                if let Ok(Ok(())) =
                    tokio::task::spawn_blocking(move || provider.remove(&target)).await
                {
                    let _ = app
                        .store()
                        .db
                        .execute("DELETE FROM tube_cleanup WHERE guid=?1", [id]);
                }
            }
            let next = app.store().next_video(library.library_id, now());
            let Ok(Some((id, title))) = next else { continue };
            let provider = library.clone();
            let screener = app.screener().clone();
            let looked = tokio::task::spawn_blocking(move || -> Result<_> {
                let video = provider.status(&id)?;
                let look = (video.status == 4).then(|| provider.look(&screener, &id, &title));
                Ok((video, look))
            });
            let Ok(Ok((video, look))) = looked.await else { continue };
            let Some(look) = look else {
                if let Err(e) = app.store().update_video(video) {
                    eprintln!("OrienTube status: {e}")
                }
                continue;
            };
            if let Err(e) = &look {
                eprintln!("OrienTube check: {e:#}")
            }
            let judged = app.store().judge_video(video, look, now());
            match judged {
                Ok(Some((title, why))) => app.alerts().event(format!(
                    "🎬 OrienTube held back “{title}”: {why}. Moderators decide in OrienTube under Review."
                )),
                Ok(None) => {}
                Err(e) => eprintln!("OrienTube status: {e}"),
            }
        }
    });
}

// The wallet calls these routes through its native Market bridge, and the
// website's Portal from its own page. No other website, no anonymous previews
// or durable playback URLs. Bind every operation to the account on screen,
// even if it switches mid-request.
fn member(app: &App, headers: &HeaderMap, viewer: i64) -> Result<i64, Failure> {
    let user = app.signed_in(headers)?;
    // A browser says which page asks; the wallet's own requests carry neither.
    let elsewhere = headers.get(header::ORIGIN).is_some_and(|from| from.as_bytes() != app.origin().as_bytes())
        || headers.get("sec-fetch-site").is_some_and(|from| from.as_bytes() != b"same-origin");
    if user != viewer || elsewhere {
        return Err(Failure::Forbidden(
            "Open OrienTube in your signed-in wallet.".into(),
        ));
    }
    if !app.store().wallet_verified(user)? {
        return Err(Failure::Forbidden(
            "Link a verified Orien wallet to watch community videos.".into(),
        ));
    }
    Ok(user)
}

/// With nothing but `viewer`, everyone's newest videos.
#[derive(Deserialize)]
struct Browse {
    viewer: i64,
    /// Only this account's finished videos, by name.
    creator: Option<String>,
    /// Only the viewer's own, unfinished ones too.
    #[serde(default)]
    mine: bool,
    /// Only finished ones by people the viewer follows.
    #[serde(default)]
    following: bool,
    /// Only this video.
    id: Option<String>,
    /// The last video of the page before, for the next one.
    before: Option<String>,
    /// Instead of a list: these videos' words in another language. Part of the
    /// feed's route, so apps that already may read the feed need no update.
    translate: Option<Words>,
    /// Instead of a list, for the same reason: a report, or, for moderators,
    /// what waits for them and what they decide.
    report: Option<review::Reported>,
    #[serde(default)]
    review: bool,
    decide: Option<review::Decided>,
}
#[derive(Deserialize)]
struct Words {
    lang: String,
    ids: Vec<String>,
    /// The descriptions as well as the titles.
    #[serde(default)]
    descriptions: bool,
    /// What this person says about themselves, by name.
    bio: Option<String>,
}
#[derive(Deserialize)]
struct Selection {
    viewer: i64,
    id: String,
    /// The reader's language, to open the player with subtitles in it.
    lang: Option<String>,
}
#[derive(Deserialize)]
struct Draft {
    viewer: i64,
    title: String,
    #[serde(default)]
    description: String,
    /// The language it's in. Wallets from before subtitles don't say.
    language: Option<String>,
}

#[derive(Deserialize)]
struct Edit {
    viewer: i64,
    id: String,
    title: String,
    description: String,
    /// A new thumbnail: a JPEG, PNG or WebP as base64.
    picture: Option<String>,
    /// The language it's in, if its creator changed that.
    language: Option<String>,
}

async fn list(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(input): Json<Browse>,
) -> Answer {
    let viewer = member(&app, &headers, input.viewer)?;
    if let Some(words) = input.translate {
        return translate(app, viewer, words).await;
    }
    if let Some(input) = input.report {
        return review::report(&app, viewer, input);
    }
    if let Some(input) = input.decide {
        return review::decide(&app, viewer, input);
    }
    if input.review {
        return review::list(&app, viewer);
    }
    let code = app.store().creator_code(viewer)?;
    let mut listed = Listed {
        videos: Vec::new(),
        more: false,
    };
    let mut total = None;
    let mut can_upload = false;
    let mut unlimited = false;
    // How many wait for a decision, for moderators only.
    let mut reviews = None;
    if let Some(library) = &app.tube {
        let store = app.store();
        if store.room_founder(viewer)? {
            reviews = Some(store.waiting_reviews(library.library_id)?);
        }
        let owner = match &input.creator {
            _ if input.mine => Some(viewer),
            // Nobody has account 0, so an unknown name lists nothing.
            Some(name) => Some(store.account_by_name(name)?.unwrap_or(0)),
            None => None,
        };
        let pick = Pick {
            owner,
            finished: (input.creator.is_some() || input.following) && !input.mine,
            following: input.following,
            id: input.id.as_deref(),
            before: input.before.as_deref(),
        };
        listed = store.videos(library, viewer, &pick)?;
        if owner.is_some() || input.following {
            total = Some(store.count_videos(library.library_id, viewer, &pick)?);
        }
        can_upload = store.may_upload(viewer).is_ok();
        unlimited = library.unlimited.contains(&code);
    }
    Ok((
        [(header::CACHE_CONTROL, "private, no-store")],
        Json(json!({"configured":app.tube.is_some(),
        "viewer":viewer,"creatorCode":code,"canUpload":can_upload,"unlimited":unlimited,
        "videos":listed.videos,"more":listed.more,"total":total,"reviews":reviews})),
    )
        .into_response())
}

/// Each video's title, and its description if asked for, in the reader's
/// language: null where they are in it already. Left out if not translated yet.
async fn translate(app: Arc<App>, viewer: i64, words: Words) -> Answer {
    let library = app.tube.as_ref().ok_or(Failure::NotFound)?.library_id;
    let bio = match &words.bio {
        Some(name) => app.store().db.query_row(
            "SELECT id FROM accounts WHERE name=?1 COLLATE NOCASE AND id NOT IN (SELECT account FROM suspended)",
            [name], |r| r.get::<_, i64>(0)).optional().map_err(anyhow::Error::from)?,
        None => None,
    };
    let videos: Vec<(i64, String)> = {
        let store = app.store();
        words
            .ids
            .into_iter()
            .take(40)
            .filter_map(|id| Some((store.watchable(library, &id, viewer).ok()?.0, id)))
            .collect()
    };
    let answer = tokio::task::spawn_blocking(move || -> Result<Value> {
        let ids: Vec<i64> = videos.iter().map(|v| v.0).collect();
        let titles = translate_in(&app, Place::TubeTitle, &words.lang, &ids)?;
        let descriptions = if words.descriptions {
            translate_in(&app, Place::TubeDescription, &words.lang, &ids)?
        } else {
            Default::default()
        };
        let mut found = serde_json::Map::new();
        for (row, id) in videos {
            let mut video = serde_json::Map::new();
            for (name, from) in [("title", &titles), ("description", &descriptions)] {
                if let Some(body) = from.get(&row) {
                    video.insert(name.into(), json!(body));
                }
            }
            found.insert(id, Value::Object(video));
        }
        let mut answer = json!({"translations":found});
        if let Some(id) = bio
            && let Some(body) = translate_in(&app, Place::Bio, &words.lang, &[id])?.get(&id)
        {
            answer["bio"] = json!(body);
        }
        Ok(answer)
    })
    .await
    .map_err(|e| Failure::Broken(e.into()))?
    .map_err(refused)?;
    Ok(([(header::CACHE_CONTROL, "private, no-store")], Json(answer)).into_response())
}

impl Store {
    fn watchable(
        &self,
        library: u64,
        id: &str,
        viewer: i64,
    ) -> Result<(i64, i64, String), Failure> {
        if !guid(id) {
            return Err(Failure::NotFound);
        }
        self.db.query_row(
            // Moderators also watch what is held back, whoever blocked whom.
            "SELECT v.id,v.owner,v.description FROM tube_video v WHERE guid=?1 AND library=?2 AND ((state='ready'
           AND owner NOT IN (SELECT account FROM suspended)
           AND NOT EXISTS(SELECT 1 FROM blocks WHERE (blocker=?3 AND blocked=v.owner) OR (blocked=?3 AND blocker=v.owner)))
           OR (state IN ('ready','held') AND EXISTS(SELECT 1 FROM room_founder WHERE account=?3)))",
            params![id, library, viewer],
            |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?)),
        )
        .optional()
        .map_err(anyhow::Error::from)?
        .ok_or(Failure::NotFound)
    }
}

async fn watch_video(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(input): Json<Selection>,
) -> Answer {
    let viewer = member(&app, &headers, input.viewer)?;
    let library = app.tube.as_ref().ok_or(Failure::NotFound)?;
    let (description, captions) = {
        let store = app.store();
        let (row, _, description) = store.watchable(library.library_id, &input.id, viewer)?;
        let captions = match &input.lang {
            Some(lang) => store.captions_for(row, lang)?,
            None => None,
        };
        (description, captions)
    };
    let mut player = library.player(&input.id, now() + 300, description);
    player["captions"] = json!(captions);
    Ok((
        [(header::CACHE_CONTROL, "private, no-store")],
        Json(player),
    )
        .into_response())
}

fn unavailable() -> Failure {
    Failure::Unavailable("Bunny Stream is unavailable. Try again shortly.".into())
}

fn checked_text(title: &str, description: &str) -> Result<(String, String), Failure> {
    let title = clean_text(title).trim().to_owned();
    if title.is_empty() || title.contains('\n') || title.chars().count() > 100 {
        return Err(Failure::Refused(
            "Give the video a title of 1 to 100 characters.".into(),
        ));
    }
    let description = clean_text(description);
    if description.chars().count() > 2000 {
        return Err(Failure::Refused(
            "Keep the video description to 2,000 characters or fewer.".into(),
        ));
    }
    Ok((title, description))
}

async fn create(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(draft): Json<Draft>,
) -> Answer {
    let owner = member(&app, &headers, draft.viewer)?;
    let library = app
        .tube
        .clone()
        .ok_or_else(|| Failure::Unavailable("Publishing is not configured.".into()))?;
    let code = app.store().creator_code(owner)?;
    let (daily, seconds) = if library.unlimited.contains(&code) {
        (i64::MAX, LONG_UPLOAD_SECONDS)
    } else {
        (DAILY_UPLOADS, UPLOAD_SECONDS)
    };
    app.store().may_upload(owner).map_err(refused)?;
    let (title, description) = checked_text(&draft.title, &draft.description)?;
    let said = (title.clone(), description.clone());
    screened(&app, "video", move |s| s.video_words(&said.0, &said.1)).await?;
    let row = app
        .store()
        .reserve_video(
            owner,
            library.library_id,
            &title,
            &description,
            now(),
            daily,
        )?
        .ok_or_else(|| {
            Failure::Refused("You’ve reached the limit of 10 uploads in 24 hours.".into())
        })?;
    let provider = library.clone();
    let id = tokio::task::spawn_blocking(move || provider.create(&title))
        .await
        .map_err(|_| unavailable())?
        .map_err(|_| unavailable())?;
    let expires = now() + seconds;
    let language = draft.language.filter(|lang| crate::translate::language(lang).is_some());
    let stored = app.store().db.execute(
        "UPDATE tube_video SET guid=?1,state='processing',expires=?3,language=?4 WHERE id=?2",
        params![id, row, expires, language],
    );
    if !matches!(stored, Ok(1)) {
        let _ = tokio::task::spawn_blocking(move || library.remove(&id)).await;
        return Err(unavailable());
    }
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(library.ticket(&id, expires)),
    )
        .into_response())
}

async fn edit(State(app): State<Arc<App>>, headers: HeaderMap, Json(input): Json<Edit>) -> Answer {
    let owner = member(&app, &headers, input.viewer)?;
    let library = app.tube.clone().ok_or(Failure::NotFound)?;
    let id = input.id;
    if !guid(&id) {
        return Err(Failure::NotFound);
    }
    let _writer = app.writers.lock(owner).await;
    let before = {
        let store = app.store();
        let video = store
            .own_video(library.library_id, &id, owner)?
            .ok_or(Failure::NotFound)?;
        store.posting_open(owner, now()).map_err(refused)?;
        video
    };
    let (title, description) = checked_text(&input.title, &input.description)?;
    if input.picture.is_some() && !before.ready {
        return Err(Failure::Refused(
            "You can change the thumbnail when the video finishes processing.".into(),
        ));
    }
    let picture = match input.picture {
        None => None,
        Some(data) => {
            let bytes = STANDARD
                .decode(data)
                .map_err(|_| Failure::Refused("That thumbnail could not be read.".into()))?;
            let jpeg = tokio::task::spawn_blocking(move || images::video_poster(&bytes))
                .await
                .map_err(|e| Failure::Broken(e.into()))?
                .map_err(refused)?;
            Some(jpeg)
        }
    };
    let renamed = title != before.title;
    let described = description != before.description;
    if renamed || described {
        let said = (title.clone(), description.clone());
        screened(&app, "video", move |s| s.video_words(&said.0, &said.1)).await?;
    }
    let mut poster = None;
    if let Some(jpeg) = picture {
        let look = jpeg.clone();
        screened(&app, "picture", move |s| s.picture(&look)).await?;
        // Screening can take seconds. Recheck before anything changes at Bunny.
        member(&app, &headers, owner)?;
        app.store()
            .own_video(library.library_id, &id, owner)?
            .ok_or(Failure::NotFound)?;
        let (provider, target) = (library.clone(), id.clone());
        poster = tokio::task::spawn_blocking(move || provider.set_poster(&target, &jpeg))
            .await
            .map_err(|_| unavailable())?
            .map_err(|_| unavailable())?;
    }
    member(&app, &headers, owner)?;
    let poster = app
        .store()
        .edit_video(
            library.library_id,
            &id,
            owner,
            &title,
            &description,
            poster.as_deref(),
        )?
        .ok_or(Failure::NotFound)?
        .and_then(|file| library.poster(&id, &file, now() + 900).ok());
    {
        let store = app.store();
        store.forget_words(&id, renamed, described)?;
        if let Some(lang) = &input.language {
            store.set_video_language(&id, owner, lang).map_err(refused)?;
        }
    }
    if renamed {
        // Members only see Market's title. Bunny's copy is for the operator.
        let (target, name) = (id.clone(), title.clone());
        tokio::task::spawn_blocking(move || {
            if let Err(e) = library.rename(&target, &name) {
                eprintln!("OrienTube title: {e}")
            }
        });
    }
    Ok((
        [(header::CACHE_CONTROL, "private, no-store")],
        Json(json!({"id":id,"title":title,"description":description,"poster":poster})),
    )
        .into_response())
}

async fn remove(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(input): Json<Selection>,
) -> Answer {
    let owner = member(&app, &headers, input.viewer)?;
    let id = input.id;
    let library = app.tube.clone().ok_or(Failure::NotFound)?;
    if !guid(&id) {
        return Err(Failure::NotFound);
    }
    // Gone from Orien at once, whatever state it's in.
    let store = app.store();
    let row: i64 = store
        .db
        .query_row(
            "SELECT id FROM tube_video WHERE guid=?1 AND owner=?2 AND library=?3 AND state!='removed'",
            params![id, owner, library.library_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(anyhow::Error::from)?
        .ok_or(Failure::NotFound)?;
    store.erase_video(row)?;
    Ok(Json(json!({"removed":true})).into_response())
}

pub(crate) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/orientube/feed", post(list))
        .route("/api/market/orientube/comments", post(comments::handle))
        .route("/api/market/orientube/watch", post(watch_video))
        .route("/api/market/orientube/upload", post(create))
        .route(
            "/api/market/orientube/edit",
            post(edit).layer(DefaultBodyLimit::max(EDIT_LIMIT)),
        )
        .route("/api/market/orientube/remove", post(remove))
        .layer(DefaultBodyLimit::max(16 * 1024))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::{COOKIE, sign_in_for_tests},
        images::Folder,
        mail::Mailer,
        screen::Screener,
        wallets::Fake,
    };
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;
    const ID: &str = "12345678-1234-1234-1234-123456789abc";

    fn library() -> Library {
        Library {
            library_id: 12,
            api_key: "test-only-secret".into(),
            token_key: "test-playback-key".into(),
            cdn_token_key: None,
            cdn_hostname: "vz-test.b-cdn.net".into(),
            _creator_codes: vec![],
            unlimited: vec![],
        }
    }

    #[test]
    fn titles_translated_before_song_names_were_are_made_again_once() {
        let store = Store::in_memory().unwrap();
        let owner = store.create_account("Creator", "one").unwrap().id;
        store.db.execute("INSERT INTO tube_video(id,library,owner,title,created) VALUES (1,12,?1,'Clip',1)", [owner]).unwrap();
        let keep = || store.db.execute("INSERT INTO tube_title_translations VALUES (1,'ja','Clip',1)", []).unwrap();
        let kept = || store.db.query_row("SELECT count(*) FROM tube_title_translations", [], |r| r.get::<_, i64>(0)).unwrap();
        keep();
        store.create_video_table().unwrap();
        assert_eq!(kept(), 1, "a database already repaired keeps its translations");
        store.db.execute("DELETE FROM translation_repairs WHERE name='song-names-2026-12-21'", []).unwrap();
        store.create_video_table().unwrap();
        assert_eq!(kept(), 0);
        keep();
        store.create_video_table().unwrap();
        assert_eq!(kept(), 1);
    }

    #[test]
    fn views_come_from_bunny_and_some_creators_have_no_daily_limit() {
        let page: ViewsPage = serde_json::from_value(json!({"totalItems":2,"items":[
            {"guid":ID,"views":41,"title":"Clip"},{"guid":"elsewhere","views":7}]}))
        .unwrap();
        let store = Store::in_memory().unwrap();
        let owner = store.create_account("Creator", "one").unwrap().id;
        for _ in 0..DAILY_UPLOADS + 5 {
            assert!(
                store
                    .reserve_video(owner, 12, "Clip", "", 100_000, i64::MAX)
                    .unwrap()
                    .is_some()
            );
        }
        assert!(
            store
                .reserve_video(owner, 12, "Clip", "", 100_000, DAILY_UPLOADS)
                .unwrap()
                .is_none()
        );
        store
            .db
            .execute(
                "UPDATE tube_video SET guid=?1,state='ready' WHERE id=1",
                [ID],
            )
            .unwrap();
        let views = || {
            store
                .videos(&library(), owner, &Pick::default())
                .unwrap()
                .videos[0]["views"]
                .clone()
        };
        assert_eq!(views(), 0);
        store.count_views(12, &page.items).unwrap();
        assert_eq!(views(), 41);
    }

    #[test]
    fn a_video_that_never_arrived_says_so_and_fails_when_its_permission_ends() {
        let store = Store::in_memory().unwrap();
        let lib = library();
        let owner = store.create_account("Creator", "one").unwrap().id;
        let add = |guid: &str, created: u64| {
            store.db.execute(
                "INSERT INTO tube_video(owner,library,guid,title,created,state) VALUES(?1,12,?2,'Clip',?3,'processing')",
                params![owner, guid, created],
            ).unwrap();
        };
        let update = |guid: &str, status| {
            store
                .update_video(VideoStatus {
                    guid: guid.into(),
                    video_library_id: 12,
                    status,
                    length: None,
                    thumbnail_file_name: None,
                })
                .unwrap()
        };
        let seen = |guid: &str| {
            let pick = Pick {
                id: Some(guid),
                ..Pick::default()
            };
            let video = store.videos(&lib, owner, &pick).unwrap().videos.remove(0);
            (
                video["state"].as_str().unwrap().to_owned(),
                video["waiting"] == true,
            )
        };
        let other = ID.replace(char::is_numeric, "0");
        add(ID, now() - UPLOAD_SECONDS);
        add(&other, now() - UPLOAD_SECONDS - 700);
        update(ID, 0);
        assert_eq!(seen(ID), ("processing".into(), true));
        // Encoding may take longer than the permission lasts.
        update(&other, 3);
        assert_eq!(seen(&other), ("processing".into(), false));
        store
            .db
            .execute("UPDATE tube_video SET arrived=0", [])
            .unwrap();
        update(&other, 0);
        assert_eq!(seen(&other), ("failed".into(), false));
        // A longer permission keeps it waiting for longer.
        store
            .db
            .execute(
                "UPDATE tube_video SET state='processing',expires=?1 WHERE guid=?2",
                params![now(), other],
            )
            .unwrap();
        update(&other, 0);
        assert_eq!(seen(&other), ("processing".into(), true));
    }

    #[test]
    fn pending_is_private_and_only_a_finished_video_can_appear() {
        let store = Store::in_memory().unwrap();
        let lib = library();
        let owner = store.create_account("Creator", "one").unwrap().id;
        let seen = |viewer| store.videos(&lib, viewer, &Pick::default()).unwrap().videos;
        let id = store
            .reserve_video(owner, 12, "First post", "", 100_000, DAILY_UPLOADS)
            .unwrap()
            .unwrap();
        store
            .db
            .execute(
                "UPDATE tube_video SET guid=?1,state='processing' WHERE id=?2",
                params![ID, id],
            )
            .unwrap();
        assert_eq!(seen(owner).len(), 1);
        assert!(seen(owner + 1).is_empty());
        assert_eq!(store.next_video(12, 100_010).unwrap().map(|v| v.0).as_deref(), Some(ID));
        assert!(store.next_video(12, 100_011).unwrap().is_none());
        let update = |status| {
            store
                .update_video(VideoStatus {
                    guid: ID.into(),
                    video_library_id: 12,
                    status,
                    length: Some(61),
                    thumbnail_file_name: Some("poster.jpg".into()),
                })
                .unwrap()
        };
        update(3);
        assert!(seen(owner + 1).is_empty());
        update(4);
        let feed = seen(owner + 1);
        assert_eq!(feed[0]["seconds"], 61);
        assert!(feed[0]["poster"].as_str().unwrap().starts_with(&format!(
            "https://vz-test.b-cdn.net/{ID}/poster.jpg?token=HS256-"
        )));
        assert_eq!(feed[0]["mine"], false);
        assert!(store.next_video(12, 100_030).unwrap().is_none());
        for _ in 1..DAILY_UPLOADS {
            assert!(
                store
                    .reserve_video(owner, 12, "Test", "", 100_001, DAILY_UPLOADS)
                    .unwrap()
                    .is_some()
            )
        }
        assert!(
            store
                .reserve_video(owner, 12, "Test", "", 100_002, DAILY_UPLOADS)
                .unwrap()
                .is_none()
        );
        assert!(
            store
                .reserve_video(owner, 12, "Test", "", 200_002, DAILY_UPLOADS)
                .unwrap()
                .is_some()
        );
        let code = store.creator_code(owner).unwrap();
        assert_eq!(code, "2beca3690a7da0af90a2");
        store.delete_account(owner).unwrap();
        assert_eq!(
            store.next_cleanup(12, 200_003).unwrap().as_deref(),
            Some(ID)
        );
        assert!(store.next_cleanup(12, 200_004).unwrap().is_none());
        let next = store.create_account("New_user", "other").unwrap().id;
        assert_ne!(store.creator_code(next).unwrap(), code);
    }

    #[tokio::test]
    async fn a_creators_list_reaches_every_video_of_theirs() {
        let folder = Folder::open(&std::env::temp_dir().join("orientube-list-tests")).unwrap();
        let mut app = App::new(
            Store::in_memory().unwrap(),
            folder,
            "https://orien.network",
            true,
            Mailer::log_only(),
            Screener::off(),
            Arc::new(Fake::default()),
            &format!("{:064x}", 1),
        )
        .unwrap();
        let a = sign_in_for_tests(&app, "First");
        let b = sign_in_for_tests(&app, "Second");
        let owner = app.store().session(&a).unwrap().unwrap();
        let other = app.store().session(&b).unwrap().unwrap();
        let name: String = app
            .store()
            .db
            .query_row("SELECT name FROM accounts WHERE id=?1", [owner], |r| {
                r.get(0)
            })
            .unwrap();
        app.tube = Some(Arc::new(library()));
        let video = |n: usize| format!("00000000-0000-4000-8000-{n:012}");
        let add = |n: usize, who: i64, state: &str| {
            app.store().db.execute(
                "INSERT INTO tube_video(owner,library,guid,title,created,state) VALUES(?1,12,?2,'Clip',?3,?4)",
                params![who, video(n), n as i64, state],
            ).unwrap();
        };
        // 250 finished ones, one still processing, then 210 newer ones by someone else.
        (0..250).for_each(|n| add(n, owner, "ready"));
        add(250, owner, "processing");
        (300..510).for_each(|n| add(n, other, "ready"));
        let app = Arc::new(app);
        let api = routes().with_state(app.clone());
        let feed = |who: &str, body: Value| {
            let req = Request::builder()
                .uri("/api/market/orientube/feed")
                .method("POST")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, format!("{COOKIE}={who}"))
                .body(Body::from(body.to_string()))
                .unwrap();
            let api = api.clone();
            async move {
                let res = api.oneshot(req).await.unwrap();
                assert_eq!(res.status(), StatusCode::OK);
                let bytes = axum::body::to_bytes(res.into_body(), 1 << 20)
                    .await
                    .unwrap();
                serde_json::from_slice::<Value>(&bytes).unwrap()
            }
        };
        let ids = |answer: &Value| -> Vec<String> {
            answer["videos"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v["id"].as_str().unwrap().to_owned())
                .collect()
        };
        let newest = |from: usize, to: usize| (to..=from).rev().map(video).collect::<Vec<_>>();

        // Everyone's newest holds none of theirs.
        let all = feed(&b, json!({"viewer":other})).await;
        assert_eq!(ids(&all), newest(509, 310));
        assert!(all["total"].is_null());

        // Their own list, in two pages, by name in any case.
        let by = name.to_uppercase();
        let first = feed(&b, json!({"viewer":other,"creator":by})).await;
        assert_eq!(ids(&first), newest(249, 50));
        assert_eq!(
            (&first["more"], &first["total"]),
            (&json!(true), &json!(250))
        );
        let rest = feed(&b, json!({"viewer":other,"creator":by,"before":video(50)})).await;
        assert_eq!(ids(&rest), newest(49, 0));
        assert_eq!(
            (&rest["more"], &rest["total"]),
            (&json!(false), &json!(250))
        );

        // The one still processing shows only in their own My videos.
        let page = feed(&a, json!({"viewer":owner,"creator":name})).await;
        assert_eq!(
            (&page["total"], ids(&page)[0].clone()),
            (&json!(250), video(249))
        );
        let mine = feed(&a, json!({"viewer":owner,"mine":true})).await;
        assert_eq!(
            (&mine["total"], ids(&mine)[0].clone()),
            (&json!(251), video(250))
        );

        // One old video by itself, and names nobody has.
        let one = feed(&b, json!({"viewer":other,"id":video(3)})).await;
        assert_eq!(ids(&one), [video(3)]);
        let hidden = feed(&b, json!({"viewer":other,"id":video(250)})).await;
        assert!(ids(&hidden).is_empty());
        let nobody = feed(&b, json!({"viewer":other,"creator":"nobody_here"})).await;
        assert_eq!((ids(&nobody).len(), &nobody["total"]), (0, &json!(0)));

        // A block hides them all, here too.
        app.store()
            .db
            .execute(
                "INSERT INTO blocks(blocker,blocked) VALUES(?1,?2)",
                params![owner, other],
            )
            .unwrap();
        let blocked = feed(&b, json!({"viewer":other,"creator":name})).await;
        assert_eq!((ids(&blocked).len(), &blocked["total"]), (0, &json!(0)));
    }

    #[test]
    fn following_someone_lists_their_videos_and_rings_the_bell_for_new_ones() {
        let store = Store::in_memory().unwrap();
        let lib = library();
        let account = |name: &str| store.create_account(name, name).unwrap().id;
        let (fan, maker, stranger) = (account("Fan"), account("Maker"), account("Stranger"));
        let video = |n: usize| format!("00000000-0000-4000-8000-{n:012}");
        let add = |n: usize, who: i64| {
            store.db.execute(
                "INSERT INTO tube_video(owner,library,guid,title,created,state) VALUES(?1,12,?2,?3,1,'processing')",
                params![who, video(n), format!("Clip {n}")],
            ).unwrap();
        };
        let finish = |n: usize| {
            store
                .update_video(VideoStatus {
                    guid: video(n),
                    video_library_id: 12,
                    status: 4,
                    length: Some(9),
                    thumbnail_file_name: None,
                })
                .unwrap()
        };
        let pick = Pick {
            finished: true,
            following: true,
            ..Pick::default()
        };
        let listed = || -> Vec<String> {
            let found = store.videos(&lib, fan, &pick).unwrap().videos;
            assert_eq!(
                store.count_videos(12, fan, &pick).unwrap(),
                found.len() as i64
            );
            found
                .iter()
                .map(|v| v["id"].as_str().unwrap().to_owned())
                .collect()
        };
        let rung = || store.video_notices(12, fan, 0, 0).unwrap();

        // One from before the follow, one a stranger's.
        add(1, maker);
        finish(1);
        store
            .db
            .execute("UPDATE tube_video SET published=published-100", [])
            .unwrap();
        add(2, stranger);
        finish(2);
        assert!(listed().is_empty());
        store.follow(fan, maker, true).unwrap();
        assert_eq!(listed(), [video(1)]);
        assert!(rung().is_empty(), "older than the follow");

        // A new one counts from when it can be watched, not from its upload.
        add(3, maker);
        assert_eq!(listed(), [video(1)]);
        assert!(rung().is_empty());
        finish(3);
        assert_eq!(listed(), [video(3), video(1)]);
        let lines = rung();
        assert_eq!(lines.len(), 1);
        assert_eq!(
            (&lines[0]["video"], &lines[0]["text"], &lines[0]["unseen"]),
            (&json!(video(3)), &json!("Clip 3"), &json!(true))
        );
        assert_eq!(lines[0]["people"][0]["name"], "Maker");
        assert_eq!(
            store.video_notices(12, fan, 0, now() + 1).unwrap()[0]["unseen"],
            false
        );
        assert!(store.video_notices(13, fan, 0, 0).unwrap().is_empty());

        // Only bells that ask for videos have them.
        let has = |lines: Vec<Value>| lines.iter().any(|l| l["kind"] == "video");
        assert!(!has(store
            .notices_social(fan, true, true, true, true)
            .unwrap()));
        assert!(has(store
            .notices_watching(fan, true, true, true, true, Some(12))
            .unwrap()));

        // Removed, blocked or unfollowed, it's gone from both.
        store
            .db
            .execute(
                "INSERT INTO blocks(blocker,blocked) VALUES(?1,?2)",
                [maker, fan],
            )
            .unwrap();
        assert!(listed().is_empty() && rung().is_empty());
        store.db.execute("DELETE FROM blocks", []).unwrap();
        store
            .db
            .execute(
                "UPDATE tube_video SET state='removed' WHERE guid=?1",
                [video(3)],
            )
            .unwrap();
        assert!(rung().is_empty());
        store.follow(fan, maker, false).unwrap();
        assert!(listed().is_empty());
    }

    #[test]
    fn ticket_is_bound_to_video_and_expiration() {
        let lib = library();
        let ticket = lib.ticket(ID, 123);
        assert!(!ticket.to_string().contains(&lib.api_key));
        assert_eq!(
            ticket["signature"],
            hex::encode(openssl::sha::sha256(
                format!("12test-only-secret123{ID}").as_bytes()
            ))
        );
        assert_ne!(ticket["signature"], lib.ticket(ID, 456)["signature"]);
        assert!(guid(ID));
        assert!(!guid("../library"));
    }

    #[tokio::test]
    async fn words_are_translated_for_those_who_can_see_them_and_again_after_an_edit() {
        let folder = Folder::open(&std::env::temp_dir().join("orientube-words-tests")).unwrap();
        let mut app = App::new(
            Store::in_memory().unwrap(),
            folder,
            "https://orien.network",
            true,
            Mailer::log_only(),
            Screener::off(),
            Arc::new(Fake::default()),
            &format!("{:064x}", 1),
        )
        .unwrap()
        .with_translator(crate::translate::Translator::ForTests);
        let a = sign_in_for_tests(&app, "First");
        let b = sign_in_for_tests(&app, "Second");
        let owner = app.store().session(&a).unwrap().unwrap();
        let other = app.store().session(&b).unwrap().unwrap();
        app.tube = Some(Arc::new(library()));
        {
            let store = app.store();
            store.db.execute("INSERT INTO tube_video(owner,library,guid,title,description,created,state) VALUES(?1,12,?2,'Clip','same',1,'ready')",params![owner,ID]).unwrap();
            store.db.execute("INSERT INTO tube_comment(id,video,author,body,created) VALUES(7,1,?1,'Nice',1)",[owner]).unwrap();
            store
                .db
                .execute(
                    "UPDATE accounts SET bio='I make films' WHERE id=?1",
                    [owner],
                )
                .unwrap();
        }
        let name: String = app
            .store()
            .db
            .query_row("SELECT name FROM accounts WHERE id=?1", [owner], |r| {
                r.get(0)
            })
            .unwrap();
        let app = Arc::new(app);
        let api = routes().with_state(app.clone());
        let send = |action: &str, body: Value| {
            let req = Request::builder()
                .uri(format!("/api/market/orientube/{action}"))
                .method("POST")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, format!("{COOKIE}={b}"))
                .body(Body::from(body.to_string()))
                .unwrap();
            let api = api.clone();
            async move {
                let res = api.oneshot(req).await.unwrap();
                let bytes = axum::body::to_bytes(res.into_body(), 1 << 20)
                    .await
                    .unwrap();
                serde_json::from_slice::<Value>(&bytes).unwrap_or_default()
            }
        };
        let words = || {
            send(
                "feed",
                json!({"viewer":other,"translate":{"lang":"ja","ids":[ID,"nothing"],"descriptions":true,"bio":name}}),
            )
        };
        let comments = || {
            send(
                "comments",
                json!({"viewer":other,"id":ID,"action":"translate","lang":"ja","ids":[7,8]}),
            )
        };
        let answer = words().await;
        assert_eq!(
            answer["translations"],
            json!({ID:{"title":"[ja] Clip","description":null}})
        );
        assert_eq!(answer["bio"], "[ja] I make films");
        assert_eq!(comments().await["translations"], json!({"7":"[ja] Nice"}));
        {
            let store = app.store();
            store
                .edit_video(12, ID, owner, "Renamed", "same", None)
                .unwrap();
            store.forget_words(ID, true, false).unwrap();
            store
                .db
                .execute("UPDATE accounts SET bio='same' WHERE id=?1", [owner])
                .unwrap();
        }
        let answer = words().await;
        assert_eq!(answer["translations"][ID]["title"], "[ja] Renamed");
        assert_eq!(answer["bio"], Value::Null);
        // Someone the creator blocked gets nothing, not even what was kept.
        app.store().block_account(owner, other, true).unwrap();
        assert_eq!(words().await["translations"], json!({}));
        assert!(comments().await["translations"].is_null());
    }

    #[tokio::test]
    async fn only_the_owner_can_edit_and_only_they_get_the_description_in_the_feed() {
        let folder = Folder::open(&std::env::temp_dir().join("orientube-edit-tests")).unwrap();
        let mut app = App::new(
            Store::in_memory().unwrap(),
            folder,
            "https://orien.network",
            true,
            Mailer::log_only(),
            Screener::refusing_for_tests("forbidden"),
            Arc::new(Fake::default()),
            &format!("{:064x}", 1),
        )
        .unwrap();
        let a = sign_in_for_tests(&app, "First");
        let b = sign_in_for_tests(&app, "Second");
        let owner = app.store().session(&a).unwrap().unwrap();
        let other = app.store().session(&b).unwrap().unwrap();
        app.tube = Some(Arc::new(library()));
        let row = app
            .store()
            .reserve_video(owner, 12, "Clip", "Before", 1, DAILY_UPLOADS)
            .unwrap()
            .unwrap();
        app.store()
            .db
            .execute(
                "UPDATE tube_video SET guid=?1,state='ready',poster='old.jpg' WHERE id=?2",
                params![ID, row],
            )
            .unwrap();
        let app = Arc::new(app);
        let api = routes().with_state(app.clone());
        let send = |who: &str, action: &str, body: Value| {
            let req = Request::builder()
                .uri(format!("/api/market/orientube/{action}"))
                .method("POST")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, format!("{COOKIE}={who}"))
                .body(Body::from(body.to_string()))
                .unwrap();
            let api = api.clone();
            async move {
                let res = api.oneshot(req).await.unwrap();
                let status = res.status();
                let bytes = axum::body::to_bytes(res.into_body(), 1 << 20)
                    .await
                    .unwrap();
                (
                    status,
                    serde_json::from_slice::<Value>(&bytes).unwrap_or_default(),
                )
            }
        };
        // The title stays the same throughout: a new one is also sent to Bunny.
        let text = |viewer: i64, title: &str, description: &str| json!({"viewer":viewer,"id":ID,"title":title,"description":description});
        for (who, body, status) in [
            (&b, text(other, "Clip", "Mine now"), StatusCode::NOT_FOUND),
            (&b, text(owner, "Clip", "Mine now"), StatusCode::FORBIDDEN),
            (&a, text(owner, " ", "After"), StatusCode::BAD_REQUEST),
            (
                &a,
                text(owner, &"x".repeat(101), "After"),
                StatusCode::BAD_REQUEST,
            ),
            (
                &a,
                text(owner, "Clip", &"x".repeat(2001)),
                StatusCode::BAD_REQUEST,
            ),
            (
                &a,
                text(owner, "Clip", "a forbidden word"),
                StatusCode::BAD_REQUEST,
            ),
            (
                &a,
                json!({"viewer":owner,"id":"../library","title":"Clip","description":""}),
                StatusCode::NOT_FOUND,
            ),
        ] {
            assert_eq!(send(who, "edit", body).await.0, status);
        }
        let (_, feed) = send(&a, "feed", json!({"viewer":owner})).await;
        assert_eq!(feed["videos"][0]["description"], "Before");

        let (status, saved) = send(&a, "edit", text(owner, " Clip ", "After\nit")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(saved["title"], "Clip");
        assert_eq!(saved["description"], "After\nit");
        assert!(
            saved["poster"]
                .as_str()
                .unwrap()
                .contains("/old.jpg?token=")
        );
        let (_, feed) = send(&a, "feed", json!({"viewer":owner})).await;
        assert_eq!(feed["videos"][0]["description"], "After\nit");
        let (_, feed) = send(&b, "feed", json!({"viewer":other})).await;
        assert_eq!(feed["videos"][0]["title"], "Clip");
        assert!(feed["videos"][0]["description"].is_null());

        // Bigger than the other routes take, and refused for what it is.
        let picture = |data: String| json!({"viewer":owner,"id":ID,"title":"Clip","description":"With a picture","picture":data});
        for data in ["not base64!".to_owned(), STANDARD.encode([7u8; 60_000])] {
            assert_eq!(
                send(&a, "edit", picture(data)).await.0,
                StatusCode::BAD_REQUEST
            );
        }
        assert_eq!(
            send(&a, "edit", picture("A".repeat(EDIT_LIMIT))).await.0,
            StatusCode::PAYLOAD_TOO_LARGE
        );

        app.store()
            .db
            .execute("UPDATE tube_video SET state='processing'", [])
            .unwrap();
        let (status, answer) = send(&a, "edit", picture(STANDARD.encode("x"))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(answer["error"].as_str().unwrap().contains("processing"));
        assert_eq!(
            send(&a, "edit", text(owner, "Clip", "While waiting"))
                .await
                .0,
            StatusCode::OK
        );
        for state in ["failed", "removed"] {
            app.store()
                .db
                .execute("UPDATE tube_video SET state=?1", [state])
                .unwrap();
            assert_eq!(
                send(&a, "edit", text(owner, "Clip", "")).await.0,
                StatusCode::NOT_FOUND
            );
        }
    }

    #[test]
    fn an_edit_keeps_the_poster_unless_there_is_a_new_one() {
        let store = Store::in_memory().unwrap();
        let owner = store.create_account("Creator", "one").unwrap().id;
        store.db.execute("INSERT INTO tube_video(owner,library,guid,title,created,state,poster) VALUES(?1,12,?2,'Old',1,'ready','old.jpg')", params![owner, ID]).unwrap();
        let edit = |library, who, poster| {
            store
                .edit_video(library, ID, who, "New", "Text", poster)
                .unwrap()
        };
        assert_eq!(edit(13, owner, None), None);
        assert_eq!(edit(12, owner + 1, None), None);
        assert_eq!(
            store.own_video(12, ID, owner).unwrap().unwrap().title,
            "Old"
        );
        assert_eq!(edit(12, owner, None), Some(Some("old.jpg".into())));
        assert_eq!(
            edit(12, owner, Some("new.jpg")),
            Some(Some("new.jpg".into()))
        );
        let video = store.own_video(12, ID, owner).unwrap().unwrap();
        assert_eq!((&*video.title, &*video.description), ("New", "Text"));
        assert_eq!(poster_file(Some("../x".into())), None);
    }

    #[tokio::test]
    async fn any_member_uploads_unless_banned_and_removal_requires_ownership() {
        let folder = Folder::open(&std::env::temp_dir().join("orientube-api-tests")).unwrap();
        let mut app = App::new(
            Store::in_memory().unwrap(),
            folder,
            "https://orien.network",
            true,
            Mailer::log_only(),
            Screener::off(),
            Arc::new(Fake::default()),
            &format!("{:064x}", 1),
        )
        .unwrap();
        let a = sign_in_for_tests(&app, "First");
        let b = sign_in_for_tests(&app, "Second");
        let owner = app.store().session(&a).unwrap().unwrap();
        let other = app.store().session(&b).unwrap().unwrap();
        app.tube = Some(Arc::new(library()));
        let chat = sign_in_for_tests(&app, "ChatHelper");
        let chat_id = app.store().session(&chat).unwrap().unwrap();
        app.store().room_set_moderator(chat_id, true).unwrap();
        app.store().room_ban(Some(chat_id), other, "spam").unwrap();
        assert!(app.store().may_upload(other).is_err());
        app.store().room_unban(Some(chat_id), other).unwrap();
        assert!(app.store().may_upload(other).is_ok());
        app.store().room_ban(None, other, "spam").unwrap();
        let row = app
            .store()
            .reserve_video(owner, 12, "Clip", "One\nTwo 🎬", 1, DAILY_UPLOADS)
            .unwrap()
            .unwrap();
        app.store()
            .db
            .execute(
                "UPDATE tube_video SET guid=?1,state='ready' WHERE id=?2",
                params![ID, row],
            )
            .unwrap();
        let unverified = app.store().create_account("Third", "unlinked").unwrap().id;
        let session = app.store().start_session(unverified).unwrap();
        let app = Arc::new(app);
        let api = routes().with_state(app.clone());
        // The Portal's page on orien.network may ask; no other page may.
        for (origin, site, status) in [
            ("https://orien.network", "same-origin", StatusCode::OK),
            ("https://orien.network.example", "same-origin", StatusCode::FORBIDDEN),
            ("http://orien.network", "cross-site", StatusCode::FORBIDDEN),
            ("https://explorer.orien.network", "same-site", StatusCode::FORBIDDEN),
            ("https://orien.network", "cross-site", StatusCode::FORBIDDEN),
            ("null", "cross-site", StatusCode::FORBIDDEN),
        ] {
            for action in ["feed", "watch", "comments"] {
                let req = Request::builder()
                    .uri(format!("/api/market/orientube/{action}"))
                    .method("POST")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, format!("{COOKIE}={a}"))
                    .header(header::ORIGIN, origin)
                    .header("sec-fetch-site", site)
                    .body(Body::from(
                        json!({"viewer":owner,"id":ID,"action":"list"}).to_string(),
                    ))
                    .unwrap();
                assert_eq!(
                    api.clone().oneshot(req).await.unwrap().status(),
                    status,
                    "{action} from {origin}, {site}"
                );
            }
        }
        for (who, viewer, action, status) in [
            (&session[..], unverified, "comments", StatusCode::FORBIDDEN),
            ("", owner, "comments", StatusCode::UNAUTHORIZED),
            (&b[..], owner, "comments", StatusCode::FORBIDDEN),
            (&b[..], other, "comments", StatusCode::OK),
            (&session[..], unverified, "feed", StatusCode::FORBIDDEN),
            (&session[..], unverified, "watch", StatusCode::FORBIDDEN),
            ("", owner, "feed", StatusCode::UNAUTHORIZED),
            ("", owner, "watch", StatusCode::UNAUTHORIZED),
            (&b[..], owner, "feed", StatusCode::FORBIDDEN),
            (&a[..], owner, "feed", StatusCode::OK),
            (&a[..], owner, "watch", StatusCode::OK),
            (&b[..], other, "upload", StatusCode::BAD_REQUEST),
            (&session[..], unverified, "upload", StatusCode::FORBIDDEN),
            (&a[..], owner, "upload", StatusCode::BAD_REQUEST),
            (&b[..], other, "remove", StatusCode::NOT_FOUND),
        ] {
            let req = Request::builder()
                .uri(format!("/api/market/orientube/{action}"))
                .method("POST")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, format!("{COOKIE}={who}"))
                .body(Body::from(
                    json!({"viewer":viewer,"id":ID,"title":" ","action":"list"}).to_string(),
                ))
                .unwrap();
            let res = api.clone().oneshot(req).await.unwrap();
            assert_eq!(res.status(), status);
            let bytes = axum::body::to_bytes(res.into_body(), 1 << 20)
                .await
                .unwrap();
            let data = String::from_utf8(bytes.to_vec()).unwrap();
            assert!(!data.contains("test-only-secret") && !data.contains("test-playback-key"));
            if action == "upload" && status == StatusCode::BAD_REQUEST {
                // The banned one is told so. The other gets as far as the title.
                assert_eq!(data.contains("can’t upload"), viewer == other, "{data}");
            }
            if status == StatusCode::OK && action == "watch" {
                let ticket: Value = serde_json::from_str(&data).unwrap();
                assert_eq!(ticket["description"], "One\nTwo 🎬");
                assert!(ticket["expires"].as_u64().unwrap() <= now() + 300);
                assert_eq!(ticket["token"].as_str().unwrap().len(), 64);
            }
        }
        // Its owner can delete it finished, processing or failed, once.
        for state in ["ready", "processing", "failed"] {
            app.store()
                .db
                .execute(
                    "UPDATE tube_video SET state=?1,title='Clip' WHERE id=?2",
                    params![state, row],
                )
                .unwrap();
            for status in [StatusCode::OK, StatusCode::NOT_FOUND] {
                let req = Request::builder()
                    .uri("/api/market/orientube/remove")
                    .method("POST")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, format!("{COOKIE}={a}"))
                    .body(Body::from(json!({"viewer":owner,"id":ID}).to_string()))
                    .unwrap();
                assert_eq!(api.clone().oneshot(req).await.unwrap().status(), status);
            }
            let store = app.store();
            assert_eq!(
                store.next_cleanup(12, now()).unwrap().as_deref(),
                Some(ID),
                "{state}"
            );
            store.db.execute("DELETE FROM tube_cleanup", []).unwrap();
        }
    }
}
