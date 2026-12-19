//! Shared 90-second outings. A row is fixed once planned, even if another
//! Orien hatches later or a different viewer opens the neighborhood.
mod friends;
pub(super) mod history;
use super::SIZE;
use super::houses::{Dweller, houses_of};
use crate::pets::drawn;
use crate::store::Store;
use anyhow::Result;
use friends::Friends;
use rusqlite::params;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub(super) const TURN: i64 = 90;
pub(super) const DAY: i64 = 8;
// 96 turns = twelve Orienverse days. Keep visits bounded per home.
const KEEP: i64 = 96;
// The everyday places an Orien goes on its own.
const ORDINARY: [&str; 8] = [
    "music", "garden", "flowers", "fish", "market", "bakery", "picnic", "mill",
];

pub(super) fn create(store: &Store) -> Result<()> {
    store.db.execute_batch(
        "CREATE TABLE IF NOT EXISTS orien_visits(
            plot INTEGER NOT NULL REFERENCES orien_homes(plot) ON DELETE CASCADE,
            turn INTEGER NOT NULL,
            kind TEXT NOT NULL,
            peer INTEGER REFERENCES orien_homes(plot) ON DELETE SET NULL,
            bond INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(plot,turn)
        ) WITHOUT ROWID;
        CREATE INDEX IF NOT EXISTS orien_visits_turn ON orien_visits(turn);
        CREATE INDEX IF NOT EXISTS orien_visits_peer ON orien_visits(peer);
         CREATE TABLE IF NOT EXISTS orien_bonds(
            a INTEGER NOT NULL REFERENCES orien_homes(plot) ON DELETE CASCADE,
            b INTEGER NOT NULL REFERENCES orien_homes(plot) ON DELETE CASCADE,
            visits INTEGER NOT NULL, games INTEGER NOT NULL, last INTEGER NOT NULL,
            PRIMARY KEY(a,b), CHECK(a<b)
         ) WITHOUT ROWID;",
    )?;
    history::create(store)
}

struct Neighbor {
    plot: i64,
    owner: i64,
    account: Option<i64>,
    seed: i64,
    traits: Vec<String>,
    likes: Vec<String>,
    hatched: i64,
}

impl Neighbor {
    fn of(plot: i64, owner: i64, orien: &Dweller) -> Self {
        Neighbor {
            plot,
            owner,
            account: orien.account,
            seed: orien.seed,
            traits: orien.traits.clone(),
            likes: orien.likes.clone(),
            hatched: orien.hatched,
        }
    }
    fn birthday(&self, turn: i64) -> bool {
        // One Orienverse year is four seasons of one real day each.
        let age = turn - self.hatched / TURN;
        age > 0 && age % (4 * 86400 / TURN) == 0
    }
    fn has(&self, s: &str) -> bool {
        self.traits.iter().chain(&self.likes).any(|v| v == s)
    }
    fn roll(&self, turn: i64, salt: u64) -> usize {
        drawn(self.seed, turn as u64 * 31 + salt, 100)
    }
    fn outing(&self, turn: i64, sky: &Sky) -> &'static str {
        let part = turn % DAY;
        let early = self.has("upbeat") || self.has("earnest") || self.seed % 3 == 0;
        let late = self.has("space") || self.has("music") || self.has("laid-back");
        if sky.weather == "storm" && !self.has("storms and weather") {
            return "shelter";
        }
        if (part == 7 && (!late || self.roll(turn, 1) < 28))
            || (part == 0 && !early && self.roll(turn, 2) < 52)
            || (part == 6 && early && !late)
        {
            return "sleep";
        }
        if let Some(event) = sky.event {
            let keen = self.has("playful")
                || self.has("warm")
                || (event == "meteors" && self.has("space"));
            if keen || self.roll(turn, 3) < 62 {
                return event;
            }
        }
        let mut choices = ORDINARY.to_vec();
        for interest in self.traits.iter().chain(&self.likes) {
            let place = match interest.as_str() {
                "warm" | "cooking" => "bakery",
                "curious" | "straight-talking" | "history" => "market",
                "playful" | "a bit of a tease" | "football" | "basketball" | "video games" => {
                    "picnic"
                }
                "calm" | "nature documentaries" | "earnest" => "garden",
                "thoughtful" | "photography" | "drawing" => "flowers",
                "nerdy" | "puzzles" | "storms and weather" => "mill",
                "upbeat" | "music" | "anime" | "old films" => "music",
                _ => "fish",
            };
            choices.extend([place; 3]);
        }
        choices[drawn(self.seed, turn as u64 + 321, choices.len())]
    }
    // A housemate lives its own day, and now and then tags along when the
    // Orien leading its house goes somewhere ordinary on its own. Never on
    // a visit: friendships belong to the house.
    fn housemate(&self, turn: i64, sky: &Sky, lead: Option<&Value>) -> String {
        if self.birthday(turn) {
            return "birthday".into();
        }
        let own = self.outing(turn, sky);
        if let Some(plan) = lead
            && plan["peer"].is_null()
            && let Some(kind) = plan["kind"].as_str()
            && ORDINARY.contains(&kind)
            && !matches!(own, "sleep" | "shelter")
            && self.roll(turn, 11) < 30
        {
            return kind.into();
        }
        own.into()
    }
}

