//! Memes: posts made in the app's meme maker. A meme is a scene the app
//! draws (`SCENES`, by id), captions on it, and the Oriens standing in it.
//!
//! It is kept as those parts beside its post, never as a picture, so anyone
//! can remix it and everyone reads its captions in their own language: the
//! post's body is the captions, one a line, which is what older apps and
//! phones show, and what is translated like any post's words.
//!
//! The Oriens are kept as they were when it was posted (seed, level and
//! outfit), as stickers are. The author's own always stars; without one, a
//! stand-in does, the same each time. In scenes for two, the Orien of
//! someone they follow can stand beside it.

use crate::api::{App, Failure, refused};
use crate::store::Store;
use anyhow::{Result, bail};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::{Json, Router, routing::get};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

/// Each scene the app draws: its id, how many places for words it has and
/// how many Oriens. The app's scenes (features/memes) have the same; a test
/// there compares them.
pub const SCENES: [(&str, usize, usize); 16] = [
    ("breaking-news", 2, 1),
    ("nope-yep", 2, 2),
    ("the-trap", 2, 1),
    ("rig-on-fire", 2, 1),
    ("big-wave", 2, 1),
    ("the-talk", 2, 2),
    ("two-doors", 3, 1),
    ("group-chat-3am", 2, 1),
    ("free-heating", 2, 2),
    ("level-up", 4, 4),
    ("evil-plan", 2, 1),
    ("moon-launch", 2, 2),
    ("big-speech", 2, 3),
    ("expectation-reality", 2, 2),
    ("rainy-window", 2, 1),
    ("just-me", 2, 1),
];

/// The longest caption, and all of a meme's together, in characters.
const CAPTION: usize = 120;
const CAPTIONS: usize = 400;
/// How many friends' Oriens the maker offers, at most: the ones who posted
/// last. The app draws them as they're scrolled to.
const FRIENDS: usize = 500;

/// A meme as the app sends it. Which Oriens are in it is worked out here.
#[derive(Deserialize)]
pub struct NewMeme {
    template: String,
    words: Vec<String>,
    /// The app's language: what its ready captions are written in.
    lang: String,
    /// Each Orien's mood, where it isn't the scene's own.
    #[serde(default)]
    moods: Vec<Option<String>>,
    /// Whose Orien stands beside the author's.
    friend: Option<i64>,
    /// The post whose meme this one remixes.
    from: Option<i64>,
}

