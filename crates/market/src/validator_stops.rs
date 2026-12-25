//! Telling people whose ORN sits behind a validator that stopped.
//!
//! Coins behind a validator earn only while it is one of the hour's
//! validators and signs. When it leaves, or goes down, nobody sends them
//! back: they stay where they are, earning nothing, until their owner
//! unstakes them. So their owner is told, once, when a validator
//!
//! - **left**: it isn't one of the hour's validators any more, whether its
//!   operator unstaked or 33 others have more behind them; or
//! - is **down**: it earned nothing at any checkpoint for a day, because it
//!   didn't sign or its vote is suspended. A shorter outage says nothing.
//!
//! Everything comes from the state the last checkpoint left, looked at once
//! an hour: who has coins behind whom, and which validators signed. Phones
//! get a notification, the bell a line that stays while the coins do, and
//! wallets on computers ask for the public list of stopped validators and
//! compare it with their own stakes, so they tell no one what they hold.

use crate::api::{App, Failure};
use crate::push::{Notify, Sent};
use crate::store::{Store, now};
use crate::validators::suspended;
use anyhow::Result;
use axum::Json;
use axum::extract::State;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use orien_ledger::attendance::{Attendance, Who};
use orien_ledger::{AccountId, Member};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

/// Checkpoints in a row without pay before a validator counts as down: a day.
const DOWN_AFTER: u64 = 24;
/// A validator that stops again this soon is the same news: it isn't told
/// again, so one that comes and goes doesn't ring every day.
const SAME_NEWS: u64 = 7 * 24 * 3600;
/// How often the watcher looks whether a new hour has begun.
const EVERY: Duration = Duration::from_secs(60);

/// Who has coins behind whom at the start of an epoch, and the validators
/// it has, all as one checkpoint left them.
#[derive(Clone, Debug, Default)]
pub struct Backing {
    pub epoch: u64,
    pub members: Vec<Member>,
    pub attendance: Attendance,
    /// By the operator's account: who has coins behind it.
    pub backers: BTreeMap<AccountId, Vec<AccountId>>,
}

impl Backing {
    pub fn of(state: &orien_ledger::State, epoch: u64, members: Vec<Member>) -> Backing {
        let backers = state
            .backers()
            .into_iter()
            .map(|(operator, behind)| {
                let who = behind.into_iter().filter(|(id, amount)| *id != operator && *amount > 0).map(|(id, _)| id).collect();
                (operator, who)
            })
            .filter(|(_, who): &(_, Vec<_>)| !who.is_empty())
            .collect();
        Backing { epoch, members, attendance: state.attendance().clone(), backers }
    }
}

/// How a validator with other people's coins behind it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stands {
    /// Not one of the hour's validators.
    Left,
    /// Without pay for this many checkpoints in a row, as far as the
    /// checkpoints say. `suspended` ones may have signed lately and still
    /// earn nothing.
    Idle { missed: u64, suspended: bool },
    /// It signed the last checkpoint and is in the vote.
    Works,
    /// It joined with the last checkpoint: nothing to go by yet.
    New,
}

fn stands(backing: &Backing, operator: &AccountId) -> Stands {
    let Some(member) = backing.members.iter().find(|member| member.account == Some(*operator)) else {
        return Stands::Left;
    };
    let Some(record) = backing.attendance.get(&Who::Staked(*operator)) else { return Stands::New };
    let missed = u64::from(record.missed_in_a_row());
    match (suspended(member), missed) {
        (false, 0) => Stands::Works,
        (suspended, missed) => Stands::Idle { missed, suspended },
    }
}

/// What people are told, in the words of the bell and the wallets.
fn text(why: &str, name: Option<&str>) -> String {
    match (why, name) {
        ("left", Some(name)) => {
            format!("{name} is no longer a validator. Your ORN behind it has stopped earning. Unstake it to stake elsewhere.")
        }
        ("left", None) => {
            "A validator you staked behind has left. Your ORN there has stopped earning. Unstake it to stake elsewhere.".into()
        }
        (_, Some(name)) => {
            format!("{name} has been down for a day. Your ORN behind it has stopped earning. Unstake it to stake elsewhere.")
        }
        (_, None) => "A validator you staked behind has been down for a day. Your ORN there has stopped earning. Unstake \
                      it to stake elsewhere."
            .into(),
    }
}

/// A validator that is stopped now.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Stop {
    id: i64,
    operator: String,
    why: String,
    since: u64,
}

