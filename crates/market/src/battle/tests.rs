//! Tests for the battle engine (a child of `engine`, so it sees its
//! insides), the parts port and the adventure's stages, and the balance
//! simulation: `cargo test -p orien-market battle:: -- --ignored --nocapture`.

use super::*;
use crate::battle::cards::{CARDS, Class, base, by_key, kit, part_points};
use crate::battle::parts::looks;
use crate::battle::strays::{self, CHAPTERS, STAGES};
use serde_json::json;

/// Seed, rare coat, shape, eyes, mouth, ears, mark, tail.
type Drawn = (i64, &'static str, &'static str, &'static str, &'static str, &'static str, &'static str, &'static str);

/// What orien.ts `looks` draws for these seeds (made once with node).
static JS_LOOKS: [Drawn; 219] = [
    (0, "", "bean", "round", "cat", "horns", "belly", "fluffy"),
    (1, "", "bun", "mismatch", "fang", "bunny", "belly", "leaf"),
    (2, "", "bean", "dot", "fang", "sprout", "belly", "wisp"),
    (3, "", "drop", "round", "o", "antenna", "belly", "none"),
    (4, "", "bean", "round", "smile", "horns", "none", "ring"),
    (5, "", "bean", "happy", "smile", "horns", "stripes", "comet"),
    (6, "", "bun", "sparkle", "cat", "none", "none", "ring"),
    (7, "prism", "orb", "mismatch", "o", "horns", "belly", "comet"),
    (8, "", "bean", "happy", "cat", "antenna", "stripes", "none"),
    (9, "", "orb", "cyclops", "o", "sprout", "spots", "ring"),
    (10, "", "star", "cyclops", "cat", "antenna", "spots", "none"),
    (11, "", "bun", "dot", "fang", "horns", "none", "comet"),
    (12, "", "bun", "mismatch", "smile", "none", "stripes", "fluffy"),
    (13, "", "orb", "round", "smile", "none", "none", "wisp"),
    (14, "", "bun", "sparkle", "smile", "antenna", "stripes", "none"),
    (15, "", "drop", "sleepy", "smile", "sprout", "freckles", "wisp"),
    (16, "", "star", "sparkle", "smile", "none", "freckles", "comet"),
    (17, "", "bun", "round", "smile", "flame", "spots", "comet"),
    (18, "", "bun", "round", "fang", "horns", "stripes", "none"),
    (19, "cosmic", "bean", "sleepy", "o", "rays", "spots", "fluffy"),
    (20, "", "bun", "sparkle", "cat", "cat", "stripes", "ring"),
    (21, "", "bean", "sparkle", "cat", "rays", "freckles", "wisp"),
    (22, "", "bean", "sparkle", "smile", "rays", "belly", "fluffy"),
    (23, "", "bun", "sparkle", "smile", "cat", "belly", "ring"),
    (24, "", "bean", "round", "cat", "none", "spots", "comet"),
    (25, "", "bun", "star", "smile", "none", "belly", "comet"),
    (26, "", "bun", "round", "fang", "horns", "freckles", "leaf"),
    (27, "", "orb", "round", "fang", "cat", "spots", "none"),
    (28, "", "star", "star", "smile", "bunny", "belly", "none"),
    (29, "", "bean", "sparkle", "smile", "bunny", "belly", "wisp"),
    (30, "", "drop", "round", "smile", "antenna", "freckles", "comet"),
    (31, "", "star", "round", "cat", "bunny", "none", "ring"),
    (32, "", "bean", "cyclops", "cat", "antenna", "none", "comet"),
    (33, "", "bun", "round", "cat", "flame", "spots", "fluffy"),
    (34, "", "orb", "sparkle", "smile", "flame", "belly", "leaf"),
    (35, "prism", "bun", "star", "fang", "antenna", "spots", "wisp"),
    (36, "", "bean", "round", "fang", "flame", "belly", "ring"),
    (37, "", "orb", "star", "smile", "horns", "spots", "ring"),
    (38, "", "orb", "star", "fang", "bunny", "belly", "none"),
    (39, "cosmic", "star", "dot", "smile", "flame", "belly", "none"),
    (40, "", "orb", "happy", "smile", "flame", "belly", "none"),
    (41, "", "bun", "dot", "fang", "antenna", "freckles", "comet"),
    (42, "", "cloud", "happy", "smile", "horns", "spots", "fluffy"),
    (43, "", "bun", "round", "smile", "sprout", "none", "none"),
    (44, "", "orb", "cyclops", "o", "antenna", "belly", "wisp"),
    (45, "prism", "cloud", "star", "smile", "antenna", "belly", "none"),
    (46, "cosmic", "cloud", "sleepy", "o", "cat", "spots", "fluffy"),
    (47, "", "drop", "dot", "cat", "sprout", "stripes", "fluffy"),
    (48, "", "bean", "round", "cat", "flame", "none", "comet"),
    (49, "", "star", "round", "cat", "cat", "belly", "ring"),
    (50, "", "drop", "round", "smile", "rays", "spots", "none"),
    (51, "", "drop", "round", "smile", "bunny", "belly", "wisp"),
    (52, "", "drop", "cyclops", "cat", "horns", "none", "wisp"),
    (53, "cosmic", "star", "round", "fang", "none", "belly", "none"),
    (54, "", "bean", "sleepy", "smile", "sprout", "belly", "leaf"),
    (55, "", "star", "star", "smile", "cat", "belly", "wisp"),
    (56, "", "star", "sparkle", "cat", "horns", "freckles", "comet"),
    (57, "", "orb", "happy", "cat", "horns", "spots", "comet"),
    (58, "", "star", "round", "fang", "antenna", "belly", "ring"),
    (59, "", "bean", "round", "smile", "sprout", "spots", "wisp"),
    (60, "", "bean", "happy", "o", "flame", "freckles", "ring"),
    (61, "", "cloud", "star", "smile", "cat", "belly", "wisp"),
    (62, "", "bean", "sleepy", "smile", "bunny", "stripes", "ring"),
    (63, "", "bean", "round", "smile", "flame", "spots", "fluffy"),
    (64, "", "bun", "sparkle", "fang", "rays", "stripes", "comet"),
    (65, "", "bun", "star", "smile", "cat", "freckles", "leaf"),
    (66, "", "bean", "star", "cat", "flame", "none", "none"),
    (67, "", "bun", "sleepy", "smile", "flame", "belly", "wisp"),
    (68, "", "orb", "mismatch", "smile", "horns", "belly", "ring"),
    (69, "", "star", "cyclops", "fang", "antenna", "belly", "none"),
    (70, "", "bean", "sleepy", "fang", "flame", "none", "fluffy"),
    (71, "", "bun", "happy", "cat", "cat", "spots", "fluffy"),
    (72, "", "bean", "round", "smile", "bunny", "stripes", "ring"),
    (73, "", "cloud", "round", "fang", "none", "spots", "none"),
    (74, "", "cloud", "dot", "o", "bunny", "freckles", "none"),
    (75, "", "cloud", "round", "smile", "horns", "freckles", "ring"),
    (76, "", "star", "round", "fang", "horns", "belly", "ring"),
    (77, "", "star", "sleepy", "smile", "flame", "freckles", "leaf"),
    (78, "", "drop", "happy", "fang", "rays", "spots", "comet"),
    (79, "prism", "cloud", "star", "smile", "rays", "spots", "none"),
    (80, "", "star", "round", "o", "rays", "belly", "fluffy"),
    (81, "", "drop", "dot", "smile", "cat", "freckles", "ring"),
    (82, "", "bun", "happy", "cat", "bunny", "freckles", "wisp"),
    (83, "", "bun", "dot", "o", "bunny", "spots", "wisp"),
    (84, "", "cloud", "dot", "o", "none", "belly", "wisp"),
    (85, "", "star", "sparkle", "o", "antenna", "belly", "none"),
    (86, "prism", "cloud", "star", "fang", "antenna", "none", "wisp"),
    (87, "cosmic", "drop", "sleepy", "o", "none", "belly", "wisp"),
    (88, "", "drop", "sparkle", "smile", "cat", "belly", "wisp"),
    (89, "", "cloud", "star", "smile", "none", "freckles", "leaf"),
    (90, "cosmic", "bean", "sparkle", "smile", "flame", "stripes", "comet"),
    (91, "", "cloud", "sleepy", "smile", "flame", "belly", "none"),
    (92, "", "cloud", "dot", "smile", "sprout", "freckles", "leaf"),
    (93, "", "bun", "cyclops", "o", "horns", "spots", "ring"),
    (94, "", "cloud", "happy", "fang", "flame", "belly", "fluffy"),
    (95, "", "bean", "mismatch", "smile", "rays", "stripes", "wisp"),
    (96, "cosmic", "orb", "sparkle", "fang", "flame", "stripes", "comet"),
    (97, "", "cloud", "dot", "smile", "antenna", "spots", "comet"),
    (98, "", "drop", "round", "smile", "horns", "belly", "fluffy"),
    (99, "", "bun", "happy", "smile", "flame", "none", "none"),
    (100, "", "bun", "cyclops", "cat", "sprout", "none", "comet"),
    (101, "", "bun", "happy", "smile", "sprout", "belly", "ring"),
    (102, "", "star", "mismatch", "fang", "sprout", "stripes", "leaf"),
    (103, "", "orb", "cyclops", "smile", "cat", "belly", "none"),
    (104, "", "star", "sparkle", "cat", "none", "freckles", "comet"),
    (105, "", "cloud", "star", "o", "bunny", "freckles", "ring"),
    (106, "", "orb", "star", "smile", "horns", "stripes", "leaf"),
    (107, "", "star", "dot", "fang", "bunny", "none", "ring"),
    (108, "", "star", "cyclops", "cat", "bunny", "belly", "comet"),
    (109, "", "bun", "round", "smile", "horns", "belly", "none"),
    (110, "", "star", "star", "smile", "antenna", "stripes", "none"),
    (111, "", "orb", "sleepy", "fang", "flame", "belly", "comet"),
    (112, "", "bun", "sparkle", "smile", "sprout", "belly", "ring"),
    (113, "", "drop", "sparkle", "cat", "cat", "belly", "leaf"),
    (114, "", "star", "cyclops", "cat", "horns", "stripes", "ring"),
    (115, "", "cloud", "sparkle", "cat", "sprout", "none", "comet"),
    (116, "", "drop", "star", "fang", "none", "stripes", "fluffy"),
    (117, "", "cloud", "round", "o", "rays", "freckles", "ring"),
    (118, "cosmic", "drop", "round", "fang", "cat", "none", "leaf"),
    (119, "", "bean", "mismatch", "smile", "flame", "stripes", "wisp"),
    (120, "", "drop", "round", "fang", "horns", "none", "wisp"),
    (121, "prism", "cloud", "star", "smile", "bunny", "none", "wisp"),
    (122, "", "star", "dot", "o", "antenna", "belly", "none"),
    (123, "", "drop", "sparkle", "smile", "flame", "freckles", "ring"),
    (124, "", "drop", "happy", "cat", "bunny", "freckles", "ring"),
    (125, "", "bun", "round", "o", "antenna", "belly", "comet"),
    (126, "", "bean", "round", "smile", "sprout", "belly", "ring"),
    (127, "", "cloud", "dot", "o", "antenna", "stripes", "wisp"),
    (128, "", "star", "sparkle", "smile", "cat", "belly", "wisp"),
    (129, "", "bun", "dot", "cat", "flame", "spots", "fluffy"),
    (130, "", "star", "round", "cat", "cat", "stripes", "wisp"),
    (131, "", "orb", "round", "smile", "rays", "none", "wisp"),
    (132, "", "star", "cyclops", "o", "rays", "belly", "fluffy"),
    (133, "", "star", "cyclops", "fang", "horns", "belly", "wisp"),
    (134, "", "star", "cyclops", "smile", "flame", "none", "none"),
    (135, "", "star", "sleepy", "smile", "rays", "none", "ring"),
    (136, "", "bun", "sleepy", "fang", "sprout", "spots", "ring"),
    (137, "", "orb", "round", "cat", "cat", "belly", "comet"),
    (138, "", "star", "dot", "fang", "sprout", "belly", "none"),
    (139, "", "star", "sparkle", "o", "flame", "belly", "none"),
    (140, "", "bean", "cyclops", "cat", "rays", "none", "none"),
    (141, "", "bean", "dot", "fang", "bunny", "belly", "leaf"),
    (142, "", "drop", "cyclops", "fang", "cat", "belly", "fluffy"),
    (143, "", "drop", "dot", "cat", "horns", "spots", "ring"),
    (144, "cosmic", "bun", "sleepy", "smile", "rays", "belly", "none"),
    (145, "", "star", "mismatch", "cat", "rays", "belly", "fluffy"),
    (146, "cosmic", "orb", "round", "fang", "rays", "belly", "wisp"),
    (147, "", "bean", "sleepy", "fang", "cat", "belly", "comet"),
    (148, "", "bun", "round", "smile", "antenna", "freckles", "comet"),
    (149, "", "star", "cyclops", "cat", "rays", "belly", "ring"),
    (150, "", "cloud", "star", "smile", "bunny", "none", "ring"),
    (151, "", "bean", "sleepy", "fang", "horns", "belly", "wisp"),
    (152, "", "drop", "round", "cat", "sprout", "belly", "ring"),
    (153, "cosmic", "cloud", "sparkle", "smile", "horns", "belly", "ring"),
    (154, "", "bean", "round", "smile", "antenna", "belly", "none"),
    (155, "", "cloud", "cyclops", "smile", "cat", "none", "ring"),
    (156, "", "cloud", "mismatch", "smile", "antenna", "belly", "fluffy"),
    (157, "", "star", "mismatch", "cat", "antenna", "stripes", "none"),
    (158, "", "cloud", "dot", "fang", "cat", "belly", "fluffy"),
    (159, "", "orb", "dot", "fang", "bunny", "none", "fluffy"),
    (160, "", "cloud", "mismatch", "fang", "horns", "belly", "fluffy"),
    (161, "", "star", "dot", "o", "flame", "stripes", "fluffy"),
    (162, "", "bean", "sleepy", "smile", "bunny", "freckles", "comet"),
    (163, "", "drop", "happy", "smile", "antenna", "spots", "none"),
    (164, "", "bean", "dot", "o", "rays", "stripes", "none"),
    (165, "", "orb", "happy", "o", "rays", "stripes", "ring"),
    (166, "", "drop", "round", "o", "flame", "none", "fluffy"),
    (167, "", "bean", "happy", "smile", "cat", "none", "comet"),
    (168, "", "bun", "dot", "cat", "rays", "spots", "none"),
    (169, "", "bun", "round", "fang", "none", "belly", "none"),
    (170, "", "orb", "mismatch", "o", "horns", "freckles", "fluffy"),
    (171, "", "orb", "dot", "fang", "antenna", "spots", "comet"),
    (172, "cosmic", "orb", "cyclops", "cat", "cat", "belly", "wisp"),
    (173, "cosmic", "cloud", "sparkle", "o", "none", "stripes", "none"),
    (174, "", "star", "round", "fang", "antenna", "spots", "none"),
    (175, "", "drop", "round", "smile", "bunny", "belly", "none"),
    (176, "", "orb", "round", "o", "horns", "belly", "comet"),
    (177, "", "bun", "happy", "fang", "horns", "spots", "comet"),
    (178, "", "cloud", "mismatch", "cat", "cat", "none", "wisp"),
    (179, "", "bun", "happy", "smile", "bunny", "stripes", "none"),
    (180, "", "bun", "happy", "cat", "horns", "belly", "leaf"),
    (181, "", "cloud", "dot", "smile", "bunny", "none", "fluffy"),
    (182, "", "star", "happy", "o", "cat", "belly", "leaf"),
    (183, "prism", "bun", "dot", "o", "rays", "belly", "leaf"),
    (184, "", "cloud", "round", "o", "bunny", "spots", "fluffy"),
    (185, "", "star", "happy", "smile", "flame", "freckles", "wisp"),
    (186, "", "cloud", "round", "cat", "rays", "belly", "none"),
    (187, "", "star", "round", "o", "flame", "belly", "wisp"),
    (188, "", "star", "sleepy", "o", "rays", "none", "ring"),
    (189, "cosmic", "bean", "cyclops", "smile", "rays", "stripes", "comet"),
    (2654435761, "", "bean", "dot", "fang", "sprout", "belly", "comet"),
    (1013904226, "", "star", "dot", "o", "bunny", "belly", "wisp"),
    (3668339987, "", "drop", "sleepy", "smile", "none", "belly", "leaf"),
    (2027808452, "", "cloud", "sparkle", "smile", "rays", "spots", "comet"),
    (387276917, "", "drop", "round", "smile", "none", "spots", "none"),
    (3041712678, "", "bun", "round", "fang", "none", "none", "wisp"),
    (1401181143, "", "bun", "sparkle", "fang", "none", "none", "comet"),
    (4055616904, "", "star", "dot", "fang", "flame", "none", "leaf"),
    (2415085369, "", "star", "dot", "fang", "cat", "stripes", "ring"),
    (774553834, "", "bean", "mismatch", "o", "sprout", "freckles", "ring"),
    (3428989595, "", "bun", "cyclops", "o", "bunny", "freckles", "none"),
    (1788458060, "", "bun", "dot", "cat", "antenna", "freckles", "fluffy"),
    (147926525, "", "orb", "dot", "o", "bunny", "freckles", "none"),
    (2802362286, "", "star", "cyclops", "o", "bunny", "belly", "comet"),
    (1161830751, "prism", "cloud", "happy", "cat", "sprout", "freckles", "ring"),
    (3816266512, "", "cloud", "sparkle", "cat", "cat", "stripes", "leaf"),
    (2175734977, "", "orb", "sparkle", "cat", "sprout", "spots", "wisp"),
    (535203442, "", "star", "cyclops", "o", "none", "stripes", "leaf"),
    (3189639203, "", "orb", "cyclops", "smile", "antenna", "belly", "none"),
    (1549107668, "", "cloud", "dot", "fang", "cat", "stripes", "wisp"),
    (4294967295, "", "star", "mismatch", "fang", "horns", "stripes", "comet"),
    (2147483648, "", "star", "dot", "fang", "antenna", "freckles", "ring"),
    (2147483647, "", "drop", "sparkle", "smile", "rays", "stripes", "ring"),
    (123456789012, "", "star", "dot", "smile", "flame", "spots", "none"),
    (9007199254740991, "", "star", "mismatch", "fang", "horns", "stripes", "comet"),
    (1700000000000, "", "cloud", "sparkle", "fang", "sprout", "stripes", "none"),
    (4294967296, "", "bean", "round", "cat", "horns", "belly", "fluffy"),
    (4294967297, "", "bun", "mismatch", "fang", "bunny", "belly", "leaf"),
    (99999999999, "", "drop", "happy", "fang", "horns", "freckles", "comet"),
];

#[test]
fn parts_match_the_app() {
    for &(seed, rare, shape, eyes, mouth, ears, mark, tail) in &JS_LOOKS {
        let p = looks(seed);
        let coat = match p.coat {
            12 => "prism",
            13 => "cosmic",
            n => {
                assert!(n < 12, "seed {seed}");
                ""
            }
        };
        assert_eq!(
            (coat, p.shape, p.eyes, p.mouth, p.ears, p.mark, p.tail),
            (rare, shape, eyes, mouth, ears, mark, tail),
            "seed {seed}"
        );
    }
}

// ---- Helpers ----

/// A test fighter with no Spirit, so no critical hits blur the numbers.
fn fighter(class: Class, cards: [&str; 4], eyes: Option<&'static str>) -> Fighter {
    let mut stats = base(class);
    stats.spirit = 0;
    Fighter {
        name: format!("{} test", class.key()),
        class,
        cards: cards.map(|k| by_key(k).unwrap()),
        eyes,
        stats,
        health_pct: 100,
        damage_pct: 100,
        boss: None,
        look: json!({"kind": "test"}),
    }
}

/// A fighter that won't fall in a few hits.
fn tank(class: Class, cards: [&str; 4]) -> Fighter {
    let mut f = fighter(class, cards, None);
    f.health_pct = 1000;
    f
}

fn orien_evo(seed: i64, evo: u8) -> Fighter {
    let k = kit(&looks(seed));
    let (health_pct, damage_pct) = crate::battle::growth::bonuses(evo);
    Fighter {
        name: format!("Orien {seed}"),
        class: k.class,
        cards: k.cards,
        eyes: Some(k.eyes),
        stats: k.stats,
        health_pct,
        damage_pct,
        boss: None,
        look: json!({"kind": "orien", "seed": seed, "outfit": null, "stage": "Local", "evo": evo, "owner": null}),
    }
}

fn orien(seed: i64) -> Fighter {
    orien_evo(seed, 0)
}

fn battle_with(seed: u64, mine: Vec<Fighter>, theirs: Vec<Fighter>) -> Battle {
    Battle::new(Setup { seed, sides: [mine, theirs], weather: None, night: false })
}

fn battle(mine: Vec<Fighter>, theirs: Vec<Fighter>) -> Battle {
    battle_with(7, mine, theirs)
}

/// Leaves `side`'s Orien in `slot` only the move `key` to use, so the
/// computer has no other pick.
fn only(b: &mut Battle, side: usize, slot: usize, key: &str) {
    let u = &mut b.units[side][slot];
    for i in 0..4 {
        u.uses[i] = if u.f.cards[i].key == key { 99 } else { 0 };
    }
}

/// Who moved, in order, as (side, card).
fn moved(ev: &[Event]) -> Vec<(u8, &'static str)> {
    ev.iter()
        .filter_map(|e| match *e {
            Event::Move { side, card, .. } => Some((side, card)),
            _ => None,
        })
        .collect()
}

fn sides_moved(ev: &[Event]) -> Vec<u8> {
    moved(ev).into_iter().map(|m| m.0).collect()
}

/// The damage of every hit on `side`, in order.
fn hits(ev: &[Event], side: u8) -> Vec<i32> {
    ev.iter()
        .filter_map(|e| match *e {
            Event::Hit { side: s, damage, .. } if s == side => Some(damage),
            _ => None,
        })
        .collect()
}

fn refusal(b: &mut Battle, picks: &[u8]) -> String {
    b.round(picks).unwrap_err().to_string()
}

fn focus(class: Class) -> f64 {
    1.0 + f64::from(base(class).focus) / 400.0
}

fn rounded(x: f64) -> i32 {
    x.round() as i32
}

/// Plays a battle to its end, the player picking as the computer would.
fn play_out(b: &mut Battle, bot: u64) -> (Vec<Vec<u8>>, Vec<Vec<Event>>) {
    let mut rng = Rng(bot);
    let (mut steps, mut logs) = (Vec::new(), Vec::new());
    while b.outcome().is_none() {
        let picks = vec![b.choose(0, &mut rng)];
        logs.push(b.round(&picks).unwrap());
        steps.push(picks);
    }
    (steps, logs)
}

// ---- Engine ----

#[test]
fn same_seed_and_picks_same_battle() {
    let setup = Setup {
        seed: 42,
        sides: [vec![orien(1), orien(2), orien(3)], strays::stage(1, 5).unwrap().strays],
        weather: Some(Class::Storm),
        night: true,
    };
    let mut b = Battle::new(setup.clone());
    let opening = b.view();
    let (steps, logs) = play_out(&mut b, 9);
    assert!(matches!(logs.last().unwrap().last(), Some(Event::End { .. })));
    assert!(steps.iter().all(|s| s.len() == 1 && s[0] <= 6));
    for _ in 0..2 {
        assert_eq!(Battle::new(setup.clone()).view(), opening);
        let (again, again_logs) = Battle::replay(setup.clone(), &steps).unwrap();
        assert_eq!(again_logs, logs);
        assert_eq!(again.view(), b.view());
        assert_eq!(again.outcome(), b.outcome());
        assert_eq!(again.round_number(), b.round_number());
    }
    // A finished battle takes no more steps.
    assert_eq!(refusal(&mut b, &[0]), "This battle is over.");
    // Another seed plays another battle.
    let other = Setup { seed: 43, ..setup };
    let (_, other_logs) = play_out(&mut Battle::new(other), 9);
    assert_ne!(other_logs, logs);
}

#[test]
fn picks_are_checked() {
    let tidal = tank(Class::Tidal, ["ripple", "bubble", "gust", "belly_bounce"]);
    let mut b = battle(vec![tidal.clone(), tidal.clone()], vec![tidal]);
    only(&mut b, 1, 0, "bubble");
    b.units[0][0].uses[1] = 0;
    let before = b.view();
    assert_eq!(refusal(&mut b, &[]), "Pick one move, or one Orien to swap to.");
    assert_eq!(refusal(&mut b, &[0, 1]), "Pick one move, or one Orien to swap to.");
    assert_eq!(refusal(&mut b, &[7]), "That isn't a move or an Orien.");
    assert_eq!(refusal(&mut b, &[1]), "No uses left for that move.");
    assert_eq!(refusal(&mut b, &[4]), "That Orien is already out.");
    assert_eq!(refusal(&mut b, &[6]), "There is no Orien there.");
    assert_eq!(b.view(), before, "a refused pick changes nothing");
    assert_eq!(b.round_number(), 1);
    b.units[0][1].asleep = true;
    assert_eq!(refusal(&mut b, &[5]), "That Orien is asleep.");
    let ev = b.round(&[0]).unwrap();
    assert_eq!(ev[0], Event::Turn { n: 1 });
    assert_eq!((b.round_number(), b.view()["turn"].as_i64()), (2, Some(2)));
}

#[test]
fn priority_then_speed_then_spirit_then_the_seed() {
    let order = |mine: &str, theirs: &str, speeds: (i32, i32)| {
        let mut a = tank(Class::Storm, [mine, "ripple", "bubble", "gust"]);
        let mut c = tank(Class::Grove, [theirs, "ripple", "bubble", "gust"]);
        (a.stats.speed, c.stats.speed) = speeds;
        let mut b = battle(vec![a], vec![c]);
        only(&mut b, 1, 0, theirs);
        sides_moved(&b.round(&[0]).unwrap())
    };
    // Priority beats Speed: Slipstream +1, Comet Trail -1, Hop Away +3.
    assert_eq!(order("slipstream", "ram", (1, 99)), [0, 1]);
    assert_eq!(order("ram", "slipstream", (99, 1)), [1, 0]);
    assert_eq!(order("comet_trail", "ram", (99, 1)), [1, 0]);
    assert_eq!(order("hop_away", "slipstream", (1, 99)), [0, 1]);
    assert_eq!(order("slipstream", "hop_away", (99, 1)), [1, 0]);
    // Equal priorities: the faster first, then the higher Spirit.
    assert_eq!(order("ripple", "ripple", (50, 40)), [0, 1]);
    assert_eq!(order("ripple", "ripple", (40, 50)), [1, 0]);
    let spirit = |mine: i32, theirs: i32| {
        let mut a = tank(Class::Storm, ["ripple", "bubble", "gust", "dazzle"]);
        let mut c = tank(Class::Grove, ["ripple", "bubble", "gust", "dazzle"]);
        (a.stats.spirit, c.stats.spirit, a.stats.speed, c.stats.speed) = (mine, theirs, 40, 40);
        let mut b = battle(vec![a], vec![c]);
        only(&mut b, 1, 0, "ripple");
        sides_moved(&b.round(&[0]).unwrap())
    };
    assert_eq!((spirit(10, 5), spirit(5, 10)), (vec![0, 1], vec![1, 0]));
    // Equal in everything: the seed, the same every time and not always the same side.
    let first = |seed: u64| {
        let mut a = tank(Class::Storm, ["ripple", "bubble", "gust", "dazzle"]);
        let mut c = tank(Class::Grove, ["ripple", "bubble", "gust", "dazzle"]);
        (a.stats.speed, c.stats.speed) = (40, 40);
        let mut b = battle_with(seed, vec![a], vec![c]);
        only(&mut b, 1, 0, "ripple");
        sides_moved(&b.round(&[0]).unwrap())[0]
    };
    let firsts: Vec<u8> = (0..40).map(first).collect();
    assert!(firsts.contains(&0) && firsts.contains(&1));
    assert_eq!(firsts, (0..40).map(first).collect::<Vec<_>>());
}

#[test]
fn the_class_edge_scales_damage() {
    // Ripple 75, of its own class (+20%), Tidal Focus 30. Wild beats Tempest,
    // Bright beats Wild, and the same pair is even.
    let hit = |defender: Class| {
        let mut b = battle(
            vec![tank(Class::Tidal, ["ripple", "bubble", "gust", "dazzle"])],
            vec![tank(defender, ["photosynth", "bubble", "gust", "dazzle"])],
        );
        only(&mut b, 1, 0, "photosynth");
        let ev = b.round(&[0]).unwrap();
        let edge = ev.iter().find_map(|e| match e {
            Event::Hit { side: 1, edge, .. } => Some(*edge),
            _ => None,
        });
        (hits(&ev, 1)[0], edge.unwrap())
    };
    let plain = 75.0 * 1.2 * focus(Class::Tidal);
    assert_eq!(hit(Class::Ember), (rounded(plain * 1.5), 1));
    assert_eq!(hit(Class::Storm), (rounded(plain * 1.5), 1));
    assert_eq!(hit(Class::Solar), (rounded(plain * 0.65), -1));
    assert_eq!(hit(Class::Astral), (rounded(plain * 0.65), -1));
    assert_eq!(hit(Class::Grove), (rounded(plain), 0));
    assert_eq!(hit(Class::Tidal), (rounded(plain), 0));
    // A move of another class than its user's has no same-class bonus.
    let mut b = battle(
        vec![tank(Class::Tidal, ["static_ping", "bubble", "gust", "dazzle"])],
        vec![tank(Class::Ember, ["photosynth", "bubble", "gust", "dazzle"])],
    );
    only(&mut b, 1, 0, "photosynth");
    assert_eq!(hits(&b.round(&[0]).unwrap(), 1), [rounded(55.0 * focus(Class::Tidal))]);
    // The view tells the edge of each move, 0 for one that does no damage.
    let b = battle(
        vec![tank(Class::Tidal, ["ripple", "photosynth", "static_ping", "dazzle"])],
        vec![tank(Class::Ember, ["photosynth", "bubble", "gust", "dazzle"])],
    );
    let moves = b.view()["moves"].clone();
    let edges: Vec<i64> = moves.as_array().unwrap().iter().map(|m| m["edge"].as_i64().unwrap()).collect();
    assert_eq!(edges, [1, 0, 0, -1], "ripple, photosynth (no damage), storm, solar");
}

#[test]
fn damage_bonuses_stack() {
    // Weather +5% for the attacker's class, night Stargazer +10%, Cheerful allies +5% each.
    let setup = |weather: Option<Class>, night: bool, team: Vec<Fighter>| {
        let mut foe = tank(Class::Grove, ["photosynth", "bubble", "gust", "dazzle"]);
        foe.health_pct = 3000;
        let mut b = Battle::new(Setup { seed: 7, sides: [team, vec![foe]], weather, night });
        only(&mut b, 1, 0, "photosynth");
        hits(&b.round(&[0]).unwrap(), 1)[0]
    };
    let lead = || tank(Class::Tidal, ["ripple", "bubble", "gust", "dazzle"]);
    let plain = 75.0 * 1.2 * 1.0 * focus(Class::Tidal);
    assert_eq!(setup(None, false, vec![lead()]), rounded(plain));
    assert_eq!(setup(Some(Class::Tidal), false, vec![lead()]), rounded(plain * 1.05));
    assert_eq!(setup(Some(Class::Solar), false, vec![lead()]), rounded(plain));
    let mut star = lead();
    star.eyes = Some("star");
    assert_eq!(setup(None, true, vec![star.clone()]), rounded(plain * 1.1));
    assert_eq!(setup(None, false, vec![star]), rounded(plain));
    let mut happy = lead();
    happy.eyes = Some("happy");
    let bench = vec![lead(), happy.clone(), happy.clone()];
    assert_eq!(setup(None, false, bench), rounded(plain * 1.05 * 1.05), "two Cheerful on the bench");
    assert_eq!(setup(None, false, vec![happy]), rounded(plain), "not for itself");
    // Steady eyes take 5% less.
    let mut steady = tank(Class::Grove, ["photosynth", "bubble", "gust", "dazzle"]);
    steady.eyes = Some("round");
    let mut b = battle(vec![lead()], vec![steady]);
    only(&mut b, 1, 0, "photosynth");
    assert_eq!(hits(&b.round(&[0]).unwrap(), 1), [rounded(plain * 0.95)]);
    // A damage_pct of 150 is 50% more.
    let mut strong = lead();
    strong.damage_pct = 150;
    assert_eq!(setup(None, false, vec![strong]), rounded(plain * 1.5));
}

#[test]
fn uses_run_out_and_scuffle_takes_over() {
    let tidal = tank(Class::Tidal, ["ripple", "bubble", "gust", "belly_bounce"]);
    let mut b = battle(vec![tidal.clone()], vec![tidal]);
    only(&mut b, 1, 0, "bubble");
    assert_eq!(b.view()["moves"][0]["uses"], 10);
    assert_eq!(b.view()["sides"][0][0]["uses"], json!([10, 8, 10, 6]));
    assert_eq!(b.view()["sides"][1][0]["uses"], json!([]), "the computer's are hidden");
    b.units[0][0].uses = [2, 1, 0, 0];
    let ev = b.round(&[0]).unwrap();
    assert!(ev.contains(&Event::Move { side: 0, slot: 0, card: "ripple", uses: 1 }));
    assert!(ev.contains(&Event::Move { side: 1, slot: 0, card: "bubble", uses: -1 }));
    assert_eq!(b.view()["moves"][0]["uses"], 1);
    b.round(&[1]).unwrap();
    assert_eq!(refusal(&mut b, &[1]), "No uses left for that move.");
    assert_eq!(b.view()["moves"][1], json!({"i": 1, "card": "bubble", "uses": 0, "max": 8, "edge": 0, "usable": false}));
    b.round(&[0]).unwrap();
    // Everything out: pick 0 is Scuffle, power 40 of its own class.
    let moves = b.view()["moves"].clone();
    assert_eq!(moves[0], json!({"i": 0, "card": "scuffle", "uses": 0, "max": 0, "edge": 0, "usable": true}));
    assert_eq!(moves[1]["usable"], false);
    assert_eq!(refusal(&mut b, &[2]), "No uses left for that move.");
    let ev = b.round(&[0]).unwrap();
    assert!(ev.contains(&Event::Move { side: 0, slot: 0, card: "scuffle", uses: 0 }));
    assert_eq!(hits(&ev, 1), [rounded(40.0 * 1.2 * focus(Class::Tidal))]);
    // The computer plays Scuffle too when it has nothing else.
    b.units[1][0].uses = [0; 4];
    let ev = b.round(&[0]).unwrap();
    assert!(ev.contains(&Event::Move { side: 1, slot: 0, card: "scuffle", uses: -1 }));
}

#[test]
fn a_swap_goes_first_and_takes_the_turn() {
    let a = tank(Class::Tidal, ["ripple", "bubble", "gust", "belly_bounce"]);
    let mut c = tank(Class::Grove, ["pounce", "bubble", "gust", "belly_bounce"]);
    c.stats.speed = 99;
    let mut b = battle(vec![a.clone(), a], vec![c]);
    only(&mut b, 1, 0, "pounce");
    let ev = b.round(&[5]).unwrap();
    assert_eq!(ev[1], Event::Swap { side: 0, slot: 1, from: 0 });
    // The attack lands on the one that came in, and the one swapped in didn't move.
    assert_eq!(moved(&ev), [(1, "pounce")]);
    let hit = ev.iter().find(|e| matches!(e, Event::Hit { .. })).unwrap();
    assert!(matches!(hit, Event::Hit { side: 0, slot: 1, .. }));
    assert_eq!(b.view()["active"], json!([1, 0]));
    assert_eq!(b.view()["sides"][0][1]["active"], true);
    assert_eq!(b.view()["sides"][0][0]["active"], false);
    assert_eq!(b.units[0][0].hp, b.units[0][0].max_hp, "the one that left is untouched");
    // Swapping back is allowed; the moves view follows the Orien in the arena.
    b.round(&[4]).unwrap();
    assert_eq!(b.view()["active"], json!([0, 0]));
}

#[test]
fn a_fallen_orien_makes_a_forced_swap() {
    let mut a = tank(Class::Tidal, ["ripple", "bubble", "gust", "belly_bounce"]);
    a.stats.speed = 1;
    let mut c = tank(Class::Ember, ["ram", "bubble", "gust", "belly_bounce"]);
    c.stats.speed = 99;
    let mut b = battle(vec![a.clone(), a.clone(), a], vec![c]);
    only(&mut b, 1, 0, "ram");
    b.units[0][0].hp = 1;
    let ev = b.round(&[0]).unwrap();
    assert!(ev.contains(&Event::Sleep { side: 0, slot: 0 }));
    assert!(!ev.iter().any(|e| matches!(e, Event::End { .. })));
    assert_eq!(sides_moved(&ev), [1], "it fell before its move");
    let v = b.view();
    assert_eq!((&v["must_swap"], &v["turn"], &v["round"]), (&json!(true), &json!(2), &json!(2)));
    assert_eq!(v["moves"][0]["usable"], false);
    let before = b.view();
    assert_eq!(refusal(&mut b, &[0]), "Your Orien fell asleep. Pick one to send in.");
    assert_eq!(refusal(&mut b, &[4]), "That Orien is asleep.");
    assert_eq!(b.view(), before);
    // The swap is a step of its own: free, nothing else happens, same turn.
    let ev = b.round(&[6]).unwrap();
    assert_eq!(ev, [Event::Swap { side: 0, slot: 2, from: 0 }]);
    let v = b.view();
    assert_eq!((&v["must_swap"], &v["turn"], &v["round"], &v["active"]), (&json!(false), &json!(2), &json!(3), &json!([2, 0])));
    assert_eq!(b.round_number(), 3);
    assert_eq!(b.units[1][0].uses[0], 98, "the computer didn't move again: only the first turn's Ram was used");
    // The next turn is turn 2.
    assert_eq!(b.round(&[0]).unwrap()[0], Event::Turn { n: 2 });
}

#[test]
fn the_computer_sends_in_its_next_orien() {
    let mut a = tank(Class::Ember, ["ram", "bubble", "gust", "belly_bounce"]);
    a.stats.speed = 99;
    let weak = fighter(Class::Grove, ["pounce", "bubble", "gust", "belly_bounce"], None);
    let mut b = battle(vec![a], vec![weak.clone(), weak]);
    b.units[1][0].hp = 1;
    let ev = b.round(&[0]).unwrap();
    let at = ev.iter().position(|e| *e == Event::Sleep { side: 1, slot: 0 }).unwrap();
    assert_eq!(ev[at + 1], Event::Swap { side: 1, slot: 1, from: 0 });
    assert_eq!(b.view()["active"], json!([0, 1]));
    assert_eq!(b.view()["must_swap"], false);
    assert_eq!(b.outcome(), None);
    // The one that was replaced doesn't get its move this turn.
    assert_eq!(sides_moved(&ev), [0]);
}

#[test]
fn a_battle_ends_when_a_side_has_nobody_standing() {
    let a = tank(Class::Ember, ["ram", "bubble", "gust", "belly_bounce"]);
    let weak = fighter(Class::Grove, ["pounce", "bubble", "gust", "belly_bounce"], None);
    let mut b = battle(vec![a.clone()], vec![weak.clone()]);
    b.units[1][0].hp = 1;
    let ev = b.round(&[0]).unwrap();
    assert_eq!(ev.last(), Some(&Event::End { outcome: Outcome::Won }));
    assert_eq!(b.view()["outcome"], "won");
    assert_eq!(b.view()["must_swap"], false);
    // Falling asleep with nobody on the bench is a loss.
    let mut b = battle(vec![weak.clone()], vec![a.clone()]);
    only(&mut b, 1, 0, "ram");
    b.units[0][0].hp = 1;
    b.units[1][0].f.stats.speed = 99;
    let ev = b.round(&[0]).unwrap();
    assert_eq!(ev.last(), Some(&Event::End { outcome: Outcome::Lost }));
    assert_eq!(b.view()["outcome"], "lost");
}

#[test]
fn both_falling_together_is_a_loss_for_the_player() {
    // Ram's recoil knocks out its user after it knocked out the last foe.
    let mut a = tank(Class::Ember, ["ram", "bubble", "gust", "belly_bounce"]);
    a.stats.speed = 99;
    let weak = fighter(Class::Grove, ["pounce", "bubble", "gust", "belly_bounce"], None);
    let mut b = battle(vec![a], vec![weak]);
    b.units[1][0].hp = 1;
    b.units[0][0].hp = 1;
    let ev = b.round(&[0]).unwrap();
    assert!(ev.contains(&Event::Sleep { side: 1, slot: 0 }));
    assert!(ev.contains(&Event::Sleep { side: 0, slot: 0 }));
    assert_eq!(ev.last(), Some(&Event::End { outcome: Outcome::Lost }));
    assert_eq!(b.outcome(), Some(Outcome::Lost));
    // And so is Dawn knocking out both.
    let f = fighter(Class::Grove, ["puffball", "bubble", "gust", "belly_bounce"], None);
    let mut b = battle(vec![f.clone()], vec![f]);
    only(&mut b, 1, 0, "puffball");
    b.turn = DAWN;
    b.units[0][0].hp = 20;
    b.units[1][0].hp = 20;
    let ev = b.round(&[0]).unwrap();
    assert_eq!(ev.last(), Some(&Event::End { outcome: Outcome::Lost }));
    assert!(ev.contains(&Event::Sleep { side: 1, slot: 0 }));
}

#[test]
fn dawn_bites_everyone_standing_from_turn_twelve() {
    assert_eq!(DAWN, 12);
    let grove = tank(Class::Grove, ["puffball", "bubble", "gust", "belly_bounce"]);
    let mut b = battle(vec![grove.clone(), grove.clone()], vec![grove]);
    only(&mut b, 1, 0, "puffball");
    b.turn = DAWN - 1;
    let ev = b.round(&[0]).unwrap();
    assert!(!ev.iter().any(|e| matches!(e, Event::Dawn { .. } | Event::Hurt { .. })));
    let ev = b.round(&[0]).unwrap();
    let at = ev.iter().position(|e| *e == Event::Dawn { damage: DAWN_FIRST }).expect("dawn at turn 12");
    let hurt: Vec<_> = ev[at + 1..]
        .iter()
        .filter_map(|e| match *e {
            Event::Hurt { side, slot, damage, why: "dawn", .. } => Some((side, slot, damage)),
            _ => None,
        })
        .collect();
    assert_eq!(hurt, vec![(0, 0, 30), (0, 1, 30), (1, 0, 30)], "the bench too");
    let ev = b.round(&[0]).unwrap();
    assert!(ev.contains(&Event::Dawn { damage: DAWN_FIRST + DAWN_MORE }));
    // Still going after turn 40: the player loses.
    let mut b = battle(vec![tank(Class::Grove, ["puffball", "bubble", "gust", "belly_bounce"])], vec![tank(Class::Grove, ["puffball", "bubble", "gust", "belly_bounce"])]);
    b.units[0][0].f.health_pct = 1000;
    only(&mut b, 1, 0, "puffball");
    b.turn = LAST_ROUND;
    b.units[0][0].hp = 10_000;
    b.units[1][0].hp = 10_000;
    b.units[0][0].max_hp = 10_000;
    b.units[1][0].max_hp = 10_000;
    // (Dawn has been biting for a long time; its bites are small next to that.)
    let ev = b.round(&[0]).unwrap();
    assert_eq!(ev.last(), Some(&Event::End { outcome: Outcome::Lost }));
}

#[test]
fn hop_away_and_tuck_in_fail_twice_in_a_row() {
    let hopper = tank(Class::Grove, ["hop_away", "tuck_in", "gust", "puffball"]);
    let attacker = tank(Class::Tidal, ["ripple", "bubble", "gust", "belly_bounce"]);
    let mut b = battle(vec![hopper.clone()], vec![attacker.clone()]);
    only(&mut b, 1, 0, "ripple");
    let ev = b.round(&[0]).unwrap();
    // It goes first (+3), dodges, the attack misses, and the dodge ends with the turn.
    assert_eq!(ev[1], Event::Move { side: 0, slot: 0, card: "hop_away", uses: 3 });
    assert_eq!(ev[2], Event::Status { side: 0, slot: 0, status: "dodge", on: true });
    assert!(ev.contains(&Event::Miss { side: 1, slot: 0, why: "dodge" }));
    assert!(hits(&ev, 0).is_empty());
    assert!(ev.contains(&Event::Status { side: 0, slot: 0, status: "dodge", on: false }));
    assert_eq!(b.view()["sides"][0][0]["statuses"], json!([]));
    // Twice in a row: it fails and the attack lands.
    let ev = b.round(&[0]).unwrap();
    assert!(ev.contains(&Event::Fail { side: 0, slot: 0, why: "again" }));
    assert!(!ev.iter().any(|e| matches!(e, Event::Miss { .. } | Event::Status { status: "dodge", .. })));
    assert_eq!(hits(&ev, 0).len(), 1);
    assert_eq!(b.units[0][0].uses[0], 2, "a failed move still spends its use");
    // A failure resets it: next turn it works again.
    let ev = b.round(&[0]).unwrap();
    assert!(ev.contains(&Event::Miss { side: 1, slot: 0, why: "dodge" }));
    // Another move in between resets it too.
    b.round(&[3]).unwrap();
    let ev = b.round(&[0]).unwrap();
    assert!(ev.contains(&Event::Miss { side: 1, slot: 0, why: "dodge" }));

    // Sharpshooter's attacks can't be dodged.
    let mut sharp = attacker.clone();
    sharp.eyes = Some("cyclops");
    let mut b = battle(vec![hopper], vec![sharp]);
    only(&mut b, 1, 0, "ripple");
    let ev = b.round(&[0]).unwrap();
    assert!(!ev.iter().any(|e| matches!(e, Event::Miss { .. })));
    assert_eq!(hits(&ev, 0).len(), 1);

    // Tuck In halves the damage of the turn, and fails twice in a row.
    let tucker = tank(Class::Grove, ["tuck_in", "puffball", "gust", "bubble"]);
    let hit_with = |pick: u8, turns: usize| {
        let mut b = battle(vec![tucker.clone()], vec![attacker.clone()]);
        only(&mut b, 1, 0, "ripple");
        let mut last = Vec::new();
        for _ in 0..turns {
            last = b.round(&[pick]).unwrap();
        }
        last
    };
    let plain = hits(&hit_with(1, 1), 0)[0];
    let ev = hit_with(0, 1);
    assert!(ev.contains(&Event::Status { side: 0, slot: 0, status: "guard", on: true }));
    let guarded = hits(&ev, 0)[0];
    assert!((guarded * 2 - plain).abs() <= 1, "{guarded} {plain}");
    let ev = hit_with(0, 2);
    assert!(ev.contains(&Event::Fail { side: 0, slot: 0, why: "again" }));
    assert_eq!(hits(&ev, 0)[0], plain);
}

#[test]
fn drain_and_recoil() {
    let ember = tank(Class::Ember, ["nibble", "ram", "gust", "bubble"]);
    let foe = tank(Class::Ember, ["photosynth", "bubble", "gust", "dazzle"]);
    let mut b = battle(vec![ember.clone()], vec![foe.clone()]);
    only(&mut b, 1, 0, "photosynth");
    b.units[0][0].hp = b.units[0][0].max_hp / 2;
    let start = b.units[0][0].hp;
    let ev = b.round(&[0]).unwrap();
    let dealt = hits(&ev, 1)[0];
    assert_eq!(dealt, rounded(70.0 * 1.2 * focus(Class::Ember)));
    let healed = ev.iter().find_map(|e| match *e {
        Event::Heal { side: 0, amount, hp, .. } => Some((amount, hp)),
        _ => None,
    });
    assert_eq!(healed, Some((dealt / 2, start + dealt / 2)));
    // Ram hurts its user for a quarter of what it dealt.
    let mut b = battle(vec![ember], vec![foe]);
    only(&mut b, 1, 0, "photosynth");
    let ev = b.round(&[1]).unwrap();
    let dealt = hits(&ev, 1)[0];
    assert_eq!(dealt, rounded(105.0 * 1.2 * focus(Class::Ember)));
    let recoil = ev.iter().find_map(|e| match *e {
        Event::Hurt { side: 0, damage, why: "recoil", .. } => Some(damage),
        _ => None,
    });
    assert_eq!(recoil, Some(dealt / 4));
    assert_eq!(b.units[0][0].hp, b.units[0][0].max_hp - dealt / 4);
}

#[test]
fn burn_takes_8_percent_for_3_turns_and_can_be_cleared() {
    let ember = tank(Class::Ember, ["kindle", "puffball", "sunburst", "halo"]);
    let foe = tank(Class::Grove, ["puffball", "bubble", "gust", "dazzle"]);
    let mut b = battle(vec![ember.clone()], vec![foe.clone()]);
    only(&mut b, 1, 0, "puffball");
    let tick = b.units[1][0].max_hp * 8 / 100;
    let ev = b.round(&[0]).unwrap();
    assert!(ev.contains(&Event::Status { side: 1, slot: 0, status: "burn", on: true }));
    let burn = |ev: &[Event]| ev.iter().find_map(|e| match *e {
        Event::Hurt { side: 1, damage, why: "burn", .. } => Some(damage),
        _ => None,
    });
    assert_eq!(burn(&ev), Some(tick));
    assert_eq!(b.view()["sides"][1][0]["statuses"], json!([{"status": "burn", "rounds": 2}]));
    assert_eq!(burn(&b.round(&[1]).unwrap()), Some(tick));
    let ev = b.round(&[1]).unwrap();
    assert_eq!(burn(&ev), Some(tick));
    assert!(ev.contains(&Event::Status { side: 1, slot: 0, status: "burn", on: false }));
    assert_eq!(burn(&b.round(&[1]).unwrap()), None, "three turns");
    // Burning again refreshes it to three.
    b.round(&[0]).unwrap();
    b.round(&[1]).unwrap();
    b.round(&[0]).unwrap();
    assert_eq!(b.view()["sides"][1][0]["statuses"][0], json!({"status": "burn", "rounds": 2}));
    // Halo clears the user's own burn and heals 25%; so does Sunburst the burn alone.
    let mut b = battle(vec![ember.clone()], vec![foe.clone()]);
    only(&mut b, 1, 0, "puffball");
    b.units[0][0].burn = 2;
    b.units[0][0].hp = b.units[0][0].max_hp / 2;
    let max = b.units[0][0].max_hp;
    let ev = b.round(&[3]).unwrap();
    assert!(ev.contains(&Event::Status { side: 0, slot: 0, status: "burn", on: false }));
    assert!(ev.iter().any(|e| matches!(e, Event::Heal { side: 0, amount, .. } if *amount == max * 25 / 100)));
    assert!(!ev.iter().any(|e| matches!(e, Event::Hurt { why: "burn", .. })));
    let mut b = battle(vec![ember], vec![foe]);
    only(&mut b, 1, 0, "puffball");
    b.units[0][0].burn = 2;
    let ev = b.round(&[2]).unwrap();
    assert!(ev.contains(&Event::Status { side: 0, slot: 0, status: "burn", on: false }));
    assert_eq!(b.units[0][0].burn, 0);
    // Burn only ticks for the Orien in the arena and waits on the bench.
    let grove = tank(Class::Grove, ["puffball", "bubble", "gust", "dazzle"]);
    let mut b = battle(vec![grove.clone(), grove.clone()], vec![grove]);
    only(&mut b, 1, 0, "puffball");
    b.units[0][0].burn = 3;
    let ev = b.round(&[5]).unwrap();
    assert!(!ev.iter().any(|e| matches!(e, Event::Hurt { why: "burn", .. })));
    assert_eq!(b.units[0][0].burn, 3);
}

#[test]
fn slow_makes_the_target_move_last_next_turn() {
    let mut a = tank(Class::Storm, ["static_ping", "puffball", "gust", "bubble"]);
    a.stats.speed = 10;
    let mut c = tank(Class::Grove, ["ripple", "bubble", "gust", "dazzle"]);
    c.stats.speed = 99;
    let mut b = battle(vec![a], vec![c]);
    only(&mut b, 1, 0, "ripple");
    let ev = b.round(&[0]).unwrap();
    assert_eq!(sides_moved(&ev), [1, 0]);
    assert!(ev.contains(&Event::Status { side: 1, slot: 0, status: "slow", on: true }));
    assert_eq!(b.view()["sides"][1][0]["statuses"], json!([{"status": "slow"}]));
    let ev = b.round(&[1]).unwrap();
    assert_eq!(sides_moved(&ev), [0, 1], "slowed: last, even though faster");
    assert!(ev.contains(&Event::Status { side: 1, slot: 0, status: "slow", on: false }));
    assert_eq!(sides_moved(&b.round(&[1]).unwrap()), [1, 0], "only for the one turn");
    // It stacks with a move's own priority: a slowed Comet Trail still goes last.
    let mut c = tank(Class::Astral, ["comet_trail", "bubble", "gust", "dazzle"]);
    c.stats.speed = 99;
    let a = tank(Class::Storm, ["static_ping", "puffball", "gust", "bubble"]);
    let mut b = battle(vec![a], vec![c]);
    only(&mut b, 1, 0, "comet_trail");
    b.units[1][0].slow = 2;
    assert_eq!(sides_moved(&b.round(&[1]).unwrap()), [0, 1]);
}

#[test]
fn the_wildcards_first_move_goes_first_once() {
    let mut wild = tank(Class::Ember, ["ripple", "bubble", "gust", "dazzle"]);
    wild.eyes = Some("mismatch");
    wild.stats.speed = 1;
    let mut c = tank(Class::Grove, ["ripple", "bubble", "gust", "dazzle"]);
    c.stats.speed = 99;
    let mut b = battle(vec![wild], vec![c]);
    only(&mut b, 1, 0, "ripple");
    assert_eq!(sides_moved(&b.round(&[0]).unwrap()), [0, 1]);
    assert_eq!(sides_moved(&b.round(&[0]).unwrap()), [1, 0]);
    // Swapping doesn't use it up.
    let mut wild = tank(Class::Ember, ["ripple", "bubble", "gust", "dazzle"]);
    wild.eyes = Some("mismatch");
    wild.stats.speed = 1;
    let plain = tank(Class::Ember, ["ripple", "bubble", "gust", "dazzle"]);
    let mut c = tank(Class::Grove, ["ripple", "bubble", "gust", "dazzle"]);
    c.stats.speed = 99;
    let mut b = battle(vec![plain, wild], vec![c]);
    only(&mut b, 1, 0, "ripple");
    b.round(&[5]).unwrap();
    assert_eq!(sides_moved(&b.round(&[0]).unwrap()), [0, 1]);
}

#[test]
fn second_wind_stands_once() {
    let mut sleepy = tank(Class::Ember, ["ripple", "bubble", "gust", "dazzle"]);
    sleepy.eyes = Some("sleepy");
    sleepy.stats.speed = 1;
    sleepy.health_pct = 100;
    let mut c = tank(Class::Ember, ["ram", "bubble", "gust", "dazzle"]);
    c.stats.speed = 99;
    let mut b = battle(vec![sleepy], vec![c]);
    only(&mut b, 1, 0, "ram");
    b.units[0][0].hp = 5;
    let ev = b.round(&[0]).unwrap();
    let hit = ev.iter().position(|e| matches!(e, Event::Hit { side: 0, hp: 1, damage: 4, .. })).expect("stands on 1");
    assert_eq!(ev[hit + 1], Event::Stand { side: 0, slot: 0, why: "second_wind" });
    assert_eq!(b.units[0][0].hp, 1);
    let ev = b.round(&[0]).unwrap();
    assert!(ev.contains(&Event::Sleep { side: 0, slot: 0 }));
    assert_eq!(ev.last(), Some(&Event::End { outcome: Outcome::Lost }));
}

#[test]
fn the_split_strikes_twice_for_60_percent() {
    let mut split = tank(Class::Storm, ["gust", "nibble", "puffball", "tiger_rush"]);
    split.boss = Some(Boss::Split);
    let plain = tank(Class::Storm, ["gust", "nibble", "puffball", "tiger_rush"]);
    let target = tank(Class::Storm, ["puffball", "bubble", "gust", "dazzle"]);
    let run = |boss: Fighter| {
        let mut b = battle(vec![target.clone()], vec![boss]);
        only(&mut b, 1, 0, "gust");
        b.round(&[0]).unwrap()
    };
    let (ev, normal) = (run(split), hits(&run(plain), 0));
    let strikes = hits(&ev, 0);
    assert_eq!(strikes.len(), 2);
    assert_eq!(normal.len(), 1);
    for s in &strikes {
        assert!((s - rounded(f64::from(normal[0]) * 0.6)).abs() <= 1, "{s} of {}", normal[0]);
    }
    let boss = ev.iter().position(|e| matches!(e, Event::Boss { side: 1, slot: 0, what: "split", .. })).unwrap();
    let first = ev.iter().position(|e| matches!(e, Event::Hit { .. })).unwrap();
    assert!(first < boss, "the second strike follows the first");
    // Gust's weakening lands once.
    assert_eq!(ev.iter().filter(|e| matches!(e, Event::Status { side: 0, status: "weak", on: true, .. })).count(), 1);
}

#[test]
fn the_rewind_goes_back_two_turns_once() {
    let ember = tank(Class::Ember, ["tiger_rush", "bubble", "gust", "dazzle"]);
    let mut rewind = fighter(Class::Astral, ["puffball", "stargaze", "comet_trail", "glow_up"], None);
    rewind.boss = Some(Boss::Rewind);
    rewind.health_pct = 300;
    let mut b = battle(vec![ember], vec![rewind]);
    only(&mut b, 1, 0, "puffball");
    let max = b.units[1][0].max_hp;
    b.turn = 5;
    b.units[1][0].past = vec![max, max - 10, max - 20, max - 30];
    b.units[1][0].hp = max / 2 + 5;
    let ev = b.round(&[0]).unwrap();
    let hit = ev.iter().position(|e| matches!(e, Event::Hit { side: 1, .. })).unwrap();
    // Back to its health at the start of turn 3.
    assert_eq!(ev[hit + 1], Event::Boss { side: 1, slot: 0, what: "rewind", hp: max - 20 });
    assert_eq!(b.units[1][0].hp, max - 20);
    // Only once.
    b.units[1][0].hp = max / 2 + 5;
    let ev = b.round(&[0]).unwrap();
    assert!(!ev.iter().any(|e| matches!(e, Event::Boss { .. })));
}

#[test]
fn the_first_checkpoint_hides_behind_its_guards() {
    let ember = tank(Class::Ember, ["tiger_rush", "bubble", "gust", "dazzle"]);
    let mut first = fighter(Class::Solar, ["puffball", "beam", "halo", "dazzle"], None);
    first.boss = Some(Boss::FirstCheckpoint);
    first.health_pct = 3000;
    let mut guard = fighter(Class::Grove, ["puffball", "bubble", "leaf_blade", "ripple"], None);
    guard.health_pct = 10;
    // Alone, then with a guard on the bench.
    let mut alone = battle(vec![ember.clone()], vec![first.clone()]);
    let mut guarded = battle(vec![ember], vec![first, guard]);
    assert_eq!(alone.view()["sides"][1][0]["statuses"], json!([]));
    assert_eq!(guarded.view()["sides"][1][0]["statuses"], json!([{"status": "steady"}]));
    only(&mut alone, 1, 0, "puffball");
    only(&mut guarded, 1, 0, "puffball");
    let full = hits(&alone.round(&[0]).unwrap(), 1)[0];
    let cut = hits(&guarded.round(&[0]).unwrap(), 1)[0];
    // Tiger Rush 110 x1.2 (Ember own) x1.5 (Tempest beats Bright) x focus, a quarter less while guarded.
    let expected = 110.0 * 1.2 * 1.5 * focus(Class::Ember);
    assert_eq!((full, cut), (rounded(expected), rounded(expected * 0.75)));
    // The guard falls asleep: no more cut.
    guarded.units[1][1].hp = 1;
    let mut ev = Vec::new();
    guarded.hurt(&mut ev, 1, 1, 50, "burn");
    assert!(ev.contains(&Event::Sleep { side: 1, slot: 1 }));
    assert!(ev.contains(&Event::Status { side: 1, slot: 0, status: "steady", on: false }));
}

#[test]
fn moves_do_what_they_say() {
    let grove = |cards: [&str; 4]| tank(Class::Grove, cards);
    // The foe does nothing but charge itself.
    let foe = || grove(["glow_up", "bubble", "gust", "dazzle"]);
    let play = |cards: [&str; 4], pick: u8| {
        let mut b = battle(vec![grove(cards)], vec![foe()]);
        only(&mut b, 1, 0, "glow_up");
        (b.round(&[pick]).unwrap(), b)
    };
    // Pounce: +30% on a target at full health.
    let pounce = |hp_off: i32| {
        let mut b = battle(vec![grove(["pounce", "bubble", "gust", "dazzle"])], vec![foe()]);
        only(&mut b, 1, 0, "glow_up");
        b.units[1][0].hp -= hp_off;
        hits(&b.round(&[0]).unwrap(), 1)[0]
    };
    let base_pounce = 65.0 * 1.2 * focus(Class::Grove);
    assert_eq!((pounce(0), pounce(1)), (rounded(base_pounce * 1.3), rounded(base_pounce)));
    // Leaf Blade: +30% on a target that is burned or slowed.
    let leaf = |burn: u8, slow: u8| {
        let mut b = battle(vec![grove(["leaf_blade", "bubble", "gust", "dazzle"])], vec![foe()]);
        only(&mut b, 1, 0, "glow_up");
        b.units[1][0].burn = burn;
        b.units[1][0].slow = slow;
        hits(&b.round(&[0]).unwrap(), 1)[0]
    };
    let base_leaf = 70.0 * 1.2 * focus(Class::Grove);
    assert_eq!((leaf(0, 0), leaf(2, 0), leaf(0, 1)), (rounded(base_leaf), rounded(base_leaf * 1.3), rounded(base_leaf * 1.3)));
    // Tiger Rush: +40% under half health.
    let rush = |hp: i32| {
        let mut b = battle(vec![tank(Class::Ember, ["tiger_rush", "bubble", "gust", "dazzle"])], vec![tank(Class::Ember, ["glow_up", "bubble", "gust", "dazzle"])]);
        only(&mut b, 1, 0, "glow_up");
        b.units[0][0].hp = hp;
        hits(&b.round(&[0]).unwrap(), 1)[0]
    };
    let max = tank(Class::Ember, ["tiger_rush", "bubble", "gust", "dazzle"]).stats.health() * 10;
    let base_rush = 110.0 * 1.2 * focus(Class::Ember);
    assert_eq!((rush(max), rush(max / 2 - 1)), (rounded(base_rush), rounded(base_rush * 1.4)));

    // Heals: Photosynth 40% (55% in daylight), Bubble 20% of the health it has, Halo 25%.
    let heal = |cards: [&str; 4], pick: u8, night: bool| {
        let mut b = Battle::new(Setup { seed: 7, sides: [vec![grove(cards)], vec![foe()]], weather: None, night });
        only(&mut b, 1, 0, "glow_up");
        b.units[0][0].hp = 100;
        let max = b.units[0][0].max_hp;
        let ev = b.round(&[pick]).unwrap();
        let amount = ev.iter().find_map(|e| match *e {
            Event::Heal { side: 0, amount, .. } => Some(amount),
            _ => None,
        });
        (amount, max)
    };
    let (amount, max) = heal(["photosynth", "bubble", "halo", "dazzle"], 0, false);
    assert_eq!(amount, Some(max * 55 / 100));
    assert_eq!(heal(["photosynth", "bubble", "halo", "dazzle"], 0, true).0, Some(max * 40 / 100));
    assert!(heal(["photosynth", "bubble", "halo", "dazzle"], 1, false).0.unwrap() >= max * 20 / 100 - 1);
    assert_eq!(heal(["photosynth", "bubble", "halo", "dazzle"], 2, false).0, Some(max * 25 / 100));
    // Healing never goes past full.
    let (ev, _) = play(["photosynth", "bubble", "halo", "dazzle"], 0);
    assert!(!ev.iter().any(|e| matches!(e, Event::Heal { side: 0, .. })));
}

#[test]
fn buffs_and_debuffs_last_until_the_next_attack() {
    let me = |cards: [&str; 4]| {
        let mut f = tank(Class::Solar, cards);
        f.stats.speed = 99;
        f
    };
    let foe = |cards: [&str; 4]| tank(Class::Solar, cards);
    let attack = |b: &mut Battle, pick: u8| hits(&b.round(&[pick]).unwrap(), 1);
    let setup = |cards: [&str; 4]| {
        let mut b = battle(vec![me(cards)], vec![foe(["photosynth", "bubble", "gust", "dazzle"])]);
        only(&mut b, 1, 0, "photosynth");
        b
    };
    let plain = rounded(70.0 * 1.2 * focus(Class::Solar));
    // Beam cheers the NEXT attack, not its own: +25%, once.
    let mut b = setup(["beam", "ripple", "gust", "glow_up"]);
    let ev = b.round(&[0]).unwrap();
    assert_eq!(hits(&ev, 1), [plain]);
    assert!(ev.contains(&Event::Status { side: 0, slot: 0, status: "cheer", on: true }));
    let ev = b.round(&[1]).unwrap();
    let ripple = 75.0 * focus(Class::Solar);
    assert_eq!(hits(&ev, 1), [rounded(ripple * 1.25 * 0.65)], "ripple is Wild, Solar is Bright");
    assert!(ev.contains(&Event::Status { side: 0, slot: 0, status: "cheer", on: false }));
    assert_eq!(attack(&mut b, 1), [rounded(ripple * 0.65)]);
    // Glow Up charges +60%.
    let mut b = setup(["bubble", "glow_up", "gust", "ripple"]);
    let ev = b.round(&[1]).unwrap();
    assert!(ev.contains(&Event::Status { side: 0, slot: 0, status: "charge", on: true }));
    assert_eq!(attack(&mut b, 3), [rounded(ripple * 0.65 * 1.6)]);
    assert_eq!(attack(&mut b, 3), [rounded(ripple * 0.65)]);
    // Stargaze: the next attack is a sure critical hit.
    let mut b = setup(["beam", "stargaze", "gust", "ripple"]);
    let ev = b.round(&[1]).unwrap();
    assert!(ev.iter().any(|e| matches!(e, Event::Hit { crit: false, .. })));
    assert!(ev.contains(&Event::Status { side: 0, slot: 0, status: "crit", on: true }));
    let ev = b.round(&[0]).unwrap();
    assert!(ev.iter().any(|e| matches!(e, Event::Hit { crit: true, .. })));
    assert_eq!(hits(&ev, 1), [rounded(plain as f64 * 1.5)]);
    let ev = b.round(&[0]).unwrap();
    assert!(ev.iter().any(|e| matches!(e, Event::Hit { crit: false, .. })));
    // Dazzle: the target's next attack misses, even turns later.
    let mut b = battle(vec![me(["dazzle", "gust", "puffball", "bubble"])], vec![foe(["ripple", "bubble", "gust", "dazzle"])]);
    only(&mut b, 1, 0, "ripple");
    let ev = b.round(&[0]).unwrap();
    assert!(ev.contains(&Event::Miss { side: 1, slot: 0, why: "dazzle" }), "it was dazzled before its move");
    assert!(hits(&ev, 0).is_empty());
    assert_eq!(b.view()["sides"][1][0]["statuses"], json!([]));
    assert_eq!(hits(&b.round(&[2]).unwrap(), 0).len(), 1, "once");
    // A move that does no damage doesn't use the dazzle up.
    let mut b = battle(vec![me(["dazzle", "gust", "puffball", "bubble"])], vec![foe(["puffball", "ripple", "gust", "dazzle"])]);
    b.units[1][0].flags |= DAZZLED;
    only(&mut b, 1, 0, "puffball");
    b.round(&[3]).unwrap();
    assert!(b.units[1][0].has(DAZZLED));
    // Gust weakens the next attack 30%, Puffball 50%; a Sharpshooter is never weakened.
    let theirs = |eyes: Option<&'static str>| {
        let mut f = tank(Class::Tidal, ["ripple", "bubble", "gust", "dazzle"]);
        f.eyes = eyes;
        f
    };
    let weakened = |pick: u8, eyes: Option<&'static str>| {
        let mut b = battle(vec![me(["gust", "puffball", "bubble", "dazzle"])], vec![theirs(eyes)]);
        only(&mut b, 1, 0, "ripple");
        let ev = b.round(&[pick]).unwrap();
        (hits(&ev, 0)[0], ev)
    };
    let normal = {
        let mut b = battle(vec![me(["gust", "puffball", "bubble", "dazzle"])], vec![theirs(None)]);
        only(&mut b, 1, 0, "ripple");
        b.units[0][0].uses = [0, 0, 1, 0];
        hits(&b.round(&[2]).unwrap(), 0)[0]
    };
    let (gust, ev) = weakened(0, None);
    assert!((gust - rounded(f64::from(normal) * 0.7)).abs() <= 1, "{gust} {normal}");
    assert!(ev.contains(&Event::Status { side: 1, slot: 0, status: "weak", on: true }));
    assert!(ev.contains(&Event::Status { side: 1, slot: 0, status: "weak", on: false }));
    let (lull, _) = weakened(1, None);
    assert!((lull - rounded(f64::from(normal) * 0.5)).abs() <= 1, "{lull} {normal}");
    assert_eq!(weakened(1, Some("cyclops")).0, normal);
}

