//! One battle, run by the Market from a seed and the player's picks.
//!
//! The public API below is the contract the adventure, routes and apps
//! build against; keep every public name, field and JSON shape as written.
//!
//! Rules: a turn-based duel in the manner of the handheld monster games,
//! with no creatures and no art of anyone else's. Each side has one to
//! three Oriens and one of them is in the arena; the rest wait on the
//! bench. Each turn the player picks ONE number: 0 to 3 uses that move of
//! the Orien in the arena (ears, mouth, tail, mark, as `Fighter::cards`),
//! 4 to 6 swaps in the Orien at slot 0 to 2. The computer picks too, and
//! then the turn plays out:
//!
//! - Swaps go first (player, then computer). Then the two moves, the
//!   higher priority first; equal priorities by Speed, then Spirit, then
//!   the seed. A slowed Orien has 1 less priority for the turn, and a
//!   Wildcard's first move of the battle 1 more.
//! - Every move has a number of uses, like PP, spent when it is used. With
//!   all four at 0, pick 0 plays Scuffle (power 40, own class, no effect).
//! - A move's damage is its power times the attacker's `damage_pct`, then:
//!   x1.5 with the class edge on the defender, x0.65 against it, +20% for a
//!   move of the attacker's own class, +5% when the weather favours the
//!   attacker's class, +10% for Stargazer eyes at night, +5% for each other
//!   Cheerful Orien of its side still standing (arena or bench), +Focus/4 %,
//!   x1.5 on a critical hit (chance Spirit/4 %, +10 for Lucky eyes; Stargaze
//!   makes the next one sure), then the move's own bonus (Pounce, Leaf Blade,
//!   Tiger Rush), the user's cheer (+25%), charge (+60%), weakened (-30%) or
//!   lulled (-50%), and the defender's Tuck In (x0.5) and Steady eyes (-5%).
//!   Rounded, at least 1 when it hits. Health is the Orien's Vigor health
//!   times its `health_pct`. Cheer, charge, weakened, lulled and insight
//!   last until the Orien's next attack.
//! - A move that does damage is an attack; Hop Away dodges every attack of
//!   the turn (not a Sharpshooter's) and a dazzled Orien's next attack
//!   misses. Hop Away and Tuck In fail when used two turns in a row.
//! - Burn takes 8% of the Orien's health at the end of each of 3 turns
//!   (only while it is in the arena). From turn 12 (Dawn) every Orien still
//!   standing, bench too, loses 30 health at the end of the turn, 15 more
//!   each turn after. Turn 40 over and still going: the player loses.
//! - A knocked-out Orien falls asleep for the rest of the battle (Second
//!   wind eyes: once, it stands on 1 health instead). The computer sends in
//!   its next Orien at once; if the player's Orien falls, the next step is a
//!   forced swap (`must_swap`): a pick of 4 to 6, free, the computer does
//!   nothing. The battle ends when a side has nobody standing; both falling
//!   together counts as the player losing.
//! - Bosses: the Split strikes twice for 60% each, the Rewind goes back to
//!   the health it had two turns before the first time it drops under half,
//!   the First Checkpoint takes 25% less while another of its team stands.
//! - Everything random (turn ties, critical hits, the computer's picks)
//!   comes from the battle's own generator, seeded only from `Setup::seed`:
//!   the same setup and picks always give the same battle.

use anyhow::{Result, bail};
use serde::Serialize;
use serde_json::{Value, json};

use super::cards::{Card, Class, EDGE_BONUS, EDGE_PENALTY, SAME_CLASS_BONUS, Stats, WEATHER_BONUS, scuffle};

/// The turn Dawn starts, its first bite and how much more each turn.
pub const DAWN: u32 = 12;
pub const DAWN_FIRST: i32 = 30;
pub const DAWN_MORE: i32 = 15;
/// A battle still going after this many turns is lost.
pub const LAST_ROUND: u32 = 40;

/// A boss's own rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Boss {
    /// The Split: two heads, so its attacks strike twice for 60% each.
    Split,
    /// The Rewind: once, when it first drops under half health, it rewinds
    /// to the health it had two turns before.
    Rewind,
    /// The First Checkpoint: takes 25% less damage while another of its
    /// team stands.
    FirstCheckpoint,
}

/// One fighter as it enters a battle.
#[derive(Debug, Clone)]
pub struct Fighter {
    pub name: String,
    pub class: Class,
    /// Ears, mouth, tail, mark (Strays use the same 23 moves).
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
/// computer. Each side has 1 to 3 fighters; slot 0 goes first.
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
/// player; `slot` is the Orien's place in its team.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Event {
    /// A turn begins.
    Turn {
        n: u32,
    },
    /// `slot` comes into the arena, `from` leaves it (forced swaps too).
    Swap {
        side: u8,
        slot: u8,
        from: u8,
    },
    /// "X used Y". `uses` is what is left after, for the player's side; -1
    /// for the computer's.
    Move {
        side: u8,
        slot: u8,
        card: &'static str,
        uses: i32,
    },
    /// An attack lands on `side`/`slot`. `damage` reached health, `hp` is
    /// what is left. `edge` is 1, 0 or -1.
    Hit {
        side: u8,
        slot: u8,
        from_side: u8,
        from_slot: u8,
        card: &'static str,
        damage: i32,
        hp: i32,
        crit: bool,
        edge: i8,
    },
    /// The attacker `side`/`slot` misses: why is "dodge" or "dazzle".
    Miss {
        side: u8,
        slot: u8,
        why: &'static str,
    },
    /// A status goes on or comes off: "burn", "slow", "weak", "dazzle",
    /// "dodge", "guard", "reflect", "cheer", "charge", "crit", "steady".
    Status {
        side: u8,
        slot: u8,
        status: &'static str,
        on: bool,
    },
    /// Damage that isn't an attack: why is "burn", "dawn", "reflect" or "recoil".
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
    /// It would have been knocked out but stands with 1 health: why is "second_wind".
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
    /// A move that can't be used twice in a row failed.
    Fail {
        side: u8,
        slot: u8,
        why: &'static str,
    },
    /// Dawn bites this turn, this much to everyone standing (Hurt events follow).
    Dawn {
        damage: i32,
    },
    End {
        outcome: Outcome,
    },
}

