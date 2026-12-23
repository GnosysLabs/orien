//! Public posting only. The database holds one small counter per flagged
//! account. Compare against existing public text, never save a rejected draft.
use crate::api::{App, Failure, refused, screened};
use crate::store::{Store, now};
use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, Weak};
use tokio::sync::{Mutex as Gate, OwnedMutexGuard};

const DAY: u64 = 86400;
const SHORT_PAUSE: u64 = 300;
const LONG_PAUSE: u64 = 1800;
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
    Community(Option<i64>, Option<i64>), // parent post and reply target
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
        self.check_pause(author, at, false)
    }

    pub(crate) fn room_posting_open(&self, author: i64, at: u64) -> Result<()> {
        self.check_pause(author, at, true)
    }

    fn check_pause(&self, author: i64, at: u64, in_room: bool) -> Result<()> {
        let pause: Option<(u64, u64)> = self
            .db
            .query_row(
                "SELECT until,last FROM posting_pauses WHERE account=?1 AND until>?2",
                params![author, at],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((until, last)) = pause {
            // Only skip automatic pauses. A reviewed pause runs for a day
            // from last, even when only a few minutes remain.
            let automatic = matches!(until.checked_sub(last), Some(SHORT_PAUSE | LONG_PAUSE));
            if in_room && automatic && self.room_moderator(author)? {
                return Ok(());
            }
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
            2 => SHORT_PAUSE,
            _ => LONG_PAUSE,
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
        self.check_pause(author, at, !matches!(place, Place::Community(..)))?;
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
            Place::Community(None, _) => (
                "SELECT author, created, length(body) FROM posts
                WHERE parent IS NULL AND kind='post' AND removed=0 ORDER BY id DESC LIMIT 2",
                None,
                2,
                120,
            ),
            Place::Community(Some(_), _) if !substantial => return Ok(()),
            Place::Community(Some(id), _) => (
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
        if shared && !self.room_moderator(author)? {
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
                params![author, at + DAY, at, at.saturating_sub(DAY), at + LONG_PAUSE],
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

    // An immediate continuation of one's own pitch, or a reply to
    // someone who responded to it. The model must distinguish an
    // acknowledgment from an invitation to answer a question. Only
    // published, visible public text supplies context, never rejected drafts.
    fn topic_context(&self, author: i64, place: Place, at: u64) -> Result<Option<Value>> {
        let (target, sql, parent) = match place {
            Place::Edit(_) => return Ok(None),
            Place::Room(reply) => (
                reply,
                "SELECT r.author,r.body,r.created,o.body FROM room_messages r
                 LEFT JOIN room_messages o ON o.id=r.reply_to AND o.author=?2 AND o.removed=0
                 WHERE r.id=coalesce(?1,(SELECT max(id) FROM room_messages WHERE removed=0))
                   AND r.removed=0 AND r.created>?3",
                None,
            ),
            Place::Community(parent, reply) => (
                reply.or(parent),
                "SELECT r.author,r.body,r.created,o.body FROM posts r
                 LEFT JOIN posts o ON o.id=coalesce(r.reply_to,r.parent) AND o.author=?2 AND o.removed=0
                 WHERE r.id=coalesce(?1,(SELECT max(id) FROM posts WHERE parent IS NULL AND removed=0 AND kind='post'))
                   AND r.removed=0 AND r.kind='post' AND r.created>?3
                   AND (r.parent IS ?4 OR r.id=?4)",
                parent,
            ),
        };
        let mut stmt = self.db.prepare(sql)?;
        let mut args = vec![target, Some(author), Some(at.saturating_sub(3600) as i64)];
        if matches!(place, Place::Community(..)) {
            args.push(parent);
        }
        let mut rows = stmt.query(rusqlite::params_from_iter(args))?;
        let Some(row) = rows.next()? else { return Ok(None) };
        let body: String = row.get(1)?;
        if row.get::<_, Option<i64>>(0)? == Some(author) {
            if row.get::<_, u64>(2)? + 600 > at && body.trim().chars().count() >= 60 {
                return Ok(Some(json!({"proposal": body})));
            }
        } else if target.is_some()
            && let Some(original) = row.get::<_, Option<String>>(3)?
            && original.trim().chars().count() >= 60
            && !body.trim().is_empty()
        {
            return Ok(Some(json!({"proposal":original,"response":body})));
        }
        Ok(None)
    }

    // A nudge is part of the sender's receipt only. A borderline repeat
    // and topic saturation can hold a draft but never start a cooldown.
    fn decide(&self, author: i64, at: u64, repeat: f64, saturation: f64) -> Result<bool> {
        if repeat >= 0.85 {
            return self.repeated(author, at);
        }
        if repeat >= 0.75 || saturation >= 0.70 {
            bail!(WARNING);
        }
        Ok(repeat >= 0.65)
    }

    // Moderators can repeat group announcements. No history or topic
    // context means no repeat score, while normal content screening runs.
    fn repetition_context(&self, author: i64, place: Place, body: &str, at: u64) -> Result<(Vec<String>, Option<Value>)> {
        if matches!(place, Place::Room(_) | Place::Edit(_)) && self.room_moderator(author)? {
            return Ok((vec![], None));
        }
        let candidates = self.history(author, place, body, at)?;
        let thread = if body.trim().chars().count() >= 60 {
            self.topic_context(author, place, at)?
        } else {
            None
        };
        Ok((candidates, thread))
    }

    fn history(&self, author: i64, place: Place, text: &str, at: u64) -> Result<Vec<String>> {
        let new = words(text);
        if new.iter().map(|s| s.chars().count()).sum::<usize>() < 18 && !text.contains("://") {
            return Ok(vec![]);
        }
        // Sharing once in each destination is intentional. Keep both exact
        // matches and candidates for semantic review within that destination.
        let sql = match place {
            Place::Community(..) =>
                "SELECT body, created, parent FROM posts
                 WHERE author=?1 AND created>?2 AND removed=0 AND kind='post' AND body<>''
                 ORDER BY created DESC",
            Place::Room(_) | Place::Edit(_) =>
                "SELECT body, created, reply_to FROM room_messages
                 WHERE author=?1 AND created>?2 AND removed=0 AND (?3 IS NULL OR id<>?3) AND body<>''
                 ORDER BY created DESC",
        };
        let mut stmt = self.db.prepare(sql)?;
        let since = at.saturating_sub(DAY);
        let mut rows = match place {
            Place::Community(..) => stmt.query(params![author, since])?,
            Place::Room(_) => stmt.query(params![author, since, None::<i64>])?,
            Place::Edit(id) => stmt.query(params![author, since, id])?,
        };
        let mut candidates = Vec::new();
        while let Some(row) = rows.next()? {
            let old: String = row.get(0)?;
            let created: u64 = row.get(1)?;
            let target: Option<i64> = row.get(2)?;
            let same_thread = created + 600 > at
                && match place {
                    Place::Room(reply) => reply == target,
                    Place::Community(parent, _) => parent == target,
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
pub(crate) async fn check(app: &App, author: i64, place: Place, body: &str, text: String) -> Result<bool, Failure> {
    let (old, thread) = {
        let store = app.store();
        let at = now();
        let context = store.repetition_context(author, place, body, at).map_err(refused)?;
        store
            .public_burst(author, place, body.trim().chars().count() >= 60, at)
            .map_err(refused)?;
        context
    };
    if text.is_empty() {
        return Ok(false);
    }
    let what = if matches!(place, Place::Community(..)) { "post" } else { "message" };
    let community = matches!(place, Place::Community(..));
    let said = text.clone();
    let moderation = async {
        screened(app, what, move |s| if community { s.post(&text) } else { s.message(&text) }).await?;
        if community {
            app.store().ai_check_done(crate::ai_check::Read::Words(&said), true)?;
        }
        Ok::<_, Failure>(())
    };
    if old.is_empty() && thread.is_none() {
        return moderation.await.map(|()| false);
    }
    let screener = app.screener();
    let new = body.to_owned();
    let (result, scores) = tokio::join!(
        moderation,
        tokio::task::spawn_blocking(move || screener.repetition(&new, &old, thread.as_ref()))
    );
    result?;
    let Some((repeat, saturation)) = scores.ok().flatten() else {
        return Ok(false);
    };
    app.store().decide(author, now(), repeat, saturation).map_err(refused)
}

pub(crate) fn receipt(mut sent: Value, nudge: bool) -> Value {
    if nudge {
        sent["consolidate"] = json!(true);
    }
    sent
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
    fn moderators_can_repeat_in_chat_only_while_their_role_is_active() {
        let (s, a, b) = setup();
        let body = "Please use the support channel for help with your wallet and never share recovery words.";
        let id = s.room_send(a, body, &[], None, None).unwrap();
        let post = s.add_post(b, "Updates", None).unwrap();
        s.room_share_post(a, "", post).unwrap();
        s.room_set_moderator(a, true).unwrap();
        let at = now();
        for place in [Place::Room(None), Place::Room(Some(id)), Place::Edit(id)] {
            assert_eq!(s.repetition_context(a, place, body, at).unwrap(), (vec![], None));
        }
        s.room_share_post(a, "", post).unwrap();
        s.add_post(a, body, None).unwrap();
        assert!(s.repetition_context(a, Place::Community(None, None), body, at).is_err());
        let strikes: u64 = s.db.query_row("SELECT strikes FROM posting_pauses WHERE account=?1", [a], |r| r.get(0)).unwrap();
        assert_eq!(strikes, 1);
        s.room_set_moderator(a, false).unwrap();
        assert!(s.repetition_context(a, Place::Room(None), body, at).is_err());
        assert!(s.check_share(a, post, "", at).is_err());
    }

    #[test]
    fn moderator_chat_ignores_existing_automatic_pauses_but_respects_admin_review() {
        let (s, a, _) = setup();
        let id = s.room_send(a, "First message", &[], None, None).unwrap();
        let at = now();
        s.repeated::<()>(a, at - 20).unwrap_err();
        s.repeated::<()>(a, at).unwrap_err();
        assert!(s.room_limit(a).is_err());
        s.room_set_moderator(a, true).unwrap();
        s.room_limit(a).unwrap();
        s.room_check_edit(a, id, "Changed message").unwrap();
        s.public_burst(a, Place::Room(None), true, at).unwrap();
        assert!(s.public_burst(a, Place::Community(None, None), false, at).is_err());
        s.room_set_moderator(a, false).unwrap();
        assert!(s.room_limit(a).is_err());
        s.room_set_moderator(a, true).unwrap();
        s.repeated::<()>(a, at + 301).unwrap_err();
        s.room_posting_open(a, at + 302).unwrap();
        s.repeated::<()>(a, at + 2200).unwrap_err();
        s.review_spam(s.open_reports().unwrap()[0].id, true, at + 2201).unwrap();
        assert!(s.room_posting_open(a, at + 2201 + DAY - 60).is_err());
    }

    #[test]
    fn cross_posting_in_either_order_never_adds_a_strike() {
        let (s, a, b) = setup();
        let body = "Orien Wallet is out! See the new collections and share your favourite piece.";
        let feed = Place::Community(None, None);
        let room = Place::Room(None);
        let post = s.add_post(a, body, None).unwrap();
        let message = s.room_send(b, body, &[], None, None).unwrap();
        let at = now();
        for (author, place) in [
            (a, room), (a, Place::Room(Some(message))), (b, feed), (b, Place::Community(Some(post), None)),
        ] {
            assert_eq!(s.repetition_context(author, place, body, at).unwrap(), (vec![], None));
            s.public_burst(author, place, true, at).unwrap();
        }
        let id = s.room_send(a, body, &[], None, None).unwrap();
        s.add_post(b, body, None).unwrap();
        assert!(s.history(a, Place::Edit(id), body, at).unwrap().is_empty());
        let strikes: i64 = s.db.query_row("SELECT count(*) FROM posting_pauses", [], |r| r.get(0)).unwrap();
        assert_eq!(strikes, 0);
        assert_eq!(s.history(a, room, body, at).unwrap_err().to_string(), WARNING);
        assert_eq!(s.history(b, feed, body, at).unwrap_err().to_string(), WARNING);
    }

    #[test]
    fn spam_candidates_include_reworded_pitch_but_exclude_self_edits() {
        let (s, a, b) = setup();
        let first = "Let people trade goods and build houses. Use ORN to buy land and RAY for everyday activities.";
        let second = "My suggestion is that players use RAY for daily activities, trade goods, buy land with ORN and build their houses.";
        let id = s.room_send(a, first, &[], None, None).unwrap();
        assert_eq!(s.history(a, Place::Room(None), second, now()).unwrap(), vec![first]);
        assert!(s.history(a, Place::Community(None, None), second, now()).unwrap().is_empty());
        s.add_post(b, first, None).unwrap();
        assert_eq!(s.history(b, Place::Community(None, None), second, now()).unwrap(), vec![first]);
        assert!(s.history(b, Place::Room(None), second, now()).unwrap().is_empty());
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
        assert!(s.public_burst(a, Place::Community(None, None), false, now()).is_err());
        s.public_burst(a, Place::Community(Some(id), None), true, now()).unwrap();
        s.public_burst(a, Place::Community(None, None), false, now() + 120).unwrap();
    }

    #[test]
    fn spam_scores_separate_advice_from_holds_and_strikes() {
        let (s, a, _) = setup();
        let at = now();
        assert!(!s.decide(a, at, 0.649, 0.699).unwrap());
        assert!(s.decide(a, at, 0.65, 0.0).unwrap());
        assert!(s.decide(a, at, 0.749, 0.0).unwrap());
        assert_eq!(s.decide(a, at, 0.75, 0.0).unwrap_err().to_string(), WARNING);
        assert_eq!(s.decide(a, at + 20, 0.849, 0.0).unwrap_err().to_string(), WARNING);
        assert_eq!(s.decide(a, at + 40, 0.3, 0.70).unwrap_err().to_string(), WARNING);
        let count: i64 = s.db.query_row("SELECT count(*) FROM posting_pauses", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 0);
        assert_eq!(s.decide(a, at + 60, 0.85, 0.99).unwrap_err().to_string(), WARNING);
        assert!(s.decide(a, at + 80, 0.90, 0.0).unwrap_err().to_string().contains("5 minutes"));
        assert_eq!(receipt(json!({"id":1}), false), json!({"id":1}));
        assert_eq!(receipt(json!({"id":1}), true), json!({"id":1,"consolidate":true}));
    }

    #[test]
    fn spam_topic_requires_a_recent_public_proposal_and_excludes_deleted_items() {
        let (s, a, b) = setup();
        let idea = "Let players build their own shops, sell items and run their own businesses in the game.";
        let answer = "We will consider it.";
        let first = s.room_send(a, idea, &[], None, None).unwrap();
        let immediate = json!({"proposal":idea});
        assert_eq!(s.topic_context(a, Place::Room(Some(first)), now()).unwrap().unwrap(), immediate);
        assert_eq!(s.topic_context(a, Place::Room(None), now()).unwrap().unwrap(), immediate);
        assert!(s.topic_context(a, Place::Room(None), now() + 601).unwrap().is_none());
        let ack = s.room_send(b, answer, &[], None, Some(first)).unwrap();
        let room = Place::Room(Some(ack));
        let expected = json!({"proposal":idea,"response":answer});
        assert_eq!(s.topic_context(a, room, now()).unwrap().unwrap(), expected);
        assert!(s.topic_context(b, room, now()).unwrap().is_none());
        assert!(s.topic_context(a, room, now() + 3601).unwrap().is_none());
        s.room_remove_own(b, ack).unwrap();
        assert!(s.topic_context(a, room, now()).unwrap().is_none());

        let post = s.add_post(a, idea, None).unwrap();
        assert_eq!(s.topic_context(a, Place::Community(None, None), now()).unwrap().unwrap(), immediate);
        assert_eq!(s.topic_context(a, Place::Community(Some(post), None), now()).unwrap().unwrap(), immediate);
        let response = s.add_post(b, answer, Some(post)).unwrap();
        let thread = Place::Community(Some(post), Some(response));
        assert_eq!(s.topic_context(a, thread, now()).unwrap().unwrap(), expected);
        s.remove_own_post(b, response).unwrap();
        assert!(s.topic_context(a, thread, now()).unwrap().is_none());
    }
}