#[test]
fn belly_bounce_sends_back_half() {
    let mut a = tank(Class::Tidal, ["belly_bounce", "bubble", "gust", "dazzle"]);
    a.stats.speed = 99;
    let c = tank(Class::Tidal, ["ripple", "bubble", "gust", "dazzle"]);
    let mut b = battle(vec![a], vec![c]);
    only(&mut b, 1, 0, "ripple");
    let ev = b.round(&[0]).unwrap();
    assert!(ev.contains(&Event::Status { side: 0, slot: 0, status: "reflect", on: true }));
    let taken = hits(&ev, 0)[0];
    let sent = ev.iter().find_map(|e| match *e {
        Event::Hurt { side: 1, slot: 0, damage, why: "reflect", .. } => Some(damage),
        _ => None,
    });
    assert_eq!(sent, Some(taken / 2));
    assert!(ev.contains(&Event::Status { side: 0, slot: 0, status: "reflect", on: false }));
}

#[test]
fn the_computer_plays_sensibly() {
    // Under 40% health with a heal, it heals.
    let cards = ["photosynth", "ripple", "nibble", "static_ping"];
    let mut b = battle(vec![tank(Class::Grove, ["ripple", "bubble", "gust", "dazzle"])], vec![fighter(Class::Grove, cards, None)]);
    b.units[1][0].hp = b.units[1][0].max_hp / 4;
    for seed in 0..30 {
        assert_eq!(b.choose(1, &mut Rng(seed)), 0, "seed {seed}");
    }
    // At full health it attacks, with the move that has the class edge.
    let foe = |class| tank(class, ["ripple", "bubble", "gust", "dazzle"]);
    let theirs = || fighter(Class::Tidal, ["ripple", "nibble", "bubble", "bubble"], None);
    let b = battle(vec![foe(Class::Ember)], vec![theirs()]);
    assert!((0..30).all(|s| b.choose(1, &mut Rng(s)) == 0), "Wild's Ripple beats Tempest");
    let b = battle(vec![foe(Class::Solar)], vec![theirs()]);
    assert!((0..30).all(|s| b.choose(1, &mut Rng(s)) == 1), "Tempest's Nibble beats Bright");
    // It never picks a move that is out of uses, and plays Scuffle with none left.
    let mut b = battle(vec![foe(Class::Ember)], vec![theirs()]);
    b.units[1][0].uses = [0, 0, 3, 0];
    assert!((0..30).all(|s| b.choose(1, &mut Rng(s)) == 2));
    b.units[1][0].uses = [0; 4];
    assert!((0..30).all(|s| b.choose(1, &mut Rng(s)) == 0));
    // Badly out-matched, with a better one on the bench, it sometimes swaps; never otherwise.
    let weak_lead = fighter(Class::Storm, ["gust", "puffball", "static_ping", "puffball"], None);
    let bright = fighter(Class::Solar, ["sunburst", "beam", "halo", "dazzle"], None);
    let b = battle(vec![tank(Class::Grove, ["pounce", "bubble", "gust", "dazzle"])], vec![weak_lead.clone(), bright]);
    let picks: Vec<u8> = (0..100).map(|s| b.choose(1, &mut Rng(s))).collect();
    let swaps = picks.iter().filter(|&&p| p >= 4).count();
    assert!((10..70).contains(&swaps), "{swaps} swaps");
    assert!(picks.iter().all(|&p| p < 4 || p == 5), "to the one on the bench");
    let alone = battle(vec![tank(Class::Grove, ["pounce", "bubble", "gust", "dazzle"])], vec![weak_lead]);
    assert!((0..100).all(|s| alone.choose(1, &mut Rng(s)) < 4), "nobody to swap to");
    // Whatever it picks is accepted, over whole battles of Oriens against Strays.
    for run in 0..30 {
        let (setup, bot) = trial(&strays::stage(1 + (run % 3) as u8, 10).unwrap().strays, run);
        let mut b = Battle::new(setup);
        let (steps, _) = play_out(&mut b, bot);
        assert!(!steps.is_empty());
    }
}

