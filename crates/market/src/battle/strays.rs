//! The adventure's content: three chapters of ten stages, the Strays in
//! each, and how hard they are. The same for everyone, every time.
//!
//! Strays are stray checkpoints: bits of checkpoints that never made it
//! into Orien's history, lost and a little glitchy, never evil. Beating one
//! calms it. They come in the same six classes and play the same 23 moves,
//! one per part like an Orien, mostly of their own class (a class with no
//! card for some part borrows its partner's: Solar and Astral, Grove and
//! Tidal, Ember and Storm). Their stats come from their class and cards
//! exactly as an Orien's do; only their health and damage grow from stage
//! to stage. Stage 10 of each chapter is its boss, in the middle of two
//! guards.

use serde_json::json;

use super::cards::{Class, base, by_key, part_points};
use super::engine::{Boss, Fighter};

pub const CHAPTERS: u8 = 3;
pub const STAGES: u8 = 10;

/// Chapter names and their bosses.
pub const CHAPTER_NAMES: [(&str, &str); 3] = [
    ("Recent checkpoints", "The Split"),
    ("The quiet epochs", "The Rewind"),
    ("Toward launch day", "The First Checkpoint"),
];

/// One stage: its name, whether it is the chapter's boss, and the Strays
/// in it, front first.
#[derive(Debug, Clone)]
pub struct Stage {
    #[allow(dead_code)]
    pub chapter: u8,
    pub n: u8,
    pub name: &'static str,
    pub boss: bool,
    pub strays: Vec<Fighter>,
}

/// A kind of Stray: name, class, cards (ears, mouth, tail, mark), and for
/// a boss its rule and how much more health and damage it has than its
/// stage's guards, in percent.
struct Kind {
    name: &'static str,
    class: Class,
    cards: [&'static str; 4],
    boss: Option<Boss>,
    lift: (i32, i32),
}

const fn kind(name: &'static str, class: Class, cards: [&'static str; 4]) -> Kind {
    Kind { name, class, cards, boss: None, lift: (100, 100) }
}

const fn boss(name: &'static str, class: Class, cards: [&'static str; 4], rule: Boss, lift: (i32, i32)) -> Kind {
    Kind { name, class, cards, boss: Some(rule), lift }
}

const KINDS: [Kind; 21] = [
    kind("Glint", Class::Solar, ["sunburst", "beam", "comet_trail", "dazzle"]),
    kind("Gleam", Class::Solar, ["sunburst", "beam", "halo", "glow_up"]),
    kind("Flicker", Class::Solar, ["sunburst", "beam", "comet_trail", "glow_up"]),
    kind("Echo", Class::Astral, ["sunburst", "stargaze", "comet_trail", "dazzle"]),
    kind("Twinkle", Class::Astral, ["sunburst", "stargaze", "halo", "glow_up"]),
    kind("Mote", Class::Astral, ["sunburst", "stargaze", "comet_trail", "glow_up"]),
    kind("Sprig", Class::Grove, ["pounce", "bubble", "leaf_blade", "ripple"]),
    kind("Moss", Class::Grove, ["photosynth", "bubble", "leaf_blade", "belly_bounce"]),
    kind("Bud", Class::Grove, ["hop_away", "bubble", "leaf_blade", "ripple"]),
    kind("Drip", Class::Tidal, ["pounce", "bubble", "tuck_in", "ripple"]),
    kind("Hush", Class::Tidal, ["hop_away", "bubble", "tuck_in", "belly_bounce"]),
    kind("Puddle", Class::Tidal, ["photosynth", "bubble", "tuck_in", "ripple"]),
    kind("Cinder", Class::Ember, ["kindle", "nibble", "gust", "tiger_rush"]),
    kind("Fizz", Class::Ember, ["ram", "nibble", "puffball", "tiger_rush"]),
    kind("Smudge", Class::Ember, ["ram", "nibble", "gust", "tiger_rush"]),
    kind("Blip", Class::Storm, ["slipstream", "nibble", "gust", "tiger_rush"]),
    kind("Static", Class::Storm, ["static_ping", "nibble", "puffball", "tiger_rush"]),
    kind("Jitter", Class::Storm, ["slipstream", "nibble", "puffball", "tiger_rush"]),
    // Two heads already double its first attack each round: less damage.
    boss("The Split", Class::Storm, ["static_ping", "nibble", "gust", "tiger_rush"], Boss::Split, (120, 90)),
    // Its rewind gives back up to half its health once, so it needs the guards to be frail.
    boss("The Rewind", Class::Astral, ["sunburst", "stargaze", "comet_trail", "glow_up"], Boss::Rewind, (150, 110)),
    boss(
        "The First Checkpoint",
        Class::Solar,
        ["sunburst", "beam", "halo", "dazzle"],
        Boss::FirstCheckpoint,
        (110, 110),
    ),
];

