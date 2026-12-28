//! A validator whose records are older than what it has done.
//!
//! A validator signs with a tree of one-time keys, and only its data folder
//! says which of them are used and what it has voted for. A server put back
//! from a backup, a data folder copied too early or a key file started with
//! an empty folder brings back a validator that has forgotten some of both.
//! Signing on as if nothing had happened, it would use keys a second time.
//!
//! So a validator signs nothing when it starts, until it has read what the
//! others hold from it (`Signing::Checking`). It takes their word for
//! nothing: what counts is its own signature on something that its records
//! do not have, a checkpoint that more than two thirds of the vote decided,
//! or a note it once made itself (`KeyMark`). An honest restart can show none
//! of these, because everything a validator signs, and every note it gives
//! out, is on its disk first. All of this goes on while it runs: it asks for
//! its notes every few seconds for as long as it lives.
//!
//! It asks until the validators that have answered hold more than two thirds
//! of the vote together with its own. With fewer there could be no
//! checkpoint anyway, so the network loses nothing by the wait. A validator
//! answers these questions while it is still asking its own, so a whole
//! network that starts at once gets going by itself.
//!
//! One that finds its records old cannot know which keys it has used: some
//! signatures reached only a wallet. It does not guess. It recovers so:
//!
//! 1. It signs nothing for the rest of the epoch the others are in
//!    (`Signing::Silent`). A vote, a confirmation or a closing message counts
//!    only in its own epoch, so nothing it has forgotten can be at odds with
//!    what it signs in a later one. It writes down which epoch that is
//!    (`Silence`), so that a restart in between does not start the wait again.
//! 2. In a later epoch it signs one thing: its closing statement, which names
//!    a key tree it has just made. The key for that is one of the last in the
//!    old tree, which are kept for this alone and go by the epoch's number,
//!    not by a count (`store::recovery_leaf`).
//! 3. Once a checkpoint has taken the new tree, it starts on that one from
//!    the first key. Stakes name an account's validator, and the checkpoint
//!    puts the new key there, so nothing changes for whoever staked.
//!
//! If the network no longer lists a key it holds, because it renewed its key
//! after the copy was made, it cannot do this, and stays silent. So does one
//! whose stake was moved to another key: that key is the one to take over.

use super::place_of;
use crate::store::write_replacing;
use crate::wire::KeyMark;
use orien_crypto::Hash32;
use orien_ledger::Committee;
use orien_ledger::close::Decided;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How often a validator asks each other one for its note, at most.
pub(super) const MARK_EVERY: Duration = Duration::from_secs(2);
/// How often a validator's own note is brought up to date, at most. Each
/// time costs a write that is forced to disk.
pub(super) const NOTE_EVERY: Duration = Duration::from_secs(1);
/// How many of its latest checkpoints a validator looks through for keys its
/// counter does not know of, when it starts.
pub(super) const LOOK_BACK: u64 = 24;
/// How often the log says again that a validator is silent, or still asking.
pub(super) const SAY_AGAIN: Duration = Duration::from_secs(600);
/// The most validators whose notes are kept once they are out of the list.
const MOST_MARKS: usize = 1_000;
/// Where an operator finds what to do.
const GUIDE: &str = "https://orien.network/developers/validators";

/// Whether this validator may sign.
pub(super) enum Signing {
    /// Not yet: it is still reading what the others hold from it.
    Checking(Check),
    /// Yes: its records hold everything it has ever signed.
    Clear,
    /// No: its records are old (see `Silence`).
    Silent,
}

/// Which validators have been read to the end in the current epoch.
pub(super) struct Check {
    pub since: Instant,
    /// By address.
    pub read: BTreeSet<String>,
}

impl Check {
    pub fn begin() -> Signing {
        Signing::Checking(Check { since: Instant::now(), read: BTreeSet::new() })
    }

    /// Whether enough of the others have been read: every one of them, or,
    /// after `patience`, those that hold more than two thirds of the vote
    /// together with the validator that signs with `own`.
    pub fn done(&self, committee: &Committee, own: &Hash32, patience: Duration, now: Instant) -> bool {
        let others = committee.members().iter().filter(|member| member.root != *own);
        let (read, unread): (Vec<_>, Vec<_>) = others.partition(|member| self.read.contains(&member.address));
        let ours = place_of(committee, own).map_or(0, |place| committee.stake_of(place));
        let answered = read.iter().fold(ours, |sum, member| sum.saturating_add(member.stake));
        unread.is_empty() || (committee.has_quorum(answered) && now.saturating_duration_since(self.since) >= patience)
    }
}

/// What is kept on disk from the moment a validator finds its records old
/// until it has a new key, so that a restart in between does not forget it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Outdated {
    /// For whoever opens the file.
    note: String,
    /// How it was found.
    pub why: String,
    pub epoch: u64,
    /// The highest number of a one-time key known to be used, past what the
    /// records say.
    pub highest: u32,
    /// The first epoch in which it named a new key, written down before it
    /// did. The keys for that have turns, which must not come round again.
    #[serde(default)]
    pub tried_since: Option<u64>,
    /// How long it has to keep silent, from the end of its first check on.
    #[serde(default)]
    pub silence: Option<Silence>,
}