#[test]
fn view_shows_no_secrets() {
    let seed = 0xDEAD_BEEF_1234_5678_u64;
    let setup = Setup {
        seed,
        sides: [vec![orien(11), orien(12)], strays::stage(2, 10).unwrap().strays],
        weather: Some(Class::Grove),
        night: true,
    };
    let mut b = Battle::new(setup);
    let v = b.view();
    let mut keys: Vec<&String> = v.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["active", "dawn", "moves", "must_swap", "night", "outcome", "round", "sides", "turn", "weather"]);
    assert_eq!((&v["round"], &v["turn"], &v["dawn"], &v["night"], &v["weather"]), (&json!(1), &json!(1), &json!(12), &json!(true), &json!("grove")));
    assert_eq!(v["moves"].as_array().unwrap().len(), 4);
    assert_eq!(v["sides"][0][0]["uses"].as_array().unwrap().len(), 4);
    assert_eq!(v["sides"][1][0]["uses"], json!([]));
    assert_eq!(v["moves"][0]["max"], v["sides"][0][0]["uses"][0].clone());
    let mut rng = Rng(3);
    while b.outcome().is_none() {
        let view = b.view().to_string();
        assert!(!view.contains(&seed.to_string()) && !view.contains(&(seed as i64).to_string()));
        let picks = vec![b.choose(0, &mut rng)];
        let log = serde_json::to_string(&b.round(&picks).unwrap()).unwrap();
        assert!(!log.contains(&seed.to_string()));
    }
    let v = b.view();
    assert!(v["outcome"] == "won" || v["outcome"] == "lost");
    assert!(v["moves"].as_array().unwrap().iter().all(|m| m["usable"] == false));
}

