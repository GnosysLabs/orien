//! What a validator sees of its connections to the others.
//!
//! It opens a new one to each of them about once a second anyway, to keep up
//! (`sync_with_peer`). Here those are timed: how long one took to open, how
//! long until the answer began, how many failed, and how many packets had to
//! be sent again. For every minute that makes a few numbers for each other
//! validator. They are kept for an hour, in memory, and given to whoever asks
//! (`Request::Links`): the network map does.
//!
//! They are there to be looked at, and nothing else. A validator could make
//! them up, so no rule of the network may ever rest on them: not pay, not
//! votes, not stake, not checkpoints.

use crate::client::Tried;
use crate::wire::{Link, LinkMinute, Links};
use std::collections::{HashMap, VecDeque};
use std::time::Duration;

/// How many finished minutes are kept for each validator.
const MINUTES_KEPT: usize = 60;

/// The most connections of one minute whose times are kept. In a close a
/// validator asks the others many times a second.
const TIMES_KEPT: usize = 2_000;

/// The connections of one minute, as they are made.
struct Minute {
    minute: u64,
    tried: u32,
    failed: u32,
    /// Microseconds each took to open, and until its answer began.
    connect: Vec<u32>,
    answer: Vec<u32>,
    resent: Option<u32>,
}

impl Minute {
    fn new(minute: u64) -> Minute {
        Minute { minute, tried: 0, failed: 0, connect: Vec::new(), answer: Vec::new(), resent: None }
    }

    fn add(&mut self, tried: &Tried) {
        self.tried = self.tried.saturating_add(1);
        self.failed = self.failed.saturating_add(u32::from(!tried.answered));
        for (times, time) in [(&mut self.connect, tried.connect), (&mut self.answer, tried.answer)] {
            if let Some(time) = time.filter(|_| times.len() < TIMES_KEPT) {
                times.push(micros(time));
            }
        }
        if let Some(resent) = tried.resent {
            self.resent = Some(self.resent.unwrap_or(0).saturating_add(resent));
        }
    }

    fn finish(self) -> LinkMinute {
        LinkMinute {
            minute: self.minute,
            tried: self.tried,
            failed: self.failed,
            connect: middle(self.connect),
            answer: middle(self.answer),
            resent: self.resent,
        }
    }
}

fn micros(time: Duration) -> u32 {
    u32::try_from(time.as_micros()).unwrap_or(u32::MAX)
}

fn middle(mut times: Vec<u32>) -> Option<u32> {
    let half = times.len() / 2;
    (!times.is_empty()).then(|| *times.select_nth_unstable(half).1)
}

#[derive(Default)]
struct Seen {
    now: Option<Minute>,
    finished: VecDeque<LinkMinute>,
}

impl Seen {
    /// Puts the minute being counted with the finished ones, unless it is
    /// still `minute`.
    fn turn_to(&mut self, minute: u64) {
        let Some(over) = self.now.take_if(|now| now.minute != minute) else { return };
        // The clock may have been set back: what it called this minute and
        // later ones before then would be in the list twice.
        self.finished.retain(|finished| finished.minute < over.minute);
        self.finished.push_back(over.finish());
        while self.finished.len() > MINUTES_KEPT {
            self.finished.pop_front();
        }
    }
}

/// The minutes of every other validator, by the address it is listed at.
#[derive(Default)]
pub(super) struct LinkTimes(HashMap<String, Seen>);

impl LinkTimes {
    /// Counts a connection made to `address` at `now`, in seconds since 1970.
    pub(super) fn count(&mut self, address: &str, tried: &Tried, now: u64) {
        let minute = now / 60;
        if !self.0.contains_key(address) {
            self.0.insert(address.to_string(), Seen::default());
        }
        let Some(seen) = self.0.get_mut(address) else { return };
        seen.turn_to(minute);
        seen.now.get_or_insert_with(|| Minute::new(minute)).add(tried);
    }