// What the moves and traits do beyond their power, in percent unless said
// otherwise.
const CHEER: i32 = 25;
const CHARGE: i32 = 60;
const CHEERFUL: i32 = 5;
const STARGAZER: i32 = 10;
const LUCKY: i32 = 10;
const STEADY_EYES: i32 = -5;
const POUNCE: i32 = 30;
const LEAF_BLADE: i32 = 30;
const TIGER_RUSH: i32 = 40;
/// What a Gust and a Puffball take off the target's next attack.
const GUST: i32 = 30;
const PUFFBALL: i32 = 50;
/// The First Checkpoint's cut while a guard stands.
const GUARDED: i32 = 25;
/// Each of the Split's two strikes, in percent of an attack.
const SPLIT: f64 = 0.6;
/// Burn: percent of the Orien's health, and for how many turns.
const BURN: i32 = 8;
const BURN_TURNS: u8 = 3;
/// What Photosynth (night, daylight), Bubble and Halo heal, in percent.
const PHOTOSYNTH: (i32, i32) = (40, 55);
const BUBBLE: i32 = 20;
const HALO: i32 = 25;
/// How much the computer blurs its judgement of each move, in percent, so
/// it isn't the same every time (the blur comes from the seed too).
const AI_BLUR: u32 = 10;
/// The pick that plays Scuffle in the engine's own words.
const SCUFFLE: usize = 4;

// Statuses kept as flags on a fighter (burn, slow and weak count turns).
const DAZZLED: u16 = 1;
const DODGE: u16 = 2;
const GUARD: u16 = 4;
const REFLECT: u16 = 8;
const CHEERING: u16 = 16;
const CHARGED: u16 = 32;
const INSIGHT: u16 = 64;
const STEADY: u16 = 128;
const FLAGS: [(u16, &str); 8] = [
    (DAZZLED, "dazzle"),
    (DODGE, "dodge"),
    (GUARD, "guard"),
    (REFLECT, "reflect"),
    (CHEERING, "cheer"),
    (CHARGED, "charge"),
    (INSIGHT, "crit"),
    (STEADY, "steady"),
];
/// The statuses that last only for the turn they come in.
const TURN_FLAGS: [u16; 3] = [DODGE, GUARD, REFLECT];
/// What an attack uses up when it is made.
const NEXT_ATTACK: [u16; 3] = [CHEERING, CHARGED, INSIGHT];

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
}

/// `x` grown (or shrunk) by `pct` percent.
fn more(x: f64, pct: i32) -> f64 {
    x * f64::from(100 + pct) / 100.0
}

fn whole(x: f64) -> i32 {
    x.round() as i32
}

/// A fighter in the battle.
#[derive(Debug, Clone)]
struct Unit {
    f: Fighter,
    max_hp: i32,
    hp: i32,
    asleep: bool,
    /// Uses left of each of its four moves.
    uses: [i32; 4],
    /// Burn: turns left. Slow: turns it is felt (2 when it lands, so the
    /// next whole turn is slowed). Weak: percent its next attack loses.
    burn: u8,
    slow: u8,
    weak: i32,
    /// Status flags (DAZZLED, DODGE, ...).
    flags: u16,
    /// Wildcard eyes: its first move of the battle is still to come.
    wild: bool,
    /// Sleepy eyes: its second wind is still to come.
    second_wind: bool,
    /// The Rewind has rewound.
    rewound: bool,
    /// Health at the start of each turn so far, for the Rewind.
    past: Vec<i32>,
    /// The move it used this turn, and last turn.
    this: Option<&'static str>,
    last: Option<&'static str>,
}

fn max_hp(f: &Fighter) -> i32 {
    (f.stats.health() * f.health_pct / 100).max(1)
}

fn full_uses(f: &Fighter) -> [i32; 4] {
    f.cards.map(|c| i32::from(c.uses))
}

impl Unit {
    fn new(f: Fighter) -> Unit {
        let max_hp = max_hp(&f);
        Unit {
            wild: f.eyes == Some("mismatch"),
            second_wind: f.eyes == Some("sleepy"),
            uses: full_uses(&f),
            f,
            max_hp,
            hp: max_hp,
            asleep: false,
            burn: 0,
            slow: 0,
            weak: 0,
            flags: 0,
            rewound: false,
            past: Vec::new(),
            this: None,
            last: None,
        }
    }

    fn eyes(&self, eyes: &str) -> bool {
        self.f.eyes == Some(eyes)
    }

    fn has(&self, flag: u16) -> bool {
        self.flags & flag != 0
    }

    fn statuses(&self) -> Vec<Value> {
        let mut out = Vec::new();
        if self.burn > 0 {
            out.push(json!({"status": "burn", "rounds": self.burn}));
        }
        if self.slow > 0 {
            out.push(json!({"status": "slow"}));
        }
        if self.weak > 0 {
            out.push(json!({"status": "weak"}));
        }
        for (flag, name) in FLAGS {
            if self.has(flag) {
                out.push(json!({"status": name}));
            }
        }
        out
    }

    fn all_out(&self) -> bool {
        self.uses.iter().all(|&u| u <= 0)
    }

    /// The share of its health it has left, 0 to 1.
    fn left(&self) -> f64 {
        f64::from(self.hp) / f64::from(self.max_hp)
    }
}

/// What a knockout comes to.
enum Fate {
    Fine,
    Stand(&'static str),
    Rewind(i32),
    Sleep,
}

/// What a side does in a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    /// Use move 0 to 3 (4: Scuffle).
    Move(usize),
    /// Swap in the Orien at this slot.
    Swap(usize),
}

