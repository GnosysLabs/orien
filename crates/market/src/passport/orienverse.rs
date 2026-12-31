//! Personal Orienverse milestones. Keep the first award even when a resident
//! moves or a season ends. NULL means an older milestone with no known date.
use crate::{battle::arena::current_season, store::Store};
use anyhow::Result;
use serde_json::{Value, json};
use std::collections::BTreeMap;

impl Store {
    pub(crate) fn create_passport_orienverse(&self) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS passport_orienverse (
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 stamp TEXT NOT NULL,
                 earned INTEGER,
                 PRIMARY KEY(account,stamp)
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS passport_projects (
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 project TEXT NOT NULL,
                 at INTEGER NOT NULL,
                 PRIMARY KEY(account,project)
             ) WITHOUT ROWID;
             -- Only the latest feeding is dated. Once any resident exceeds
             -- a threshold, that first crossing can no longer be reconstructed.
             WITH residents AS (
                 SELECT owner,fed_days,fed_at FROM pets UNION ALL
                 SELECT owner,fed_days,fed_at FROM pet_home
             ), goals(stamp,days) AS (VALUES('local',7),('regular',30),('legend',100))
             INSERT OR IGNORE INTO passport_orienverse
                 SELECT owner,stamp,CASE WHEN max(fed_days)=days THEN min(nullif(fed_at,0)) END
                 FROM residents JOIN goals ON fed_days>=days GROUP BY owner,stamp;
             INSERT OR IGNORE INTO passport_orienverse
                 SELECT owner,'family',min(hatched) FROM pet_eggs WHERE hatched IS NOT NULL GROUP BY owner;
             INSERT OR IGNORE INTO passport_orienverse
                 SELECT account,CASE chapter WHEN 1 THEN 'split' WHEN 2 THEN 'rewind' ELSE 'checkpoint' END,cleared
                 FROM battle_progress WHERE chapter BETWEEN 1 AND 3 AND stage=10;
             INSERT OR IGNORE INTO passport_orienverse
                 SELECT account,'carnival',min(settled) FROM arena_results JOIN arena_seasons USING(season)
                 WHERE wins+losses>=10 GROUP BY account;

             CREATE TRIGGER IF NOT EXISTS passport_nest AFTER UPDATE OF hatched ON pet_eggs
             WHEN OLD.hatched IS NULL AND NEW.hatched IS NOT NULL BEGIN
                 INSERT INTO passport_orienverse VALUES(NEW.owner,'family',NEW.hatched) ON CONFLICT DO NOTHING;
             END;
             CREATE TRIGGER IF NOT EXISTS passport_build AFTER INSERT ON passport_projects
             WHEN (SELECT count(*) FROM passport_projects WHERE account=NEW.account)=3 BEGIN
                 INSERT INTO passport_orienverse VALUES(NEW.account,'builder',NEW.at) ON CONFLICT DO NOTHING;
             END;
             CREATE TRIGGER IF NOT EXISTS passport_chapter AFTER INSERT ON battle_progress
             WHEN NEW.stage=10 AND NEW.chapter BETWEEN 1 AND 3 BEGIN
                 INSERT INTO passport_orienverse VALUES(NEW.account,
                     CASE NEW.chapter WHEN 1 THEN 'split' WHEN 2 THEN 'rewind' ELSE 'checkpoint' END,
                     NEW.cleared) ON CONFLICT DO NOTHING;
             END;
             -- Results are complete when the settlement marker is written.
             CREATE TRIGGER IF NOT EXISTS passport_arena AFTER INSERT ON arena_seasons BEGIN
                 INSERT INTO passport_orienverse
                     SELECT account,'carnival',NEW.settled FROM arena_results
                     WHERE season=NEW.season AND wins+losses>=10 ON CONFLICT DO NOTHING;
             END;",
        )?;
        for table in ["pets", "pet_home"] {
            tx.execute_batch(&format!(
                "CREATE TRIGGER IF NOT EXISTS passport_feed_{table} AFTER UPDATE OF fed_days ON {table}
                 WHEN NEW.seed=OLD.seed AND NEW.fed_days=OLD.fed_days+1 AND NEW.fed_days IN (7,30,100) BEGIN
                     INSERT INTO passport_orienverse VALUES(NEW.owner,
                         CASE NEW.fed_days WHEN 7 THEN 'local' WHEN 30 THEN 'regular' ELSE 'legend' END,
                         NEW.fed_at) ON CONFLICT DO NOTHING;
                 END;"
            ))?;
        }
        tx.commit()?;
        Ok(())
    }

    pub(super) fn orienverse_stamps(&self, me: i64, at: u64) -> Result<Value> {
        let mut query = self.db.prepare_cached("SELECT stamp,earned FROM passport_orienverse WHERE account=?1")?;
        let awards = query
            .query_map([me], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<BTreeMap<String, Option<u64>>>>()?;
        let mut chapters = [0_i64; 3];
        let mut progress = self
            .db
            .prepare_cached("SELECT chapter,max(stage) FROM battle_progress WHERE account=?1 AND chapter BETWEEN 1 AND 3 GROUP BY chapter")?;
        let mut rows = progress.query([me])?;
        while let Some(row) = rows.next()? {
            chapters[row.get::<_, usize>(0)? - 1] = row.get(1)?;
        }
        Ok(self.db.query_row(
            "SELECT coalesce(max(fed_days),0),
                    (SELECT count(*) FROM passport_projects WHERE account=?1),
                    coalesce((SELECT wins+losses FROM arena_profiles WHERE account=?1 AND season=?2),0)
             FROM (SELECT fed_days FROM pets WHERE owner=?1 UNION ALL SELECT fed_days FROM pet_home WHERE owner=?1)",
            [me, current_season(at)],
            |row| {
                Ok(json!({"awards":awards, "fedDays":row.get::<_,i64>(0)?, "projects":row.get::<_,i64>(1)?,
                            "battles":row.get::<_,i64>(2)?, "chapters":chapters}))
            },
        )?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_requires_the_seventh_day_on_the_same_resident() -> Result<()> {
        let store = Store::in_memory()?;
        let a = store.create_account("Robin", "robin")?.id;
        store.db.execute(
            "INSERT INTO pets(owner,seed,traits,likes,hatched,meals,fed_days,fed_day,fed_at) VALUES(?1,1,'[]','[]',1,7,6,8,80)",
            [a],
        )?;
        store.db.execute("UPDATE pets SET meals=8,fed_at=81 WHERE owner=?1", [a])?;
        assert_eq!(store.orienverse_stamps(a, 81)?["awards"], json!({}));
        store.db.execute("UPDATE pets SET fed_days=7,fed_day=12,fed_at=120 WHERE owner=?1", [a])?;
        assert_eq!(store.orienverse_stamps(a, 120)?["awards"], json!({"local":120}));
        Ok(())
    }

    #[test]
    fn residents_are_independent_and_first_dates_survive_reopening() -> Result<()> {
        let store = Store::in_memory()?;
        let a = store.create_account("Maya", "maya")?.id;
        store.db.execute(
            "INSERT INTO pets(owner,seed,traits,likes,hatched,meals,fed_days,fed_day,fed_at) VALUES(?1,1,'[]','[]',1,1,12,12,120)",
            [a],
        )?;
        store.db.execute(
            "INSERT INTO pet_home(owner,account,seed,traits,likes,hatched,fed_days,fed_day,fed_at,moved) VALUES(?1,55,2,'[]','[]',1,29,29,290,2)",
            [a],
        )?;
        store.create_passport_orienverse()?;
        let state = store.orienverse_stamps(a, 300)?;
        assert_eq!(state["fedDays"], 29);
        assert_eq!(state["awards"], json!({"local":null}));
        store.db.execute("UPDATE pet_home SET fed_days=30,fed_at=300 WHERE owner=?1", [a])?;
        store.db.execute("UPDATE pets SET fed_days=99 WHERE owner=?1", [a])?;
        store.db.execute("UPDATE pets SET fed_days=100,fed_at=1000 WHERE owner=?1", [a])?;
        let expected = json!({"local":null,"regular":300,"legend":1000});
        assert_eq!(store.orienverse_stamps(a, 1000)?["awards"], expected);
        store.create_passport_orienverse()?;
        assert_eq!(store.orienverse_stamps(a, 1000)?["awards"], expected);
        Ok(())
    }

    #[test]
    fn actual_hatch_chapter_finales_and_one_settled_season() -> Result<()> {
        let store = Store::in_memory()?;
        let a = store.create_account("Maya", "maya")?.id;
        let b = store.create_account("Sam", "sam")?.id;
        store.db.execute(
            "INSERT INTO pet_eggs(owner,seed,genes,parent_a,parent_b,created,hatch_at) VALUES(?1,1,'{}',1,2,10,20)",
            [a],
        )?;
        store.db.execute("INSERT INTO battle_progress VALUES(?1,1,9,15,NULL)", [a])?;
        store
            .db
            .execute("INSERT INTO arena_results VALUES(1,?1,1000,1,5,4,'A',0,NULL),(2,?1,1000,1,4,6,'A',0,NULL)", [a])?;
        store.db.execute("INSERT INTO arena_seasons VALUES(1,25,1,0)", [])?;
        assert_eq!(store.orienverse_stamps(a, 30)?["awards"], json!({}));
        store.db.execute("UPDATE pet_eggs SET hatched=32 WHERE owner=?1", [a])?;
        store
            .db
            .execute("INSERT INTO battle_progress VALUES(?1,1,10,33,NULL),(?1,2,10,34,NULL),(?1,3,10,35,NULL)", [a])?;
        store.db.execute("INSERT INTO arena_seasons VALUES(2,36,1,0)", [])?;
        let expected = json!({"family":32,"split":33,"rewind":34,"checkpoint":35,"carnival":36});
        assert_eq!(store.orienverse_stamps(a, 40)?["awards"], expected);
        assert_eq!(store.orienverse_stamps(b, 40)?["awards"], json!({}));
        store.db.execute("DELETE FROM passport_orienverse", [])?;
        store.create_passport_orienverse()?;
        assert_eq!(store.orienverse_stamps(a, 40)?["awards"], expected);
        Ok(())
    }
}
