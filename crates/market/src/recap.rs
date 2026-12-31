//! Recap cards: each member's 2026 on Orien as a picture, which OrienBot
//! sends them in Messages, once. The network opened on 14 November 2026, so
//! the year is its first 48 days, a ray of the sunrise for each (card.rs
//! draws it).
//!
//! Nothing here runs by itself. The founder asks for it on the server, with
//! `orien-market recap`: `count` and `preview` change nothing, `send` writes
//! to one member and `send-all` to everyone the year holds something for.
//!
//! A picture in Messages opens for anyone who has its address, and these are
//! made to be shared. So a card holds only what a profile shows already: the
//! ORN mined to linked wallets, the crew and Community posts. Staking rewards
//! and Rays are left out, and someone who mined also gets a second card that
//! says no amount.

pub mod card;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rusqlite::params;

use crate::explorer::{Explorer, YearRecord};
use crate::images::Folder;
use crate::store::{Store, now};
use crate::wallets::Payments;
use card::Card;

const DAY: u64 = 86_400;
/// 14 November 2026, 00:00 UTC: the day the network opened.
const FROM: u64 = 1_794_614_400;
/// 1 January 2027, 00:00 UTC.
const UNTIL: u64 = 1_798_761_600;
const DAYS: usize = ((UNTIL - FROM) / DAY) as usize;
const YEAR: u32 = 2026;
const ORN: u64 = 1_000_000_000;

/// What engagement is worth when picking the best post: what For you gives
/// it (foryou.rs), each person once per kind.
const REPLY: i64 = 3;
const REPOST: i64 = 4;
const TIP: i64 = 6;

/// What OrienBot writes under the pictures.
const FOR_MINERS: &str = "Happy New Year! This is your year one on Orien, which went live on November 14. One picture says how much ORN you mined and the other doesn't. Tap one to save it.";
const FOR_OTHERS: &str = "Happy New Year! This is your year one on Orien, which went live on November 14. Tap the picture to save it.";

/// What the founder asks for.
#[derive(clap::Subcommand, Clone, Debug)]
pub enum Ask {
    /// Say how many members have a card, and how many got theirs. Sends nothing.
    Count,
    /// Draw a member's cards (by number, email or username) into a folder. Sends nothing.
    Preview { who: String, folder: PathBuf },
    /// Send one member their cards. Before 2027 it is a trial, which doesn't
    /// keep them from getting the finished ones.
    Send { who: String },
    /// Send everyone theirs. Waits for 2027's first checkpoint, so the
    /// numbers are final; run again, it goes on with those who have none yet.
    SendAll,
}

/// A member's best post: its words, and how many people did what with it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Best {
    body: String,
    reacted: i64,
    replied: i64,
    reposted: i64,
    tipped: i64,
}

impl Best {
    fn score(&self) -> i64 {
        self.reacted + REPLY * self.replied + REPOST * self.reposted + TIP * self.tipped
    }

    /// "12 people reacted, 3 replied".
    fn did(&self) -> String {
        let mut said = Vec::new();
        for (count, did) in [(self.reacted, "reacted"), (self.replied, "replied"), (self.reposted, "reposted"), (self.tipped, "tipped")] {
            if count > 0 {
                let people = if !said.is_empty() { "" } else if count == 1 { "person " } else { "people " };
                said.push(format!("{count} {people}{did}"));
            }
        }
        said.join(", ")
    }
}

/// A member's year.
#[derive(Clone, Debug, Default, PartialEq)]
struct Year {
    /// ORN mined, in units, in all and by day.
    mined: u64,
    mined_on: Vec<u64>,
    /// The most checkpoints in a row that paid them for mining.
    streak: u64,
    /// Posts, replies and staking payments by day, for someone who never mined.
    did_on: Vec<u64>,
    posts: i64,
    crew: Option<String>,
    best: Option<Best>,
}

/// The network's record of the year, by wallet.
struct Records {
    /// Each checkpoint that paid the wallet for mining: its number, day and units.
    mined: HashMap<String, Vec<(u64, usize, u64)>>,
    /// The day of each checkpoint that paid it for staking.
    staked: HashMap<String, Vec<usize>>,
    /// Wallets no validator answered for.
    unanswered: HashSet<String>,
    /// Whether every checkpoint of the year has been made.
    over: bool,
    /// The first checkpoint the records cover, and when it was made.
    since: (u64, Option<u64>),
    /// The last checkpoint there was to count, and when it was made.
    upto: Option<(u64, u64)>,
}

