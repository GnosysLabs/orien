//! One battle, run by the Market from a seed and the player's card picks.
//!
//! The public API below is the contract the adventure, routes and apps
//! build against; keep every public name, field and JSON shape as written.
//!
//! Rules (spec): teams of up to three in a line, front first. Each fighter
//! brings 2 copies of its 4 cards. Draw 6 at the start, 3 each later round,
//! hand at most 12. Shared team energy: 3 in round 1, +2 each later round,
//! at most 10, unspent energy carries over. Each fighter plays at most 4
//! cards a round. Both sides pick at once; fighters act in Speed order
//! (ties: Spirit, then the seed). Attacks hit the front-most fighter still
//! standing unless a card says otherwise. Shields from cards picked this
//! round go up before anyone acts and are gone at the end of the round.
//! From round 10 (Dawn) every fighter still standing loses 30 health at the
//! end of the round, 15 more each round after. A knocked-out Orien just
//! falls asleep.
//!
//! In more detail:
//! - Health is the fighter's Vigor health times its `health_pct`. A card's
//!   damage is its attack times the attacker's `damage_pct`, then: +15% with
//!   the class edge on the defender (-15% against it), +10% for a card of the
//!   attacker's own class, +5% when the weather favours the attacker's
//!   class, +20% when an ally's Beam cheered it, +5% for each Cheerful ally
//!   standing, +10% for Stargazer eyes at night, +Focus/3 % for a fighter's
//!   second and later attacks in a round, and x1.5 on a critical hit
//!   (chance Spirit/4 %, +10 for Lucky eyes). Rounded to whole numbers.
//! - Damage hits the shield first. Ram ignores half of it, Sharpshooter eyes
//!   a fifth. Shields and Photosynth's heal grow with the giver's
//!   `health_pct` as its health does (no change for Oriens, at 100).
//! - Slipstream makes its fighter act before everyone without one. A fighter
//!   plays all its cards in the order picked; one that fell asleep before
//!   its turn plays nothing and its cards are spent.
//! - Beam's cheer lifts the next card another fighter on its side plays
//!   this round. Kindle burns at the end of this round and the next. Jam
//!   adds 1 to the jammed fighter's first card the next time it picks;
//!   Dazzle lasts until the dazzled fighter attacks, even rounds later.
//!   Bubble shields the ally with the least health for its size.
//! - Last stand: the first knockout a fighter suffers with less overkill
//!   than its Spirit leaves it standing on 1 health instead, once a battle.
//!   Sleepy eyes (Second wind) do the same once for any knockout.
//! - The end of a round: burns, then Dawn, then everyone draws. The battle
//!   ends as soon as one side has nobody standing; if both fall together the
//!   player loses. Still going after `LAST_ROUND` rounds, the player loses.
//! - Everything random (decks, turn ties, critical hits, the computer's
//!   picks) comes from the battle's own generator, seeded only from
//!   `Setup::seed`: the same setup and picks always give the same battle.

use anyhow::{Result, bail};
use serde::Serialize;
use serde_json::{Value, json};

use super::cards::{Card, Class, EDGE_BONUS, SAME_CLASS_BONUS, Stats, WEATHER_BONUS};

/// The round Dawn starts, its first bite and how much more each round.
pub const DAWN: u32 = 10;
pub const DAWN_FIRST: i32 = 30;
pub const DAWN_MORE: i32 = 15;
/// A battle still going after this many rounds is lost.
pub const LAST_ROUND: u32 = 40;
pub const START_ENERGY: i32 = 3;
pub const ENERGY_PER_ROUND: i32 = 2;
pub const MAX_ENERGY: i32 = 10;
pub const OPENING_HAND: usize = 6;
pub const DRAW_PER_ROUND: usize = 3;
pub const MAX_HAND: usize = 12;
pub const CARDS_PER_FIGHTER_PER_ROUND: usize = 4;

/// A boss's own rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Boss {
    /// The Split: two heads, so its first attack each round strikes twice.
    Split,
    /// The Rewind: once, when it first drops under half health, it rewinds
    /// to the health it had two rounds before.
    Rewind,
    /// The First Checkpoint: takes 25% less damage while either guard stands.
    FirstCheckpoint,
}