/// One battle in progress.
#[derive(Debug, Clone)]
pub struct Battle {
    rng: Rng,
    units: [Vec<Unit>; 2],
    /// Who is in the arena on each side.
    active: [usize; 2],
    weather: Option<Class>,
    night: bool,
    /// Steps played so far + 1 (a forced swap is a step), and the turn.
    step: u32,
    turn: u32,
    /// The player's Orien fell asleep: the next pick must be a swap.
    must_swap: bool,
    /// Each side swapped last turn on its own (the computer won't twice in a row).
    swapped: [bool; 2],
    outcome: Option<Outcome>,
}

impl Battle {
    /// Sets up the sides, everyone's slot 0 in the arena.
    pub fn new(setup: Setup) -> Battle {
        let Setup { seed, sides, weather, night } = setup;
        let units = sides.map(|side| side.into_iter().take(3).map(Unit::new).collect::<Vec<_>>());
        let mut battle = Battle {
            rng: Rng(seed),
            units,
            active: [0, 0],
            weather,
            night,
            step: 1,
            turn: 1,
            must_swap: false,
            swapped: [false; 2],
            outcome: None,
        };
        for side in 0..2 {
            for slot in 0..battle.units[side].len() {
                if battle.guarded(side, slot) {
                    battle.units[side][slot].flags |= STEADY;
                }
            }
        }
        battle.outcome = battle.decided();
        battle
    }

    /// Plays one step with the player's pick: exactly one number, 0 to 3
    /// for a move of the Orien in the arena or 4 to 6 to swap in the Orien
    /// at slot 0 to 2. Right after the player's Orien fell asleep
    /// (`must_swap`) the pick has to be a swap, which takes the step by
    /// itself. A refused pick says why in words the apps show and changes
    /// nothing.
    pub fn round(&mut self, picks: &[u8]) -> Result<Vec<Event>> {
        if self.outcome.is_some() {
            bail!("This battle is over.");
        }
        let [pick] = *picks else {
            bail!("Pick one move, or one Orien to swap to.");
        };
        let mine = self.check(0, pick)?;
        let mut ev = Vec::new();
        if self.must_swap {
            let Act::Swap(slot) = mine else { bail!("Pick an Orien to send in.") };
            self.must_swap = false;
            self.swap_in(&mut ev, 0, slot);
            self.step += 1;
            return Ok(ev);
        }
        let mut rng = self.rng.clone();
        let wanted = self.choose(1, &mut rng);
        self.rng = rng;
        // The computer's pick is checked like the player's; never wrong, but
        // if it were it would play its first move rather than cheat.
        let theirs = self.check(1, wanted).unwrap_or(Act::Move(0));
        ev.push(Event::Turn { n: self.turn });
        for side in &mut self.units {
            for u in side {
                u.past.push(u.hp);
            }
        }
        let acts = [mine, theirs];
        self.swapped = acts.map(|act| matches!(act, Act::Swap(_)));
        for (side, act) in acts.into_iter().enumerate() {
            if let Act::Swap(slot) = act {
                self.swap_in(&mut ev, side, slot);
            }
        }
        self.moves(&mut ev, acts);
        if self.outcome.is_none() {
            self.end(&mut ev);
        }
        if self.outcome.is_none() {
            self.must_swap = self.units[0][self.active[0]].asleep;
        }
        self.turn += 1;
        self.step += 1;
        Ok(ev)
    }

    /// Starts a battle and plays every step in `rounds` again, as kept.
    /// The same seed and picks always give the same battle.
    pub fn replay(setup: Setup, rounds: &[Vec<u8>]) -> Result<(Battle, Vec<Vec<Event>>)> {
        let mut battle = Battle::new(setup);
        let mut logs = Vec::with_capacity(rounds.len());
        for picks in rounds {
            logs.push(battle.round(picks)?);
        }
        Ok((battle, logs))
    }

    /// Plays the battle to its end with nobody at the controls: the
    /// player's side picks as the computer does for its own, move by move
    /// (the Carnival Arena, where both teams fight by themselves). `bot`
    /// seeds the player's side's picks, which draw nothing from the
    /// battle's own numbers. The same setup and `bot` always give the same
    /// battle.
    pub fn play_out(&mut self, bot: u64) {
        let mut rng = Rng(bot);
        while self.outcome.is_none() {
            let pick = self.choose(0, &mut rng);
            if self.round(&[pick]).is_err() {
                break;
            }
        }
    }

    /// The step about to be played (1 before any; a forced swap is a step).
    pub fn round_number(&self) -> u32 {
        self.step
    }

    /// The turn about to be played (1 before any).
    pub fn turn_number(&self) -> u32 {
        self.turn
    }

    pub fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    /// What the player may see now (never the seed):
    ///
    /// {"round":3,"turn":3,"dawn":12,"night":false,"weather":"solar"|null,
    ///  "sides":[[fighter, ...],[fighter, ...]],
    ///  "active":[0,1],"must_swap":false,
    ///  "moves":[{"i":0,"card":"ram","uses":4,"max":4,"edge":1,"usable":true}, x4],
    ///  "outcome":null|"won"|"lost"}
    ///
    /// `round` counts steps (a forced swap is one), `turn` is the turn
    /// shown to people. `moves` are the player's Orien in the arena; `edge`
    /// is the move's class against the computer's Orien in the arena (0 for
    /// a move that does no damage). With all four out of uses the first
    /// entry is Scuffle, usable.
    pub fn view(&self) -> Value {
        let sides: Vec<Vec<Value>> = self
            .units
            .iter()
            .enumerate()
            .map(|(side, units)| units.iter().enumerate().map(|(i, u)| self.unit_json(side, i, u)).collect())
            .collect();
        json!({
            "round": self.step,
            "turn": self.turn,
            "dawn": DAWN,
            "night": self.night,
            "weather": self.weather.map(Class::key),
            "sides": sides,
            "active": self.active,
            "must_swap": self.must_swap,
            "moves": self.moves_json(),
            "outcome": self.outcome,
        })
    }