/// The day of the year's 48 that `at` falls on.
fn day(at: u64) -> Option<usize> {
    (FROM..UNTIL).contains(&at).then(|| ((at - FROM) / DAY) as usize)
}

/// "Nov 14", for the first of the 48 days.
fn date(day: usize) -> String {
    if day < 17 { format!("Nov {}", day + 14) } else { format!("Dec {}", day - 16) }
}

fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// ORN as a card says it: whole from 100 up, and never rounded up.
fn amount(units: u64) -> String {
    let (whole, places) = (units / ORN, if units >= 100 * ORN { 0 } else if units >= ORN { 2 } else { 4 });
    let fraction = format!("{:09}", units % ORN);
    let fraction = fraction[..places].trim_end_matches('0');
    match (whole, fraction) {
        (0, "") => "Under 0.0001".into(),
        (whole, "") => grouped(whole),
        (whole, fraction) => format!("{}.{fraction}", grouped(whole)),
    }
}

fn count(n: u64, one: &str) -> String {
    format!("{} {one}{}", grouped(n), if n == 1 { "" } else { "s" })
}

/// A post's words on one line, without links or emoji, if the card can write
/// what is left of them.
fn quotable(body: &str) -> Option<String> {
    let link = |word: &str| ["http://", "https://", "www."].iter().any(|start| word.to_lowercase().starts_with(start));
    let emoji = |c: char| matches!(c as u32, 0x200d | 0x20e3 | 0x2300..=0x27bf | 0x2b00..=0x2bff | 0xfe00..=0xfe0f | 0x1f000..=0x1faff | 0xe0020..=0xe007f);
    let plain: String = body.split_whitespace().filter(|word| !link(word)).collect::<Vec<_>>().join(" ").chars().filter(|c| !emoji(*c)).collect();
    let words = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    (words.chars().any(char::is_alphanumeric) && card::covers(&words)).then_some(words)
}

impl Records {
    fn new(year: YearRecord) -> Records {
        let mut records = Records {
            mined: HashMap::new(),
            staked: HashMap::new(),
            unanswered: year.unanswered,
            over: year.mined.times.values().any(|at| *at >= UNTIL),
            since: (year.mined.since, year.mined.times.get(&year.mined.since).copied()),
            upto: year.mined.times.last_key_value().map(|(epoch, at)| (*epoch, *at)),
        };
        let on = |epoch: &u64| year.mined.times.get(epoch).and_then(|at| day(*at));
        for (epoch, paid) in &year.mined.by_epoch {
            let Some(day) = on(epoch) else { continue };
            for (address, amount) in paid.iter().filter(|(_, amount)| *amount > 0) {
                records.mined.entry(address.clone()).or_default().push((*epoch, day, *amount));
            }
        }
        for (epoch, paid) in &year.staked {
            let Some(day) = on(epoch) else { continue };
            for address in paid {
                records.staked.entry(address.clone()).or_default().push(day);
            }
        }
        records
    }
}

impl Year {
    fn read(store: &Store, records: &Records, account: i64, wallets: &[String]) -> Result<Year> {
        let mut year = Year { mined_on: vec![0; DAYS], did_on: vec![0; DAYS], ..Year::default() };
        let mut paid: BTreeMap<u64, ()> = BTreeMap::new();
        for (epoch, day, amount) in wallets.iter().filter_map(|w| records.mined.get(w)).flatten() {
            year.mined += amount;
            year.mined_on[*day] += amount;
            paid.insert(*epoch, ());
        }
        let (mut run, mut last) = (0, None);
        for epoch in paid.keys() {
            run = if last.is_some_and(|last| last + 1 == *epoch) { run + 1 } else { 1 };
            last = Some(*epoch);
            year.streak = year.streak.max(run);
        }
        for day in wallets.iter().filter_map(|w| records.staked.get(w)).flatten().collect::<HashSet<_>>() {
            year.did_on[*day] += 1;
        }
        for at in store.recap_posted(account)? {
            if let Some(day) = day(at) {
                year.did_on[day] += 1;
            }
        }
        (year.posts, year.best) = store.recap_posts(account)?;
        year.crew = store.recap_crew(account)?;
        Ok(year)
    }

    fn days(&self) -> &[u64] {
        if self.mined > 0 { &self.mined_on } else { &self.did_on }
    }