#[test]
fn events_serialize_as_the_contract_says() {
    let ev = [
        Event::Turn { n: 2 },
        Event::Swap { side: 0, slot: 1, from: 0 },
        Event::Move { side: 1, slot: 0, card: "ram", uses: -1 },
        Event::Hit { side: 0, slot: 0, from_side: 1, from_slot: 0, card: "ram", damage: 5, hp: 4, crit: false, edge: -1 },
        Event::Miss { side: 1, slot: 0, why: "dodge" },
        Event::Status { side: 0, slot: 0, status: "slow", on: true },
        Event::Hurt { side: 0, slot: 0, damage: 3, hp: 1, why: "burn" },
        Event::Heal { side: 0, slot: 0, amount: 3, hp: 4 },
        Event::Stand { side: 0, slot: 0, why: "second_wind" },
        Event::Sleep { side: 0, slot: 0 },
        Event::Boss { side: 1, slot: 0, what: "split", hp: 9 },
        Event::Fail { side: 0, slot: 0, why: "again" },
        Event::Dawn { damage: 30 },
        Event::End { outcome: Outcome::Won },
    ];
    let tags: Vec<String> = ev.iter().map(|e| json!(e)["t"].as_str().unwrap().to_string()).collect();
    assert_eq!(tags, ["turn", "swap", "move", "hit", "miss", "status", "hurt", "heal", "stand", "sleep", "boss", "fail", "dawn", "end"]);
    assert_eq!(json!(ev[3]), json!({"t": "hit", "side": 0, "slot": 0, "from_side": 1, "from_slot": 0, "card": "ram", "damage": 5, "hp": 4, "crit": false, "edge": -1}));
    assert_eq!(json!(ev[13]), json!({"t": "end", "outcome": "won"}));
}