    fn unit_json(&self, side: usize, slot: usize, u: &Unit) -> Value {
        let uses = if side == 0 { u.uses.to_vec() } else { Vec::new() };
        fighter_view(slot as u8, &u.f, u.hp, u.max_hp, u.asleep, u.statuses(), self.active[side] == slot, uses)
    }

    fn moves_json(&self) -> Vec<Value> {
        let me = &self.units[0][self.active[0]];
        let foe = &self.units[1][self.active[1]];
        let live = self.outcome.is_none() && !self.must_swap && !me.asleep;
        if live && me.all_out() {
            let edge = me.f.class.edge(foe.f.class);
            return (0..4)
                .map(|i| {
                    if i == 0 {
                        json!({"i": 0, "card": "scuffle", "uses": 0, "max": 0, "edge": edge, "usable": true})
                    } else {
                        json!({"i": i, "card": me.f.cards[i].key, "uses": 0, "max": me.f.cards[i].uses, "edge": 0, "usable": false})
                    }
                })
                .collect();
        }
        (0..4)
            .map(|i| {
                let c = me.f.cards[i];
                let edge = if c.power > 0 { c.class.edge(foe.f.class) } else { 0 };
                json!({"i": i, "card": c.key, "uses": me.uses[i], "max": c.uses, "edge": edge, "usable": live && me.uses[i] > 0})
            })
            .collect()
    }

    // ---- Picks ----

    /// What `pick` means for `side` now, or why not.
    fn check(&self, side: usize, pick: u8) -> Result<Act> {
        let me = &self.units[side][self.active[side]];
        let forced = side == 0 && self.must_swap;
        match pick {
            0..=3 => {
                if forced {
                    bail!("Your Orien fell asleep. Pick one to send in.");
                }
                let i = usize::from(pick);
                if me.uses[i] > 0 {
                    Ok(Act::Move(i))
                } else if i == 0 && me.all_out() {
                    Ok(Act::Move(SCUFFLE))
                } else {
                    bail!("No uses left for that move.")
                }
            }
            4..=6 => {
                let slot = usize::from(pick - 4);
                let Some(to) = self.units[side].get(slot) else {
                    bail!("There is no Orien there.");
                };
                if to.asleep {
                    bail!("That Orien is asleep.");
                }
                if slot == self.active[side] {
                    bail!("That Orien is already out.");
                }
                Ok(Act::Swap(slot))
            }
            _ => bail!("That isn't a move or an Orien."),
        }
    }

    // ---- The computer ----

    /// The pick for `side`, as the computer plays it (and the balance tools
    /// play for the player): scores every move it can still use by what it
    /// would do now (blurred by up to `AI_BLUR` percent), heals when low,
    /// dodges and guards sometimes, and swaps rarely, when badly
    /// out-matched. Gives a pick `check` accepts. Draws the same random
    /// numbers whatever it picks.
    fn choose(&self, side: usize, rng: &mut Rng) -> u8 {
        let foe = 1 - side;
        let (me, you) = (self.active[side], self.active[foe]);
        let blur: [f64; 4] = std::array::from_fn(|_| f64::from(rng.below(2 * AI_BLUR + 1)) - f64::from(AI_BLUR));
        let roll = rng.below(100);
        let u = &self.units[side][me];
        if u.asleep {
            return self.best_bench(side).map_or(0, |slot| 4 + slot as u8);
        }
        let target = &self.units[foe][you];
        let own = (side, me);
        let threat = self.best_damage(false, (foe, you), own);
        let reach = self.best_damage(true, own, (foe, you));
        let mut best: Option<(f64, usize)> = None;
        for i in 0..4 {
            if u.uses[i] <= 0 {
                continue;
            }
            let c = u.f.cards[i];
            let value = self.value(side, c, threat, reach) * (1.0 + blur[i] / 100.0);
            if best.is_none_or(|b| value > b.0) {
                best = Some((value, i));
            }
        }
        // Swap, rarely: only when what it can do is poor and what the other
        // one can do is a lot of damage to it, and not twice in a row.
        if !self.swapped[side]
            && roll < 40
            && threat >= f64::from(u.hp) * 0.4
            && reach < threat * 0.7
            && reach < f64::from(target.hp) * 0.7
            && let Some(slot) = self.best_bench(side)
        {
            let (bench_reach, bench_threat) =
                (self.best_damage(true, (side, slot), (foe, you)), self.best_damage(false, (foe, you), (side, slot)));
            let hp = f64::from(self.units[side][slot].hp);
            if bench_reach > reach * 1.2 && bench_threat < threat * 0.7 && hp > bench_threat {
                return 4 + slot as u8;
            }
        }
        best.map_or(0, |b| b.1 as u8)
    }

