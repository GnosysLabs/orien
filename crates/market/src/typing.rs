//! Who is writing right now, in the group chat or a conversation. Apps say
//! so every few seconds while someone types (and once more when they stop
//! or send); readers' polls give who it is. Kept only in memory: it's gone
//! in seconds anyway, and a restart forgets nothing worth keeping.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Someone who said they were typing this long ago still is: apps say so
/// again every 3 seconds while the words change.
pub const FOR: Duration = Duration::from_secs(6);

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

    /// Who is typing in `place` now, apart from `viewer`, first to start first.
    pub fn who(&self, place: Place, viewer: Option<i64>) -> Vec<i64> {
        let at = self.at.lock().unwrap();
        let mut found: Vec<(Instant, i64)> = at
            .iter()
            .filter(|((p, account), when)| {
                *p == place && Some(*account) != viewer && when.elapsed() < FOR
            })
            .map(|((_, account), when)| (*when, *account))
            .collect();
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
}
