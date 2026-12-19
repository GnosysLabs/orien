//! The six classes, the 23 battle moves (and Scuffle), the eight eye traits
//! and how an Orien's stats come from its parts.
//!
//! Classes come from body shape and pair up: Bright (Solar, Astral), Wild
//! (Grove, Tidal), Tempest (Ember, Storm). Bright beats Wild, Wild beats
//! Tempest, Tempest beats Bright. A move does x1.5 to a defender its class
//! has the edge on ("It's super effective!") and x0.65 against one that has
//! the edge on it ("It's not very effective..."). A move of the Orien's own
//! class does +20%.
//!
//! Each of four parts (ears, mouth, tail, mark) gives one move, with its
//! power, uses (like PP) and priority. Eyes give a trait instead of a move.
//! Coat is looks only. Feeding level never changes battle power.

use serde::Serialize;
use serde_json::{Value, json};

use super::parts::Parts;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Class {
    Solar,
    Astral,
    Grove,
    Tidal,
    Ember,
    Storm,
}

pub const CLASSES: [Class; 6] = [Class::Solar, Class::Astral, Class::Grove, Class::Tidal, Class::Ember, Class::Storm];

impl Class {
    /// The class an Orien's body shape gives it.
    pub fn of_shape(shape: &str) -> Class {
        match shape {
            "orb" => Class::Solar,
            "star" => Class::Astral,
            "bean" => Class::Grove,
            "drop" => Class::Tidal,
            "bun" => Class::Ember,
            _ => Class::Storm,
        }
    }

    /// As the apps and the JSON name it: solar, astral, ...
    pub fn key(self) -> &'static str {
        match self {
            Class::Solar => "solar",
            Class::Astral => "astral",
            Class::Grove => "grove",
            Class::Tidal => "tidal",
            Class::Ember => "ember",
            Class::Storm => "storm",
        }
    }

    /// 0 Bright, 1 Wild, 2 Tempest.
    fn pair(self) -> u8 {
        match self {
            Class::Solar | Class::Astral => 0,
            Class::Grove | Class::Tidal => 1,
            Class::Ember | Class::Storm => 2,
        }
    }

    /// 1 when a card of this class has the edge on `defender`, -1 when the
    /// defender has it, 0 otherwise.
    pub fn edge(self, defender: Class) -> i8 {
        let (a, d) = (self.pair(), defender.pair());
        if (a + 1) % 3 == d {
            1
        } else if (d + 1) % 3 == a {
            -1
        } else {
            0
        }
    }
}

/// Damage with the class edge and against it, and for a move of the
/// attacker's own class (same-class bonus), in percent.
pub const EDGE_BONUS: i32 = 50;
pub const EDGE_PENALTY: i32 = -35;
pub const SAME_CLASS_BONUS: i32 = 20;
/// The district weather's bonus to one class, adventure only.
pub const WEATHER_BONUS: i32 = 5;
/// Power of Scuffle, used when every move is out of uses.
pub const SCUFFLE_POWER: i32 = 40;

/// One battle move (a "card" in the API, as each body part gives one).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Card {
    /// How the API and the apps name it, e.g. "tuck_in".
    pub key: &'static str,
    /// The part that gives it (ears, mouth, tail, mark) and its variant.
    pub part: &'static str,
    pub variant: &'static str,
    pub class: Class,
    pub name: &'static str,
    /// Damage before anything multiplies it (0: it does no damage).
    pub power: i32,
    /// How many times it can be used in a battle (like PP).
    pub uses: u8,
    /// Higher goes first; a swap always goes before any move.
    pub priority: i8,
    /// What else it does, in the words the apps show (and translate).
    pub effect: &'static str,
}

#[allow(clippy::too_many_arguments)]
const fn card(
    key: &'static str,
    part: &'static str,
    variant: &'static str,
    class: Class,
    name: &'static str,
    power: i32,
    uses: u8,
    priority: i8,
    effect: &'static str,
) -> Card {
    Card { key, part, variant, class, name, power, uses, priority, effect }
}