    fn empty(&self) -> bool {
        self.days().iter().all(|n| *n == 0)
    }

    /// What the card says; with `amounts`, how much ORN they mined.
    fn card(&self, name: &str, amounts: bool) -> Card {
        let named = card::covers(name);
        let days = self.days().iter().filter(|n| **n > 0).count() as u64;
        let headline = if amounts && self.mined > 0 { format!("{} ORN", amount(self.mined)) } else { count(days, "day") };
        let line = match (self.mined > 0, named) {
            (true, true) => format!("mined by {name} in year one"),
            (true, false) => "mined in year one".into(),
            (false, true) => format!("{name} on Orien in year one"),
            (false, false) => "on Orien in year one".into(),
        };
        let mut facts = Vec::new();
        if self.mined > 0 {
            facts.push(("Longest streak".to_string(), count(self.streak, "hour")));
        } else if self.posts > 0 {
            facts.push(("Posts".to_string(), grouped(self.posts as u64)));
        }
        if let Some(crew) = self.crew.as_ref().filter(|crew| card::covers(crew)) {
            facts.push(("Crew".to_string(), crew.clone()));
        }
        if let Some(first) = self.days().iter().position(|n| *n > 0) {
            facts.push(("First day".to_string(), date(first)));
        }
        Card {
            label: "Year one".into(),
            year: YEAR.to_string(),
            ends: (date(0), date(DAYS - 1)),
            days: self.days().iter().map(|n| *n as f64).collect(),
            headline,
            line,
            facts,
            post: self.best.as_ref().map(|best| (quotable(&best.body), best.did())),
        }
    }

    /// The member's pictures, as JPEGs.
    fn pictures(&self, name: &str) -> Vec<Vec<u8>> {
        let both: &[bool] = if self.mined > 0 { &[true, false] } else { &[false] };
        both.iter().map(|amounts| jpeg(card::draw(&self.card(name, *amounts)))).collect()
    }
}

/// A drawing saved a little finer than uploads are: it is mostly words.
fn jpeg(pixels: Vec<u8>) -> Vec<u8> {
    let picture = image::RgbImage::from_raw(card::WIDTH, card::HEIGHT, pixels).expect("a card's pixels");
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92).encode_image(&picture).expect("encoding to memory");
    out
}

impl Store {
    pub(crate) fn create_recap_table(&self) -> Result<()> {
        self.db.execute_batch(
            "-- Who has been sent their recap cards, so nobody gets them twice.
             CREATE TABLE IF NOT EXISTS recaps_sent (
                 year INTEGER NOT NULL,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 at INTEGER NOT NULL,
                 PRIMARY KEY (year, account)
             );",
        )?;
        Ok(())
    }

