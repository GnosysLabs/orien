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

/// A test fighter with no Spirit, so no critical hits or last stands
/// blur the numbers.
fn fighter(class: Class, cards: [&str; 4], eyes: Option<&'static str>) -> Fighter {
    let mut stats = base(class);
    stats.spirit = 0;
    Fighter {
        name: format!("{} test", class.name()),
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

fn orien(seed: i64) -> Fighter {
    let k = kit(&looks(seed));
    Fighter {
        name: format!("Orien {seed}"),
        class: k.class,
        cards: k.cards,
        eyes: Some(k.eyes),
        stats: k.stats,
        health_pct: 100,
        damage_pct: 100,
        boss: None,
        look: json!({"kind": "orien", "seed": seed, "outfit": null, "stage": "Local", "owner": null}),
    }
}

fn battle(mine: Vec<Fighter>, theirs: Vec<Fighter>) -> Battle {
    Battle::new(Setup { seed: 7, sides: [mine, theirs], weather: None, night: false })
}

/// Empties every pile, then puts exactly these cards (fighter slot, card)
/// in each side's hand, with uids 0, 1, 2, ... (side 1's from 50).
fn deal(b: &mut Battle, mine: &[(u8, &str)], theirs: &[(u8, &str)]) {
    for (side, cards) in [mine, theirs].into_iter().enumerate() {
        b.piles[side] = Piles::default();
        for (i, &(slot, key)) in cards.iter().enumerate() {
            let uid = (side * 50 + i) as u8;
            b.piles[side].hand.push(Held { uid, slot, card: by_key(key).unwrap() });
        }
    }
}

fn hits(ev: &[Event], side: u8) -> Vec<(i32, i32)> {
    ev.iter()
        .filter_map(|e| match *e {
            Event::Hit { side: s, damage, blocked, .. } if s == side => Some((damage, blocked)),
            _ => None,
        })
        .collect()
}

fn hand_costs(b: &Battle) -> Vec<i64> {
    b.view()["hand"].as_array().unwrap().iter().map(|c| c["cost"].as_i64().unwrap()).collect()
}

fn refusal(b: &mut Battle, picks: &[u8]) -> String {
    b.round(picks).unwrap_err().to_string()
}

/// Plays a battle to its end, the player picking as the computer would.
fn play_out(b: &mut Battle, bot: u64) -> (Vec<Vec<u8>>, Vec<Vec<Event>>) {
    let mut rng = Rng(bot);
    let (mut rounds, mut logs) = (Vec::new(), Vec::new());
    while b.outcome().is_none() {
        let picks = b.choose(0, &mut rng, 10);
        logs.push(b.round(&picks).unwrap());
        rounds.push(picks);
    }
    (rounds, logs)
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
    let (rounds, logs) = play_out(&mut b, 9);
    assert!(matches!(logs.last().unwrap().last(), Some(Event::End { .. })));
    for _ in 0..2 {
        assert_eq!(Battle::new(setup.clone()).view(), opening);
        let (again, again_logs) = Battle::replay(setup.clone(), &rounds).unwrap();
        assert_eq!(again_logs, logs);
        assert_eq!(again.view(), b.view());
        assert_eq!(again.outcome(), b.outcome());
    }
    // A finished battle takes no more rounds.
    assert_eq!(refusal(&mut b, &[]), "This battle is over.");
}

#[test]
fn picks_are_checked() {
    let tidal = fighter(Class::Tidal, ["pounce", "bubble", "tuck_in", "ripple"], None);
    let mut b = battle(vec![tidal.clone()], vec![tidal]);
    deal(&mut b, &[(0, "pounce"), (0, "pounce"), (0, "tuck_in"), (0, "tuck_in"), (0, "ripple"), (0, "bubble")], &[]);
    let before = b.view();
    assert_eq!(refusal(&mut b, &[99]), "That card isn't in your hand.");
    assert_eq!(refusal(&mut b, &[0, 0]), "That card is picked twice.");
    assert_eq!(refusal(&mut b, &[2, 3]), "Each Orien can play Tuck In and Glow Up once a round.");
    assert_eq!(refusal(&mut b, &[0, 1, 2, 4, 5]), "An Orien can play at most 4 cards a round.");
    assert_eq!(refusal(&mut b, &[0, 1, 4, 5]), "Not enough energy.");
    assert_eq!(b.view(), before, "a refused pick changes nothing");
    assert_eq!(b.round_number(), 1);
    // Three energy: three 1-energy cards and the free Tuck In.
    let ev = b.round(&[0, 1, 2, 4]).unwrap();
    assert_eq!(ev.iter().filter(|e| matches!(e, Event::Play { side: 0, .. })).count(), 4);
    assert_eq!(b.round_number(), 2);
    assert_eq!(b.view()["energy"], 2, "0 left + 2 for round 2");
    // Passing is allowed.
    assert!(b.round(&[]).is_ok());
}

#[test]
fn energy_and_hands() {
    let mut b = battle(vec![orien(1), orien(2), orien(3)], vec![orien(4), orien(5), orien(6)]);
    let v = b.view();
    assert_eq!((v["energy"].as_i64(), v["hand"].as_array().unwrap().len(), v["deck"].as_i64()), (Some(3), 6, Some(18)));
    assert_eq!(v["enemy_hand"], 6);
    // The computer has nothing to play, so the player can wait.
    b.piles[1] = Piles::default();
    let ev = b.round(&[]).unwrap();
    assert_eq!(ev[0], Event::Round { n: 1, energy: 3 });
    assert!(ev.contains(&Event::Draw { count: 3 }));
    for (round, energy) in [(2, 5), (3, 7), (4, 9), (5, 10), (6, 10)] {
        assert_eq!(b.view()["energy"], energy, "round {round}");
        b.round(&[]).unwrap();
    }
    assert_eq!(b.view()["hand"].as_array().unwrap().len(), MAX_HAND, "hands stop at 12");
}

#[test]
fn dawn_bites_from_round_ten() {
    let grove = fighter(Class::Grove, ["pounce", "bubble", "leaf_blade", "ripple"], None);
    let mut b = battle(vec![grove.clone(), grove.clone()], vec![grove]);
    deal(&mut b, &[], &[]);
    b.round = DAWN - 1;
    let ev = b.round(&[]).unwrap();
    assert!(!ev.iter().any(|e| matches!(e, Event::Dawn { .. } | Event::Hurt { .. })));
    let ev = b.round(&[]).unwrap();
    let at = ev.iter().position(|e| *e == Event::Dawn { damage: DAWN_FIRST }).expect("dawn at round 10");
    let hurt: Vec<_> = ev[at + 1..]
        .iter()
        .filter_map(|e| match *e {
            Event::Hurt { side, slot, damage, why: "dawn", .. } => Some((side, slot, damage)),
            _ => None,
        })
        .collect();
    assert_eq!(hurt, vec![(0, 0, 30), (0, 1, 30), (1, 0, 30)]);
    let ev = b.round(&[]).unwrap();
    assert!(ev.contains(&Event::Dawn { damage: DAWN_FIRST + DAWN_MORE }));
}

#[test]
fn hop_away_dodges_the_first_attack() {
    let grove = fighter(Class::Grove, ["hop_away", "bubble", "leaf_blade", "ripple"], None);
    let ember = fighter(Class::Ember, ["ram", "nibble", "gust", "tiger_rush"], None);
    let mut b = battle(vec![grove], vec![ember]);
    deal(&mut b, &[(0, "hop_away")], &[(0, "nibble"), (0, "nibble")]);
    let full = b.units[0][0].hp;
    let ev = b.round(&[0]).unwrap();
    assert!(ev.contains(&Event::Status { side: 0, slot: 0, status: "hop", on: true }));
    let miss = ev.iter().position(|e| *e == Event::Miss { side: 0, slot: 0, why: "hop" }).expect("a miss");
    let hit = ev.iter().position(|e| matches!(e, Event::Hit { side: 0, .. })).expect("a hit");
    assert!(miss < hit, "the first attack misses, the second lands");
    assert_eq!(hits(&ev, 0).len(), 1);
    // Nibble 80 x1.1 (own class) x1.093 (Focus 28, second attack) x0.85
    // (Wild beats Tempest) = 82, 60 of it on the shield.
    assert_eq!(hits(&ev, 0)[0], (22, 60));
    assert_eq!(b.units[0][0].hp, full - 22);
}

#[test]
fn jam_makes_the_next_card_cost_more() {
    let storm = fighter(Class::Storm, ["static_ping", "nibble", "puffball", "tiger_rush"], None);
    let grove = fighter(Class::Grove, ["pounce", "bubble", "leaf_blade", "ripple"], None);
    let mut b = battle(vec![grove.clone()], vec![storm.clone()]);
    deal(&mut b, &[(0, "pounce"), (0, "leaf_blade")], &[(0, "static_ping")]);
    assert_eq!(hand_costs(&b), vec![1, 1]);
    let ev = b.round(&[]).unwrap();
    assert!(ev.contains(&Event::Status { side: 0, slot: 0, status: "jam", on: true }));
    assert_eq!(hand_costs(&b), vec![2, 2], "the jammed Orien's first card costs 1 more");
    assert_eq!(b.view()["sides"][0][0]["statuses"], json!([{"status": "jam"}]));
    // 5 energy: 2 for the jammed first card, 1 for the second.
    let ev = b.round(&[0, 1]).unwrap();
    assert!(ev.contains(&Event::Status { side: 0, slot: 0, status: "jam", on: false }));
    assert_eq!(b.energy[0], 5 - 3 + 2);
    // The computer pays it too.
    let mut b = battle(vec![storm], vec![grove]);
    deal(&mut b, &[(0, "static_ping")], &[(0, "pounce")]);
    b.round(&[0]).unwrap();
    assert!(b.units[1][0].has(JAM));
    assert_eq!(b.units[1][0].cost(by_key("pounce").unwrap(), true), 2);
}

#[test]
fn wildcard_first_card_is_free() {
    let wild = fighter(Class::Ember, ["ram", "nibble", "gust", "tiger_rush"], Some("mismatch"));
    let mut tough = fighter(Class::Grove, ["pounce", "bubble", "leaf_blade", "ripple"], None);
    tough.health_pct = 300;
    let mut b = battle(vec![wild.clone(), wild], vec![tough]);
    deal(&mut b, &[(0, "tiger_rush"), (0, "ram"), (1, "ram")], &[]);
    assert_eq!(hand_costs(&b), vec![0, 0, 0]);
    // Slot 0's Tiger Rush is free, its Ram costs 2, slot 1's Ram is free.
    b.round(&[0, 1, 2]).unwrap();
    assert_eq!(b.energy[0], 3 - 2 + 2);
    deal(&mut b, &[(0, "ram"), (1, "ram")], &[]);
    assert_eq!(hand_costs(&b), vec![2, 2], "only the first card of the battle");
}

#[test]
fn second_wind_and_last_stand() {
    let sleepy = fighter(Class::Ember, ["ram", "nibble", "gust", "tiger_rush"], Some("sleepy"));
    let ember = fighter(Class::Ember, ["ram", "nibble", "gust", "tiger_rush"], None);
    let mut b = battle(vec![sleepy], vec![ember.clone()]);
    deal(&mut b, &[], &[(0, "nibble")]);
    b.units[0][0].hp = 5;
    let ev = b.round(&[]).unwrap();
    let hit = ev.iter().position(|e| matches!(e, Event::Hit { side: 0, hp: 1, .. })).expect("stands on 1");
    assert_eq!(ev[hit + 1], Event::Stand { side: 0, slot: 0, why: "second_wind" });
    deal(&mut b, &[], &[(0, "nibble")]);
    let ev = b.round(&[]).unwrap();
    assert!(ev.contains(&Event::Sleep { side: 0, slot: 0 }));
    assert_eq!(ev.last(), Some(&Event::End { outcome: Outcome::Lost }));
    assert_eq!(b.view()["outcome"], "lost");

    // Last stand: 88 damage on 60 health is 28 too many, under Spirit 30.
    let mut hardy = ember.clone();
    hardy.stats.spirit = 30;
    let mut b = battle(vec![hardy], vec![ember]);
    deal(&mut b, &[], &[(0, "nibble")]);
    b.units[0][0].hp = 60;
    let ev = b.round(&[]).unwrap();
    assert!(ev.contains(&Event::Stand { side: 0, slot: 0, why: "last_stand" }));
    assert_eq!(b.units[0][0].hp, 1);
    deal(&mut b, &[], &[(0, "nibble")]);
    let ev = b.round(&[]).unwrap();
    assert!(ev.contains(&Event::Sleep { side: 0, slot: 0 }), "once a battle");
}

#[test]
fn the_split_strikes_twice() {
    let grove = fighter(Class::Grove, ["pounce", "bubble", "leaf_blade", "ripple"], None);
    let mut split = fighter(Class::Storm, ["static_ping", "nibble", "gust", "tiger_rush"], None);
    split.boss = Some(Boss::Split);
    let mut b = battle(vec![grove], vec![split]);
    deal(&mut b, &[], &[(0, "nibble"), (0, "static_ping")]);
    let ev = b.round(&[]).unwrap();
    let nibbles = ev.iter().filter(|e| matches!(e, Event::Hit { card: "nibble", .. })).count();
    let pings = ev.iter().filter(|e| matches!(e, Event::Hit { card: "static_ping", .. })).count();
    assert!(ev.iter().any(|e| matches!(e, Event::Boss { side: 1, slot: 0, what: "split", .. })));
    // Its first attack (whichever the computer played first) twice, the other once.
    assert_eq!(nibbles + pings, 3);
}

#[test]
fn the_rewind_goes_back_two_rounds() {
    let ember = fighter(Class::Ember, ["ram", "nibble", "gust", "tiger_rush"], None);
    let mut rewind = fighter(Class::Astral, ["sunburst", "stargaze", "comet_trail", "glow_up"], None);
    rewind.boss = Some(Boss::Rewind);
    rewind.health_pct = 300;
    let mut b = battle(vec![ember], vec![rewind]);
    let max = b.units[1][0].max_hp;
    b.round = 5;
    b.units[1][0].past = vec![max, max - 10, max - 20, max - 30];
    b.units[1][0].hp = max / 2 + 5;
    deal(&mut b, &[(0, "tiger_rush")], &[]);
    let ev = b.round(&[0]).unwrap();
    let hit = ev.iter().position(|e| matches!(e, Event::Hit { side: 1, .. })).unwrap();
    // Back to its health at the start of round 3.
    assert_eq!(ev[hit + 1], Event::Boss { side: 1, slot: 0, what: "rewind", hp: max - 20 });
    assert_eq!(b.units[1][0].hp, max - 20);
    // Only once.
    b.units[1][0].hp = max / 2 + 5;
    deal(&mut b, &[(0, "tiger_rush")], &[]);
    let ev = b.round(&[0]).unwrap();
    assert!(!ev.iter().any(|e| matches!(e, Event::Boss { .. })));
}

#[test]
fn the_first_checkpoint_hides_behind_its_guards() {
    let ember = fighter(Class::Ember, ["ram", "nibble", "gust", "tiger_rush"], None);
    let mut first = fighter(Class::Solar, ["sunburst", "beam", "halo", "dazzle"], None);
    first.boss = Some(Boss::FirstCheckpoint);
    first.health_pct = 300;
    let mut guard = fighter(Class::Grove, ["pounce", "bubble", "leaf_blade", "ripple"], None);
    guard.health_pct = 10;
    // Alone, then with a guard behind it.
    let mut alone = battle(vec![ember.clone()], vec![first.clone()]);
    let mut guarded = battle(vec![ember], vec![first, guard]);
    assert_eq!(alone.view()["sides"][1][0]["statuses"], json!([]));
    assert_eq!(guarded.view()["sides"][1][0]["statuses"], json!([{"status": "steady"}]));
    deal(&mut alone, &[(0, "tiger_rush")], &[]);
    deal(&mut guarded, &[(0, "tiger_rush")], &[]);
    let full = hits(&alone.round(&[0]).unwrap(), 1)[0].0;
    let cut = hits(&guarded.round(&[0]).unwrap(), 1)[0].0;
    // Tiger Rush 130 x1.1 x1.15 = 164, a quarter less while guarded.
    assert_eq!((full, cut), (164, 123));
    // The guard falls asleep: no more cut.
    guarded.units[1][1].hp = 1;
    let mut t = Turn::default();
    guarded.hurt(&mut t, 1, 1, 50, "burn");
    assert!(t.ev.contains(&Event::Sleep { side: 1, slot: 1 }));
    assert!(t.ev.contains(&Event::Status { side: 1, slot: 0, status: "steady", on: false }));
}

#[test]
fn cards_do_what_they_say() {
    let solar = fighter(Class::Solar, ["sunburst", "beam", "halo", "dazzle"], None);
    let tidal = fighter(Class::Tidal, ["pounce", "bubble", "tuck_in", "ripple"], None);
    let ember = fighter(Class::Ember, ["kindle", "nibble", "gust", "tiger_rush"], None);

    // Sunburst hits every enemy; Halo shields the whole team before anyone acts.
    let mut b = battle(vec![solar.clone(), solar.clone()], vec![tidal.clone(), tidal.clone(), tidal.clone()]);
    deal(&mut b, &[(0, "sunburst"), (1, "halo")], &[]);
    b.energy[0] = 10;
    let ev = b.round(&[0, 1]).unwrap();
    assert_eq!(hits(&ev, 1).len(), 3);
    assert!(matches!(ev[1], Event::Shield { side: 0, slot: 0, amount: 60, .. }));
    assert!(matches!(ev[2], Event::Shield { side: 0, slot: 1, amount: 60, .. }));

    // Kindle burns at the end of this round and the next.
    let mut b = battle(vec![ember.clone()], vec![tidal.clone()]);
    deal(&mut b, &[(0, "kindle")], &[]);
    let ev = b.round(&[0]).unwrap();
    assert!(ev.iter().any(|e| matches!(e, Event::Hurt { side: 1, damage: 20, why: "burn", .. })));
    assert_eq!(b.view()["sides"][1][0]["statuses"], json!([{"status": "burn", "rounds": 1}]));
    let ev = b.round(&[]).unwrap();
    assert!(ev.contains(&Event::Status { side: 1, slot: 0, status: "burn", on: false }));

    // Dazzle: the target's next attack misses, even a round later.
    let mut b = battle(vec![solar.clone()], vec![ember.clone()]);
    deal(&mut b, &[(0, "dazzle")], &[]);
    b.round(&[0]).unwrap();
    deal(&mut b, &[], &[(0, "nibble")]);
    let ev = b.round(&[]).unwrap();
    assert!(ev.contains(&Event::Miss { side: 0, slot: 0, why: "dazzle" }));

    // Ripple splashes the one behind; Bubble shields the weakest ally.
    let mut b = battle(vec![tidal.clone(), tidal.clone()], vec![ember.clone(), ember.clone()]);
    b.units[0][1].hp = 50;
    deal(&mut b, &[(0, "ripple"), (0, "bubble")], &[]);
    let ev = b.round(&[0, 1]).unwrap();
    assert!(ev.contains(&Event::Hurt { side: 1, slot: 1, damage: 20, hp: b.units[1][1].max_hp - 20, why: "splash" }));
    assert!(ev.contains(&Event::Shield { side: 0, slot: 1, amount: 60, shield: 60 }));

    // Glow Up: one more energy at the end of the round.
    let mut b = battle(vec![solar.clone()], vec![tidal.clone()]);
    let mut glow = solar.clone();
    glow.cards[3] = by_key("glow_up").unwrap();
    b.units[0][0] = Unit::new(glow);
    deal(&mut b, &[(0, "glow_up")], &[]);
    let ev = b.round(&[0]).unwrap();
    assert!(ev.contains(&Event::Energy { gained: 1, energy: 4 }));
    assert_eq!(b.view()["energy"], 6);

    // Beam cheers the next card an ally plays: +20%.
    let mut b = battle(vec![solar.clone(), ember.clone()], vec![tidal.clone()]);
    b.units[0][0].f.stats.speed = 99;
    deal(&mut b, &[(0, "beam"), (1, "nibble")], &[]);
    let ev = b.round(&[0, 1]).unwrap();
    // Nibble 80 x1.1 x0.85 (Wild beats Tempest) x1.2 = 90.
    assert!(ev.iter().any(|e| matches!(e, Event::Hit { card: "nibble", damage: 90, .. })));
    assert!(ev.contains(&Event::Status { side: 0, slot: 0, status: "cheer", on: false }));
}

#[test]
fn view_shows_no_secrets() {
    let seed = 0xDEAD_BEEF_1234_5678_u64;
    let setup = Setup {
        seed,
        sides: [vec![orien(11), orien(12)], strays::stage(2, 10).unwrap().strays],
        weather: None,
        night: false,
    };
    let mut b = Battle::new(setup);
    let mut rng = Rng(3);
    while b.outcome().is_none() {
        let view = b.view().to_string();
        assert!(!view.contains(&seed.to_string()) && !view.contains(&(seed as i64).to_string()));
        let hand: Vec<u64> = b.view()["hand"].as_array().unwrap().iter().map(|c| c["uid"].as_u64().unwrap()).collect();
        assert!(hand.iter().all(|&uid| b.piles[0].hand.iter().any(|h| u64::from(h.uid) == uid)));
        assert_eq!(b.view()["enemy_hand"], b.piles[1].hand.len());
        let picks = b.choose(0, &mut rng, 10);
        let log = serde_json::to_string(&b.round(&picks).unwrap()).unwrap();
        assert!(!log.contains(&seed.to_string()));
    }
}

#[test]
fn fighter_json_shape() {
    let f = orien(1);
    let v = fighter_json(2, &f);
    let mut keys: Vec<&String> = v.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "asleep", "boss", "cards", "class", "eyes", "hp", "look", "max_hp", "name", "shield", "slot", "stats",
            "statuses"
        ]
    );
    assert_eq!(v["slot"], 2);
    assert_eq!(v["hp"], f.stats.health());
    assert_eq!(v["max_hp"], f.stats.health());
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
                // One card per part, of its class or its partner's, mostly its own.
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
    assert_eq!(CARDS.len(), 23);
}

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
fn trial(strays: &[Fighter], run: u64) -> (Setup, u64) {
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
    let team = (0..3).map(|_| orien(i64::from(r.next() as u32))).collect();
    let weather = SKIES[r.below(7) as usize];
    let setup = Setup { seed: r.next(), sides: [team, strays.to_vec()], weather, night: r.chance(40) };
    (setup, r.next())
}