struct Sky {
    season: &'static str,
    weather: &'static str,
    event: Option<&'static str>,
}
fn sky(district: i64, turn: i64) -> Sky {
    // A season lasts one real day. Each district has its own weather.
    let season = ["spring", "summer", "autumn", "winter"][(turn * TURN / 86400 % 4) as usize];
    let day = turn / DAY;
    let roll = |salt| drawn(district, day as u64 * 101 + salt, 100);
    let mut event = match turn % DAY {
        2 if roll(1) < 78 => Some(["merchant", "derby", "visitor"][roll(2) % 3]),
        5 if roll(3) < 55 => Some(if roll(4) < 50 { "bonfire" } else { "festival" }),
        6 if roll(3) >= 55 => Some("meteors"),
        _ => None,
    };
    let weather = match drawn(district, turn as u64 + 108, 100) {
        0..=9 if event.is_none() => "storm",
        0..=29 if season == "winter" => "snow",
        0..=26 if event.is_none() => "rain",
        27..=36 if event.is_none() => "fog",
        37..=53 => "wind",
        _ => "clear",
    };
    if weather == "snow" && event == Some("derby") {
        event = Some("visitor");
    }
    Sky {
        season,
        weather,
        event,
    }
}

/// The weather in `district` at unix time `at`, as the timeline shows it:
/// clear, rain, fog, wind, storm or snow. Battles there use it.
pub(crate) fn weather_at(district: i64, at: u64) -> &'static str {
    sky(district, at as i64 / TURN).weather
}

// One per house with an Orien in it, led by the first Orien there
// (houses.rs). Each house has its own outings and friends.
fn neighbors(store: &Store, district: i64) -> Result<Vec<Neighbor>> {
    let first = district * SIZE;
    let plots: Vec<(i64, i64, i64)> = store
        .db
        .prepare_cached(
            "SELECT h.plot,h.owner,h.house FROM orien_homes h WHERE h.plot>?1 AND h.plot<=?2
             AND NOT EXISTS (SELECT 1 FROM suspended WHERE account=h.owner)
             ORDER BY h.plot",
        )?
        .query_map([first, first + SIZE], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut known = HashMap::new();
    let mut people = Vec::new();
    for (plot, owner, house) in plots {
        let Some(lead) = houses_of(store, &mut known, owner)?
            .get(house as usize)
            .and_then(|oriens| oriens.first())
        else {
            continue;
        };
        if let Some(account) = lead.account
            && store.is_suspended(account)?
        {
            continue;
        }
        people.push(Neighbor::of(plot, owner, lead));
    }
    Ok(people)
}

fn blocked(store: &Store, a: &Neighbor, b: &Neighbor) -> Result<bool> {
    Ok(store
        .db
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM blocks WHERE
          (blocker IN (?1,?2) AND blocked IN (?3,?4)) OR
          (blocker IN (?3,?4) AND blocked IN (?1,?2)))",
        )?
        .query_row(params![a.owner, a.account, b.owner, b.account], |r| {
            r.get(0)
        })?)
}