    /// Forgets the validators that are no longer in the list.
    pub(super) fn keep(&mut self, listed: impl Fn(&str) -> bool) {
        self.0.retain(|address, _| listed(address));
    }

    /// The minutes finished by `now`, from minute `from` on.
    pub(super) fn since(&mut self, from: u64, now: u64) -> Links {
        let mut links: Vec<Link> = self
            .0
            .iter_mut()
            .map(|(address, seen)| {
                seen.turn_to(now / 60);
                let minutes = seen.finished.iter().filter(|finished| finished.minute >= from).cloned().collect();
                Link { address: address.clone(), minutes }
            })
            .collect();
        links.sort_by(|a, b| a.address.cmp(&b.address));
        Links { now, links }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good(connect: u64, answer: u64) -> Tried {
        let time = |millis| Some(Duration::from_millis(millis));
        Tried { connect: time(connect), answer: time(answer), answered: true, resent: Some(0) }
    }

    const FAILED: Tried = Tried { connect: None, answer: None, answered: false, resent: None };

    #[test]
    fn a_minute_is_told_once_it_is_over() {
        let mut times = LinkTimes::default();
        for (second, connect) in [(600, 50), (601, 90), (602, 40), (603, 52), (604, 51)] {
            times.count("a:1", &good(connect, connect + 3), second);
        }
        times.count("a:1", &FAILED, 605);
        times.count("a:1", &Tried { resent: Some(2), ..good(51, 54) }, 606);
        assert!(times.since(0, 659).links[0].minutes.is_empty());
        let told = times.since(0, 660);
        assert_eq!((told.now, told.links.len()), (660, 1));
        let minute = LinkMinute {
            minute: 10,
            tried: 7,
            failed: 1,
            connect: Some(51_000),
            answer: Some(54_000),
            resent: Some(2),
        };
        assert_eq!(told.links[0].minutes, [minute]);
        assert!(times.since(11, 660).links[0].minutes.is_empty(), "only from the minute asked for");
    }

    #[test]
    fn a_minute_in_which_nothing_opened_has_no_times() {
        let mut times = LinkTimes::default();
        times.count("a:1", &FAILED, 0);
        let minute = LinkMinute { minute: 0, tried: 1, failed: 1, connect: None, answer: None, resent: None };
        assert_eq!(times.since(0, 60).links[0].minutes, [minute]);
    }

    #[test]
    fn an_hour_is_kept_of_those_still_in_the_list() {
        let mut times = LinkTimes::default();
        for minute in 0..200 {
            times.count("a:1", &good(1, 2), minute * 60);
            times.count("b:1", &good(1, 2), minute * 60);
        }
        times.keep(|address| address == "b:1");
        let told = times.since(0, 200 * 60);
        let minutes: Vec<u64> = told.links[0].minutes.iter().map(|minute| minute.minute).collect();
        assert_eq!((told.links.len(), told.links[0].address.as_str()), (1, "b:1"));
        assert_eq!(minutes, (140..200).collect::<Vec<_>>());
    }

    #[test]
    fn a_clock_set_back_leaves_no_minute_twice() {
        let mut times = LinkTimes::default();
        for minute in [10, 11, 12, 13, 11, 12, 13, 14] {
            times.count("a:1", &good(1, 2), minute * 60);
        }
        let told = times.since(0, 15 * 60);
        let minutes: Vec<u64> = told.links[0].minutes.iter().map(|minute| minute.minute).collect();
        assert_eq!(minutes, [10, 11, 12, 13, 14]);
    }

    #[test]
    fn a_minute_of_any_number_of_connections_takes_little_memory() {
        let mut times = LinkTimes::default();
        for _ in 0..10 * TIMES_KEPT {
            times.count("a:1", &good(1, 2), 5);
        }
        assert_eq!(times.0["a:1"].now.as_ref().unwrap().connect.len(), TIMES_KEPT);
        assert_eq!(times.since(0, 60).links[0].minutes[0].tried, 10 * TIMES_KEPT as u32);
    }
}
