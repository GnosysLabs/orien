//! Private souvenirs. Only mutual exchanges count. Use the received design
//! frozen in that exchange, never the member's current profile or location.
use super::DAY;
use crate::store::Store;
use anyhow::Result;
use rusqlite::params;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

pub(super) const COUNTRIES: &str = "AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ
BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW BY BZ
CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ
EC EE EG EH ER ES ET FI FJ FK FM FO FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY
HK HM HN HR HT HU ID IE IL IM IN IO IQ IR IS IT JE JM JO JP KE KG KH KI KM KN KP KR KW KY KZ
LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO MP MQ MR MS MT MU MV MW MX MY MZ
NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS PT PW PY QA RE RO RS RU RW
SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TC TD TF TG TH TJ TK TL TM TN TO TR TT TV TW TZ
UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS XK YE YT ZA ZM ZW";

#[derive(Default)]
struct Encounters {
    first: HashMap<i64, u64>,
    choices: HashMap<i64, Vec<String>>,
    matched: HashMap<String, i64>,
    earned: BTreeMap<&'static str, u64>,
}

// A repeat partner might change country. Reassign earlier choices if that
// makes a larger set possible. Neither a partner nor a country counts twice.
fn assign(person: i64, choices: &HashMap<i64, Vec<String>>, taken: &mut HashMap<String, i64>, seen: &mut HashSet<i64>) -> bool {
    if !seen.insert(person) {
        return false;
    }
    for code in &choices[&person] {
        let previous = taken.get(code.as_str()).copied();
        if previous.is_none_or(|id| assign(id, choices, taken, seen)) {
            taken.insert(code.clone(), person);
            return true;
        }
    }
    false
}

impl Encounters {
    fn add(&mut self, other: i64, at: u64, code: &str, note: bool) {
        self.earned.entry("exchange").or_insert(at);
        if note {
            self.earned.entry("dedication").or_insert(at);
        }
        let first = *self.first.entry(other).or_insert(at);
        if at >= first + 365 * DAY {
            self.earned.entry("friends").or_insert(at);
        }
        if self.first.len() >= 5 {
            self.earned.entry("circle").or_insert(at);
        }
        if self.first.len() >= 25 {
            self.earned.entry("album").or_insert(at);
        }
        if self.matched.len() >= 25 || code.len() != 2 || !COUNTRIES.split_ascii_whitespace().any(|country| country == code) {
            return;
        }
        let list = self.choices.entry(other).or_default();
        if list.iter().any(|old| old == code) {
            return;
        }
        list.push(code.to_owned());
        if list.len() == 1 {
            // One new person can add at most one match.
            assign(other, &self.choices, &mut self.matched, &mut HashSet::new());
        } else {
            // A new choice from a repeat partner can also free up a match
            // for a different person who was previously unmatched.
            self.matched.clear();
            for &id in self.choices.keys() {
                assign(id, &self.choices, &mut self.matched, &mut HashSet::new());
                if self.matched.len() == 25 {
                    break;
                }
            }
        }
        if self.matched.len() >= 5 {
            self.earned.entry("bottle").or_insert(at);
        }
        if self.matched.len() >= 25 {
            self.earned.entry("globe").or_insert(at);
        }
    }
}