    /// Everyone who may get a card: not OrienBot, an Orien (pets.rs),
    /// someone suspended or someone who blocked OrienBot.
    fn recap_members(&self) -> Result<Vec<(i64, String)>> {
        let mut query = self.db.prepare(
            "SELECT id, name FROM accounts
             WHERE id NOT IN (SELECT account FROM suspended) AND id NOT IN (SELECT account FROM room_bot)
               AND id NOT IN (SELECT account FROM pets WHERE account IS NOT NULL)
               AND id NOT IN (SELECT blocker FROM blocks WHERE blocked IN (SELECT account FROM room_bot))
             ORDER BY id",
        )?;
        Ok(query.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
    }

    /// When the account posted or replied in the year.
    fn recap_posted(&self, account: i64) -> Result<Vec<u64>> {
        let mut query = self.db.prepare_cached(
            "SELECT created FROM posts WHERE author = ?1 AND kind = 'post' AND removed = 0 AND created >= ?2 AND created < ?3",
        )?;
        let rows = query.query_map(params![account, FROM as i64, UNTIL as i64], |r| r.get::<_, i64>(0))?;
        Ok(rows.map(|at| at.map(|at| at as u64)).collect::<rusqlite::Result<_>>()?)
    }

    /// How many posts of its own the account wrote in the year, and the one
    /// other people did the most with, the later of two alike.
    fn recap_posts(&self, account: i64) -> Result<(i64, Option<Best>)> {
        let mut query = self.db.prepare_cached(
            "WITH gone AS (SELECT account FROM suspended)
             SELECT p.body,
                    (SELECT COUNT(DISTINCT r.account) FROM reactions r
                     WHERE r.post = p.id AND r.account <> p.author AND r.account NOT IN gone),
                    (SELECT COUNT(DISTINCT r.author) FROM posts r
                     WHERE r.parent = p.id AND r.removed = 0 AND r.author <> p.author AND r.author NOT IN gone),
                    (SELECT COUNT(DISTINCT r.author) FROM posts r
                     WHERE r.repost = p.id AND r.removed = 0 AND r.parent IS NULL AND r.author <> p.author AND r.author NOT IN gone),
                    (SELECT COUNT(DISTINCT t.tipper) FROM post_tips t
                     WHERE t.post = p.id AND t.tipper <> p.author AND t.tipper NOT IN gone)
             FROM posts p
             WHERE p.author = ?1 AND p.kind = 'post' AND p.removed = 0 AND p.parent IS NULL
               AND NOT (p.repost IS NOT NULL AND p.body = '') AND p.created >= ?2 AND p.created < ?3
             ORDER BY p.id",
        )?;
        let posts: Vec<Best> = query
            .query_map(params![account, FROM as i64, UNTIL as i64], |r| {
                Ok(Best { body: r.get(0)?, reacted: r.get(1)?, replied: r.get(2)?, reposted: r.get(3)?, tipped: r.get(4)? })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let count = posts.len() as i64;
        Ok((count, posts.into_iter().filter(|post| post.score() > 0).max_by_key(Best::score)))
    }

    fn recap_crew(&self, account: i64) -> Result<Option<String>> {
        use rusqlite::OptionalExtension;
        Ok(self
            .db
            .query_row("SELECT c.name FROM crew_members m JOIN crews c ON c.id = m.crew WHERE m.account = ?1", [account], |r| r.get(0))
            .optional()?)
    }

    fn recap_sent(&self, account: i64) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM recaps_sent WHERE year = ?1 AND account = ?2)",
            params![YEAR, account],
            |r| r.get(0),
        )?)
    }

    /// Sends the pictures from OrienBot. When they are the finished ones,
    /// notes it in the same step: either both happen or neither. False when
    /// they had been sent already.
    fn recap_send(&self, account: i64, pictures: &[String], words: &str, finished: bool) -> Result<bool> {
        let tx = self.db.unchecked_transaction()?;
        if finished {
            let new = tx.execute("INSERT OR IGNORE INTO recaps_sent (year, account, at) VALUES (?1, ?2, ?3)", params![YEAR, account, now() as i64])?;
            if new == 0 {
                return Ok(false);
            }
        }
        self.photos_from_orien(account, pictures, (card::WIDTH, card::HEIGHT), words)?;
        tx.commit()?;
        Ok(true)
    }
}

/// How sending to one member went.
#[derive(Debug, PartialEq, Eq)]
enum Went {
    Sent,
    /// They have theirs already.
    Before,
    /// Nothing to show for the year.
    Empty,
    /// No validator answered for one of their wallets.
    Unanswered,
}

/// Everything a run needs, read once.
struct Run<'a> {
    store: &'a Store,
    images: &'a Folder,
    records: Records,
    wallets: HashMap<i64, Vec<String>>,
}