/// Each chapter's stages: name and Strays, front first. Within a chapter
/// the lineups get stronger as well as the numbers (lineups were picked by
/// the balance tools in tests.rs).
const MAP: [[(&str, &[&str]); 10]; 3] = [
    [
        ("Lighthouse Steps", &["Echo", "Gleam"]),
        ("Fresh Footprints", &["Glint", "Mote"]),
        ("The Miners' Hum", &["Hush", "Blip", "Sprig"]),
        ("Lantern Market", &["Twinkle", "Flicker", "Jitter"]),
        ("Yesterday's Echo", &["Drip", "Static", "Bud"]),
        ("Crosswind Relay", &["Moss", "Jitter", "Puddle"]),
        ("Gazette Corner", &["Smudge", "Twinkle", "Hush"]),
        ("Static Meadow", &["Fizz", "Sprig", "Hush"]),
        ("The Narrow Hour", &["Puddle", "Mote", "Blip"]),
        ("Where Paths Split", &["Static", "The Split", "Puddle"]),
    ],
    [
        ("Dust on the Ledger", &["Moss", "Static", "Bud"]),
        ("Hushed Epoch", &["Echo", "Static", "Moss"]),
        ("Sleeping Validators", &["Fizz", "Mote", "Drip"]),
        ("Slow Tide", &["Cinder", "Hush", "Twinkle"]),
        ("Still Waters", &["Blip", "Echo", "Flicker"]),
        ("Backwards Breeze", &["Drip", "Jitter", "Gleam"]),
        ("Forgotten Wallets", &["Cinder", "Puddle", "Moss"]),
        ("Clockwork Hollow", &["Twinkle", "Blip", "Glint"]),
        ("The Long Lull", &["Jitter", "Gleam", "Sprig"]),
        ("The Looping Hour", &["Cinder", "The Rewind", "Echo"]),
    ],
    [
        ("Thin Signal", &["Bud", "Twinkle", "Static"]),
        ("Old Starlight", &["Blip", "Bud", "Twinkle"]),
        ("Seed Fields", &["Static", "Mote", "Sprig"]),
        ("Edge of the Map", &["Jitter", "Mote", "Glint"]),
        ("The Quiet Before", &["Blip", "Echo", "Hush"]),
        ("First Miners' Camp", &["Jitter", "Twinkle", "Echo"]),
        ("Early Lights", &["Static", "Mote", "Glint"]),
        ("Unwritten Pages", &["Jitter", "Puddle", "Gleam"]),
        ("Launch Eve", &["Static", "Glint", "Gleam"]),
        ("Launch Day", &["Fizz", "The First Checkpoint", "Moss"]),
    ],
];

/// The Strays' health and damage in each stage, in percent of a base Orien's
/// with the same parts: little and glassy, they hit harder than they can
/// take. Both rise a little each stage and step up each chapter, tuned for
/// Form 1 in Chapter 1, Form 2 in Chapter 2 (110% HP / 108% DMG) and Form 3
/// in Chapter 3 (120% HP / 116% DMG). A boss stage's guards use its numbers;
/// the boss has its lift on top.
const STRENGTH: [[(i32, i32); 10]; 3] = [
    [(42, 145), (42, 146), (43, 147), (43, 148), (44, 149), (44, 150), (45, 151), (45, 152), (46, 153), (46, 153)],
    [(50, 170), (50, 171), (51, 172), (51, 173), (51, 174), (52, 175), (52, 176), (52, 177), (53, 178), (53, 178)],
    [(57, 198), (57, 199), (58, 200), (58, 201), (58, 202), (59, 203), (59, 204), (59, 205), (60, 206), (60, 206)],
];

/// Stage `n` (1 to 10) of chapter `chapter` (1 to 3).
pub fn stage(chapter: u8, n: u8) -> Option<Stage> {
    if !(1..=CHAPTERS).contains(&chapter) || !(1..=STAGES).contains(&n) {
        return None;
    }
    let (name, kinds) = MAP[usize::from(chapter - 1)][usize::from(n - 1)];
    let (health, damage) = STRENGTH[usize::from(chapter - 1)][usize::from(n - 1)];
    let strays = kinds
        .iter()
        .enumerate()
        .map(|(slot, k)| {
            let kind = KINDS.iter().find(|x| x.name == *k).expect("every Stray in MAP is in KINDS");
            stray(kind, health * kind.lift.0 / 100, damage * kind.lift.1 / 100, look_seed(chapter, n, slot as u8))
        })
        .collect();
    Some(Stage { chapter, n, name, boss: n == STAGES, strays })
}

fn stray(kind: &Kind, health_pct: i32, damage_pct: i32, seed: u32) -> Fighter {
    let cards = kind.cards.map(|key| by_key(key).expect("Stray cards are real cards"));
    let mut stats = base(kind.class);
    for card in cards {
        let p = part_points(card.class);
        stats.vigor += p.vigor;
        stats.speed += p.speed;
        stats.spirit += p.spirit;
        stats.focus += p.focus;
    }
    Fighter {
        name: kind.name.to_string(),
        class: kind.class,
        cards,
        eyes: None,
        stats,
        health_pct,
        damage_pct,
        boss: kind.boss,
        look: json!({"kind": "stray", "seed": seed, "class": kind.class.key(), "boss": kind.boss}),
    }
}

/// The seed a Stray is drawn from: the same for its chapter, stage and
/// place in the line, every time.
fn look_seed(chapter: u8, n: u8, slot: u8) -> u32 {
    let mut z = (u64::from(chapter) << 16 | u64::from(n) << 8 | u64::from(slot)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (z ^ (z >> 31)) as u32
}

/// Every Stray kind's name (bosses last), for the balance tools in tests.
#[cfg(test)]
pub(super) fn kinds() -> Vec<(&'static str, bool)> {
    KINDS.iter().map(|k| (k.name, k.boss.is_some())).collect()
}

/// The Stray kind called `name` at these strengths, for the balance tools.
#[cfg(test)]
pub(super) fn named(name: &str, health_pct: i32, damage_pct: i32) -> Fighter {
    let kind = KINDS.iter().find(|k| k.name == name).expect("a Stray kind");
    stray(kind, health_pct, damage_pct, 0)
}
