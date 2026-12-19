//! Public posting only. The database holds one small counter per flagged
//! account. Compare against existing public text, never save a rejected draft.
use crate::api::{App, Failure, refused, screened};
use crate::store::{Store, now};
use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, params};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, Weak};
use tokio::sync::{Mutex as Gate, OwnedMutexGuard};

const DAY: u64 = 86400;
const WARNING: &str = "You already shared something similar. Please add new details to the original discussion instead.";
const PAUSE: &str = "Give others a chance to respond. Please wait 30 seconds or edit your earlier message.";
const FEED_PAUSE: &str = "Give others a chance to post. Please wait up to two minutes or reply on your previous post.";

// Keep two devices from racing the history check. Never hold the database
// during screening, and never make unrelated authors wait for each other.
#[derive(Default)]
pub(crate) struct Writers(Mutex<HashMap<i64, Weak<Gate<()>>>>);

impl Writers {
    pub async fn lock(&self, author: i64) -> OwnedMutexGuard<()> {
        let gate = {
            let mut writers = self.0.lock().unwrap();
            writers.retain(|_, gate| gate.strong_count() > 0);
            let gate = writers.get(&author).and_then(Weak::upgrade).unwrap_or_default();
            writers.insert(author, Arc::downgrade(&gate));
            gate
        };
        gate.lock_owned().await
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Place {
    Room(Option<i64>), // reply target
    Edit(i64),
    Community(Option<i64>), // parent post
}

fn words(body: &str) -> Vec<String> {
    body.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
        .collect()
}

enum Match {
    Copy,
    Compare(u32),
    Different,
}

// Avoid matching on a topic alone. High overlap is only a candidate for
// semantic review. A reply adding a new detail should be able to go through.
fn compare(new: &[String], old: &[String], same_thread: bool) -> Match {
    if new == old {
        return Match::Copy;
    }
    if new.len() < 8 || old.len() < 8 {
        return Match::Different;
    }
    let pairs: HashSet<_> = old.windows(2).collect();
    let common = new.windows(2).filter(|pair| pairs.contains(pair)).count();
    // Even one changed word can reverse the meaning. Send near matches
    // through the semantic check instead of penalizing them on similarity.
    let overlap = new.iter().filter(|s| s.len() >= 4 && old.contains(s)).collect::<HashSet<_>>().len();
    if common >= 4 || overlap >= 3 || (same_thread && new.len() >= 12 && old.len() >= 12) {
        Match::Compare((overlap + common) as u32 + u32::from(same_thread) * 5)
    } else {
        Match::Different
    }
}

impl Store {
    pub(crate) fn posting_open(&self, author: i64, at: u64) -> Result<()> {
        let until: Option<u64> = self
            .db
            .query_row(
                "SELECT until FROM posting_pauses WHERE account=?1 AND until>?2",
                params![author, at],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(until) = until {
            let minutes = (until - at).div_ceil(60);
            let unit = if minutes == 1 { "minute" } else { "minutes" };
            bail!("Public posting paused for repeated messages. Try again in {minutes} {unit}. You can still read and use private chats.");
        }
        Ok(())
    }

    fn repeated<T>(&self, author: i64, at: u64) -> Result<T> {
        self.posting_open(author, at)?;
        let prior: Option<(u64, u64)> = self
            .db
            .query_row(
                "SELECT strikes, last FROM posting_pauses WHERE account=?1 AND last>?2",
                params![author, at.saturating_sub(DAY)],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        // A double tap, network retry or several queued sends count once.
        if prior.is_some_and(|(_, last)| at < last + 15) {
            bail!(WARNING);
        }
        let strikes = prior.map_or(1, |(n, _)| n + 1);
        let wait = match strikes {
            1 => 0,
            2 => 300,
            _ => 1800,
        };
        let tx = self.db.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO posting_pauses(account,strikes,last,until) VALUES (?1,?2,?3,?4)
             ON CONFLICT(account) DO UPDATE SET strikes=excluded.strikes,last=excluded.last,until=excluded.until",
            params![author, strikes, at, at + wait],
        )?;
        if strikes >= 4 {
            let added = tx.execute(
                "INSERT INTO reports(reporter,kind,target,reason,created)
                 SELECT NULL,'account',?1,'Repeated public posts after a warning and two pauses. Review recent activity before extending the pause.',?2
                 WHERE NOT EXISTS (SELECT 1 FROM posting_pauses p JOIN reports r ON p.review=r.id WHERE p.account=?1 AND r.handled=0)",
                params![author, at]
            )?;
            if added == 1 {
                tx.execute(
                    "UPDATE posting_pauses SET review=?2 WHERE account=?1",
                    params![author, tx.last_insert_rowid()],
                )?;
            }
        }
        tx.commit()?;
        self.posting_open(author, at)?;
        bail!(WARNING)
    }

    pub(crate) fn public_burst(&self, author: i64, place: Place, substantial: bool, at: u64) -> Result<()> {
        self.posting_open(author, at)?;
        let (sql, parent, count, wait) = match place {
            Place::Edit(_) => return Ok(()),
            Place::Room(_) if !substantial => return Ok(()),
            Place::Room(_) => (
                "SELECT author, created, length(trim(body)) FROM room_messages
                WHERE removed=0 ORDER BY id DESC LIMIT 3",
                None,
                3,
                30,
            ),
            Place::Community(None) => (
                "SELECT author, created, length(body) FROM posts
                WHERE parent IS NULL AND kind='post' AND removed=0 ORDER BY id DESC LIMIT 2",
                None,
                2,
                120,
            ),
            Place::Community(Some(_)) if !substantial => return Ok(()),
            Place::Community(Some(id)) => (
                "SELECT author, created, length(trim(body)) FROM posts
                WHERE parent=?1 AND removed=0 ORDER BY id DESC LIMIT 3",
                Some(id),
                3,
                30,
            ),
        };
        let mut stmt = self.db.prepare(sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(parent))?;
        for i in 0..count {
            let Some(row) = rows.next()? else { return Ok(()) };
            if row.get::<_, Option<i64>>(0)? != Some(author)
                || row.get::<_, u64>(1)? + (if i == 0 { wait } else { 300 }) <= at
                || (count == 3 && row.get::<_, usize>(2)? < 60)
            {
                return Ok(());
            }
        }
        bail!(if count == 3 { PAUSE } else { FEED_PAUSE })
    }

    pub(crate) fn check_share(&self, author: i64, post: i64, body: &str, at: u64) -> Result<()> {
        let shared: bool = self.db.query_row(
            "SELECT COUNT(*) >= 2 OR COUNT(CASE WHEN m.body=?4 THEN 1 END)>0
            FROM room_messages m JOIN room_posts p ON p.message=m.id
            WHERE m.author=?1 AND p.post=?2 AND m.created>?3 AND m.removed=0",
            params![author, post, at.saturating_sub(3600), body.trim()],
            |r| r.get(0),
        )?;
        if shared {
            return self.repeated(author, at);
        }
        Ok(())
    }

    // Only an administrator reviewing an open automatic report can apply
    // the 24-hour pause. It never suspends the account or touches its Rays.
    pub(crate) fn review_spam(&self, report: i64, pause: bool, at: u64) -> Result<()> {
        let target: Option<i64> = self
            .db
            .query_row(
                "SELECT p.account FROM posting_pauses p JOIN reports r ON r.id=p.review WHERE r.id=?1 AND r.handled=0",
                [report],
                |r| r.get(0),
            )
            .optional()?;
        let Some(author) = target else { bail!("This report is no longer open.") };
        let tx = self.db.unchecked_transaction()?;
        if pause {
            let changed = tx.execute(
                "UPDATE posting_pauses SET until=?2, last=?3 WHERE account=?1 AND last>?4 AND until<=?5",
                params![author, at + DAY, at, at.saturating_sub(DAY), at + 1800],
            )?;
            if changed == 0 {
                bail!("This pause has expired or was already extended.")
            }
        } else {
            tx.execute("DELETE FROM posting_pauses WHERE account=?1", [author])?;
            self.mark_handled(report)?;
        }
        tx.commit()?;
        Ok(())
    }

    fn history(&self, author: i64, place: Place, text: &str, at: u64) -> Result<Vec<String>> {
        let new = words(text);
        if new.iter().map(|s| s.chars().count()).sum::<usize>() < 18 && !text.contains("://") {
            return Ok(vec![]);
        }
        let edit = if let Place::Edit(id) = place { id } else { -1 };
        let mut stmt = self.db.prepare(
            "SELECT body, created, reply_to, 1 FROM room_messages
             WHERE author=?1 AND created>?2 AND removed=0 AND id<>?3 AND body<>''
             UNION ALL SELECT body, created, parent, 0 FROM posts
             WHERE author=?1 AND created>?2 AND removed=0 AND kind='post' AND body<>'' ORDER BY created DESC",
        )?;
        let mut rows = stmt.query(params![author, at.saturating_sub(DAY), edit])?;
        let mut candidates = Vec::new();
        while let Some(row) = rows.next()? {
            let old: String = row.get(0)?;
            let created: u64 = row.get(1)?;
            let target: Option<i64> = row.get(2)?;
            let room: bool = row.get(3)?;
            let same_thread = created + 600 > at
                && match place {
                    Place::Room(reply) => room && reply == target,
                    Place::Community(parent) => !room && parent == target,
                    Place::Edit(_) => false,
                };
            match compare(&new, &words(&old), same_thread) {
                Match::Copy => {
                    drop(rows);
                    drop(stmt);
                    return self.repeated(author, at);
                }
                Match::Compare(score) => candidates.push((score, old)),
                Match::Different => (),
            }
        }
        candidates.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        Ok(candidates.into_iter().take(3).map(|(_, text)| text).collect())
    }
}

// A separate question keeps earlier posts out of normal content screening.
// Optional semantic review runs beside mandatory screening, never on typing.
pub(crate) async fn check(app: &App, author: i64, place: Place, body: &str, text: String) -> Result<(), Failure> {
    let old = {
        let store = app.store();
        let at = now();
        let candidates = store.history(author, place, body, at).map_err(refused)?;
        store
            .public_burst(author, place, body.trim().chars().count() >= 60, at)
            .map_err(refused)?;
        candidates
    };
    if text.is_empty() {
        return Ok(());
    }
    let what = if matches!(place, Place::Community(_)) { "post" } else { "message" };
    let moderation = screened(app, what, move |s| s.message(&text));
    if old.is_empty() {
        return moderation.await;
    }
    let screener = app.screener();
    let new = body.to_owned();
    let (result, repeat) = tokio::join!(moderation, tokio::task::spawn_blocking(move || screener.repeats(&new, &old)));
    result?;
    if repeat.unwrap_or(false) {
        return app.store().repeated(author, now()).map_err(refused);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (Store, i64, i64) {
        let s = Store::in_memory().unwrap();
        let a = s.create_account_with_email("Ana", "ana@example.com").unwrap().id;
        let b = s.create_account_with_email("Sam", "sam@example.com").unwrap().id;
        s.verified_wallet_for_tests(a, &"1".repeat(64)).unwrap();
        s.verified_wallet_for_tests(b, &"2".repeat(64)).unwrap();
        (s, a, b)
    }

    #[test]
    fn spam_pauses_expire_and_review_is_explicit() {
        let (s, a, b) = setup();
        let at = now();
        let repeat = |time| s.repeated::<()>(a, time).unwrap_err().to_string();
        assert_eq!(repeat(at), WARNING);
        assert_eq!(repeat(at + 2), WARNING);
        assert!(repeat(at + 16).contains("5 minutes"));
        assert!(repeat(at + 315).contains("1 minute"));
        assert!(repeat(at + 316).contains("30 minutes"));
        assert!(s.open_reports().unwrap().is_empty());
        assert!(repeat(at + 2116).contains("30 minutes"));
        assert!(repeat(at + 3916).contains("30 minutes"));
        let reports = s.open_reports().unwrap();
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].reporter_name.as_deref(), Some("Orien anti-spam"));
        let id = reports[0].id;
        s.review_spam(id, true, at + 4000).unwrap();
        assert!(s.posting_open(a, at + 4000 + DAY - 1).is_err());
        s.posting_open(a, at + 4000 + DAY).unwrap();
        s.posting_open(b, at + 4000).unwrap();
        assert!(!s.is_suspended(a).unwrap());
        s.review_spam(id, false, at + 4001).unwrap();
        assert!(s.open_reports().unwrap().is_empty());
        assert!(s.review_spam(id, true, at + 4002).is_err());
        assert_eq!(repeat(at + 4003), WARNING);
        assert_eq!(repeat(at + 4004 + DAY), WARNING);
    }

    #[test]
    fn spam_candidates_include_reworded_pitch_but_exclude_self_edits() {
        let (s, a, b) = setup();
        let first = "Let people trade goods and build houses. Use ORN to buy land and RAY for everyday activities.";
        let second = "My suggestion is that players use RAY for daily activities, trade goods, buy land with ORN and build their houses.";
        let id = s.room_send(a, first, &[], None, None).unwrap();
        assert_eq!(s.history(a, Place::Community(None), second, now()).unwrap(), vec![first]);
        assert!(s.history(a, Place::Edit(id), first, now()).unwrap().is_empty());
        assert!(s.history(b, Place::Room(None), first, now()).unwrap().is_empty());
        assert!(s.history(a, Place::Room(None), first, now() + DAY + 1).unwrap().is_empty());
        assert!(s.history(a, Place::Room(None), "Sounds good", now()).unwrap().is_empty());
    }

    #[test]
    fn spam_bursts_are_per_conversation_and_reset_when_someone_answers() {
        let (s, a, b) = setup();
        let room = Place::Room(None);
        for i in 0..3 {
            s.room_send(
                a,
                &format!("A longer message for the test, more than sixty characters in all {i}"),
                &[],
                None,
                None,
            )
            .unwrap();
        }
        assert!(s.public_burst(a, room, true, now()).is_err());
        s.public_burst(a, room, false, now()).unwrap();
        s.public_burst(a, room, true, now() + 30).unwrap();
        s.room_send(b, "Interesting", &[], None, None).unwrap();
        s.public_burst(a, room, true, now()).unwrap();
        let id = s.add_post(a, "first post", None).unwrap();
        s.add_post(a, "second post", None).unwrap();
        assert!(s.public_burst(a, Place::Community(None), false, now()).is_err());
        s.public_burst(a, Place::Community(Some(id)), true, now()).unwrap();
        s.public_burst(a, Place::Community(None), false, now() + 120).unwrap();
    }
}