/// One fighter as it enters a battle.
#[derive(Debug, Clone)]
pub struct Fighter {
    pub name: String,
    pub class: Class,
    /// Ears, mouth, tail, mark (Strays use the same 23 cards).
    pub cards: [&'static Card; 4],
    /// The eye trait (cards.rs TRAITS); Strays have none.
    pub eyes: Option<&'static str>,
    pub stats: Stats,
    /// Health and damage dealt, in percent (100 for Oriens; Strays scale by stage).
    pub health_pct: i32,
    pub damage_pct: i32,
    pub boss: Option<Boss>,
    /// What the apps need to draw it, echoed as is in every view
    /// (e.g. {"kind":"orien","seed":..} or {"kind":"stray","seed":..}).
    pub look: Value,
}

/// Everything a battle starts from. Side 0 is the player, side 1 the
/// computer. Each side has 1 to 3 fighters, front first.
#[derive(Debug, Clone)]
pub struct Setup {
    pub seed: u64,
    pub sides: [Vec<Fighter>; 2],
    /// The class the district weather favours (+5%), adventure only.
    pub weather: Option<Class>,
    /// Night: no daylight bonus for Photosynth, Stargazer eyes +10%.
    pub night: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Won,
    Lost,
}

/// What happened, in order, for the apps to animate. `side` 0 is the
/// player; `slot` 0 is the front of the line.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Event {
    /// A round begins: its number and the player's energy for it.
    Round {
        n: u32,
        energy: i32,
    },
    /// A fighter plays a card. `uid` is the card's id in its side's deck.
    Play {
        side: u8,
        slot: u8,
        card: &'static str,
        uid: u8,
    },
    /// A fighter gains shield (from its own card, Bubble, Halo or Steady).
    Shield {
        side: u8,
        slot: u8,
        amount: i32,
        shield: i32,
    },
    /// An attack lands. `damage` reached health, `blocked` hit the shield;
    /// `hp` and `shield` are what is left. `edge` is 1, 0 or -1.
    Hit {
        side: u8,
        slot: u8,
        from_side: u8,
        from_slot: u8,
        card: &'static str,
        damage: i32,
        blocked: i32,
        hp: i32,
        shield: i32,
        crit: bool,
        edge: i8,
    },
    /// An attack aimed at this fighter misses: why is "hop" or "dazzle".
    Miss {
        side: u8,
        slot: u8,
        why: &'static str,
    },
    /// Damage that isn't an attack: why is "burn", "dawn", "reflect" or "splash".
    Hurt {
        side: u8,
        slot: u8,
        damage: i32,
        hp: i32,
        why: &'static str,
    },
    Heal {
        side: u8,
        slot: u8,
        amount: i32,
        hp: i32,
    },
    /// A status goes on or comes off: "burn", "jam", "gust", "dazzle",
    /// "hop", "reflect", "cheer", "steady" (boss).
    Status {
        side: u8,
        slot: u8,
        status: &'static str,
        on: bool,
    },
    /// It would have been knocked out but stands with 1 health: why is
    /// "second_wind" (sleepy eyes) or "last_stand" (Spirit).
    Stand {
        side: u8,
        slot: u8,
        why: &'static str,
    },
    /// Knocked out: it falls asleep for the rest of the battle.
    Sleep {
        side: u8,
        slot: u8,
    },
    /// A boss rule fires: "split", "rewind".
    Boss {
        side: u8,
        slot: u8,
        what: &'static str,
        hp: i32,
    },
    /// Dawn bites this round, this much to everyone standing (Hurt events follow).
    Dawn {
        damage: i32,
    },
    /// The player's energy changes outside the round start (Glow Up): how much, and now.
    Energy {
        gained: i32,
        energy: i32,
    },
    /// The player draws cards (Stargaze, or the next round's draw).
    Draw {
        count: usize,
    },
    End {
        outcome: Outcome,
    },
}

// What the cards and traits do beyond attack and shield, in percent unless
// said otherwise.
const CHEER: i32 = 20;
const CHEERFUL: i32 = 5;
const STARGAZER: i32 = 10;
const LUCKY: i32 = 10;
const STEADY_EYES: i32 = 5;
const POUNCE: i32 = 20;
const TIGER_RUSH: i32 = 40;
const GUST: i32 = 30;
const REFLECT: i32 = 20;
/// The First Checkpoint's cut while a guard stands.
const GUARDED: i32 = 25;
/// Leaf Blade's extra attack, Ripple's splash and Kindle's burn, in health.
const LEAF_BLADE: i32 = 40;
const SPLASH: i32 = 20;
const BURN: i32 = 20;
const BURN_ROUNDS: u8 = 2;
/// Photosynth heals at night and in daylight.
const PHOTOSYNTH: (i32, i32) = (50, 80);
/// How much the computer blurs its judgement of each card, in percent, so
/// it isn't the same every time (the blur comes from the seed too).
const AI_BLUR: u32 = 10;
/// Cards each fighter may play only once a round.
const ONCE_A_ROUND: [&str; 2] = ["tuck_in", "glow_up"];

// Statuses kept as flags on a fighter (burn counts rounds of its own).
const JAM: u8 = 1;
const GUSTED: u8 = 2;
const DAZZLED: u8 = 4;
const HOP: u8 = 8;
const REFLECTING: u8 = 16;
const CHEERING: u8 = 32;
const STEADY: u8 = 64;
const FLAGS: [(u8, &str); 7] = [
    (JAM, "jam"),
    (GUSTED, "gust"),
    (DAZZLED, "dazzle"),
    (HOP, "hop"),
    (REFLECTING, "reflect"),
    (CHEERING, "cheer"),
    (STEADY, "steady"),
];
/// The statuses that last only for the round they come in.
const ROUND_FLAGS: [u8; 4] = [HOP, REFLECTING, GUSTED, CHEERING];

/// The battle's random numbers: splitmix64, small and the same everywhere.
#[derive(Debug, Clone)]
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A whole number from 0 to n - 1.
    fn below(&mut self, n: u32) -> u32 {
        (((self.next() >> 32) * u64::from(n)) >> 32) as u32
    }

    /// True `pct` times in a hundred.
    fn chance(&mut self, pct: i32) -> bool {
        (self.below(100) as i32) < pct
    }

    fn shuffle<T>(&mut self, list: &mut [T]) {
        for i in (1..list.len()).rev() {
            let j = self.below(i as u32 + 1) as usize;
            list.swap(i, j);
        }
    }
}

/// `x` grown (or shrunk) by `pct` percent.
fn more(x: f64, pct: i32) -> f64 {
    x * f64::from(100 + pct) / 100.0
}

fn whole(x: f64) -> i32 {
    x.round() as i32
}

/// A card in a side's deck: its id, whose card it is, and which.
#[derive(Debug, Clone, Copy)]
struct Held {
    uid: u8,
    slot: u8,
    card: &'static Card,
}

#[derive(Debug, Clone, Default)]
struct Piles {
    /// Drawn from the end.
    deck: Vec<Held>,
    /// Kept in uid order.
    hand: Vec<Held>,
    discard: Vec<Held>,
}

