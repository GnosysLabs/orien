//! For you: Community's people posts ranked by how people engage with them,
//! not by when they were written.
//!
//! Each post of the last week starts with 4 points and gains points from
//! other people: a reaction (worth less from someone who reacts to
//! everything), 3 for a reply, 4 for a repost or quote and 6 for a tip; each
//! person once per kind per post, and at most 6 points from one person to
//! one author's posts of one day, so a friend can't carry someone's feed.
//! Points halve every 18 hours. A signed-in viewer sees the people they
//! follow, and what those people engaged with, a little higher, and what
//! they've already answered a little lower. One author doesn't fill the top:
//! each further post of theirs counts for less. Two places near the top go
//! to posts under three hours old, so new posts get seen.
//!
//! Rays and the spotlight play no part. A post in the spotlight is left out:
//! the first page carries it on top. Once the week's posts run out, older
//! posts follow, newest first, in the same pages.
//!
//! No two visits read the same. The app tells which posts were on screen,
//! and those come after every post the viewer hasn't seen yet. Each visit
//! also brings its own number (`mix`), which moves posts of about the same
//! score around: a little among the new ones, more among those already
//! seen, so someone who has read everything still finds a full, different
//! page. Apps that send no `mix` get the plain order.
//!
//! The whole order is worked out on each request, from a few queries over
//! the week's posts, at a time and a mix the app keeps (`at`, `mix`) so the
//! pages it asks for after the first stay the same order: what is seen
//! after `at` counts from the next visit on.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use rusqlite::params;
use serde_json::{Value, json};

use crate::community::PAGE;
use crate::store::Store;

/// The posts ranked: the last week's.
const WINDOW: i64 = 7 * 86_400;
/// Points every post starts with.
const START: f64 = 4.0;
const REPLY: f64 = 3.0;
const REPOST: f64 = 4.0;
const TIP: f64 = 6.0;
/// The most points one person adds to one author's posts of one day.
const PAIR_CAP: f64 = 6.0;
/// Points halve every this many hours.
const HALF_LIFE_HOURS: f64 = 18.0;
/// A reaction counts in full from someone who reacted to up to this many
/// posts of the week, less beyond: sqrt(25 / N).
const REACTIONS_IN_FULL: f64 = 25.0;
/// An author's first, second, third and later posts in the ranking.
const REPEAT: [f64; 4] = [1.0, 0.6, 0.35, 0.2];
/// Where new posts are moved to (fourth and eighth), and how new they are.
const FRESH_SLOTS: [usize; 2] = [3, 7];
const FRESH_SECS: i64 = 3 * 3600;
/// How far a visit's mix moves a score, up or down, in halvings: a post not
/// seen yet by up to half of one (9 hours of age), a seen one by up to 1.5.
const MIX_NEW: f64 = 0.5;
const MIX_SEEN: f64 = 1.5;
/// The most posts one report of what was on screen may name.
pub const SEEN_MOST: usize = 200;

/// The posts For you may show, at `?1`, for viewer `?2`: top-level people
/// posts that are up, not plain reposts, from no one suspended or blocked
/// either way, and not in the spotlight.
const SHOWN: &str = "p.parent IS NULL AND p.kind = 'post' AND p.removed = 0 AND p.author IS NOT NULL
     AND NOT (p.repost IS NOT NULL AND p.body = '')
     AND p.created <= ?1
     AND p.author NOT IN (SELECT account FROM suspended)
     AND p.author NOT IN (SELECT blocker FROM blocks WHERE blocked = ?2 UNION SELECT blocked FROM blocks WHERE blocker = ?2)
     AND p.id NOT IN (SELECT s.post FROM spotlights s JOIN posts q ON q.id = s.post
                      WHERE s.ends > ?1 AND q.removed = 0 AND s.account NOT IN (SELECT account FROM suspended))";

/// A post in the running.
#[derive(Clone, Debug)]
struct Candidate {
    id: i64,
    author: i64,
    created: i64,
    score: f64,
    fresh: bool,
    /// The viewer has had it on screen, answered it or wrote it.
    seen: bool,
}

/// Who engaged with the candidates, each person once per kind per post,
/// leaving out the author and suspended accounts.
#[derive(Default)]
struct Engagement {
    reactions: Vec<(i64, i64)>,
    replies: Vec<(i64, i64)>,
    reposts: Vec<(i64, i64)>,
    tips: Vec<(i64, i64)>,
    /// How many of the week's posts each reactor reacted to.
    reacted_to: HashMap<i64, i64>,
}

