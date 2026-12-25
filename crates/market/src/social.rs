//! What makes the community a social network: following people, reposting
//! and quoting posts, naming people with @Name and topics with #tag, and
//! the counts on a profile.
//!
//! A repost is a post of its own whose `repost` column points at the post
//! it shares. With no words it's a plain repost, shown as the original with
//! "Name reposted" above it, once per person; with words it's a quote, the
//! original shown small inside it.

use crate::api::{App, Failure, refused};
use crate::store::{Store, now};
use anyhow::{Result, bail};
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

/// Tags kept from one post, and how long one may be.
const MAX_TAGS: usize = 10;
const MAX_TAG: usize = 30;
/// People one post may name and tell.
const MAX_MENTIONS: usize = 10;
/// Trending: the tags most used over this many days.
const TRENDING_DAYS: u64 = 7;
const TRENDING: i64 = 8;

/// The #tags written in `body`, lowercase, in order, each once: a # at the
/// start or after something other than a letter, number or underscore,
/// then a letter, then up to 29 letters, numbers or underscores.
pub fn tags_in(body: &str) -> Vec<String> {
    let chars: Vec<char> = body.chars().collect();
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut tags: Vec<String> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '#' && (i == 0 || !(word(chars[i - 1]) || chars[i - 1] == '#')) {
            let tag: String = chars[i + 1..].iter().take_while(|c| word(**c)).collect();
            let length = tag.chars().count();
            if length >= 1
                && length <= MAX_TAG
                && tag.starts_with(|c: char| c.is_ascii_alphabetic())
                && !tags.iter().any(|t| t.eq_ignore_ascii_case(&tag))
                && tags.len() < MAX_TAGS
            {
                tags.push(tag.to_ascii_lowercase());
            }
            i += 1 + length;
        } else {
            i += 1;
        }
    }
    tags
}

/// A tag as asked for in an address: lowercase, without its #, or nothing
/// if it couldn't be one.
pub fn tag_asked(tag: &str) -> Option<String> {
    let tag = tag.trim().trim_start_matches('#').to_ascii_lowercase();
    let ok = !tag.is_empty()
        && tag.len() <= MAX_TAG
        && tag.starts_with(|c: char| c.is_ascii_alphabetic())
        && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    ok.then_some(tag)
}

/// What a message that only shares a post says, for apps that can't show
/// the post as a card.
pub fn shared_words(post: &Value) -> String {
    let name = post["author"]["name"].as_str().unwrap_or("Orien Network");
    let body: String = post["body"].as_str().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = body.chars().take(140).collect();
    let more = if body.chars().count() > 140 { "…" } else { "" };
    if short.is_empty() { format!("Shared a post by {name} from the Community") } else { format!("Shared a post by {name}: “{short}{more}”") }
}