/// A fighter in the battle.
#[derive(Debug, Clone)]
struct Unit {
    f: Fighter,
    max_hp: i32,
    hp: i32,
    shield: i32,
    asleep: bool,
    /// Burn: rounds left and the damage each round.
    burn: u8,
    burn_damage: i32,
    /// Status flags (JAM, GUSTED, ...).
    flags: u8,
    /// Wildcard eyes: its first card of the battle is still to come.
    wild: bool,
    /// Sleepy eyes: its second wind is still to come.
    second_wind: bool,
    /// Its last stand is still to come.
    last_stand: bool,
    /// The Rewind has rewound.
    rewound: bool,
    /// Health at the start of each round so far, for the Rewind.
    past: Vec<i32>,
}

fn max_hp(f: &Fighter) -> i32 {
    (f.stats.health() * f.health_pct / 100).max(1)
}

impl Unit {
    fn new(f: Fighter) -> Unit {
        let max_hp = max_hp(&f);
        Unit {
            wild: f.eyes == Some("mismatch"),
            second_wind: f.eyes == Some("sleepy"),
            f,
            max_hp,
            hp: max_hp,
            shield: 0,
            asleep: false,
            burn: 0,
            burn_damage: 0,
            flags: 0,
            last_stand: true,
            rewound: false,
            past: Vec::new(),
        }
    }

    fn eyes(&self, eyes: &str) -> bool {
        self.f.eyes == Some(eyes)
    }

    fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }

    /// What `card` costs it, `first` when it is its first card this round:
    /// Wildcard makes the first card of the battle free, Jam adds 1.
    fn cost(&self, card: &Card, first: bool) -> i32 {
        let base = if first && self.wild { 0 } else { i32::from(card.energy) };
        base + i32::from(first && self.has(JAM))
    }

    fn statuses(&self) -> Vec<Value> {
        let mut out = Vec::new();
        if self.burn > 0 {
            out.push(json!({"status": "burn", "rounds": self.burn}));
        }
        for (flag, name) in FLAGS {
            if self.has(flag) {
                out.push(json!({"status": name}));
            }
        }
        out
    }

    fn json(&self, slot: u8) -> Value {
        fighter_view(slot, &self.f, self.hp, self.max_hp, self.shield, self.asleep, self.statuses())
    }
}

/// What a knockout comes to.
enum Fate {
    Fine,
    Stand(&'static str),
    Rewind(i32),
    Sleep,
}

/// One round while it is played.
#[derive(Default)]
struct Turn {
    ev: Vec<Event>,
    /// Each side's picks, in the order picked.
    picks: [Vec<Held>; 2],
    /// Grove cards each side picked (Leaf Blade).
    grove: [usize; 2],
    /// Attack cards each fighter has played so far (Focus).
    attacks: [[u8; 3]; 2],
    /// The Split's first attack this round is done.
    split: [[bool; 3]; 2],
    /// Energy Glow Up gives at the end of the round.
    glow: [i32; 2],
}

/// One battle in progress.
#[derive(Debug, Clone)]
pub struct Battle {
    rng: Rng,
    units: [Vec<Unit>; 2],
    piles: [Piles; 2],
    energy: [i32; 2],
    weather: Option<Class>,
    night: bool,
    round: u32,
    outcome: Option<Outcome>,
}

impl Battle {
    /// Sets up the decks from the seed and deals the opening hands.
    pub fn new(setup: Setup) -> Battle {
        let Setup { seed, sides, weather, night } = setup;
        let mut rng = Rng(seed);
        let units = sides.map(|side| side.into_iter().take(3).map(Unit::new).collect::<Vec<_>>());
        let mut piles: [Piles; 2] = Default::default();
        for (side, pile) in piles.iter_mut().enumerate() {
            for (slot, u) in units[side].iter().enumerate() {
                for copy in 0..2 {
                    for (i, &card) in u.f.cards.iter().enumerate() {
                        let uid = (slot * 8 + copy * 4 + i) as u8;
                        pile.deck.push(Held { uid, slot: slot as u8, card });
                    }
                }
            }
            rng.shuffle(&mut pile.deck);
        }
        let mut battle =
            Battle { rng, units, piles, energy: [START_ENERGY; 2], weather, night, round: 1, outcome: None };
        for side in 0..2 {
            battle.draw(side, OPENING_HAND);
            for slot in 0..battle.units[side].len() {
                if battle.guarded(side, slot) {
                    battle.units[side][slot].flags |= STEADY;
                }
            }
        }
        battle.outcome = battle.decided();
        battle
    }

    /// Plays one round: checks the player's picks (card uids from their
    /// hand, in the order they want them played), picks the computer's
    /// cards, resolves everything and deals for the next round. A refused
    /// pick list changes nothing and says why in words the apps show.
    pub fn round(&mut self, picks: &[u8]) -> Result<Vec<Event>> {
        if self.outcome.is_some() {
            bail!("This battle is over.");
        }
        let (mine, my_cost) = self.check(0, picks)?;
        let mut rng = self.rng.clone();
        let wanted = self.choose(1, &mut rng, AI_BLUR);
        self.rng = rng;
        // The computer's picks are checked like the player's; never wrong, but
        // if they were it would pass rather than cheat.
        let (theirs, their_cost) = self.check(1, &wanted).unwrap_or_default();
        let mut t = Turn { picks: [mine, theirs], ..Turn::default() };
        t.ev.push(Event::Round { n: self.round, energy: self.energy[0] });
        self.begin(&mut t, [my_cost, their_cost]);
        self.act(&mut t);
        if self.outcome.is_none() {
            self.end(&mut t);
        }
        self.round += 1;
        Ok(t.ev)
    }

    /// Starts a battle and plays every round in `rounds` again, as kept.
    /// The same seed and picks always give the same battle.
    pub fn replay(setup: Setup, rounds: &[Vec<u8>]) -> Result<(Battle, Vec<Vec<Event>>)> {
        let mut battle = Battle::new(setup);
        let mut logs = Vec::with_capacity(rounds.len());
        for picks in rounds {
            logs.push(battle.round(picks)?);
        }
        Ok((battle, logs))
    }

