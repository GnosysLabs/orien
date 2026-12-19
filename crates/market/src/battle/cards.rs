//! The six classes, the 23 battle cards, the eight eye traits and how an
//! Orien's stats come from its parts.
//!
//! Classes come from body shape and pair up: Bright (Solar, Astral), Wild
//! (Grove, Tidal), Tempest (Ember, Storm). Bright beats Wild, Wild beats
//! Tempest, Tempest beats Bright: +15% damage with the edge, -15% against
//! it. A card of the Orien's own class does +10%.
//!
//! Each of four parts (ears, mouth, tail, mark) gives one card. Eyes give
//! a trait instead of a card. Coat is looks only. Feeding level never
//! changes battle power.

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

    pub fn name(self) -> &'static str {
        match self {
            Class::Solar => "Solar",
            Class::Astral => "Astral",
            Class::Grove => "Grove",
            Class::Tidal => "Tidal",
            Class::Ember => "Ember",
            Class::Storm => "Storm",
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

/// Damage with the edge, against it, and for a card of the Orien's own class, in percent.
pub const EDGE_BONUS: i32 = 15;
pub const SAME_CLASS_BONUS: i32 = 10;
/// The district weather's bonus to one class, adventure only.
pub const WEATHER_BONUS: i32 = 5;

/// One battle card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Card {
    /// How the API and the apps name it, e.g. "tuck_in".
    pub key: &'static str,
    /// The part that gives it (ears, mouth, tail, mark) and its variant.
    pub part: &'static str,
    pub variant: &'static str,
    pub class: Class,
    pub name: &'static str,
    pub energy: u8,
    pub attack: i32,
    pub shield: i32,
    /// What else it does, in the words the apps show (and translate).
    pub effect: &'static str,
}

const fn card(
    key: &'static str,
    part: &'static str,
    variant: &'static str,
    class: Class,
    name: &'static str,
    energy: u8,
    attack: i32,
    shield: i32,
    effect: &'static str,
) -> Card {
    Card { key, part, variant, class, name, energy, attack, shield, effect }
}

use Class::*;

pub const CARDS: [Card; 23] = [
    // Ears
    card("slipstream", "ears", "none", Storm, "Slipstream", 1, 40, 0, "Acts first this round."),
    card("pounce", "ears", "cat", Grove, "Pounce", 1, 60, 20, "+20% damage on a target at full health."),
    card("hop_away", "ears", "bunny", Grove, "Hop Away", 1, 0, 60, "The first attack aimed at this Orien this round misses."),
    card("static_ping", "ears", "antenna", Storm, "Static Ping", 1, 50, 0, "Jams the target: its next card costs 1 more energy."),
    card("ram", "ears", "horns", Ember, "Ram", 2, 120, 20, "Ignores half the target's shield."),
    card("photosynth", "ears", "sprout", Grove, "Photosynth", 1, 0, 40, "Heals 50, or 80 in daylight."),
    card("kindle", "ears", "flame", Ember, "Kindle", 2, 90, 0, "Burn: 20 damage at the end of the next 2 rounds."),
    card("sunburst", "ears", "rays", Solar, "Sunburst", 2, 70, 0, "Hits every enemy."),
    // Mouth
    card("beam", "mouth", "smile", Solar, "Beam", 1, 70, 30, "Cheer: the next ally card this round deals +20%."),
    card("stargaze", "mouth", "cat", Astral, "Stargaze", 1, 50, 30, "Draw 1 card."),
    card("bubble", "mouth", "o", Tidal, "Bubble", 1, 30, 60, "Its shield goes to the weakest ally."),
    card("nibble", "mouth", "fang", Ember, "Nibble", 1, 80, 0, "Heals this Orien by half the damage dealt."),
    // Tail
    card("tuck_in", "tail", "none", Tidal, "Tuck In", 0, 0, 40, "Free shield, once per round."),
    card("gust", "tail", "wisp", Storm, "Gust", 1, 50, 0, "The target's next attack this round is 30% weaker."),
    card("comet_trail", "tail", "comet", Astral, "Comet Trail", 2, 110, 0, "Hits the back of the line first."),
    card("puffball", "tail", "fluffy", Storm, "Puffball", 1, 0, 90, "Big shield."),
    card("leaf_blade", "tail", "leaf", Grove, "Leaf Blade", 1, 70, 10, "+40 if another Grove card was played this round."),
    card("halo", "tail", "ring", Astral, "Halo", 2, 0, 60, "Shields the whole team."),
    // Mark
    card("glow_up", "mark", "none", Solar, "Glow Up", 0, 0, 0, "Gain 1 energy (once per round)."),
    card("ripple", "mark", "spots", Tidal, "Ripple", 1, 60, 20, "Splashes 20 onto the enemy beside the target."),
    card("belly_bounce", "mark", "belly", Tidal, "Belly Bounce", 1, 40, 50, "Reflects 20% of damage taken this round."),
    card("tiger_rush", "mark", "stripes", Ember, "Tiger Rush", 2, 130, 0, "+40% damage while this Orien is under half health."),
    card("dazzle", "mark", "freckles", Solar, "Dazzle", 1, 40, 0, "Dazzled: the target's next attack misses."),
];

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
    Trait { eyes: "round", name: "Steady", text: "+5% shield." },
    Trait { eyes: "sparkle", name: "Lucky", text: "+10% critical hit chance." },
    Trait { eyes: "sleepy", name: "Second wind", text: "Survives one knockout with 1 health, once per battle." },
    Trait { eyes: "dot", name: "Focused", text: "+10 Focus." },
    Trait { eyes: "happy", name: "Cheerful", text: "Allies deal +5% damage while it stands." },
    Trait { eyes: "star", name: "Stargazer", text: "+10% damage at night." },
    Trait { eyes: "cyclops", name: "Sharpshooter", text: "Ignores 20% of shields." },
    Trait { eyes: "mismatch", name: "Wildcard", text: "Its first card each battle costs 0 energy." },
];

pub fn trait_of(eyes: &str) -> Option<&'static Trait> {
    TRAITS.iter().find(|t| t.eyes == eyes)
}

/// Vigor (health), Speed (who acts first), Spirit (critical hits and a last
/// stand), Focus (bonus when it plays 2 or more cards in a round).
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

/// What each card part of a class adds: 4 points.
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

/// Every card, for the apps to draw and explain.
pub fn cards_json() -> Value {
    json!(CARDS)
}

/// Every eye trait.
pub fn traits_json() -> Value {
    json!(TRAITS)
}