impl Store {
    pub(crate) fn create_social_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS follows (
                 follower INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 followed INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 at INTEGER NOT NULL,
                 PRIMARY KEY (follower, followed)
             );
             CREATE INDEX IF NOT EXISTS follows_of ON follows(followed, at);
             -- The people a post names with @Name.
             CREATE TABLE IF NOT EXISTS post_mentions (
                 post INTEGER NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 PRIMARY KEY (post, account)
             );
             -- The #tags a post carries, lowercase.
             CREATE TABLE IF NOT EXISTS post_tags (
                 post INTEGER NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
                 tag TEXT NOT NULL,
                 PRIMARY KEY (post, tag)
             );
             CREATE INDEX IF NOT EXISTS post_tags_by_tag ON post_tags(tag, post);
             -- Community posts shared in the group chat.
             CREATE TABLE IF NOT EXISTS room_posts (
                 message INTEGER PRIMARY KEY REFERENCES room_messages(id) ON DELETE CASCADE,
                 post INTEGER NOT NULL REFERENCES posts(id) ON DELETE CASCADE
             );",
        )?;
        let has_repost: bool =
            self.db.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('posts') WHERE name = 'repost'", [], |row| row.get(0))?;
        if !has_repost {
            self.db.execute("ALTER TABLE posts ADD COLUMN repost INTEGER REFERENCES posts(id) ON DELETE SET NULL", [])?;
            self.db.execute("CREATE INDEX IF NOT EXISTS posts_reposts ON posts(repost)", [])?;
        }
        Ok(())
    }

    /// After a post or reply is saved: keeps its #tags and the people it
    /// names, and tells each of them (not the author, nor someone who
    /// blocked them, nor the owner of the post replied to, who is told of
    /// the reply already).
    pub(crate) fn after_post(&self, post: i64, author: i64, body: &str, parent: Option<i64>) -> Result<()> {
        for tag in tags_in(body) {
            self.db.execute("INSERT OR IGNORE INTO post_tags (post, tag) VALUES (?1, ?2)", params![post, tag])?;
        }
        let replied_to = match parent {
            Some(parent) => self.post_owner(parent)?,
            None => None,
        };
        let mut told = 0;
        for name in crate::room::mentioned_names(body) {
            if told >= MAX_MENTIONS {
                break;
            }
            let Some(account) = self.account_by_name(&name)? else { continue };
            if account == author || self.is_suspended(account)? {
                continue;
            }
            if self.db.execute("INSERT OR IGNORE INTO post_mentions (post, account) VALUES (?1, ?2)", params![post, account])? == 0 {
                continue;
            }
            told += 1;
            if Some(account) != replied_to {
                self.tell_one(account, "mention", post, Some(author), "", now())?;
            }
        }
        crate::rays::quietly("post", self.rays_after_post(post, author, body, parent));
        Ok(())
    }

    /// The people a post names, as they're called now, with their faces.
    pub(crate) fn post_named(&self, post: i64) -> Result<Vec<Value>> {
        let mut query = self.db.prepare_cached(
            "SELECT a.id, a.name, a.picture FROM post_mentions m JOIN accounts a ON a.id = m.account
             WHERE m.post = ?1 AND a.id NOT IN (SELECT account FROM suspended) ORDER BY a.name",
        )?;
        let rows = query.query_map([post], |row| {
            Ok(json!({ "id": row.get::<_, i64>(0)?, "name": row.get::<_, String>(1)?, "picture": row.get::<_, Option<String>>(2)? }))
        })?;
        self.named_faces(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The post a repost or quote of `post` shares: the post itself, or for
    /// a plain repost the post it reposted. Only posts that are up and not
    /// replies can be shared.
    pub fn repost_target(&self, post: i64) -> Result<i64> {
        let found: Option<(Option<i64>, String, Option<i64>, bool, String)> = self
            .db
            .query_row(
                "SELECT parent, body, repost, removed = 0, kind FROM posts WHERE id = ?1",
                [post],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            )
            .optional()?;
        match found {
            Some((None, body, Some(original), true, _)) if body.is_empty() => self.repost_target(original),
            Some((None, _, _, true, kind)) if kind != "swap" => Ok(post),
            Some((Some(_), ..)) => bail!("replies can't be reposted"),
            _ => bail!("that post is gone"),
        }
    }

    /// `account` reposts `post`, or takes their repost back. Gives whether
    /// it is reposted now.
    pub fn toggle_repost(&self, account: i64, post: i64) -> Result<bool> {
        let original = self.repost_target(post)?;
        let mine: Option<i64> = self
            .db
            .query_row(
                "SELECT id FROM posts WHERE author = ?1 AND repost = ?2 AND body = '' AND removed = 0",
                params![account, original],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(id) = mine {
            self.db.execute("UPDATE posts SET removed = 1 WHERE id = ?1", [id])?;
            self.db.execute("DELETE FROM notices WHERE kind = 'repost' AND post = ?1 AND actor = ?2", params![original, account])?;
            return Ok(false);
        }
        self.may_repost(account)?;
        self.public_burst(account, crate::spam::Place::Community(None, None), false, now())?;
        let at = now();
        self.db.execute(
            "INSERT INTO posts (author, kind, body, created, repost) VALUES (?1, 'post', '', ?2, ?3)",
            params![account, at as i64, original],
        )?;
        if let Some(owner) = self.post_owner(original)? {
            self.tell_one(owner, "repost", original, Some(account), "", at)?;
        }
        crate::rays::quietly("repost", self.rays_after_repost(original, account));
        Ok(true)
    }

    /// Marks the new post `id` as quoting `original` and tells its owner.
    pub fn quote(&self, id: i64, author: i64, original: i64) -> Result<()> {
        self.db.execute("UPDATE posts SET repost = ?1 WHERE id = ?2", params![original, id])?;
        if let Some(owner) = self.post_owner(original)? {
            self.tell_one(owner, "quote", id, Some(author), "", now())?;
        }
        crate::rays::quietly("quote", self.rays_after_repost(original, author));
        Ok(())
    }

    /// `follower` follows `followed`, or stops. Gives whether they follow now.
    pub fn follow(&self, follower: i64, followed: i64, on: bool) -> Result<bool> {
        if follower == followed {
            bail!("you can't follow yourself");
        }
        if on {
            let there: bool = self.db.query_row("SELECT COUNT(*) > 0 FROM accounts WHERE id = ?1", [followed], |row| row.get(0))?;
            if !there || self.is_suspended(followed)? || self.blocked_either(follower, followed)? {
                bail!("that person can't be followed");
            }
            self.db.execute(
                "INSERT OR IGNORE INTO follows (follower, followed, at) VALUES (?1, ?2, ?3)",
                params![follower, followed, now() as i64],
            )?;
            crate::rays::quietly("follow", self.rays_after_follow(follower, followed));
        } else {
            self.db.execute("DELETE FROM follows WHERE follower = ?1 AND followed = ?2", params![follower, followed])?;
        }
        Ok(on)
    }

    /// A profile's counts, and how the viewer and they are linked.
    pub fn social_of(&self, viewer: Option<i64>, account: i64) -> Result<Value> {
        let count = |sql: &str| -> Result<i64> { Ok(self.db.query_row(sql, [account], |row| row.get(0))?) };
        let followers = count(
            "SELECT COUNT(*) FROM follows WHERE followed = ?1 AND follower NOT IN (SELECT account FROM suspended)",
        )?;
        let following = count(
            "SELECT COUNT(*) FROM follows WHERE follower = ?1 AND followed NOT IN (SELECT account FROM suspended)",
        )?;
        let posts = count("SELECT COUNT(*) FROM posts WHERE author = ?1 AND parent IS NULL AND removed = 0 AND kind = 'post'")?;
        let (you_follow, follows_you) = match viewer {
            Some(viewer) if viewer != account => {
                let one = |a: i64, b: i64| -> Result<bool> {
                    Ok(self.db.query_row(
                        "SELECT COUNT(*) > 0 FROM follows WHERE follower = ?1 AND followed = ?2",
                        params![a, b],
                        |row| row.get(0),
                    )?)
                };
                (one(viewer, account)?, one(account, viewer)?)
            }
            _ => (false, false),
        };
        Ok(json!({
            "followers": followers, "following": following, "posts": posts, "you_follow": you_follow, "follows_you": follows_you,
            "known": self.known_followers(viewer, account)?,
            "photos": self.recent_photos(account)?,
            "similar": self.similar_people(viewer, account)?,
        }))
    }

    /// People the viewer follows who follow `account` too: up to three
    /// faces, and how many in all.
    fn known_followers(&self, viewer: Option<i64>, account: i64) -> Result<Value> {
        let Some(viewer) = viewer.filter(|v| *v != account) else { return Ok(json!({ "people": [], "count": 0 })) };
        let pick = "FROM follows mine JOIN follows theirs ON theirs.follower = mine.followed AND theirs.followed = ?2
                    JOIN accounts a ON a.id = mine.followed
                    WHERE mine.follower = ?1 AND a.id <> ?2 AND a.id NOT IN (SELECT account FROM suspended)";
        let count: i64 = self.db.query_row(&format!("SELECT COUNT(*) {pick}"), params![viewer, account], |row| row.get(0))?;
        let mut query = self.db.prepare(&format!("SELECT a.id, a.name, a.picture {pick} ORDER BY theirs.at DESC LIMIT 3"))?;
        let people: Vec<Value> = query
            .query_map(params![viewer, account], |row| {
                Ok(json!({ "id": row.get::<_, i64>(0)?, "name": row.get::<_, String>(1)?, "picture": row.get::<_, Option<String>>(2)? }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(json!({ "people": people, "count": count }))
    }

    /// The photos on `account`'s newest posts and replies, for a small
    /// gallery on their page.
    fn recent_photos(&self, account: i64) -> Result<Vec<Value>> {
        let mut query = self.db.prepare(
            "SELECT pp.name, pp.width, pp.height, p.id, COALESCE(p.parent, p.id) FROM post_pictures pp JOIN posts p ON p.id = pp.post
             WHERE pp.account = ?1 AND p.author = ?1 AND p.removed = 0
             ORDER BY p.created DESC, pp.position LIMIT 6",
        )?;
        let rows = query.query_map([account], |row| {
            Ok(json!({ "name": row.get::<_, String>(0)?, "width": row.get::<_, i64>(1)?, "height": row.get::<_, i64>(2)?,
                       "post": row.get::<_, i64>(3)?, "top": row.get::<_, i64>(4)? }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// People like `account`: those their followers also follow, then those
    /// they follow, that the viewer doesn't follow yet.
    fn similar_people(&self, viewer: Option<i64>, account: i64) -> Result<Vec<Value>> {
        let mut query = self.db.prepare(
            "SELECT a.id, a.name, a.picture, a.bio,
                    (SELECT COUNT(*) FROM follows o JOIN follows f ON f.follower = o.follower
                      WHERE o.followed = ?1 AND f.followed = a.id) AS shared,
                    EXISTS (SELECT 1 FROM follows WHERE follower = ?1 AND followed = a.id) AS theirs,
                    (SELECT COUNT(*) FROM follows WHERE followed = a.id) AS fans
             FROM accounts a
             WHERE a.id <> ?1 AND a.id <> ?2 AND a.id NOT IN (SELECT account FROM suspended)
               AND a.id NOT IN (SELECT followed FROM follows WHERE follower = ?2)
               AND a.id NOT IN (SELECT blocker FROM blocks WHERE blocked = ?2 UNION SELECT blocked FROM blocks WHERE blocker = ?2)
               AND EXISTS (SELECT 1 FROM verified_wallets v WHERE v.account = a.id AND v.proven IS NOT NULL)
               AND (a.id IN (SELECT followed FROM follows WHERE follower = ?1)
                    OR a.id IN (SELECT f.followed FROM follows o JOIN follows f ON f.follower = o.follower WHERE o.followed = ?1))
             ORDER BY shared + theirs * 2 DESC, fans DESC, a.id DESC LIMIT 3",
        )?;
        let rows: Vec<(i64, String, Option<String>, String)> = query
            .query_map(params![account, viewer.unwrap_or(-1)], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut people = Vec::new();
        for (id, name, picture, bio) in rows {
            people.push(json!({ "id": id, "name": name, "picture": picture, "bio": bio, "badges": self.badges(id)?, "look": self.look(id)?, "you_follow": false, "you": Some(id) == viewer }));
        }
        Ok(people)
    }

    /// Who follows `account` (or whom it follows), most recent first.
    pub fn follow_list(&self, viewer: Option<i64>, account: i64, followers: bool) -> Result<Vec<Value>> {
        let (them, us) = if followers { ("follower", "followed") } else { ("followed", "follower") };
        let mut query = self.db.prepare(&format!(
            "SELECT a.id, a.name, a.picture, a.bio FROM follows f JOIN accounts a ON a.id = f.{them}
             WHERE f.{us} = ?1 AND a.id NOT IN (SELECT account FROM suspended)
               AND a.id NOT IN (SELECT blocker FROM blocks WHERE blocked = ?2 UNION SELECT blocked FROM blocks WHERE blocker = ?2)
             ORDER BY f.at DESC LIMIT 200"
        ))?;
        let rows: Vec<(i64, String, Option<String>, String)> = query
            .query_map(params![account, viewer.unwrap_or(-1)], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut people = Vec::new();
        for (id, name, picture, bio) in rows {
            let you_follow = match viewer {
                Some(viewer) => self.db.query_row(
                    "SELECT COUNT(*) > 0 FROM follows WHERE follower = ?1 AND followed = ?2",
                    params![viewer, id],
                    |row| row.get::<_, bool>(0),
                )?,
                None => false,
            };
            people.push(json!({ "id": id, "name": name, "picture": picture, "bio": bio, "badges": self.badges(id)?, "look": self.look(id)?, "you_follow": you_follow, "you": Some(id) == viewer }));
        }
        Ok(people)
    }

    /// The tags most used in posts lately, with how many posts carry each.
    pub fn trending_tags(&self) -> Result<Vec<Value>> {
        let mut query = self.db.prepare(
            "SELECT t.tag, COUNT(DISTINCT p.author) AS people, COUNT(*) AS posts FROM post_tags t JOIN posts p ON p.id = t.post
             WHERE p.removed = 0 AND p.created > ?1
               AND (p.author IS NULL OR p.author NOT IN (SELECT account FROM suspended))
             GROUP BY t.tag ORDER BY people DESC, posts DESC, MAX(p.created) DESC LIMIT ?2",
        )?;
        let since = now().saturating_sub(TRENDING_DAYS * 86_400) as i64;
        let rows = query.query_map(params![since, TRENDING], |row| {
            Ok(json!({ "tag": row.get::<_, String>(0)?, "posts": row.get::<_, i64>(2)? }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Follows of `account` since `from`, as one line in the bell.
    pub(crate) fn follow_notices(&self, account: i64, from: u64, seen_at: u64) -> Result<Vec<Value>> {
        let mut query = self.db.prepare(
            "SELECT a.name, a.picture, f.at FROM follows f JOIN accounts a ON a.id = f.follower
             WHERE f.followed = ?1 AND f.at > ?2 AND a.id NOT IN (SELECT account FROM suspended)
               AND a.id NOT IN (SELECT blocked FROM blocks WHERE blocker = ?1)
             ORDER BY f.at DESC",
        )?;
        let rows: Vec<(String, Option<String>, i64)> = query
            .query_map(params![account, from as i64], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let Some(&(_, _, newest)) = rows.first() else { return Ok(Vec::new()) };
        let faces: Vec<Value> = rows.iter().take(3).map(|(name, picture, _)| json!({ "name": name, "picture": picture })).collect();
        Ok(vec![json!({
            "kind": "follow",
            "text": "",
            "time": newest,
            "unseen": newest as u64 > seen_at,
            "people": faces,
            "others": rows.len().saturating_sub(3),
            "emojis": [],
        })])
    }

    /// People worth following for `viewer`: ones who posted lately and whom
    /// others follow, that the viewer doesn't follow yet.
    pub fn who_to_follow(&self, viewer: Option<i64>) -> Result<Vec<Value>> {
        let mut query = self.db.prepare(
            "SELECT a.id, a.name, a.picture, a.bio,
                    (SELECT COUNT(*) FROM follows f WHERE f.followed = a.id) AS fans,
                    (SELECT COUNT(*) FROM posts p WHERE p.author = a.id AND p.removed = 0 AND p.kind = 'post' AND p.created > ?2) AS lately
             FROM accounts a
             WHERE a.id <> ?1 AND a.id NOT IN (SELECT account FROM suspended)
               AND a.id NOT IN (SELECT followed FROM follows WHERE follower = ?1)
               AND a.id NOT IN (SELECT blocker FROM blocks WHERE blocked = ?1 UNION SELECT blocked FROM blocks WHERE blocker = ?1)
               AND EXISTS (SELECT 1 FROM verified_wallets v WHERE v.account = a.id AND v.proven IS NOT NULL)
               AND EXISTS (SELECT 1 FROM posts p WHERE p.author = a.id AND p.removed = 0 AND p.kind = 'post')
             ORDER BY fans * 3 + lately DESC, a.id DESC LIMIT 4",
        )?;
        let since = now().saturating_sub(14 * 86_400) as i64;
        let rows: Vec<(i64, String, Option<String>, String, i64)> = query
            .query_map(params![viewer.unwrap_or(-1), since], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut people = Vec::new();
        for (id, name, picture, bio, followers) in rows {
            people.push(json!({ "id": id, "name": name, "picture": picture, "bio": bio, "followers": followers, "badges": self.badges(id)?, "look": self.look(id)? }));
        }
        Ok(people)
    }

    /// `author` shares `post` in the group chat, with `body` (checked and
    /// screened already, or empty) above it.
    pub fn room_share_post(&self, author: i64, body: &str, post: i64) -> Result<i64> {
        let original = self.repost_target(post)?;
        self.may_talk(author)?;
        self.room_limit(author)?;
        self.check_share(author, original, body, now())?;
        self.db.execute(
            "INSERT INTO room_messages (author, body, created) VALUES (?1, ?2, ?3)",
            params![author, body.trim(), now() as i64],
        )?;
        let id = self.db.last_insert_rowid();
        self.db.execute("INSERT INTO room_posts (message, post) VALUES (?1, ?2)", params![id, original])?;
        self.bump_room_message(id)?;
        Ok(id)
    }

    /// The post a group chat message shares, as `viewer` sees it; a post
    /// that's gone, or hidden from them, says so.
    pub(crate) fn room_shared_post(&self, message: i64, viewer: Option<i64>) -> Result<Option<Value>> {
        let post: Option<i64> = self.db.query_row("SELECT post FROM room_posts WHERE message = ?1", [message], |row| row.get(0)).optional()?;
        let Some(post) = post else { return Ok(None) };
        Ok(Some(self.one_post(viewer, post)?.unwrap_or_else(|| json!({ "id": post, "gone": true }))))
    }

    fn may_repost(&self, account: i64) -> Result<()> {
        if self.verified_wallets(account)?.is_empty() {
            bail!("verify one of your wallets first: only accounts with a verified wallet can repost");
        }
        Ok(())
    }
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/community/posts/{id}/repost", post(repost))
        .route("/api/market/community/people/{id}", get(person))
        .route("/api/market/community/people/{id}/follow", post(follow).delete(unfollow))
        .route("/api/market/community/people/{id}/followers", get(followers))
        .route("/api/market/community/people/{id}/following", get(following))
        .route("/api/market/community/tags", get(tags))
        .route("/api/market/community/suggested", get(suggested))
        .route("/api/market/community/search", get(search))
}

async fn repost(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let _writer = app.writers.lock(account).await;
    let on = app.store().toggle_repost(account, id).map_err(refused)?;
    Ok(Json(json!({ "reposted": on })).into_response())
}

/// Someone that `viewer` may see: not suspended, no block either way.
fn visible(store: &Store, viewer: Option<i64>, id: i64) -> Result<(), Failure> {
    if store.is_suspended(id)? || viewer.is_some_and(|v| store.blocked_either(id, v).unwrap_or(false)) {
        return Err(Failure::NotFound);
    }
    Ok(())
}

async fn person(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Response, Failure> {
    let viewer = app.signed_in(&headers).ok();
    let store = app.store();
    visible(&store, viewer, id)?;
    Ok(Json(store.social_of(viewer, id)?).into_response())
}

async fn follow(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let store = app.store();
    store.follow(account, id, true).map_err(refused)?;
    Ok(Json(store.social_of(Some(account), id)?).into_response())
}

async fn unfollow(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Response, Failure> {
    let account = app.signed_in(&headers)?;
    let store = app.store();
    store.follow(account, id, false).map_err(refused)?;
    Ok(Json(store.social_of(Some(account), id)?).into_response())
}

async fn followers(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Response, Failure> {
    let viewer = app.signed_in(&headers).ok();
    let store = app.store();
    visible(&store, viewer, id)?;
    Ok(Json(json!({ "people": store.follow_list(viewer, id, true)? })).into_response())
}

async fn following(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Response, Failure> {
    let viewer = app.signed_in(&headers).ok();
    let store = app.store();
    visible(&store, viewer, id)?;
    Ok(Json(json!({ "people": store.follow_list(viewer, id, false)? })).into_response())
}

#[derive(Deserialize)]
pub struct Unused {}

async fn suggested(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let viewer = app.signed_in(&headers).ok();
    let people = app.store().who_to_follow(viewer)?;
    Ok(([(axum::http::header::CACHE_CONTROL, "private, max-age=60")], Json(json!({ "people": people }))).into_response())
}

#[derive(Deserialize)]
pub struct Search {
    q: String,
}

/// One search across the community: people, #tags and posts.
async fn search(State(app): State<Arc<App>>, headers: HeaderMap, Query(asked): Query<Search>) -> Result<Response, Failure> {
    let viewer = app.signed_in(&headers).ok();
    let q = asked.q.trim();
    let bare = q.trim_start_matches(['#', '@']);
    let people = if q.starts_with('#') { Vec::new() } else { app.community().find_members(&app.store(), bare, viewer)? };
    let store = app.store();
    let tags = if q.starts_with('@') { Vec::new() } else { store.search_tags(bare)? };
    let posts = if q.starts_with('@') { Vec::new() } else { store.search_posts(viewer, q)? };
    Ok(([(axum::http::header::CACHE_CONTROL, "private, max-age=30")], Json(json!({ "people": people, "tags": tags, "posts": posts }))).into_response())
}

async fn tags(State(app): State<Arc<App>>, Query(_): Query<Unused>) -> Result<Response, Failure> {
    let trending = app.store().trending_tags()?;
    Ok(([(axum::http::header::CACHE_CONTROL, "public, max-age=60")], Json(json!({ "tags": trending }))).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Store {
        fn notices_social_for_tests(&self, account: i64) -> Result<Vec<Value>> {
            self.notices_social(account, false, false, false, true)
        }
    }

    fn people() -> (Store, i64, i64, i64) {
        let store = Store::in_memory().unwrap();
        let mut ids = Vec::new();
        for (i, name) in ["Maya", "Sam", "Ana"].iter().enumerate() {
            let id = store.create_account_with_email(name, &format!("{name}@example.com")).unwrap().id;
            store.verified_wallet_for_tests(id, &format!("{i}").repeat(64)).unwrap();
            ids.push(id);
        }
        (store, ids[0], ids[1], ids[2])
    }

    #[test]
    fn a_profile_shows_who_you_know_their_photos_and_similar_people() {
        let (store, maya, sam, ana) = people();
        let lee = store.create_account_with_email("Lee", "lee@example.com").unwrap().id;
        store.verified_wallet_for_tests(lee, &"9".repeat(64)).unwrap();
        // Ana follows Sam; Sam follows Maya: Sam is someone Ana knows who follows Maya.
        store.follow(ana, sam, true).unwrap();
        store.follow(sam, maya, true).unwrap();
        // Maya's followers also follow Lee: Lee is like Maya.
        store.follow(sam, lee, true).unwrap();
        let card = store.social_of(Some(ana), maya).unwrap();
        assert_eq!(card["known"]["count"], 1);
        assert_eq!(card["known"]["people"][0]["name"], "Sam");
        let similar: Vec<&str> = card["similar"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
        assert_eq!(similar, vec!["Lee"], "Sam is already followed by Ana; Maya and Ana are left out");
        // Photos on Maya's posts, newest first; none from removed posts.
        store.add_post_picture(maya, "pic-a", 800, 600).unwrap();
        let shown = store.add_post_with(maya, "look", None, None, &["pic-a".to_string()], None, None).unwrap();
        assert_eq!(store.social_of(None, maya).unwrap()["photos"][0]["post"], shown);
        store.remove_post(shown).unwrap();
        assert!(store.social_of(None, maya).unwrap()["photos"].as_array().unwrap().is_empty());
    }

    #[test]
    fn tags_are_words_after_a_hash() {
        assert_eq!(tags_in("#Mining is fun #orien_net #mining again"), vec!["mining", "orien_net"]);
        assert!(tags_in("a#b ## #1st #").is_empty());
        assert_eq!(tag_asked("#Orien"), Some("orien".into()));
        assert_eq!(tag_asked("1x"), None);
        assert_eq!(tag_asked("a b"), None);
    }

    #[test]
    fn mentions_and_tags_are_kept_and_told() {
        let (store, maya, sam, ana) = people();
        let post = store.add_post(maya, "gm @Sam and @nobody, #Staking is live", None).unwrap();
        // Old apps read the names, newer ones the faces too.
        let shown = store.one_post(None, post).unwrap().unwrap();
        assert_eq!(shown["mentions"], json!(["Sam"]));
        assert_eq!(shown["named"], json!([{ "id": sam, "name": "Sam", "picture": null, "look": null }]));
        let plain = store.add_post(ana, "gm", None).unwrap();
        assert!(store.one_post(None, plain).unwrap().unwrap().get("named").is_none());
        let lines = store.notices_social_for_tests(sam).unwrap();
        assert_eq!(lines[0]["kind"], "mention");
        assert!(store.notices_social_for_tests(ana).unwrap().is_empty());
        let feed = store.feed(None, None, None, None, None, "", Some("staking")).unwrap();
        assert_eq!(feed.len(), 1);
        assert_eq!(store.trending_tags().unwrap()[0]["tag"], "staking");
        // A reply naming the post's owner tells them once, as a reply.
        store.add_post(sam, "thanks @Maya", Some(post)).unwrap();
        let kinds: Vec<String> = store.notices_social_for_tests(maya).unwrap().iter().map(|l| l["kind"].as_str().unwrap().to_string()).collect();
        assert_eq!(kinds, vec!["reply"]);
    }

    #[test]
    fn reposts_show_the_original_once_per_person_and_can_be_undone() {
        let (store, maya, sam, ana) = people();
        let post = store.add_post(maya, "First block mined", None).unwrap();
        let newer = store.add_post(ana, "Hello all", None).unwrap();
        assert!(store.toggle_repost(sam, post).unwrap());
        // The post shows once, back at the top, with who reposted it.
        let feed = store.feed(Some(ana), None, None, Some("people"), None, "repost", None).unwrap();
        assert_eq!(feed.len(), 2);
        assert_eq!(feed[0]["id"], post, "a repost brings the original to the top");
        assert_eq!(feed[0]["reposted_by"]["name"], "Sam");
        assert_eq!(feed[0]["reposters"]["count"], 1);
        assert_eq!(feed[0]["reposters"]["people"][0]["name"], "Sam");
        assert_ne!(feed[0]["feed_id"], post);
        assert_eq!(feed[1]["id"], newer);
        assert_eq!(store.notices_social_for_tests(maya).unwrap()[0]["kind"], "repost");
        // Older apps don't see plain reposts, and keep every post.
        assert_eq!(store.feed(Some(ana), None, None, Some("people"), None, "", None).unwrap().len(), 2);
        // On Sam's page, his repost shows as his.
        let page = store.feed(Some(ana), None, None, None, Some(sam), "repost", None).unwrap();
        assert_eq!(page.len(), 1);
        assert_eq!(page[0]["reposted_by"]["name"], "Sam");
        // A second repost: still once, both named, newest first.
        let repost_id = feed[0]["feed_id"].as_i64().unwrap();
        assert!(store.toggle_repost(ana, repost_id).unwrap());
        let feed = store.feed(Some(maya), None, None, Some("people"), None, "repost", None).unwrap();
        assert_eq!(feed.iter().filter(|p| p["id"] == post).count(), 1);
        assert_eq!(feed[0]["reposters"]["count"], 2);
        assert_eq!(feed[0]["reposters"]["people"][0]["name"], "Ana");
        // Taken back: the other repost still shows.
        assert!(!store.toggle_repost(sam, post).unwrap());
        let feed = store.feed(Some(sam), None, None, Some("people"), None, "repost", None).unwrap();
        assert_eq!(feed.len(), 2);
        assert_eq!(feed[0]["reposted"], false);
        assert_eq!(feed[0]["reposters"]["count"], 1);
        // A quote shows the original inside it.
        let quote = store.add_post(ana, "So good", None).unwrap();
        store.quote(quote, ana, post).unwrap();
        let feed = store.feed(Some(sam), None, None, Some("people"), None, "repost", None).unwrap();
        assert_eq!(feed[0]["quote"]["id"], post);
        // Once the original is gone, plain reposts go and quotes say so.
        store.remove_own_post(maya, post).unwrap();
        let feed = store.feed(Some(sam), None, None, Some("people"), None, "repost", None).unwrap();
        assert_eq!(feed.len(), 2);
        assert_eq!(feed[0]["quote"]["gone"], true);
    }

    #[test]
    fn a_post_shared_in_the_group_chat_shows_as_a_card() {
        let (store, maya, sam, _) = people();
        let post = store.add_post(maya, "First block mined", None).unwrap();
        store.room_share_post(sam, "", post).unwrap();
        store.room_share_post(sam, "look at this", post).unwrap();
        let page = store.room_rows(None, false, "m.removed = 0", "ASC", 0, 10).unwrap();
        assert_eq!(page[0]["post"]["id"], post);
        assert_eq!(page[0]["post_only"], true);
        assert_eq!(page[0]["body"], "Shared a post by Maya: “First block mined”");
        assert_eq!(page[1]["body"], "look at this");
        store.remove_own_post(maya, post).unwrap();
        let page = store.room_rows(None, false, "m.removed = 0", "ASC", 0, 10).unwrap();
        assert_eq!(page[0]["post"]["gone"], true);
    }

    #[test]
    fn following_fills_the_following_feed_and_the_counts() {
        let (store, maya, sam, ana) = people();
        store.add_post(maya, "from Maya", None).unwrap();
        store.add_post(ana, "from Ana", None).unwrap();
        store.add_post(sam, "from Sam", None).unwrap();
        store.follow(sam, maya, true).unwrap();
        assert!(store.follow(sam, sam, true).is_err());
        let feed = store.feed(Some(sam), None, None, Some("following"), None, "", None).unwrap();
        let bodies: Vec<&str> = feed.iter().map(|p| p["body"].as_str().unwrap()).collect();
        assert_eq!(bodies, vec!["from Sam", "from Maya"]);
        let counts = store.social_of(Some(sam), maya).unwrap();
        assert_eq!((counts["followers"].as_i64(), counts["posts"].as_i64(), counts["you_follow"].as_bool()), (Some(1), Some(1), Some(true)));
        assert_eq!(store.social_of(Some(maya), sam).unwrap()["follows_you"], true);
        assert_eq!(store.follow_list(None, maya, true).unwrap()[0]["name"], "Sam");
        assert_eq!(store.follow_notices(maya, 0, 0).unwrap()[0]["kind"], "follow");
        store.follow(sam, maya, false).unwrap();
        assert_eq!(store.social_of(None, maya).unwrap()["followers"], 0);
    }
}