    /// The round about to be played (1 before any).
    pub fn round_number(&self) -> u32 {
        self.round
    }

    pub fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    /// What the player may see now (never the seed or the computer's hand):
    ///
    /// {"round":3,"energy":7,"energy_max":10,"dawn":10,"night":false,
    ///  "weather":"solar"|null,
    ///  "sides":[[fighter, ...],[fighter, ...]],
    ///  "hand":[{"uid":4,"card":"ram","slot":0,"cost":2}, ...],
    ///  "deck":10,"discard":6,"enemy_hand":5,"outcome":null|"won"|"lost"}
    ///
    /// `cost` is what the card costs now (Jam adds 1 to a jammed fighter's
    /// first card, Wildcard makes its first card of the battle free).
    pub fn view(&self) -> Value {
        let hand: Vec<Value> = self.piles[0]
            .hand
            .iter()
            .map(|h| {
                let cost = self.units[0][usize::from(h.slot)].cost(h.card, true);
                json!({"uid": h.uid, "card": h.card.key, "slot": h.slot, "cost": cost})
            })
            .collect();
        let sides: Vec<Vec<Value>> =
            self.units.iter().map(|side| side.iter().enumerate().map(|(i, u)| u.json(i as u8)).collect()).collect();
        json!({
            "round": self.round,
            "energy": self.energy[0],
            "energy_max": MAX_ENERGY,
            "dawn": DAWN,
            "night": self.night,
            "weather": self.weather.map(Class::key),
            "sides": sides,
            "hand": hand,
            "deck": self.piles[0].deck.len(),
            "discard": self.piles[0].discard.len(),
            "enemy_hand": self.piles[1].hand.len(),
            "outcome": self.outcome,
        })
    }

    // ---- Picks ----

    /// The cards `picks` names from `side`'s hand, in order, and what they
    /// cost together, or why not.
    fn check(&self, side: usize, picks: &[u8]) -> Result<(Vec<Held>, i32)> {
        let mut out: Vec<Held> = Vec::with_capacity(picks.len());
        let mut cost = 0;
        for &uid in picks {
            if out.iter().any(|h| h.uid == uid) {
                bail!("That card is picked twice.");
            }
            let Some(&h) = self.piles[side].hand.iter().find(|h| h.uid == uid) else {
                bail!("That card isn't in your hand.");
            };
            let u = &self.units[side][usize::from(h.slot)];
            if u.asleep {
                bail!("That Orien is asleep.");
            }
            let before = out.iter().filter(|o| o.slot == h.slot).count();
            if before >= CARDS_PER_FIGHTER_PER_ROUND {
                bail!("An Orien can play at most 4 cards a round.");
            }
            if ONCE_A_ROUND.contains(&h.card.key) && out.iter().any(|o| o.slot == h.slot && o.card.key == h.card.key) {
                bail!("Each Orien can play Tuck In and Glow Up once a round.");
            }
            cost += u.cost(h.card, before == 0);
            out.push(h);
        }
        if cost > self.energy[side] {
            bail!("Not enough energy.");
        }
        Ok((out, cost))
    }