impl<'a> Run<'a> {
    fn new(store: &'a Store, images: &'a Folder, year: YearRecord) -> Result<Run<'a>> {
        let mut wallets: HashMap<i64, Vec<String>> = HashMap::new();
        for (address, account) in store.wallet_owners()? {
            wallets.entry(account).or_default().push(address);
        }
        Ok(Run { store, images, records: Records::new(year), wallets })
    }

    fn wallets_of(&self, account: i64) -> &[String] {
        self.wallets.get(&account).map_or(&[], Vec::as_slice)
    }

    fn year(&self, account: i64) -> Result<Year> {
        Year::read(self.store, &self.records, account, self.wallets_of(account))
    }

    fn unanswered(&self, account: i64) -> bool {
        self.wallets_of(account).iter().any(|w| self.records.unanswered.contains(w))
    }

    fn send(&self, account: i64, name: &str) -> Result<Went> {
        if self.store.recap_sent(account)? {
            return Ok(Went::Before);
        }
        if self.unanswered(account) {
            return Ok(Went::Unanswered);
        }
        let year = self.year(account)?;
        if year.empty() {
            return Ok(Went::Empty);
        }
        let mut saved = Vec::new();
        let sent = (|| {
            for picture in year.pictures(name) {
                saved.push(self.images.save(&picture)?);
            }
            let words = if year.mined > 0 { FOR_MINERS } else { FOR_OTHERS };
            self.store.recap_send(account, &saved, words, self.records.over)
        })();
        if !matches!(sent, Ok(true)) {
            saved.iter().for_each(|name| self.images.remove(name));
        }
        Ok(if sent? { Went::Sent } else { Went::Before })
    }

    /// The member `who` names, if they may get a card.
    fn member(&self, who: &str) -> Result<(i64, String)> {
        let id = match who.parse::<i64>() {
            Ok(id) => Some(id),
            Err(_) => match self.store.account_by_email(&who.trim().to_lowercase())? {
                Some(id) => Some(id),
                None => self.store.account_by_name(who.trim_start_matches('@'))?,
            },
        };
        let found = self.store.recap_members()?.into_iter().find(|(member, _)| Some(*member) == id);
        found.with_context(|| format!("no member {who} who may get a card"))
    }

    fn count(&self) -> Result<()> {
        let (mut miners, mut others, mut unanswered, mut sent) = (0, 0, 0, 0);
        for (account, _) in self.store.recap_members()? {
            sent += usize::from(self.store.recap_sent(account)?);
            if self.unanswered(account) {
                unanswered += 1;
                continue;
            }
            let year = self.year(account)?;
            match (year.empty(), year.mined > 0) {
                (true, _) => {}
                (_, true) => miners += 1,
                _ => others += 1,
            }
        }
        println!("{} members have a card: {miners} who mined and {others} who didn't", miners + others);
        println!("{sent} have been sent theirs");
        if unanswered > 0 {
            println!("{unanswered} have a wallet no validator answered for: try again");
        }
        let (epoch, at) = self.records.since;
        match at {
            Some(at) if at >= FROM => println!("mining is on record from checkpoint {epoch}, {} hours into November 14", (at - FROM) / 3600),
            _ => println!("mining is on record from checkpoint {epoch}"),
        }
        if let Some((epoch, at)) = self.records.upto {
            println!("counted up to checkpoint {epoch}, made {} hours ago", now().saturating_sub(at) / 3600);
        }
        println!("{}", if self.records.over { "the year is over: the numbers are final" } else { "the year isn't over: the numbers will still change" });
        Ok(())
    }

    fn preview(&self, who: &str, folder: &Path) -> Result<()> {
        let (account, name) = self.member(who)?;
        if self.unanswered(account) {
            bail!("no validator answered for one of {name}'s wallets: try again");
        }
        let year = self.year(account)?;
        if year.empty() {
            bail!("{name} has nothing on record for the year, so there is no card");
        }
        std::fs::create_dir_all(folder)?;
        for (n, picture) in year.pictures(&name).iter().enumerate() {
            let file = folder.join(format!("recap-{account}-{}.jpg", n + 1));
            std::fs::write(&file, picture)?;
            println!("{}", file.display());
        }
        Ok(())
    }

    fn send_one(&self, who: &str) -> Result<()> {
        let (account, name) = self.member(who)?;
        match self.send(account, &name)? {
            Went::Sent if self.records.over => println!("sent {name} ({account}) their cards"),
            Went::Sent => println!("sent {name} ({account}) a trial: they still get the finished cards"),
            Went::Before => println!("{name} ({account}) has theirs already"),
            Went::Empty => println!("{name} ({account}) has nothing on record for the year: nothing sent"),
            Went::Unanswered => bail!("no validator answered for one of {name}'s wallets: nothing sent, try again"),
        }
        Ok(())
    }

    fn send_all(&self) -> Result<()> {
        if !self.records.over {
            bail!("2026 isn't over: wait for the first checkpoint of 2027, so the numbers are final");
        }
        let (mut sent, mut before, mut left) = (0, 0, 0);
        for (account, name) in self.store.recap_members()? {
            match self.send(account, &name) {
                Ok(Went::Sent) => {
                    sent += 1;
                    if sent % 100 == 0 {
                        println!("{sent} sent so far");
                    }
                }
                Ok(Went::Before) => before += 1,
                Ok(Went::Empty) => {}
                Ok(Went::Unanswered) => left += 1,
                Err(error) => {
                    left += 1;
                    eprintln!("account {account}: {error:#}");
                }
            }
        }
        println!("sent {sent}; {before} had theirs already");
        if left > 0 {
            println!("{left} couldn't be sent: run it again for them");
        }
        Ok(())
    }
}

