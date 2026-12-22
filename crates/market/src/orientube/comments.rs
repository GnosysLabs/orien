//! Video discussions stay inside the same membership boundary as playback.
use super::*;
use crate::api::refused;

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS tube_comment (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  video INTEGER NOT NULL REFERENCES tube_video(id) ON DELETE CASCADE,
  author INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  parent INTEGER REFERENCES tube_comment(id) ON DELETE CASCADE,
  body TEXT NOT NULL, created INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS tube_threads ON tube_comment(video,parent,id);
CREATE INDEX IF NOT EXISTS tube_replies ON tube_comment(parent);
CREATE INDEX IF NOT EXISTS tube_writer ON tube_comment(author,created);
CREATE TABLE IF NOT EXISTS tube_like (
  comment INTEGER NOT NULL REFERENCES tube_comment(id) ON DELETE CASCADE,
  account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  PRIMARY KEY(comment,account)
);
CREATE INDEX IF NOT EXISTS tube_liker ON tube_like(account);
CREATE TRIGGER IF NOT EXISTS tube_clear_comments AFTER UPDATE OF state ON tube_video
WHEN NEW.state='removed' BEGIN
  DELETE FROM tube_comment WHERE video=NEW.id;
END;";

// Blocking a moderator doesn't hide your comments from them.
// Filter parents too, so hiding a conversation also hides its replies and counts.
const VISIBLE: &str = "
WITH hidden(account) AS (
  SELECT account FROM suspended UNION SELECT blocker FROM blocks WHERE blocked=?2
    AND ?2 NOT IN (SELECT account FROM room_moderators)
  UNION SELECT blocked FROM blocks WHERE blocker=?2
), visible AS (
  SELECT c.* FROM tube_comment c LEFT JOIN tube_comment p ON c.parent=p.id
  WHERE c.video=?1 AND c.author NOT IN hidden
    AND (c.parent IS NULL OR (p.video=c.video AND p.author NOT IN hidden))
)";
const PAGE: usize = 25;

#[derive(Deserialize)]
pub(super) struct Request {
    viewer: i64,
    id: String,
    #[serde(flatten)]
    action: Action,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
enum Action {
    List {
        parent: Option<i64>,
        #[serde(default)]
        newest: bool,
        #[serde(default)]
        offset: u32,
    },
    Post {
        parent: Option<i64>,
        body: String,
    },
    Like {
        comment: i64,
        liked: bool,
    },
    Delete {
        comment: i64,
    },
    Translate {
        lang: String,
        ids: Vec<i64>,
    },
}

pub(super) struct Discussion<'a> {
    store: &'a Store,
    video: i64,
    viewer: i64,
    owner: i64,
}

impl Discussion<'_> {
    pub(super) fn target(&self, id: i64, root: bool) -> Result<i64, Failure> {
        self.store
            .db
            .query_row(
                &format!(
                    "{VISIBLE} SELECT author FROM visible WHERE id=?3 AND (?4=0 OR parent IS NULL)"
                ),
                params![self.video, self.viewer, id, root],
                |r| r.get(0),
            )
            .optional()
            .map_err(anyhow::Error::from)?
            .ok_or(Failure::NotFound)
    }

    fn list(&self, parent: Option<i64>, newest: bool, offset: u32) -> Result<Value, Failure> {
        if let Some(id) = parent {
            self.target(id, true)?;
        }
        let viewer = self.viewer;
        let moderator = self.store.room_moderator(viewer)?;
        let db = &self.store.db;
        let (total, count): (i64, usize) = db
            .query_row(
                &format!(
                    "{VISIBLE} SELECT count(*),count(*) FILTER(WHERE parent IS ?3) FROM visible"
                ),
                params![self.video, viewer, parent],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(anyhow::Error::from)?;
        let order = if newest || parent.is_some() {
            "c.id DESC"
        } else {
            "likes DESC, replies DESC, c.id DESC"
        };
        let mut query=db.prepare(&format!("{VISIBLE}
            SELECT c.id,c.body,c.created,a.id,a.name,a.picture,
              (SELECT count(*) FROM tube_like WHERE comment=c.id AND account NOT IN hidden) AS likes,
              EXISTS(SELECT 1 FROM tube_like WHERE comment=c.id AND account=?2),
              coalesce(children.n,0) AS replies
            FROM visible c JOIN accounts a ON a.id=c.author
            LEFT JOIN (SELECT parent,count(*) AS n FROM visible WHERE parent IS NOT NULL GROUP BY parent) children ON children.parent=c.id
            WHERE c.parent IS ?3 ORDER BY {order} LIMIT ?4 OFFSET ?5")).map_err(anyhow::Error::from)?;
        let items=query.query_map(params![self.video, viewer, parent, PAGE, offset], |r| {
            let author:i64=r.get(3)?;
            Ok(json!({
                "id":r.get::<_,i64>(0)?, "body":r.get::<_,String>(1)?, "created":r.get::<_,u64>(2)?,
                "author":author, "name":r.get::<_,String>(4)?, "picture":r.get::<_,Option<String>>(5)?,
                "likes":r.get::<_,i64>(6)?, "liked":r.get::<_,bool>(7)?, "replies":r.get::<_,i64>(8)?,
                "creator":author==self.owner, "canDelete":author==viewer || self.owner==viewer || moderator, "mine":author==viewer
            }))
        }).map_err(anyhow::Error::from)?.collect::<rusqlite::Result<Vec<_>>>().map_err(anyhow::Error::from)?;
        let me = self.store.account(viewer)?.ok_or(Failure::SignIn)?;
        Ok(
            json!({"items":items,"total":total,"count":count,"me":{"name":me.name,"picture":me.picture}}),
        )
    }

    fn may_post(&self, parent: Option<i64>, body: &str) -> Result<(), Failure> {
        if let Some(id) = parent {
            self.target(id, true)?;
        }
        let at = now();
        self.store.posting_open(self.viewer, at).map_err(refused)?;
        let (recent, duplicate): (usize, bool) = self
            .store
            .db
            .query_row(
                "SELECT count(*), count(*) FILTER(WHERE video=?2 AND parent IS ?3 AND body=?4)>0
            FROM tube_comment WHERE author=?1 AND created>?5",
                params![self.viewer, self.video, parent, body, at.saturating_sub(60)],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(anyhow::Error::from)?;
        if duplicate {
            return Err(Failure::Refused("You just posted this comment.".into()));
        }
        if recent >= 10 {
            return Err(Failure::Refused(
                "Please wait a minute before commenting again.".into(),
            ));
        }
        Ok(())
    }

    fn apply(&self, action: Action) -> Result<Value, Failure> {
        let db = &self.store.db;
        match action {
            Action::List {
                parent,
                newest,
                offset,
            } => self.list(parent, newest, offset),
            Action::Post { parent, body } => {
                self.may_post(parent, &body)?;
                db.execute("INSERT INTO tube_comment(video,author,parent,body,created) VALUES(?1,?2,?3,?4,?5)",
                    params![self.video,self.viewer,parent,body,now()]).map_err(anyhow::Error::from)?;
                Ok(json!({"id":db.last_insert_rowid()}))
            }
            Action::Like { comment, liked } => {
                self.target(comment, false)?;
                let sql = if liked {
                    "INSERT OR IGNORE INTO tube_like(comment,account) VALUES(?1,?2)"
                } else {
                    "DELETE FROM tube_like WHERE comment=?1 AND account=?2"
                };
                db.execute(sql, params![comment, self.viewer])
                    .map_err(anyhow::Error::from)?;
                let likes:i64=db.query_row(&format!("{VISIBLE} SELECT count(*) FROM tube_like WHERE comment=?3 AND account NOT IN hidden"),
                    params![self.video,self.viewer,comment],|r|r.get(0)).map_err(anyhow::Error::from)?;
                Ok(json!({"likes":likes,"liked":liked}))
            }
            Action::Delete { comment } => {
                let author = self.target(comment, false)?;
                if self.viewer == author || self.viewer == self.owner {
                    self.store.erase_comment(comment)?;
                } else if self.store.room_moderator(self.viewer)? {
                    self.store.remove_video_comment(Some(self.viewer), comment)?;
                } else {
                    return Err(Failure::NotFound);
                }
                Ok(json!({"deleted":true}))
            }
            // Answered before this, off the async threads.
            Action::Translate { .. } => Err(Failure::NotFound),
        }
    }
}

pub(super) fn discussion<'a>(
    store: &'a Store,
    library: u64,
    id: &str,
    viewer: i64,
) -> Result<Discussion<'a>, Failure> {
    let (video, owner, _) = store.watchable(library, id, viewer)?;
    Ok(Discussion {
        store,
        video,
        viewer,
        owner,
    })
}

pub(super) async fn handle(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(mut input): Json<Request>,
) -> Answer {
    let viewer = member(&app, &headers, input.viewer)?;
    let library = app.tube.as_ref().ok_or(Failure::NotFound)?.library_id;
    let _writer;
    if let Action::Post { body, parent } = &mut input.action {
        *body = clean_text(body);
        if body.is_empty() || body.chars().count() > 2000 {
            return Err(Failure::Refused(
                "Write a comment of up to 2,000 characters.".into(),
            ));
        }
        if crate::support::looks_like_phrase(body) {
            return Err(Failure::Refused("Never post wallet recovery words.".into()));
        }
        _writer = app.writers.lock(viewer).await;
        discussion(&app.store(), library, &input.id, viewer)?.may_post(*parent, body)?;
        let text = body.clone();
        screened(&app, "comment", move |s| s.message(&text)).await?;
        // Screening can take seconds. Recheck both the session and the thread.
        member(&app, &headers, viewer)?;
    }
    if let Action::Translate { lang, ids } = input.action {
        let ids: Vec<i64> = {
            let store = app.store();
            let thread = discussion(&store, library, &input.id, viewer)?;
            ids.into_iter()
                .take(100)
                .filter(|id| thread.target(*id, false).is_ok())
                .collect()
        };
        let found = tokio::task::spawn_blocking(move || {
            translate_in(&app, Place::TubeComment, &lang, &ids)
        })
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(refused)?;
        return Ok((
            [(header::CACHE_CONTROL, "private, no-store")],
            Json(json!({"translations":found})),
        )
            .into_response());
    }
    let store = app.store();
    let answer = discussion(&store, library, &input.id, viewer)?.apply(input.action)?;
    Ok(([(header::CACHE_CONTROL, "private, no-store")], Json(answer)).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discussions_respect_blocks_ownership_and_video_visibility() {
        let store = Store::in_memory().unwrap();
        let owner = store.create_account("Alex", "a").unwrap().id;
        let writer = store.create_account("Bea", "b").unwrap().id;
        let reader = store.create_account("Chris", "c").unwrap().id;
        let id = "12345678-1234-1234-1234-123456789abc";
        store.db.execute("INSERT INTO tube_video(owner,library,guid,title,created,state) VALUES(?1,12,?2,'Video',1,'ready')",params![owner,id]).unwrap();
        let thread = |viewer| discussion(&store, 12, id, viewer).ok().unwrap();
        let post = |parent, body: &str| Action::Post {
            parent,
            body: body.into(),
        };
        let root = thread(writer).apply(post(None, "Hello")).ok().unwrap()["id"]
            .as_i64()
            .unwrap();
        assert!(thread(writer).apply(post(None, "Hello")).is_err());
        thread(owner)
            .apply(post(Some(root), "Thank you"))
            .ok()
            .unwrap();
        for _ in 0..2 {
            assert_eq!(
                thread(reader)
                    .apply(Action::Like {
                        comment: root,
                        liked: true
                    })
                    .ok()
                    .unwrap()["likes"],
                1
            );
        }
        let page = thread(reader).list(None, false, 0).ok().unwrap();
        assert_eq!(page["total"], 2);
        assert_eq!(page["items"][0]["replies"], 1);
        assert_eq!(
            thread(reader).list(Some(root), true, 0).ok().unwrap()["items"][0]["creator"],
            true
        );
        assert!(
            thread(reader)
                .apply(Action::Delete { comment: root })
                .is_err()
        );
        store.block_account(reader, writer, true).unwrap();
        assert_eq!(
            thread(reader).list(None, false, 0).ok().unwrap()["total"],
            0
        );
        assert!(thread(reader).apply(post(Some(root), "Hidden")).is_err());
        thread(owner)
            .apply(Action::Delete { comment: root })
            .ok()
            .unwrap();
        assert_eq!(thread(owner).list(None, false, 0).ok().unwrap()["total"], 0);
        thread(owner).apply(post(None, "New thread")).ok().unwrap();
        store
            .db
            .execute("UPDATE tube_video SET state='removed'", [])
            .unwrap();
        assert!(discussion(&store, 12, id, reader).is_err());
        assert_eq!(
            store
                .db
                .query_row("SELECT count(*) FROM tube_comment", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}