    /// Picks for `side`, as the computer plays it: weighs every card in hand
    /// by what it would do now for its energy (blurred by up to `noise`
    /// percent), then takes the best that still fit. Prefers attacks, shields
    /// and heals a fighter that is low, Sunburst when several enemies stand,
    /// and never picks what `check` would refuse.
    fn choose(&self, side: usize, rng: &mut Rng, noise: u32) -> Vec<u8> {
        let foe = 1 - side;
        let foes = self.standing(foe);
        let (Some(&front), Some(&back)) = (foes.first(), foes.last()) else {
            return Vec::new();
        };
        let allies = self.standing(side);
        let weakest = self.weakest(side);
        let need = |slot: usize| {
            let u = &self.units[side][slot];
            let left = f64::from(u.hp) / f64::from(u.max_hp);
            if left < 0.35 {
                1.0
            } else if left < 0.6 {
                0.6
            } else {
                0.2
            }
        };
        let groves = self.piles[side].hand.iter().filter(|h| h.card.class == Class::Grove).count();
        let mut options: Vec<(f64, Held)> = Vec::new();
        for &h in &self.piles[side].hand {
            let slot = usize::from(h.slot);
            let u = &self.units[side][slot];
            if u.asleep {
                continue;
            }
            let c = h.card;
            let mut value = 0.0;
            if c.attack > 0 {
                let attack = c.attack + if c.key == "leaf_blade" && groves >= 2 { LEAF_BLADE / 2 } else { 0 };
                let hit = |target: usize| {
                    let d = &self.units[foe][target];
                    let mut x = f64::from(attack) * f64::from(u.f.damage_pct) / 100.0;
                    x = more(x, i32::from(c.class.edge(d.f.class)) * EDGE_BONUS);
                    if c.class == u.f.class {
                        x = more(x, SAME_CLASS_BONUS);
                    }
                    if c.key == "pounce" && d.hp == d.max_hp {
                        x = more(x, POUNCE);
                    }
                    if c.key == "tiger_rush" && u.hp * 2 < u.max_hp {
                        x = more(x, TIGER_RUSH);
                    }
                    x.min(f64::from(d.hp + d.shield) * 1.2)
                };
                value += match c.key {
                    "sunburst" => {
                        let all: f64 = foes.iter().map(|&t| hit(t)).sum();
                        if foes.len() > 1 { all * 1.2 } else { all }
                    }
                    "comet_trail" => hit(back),
                    _ => hit(front),
                };
            }
            if c.shield > 0 {
                let wanted = match c.key {
                    "bubble" => weakest.map_or(0.0, need),
                    "halo" => allies.iter().map(|&a| need(a)).sum(),
                    _ => need(slot),
                };
                value += f64::from(c.shield) * wanted;
            }
            let missing = f64::from(u.max_hp - u.hp);
            value += match c.key {
                "photosynth" => missing.min(f64::from(if self.night { PHOTOSYNTH.0 } else { PHOTOSYNTH.1 })),
                "nibble" => missing.min(40.0) * 0.5,
                "hop_away" => 60.0 * need(slot),
                "glow_up" => 45.0,
                "stargaze" => 25.0,
                "dazzle" => 30.0,
                "kindle" => 30.0,
                "static_ping" | "gust" | "beam" => 15.0,
                "ripple" if foes.len() > 1 => 15.0,
                "belly_bounce" => 10.0,
                _ => 0.0,
            };
            let cost = f64::from(c.energy).max(0.5);
            let blur = if noise > 0 { f64::from(rng.below(2 * noise + 1)) - f64::from(noise) } else { 0.0 };
            options.push((value / cost * (1.0 + blur / 100.0), h));
        }
        options.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.uid.cmp(&b.1.uid)));
        let mut energy = self.energy[side];
        let mut picks: Vec<Held> = Vec::new();
        for (value, h) in options {
            if value <= 0.0 {
                continue;
            }
            let before = picks.iter().filter(|p| p.slot == h.slot).count();
            if before >= CARDS_PER_FIGHTER_PER_ROUND
                || ONCE_A_ROUND.contains(&h.card.key)
                    && picks.iter().any(|p| p.slot == h.slot && p.card.key == h.card.key)
            {
                continue;
            }
            let cost = self.units[side][usize::from(h.slot)].cost(h.card, before == 0);
            if cost <= energy {
                energy -= cost;
                picks.push(h);
            }
        }
        picks.iter().map(|h| h.uid).collect()
    }

    // ---- Resolving a round ----

    /// Pays for the picks, then raises every shield picked this round and
    /// the statuses that start with it (Hop Away, Belly Bounce).
    fn begin(&mut self, t: &mut Turn, cost: [i32; 2]) {
        for (side, cost) in cost.into_iter().enumerate() {
            self.energy[side] -= cost;
            let mut first = [true; 3];
            for h in t.picks[side].clone() {
                let slot = usize::from(h.slot);
                self.piles[side].hand.retain(|x| x.uid != h.uid);
                if h.card.class == Class::Grove {
                    t.grove[side] += 1;
                }
                if std::mem::take(&mut first[slot]) {
                    self.units[side][slot].wild = false;
                    self.set(t, side, slot, JAM, false);
                }
            }
            for u in &mut self.units[side] {
                u.past.push(u.hp);
            }
        }
        for side in 0..2 {
            for h in t.picks[side].clone() {
                let slot = usize::from(h.slot);
                let card = h.card;
                if card.shield > 0 {
                    let mut amount = card.shield * self.units[side][slot].f.health_pct / 100;
                    if self.units[side][slot].eyes("round") {
                        amount = whole(more(f64::from(amount), STEADY_EYES));
                    }
                    let to = match card.key {
                        "bubble" => self.weakest(side).into_iter().collect(),
                        "halo" => self.standing(side),
                        _ => vec![slot],
                    };
                    for ally in to {
                        let u = &mut self.units[side][ally];
                        u.shield += amount;
                        t.ev.push(Event::Shield { side: side as u8, slot: ally as u8, amount, shield: u.shield });
                    }
                }
                match card.key {
                    "hop_away" => self.set(t, side, slot, HOP, true),
                    "belly_bounce" => self.set(t, side, slot, REFLECTING, true),
                    _ => {}
                }
            }
        }
    }

    /// Everyone with picks acts in turn: Slipstream first, then Speed, then
    /// Spirit, then the seed.
    fn act(&mut self, t: &mut Turn) {
        let mut order = Vec::new();
        for side in 0..2 {
            for slot in 0..self.units[side].len() {
                let mine: Vec<Held> = t.picks[side].iter().filter(|h| usize::from(h.slot) == slot).copied().collect();
                if mine.is_empty() {
                    continue;
                }
                let quick = mine.iter().any(|h| h.card.key == "slipstream");
                let s = self.units[side][slot].f.stats;
                order.push(((quick, s.speed, s.spirit, self.rng.below(1 << 20)), side, slot, mine));
            }
        }
        order.sort_by_key(|o| std::cmp::Reverse(o.0));
        for (_, side, slot, mine) in order {
            for h in mine {
                if self.outcome.is_some() || self.units[side][slot].asleep {
                    break;
                }
                self.play(t, side, slot, h);
            }
        }
    }

    fn play(&mut self, t: &mut Turn, side: usize, slot: usize, h: Held) {
        let card = h.card;
        t.ev.push(Event::Play { side: side as u8, slot: slot as u8, card: card.key, uid: h.uid });
        // An ally's Beam cheers the next card anyone else on its side plays.
        let cheered = match (0..self.units[side].len()).find(|&a| a != slot && self.units[side][a].has(CHEERING)) {
            Some(ally) => {
                self.set(t, side, ally, CHEERING, false);
                true
            }
            None => false,
        };
        if card.attack > 0 {
            self.attack(t, side, slot, card, cheered);
        }
        if self.outcome.is_some() {
            return;
        }
        match card.key {
            "photosynth" => {
                let amount = if self.night { PHOTOSYNTH.0 } else { PHOTOSYNTH.1 };
                self.heal(t, side, slot, amount * self.units[side][slot].f.health_pct / 100);
            }
            "stargaze" => {
                let drawn = self.draw(side, 1);
                if side == 0 && drawn > 0 {
                    t.ev.push(Event::Draw { count: drawn });
                }
            }
            "glow_up" => t.glow[side] += 1,
            "beam" if !self.units[side][slot].asleep => self.set(t, side, slot, CHEERING, true),
            _ => {}
        }
    }

    fn attack(&mut self, t: &mut Turn, side: usize, slot: usize, card: &'static Card, cheered: bool) {
        let foe = 1 - side;
        t.attacks[side][slot] += 1;
        let twice =
            self.units[side][slot].f.boss == Some(Boss::Split) && !std::mem::replace(&mut t.split[side][slot], true);
        if self.units[side][slot].has(DAZZLED) {
            self.set(t, side, slot, DAZZLED, false);
            for target in self.targets(foe, card) {
                t.ev.push(Event::Miss { side: foe as u8, slot: target as u8, why: "dazzle" });
            }
            return;
        }
        let mut lift = self.lift(side, slot, card, cheered, t.attacks[side][slot] >= 2);
        if self.units[side][slot].has(GUSTED) {
            lift = more(lift, -GUST);
            self.set(t, side, slot, GUSTED, false);
        }
        let attack = card.attack + if card.key == "leaf_blade" && t.grove[side] >= 2 { LEAF_BLADE } else { 0 };
        for strike in 0..if twice { 2 } else { 1 } {
            if strike == 1 {
                if self.outcome.is_some() || self.units[side][slot].asleep {
                    return;
                }
                let hp = self.units[side][slot].hp;
                t.ev.push(Event::Boss { side: side as u8, slot: slot as u8, what: "split", hp });
            }
            for target in self.targets(foe, card) {
                if self.outcome.is_some() || self.units[side][slot].asleep {
                    return;
                }
                self.strike(t, (side, slot), (foe, target), card, attack, lift);
            }
        }
    }

    /// What an attack is multiplied by before the defender counts.
    fn lift(&self, side: usize, slot: usize, card: &Card, cheered: bool, combo: bool) -> f64 {
        let u = &self.units[side][slot];
        let mut x = f64::from(u.f.damage_pct) / 100.0;
        if card.class == u.f.class {
            x = more(x, SAME_CLASS_BONUS);
        }
        if self.weather == Some(u.f.class) {
            x = more(x, WEATHER_BONUS);
        }
        if cheered {
            x = more(x, CHEER);
        }
        for (i, ally) in self.units[side].iter().enumerate() {
            if i != slot && !ally.asleep && ally.eyes("happy") {
                x = more(x, CHEERFUL);
            }
        }
        if self.night && u.eyes("star") {
            x = more(x, STARGAZER);
        }
        if combo {
            x *= 1.0 + f64::from(u.f.stats.focus) / 300.0;
        }
        if card.key == "tiger_rush" && u.hp * 2 < u.max_hp {
            x = more(x, TIGER_RUSH);
        }
        x
    }

    /// One attack on one defender, and all that follows from it.
    fn strike(
        &mut self,
        t: &mut Turn,
        from: (usize, usize),
        to: (usize, usize),
        card: &'static Card,
        attack: i32,
        lift: f64,
    ) {
        let ((side, slot), (foe, target)) = (from, to);
        if self.units[foe][target].asleep {
            return;
        }
        if self.units[foe][target].has(HOP) {
            self.set(t, foe, target, HOP, false);
            t.ev.push(Event::Miss { side: foe as u8, slot: target as u8, why: "hop" });
            return;
        }
        let (a, d) = (&self.units[side][slot], &self.units[foe][target]);
        let edge = card.class.edge(d.f.class);
        let mut x = more(lift, i32::from(edge) * EDGE_BONUS);
        if card.key == "pounce" && d.hp == d.max_hp {
            x = more(x, POUNCE);
        }
        if d.has(STEADY) {
            x = more(x, -GUARDED);
        }
        let crit = self.rng.chance(a.f.stats.spirit / 4 + if a.eyes("sparkle") { LUCKY } else { 0 });
        if crit {
            x *= 1.5;
        }
        let damage = whole(f64::from(attack) * x).max(1);
        // The shield takes it first; Ram ignores half of it, Sharpshooter a fifth.
        let mut open = 1.0;
        if card.key == "ram" {
            open *= 0.5;
        }
        if a.eyes("cyclops") {
            open *= 0.8;
        }
        let blocked = damage.min(whole(f64::from(d.shield) * open));
        let reflect = d.has(REFLECTING);
        self.units[foe][target].shield -= blocked;
        let through = damage - blocked;
        let (hp, fate) = self.harm(foe, target, through);
        let shield = self.units[foe][target].shield;
        t.ev.push(Event::Hit {
            side: foe as u8,
            slot: target as u8,
            from_side: side as u8,
            from_slot: slot as u8,
            card: card.key,
            damage: through,
            blocked,
            hp,
            shield,
            crit,
            edge,
        });
        self.fate(t, foe, target, fate);
        if self.outcome.is_some() {
            return;
        }
        let pct = self.units[side][slot].f.damage_pct;
        if !self.units[foe][target].asleep {
            match card.key {
                "static_ping" => self.set(t, foe, target, JAM, true),
                "gust" => self.set(t, foe, target, GUSTED, true),
                "dazzle" => self.set(t, foe, target, DAZZLED, true),
                "kindle" => {
                    let d = &mut self.units[foe][target];
                    let fresh = d.burn == 0;
                    d.burn = BURN_ROUNDS;
                    d.burn_damage = d.burn_damage.max(BURN * pct / 100);
                    if fresh {
                        t.ev.push(Event::Status { side: foe as u8, slot: target as u8, status: "burn", on: true });
                    }
                }
                _ => {}
            }
        }
        if card.key == "nibble" {
            self.heal(t, side, slot, through / 2);
        }
        if card.key == "ripple" {
            let n = self.units[foe].len();
            let next = (target + 1..n).find(|&i| !self.units[foe][i].asleep);
            if let Some(beside) = next.or_else(|| (0..target).rev().find(|&i| !self.units[foe][i].asleep)) {
                self.hurt(t, foe, beside, SPLASH * pct / 100, "splash");
            }
        }
        if reflect && !self.units[side][slot].asleep && self.outcome.is_none() {
            self.hurt(t, side, slot, whole(f64::from(through) * f64::from(REFLECT) / 100.0), "reflect");
        }
    }

    /// Who an attack with `card` aims at on side `foe`, in order.
    fn targets(&self, foe: usize, card: &Card) -> Vec<usize> {
        let up = self.standing(foe);
        match card.key {
            "sunburst" => up,
            "comet_trail" => up.last().copied().into_iter().collect(),
            _ => up.first().copied().into_iter().collect(),
        }
    }

    /// Burns, Dawn, the round's shields and statuses going, Glow Up's
    /// energy, the next draw and the next round's energy.
    fn end(&mut self, t: &mut Turn) {
        for side in 0..2 {
            for slot in 0..self.units[side].len() {
                let u = &mut self.units[side][slot];
                if u.asleep || u.burn == 0 {
                    continue;
                }
                u.burn -= 1;
                let damage = u.burn_damage;
                self.hurt(t, side, slot, damage, "burn");
                if self.outcome.is_some() {
                    return;
                }
                let u = &mut self.units[side][slot];
                if !u.asleep && u.burn == 0 {
                    u.burn_damage = 0;
                    t.ev.push(Event::Status { side: side as u8, slot: slot as u8, status: "burn", on: false });
                }
            }
        }
        if self.round >= DAWN {
            let damage = DAWN_FIRST + DAWN_MORE * (self.round - DAWN) as i32;
            t.ev.push(Event::Dawn { damage });
            for side in 0..2 {
                for slot in 0..self.units[side].len() {
                    if !self.units[side][slot].asleep {
                        self.hurt(t, side, slot, damage, "dawn");
                        if self.outcome.is_some() {
                            return;
                        }
                    }
                }
            }
        }
        for side in 0..2 {
            for slot in 0..self.units[side].len() {
                self.units[side][slot].shield = 0;
                for flag in ROUND_FLAGS {
                    self.set(t, side, slot, flag, false);
                }
            }
            if t.glow[side] > 0 {
                let before = self.energy[side];
                self.energy[side] = (before + t.glow[side]).min(MAX_ENERGY);
                if side == 0 && self.energy[0] > before {
                    t.ev.push(Event::Energy { gained: self.energy[0] - before, energy: self.energy[0] });
                }
            }
            // Played cards go to the discard pile; a sleeper's are out of play.
            for h in std::mem::take(&mut t.picks[side]) {
                if !self.units[side][usize::from(h.slot)].asleep {
                    self.piles[side].discard.push(h);
                }
            }
        }
        if self.round >= LAST_ROUND {
            self.outcome = Some(Outcome::Lost);
            t.ev.push(Event::End { outcome: Outcome::Lost });
            return;
        }
        let drawn = self.draw(0, DRAW_PER_ROUND);
        if drawn > 0 {
            t.ev.push(Event::Draw { count: drawn });
        }
        self.draw(1, DRAW_PER_ROUND);
        for energy in &mut self.energy {
            *energy = (*energy + ENERGY_PER_ROUND).min(MAX_ENERGY);
        }
    }

    // ---- Health ----

    /// Takes `amount` off a fighter's health and says what comes of it,
    /// with the health the event shows.
    fn harm(&mut self, side: usize, slot: usize, amount: i32) -> (i32, Fate) {
        let round = self.round as usize;
        let u = &mut self.units[side][slot];
        u.hp -= amount;
        if u.f.boss == Some(Boss::Rewind) && !u.rewound && u.hp * 2 < u.max_hp {
            // Back to its health at the start of the round two rounds ago.
            u.rewound = true;
            let shown = u.hp.max(0);
            let then = if round >= 3 { u.past.get(round - 3).copied().unwrap_or(u.max_hp) } else { u.max_hp };
            u.hp = then.max(u.hp).max(1);
            return (shown, Fate::Rewind(u.hp));
        }
        if u.hp > 0 {
            return (u.hp, Fate::Fine);
        }
        if u.last_stand && -u.hp < u.f.stats.spirit {
            u.last_stand = false;
            u.hp = 1;
            return (1, Fate::Stand("last_stand"));
        }
        if u.second_wind {
            u.second_wind = false;
            u.hp = 1;
            return (1, Fate::Stand("second_wind"));
        }
        u.hp = 0;
        (0, Fate::Sleep)
    }

    /// Tells the apps what a knockout came to (after the hit that caused it).
    fn fate(&mut self, t: &mut Turn, side: usize, slot: usize, fate: Fate) {
        let (s, i) = (side as u8, slot as u8);
        match fate {
            Fate::Fine => {}
            Fate::Stand(why) => t.ev.push(Event::Stand { side: s, slot: i, why }),
            Fate::Rewind(hp) => t.ev.push(Event::Boss { side: s, slot: i, what: "rewind", hp }),
            Fate::Sleep => self.sleep(t, side, slot),
        }
    }

    /// Damage that isn't an attack: burn, Dawn, reflect, splash.
    fn hurt(&mut self, t: &mut Turn, side: usize, slot: usize, amount: i32, why: &'static str) {
        let u = &self.units[side][slot];
        let amount = if why != "dawn" && u.has(STEADY) { whole(more(f64::from(amount), -GUARDED)) } else { amount };
        if amount <= 0 || u.asleep {
            return;
        }
        let (hp, fate) = self.harm(side, slot, amount);
        t.ev.push(Event::Hurt { side: side as u8, slot: slot as u8, damage: amount, hp, why });
        self.fate(t, side, slot, fate);
    }

    fn heal(&mut self, t: &mut Turn, side: usize, slot: usize, amount: i32) {
        let u = &mut self.units[side][slot];
        let amount = amount.min(u.max_hp - u.hp);
        if u.asleep || amount <= 0 {
            return;
        }
        u.hp += amount;
        t.ev.push(Event::Heal { side: side as u8, slot: slot as u8, amount, hp: u.hp });
    }

    /// Knocked out: it falls asleep, its statuses go and its cards leave
    /// play (out of the hand, and skipped from the deck and discard pile).
    fn sleep(&mut self, t: &mut Turn, side: usize, slot: usize) {
        let u = &mut self.units[side][slot];
        u.asleep = true;
        u.hp = 0;
        u.shield = 0;
        u.burn = 0;
        u.burn_damage = 0;
        u.flags = 0;
        t.ev.push(Event::Sleep { side: side as u8, slot: slot as u8 });
        let piles = &mut self.piles[side];
        for pile in [&mut piles.deck, &mut piles.hand, &mut piles.discard] {
            pile.retain(|h| usize::from(h.slot) != slot);
        }
        for i in 0..self.units[side].len() {
            let on = self.guarded(side, i);
            self.set(t, side, i, STEADY, on);
        }
        if let Some(outcome) = self.decided() {
            self.outcome = Some(outcome);
            t.ev.push(Event::End { outcome });
        }
    }

    // ---- Small helpers ----

    /// Whoever has nobody standing loses; the player first.
    fn decided(&self) -> Option<Outcome> {
        let down = |side: usize| self.units[side].iter().all(|u| u.asleep);
        if down(0) {
            Some(Outcome::Lost)
        } else if down(1) {
            Some(Outcome::Won)
        } else {
            None
        }
    }

    /// The First Checkpoint with a guard still standing beside it.
    fn guarded(&self, side: usize, slot: usize) -> bool {
        let u = &self.units[side][slot];
        u.f.boss == Some(Boss::FirstCheckpoint)
            && !u.asleep
            && self.units[side].iter().enumerate().any(|(i, o)| i != slot && !o.asleep)
    }

    fn standing(&self, side: usize) -> Vec<usize> {
        (0..self.units[side].len()).filter(|&i| !self.units[side][i].asleep).collect()
    }

    /// The standing fighter on `side` with the least health left for its
    /// size (the front-most of equals).
    fn weakest(&self, side: usize) -> Option<usize> {
        let units = &self.units[side];
        self.standing(side).into_iter().min_by(|&a, &b| {
            let (a, b) = (&units[a], &units[b]);
            (i64::from(a.hp) * i64::from(b.max_hp)).cmp(&(i64::from(b.hp) * i64::from(a.max_hp)))
        })
    }

    /// Turns a status flag on or off, telling the apps when it changes.
    fn set(&mut self, t: &mut Turn, side: usize, slot: usize, flag: u8, on: bool) {
        let u = &mut self.units[side][slot];
        if u.has(flag) == on {
            return;
        }
        u.flags ^= flag;
        let status = FLAGS.iter().find(|(f, _)| *f == flag).map_or("", |(_, name)| name);
        t.ev.push(Event::Status { side: side as u8, slot: slot as u8, status, on });
    }

    /// Draws up to `n` cards into `side`'s hand, never past `MAX_HAND`,
    /// shuffling the discard pile back in when the deck runs out. Returns
    /// how many it drew.
    fn draw(&mut self, side: usize, n: usize) -> usize {
        let mut drawn = 0;
        while drawn < n && self.piles[side].hand.len() < MAX_HAND {
            let piles = &mut self.piles[side];
            if piles.deck.is_empty() {
                if piles.discard.is_empty() {
                    break;
                }
                piles.deck = std::mem::take(&mut piles.discard);
                self.rng.shuffle(&mut self.piles[side].deck);
            }
            let piles = &mut self.piles[side];
            let Some(h) = piles.deck.pop() else { break };
            let at = piles.hand.partition_point(|x| x.uid < h.uid);
            piles.hand.insert(at, h);
            drawn += 1;
        }
        drawn
    }
}

