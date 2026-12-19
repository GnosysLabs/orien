//! Orien nesting: stored genes, hidden traits, Starborn mutations, own-Orien
//! nesting, and twin-egg nesting requests with other people.
//!
//! Rules (from Orien battle game plan):
//! - Both parents must be Local level (7+ fed days) and fed today.
//! - Each parent rests 3 days between nests and can nest 5 times in its life.
//! - Cost per parent by nest number: [30, 45, 70, 100, 150] Rays.
//! - No nesting within a family (not with parents, children, or siblings).
//! - Eggs hatch in 24 hours into a free spot in one of your houses.
//! - Two-owner nests make twin eggs: each owner pays only their own half.
//!   Limits: 2 two-owner nests per Orien per week, up to 10 requests sent/day,
//!   24 h request expiry, privacy setting (anyone / following / nobody).

use std::sync::Arc;

use anyhow::{Context, Result, bail, ensure};
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::{App, Failure, refused};
use crate::battle::parts;
use crate::pets::{DAY, HOUSE, Store, local_day, now, owner_of};
use crate::rays::RAY;
use crate::store::random;

/// Cost in whole Rays for a parent's 1st through 5th nest.
pub const NEST_COSTS: [i64; 5] = [30, 45, 70, 100, 150];
/// Maximum nests in an Orien's lifetime.
pub const MAX_NESTS: i64 = 5;
/// Minimum fed days (Local level) required to nest.
pub const MIN_FED_DAYS: i64 = 7;
/// Cooldown after nesting (3 days).
pub const REST_SECONDS: i64 = 3 * DAY as i64;
/// Time for a nested egg to hatch (24 hours).
pub const HATCH_SECONDS: i64 = DAY as i64;
/// Two-owner nests allowed per Orien per week.
pub const WEEKLY_PUBLIC_NESTS: i64 = 2;
/// Outgoing nest requests allowed per account per day.
pub const DAILY_REQUESTS: i64 = 10;
/// Request expiration (24 hours).
pub const REQUEST_EXPIRES: i64 = DAY as i64;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PartGenes {
    pub shown: String,
    pub hidden1: String,
    pub hidden2: String,
    #[serde(default)]
    pub starborn: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Genes {
    pub coat: usize,
    pub shape: PartGenes,
    pub eyes: PartGenes,
    pub mouth: PartGenes,
    pub ears: PartGenes,
    pub mark: PartGenes,
    pub tail: PartGenes,
    #[serde(default)]
    pub parent_a: Option<i64>,
    #[serde(default)]
    pub parent_b: Option<i64>,
}

fn pick_hidden(r: &mut u64, pool: &[&'static str], shown: &str) -> (&'static str, &'static str) {
    let mut next = || {
        *r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*r >> 33) as usize
    };
    let mut others: Vec<&str> = pool.iter().copied().filter(|p| *p != shown).collect();
    if others.len() < 2 {
        others.push(shown);
        others.push(shown);
    }
    let i1 = next() % others.len();
    let h1 = others.remove(i1);
    let i2 = next() % others.len();
    let h2 = others[i2];
    // Safe leak-free lookup back to &'static str from the pool.
    let static_of = |s: &str| pool.iter().copied().find(|p| *p == s).unwrap_or(pool[0]);
    (static_of(h1), static_of(h2))
}

/// Deterministic genes for an existing Orien from its seed: `shown` always
/// matches `parts::looks(seed)` exactly so no existing Orien changes look.
pub fn genes_from_seed(seed: i64) -> Genes {
    let p = parts::looks(seed);
    let mut r = (seed as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(0xBF58_476D_1CE4_E5B9);
    let mk = |r: &mut u64, pool: &[&'static str], shown: &'static str| {
        let (h1, h2) = pick_hidden(r, pool, shown);
        PartGenes { shown: shown.into(), hidden1: h1.into(), hidden2: h2.into(), starborn: false }
    };
    Genes {
        coat: p.coat,
        shape: mk(&mut r, &parts::SHAPES, p.shape),
        eyes: mk(&mut r, &parts::EYES, p.eyes),
        mouth: mk(&mut r, &parts::MOUTHS, p.mouth),
        ears: mk(&mut r, &parts::EARS, p.ears),
        mark: mk(&mut r, &parts::MARKS, p.mark),
        tail: mk(&mut r, &parts::TAILS, p.tail),
        parent_a: None,
        parent_b: None,
    }
}

fn roll_part(rng: &mut impl FnMut() -> u64, pa: &PartGenes, pb: &PartGenes, pool: &[&'static str]) -> PartGenes {
    let src = if rng() % 2 == 0 { pa } else { pb };
    let roll = rng() % 100;
    let shown = if roll < 75 {
        src.shown.clone()
    } else if roll < 94 {
        src.hidden1.clone()
    } else {
        src.hidden2.clone()
    };
    let starborn = rng() % 100 == 0;
    let mut seed_like = rng();
    let (h1, h2) = pick_hidden(&mut seed_like, pool, &shown);
    PartGenes { shown, hidden1: h1.into(), hidden2: h2.into(), starborn }
}

/// Inherits a child's genes from parents `a` and `b` (50/50 parent per part,
/// 75% shown / 19% hidden1 / 6% hidden2, 1% Starborn mutation per part).
pub fn inherit(a: &Genes, parent_a: i64, b: &Genes, parent_b: i64) -> Result<Genes> {
    let mut buf = [0u8; 8];
    buf.copy_from_slice(&random::<8>()?);
    let mut state = u64::from_le_bytes(buf);
    let mut next = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        state >> 16
    };
    let coat = if next() % 2 == 0 { a.coat } else { b.coat };
    Ok(Genes {
        coat,
        shape: roll_part(&mut next, &a.shape, &b.shape, &parts::SHAPES),
        eyes: roll_part(&mut next, &a.eyes, &b.eyes, &parts::EYES),
        mouth: roll_part(&mut next, &a.mouth, &b.mouth, &parts::MOUTHS),
        ears: roll_part(&mut next, &a.ears, &b.ears, &parts::EARS),
        mark: roll_part(&mut next, &a.mark, &b.mark, &parts::MARKS),
        tail: roll_part(&mut next, &a.tail, &b.tail, &parts::TAILS),
        parent_a: Some(parent_a),
        parent_b: Some(parent_b),
    })
}

/// Cost in whole Rays for an Orien that has already nested `nests_done` times.
pub fn nest_cost(nests_done: i64) -> Option<i64> {
    NEST_COSTS.get(nests_done as usize).copied()
}

/// What keeps an Orien from nesting right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    /// Not yet Local level.
    Young,
    /// Not fed today.
    Hungry,
    /// Has nested all the times it may.
    Spent,
    /// Still resting after its last nest.
    Resting,
}

impl Block {
    /// What someone is told when they try to nest it anyway.
    fn refusal(self) -> &'static str {
        match self {
            Block::Young => "Both parents must be Local level (7 fed days) to nest.",
            Block::Hungry => "Both parents must be fed today to nest.",
            Block::Spent => "This Orien has completed all 5 nests for life.",
            Block::Resting => "This Orien is resting after nesting (3 days).",
        }
    }

    /// The same about one Orien in a nest between two people, said the
    /// right way round for whoever is told.
    fn refusal_for(self, whose: Whose) -> &'static str {
        match (whose, self) {
            (Whose::Own, _) => self.refusal(),
            (Whose::Yours, Block::Young) => YOURS_YOUNG,
            (Whose::Yours, Block::Hungry) => YOURS_HUNGRY,
            (Whose::Yours, Block::Spent) => YOURS_SPENT,
            (Whose::Yours, Block::Resting) => YOURS_RESTING,
            (Whose::Theirs, Block::Young) => THEIRS_YOUNG,
            (Whose::Theirs, Block::Hungry) => THEIRS_HUNGRY,
            (Whose::Theirs, Block::Spent) => THEIRS_SPENT,
            (Whose::Theirs, Block::Resting) => THEIRS_RESTING,
        }
    }

    /// One word for it, for an app to say in its own language.
    pub fn code(self) -> &'static str {
        match self {
            Block::Young => "young",
            Block::Hungry => "hungry",
            Block::Spent => "spent",
            Block::Resting => "resting",
        }
    }

    /// The same, as one short line beside the Orien before anyone tries.
    fn why(self, fed_days: i64) -> String {
        match self {
            Block::Young => format!("Needs {MIN_FED_DAYS} fed days ({fed_days} so far)"),
            Block::Hungry => "Feed it today first".into(),
            Block::Spent => format!("Has nested {MAX_NESTS} times, the most allowed"),
            Block::Resting => "Resting until it has had 3 days off".into(),
        }
    }
}

/// Whose Orien a refusal is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Whose {
    /// One of two that the same person pairs.
    Own,
    /// The asker's own, in a nest with someone else's.
    Yours,
    /// The other person's.
    Theirs,
}

/// A parent that passed every rule: its genes, the nests it has had, and
/// what this one costs in whole Rays.
struct Parent {
    genes: Genes,
    nests_done: i64,
    cost: i64,
}

// What a nest between two people is refused with. Each is a sentence of
// its own, so the apps can say it in the person's language.
const YOURS_YOUNG: &str = "Your Orien must be Local level (7 fed days) to nest.";
const YOURS_HUNGRY: &str = "Feed your Orien today first.";
const YOURS_SPENT: &str = "Your Orien has had all 5 of its nests.";
const YOURS_RESTING: &str = "Your Orien is resting after its last nest (3 days).";
const THEIRS_YOUNG: &str = "Their Orien must be Local level (7 fed days) to nest.";
const THEIRS_HUNGRY: &str = "Their Orien hasn't been fed today.";
const THEIRS_SPENT: &str = "Their Orien has had all 5 of its nests.";
const THEIRS_RESTING: &str = "Their Orien is resting after its last nest (3 days).";
const WEEK_YOURS: &str = "Your Orien has had its 2 twin nests this week.";
const WEEK_THEIRS: &str = "Their Orien has had its 2 twin nests this week.";
const NOT_YOURS: &str = "That Orien isn't yours.";
const NOT_THEIRS: &str = "That Orien doesn't belong to that player.";
const ASK_SELF: &str = "Use own nesting for two of your own Oriens.";
const ASK_NOBODY: &str = "That player isn't accepting nest requests.";
const ASK_FOLLOWING: &str = "That player only takes nest requests from people they follow.";
const ASKER_CANT_PAY: &str = "The player who asked can't pay for their Orien right now. Nothing was charged.";

/// Names for an Orien hatched from a nest, until its owner picks one.
const BABY_NAMES: &[&str] = &[
    "Pebble", "Miso", "Comet", "Nimbus", "Tofu", "Biscuit", "Mochi", "Pixel", "Sprout", "Juniper", "Clover", "Poppy", "Waffle",
    "Noodle", "Pickle", "Peanut", "Maple", "Willow", "Fern", "Olive", "Basil", "Ginger", "Cocoa", "Mango", "Kiwi", "Plum", "Peach",
    "Berry", "Honey", "Sunny", "Echo", "Ember", "Flint", "River", "Misty", "Breeze", "Frost", "Coral", "Pearl", "Ripple", "Otter",
    "Bunny", "Wren", "Robin", "Finch", "Cricket", "Acorn", "Hazel", "Aspen", "Birch", "Cedar", "Thistle", "Daisy", "Tulip", "Lotus",
    "Sage", "Minty", "Pepper", "Saffron", "Nutmeg", "Toffee", "Caramel", "Truffle", "Cookie", "Muffin", "Pretzel", "Dumpling",
    "Gnocchi", "Wasabi", "Boba", "Matcha", "Mocha", "Button", "Ziggy", "Bubbles", "Fizz", "Twig", "Puddle", "Sparky", "Twinkle",
    "Glimmer", "Wisp", "Zephyr", "Quill", "Lyra", "Vega", "Tumble", "Scout", "Bramble", "Pumpkin", "Dandy", "Snickers", "Marble",
    "Doodle", "Rolo", "Sorrel", "Nibbles", "Sprinkle", "Crumpet", "Dizzy",
];

/// Whether `seed` draws exactly the looks `genes` shows.
fn drawn_as(seed: i64, genes: &Genes) -> bool {
    let p = parts::looks(seed);
    p.coat == genes.coat
        && p.shape == genes.shape.shown
        && p.eyes == genes.eyes.shown
        && p.mouth == genes.mouth.shown
        && p.ears == genes.ears.shown
        && p.mark == genes.mark.shown
        && p.tail == genes.tail.shown
}

/// Seeds a search may try with the store unlocked. The rarest look turns
/// up about once in 2.5 million seeds, so a search this long misses it
/// about once in ten million eggs, and at its very longest takes a fifth
/// of a second on the server.
const SEARCH_STEPS: u32 = 40_000_000;
/// Seeds a search may try while it holds the store, which every request
/// to the Market waits for: about a millisecond's worth.
const LOCKED_STEPS: u32 = 250_000;

#[cfg(test)]
thread_local! {
    /// Seeds every search on this thread has tried, for tests to hold the limits to.
    static WALKED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// The look `genes` shows, as a seed search wants it.
fn wanted(genes: &Genes) -> parts::Wanted {
    parts::Wanted::new(genes.coat, [&genes.shape.shown, &genes.eyes.shown, &genes.mouth.shown, &genes.ears.shown, &genes.mark.shown, &genes.tail.shown])
}

/// What a seed search came back with: the seed that draws the most of
/// the look before the first part it draws otherwise (`parts::DRAWN` is
/// all of it), and how many seeds it tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Found {
    seed: u32,
    matched: usize,
    walked: u32,
}

/// Tries seeds from `start` on for one that draws `want`, stopping at the
/// first that draws all of it, and never trying more than `steps`. Every
/// app draws an Orien from its seed alone, and a seed can't be worked out
/// from a look, so this is the only way to a baby that looks as it
/// inherited.
fn search(want: &parts::Wanted, start: u32, steps: u32) -> Found {
    let mut best = Found { seed: start, matched: 0, walked: 0 };
    for step in 0..steps {
        let seed = start.wrapping_add(step);
        let matched = want.matched(seed);
        best.walked = step + 1;
        if matched > best.matched {
            (best.seed, best.matched) = (seed, matched);
            if matched == parts::DRAWN {
                break;
            }
        }
    }
    #[cfg(test)]
    WALKED.with(|walked| walked.set(walked.get() + u64::from(best.walked)));
    best
}

/// Makes `genes` show what `seed` draws. Where a search found no seed for
/// the whole look, the parts its best seed draws otherwise are the ones
/// the Orien has, so the server and the apps agree on how it looks. A
/// part keeps what it hides, with the look it gave up hidden where the
/// new one was.
fn follow(genes: &mut Genes, seed: i64) {
    let p = parts::looks(seed);
    genes.coat = p.coat;
    for (part, shown) in [
        (&mut genes.shape, p.shape),
        (&mut genes.eyes, p.eyes),
        (&mut genes.mouth, p.mouth),
        (&mut genes.ears, p.ears),
        (&mut genes.mark, p.mark),
        (&mut genes.tail, p.tail),
    ] {
        if part.shown == shown {
            continue;
        }
        let was = std::mem::replace(&mut part.shown, shown.into());
        for hidden in [&mut part.hidden1, &mut part.hidden2] {
            if *hidden == shown {
                hidden.clone_from(&was);
            }
        }
    }
}

/// The seed for a baby that inherited `genes`, from trying at most
/// `steps` seeds, and the genes it then has: the same, when a seed that
/// draws the whole look turned up. When none did, the seed that draws the
/// most of it, counted from the coat in the order parts are drawn (coat,
/// shape, eyes, mouth, ears, mark, tail), and the genes showing what that
/// seed draws for the rest. Either way the seed draws what the genes show.
fn settled(genes: &Genes, steps: u32) -> Result<(i64, Genes)> {
    let start = u32::from_le_bytes(random::<4>()?);
    let found = search(&wanted(genes), start, steps);
    let mut genes = genes.clone();
    if found.matched < parts::DRAWN {
        follow(&mut genes, i64::from(found.seed));
    }
    Ok((i64::from(found.seed), genes))
}

