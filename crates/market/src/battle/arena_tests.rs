//! Tests for the Carnival Arena (a child of `arena`, so it sees its
//! insides): standings, battles, the season's end and its rewards, and
//! the HTTP API as the wallet asks it.

use super::*;
use crate::battle::adventure::tests::{AT, mined, orien, player};
use crate::battle::adventure::{CANT_EARN, MINE_FIRST};
use axum::http::StatusCode;

const DAY: u64 = 86_400;

#[test]
fn leagues_and_elo_work() {
    assert_eq!(league(950, None), ("Spark", 20));
    assert_eq!(league(1150, None), ("Flare", 60));
    assert_eq!(league(1350, None), ("Nova", 150));
    assert_eq!(league(1550, None), ("Supernova", 300));
    assert_eq!(league(1750, Some(3)), ("Prism", 500));
    assert_eq!(league(1750, Some(9)), ("Prism", 500));
    assert_eq!(league(1750, Some(10)), ("Supernova", 300));
    assert_eq!(league(1750, None), ("Supernova", 300));
    assert!(elo_delta(1000, 1000, true) > 0);
    assert!(elo_delta(1000, 1000, false) < 0);
    // What one side wins the other loses.
    for (mine, theirs) in [(1000, 1000), (1240, 980), (700, 1650)] {
        for won in [true, false] {
            assert_eq!(elo_delta(mine, theirs, won), -elo_delta(theirs, mine, !won), "{mine} {theirs} {won}");
        }
    }
    // Beating someone far below is worth next to nothing.
    assert!(elo_delta(1700, 900, true) <= 1);
}

#[test]
fn a_season_ends_where_the_next_begins() {
    let at = 1_797_689_000;
    let season = current_season(at);
    let ends = season_ends(season);
    assert!(ends > at && ends - at <= SEASON_DAYS * 86_400);
    assert_eq!(current_season(ends - 1), season);
    assert_eq!(current_season(ends), season + 1);
}

#[test]
fn a_side_fields_its_saved_team_else_its_first_three() {
    let own = [11, 12, 13, 14];
    // Saved order wins, also over the order they are owned in.
    assert_eq!(fielded(&own, &[14, 12]), vec![14, 12]);
    // One it no longer has is left out; a repeat counts once.
    assert_eq!(fielded(&own, &[99, 13, 13, 11]), vec![13, 11]);
    // Nothing saved, or nothing saved that is left: the first three.
    assert_eq!(fielded(&own, &[]), vec![11, 12, 13]);
    assert_eq!(fielded(&own, &[98, 99]), vec![11, 12, 13]);
    // Never more than three, and none when it has none.
    assert_eq!(fielded(&own, &[14, 13, 12, 11]), vec![14, 13, 12]);
    assert!(fielded(&[], &[11]).is_empty());
}

fn profile(store: &Store, account: i64, season: i64, rating: i64, wins: i64, losses: i64, defence: &str) {
    store
        .db
        .execute(
            "INSERT INTO arena_profiles (account, season, rating, wins, losses, defence, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)",
            params![account, season, rating, wins, losses, defence],
        )
        .unwrap();
}

/// A moment early in `season`.
fn early_in(season: i64) -> u64 {
    season as u64 * SEASON_DAYS * DAY + 3600
}

/// Rays `account` can spend, in hundredths.
fn balance(store: &Store, account: i64) -> i64 {
    store.db.query_row("SELECT COALESCE(SUM(carry), 0) FROM rays_balances WHERE account = ?1", [account], |r| r.get(0)).unwrap()
}