use Class::*;

pub const CARDS: [Card; 24] = [
    // Ears
    card("slipstream", "ears", "none", Storm, "Slipstream", 45, 10, 1, "Goes first."),
    card("pounce", "ears", "cat", Grove, "Pounce", 65, 8, 0, "+30% damage on a target at full health."),
    card("hop_away", "ears", "bunny", Grove, "Hop Away", 0, 4, 3, "Dodges every attack this turn. Fails if used last turn."),
    card("static_ping", "ears", "antenna", Storm, "Static Ping", 55, 10, 0, "Slows the target: it moves last next turn."),
    card("ram", "ears", "horns", Ember, "Ram", 105, 4, 0, "Recoil: hurts itself for a quarter of the damage it deals."),
    card("photosynth", "ears", "sprout", Grove, "Photosynth", 0, 4, 0, "Heals 40% of its health, 55% in daylight."),
    card("kindle", "ears", "flame", Ember, "Kindle", 70, 8, 0, "Burn: the target loses 8% of its health at the end of each of the next 3 turns."),
    card("sunburst", "ears", "rays", Solar, "Sunburst", 85, 6, 0, "Also clears its own burn."),
    // Mouth
    card("beam", "mouth", "smile", Solar, "Beam", 70, 8, 0, "Cheer: its next attack deals +25%."),
    card("stargaze", "mouth", "cat", Astral, "Stargaze", 50, 8, 0, "Insight: its next attack is a sure critical hit."),
    card("bubble", "mouth", "o", Tidal, "Bubble", 40, 8, 0, "Heals 20% of its health."),
    card("nibble", "mouth", "fang", Ember, "Nibble", 70, 8, 0, "Drain: heals half the damage it deals."),
    // Tail
    card("tuck_in", "tail", "none", Tidal, "Tuck In", 0, 5, 1, "Takes half damage this turn. Fails if used last turn."),
    card("gust", "tail", "wisp", Storm, "Gust", 50, 10, 0, "Weakens the target: its next attack deals 30% less."),
    card("comet_trail", "tail", "comet", Astral, "Comet Trail", 125, 4, -1, "Moves last, hits hard."),
    card("puffball", "tail", "fluffy", Storm, "Puffball", 0, 6, 0, "Lull: the target's next attack deals 50% less."),
    card("leaf_blade", "tail", "leaf", Grove, "Leaf Blade", 70, 8, 0, "+30% damage on a target that is burned or slowed."),
    card("halo", "tail", "ring", Astral, "Halo", 0, 4, 0, "Heals 25% of its health and clears its burn."),
    // Mark
    card("glow_up", "mark", "none", Solar, "Glow Up", 0, 5, 0, "Charge: its next attack deals +60%."),
    card("ripple", "mark", "spots", Tidal, "Ripple", 75, 10, 0, "A reliable hit."),
    card("belly_bounce", "mark", "belly", Tidal, "Belly Bounce", 40, 6, 0, "Sends back half the damage it takes this turn."),
    card("tiger_rush", "mark", "stripes", Ember, "Tiger Rush", 110, 4, 0, "+40% damage while it is under half health."),
    card("dazzle", "mark", "freckles", Solar, "Dazzle", 40, 6, 0, "Dazzle: the target's next attack misses."),
    // Not any part's: what an Orien does when every move is out of uses.
    card("scuffle", "none", "none", Solar, "Scuffle", SCUFFLE_POWER, 0, 0, "Used when every move is out of uses."),
];

/// The class of Scuffle is the Orien's own; this is its card.
pub fn scuffle() -> &'static Card {
    &CARDS[23]
}

/// The card called `key`.
pub fn by_key(key: &str) -> Option<&'static Card> {
    CARDS.iter().find(|c| c.key == key)
}

