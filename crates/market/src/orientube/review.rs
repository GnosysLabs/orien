//! What keeps OrienTube clean. Every finished video's frames are looked at by
//! the same model that checks posts and pictures before anyone can watch it.
//! What it isn't happy with is held for a moderator, never deleted. Members
//! report videos and comments; the group chat's moderators decide.
use super::*;
use crate::screen::{Screener, Verdict};
use anyhow::bail;

/// Bunny's sheets hold 36 frames, about one for every two seconds of video.
/// More than this many would be a video of eight hours.
const SHEETS: usize = 400;
/// A video that can't be checked for this long waits for a moderator instead.
const GIVE_UP: u64 = 1800;
const UNCHECKED: &str = "It could not be checked automatically.";

/// What a moderator decides about a video.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    /// It's fine: it shows (again), and its reports are dealt with.
    Keep,
    /// Nobody can watch it any more. It can still be kept later.
    Hide,
    /// Gone for good, at Bunny too.
    Delete,
}

impl Decision {
    pub(crate) fn named(name: &str) -> Option<Decision> {
        serde_json::from_value(json!(name)).ok()
    }
}

#[derive(Deserialize)]
pub(super) struct Reported {
    id: String,
    /// One of the video's comments, instead of the video.
    comment: Option<i64>,
    #[serde(default)]
    reason: String,
}

#[derive(Deserialize)]
pub(super) struct Decided {
    id: String,
    /// One of the video's comments, instead of the video. It is only ever
    /// kept or deleted.
    comment: Option<i64>,
    decision: Decision,
    #[serde(default)]
    reason: String,
}

impl Library {
    /// One of the sheets of small frames Bunny makes of every video, or None
    /// after the last.
    fn sheet(&self, id: &str, number: usize) -> Result<Option<Vec<u8>>> {
        let mut answer = HTTP
            .get(self.poster(id, &format!("seek/_{number}.jpg"), now() + 300)?)
            .config()
            .http_status_as_error(false)
            .build()
            .call()?;
        if answer.status().as_u16() == 404 {
            return Ok(None);
        }
        ensure!(answer.status().is_success(), "Bunny gave no frames: {}", answer.status());
        Ok(Some(answer.body_mut().read_to_vec()?))
    }

    /// Looks through a whole finished video. Stops at the first sheet refused.
    pub(super) fn look(&self, screener: &Screener, id: &str, title: &str) -> Result<Verdict> {
        for number in 0..SHEETS {
            let Some(jpeg) = self.sheet(id, number)? else {
                ensure!(number > 0, "Bunny has no frames of this video yet");
                break;
            };
            if let Verdict::Refused(reasons) = screener.frames(&jpeg, title)? {
                return Ok(Verdict::Refused(reasons));
            }
        }
        Ok(Verdict::Allowed)
    }
}