/// What decides when a validator with old records may name its new key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Silence {
    /// The key tree it signed with when this was written. For any other it
    /// has to be settled anew.
    pub root: Hash32,
    /// The latest epoch in which it may have signed something that it does
    /// not know of.
    pub since: u64,
    /// The latest epoch in which another copy of it was seen at work.
    pub another: Option<u64>,
}

impl Silence {
    /// Whether it is over in `epoch`. Another copy that was at work gets an
    /// epoch more, to be seen again.
    pub fn over(&self, epoch: u64) -> bool {
        epoch > self.since && self.another.is_none_or(|seen| epoch > seen.saturating_add(1))
    }
}

impl Outdated {
    pub fn new(why: &str, epoch: u64, highest: u32) -> Outdated {
        Outdated {
            note: "This validator's records are older than what it has signed. It signs nothing until it has a new \
                   key, and then removes this file by itself. Deleting it does not make signing safe."
                .into(),
            why: why.into(),
            epoch,
            highest,
            tried_since: None,
            silence: None,
        }
    }

    fn file(data_dir: &Path) -> PathBuf {
        data_dir.join("restored")
    }

    /// A file that cannot be read still says that the records are old, and
    /// that every key kept for recovery may be used.
    pub fn load(data_dir: &Path) -> io::Result<Option<Outdated>> {
        match std::fs::read(Outdated::file(data_dir)) {
            Ok(bytes) => Ok(Some(
                serde_json::from_slice(&bytes)
                    .unwrap_or_else(|_| Outdated::new("found at an earlier start, and that note is damaged", 0, u32::MAX)),
            )),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub fn save(&self, data_dir: &Path) -> io::Result<()> {
        write_replacing(&Outdated::file(data_dir), &serde_json::to_vec_pretty(self)?, true)
    }

    pub fn remove(data_dir: &Path) {
        let _ = std::fs::remove_file(Outdated::file(data_dir));
    }
}

/// How many keys this validator has told the others it has used. On its own
/// disk before it is told, so that no note can come back that is ahead of an
/// honest validator's records.
pub(super) struct Told {
    file: PathBuf,
    pub count: u32,
    pub at: Option<Instant>,
}

impl Told {
    pub fn open(data_dir: &Path, root: &Hash32) -> io::Result<Told> {
        let file = data_dir.join(format!("shown-{}", root.short()));
        let count = match std::fs::read(&file) {
            // One that is damaged counts as lost.
            Ok(bytes) => bytes.try_into().map_or(0, u32::from_le_bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => 0,
            Err(error) => return Err(error),
        };
        Ok(Told { file, count, at: None })
    }

    /// Brings the note up to `used` keys, unless that was done just now. What
    /// could not be written down is not told.
    pub fn bring_up_to(&mut self, used: u32, durable: bool) {
        let rested = self.at.is_none_or(|at| at.elapsed() >= NOTE_EVERY);
        if used > self.count && rested && write_replacing(&self.file, &used.to_le_bytes(), durable).is_ok() {
            self.count = used;
            self.at = Some(Instant::now());
        }
    }
}

/// The notes of the other validators, kept for them.
pub(super) struct Marks {
    file: PathBuf,
    marks: HashMap<Hash32, KeyMark>,
}

impl Marks {
    pub fn open(data_dir: &Path) -> Marks {
        let file = data_dir.join("marks");
        let kept: Vec<(Hash32, KeyMark)> =
            std::fs::read(&file).ok().and_then(|bytes| borsh::from_slice(&bytes).ok()).unwrap_or_default();
        Marks { file, marks: kept.into_iter().collect() }
    }

    pub fn get(&self, root: &Hash32) -> Option<KeyMark> {
        self.marks.get(root).copied()
    }

    /// Keeps the note of the validator that signs with `root`, as it gave it
    /// at its own address, if it is ahead of the one kept.
    pub fn keep(&mut self, root: Hash32, mark: KeyMark, committee: &Committee) {
        if self.marks.get(&root).is_some_and(|kept| kept.count >= mark.count) {
            return;
        }
        self.marks.insert(root, mark);
        if self.marks.len() > MOST_MARKS {
            self.marks.retain(|root, _| place_of(committee, root).is_some());
        }
        // Not forced to disk: a crash costs the latest notes, which the
        // others have too.
        let kept: Vec<(Hash32, KeyMark)> = self.marks.iter().map(|(root, mark)| (*root, *mark)).collect();
        let bytes = borsh::to_vec(&kept).expect("writing to memory cannot fail");
        let _ = write_replacing(&self.file, &bytes, false);
    }
}

/// Whether the checkpoint that closed `committee`'s epoch holds something
/// signed with one of the keys `own`, but not known to this validator: a
/// statement other than `statement`, or its final vote, unless it knows of
/// that (`voted`). Gives the highest number among the one-time keys of
/// such votes, or 0.
pub(super) fn unknown_to(
    committee: &Committee,
    decided: &Decided,
    own: &[Hash32],
    statement: Option<Hash32>,
    voted: bool,
) -> Option<u32> {
    let is_own = |place: u16| committee.members().get(place as usize).is_some_and(|member| own.contains(&member.root));
    let stated =
        decided.checkpoint.merged.iter().any(|(place, digest)| is_own(*place) && Some(*digest) != statement);
    let votes = decided.precommits.iter().filter(|vote| !voted && is_own(vote.validator));
    let highest = votes.map(|vote| vote.signature.leaf).max();
    (stated || highest.is_some()).then_some(highest.unwrap_or(0))
}

/// The lines a validator with old records writes to its log.
pub(super) fn warning(why: &str, prospect: &str) -> Vec<String> {
    let bar = "!".repeat(76);
    vec![
        bar.clone(),
        format!("!! THIS VALIDATOR'S RECORDS ARE OLD: {why}."),
        "!! That happens when its server or data folder is put back from a backup, or lost.".into(),
        "!! Signing on could use a one-time key twice, so it votes on nothing for now.".into(),
        format!("!! {prospect}"),
        bar,
    ]
}

/// What comes next for a validator that recovers by itself.
pub(super) fn recovers() -> String {
    "It recovers by itself: it gives itself a new key at a checkpoint and then votes again, normally within two \
     hours. Leave it running."
        .into()
}

/// And for one that holds no key the network lists.
pub(super) fn unlisted() -> String {
    format!(
        "It cannot recover by itself while the network does not list a key it holds. If its stake was moved to \
         another key, stop this one for good. If it renewed its key after the copy was made, give its stake a new \
         key: {GUIDE}"
    )
}

/// And for one whose stake names another key from the next checkpoint on.
pub(super) fn moved() -> String {
    "Its stake was moved to another key, which takes over at the next checkpoint. Stop this one for good.".into()
}

/// And for one whose old tree has no key left to announce a new one with.
pub(super) fn spent() -> String {
    format!("It cannot recover by itself: its old key has no signatures left to spare. Give its stake a new key: {GUIDE}")
}

/// And for one that has named its new key, which no checkpoint took up.
pub(super) fn left_out(address: &str) -> String {
    format!(
        "It has given itself a new key, but the others leave it out of the checkpoints so far. They must be able to \
         reach this validator at {address}: check its address and that the port is open. It tries again every epoch."
    )
}

/// And while another copy is seen at work.
pub(super) fn doubled() -> String {
    "It cannot recover while another copy of this validator is running. Stop one of the two for good.".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orien-restored-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn what_was_told_is_on_disk_first_and_a_damaged_note_counts_as_lost() {
        let dir = scratch("told");
        let root = Hash32([7; 32]);
        let mut told = Told::open(&dir, &root).unwrap();
        assert_eq!(told.count, 0);
        told.bring_up_to(12, false);
        assert_eq!((told.count, Told::open(&dir, &root).unwrap().count), (12, 12));
        // Again at once is too soon, and never back down.
        told.bring_up_to(13, false);
        assert_eq!(told.count, 12);
        told.at = None;
        told.bring_up_to(11, false);
        assert_eq!(told.count, 12);
        std::fs::write(dir.join(format!("shown-{}", root.short())), [1, 2]).unwrap();
        assert_eq!(Told::open(&dir, &root).unwrap().count, 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_silence_lasts_an_epoch_longer_than_the_last_sign_of_another_copy() {
        let mut silence = Silence { root: Hash32([7; 32]), since: 5, another: None };
        assert_eq!([4, 5, 6].map(|epoch| silence.over(epoch)), [false, false, true]);
        silence.another = Some(6);
        assert_eq!([6, 7, 8].map(|epoch| silence.over(epoch)), [false, false, true]);
    }

    #[test]
    fn that_the_records_are_old_outlives_a_restart_and_a_damaged_file() {
        let dir = scratch("outdated");
        assert!(Outdated::load(&dir).unwrap().is_none());
        Outdated::new("a test", 9, 41).save(&dir).unwrap();
        let read = Outdated::load(&dir).unwrap().unwrap();
        assert_eq!((read.why.as_str(), read.epoch, read.highest), ("a test", 9, 41));
        assert_eq!(read.silence, None);
        let silence = Silence { root: Hash32([7; 32]), since: 9, another: Some(11) };
        Outdated { silence: Some(silence.clone()), ..read }.save(&dir).unwrap();
        assert_eq!(Outdated::load(&dir).unwrap().unwrap().silence, Some(silence));
        // As an earlier release wrote it.
        std::fs::write(dir.join("restored"), r#"{"note":"","why":"a test","epoch":9,"highest":41}"#).unwrap();
        assert_eq!(Outdated::load(&dir).unwrap().unwrap().silence, None);
        std::fs::write(dir.join("restored"), "junk").unwrap();
        assert_eq!(Outdated::load(&dir).unwrap().unwrap().highest, u32::MAX);
        Outdated::remove(&dir);
        assert!(Outdated::load(&dir).unwrap().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