impl Store {
    pub(crate) fn create_validator_stop_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "-- Validators with others' coins behind them that earn nothing,
             -- and the first epoch of it.
             CREATE TABLE IF NOT EXISTS validator_idle (
                 operator TEXT PRIMARY KEY,
                 since INTEGER NOT NULL
             );
             -- Each time people were told that one stopped. Rows stay: apps
             -- remember by id what they have said, so an id is never used twice.
             CREATE TABLE IF NOT EXISTS validator_stops (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 operator TEXT NOT NULL,
                 -- left or down.
                 why TEXT NOT NULL,
                 since INTEGER NOT NULL,
                 -- When it worked again, or nobody had coins behind it any more.
                 ended INTEGER,
                 -- When phones were told.
                 pushed INTEGER
             );
             -- Who has coins behind it now, for the bell.
             CREATE TABLE IF NOT EXISTS validator_stop_stakers (
                 stop INTEGER NOT NULL REFERENCES validator_stops(id) ON DELETE CASCADE,
                 address TEXT NOT NULL,
                 PRIMARY KEY (stop, address)
             );
             CREATE INDEX IF NOT EXISTS validator_stop_stakers_address ON validator_stop_stakers(address);",
        )?;
        Ok(())
    }

    /// Notes how the validators stand after a checkpoint.
    pub(crate) fn note_backing(&self, backing: &Backing, at: u64) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        // Nobody else's coins there any more: nobody left to tell.
        for (table, open) in [("validator_idle", ""), ("validator_stops", " WHERE ended IS NULL")] {
            let operators: Vec<String> = tx
                .prepare(&format!("SELECT operator FROM {table}{open}"))?
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for operator in operators {
                if !backing.backers.keys().any(|id| id.to_string() == operator) {
                    self.validator_works(&operator, at)?;
                }
            }
        }
        for (id, stakers) in &backing.backers {
            let operator = id.to_string();
            let why = match stands(backing, id) {
                Stands::New => continue,
                Stands::Works => {
                    self.validator_works(&operator, at)?;
                    continue;
                }
                Stands::Left => "left",
                Stands::Idle { missed, suspended } => {
                    let mut since = backing.epoch.saturating_sub(missed);
                    // A suspended one that signs now and then has earned
                    // nothing since it was first seen idle.
                    if suspended {
                        let known: Option<i64> = tx
                            .query_row("SELECT since FROM validator_idle WHERE operator = ?1", [&operator], |row| row.get(0))
                            .optional()?;
                        since = known.map_or(since, |known| since.min(known as u64));
                    }
                    tx.execute("INSERT OR REPLACE INTO validator_idle (operator, since) VALUES (?1, ?2)", params![operator, since as i64])?;
                    if backing.epoch.saturating_sub(since) < DOWN_AFTER {
                        // One that left and is back, but doesn't sign yet,
                        // stays as it was said until it does.
                        continue;
                    }
                    "down"
                }
            };
            self.validator_stopped(&operator, why, stakers, at)?;
        }
        tx.commit()?;
        Ok(())
    }

    fn validator_works(&self, operator: &str, at: u64) -> Result<()> {
        self.db.execute("DELETE FROM validator_idle WHERE operator = ?1", [operator])?;
        self.db.execute("UPDATE validator_stops SET ended = ?2 WHERE operator = ?1 AND ended IS NULL", params![operator, at as i64])?;
        Ok(())
    }

    fn validator_stopped(&self, operator: &str, why: &str, stakers: &[AccountId], at: u64) -> Result<()> {
        let known: Option<i64> = self
            .db
            .query_row(
                "SELECT id FROM validator_stops WHERE operator = ?1 AND (ended IS NULL OR ended > ?2) ORDER BY id DESC LIMIT 1",
                params![operator, at.saturating_sub(SAME_NEWS) as i64],
                |row| row.get(0),
            )
            .optional()?;
        let id = match known {
            Some(id) => {
                self.db.execute("UPDATE validator_stops SET why = ?2, ended = NULL WHERE id = ?1", params![id, why])?;
                id
            }
            None => {
                self.db.execute("INSERT INTO validator_stops (operator, why, since) VALUES (?1, ?2, ?3)", params![operator, why, at as i64])?;
                eprintln!("validator {operator} stopped ({why}), with coins of {} others behind it", stakers.len());
                self.db.last_insert_rowid()
            }
        };
        self.db.execute("DELETE FROM validator_stop_stakers WHERE stop = ?1", [id])?;
        for staker in stakers {
            self.db.execute("INSERT OR IGNORE INTO validator_stop_stakers (stop, address) VALUES (?1, ?2)", params![id, staker.to_string()])?;
        }
        Ok(())
    }

    fn stops(&self, only: &str) -> Result<Vec<Stop>> {
        let mut query = self
            .db
            .prepare(&format!("SELECT id, operator, why, since FROM validator_stops WHERE ended IS NULL {only} ORDER BY id"))?;
        let rows = query.query_map([], |row| {
            Ok(Stop { id: row.get(0)?, operator: row.get(1)?, why: row.get(2)?, since: row.get::<_, i64>(3)? as u64 })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What a validator goes by, and its picture: its own page's, or failing
    /// that its operator's profile's.
    fn validator_face(&self, operator: &str) -> Result<(Option<String>, Option<String>)> {
        let address = [operator.to_string()];
        if let Some((_, page)) = self.validator_pages(&address)?.into_iter().next() {
            return Ok((Some(page.name), page.picture));
        }
        Ok(match self.wallet_profiles(&address, None)?.into_iter().next() {
            Some((_, profile)) => (Some(profile.name), profile.picture),
            None => (None, None),
        })
    }

    /// The bell's lines about stopped validators that `account`'s verified
    /// wallets have coins behind, newest first.
    pub(crate) fn validator_stop_notices(&self, account: i64, from: u64, seen_at: u64) -> Result<Vec<Value>> {
        let mut query = self.db.prepare(
            "SELECT s.operator, s.why, s.since FROM validator_stops s
             WHERE s.ended IS NULL AND s.since > ?2 AND EXISTS (
                 SELECT 1 FROM validator_stop_stakers b JOIN verified_wallets v ON v.address = b.address
                 WHERE b.stop = s.id AND v.account = ?1 AND v.proven IS NOT NULL)
             ORDER BY s.since DESC",
        )?;
        let found: Vec<(String, String, i64)> = query
            .query_map(params![account, from as i64], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        found
            .into_iter()
            .map(|(operator, why, since)| {
                let (name, picture) = self.validator_face(&operator)?;
                Ok(json!({
                    "kind": "validator",
                    "why": why,
                    "validator": operator,
                    "name": name,
                    "picture": picture,
                    "text": "",
                    "time": since,
                    "unseen": since as u64 > seen_at,
                    "people": [],
                    "others": 0,
                    "emojis": [],
                }))
            })
            .collect()
    }

    /// Every phone that asks about a wallet with coins behind the stopped
    /// validator, or is signed in to an account that verified one. The
    /// switch for hourly staking rewards doesn't silence this.
    fn phones_behind(&self, stop: i64) -> Result<Vec<(String, bool)>> {
        let mut query = self.db.prepare(
            "SELECT t.token, t.sandbox FROM push_tokens t
             WHERE EXISTS (SELECT 1 FROM push_addresses a JOIN validator_stop_stakers b ON b.address = a.address
                           WHERE a.token = t.token AND b.stop = ?1)
                OR EXISTS (SELECT 1 FROM verified_wallets v JOIN validator_stop_stakers b ON b.address = v.address
                           WHERE v.account = t.account AND v.proven IS NOT NULL AND b.stop = ?1)
             ORDER BY t.token",
        )?;
        let rows = query.query_map([stop], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

/// Tells phones about validators that stopped since the last look, each
/// phone once, however many of its wallets have coins there.
pub(crate) fn tell_phones(app: &App, notify: &dyn Notify) -> Result<usize> {
    let mut sent = 0;
    let stops = app.store().stops("AND pushed IS NULL")?;
    for stop in stops {
        let (body, phones) = {
            let store = app.store();
            // Noted first: better one phone missed than everyone told twice.
            store.db.execute("UPDATE validator_stops SET pushed = ?2 WHERE id = ?1", params![stop.id, now() as i64])?;
            let (name, _) = store.validator_face(&stop.operator)?;
            (text(&stop.why, name.as_deref()), store.phones_behind(stop.id)?)
        };
        let payload = json!({
            "aps": { "alert": { "title": "Orien Wallet", "body": body }, "sound": "default" },
            "kind": "staking",
            "stake": stop.operator,
        })
        .to_string();
        for (phone, sandbox) in phones {
            match notify.notify(&phone, sandbox, &payload) {
                Sent::Delivered => sent += 1,
                Sent::Gone => app.store().unregister_push(&phone)?,
                Sent::Failed(why) => eprintln!("push: {why}"),
            }
        }
    }
    Ok(sent)
}

/// One look: notes the hour's checkpoint, unless `last` was already it.
/// Gives the last epoch noted.
pub fn look(app: &App, last: Option<u64>) -> Result<Option<u64>> {
    let Some(backing) = app.payments().backing(last) else { return Ok(last) };
    app.store().note_backing(&backing, now())?;
    Ok(Some(backing.epoch))
}

/// Looks after every checkpoint, for as long as the server runs.
pub fn watch(app: Arc<App>) {
    std::thread::spawn(move || {
        let mut last = None;
        loop {
            match look(&app, last) {
                Ok(epoch) => last = epoch,
                Err(error) => eprintln!("stopped validators: {error:#}"),
            }
            std::thread::sleep(EVERY);
        }
    });
}

/// `GET /api/market/validators/stopped`: the validators that are stopped
/// now with other people's coins behind them. Open to anyone.
pub async fn list(State(app): State<Arc<App>>) -> Result<Response, Failure> {
    let store = app.reading()?;
    let mut stopped = Vec::new();
    for stop in store.stops("")? {
        let (name, _) = store.validator_face(&stop.operator)?;
        stopped.push(json!({ "id": stop.id, "validator": stop.operator, "why": stop.why, "name": name, "since": stop.since }));
    }
    Ok((
        [(header::CACHE_CONTROL, "public, max-age=60"), (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")],
        Json(json!({ "stopped": stopped })),
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use orien_crypto::Hash32;
    use orien_ledger::attendance::{OUT_WEIGHT, Record};

    const DAY: u64 = 24 * 3600;
    const OPERATOR: AccountId = Hash32([7; 32]);
    const MAYA: AccountId = Hash32([1; 32]);
    const SAM: AccountId = Hash32([2; 32]);

    /// The network at the start of `epoch`: one validator, which signed the
    /// latest checkpoints as `signed` says, oldest first; `None` when it
    /// isn't one. Suspended as the network would have it.
    fn network(epoch: u64, signed: Option<&[bool]>, stakers: &[AccountId]) -> Backing {
        let mut backing = Backing { epoch, ..Backing::default() };
        if !stakers.is_empty() {
            backing.backers.insert(OPERATOR, stakers.to_vec());
        }
        if let Some(signed) = signed {
            let mut record = Record::default();
            for (i, signed) in signed.iter().enumerate() {
                record.note(i as u64, *signed);
            }
            backing.members.push(Member {
                root: Hash32([8; 32]),
                height: 16,
                stake: if record.out { OUT_WEIGHT } else { 1_000 },
                address: "203.0.113.5:7101".into(),
                account: Some(OPERATOR),
                seat: None,
            });
            if !signed.is_empty() {
                backing.attendance.insert(Who::Staked(OPERATOR), record);
            }
        }
        backing
    }

    /// Maya, whose verified wallet has coins behind the validator, and the
    /// operator, who named it.
    fn people() -> (Store, i64) {
        let store = Store::in_memory().unwrap();
        let account = |name: &str, wallet: AccountId| {
            let id = store.create_account_with_email(name, &format!("{name}@example.com")).unwrap().id;
            store.verified_wallet_for_tests(id, &wallet.to_string()).unwrap();
            id
        };
        let (maya, runs) = (account("Maya", MAYA), account("Omar", OPERATOR));
        store.set_validator_page(runs, &OPERATOR.to_string(), "Northlight", "", "").unwrap();
        (store, maya)
    }

    fn whys(store: &Store) -> Vec<(i64, String)> {
        store.stops("").unwrap().into_iter().map(|stop| (stop.id, stop.why)).collect()
    }

    #[test]
    fn a_validator_that_left_is_told_at_once_and_its_line_goes_with_the_coins() {
        let (store, maya) = people();
        store.note_backing(&network(100, Some(&[true; 24]), &[MAYA, SAM]), DAY).unwrap();
        assert!(whys(&store).is_empty(), "it works");
        store.note_backing(&network(101, None, &[MAYA, SAM]), 2 * DAY).unwrap();
        let lines = store.validator_stop_notices(maya, 0, 0).unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!((lines[0]["kind"].as_str(), lines[0]["why"].as_str(), lines[0]["name"].as_str()), (Some("validator"), Some("left"), Some("Northlight")));
        assert_eq!((lines[0]["validator"].as_str(), lines[0]["time"].as_u64()), (Some(OPERATOR.to_string().as_str()), Some(2 * DAY)));
        assert_eq!(lines[0]["unseen"], true);
        assert_eq!(store.validator_stop_notices(maya, 0, 2 * DAY).unwrap()[0]["unseen"], false);

        // The next hour says nothing new, and the line keeps its time.
        store.note_backing(&network(102, None, &[MAYA, SAM]), 3 * DAY).unwrap();
        assert_eq!(store.validator_stop_notices(maya, 0, 0).unwrap()[0]["time"], 2 * DAY);
        // Maya unstakes: her line goes, Sam's coins are still there.
        store.note_backing(&network(103, None, &[SAM]), 3 * DAY).unwrap();
        assert!(store.validator_stop_notices(maya, 0, 0).unwrap().is_empty());
        assert_eq!(whys(&store).len(), 1);
        store.note_backing(&network(104, None, &[]), 3 * DAY).unwrap();
        assert!(whys(&store).is_empty(), "nobody left to tell");
    }

    #[test]
    fn a_day_without_pay_is_down_and_less_is_not() {
        let (store, _) = people();
        let mut signed = vec![true; 24];
        signed.extend([false; 23]);
        store.note_backing(&network(123, Some(&signed), &[MAYA]), DAY).unwrap();
        assert!(whys(&store).is_empty(), "23 hours is not a day");
        signed.push(false);
        store.note_backing(&network(124, Some(&signed), &[MAYA]), DAY).unwrap();
        assert_eq!(whys(&store), [(1, "down".into())]);
        // Signing again earns nothing until its vote is back, six later.
        for hour in 1..=6 {
            signed.push(true);
            store.note_backing(&network(124 + hour, Some(&signed), &[MAYA]), DAY).unwrap();
            assert_eq!(whys(&store).is_empty(), hour == 6, "hour {hour}");
        }
    }

    #[test]
    fn one_that_signs_now_and_then_while_suspended_is_down_after_a_day_too() {
        let (store, _) = people();
        let mut signed = vec![true; 10];
        signed.extend([false; 6]);
        for epoch in 200..=224 {
            store.note_backing(&network(epoch, Some(&signed), &[MAYA]), DAY).unwrap();
            // Out after six misses, the first seen at 200: a day since 194.
            assert_eq!(whys(&store).is_empty(), epoch < 218, "epoch {epoch}");
            signed.push(epoch % 3 == 0);
        }
    }

    #[test]
    fn one_that_comes_and_goes_is_the_same_news_for_a_week() {
        let (store, _) = people();
        let (gone, back) = (network(100, None, &[MAYA]), network(100, Some(&[true]), &[MAYA]));
        store.note_backing(&gone, DAY).unwrap();
        store.db.execute("UPDATE validator_stops SET pushed = 1", []).unwrap();
        store.note_backing(&back, 2 * DAY).unwrap();
        assert!(whys(&store).is_empty());
        store.note_backing(&gone, 3 * DAY).unwrap();
        assert_eq!(whys(&store), [(1, "left".into())], "the same id, so nobody hears it again");
        assert!(store.stops("AND pushed IS NULL").unwrap().is_empty());
        store.note_backing(&back, 4 * DAY).unwrap();
        store.note_backing(&gone, 12 * DAY).unwrap();
        assert_eq!(whys(&store), [(2, "left".into())], "news again after a week");
    }

    #[test]
    fn one_that_was_down_and_then_leaves_isnt_told_twice() {
        let (store, _) = people();
        store.note_backing(&network(100, Some(&[false; 24]), &[MAYA]), DAY).unwrap();
        store.note_backing(&network(101, None, &[MAYA]), DAY).unwrap();
        assert_eq!(whys(&store), [(1, "left".into())]);
    }

    #[test]
    fn one_that_has_just_joined_says_nothing_yet() {
        let (store, _) = people();
        store.note_backing(&network(100, Some(&[]), &[MAYA]), DAY).unwrap();
        assert!(whys(&store).is_empty());
    }

    #[test]
    fn the_backing_is_read_from_the_state_without_the_operators_own_coins() {
        use orien_ledger::{Account, Delegations, Escrow};
        use std::collections::BTreeSet;
        let record = |operator: AccountId| Delegations { behind: vec![(operator, 5)], ..Delegations::default() };
        let delegations = BTreeMap::from([(MAYA, record(OPERATOR)), (SAM, record(SAM))]);
        let bytes = borsh::to_vec(&(
            BTreeMap::<AccountId, Account>::new(),
            BTreeSet::<Hash32>::new(),
            BTreeMap::<(AccountId, u64), Escrow>::new(),
            BTreeMap::<(AccountId, u64), ([u8; 32], u64)>::new(),
            delegations,
        ))
        .unwrap();
        let state = orien_ledger::State::from_snapshot(&bytes, Default::default()).unwrap();
        // The operator's account is gone from the state: it is still found.
        assert_eq!(Backing::of(&state, 9, vec![]).backers, BTreeMap::from([(OPERATOR, vec![MAYA])]));
    }
}