impl Store {
    pub(crate) fn create_for_you_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "-- The week's posts each account has had on screen, so For you puts
             -- the others first. Shown to no one, and gone with the week.
             CREATE TABLE IF NOT EXISTS seen_posts (
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 post INTEGER NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
                 -- When it was first on screen.
                 at INTEGER NOT NULL,
                 PRIMARY KEY (account, post)
             ) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS seen_posts_by_post ON seen_posts(post);",
        )?;
        Ok(())
    }

    /// Notes that `account` had `posts` on screen at `at`. Only the week's
    /// top-level people posts are kept, each once; older rows go.
    pub fn saw_posts(&self, account: i64, posts: &[i64], at: u64) -> Result<()> {
        let at = at as i64;
        let ids = json!(&posts[..posts.len().min(SEEN_MOST)]).to_string();
        self.db.execute(
            &format!(
                "INSERT OR IGNORE INTO seen_posts (account, post, at)
                 SELECT ?1, p.id, ?3 FROM json_each(?2) j JOIN posts p ON p.id = j.value
                 WHERE p.parent IS NULL AND p.kind = 'post' AND p.created > ?3 - {WINDOW}"
            ),
            params![account, ids, at],
        )?;
        // Posts are numbered in time: everything before the week's first.
        self.db.execute(
            &format!("DELETE FROM seen_posts WHERE post < (SELECT MIN(id) FROM posts WHERE parent IS NULL AND created > ?1 - {WINDOW})"),
            [at],
        )?;
        Ok(())
    }

    /// A page of For you as `viewer` sees it, at `at`: the posts from
    /// `skip` on, and whether more follow. `mix` is the visit's number.
    pub fn for_you(&self, viewer: Option<i64>, at: u64, mix: Option<u32>, skip: usize, kinds: &str) -> Result<(Vec<Value>, bool)> {
        let at = at as i64;
        let ranked = self.for_you_order(viewer, at, mix)?;
        let page = PAGE as usize;
        let end = skip + page;
        let mut picked: Vec<(i64, bool)> = ranked.iter().skip(skip).take(page).map(|c| (c.id, c.fresh)).collect();
        // Past the week: older posts, newest first, in the same pages.
        let older_skip = skip.saturating_sub(ranked.len());
        let wanted = page - picked.len();
        let viewer_key = viewer.unwrap_or(-1);
        if wanted > 0 {
            let mut query = self.db.prepare(&format!(
                "SELECT p.id FROM posts p WHERE {SHOWN} AND p.created <= ?1 - {WINDOW}
                 ORDER BY p.created DESC, p.id DESC LIMIT ?3 OFFSET ?4"
            ))?;
            let older = query.query_map(params![at, viewer_key, wanted as i64, older_skip as i64], |r| r.get::<_, i64>(0))?;
            for id in older {
                picked.push((id?, false));
            }
        }
        let more = if end < ranked.len() {
            true
        } else {
            let older: i64 = self.db.query_row(
                &format!("SELECT COUNT(*) FROM posts p WHERE {SHOWN} AND p.created <= ?1 - {WINDOW}"),
                params![at, viewer_key],
                |r| r.get(0),
            )?;
            (ranked.len() as i64 + older) > end as i64
        };
        Ok((self.posts_in_order(viewer, &picked, kinds)?, more))
    }

    /// `ids` as the feed shows them, in that order; the fresh ones marked.
    fn posts_in_order(&self, viewer: Option<i64>, ids: &[(i64, bool)], kinds: &str) -> Result<Vec<Value>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let list = ids.iter().map(|(id, _)| id.to_string()).collect::<Vec<_>>().join(",");
        let filter = format!("p.id IN ({list}) AND ?1 = ?1 AND ?3 < 0");
        let mut found: HashMap<i64, Value> = self
            .posts_where(viewer, &filter, "p.id", 0, None, Some(kinds), true)?
            .into_iter()
            .filter_map(|post| post["id"].as_i64().map(|id| (id, post)))
            .collect();
        Ok(ids
            .iter()
            .filter_map(|(id, fresh)| {
                let mut post = found.remove(id)?;
                if *fresh {
                    post["rank"] = json!("fresh");
                }
                Some(post)
            })
            .collect())
    }

    /// The week's posts at `at` in For you's order.
    fn for_you_order(&self, viewer: Option<i64>, at: i64, mix: Option<u32>) -> Result<Vec<Candidate>> {
        let mut candidates = self.for_you_scored(viewer, at, mix.is_none())?;
        if let Some(mix) = mix {
            self.mark_seen(&mut candidates, viewer, at)?;
            shuffle(&mut candidates, mix);
        }
        rank(&mut candidates, at);
        Ok(candidates)
    }

    /// Marks what `viewer` had seen by `at`: on screen, answered, or their own.
    fn mark_seen(&self, candidates: &mut [Candidate], viewer: Option<i64>, at: i64) -> Result<()> {
        let Some(viewer) = viewer else { return Ok(()) };
        let mut query = self.db.prepare_cached(
            "SELECT post FROM seen_posts WHERE account = ?1 AND at <= ?2
             -- Reactions carry no time: one given on this visit waits, as its post does.
             UNION SELECT r.post FROM reactions r WHERE r.account = ?1
               AND NOT EXISTS (SELECT 1 FROM seen_posts s WHERE s.account = ?1 AND s.post = r.post AND s.at > ?2)
             UNION SELECT parent FROM posts WHERE author = ?1 AND parent IS NOT NULL AND removed = 0 AND created <= ?2",
        )?;
        let seen: HashSet<i64> = query.query_map([viewer, at], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        for c in candidates {
            c.seen = c.author == viewer || seen.contains(&c.id);
        }
        Ok(())
    }

    /// The week's posts at `at`, each with its score, not yet ranked.
    /// `answers`: the viewer's own reactions and replies count, and lower a
    /// post for them. Not with a mix: what they answered comes after the
    /// unseen posts anyway, and reacting mustn't move a page being read.
    fn for_you_scored(&self, viewer: Option<i64>, at: i64, answers: bool) -> Result<Vec<Candidate>> {
        let mut query = self.db.prepare(&format!(
            "SELECT p.id, p.author, p.created FROM posts p WHERE {SHOWN} AND p.created > ?1 - {WINDOW}"
        ))?;
        let mut candidates: Vec<Candidate> = query
            .query_map(params![at, viewer.unwrap_or(-1)], |r| {
                Ok(Candidate { id: r.get(0)?, author: r.get(1)?, created: r.get(2)?, score: 0.0, fresh: false, seen: false })
            })?
            .collect::<rusqlite::Result<_>>()?;
        if candidates.is_empty() {
            return Ok(candidates);
        }
        let mut engagement = self.engagement(&candidates, at)?;
        if let Some(viewer) = viewer.filter(|_| !answers) {
            for list in [&mut engagement.reactions, &mut engagement.replies, &mut engagement.reposts, &mut engagement.tips] {
                list.retain(|&(_, who)| who != viewer);
            }
        }
        let follows: HashSet<i64> = match viewer {
            Some(viewer) => {
                let mut query = self.db.prepare_cached("SELECT followed FROM follows WHERE follower = ?1")?;
                query.query_map([viewer], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
            }
            None => HashSet::new(),
        };
        score(&mut candidates, &engagement, viewer, &follows, at);
        Ok(candidates)
    }

    /// Who engaged with `candidates`, from plain SQL over their ids.
    fn engagement(&self, candidates: &[Candidate], at: i64) -> Result<Engagement> {
        let ids = json!(candidates.iter().map(|c| c.id).collect::<Vec<_>>()).to_string();
        let cand = "WITH cand(id, author) AS (SELECT p.id, p.author FROM json_each(?1) j JOIN posts p ON p.id = j.value)";
        let pairs = |sql: &str| -> Result<Vec<(i64, i64)>> {
            let mut query = self.db.prepare(&format!("{cand} {sql}"))?;
            Ok(query.query_map([&ids], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
        };
        let reactions = pairs(
            "SELECT DISTINCT r.post, r.account FROM reactions r JOIN cand c ON c.id = r.post
             WHERE r.account <> c.author AND r.account NOT IN (SELECT account FROM suspended)",
        )?;
        let replies = pairs(
            "SELECT DISTINCT r.parent, r.author FROM posts r JOIN cand c ON c.id = r.parent
             WHERE r.removed = 0 AND r.author IS NOT NULL AND r.author <> c.author
               AND r.author NOT IN (SELECT account FROM suspended)",
        )?;
        let reposts = pairs(
            "SELECT DISTINCT r.repost, r.author FROM posts r JOIN cand c ON c.id = r.repost
             WHERE r.removed = 0 AND r.parent IS NULL AND r.author IS NOT NULL AND r.author <> c.author
               AND r.author NOT IN (SELECT account FROM suspended)",
        )?;
        let tips = pairs(
            "SELECT DISTINCT t.post, t.tipper FROM post_tips t JOIN cand c ON c.id = t.post
             WHERE t.tipper IS NOT NULL AND t.tipper <> c.author AND t.tipper NOT IN (SELECT account FROM suspended)",
        )?;
        // How many of the week's posts (replies too) each reactor reacted
        // to. Posts are numbered in time, so the week starts at the first
        // top-level post of it, found by index.
        let mut query = self.db.prepare(&format!(
            "{cand}
             SELECT r.account, COUNT(DISTINCT r.post) FROM reactions r JOIN posts p ON p.id = r.post
             WHERE p.id >= COALESCE((SELECT MIN(id) FROM posts WHERE parent IS NULL AND created > ?2 - {WINDOW}), 0)
               AND p.created > ?2 - {WINDOW} AND p.created <= ?2
               AND r.account IN (SELECT r2.account FROM reactions r2 JOIN cand c ON c.id = r2.post)
             GROUP BY r.account"
        ))?;
        let reacted_to = query.query_map(params![&ids, at], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(Engagement { reactions, replies, reposts, tips, reacted_to })
    }
}

/// What a reaction from someone who reacted to `n` of the week's posts is worth.
fn reaction_points(n: i64) -> f64 {
    (REACTIONS_IN_FULL / n.max(1) as f64).sqrt().min(1.0)
}

/// Each candidate's score: its points, capped per person, author and day,
/// halved every 18 hours, then the viewer's own boosts.
fn score(candidates: &mut [Candidate], engagement: &Engagement, viewer: Option<i64>, follows: &HashSet<i64>, at: i64) {
    let index: HashMap<i64, usize> = candidates.iter().enumerate().map(|(i, c)| (c.id, i)).collect();
    // Points per (post, person), before the cap.
    let mut given: HashMap<(usize, i64), f64> = HashMap::new();
    let mut add = |list: &[(i64, i64)], points: &dyn Fn(i64) -> f64| {
        for &(post, who) in list {
            if let Some(&i) = index.get(&post) {
                *given.entry((i, who)).or_default() += points(who);
            }
        }
    };
    add(&engagement.reactions, &|who| reaction_points(engagement.reacted_to.get(&who).copied().unwrap_or(1)));
    add(&engagement.replies, &|_| REPLY);
    add(&engagement.reposts, &|_| REPOST);
    add(&engagement.tips, &|_| TIP);
    // The cap: one person's points to one author's posts of one UTC day,
    // scaled down together when they pass it.
    let mut pair_total: HashMap<(i64, i64, i64), f64> = HashMap::new();
    let day = |c: &Candidate| c.created.div_euclid(86_400);
    for (&(i, who), &points) in &given {
        let c = &candidates[i];
        *pair_total.entry((who, c.author, day(c))).or_default() += points;
    }
    let mut points = vec![START; candidates.len()];
    for (&(i, who), &p) in &given {
        let c = &candidates[i];
        let total = pair_total[&(who, c.author, day(c))];
        points[i] += if total > PAIR_CAP { p * PAIR_CAP / total } else { p };
    }
    // The viewer's own: whom they follow, what those people engaged with,
    // and what they've answered already.
    let mut followed_engaged: HashSet<usize> = HashSet::new();
    let mut answered: HashSet<usize> = HashSet::new();
    let engaged = engagement.reactions.iter().chain(&engagement.replies).chain(&engagement.reposts);
    for &(post, who) in engaged {
        if let Some(&i) = index.get(&post)
            && follows.contains(&who)
        {
            followed_engaged.insert(i);
        }
    }
    if let Some(viewer) = viewer {
        for &(post, who) in engagement.reactions.iter().chain(&engagement.replies) {
            if who == viewer
                && let Some(&i) = index.get(&post)
            {
                answered.insert(i);
            }
        }
    }
    for (i, c) in candidates.iter_mut().enumerate() {
        let hours = (at - c.created).max(0) as f64 / 3600.0;
        let mut s = points[i] * 0.5f64.powf(hours / HALF_LIFE_HOURS);
        if follows.contains(&c.author) {
            s *= 1.5;
        }
        if followed_engaged.contains(&i) {
            s *= 1.2;
        }
        if answered.contains(&i) {
            s *= 0.5;
        }
        c.score = s;
    }
}

/// Moves each score by the visit's mix: the same for the same visit and post.
fn shuffle(candidates: &mut [Candidate], mix: u32) {
    for c in candidates {
        // SplitMix64: neighbouring posts and mixes land far apart.
        let mut x = (u64::from(mix) << 32 ^ c.id as u64).wrapping_add(0x9e37_79b9_7f4a_7c15);
        x = (x ^ x >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ x >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^= x >> 31;
        let turn = x as f64 / u64::MAX as f64 * 2.0 - 1.0;
        c.score *= 2f64.powf(turn * if c.seen { MIX_SEEN } else { MIX_NEW });
    }
}

/// What the viewer hasn't seen first, then highest first; a tie goes to the
/// newer post.
fn sort(candidates: &mut [Candidate]) {
    candidates.sort_by(|a, b| a.seen.cmp(&b.seen).then(b.score.total_cmp(&a.score)).then(b.created.cmp(&a.created)).then(b.id.cmp(&a.id)));
}

/// Sorts by score, lets each author's later posts count for less, and
/// moves new posts into the fresh places.
fn rank(candidates: &mut Vec<Candidate>, at: i64) {
    sort(candidates);
    let mut seen: HashMap<i64, usize> = HashMap::new();
    for c in candidates.iter_mut() {
        let n = seen.entry(c.author).or_default();
        c.score *= REPEAT[(*n).min(REPEAT.len() - 1)];
        *n += 1;
    }
    sort(candidates);
    for slot in FRESH_SLOTS {
        if candidates.len() <= slot + 1 {
            break;
        }
        let above: HashSet<i64> = candidates[..slot].iter().map(|c| c.author).collect();
        let newest = candidates
            .iter()
            .enumerate()
            .skip(slot + 1)
            .filter(|(_, c)| !c.seen && at - c.created < FRESH_SECS && !above.contains(&c.author))
            .max_by(|(_, a), (_, b)| a.created.cmp(&b.created).then(a.id.cmp(&b.id)))
            .map(|(i, _)| i);
        if let Some(i) = newest {
            let mut c = candidates.remove(i);
            c.fresh = true;
            candidates.insert(slot, c);
        }
    }
    spread(candidates);
}

/// How many places apart one author's posts must be, where anyone else is
/// left to fill the gap: never the same person twice in a row.
const SPREAD: usize = 4;

/// Keeps the order but moves an author's next post down until SPREAD
/// others have come between, as long as other authors are left.
fn spread(candidates: &mut Vec<Candidate>) {
    let mut rest: Vec<Candidate> = std::mem::take(candidates);
    while !rest.is_empty() {
        let recent: Vec<i64> = candidates.iter().rev().take(SPREAD).map(|c| c.author).collect();
        let i = rest.iter().position(|c| !recent.contains(&c.author)).unwrap_or(0);
        candidates.push(rest.remove(i));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_author_never_twice_in_a_row() {
        let c = |id: i64, author: i64, score: f64| Candidate { id, author, created: 0, score, fresh: false, seen: false };
        // Seven posts by one person on top, then two others.
        let mut list: Vec<Candidate> = (1..=7).map(|i| c(i, 1, 100.0 - i as f64)).chain([c(8, 2, 5.0), c(9, 3, 4.0)]).collect();
        spread(&mut list);
        let authors: Vec<i64> = list.iter().map(|c| c.author).collect();
        assert_eq!(&authors[..3], &[1, 2, 3]);
        assert!(authors.windows(2).take(2).all(|w| w[0] != w[1]));
        assert_eq!(list.len(), 9);
    }

    const AT: i64 = 1_800_000_000;
    const HOUR: i64 = 3600;

    fn store_with(names: &[&str]) -> (Store, Vec<i64>) {
        let store = Store::in_memory().unwrap();
        let ids = names
            .iter()
            .map(|name| store.create_account_with_email(name, &format!("{name}@example.com")).unwrap().id)
            .collect();
        (store, ids)
    }

    /// A post by `author`, `ago` seconds before AT.
    fn post(store: &Store, author: i64, ago: i64) -> i64 {
        store
            .db
            .execute("INSERT INTO posts (author, kind, body, created) VALUES (?1, 'post', 'hi', ?2)", params![author, AT - ago])
            .unwrap();
        store.db.last_insert_rowid()
    }

    fn react(store: &Store, who: i64, post: i64, emoji: &str) {
        store.db.execute("INSERT INTO reactions (post, account, emoji) VALUES (?1, ?2, ?3)", params![post, who, emoji]).unwrap();
    }

    fn reply(store: &Store, who: i64, post: i64) {
        store
            .db
            .execute("INSERT INTO posts (author, kind, body, parent, created) VALUES (?1, 'post', 'yes', ?2, ?3)", params![who, post, AT - 60])
            .unwrap();
    }

    fn repost(store: &Store, who: i64, post: i64) {
        store
            .db
            .execute("INSERT INTO posts (author, kind, body, created, repost) VALUES (?1, 'post', '', ?2, ?3)", params![who, AT - 60, post])
            .unwrap();
    }

    fn order(store: &Store, viewer: Option<i64>) -> Vec<i64> {
        store.for_you_order(viewer, AT, None).unwrap().iter().map(|c| c.id).collect()
    }

    fn scores(store: &Store, viewer: Option<i64>) -> HashMap<i64, f64> {
        store.for_you_scored(viewer, AT, true).unwrap().iter().map(|c| (c.id, c.score)).collect()
    }

    #[test]
    fn engagement_and_age_order_the_posts() {
        let (store, ids) = store_with(&["Maya", "Sam", "Ana", "Lee"]);
        let (maya, sam, ana, lee) = (ids[0], ids[1], ids[2], ids[3]);
        let quiet = post(&store, maya, 10 * HOUR);
        let liked = post(&store, sam, 10 * HOUR);
        let old = post(&store, ana, 40 * HOUR);
        reply(&store, lee, liked);
        // Older with the same engagement: lower, as points halve.
        reply(&store, lee, old);
        assert_eq!(order(&store, None), vec![liked, quiet, old]);
        let s = scores(&store, None);
        assert!((s[&liked] - 7.0 * 0.5f64.powf(10.0 / 18.0)).abs() < 1e-9);
        // A week and more: not ranked, but on the pages after.
        let ancient = post(&store, lee, 8 * 86_400);
        assert!(!order(&store, None).contains(&ancient));
    }

    #[test]
    fn each_person_counts_once_and_never_for_themselves() {
        let (store, ids) = store_with(&["Maya", "Sam", "Ana"]);
        let (maya, sam, ana) = (ids[0], ids[1], ids[2]);
        let p = post(&store, maya, 0);
        let q = post(&store, ana, 0);
        // Sam reacts twice and replies twice: 1 + 3, once each.
        react(&store, sam, p, "🔥");
        react(&store, sam, p, "❤️");
        reply(&store, sam, p);
        reply(&store, sam, p);
        // Maya on her own post: nothing.
        react(&store, maya, p, "🔥");
        reply(&store, maya, p);
        repost(&store, maya, p);
        let s = scores(&store, None);
        assert!((s[&p] - 8.0).abs() < 1e-9, "{}", s[&p]);
        assert!((s[&q] - 4.0).abs() < 1e-9);
        // Suspended people's engagement is left out.
        repost(&store, ana, p);
        assert!((scores(&store, None)[&p] - 12.0).abs() < 1e-9);
        store.suspend(ana, "spam").unwrap();
        assert!((scores(&store, None)[&p] - 8.0).abs() < 1e-9);
    }

    #[test]
    fn one_person_cannot_flood_an_author() {
        let (store, ids) = store_with(&["Maya", "Sam", "Ana"]);
        let (maya, sam, ana) = (ids[0], ids[1], ids[2]);
        // Same UTC day for all three.
        let posts: Vec<i64> = (0..3).map(|i| post(&store, maya, i * 60)).collect();
        for &p in &posts {
            reply(&store, sam, p);
            repost(&store, sam, p);
        }
        // 3 × (3 + 4) = 21 points from Sam to Maya that day: capped at 6.
        let s = scores(&store, None);
        let from_sam: f64 = posts.iter().map(|p| s[p]).sum::<f64>() - 3.0 * START;
        assert!((from_sam - PAIR_CAP).abs() < 0.1, "{from_sam}");
        // A reactor who reacts to everything counts for less.
        let many: Vec<i64> = (0..100).map(|_| post(&store, ana, 2 * HOUR)).collect();
        for &p in &many {
            react(&store, sam, p, "🔥");
        }
        assert!((reaction_points(100) - 0.5).abs() < 1e-9);
        assert_eq!(reaction_points(10), 1.0);
        let n = store.engagement(&store.for_you_order(None, AT, None).unwrap(), AT).unwrap().reacted_to[&sam];
        assert_eq!(n, 100);
    }

    #[test]
    fn following_lifts_and_answering_lowers() {
        let (store, ids) = store_with(&["Maya", "Sam", "Ana", "Lee"]);
        let (maya, sam, ana, lee) = (ids[0], ids[1], ids[2], ids[3]);
        let by_sam = post(&store, sam, HOUR);
        let by_ana = post(&store, ana, HOUR);
        let by_lee = post(&store, lee, HOUR);
        store.db.execute("INSERT INTO follows (follower, followed, at) VALUES (?1, ?2, 0)", params![maya, sam]).unwrap();
        let base = scores(&store, None);
        let mine = scores(&store, Some(maya));
        assert!((mine[&by_sam] / base[&by_sam] - 1.5).abs() < 1e-9);
        assert!((mine[&by_ana] - base[&by_ana]).abs() < 1e-9);
        assert_eq!(order(&store, Some(maya))[0], by_sam);
        // Sam reacted to Ana's post: lifted for Maya.
        react(&store, sam, by_ana, "🔥");
        let base = scores(&store, None);
        let mine = scores(&store, Some(maya));
        assert!((mine[&by_ana] / base[&by_ana] - 1.2).abs() < 1e-9);
        // Maya replied to Lee's already: lower for her.
        reply(&store, maya, by_lee);
        let base = scores(&store, None);
        let mine = scores(&store, Some(maya));
        assert!((mine[&by_lee] / base[&by_lee] - 0.5).abs() < 1e-9);
    }

    #[test]
    fn repeat_authors_fall_and_new_posts_get_fresh_places() {
        let names: Vec<String> = (0..13).map(|i| format!("Person{i}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let (store, ids) = store_with(&refs);
        let fans = &ids[10..];
        let fan = fans[0];
        // Ten authors with a well-liked post from yesterday; one of them with a second.
        let engage = |p: i64| {
            for &f in fans {
                reply(&store, f, p);
            }
        };
        for &a in &ids[..10] {
            engage(post(&store, a, 20 * HOUR));
        }
        let second = post(&store, ids[0], 20 * HOUR);
        engage(second);
        // A new post, unengaged, by someone else: it would rank last.
        let newest = post(&store, fan, 10 * 60);
        let ranked = store.for_you_order(None, AT, None).unwrap();
        let at: Vec<i64> = ranked.iter().map(|c| c.id).collect();
        assert_eq!(at[3], newest, "{at:?}");
        assert!(ranked[3].fresh);
        // Ids[0]'s second post counts 0.6 and falls below the other authors'.
        assert_eq!(ranked.last().unwrap().author, ids[0]);
        assert!(at.contains(&second));
        // The page marks it.
        let (page, more) = store.for_you(None, AT as u64, None, 0, "").unwrap();
        assert!(!more);
        assert_eq!(page[3]["rank"], "fresh");
        assert!(page[0].get("rank").is_none());
        assert_eq!(page.len(), 12);
    }

    #[test]
    fn pages_follow_on_with_skip_and_then_older_posts() {
        let (store, ids) = store_with(&["Maya", "Sam"]);
        let (maya, sam) = (ids[0], ids[1]);
        let recent: Vec<i64> = (0..40).map(|i| post(&store, if i % 2 == 0 { maya } else { sam }, 5 * HOUR + i * 60)).collect();
        let older: Vec<i64> = (0..25).map(|i| post(&store, maya, 8 * 86_400 + i * 60)).collect();
        // A plain repost and a reply are never their own entries.
        repost(&store, sam, recent[0]);
        reply(&store, sam, recent[1]);
        let mut all = Vec::new();
        let mut skip = 0;
        loop {
            let (page, more) = store.for_you(Some(maya), AT as u64, None, skip, "").unwrap();
            assert!(page.len() <= PAGE as usize);
            all.extend(page.iter().map(|p| p["id"].as_i64().unwrap()));
            skip += page.len();
            if !more {
                break;
            }
        }
        assert_eq!(all.len(), 65);
        let unique: HashSet<i64> = all.iter().copied().collect();
        assert_eq!(unique.len(), 65);
        // The week's posts first, then older ones newest first.
        assert!(all[..40].iter().all(|id| recent.contains(id)));
        assert_eq!(&all[40..], &older[..]);
        // The same `at`, the same pages.
        let (again, _) = store.for_you(Some(maya), AT as u64, None, 30, "").unwrap();
        assert_eq!(again.iter().map(|p| p["id"].as_i64().unwrap()).collect::<Vec<_>>(), all[30..60].to_vec());
    }

    fn visit(store: &Store, viewer: Option<i64>, at: i64, mix: u32) -> Vec<i64> {
        store.for_you_order(viewer, at, Some(mix)).unwrap().iter().map(|c| c.id).collect()
    }

    /// Eleven people, a post each from the last ten hours by all but the first.
    fn busy() -> (Store, i64, Vec<i64>) {
        let names: Vec<String> = (0..11).map(|i| format!("Person{i}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let (store, ids) = store_with(&refs);
        let posts = ids[1..].iter().enumerate().map(|(i, &a)| post(&store, a, (i as i64 + 4) * HOUR)).collect();
        (store, ids[0], posts)
    }

    #[test]
    fn unseen_posts_come_before_seen_ones() {
        let (store, reader, posts) = busy();
        // The best of all, but seen; and an old quiet one, not seen.
        for &a in &[2, 3, 4] {
            reply(&store, a, posts[0]);
        }
        let quiet = post(&store, 5, 6 * 86_400);
        store.saw_posts(reader, &posts[..4], (AT - 60) as u64).unwrap();
        for mix in 0..50 {
            let order = visit(&store, Some(reader), AT, mix);
            assert_eq!(order.len(), 11);
            assert!(order[..7].iter().all(|id| !posts[..4].contains(id)), "{order:?}");
            assert!(order[..7].contains(&quiet));
        }
        // Someone else hasn't seen them, and an app without `mix` keeps the plain order.
        assert!((0..50).all(|mix| visit(&store, Some(9), AT, mix)[0] == posts[0]));
        assert_eq!(order(&store, Some(reader))[0], posts[0]);
        // What you answered or wrote yourself isn't new to you either.
        react(&store, reader, posts[8], "🔥");
        reply(&store, reader, posts[9]);
        let own = post(&store, reader, 60);
        let order = visit(&store, Some(reader), AT, 1);
        for id in [posts[8], posts[9], own] {
            assert!(order.iter().position(|&o| o == id).unwrap() >= 5, "{order:?}");
        }
    }

    #[test]
    fn each_visit_reads_differently_and_holds_still() {
        let (store, reader, posts) = busy();
        let orders: HashSet<Vec<i64>> = (0..20).map(|mix| visit(&store, Some(reader), AT, mix)).collect();
        assert!(orders.len() > 15, "{}", orders.len());
        assert_eq!(visit(&store, Some(reader), AT, 7), visit(&store, Some(reader), AT, 7));
        // Read while scrolling: the visit's later pages keep their order.
        let before = visit(&store, Some(reader), AT, 7);
        store.saw_posts(reader, &before[..5], AT as u64 + 5).unwrap();
        react(&store, reader, before[2], "🔥");
        assert_eq!(visit(&store, Some(reader), AT, 7), before);
        // The next visit starts with the rest.
        let next = visit(&store, Some(reader), AT + 60, 8);
        assert!(next[..5].iter().all(|id| !before[..5].contains(id)));
        // All of it read: still everything, in another order each time, and
        // not always the same post on top.
        store.saw_posts(reader, &posts, AT as u64 + 90).unwrap();
        let tops: HashSet<i64> = (0..20)
            .map(|mix| {
                let order = visit(&store, Some(reader), AT + 120, mix);
                assert_eq!(order.len(), posts.len());
                order[0]
            })
            .collect();
        assert!(tops.len() > 3, "{tops:?}");
    }

    #[test]
    fn seen_posts_are_kept_for_the_week_only() {
        let (store, ids) = store_with(&["Maya", "Sam"]);
        let (maya, sam) = (ids[0], ids[1]);
        let count = || store.db.query_row("SELECT COUNT(*) FROM seen_posts", [], |r| r.get::<_, i64>(0)).unwrap();
        let old = post(&store, sam, 8 * 86_400);
        let p = post(&store, sam, 6 * 86_400);
        reply(&store, sam, p);
        let answer = store.db.last_insert_rowid();
        // Not one from before the week, a reply, or a post that isn't there; the rest once.
        store.saw_posts(maya, &[old, p, p, answer, 999], AT as u64).unwrap();
        store.saw_posts(maya, &[p], AT as u64 + 9).unwrap();
        assert_eq!(count(), 1);
        // Two days on, its week is over.
        let q = post(&store, sam, 0);
        store.saw_posts(maya, &[q], AT as u64 + 2 * 86_400).unwrap();
        assert_eq!(count(), 1);
        store.db.execute("DELETE FROM posts WHERE id = ?1", [q]).unwrap();
        assert_eq!(count(), 0);
    }

    #[test]
    fn the_spotlight_post_is_left_out() {
        let (store, ids) = store_with(&["Maya"]);
        let p = post(&store, ids[0], HOUR);
        let q = post(&store, ids[0], HOUR);
        store
            .db
            .execute("INSERT INTO spotlights (post, account, hours, rays, starts, ends) VALUES (?1, ?2, 1, 0, ?3, ?4)", params![p, ids[0], AT - 60, AT + HOUR])
            .unwrap();
        assert_eq!(order(&store, None), vec![q]);
    }
}
