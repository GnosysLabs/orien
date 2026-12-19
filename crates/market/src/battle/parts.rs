//! What an Orien is made of, drawn from its seed exactly as the apps draw
//! it (apps/wallet/frontend/src/features/pets/orien.ts `looks`). The same
//! random numbers are drawn in the same order; never reorder them, or the
//! server and the apps would disagree about every Orien's parts.

/// An Orien's parts. Coat is looks only and never changes battle power.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parts {
    /// Index into the twelve coats, or 12 for Prismatic and 13 for Cosmic.
    pub coat: usize,
    pub shape: &'static str,
    pub eyes: &'static str,
    pub mouth: &'static str,
    pub ears: &'static str,
    pub mark: &'static str,
    pub tail: &'static str,
}

pub const SHAPES: [&str; 6] = ["orb", "bean", "drop", "bun", "star", "cloud"];
pub const EYES: [&str; 10] = ["round", "round", "sparkle", "sparkle", "sleepy", "dot", "happy", "star", "cyclops", "mismatch"];
pub const MOUTHS: [&str; 5] = ["smile", "smile", "cat", "o", "fang"];
pub const EARS: [&str; 8] = ["none", "cat", "bunny", "antenna", "horns", "sprout", "flame", "rays"];
pub const MARKS: [&str; 6] = ["none", "spots", "belly", "belly", "stripes", "freckles"];
pub const TAILS: [&str; 7] = ["none", "none", "wisp", "comet", "fluffy", "leaf", "ring"];
const COATS: usize = 12;

/// orien.ts `rng`: mulberry32 over the seed's low 32 bits (JS `seed >>> 0`).
struct Mulberry(u32);

impl Mulberry {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let a = self.0;
        let mut t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }

    fn pick<T: Copy>(&mut self, list: &[T]) -> T {
        list[((self.next() * list.len() as f64) as usize).min(list.len() - 1)]
    }
}

/// The coat drawn first: one draw for the two rare ones, a second for the rest.
fn coat(r: &mut Mulberry) -> usize {
    let x = r.next();
    if x < 0.04 {
        COATS
    } else if x < 0.08 {
        COATS + 1
    } else {
        ((r.next() * COATS as f64) as usize).min(COATS - 1)
    }
}

/// The Orien that `seed` draws.
pub fn looks(seed: i64) -> Parts {
    let mut r = Mulberry(seed as u32);
    let coat = coat(&mut r);
    Parts {
        coat,
        shape: r.pick(&SHAPES),
        eyes: r.pick(&EYES),
        mouth: r.pick(&MOUTHS),
        ears: r.pick(&EARS),
        mark: r.pick(&MARKS),
        tail: r.pick(&TAILS),
    }
}

/// The pools in the order `looks` draws from them, after the coat.
const POOLS: [&[&str]; 6] = [&SHAPES, &EYES, &MOUTHS, &EARS, &MARKS, &TAILS];
/// What a look is made of: the coat and one part from each pool.
pub const DRAWN: usize = POOLS.len() + 1;

/// A look to find a seed for. A seed can't be made from a look, as each
/// part is the next number of one random run: seeds have to be tried.
/// This tries one cheaply, stopping at the first part it draws otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wanted {
    coat: usize,
    /// For each pool, the places in it that hold the part wanted (some
    /// parts are in their pool twice).
    places: [u16; 6],
}

impl Wanted {
    /// The look with this coat and these parts, named as `Parts` names
    /// them, in the order they are drawn: shape, eyes, mouth, ears, mark,
    /// tail. A part no pool has is never drawn.
    pub fn new(coat: usize, parts: [&str; 6]) -> Wanted {
        let mut places = [0u16; 6];
        for (i, pool) in POOLS.iter().enumerate() {
            for (at, name) in pool.iter().enumerate() {
                if *name == parts[i] {
                    places[i] |= 1 << at;
                }
            }
        }
        Wanted { coat, places }
    }

    /// How much of the look `seed` draws before the first part it draws
    /// otherwise, counted in the order they are drawn: coat, shape, eyes,
    /// mouth, ears, mark, tail. `DRAWN` is all of it, exactly as `looks`
    /// would draw it.
    pub fn matched(&self, seed: u32) -> usize {
        let mut r = Mulberry(seed);
        if coat(&mut r) != self.coat {
            return 0;
        }
        for (i, pool) in POOLS.iter().enumerate() {
            let at = ((r.next() * pool.len() as f64) as usize).min(pool.len() - 1);
            if self.places[i] >> at & 1 == 0 {
                return i + 1;
            }
        }
        DRAWN
    }
}