/// `runs` battles of random teams of three Oriens, played greedily, against
/// `strays`: wins, rounds played and battles that saw Dawn.
fn simulate(strays: &[Fighter], runs: u64) -> (u64, u64, u64) {
    let (mut wins, mut rounds, mut dawn) = (0, 0, 0);
    for run in 0..runs {
        let (setup, bot) = trial(strays, run);
        let mut b = Battle::new(setup);
        play_out(&mut b, bot);
        wins += u64::from(b.outcome() == Some(Outcome::Won));
        rounds += u64::from(b.round_number() - 1);
        dawn += u64::from(b.round_number() > DAWN);
    }
    (wins, rounds, dawn)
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
/// against every stage. Prints win rates, rounds and how often Dawn came.
/// BATTLE_RUNS (default 400), and to try other Stray strengths,
/// BATTLE_STRENGTH="h,d;h,d;..." (30 stages) and BATTLE_BOSS="h,d".
#[test]
#[ignore]
fn balance() {
    let runs: u64 = std::env::var("BATTLE_RUNS").ok().and_then(|n| n.parse().ok()).unwrap_or(400);
    let strength = pairs("BATTLE_STRENGTH");
    let lift = pairs("BATTLE_BOSS").map(|p| p[0]);
    println!("stage  win%  rounds  dawn%");
    for chapter in 1..=CHAPTERS {
        for n in 1..=STAGES {
            let mut strays = strays::stage(chapter, n).unwrap().strays;
            if let Some(table) = &strength {
                strays = at_strength(strays, table[usize::from((chapter - 1) * 10 + n - 1)], lift);
            }
            let (wins, rounds, dawn) = simulate(&strays, runs);
            let pct = |x: u64| x as f64 * 100.0 / runs as f64;
            println!("{chapter}-{n:<3}  {:>4.0}  {:>6.1}  {:>5.0}", pct(wins), rounds as f64 / runs as f64, pct(dawn));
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
            let (mut lo, mut hi) = (10, 150);
            while hi - lo > 1 {
                let mid = (lo + hi) / 2;
                if win(mid) >= f64::from(target[i]) { lo = mid } else { hi = mid }
            }
            let (wins, rounds, dawn) = simulate(&at_strength(strays.clone(), (lo, damage[i]), lift), runs);
            let pct = |x: u64| x as f64 * 100.0 / runs as f64;
            println!(
                "{chapter}-{n:<3} h {lo:>3} d {:>3}  win {:>4.0} (want {:>3})  rounds {:>4.1}  dawn {:>3.0}",
                damage[i],
                pct(wins),
                target[i],
                rounds as f64 / runs as f64,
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
/// (default 300), avoiding long battles and leaning on every kind evenly.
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
            // Score, lineup, and its wins, rounds and Dawns.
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
                let (wins, rounds, dawn) = simulate(&strays, runs);
                let win = wins as f64 * 100.0 / runs as f64;
                let length = rounds as f64 / runs as f64;
                let late = dawn as f64 * 100.0 / runs as f64;
                let overuse: i32 = pick.iter().map(|k| count.get(k).copied().unwrap_or(0)).sum();
                let score = (win - f64::from(target[i])).abs()
                    + (length - 6.5).max(0.0) * 4.0
                    + (late - 10.0).max(0.0) * 0.3
                    + f64::from(overuse) * 0.7;
                if best.as_ref().is_none_or(|b| score < b.0) {
                    best = Some((score, pick, [wins, rounds, dawn]));
                }
            }
            let (_, pick, [wins, rounds, dawn]) = best.unwrap();
            let pct = |x: u64| x as f64 * 100.0 / runs as f64;
            println!(
                "{chapter}-{n:<2} {:?}  win {:>3.0} (want {})  rounds {:.1}  dawn {:.0}",
                pick,
                pct(wins),
                target[i],
                rounds as f64 / runs as f64,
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

/// Prints one battle of the balance runs, round by round:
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
        let picks = b.choose(0, &mut rng, 10);
        let hand: Vec<_> = b.piles[0].hand.iter().map(|h| (h.uid, h.card.key)).collect();
        println!("--- energy {} hand {hand:?} picks {picks:?}", b.energy[0]);
        for e in b.round(&picks).unwrap() {
            println!("{}", serde_json::to_string(&e).unwrap());
        }
    }
}