/// The Rays events of season rewards given to `account`: (season, hundredths).
fn rewards(store: &Store, account: i64) -> Vec<(i64, i64)> {
    let mut q = store.db.prepare("SELECT target, amount FROM rays_events WHERE account = ?1 AND kind = 'arena' AND status = 'settled' ORDER BY target").unwrap();
    q.query_map([account], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<rusqlite::Result<_>>().unwrap()
}

/// (rating, rank, league, reward, paid?) as `season` was settled for `account`.
fn result(store: &Store, account: i64, season: i64) -> Option<(i64, i64, String, i64, bool)> {
    store
        .db
        .query_row(
            "SELECT rating, rank, league, reward, paid IS NOT NULL FROM arena_results WHERE season = ?1 AND account = ?2",
            params![season, account],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()
        .unwrap()
}

fn says(error: anyhow::Error) -> String {
    error.to_string()
}

#[test]
fn me_says_where_someone_stands() {
    let store = Store::in_memory().unwrap();
    let ann = store.create_account("ann", "ann").unwrap().id;
    let bob = store.create_account("bob", "bob").unwrap().id;
    let dee = store.create_account("dee", "dee").unwrap().id;
    let season = 7;
    let at = early_in(season);
    profile(&store, ann, season, 1320, 9, 1, "[5,6]");
    profile(&store, bob, season, 1320, 4, 2, "[]");

    // Ranked as the board orders them: rating, then wins.
    let me = store.arena_me(ann, season, at).unwrap();
    assert_eq!(me["rank"], 1);
    assert_eq!(me["rating"], 1320);
    assert_eq!(me["battles"], 10);
    assert_eq!(me["qualified"], true);
    assert_eq!(me["league"], "Nova");
    assert_eq!(me["reward"], 150);
    assert_eq!(me["defence"], json!([5, 6]));
    assert_eq!((&me["defence_wins"], &me["defence_losses"]), (&json!(0), &json!(0)));
    assert_eq!(me["recent"], json!([]));
    assert_eq!(me["last_season"], Value::Null);
    assert_eq!(store.arena_me(bob, season, at).unwrap()["rank"], 2);
    let board = store.arena_board(season).unwrap();
    assert_eq!(board.iter().map(|row| row["account"].as_i64().unwrap()).collect::<Vec<_>>(), vec![ann, bob]);

    // Someone who never saved a team or fought: the start, no rank, no team.
    let new = store.arena_me(dee, season, at).unwrap();
    assert_eq!((new["rating"].as_i64(), new["rank"].is_null(), new["league"].as_str()), (Some(START_RATING), true, Some("Spark")));
    assert_eq!((new["battles"].as_i64(), new["defence"].clone()), (Some(0), json!([])));
    assert!(store.arena_defence(dee).unwrap().is_empty());
}

#[test]
fn battles_already_had_today_are_counted_by_opponent() {
    let store = Store::in_memory().unwrap();
    let day = 20_000u64;
    let at = day * 86_400 + 100;
    let fought = |attacker: i64, defender: i64, day: u64| {
        store
            .db
            .execute(
                "INSERT INTO arena_matches (season, day, attacker, defender, won, delta, at) VALUES (0, ?3, ?1, ?2, 1, 16, 0)",
                params![attacker, defender, day as i64],
            )
            .unwrap();
    };
    fought(1, 2, day);
    fought(1, 2, day);
    fought(1, 3, day);
    fought(1, 2, day - 1);
    fought(4, 2, day);
    let today = store.arena_fought_today(1, at).unwrap();
    assert_eq!((today.get(&2), today.get(&3), today.get(&4)), (Some(&2), Some(&1), None));
}

/// The Market that was live before the defender's rating moved had these
/// tables, maybe with rows in them: they get the new columns as it starts,
/// and what they hold is kept and read.
#[test]
fn tables_from_before_the_defender_moved_get_their_new_columns() {
    let store = Store::in_memory().unwrap();
    store
        .db
        .execute_batch(
            "DROP TABLE arena_profiles; DROP TABLE arena_matches; DROP TABLE arena_results; DROP TABLE arena_seasons;
             CREATE TABLE arena_profiles (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 season INTEGER NOT NULL,
                 rating INTEGER NOT NULL DEFAULT 1000,
                 wins INTEGER NOT NULL DEFAULT 0,
                 losses INTEGER NOT NULL DEFAULT 0,
                 defence TEXT NOT NULL DEFAULT '[]',
                 updated INTEGER NOT NULL
             );
             CREATE TABLE arena_matches (
                 id INTEGER PRIMARY KEY,
                 season INTEGER NOT NULL,
                 day INTEGER NOT NULL,
                 attacker INTEGER NOT NULL,
                 defender INTEGER NOT NULL,
                 won INTEGER NOT NULL,
                 delta INTEGER NOT NULL,
                 at INTEGER NOT NULL
             );
             CREATE INDEX arena_matches_pair_day ON arena_matches(attacker, defender, day);",
        )
        .unwrap();
    let ann = store.create_account("ann", "ann").unwrap().id;
    let bob = store.create_account("bob", "bob").unwrap().id;
    store
        .db
        .execute_batch(&format!(
            "INSERT INTO arena_profiles (account, season, rating, wins, losses, defence, updated) VALUES ({ann}, 7, 1100, 3, 1, '[9]', 0);
             INSERT INTO arena_profiles (account, season, rating, updated) VALUES ({bob}, 6, 1410, 0);
             INSERT INTO arena_matches (season, day, attacker, defender, won, delta, at) VALUES (7, 1, {ann}, {bob}, 1, 16, 5);"
        ))
        .unwrap();
    store.create_arena_tables().unwrap();
    // Twice changes nothing more.
    store.create_arena_tables().unwrap();
    let at = early_in(7);
    let me = store.arena_me(ann, 7, at).unwrap();
    assert_eq!((&me["rating"], &me["battles"], &me["defence_wins"], &me["defence_losses"]), (&json!(1100), &json!(4), &json!(0), &json!(0)));
    assert_eq!(me["defence"], json!([9]));
    // An old battle has no rating after it written down: told as it is.
    assert_eq!(me["recent"], json!([{ "at": 5, "opponent": bob, "opponent_name": "bob", "attacked": true, "won": true, "change": 16, "rating": null }]));
    let theirs = store.arena_recent(bob, 7).unwrap();
    assert_eq!((&theirs[0]["change"], &theirs[0]["won"], &theirs[0]["attacked"]), (&json!(0), &json!(false), &json!(false)));
    // And an old profile left in a season that ended is settled like any other.
    assert_eq!(store.arena_settle(at).unwrap(), vec![6]);
    assert_eq!(store.arena_me(bob, 7, at).unwrap()["rating"], 1000);
    assert_eq!(store.arena_me(ann, 7, at).unwrap()["rating"], 1100);
}

#[test]
fn a_battle_moves_both_ratings_and_a_defence_is_no_battle_of_your_own() {
    let store = Store::in_memory().unwrap();
    let (ann, bob, cy) = (player(&store, "ann"), player(&store, "bob"), player(&store, "cyd"));
    // Three days in one season.
    let season = current_season(AT) + 1;
    let t0 = early_in(season);
    assert_eq!(current_season(t0 + 3 * DAY), season);
    assert_eq!(says(store.arena_fight_seeded(ann, ann, 1, t0).unwrap_err()), NOT_YOURSELF);
    // Nobody is pulled into the arena: bob has to come first.
    assert_eq!(says(store.arena_fight_seeded(ann, bob, 1, t0).unwrap_err()), NOT_IN_ARENA);
    assert_eq!(store.arena_standing(bob, season).unwrap(), None);
    store.arena_set_defence(bob, &[orien(&store, bob)], t0).unwrap();
    // Somebody without an Orien can't enter.
    let empty = store.create_account("eve", "eve").unwrap().id;
    assert_eq!(says(store.arena_fight_seeded(empty, bob, 1, t0).unwrap_err()), NO_ORIEN);

    let first = store.arena_fight_seeded(ann, bob, 11, t0).unwrap();
    let won = first["outcome"] == "won";
    let delta = first["delta"].as_i64().unwrap();
    assert_eq!(delta, if won { 16 } else { -16 });
    assert_eq!((&first["old_rating"], &first["rating"]), (&json!(1000), &json!(1000 + delta)));
    assert_eq!((&first["opponent_rating"], &first["opponent_delta"]), (&json!(1000 - delta), &json!(-delta)));
    assert_eq!((&first["team"], &first["opponent_team"]), (&json!(["ann_pet"]), &json!(["bob_pet"])));
    assert_eq!(first["left_today"], 2);
    assert!(first["rounds"].as_u64().unwrap() >= 1);
    assert_eq!(first["rank"], if won { 1 } else { 2 });

    // The challenger had a battle; the challenged one a defence.
    let mine = store.arena_me(ann, season, t0).unwrap();
    assert_eq!((&mine["rating"], &mine["battles"]), (&json!(1000 + delta), &json!(1)));
    assert_eq!((&mine["wins"], &mine["losses"]), (&json!(i64::from(won)), &json!(i64::from(!won))));
    assert_eq!((&mine["defence_wins"], &mine["defence_losses"]), (&json!(0), &json!(0)));
    let theirs = store.arena_me(bob, season, t0).unwrap();
    assert_eq!((&theirs["rating"], &theirs["battles"], &theirs["wins"], &theirs["losses"]), (&json!(1000 - delta), &json!(0), &json!(0), &json!(0)));
    assert_eq!((&theirs["defence_wins"], &theirs["defence_losses"]), (&json!(i64::from(!won)), &json!(i64::from(won))));
    // Each sees the battle from their own side.
    assert_eq!(
        mine["recent"],
        json!([{ "at": t0, "opponent": bob, "opponent_name": "bob", "attacked": true, "won": won, "change": delta, "rating": 1000 + delta }])
    );
    assert_eq!(
        theirs["recent"],
        json!([{ "at": t0, "opponent": ann, "opponent_name": "ann", "attacked": false, "won": !won, "change": -delta, "rating": 1000 - delta }])
    );

    // Three times a day against the same one, then no more until tomorrow.
    assert_eq!(store.arena_fight_seeded(ann, bob, 12, t0 + 1).unwrap()["left_today"], 1);
    assert_eq!(store.arena_fight_seeded(ann, bob, 13, t0 + 2).unwrap()["left_today"], 0);
    assert_eq!(says(store.arena_fight_seeded(ann, bob, 14, t0 + 3).unwrap_err()), THREE_TODAY);
    assert_eq!(store.arena_me(ann, season, t0 + 3).unwrap()["battles"], 3);
    // Someone else is another count.
    store.arena_set_defence(cy, &[orien(&store, cy)], t0).unwrap();
    assert_eq!(store.arena_fight_seeded(ann, cy, 15, t0 + 4).unwrap()["left_today"], 2);
    for day in 1..=2u64 {
        for n in 0..3 {
            store.arena_fight_seeded(ann, bob, 20 + day * 3 + n, t0 + day * DAY + n).unwrap();
        }
    }
    let later = t0 + 2 * DAY + 10;
    // Ten battles of her own qualify ann; nine defences qualify bob for nothing.
    let mine = store.arena_me(ann, season, later).unwrap();
    assert_eq!((&mine["battles"], &mine["qualified"]), (&json!(10), &json!(true)));
    assert_eq!(mine["recent"].as_array().unwrap().len(), RECENT as usize);
    let theirs = store.arena_me(bob, season, later).unwrap();
    assert_eq!((&theirs["battles"], &theirs["qualified"]), (&json!(0), &json!(false)));
    assert_eq!(theirs["defence_wins"].as_i64().unwrap() + theirs["defence_losses"].as_i64().unwrap(), 9);
    // Nothing was made or lost along the way.
    let total: i64 = [ann, bob, cy].iter().map(|id| store.arena_me(*id, season, later).unwrap()["rating"].as_i64().unwrap()).sum();
    assert_eq!(total, 3 * START_RATING);
    // The board only counts battles of one's own too.
    let board = store.arena_board(season).unwrap();
    let row = |id: i64| board.iter().find(|row| row["account"] == id).unwrap().clone();
    assert_eq!((&row(ann)["battles"], &row(bob)["battles"], &row(bob)["qualified"]), (&json!(10), &json!(0), &json!(false)));
}

#[test]
fn nobody_falls_under_the_lowest_rating() {
    let store = Store::in_memory().unwrap();
    let (ann, bob) = (player(&store, "ann"), player(&store, "bob"));
    let season = current_season(AT);
    profile(&store, ann, season, LOWEST_RATING + 3, 0, 0, "[]");
    profile(&store, bob, season, LOWEST_RATING + 3, 0, 0, "[]");
    let fight = store.arena_fight_seeded(ann, bob, 5, AT).unwrap();
    let (mine, theirs) = (fight["rating"].as_i64().unwrap(), fight["opponent_rating"].as_i64().unwrap());
    assert_eq!(mine.min(theirs), LOWEST_RATING);
    assert_eq!(mine.max(theirs), LOWEST_RATING + 19);
    // What is told is what happened to the rating.
    assert_eq!(fight["old_rating"].as_i64().unwrap() + fight["delta"].as_i64().unwrap(), mine);
}

/// The Orien drawn from `seed`, as it enters a battle before it has grown.
fn fighter(seed: i64) -> crate::battle::engine::Fighter {
    let kit = crate::battle::cards::kit(&crate::battle::parts::looks(seed));
    crate::battle::engine::Fighter {
        name: format!("orien {seed}"),
        class: kit.class,
        cards: kit.cards,
        eyes: Some(kit.eyes),
        stats: kit.stats,
        health_pct: 100,
        damage_pct: 100,
        boss: None,
        look: json!({ "kind": "orien", "seed": seed }),
    }
}

/// How the arena plays a battle of `a` against `b`: whether the challenger won.
fn challenge(a: &[i64], b: &[i64], seed: u64) -> bool {
    let side = |seeds: &[i64]| seeds.iter().map(|seed| fighter(*seed)).collect::<Vec<_>>();
    let mut battle = Battle::new(Setup { seed, sides: [side(a), side(b)], weather: None, night: false });
    battle.play_out(seed.rotate_left(32) ^ 0xA5A5_5A5A_C3C3_3C3C);
    battle.outcome().expect("it ends") == Outcome::Won
}

/// The challenger's side used to play its first usable move every turn
/// against a defender that chose its moves: it won about one battle in
/// five between equals. Now both choose alike.
#[test]
fn both_sides_pick_their_moves_the_same_way() {
    let oriens: Vec<i64> = (1..=8).collect();
    let games = 300u64;
    // The same battle from the same seed.
    assert_eq!(challenge(&[1], &[2], 7), challenge(&[1], &[2], 7));
    // Everyone against everyone, both ways round: the challenger wins
    // about half. A little under, as a battle nobody wins (both asleep at
    // once, or the last turn) goes to the defender.
    let (mut won, mut played) = (0u64, 0u64);
    for a in &oriens {
        for b in &oriens {
            for seed in 0..games {
                won += u64::from(challenge(&[*a], &[*b], seed));
                played += 1;
            }
        }
    }
    let share = won as f64 / played as f64;
    assert!((0.44..=0.52).contains(&share), "the challenger won {share}");
    // An Orien against itself is the plainest case of it.
    let mirror = oriens.iter().flat_map(|o| (0..games).map(move |seed| (*o, seed))).filter(|(o, seed)| challenge(&[*o], &[*o], *seed)).count() as f64
        / (oriens.len() as u64 * games) as f64;
    assert!((0.36..=0.52).contains(&mirror), "against itself the challenger won {mirror}");
    // Teams of three swap in and out the same way.
    let team_won = (0..games).filter(|seed| challenge(&[1, 2, 3], &[1, 2, 3], *seed)).count() as f64 / games as f64;
    assert!((0.36..=0.56).contains(&team_won), "a team against itself won {team_won}");
}

#[test]
fn a_season_is_settled_once_and_pays_every_league_its_reward() {
    let store = Store::in_memory().unwrap();
    let season = current_season(AT);
    let end = season_ends(season) + 60;
    // Eleven at 1,700 or more: only the first ten are Prism.
    let top: Vec<i64> = (0..11).map(|i| player(&store, &format!("top{i:02}"))).collect();
    for (i, id) in top.iter().enumerate() {
        profile(&store, *id, season, 2000 - 10 * i as i64, 12, 0, "[]");
    }
    let (nova, flare, spark) = (player(&store, "nova"), player(&store, "flare"), player(&store, "spark"));
    let (short, idle, away, banned) = (player(&store, "short"), player(&store, "idle"), player(&store, "away"), player(&store, "banned"));
    profile(&store, nova, season, 1350, 8, 2, "[41]");
    profile(&store, flare, season, 1150, 5, 5, "[]");
    profile(&store, spark, season, 940, 1, 9, "[]");
    // Nine battles are one short; a saved team alone is no season at all.
    profile(&store, short, season, 1400, 9, 0, "[]");
    profile(&store, idle, season, 1000, 0, 0, "[42]");
    // Hasn't mined lately, and suspended: their rewards wait.
    profile(&store, away, season, 1310, 10, 0, "[]");
    profile(&store, banned, season, 1120, 10, 0, "[]");
    store.db.execute("UPDATE arena_profiles SET defence_wins = 2, defence_losses = 1 WHERE account = ?1", [nova]).unwrap();
    let everyone: Vec<i64> = top.iter().copied().chain([nova, flare, spark, short, idle, away, banned]).collect();
    for id in everyone.iter().filter(|id| **id != away) {
        mined(&store, *id, end);
    }
    store.suspend(banned, "test").unwrap();
    let before: Vec<i64> = everyone.iter().map(|id| balance(&store, *id)).collect();
    let gained = |id: i64| balance(&store, id) - before[everyone.iter().position(|e| *e == id).unwrap()];

    // Nothing to settle while the season runs.
    assert!(store.arena_settle(season_ends(season) - 1).unwrap().is_empty());
    assert_eq!(store.arena_settle(end).unwrap(), vec![season]);

    for (i, id) in top.iter().enumerate() {
        let (league, reward) = if i < 10 { ("Prism", 500) } else { ("Supernova", 300) };
        assert_eq!(result(&store, *id, season), Some((2000 - 10 * i as i64, i as i64 + 1, league.to_string(), reward, true)), "top {i}");
        assert_eq!(gained(*id), reward * RAY, "top {i}");
        assert_eq!(rewards(&store, *id), vec![(season, reward * RAY)]);
    }
    assert_eq!(result(&store, short, season), Some((1400, 12, "Nova".into(), 0, false)));
    assert_eq!(result(&store, nova, season), Some((1350, 13, "Nova".into(), 150, true)));
    assert_eq!(result(&store, away, season), Some((1310, 14, "Nova".into(), 150, false)));
    assert_eq!(result(&store, flare, season), Some((1150, 15, "Flare".into(), 60, true)));
    assert_eq!(result(&store, banned, season), Some((1120, 16, "Flare".into(), 60, false)));
    assert_eq!(result(&store, spark, season), Some((940, 18, "Spark".into(), 20, true)));
    assert_eq!(result(&store, idle, season), None);
    assert_eq!((gained(nova), gained(flare), gained(spark)), (150 * RAY, 60 * RAY, 20 * RAY));
    assert_eq!((gained(short), gained(idle), gained(away), gained(banned)), (0, 0, 0, 0));
    let (settled, players, owed): (i64, i64, i64) =
        store.db.query_row("SELECT settled, players, rewards FROM arena_seasons WHERE season = ?1", [season], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
    assert_eq!((settled, players, owed), (end as i64, 17, 10 * 500 + 300 + 150 + 150 + 60 + 60 + 20));

    // Everyone starts the new season at 1,000, the saved team kept.
    for id in &everyone {
        let me = store.arena_me(*id, season + 1, end).unwrap();
        assert_eq!((&me["rating"], &me["battles"], &me["defence_wins"], &me["defence_losses"]), (&json!(1000), &json!(0), &json!(0), &json!(0)), "{id}");
        assert!(me["rank"].as_i64().is_some());
    }
    assert_eq!(store.arena_defence(nova).unwrap(), vec![41]);
    assert_eq!(store.arena_defence(idle).unwrap(), vec![42]);
    assert!(store.arena_board(season).unwrap().is_empty());
    assert_eq!(store.arena_board(season + 1).unwrap().len(), 18);

    // How it ended is told, and why a reward still waits.
    let told = |id: i64, at: u64| store.arena_me(id, season + 1, at).unwrap()["last_season"].clone();
    assert_eq!(
        told(nova, end),
        json!({ "season": season, "rating": 1350, "rank": 13, "league": "Nova", "reward": 150, "paid": true, "battles": 10, "qualified": true, "why": null })
    );
    assert_eq!(
        told(short, end),
        json!({ "season": season, "rating": 1400, "rank": 12, "league": "Nova", "reward": 0, "paid": false, "battles": 9, "qualified": false, "why": null })
    );
    assert_eq!((&told(away, end)["paid"], &told(away, end)["why"]), (&json!(false), &json!(MINE_FIRST)));
    assert_eq!((&told(banned, end)["paid"], &told(banned, end)["why"]), (&json!(false), &json!(CANT_EARN)));
    assert_eq!(told(idle, end), Value::Null);

    // Settling again, or paying again, gives nothing twice.
    assert!(store.arena_settle(end + 1).unwrap().is_empty());
    assert!(store.arena_settle(end + DAY).unwrap().is_empty());
    for id in &everyone {
        assert_eq!(store.arena_pay(*id, end + 2).unwrap(), 0, "{id}");
    }
    assert_eq!((gained(top[0]), gained(nova), gained(away)), (500 * RAY, 150 * RAY, 0));
    assert_eq!(store.db.query_row("SELECT COUNT(*) FROM rays_events WHERE kind = 'arena'", [], |r| r.get::<_, i64>(0)).unwrap(), 14);

    // The reward that waited is paid once its owner can earn, and once only.
    let back = end + 3 * DAY;
    mined(&store, away, back);
    assert_eq!(store.arena_pay(away, back).unwrap(), 150 * RAY);
    assert_eq!(store.arena_pay(away, back + 1).unwrap(), 0);
    assert_eq!((gained(away), rewards(&store, away)), (150 * RAY, vec![(season, 150 * RAY)]));
    assert_eq!((&told(away, back)["paid"], &told(away, back)["why"]), (&json!(true), &Value::Null));
    // Season rewards stay out of the 30 social Rays a day.
    assert_eq!(store.rays_status(away, back, true).unwrap()["today"], 0.0);

    // A payment cut short after the Rays were written down is noted, not paid again.
    store.db.execute("UPDATE arena_results SET paid = NULL WHERE season = ?1 AND account = ?2", params![season, nova]).unwrap();
    assert_eq!(store.arena_pay(nova, end + 5).unwrap(), 0);
    assert_eq!((gained(nova), result(&store, nova, season).unwrap().4), (150 * RAY, true));
}

#[test]
fn a_new_season_is_settled_before_anything_in_it_counts() {
    let store = Store::in_memory().unwrap();
    let (ann, bob, cy) = (player(&store, "ann"), player(&store, "bob"), player(&store, "cyd"));
    let season = current_season(AT);
    profile(&store, ann, season, 1520, 12, 3, "[]");
    profile(&store, bob, season, 1180, 4, 8, "[]");
    // Cy last battled three seasons ago.
    profile(&store, cy, season - 3, 1710, 20, 1, "[]");

    // The first thing asked in the season settles every season before it:
    // here a challenge, which then starts from 1,000 on both sides.
    let next = early_in(season + 1);
    let fight = store.arena_fight_seeded(ann, bob, 3, next).unwrap();
    assert_eq!(fight["old_rating"], 1000);
    assert_eq!(fight["rating"].as_i64().unwrap() + fight["opponent_rating"].as_i64().unwrap(), 2000);
    assert_eq!(result(&store, ann, season).map(|r| (r.0, r.1, r.2, r.3)), Some((1520, 1, "Supernova".into(), 300)));
    assert_eq!(result(&store, bob, season).map(|r| (r.0, r.1, r.2, r.3)), Some((1180, 2, "Flare".into(), 60)));
    // The older season was ranked by itself: first of one, so Prism.
    assert_eq!(result(&store, cy, season - 3).map(|r| (r.0, r.1, r.2, r.3)), Some((1710, 1, "Prism".into(), 500)));
    let settled: Vec<i64> =
        store.db.prepare("SELECT season FROM arena_seasons ORDER BY season").unwrap().query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap();
    assert_eq!(settled, vec![season - 3, season]);
    let me = store.arena_me(ann, season + 1, next).unwrap();
    assert_eq!((&me["battles"], &me["last_season"]["season"], &me["last_season"]["reward"]), (&json!(1), &json!(season), &json!(300)));
    // Last season's battles aren't this season's.
    assert_eq!(me["recent"].as_array().unwrap().len(), 1);
    assert_eq!(store.arena_me(cy, season + 1, next).unwrap()["rating"], 1000);

    // Saving a team settles too: here the season after, where ann stands
    // with the one battle she had.
    let after = early_in(season + 2);
    store.arena_set_defence(cy, &[orien(&store, cy)], after).unwrap();
    assert_eq!(result(&store, ann, season + 1).map(|r| (r.1, r.3)), Some((if fight["outcome"] == "won" { 1 } else { 3 }, 0)));
    assert_eq!(store.arena_me(ann, season + 2, after).unwrap()["last_season"]["season"], season + 1);
    assert_eq!(store.arena_me(ann, season + 2, after).unwrap()["recent"], json!([]));
    // The first season wasn't written down a second time by the second settlement.
    assert_eq!(store.db.query_row("SELECT COUNT(*) FROM arena_results WHERE season = ?1", [season], |r| r.get::<_, i64>(0)).unwrap(), 2);
}

fn app_with(store: Store) -> Arc<App> {
    let mut random = [0u8; 8];
    getrandom::fill(&mut random).unwrap();
    let folder = crate::images::Folder::open(&std::env::temp_dir().join(format!("orien-arena-test-{}", hex::encode(random)))).unwrap();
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
        .unwrap(),
    )
}

/// How someone says who they are.
enum By<'a> {
    Nobody,
    Cookie(&'a str),
    Bearer(&'a str),
}

/// Asks as the wallet does.
async fn ask(app: &Arc<App>, by: By<'_>, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let mut request = axum::http::Request::builder().method(method).uri(path).header(header::CONTENT_TYPE, "application/json");
    request = match by {
        By::Nobody => request,
        By::Cookie(session) => request.header(header::COOKIE, format!("{}={session}", crate::api::COOKIE)),
        By::Bearer(session) => request.header(header::AUTHORIZATION, format!("Bearer {session}")),
    };
    let request = request.body(axum::body::Body::from(body.map(|b| b.to_string()).unwrap_or_default())).unwrap();
    let response = crate::api::router(app.clone()).oneshot(request).await.unwrap();
    let status = response.status();
    if status == StatusCode::OK {
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    }
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test]
async fn the_api_takes_the_wallets_session_and_plays_a_challenge() {
    const BOARD: &str = "/api/market/battle/arena";
    const DEFENCE: &str = "/api/market/battle/arena/defence";
    const FIGHT: &str = "/api/market/battle/arena/fight";
    let store = Store::in_memory().unwrap();
    let (ann, bob) = (player(&store, "ann"), player(&store, "bob"));
    let (hers, his) = (store.start_session(ann).unwrap(), store.start_session(bob).unwrap());
    let (her_orien, his_orien) = (orien(&store, ann), orien(&store, bob));
    let app = app_with(store);

    // Anyone may read the board; only someone signed in gets `me`.
    let (status, board) = ask(&app, By::Nobody, "GET", BOARD, None).await;
    assert_eq!(status, StatusCode::OK, "{board}");
    assert_eq!((&board["qualify"], &board["same_opponent_daily"], &board["leaderboard"]), (&json!(10), &json!(3), &json!([])));
    assert_eq!(board["season"], current_season(now()));
    assert!(board["season_ends"].as_u64().unwrap() > now());
    assert!(board.get("me").is_none());
    let (status, board) = ask(&app, By::Cookie(&hers), "GET", BOARD, None).await;
    assert_eq!(status, StatusCode::OK, "{board}");
    for key in ["account", "rating", "wins", "losses", "battles", "qualified", "league", "reward", "rank", "defence", "defence_wins", "defence_losses", "recent", "last_season"] {
        assert!(board["me"].get(key).is_some(), "{key}");
    }
    assert_eq!((&board["me"]["account"], &board["me"]["rating"], &board["me"]["rank"]), (&json!(ann), &json!(1000), &Value::Null));
    // A bearer token is taken as before.
    assert_eq!(ask(&app, By::Bearer(&his), "GET", BOARD, None).await.1["me"]["account"], bob);
    // A session nobody has is nobody: the board, without `me`.
    assert!(ask(&app, By::Cookie("nobody"), "GET", BOARD, None).await.1.get("me").is_none());

    // Saving a team and challenging need a session (401 Unauthorized).
    let refused = |words: &str| (StatusCode::BAD_REQUEST, json!({ "error": words }));
    let sign_in = (StatusCode::UNAUTHORIZED, json!({ "error": "sign in first" }));
    assert_eq!(ask(&app, By::Nobody, "POST", DEFENCE, Some(json!({ "oriens": [her_orien] }))).await, sign_in);
    assert_eq!(ask(&app, By::Nobody, "POST", FIGHT, Some(json!({ "defender": bob }))).await, sign_in);
    assert_eq!(ask(&app, By::Cookie(&hers), "POST", DEFENCE, Some(json!({ "oriens": [his_orien] }))).await, refused("Every defence Orien must be yours."));
    assert_eq!(ask(&app, By::Cookie(&hers), "POST", DEFENCE, Some(json!({ "oriens": [] }))).await, refused("Pick one to three of your Oriens for defence."));
    assert_eq!(ask(&app, By::Cookie(&hers), "POST", DEFENCE, Some(json!({ "oriens": [her_orien] }))).await, (StatusCode::OK, json!({ "ok": true })));
    let (_, board) = ask(&app, By::Cookie(&hers), "GET", BOARD, None).await;
    assert_eq!((&board["me"]["defence"], &board["me"]["rank"], board["leaderboard"].as_array().unwrap().len()), (&json!([her_orien]), &json!(1), 1));
    assert_eq!(board["leaderboard"][0]["left_today"], 0);

    // Bob hasn't come to the arena yet; then he has.
    assert_eq!(ask(&app, By::Cookie(&hers), "POST", FIGHT, Some(json!({ "defender": bob }))).await, refused(NOT_IN_ARENA));
    assert_eq!(ask(&app, By::Cookie(&hers), "POST", FIGHT, Some(json!({ "defender": ann }))).await, refused(NOT_YOURSELF));
    assert_eq!(ask(&app, By::Cookie(&his), "POST", DEFENCE, Some(json!({ "oriens": [his_orien] }))).await.0, StatusCode::OK);
    let mut rating = 1000;
    for left in [2, 1, 0] {
        let (status, fight) = ask(&app, By::Cookie(&hers), "POST", FIGHT, Some(json!({ "defender": bob }))).await;
        assert_eq!(status, StatusCode::OK, "{fight}");
        for key in ["outcome", "rating", "old_rating", "delta", "league", "reward", "rank", "rounds", "team", "opponent_team", "opponent_rating", "opponent_delta", "left_today"] {
            assert!(fight.get(key).is_some(), "{key}");
        }
        assert!(fight["outcome"] == "won" || fight["outcome"] == "lost");
        assert_eq!((&fight["old_rating"], &fight["left_today"]), (&json!(rating), &json!(left)));
        rating = fight["rating"].as_i64().unwrap();
        assert_eq!(rating + fight["opponent_rating"].as_i64().unwrap(), 2000);
    }
    assert_eq!(ask(&app, By::Cookie(&hers), "POST", FIGHT, Some(json!({ "defender": bob }))).await, refused(THREE_TODAY));

    // Both find it on their page: her three battles, his three defences.
    let (_, board) = ask(&app, By::Cookie(&hers), "GET", BOARD, None).await;
    let me = &board["me"];
    assert_eq!((&me["rating"], &me["battles"], me["recent"].as_array().unwrap().len()), (&json!(rating), &json!(3), 3));
    assert_eq!((&me["recent"][0]["opponent"], &me["recent"][0]["opponent_name"], &me["recent"][0]["attacked"]), (&json!(bob), &json!("bob"), &json!(true)));
    let row = |id: i64| board["leaderboard"].as_array().unwrap().iter().find(|row| row["account"] == id).unwrap().clone();
    assert_eq!((&row(bob)["left_today"], &row(ann)["left_today"], &row(bob)["battles"]), (&json!(0), &json!(0), &json!(0)));
    let (_, board) = ask(&app, By::Cookie(&his), "GET", BOARD, None).await;
    let me = &board["me"];
    assert_eq!((&me["rating"], &me["battles"], &me["qualified"]), (&json!(2000 - rating), &json!(0), &json!(false)));
    assert_eq!(me["defence_wins"].as_i64().unwrap() + me["defence_losses"].as_i64().unwrap(), 3);
    assert_eq!((&me["recent"][0]["opponent"], &me["recent"][0]["attacked"], &me["recent"][0]["rating"]), (&json!(ann), &json!(false), &json!(2000 - rating)));
    // He may still challenge her today.
    let row = |id: i64| board["leaderboard"].as_array().unwrap().iter().find(|row| row["account"] == id).unwrap().clone();
    assert_eq!(row(ann)["left_today"], 3);
}

fn home_orien(store: &Store, owner: i64, name: &str, seed: i64) -> i64 {
    let id = store.create_account(name, name).unwrap().id;
    store
        .db
        .execute(
            "INSERT INTO pet_home (owner, account, seed, traits, likes, hatched, fed_days, fed_day, fed_at, moved)
             VALUES (?1, ?2, ?3, '[]', '[]', 1, 8, 1, 1, 1)",
            params![owner, id, seed],
        )
        .unwrap();
    id
}

#[test]
fn defence_rejects_duplicate_and_more_than_three_oriens() {
    let store = Store::in_memory().unwrap();
    let ann = player(&store, "ann");
    let o1 = orien(&store, ann);
    let o2 = home_orien(&store, ann, "ann_h1", 2);
    let o3 = home_orien(&store, ann, "ann_h2", 3);
    let o4 = home_orien(&store, ann, "ann_h3", 4);
    let at = early_in(current_season(AT));

    assert_eq!(says(store.arena_set_defence(ann, &[o1, o1], at).unwrap_err()), TEAM_TWICE);
    assert_eq!(says(store.arena_set_defence(ann, &[o1, o2, o3, o4], at).unwrap_err()), "Pick one to three of your Oriens for defence.");
    store.arena_set_defence(ann, &[o1, o2, o3], at).unwrap();
    assert_eq!(store.arena_defence(ann).unwrap(), vec![o1, o2, o3]);
}

#[test]
fn suspended_and_banned_accounts_are_refused_and_excluded_from_prism() {
    let store = Store::in_memory().unwrap();
    let season = current_season(AT);
    let t0 = early_in(season);
    let end = season_ends(season) + 60;

    // 12 players above 1700: #1 is suspended, #2 is room-banned, so the
    // other 10 all take Prism slots.
    let top: Vec<i64> = (0..12).map(|i| player(&store, &format!("p{i:02}"))).collect();
    for (i, id) in top.iter().enumerate() {
        orien(&store, *id);
        profile(&store, *id, season, 2000 - 10 * i as i64, 12, 0, "[]");
        mined(&store, *id, end);
    }
    store.suspend(top[0], "test").unwrap();
    store.room_ban(None, top[1], "test").unwrap();

    // Suspended and room-banned callers cannot save a defence or challenge.
    let o0 = store.oriens(top[0]).unwrap()[0].account.unwrap();
    let o1 = store.oriens(top[1]).unwrap()[0].account.unwrap();
    assert_eq!(says(store.arena_set_defence(top[0], &[o0], t0).unwrap_err()), CANT_ENTER);
    assert_eq!(says(store.arena_set_defence(top[1], &[o1], t0).unwrap_err()), CANT_ENTER);
    assert_eq!(says(store.arena_fight_seeded(top[0], top[2], 1, t0).unwrap_err()), CANT_ENTER);
    assert_eq!(says(store.arena_fight_seeded(top[1], top[2], 2, t0).unwrap_err()), CANT_ENTER);

    // The board and `me` agree that suspended/banned accounts do not hold Prism.
    let board = store.arena_board(season).unwrap();
    let row = |id: i64| board.iter().find(|r| r["account"] == id).unwrap().clone();
    assert_eq!(row(top[0])["league"], "Supernova");
    assert_eq!(row(top[1])["league"], "Supernova");
    for id in &top[2..] {
        assert_eq!(row(*id)["league"], "Prism", "{id}");
    }
    assert_eq!(store.arena_me(top[0], season, t0).unwrap()["league"], "Supernova");
    assert_eq!(store.arena_me(top[1], season, t0).unwrap()["league"], "Supernova");
    assert_eq!(store.arena_me(top[11], season, t0).unwrap()["league"], "Prism");

    // Settlement awards Supernova (unpaid) to blocked accounts and Prism to the 10 eligible.
    assert_eq!(store.arena_settle(end).unwrap(), vec![season]);
    assert_eq!(result(&store, top[0], season), Some((2000, 1, "Supernova".into(), 300, false)));
    assert_eq!(result(&store, top[1], season), Some((1990, 2, "Supernova".into(), 300, false)));
    for (i, id) in top[2..].iter().enumerate() {
        assert_eq!(result(&store, *id, season), Some((1980 - 10 * i as i64, i as i64 + 3, "Prism".into(), 500, true)), "eligible {i}");
    }
}

#[test]
fn unpaid_rewards_are_retried_and_claimable_two_seasons_later() {
    let store = Store::in_memory().unwrap();
    let (ann, bob) = (player(&store, "ann"), player(&store, "bob"));
    let season = current_season(AT);
    profile(&store, ann, season, 1350, 10, 0, "[]");
    profile(&store, bob, season, 1150, 10, 0, "[]");

    // Season settles while neither has mined: both rewards wait unpaid.
    let s1 = early_in(season + 1);
    assert_eq!(store.arena_settle(s1).unwrap(), vec![season]);
    assert_eq!(result(&store, ann, season), Some((1350, 1, "Nova".into(), 150, false)));
    assert_eq!(result(&store, bob, season), Some((1150, 2, "Flare".into(), 60, false)));

    // Retry helper pays bob once he mines, leaves ann waiting, and is idempotent.
    mined(&store, bob, s1 + DAY);
    assert_eq!(store.arena_pay_unpaid(s1 + DAY).unwrap(), 60 * RAY);
    assert_eq!(store.arena_pay_unpaid(s1 + DAY + 1).unwrap(), 0);
    assert_eq!(result(&store, bob, season).unwrap().4, true);
    assert_eq!(result(&store, ann, season).unwrap().4, false);

    // Two seasons later, ann mines and claims her unpaid reward from `season`.
    let s3 = early_in(season + 3);
    mined(&store, ann, s3);
    assert_eq!(store.arena_pay(ann, s3).unwrap(), 150 * RAY);
    assert_eq!(store.arena_pay(ann, s3 + 1).unwrap(), 0);
    assert_eq!(rewards(&store, ann), vec![(season, 150 * RAY)]);
    assert_eq!(result(&store, ann, season).unwrap().4, true);
}

#[test]
fn fight_refuses_defender_without_oriens_and_future_season_clock_skew() {
    let store = Store::in_memory().unwrap();
    let (ann, bob) = (player(&store, "ann"), player(&store, "bob"));
    let season = current_season(AT);
    let t0 = early_in(season);
    orien(&store, ann);
    let bob_orien = orien(&store, bob);
    store.arena_set_defence(bob, &[bob_orien], t0).unwrap();

    // Defender loses their last named Orien after joining the arena.
    store.db.execute("UPDATE pets SET account = NULL WHERE owner = ?1", [bob]).unwrap();
    assert_eq!(says(store.arena_fight_seeded(ann, bob, 1, t0).unwrap_err()), NO_OPPONENT_ORIEN);

    // Backward clock skew refuses updates rather than merging future-season counters.
    let future = season + 5;
    store.db.execute("UPDATE arena_profiles SET season = ?2 WHERE account = ?1", params![bob, future]).unwrap();
    assert!(store.arena_set_defence(ann, &[store.oriens(ann).unwrap()[0].account.unwrap()], t0).is_ok());
    store.db.execute("UPDATE arena_profiles SET season = ?2 WHERE account = ?1", params![ann, future]).unwrap();
    let err = store.arena_set_defence(ann, &[store.oriens(ann).unwrap()[0].account.unwrap()], t0).unwrap_err();
    assert!(says(err).contains("clock moved behind"));
    let err = store.arena_fight_seeded(ann, bob, 2, t0).unwrap_err();
    assert!(says(err).contains("clock moved behind"));
}