/// The parts of an Orien that turned out Starborn, by name, in the order
/// they are drawn.
fn starborn(genes: &Genes) -> Vec<&'static str> {
    [("shape", &genes.shape), ("eyes", &genes.eyes), ("mouth", &genes.mouth), ("ears", &genes.ears), ("mark", &genes.mark), ("tail", &genes.tail)]
        .into_iter()
        .filter(|(_, part)| part.starborn)
        .map(|(name, _)| name)
        .collect()
}

/// Where one Orien stands for nesting, as kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Standing {
    pub fed_days: i64,
    pub fed_today: bool,
    pub nests_done: i64,
    /// When it last nested, 0 for never.
    pub last_nest: i64,
}

impl Standing {
    /// The first thing in its way at `at`, or None when it may nest. Both
    /// the nest itself and the page that lists who is ready ask here.
    pub fn block(&self, at: u64) -> Option<Block> {
        if self.fed_days < MIN_FED_DAYS {
            Some(Block::Young)
        } else if !self.fed_today {
            Some(Block::Hungry)
        } else if self.nests_done >= MAX_NESTS {
            Some(Block::Spent)
        } else if self.rest_until(at) != 0 {
            Some(Block::Resting)
        } else {
            None
        }
    }

    /// When it may nest again, 0 when it isn't resting at `at`.
    pub fn rest_until(&self, at: u64) -> i64 {
        let until = self.last_nest + REST_SECONDS;
        if self.last_nest != 0 && (at as i64) < until { until } else { 0 }
    }
}

fn family(a: i64, ga: &Genes, b: i64, gb: &Genes) -> bool {
    if a == b {
        return true;
    }
    // Parent / child check.
    if ga.parent_a == Some(b) || ga.parent_b == Some(b) || gb.parent_a == Some(a) || gb.parent_b == Some(a) {
        return true;
    }
    // Sibling check (share a known parent).
    let pa = [ga.parent_a, ga.parent_b];
    let pb = [gb.parent_a, gb.parent_b];
    pa.iter().flatten().any(|p| pb.iter().flatten().any(|q| p == q))
}

impl Store {
    pub(crate) fn create_nesting_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS pet_genes (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 genes TEXT NOT NULL,
                 parent_a INTEGER,
                 parent_b INTEGER,
                 nests_done INTEGER NOT NULL DEFAULT 0,
                 last_nest INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS pet_eggs (
                 id INTEGER PRIMARY KEY,
                 owner INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 seed INTEGER NOT NULL,
                 genes TEXT NOT NULL,
                 parent_a INTEGER NOT NULL,
                 parent_b INTEGER NOT NULL,
                 created INTEGER NOT NULL,
                 hatch_at INTEGER NOT NULL,
                 hatched INTEGER
             );
             CREATE INDEX IF NOT EXISTS pet_eggs_by_owner ON pet_eggs(owner, hatched);
             CREATE TABLE IF NOT EXISTS nest_requests (
                 id INTEGER PRIMARY KEY,
                 from_owner INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 from_orien INTEGER NOT NULL,
                 to_owner INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 to_orien INTEGER NOT NULL,
                 -- pending, accepted, declined, cancelled, expired
                 status TEXT NOT NULL DEFAULT 'pending',
                 created INTEGER NOT NULL,
                 expires INTEGER NOT NULL,
                 -- When it was accepted, for the two-owner nests an Orien may have in a week.
                 answered INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX IF NOT EXISTS nest_requests_by_to ON nest_requests(to_owner, status);
             CREATE INDEX IF NOT EXISTS nest_requests_by_from ON nest_requests(from_owner, created);
             CREATE TABLE IF NOT EXISTS nest_privacy (
                 owner INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 -- anyone, following, nobody
                 setting TEXT NOT NULL DEFAULT 'anyone'
             );",
        )?;
        // Added with the weekly limit: a table made before it has no such column.
        let has_answered: bool =
            self.db.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('nest_requests') WHERE name = 'answered'", [], |r| r.get(0))?;
        if !has_answered {
            self.db.execute("ALTER TABLE nest_requests ADD COLUMN answered INTEGER NOT NULL DEFAULT 0", [])?;
        }
        self.db.execute_batch(
            "CREATE INDEX IF NOT EXISTS nest_requests_accepted_from ON nest_requests(from_orien, answered) WHERE status = 'accepted';
             CREATE INDEX IF NOT EXISTS nest_requests_accepted_to ON nest_requests(to_orien, answered) WHERE status = 'accepted';
             CREATE INDEX IF NOT EXISTS nest_requests_pending_from ON nest_requests(from_orien) WHERE status = 'pending';
             CREATE INDEX IF NOT EXISTS nest_requests_pending_to ON nest_requests(to_orien) WHERE status = 'pending';",
        )?;
        Ok(())
    }

    pub fn nest_setting(&self, owner: i64) -> Result<String> {
        Ok(self
            .db
            .query_row("SELECT setting FROM nest_privacy WHERE owner = ?1", [owner], |r| r.get(0))
            .optional()?
            .unwrap_or_else(|| "anyone".into()))
    }

    pub fn set_nest_setting(&self, owner: i64, setting: &str) -> Result<()> {
        ensure!(matches!(setting, "anyone" | "following" | "nobody"), "Invalid nesting privacy setting.");
        self.db.execute(
            "INSERT INTO nest_privacy (owner, setting) VALUES (?1, ?2)
             ON CONFLICT(owner) DO UPDATE SET setting = ?2",
            params![owner, setting],
        )?;
        Ok(())
    }

    /// Reads (or lazily initializes from seed) an Orien's stored genes.
    pub fn orien_genes(&self, account: i64, seed: i64) -> Result<Genes> {
        let found: Option<String> = self
            .db
            .query_row("SELECT genes FROM pet_genes WHERE account = ?1", [account], |r| r.get(0))
            .optional()?;
        if let Some(raw) = found {
            return Ok(serde_json::from_str(&raw)?);
        }
        let g = genes_from_seed(seed);
        self.db.execute(
            "INSERT OR IGNORE INTO pet_genes (account, genes) VALUES (?1, ?2)",
            params![account, serde_json::to_string(&g)?],
        )?;
        Ok(g)
    }

    fn orien_nest_stats(&self, account: i64) -> Result<(i64, i64)> {
        Ok(self
            .db
            .query_row("SELECT nests_done, last_nest FROM pet_genes WHERE account = ?1", [account], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .unwrap_or((0, 0)))
    }

    fn pending_eggs(&self, owner: i64) -> Result<i64> {
        Ok(self.db.query_row("SELECT COUNT(*) FROM pet_eggs WHERE owner = ?1 AND hatched IS NULL", [owner], |r| r.get(0))?)
    }

    fn free_spot(&self, owner: i64) -> Result<bool> {
        Ok(self.nest_free_spots(owner)? > 0)
    }

    /// Where each of `owner`'s Oriens stands for nesting, in the order they
    /// are listed everywhere. One without an account of its own can't nest
    /// and is left out.
    fn nest_standings(&self, owner: i64, at: u64) -> Result<Vec<(crate::pets::OrienRef, i64, Standing)>> {
        let Some(pet) = self.pet(owner)? else { return Ok(Vec::new()) };
        let today = local_day(at, pet.tz);
        let mut out = Vec::new();
        for orien in self.oriens(owner)? {
            let Some(id) = orien.account else { continue };
            let fed_day: i64 = if orien.active {
                pet.fed_day
            } else {
                self.db.query_row("SELECT fed_day FROM pet_home WHERE account = ?1", [id], |r| r.get(0))?
            };
            let (nests_done, last_nest) = self.orien_nest_stats(id)?;
            let standing = Standing { fed_days: orien.fed_days, fed_today: fed_day == today, nests_done, last_nest };
            out.push((orien, id, standing));
        }
        Ok(out)
    }

    /// Each of `owner`'s Oriens as the nesting page lists it: whether it
    /// can nest now, what its next nest costs, and what is in its way.
    pub fn nest_parents(&self, owner: i64, at: u64) -> Result<Vec<Value>> {
        self.nest_standings(owner, at)?
            .into_iter()
            .map(|(orien, id, standing)| {
                let block = standing.block(at);
                Ok(json!({
                    "id": id,
                    "name": orien.name,
                    "nests_done": standing.nests_done,
                    "nests_left": (MAX_NESTS - standing.nests_done).max(0),
                    "cost": nest_cost(standing.nests_done),
                    "rest_until": standing.rest_until(at),
                    "fed_days": standing.fed_days,
                    "fed_today": standing.fed_today,
                    "ready": block.is_none(),
                    "block": block.map(Block::code),
                    "why": block.map(|block| block.why(standing.fed_days)),
                    // Two-owner nests it may still have this week.
                    "twin_left": self.nest_twin_left(id, at)?,
                    // Its parts that turned out Starborn, by name: shape, eyes, mouth, ears, mark, tail.
                    "starborn": self.orien_starborn(id)?,
                }))
            })
            .collect()
    }

    /// Spots left for a new egg: house room less the Oriens living there
    /// and the eggs still waiting to hatch.
    pub fn nest_free_spots(&self, owner: i64) -> Result<i64> {
        let used = self.oriens(owner)?.len() as i64 + self.pending_eggs(owner)?;
        Ok((self.house_capacity(owner)? - used).max(0))
    }

    /// Two-owner nests `orien` may still have in the week up to `at`.
    pub fn nest_twin_left(&self, orien: i64, at: u64) -> Result<i64> {
        let had: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM nest_requests
             WHERE status = 'accepted' AND answered > ?2 AND (from_orien = ?1 OR to_orien = ?1)",
            params![orien, at as i64 - 7 * DAY as i64],
            |r| r.get(0),
        )?;
        Ok((WEEKLY_PUBLIC_NESTS - had).max(0))
    }