/// A fighter as the apps see it, at full health before a battle or now in
/// one:
///
/// {"slot":0,"name":"Epoch","class":"ember","cards":["ram","nibble","tuck_in","tiger_rush"],
///  "eyes":"sleepy"|null,"stats":{"vigor":..,"speed":..,"spirit":..,"focus":..},
///  "hp":380,"max_hp":420,"shield":0,"asleep":false,
///  "statuses":[{"status":"burn","rounds":2},{"status":"jam"}],
///  "boss":null|"split"|"rewind"|"first_checkpoint","look":{...}}
pub fn fighter_json(slot: u8, fighter: &Fighter) -> Value {
    let hp = max_hp(fighter);
    fighter_view(slot, fighter, hp, hp, 0, false, Vec::new())
}

fn fighter_view(slot: u8, f: &Fighter, hp: i32, max_hp: i32, shield: i32, asleep: bool, statuses: Vec<Value>) -> Value {
    json!({
        "slot": slot,
        "name": f.name,
        "class": f.class.key(),
        "cards": f.cards.iter().map(|c| c.key).collect::<Vec<_>>(),
        "eyes": f.eyes,
        "stats": f.stats,
        "hp": hp,
        "max_hp": max_hp,
        "shield": shield,
        "asleep": asleep,
        "statuses": statuses,
        "boss": f.boss,
        "look": f.look,
    })
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