/// The card a part variant gives.
pub fn for_part(part: &str, variant: &str) -> &'static Card {
    CARDS
        .iter()
        .find(|c| c.part == part && c.variant == variant)
        .unwrap_or_else(|| panic!("no card for {part} {variant}"))
}

/// An eye trait: a passive, no card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Trait {
    pub eyes: &'static str,
    pub name: &'static str,
    pub text: &'static str,
}

pub const TRAITS: [Trait; 8] = [
    Trait { eyes: "round", name: "Steady", text: "Takes 5% less damage." },
    Trait { eyes: "sparkle", name: "Lucky", text: "+10% critical hit chance." },
    Trait { eyes: "sleepy", name: "Second wind", text: "Survives one knockout with 1 health, once per battle." },
    Trait { eyes: "dot", name: "Focused", text: "+10 Focus." },
    Trait { eyes: "happy", name: "Cheerful", text: "Allies deal +5% damage while it stands." },
    Trait { eyes: "star", name: "Stargazer", text: "+10% damage at night." },
    Trait { eyes: "cyclops", name: "Sharpshooter", text: "Its attacks can't be dodged, and it is never weakened." },
    Trait { eyes: "mismatch", name: "Wildcard", text: "Its first move each battle goes first." },
];

pub fn trait_of(eyes: &str) -> Option<&'static Trait> {
    TRAITS.iter().find(|t| t.eyes == eyes)
}

/// Vigor (health), Speed (who moves first among equal priorities), Spirit
/// (critical hits and who moves first among equal Speeds), Focus (bonus
/// damage: +Focus/4 %).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Stats {
    pub vigor: i32,
    pub speed: i32,
    pub spirit: i32,
    pub focus: i32,
}

impl Stats {
    /// Health at the start of a battle.
    pub fn health(&self) -> i32 {
        150 + self.vigor * 6
    }
}

/// Every class starts from 120 points, spread its own way.
pub fn base(class: Class) -> Stats {
    let (vigor, speed, spirit, focus) = match class {
        Solar => (30, 32, 30, 28),
        Astral => (28, 30, 34, 28),
        Grove => (36, 26, 28, 30),
        Tidal => (34, 30, 26, 30),
        Ember => (28, 34, 30, 28),
        Storm => (26, 36, 28, 30),
    };
    Stats { vigor, speed, spirit, focus }
}

/// What each move part of a class adds: 4 points.
pub fn part_points(class: Class) -> Stats {
    let (vigor, speed, spirit, focus) = match class {
        Solar => (1, 1, 2, 0),
        Astral => (0, 0, 2, 2),
        Grove => (3, 0, 0, 1),
        Tidal => (2, 1, 0, 1),
        Ember => (1, 2, 1, 0),
        Storm => (0, 3, 0, 1),
    };
    Stats { vigor, speed, spirit, focus }
}

/// What an Orien brings to a battle, from its parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kit {
    pub class: Class,
    /// Ears, mouth, tail, mark.
    pub cards: [&'static Card; 4],
    pub eyes: &'static str,
    pub stats: Stats,
}

pub fn kit(parts: &Parts) -> Kit {
    let class = Class::of_shape(parts.shape);
    let cards = [
        for_part("ears", parts.ears),
        for_part("mouth", parts.mouth),
        for_part("tail", parts.tail),
        for_part("mark", parts.mark),
    ];
    let mut stats = base(class);
    for c in cards {
        let p = part_points(c.class);
        stats.vigor += p.vigor;
        stats.speed += p.speed;
        stats.spirit += p.spirit;
        stats.focus += p.focus;
    }
    if parts.eyes == "dot" {
        stats.focus += 10;
    }
    Kit { class, cards, eyes: parts.eyes, stats }
}

/// Every move, for the apps to draw and explain.
pub fn cards_json() -> Value {
    let mut cards = json!(CARDS);
    // Scuffle is of whatever class the Orien using it is.
    cards[CARDS.len() - 1]["class"] = Value::Null;
    cards
}

/// Every eye trait.
pub fn traits_json() -> Value {
    json!(TRAITS)
}
