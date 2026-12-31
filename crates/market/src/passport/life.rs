//! Life on Orien. One durable award per account and design. A NULL date
//! means the achievement is proven but its first occurrence isn't known.
use super::DAY;
use crate::{explorer::Mined, store::Store};
use anyhow::Result;
use rusqlite::params;
use std::collections::{BTreeMap, HashMap};

impl Store {
    pub(crate) fn create_passport_life(&self) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS passport_life (
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 stamp TEXT NOT NULL,
                 earned INTEGER,
                 PRIMARY KEY(account, stamp)
             ) WITHOUT ROWID;
             -- Retain historical app awards, but stop issuing them.
             DROP TRIGGER IF EXISTS passport_score;
             INSERT OR IGNORE INTO passport_life
                 SELECT v.account,'voice',min(v.at) FROM poll_votes v
                 JOIN posts p ON p.id=v.post JOIN polls l ON l.post=v.post
                 WHERE p.removed=0 AND v.account<>p.author AND v.at<l.ends GROUP BY v.account;
             INSERT OR IGNORE INTO passport_life
                 SELECT account,'help',NULL FROM orien_helpers;
             INSERT OR IGNORE INTO passport_life
                 SELECT owner,'hatch',min(hatched) FROM (
                     SELECT owner,hatched FROM pets UNION ALL SELECT owner,hatched FROM pet_home
                 ) WHERE hatched>0 GROUP BY owner;
             INSERT OR IGNORE INTO passport_life
                 SELECT r.account,'together',min(r.at) FROM crew_rays r JOIN accounts a ON a.id=r.account
                 WHERE r.kind='goal' AND r.amount>0 AND r.at>=a.created GROUP BY r.account;

             -- Run inside the successful action's transaction. In particular, a
             -- full village project rolls its helper row and the award back together.
             CREATE TRIGGER IF NOT EXISTS passport_help AFTER INSERT ON orien_helpers BEGIN
                 INSERT INTO passport_life VALUES(NEW.account,'help',NEW.helped_at) ON CONFLICT DO NOTHING;
             END;
             CREATE TRIGGER IF NOT EXISTS passport_voice AFTER INSERT ON poll_votes
             WHEN EXISTS (SELECT 1 FROM posts p JOIN polls l ON l.post=p.id
                          WHERE p.id=NEW.post AND p.removed=0 AND p.author<>NEW.account AND NEW.at<l.ends) BEGIN
                 INSERT INTO passport_life VALUES(NEW.account,'voice',NEW.at) ON CONFLICT DO NOTHING;
             END;
             CREATE TRIGGER IF NOT EXISTS passport_hatch AFTER INSERT ON pets WHEN NEW.hatched>0 BEGIN
                 INSERT INTO passport_life VALUES(NEW.owner,'hatch',NEW.hatched) ON CONFLICT DO NOTHING;
             END;