fn plan(
    store: &Store,
    district: i64,
    turn: i64,
    people: &[Neighbor],
    graph: &Friends,
) -> Result<()> {
    let first = district * SIZE;
    let mut done: HashSet<i64> = store
        .db
        .prepare_cached("SELECT plot FROM orien_visits WHERE turn=?1 AND plot>?2 AND plot<=?3")?
        .query_map([turn, first, first + SIZE], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if people.iter().all(|p| done.contains(&p.plot)) {
        return Ok(());
    }
    let weather = sky(district, turn);

    let mut save = store.db.prepare_cached(
        "INSERT INTO orien_visits(plot,turn,kind,peer,bond) VALUES(?1,?2,?3,?4,?5)",
    )?;
    let mut order: Vec<_> = people.iter().collect();
    order.sort_by_key(|p| p.roll(turn, 5));
    let mut occupied = HashSet::new();
    let mut guests = 0;
    for p in &order {
        if done.contains(&p.plot) {
            continue;
        }
        let mut kind = p.outing(turn, &weather);
        if p.birthday(turn) {
            kind = "birthday";
        }
        if weather.event == Some(kind) {
            if guests >= 8 {
                kind = "garden";
            } else {
                guests += 1;
            }
        }
        let social = if p.has("warm") || p.has("playful") {
            68
        } else if p.has("thoughtful") || p.has("calm") {
            30
        } else {
            46
        };
        if weather.event.is_none()
            && !matches!(kind, "sleep" | "shelter" | "birthday")
            && p.roll(turn, 6) < social
        {
            let mut candidates: Vec<_> = order
                .iter()
                .filter(|q| {
                    q.plot != p.plot
                        && !done.contains(&q.plot)
                        && !q.birthday(turn)
                        && !matches!(q.outing(turn, &weather), "sleep" | "shelter")
                })
                .collect();
            candidates.sort_by_key(|q| {
                let visits = graph.between(p.plot, q.plot).visits;
                let shared = p.likes.iter().filter(|s| q.has(s)).count() as i64;
                -(q.roll(turn, 7) as i64 + shared * 26 + visits.min(4) * 12)
            });
            for q in candidates {
                if blocked(store, p, q)? {
                    continue;
                }
                let pair = graph.between(p.plot, q.plot);
                let bond = pair.visits + 1;
                // A mutual friend can join a picnic. A cycle records each of
                // the three pairings once, without creating duplicate visits.
                if bond >= 3 && !occupied.contains("picnic") && p.roll(turn, 10) < 32 {
                    for r in &order {
                        if r.plot == q.plot
                            || r.plot == p.plot
                            || done.contains(&r.plot)
                            || r.birthday(turn)
                            || matches!(r.outing(turn, &weather), "sleep" | "shelter")
                            || graph.between(p.plot, r.plot).visits < 2
                            || graph.between(q.plot, r.plot).visits < 2
                            || blocked(store, p, r)?
                            || blocked(store, q, r)?
                        {
                            continue;
                        }
                        for (a, b) in [(p.plot, q.plot), (q.plot, r.plot), (r.plot, p.plot)] {
                            save.execute(params![
                                a,
                                turn,
                                "picnic",
                                b,
                                graph.between(a, b).visits + 1
                            ])?;
                            done.insert(a);
                        }
                        occupied.insert("picnic");
                        break;
                    }
                    if done.contains(&p.plot) {
                        break;
                    }
                }
                let mut joint = match p.roll(turn, 8) {
                    0..=39 if pair.rivals() => "chase",
                    40..=79 if graph.label(p.plot, q.plot) == Some("best") => "visit",
                    0..=20 if bond > 1 => "gift",
                    21..=42 if p.has("playful") || q.has("playful") => "chase",
                    43..=62 => "visit",
                    _ if p.has("the ocean") || p.roll(turn, 9) < 35 => "fish",
                    _ => "picnic",
                };
                if !occupied.insert(joint) {
                    joint = "visit";
                }
                for (a, b) in [(p.plot, q.plot), (q.plot, p.plot)] {
                    save.execute(params![a, turn, joint, b, bond])?;
                    done.insert(a);
                }
                break;
            }
        }
        if done.insert(p.plot) {
            save.execute(params![p.plot, turn, kind, None::<i64>, 0])?;
        }
    }
    Ok(())
}

// Called from the existing minute worker, even with every desktop closed.
// A request immediately after adoption can fill just the new plot as well.
fn prepare(store: &Store, district: i64, turn: i64, people: &[Neighbor]) -> Result<Friends> {
    let tx = store.db.unchecked_transaction()?;
    friends::settle(store, district, turn)?;
    history::settle(store, district, turn)?;
    let graph = Friends::read(store, district)?;
    for slot in turn..=turn + 1 {
        plan(store, district, slot, people, &graph)?;
    }
    tx.commit()?;
    Ok(graph)
}
pub(crate) fn advance(store: &Store, at: u64) -> Result<()> {
    let turn = at as i64 / TURN;
    store
        .db
        .execute("DELETE FROM orien_visits WHERE turn<?1", [turn - KEEP])?;
    let districts = store
        .db
        .prepare_cached("SELECT DISTINCT (plot-1)/?1 FROM orien_homes")?
        .query_map([SIZE], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for district in districts {
        let people = neighbors(store, district)?;
        prepare(store, district, turn, &people)?;
    }
    Ok(())
}

// `crews` has the housemates each resident shows, by plot, with their
// owner: `mates` gives what each of those does, by its place in the list.
pub(super) fn timeline(
    store: &Store,
    district: i64,
    at: u64,
    residents: &mut [Value],
    crews: &HashMap<i64, (i64, Vec<Dweller>)>,
) -> Result<Value> {
    let turn = at as i64 / TURN;
    let people = neighbors(store, district)?;
    let graph = prepare(store, district, turn, &people)?;
    graph.describe(store, &people, residents)?;
    let visible = |plot: i64| residents.iter().any(|r| r["plot"] == plot);
    let mut timeline = Vec::new();
    let mut q=store.db.prepare_cached(
        "SELECT plot,kind,peer,bond FROM orien_visits WHERE turn=?1 AND plot>?2 AND plot<=?3 ORDER BY plot")?;
    for slot in turn..=turn + 1 {
        let sky = sky(district, slot);
        let mut plans = Vec::new();
        let mut rows = q.query([slot, district * SIZE, (district + 1) * SIZE])?;
        while let Some(row) = rows.next()? {
            let plot: i64 = row.get(0)?;
            if !visible(plot) {
                continue;
            }
            let mut kind: String = row.get(1)?;
            let mut peer: Option<i64> = row.get(2)?;
            let mut bond: i64 = row.get(3)?;
            if bond > 0 {
                let a = people.iter().find(|p| p.plot == plot);
                let b = people
                    .iter()
                    .find(|p| Some(p.plot) == peer && visible(p.plot));
                let allowed = match (a, b) {
                    (Some(a), Some(b)) => !blocked(store, a, b)?,
                    _ => false,
                };
                if !allowed {
                    kind = "garden".into();
                    peer = None;
                    bond = 0;
                }
            }
            plans.push(json!({"plot":plot,"kind":kind,"peer":peer,"bond":bond.min(3)}));
        }
        // Kept out of plans, which older wallets read one per plot.
        let mut mates = Vec::new();
        for resident in residents.iter() {
            let Some(plot) = resident["plot"].as_i64() else {
                continue;
            };
            let Some((owner, crew)) = crews.get(&plot) else {
                continue;
            };
            let lead = plans.iter().find(|p| p["plot"] == plot);
            for (i, mate) in crew.iter().enumerate() {
                let kind = Neighbor::of(plot, *owner, mate).housemate(slot, &sky, lead);
                mates.push(json!({"plot":plot,"mate":i,"kind":kind}));
            }
        }
        timeline.push(json!({"turn":slot,"weather":sky.weather,"event":sky.event,"season":sky.season,"plans":plans,"mates":mates}));
    }
    Ok(json!(timeline))
}

// A reset clears memories without cancelling an outing another Orien is on.
pub(crate) fn forget(store: &Store, owner: i64, at: u64) -> Result<()> {
    // Only the first house: the one the Orien in Messages leads.
    store.db.execute("DELETE FROM orien_keepsakes WHERE plot=(SELECT plot FROM orien_homes WHERE owner=?1 AND house=0)", [owner])?;
    store.db.execute(
        "DELETE FROM orien_bonds WHERE (SELECT plot FROM orien_homes WHERE owner=?1 AND house=0) IN (a,b)",
        [owner],
    )?;
    store.db.execute(
        "DELETE FROM orien_visits WHERE plot=(SELECT plot FROM orien_homes WHERE owner=?1 AND house=0)
         AND turn<?2",
        params![owner, at as i64 / TURN],
    )?;
    Ok(())
}

fn story(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "meteors" => "watched a meteor shower",
        "bonfire" => "sat by a bonfire",
        "festival" => "danced under lanterns and watched fireworks",
        "merchant" => "visited a traveling merchant's cart",
        "visitor" => "met a little woodland spirit",
        "derby" => "joined a fishing tournament",
        "birthday" => "celebrated an Orienverse birthday by your cottage",
        "gift" => "exchanged a little gift",
        "visit" => "spent time together at a cottage",
        "chase" => "played chase",
        "fish" => "went fishing",
        "picnic" => "had a picnic",
        "market" => "chose a peach",
        "mill" => "visited the windmill",
        "garden" => "watered seedlings",
        "flowers" => "picked daisies",
        "music" => "hummed a tune",
        "bakery" => "picked up bread",
        "shelter" => "sheltered indoors during a thunderstorm",
        _ => return None,
    })
}