#[test]
fn fighter_json_shape() {
    let f = orien(1);
    let v = fighter_json(2, &f);
    let mut keys: Vec<&String> = v.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        ["active", "asleep", "boss", "cards", "class", "eyes", "hp", "look", "max_hp", "name", "slot", "stats", "statuses", "uses"]
    );
    assert_eq!(v["slot"], 2);
    assert_eq!(v["hp"], f.stats.health());
    assert_eq!(v["max_hp"], f.stats.health());
    assert_eq!(v["uses"], json!(f.cards.map(|c| c.uses)));
    assert_eq!(
        v["stats"],
        json!({"vigor": f.stats.vigor, "speed": f.stats.speed, "spirit": f.stats.spirit, "focus": f.stats.focus})
    );
    let boss = &strays::stage(3, 10).unwrap().strays[1];
    assert_eq!(fighter_json(1, boss)["boss"], "first_checkpoint");
    assert_eq!(fighter_json(1, boss)["look"]["boss"], "first_checkpoint");
}

// ---- Strays ----

#[test]
fn stages_are_complete() {
    let mut seeds = Vec::new();
    for chapter in 1..=CHAPTERS {
        for n in 1..=STAGES {
            let s = strays::stage(chapter, n).unwrap();
            assert_eq!((s.chapter, s.n, s.boss), (chapter, n, n == STAGES));
            let words = s.name.to_lowercase();
            assert!(!["block", "genesis", "orphan", "breed"].iter().any(|w| words.contains(w)), "{}", s.name);
            assert_eq!(s.strays.len(), if chapter == 1 && n <= 2 { 2 } else { 3 }, "{chapter}-{n}");
            for (slot, f) in s.strays.iter().enumerate() {
                assert!(!f.name.to_lowercase().contains("block"));
                assert_eq!(f.eyes, None);
                assert_eq!(f.look["kind"], "stray");
                assert_eq!(f.look["class"], f.class.key());
                assert_eq!(f.boss.is_some(), n == STAGES && slot == 1, "{chapter}-{n} boss in the middle");
                seeds.push(f.look["seed"].as_u64().unwrap());
                // One move per part, of its class or its partner's, mostly its own.
                for (card, part) in f.cards.iter().zip(["ears", "mouth", "tail", "mark"]) {
                    assert_eq!(card.part, part, "{}", f.name);
                    assert_eq!(card.class.edge(f.class), 0, "{} {}", f.name, card.key);
                }
                assert!(f.cards.iter().filter(|c| c.class == f.class).count() >= 2, "{}", f.name);
                let mut stats = base(f.class);
                for c in f.cards {
                    let p = part_points(c.class);
                    (stats.vigor, stats.speed, stats.spirit, stats.focus) =
                        (stats.vigor + p.vigor, stats.speed + p.speed, stats.spirit + p.spirit, stats.focus + p.focus);
                }
                assert_eq!(f.stats, stats);
            }
        }
        let bosses: Vec<_> = strays::stage(chapter, STAGES).unwrap().strays.iter().map(|f| f.boss).collect();
        let rule = [Boss::Split, Boss::Rewind, Boss::FirstCheckpoint][usize::from(chapter - 1)];
        assert_eq!(bosses, vec![None, Some(rule), None]);
        assert_eq!(
            strays::stage(chapter, STAGES).unwrap().strays[1].name,
            strays::CHAPTER_NAMES[usize::from(chapter - 1)].1
        );
    }
    seeds.sort();
    seeds.dedup();
    assert_eq!(seeds.len(), 88, "every Stray looks its own");
    assert!(
        strays::stage(0, 1).is_none()
            && strays::stage(4, 1).is_none()
            && strays::stage(1, 0).is_none()
            && strays::stage(1, 11).is_none()
    );
}