             -- OrienTube preserves the original publication date after a hold.
             -- For the 24-hour rule the clock starts over on reinstatement.
             CREATE TABLE IF NOT EXISTS passport_relisted (
                 video INTEGER PRIMARY KEY REFERENCES tube_video(id) ON DELETE CASCADE,
                 since INTEGER NOT NULL
             );
             CREATE TRIGGER IF NOT EXISTS passport_relist AFTER UPDATE OF state ON tube_video
             WHEN NEW.state='ready' AND OLD.state='held' BEGIN
                 INSERT INTO passport_relisted VALUES(NEW.id,unixepoch())
                 ON CONFLICT(video) DO UPDATE SET since=excluded.since;
             END;
             CREATE INDEX IF NOT EXISTS passport_answer ON posts(reply_to) WHERE reply_to IS NOT NULL;",
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The Community watcher runs this once a minute, even if the member
    /// never opens their book. Use the qualifying instant, not the scan time.
    pub(crate) fn settle_life(&self, at: u64, library: Option<u64>) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        tx.execute(
            "WITH originals AS (
                SELECT id,author,created FROM posts WHERE kind='post' AND author IS NOT NULL
                  AND removed=0 AND parent IS NULL AND repost IS NULL AND created<=?1
                  AND author NOT IN (SELECT account FROM suspended)
             )
             INSERT OR IGNORE INTO passport_life
                SELECT author,'words',min(created)+?2 FROM originals GROUP BY author
             UNION ALL
                SELECT p.author,'snapshot',min(p.created)+?2 FROM originals p
                WHERE EXISTS (SELECT 1 FROM post_pictures i WHERE i.post=p.id AND i.account=p.author)
                GROUP BY p.author
             UNION ALL
                SELECT r.author,'reply',min(max(r.created,b.created))+?2 FROM posts b
                JOIN posts r ON r.id=b.reply_to JOIN originals p ON p.id=r.parent
                WHERE b.parent=p.id AND b.author=p.author AND r.author<>p.author
                  AND r.reply_to IS NULL AND r.kind='post' AND b.kind='post'
                  AND r.removed=0 AND b.removed=0 AND r.created<=?1 AND b.created<=?1
                  AND r.author NOT IN (SELECT account FROM suspended)
                GROUP BY r.author",
            params![at.saturating_sub(DAY), DAY],
        )?;
        if let Some(library) = library {
            tx.execute(
                "INSERT OR IGNORE INTO passport_life
                 SELECT v.owner,'film',min(coalesce(r.since,v.published))+?1
                 FROM tube_video v LEFT JOIN passport_relisted r ON r.video=v.id
                 WHERE v.library=?2 AND v.state='ready' AND v.guid IS NOT NULL
                   AND coalesce(r.since,v.published)<=?3 AND v.owner NOT IN (SELECT account FROM suspended)
                 GROUP BY v.owner",
                params![DAY, library, at.saturating_sub(DAY)],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn record_crew_stamp(&self, account: i64, at: u64) -> Result<()> {
        self.db.execute(
            "INSERT OR IGNORE INTO passport_life(account,stamp,earned) VALUES(?1,'together',?2)",
            params![account, at],
        )?;
        Ok(())
    }

    pub(crate) fn record_sparks(&self, sparks: HashMap<i64, Option<u64>>) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        {
            let mut insert = tx.prepare(
                "INSERT INTO passport_life(account,stamp,earned) SELECT id,'spark',?2 FROM accounts WHERE id=?1
                 ON CONFLICT(account,stamp) DO UPDATE SET earned=excluded.earned
                 WHERE excluded.earned IS NOT NULL AND (earned IS NULL OR excluded.earned<earned)",
            )?;
            for (id, earned) in sparks {
                insert.execute(params![id, earned])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub(super) fn life_stamps(&self, me: i64) -> Result<BTreeMap<String, Option<u64>>> {
        let mut q = self.db.prepare("SELECT stamp,earned FROM passport_life WHERE account=?1")?;
        Ok(q.query_map([me], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
    }
}

/// Use the same settled, mining-only rewards and verified wallet mapping
/// as the Community leaderboard. Epochs are ordered across all linked wallets.
pub(crate) fn first_rewards(mined: &Mined, owners: &HashMap<String, i64>) -> HashMap<i64, Option<u64>> {
    let mut first = HashMap::new();
    for (epoch, paid) in mined.by_epoch.range(..=mined.upto) {
        for (address, amount) in paid {
            if *amount > 0
                && let Some(&account) = owners.get(address)
            {
                first.entry(account).or_insert_with(|| mined.times.get(epoch).copied());
            }
        }
    }
    first
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reposts_removed_posts_unpublished_videos_and_invitations_do_not_count() {
        let store = Store::in_memory().unwrap();
        let a = store.create_account("Maya", "maya").unwrap().id;
        let b = store.create_account("Sam", "sam").unwrap().id;
        let t = crate::store::now();
        let db = &store.db;
        db.execute("INSERT INTO posts(id,author,kind,created) VALUES(1,?1,'post',?2)", params![b, t]).unwrap();
        db.execute(
            "INSERT INTO posts(author,kind,created,repost,removed) VALUES(?1,'post',?2,1,0),(?1,'post',?2,NULL,1)",
            params![a, t],
        )
        .unwrap();
        db.execute(
            "INSERT INTO tube_video(library,owner,guid,title,created,state,published) VALUES(7,?1,'clip','clip',?2,'held',?2)",
            params![a, t - DAY],
        )
        .unwrap();
        db.execute("INSERT INTO crew_rays VALUES(?1,'invite',2,1,1,100,?2)", params![a, t]).unwrap();
        store.settle_life(t + DAY, Some(7)).unwrap();
        assert!(store.life_stamps(a).unwrap().is_empty());
        db.execute("UPDATE tube_video SET state='ready' WHERE owner=?1", [a]).unwrap();
        store.settle_life(t + 1, Some(7)).unwrap();
        assert!(store.life_stamps(a).unwrap().is_empty());
    }

    #[test]
    fn nine_stamps_follow_evidence_not_the_date_the_passport_was_opened() {
        let store = Store::in_memory().unwrap();
        let a = store.create_account("Maya", "maya").unwrap().id;
        let b = store.create_account("Sam", "sam").unwrap().id;
        let t = crate::store::now();
        let db = &store.db;
        db.execute("INSERT INTO posts(id,author,kind,created) VALUES(1,?1,'post',?3),(2,?2,'post',?3)", params![a, b, t])
            .unwrap();
        db.execute("INSERT INTO posts(id,author,kind,parent,created) VALUES(3,?1,'post',2,?2)", params![a, t + 1])
            .unwrap();
        db.execute(
            "INSERT INTO posts(id,author,kind,parent,reply_to,created) VALUES(4,?1,'post',2,3,?2)",
            params![b, t + 2],
        )
        .unwrap();
        db.execute(
            "INSERT INTO post_pictures(name,account,post,width,height,created) VALUES('photo',?1,1,1,1,?2)",
            params![a, t],
        )
        .unwrap();
        db.execute(
            "INSERT INTO tube_video(library,owner,guid,title,created,state,published) VALUES(7,?1,'clip','clip',?2,'ready',?3)",
            params![a, t, t + 3],
        )
        .unwrap();
        store.settle_life(t + DAY - 1, Some(7)).unwrap();
        assert!(store.life_stamps(a).unwrap().is_empty());
        store.settle_life(t + DAY, Some(7)).unwrap();
        assert_eq!(store.life_stamps(a).unwrap().len(), 2);
        store.settle_life(t + DAY + 5, Some(7)).unwrap();
        db.execute(
            "INSERT INTO pets(owner,seed,traits,likes,hatched,meals,fed_days,fed_day,fed_at) VALUES(?1,1,'[]','[]',?2,1,1,1,?2)",
            params![a, t],
        )
        .unwrap();
        db.execute("INSERT INTO orien_helpers(account,day,helped_at) VALUES(?1,1,?2)", params![a, t]).unwrap();
        db.execute("INSERT INTO app_scores VALUES('game','main',?1,0,?2)", params![a, t]).unwrap();
        assert!(!store.life_stamps(a).unwrap().contains_key("arcade"));
        db.execute("INSERT INTO polls VALUES(2,'[]',?1)", [t + 100]).unwrap();
        db.execute("INSERT INTO poll_votes VALUES(2,?1,0,?2)", params![b, t]).unwrap();
        db.execute("INSERT INTO poll_votes VALUES(2,?1,0,?2)", params![a, t]).unwrap();
        store.record_crew_stamp(a, t).unwrap();
        let mined = Mined {
            since: 1,
            upto: 3,
            by_epoch: BTreeMap::from([(1, vec![("a".into(), 0)]), (2, vec![("unlinked".into(), 2)]), (3, vec![("a".into(), 1)])]),
            times: BTreeMap::from([(1, t), (2, t + 1), (3, t + 2)]),
            stakes: None,
        };
        store.record_sparks(first_rewards(&mined, &HashMap::from([("a".into(), a)]))).unwrap();
        db.execute("UPDATE posts SET removed=1 WHERE author=?1", [a]).unwrap();
        store.settle_life(t + 2 * DAY, Some(7)).unwrap();
        let awards = store.life_stamps(a).unwrap();
        assert_eq!(awards.len(), 9);
        for (key, when) in [
            ("words", t + DAY),
            ("snapshot", t + DAY),
            ("reply", t + DAY + 2),
            ("film", t + DAY + 3),
            ("hatch", t),
            ("voice", t),
            ("help", t),
            ("together", t),
            ("spark", t + 2),
        ] {
            assert_eq!(awards[key], Some(when), "{key}");
        }
        assert_eq!(store.life_stamps(b).unwrap().len(), 1);
        db.execute("DELETE FROM passport_life WHERE account=?1", [a]).unwrap();
        store.create_passport_life().unwrap();
        let legacy = store.life_stamps(a).unwrap();
        assert_eq!(legacy["help"], None);
        assert_eq!(legacy["voice"], Some(t));
        assert_eq!(legacy["hatch"], Some(t));
    }
}
