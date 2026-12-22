//! Who is writing right now, in the group chat or a conversation. Apps say
//! so every few seconds while someone types (and once more when they stop
//! or send); readers' polls give who it is. Kept only in memory: it's gone
//! in seconds anyway, and a restart forgets nothing worth keeping.
//!
//! OrienBot and the Oriens don't type: while one writes an answer, the
//! server holds it as typing until the answer is posted, so every app,
//! old ones too, shows it as it shows people.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Someone who said they were typing this long ago still is: apps say so
/// again every 3 seconds while the words change.
pub const FOR: Duration = Duration::from_secs(6);

/// A hold counts this long at most, should its answer never end: answers
/// give up well before (the model is asked with a 20 second timeout).
pub const HELD_FOR: Duration = Duration::from_secs(60);

/// Where someone is typing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Room,
    Conversation(i64),
    Group(i64),
}

#[derive(Default)]
pub struct Typing {
    at: Mutex<HashMap<(Place, i64), Instant>>,
    /// Answers being written: since when, and how many at once (two people
    /// may ask the same Orien together).
    held: Arc<Mutex<HashMap<(Place, i64), (Instant, usize)>>>,
}

/// Holds an account as typing until it's dropped.
pub struct Held {
    held: Arc<Mutex<HashMap<(Place, i64), (Instant, usize)>>>,
    key: (Place, i64),
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut held = self.held.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((_, count)) = held.get_mut(&self.key) {
            *count -= 1;
            if *count == 0 {
                held.remove(&self.key);
            }
        }
    }
}

impl Typing {
    /// `account` is typing in `place` now, or (`on` false) stopped.
    pub fn mark(&self, place: Place, account: i64, on: bool) {
        let mut at = self.at.lock().unwrap();
        // Old marks go as new ones come, so the map stays small.
        at.retain(|_, when| when.elapsed() < FOR);
        if on {
            at.insert((place, account), Instant::now());
        } else {
            at.remove(&(place, account));
        }
    }

    /// `account` (OrienBot or an Orien) is writing an answer in `place`:
    /// it shows as typing until what's given back is dropped.
    pub fn hold(&self, place: Place, account: i64) -> Held {
        let key = (place, account);
        let mut held = self.held.lock().unwrap_or_else(|p| p.into_inner());
        held.entry(key).or_insert((Instant::now(), 0)).1 += 1;
        Held { held: self.held.clone(), key }
    }

    /// Who is typing in `place` now, apart from `viewer`, first to start first.
    pub fn who(&self, place: Place, viewer: Option<i64>) -> Vec<i64> {
        let mut found: Vec<(Instant, i64)> = Vec::new();
        {
            let held = self.held.lock().unwrap_or_else(|p| p.into_inner());
            found.extend(
                held.iter()
                    .filter(|((p, account), (since, _))| *p == place && Some(*account) != viewer && since.elapsed() < HELD_FOR)
                    .map(|((_, account), (since, _))| (*since, *account)),
            );
        }
        let at = self.at.lock().unwrap();
        let people: Vec<(Instant, i64)> = at
            .iter()
            .filter(|((p, account), when)| {
                *p == place && Some(*account) != viewer && when.elapsed() < FOR && !found.iter().any(|(_, a)| a == account)
            })
            .map(|((_, account), when)| (*when, *account))
            .collect();
        found.extend(people);
        found.sort();
        found.into_iter().map(|(_, account)| account).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_shows_to_others_in_the_same_place_until_it_stops() {
        let typing = Typing::default();
        typing.mark(Place::Room, 1, true);
        typing.mark(Place::Conversation(7), 2, true);
        assert_eq!(typing.who(Place::Room, Some(3)), vec![1]);
        assert!(
            typing.who(Place::Room, Some(1)).is_empty(),
            "not to themselves"
        );
        assert_eq!(typing.who(Place::Conversation(7), Some(1)), vec![2]);
        assert!(typing.who(Place::Conversation(8), None).is_empty());
        typing.mark(Place::Room, 1, false);
        assert!(typing.who(Place::Room, None).is_empty(), "sent or cleared");
    }

    #[test]
    fn an_answer_being_written_shows_as_typing_until_it_is_done() {
        let typing = Typing::default();
        let first = typing.hold(Place::Room, 9);
        // On a fast computer both could start at the same reading of the clock.
        std::thread::sleep(Duration::from_millis(1));
        typing.mark(Place::Room, 1, true);
        assert_eq!(typing.who(Place::Room, Some(3)), vec![9, 1], "first to start first");
        assert!(typing.who(Place::Conversation(1), None).is_empty(), "only where it answers");
        // Asked twice at once: typing until both answers are done.
        let second = typing.hold(Place::Room, 9);
        assert_eq!(typing.who(Place::Room, Some(1)), vec![9], "once, however many answers");
        drop(first);
        assert_eq!(typing.who(Place::Room, Some(1)), vec![9]);
        drop(second);
        assert!(typing.who(Place::Room, Some(1)).is_empty(), "answered");
        // A person's own typing isn't cut short by a hold on someone else.
        assert_eq!(typing.who(Place::Room, None), vec![1]);
    }
}