    /// What `c` is worth to `side`'s Orien in the arena now, in about
    /// health points: its damage (more for a knockout), what it heals, and
    /// what its effect saves or takes. `threat` is what the other side's
    /// Orien can do to it, `reach` the most it can do to that one.
    fn value(&self, side: usize, c: &'static Card, threat: f64, reach: f64) -> f64 {
        let foe = 1 - side;
        let (me, you) = (self.active[side], self.active[foe]);
        let (u, t) = (&self.units[side][me], &self.units[foe][you]);
        let hurt = if c.power > 0 {
            self.amount((side, me), (foe, you), c, self.crit_factor((side, me)), 1.0)
                * if u.f.boss == Some(Boss::Split) { 2.0 * SPLIT } else { 1.0 }
        } else {
            0.0
        };
        let dealt = hurt.min(f64::from(t.hp));
        let mut value = dealt + if hurt >= f64::from(t.hp) { dealt * 0.5 } else { 0.0 };
        let missing = f64::from(u.max_hp - u.hp);
        let low = u.left() < 0.4;
        let heal = |pct: i32| (f64::from(u.max_hp) * f64::from(pct) / 100.0).min(missing);
        let mend = |amount: f64| amount * if low { 1.6 } else { 0.6 };
        match c.key {
            "photosynth" => value += mend(heal(if self.night { PHOTOSYNTH.0 } else { PHOTOSYNTH.1 })),
            "bubble" => value += mend(heal(BUBBLE)),
            "halo" => value += mend(heal(HALO)) + if u.burn > 0 { f64::from(u.burn) * f64::from(u.max_hp) * 0.08 } else { 0.0 },
            "nibble" => value += dealt.min(missing) * 0.5,
            "ram" => value -= dealt * 0.25 * 0.5,
            "sunburst" if u.burn > 0 => value += f64::from(u.burn) * f64::from(u.max_hp) * 0.08,
            "hop_away" if u.last != Some("hop_away") => value += threat * if low { 0.7 } else { 0.4 },
            "tuck_in" if u.last != Some("tuck_in") => value += threat * if low { 0.6 } else { 0.35 },
            "kindle" if t.burn == 0 => value += f64::from(t.max_hp) * 0.08 * 2.5,
            "static_ping" if t.slow == 0 => value += threat * 0.15,
            "gust" if t.weak == 0 && !t.eyes("cyclops") => value += threat * 0.3,
            "puffball" if t.weak == 0 && !t.eyes("cyclops") => value += threat * 0.45,
            "dazzle" if !t.has(DAZZLED) => value += threat * 0.4,
            "beam" if !u.has(CHEERING) => value += reach * 0.2,
            "glow_up" if !u.has(CHARGED) => value += reach * 0.5,
            "stargaze" if !u.has(INSIGHT) => value += reach * 0.15,
            "belly_bounce" => value += threat * 0.2,
            _ => {}
        }
        // Going first matters when the other side could knock it out.
        if c.priority > 0 && threat >= f64::from(u.hp) {
            value += dealt * 0.3;
        }
        if c.priority < 0 && threat >= f64::from(u.hp) {
            value *= 0.6;
        }
        if c.power == 0 && c.key == "glow_up" && reach <= 0.0 {
            value = 0.0;
        }
        value.max(0.0)
    }

    /// What `side`'s critical hit chance makes an attack worth on average,
    /// as a multiplier (a sure critical hit when insight is on).
    fn crit_factor(&self, from: (usize, usize)) -> f64 {
        let a = &self.units[from.0][from.1];
        if a.has(INSIGHT) {
            1.5
        } else {
            1.0 + 0.5 * f64::from(self.crit_chance(a)) / 100.0
        }
    }

    fn crit_chance(&self, a: &Unit) -> i32 {
        (a.f.stats.spirit / 4 + if a.eyes("sparkle") { LUCKY } else { 0 }).clamp(0, 100)
    }

    /// The most damage one of `a`'s moves would do to `d` now (only the
    /// ones with uses left when `usable`), on average.
    fn best_damage(&self, usable: bool, a: (usize, usize), d: (usize, usize)) -> f64 {
        let u = &self.units[a.0][a.1];
        let split = if u.f.boss == Some(Boss::Split) { 2.0 * SPLIT } else { 1.0 };
        let crit = self.crit_factor(a);
        let best = (0..4)
            .filter(|&i| u.f.cards[i].power > 0 && (!usable || u.uses[i] > 0))
            .map(|i| self.amount(a, d, u.f.cards[i], crit, 1.0) * split)
            .fold(0.0, f64::max);
        if best == 0.0 && u.all_out() { self.amount(a, d, scuffle(), crit, 1.0) } else { best }
    }

    /// The standing bench Orien of `side` best placed against the other
    /// side's Orien in the arena: what it can do times its health, over
    /// what is done to it. Lowest slot of equals.
    fn best_bench(&self, side: usize) -> Option<usize> {
        let foe = (1 - side, self.active[1 - side]);
        let mut best: Option<(f64, usize)> = None;
        for slot in self.standing(side) {
            if slot == self.active[side] {
                continue;
            }
            let score = self.best_damage(true, (side, slot), foe) * f64::from(self.units[side][slot].hp)
                / self.best_damage(false, foe, (side, slot)).max(1.0);
            if best.is_none_or(|b| score > b.0) {
                best = Some((score, slot));
            }
        }
        best.map(|b| b.1)
    }

    // ---- Resolving a turn ----

    /// The moves of the turn, in order: priority, then Speed, Spirit, the seed.
    fn moves(&mut self, ev: &mut Vec<Event>, acts: [Act; 2]) {
        let mut order = Vec::new();
        for (side, act) in acts.into_iter().enumerate() {
            let Act::Move(i) = act else { continue };
            let slot = self.active[side];
            let u = &mut self.units[side][slot];
            let card = if i == SCUFFLE { scuffle() } else { u.f.cards[i] };
            let priority = i32::from(card.priority) - i32::from(u.slow > 0) + i32::from(std::mem::take(&mut u.wild));
            let s = u.f.stats;
            order.push(((priority, s.speed, s.spirit, self.rng.below(1 << 20)), side, slot, i));
        }
        order.sort_by_key(|o| std::cmp::Reverse(o.0));
        for (_, side, slot, i) in order {
            // One that fell asleep or was replaced before its move doesn't move.
            if self.over() || self.active[side] != slot || self.units[side][slot].asleep {
                continue;
            }
            self.play(ev, side, slot, i);
            self.settle(ev);
        }
        self.settle(ev);
    }