impl Store {
    pub(crate) fn create_passport_discoveries(&self) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS passport_discoveries (
                account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                stamp TEXT NOT NULL,earned INTEGER,PRIMARY KEY(account,stamp)
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS passport_connections (
                account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                people INTEGER NOT NULL,countries INTEGER NOT NULL
             );
             -- Exchanges may use the default artwork. Only a saved design
             -- establishes Signature. Preserve any existing historical grants.
             INSERT OR IGNORE INTO passport_discoveries
                SELECT account,'signature',NULL FROM passport_settings WHERE design IS NOT NULL;",
        )?;
        let ids = tx
            .prepare(
                "SELECT sender FROM passport_exchanges WHERE accepted IS NOT NULL
             UNION SELECT recipient FROM passport_exchanges WHERE accepted IS NOT NULL",
            )?
            .query_map([], |row| row.get::<_, i64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for id in ids {
            self.record_encounters(id)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub(super) fn discover(&self, me: i64, key: &str, earned: Option<u64>) -> Result<()> {
        self.db
            .execute("INSERT OR IGNORE INTO passport_discoveries VALUES(?1,?2,?3)", params![me, key, earned])?;
        Ok(())
    }

    pub(super) fn record_encounters(&self, me: i64) -> Result<()> {
        let mut encounters = Encounters::default();
        // Read only the chosen region and presence of a dedication. No
        // additional copy of names, notes or partner identities is stored.
        let mut q = self.db.prepare(
            "WITH received AS (
                SELECT id,recipient AS other,accepted,reply AS seal FROM passport_exchanges WHERE sender=?1 AND accepted IS NOT NULL
                UNION ALL
                SELECT id,sender,accepted,offer FROM passport_exchanges WHERE recipient=?1 AND accepted IS NOT NULL
             )
             SELECT other,accepted,coalesce(json_extract(seal,'$.design.country'),''),
                    coalesce(length(trim(json_extract(seal,'$.note'))),0)>0
             FROM received ORDER BY accepted,id",
        )?;
        let mut rows = q.query([me])?;
        while let Some(row) = rows.next()? {
            encounters.add(row.get(0)?, row.get(1)?, &row.get::<_, String>(2)?, row.get(3)?);
        }
        for (stamp, at) in encounters.earned {
            self.discover(me, stamp, Some(at))?;
        }
        self.db.execute(
            "INSERT INTO passport_connections VALUES(?1,?2,?3)
            ON CONFLICT(account) DO UPDATE SET people=excluded.people,countries=excluded.countries",
            params![me, encounters.first.len(), encounters.matched.len()],
        )?;
        Ok(())
    }

    pub(super) fn discoveries(&self, me: i64) -> Result<Value> {
        let mut q = self.db.prepare_cached("SELECT stamp,earned FROM passport_discoveries WHERE account=?1")?;
        let awards = q
            .query_map([me], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<BTreeMap<String, Option<u64>>>>()?;
        Ok(self.db.query_row(
            "SELECT coalesce(max(people),0),coalesce(max(countries),0) FROM passport_connections WHERE account=?1",
            [me],
            |r| Ok(json!({"awards":awards,"people":r.get::<_,usize>(0)?,"countries":r.get::<_,usize>(1)?})),
        )?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::passport::{Change, Design};

    #[test]
    fn distinct_people_and_countries_use_the_best_pairing() {
        let mut e = Encounters::default();
        e.add(1, 1, "CA", false);
        e.add(2, 2, "CA", false);
        e.add(1, 3, "US", false);
        e.add(3, 4, "ZZ", false);
        e.add(4, 5, "", false);
        e.add(5, 6, "JP", false);
        assert_eq!(e.matched.len(), 3);
        assert_eq!(e.earned["circle"], 6);
        assert!(!e.earned.contains_key("bottle"));
        for (i, code) in COUNTRIES.split_ascii_whitespace().take(22).enumerate() {
            e.add(6 + i as i64, 7 + i as u64, code, false);
        }
        assert_eq!(e.earned["bottle"], 8);
        assert_eq!(e.earned["album"], 26);
        assert_eq!(e.earned["globe"], 28);
        assert!(!e.earned.contains_key("friends"));
        e.add(1, 1 + 365 * DAY, "CA", false);
        assert_eq!(e.earned["friends"], 1 + 365 * DAY);
    }

    #[test]
    fn complete_album_and_anniversary_use_accepted_dates() -> Result<()> {
        let store = Store::in_memory()?;
        let me = store.create_account("Robin", "robin")?.id;
        let t = crate::store::now();
        let seal = |country: &str| Design {
            shape: "Arch".into(), picture: "Rabbit".into(), ink: "Plum".into(),
            country: country.into(), motto: String::new(),
        };
        let send = |other| Change::Send { publish: false, to: other, design: seal(""), note: String::new() };
        let accept = |id, country| Change::Accept { publish: false, id, design: seal(country), note: String::new() };
        let mut first = 0;
        for (index, code) in COUNTRIES.split_ascii_whitespace().take(25).enumerate() {
            let name = format!("Visitor{index}");
            let other = store.create_account(&name, &name)?.id;
            if index == 0 { first = other; }
            let at = t + index as u64 * DAY;
            store.change_passport(me, &send(other), at)?;
            let id = store.db.last_insert_rowid();
            let pending = store.discoveries(me)?;
            assert_eq!(pending["people"], index);
            assert_eq!(pending["countries"], index);
            store.change_passport(other, &accept(id, code), at + 1)?;
            let book = store.discoveries(me)?;
            for (key, total) in [("circle", 5), ("bottle", 5), ("album", 25), ("globe", 25)] {
                assert_eq!(book["awards"].get(key).is_some(), index + 1 >= total, "{key}");
            }
        }
        let due = t + 1 + 365 * DAY;
        assert!(store.change_passport(me, &send(first), due - 1).is_err());
        store.change_passport(me, &send(first), due)?;
        let id = store.db.last_insert_rowid();
        assert!(store.discoveries(me)?["awards"].get("friends").is_none());
        store.change_passport(first, &accept(id, "CA"), due + 1)?;
        store.create_passport_discoveries()?;
        let book = store.discoveries(me)?;
        assert_eq!(book["people"], 25);
        assert_eq!(book["countries"], 25);
        assert_eq!(book["awards"], json!({
            "exchange":t+1, "circle":t+4*DAY+1, "bottle":t+4*DAY+1,
            "album":t+24*DAY+1, "globe":t+24*DAY+1, "friends":due+1
        }));
        Ok(())
    }

    #[test]
    fn both_books_only_count_accepted_impressions_and_incoming_notes() -> Result<()> {
        let store = Store::in_memory()?;
        let a = store.create_account("Ana", "ana")?.id;
        let b = store.create_account("Sam", "sam")?.id;
        let design = |country: &str| Design {
            shape: "Arch".into(),
            picture: "Owl".into(),
            ink: "Plum".into(),
            country: country.into(),
            motto: String::new(),
        };
        let t = crate::store::now();
        store.change_passport(a, &Change::SavedSeal { existing: false }, t)?;
        store.change_passport(
            a,
            &Change::Send {
                publish: false,
                to: b,
                design: design("CA"),
                note: "For you".into(),
            },
            t + 1,
        )?;
        assert_eq!(store.discoveries(a)?["awards"], json!({"signature":t}));
        assert_eq!(store.discoveries(b)?["people"], 0);
        let id = store.db.last_insert_rowid();
        store.change_passport(
            b,
            &Change::Accept {
                publish: false,
                id,
                design: design(""),
                note: String::new(),
            },
            t + 2,
        )?;
        for _ in 0..2 {
            let first = store.discoveries(a)?;
            let second = store.discoveries(b)?;
            assert_eq!(first["countries"], 0);
            assert_eq!(second["countries"], 1);
            assert_eq!(first["awards"], json!({"signature":t,"exchange":t+2}));
            assert_eq!(second["awards"], json!({"exchange":t+2,"dedication":t+2}));
            store.create_passport_discoveries()?;
        }
        // Accepting with a default seal cannot consume the later save notification.
        store.change_passport(b, &Change::SaveDesign { design: design(""), revision: 0, existing: false, publish: false }, t + 3)?;
        assert_eq!(store.discoveries(b)?["awards"]["signature"], t + 3);
        assert!(store.unread_stamps(b)?.iter().any(|stamp| stamp == "signature"));
        Ok(())
    }
}