#[test]
fn the_moves_table_is_the_contract() {
    assert_eq!(CARDS.len(), 24);
    // key, class, power, uses, priority
    let table = [
        ("slipstream", Class::Storm, 45, 10, 1),
        ("pounce", Class::Grove, 65, 8, 0),
        ("hop_away", Class::Grove, 0, 4, 3),
        ("static_ping", Class::Storm, 55, 10, 0),
        ("ram", Class::Ember, 105, 4, 0),
        ("photosynth", Class::Grove, 0, 4, 0),
        ("kindle", Class::Ember, 70, 8, 0),
        ("sunburst", Class::Solar, 85, 6, 0),
        ("beam", Class::Solar, 70, 8, 0),
        ("stargaze", Class::Astral, 50, 8, 0),
        ("bubble", Class::Tidal, 40, 8, 0),
        ("nibble", Class::Ember, 70, 8, 0),
        ("tuck_in", Class::Tidal, 0, 5, 1),
        ("gust", Class::Storm, 50, 10, 0),
        ("comet_trail", Class::Astral, 125, 4, -1),
        ("puffball", Class::Storm, 0, 6, 0),
        ("leaf_blade", Class::Grove, 70, 8, 0),
        ("halo", Class::Astral, 0, 4, 0),
        ("glow_up", Class::Solar, 0, 5, 0),
        ("ripple", Class::Tidal, 75, 10, 0),
        ("belly_bounce", Class::Tidal, 40, 6, 0),
        ("tiger_rush", Class::Ember, 110, 4, 0),
        ("dazzle", Class::Solar, 40, 6, 0),
    ];
    for (key, class, power, uses, priority) in table {
        let c = by_key(key).unwrap();
        assert_eq!((c.class, c.power, c.uses, c.priority), (class, power, uses, priority), "{key}");
    }
    let scuffle = by_key("scuffle").unwrap();
    assert_eq!((scuffle.power, scuffle.uses, scuffle.part), (40, 0, "none"));
    let json = crate::battle::cards::cards_json();
    assert_eq!(json.as_array().unwrap().len(), 24);
    assert_eq!(json[0], serde_json::json!({
        "key": "slipstream", "part": "ears", "variant": "none", "class": "storm", "name": "Slipstream",
        "power": 45, "uses": 10, "priority": 1, "effect": "Goes first.",
    }));
    assert_eq!(json[23]["class"], serde_json::Value::Null);
}