    fn play(&mut self, ev: &mut Vec<Event>, side: usize, slot: usize, i: usize) {
        let foe = 1 - side;
        let card = if i == SCUFFLE { scuffle() } else { self.units[side][slot].f.cards[i] };
        let u = &mut self.units[side][slot];
        if i < 4 {
            u.uses[i] -= 1;
        }
        let uses = if side == 0 && i < 4 { u.uses[i] } else if side == 0 { 0 } else { -1 };
        u.this = Some(card.key);
        ev.push(Event::Move { side: side as u8, slot: slot as u8, card: card.key, uses });
        let again = u.last == Some(card.key);
        match card.key {
            "hop_away" | "tuck_in" if again => {
                u.this = None;
                ev.push(Event::Fail { side: side as u8, slot: slot as u8, why: "again" });
                return;
            }
            "hop_away" => self.set(ev, side, slot, DODGE, true),
            "tuck_in" => self.set(ev, side, slot, GUARD, true),
            "belly_bounce" => self.set(ev, side, slot, REFLECT, true),
            "glow_up" => self.set(ev, side, slot, CHARGED, true),
            "photosynth" => {
                let pct = if self.night { PHOTOSYNTH.0 } else { PHOTOSYNTH.1 };
                self.heal_pct(ev, side, slot, pct);
            }
            "halo" => {
                self.heal_pct(ev, side, slot, HALO);
                self.cure_burn(ev, side, slot);
            }
            "puffball" => {
                let target = self.active[foe];
                self.weaken(ev, foe, target, PUFFBALL);
            }
            _ => {}
        }
        if card.power > 0 && self.attack(ev, side, slot, card) {
            self.after(ev, side, slot, card);
        }
    }

    /// An attack by `side`/`slot` with `card`. Gives whether it connected.
    fn attack(&mut self, ev: &mut Vec<Event>, side: usize, slot: usize, card: &'static Card) -> bool {
        let foe = 1 - side;
        let target = self.active[foe];
        let a = &self.units[side][slot];
        let sure = a.has(INSIGHT);
        let twice = a.f.boss == Some(Boss::Split);
        let sharp = a.eyes("cyclops");
        let miss = if a.has(DAZZLED) {
            Some("dazzle")
        } else if self.units[foe][target].has(DODGE) && !sharp {
            Some("dodge")
        } else {
            None
        };
        let mut landed = false;
        match miss {
            Some(why) => {
                if why == "dazzle" {
                    self.set(ev, side, slot, DAZZLED, false);
                }
                ev.push(Event::Miss { side: side as u8, slot: slot as u8, why });
            }
            None => {
                for strike in 0..if twice { 2 } else { 1 } {
                    if strike == 1 {
                        if self.units[side][slot].asleep || self.units[foe][target].asleep {
                            break;
                        }
                        let hp = self.units[side][slot].hp;
                        ev.push(Event::Boss { side: side as u8, slot: slot as u8, what: "split", hp });
                    }
                    landed = true;
                    self.strike(ev, (side, slot), (foe, target), card, sure, if twice { SPLIT } else { 1.0 });
                }
            }
        }
        // Its next attack is this one, hit or miss.
        for flag in NEXT_ATTACK {
            self.set(ev, side, slot, flag, false);
        }
        if self.units[side][slot].weak > 0 {
            self.units[side][slot].weak = 0;
            ev.push(Event::Status { side: side as u8, slot: slot as u8, status: "weak", on: false });
        }
        landed
    }

    /// One blow of an attack on one defender, and all that follows from it.
    fn strike(&mut self, ev: &mut Vec<Event>, from: (usize, usize), to: (usize, usize), card: &'static Card, sure: bool, share: f64) {
        let (side, slot) = from;
        let (foe, target) = to;
        let a = &self.units[side][slot];
        let crit = sure || self.rng.chance(self.crit_chance(a));
        let reflect = self.units[foe][target].has(REFLECT);
        let edge = self.class_of(from, card).edge(self.units[foe][target].f.class);
        let damage = whole(self.amount(from, to, card, if crit { 1.5 } else { 1.0 }, share)).max(1);
        let (hp, dealt, fate) = self.harm(foe, target, damage);
        ev.push(Event::Hit {
            side: foe as u8,
            slot: target as u8,
            from_side: side as u8,
            from_slot: slot as u8,
            card: card.key,
            damage: dealt,
            hp,
            crit,
            edge,
        });
        self.fate(ev, foe, target, fate);
        // Recoil and reflect still come when the blow was the last one: both
        // sides falling together is a loss.
        match card.key {
            "nibble" => self.heal(ev, side, slot, dealt / 2),
            "ram" => self.hurt(ev, side, slot, (dealt / 4).max(i32::from(dealt > 0)), "recoil"),
            _ => {}
        }
        if reflect && !self.units[side][slot].asleep {
            self.hurt(ev, side, slot, dealt / 2, "reflect");
        }
    }

    /// What an attack that landed adds, once.
    fn after(&mut self, ev: &mut Vec<Event>, side: usize, slot: usize, card: &'static Card) {
        let foe = 1 - side;
        let target = self.active[foe];
        let alive = !self.units[foe][target].asleep;
        let mine = !self.units[side][slot].asleep;
        match card.key {
            "static_ping" if alive => {
                let t = &mut self.units[foe][target];
                let fresh = t.slow == 0;
                t.slow = 2;
                if fresh {
                    ev.push(Event::Status { side: foe as u8, slot: target as u8, status: "slow", on: true });
                }
            }
            "gust" if alive => self.weaken(ev, foe, target, GUST),
            "dazzle" if alive => self.set(ev, foe, target, DAZZLED, true),
            "kindle" if alive => {
                let t = &mut self.units[foe][target];
                let fresh = t.burn == 0;
                t.burn = BURN_TURNS;
                if fresh {
                    ev.push(Event::Status { side: foe as u8, slot: target as u8, status: "burn", on: true });
                }
            }
            "sunburst" if mine => self.cure_burn(ev, side, slot),
            "beam" if mine => self.set(ev, side, slot, CHEERING, true),
            "stargaze" if mine => self.set(ev, side, slot, INSIGHT, true),
            "bubble" if mine => self.heal_pct(ev, side, slot, BUBBLE),
            _ => {}
        }
    }

    /// The class a move counts as for `from`: Scuffle is its user's own.
    fn class_of(&self, from: (usize, usize), card: &Card) -> Class {
        if card.key == "scuffle" { self.units[from.0][from.1].f.class } else { card.class }
    }