impl Store {
    pub(super) fn create_review_columns(&self) -> Result<()> {
        for (name, column) in [
            // Why it is held back, and whether a moderator did it.
            ("held", "held TEXT"),
            ("held_by", "held_by INTEGER NOT NULL DEFAULT 0"),
            // When checking it first failed.
            ("tried", "tried INTEGER"),
        ] {
            let there: bool = self.db.query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('tube_video') WHERE name=?1)",
                [name],
                |row| row.get(0),
            )?;
            if !there {
                self.db.execute(&format!("ALTER TABLE tube_video ADD COLUMN {column}"), [])?;
            }
        }
        Ok(())
    }

    /// A finished video goes up, is held, or is looked at again later. Gives
    /// its title and the reason if it was held now.
    pub(super) fn judge_video(&self, video: VideoStatus, look: Result<Verdict>, at: u64) -> Result<Option<(String, String)>> {
        let why = match look {
            Ok(Verdict::Allowed) => {
                self.update_video(video)?;
                return Ok(None);
            }
            Ok(Verdict::Refused(reasons)) => reasons.join("; "),
            Err(_) => {
                let since: Option<u64> = self
                    .db
                    .query_row(
                        "UPDATE tube_video SET arrived=1,tried=coalesce(tried,?3) WHERE guid=?1 AND library=?2 AND state='processing' RETURNING tried",
                        params![video.guid, video.video_library_id, at],
                        |row| row.get(0),
                    )
                    .optional()?;
                if since.is_none_or(|since| since + GIVE_UP > at) {
                    return Ok(None);
                }
                UNCHECKED.to_owned()
            }
        };
        let poster = poster_file(video.thumbnail_file_name).unwrap_or_else(|| "thumbnail.jpg".into());
        let held: Option<(i64, String)> = self
            .db
            .query_row(
                "UPDATE tube_video SET state='held',held=?1,held_by=0,seconds=?2,poster=?3
                WHERE guid=?4 AND library=?5 AND state='processing' RETURNING id,title",
                params![why, video.length, poster, video.guid, video.video_library_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((row, title)) = held else { return Ok(None) };
        self.db.execute(
            "INSERT INTO reports (reporter, kind, target, reason, created) VALUES (NULL, 'video', ?1, ?2, ?3)",
            params![row, why, at],
        )?;
        Ok(Some((title, why)))
    }

    fn settle(&self, kind: &str, target: i64) -> Result<()> {
        self.db.execute("UPDATE reports SET handled=1 WHERE kind=?1 AND target=?2", params![kind, target])?;
        Ok(())
    }

    /// Takes a video away for good, for its owner or a moderator. The worker
    /// deletes it at Bunny within seconds, and keeps trying if it can't.
    pub(super) fn erase_video(&self, row: i64) -> Result<bool> {
        let all = self.db.unchecked_transaction()?;
        all.execute("INSERT OR IGNORE INTO tube_cleanup(library,guid) SELECT library,guid FROM tube_video WHERE id=?1 AND guid IS NOT NULL", [row])?;
        // Before its comments go with it.
        all.execute(
            "UPDATE reports SET handled=1 WHERE (kind='video' AND target=?1)
            OR (kind='video comment' AND target IN (SELECT id FROM tube_comment WHERE video=?1))",
            [row],
        )?;
        let gone = all.execute(
            "UPDATE tube_video SET state='removed',title='',description='',poster=NULL,held=NULL WHERE id=?1 AND state!='removed'",
            [row],
        )?;
        all.commit()?;
        Ok(gone > 0)
    }

    /// `moderator` is None from the dashboard. False if there is no such video.
    pub(crate) fn decide_video(&self, moderator: Option<i64>, row: i64, decision: Decision, reason: &str) -> Result<bool> {
        let found: Option<(i64, String, String)> = self
            .db
            .query_row("SELECT owner,title,state FROM tube_video WHERE id=?1 AND state IN ('ready','held')", [row], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?;
        let Some((owner, title, state)) = found else { return Ok(false) };
        let reason = clean_text(reason);
        if reason.chars().count() > 300 {
            bail!("Keep the reason to 300 characters or fewer.");
        }
        let action = match decision {
            Decision::Keep => {
                // Its followers hear of it now if they couldn't before.
                self.db.execute(
                    "UPDATE tube_video SET state='ready',held=NULL,held_by=0,published=coalesce(published,?2) WHERE id=?1 AND state='held'",
                    params![row, now()],
                )?;
                if state == "held" { "video allowed" } else { "video kept" }
            }
            Decision::Hide => {
                self.db.execute("UPDATE tube_video SET state='held',held=?2,held_by=1 WHERE id=?1", params![row, reason])?;
                "video taken down"
            }
            Decision::Delete => {
                self.erase_video(row)?;
                "video deleted"
            }
        };
        self.settle("video", row)?;
        let note = if reason.is_empty() { title } else { format!("{title}: {reason}") };
        self.room_note(moderator, action, Some(owner), None, &note)?;
        Ok(true)
    }

    /// Takes a comment and its replies away, by its writer, the video's owner
    /// or a moderator. `moderator` is None from the dashboard.
    pub(crate) fn remove_video_comment(&self, moderator: Option<i64>, comment: i64) -> Result<bool> {
        let found: Option<(i64, String)> = self
            .db
            .query_row("SELECT author,body FROM tube_comment WHERE id=?1", [comment], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let Some((author, body)) = found else { return Ok(false) };
        self.erase_comment(comment)?;
        self.room_note(moderator, "video comment deleted", Some(author), None, &body.chars().take(200).collect::<String>())?;
        Ok(true)
    }

    pub(super) fn erase_comment(&self, comment: i64) -> Result<()> {
        self.db.execute(
            "UPDATE reports SET handled=1 WHERE kind='video comment' AND target IN (SELECT id FROM tube_comment WHERE id=?1 OR parent=?1)",
            [comment],
        )?;
        self.db.execute("DELETE FROM tube_comment WHERE id=?1", [comment])?;
        Ok(())
    }

    /// How many videos and comments wait for a decision.
    pub(super) fn waiting_reviews(&self, library: u64) -> Result<i64> {
        Ok(self.db.query_row(
            "SELECT (SELECT count(*) FROM tube_video v WHERE library=?1 AND ((state='held' AND held_by=0)
                OR (state='ready' AND EXISTS(SELECT 1 FROM reports WHERE handled=0 AND kind='video' AND target=v.id))))
              + (SELECT count(*) FROM tube_comment c JOIN tube_video v ON v.id=c.video WHERE v.library=?1 AND v.state IN ('ready','held')
                AND EXISTS(SELECT 1 FROM reports WHERE handled=0 AND kind='video comment' AND target=c.id))",
            [library],
            |row| row.get(0),
        )?)
    }

    fn reports_about(&self, kind: &str, target: i64) -> Result<Vec<Value>> {
        let mut query = self.db.prepare(
            "SELECT a.name,r.reason,r.created FROM reports r LEFT JOIN accounts a ON a.id=r.reporter
            WHERE r.handled=0 AND r.kind=?1 AND r.target=?2 AND r.reporter IS NOT NULL ORDER BY r.id DESC LIMIT 20",
        )?;
        let rows = query.query_map(params![kind, target], |r| {
            Ok(json!({"by":r.get::<_,Option<String>>(0)?,"reason":r.get::<_,String>(1)?,"created":r.get::<_,i64>(2)?}))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Everything a moderator looks at: what waits, oldest first, then what
    /// was taken down.
    fn review_list(&self, library: &Library) -> Result<Vec<Value>> {
        let mut query = self.db.prepare(
            "SELECT v.id,v.guid,v.title,v.created,v.state,v.seconds,v.poster,a.name,v.views,v.held,v.held_by,v.description,NULL,NULL,NULL
              FROM tube_video v JOIN accounts a ON a.id=v.owner WHERE v.library=?1 AND (v.state='held'
                OR (v.state='ready' AND EXISTS(SELECT 1 FROM reports WHERE handled=0 AND kind='video' AND target=v.id)))
            UNION ALL
            SELECT v.id,v.guid,v.title,v.created,v.state,v.seconds,v.poster,a.name,v.views,v.held,v.held_by,v.description,c.id,c.body,w.name
              FROM tube_comment c JOIN tube_video v ON v.id=c.video JOIN accounts a ON a.id=v.owner JOIN accounts w ON w.id=c.author
              WHERE v.library=?1 AND v.state IN ('ready','held') AND EXISTS(SELECT 1 FROM reports WHERE handled=0 AND kind='video comment' AND target=c.id)
            ORDER BY 1,13 LIMIT 200",
        )?;
        let rows = query.query_map([library.library_id], |r| {
            let guid: String = r.get(1)?;
            let poster = r.get::<_, Option<String>>(6)?.and_then(|file| library.poster(&guid, &file, now() + 900).ok());
            let by_moderator: bool = r.get(10)?;
            let comment: Option<i64> = r.get(12)?;
            let video = json!({"id":guid,"title":r.get::<_,String>(2)?,"created":r.get::<_,i64>(3)?,"state":r.get::<_,String>(4)?,
                "seconds":r.get::<_,Option<u64>>(5)?,"poster":poster,"creator":r.get::<_,String>(7)?,"mine":false,"views":r.get::<_,i64>(8)?});
            Ok((r.get::<_, i64>(0)?, comment, json!({"video":video,
                "held":r.get::<_,Option<String>>(9)?,"takenDown":comment.is_none() && by_moderator,
                "comment":comment.map(|id| json!({"id":id,"body":r.get::<_,String>(13).unwrap_or_default(),"name":r.get::<_,String>(14).unwrap_or_default()}))})))
        })?;
        let mut items = Vec::new();
        for row in rows {
            let (video, comment, mut item) = row?;
            item["reports"] = json!(match comment {
                Some(comment) => self.reports_about("video comment", comment)?,
                None => self.reports_about("video", video)?,
            });
            items.push(item);
        }
        items.sort_by_key(|item| item["takenDown"] == true);
        Ok(items)
    }
}

fn answer(value: Value) -> Answer {
    Ok(([(header::CACHE_CONTROL, "private, no-store")], Json(value)).into_response())
}

pub(super) fn report(app: &App, viewer: i64, input: Reported) -> Answer {
    let library = app.tube.as_ref().ok_or(Failure::NotFound)?.library_id;
    let store = app.store();
    let (video, owner, _) = store.watchable(library, &input.id, viewer)?;
    let (kind, target, author) = match input.comment {
        None => ("video", video, owner),
        Some(comment) => {
            let author = comments::discussion(&store, library, &input.id, viewer)?.target(comment, false)?;
            ("video comment", comment, author)
        }
    };
    if author == viewer {
        return Err(Failure::Refused("You can’t report your own.".into()));
    }
    // Once is enough while nobody has looked at it yet.
    let already: bool = store
        .db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM reports WHERE reporter=?1 AND kind=?2 AND target=?3 AND handled=0)",
            params![viewer, kind, target],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    if !already {
        store.report(viewer, kind, target, &input.reason).map_err(refused)?;
        app.alerts().event(format!("🚩 Someone reported an OrienTube {kind}. Moderators find it in OrienTube under Review."));
    }
    answer(json!({"reported":true}))
}

/// Only for the Founder. To anyone else there is no such thing.
fn moderator(app: &App, viewer: i64) -> Result<(), Failure> {
    app.store().room_founder(viewer)?.then_some(()).ok_or(Failure::NotFound)
}

pub(super) fn list(app: &App, viewer: i64) -> Answer {
    moderator(app, viewer)?;
    let library = app.tube.as_ref().ok_or(Failure::NotFound)?;
    answer(json!({"items":app.store().review_list(library)?}))
}

pub(super) fn decide(app: &App, viewer: i64, input: Decided) -> Answer {
    moderator(app, viewer)?;
    let library = app.tube.as_ref().ok_or(Failure::NotFound)?.library_id;
    let store = app.store();
    let (video, _, _) = store.watchable(library, &input.id, viewer)?;
    let done = match input.comment {
        None => store.decide_video(Some(viewer), video, input.decision, &input.reason).map_err(refused)?,
        Some(comment) => {
            let there: bool = store
                .db
                .query_row("SELECT EXISTS(SELECT 1 FROM tube_comment WHERE id=?1 AND video=?2)", [comment, video], |r| r.get(0))
                .map_err(anyhow::Error::from)?;
            match input.decision {
                _ if !there => false,
                Decision::Keep => {
                    store.settle("video comment", comment)?;
                    true
                }
                _ => store.remove_video_comment(Some(viewer), comment)?,
            }
        }
    };
    done.then_some(()).ok_or(Failure::NotFound)?;
    answer(json!({"done":true}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::{COOKIE, sign_in_for_tests},
        images::Folder,
        mail::Mailer,
        wallets::Fake,
    };
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;
    const ID: &str = "12345678-1234-1234-1234-123456789abc";

    fn status(guid: &str) -> VideoStatus {
        VideoStatus { guid: guid.into(), video_library_id: 12, status: 4, length: Some(90), thumbnail_file_name: None }
    }

    /// Looks through real videos, by their Bunny ids in ORIEN_VIDEOS.
    #[test]
    #[ignore]
    fn real_videos_are_looked_through() {
        let home = std::env::var("HOME").unwrap();
        let read = |name: &str| std::fs::read_to_string(format!("{home}/.config/orien/{name}")).unwrap();
        let library: Library = serde_json::from_str(&read("orientube.json")).unwrap();
        let screener = Screener::openrouter(read("openrouter.key").trim().into());
        for id in std::env::var("ORIEN_VIDEOS").unwrap().split(',') {
            match library.look(&screener, id, "A video").unwrap() {
                Verdict::Allowed => println!("{id} Allowed"),
                Verdict::Refused(reasons) => println!("{id} Refused {reasons:?}"),
            }
        }
    }

    #[test]
    fn a_video_goes_up_only_once_it_was_looked_at() {
        let store = Store::in_memory().unwrap();
        let owner = store.create_account("Creator", "one").unwrap().id;
        let add = |guid: &str| {
            store.db.execute("INSERT INTO tube_video(owner,library,guid,title,created,state) VALUES(?1,12,?2,'Clip',1,'processing')", params![owner, guid]).unwrap();
        };
        let state = |guid: &str| -> (String, Option<String>) {
            store.db.query_row("SELECT state,held FROM tube_video WHERE guid=?1", [guid], |r| Ok((r.get(0)?, r.get(1)?))).unwrap()
        };
        let (good, bad, odd) = (ID.to_owned(), ID.replace('1', "2"), ID.replace('1', "3"));
        for guid in [&good, &bad, &odd] {
            add(guid);
        }
        assert_eq!(store.judge_video(status(&good), Ok(Verdict::Allowed), 100).unwrap(), None);
        assert_eq!(state(&good).0, "ready");
        let held = store.judge_video(status(&bad), Ok(Verdict::Refused(vec!["one thing", "another"])), 100).unwrap();
        assert_eq!(held, Some(("Clip".into(), "one thing; another".into())));
        assert_eq!(state(&bad), ("held".into(), Some("one thing; another".into())));
        assert_eq!(store.open_reports().unwrap()[0].reporter_name.as_deref(), Some("Orien video check"));
        // A check that fails is tried again, and after half an hour a person looks.
        let failed = |at| store.judge_video(status(&odd), Err(anyhow::anyhow!("down")), at).unwrap();
        assert!(failed(1000).is_none());
        assert_eq!(state(&odd).0, "processing");
        assert!(failed(1000 + GIVE_UP - 1).is_none());
        assert_eq!(failed(1000 + GIVE_UP).unwrap().1, UNCHECKED);
        assert_eq!(state(&odd).0, "held");
        assert_eq!(store.waiting_reviews(12).unwrap(), 2);
        // One its owner deleted meanwhile stays deleted.
        store.erase_video(2).unwrap();
        assert!(store.judge_video(status(&bad), Ok(Verdict::Refused(vec!["one thing"])), 5000).unwrap().is_none());
        assert_eq!(state(&bad).0, "removed");
        assert_eq!(store.waiting_reviews(12).unwrap(), 1);
    }

    #[tokio::test]
    async fn members_report_and_only_the_founder_decides() {
        let folder = Folder::open(&std::env::temp_dir().join("orientube-review-tests")).unwrap();
        let mut app = App::new(
            Store::in_memory().unwrap(), folder, "https://orien.network", true, Mailer::log_only(), Screener::off(),
            Arc::new(Fake::default()), &format!("{:064x}", 1),
        ).unwrap();
        let people: Vec<(String, i64)> = ["Boss", "Member", "Creator"].iter().map(|name| {
            let token = sign_in_for_tests(&app, name);
            let id = app.store().session(&token).unwrap().unwrap();
            (token, id)
        }).collect();
        let (creator, member, boss) = (&people[2], &people[1], &people[0]);
        app.tube = Some(Arc::new(Library {
            library_id: 12, api_key: "test-only-secret".into(), token_key: "test-playback-key".into(), cdn_token_key: None,
            cdn_hostname: "vz-test.b-cdn.net".into(), _creator_codes: vec![], unlimited: vec![],
        }));
        {
            let store = app.store();
            store.db.execute("INSERT INTO tube_video(owner,library,guid,title,created,state,published) VALUES(?1,12,?2,'Clip',1,'ready',5)", params![creator.1, ID]).unwrap();
            store.db.execute("INSERT INTO tube_comment(id,video,author,body,created) VALUES(7,1,?1,'Rude',1),(8,1,?1,'Fine',1)", [creator.1]).unwrap();
            store.room_set_moderator(boss.1, true).unwrap();
            store.room_set_moderator(member.1, true).unwrap();
            assert!(store.room_moderator(member.1).unwrap());
            assert!(!store.room_founder(member.1).unwrap());
            // Being blocked doesn't keep a moderator from doing their work.
            store.block_account(creator.1, boss.1, true).unwrap();
        }
        let app = Arc::new(app);
        let api = routes().with_state(app.clone());
        let send = |who: &(String, i64), action: &str, mut body: Value| {
            body["viewer"] = json!(who.1);
            let req = Request::builder().uri(format!("/api/market/orientube/{action}")).method("POST")
                .header(header::CONTENT_TYPE, "application/json").header(header::COOKIE, format!("{COOKIE}={}", who.0))
                .body(Body::from(body.to_string())).unwrap();
            let api = api.clone();
            async move {
                let res = api.oneshot(req).await.unwrap();
                let code = res.status().as_u16();
                let bytes = axum::body::to_bytes(res.into_body(), 1 << 20).await.unwrap();
                (code, serde_json::from_slice::<Value>(&bytes).unwrap_or_default())
            }
        };
        let report = |comment: Value, reason: &str| json!({"report":{"id":ID,"comment":comment,"reason":reason}});
        assert_eq!(send(member, "feed", json!({})).await.1["reviews"], Value::Null);
        assert_eq!(send(boss, "feed", json!({})).await.1["reviews"], 0);
        assert_eq!(send(creator, "feed", report(Value::Null, "mine")).await.0, 400);
        for _ in 0..2 {
            assert_eq!(send(member, "feed", report(Value::Null, "Stolen")).await.1["reported"], true);
        }
        assert_eq!(send(member, "feed", report(json!(7), "Rude")).await.0, 200);
        assert_eq!(send(member, "feed", report(json!(99), "Nothing")).await.0, 404);
        assert_eq!(send(boss, "feed", json!({})).await.1["reviews"], 2);

        // A chat moderator has the same video permissions as any other member.
        assert!(send(member, "feed", json!({})).await.1["reviews"].is_null());
        assert_eq!(send(member, "comments", json!({"id":ID,"action":"delete","comment":8})).await.0, 404);
        // To anyone else there is no review.
        let decide = |comment: Value, decision: &str| json!({"decide":{"id":ID,"comment":comment,"decision":decision,"reason":"Not ours"}});
        for who in [member, creator] {
            assert_eq!(send(who, "feed", json!({"review":true})).await.0, 404);
            assert_eq!(send(who, "feed", decide(Value::Null, "delete")).await.0, 404);
        }
        let list = send(boss, "feed", json!({"review":true})).await.1;
        assert_eq!(list["items"].as_array().unwrap().len(), 2);
        assert_eq!(list["items"][0]["reports"].as_array().unwrap().len(), 1, "the same report twice counts once");
        assert_eq!(list["items"][1]["comment"]["body"], "Rude");

        assert_eq!(send(boss, "feed", decide(Value::Null, "hide")).await.0, 200);
        assert_eq!(send(member, "watch", json!({"id":ID})).await.0, 404);
        assert_eq!(send(member, "comments", json!({"id":ID,"action":"list"})).await.0, 404);
        assert_eq!(send(boss, "watch", json!({"id":ID})).await.0, 200);
        assert!(send(member, "feed", json!({})).await.1["videos"].as_array().unwrap().is_empty());
        let own = send(creator, "feed", json!({"mine":true})).await.1["videos"][0].clone();
        assert_eq!((&own["state"], &own["held"], &own["takenDown"]), (&json!("held"), &json!("Not ours"), &json!(true)));
        // Taken down is a decision made: only the comment still waits.
        assert_eq!(send(boss, "feed", json!({})).await.1["reviews"], 1);
        assert_eq!(send(boss, "feed", decide(json!(99), "delete")).await.0, 404);
        assert_eq!(send(boss, "feed", decide(json!(7), "delete")).await.0, 200);
        assert_eq!(send(boss, "feed", json!({})).await.1["reviews"], 0);

        assert_eq!(send(boss, "feed", decide(Value::Null, "keep")).await.0, 200);
        assert_eq!(send(member, "watch", json!({"id":ID})).await.0, 200);
        let published: i64 = app.store().db.query_row("SELECT published FROM tube_video", [], |r| r.get(0)).unwrap();
        assert_eq!(published, 5, "nobody's bell rings twice");
        assert_eq!(send(boss, "comments", json!({"id":ID,"action":"delete","comment":8})).await.0, 200);
        assert_eq!(send(member, "comments", json!({"id":ID,"action":"list"})).await.1["total"], 0);

        assert_eq!(send(boss, "feed", decide(Value::Null, "delete")).await.0, 200);
        assert_eq!(send(boss, "watch", json!({"id":ID})).await.0, 404);
        assert_eq!(app.store().next_cleanup(12, now()).unwrap().as_deref(), Some(ID), "Bunny's copy goes too");
        assert_eq!(app.store().room_log(20).unwrap().len(), 5);
    }
}