// Only finished experiences go into private pet chat. Join names at recall
// time so a reset, suspension or block removes the association immediately.
pub(crate) fn recall(store: &Store, owner: i64, at: u64) -> Result<String> {
    let turn = at as i64 / TURN;
    let mut q = store.db.prepare_cached(
        "SELECT v.turn,v.kind,v.bond,a.name,v.plot,v.peer FROM orien_homes home
         JOIN pets p ON p.owner=home.owner JOIN orien_visits v ON v.plot=home.plot
         LEFT JOIN orien_homes other ON other.plot=v.peer
         -- The friend leads the other house: the one in Messages in a first
         -- house, else the first of its three at home (houses.rs).
         LEFT JOIN accounts a ON a.id=CASE other.house
            WHEN 0 THEN (SELECT account FROM pets WHERE owner=other.owner)
            ELSE (SELECT h.account FROM pet_home h WHERE h.owner=other.owner
                  AND (SELECT COUNT(*) FROM pet_home e WHERE e.owner=h.owner AND e.id<h.id)=other.house*3-1)
         END
         WHERE home.owner=?1 AND home.house=0 AND v.turn<?2 AND v.turn>=?3 AND v.kind!='sleep'
         AND (v.bond=0 OR (a.name IS NOT NULL AND
            NOT EXISTS (SELECT 1 FROM suspended WHERE account IN (other.owner,a.id))
            AND NOT EXISTS(SELECT 1 FROM blocks WHERE
             (blocker IN (p.owner,p.account) AND blocked IN (other.owner,a.id)) OR
             (blocker IN (other.owner,a.id) AND blocked IN (p.owner,p.account)))))
         ORDER BY v.turn DESC LIMIT 16",
    )?;
    let mut rows = q.query([owner, turn, turn - KEEP])?;
    let mut graph = None;
    let mut memories = Vec::new();
    let mut seen = HashSet::new();
    while let Some(r) = rows.next()? {
        let slot: i64 = r.get(0)?;
        let kind: String = r.get(1)?;
        let Some(action) = story(&kind) else { continue };
        if !seen.insert(kind) {
            continue;
        }
        let bond: i64 = r.get(2)?;
        let label = if let Some(peer) = r.get::<_, Option<i64>>(5)? {
            let plot: i64 = r.get(4)?;
            if graph.is_none() {
                graph = Some(Friends::read(store, (plot - 1) / SIZE)?)
            }
            graph.as_ref().and_then(|g| g.label(plot, peer))
        } else {
            None
        };
        let friend = match r.get::<_, Option<String>>(3)? {
            Some(name) if label == Some("best") => format!(" with your best Orien friend {name}"),
            Some(name) if label == Some("rivals") => {
                format!(" with your friendly Orien rival {name}")
            }
            Some(name) if bond >= 3 => format!(" with your close Orien friend {name}"),
            Some(name) => format!(" with the Orien {name}"),
            None => String::new(),
        };
        let minutes = (at as i64 - (slot * TURN + TURN / 2)) / 60;
        memories.push(format!("About {minutes} minutes ago you {action}{friend}."));
        if memories.len() == 4 {
            break;
        }
    }
    if memories.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(
        "\n\nYour recent experiences in Orienverse, the shared village you visit from your cottage. {} These are the only confirmed things you did there recently. Never open with a village update. Share one in your own words only if they ask or it connects directly to what they just said. Never invent a visit, result or conversation. These are your experiences, never facts about your owner. Keep the reply format above.",
        memories.join(" ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pets::tests::hatched;

    #[test]
    fn village_stories_wait_until_after_introductions_and_greetings() {
        use crate::pets::{FED, first_hello, village_context};

        let store = Store::in_memory().unwrap();
        let owner = hatched(&store, "maya");
        store
            .db
            .execute("INSERT INTO orien_visits(plot,turn,kind) VALUES(1,1,'bonfire')", [])
            .unwrap();
        let at = 2 * TURN as u64;
        let hello = first_hello("maya", [0; 3]);
        assert!(village_context(&store, owner, 0, Some(&hello), at).is_empty());
        assert!(village_context(&store, owner, 3, None, at).is_empty());
        assert!(village_context(&store, owner, 4, Some(FED), at).is_empty());
        assert!(village_context(&store, owner, 4, None, at).contains("bonfire"));
    }

    #[test]
    fn friendships_outlast_the_visit_log_and_respect_resets() {
        let store = Store::in_memory().unwrap();
        let a = hatched(&store, "maya");
        let b = hatched(&store, "sam");
        hatched(&store, "sora");
        for turn in 1..=7 {
            let (p, q, kind) = if turn <= 5 {
                (1, 2, "visit")
            } else {
                (2, 3, "chase")
            };
            for (x, y) in [(p, q), (q, p)] {
                store
                    .db
                    .execute(
                        "INSERT INTO orien_visits VALUES(?1,?2,?3,?4,1)",
                        params![x, turn, kind, y],
                    )
                    .unwrap();
            }
        }
        friends::settle(&store, 0, 5).unwrap();
        let graph = Friends::read(&store, 0).unwrap();
        assert_eq!(graph.between(1, 2).visits, 4);
        assert_eq!(graph.label(1, 2), Some("friends"));
        for _ in 0..2 {
            friends::settle(&store, 0, 8).unwrap();
        }
        advance(&store, 120 * 90).unwrap();
        let graph = Friends::read(&store, 0).unwrap();
        assert_eq!(graph.between(1, 2).visits, 5);
        assert_eq!(graph.label(1, 2), Some("best"));
        assert_eq!(graph.label(2, 3), Some("rivals"));
        let mut view = vec![json!({"plot":1}), json!({"plot":2})];
        let people = neighbors(&store, 0).unwrap();
        graph.describe(&store, &people, &mut view).unwrap();
        assert_eq!(view[1]["friends"], json!([{"plot":1,"kind":"best"}]));
        store.block_account(b, a, true).unwrap();
        graph.describe(&store, &people, &mut view).unwrap();
        assert_eq!(view[1]["friends"], json!([]));
        store.pet_forget(a, None).unwrap();
        assert_eq!(Friends::read(&store, 0).unwrap().label(1, 2), None);
    }

    #[test]
    fn meetings_survive_reloads_and_respect_privacy() {
        let store = Store::in_memory().unwrap();
        let a = hatched(&store, "maya");
        let b = hatched(&store, "sam");
        let start = (crate::store::now() / 90 - 100) * 90;
        advance(&store, start).unwrap();
        assert!(recall(&store, a, start).unwrap().is_empty());
        let mut people = vec![json!({"plot":1}), json!({"plot":2})];
        let before = timeline(&store, 0, start, &mut people, &HashMap::new()).unwrap();
        advance(&store, start + 20).unwrap();
        assert_eq!(
            before,
            timeline(&store, 0, start + 20, &mut people, &HashMap::new()).unwrap()
        );
        for i in 0..64 {
            let at = start + i * 90;
            let view = timeline(&store, 0, at, &mut people, &HashMap::new()).unwrap();
            let plan = &view[0]["plans"][0];
            if plan["peer"] == 2 {
                assert_eq!(view[0]["plans"][1]["peer"], 1);
                assert_eq!(view[0]["plans"][1]["kind"], plan["kind"]);
                let private = timeline(&store, 0, at, &mut people[..1], &HashMap::new()).unwrap();
                assert!(private[0]["plans"][0]["peer"].is_null());
                assert!(recall(&store, a, at + 90).unwrap().contains("sam_pet"));
                store.block_account(b, a, true).unwrap();
                assert!(!recall(&store, a, at + 90).unwrap().contains("sam_pet"));
                store.pet_forget(a, None).unwrap();
                assert!(recall(&store, a, at + 90).unwrap().is_empty());
                advance(&store, at + 100 * 90).unwrap();
                assert_eq!(
                    store
                        .db
                        .query_row("SELECT COUNT(*) FROM orien_visits", [], |r| r
                            .get::<_, i64>(0))
                        .unwrap(),
                    4
                );
                return;
            }
        }
        panic!("the two neighbors never met");
    }

    #[test]
    fn housemates_live_their_own_day_and_sometimes_tag_along() {
        let mate = Neighbor {
            plot: 1,
            owner: 1,
            account: None,
            seed: 7,
            traits: vec!["calm".into(), "curious".into()],
            likes: vec!["tea".into(), "music".into()],
            hatched: 0,
        };
        let solo = json!({"plot":1,"kind":"mill","peer":null,"bond":0});
        let visit = json!({"plot":1,"kind":"visit","peer":2,"bond":1});
        let asleep = json!({"plot":1,"kind":"sleep","peer":null,"bond":0});
        let mut along = 0;
        for turn in 1000..1400 {
            let sky = sky(0, turn);
            let own = mate.outing(turn, &sky);
            for lead in [None, Some(&visit), Some(&asleep)] {
                assert_eq!(mate.housemate(turn, &sky, lead), own);
            }
            let with = mate.housemate(turn, &sky, Some(&solo));
            assert_eq!(with, mate.housemate(turn, &sky, Some(&solo)));
            if with != own {
                assert_eq!(with, "mill");
                assert!(!matches!(own, "sleep" | "shelter"), "{own}");
                along += 1;
            }
        }
        assert!((40..160).contains(&along), "{along}");
        let birthday = 4 * 86400 / TURN;
        assert_eq!(mate.housemate(birthday, &sky(0, birthday), Some(&solo)), "birthday");
    }

    #[test]
    fn only_the_orien_in_messages_remembers_its_own_house() {
        use crate::pets::world::tests::at_home;
        let store = Store::in_memory().unwrap();
        let maya = hatched(&store, "maya");
        let sam = hatched(&store, "sam");
        store
            .db
            .execute("INSERT INTO shop_free(account) VALUES (?1)", [maya])
            .unwrap();
        store.buy_house(maya, 10).unwrap();
        for (name, seed) in [("ash", 1), ("bay", 2), ("cove", 3)] {
            at_home(&store, maya, name, seed);
        }
        // Sam's Orien met cove, who leads maya's second house (plot 3).
        store
            .db
            .execute_batch(
                "INSERT INTO orien_visits(plot,turn,kind,peer,bond) VALUES
                 (2,1,'gift',3,1),(3,1,'gift',2,1),(3,2,'bonfire',NULL,0)",
            )
            .unwrap();
        let at = 3 * TURN as u64;
        let memories = recall(&store, sam, at).unwrap();
        assert!(memories.contains("with the Orien cove"), "{memories}");
        assert!(recall(&store, maya, at).unwrap().is_empty());
        let cove = store
            .db
            .query_row("SELECT id FROM accounts WHERE name='cove'", [], |r| r.get::<_, i64>(0))
            .unwrap();
        store.block_account(cove, sam, true).unwrap();
        assert!(!recall(&store, sam, at).unwrap().contains("cove"));
        // Forgetting is only for the Orien in Messages and its own plot.
        store.pet_forget(maya, None).unwrap();
        assert_eq!(
            store
                .db
                .query_row("SELECT COUNT(*) FROM orien_visits WHERE plot=3", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            2
        );
    }
}
