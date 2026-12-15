//! Collapse completed outings into one durable record per pair of cottages.
use super::*;
#[derive(Default, Clone, Copy)]
pub(super) struct Bond {
    pub visits: i64,
    games: i64,
    last: i64,
}

#[derive(Default)]
pub(super) struct Friends {
    pairs: HashMap<(i64, i64), Bond>,
    closest: HashMap<i64, i64>,
}
impl Friends {
    pub fn between(&self, a: i64, b: i64) -> Bond {
        self.pairs
            .get(&(a.min(b), a.max(b)))
            .copied()
            .unwrap_or_default()
    }
    pub fn label(&self, a: i64, b: i64) -> Option<&'static str> {
        let bond = self.between(a, b);
        if bond.rivals() {
            Some("rivals")
        } else if self.closest.get(&a) == Some(&b) && self.closest.get(&b) == Some(&a) {
            Some("best")
        } else if bond.visits >= 2 {
            Some("friends")
        } else {
            None
        }
    }

    pub fn read(store: &Store, district: i64) -> Result<Self> {
        let mut graph = Self::default();
        let first = district * SIZE;
        let mut query=store.db.prepare_cached("SELECT a,b,visits,games,last FROM orien_bonds WHERE a>?1 AND a<=?2 ORDER BY visits DESC,last DESC,a,b")?;
        let mut rows = query.query([first, first + SIZE])?;
        while let Some(row) = rows.next()? {
            let (a, b) = (row.get(0)?, row.get(1)?);
            let bond = Bond {
                visits: row.get(2)?,
                games: row.get(3)?,
                last: row.get(4)?,
            };
            graph.pairs.insert((a, b), bond);
            if bond.visits >= 5 && !bond.rivals() {
                graph.closest.entry(a).or_insert(b);
                graph.closest.entry(b).or_insert(a);
            }
        }
        Ok(graph)
    }
    // Only show connections between visible, mutually unblocked residents.
    pub fn describe(
        &self,
        store: &Store,
        people: &[Neighbor],
        residents: &mut [Value],
    ) -> Result<()> {
        let visible: HashSet<_> = residents
            .iter()
            .filter_map(|v| v["plot"].as_i64())
            .collect();
        for row in residents {
            let Some(p) = people.iter().find(|p| row["plot"] == p.plot) else {
                continue;
            };
            row["decor"] = json!(p.decor());
            let mut links = Vec::new();
            for q in people.iter().filter(|q| visible.contains(&q.plot)) {
                let Some(kind) = self.label(p.plot, q.plot) else {
                    continue;
                };
                let bond = self.between(p.plot, q.plot);
                links.push((kind, bond, q));
            }
            links
                .sort_by_key(|(kind, bond, q)| (*kind != "best", -bond.last, -bond.visits, q.plot));
            let mut list = Vec::new();
            for (kind, _, q) in links {
                if !blocked(store, p, q)? {
                    list.push(json!({"plot":q.plot,"kind":kind}));
                    if list.len() == 3 {
                        break;
                    }
                }
            }
            row["friends"] = json!(list);
        }
        Ok(())
    }
}
impl Bond {
    pub fn rivals(self) -> bool {
        self.games >= 2 && self.games * 2 >= self.visits
    }
}

// Both endpoints have a row for a pair. For a picnic of three the peer
// links form a cycle, one row per edge. Fold each edge once, in time order.
// Replaying the same interval on a refresh or restart is harmless.
pub(super) fn settle(store: &Store, district: i64, turn: i64) -> Result<()> {
    let first = district * SIZE;
    store
        .db
        .prepare_cached(
            "INSERT INTO orien_bonds(a,b,visits,games,last)
         SELECT x,y,COUNT(*),SUM(kind IN ('chase','fish')),MAX(slot) FROM (
           SELECT DISTINCT min(v.plot,v.peer) x,max(v.plot,v.peer) y,v.turn slot,v.kind
           FROM orien_visits v JOIN orien_visits other ON other.plot=v.peer AND other.turn=v.turn
           LEFT JOIN orien_bonds b ON b.a=min(v.plot,v.peer) AND b.b=max(v.plot,v.peer)
           WHERE v.plot>?1 AND v.plot<=?2 AND v.turn<?3 AND v.turn>COALESCE(b.last,-1)
             AND v.peer IS NOT NULL AND other.peer IS NOT NULL
         ) GROUP BY x,y
         ON CONFLICT(a,b) DO UPDATE SET visits=visits+excluded.visits,
         games=games+excluded.games,last=excluded.last",
        )?
        .execute([first, first + SIZE, turn])?;
    Ok(())
}

impl Neighbor {
    // Only the visible furnishing choice is sent to the map.
    fn decor(&self) -> &'static str {
        if self.has("music") || self.has("old films") {
            "music"
        } else if self.has("space") || self.has("storms and weather") {
            "stars"
        } else if self.has("cooking") || self.has("warm") {
            "kitchen"
        } else if self.has("nature documentaries") || self.has("calm") || self.has("the ocean") {
            "garden"
        } else if self.has("books") || self.has("history") || self.has("nerdy") {
            "library"
        } else {
            "studio"
        }
    }
}