impl NewMeme {
    /// Tidies the captions (one line each) and checks everything the app
    /// could get wrong.
    pub(crate) fn checked(mut self) -> Result<NewMeme> {
        let Some((_, places, cast)) = SCENES.iter().find(|(id, ..)| *id == self.template) else {
            bail!("that scene isn't in the meme maker");
        };
        if self.words.len() != *places || self.moods.len() > *cast {
            bail!("that meme doesn't fit its scene");
        }
        for words in &mut self.words {
            *words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        if self.words.iter().all(String::is_empty) {
            bail!("write something on it first");
        }
        if self.words.iter().any(|w| w.chars().count() > CAPTION) || self.body().chars().count() > CAPTIONS {
            bail!("those captions have too many words");
        }
        if crate::translate::language(&self.lang).is_none() {
            bail!("no such language");
        }
        if self.moods.iter().flatten().any(|mood| crate::stickers::emoji(mood).is_none()) {
            bail!("an Orien can't make that face");
        }
        Ok(self)
    }

    /// The captions, one a line: the post's body.
    pub(crate) fn body(&self) -> String {
        self.words.iter().filter(|w| !w.is_empty()).map(String::as_str).collect::<Vec<_>>().join("\n")
    }
}

impl Store {
    pub(crate) fn create_meme_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS post_memes (
                 post INTEGER PRIMARY KEY REFERENCES posts(id) ON DELETE CASCADE,
                 template TEXT NOT NULL,
                 lang TEXT NOT NULL,
                 -- JSON lists: the captions, the moods (null: the scene's
                 -- own), and the Oriens as they were.
                 words TEXT NOT NULL,
                 moods TEXT NOT NULL,
                 actors TEXT NOT NULL,
                 -- The post whose meme this one remixes.
                 remix_of INTEGER REFERENCES posts(id) ON DELETE SET NULL
             );
             CREATE INDEX IF NOT EXISTS post_memes_remixes ON post_memes(remix_of);",
        )?;
        Ok(())
    }

    /// `owner`'s Orien as a meme draws it, if they have one.
    fn meme_orien(&self, owner: i64) -> Result<Option<Value>> {
        let Some(pet) = self.pet(owner)? else { return Ok(None) };
        let evo = match pet.account {
            Some(id) => self.pet_evo(id)?,
            None => 0,
        };
        Ok(Some(json!({ "seed": pet.seed, "stage": crate::pets::stage(pet.fed_days).0, "evo": evo, "outfit": self.outfit(owner)? })))
    }

    /// The Orien that stars in `author`'s memes: their own, or a stand-in
    /// that is always the same one for them.
    fn meme_star(&self, author: i64) -> Result<Value> {
        Ok(match self.meme_orien(author)? {
            Some(orien) => orien,
            None => json!({ "seed": 7_000 + author % 1_000, "stage": "Regular", "evo": 0, "outfit": null }),
        })
    }

    /// Who can be in `me`'s memes: their own Orien, and those of people
    /// they follow, who posted last first. Nobody blocked either way, and
    /// nobody suspended.
    pub fn meme_troupe(&self, me: i64) -> Result<Value> {
        let mut query = self.db.prepare(
            "SELECT a.id, a.name,
                    (SELECT MAX(p.id) FROM posts p WHERE p.author = a.id AND p.kind = 'post' AND p.removed = 0) AS lately
             FROM follows f JOIN pets o ON o.owner = f.followed JOIN accounts a ON a.id = o.owner
             WHERE f.follower = ?1 AND a.id <> ?1
               AND a.id NOT IN (SELECT account FROM suspended)
               AND a.id NOT IN (SELECT blocker FROM blocks WHERE blocked = ?1 UNION SELECT blocked FROM blocks WHERE blocker = ?1)
             ORDER BY lately DESC, a.id LIMIT ?2",
        )?;
        let found: Vec<(i64, String)> =
            query.query_map(params![me, FRIENDS as i64], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut friends = Vec::new();
        for (id, name) in found {
            if let Some(mut orien) = self.meme_orien(id)? {
                orien["id"] = json!(id);
                orien["name"] = json!(name);
                friends.push(orien);
            }
        }
        let mut you = self.meme_star(me)?;
        you["adopted"] = json!(self.pet(me)?.is_some());
        Ok(json!({ "you": you, "friends": friends }))
    }

    /// The Oriens in `author`'s new meme, as they are now, and the post it
    /// remixes. Checks both are theirs to use.
    fn meme_cast(&self, author: i64, meme: &NewMeme) -> Result<(Vec<Value>, Option<i64>)> {
        let mut actors = vec![self.meme_star(author)?];
        if let Some(friend) = meme.friend.filter(|id| *id != author) {
            let orien = if self.is_suspended(friend)? || self.blocked_either(author, friend)? { None } else { self.meme_orien(friend)? };
            let Some(orien) = orien else { bail!("that Orien can't be in your meme") };
            actors.push(orien);
        }
        if let Some(from) = meme.from {
            let scene: Option<String> = self
                .db
                .query_row(
                    "SELECT m.template FROM post_memes m JOIN posts p ON p.id = m.post WHERE m.post = ?1 AND p.removed = 0",
                    [from],
                    |row| row.get(0),
                )
                .optional()?;
            let owner = self.post_owner(from)?;
            if scene.as_deref() != Some(&meme.template) || owner.is_none_or(|o| self.blocked_either(author, o).unwrap_or(true)) {
                bail!("the meme you're remixing is gone");
            }
        }
        Ok((actors, meme.from))
    }

    /// Posts a meme. Checked (`NewMeme::checked`) and screened already.
    pub fn add_meme(&self, author: i64, meme: &NewMeme) -> Result<i64> {
        let (actors, from) = self.meme_cast(author, meme)?;
        let id = self.add_post(author, &meme.body(), None)?;
        let kept = self.db.execute(
            "INSERT INTO post_memes (post, template, lang, words, moods, actors, remix_of) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                id,
                meme.template,
                meme.lang,
                serde_json::to_string(&meme.words)?,
                serde_json::to_string(&meme.moods)?,
                serde_json::to_string(&actors)?,
                from
            ],
        );
        if let Err(error) = kept {
            self.db.execute("DELETE FROM posts WHERE id = ?1", [id])?;
            return Err(error.into());
        }
        Ok(id)
    }

    /// The meme on `post` as `viewer` reads it, or None. Whose meme it
    /// remixes is left out once that is gone, or hidden from the viewer.
    pub(crate) fn meme_of(&self, post: i64, viewer: Option<i64>) -> Result<Option<Value>> {
        let list = |text: String| serde_json::from_str::<Value>(&text).unwrap_or(json!([]));
        Ok(self
            .db
            .prepare_cached(
                "SELECT m.template, m.lang, m.words, m.moods, m.actors, p.id, a.name,
                        (SELECT COUNT(*) FROM post_memes r JOIN posts q ON q.id = r.post WHERE r.remix_of = m.post AND q.removed = 0)
                 FROM post_memes m
                 LEFT JOIN posts p ON p.id = m.remix_of AND p.removed = 0
                      AND p.author NOT IN (SELECT account FROM suspended)
                      AND p.author NOT IN (SELECT blocker FROM blocks WHERE blocked = ?2 UNION SELECT blocked FROM blocks WHERE blocker = ?2)
                 LEFT JOIN accounts a ON a.id = p.author
                 WHERE m.post = ?1",
            )?
            .query_row(params![post, viewer.unwrap_or(-1)], |row| {
                let from = match (row.get::<_, Option<i64>>(5)?, row.get::<_, Option<String>>(6)?) {
                    (Some(id), Some(name)) => json!({ "id": id, "name": name }),
                    _ => Value::Null,
                };
                Ok(json!({
                    "template": row.get::<_, String>(0)?,
                    "lang": row.get::<_, String>(1)?,
                    "words": list(row.get(2)?),
                    "moods": list(row.get(3)?),
                    "actors": list(row.get(4)?),
                    "from": from,
                    "remixes": row.get::<_, i64>(7)?,
                }))
            })
            .optional()?)
    }

    /// Which of `posts` are memes.
    pub(crate) fn memes_among(&self, posts: &[i64]) -> Result<Vec<i64>> {
        let mut query = self.db.prepare_cached("SELECT 1 FROM post_memes WHERE post = ?1")?;
        let mut found = Vec::new();
        for &post in posts {
            if query.exists([post])? {
                found.push(post);
            }
        }
        Ok(found)
    }
}

/// Posts `meme` for `author`: its captions are read like any post's words.
pub(crate) async fn publish(app: &Arc<App>, author: i64, meme: NewMeme) -> Result<Response, Failure> {
    let meme = meme.checked().map_err(refused)?;
    {
        let store = app.store();
        store.may_post(author).map_err(refused)?;
        store.meme_cast(author, &meme).map_err(refused)?;
    }
    let body = meme.body();
    let nudge = crate::spam::check(app, author, crate::spam::Place::Community(None, None), &body, crate::ai_check::words(&body, [])).await?;
    let id = app.store().add_meme(author, &meme).map_err(refused)?;
    Ok(Json(crate::spam::receipt(json!({ "id": id }), nudge)).into_response())
}

async fn troupe(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let me = app.signed_in(&headers)?;
    Ok(Json(app.store().meme_troupe(me)?).into_response())
}

pub fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/market/community/memes/troupe", get(troupe))
}