// ---- Balance tools ----

/// Pairs "a,b;c,d;..." from an environment variable, for trying other
/// numbers in `balance` without building again.
fn pairs(name: &str) -> Option<Vec<(i32, i32)>> {
    let text = std::env::var(name).ok()?;
    Some(
        text.split(';')
            .map(|p| {
                let v: Vec<i32> = p.split(',').map(|x| x.trim().parse().unwrap()).collect();
                (v[0], v[1])
            })
            .collect(),
    )
}

/// The `run`th battle the balance tools play against `strays`: a random
/// team of three Oriens, weather and time of day, and the seed the player
/// bot blurs its picks with.
fn trial_evo(strays: &[Fighter], run: u64, evo: u8) -> (Setup, u64) {
    const SKIES: [Option<Class>; 7] = [
        None,
        Some(Class::Solar),
        Some(Class::Astral),
        Some(Class::Tidal),
        Some(Class::Grove),
        Some(Class::Storm),
        Some(Class::Ember),
    ];
    let mut r = Rng(run * 7919 + 17);
    let team = (0..3).map(|_| orien_evo(i64::from(r.next() as u32), evo)).collect();
    let weather = SKIES[r.below(7) as usize];
    let setup = Setup { seed: r.next(), sides: [team, strays.to_vec()], weather, night: r.chance(40) };
    (setup, r.next())
}