    /// What `card` from `from` does to `to` now, before rounding. `crit` is
    /// the critical hit multiplier and `share` the part of it that counts
    /// (the Split's strikes).
    fn amount(&self, from: (usize, usize), to: (usize, usize), card: &Card, crit: f64, share: f64) -> f64 {
        let (a, d) = (&self.units[from.0][from.1], &self.units[to.0][to.1]);
        let class = self.class_of(from, card);
        let mut x = f64::from(card.power) * f64::from(a.f.damage_pct) / 100.0 * share;
        match class.edge(d.f.class) {
            1 => x = more(x, EDGE_BONUS),
            -1 => x = more(x, EDGE_PENALTY),
            _ => {}
        }
        if class == a.f.class {
            x = more(x, SAME_CLASS_BONUS);
        }
        if self.weather == Some(a.f.class) {
            x = more(x, WEATHER_BONUS);
        }
        if self.night && a.eyes("star") {
            x = more(x, STARGAZER);
        }
        for (i, ally) in self.units[from.0].iter().enumerate() {
            if i != from.1 && !ally.asleep && ally.eyes("happy") {
                x = more(x, CHEERFUL);
            }
        }
        if a.has(CHEERING) {
            x = more(x, CHEER);
        }
        if a.has(CHARGED) {
            x = more(x, CHARGE);
        }
        if a.weak > 0 && !a.eyes("cyclops") {
            x = more(x, -a.weak);
        }
        x *= 1.0 + f64::from(a.f.stats.focus) / 400.0;
        x *= crit;
        if card.key == "pounce" && d.hp == d.max_hp {
            x = more(x, POUNCE);
        }
        if card.key == "leaf_blade" && (d.burn > 0 || d.slow > 0) {
            x = more(x, LEAF_BLADE);
        }
        if card.key == "tiger_rush" && a.hp * 2 < a.max_hp {
            x = more(x, TIGER_RUSH);
        }
        if d.has(GUARD) {
            x *= 0.5;
        }
        if d.has(STEADY) {
            x = more(x, -GUARDED);
        }
        if d.eyes("round") {
            x = more(x, STEADY_EYES);
        }
        x
    }

    /// Burns, Dawn, the turn's statuses going and the turn limit.
    fn end(&mut self, ev: &mut Vec<Event>) {
        for side in 0..2 {
            let slot = self.active[side];
            let u = &mut self.units[side][slot];
            if u.asleep || u.burn == 0 {
                continue;
            }
            u.burn -= 1;
            let damage = (u.max_hp * BURN / 100).max(1);
            self.hurt(ev, side, slot, damage, "burn");
            let u = &mut self.units[side][slot];
            if !u.asleep && u.burn == 0 {
                ev.push(Event::Status { side: side as u8, slot: slot as u8, status: "burn", on: false });
            }
        }
        if self.settle(ev) {
            return;
        }
        if self.turn >= DAWN {
            let damage = DAWN_FIRST + DAWN_MORE * (self.turn - DAWN) as i32;
            ev.push(Event::Dawn { damage });
            for side in 0..2 {
                for slot in 0..self.units[side].len() {
                    if !self.units[side][slot].asleep {
                        self.hurt(ev, side, slot, damage, "dawn");
                    }
                }
            }
            if self.settle(ev) {
                return;
            }
        }
        for side in 0..2 {
            for slot in 0..self.units[side].len() {
                for flag in TURN_FLAGS {
                    self.set(ev, side, slot, flag, false);
                }
                let u = &mut self.units[side][slot];
                u.last = u.this.take();
                if u.slow > 0 {
                    u.slow -= 1;
                    if u.slow == 0 {
                        ev.push(Event::Status { side: side as u8, slot: slot as u8, status: "slow", on: false });
                    }
                }
            }
        }
        if self.turn >= LAST_ROUND {
            self.outcome = Some(Outcome::Lost);
            ev.push(Event::End { outcome: Outcome::Lost });
        }
    }

    // ---- Health ----

    /// Takes `amount` off a fighter's health and says what comes of it:
    /// the health the event shows, how much of it really went, and the fate.
    fn harm(&mut self, side: usize, slot: usize, amount: i32) -> (i32, i32, Fate) {
        let turn = self.turn as usize;
        let u = &mut self.units[side][slot];
        let before = u.hp;
        u.hp -= amount;
        if u.f.boss == Some(Boss::Rewind) && !u.rewound && u.hp * 2 < u.max_hp {
            // Back to its health at the start of the turn two turns ago.
            u.rewound = true;
            let shown = u.hp.max(0);
            let then = if turn >= 3 { u.past.get(turn - 3).copied().unwrap_or(u.max_hp) } else { u.max_hp };
            u.hp = then.max(u.hp).max(1);
            return (shown, before - shown, Fate::Rewind(u.hp));
        }
        if u.hp > 0 {
            return (u.hp, before - u.hp, Fate::Fine);
        }
        if u.second_wind {
            u.second_wind = false;
            u.hp = 1;
            return (1, before - 1, Fate::Stand("second_wind"));
        }
        u.hp = 0;
        (0, before, Fate::Sleep)
    }

    /// Tells the apps what a knockout came to (after the hit that caused it).
    fn fate(&mut self, ev: &mut Vec<Event>, side: usize, slot: usize, fate: Fate) {
        let (s, i) = (side as u8, slot as u8);
        match fate {
            Fate::Fine => {}
            Fate::Stand(why) => ev.push(Event::Stand { side: s, slot: i, why }),
            Fate::Rewind(hp) => ev.push(Event::Boss { side: s, slot: i, what: "rewind", hp }),
            Fate::Sleep => self.sleep(ev, side, slot),
        }
    }

