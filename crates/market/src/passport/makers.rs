//! Makers & Network. Record the earliest supported date, including awards
//! made before the passport existed. A missing date never means "today".
use super::DAY;
use crate::{api::App, crews::crew_week_start, explorer::Mined, store::Store};
use anyhow::Result;
use rusqlite::params;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

impl Store {
    pub(crate) fn create_passport_makers(&self) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS passport_makers (
                account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                stamp TEXT NOT NULL, earned INTEGER, PRIMARY KEY(account,stamp)
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS passport_goals (
                account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                week INTEGER NOT NULL, crew INTEGER NOT NULL, goal INTEGER NOT NULL,
                PRIMARY KEY(account,week,crew,goal)
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS passport_mining (
                account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                epoch INTEGER NOT NULL, at INTEGER NOT NULL,
                PRIMARY KEY(account,epoch)
             ) WITHOUT ROWID;
             -- A settlement marker is essential: goals can be paid midweek.
             -- Tier bonuses 8 and 9 belong to goals 1 and 7 in the Crew UI.
             INSERT OR IGNORE INTO passport_goals
               SELECT r.account,r.week,r.crew,r.about%10
               FROM crew_rays r JOIN accounts a ON a.id=r.account
               WHERE r.kind='goal' AND r.amount>0 AND r.at>=a.created;
             CREATE VIEW IF NOT EXISTS passport_weeks AS
               SELECT g.account,g.week,g.crew,count(DISTINCT CASE g.goal WHEN 8 THEN 1 WHEN 9 THEN 7 ELSE g.goal END) AS goals
               FROM passport_goals g JOIN crew_week_stats s USING(crew,week)
               GROUP BY g.account,g.week,g.crew;",
        )?;
        // Reuse the profile's ownership check, including the collection rules.
        // A featured row alone may point to a piece that has since been sold.
        let mut query = tx.prepare(
            "SELECT f.account FROM collectable_featured f JOIN accounts a ON a.id=f.account
             WHERE NOT EXISTS(SELECT 1 FROM passport_makers WHERE account=f.account AND stamp='curator')",
        )?;
        let ids = query.query_map([], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        drop(query);
        let at = crate::store::now();
        for account in ids {
            if self.featured_collectable(account, at)?.is_some() {
                self.record_curator(account, None)?;
            }
        }
        tx.commit()?;
        self.settle_makers(at)
    }

    pub(crate) fn record_curator(&self, account: i64, at: Option<u64>) -> Result<()> {
        self.db
            .execute("INSERT OR IGNORE INTO passport_makers VALUES(?1,'curator',?2)", params![account, at])?;
        Ok(())
    }

    pub(crate) fn record_passport_goal(&self, account: i64, week: i64, crew: i64, about: i64) -> Result<()> {
        self.db
            .execute("INSERT OR IGNORE INTO passport_goals VALUES(?1,?2,?3,?4%10)", params![account, week, crew, about])?;
        Ok(())
    }

    // Runs with the Community watcher. Poll choices never enter the journal.
    pub(crate) fn settle_makers(&self, at: u64) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO passport_makers
                SELECT p.author,'poll',min(l.ends) FROM polls l JOIN posts p ON p.id=l.post
                WHERE p.author IS NOT NULL AND p.removed=0 AND l.ends<=?1
                  AND p.author NOT IN (SELECT account FROM suspended)
                  AND (SELECT count(DISTINCT v.account) FROM poll_votes v
                       WHERE v.post=l.post AND v.account<>p.author AND v.at<l.ends)>=5
                GROUP BY p.author",
            [at],
        )?;
        // Count the earliest surviving original on each UTC day. The fifth
        // day's post must also have been visible for a full day.
        tx.execute(
            "WITH days AS (
                SELECT author,min(created) AS first_post FROM posts
                WHERE kind='post' AND parent IS NULL AND repost IS NULL AND removed=0 AND created<=?1
                  AND author IS NOT NULL AND author NOT IN (SELECT account FROM suspended)
                GROUP BY author,created/86400
             ), ordered AS (
                SELECT author,first_post,row_number() OVER (PARTITION BY author ORDER BY first_post) AS n FROM days
             )
             INSERT OR IGNORE INTO passport_makers SELECT author,'story',first_post+?2 FROM ordered WHERE n=5",
            params![at.saturating_sub(DAY), DAY],
        )?;
        // A Crew week ends on the next Monday at 00:00 UTC. Switching crews
        // never splits a week into two credits or combines their goals.
        {
            let mut q = tx.prepare(
                "WITH weeks AS (SELECT account,week,max(goals) AS goals FROM passport_weeks GROUP BY account,week),
             ranked AS (SELECT *,row_number() OVER(PARTITION BY account ORDER BY week) AS n FROM weeks)
             SELECT account,'knots',week FROM ranked WHERE n=4 UNION ALL
             SELECT account,'pennant',min(week) FROM weeks WHERE goals>=3 GROUP BY account",
            )?;
            let mut insert = tx.prepare("INSERT OR IGNORE INTO passport_makers VALUES(?1,?2,?3)")?;
            let mut rows = q.query([])?;
            while let Some(r) = rows.next()? {
                let end = crew_week_start(r.get::<_, i64>(2)? + 1);
                if end <= at {
                    insert.execute(params![r.get::<_, i64>(0)?, r.get::<_, String>(1)?, end])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    fn anniversary_due(&self, account: i64, at: u64) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM accounts WHERE id=?1
             AND date(?2,'unixepoch')>=date(created,'unixepoch','+1 year','floor')
             AND NOT EXISTS(SELECT 1 FROM passport_makers WHERE account=?1 AND stamp='anniversary'))",
            params![account, at],
            |r| r.get(0),
        )?)
    }

    pub(super) fn maker_stamps(&self, account: i64) -> Result<Value> {
        let mut q = self.db.prepare_cached("SELECT stamp,earned FROM passport_makers WHERE account=?1")?;
        let awards = q
            .query_map([account], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<BTreeMap<String, Option<u64>>>>()?;
        let (weeks, goals): (usize, usize) = self.db.query_row(
            "SELECT count(DISTINCT week),coalesce(max(goals),0) FROM passport_weeks WHERE account=?1",
            [account],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let progress = self.mining_progress(account)?;
        let current: i64 = self.db.query_row(
            "SELECT CAST(strftime('%Y','now') AS INTEGER)*4+
            (CAST(strftime('%m','now') AS INTEGER)-1)/3",
            [],
            |r| r.get(0),
        )?;
        let quarters = if progress.latest_quarter < current - 1 { 0 } else { progress.streak };
        Ok(json!({"awards":awards,"weeks":weeks,"goals":goals,"epochs":progress.epochs,
            "days":progress.days,"quarters":quarters}))
    }
}

impl App {
    // A signed-in account or passport visit is evidence of a return. A
    // background settlement sweep, an incoming exchange or a birthday isn't.
    pub(crate) fn passport_visit(&self, account: i64, at: u64) -> Result<()> {
        let due = self.reading()?.anniversary_due(account, at)?;
        if due {
            self.store()
                .db
                .execute("INSERT OR IGNORE INTO passport_makers VALUES(?1,'anniversary',?2)", params![account, at])?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct MiningProgress {
    epochs: usize,
    days: usize,
    streak: usize,
    latest_quarter: i64,
    earned: Vec<(&'static str, u64)>,
}

impl Store {
    fn mining_progress(&self, account: i64) -> Result<MiningProgress> {
        let mut q = self.db.prepare_cached(
            "SELECT at,CAST(strftime('%Y',at,'unixepoch') AS INTEGER)*4+
               (CAST(strftime('%m',at,'unixepoch') AS INTEGER)-1)/3
             FROM passport_mining WHERE account=?1 ORDER BY at,epoch",
        )?;
        let mut rows = q.query([account])?;
        let mut progress = MiningProgress::default();
        let mut last_day = None;
        while let Some(row) = rows.next()? {
            let at: u64 = row.get(0)?;
            let quarter: i64 = row.get(1)?;
            progress.epochs += 1;
            if progress.epochs == 24 {
                progress.earned.push(("clock", at));
            }
            if last_day != Some(at / DAY) {
                last_day = Some(at / DAY);
                progress.days += 1;
                if progress.days == 30 {
                    progress.earned.push(("vein", at));
                }
            }
            if progress.latest_quarter != quarter {
                progress.streak = if progress.latest_quarter == quarter - 1 { progress.streak + 1 } else { 1 };
                progress.latest_quarter = quarter;
                if progress.streak == 4 {
                    progress.earned.push(("seasons", at));
                }
            }
        }
        Ok(progress)
    }

    fn mining_links(&self) -> Result<HashMap<String, (i64, u64)>> {
        let mut q = self.db.prepare(
            "SELECT address,account,proven FROM verified_wallets WHERE proven IS NOT NULL
             AND account NOT IN (SELECT account FROM suspended) GROUP BY address HAVING count(*)=1",
        )?;
        Ok(q.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect::<rusqlite::Result<_>>()?)
    }

    pub(super) fn save_mining_progress(&self, rewards: HashMap<i64, Vec<(u64, u64)>>) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        {
            let mut insert = tx.prepare("INSERT OR IGNORE INTO passport_mining VALUES(?1,?2,?3)")?;
            let mut award = tx.prepare(
                "INSERT INTO passport_makers VALUES(?1,?2,?3)
                ON CONFLICT(account,stamp) DO UPDATE SET earned=excluded.earned WHERE excluded.earned<earned",
            )?;
            // First Spark shares the same settled, post-verification evidence
            // as the longer milestones. Never move a previous award forward.
            let mut spark = tx.prepare(
                "INSERT INTO passport_life(account,stamp,earned) SELECT id,'spark',?2 FROM accounts WHERE id=?1
                 ON CONFLICT(account,stamp) DO UPDATE SET earned=excluded.earned
                 WHERE earned IS NULL OR excluded.earned<earned",
            )?;
            for (account, epochs) in rewards {
                if let Some(&(_, first)) = epochs.first() {
                    spark.execute(params![account, first])?;
                }
                for (epoch, at) in epochs {
                    insert.execute(params![account, epoch, at])?;
                }
                for (stamp, at) in self.mining_progress(account)?.earned {
                    award.execute(params![account, stamp, at])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }
}

// Keep proof of the first 24 distinct epochs, then just the first reward of
// each UTC day. Checkpoint times, never payout amounts or addresses, are saved.
fn eligible_epochs(mined: &Mined, links: &HashMap<String, (i64, u64)>) -> HashMap<i64, Vec<(u64, u64)>> {
    let mut result: HashMap<i64, Vec<(u64, u64)>> = HashMap::new();
    for (&epoch, paid) in mined.by_epoch.range(..=mined.upto) {
        let Some(&at) = mined.times.get(&epoch) else { continue };
        for (address, amount) in paid {
            let Some(&(id, proven)) = links.get(address) else { continue };
            if *amount == 0 || at < proven {
                continue;
            }
            let records = result.entry(id).or_default();
            if let Some(&(previous, when)) = records.last()
                && (previous == epoch || (records.len() >= 24 && when / DAY == at / DAY))
            {
                continue;
            }
            records.push((epoch, at));
        }
    }
    result
}

impl App {
    pub(crate) fn track_passport_mining(&self, mined: &Mined) -> Result<()> {
        let links = self.reading()?.mining_links()?;
        let rewards = eligible_epochs(mined, &links);
        self.store().save_mining_progress(rewards)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_other_voters_at_close_and_five_different_posting_days_count() -> Result<()> {
        let store = Store::in_memory()?;
        let author = store.create_account("Maya", "maya")?;
        let a = author.id;
        let t = author.created;
        let db = &store.db;
        db.execute("INSERT INTO posts(id,author,kind,created) VALUES(1,?1,'post',?2)", params![a, t])?;
        db.execute("INSERT INTO polls VALUES(1,'[]',?1)", [t + 100])?;
        db.execute("INSERT INTO poll_votes VALUES(1,?1,0,?2)", params![a, t])?;
        for name in ["Anna", "Brian", "Cory", "Drew"] {
            let id = store.create_account(name, name)?.id;
            db.execute("INSERT INTO poll_votes VALUES(1,?1,0,?2)", params![id, t])?;
        }
        db.execute(
            "INSERT INTO app_submissions(account,app,version,manifest,status,created,decided)
            VALUES(?1,'demo','1','{}','waiting',?2,NULL)",
            params![a, t],
        )?;
        db.execute("INSERT INTO app_owners VALUES('demo',?1,?2)", params![a, t])?;
        db.execute(
            "INSERT INTO mini_apps(id,manifest,version,hash,size,created,updated) VALUES('demo','{}','1','h',1,?1,?1)",
            [t],
        )?;
        store.settle_makers(t + 100)?;
        assert_eq!(store.maker_stamps(a)?["awards"], json!({}));
        let voter = store.create_account("Elle", "elle")?.id;
        db.execute("INSERT INTO poll_votes VALUES(1,?1,1,?2)", params![voter, t + 1])?;
        db.execute("UPDATE app_submissions SET status='approved',decided=?1", [t + 10])?;
        store.settle_makers(t + 99)?;
        assert_eq!(store.maker_stamps(a)?["awards"], json!({}));
        db.execute("INSERT INTO suspended VALUES(?1,'test',?2)", params![a, t + 99])?;
        store.settle_makers(t + 100)?;
        assert_eq!(store.maker_stamps(a)?["awards"], json!({}));
        db.execute("DELETE FROM suspended WHERE account=?1", [a])?;
        store.settle_makers(t + 100)?;
        assert_eq!(store.maker_stamps(a)?["awards"], json!({"poll":t+100}));
        for day in [0, 1, 2, 3, 4] {
            db.execute("INSERT INTO posts(author,kind,created) VALUES(?1,'post',?2)", params![a, t + day * DAY])?;
        }
        store.settle_makers(t + 5 * DAY - 1)?;
        assert_eq!(store.maker_stamps(a)?["awards"], json!({"poll":t+100}));
        store.settle_makers(t + 5 * DAY)?;
        assert_eq!(store.maker_stamps(a)?["awards"]["story"], t + 5 * DAY);
        assert_eq!(store.maker_stamps(voter)?["awards"], json!({}));
        db.execute("UPDATE accounts SET created=unixepoch('2024-02-29 11:00:00') WHERE id=?1", [a])?;
        let anniversary: u64 = db.query_row("SELECT unixepoch('2025-02-28')", [], |r| r.get(0))?;
        assert!(!store.anniversary_due(a, anniversary - 1)?);
        assert!(store.anniversary_due(a, anniversary)?);
        Ok(())
    }

    #[test]
    fn crew_requires_closed_weeks_and_three_separate_goals_in_one_crew() -> Result<()> {
        let store = Store::in_memory()?;
        let a = store.create_account("Maya", "maya")?.id;
        let close = |week: i64, crew: i64| store.db.execute("INSERT INTO crew_week_stats VALUES(?1,?2,3,3,0,NULL,0,0,NULL,0)", [crew, week]);
        for (week, crew, goal) in [(1, 1, 1), (1, 1, 8), (1, 1, 2), (1, 2, 3), (2, 2, 1), (3, 2, 1), (4, 2, 1), (4, 2, 2), (4, 2, 3)] {
            store.record_passport_goal(a, week, crew, week * 10 + goal)?;
        }
        for (week, crew) in [(1, 1), (1, 2), (2, 2), (3, 2)] {
            close(week, crew)?;
        }
        let end = crew_week_start(5);
        store.settle_makers(end)?;
        let before = store.maker_stamps(a)?;
        assert_eq!(before["weeks"], 3);
        assert_eq!(before["goals"], 2);
        assert_eq!(before["awards"], json!({}));
        close(4, 2)?;
        store.settle_makers(end + 300)?;
        assert_eq!(store.maker_stamps(a)?["awards"], json!({"pennant":end,"knots":end}));
        Ok(())
    }

    #[test]
    fn mining_needs_an_unambiguous_link_and_a_settled_timestamp() -> Result<()> {
        let store = Store::in_memory()?;
        let a = store.create_account("Finch", "finch")?.id;
        let b = store.create_account("Jay", "jay")?.id;
        // Reproduce the legacy rows that predate the uniqueness trigger.
        // This is a fresh in-memory database, never the running Market.
        store.db.execute("DROP TRIGGER verified_orn_insert", [])?;
        store.db.execute(
            "INSERT INTO verified_wallets VALUES (?1,'shared',0,0,1,2),(?2,'shared',0,0,1,2),
             (?1,'mine',0,0,1,10),(?2,'waiting',0,0,1,NULL)",
            params![a, b],
        )?;
        let links = store.mining_links()?;
        assert_eq!(links, HashMap::from([("mine".to_string(), (a, 10))]));
        let mut mined = Mined {
            since: 1,
            upto: 4,
            stakes: None,
            by_epoch: BTreeMap::from([
                (1, vec![("mine".into(), 1)]),
                (2, vec![("mine".into(), 1)]),
                (3, vec![("shared".into(), 1), ("waiting".into(), 1)]),
                (4, vec![("mine".into(), 0)]),
                (5, vec![("mine".into(), 1)]),
            ]),
            times: BTreeMap::from([(1, 9), (3, 10), (4, 11), (5, 12)]),
        };
        store.save_mining_progress(eligible_epochs(&mined, &links))?;
        assert!(store.life_stamps(a)?.is_empty());
        assert!(store.life_stamps(b)?.is_empty());
        mined.upto = 5;
        store.save_mining_progress(eligible_epochs(&mined, &links))?;
        assert_eq!(store.life_stamps(a)?["spark"], Some(12));
        assert_eq!(store.maker_stamps(a)?["epochs"], 1);
        assert!(store.life_stamps(b)?.is_empty());
        Ok(())
    }

    #[test]
    fn settled_positive_epochs_after_proof_and_consecutive_utc_quarters() -> Result<()> {
        let store = Store::in_memory()?;
        let a = store.create_account("Maya", "maya")?.id;
        let t = 1_704_067_200; // 1 Jan 2024 UTC
        let mut mined = Mined {
            since: 0,
            upto: 31,
            by_epoch: BTreeMap::new(),
            times: BTreeMap::new(),
            stakes: None,
        };
        for n in 0..=32 {
            mined.times.insert(n, t + n * DAY);
            mined.by_epoch.insert(n, vec![("a".into(), 1), ("b".into(), 2)]);
        }
        mined.by_epoch.insert(1, vec![("b".into(), 0)]);
        mined.times.insert(3, t + 2 * DAY + 1);
        let links = HashMap::from([("a".into(), (a, t + DAY)), ("b".into(), (a, t + DAY))]);
        store.save_mining_progress(eligible_epochs(&mined, &links))?;
        let data = store.maker_stamps(a)?;
        assert_eq!(store.life_stamps(a)?["spark"], Some(t + 2 * DAY));
        assert_eq!(data["days"], 29);
        assert_eq!(data["awards"], json!({"clock":t+25*DAY}));
        mined.upto = 32;
        store.save_mining_progress(eligible_epochs(&mined, &links))?;
        // Skip Q2, then Q3, Q4, Q1 and Q2 form a new streak across New Year.
        store.save_mining_progress(HashMap::from([(a, vec![(33, t + 182 * DAY), (34, t + 274 * DAY), (35, t + 366 * DAY)])]))?;
        assert_eq!(store.maker_stamps(a)?["awards"], json!({"clock":t+25*DAY,"vein":t+32*DAY}));
        store.save_mining_progress(HashMap::from([(a, vec![(36, t + 456 * DAY)])]))?;
        assert_eq!(store.maker_stamps(a)?["awards"]["seasons"], t + 456 * DAY);
        assert_eq!(store.life_stamps(a)?["spark"], Some(t + 2 * DAY));
        Ok(())
    }
}