/// Does what the founder asks, beside the running marketplace, going on from
/// the checkpoints its explorer keeps in `kept`.
pub fn run(store: &Store, images: &Folder, kept: &Path, payments: &dyn Payments, ask: Ask) -> Result<()> {
    let explorer = Explorer::beside(kept)?;
    println!("asking the validators for the year; this takes a while");
    let year = explorer.year(payments).context("no validator answered with the network's records")?;
    let run = Run::new(store, images, year)?;
    match ask {
        Ask::Count => run.count(),
        Ask::Preview { who, folder } => run.preview(&who, &folder),
        Ask::Send { who } => run.send_one(&who),
        Ask::SendAll => run.send_all(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::explorer::Mined;

    const MAYA: &str = "aa";
    const SAM: &str = "bb";

    fn address(name: &str) -> String {
        name.repeat(32)
    }

    /// Checkpoint `n` closes n hours into the 48 days.
    fn at(n: u64) -> u64 {
        FROM + n * 3600
    }

    /// The network's record, from who each checkpoint paid for mining.
    fn network(paid: &[(u64, &str, u64)], last: u64) -> YearRecord {
        let mut by_epoch: BTreeMap<u64, Vec<(String, u64)>> = BTreeMap::new();
        for (epoch, who, amount) in paid {
            by_epoch.entry(*epoch).or_default().push((address(who), *amount));
        }
        let times = (0..=last).map(|n| (n, at(n))).collect();
        YearRecord {
            mined: Mined { since: 0, upto: last, by_epoch, times, stakes: None },
            staked: BTreeMap::new(),
            unanswered: HashSet::new(),
        }
    }

    const OVER: u64 = DAYS as u64 * 24;

    struct Place {
        store: Store,
        images: Folder,
        dir: PathBuf,
        maya: i64,
        sam: i64,
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl Place {
        fn new() -> Place {
            let dir = std::env::temp_dir().join(format!("orien-recap-{}", hex::encode(crate::store::random::<8>().unwrap())));
            let store = Store::in_memory().unwrap();
            let maya = store.create_account_with_email("Maya", "maya@example.com").unwrap().id;
            let sam = store.create_account_with_email("Sam", "sam@example.com").unwrap().id;
            store.verified_wallet_for_tests(maya, &address(MAYA)).unwrap();
            store.verified_wallet_for_tests(sam, &address(SAM)).unwrap();
            Place { store, images: Folder::open(&dir).unwrap(), dir, maya, sam }
        }

        fn run(&self, year: YearRecord) -> Run<'_> {
            Run::new(&self.store, &self.images, year).unwrap()
        }

        fn files(&self) -> usize {
            std::fs::read_dir(&self.dir).unwrap().count()
        }

        /// A post, dated in the year whenever the test runs.
        fn post(&self, author: i64, body: &str, parent: Option<i64>, day: u64) -> i64 {
            let id = self.store.add_post(author, body, parent).unwrap();
            self.store.db.execute("UPDATE posts SET created = ?2 WHERE id = ?1", params![id, (FROM + day * DAY + 60) as i64]).unwrap();
            id
        }

        /// What OrienBot has written to `account`: each message's kind and pictures.
        fn heard(&self, account: i64) -> Vec<(String, String, usize)> {
            let bot = self.store.room_bot_make().unwrap();
            let mut query = self
                .store
                .db
                .prepare(
                    "SELECT m.kind, m.body, (SELECT COUNT(*) FROM message_pictures p WHERE p.message = m.id)
                     FROM messages m JOIN conversations c ON c.id = m.conversation
                     WHERE m.sender = ?1 AND ?2 IN (c.buyer, c.seller) ORDER BY m.id",
                )
                .unwrap();
            query
                .query_map(params![bot, account], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as usize)))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        }
    }

    #[test]
    fn the_year_is_the_networks_first_48_days() {
        assert_eq!(DAYS, 48);
        assert_eq!((date(0), date(16), date(17), date(47)), ("Nov 14".into(), "Nov 30".into(), "Dec 1".into(), "Dec 31".into()));
        assert_eq!((day(FROM - 1), day(FROM), day(UNTIL - 1), day(UNTIL)), (None, Some(0), Some(47), None));
    }

    #[test]
    fn amounts_are_short_and_never_more_than_was_mined() {
        assert_eq!(amount(1_234 * ORN + 999_999_999), "1,234");
        assert_eq!(amount(12 * ORN + 345_678_901), "12.34");
        assert_eq!(amount(5 * ORN), "5");
        assert_eq!(amount(41_299_999), "0.0412");
        assert_eq!(amount(1), "Under 0.0001");
        assert_eq!(grouped(1_000_000), "1,000,000");
    }

    #[test]
    fn mining_adds_up_over_all_of_a_members_wallets() {
        let place = Place::new();
        place.store.verified_wallet_for_tests(place.maya, &address("cc")).unwrap();
        // Two days: three hours in a row over two wallets, then a gap.
        let run = place.run(network(&[(1, MAYA, 5 * ORN), (2, "cc", ORN), (3, MAYA, ORN), (3, "cc", ORN), (30, MAYA, 2 * ORN), (4, SAM, 9 * ORN)], 40));
        let year = run.year(place.maya).unwrap();
        assert_eq!((year.mined, year.streak), (10 * ORN, 3));
        assert_eq!((year.mined_on[0], year.mined_on[1]), (8 * ORN, 2 * ORN));
        let card = year.card("Maya", true);
        assert_eq!((card.headline.as_str(), card.line.as_str()), ("10 ORN", "mined by Maya in year one"));
        assert_eq!(card.facts, [("Longest streak".into(), "3 hours".into()), ("First day".into(), "Nov 14".into())]);
    }

    #[test]
    fn what_was_mined_in_2027_is_left_out() {
        let place = Place::new();
        let run = place.run(network(&[(OVER - 1, MAYA, ORN), (OVER, MAYA, 50 * ORN)], OVER));
        let year = run.year(place.maya).unwrap();
        assert_eq!((year.mined, year.streak, year.mined_on[47]), (ORN, 1, ORN));
    }

    #[test]
    fn the_second_card_of_someone_who_mined_says_no_amount() {
        let year = Year { mined: 77 * ORN, mined_on: vec![77 * ORN], streak: 2, ..Year::default() };
        let (with, without) = (year.card("Maya", true), year.card("Maya", false));
        assert_eq!(with.headline, "77 ORN");
        assert_eq!(without.headline, "1 day");
        assert!(!format!("{} {} {:?} {:?}", without.headline, without.line, without.facts, without.post).contains("77"));
        assert_eq!(year.pictures("Maya").len(), 2);
    }

    #[test]
    fn someone_who_never_mined_gets_the_days_they_took_part() {
        let place = Place::new();
        place.post(place.sam, "gm everyone", None, 20);
        place.post(place.sam, "second one today", None, 20);
        let mut year = network(&[], 40);
        year.staked.insert(30, vec![address(SAM)]);
        let run = place.run(year);
        let year = run.year(place.sam).unwrap();
        assert_eq!((year.did_on[20], year.did_on[1]), (2, 1));
        let card = year.card("Sam", true);
        assert_eq!((card.headline.as_str(), card.line.as_str()), ("2 days", "Sam on Orien in year one"));
        assert_eq!(card.facts[0], ("Posts".into(), "2".into()));
        assert_eq!(year.pictures("Sam").len(), 1);
        assert!(run.year(place.maya).unwrap().empty());
    }

    #[test]
    fn the_best_post_is_the_one_people_did_most_with() {
        let place = Place::new();
        let ana = place.store.create_account_with_email("Ana", "ana@example.com").unwrap().id;
        place.store.verified_wallet_for_tests(ana, &address("dd")).unwrap();
        let liked = place.post(place.maya, "liked twice", None, 10);
        let answered = place.post(place.maya, "answered once", None, 11);
        let own = place.post(place.maya, "only I answered", None, 12);
        place.post(place.maya, "nobody saw this", None, 13);
        for who in [place.sam, ana] {
            place.store.react(who, liked, "👍").unwrap();
        }
        // Several from one person count once, and one's own never.
        place.store.react(place.sam, liked, "🔥").unwrap();
        place.post(place.sam, "yes", Some(answered), 12);
        place.post(place.sam, "yes again", Some(answered), 12);
        place.post(place.maya, "me too", Some(own), 12);
        let (posts, best) = place.store.recap_posts(place.maya).unwrap();
        assert_eq!(posts, 4);
        let best = best.unwrap();
        assert_eq!((best.body.as_str(), best.did().as_str()), ("answered once", "1 person replied"));
        // A suspended person's answer stops counting.
        place.store.suspend(place.sam, "scams").unwrap();
        let best = place.store.recap_posts(place.maya).unwrap().1.unwrap();
        assert_eq!((best.body.as_str(), best.did().as_str()), ("liked twice", "1 person reacted"));
    }

    #[test]
    fn a_post_is_quoted_without_links_or_emoji_and_only_if_it_can_be_written() {
        assert_eq!(quotable("gm 🌅 all\nsee https://orien.network now").as_deref(), Some("gm all see now"));
        assert_eq!(quotable("https://orien.network"), None);
        assert_eq!(quotable("🔥🔥🔥"), None);
        assert_eq!(quotable("早上好"), None);
        // Neither is a name that can't be: the card goes without.
        let year = Year { mined: ORN, mined_on: vec![ORN], streak: 1, crew: Some("矿工".into()), ..Year::default() };
        let card = year.card("小明", true);
        assert_eq!(card.line, "mined in year one");
        assert!(card.facts.iter().all(|(what, _)| what != "Crew"));
    }

    #[test]
    fn everyone_with_a_year_gets_it_once_from_orienbot() {
        let place = Place::new();
        let run = place.run(network(&[(1, MAYA, 5 * ORN)], OVER));
        run.send_all().unwrap();
        let heard = place.heard(place.maya);
        assert_eq!(heard.len(), 2, "the pictures, then the words");
        assert_eq!((heard[0].0.as_str(), heard[0].2), ("photo", 2));
        assert_eq!((heard[1].0.as_str(), heard[1].1.as_str()), ("text", FOR_MINERS));
        assert_eq!(place.store.unread(place.maya).unwrap(), 1);
        assert!(place.heard(place.sam).is_empty(), "nothing to show, nothing sent");
        assert_eq!(place.files(), 2);
        run.send_all().unwrap();
        assert_eq!(run.send(place.maya, "Maya").unwrap(), Went::Before);
        assert_eq!((place.heard(place.maya).len(), place.files()), (2, 2), "never twice");
    }

    #[test]
    fn before_the_year_is_over_only_a_trial_goes_out() {
        let place = Place::new();
        let run = place.run(network(&[(1, MAYA, 5 * ORN)], 40));
        assert!(run.send_all().is_err());
        assert!(place.heard(place.maya).is_empty());
        assert_eq!(run.send(place.maya, "Maya").unwrap(), Went::Sent);
        assert_eq!(place.heard(place.maya).len(), 2);
        place.run(network(&[(1, MAYA, 5 * ORN)], OVER)).send_all().unwrap();
        assert_eq!(place.heard(place.maya).len(), 4, "the finished one still comes");
    }

    #[test]
    fn it_passes_over_who_shouldnt_be_written_to() {
        let place = Place::new();
        let paid = [(1, MAYA, ORN), (1, SAM, ORN)];
        let bot = place.store.room_bot_make().unwrap();
        place.store.db.execute("INSERT INTO blocks (blocker, blocked, at) VALUES (?1, ?2, 0)", params![place.maya, bot]).unwrap();
        place.store.suspend(place.sam, "scams").unwrap();
        place.run(network(&paid, OVER)).send_all().unwrap();
        assert!(place.heard(place.maya).is_empty() && place.heard(place.sam).is_empty());
        assert_eq!(place.files(), 0);
    }

    #[test]
    fn a_wallet_nobody_answered_for_waits_rather_than_getting_a_wrong_card() {
        let place = Place::new();
        let mut year = network(&[(1, SAM, ORN)], OVER);
        year.unanswered.insert(address(MAYA));
        let run = place.run(year);
        run.send_all().unwrap();
        assert_eq!(run.send(place.maya, "Maya").unwrap(), Went::Unanswered);
        assert_eq!((place.heard(place.maya).len(), place.heard(place.sam).len()), (0, 2));
    }

    #[test]
    fn counting_and_previewing_send_nothing() {
        let place = Place::new();
        let run = place.run(network(&[(1, MAYA, ORN)], 40));
        run.count().unwrap();
        let folder = place.dir.join("preview");
        run.preview("maya", &folder).unwrap();
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
        assert!(run.preview("Sam", &folder).is_err(), "nothing on record");
        assert!(place.heard(place.maya).is_empty());
        assert!(!place.store.recap_sent(place.maya).unwrap());
    }
}