    /// Damage that isn't an attack: burn, Dawn, reflect, recoil.
    fn hurt(&mut self, ev: &mut Vec<Event>, side: usize, slot: usize, amount: i32, why: &'static str) {
        let u = &self.units[side][slot];
        let amount = if why != "dawn" && u.has(STEADY) { whole(more(f64::from(amount), -GUARDED)) } else { amount };
        if amount <= 0 || u.asleep {
            return;
        }
        let (hp, dealt, fate) = self.harm(side, slot, amount);
        ev.push(Event::Hurt { side: side as u8, slot: slot as u8, damage: dealt, hp, why });
        self.fate(ev, side, slot, fate);
    }

    fn heal(&mut self, ev: &mut Vec<Event>, side: usize, slot: usize, amount: i32) {
        let u = &mut self.units[side][slot];
        let amount = amount.min(u.max_hp - u.hp);
        if u.asleep || amount <= 0 {
            return;
        }
        u.hp += amount;
        ev.push(Event::Heal { side: side as u8, slot: slot as u8, amount, hp: u.hp });
    }

    /// Heals `pct` percent of the fighter's health.
    fn heal_pct(&mut self, ev: &mut Vec<Event>, side: usize, slot: usize, pct: i32) {
        let amount = whole(f64::from(self.units[side][slot].max_hp) * f64::from(pct) / 100.0);
        self.heal(ev, side, slot, amount);
    }

    fn cure_burn(&mut self, ev: &mut Vec<Event>, side: usize, slot: usize) {
        let u = &mut self.units[side][slot];
        if u.burn > 0 {
            u.burn = 0;
            ev.push(Event::Status { side: side as u8, slot: slot as u8, status: "burn", on: false });
        }
    }

    /// Its next attack loses `pct` percent (the stronger of what it has).
    /// Sharpshooter eyes are never weakened.
    fn weaken(&mut self, ev: &mut Vec<Event>, side: usize, slot: usize, pct: i32) {
        let u = &mut self.units[side][slot];
        if u.asleep || u.eyes("cyclops") || u.weak >= pct {
            return;
        }
        let fresh = u.weak == 0;
        u.weak = pct;
        if fresh {
            ev.push(Event::Status { side: side as u8, slot: slot as u8, status: "weak", on: true });
        }
    }

    /// Knocked out: it falls asleep, its statuses go. The computer sends in
    /// its next Orien at once; the player's turn ends with a forced swap.
    /// (The battle's end is settled once the move is over.)
    fn sleep(&mut self, ev: &mut Vec<Event>, side: usize, slot: usize) {
        let u = &mut self.units[side][slot];
        u.asleep = true;
        u.hp = 0;
        u.burn = 0;
        u.slow = 0;
        u.weak = 0;
        u.flags = 0;
        ev.push(Event::Sleep { side: side as u8, slot: slot as u8 });
        for i in 0..self.units[side].len() {
            let on = self.guarded(side, i);
            self.set(ev, side, i, STEADY, on);
        }
        if side == 1
            && slot == self.active[1]
            && let Some(next) = self.best_bench(1)
        {
            self.swap_in(ev, 1, next);
        }
    }

    /// Ends the battle if a side has nobody standing. Gives whether it is over.
    fn settle(&mut self, ev: &mut Vec<Event>) -> bool {
        if self.outcome.is_none()
            && let Some(outcome) = self.decided()
        {
            self.outcome = Some(outcome);
            ev.push(Event::End { outcome });
        }
        self.outcome.is_some()
    }

    /// Whether the battle is decided, even if no one has said so yet.
    fn over(&self) -> bool {
        self.outcome.is_some() || self.decided().is_some()
    }

    // ---- Small helpers ----

    fn swap_in(&mut self, ev: &mut Vec<Event>, side: usize, slot: usize) {
        let from = self.active[side];
        self.active[side] = slot;
        ev.push(Event::Swap { side: side as u8, slot: slot as u8, from: from as u8 });
    }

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

    /// Turns a status flag on or off, telling the apps when it changes.
    fn set(&mut self, ev: &mut Vec<Event>, side: usize, slot: usize, flag: u16, on: bool) {
        let u = &mut self.units[side][slot];
        if u.has(flag) == on {
            return;
        }
        u.flags ^= flag;
        let status = FLAGS.iter().find(|(f, _)| *f == flag).map_or("", |(_, name)| name);
        ev.push(Event::Status { side: side as u8, slot: slot as u8, status, on });
    }
}

/// A fighter as the apps see it, at full health before a battle or now in
/// one:
///
/// {"slot":0,"name":"Epoch","class":"ember","cards":["ram","nibble","tuck_in","tiger_rush"],
///  "eyes":"sleepy"|null,"stats":{"vigor":..,"speed":..,"spirit":..,"focus":..},
///  "hp":380,"max_hp":420,"asleep":false,"active":true,"uses":[4,8,5,4],
///  "statuses":[{"status":"burn","rounds":2},{"status":"slow"}],
///  "boss":null|"split"|"rewind"|"first_checkpoint","look":{...}}
///
/// In a battle `uses` is only the player's own side's (the computer's is
/// empty); outside one it is every move's full uses.
pub fn fighter_json(slot: u8, fighter: &Fighter) -> Value {
    let hp = max_hp(fighter);
    fighter_view(slot, fighter, hp, hp, false, Vec::new(), slot == 0, full_uses(fighter).to_vec())
}

#[allow(clippy::too_many_arguments)]
fn fighter_view(slot: u8, f: &Fighter, hp: i32, max_hp: i32, asleep: bool, statuses: Vec<Value>, active: bool, uses: Vec<i32>) -> Value {
    json!({
        "slot": slot,
        "name": f.name,
        "class": f.class.key(),
        "cards": f.cards.iter().map(|c| c.key).collect::<Vec<_>>(),
        "eyes": f.eyes,
        "stats": f.stats,
        "hp": hp,
        "max_hp": max_hp,
        "asleep": asleep,
        "active": active,
        "uses": uses,
        "statuses": statuses,
        "boss": f.boss,
        "look": f.look,
    })
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