    /// Requests `owner` may still send in the day up to `at`.
    pub fn nest_requests_left(&self, owner: i64, at: u64) -> Result<i64> {
        let sent: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM nest_requests WHERE from_owner = ?1 AND created > ?2",
            params![owner, at as i64 - DAY as i64],
            |r| r.get(0),
        )?;
        Ok((DAILY_REQUESTS - sent).max(0))
    }

    /// One of `owner`'s Oriens as a parent at `at`, or why it can't be one.
    /// A nest between two people also counts the week's two-owner nests.
    fn check_parent(&self, owner: i64, orien_id: i64, whose: Whose, at: u64) -> Result<Parent> {
        if whose != Whose::Theirs {
            ensure!(self.pet(owner)?.is_some(), "Adopt an Orien first.");
        }
        let found = self.nest_standings(owner, at)?.into_iter().find(|(_, id, _)| *id == orien_id);
        let Some((orien, _, standing)) = found else {
            bail!("{}", if whose == Whose::Theirs { NOT_THEIRS } else { NOT_YOURS });
        };
        if let Some(block) = standing.block(at) {
            bail!("{}", block.refusal_for(whose));
        }
        if whose != Whose::Own {
            ensure!(self.nest_twin_left(orien_id, at)? > 0, "{}", if whose == Whose::Theirs { WEEK_THEIRS } else { WEEK_YOURS });
        }
        let genes = self.orien_genes(orien_id, orien.seed)?;
        let cost = nest_cost(standing.nests_done).context("This Orien has completed all 5 nests for life.")?;
        Ok(Parent { genes, nests_done: standing.nests_done, cost })
    }

    /// Why `owner` couldn't pay `rays` whole Rays now, if they couldn't.
    fn nest_cant_pay(&self, owner: i64, rays: i64) -> Result<Option<String>> {
        if self.shop_free(owner)? {
            return Ok(None);
        }
        if let Some(reason) = self.rays_why_not(owner)? {
            return Ok(Some(format!("You can't use Rays right now: {reason}.")));
        }
        let have = self.shop_balance(owner)?.max(0) / RAY;
        Ok((have < rays).then(|| format!("Not enough ready Rays. You need {rays} Rays to nest.")))
    }

    /// Takes `rays_cost` whole Rays from `owner`, all or nothing. Call it
    /// inside the transaction that makes what they pay for.
    fn charge_rays(&self, owner: i64, rays_cost: i64, kind: &str, at: u64) -> Result<()> {
        if self.shop_free(owner)? {
            return Ok(());
        }
        if let Some(reason) = self.nest_cant_pay(owner, rays_cost)? {
            bail!("{reason}");
        }
        let cost = rays_cost * RAY;
        let taken = self.db.execute(
            "UPDATE rays_balances SET carry = carry - ?2 WHERE account = ?1 AND carry >= ?2",
            params![owner, cost],
        )?;
        ensure!(taken == 1, "Not enough ready Rays. You need {rays_cost} Rays to nest.");
        self.db.execute(
            "INSERT INTO pet_rays (account, kind, meals, rays, at) VALUES (?1, ?2, 0, ?3, ?4)",
            params![owner, kind, cost, at as i64],
        )?;
        Ok(())
    }

    /// One more nest for a parent, and its rest starts.
    fn nested(&self, orien: i64, nests_done: i64, at: u64) -> Result<()> {
        let changed = self
            .db
            .execute("UPDATE pet_genes SET nests_done = ?2, last_nest = ?3 WHERE account = ?1 AND nests_done = ?4", params![orien, nests_done + 1, at as i64, nests_done])?;
        ensure!(changed == 1, "That Orien just nested. Try again.");
        Ok(())
    }

    /// Requests still waiting that can no longer happen, as one of their
    /// Oriens has just nested and now rests longer than a request lasts.
    fn nest_close_waiting(&self, oriens: [i64; 2], keep: i64) -> Result<()> {
        self.db.execute(
            "UPDATE nest_requests SET status = 'expired'
             WHERE status = 'pending' AND id != ?3 AND (from_orien IN (?1, ?2) OR to_orien IN (?1, ?2))",
            params![oriens[0], oriens[1], keep],
        )?;
        Ok(())
    }

    /// Lays the egg with what it inherited. Its seed is any seed for now:
    /// the one that draws what it inherited takes a search too long to hold
    /// the store for, so `settle` finds it once the nest is made, and
    /// hatching makes sure of it.
    fn create_egg(&self, owner: i64, parent_a: i64, ga: &Genes, parent_b: i64, gb: &Genes, at: u64) -> Result<i64> {
        let child = inherit(ga, parent_a, gb, parent_b)?;
        let seed = i64::from(u32::from_le_bytes(random::<4>()?));
        self.db.execute(
            "INSERT INTO pet_eggs (owner, seed, genes, parent_a, parent_b, created, hatch_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![owner, seed, serde_json::to_string(&child)?, parent_a, parent_b, at as i64, at as i64 + HATCH_SECONDS],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    /// Of these eggs, those still waiting whose seed doesn't draw what
    /// they inherited: (egg, its seed, its genes as kept). With an owner,
    /// only theirs.
    fn eggs_unsettled(&self, eggs: &[i64], owner: Option<i64>) -> Result<Vec<(i64, i64, String)>> {
        let mut waiting = Vec::new();
        for egg in eggs {
            let row: Option<(i64, String)> = self
                .db
                .query_row(
                    "SELECT seed, genes FROM pet_eggs WHERE id = ?1 AND hatched IS NULL AND (?2 IS NULL OR owner = ?2)",
                    params![egg, owner],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((seed, raw)) = row else { continue };
            if serde_json::from_str::<Genes>(&raw).is_ok_and(|genes| !drawn_as(seed, &genes)) {
                waiting.push((*egg, seed, raw));
            }
        }
        Ok(waiting)
    }

    /// Gives a waiting egg the seed found for it and the genes that go
    /// with it, if the egg is still as it was when the search began and
    /// the seed draws what the genes show. Whether it took them.
    fn egg_settle(&self, egg: i64, was_seed: i64, was_genes: &str, seed: i64, genes: &Genes) -> Result<bool> {
        if !drawn_as(seed, genes) {
            return Ok(false);
        }
        let changed = self.db.execute(
            "UPDATE pet_eggs SET seed = ?4, genes = ?5 WHERE id = ?1 AND hatched IS NULL AND seed = ?2 AND genes = ?3",
            params![egg, was_seed, was_genes, seed, serde_json::to_string(genes)?],
        )?;
        Ok(changed == 1)
    }

    /// The parts of one of someone's Oriens that are Starborn, by name.
    /// One that never came from a nest has none.
    pub fn orien_starborn(&self, account: i64) -> Result<Vec<&'static str>> {
        let raw: Option<String> = self.db.query_row("SELECT genes FROM pet_genes WHERE account = ?1", [account], |r| r.get(0)).optional()?;
        Ok(raw.and_then(|raw| serde_json::from_str::<Genes>(&raw).ok()).map(|genes| starborn(&genes)).unwrap_or_default())
    }

    /// Nest two of `owner`'s own Oriens to create one egg that hatches in 24 h.
    /// The Rays, both parents' counts and the egg change together or not at all.
    pub fn nest_own(&self, owner: i64, a: i64, b: i64, at: u64) -> Result<i64> {
        ensure!(a != b, "Pick two different Oriens to nest.");
        ensure!(self.free_spot(owner)?, "No free house spot. Buy an extra house to nest.");
        let pa = self.check_parent(owner, a, Whose::Own, at)?;
        let pb = self.check_parent(owner, b, Whose::Own, at)?;
        ensure!(!family(a, &pa.genes, b, &pb.genes), "Oriens in the same family cannot nest together.");
        let tx = self.db.unchecked_transaction()?;
        self.charge_rays(owner, pa.cost + pb.cost, "nest", at)?;
        self.nested(a, pa.nests_done, at)?;
        self.nested(b, pb.nests_done, at)?;
        let egg_id = self.create_egg(owner, a, &pa.genes, b, &pb.genes, at)?;
        self.nest_close_waiting([a, b], 0)?;
        tx.commit()?;
        Ok(egg_id)
    }

    /// List `owner`'s unhatched eggs.
    pub fn nest_eggs(&self, owner: i64, at: u64) -> Result<Vec<Value>> {
        let mut q = self.db.prepare_cached(
            "SELECT e.id, e.seed, e.parent_a, e.parent_b, e.created, e.hatch_at, pa.name, pb.name
             FROM pet_eggs e
             LEFT JOIN accounts pa ON pa.id = e.parent_a
             LEFT JOIN accounts pb ON pb.id = e.parent_b
             WHERE e.owner = ?1 AND e.hatched IS NULL ORDER BY e.id",
        )?;
        let rows = q.query_map([owner], |r| {
            let hatch_at: i64 = r.get(5)?;
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "seed": r.get::<_, i64>(1)?,
                "parent_a": r.get::<_, i64>(2)?,
                "parent_b": r.get::<_, i64>(3)?,
                "parent_a_name": r.get::<_, Option<String>>(6)?,
                "parent_b_name": r.get::<_, Option<String>>(7)?,
                "created": r.get::<_, i64>(4)?,
                "hatch_at": hatch_at,
                "ready": at as i64 >= hatch_at,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A name nobody has for an Orien that hatches from a nest: one of the
    /// short friendly ones, two together when those are taken, and a
    /// number after it when those are too.
    fn baby_name(&self) -> Result<String> {
        let pick = || -> Result<&'static str> { Ok(BABY_NAMES[u16::from_le_bytes(random::<2>()?) as usize % BABY_NAMES.len()]) };
        for attempt in 0..40 {
            let name = match attempt {
                ..8 => pick()?.to_string(),
                8..24 => format!("{}{}", pick()?, pick()?),
                _ => format!("{}{}", pick()?, u16::from_le_bytes(random::<2>()?) % 9000 + 1000),
            };
            if let Ok(name) = self.new_name(&name, None) {
                return Ok(name);
            }
        }
        self.new_name(&format!("Egg{}", hex::encode(random::<6>()?)), None)
    }

    /// Validates that `owner` can hatch `egg_id` at `at` with optional `name`,
    /// without mutating anything or running a seed search.
    fn check_hatch(&self, owner: i64, egg_id: i64, name: Option<&str>, at: u64) -> Result<(i64, String, crate::pets::Pet, Option<String>)> {
        let row: Option<(i64, String, i64)> = self
            .db
            .query_row(
                "SELECT seed, genes, hatch_at FROM pet_eggs WHERE id = ?1 AND owner = ?2 AND hatched IS NULL",
                params![egg_id, owner],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let (seed, genes_raw, hatch_at) = row.context("No such egg waiting to hatch.")?;
        ensure!(at as i64 >= hatch_at, "This egg isn't ready to hatch yet.");
        // The house keeps its time zone and pantry on the Orien in Messages.
        let pet = self.pet(owner)?.context("Adopt an Orien first, then hatch this egg.")?;
        ensure!((self.oriens(owner)?.len() as i64) < self.house_capacity(owner)?, "No free house spot.");
        let chosen = match name.map(|name| name.trim().trim_start_matches('@')).filter(|name| !name.is_empty()) {
            Some(chosen) => Some(self.new_name(chosen, None)?),
            None => None,
        };
        Ok((seed, genes_raw, pet, chosen))
    }

    /// Hatches a ready nested egg into a free house spot, once. It takes
    /// the name its owner gives it, as any Orien does, or a friendly one
    /// nobody has when they give none. Gives its account and its name.
    pub fn hatch_egg(&self, owner: i64, egg_id: i64, name: Option<&str>, at: u64) -> Result<(i64, String)> {
        let (seed, genes_raw, pet, chosen) = self.check_hatch(owner, egg_id, name, at)?;
        // An egg nothing found a seed for yet: one from before eggs were
        // given the seed that draws what they inherited, or one whose
        // search never finished. The long search is `settle`'s, with the
        // store unlocked; here, holding it, only a short one.
        let mut genes: Genes = serde_json::from_str(&genes_raw)?;
        let (seed, genes_raw) = if drawn_as(seed, &genes) {
            (seed, genes_raw)
        } else {
            let (seed, found) = settled(&genes, LOCKED_STEPS)?;
            genes = found;
            (seed, serde_json::to_string(&genes)?)
        };
        let name = match chosen {
            Some(chosen) => chosen,
            None => self.baby_name()?,
        };
        let (_, traits, likes) = super::house::hatchling()?;
        let tx = self.db.unchecked_transaction()?;
        // Its own account, as naming gives any Orien (pet_name).
        self.db.execute(
            "INSERT INTO accounts (name, handle, email, bio, created, messages_from) VALUES (?1, ?2, NULL, ?3, ?4, 'nobody')",
            params![name, hex::encode(random::<16>()?), "An Orien, hatched in Orien Wallet.", at as i64],
        )?;
        let account = self.db.last_insert_rowid();
        self.db.execute(
            "INSERT INTO pet_home (owner, account, seed, traits, likes, hatched, fed_days, fed_day, fed_at, noted_day, moved)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?6, ?7, ?6)",
            params![owner, account, seed, traits, likes, at as i64, local_day(at, pet.tz)],
        )?;
        self.db.execute(
            "INSERT INTO pet_genes (account, genes, parent_a, parent_b) VALUES (?1, ?2, ?3, ?4)",
            params![account, genes_raw, genes.parent_a, genes.parent_b],
        )?;
        let hatched = self.db.execute("UPDATE pet_eggs SET hatched = ?2 WHERE id = ?1 AND hatched IS NULL", params![egg_id, at as i64])?;
        ensure!(hatched == 1, "No such egg waiting to hatch.");
        tx.commit()?;
        Ok((account, name))
    }

    /// Why `asker` may not ask `owner` for a nest at all: a word for it
    /// and the same in plain words. Someone who blocked them, or was
    /// blocked or suspended, reads as taking no requests.
    fn nest_closed(&self, asker: i64, owner: i64) -> Result<Option<(&'static str, &'static str)>> {
        if asker == owner {
            return Ok(Some(("self", ASK_SELF)));
        }
        let nobody = Some(("nobody", ASK_NOBODY));
        if self.is_suspended(owner)? || self.blocked_either(asker, owner)? {
            return Ok(nobody);
        }
        Ok(match self.nest_setting(owner)?.as_str() {
            "nobody" => nobody,
            "following" => {
                let follows: bool = self
                    .db
                    .query_row("SELECT COUNT(*) > 0 FROM follows WHERE follower = ?1 AND followed = ?2", params![owner, asker], |r| r.get(0))?;
                (!follows).then_some(("following", ASK_FOLLOWING))
            }
            _ => None,
        })
    }

    /// The person a nest request can go to by `name`: a player's own name,
    /// or the name of one of their Oriens.
    fn nest_player(&self, name: &str) -> Result<i64> {
        let found = self.account_by_name(name.trim().trim_start_matches('@'))?.context("No player by that name.")?;
        if let Some(pet) = self.pet_of_account(found)? {
            return Ok(pet.owner);
        }
        if let Some((owner, _, _)) = self.pet_home_of_account(found)? {
            return Ok(owner);
        }
        ensure!(self.room_bot_id()? != Some(found), "No player by that name.");
        Ok(found)
    }

    /// The player called `name` as someone `asker` could nest with:
    /// whether they take requests from them, and each of their Oriens
    /// with what, if anything, keeps it from a nest between two people.
    /// With `from_orien`, one of the asker's own, also whether each is
    /// its family or has already been asked for it.
    pub fn nest_partner(&self, asker: i64, name: &str, from_orien: Option<i64>, at: u64) -> Result<Value> {
        let owner = self.nest_player(name)?;
        let account = self.account(owner)?.context("No player by that name.")?;
        let who = json!({ "id": owner, "name": account.name, "picture": account.picture });
        let requests_left = self.nest_requests_left(asker, at)?;
        if let Some((reason, why)) = self.nest_closed(asker, owner)? {
            return Ok(json!({ "owner": who, "allowed": false, "reason": reason, "why": why, "oriens": [], "requests_left": requests_left }));
        }
        let mine = match from_orien {
            Some(id) => self.oriens(asker)?.into_iter().find(|o| o.account == Some(id)).map(|o| self.orien_genes(id, o.seed)).transpose()?.map(|g| (id, g)),
            None => None,
        };
        let mut oriens = Vec::new();
        for (orien, id, standing) in self.nest_standings(owner, at)? {
            let block = standing.block(at);
            let week = block.is_none() && self.nest_twin_left(id, at)? == 0;
            let related = match &mine {
                Some((from, genes)) => family(*from, genes, id, &self.orien_genes(id, orien.seed)?),
                None => false,
            };
            let asked: bool = self.db.query_row(
                "SELECT COUNT(*) > 0 FROM nest_requests
                 WHERE from_owner = ?1 AND to_orien = ?2 AND status = 'pending' AND expires > ?3 AND (?4 IS NULL OR from_orien = ?4)",
                params![asker, id, at as i64, from_orien],
                |r| r.get(0),
            )?;
            oriens.push(json!({
                "id": id,
                "name": orien.name,
                "seed": orien.seed,
                "stage": crate::pets::stage(standing.fed_days).0,
                "evo": self.pet_evo(id).unwrap_or(0),
                "outfit": self.orien_outfit(owner, &orien).unwrap_or(Value::Null),
                "ready": block.is_none() && !week,
                "block": if week { Some("week") } else { block.map(Block::code) },
                "why": if week { Some("Has had its 2 twin nests this week".to_string()) } else { block.map(|block| block.why(standing.fed_days)) },
                "fed_days": standing.fed_days,
                "family": related,
                "asked": asked,
            }));
        }
        let none = oriens.is_empty();
        Ok(json!({
            "owner": who,
            "allowed": true,
            "reason": none.then_some("no_oriens"),
            "why": none.then_some("That player has no named Oriens yet."),
            "oriens": oriens,
            "requests_left": requests_left,
        }))
    }

    /// Sends a twin-egg nest request to another player's Orien. Nothing is
    /// paid until they accept; what would stop the asker then stops it now.
    pub fn nest_request(&self, from_owner: i64, from_orien: i64, to_owner: i64, to_orien: i64, at: u64) -> Result<i64> {
        if let Some((_, why)) = self.nest_closed(from_owner, to_owner)? {
            bail!("{why}");
        }
        ensure!(self.nest_requests_left(from_owner, at)? > 0, "You've sent the maximum of 10 nest requests today.");
        let waiting: bool = self.db.query_row(
            "SELECT COUNT(*) > 0 FROM nest_requests
             WHERE from_orien = ?1 AND to_orien = ?2 AND status = 'pending' AND expires > ?3",
            params![from_orien, to_orien, at as i64],
            |r| r.get(0),
        )?;
        ensure!(!waiting, "You've already asked. Wait for their answer.");
        let asked_first: bool = self.db.query_row(
            "SELECT COUNT(*) > 0 FROM nest_requests
             WHERE from_orien = ?2 AND to_orien = ?1 AND status = 'pending' AND expires > ?3",
            params![from_orien, to_orien, at as i64],
            |r| r.get(0),
        )?;
        ensure!(!asked_first, "They've already asked you. Accept their request instead.");
        ensure!(self.free_spot(from_owner)?, "No free house spot. Buy an extra house to nest.");
        let mine = self.check_parent(from_owner, from_orien, Whose::Yours, at)?;
        let theirs = self.check_parent(to_owner, to_orien, Whose::Theirs, at)?;
        ensure!(!family(from_orien, &mine.genes, to_orien, &theirs.genes), "Oriens in the same family cannot nest together.");
        if let Some(reason) = self.nest_cant_pay(from_owner, mine.cost)? {
            bail!("{reason}");
        }
        self.db.execute(
            "INSERT INTO nest_requests (from_owner, from_orien, to_owner, to_orien, created, expires)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![from_owner, from_orien, to_owner, to_orien, at as i64, at as i64 + REQUEST_EXPIRES],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    /// Accepts a twin-egg request: each owner pays for their own Orien and
    /// gets an egg. Both payments, both eggs, both parents' counts and the
    /// request change together or not at all.
    pub fn nest_accept(&self, to_owner: i64, req_id: i64, at: u64) -> Result<(i64, i64)> {
        let row: Option<(i64, i64, i64, i64, String)> = self
            .db
            .query_row(
                "SELECT from_owner, from_orien, to_orien, expires, status FROM nest_requests WHERE id = ?1 AND to_owner = ?2",
                params![req_id, to_owner],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;
        let (from_owner, from_orien, to_orien, expires, status) = row.context("No such nest request.")?;
        ensure!(status == "pending", "This nest request is no longer pending.");
        ensure!((at as i64) < expires, "This nest request has expired.");
        ensure!(
            !self.blocked_either(from_owner, to_owner)? && !self.is_suspended(from_owner)? && !self.is_suspended(to_owner)?,
            "This nest request is no longer pending."
        );
        ensure!(self.free_spot(from_owner)?, "The sender has no free house spot.");
        ensure!(self.free_spot(to_owner)?, "You have no free house spot.");
        let theirs = self.check_parent(from_owner, from_orien, Whose::Theirs, at)?;
        let mine = self.check_parent(to_owner, to_orien, Whose::Yours, at)?;
        ensure!(!family(from_orien, &theirs.genes, to_orien, &mine.genes), "Oriens in the same family cannot nest together.");
        let tx = self.db.unchecked_transaction()?;
        self.charge_rays(to_owner, mine.cost, "nest", at)?;
        // Their reason is theirs; the one accepting only learns nothing was taken.
        self.charge_rays(from_owner, theirs.cost, "nest", at)
            .map_err(|_| anyhow::anyhow!(ASKER_CANT_PAY))?;
        self.nested(from_orien, theirs.nests_done, at)?;
        self.nested(to_orien, mine.nests_done, at)?;
        let egg_a = self.create_egg(from_owner, from_orien, &theirs.genes, to_orien, &mine.genes, at)?;
        let egg_b = self.create_egg(to_owner, to_orien, &mine.genes, from_orien, &theirs.genes, at)?;
        let accepted = self.db.execute(
            "UPDATE nest_requests SET status = 'accepted', answered = ?2 WHERE id = ?1 AND status = 'pending'",
            params![req_id, at as i64],
        )?;
        ensure!(accepted == 1, "This nest request is no longer pending.");
        self.nest_close_waiting([from_orien, to_orien], req_id)?;
        tx.commit()?;
        Ok((egg_a, egg_b))
    }

    pub fn nest_decline(&self, to_owner: i64, req_id: i64, at: u64) -> Result<()> {
        let row: Option<(i64, i64, String)> = self
            .db
            .query_row(
                "SELECT from_owner, expires, status FROM nest_requests WHERE id = ?1 AND to_owner = ?2",
                params![req_id, to_owner],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let (from_owner, expires, status) = row.context("No pending nest request found.")?;
        ensure!(status == "pending", "No pending nest request found.");
        ensure!(expires > at as i64, "This nest request has expired.");
        ensure!(!self.blocked_either(from_owner, to_owner)? && !self.is_suspended(from_owner)?, "No pending nest request found.");
        let changed = self.db.execute(
            "UPDATE nest_requests SET status = 'declined' WHERE id = ?1 AND to_owner = ?2 AND status = 'pending'",
            params![req_id, to_owner],
        )?;
        ensure!(changed == 1, "No pending nest request found.");
        Ok(())
    }

    /// Takes back a request `from_owner` sent that nobody has answered.
    pub fn nest_cancel(&self, from_owner: i64, req_id: i64) -> Result<()> {
        let changed = self.db.execute(
            "UPDATE nest_requests SET status = 'cancelled' WHERE id = ?1 AND from_owner = ?2 AND status = 'pending'",
            params![req_id, from_owner],
        )?;
        ensure!(changed == 1, "No pending nest request found.");
        Ok(())
    }

    /// Who a nest request is between, for telling them about it: the one
    /// who asked and the one asked, and the names of both and of their Oriens.
    fn nest_people(&self, request: i64) -> Result<Option<NestPeople>> {
        Ok(self
            .db
            .query_row(
                "SELECT r.from_owner, r.to_owner, fo.name, fp.name, tw.name, tp.name
                 FROM nest_requests r
                 LEFT JOIN accounts fo ON fo.id = r.from_owner
                 LEFT JOIN accounts fp ON fp.id = r.from_orien
                 LEFT JOIN accounts tw ON tw.id = r.to_owner
                 LEFT JOIN accounts tp ON tp.id = r.to_orien
                 WHERE r.id = ?1",
                [request],
                |r| {
                    let name = |at: usize| Ok::<_, rusqlite::Error>(r.get::<_, Option<String>>(at)?.unwrap_or_default());
                    Ok(NestPeople { asker: r.get(0)?, asked: r.get(1)?, asker_name: name(2)?, asker_orien: name(3)?, asked_name: name(4)?, asked_orien: name(5)? })
                },
            )
            .optional()?)
    }

    pub fn nest_requests_view(&self, owner: i64, at: u64) -> Result<Value> {
        // Owners and Oriens are both accounts, so each has its name there.
        let mut q = self.db.prepare_cached(
            "SELECT r.id, r.from_owner, r.from_orien, r.to_owner, r.to_orien, r.status, r.created, r.expires,
                    fo.name, fp.name, tw.name, tp.name
             FROM nest_requests r
             LEFT JOIN accounts fo ON fo.id = r.from_owner
             LEFT JOIN accounts fp ON fp.id = r.from_orien
             LEFT JOIN accounts tw ON tw.id = r.to_owner
             LEFT JOIN accounts tp ON tp.id = r.to_orien
             WHERE (r.to_owner = ?1 OR r.from_owner = ?1) AND r.status = 'pending' AND r.expires > ?2
               -- Someone blocked since is gone for the other, their request with them.
               AND NOT EXISTS (SELECT 1 FROM blocks b WHERE (b.blocker = r.from_owner AND b.blocked = r.to_owner)
                                                          OR (b.blocker = r.to_owner AND b.blocked = r.from_owner))
             ORDER BY r.id DESC LIMIT 30",
        )?;
        let rows = q.query_map(params![owner, at as i64], |r| {
            let from_owner: i64 = r.get(1)?;
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "direction": if from_owner == owner { "sent" } else { "received" },
                "from_owner": from_owner,
                "from_orien": r.get::<_, i64>(2)?,
                "to_owner": r.get::<_, i64>(3)?,
                "to_orien": r.get::<_, i64>(4)?,
                "from_name": r.get::<_, Option<String>>(8)?,
                "from_orien_name": r.get::<_, Option<String>>(9)?,
                "to_name": r.get::<_, Option<String>>(10)?,
                "to_orien_name": r.get::<_, Option<String>>(11)?,
                "status": r.get::<_, String>(5)?,
                "created": r.get::<_, i64>(6)?,
                "expires": r.get::<_, i64>(7)?,
            }))
        })?;
        Ok(json!(rows.collect::<rusqlite::Result<Vec<_>>>()?))
    }
}

/// The two people of a nest request and what they and their Oriens are called.
struct NestPeople {
    asker: i64,
    asked: i64,
    asker_name: String,
    asker_orien: String,
    asked_name: String,
    asked_orien: String,
}

/// What a phone is told about a nest request.
#[derive(Clone, Copy)]
enum Told {
    Asked,
    Accepted,
    Declined,
}

/// Tells the phones of the person a nest request now waits on, as the
/// Market tells phones about a tip or a mention: the one asked when it is
/// sent, the one who asked when it is answered. Nothing is told when the
/// request can't be read; the request itself is on the Nesting page.
fn tell(app: &App, request: i64, told: Told) {
    let people = app.store().nest_people(request);
    let Ok(Some(p)) = people else { return };
    let (account, body) = match told {
        Told::Asked => (p.asked, format!("{} asked to nest their Orien {} with your {}", p.asker_name, p.asker_orien, p.asked_orien)),
        Told::Accepted => (p.asker, format!("{} said yes: {} and {} nested. Your egg hatches in a day.", p.asked_name, p.asker_orien, p.asked_orien)),
        Told::Declined => (p.asker, format!("{} said no to nesting {} with {}", p.asked_name, p.asker_orien, p.asked_orien)),
    };
    app.tell(crate::push::Event { account, address: None, body, kind: "community", open: json!({ "nest": request }) });
}

/// Finds each of these eggs the seed that draws what it inherited, with
/// the store unlocked while it looks: the search can try millions of
/// seeds, and every request to the Market waits for the store. An egg it
/// can't settle waits as it is, and hatching tries again.
async fn settle(app: &Arc<App>, eggs: &[i64], owner: Option<i64>) {
    let waiting = app.store().eggs_unsettled(eggs, owner);
    let waiting = match waiting {
        Ok(waiting) => waiting,
        Err(error) => return eprintln!("nesting: couldn't read the eggs to settle: {error:#}"),
    };
    for (egg, was_seed, was_genes) in waiting {
        let Ok(genes) = serde_json::from_str::<Genes>(&was_genes) else { continue };
        let found = tokio::task::spawn_blocking(move || settled(&genes, SEARCH_STEPS)).await;
        let Ok(Ok((seed, genes))) = found else {
            eprintln!("nesting: the seed search for egg {egg} didn't finish");
            continue;
        };
        let taken = app.store().egg_settle(egg, was_seed, &was_genes, seed, &genes);
        if let Err(error) = taken {
            eprintln!("nesting: couldn't settle egg {egg}: {error:#}");
        }
    }
}

#[derive(Deserialize)]
struct OwnNest { a: i64, b: i64 }
#[derive(Deserialize)]
struct ReqNest { from_orien: i64, to_owner: i64, to_orien: i64 }
#[derive(Deserialize)]
struct SettingBody { setting: String }
#[derive(Deserialize)]
struct PartnerBody {
    name: String,
    #[serde(default)]
    from_orien: Option<i64>,
}
/// What hatching may say: the name the owner gives the new Orien.
#[derive(Deserialize, Default)]
struct HatchBody {
    #[serde(default)]
    name: Option<String>,
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/pets/nest", get(info).post(own))
        .route("/api/market/pets/nest/partner", post(partner))
        .route("/api/market/pets/nest/request", post(request))
        .route("/api/market/pets/nest/requests/{id}/accept", post(accept))
        .route("/api/market/pets/nest/requests/{id}/decline", post(decline))
        .route("/api/market/pets/nest/requests/{id}/cancel", post(cancel))
        .route("/api/market/pets/nest/setting", post(setting))
        .route("/api/market/pets/eggs/{id}/hatch", post(hatch))
}

async fn info(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    let store = app.store();
    let t = now();
    // Nesting is free for the accounts the shop is free for.
    let free = store.shop_free(owner)?;
    Ok(axum::Json(json!({
        "eggs": store.nest_eggs(owner, t)?,
        "requests": store.nest_requests_view(owner, t)?,
        "setting": store.nest_setting(owner)?,
        "houses": {
            "count": store.house_count(owner)?,
            "max": crate::pets::house::MAX_HOUSES,
            "size": store.house_capacity(owner)?,
            "used": store.oriens(owner)?.len(),
            "price": store.house_price(owner)?,
        },
        "costs": NEST_COSTS,
        "per_house": HOUSE,
        // Each of the owner's Oriens: whether it can nest now, and its next nest's cost.
        "parents": store.nest_parents(owner, t)?,
        "free_spots": store.nest_free_spots(owner)?,
        // Whole Rays ready to spend, and anything that stops them being spent at all.
        "rays": store.shop_balance(owner)? / RAY,
        "free": free,
        "pay_blocked": if free { None } else { store.rays_why_not(owner)? },
        "max_nests": MAX_NESTS,
        "min_fed_days": MIN_FED_DAYS,
        "rest_seconds": REST_SECONDS,
        "hatch_seconds": HATCH_SECONDS,
        // Requests to other players they may still send today, of how many.
        "requests_left": store.nest_requests_left(owner, t)?,
        "daily_requests": DAILY_REQUESTS,
        "weekly_twin_nests": WEEKLY_PUBLIC_NESTS,
    })).into_response())
}

use axum::response::IntoResponse;

async fn own(State(app): State<Arc<App>>, headers: HeaderMap, Json(body): Json<OwnNest>) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    let egg = app.store().nest_own(owner, body.a, body.b, now()).map_err(refused)?;
    settle(&app, &[egg], None).await;
    Ok(Json(json!({ "egg": egg })).into_response())
}

/// Another player and their Oriens, for someone about to ask them.
async fn partner(State(app): State<Arc<App>>, headers: HeaderMap, Json(body): Json<PartnerBody>) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    let found = app.store().nest_partner(owner, &body.name, body.from_orien, now()).map_err(refused)?;
    Ok(Json(found).into_response())
}

async fn request(State(app): State<Arc<App>>, headers: HeaderMap, Json(body): Json<ReqNest>) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    let id = app.store().nest_request(owner, body.from_orien, body.to_owner, body.to_orien, now()).map_err(refused)?;
    tell(&app, id, Told::Asked);
    Ok(Json(json!({ "id": id })).into_response())
}

async fn accept(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    let (egg_a, egg_b) = app.store().nest_accept(owner, id, now()).map_err(refused)?;
    tell(&app, id, Told::Accepted);
    settle(&app, &[egg_a, egg_b], None).await;
    Ok(Json(json!({ "egg_a": egg_a, "egg_b": egg_b })).into_response())
}

async fn decline(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    app.store().nest_decline(owner, id, now()).map_err(refused)?;
    tell(&app, id, Told::Declined);
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn cancel(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    app.store().nest_cancel(owner, id).map_err(refused)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn setting(State(app): State<Arc<App>>, headers: HeaderMap, Json(body): Json<SettingBody>) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    app.store().set_nest_setting(owner, &body.setting).map_err(refused)?;
    Ok(Json(json!({ "setting": body.setting })).into_response())
}

/// The body is optional: an app that names nothing sends none, or `{}`.
async fn hatch(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, body: axum::body::Bytes) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    let body: HatchBody = if body.iter().all(|b| b.is_ascii_whitespace()) {
        HatchBody::default()
    } else {
        serde_json::from_slice(&body).map_err(|_| Failure::Refused("Invalid request body.".into()))?
    };
    app.store().check_hatch(owner, id, body.name.as_deref(), now()).map_err(refused)?;
    // An egg whose seed doesn't draw what it inherited yet gets it now.
    settle(&app, &[id], Some(owner)).await;
    let store = app.store();
    let (account, name) = store.hatch_egg(owner, id, body.name.as_deref(), now()).map_err(refused)?;
    // The parts that turned out Starborn, by name; none most of the time.
    let starborn = store.orien_starborn(account)?;
    Ok(Json(json!({ "account": account, "name": name, "starborn": starborn })).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pets::tests::{give_rays, hatched};

    const TZ: i64 = 300;
    const DAYS: u64 = DAY;

    /// Makes every Orien `owner` has Local level and fed on the day of `at`.
    fn grow(store: &Store, owner: i64, at: u64) {
        let tz = store.pet(owner).unwrap().unwrap().tz;
        let day = local_day(at, tz);
        store.db.execute("UPDATE pets SET fed_days = MAX(fed_days, 7), fed_day = ?2 WHERE owner = ?1", params![owner, day]).unwrap();
        store.db.execute("UPDATE pet_home SET fed_days = MAX(fed_days, 7), fed_day = ?2 WHERE owner = ?1", params![owner, day]).unwrap();
    }

    /// Someone with one named Orien that can nest at the time given back.
    fn one(store: &Store, name: &str) -> (i64, i64, u64) {
        let owner = hatched(store, name);
        let pet = store.pet(owner).unwrap().unwrap();
        let t = pet.hatched as u64 + 100;
        grow(store, owner, t);
        (owner, pet.account.unwrap(), t)
    }

    /// Someone with two named Oriens that can nest at the time given back,
    /// and no Rays left: (owner, the one at home, the one in Messages, when).
    fn two(store: &Store, name: &str) -> (i64, i64, i64, u64) {
        let (owner, first, t) = one(store, name);
        give_rays(store, owner, 50);
        store.pet_rays(owner, "adopt", 0, TZ, t).unwrap();
        store.pet_name(owner, &format!("{name}_two"), t).unwrap();
        let second = store.pet(owner).unwrap().unwrap().account.unwrap();
        grow(store, owner, t);
        assert_eq!(store.shop_balance(owner).unwrap(), 0);
        (owner, first, second, t)
    }

    fn rays(store: &Store, owner: i64) -> i64 {
        store.shop_balance(owner).unwrap() / RAY
    }

    fn nests(store: &Store, orien: i64) -> i64 {
        store.orien_nest_stats(orien).unwrap().0
    }

    fn eggs(store: &Store, owner: i64) -> i64 {
        store.pending_eggs(owner).unwrap()
    }

    fn houses(store: &Store, owner: i64, count: i64) {
        store.db.execute("INSERT INTO pet_houses (owner, count, updated) VALUES (?1, ?2, 0) ON CONFLICT(owner) DO UPDATE SET count = ?2", params![owner, count]).unwrap();
    }

    fn refused_with(result: Result<impl std::fmt::Debug>, words: &str) {
        let said = result.unwrap_err().to_string();
        assert!(said.contains(words), "{said}");
    }

    /// What the routes do once a nest is made, and before a hatch: the
    /// long search with the store let go, then the egg takes what it found.
    fn settle_now(store: &Store, egg: i64) {
        for (egg, was_seed, was_genes) in store.eggs_unsettled(&[egg], None).unwrap() {
            let genes: Genes = serde_json::from_str(&was_genes).unwrap();
            let (seed, genes) = settled(&genes, SEARCH_STEPS).unwrap();
            assert!(store.egg_settle(egg, was_seed, &was_genes, seed, &genes).unwrap());
        }
        assert!(store.eggs_unsettled(&[egg], None).unwrap().is_empty());
    }

    /// The seed and genes an egg has now.
    fn egg_row(store: &Store, egg: i64) -> (i64, Genes) {
        let (seed, raw): (i64, String) = store.db.query_row("SELECT seed, genes FROM pet_eggs WHERE id = ?1", [egg], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        (seed, serde_json::from_str(&raw).unwrap())
    }

    /// An egg as the first version laid it: any seed, whatever it draws.
    fn old_egg(store: &Store, owner: i64, child: &Genes, at: u64) -> i64 {
        let seed = (0..).find(|seed| !drawn_as(*seed, child)).unwrap();
        store
            .db
            .execute(
                "INSERT INTO pet_eggs (owner, seed, genes, parent_a, parent_b, created, hatch_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                params![owner, seed, serde_json::to_string(child).unwrap(), child.parent_a, child.parent_b, at as i64],
            )
            .unwrap();
        store.db.last_insert_rowid()
    }

    /// How much of the look `genes` shows `seed` draws, worked out from
    /// `parts::looks`: what `Wanted::matched` must agree with.
    fn prefix(seed: i64, genes: &Genes) -> usize {
        let p = parts::looks(seed);
        [p.coat == genes.coat, p.shape == genes.shape.shown, p.eyes == genes.eyes.shown, p.mouth == genes.mouth.shown, p.ears == genes.ears.shown, p.mark == genes.mark.shown, p.tail == genes.tail.shown]
            .iter()
            .take_while(|same| **same)
            .count()
    }

    #[test]
    fn a_nest_is_paid_once_and_its_egg_hatches_once_into_a_named_orien_that_looks_as_it_inherited() {
        let store = Store::in_memory().unwrap();
        let (maya, a, b, t) = two(&store, "maya");
        // Short by one Ray: nothing is taken and nothing changes.
        give_rays(&store, maya, 59);
        refused_with(store.nest_own(maya, a, b, t), "Not enough ready Rays. You need 60 Rays to nest.");
        assert_eq!((rays(&store, maya), eggs(&store, maya), nests(&store, a), nests(&store, b)), (59, 0, 0, 0));
        give_rays(&store, maya, 41);
        let egg = store.nest_own(maya, a, b, t).unwrap();
        assert_eq!((rays(&store, maya), eggs(&store, maya), nests(&store, a), nests(&store, b)), (40, 1, 1, 1));
        // A second tap takes nothing: the egg holds the last spot of three, and both parents rest.
        assert_eq!(store.nest_free_spots(maya).unwrap(), 0);
        refused_with(store.nest_own(maya, a, b, t + 1), "No free house spot");
        houses(&store, maya, 2);
        refused_with(store.nest_own(maya, a, b, t + 1), "resting after nesting");
        assert_eq!((rays(&store, maya), eggs(&store, maya), nests(&store, a)), (40, 1, 1));

        // Once its seed is found, it draws what the egg inherited, and what it inherited is as it was.
        let (_, laid) = egg_row(&store, egg);
        settle_now(&store, egg);
        let (seed, genes) = egg_row(&store, egg);
        assert!(drawn_as(seed, &genes));
        assert_eq!(genes, laid);
        assert_eq!((genes.parent_a, genes.parent_b), (Some(a), Some(b)));

        refused_with(store.hatch_egg(maya, egg, None, t + DAYS - 1), "isn't ready to hatch yet");
        let sam = hatched(&store, "sam");
        refused_with(store.hatch_egg(sam, egg, None, t + DAYS), "No such egg");
        // A name somebody has is refused, and the egg waits.
        refused_with(store.hatch_egg(maya, egg, Some("sam"), t + DAYS), "taken");
        assert_eq!(eggs(&store, maya), 1);
        let (baby, name) = store.hatch_egg(maya, egg, None, t + DAYS).unwrap();
        assert!(!name.to_lowercase().contains("orien") && (3..=20).contains(&name.len()), "{name}");
        refused_with(store.hatch_egg(maya, egg, None, t + DAYS + 1), "No such egg");
        assert_eq!((eggs(&store, maya), store.oriens(maya).unwrap().len()), (0, 3));

        // It is set up as a named Orien is: its own account nobody can message, at home, with a temperament.
        let (handle, bio, messages_from): (String, String, String) =
            store.db.query_row("SELECT handle, bio, messages_from FROM accounts WHERE id = ?1", [baby], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!((handle.len(), bio.as_str(), messages_from.as_str()), (32, "An Orien, hatched in Orien Wallet.", "nobody"));
        assert_ne!(handle, name);
        let (home_seed, traits, likes): (i64, String, String) =
            store.db.query_row("SELECT seed, traits, likes FROM pet_home WHERE owner = ?1 AND account = ?2", params![maya, baby], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!(home_seed, seed);
        let traits: Vec<String> = serde_json::from_str(&traits).unwrap();
        let likes: Vec<String> = serde_json::from_str(&likes).unwrap();
        assert!(traits.len() == 2 && traits.iter().all(|t| crate::pets::TRAITS.iter().any(|(name, _)| name == t)), "{traits:?}");
        assert!(likes.len() == 2 && likes.iter().all(|l| crate::pets::LIKES.contains(&l.as_str())), "{likes:?}");
        let home = store.pet_home_view(maya, t + DAYS).unwrap();
        assert!(home.iter().any(|h| h["id"] == baby && h["name"] == name.as_str()));
        assert_eq!(store.orien_genes(baby, seed).unwrap(), genes);

        // Family never nests: the baby with a parent, even once it has grown.
        grow(&store, maya, t + 4 * DAYS);
        give_rays(&store, maya, 500);
        refused_with(store.nest_own(maya, baby, a, t + 4 * DAYS), "same family");
        // The parents' second nest costs 45 each; its baby is the first one's sibling.
        let before = rays(&store, maya);
        let second = store.nest_own(maya, a, b, t + 4 * DAYS).unwrap();
        assert_eq!(before - rays(&store, maya), 90);
        let (sibling, given) = store.hatch_egg(maya, second, Some("@Pebble_Jr"), t + 5 * DAYS).unwrap();
        assert_eq!(given, "Pebble_Jr");
        grow(&store, maya, t + 5 * DAYS);
        refused_with(store.nest_own(maya, baby, sibling, t + 5 * DAYS), "same family");
    }

    #[test]
    fn an_egg_from_before_seeds_followed_the_genes_hatches_looking_as_it_inherited() {
        let store = Store::in_memory().unwrap();
        let (maya, a, b, t) = two(&store, "maya");
        let child = inherit(&genes_from_seed(11), a, &genes_from_seed(12), b).unwrap();
        let egg = old_egg(&store, maya, &child, t);
        // Somebody else's hatch never starts a search for it.
        let sam = hatched(&store, "sam");
        assert!(store.eggs_unsettled(&[egg], Some(sam)).unwrap().is_empty());
        assert_eq!(store.eggs_unsettled(&[egg], Some(maya)).unwrap().len(), 1);
        settle_now(&store, egg);
        let (baby, _) = store.hatch_egg(maya, egg, None, t).unwrap();
        let hatched_seed: i64 = store.db.query_row("SELECT seed FROM pet_home WHERE account = ?1", [baby], |r| r.get(0)).unwrap();
        assert!(drawn_as(hatched_seed, &child));
        assert_eq!(store.orien_genes(baby, hatched_seed).unwrap(), child);
    }

    #[test]
    fn the_quick_matcher_agrees_with_how_an_orien_is_drawn() {
        let looks: Vec<Genes> = [3i64, 77, 4242, 99_999].iter().map(|seed| genes_from_seed(*seed)).collect();
        for seed in 0..60_000i64 {
            // Its own look is drawn whole.
            assert_eq!(wanted(&genes_from_seed(seed)).matched(seed as u32), parts::DRAWN, "{seed}");
            for genes in &looks {
                assert_eq!(wanted(genes).matched(seed as u32), prefix(seed, genes), "{seed}");
            }
        }
        // Past the first thirty-two bits a seed draws as its low bits do.
        assert_eq!(parts::looks(5), parts::looks(5 + (1 << 32)));
    }

    #[test]
    fn a_seed_search_never_tries_more_seeds_than_it_may() {
        // A look no seed draws: seed 5's with a tail nothing has.
        let mut genes = genes_from_seed(5);
        genes.tail.shown = "wings".into();
        let want = wanted(&genes);
        // From seed 5 itself the best is there at once, and the search still stops where it must,
        // wrapping round the end of the seeds on its way.
        for (start, steps) in [(5u32, LOCKED_STEPS), (5, 1), (5, 0), (u32::MAX - 10, 1_000)] {
            WALKED.with(|walked| walked.set(0));
            let found = search(&want, start, steps);
            assert_eq!(found.walked, steps);
            assert_eq!(WALKED.with(|walked| walked.get()), u64::from(steps));
            assert!(steps == 0 || found.matched == prefix(i64::from(found.seed), &genes));
        }
        assert_eq!(search(&want, 5, LOCKED_STEPS), Found { seed: 5, matched: parts::DRAWN - 1, walked: LOCKED_STEPS });
        // A look that is there stops the search the moment it is found.
        let whole = search(&wanted(&genes_from_seed(5)), 0, LOCKED_STEPS);
        assert_eq!((whole.matched, whole.walked), (parts::DRAWN, whole.seed + 1));
        assert!(whole.seed <= 5);

        // With no whole seed, the baby gets the closest one, and its genes say what that one draws.
        WALKED.with(|walked| walked.set(0));
        let (seed, after) = settled(&genes, LOCKED_STEPS).unwrap();
        assert_eq!(WALKED.with(|walked| walked.get()), u64::from(LOCKED_STEPS));
        assert!(drawn_as(seed, &after));
        assert_eq!((after.coat, &after.shape.shown), (genes.coat, &genes.shape.shown));
        assert_ne!(after.tail.shown, "wings");
        assert!(after.tail.hidden1 != after.tail.shown && after.tail.hidden2 != after.tail.shown);
        assert_eq!((after.parent_a, after.parent_b, after.tail.starborn), (genes.parent_a, genes.parent_b, genes.tail.starborn));
    }

    #[test]
    fn genes_follow_a_seed_and_keep_what_they_hid() {
        let seed = 31;
        let drawn = parts::looks(seed);
        let mut genes = genes_from_seed(seed);
        let other = parts::EARS.iter().copied().find(|ears| *ears != drawn.ears).unwrap();
        genes.ears = PartGenes { shown: other.into(), hidden1: drawn.ears.into(), hidden2: "none".into(), starborn: true };
        let kept = genes.clone();
        follow(&mut genes, seed);
        assert!(drawn_as(seed, &genes));
        // The look it gave up is hidden where the new one was; nothing else moved.
        assert_eq!(genes.ears, PartGenes { shown: drawn.ears.into(), hidden1: other.into(), hidden2: "none".into(), starborn: true });
        assert_eq!((&genes.shape, &genes.eyes, &genes.mouth, &genes.mark, &genes.tail, genes.coat), (&kept.shape, &kept.eyes, &kept.mouth, &kept.mark, &kept.tail, kept.coat));
    }

    #[test]
    fn hatching_holds_the_store_for_a_short_search_at_most() {
        let store = Store::in_memory().unwrap();
        let (maya, a, b, t) = two(&store, "maya");
        houses(&store, maya, 2);
        // An old egg whose look no seed draws, hatched with nothing having searched for it first.
        let mut child = inherit(&genes_from_seed(11), a, &genes_from_seed(12), b).unwrap();
        child.tail.shown = "wings".into();
        for part in [&mut child.shape, &mut child.eyes, &mut child.mouth, &mut child.ears, &mut child.mark, &mut child.tail] {
            part.starborn = false;
        }
        child.mark.starborn = true;
        let egg = old_egg(&store, maya, &child, t);
        WALKED.with(|walked| walked.set(0));
        let (baby, _) = store.hatch_egg(maya, egg, None, t).unwrap();
        assert_eq!(WALKED.with(|walked| walked.get()), u64::from(LOCKED_STEPS));
        let seed: i64 = store.db.query_row("SELECT seed FROM pet_home WHERE account = ?1", [baby], |r| r.get(0)).unwrap();
        let genes = store.orien_genes(baby, seed).unwrap();
        // It hatched all the same, as close as that search got, and everyone agrees how it looks.
        assert!(drawn_as(seed, &genes));
        assert_eq!((genes.coat, &genes.shape.shown, genes.parent_a, genes.parent_b), (child.coat, &child.shape.shown, Some(a), Some(b)));
        assert_eq!(store.orien_starborn(baby).unwrap(), ["mark"]);

        // One whose seed was found first costs hatching no search at all.
        let child = inherit(&genes_from_seed(11), a, &genes_from_seed(12), b).unwrap();
        let egg = old_egg(&store, maya, &child, t);
        settle_now(&store, egg);
        WALKED.with(|walked| walked.set(0));
        store.hatch_egg(maya, egg, None, t).unwrap();
        assert_eq!(WALKED.with(|walked| walked.get()), 0);
        // And making a nest holds the store for none either.
        grow(&store, maya, t);
        give_rays(&store, maya, 100);
        store.nest_own(maya, a, b, t).unwrap();
        assert_eq!(WALKED.with(|walked| walked.get()), 0);
    }

    /// Run with `--ignored --nocapture` to see how long the searches take here.
    #[test]
    #[ignore]
    fn how_long_a_seed_search_takes() {
        use std::time::Instant;
        // The slowest look to search for: a usual coat, so nearly every seed takes two draws, and never found.
        let mut genes = (0..).map(genes_from_seed).find(|genes| genes.coat < 12).unwrap();
        genes.tail.shown = "wings".into();
        let want = wanted(&genes);
        for (name, steps) in [("holding the store", LOCKED_STEPS), ("with the store let go", SEARCH_STEPS)] {
            let began = Instant::now();
            let found = search(&want, 123_456_789, steps);
            println!("{name}: {} seeds in {:?}", found.walked, began.elapsed());
        }
        // As it was: every part of every seed drawn and compared, forty million of them, holding the store.
        let began = Instant::now();
        let hits = (0..40_000_000u32).filter(|step| drawn_as(i64::from(123_456_789u32.wrapping_add(*step)), &genes)).count();
        println!("as it was, holding the store: 40000000 seeds in {:?} ({hits} found)", began.elapsed());
        // How far a real search goes: every look found, and the longest walk.
        let mut walks: Vec<u32> = (0..200).map(|seed| search(&wanted(&genes_from_seed(seed * 7919)), 987_654_321, SEARCH_STEPS)).map(|found| { assert_eq!(found.matched, parts::DRAWN); found.walked }).collect();
        walks.sort_unstable();
        let began = Instant::now();
        let rarest = Genes { coat: 13, ..genes_from_seed(0) };
        let mut rare = rarest.clone();
        for (part, shown) in [(&mut rare.shape, "star"), (&mut rare.eyes, "cyclops"), (&mut rare.mouth, "fang"), (&mut rare.ears, "rays"), (&mut rare.mark, "freckles"), (&mut rare.tail, "ring")] {
            part.shown = shown.into();
        }
        let found = search(&wanted(&rare), 987_654_321, SEARCH_STEPS);
        println!("200 looks: median walk {} seeds, longest {}; one of the rarest: {} seeds in {:?} (found: {})", walks[100], walks[199], found.walked, began.elapsed(), found.matched == parts::DRAWN);
    }

    #[test]
    fn a_waiting_egg_keeps_its_house_spot() {
        let store = Store::in_memory().unwrap();
        let (maya, a, b, t) = two(&store, "maya");
        give_rays(&store, maya, 1000);
        // Two Oriens in a house of three: a third could be adopted.
        assert_eq!((store.egg_price(maya).unwrap(), store.egg_waits(maya).unwrap(), store.nest_free_spots(maya).unwrap()), (Some(100), false, 1));
        let egg = store.nest_own(maya, a, b, t).unwrap();
        // Now the egg has the last spot: no price, and adopting is refused with nothing taken.
        assert_eq!((store.egg_price(maya).unwrap(), store.egg_waits(maya).unwrap(), store.nest_free_spots(maya).unwrap()), (None, true, 0));
        let before = rays(&store, maya);
        refused_with(store.pet_rays(maya, "adopt", 0, TZ, t), "Your last house spot is kept for a waiting egg. Buy an extra house to adopt another Orien.");
        refused_with(store.egg_allowed(maya), "kept for a waiting egg");
        assert_eq!((rays(&store, maya), store.oriens(maya).unwrap().len()), (before, 2));
        // An extra house makes room for both.
        houses(&store, maya, 2);
        assert_eq!((store.egg_price(maya).unwrap(), store.egg_waits(maya).unwrap(), store.nest_free_spots(maya).unwrap()), (Some(100), false, 3));
        store.pet_rays(maya, "adopt", 0, TZ, t).unwrap();
        assert_eq!((store.oriens(maya).unwrap().len(), store.nest_free_spots(maya).unwrap()), (3, 2));
        store.hatch_egg(maya, egg, None, t + DAYS).unwrap();
        assert_eq!((store.oriens(maya).unwrap().len(), eggs(&store, maya), store.nest_free_spots(maya).unwrap()), (4, 0, 2));
        // Three Oriens is as many as eggs are sold for, with or without one waiting.
        assert_eq!((store.egg_price(maya).unwrap(), store.egg_waits(maya).unwrap()), (None, false));
        refused_with(store.egg_allowed(maya), "Three Oriens live in a house");
    }

    #[test]
    fn eggs_and_oriens_from_before_spots_were_kept_still_work() {
        let store = Store::in_memory().unwrap();
        // As it could go before: a third Orien adopted while an egg waited, so the egg has no spot.
        let (maya, a, b, t) = two(&store, "maya");
        give_rays(&store, maya, 1000);
        store.pet_rays(maya, "adopt", 0, TZ, t).unwrap();
        let child = inherit(&genes_from_seed(11), a, &genes_from_seed(12), b).unwrap();
        let egg = old_egg(&store, maya, &child, t);
        assert_eq!((store.oriens(maya).unwrap().len(), eggs(&store, maya), store.nest_free_spots(maya).unwrap()), (3, 1, 0));
        assert_eq!(store.nest_eggs(maya, t).unwrap().len(), 1);
        refused_with(store.hatch_egg(maya, egg, None, t), "No free house spot.");
        refused_with(store.nest_own(maya, a, b, t), "No free house spot. Buy an extra house to nest.");
        // A house later it hatches.
        houses(&store, maya, 2);
        assert_eq!(store.nest_free_spots(maya).unwrap(), 2);
        store.hatch_egg(maya, egg, None, t).unwrap();
        assert_eq!((store.oriens(maya).unwrap().len(), eggs(&store, maya)), (4, 0));

        // Someone whose Oriens are all gone can always adopt a first one, however many eggs wait:
        // without an Orien none of them can hatch.
        let zed = store.create_account("zed", "zed").unwrap().id;
        for _ in 0..3 {
            old_egg(&store, zed, &child, t);
        }
        assert_eq!((store.nest_free_spots(zed).unwrap(), store.egg_waits(zed).unwrap(), store.egg_price(zed).unwrap()), (0, false, Some(crate::pets::house::EGGS[0])));
        assert!(store.egg_allowed(zed).is_ok());
    }

    #[test]
    fn friendly_names_run_to_two_words_and_then_a_number_when_taken() {
        let store = Store::in_memory().unwrap();
        for name in BABY_NAMES {
            assert!(crate::store::username(name).is_ok() && !crate::store::reserved(name), "{name}");
            store.create_account(name, name).unwrap();
        }
        // Every single name is someone's now.
        let name = store.baby_name().unwrap();
        assert!(!BABY_NAMES.contains(&name.as_str()) && BABY_NAMES.iter().any(|known| name.starts_with(known)), "{name}");
        assert!(store.account_by_name(&name).unwrap().is_none());
    }

    #[test]
    fn every_rule_is_checked_where_the_nest_is_made() {
        let store = Store::in_memory().unwrap();
        let (maya, a, b, t) = two(&store, "maya");
        give_rays(&store, maya, 1000);
        refused_with(store.nest_own(maya, a, a, t), "two different Oriens");
        let (sam, theirs, _) = one(&store, "sam");
        refused_with(store.nest_own(maya, a, theirs, t), "isn't yours");
        refused_with(store.nest_own(sam, a, b, t), "isn't yours");
        // Not yet Local.
        store.db.execute("UPDATE pet_home SET fed_days = 6 WHERE account = ?1", [a]).unwrap();
        refused_with(store.nest_own(maya, a, b, t), "Local level (7 fed days)");
        grow(&store, maya, t);
        // Fed yesterday, not today.
        refused_with(store.nest_own(maya, a, b, t + DAYS), "fed today");
        // All five nests had.
        store.orien_genes(a, 1).unwrap();
        store.db.execute("UPDATE pet_genes SET nests_done = 5 WHERE account = ?1", [a]).unwrap();
        refused_with(store.nest_own(maya, a, b, t), "all 5 nests");
        store.db.execute("UPDATE pet_genes SET nests_done = 4 WHERE account = ?1", [a]).unwrap();
        // No spot for the egg: a third Orien fills the house.
        store.pet_rays(maya, "adopt", 0, TZ, t).unwrap();
        grow(&store, maya, t);
        refused_with(store.nest_own(maya, a, b, t), "No free house spot");
        houses(&store, maya, 2);
        let before = rays(&store, maya);
        store.nest_own(maya, a, b, t).unwrap();
        assert_eq!(before - rays(&store, maya), 150 + 30, "a fifth nest and a first");
        // Three days of rest, to the second.
        grow(&store, maya, t + 3 * DAYS);
        refused_with(store.nest_own(maya, b, a, t + 3 * DAYS - 1), "resting");
        refused_with(store.nest_own(maya, b, a, t + 3 * DAYS), "all 5 nests");
        assert_eq!((nests(&store, a), nests(&store, b), eggs(&store, maya)), (5, 1, 1));
    }

    /// Two people, each with one Orien that can nest and `have` Rays.
    fn neighbours(store: &Store, have: i64) -> ((i64, i64), (i64, i64), u64) {
        let (maya, hers, t) = one(store, "maya");
        let (sam, his, _) = one(store, "sam");
        give_rays(store, maya, have);
        give_rays(store, sam, have);
        ((maya, hers), (sam, his), t)
    }

    #[test]
    fn a_twin_nest_charges_each_owner_for_their_own_orien_and_all_of_it_happens_or_none() {
        let store = Store::in_memory().unwrap();
        let ((maya, hers), (sam, his), t) = neighbours(&store, 30);
        let asked = store.nest_request(maya, hers, sam, his, t).unwrap();
        assert_eq!((rays(&store, maya), rays(&store, sam)), (30, 30), "asking costs nothing");
        refused_with(store.nest_request(maya, hers, sam, his, t), "already asked");
        refused_with(store.nest_request(sam, his, maya, hers, t), "already asked you");
        let view = store.nest_requests_view(sam, t).unwrap();
        assert_eq!((view[0]["direction"].as_str(), view[0]["from_name"].as_str(), view[0]["to_orien_name"].as_str()), (Some("received"), Some("maya"), Some("sam_pet")));
        assert_eq!(store.nest_requests_view(maya, t).unwrap()[0]["direction"], "sent");
        // Only the one asked can accept, and only the one who asked can take it back.
        refused_with(store.nest_accept(maya, asked, t), "No such nest request");
        refused_with(store.nest_cancel(sam, asked), "No pending nest request");

        // The asker has since spent their Rays: nobody is charged, nothing is laid, and it stays open.
        store.db.execute("UPDATE rays_balances SET carry = 0 WHERE account = ?1", [maya]).unwrap();
        refused_with(store.nest_accept(sam, asked, t + 60), "can't pay for their Orien right now. Nothing was charged.");
        assert_eq!((rays(&store, sam), eggs(&store, sam), eggs(&store, maya), nests(&store, his), nests(&store, hers)), (30, 0, 0, 0, 0));
        assert_eq!(store.nest_requests_view(sam, t + 60).unwrap().as_array().unwrap().len(), 1);
        // The one accepting is short instead: the same.
        give_rays(&store, maya, 30);
        store.db.execute("UPDATE rays_balances SET carry = ?2 WHERE account = ?1", params![sam, 29 * RAY]).unwrap();
        refused_with(store.nest_accept(sam, asked, t + 60), "Not enough ready Rays. You need 30 Rays to nest.");
        assert_eq!((rays(&store, maya), rays(&store, sam), eggs(&store, sam), eggs(&store, maya)), (30, 29, 0, 0));

        give_rays(&store, sam, 1);
        let (egg_a, egg_b) = store.nest_accept(sam, asked, t + 60).unwrap();
        assert_ne!(egg_a, egg_b);
        assert_eq!((rays(&store, maya), rays(&store, sam)), (0, 0), "each paid for their own");
        assert_eq!((eggs(&store, maya), eggs(&store, sam), nests(&store, hers), nests(&store, his)), (1, 1, 1, 1));
        assert_eq!((store.nest_twin_left(hers, t + 60).unwrap(), store.nest_twin_left(his, t + 60).unwrap()), (1, 1));
        // Answered once: a second tap, a decline or a cancel find nothing waiting.
        refused_with(store.nest_accept(sam, asked, t + 61), "no longer pending");
        refused_with(store.nest_decline(sam, asked, t + 61), "No pending nest request");
        refused_with(store.nest_cancel(maya, asked), "No pending nest request");
        assert_eq!((rays(&store, maya), eggs(&store, maya), eggs(&store, sam)), (0, 1, 1));
        // Each egg is its owner's, with their own Orien first, and the two babies are family.
        let parents = |egg: i64| store.db.query_row("SELECT owner, parent_a, parent_b FROM pet_eggs WHERE id = ?1", [egg], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))).unwrap();
        assert_eq!((parents(egg_a), parents(egg_b)), ((maya, hers, his), (sam, his, hers)));
    }

    #[test]
    fn a_request_lasts_a_day_and_can_be_declined_or_taken_back() {
        let store = Store::in_memory().unwrap();
        let ((maya, hers), (sam, his), t) = neighbours(&store, 100);
        let first = store.nest_request(maya, hers, sam, his, t).unwrap();
        store.nest_decline(sam, first, t).unwrap();
        refused_with(store.nest_accept(sam, first, t), "no longer pending");
        let second = store.nest_request(maya, hers, sam, his, t).unwrap();
        store.nest_cancel(maya, second).unwrap();
        refused_with(store.nest_accept(sam, second, t), "no longer pending");
        assert!(store.nest_requests_view(sam, t).unwrap().as_array().unwrap().is_empty());
        let third = store.nest_request(maya, hers, sam, his, t).unwrap();
        grow(&store, maya, t + DAYS);
        grow(&store, sam, t + DAYS);
        refused_with(store.nest_accept(sam, third, t + DAYS), "expired");
        assert!(store.nest_requests_view(sam, t + DAYS).unwrap().as_array().unwrap().is_empty());
        assert_eq!((rays(&store, maya), rays(&store, sam), eggs(&store, maya)), (100, 100, 0));
        // Ten a day, answered or not.
        store.nest_cancel(maya, third).unwrap();
        for _ in 0..7 {
            let id = store.nest_request(maya, hers, sam, his, t + DAYS - 1).unwrap();
            store.nest_cancel(maya, id).unwrap();
        }
        assert_eq!(store.nest_requests_left(maya, t + DAYS - 1).unwrap(), 0);
        refused_with(store.nest_request(maya, hers, sam, his, t + DAYS - 1), "maximum of 10 nest requests");
        // A day after the first three, those no longer count.
        assert_eq!(store.nest_requests_left(maya, t + DAYS).unwrap(), 3);
    }

    #[test]
    fn who_can_ask_is_kept_and_what_would_stop_the_nest_stops_the_request() {
        let store = Store::in_memory().unwrap();
        let ((maya, hers), (sam, his), t) = neighbours(&store, 100);
        refused_with(store.nest_request(maya, hers, maya, hers, t), "own nesting");
        store.set_nest_setting(sam, "nobody").unwrap();
        refused_with(store.nest_request(maya, hers, sam, his, t), "isn't accepting nest requests");
        store.set_nest_setting(sam, "following").unwrap();
        refused_with(store.nest_request(maya, hers, sam, his, t), "only takes nest requests from people they follow");
        // Following them isn't being followed by them.
        store.follow(maya, sam, true).unwrap();
        refused_with(store.nest_request(maya, hers, sam, his, t), "people they follow");
        store.follow(sam, maya, true).unwrap();
        let asked = store.nest_request(maya, hers, sam, his, t).unwrap();
        // Blocked since: the request is gone for both, and can't be accepted or sent again.
        store.block_account(sam, maya, true).unwrap();
        assert!(store.nest_requests_view(maya, t).unwrap().as_array().unwrap().is_empty());
        refused_with(store.nest_accept(sam, asked, t), "no longer pending");
        store.nest_cancel(maya, asked).unwrap();
        refused_with(store.nest_request(maya, hers, sam, his, t), "isn't accepting nest requests");
        store.block_account(sam, maya, false).unwrap();
        store.set_nest_setting(sam, "anyone").unwrap();

        // Whose Orien is in the way is said the right way round.
        refused_with(store.nest_request(maya, his, sam, his, t), "isn't yours");
        refused_with(store.nest_request(maya, hers, sam, hers, t), "doesn't belong to that player");
        refused_with(store.nest_request(maya, hers, sam, his, t + DAYS), "Feed your Orien today first");
        grow(&store, maya, t + DAYS);
        refused_with(store.nest_request(maya, hers, sam, his, t + DAYS), "Their Orien hasn't been fed today");
        grow(&store, sam, t + DAYS);
        // The asker must be able to pay for their own Orien, and have a spot for the egg.
        store.db.execute("UPDATE rays_balances SET carry = ?2 WHERE account = ?1", params![maya, 29 * RAY]).unwrap();
        refused_with(store.nest_request(maya, hers, sam, his, t + DAYS), "You need 30 Rays to nest");
        give_rays(&store, maya, 500);
        store.db.execute("INSERT INTO pet_eggs (owner, seed, genes, parent_a, parent_b, created, hatch_at) VALUES (?1, 1, '{}', 1, 2, 0, 0), (?1, 2, '{}', 1, 2, 0, 0)", [maya]).unwrap();
        refused_with(store.nest_request(maya, hers, sam, his, t + DAYS), "No free house spot");
        houses(&store, maya, 2);
        let asked = store.nest_request(maya, hers, sam, his, t + DAYS).unwrap();
        // The one asked has no spot when they answer.
        store.db.execute("INSERT INTO pet_eggs (owner, seed, genes, parent_a, parent_b, created, hatch_at) VALUES (?1, 1, '{}', 1, 2, 0, 0), (?1, 2, '{}', 1, 2, 0, 0)", [sam]).unwrap();
        refused_with(store.nest_accept(sam, asked, t + DAYS), "You have no free house spot");
        assert_eq!(nests(&store, hers), 0);
    }

    #[test]
    fn an_orien_has_two_nests_with_other_players_a_week_and_a_nest_closes_what_was_waiting() {
        let store = Store::in_memory().unwrap();
        let ((maya, hers), (sam, his), t) = neighbours(&store, 1000);
        let (lee, lees, _) = one(&store, "lee");
        give_rays(&store, lee, 1000);
        for owner in [maya, sam, lee] {
            houses(&store, owner, 4);
        }
        let twin = |at: u64| {
            for owner in [maya, sam, lee] {
                grow(&store, owner, at);
            }
            let asked = store.nest_request(maya, hers, sam, his, at)?;
            store.nest_accept(sam, asked, at)
        };
        // Lee asked both of them too; the nest leaves those requests nowhere to go.
        let to_maya = store.nest_request(lee, lees, maya, hers, t).unwrap();
        store.nest_request(lee, lees, sam, his, t).unwrap();
        twin(t).unwrap();
        assert!(store.nest_requests_view(lee, t).unwrap().as_array().unwrap().is_empty());
        refused_with(store.nest_accept(maya, to_maya, t), "no longer pending");
        twin(t + 3 * DAYS).unwrap();
        assert_eq!((store.nest_twin_left(hers, t + 6 * DAYS).unwrap(), nests(&store, hers)), (0, 2));
        // Rested, but both have had their two for the week.
        refused_with(twin(t + 6 * DAYS), "Your Orien has had its 2 twin nests this week");
        refused_with(store.nest_request(lee, lees, sam, his, t + 6 * DAYS), "Their Orien has had its 2 twin nests this week");
        // With one of their own it's no matter (maya has only the one, so lee shows it).
        assert!(store.nest_parents(maya, t + 6 * DAYS).unwrap()[0]["ready"].as_bool().unwrap());
        assert_eq!(store.nest_parents(maya, t + 6 * DAYS).unwrap()[0]["twin_left"], 0);
        // A week after the first, one comes back.
        twin(t + 7 * DAYS).unwrap();
        assert_eq!(rays(&store, maya), 1000 - 30 - 45 - 70);
    }

    #[test]
    fn someone_looking_for_a_partner_sees_their_oriens_only_if_they_may_ask() {
        let store = Store::in_memory().unwrap();
        let ((maya, hers), (sam, his), t) = neighbours(&store, 100);
        refused_with(store.nest_partner(maya, "nobody_here", None, t), "No player by that name.");
        let seen = store.nest_partner(maya, "@SAM", Some(hers), t).unwrap();
        assert_eq!((seen["owner"]["id"].as_i64(), seen["owner"]["name"].as_str(), seen["allowed"].as_bool()), (Some(sam), Some("sam"), Some(true)));
        assert_eq!(seen["requests_left"], 10);
        let orien = &seen["oriens"][0];
        assert_eq!((orien["id"].as_i64(), orien["name"].as_str(), orien["stage"].as_str()), (Some(his), Some("sam_pet"), Some("Local")));
        assert_eq!((orien["ready"].as_bool(), orien["block"].as_str(), orien["family"].as_bool(), orien["asked"].as_bool()), (Some(true), None, Some(false), Some(false)));
        assert!(orien["seed"].is_i64() && orien["evo"].is_u64());
        // One of their Oriens' names finds its owner too.
        assert_eq!(store.nest_partner(maya, "sam_pet", None, t).unwrap()["owner"]["id"], sam);
        // Asked, and then it says so; not fed, and it says why.
        store.nest_request(maya, hers, sam, his, t).unwrap();
        let seen = store.nest_partner(maya, "sam", Some(hers), t).unwrap();
        assert_eq!((seen["oriens"][0]["asked"].as_bool(), seen["requests_left"].as_i64()), (Some(true), Some(9)));
        let tomorrow = store.nest_partner(maya, "sam", Some(hers), t + DAYS).unwrap();
        assert_eq!((tomorrow["oriens"][0]["ready"].as_bool(), tomorrow["oriens"][0]["block"].as_str(), tomorrow["oriens"][0]["why"].as_str()), (Some(false), Some("hungry"), Some("Feed it today first")));
        // Their setting is kept: no Oriens are shown to someone who may not ask.
        store.set_nest_setting(sam, "following").unwrap();
        let closed = store.nest_partner(maya, "sam", Some(hers), t).unwrap();
        assert_eq!((closed["allowed"].as_bool(), closed["reason"].as_str(), closed["oriens"].as_array().unwrap().len()), (Some(false), Some("following"), 0));
        assert_eq!(closed["why"], "That player only takes nest requests from people they follow.");
        store.follow(sam, maya, true).unwrap();
        assert_eq!(store.nest_partner(maya, "sam", None, t).unwrap()["allowed"], true);
        store.set_nest_setting(sam, "nobody").unwrap();
        assert_eq!(store.nest_partner(maya, "sam", None, t).unwrap()["reason"], "nobody");
        assert_eq!(store.nest_partner(maya, "maya", None, t).unwrap()["reason"], "self");
        // Someone with no Orien yet.
        let lee = store.create_account("lee", "lee").unwrap().id;
        let empty = store.nest_partner(maya, "lee", None, t).unwrap();
        assert_eq!((empty["owner"]["id"].as_i64(), empty["allowed"].as_bool(), empty["reason"].as_str()), (Some(lee), Some(true), Some("no_oriens")));
    }

    fn app(store: Store) -> Arc<App> {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).unwrap();
        let folder = crate::images::Folder::open(&std::env::temp_dir().join(format!("orien-nest-test-{}", hex::encode(random)))).unwrap();
        Arc::new(
            App::new(
                store,
                folder,
                "https://orien.network",
                true,
                crate::mail::Mailer::log_only(),
                crate::screen::Screener::refusing_for_tests("scam"),
                Arc::new(crate::wallets::Fake::default()),
                "0000000000000000000000000000000000000000000000000000000000000abc",
            )
            .unwrap()
            .with_pets_brain(crate::pets::Brain::Off),
        )
    }

    /// Asks as the wallet does: the session cookie, and JSON when there is a body.
    async fn ask(app: &Arc<App>, session: Option<&str>, method: &str, path: &str, body: Option<Value>) -> (axum::http::StatusCode, Value) {
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let mut request = axum::http::Request::builder().method(method).uri(format!("/api/market{path}"));
        if let Some(session) = session {
            request = request.header(axum::http::header::COOKIE, format!("{}={session}", crate::api::COOKIE));
        }
        let request = match body {
            Some(body) => request.header(axum::http::header::CONTENT_TYPE, "application/json").body(axum::body::Body::from(body.to_string())),
            None => request.body(axum::body::Body::empty()),
        }
        .unwrap();
        let response = crate::api::router(app.clone()).oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    /// Sends raw bytes as the request body (for testing malformed or whitespace-only JSON).
    async fn ask_raw(app: &Arc<App>, session: Option<&str>, method: &str, path: &str, body: &'static [u8]) -> (axum::http::StatusCode, Value) {
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let mut request = axum::http::Request::builder().method(method).uri(format!("/api/market{path}"));
        if let Some(session) = session {
            request = request.header(axum::http::header::COOKIE, format!("{}={session}", crate::api::COOKIE));
        }
        let request = request
            .header(axum::http::header::CONTENT_TYPE, "application/json")
            .body(axum::body::Body::from(body))
            .unwrap();
        let response = crate::api::router(app.clone()).oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    #[tokio::test]
    async fn the_wallet_nests_asks_a_neighbour_and_hatches_over_the_routes() {
        use axum::http::StatusCode;
        let store = Store::in_memory().unwrap();
        let (maya, a, b, _) = two(&store, "maya");
        let (sam, his, _) = one(&store, "sam");
        give_rays(&store, maya, 200);
        give_rays(&store, sam, 200);
        houses(&store, maya, 2);
        // The routes go by the clock.
        grow(&store, maya, now());
        grow(&store, sam, now());
        let hers = store.start_session(maya).unwrap();
        let sams = store.start_session(sam).unwrap();
        let app = app(store);
        let (maya_s, sam_s) = (Some(hers.as_str()), Some(sams.as_str()));

        assert_eq!(ask(&app, None, "GET", "/pets/nest", None).await.0, StatusCode::UNAUTHORIZED);
        assert_eq!(ask(&app, None, "POST", "/pets/nest/partner", Some(json!({ "name": "sam" }))).await.0, StatusCode::UNAUTHORIZED);
        let (status, page) = ask(&app, maya_s, "GET", "/pets/nest", None).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert_eq!((page["rays"].as_i64(), page["free_spots"].as_i64(), page["requests_left"].as_i64(), page["daily_requests"].as_i64()), (Some(200), Some(4), Some(10), Some(10)));
        let parents = page["parents"].as_array().unwrap();
        assert_eq!(parents.len(), 2);
        assert!(parents.iter().all(|p| p["ready"] == true && p["block"].is_null() && p["cost"] == 30 && p["twin_left"] == 2), "{parents:?}");
        // Adopted Oriens have no Starborn parts; the list is there all the same.
        assert!(parents.iter().all(|p| p["starborn"] == json!([])), "{parents:?}");

        // Their own two: one egg, paid once.
        let (status, made) = ask(&app, maya_s, "POST", "/pets/nest", Some(json!({ "a": a, "b": b }))).await;
        assert_eq!(status, StatusCode::OK, "{made}");
        let egg = made["egg"].as_i64().unwrap();
        // By the time the wallet hears of the egg, its seed draws what it inherited.
        let (seed, genes) = egg_row(&app.store(), egg);
        assert!(drawn_as(seed, &genes));
        let again = ask(&app, maya_s, "POST", "/pets/nest", Some(json!({ "a": a, "b": b }))).await;
        assert_eq!(again, (StatusCode::BAD_REQUEST, json!({ "error": "This Orien is resting after nesting (3 days)." })));
        let (_, page) = ask(&app, maya_s, "GET", "/pets/nest", None).await;
        assert_eq!((page["rays"].as_i64(), page["eggs"].as_array().unwrap().len(), page["parents"][0]["block"].as_str()), (Some(140), 1, Some("resting")));

        // Not ready, then ready: with no body, an empty one, or a name.
        let early = ask(&app, maya_s, "POST", &format!("/pets/eggs/{egg}/hatch"), Some(json!({}))).await;
        assert_eq!(early, (StatusCode::BAD_REQUEST, json!({ "error": "This egg isn't ready to hatch yet." })));
        app.store().db.execute("UPDATE pet_eggs SET hatch_at = 0", []).unwrap();
        let not_theirs = ask(&app, sam_s, "POST", &format!("/pets/eggs/{egg}/hatch"), None).await;
        assert_eq!(not_theirs, (StatusCode::BAD_REQUEST, json!({ "error": "No such egg waiting to hatch." })));
        let (status, baby) = ask(&app, maya_s, "POST", &format!("/pets/eggs/{egg}/hatch"), Some(json!({ "name": "Tumbleweed" }))).await;
        assert_eq!((status, baby["name"].as_str()), (StatusCode::OK, Some("Tumbleweed")), "{baby}");
        assert!(baby["account"].is_i64());
        // Its Starborn parts by name, as kept with its genes: none, most of the time.
        assert_eq!(baby["starborn"], json!(starborn(&genes)), "{baby}");
        // Nothing so far was for a phone.
        assert!(app.take_events().is_empty());
        let twice = ask(&app, maya_s, "POST", &format!("/pets/eggs/{egg}/hatch"), None).await;
        assert_eq!(twice, (StatusCode::BAD_REQUEST, json!({ "error": "No such egg waiting to hatch." })));

        // A neighbour: found by name, asked, and the asker can take it back.
        let (status, found) = ask(&app, sam_s, "POST", "/pets/nest/partner", Some(json!({ "name": "maya", "from_orien": his }))).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        assert_eq!((found["owner"]["id"].as_i64(), found["allowed"].as_bool(), found["oriens"].as_array().unwrap().len()), (Some(maya), Some(true), 3));
        let resting = found["oriens"].as_array().unwrap().iter().filter(|o| o["block"] == "resting").count();
        assert_eq!(resting, 2, "{found}");
        let unknown = ask(&app, sam_s, "POST", "/pets/nest/partner", Some(json!({ "name": "who" }))).await;
        assert_eq!(unknown, (StatusCode::BAD_REQUEST, json!({ "error": "No player by that name." })));
        let closed = ask(&app, sam_s, "POST", "/pets/nest/request", Some(json!({ "from_orien": his, "to_owner": maya, "to_orien": a }))).await;
        assert_eq!(closed, (StatusCode::BAD_REQUEST, json!({ "error": "Their Orien is resting after its last nest (3 days)." })));
        // The baby is too young; make it Local and fed to stand in.
        let baby = baby["account"].as_i64().unwrap();
        grow(&app.store(), maya, now());
        let (status, sent) = ask(&app, sam_s, "POST", "/pets/nest/request", Some(json!({ "from_orien": his, "to_owner": maya, "to_orien": baby }))).await;
        assert_eq!(status, StatusCode::OK, "{sent}");
        let id = sent["id"].as_i64().unwrap();
        // The one asked hears of it on their phone, as of a tip or a mention; a refused request told nobody.
        let told = app.take_events();
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!((told[0].account, told[0].kind, &told[0].open), (maya, "community", &json!({ "nest": id })));
        assert_eq!(told[0].body, "sam asked to nest their Orien sam_pet with your Tumbleweed");
        let (_, page) = ask(&app, maya_s, "GET", "/pets/nest", None).await;
        assert_eq!((page["requests"][0]["direction"].as_str(), page["requests"][0]["from_name"].as_str()), (Some("received"), Some("sam")));
        let not_mine = ask(&app, maya_s, "POST", &format!("/pets/nest/requests/{id}/cancel"), None).await;
        assert_eq!(not_mine, (StatusCode::BAD_REQUEST, json!({ "error": "No pending nest request found." })));
        assert_eq!(ask(&app, sam_s, "POST", &format!("/pets/nest/requests/{id}/cancel"), None).await, (StatusCode::OK, json!({ "ok": true })));
        let gone = ask(&app, maya_s, "POST", &format!("/pets/nest/requests/{id}/accept"), None).await;
        assert_eq!(gone, (StatusCode::BAD_REQUEST, json!({ "error": "This nest request is no longer pending." })));
        // Taking a request back, and failing to answer one, tell no phone.
        assert!(app.take_events().is_empty());

        // Asked again and accepted: an egg each, each paying for their own.
        let (_, sent) = ask(&app, sam_s, "POST", "/pets/nest/request", Some(json!({ "from_orien": his, "to_owner": maya, "to_orien": baby }))).await;
        let id = sent["id"].as_i64().unwrap();
        let (status, eggs) = ask(&app, maya_s, "POST", &format!("/pets/nest/requests/{id}/accept"), Some(json!({}))).await;
        assert_eq!(status, StatusCode::OK, "{eggs}");
        assert!(eggs["egg_a"].is_i64() && eggs["egg_b"].is_i64());
        // Both eggs have their seeds, and the one who asked hears the answer.
        for egg in [&eggs["egg_a"], &eggs["egg_b"]] {
            let (seed, genes) = egg_row(&app.store(), egg.as_i64().unwrap());
            assert!(drawn_as(seed, &genes));
        }
        let told = app.take_events();
        assert_eq!(told.iter().map(|e| (e.account, e.body.as_str())).collect::<Vec<_>>(), [
            (maya, "sam asked to nest their Orien sam_pet with your Tumbleweed"),
            (sam, "maya said yes: sam_pet and Tumbleweed nested. Your egg hatches in a day."),
        ]);
        let (_, mayas) = ask(&app, maya_s, "GET", "/pets/nest", None).await;
        let (_, sams) = ask(&app, sam_s, "GET", "/pets/nest", None).await;
        assert_eq!((mayas["rays"].as_i64(), sams["rays"].as_i64()), (Some(110), Some(170)));
        assert_eq!((mayas["eggs"].as_array().unwrap().len(), sams["eggs"].as_array().unwrap().len()), (1, 1));
        assert!(sams["requests"].as_array().unwrap().is_empty());
        // Who can ask is theirs to set, to one of three.
        assert_eq!(ask(&app, maya_s, "POST", "/pets/nest/setting", Some(json!({ "setting": "following" }))).await.0, StatusCode::OK);
        assert_eq!(ask(&app, maya_s, "POST", "/pets/nest/setting", Some(json!({ "setting": "friends" }))).await.0, StatusCode::BAD_REQUEST);
        let (_, shut) = ask(&app, sam_s, "POST", "/pets/nest/partner", Some(json!({ "name": "maya" }))).await;
        assert_eq!((shut["allowed"].as_bool(), shut["reason"].as_str()), (Some(false), Some("following")));
    }

    #[tokio::test]
    async fn hatching_over_the_route_finds_an_old_eggs_seed_first_and_says_what_is_starborn() {
        use axum::http::StatusCode;
        let store = Store::in_memory().unwrap();
        let (maya, a, b, t) = two(&store, "maya");
        houses(&store, maya, 2);
        let mut child = inherit(&genes_from_seed(11), a, &genes_from_seed(12), b).unwrap();
        for part in [&mut child.shape, &mut child.eyes, &mut child.mouth, &mut child.ears, &mut child.mark, &mut child.tail] {
            part.starborn = false;
        }
        (child.eyes.starborn, child.tail.starborn) = (true, true);
        let egg = old_egg(&store, maya, &child, t);
        let hers = store.start_session(maya).unwrap();
        let app = app(store);
        WALKED.with(|walked| walked.set(0));
        let (status, baby) = ask(&app, Some(hers.as_str()), "POST", &format!("/pets/eggs/{egg}/hatch"), None).await;
        assert_eq!(status, StatusCode::OK, "{baby}");
        // The search ran away from the store's lock, on another thread: none of it here.
        assert_eq!(WALKED.with(|walked| walked.get()), 0);
        let id = baby["account"].as_i64().unwrap();
        let seed: i64 = app.store().db.query_row("SELECT seed FROM pet_home WHERE account = ?1", [id], |r| r.get(0)).unwrap();
        assert!(drawn_as(seed, &child));
        assert_eq!(app.store().orien_genes(id, seed).unwrap(), child);
        // Starborn parts by name, in the order they are drawn, here and on the Nesting page.
        assert_eq!(baby["starborn"], json!(["eyes", "tail"]), "{baby}");
        let (_, page) = ask(&app, Some(hers.as_str()), "GET", "/pets/nest", None).await;
        let listed = page["parents"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap();
        assert_eq!(listed["starborn"], json!(["eyes", "tail"]), "{listed}");
    }

    #[test]
    fn genes_match_existing_looks_exactly() {
        for seed in [1i64, 2, 17, 30, 31, 42, 131] {
            let p = parts::looks(seed);
            let g = genes_from_seed(seed);
            assert_eq!(g.coat, p.coat);
            assert_eq!(g.shape.shown, p.shape);
            assert_eq!(g.eyes.shown, p.eyes);
            assert_eq!(g.mouth.shown, p.mouth);
            assert_eq!(g.ears.shown, p.ears);
            assert_eq!(g.mark.shown, p.mark);
            assert_eq!(g.tail.shown, p.tail);
        }
    }

    #[test]
    fn an_orien_is_blocked_by_the_first_rule_in_its_way() {
        let at = 1_000_000u64;
        let ready = Standing { fed_days: MIN_FED_DAYS, fed_today: true, nests_done: 0, last_nest: 0 };
        assert_eq!(ready.block(at), None);
        assert_eq!(ready.rest_until(at), 0);
        // In the order a nest refuses them.
        let young = Standing { fed_days: 3, fed_today: false, nests_done: MAX_NESTS, ..ready };
        assert_eq!(young.block(at), Some(Block::Young));
        assert_eq!(Block::Young.why(3), "Needs 7 fed days (3 so far)");
        assert_eq!(Standing { fed_today: false, nests_done: MAX_NESTS, ..ready }.block(at), Some(Block::Hungry));
        let spent = Standing { nests_done: MAX_NESTS, last_nest: at as i64 - 10, ..ready };
        assert_eq!(spent.block(at), Some(Block::Spent));
        assert_eq!(nest_cost(spent.nests_done), None);
        // Three days of rest, to the second.
        let rested = Standing { nests_done: 1, last_nest: at as i64 - REST_SECONDS, ..ready };
        assert_eq!((rested.block(at), rested.rest_until(at)), (None, 0));
        let resting = Standing { nests_done: 1, last_nest: at as i64 - REST_SECONDS + 1, ..ready };
        assert_eq!(resting.block(at), Some(Block::Resting));
        assert_eq!(resting.rest_until(at), at as i64 + 1);
        assert_eq!(nest_cost(resting.nests_done), Some(45));
        // Each has its own words, for the refusal and for the page.
        for block in [Block::Young, Block::Hungry, Block::Spent, Block::Resting] {
            assert!(!block.refusal().is_empty() && !block.why(0).is_empty());
        }
    }

    #[tokio::test]
    async fn decline_route_notifies_and_rejects_blocked_expired_or_suspended_requests() {
        use axum::http::StatusCode;
        let store = Store::in_memory().unwrap();
        let ((maya, hers), (sam, his), _) = neighbours(&store, 100);
        let t = now();
        grow(&store, maya, t);
        grow(&store, sam, t);
        let maya_s = store.start_session(maya).unwrap();
        let sam_s = store.start_session(sam).unwrap();
        let app = app(store);

        let (status, sent) = ask(&app, Some(maya_s.as_str()), "POST", "/pets/nest/request", Some(json!({ "from_orien": hers, "to_owner": sam, "to_orien": his }))).await;
        assert_eq!(status, StatusCode::OK, "{sent}");
        let id = sent["id"].as_i64().unwrap();
        app.take_events();

        let (status, body) = ask(&app, Some(sam_s.as_str()), "POST", &format!("/pets/nest/requests/{id}/decline"), None).await;
        assert_eq!((status, body), (StatusCode::OK, json!({ "ok": true })));
        let told = app.take_events();
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!((told[0].account, told[0].body.as_str()), (maya, "sam said no to nesting maya_pet with sam_pet"));

        // A second request declined after blocking fails, stays pending, and notifies nobody.
        let (status, sent) = ask(&app, Some(maya_s.as_str()), "POST", "/pets/nest/request", Some(json!({ "from_orien": hers, "to_owner": sam, "to_orien": his }))).await;
        assert_eq!(status, StatusCode::OK, "{sent}");
        let second = sent["id"].as_i64().unwrap();
        app.take_events();
        app.store().block_account(sam, maya, true).unwrap();
        let (status, body) = ask(&app, Some(sam_s.as_str()), "POST", &format!("/pets/nest/requests/{second}/decline"), None).await;
        assert_eq!((status, body), (StatusCode::BAD_REQUEST, json!({ "error": "No pending nest request found." })));
        assert!(app.take_events().is_empty());
        let status_in_db: String = app.store().db.query_row("SELECT status FROM nest_requests WHERE id = ?1", [second], |r| r.get(0)).unwrap();
        assert_eq!(status_in_db, "pending");
        app.store().block_account(sam, maya, false).unwrap();

        // Declining an expired request fails, stays pending, and notifies nobody.
        app.store().db.execute("UPDATE nest_requests SET expires = 0 WHERE id = ?1", [second]).unwrap();
        let (status, body) = ask(&app, Some(sam_s.as_str()), "POST", &format!("/pets/nest/requests/{second}/decline"), None).await;
        assert_eq!((status, body), (StatusCode::BAD_REQUEST, json!({ "error": "This nest request has expired." })));
        assert!(app.take_events().is_empty());
        let status_in_db: String = app.store().db.query_row("SELECT status FROM nest_requests WHERE id = ?1", [second], |r| r.get(0)).unwrap();
        assert_eq!(status_in_db, "pending");

        // Declining when the asker is suspended fails, stays pending, and notifies nobody.
        app.store().db.execute("UPDATE nest_requests SET expires = ?2 WHERE id = ?1", params![second, now() as i64 + 3600]).unwrap();
        app.store().db.execute("INSERT INTO suspended (account, reason, at) VALUES (?1, 'spam', ?2)", params![maya, now() as i64]).unwrap();
        let (status, body) = ask(&app, Some(sam_s.as_str()), "POST", &format!("/pets/nest/requests/{second}/decline"), None).await;
        assert_eq!((status, body), (StatusCode::BAD_REQUEST, json!({ "error": "No pending nest request found." })));
        assert!(app.take_events().is_empty());
        let status_in_db: String = app.store().db.query_row("SELECT status FROM nest_requests WHERE id = ?1", [second], |r| r.get(0)).unwrap();
        assert_eq!(status_in_db, "pending");
    }

    #[tokio::test]
    async fn hatch_with_malformed_json_returns_400_and_leaves_egg_unsettled() {
        use axum::http::StatusCode;
        let store = Store::in_memory().unwrap();
        let (maya, a, b, t) = two(&store, "maya");
        let child = inherit(&genes_from_seed(11), a, &genes_from_seed(12), b).unwrap();
        let egg = old_egg(&store, maya, &child, t);
        let hers = store.start_session(maya).unwrap();
        let app = app(store);

        let (status, body) = ask_raw(&app, Some(hers.as_str()), "POST", &format!("/pets/eggs/{egg}/hatch"), b"{bad").await;
        assert_eq!((status, body), (StatusCode::BAD_REQUEST, json!({ "error": "Invalid request body." })));
        assert_eq!(eggs(&app.store(), maya), 1);
        assert_eq!(app.store().eggs_unsettled(&[egg], Some(maya)).unwrap().len(), 1);

        let (status, body) = ask_raw(&app, Some(hers.as_str()), "POST", &format!("/pets/eggs/{egg}/hatch"), br#"{"name": 123}"#).await;
        assert_eq!((status, body), (StatusCode::BAD_REQUEST, json!({ "error": "Invalid request body." })));
        assert_eq!(eggs(&app.store(), maya), 1);

        // Reserved name fails before `settle` runs.
        let (status, body) = ask(&app, Some(hers.as_str()), "POST", &format!("/pets/eggs/{egg}/hatch"), Some(json!({ "name": "admin" }))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert!(body["error"].as_str().unwrap_or_default().contains("kept for Orien itself"), "{body}");
        assert_eq!(eggs(&app.store(), maya), 1);
        assert_eq!(app.store().eggs_unsettled(&[egg], Some(maya)).unwrap().len(), 1);

        // Whitespace-only body defaults cleanly and hatches with a random name.
        let (status, baby) = ask_raw(&app, Some(hers.as_str()), "POST", &format!("/pets/eggs/{egg}/hatch"), b"   \n\t ").await;
        assert_eq!(status, StatusCode::OK, "{baby}");
        assert!(baby["name"].is_string() && eggs(&app.store(), maya) == 0);
    }

    #[test]
    fn hatch_egg_rejects_reserved_names_and_initializes_noted_day() {
        let store = Store::in_memory().unwrap();
        let (maya, a, b, t) = two(&store, "maya");
        let pet = store.pet(maya).unwrap().unwrap();
        let child = inherit(&genes_from_seed(11), a, &genes_from_seed(12), b).unwrap();
        let egg = old_egg(&store, maya, &child, t);

        refused_with(store.hatch_egg(maya, egg, Some("admin"), t), "kept for Orien itself");
        refused_with(store.hatch_egg(maya, egg, Some("orien_baby"), t), "kept for Orien itself");
        assert_eq!(eggs(&store, maya), 1);

        let generated = store.baby_name().unwrap();
        assert!(crate::store::username(&generated).is_ok() && !crate::store::reserved(&generated), "{generated}");

        let hatch_time = t + 2 * DAYS;
        let (baby, _) = store.hatch_egg(maya, egg, None, hatch_time).unwrap();
        let (fed_day, noted_day): (i64, i64) = store
            .db
            .query_row("SELECT fed_day, noted_day FROM pet_home WHERE account = ?1", [baby], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        let expected = local_day(hatch_time, pet.tz);
        assert_eq!((fed_day, noted_day), (expected, expected));
    }

    #[test]
    fn nest_accept_rejects_when_parent_becomes_ineligible_after_ask() {
        let store = Store::in_memory().unwrap();
        let ((maya, hers), (sam, his), t) = neighbours(&store, 1000);
        houses(&store, maya, 4);
        houses(&store, sam, 4);
        let asked = store.nest_request(maya, hers, sam, his, t).unwrap();

        // Simulate midnight rollover leaving the acceptor's Orien hungry.
        store.db.execute("UPDATE pets SET fed_day = fed_day - 1 WHERE owner = ?1", [sam]).unwrap();
        refused_with(store.nest_accept(sam, asked, t + 60), "Feed your Orien today first.");
        grow(&store, sam, t + 60);

        // Simulate midnight rollover leaving the asker's Orien hungry.
        store.db.execute("UPDATE pets SET fed_day = fed_day - 1 WHERE owner = ?1", [maya]).unwrap();
        refused_with(store.nest_accept(sam, asked, t + 60), "Their Orien hasn't been fed today.");
        grow(&store, maya, t + 60);

        // Suspended acceptor cannot accept even if free.
        store.db.execute("INSERT INTO suspended (account, reason, at) VALUES (?1, 'test', ?2)", params![sam, t as i64]).unwrap();
        refused_with(store.nest_accept(sam, asked, t + 60), "no longer pending");
        store.db.execute("DELETE FROM suspended WHERE account = ?1", [sam]).unwrap();

        // Weekly twin limit reached between ask and accept: first check acceptor's limit, then asker's.
        store.db.execute(
            "INSERT INTO nest_requests (from_owner, from_orien, to_owner, to_orien, status, created, expires, answered)
             VALUES (?1, 0, ?2, ?3, 'accepted', ?4, ?4, ?4), (?1, 0, ?2, ?3, 'accepted', ?4, ?4, ?4)",
            params![maya, sam, his, (t + 60) as i64],
        ).unwrap();
        assert_eq!(store.nest_twin_left(his, t + 60).unwrap(), 0);
        refused_with(store.nest_accept(sam, asked, t + 60), "Your Orien has had its 2 twin nests this week.");
        store.db.execute("DELETE FROM nest_requests WHERE from_orien = 0", []).unwrap();
        store.db.execute(
            "INSERT INTO nest_requests (from_owner, from_orien, to_owner, to_orien, status, created, expires, answered)
             VALUES (?1, ?2, ?3, 0, 'accepted', ?4, ?4, ?4), (?1, ?2, ?3, 0, 'accepted', ?4, ?4, ?4)",
            params![maya, hers, sam, (t + 60) as i64],
        ).unwrap();
        assert_eq!(store.nest_twin_left(hers, t + 60).unwrap(), 0);
        refused_with(store.nest_accept(sam, asked, t + 60), "Their Orien has had its 2 twin nests this week.");
        assert_eq!((eggs(&store, maya), eggs(&store, sam), nests(&store, hers), nests(&store, his)), (0, 0, 0, 0));
    }

    #[test]
    fn egg_waits_with_one_orien_and_two_waiting_twin_eggs() {
        let store = Store::in_memory().unwrap();
        let (maya, hers, t) = one(&store, "maya");
        let (_, his, _) = one(&store, "sam");
        assert_eq!((store.egg_waits(maya).unwrap(), store.egg_price(maya).unwrap()), (false, Some(crate::pets::house::EGGS[1])));
        let child = inherit(&genes_from_seed(1), hers, &genes_from_seed(2), his).unwrap();
        old_egg(&store, maya, &child, t);
        old_egg(&store, maya, &child, t);
        assert_eq!((store.oriens(maya).unwrap().len(), eggs(&store, maya), store.nest_free_spots(maya).unwrap()), (1, 2, 0));
        assert!(store.egg_waits(maya).unwrap());
        assert_eq!(store.egg_price(maya).unwrap(), None);
        refused_with(store.egg_allowed(maya), "kept for a waiting egg");
        let v = crate::pets::view(&store, maya, t).unwrap();
        assert_eq!(v["prices"]["rays"]["egg_waiting"], true);
        assert!(v["prices"]["rays"]["egg"].is_null());
    }

    #[test]
    fn pet_reset_expires_pending_nest_requests() {
        let store = Store::in_memory().unwrap();
        let ((maya, hers), (sam, his), t) = neighbours(&store, 100);
        let req = store.nest_request(maya, hers, sam, his, t).unwrap();
        store.pet_reset(maya).unwrap();
        let status: String = store.db.query_row("SELECT status FROM nest_requests WHERE id = ?1", [req], |r| r.get(0)).unwrap();
        assert_eq!(status, "expired");
    }

    #[test]
    fn nest_costs_and_family_checks() {
        assert_eq!(nest_cost(0), Some(30));
        assert_eq!(nest_cost(1), Some(45));
        assert_eq!(nest_cost(2), Some(70));
        assert_eq!(nest_cost(3), Some(100));
        assert_eq!(nest_cost(4), Some(150));
        assert_eq!(nest_cost(5), None);
        let ga = genes_from_seed(1);
        let mut gb = genes_from_seed(2);
        assert!(!family(1, &ga, 2, &gb));
        gb.parent_a = Some(1);
        assert!(family(1, &ga, 2, &gb));
    }
}