fn trial(strays: &[Fighter], run: u64) -> (Setup, u64) {
    trial_evo(strays, run, 0)
}

/// `runs` battles of random teams of three Oriens, played greedily, against
/// `strays`: wins, turns played and battles that saw Dawn.
fn simulate_evo(strays: &[Fighter], runs: u64, evo: u8) -> (u64, u64, u64) {
    let (mut wins, mut turns, mut dawn) = (0, 0, 0);
    for run in 0..runs {
        let (setup, bot) = trial_evo(strays, run, evo);
        let mut b = Battle::new(setup);
        play_out(&mut b, bot);
        wins += u64::from(b.outcome() == Some(Outcome::Won));
        turns += u64::from(b.turn - 1);
        dawn += u64::from(b.turn > DAWN);
    }
    (wins, turns, dawn)
}

fn simulate(strays: &[Fighter], runs: u64) -> (u64, u64, u64) {
    simulate_evo(strays, runs, 0)
}

/// A stage's Strays at other strengths: guards (h, d), a boss as many
/// times more as it has now over its guards, or `lift` if given.
fn at_strength(mut strays: Vec<Fighter>, (h, d): (i32, i32), lift: Option<(i32, i32)>) -> Vec<Fighter> {
    let guard = strays.iter().find(|f| f.boss.is_none()).map(|f| (f.health_pct, f.damage_pct)).unwrap();
    for f in &mut strays {
        let (lh, ld) = match (f.boss, lift) {
            (None, _) => (100, 100),
            (Some(_), Some(lift)) => lift,
            (Some(_), None) => (f.health_pct * 100 / guard.0, f.damage_pct * 100 / guard.1),
        };
        (f.health_pct, f.damage_pct) = (h * lh / 100, d * ld / 100);
    }
    strays
}

/// The balance check: a team of three random Oriens, played greedily,
/// against every stage. Prints win rates, turns and how often Dawn came.
/// BATTLE_RUNS (default 400), and to try other Stray strengths,
/// BATTLE_STRENGTH="h,d;h,d;..." (30 stages) and BATTLE_BOSS="h,d".
#[test]
#[ignore]
fn balance() {
    let runs: u64 = std::env::var("BATTLE_RUNS").ok().and_then(|n| n.parse().ok()).unwrap_or(400);
    let evo_mode = std::env::var("BATTLE_EVO").unwrap_or_else(|_| "0".into());
    let strength = pairs("BATTLE_STRENGTH");
    let lift = pairs("BATTLE_BOSS").map(|p| p[0]);
    println!("stage  evo  win%  turns  dawn%");
    for chapter in 1..=CHAPTERS {
        let evo: u8 = match evo_mode.as_str() {
            "chapter" => chapter - 1,
            other => other.parse().unwrap_or(0),
        };
        for n in 1..=STAGES {
            let mut strays = strays::stage(chapter, n).unwrap().strays;
            if let Some(table) = &strength {
                strays = at_strength(strays, table[usize::from((chapter - 1) * 10 + n - 1)], lift);
            }
            let (wins, turns, dawn) = simulate_evo(&strays, runs, evo);
            let pct = |x: u64| x as f64 * 100.0 / runs as f64;
            println!("{chapter}-{n:<3}   {evo}   {:>4.0}  {:>5.1}  {:>5.0}", pct(wins), turns as f64 / runs as f64, pct(dawn));
        }
    }
}

/// Finds, for each stage, the health that gives the target win rate at
/// the damage in BATTLE_DAMAGE (30 numbers, "d;d;..."), boss lift
/// BATTLE_BOSS, target win rates in BATTLE_TARGET ("w;w;..."). Prints a
/// STRENGTH table.
#[test]
#[ignore]
fn tune() {
    let runs: u64 = std::env::var("BATTLE_RUNS").ok().and_then(|n| n.parse().ok()).unwrap_or(400);
    let list = |name: &str| -> Vec<i32> {
        std::env::var(name).unwrap().split(';').map(|x| x.trim().parse().unwrap()).collect()
    };
    let (damage, target) = (list("BATTLE_DAMAGE"), list("BATTLE_TARGET"));
    let lift = pairs("BATTLE_BOSS").map(|p| p[0]);
    let mut table = Vec::new();
    for chapter in 1..=CHAPTERS {
        for n in 1..=STAGES {
            let i = usize::from((chapter - 1) * 10 + n - 1);
            let strays = strays::stage(chapter, n).unwrap().strays;
            let win = |h: i32| {
                simulate(&at_strength(strays.clone(), (h, damage[i]), lift), runs).0 as f64 * 100.0 / runs as f64
            };
            let (mut lo, mut hi) = (10, 400);
            while hi - lo > 1 {
                let mid = (lo + hi) / 2;
                // More health for the Strays, fewer wins.
                if win(mid) >= f64::from(target[i]) { lo = mid } else { hi = mid }
            }
            let (wins, turns, dawn) = simulate(&at_strength(strays.clone(), (lo, damage[i]), lift), runs);
            let pct = |x: u64| x as f64 * 100.0 / runs as f64;
            println!(
                "{chapter}-{n:<3} h {lo:>3} d {:>3}  win {:>4.0} (want {:>3})  turns {:>4.1}  dawn {:>3.0}",
                damage[i],
                pct(wins),
                target[i],
                turns as f64 / runs as f64,
                pct(dawn)
            );
            table.push(format!("({lo}, {})", damage[i]));
        }
    }
    println!("{}", table.join(", "));
}

/// Picks a lineup for every regular stage: for the strengths in
/// BATTLE_HEALTH and BATTLE_DAMAGE ("x;x;...", 30 each), the unused lineup
/// whose win rate is nearest BATTLE_TARGET, among BATTLE_TRIES random ones
/// (default 300), avoiding long battles (over about 9 turns, or Dawn often) and leaning on every kind evenly.
#[test]
#[ignore]
fn pick_lineups() {
    let runs: u64 = std::env::var("BATTLE_RUNS").ok().and_then(|n| n.parse().ok()).unwrap_or(200);
    let tries: usize = std::env::var("BATTLE_TRIES").ok().and_then(|n| n.parse().ok()).unwrap_or(300);
    let list = |name: &str| -> Vec<i32> {
        std::env::var(name).unwrap().split(';').map(|x| x.trim().parse().unwrap()).collect()
    };
    let (health, damage, target) = (list("BATTLE_HEALTH"), list("BATTLE_DAMAGE"), list("BATTLE_TARGET"));
    let kinds: Vec<&str> = strays::kinds().into_iter().filter(|k| !k.1).map(|k| k.0).collect();
    let mut used: Vec<Vec<&str>> = Vec::new();
    let mut count = std::collections::BTreeMap::<&str, i32>::new();
    let mut r = Rng(99);
    for chapter in 1..=CHAPTERS {
        for n in 1..STAGES {
            let i = usize::from((chapter - 1) * 10 + n - 1);
            let size = if chapter == 1 && n <= 2 { 2 } else { 3 };
            // Score, lineup, and its wins, turns and Dawns.
            let mut best: Option<(f64, Vec<&str>, [u64; 3])> = None;
            for _ in 0..tries {
                let mut pick: Vec<&str> = Vec::new();
                while pick.len() < size {
                    let k = kinds[r.below(kinds.len() as u32) as usize];
                    if !pick.contains(&k) {
                        pick.push(k);
                    }
                }
                let mut set = pick.clone();
                set.sort();
                let classes: Vec<Class> = pick.iter().map(|k| strays::named(k, 100, 100).class).collect();
                if used.contains(&set) || classes.iter().all(|c| *c == classes[0]) {
                    continue;
                }
                let strays: Vec<Fighter> = pick.iter().map(|k| strays::named(k, health[i], damage[i])).collect();
                let (wins, turns, dawn) = simulate(&strays, runs);
                let win = wins as f64 * 100.0 / runs as f64;
                let length = turns as f64 / runs as f64;
                let late = dawn as f64 * 100.0 / runs as f64;
                let overuse: i32 = pick.iter().map(|k| count.get(k).copied().unwrap_or(0)).sum();
                let score = (win - f64::from(target[i])).abs()
                    + (length - 9.5).max(0.0) * 4.0
                    + (late - 25.0).max(0.0) * 0.3
                    + f64::from(overuse) * 0.7;
                if best.as_ref().is_none_or(|b| score < b.0) {
                    best = Some((score, pick, [wins, turns, dawn]));
                }
            }
            let (_, pick, [wins, turns, dawn]) = best.unwrap();
            let pct = |x: u64| x as f64 * 100.0 / runs as f64;
            println!(
                "{chapter}-{n:<2} {:?}  win {:>3.0} (want {})  turns {:.1}  dawn {:.0}",
                pick,
                pct(wins),
                target[i],
                turns as f64 / runs as f64,
                pct(dawn)
            );
            for k in &pick {
                *count.entry(k).or_default() += 1;
            }
            let mut set = pick.clone();
            set.sort();
            used.push(set);
        }
    }
    println!("{count:?}");
}

/// Prints one battle of the balance runs, turn by turn:
/// BATTLE_STAGE="2-10" (default 1-1), BATTLE_RUN (default 0).
#[test]
#[ignore]
fn show_a_battle() {
    let stage = std::env::var("BATTLE_STAGE").unwrap_or("1-1".into());
    let (chapter, n) = stage.split_once('-').unwrap();
    let strays = strays::stage(chapter.parse().unwrap(), n.parse().unwrap()).unwrap().strays;
    let run = std::env::var("BATTLE_RUN").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
    let (setup, bot) = trial(&strays, run);
    for f in setup.sides.iter().flatten() {
        println!("{} {:?} {:?} {:?} hp {}", f.name, f.class, f.cards.map(|c| c.key), f.eyes, max_hp(f));
    }
    let mut b = Battle::new(setup);
    let mut rng = Rng(bot);
    while b.outcome().is_none() {
        let pick = b.choose(0, &mut rng);
        let v = b.view();
        println!("--- turn {} active {} pick {pick} uses {}", v["turn"], v["active"], v["sides"][0][b.active[0]]["uses"]);
        for e in b.round(&[pick]).unwrap() {
            println!("{}", serde_json::to_string(&e).unwrap());
        }
    }
}
