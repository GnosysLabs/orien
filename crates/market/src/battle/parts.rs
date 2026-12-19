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

/// The Orien that `seed` draws.
pub fn looks(seed: i64) -> Parts {
    let mut r = Mulberry(seed as u32);
    let x = r.next();
    let coat = if x < 0.04 {
        COATS
    } else if x < 0.08 {
        COATS + 1
    } else {
        ((r.next() * COATS as f64) as usize).min(COATS - 1)
    };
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
