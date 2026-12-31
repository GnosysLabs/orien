//! Mutual passport exchanges with private dedications. Both books read the same accepted row.
//! Names and artwork are frozen when each participant sends their own stamp.
use crate::api::{Answer, App, Failure, refused, screened};
use crate::store::{Store, now};
use anyhow::{Result, ensure};
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, header},
    response::IntoResponse,
    routing::get,
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;

mod life;
mod orienverse;
mod makers;
mod discoveries;

const DAY: u64 = 86400;
const WEEK: u64 = 7 * DAY;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Design {
    shape: String,
    picture: String,
    ink: String,
    country: String,
    motto: String,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Change {
    Send { to: i64, design: Design, note: String, #[serde(default)] publish: bool },
    Accept { id: i64, design: Design, note: String, #[serde(default)] publish: bool },
    Decline { id: i64 },
    Cancel { id: i64 },
    Preference { enabled: bool },
    SavedSeal { existing: bool },
    Viewed { stamp: String },
    SaveDesign {
        design: Design,
        revision: u64,
        existing: bool,
        // Older editors promised a private save.
        #[serde(default)]
        publish: bool,
    },
    Cover { cover: String, revision: u64 },
    NightShift { district: u32, ticket: String },
}

impl Change {
    fn words(&self) -> Result<String> {
        let (d, note): (&Design, &str) = match self {
            Self::SaveDesign { design, .. } => (design, ""),
            Self::Send { design, note, .. } | Self::Accept { design, note, .. } => (design, note),
            _ => return Ok(String::new()),
        };
        ensure!(
            matches!(d.shape.as_str(), "Round" | "Arch" | "Postage" | "Hexagon" | "Rectangle" | "Octagon" | "Parallelogram"),
            "invalid shape"
        );
        ensure!(
            matches!(
                d.picture.as_str(),
                "Lighthouse"
                    | "Owl"
                    | "Rabbit"
                    | "Mountains"
                    | "Planet"
                    | "Sailboat"
                    | "Poppy"
                    | "Fox"
                    | "Moon cat"
                    | "Whale"
                    | "Butterfly"
                    | "Hot air balloon"
                    | "Compass"
                    | "Castle"
            ),
            "invalid illustration"
        );
        ensure!(
            matches!(
                d.ink.as_str(),
                "Atlantic" | "Indigo" | "Plum" | "Bordeaux" | "Vermilion" | "Ochre" | "Forest" | "Graphite"
            ),
            "invalid ink"
        );
        ensure!(
            d.country.is_empty() || (d.country.len() == 2 && discoveries::COUNTRIES.split_ascii_whitespace().any(|c| c == d.country)),
            "invalid region"
        );
        ensure!(d.motto.encode_utf16().count() <= 24 && note.encode_utf16().count() <= 100, "stamp text too long");
        ensure!(
            !d.motto.contains(char::is_control) && !note.chars().any(|c| c.is_control() && c != '\n'),
            "invalid stamp text"
        );
        // Screen the motto before publishing it, as well as on send/accept.
        if matches!(self, Self::SaveDesign { publish: false, .. }) {
            return Ok(String::new());
        }
        Ok(format!("{}\n{}", d.motto, note).trim().to_owned())
    }
}

impl Store {
    pub(crate) fn create_passport_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS passport_closed (
                account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE
            );
            CREATE TABLE IF NOT EXISTS passport_settings (
                account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                design TEXT,
                cover TEXT NOT NULL DEFAULT 'Midnight',
                revision INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS passport_public_seals (
                account INTEGER PRIMARY KEY REFERENCES passport_settings(account) ON DELETE CASCADE,
                design TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS passport_exchanges (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                sender INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                recipient INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE CHECK (recipient <> sender),
                sent INTEGER NOT NULL,
                offer TEXT, reply TEXT, accepted INTEGER, declined INTEGER,
                cancelled INTEGER
            );
            CREATE INDEX IF NOT EXISTS passport_sent ON passport_exchanges(sender,sent);
            CREATE INDEX IF NOT EXISTS passport_received ON passport_exchanges(recipient,sent);
            CREATE UNIQUE INDEX IF NOT EXISTS passport_pair ON passport_exchanges(min(sender,recipient), max(sender,recipient))
                WHERE accepted IS NULL AND declined IS NULL AND cancelled IS NULL;
            CREATE TRIGGER IF NOT EXISTS passport_block AFTER INSERT ON blocks BEGIN
                UPDATE passport_exchanges SET cancelled=NEW.at, offer=NULL
                WHERE accepted IS NULL AND declined IS NULL AND cancelled IS NULL
                AND ((sender=NEW.blocker AND recipient=NEW.blocked) OR (sender=NEW.blocked AND recipient=NEW.blocker));
            END;",
        )?;
        Ok(())
    }

    pub(crate) fn passport_front(&self, me: i64) -> Result<Option<(String, Option<Value>)>> {
        // Bind publication to the exact saved artwork, even if a legacy server
        // writes a different private design. Never read a swap as a profile seal.
        let row: Option<(String, Option<String>)> = self.db.query_row(
            "SELECT s.cover,p.design FROM passport_settings s LEFT JOIN passport_public_seals p
             ON p.account=s.account AND p.design=s.design WHERE s.account=?1",
            [me], |r| Ok((r.get(0)?, r.get(1)?)),
        ).optional()?;
        Ok(row.map(|(cover, raw)| {
            let design = raw.and_then(|text| serde_json::from_str::<Design>(&text).ok());
            (cover, design.map(|d| json!(d)))
        }))
    }

    // Read only awarded keys and UTC days, including historical awards with no date.
    // Progress counters, unread state, requests and dedications are owner-only.
    pub(crate) fn passport_pages(&self, me: i64) -> Result<Value> {
        let mut awards = serde_json::Map::new();
        let mut q = self.db.prepare_cached(
            "SELECT stamp,earned FROM passport_life WHERE account=?1 AND stamp<>'arcade'
             UNION ALL SELECT stamp,earned FROM passport_makers WHERE account=?1 AND stamp<>'premiere'
             UNION ALL SELECT stamp,earned FROM passport_discoveries WHERE account=?1
             UNION ALL SELECT stamp,earned FROM passport_orienverse WHERE account=?1",
        )?;
        let mut rows = q.query([me])?;
        while let Some(row) = rows.next()? {
            awards.insert(row.get(0)?, json!(row.get::<_, Option<u64>>(1)?.map(|s| s / DAY * DAY)));
        }
        // Both people must have used the editor with the public-swap notice.
        // Only the received impression is part of a visitor's book.
        let mut q = self.db.prepare_cached(
            "SELECT CASE WHEN sender=?1 THEN reply ELSE offer END,accepted
             FROM passport_exchanges e JOIN accounts a ON a.id=CASE WHEN sender=?1 THEN recipient ELSE sender END
             WHERE (sender=?1 OR recipient=?1) AND accepted IS NOT NULL
             AND json_extract(offer,'$.publish')=1 AND json_extract(reply,'$.publish')=1
             AND a.id NOT IN (SELECT account FROM suspended)
             AND a.id NOT IN (SELECT blocker FROM blocks WHERE blocked=?1 UNION SELECT blocked FROM blocks WHERE blocker=?1)
             ORDER BY accepted,e.id",
        )?;
        #[derive(Deserialize, Serialize)]
        struct Received {
            name: String,
            design: Design,
        }
        let mut received = vec![];
        let mut rows = q.query([me])?;
        while let Some(row) = rows.next()? {
            if let Ok(stamp) = serde_json::from_str::<Received>(&row.get::<_, String>(0)?) {
                let day = row.get::<_, u64>(1)? / DAY * DAY;
                received.push(json!({"stamp": stamp, "day": day}));
            }
        }
        Ok(json!({"achievements":self.passport_achievements(me)?, "awards":awards, "received":received}))
    }

    fn passport_achievements(&self, me: i64) -> Result<Vec<String>> {
        let mut q = self.db.prepare_cached("SELECT stamp FROM passport_achievements WHERE account=?1 ORDER BY stamp")?;
        Ok(q.query_map([me], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    fn passport_settings(&self, me: i64) -> Result<Value> {
        let (cover, design, revision): (String, Option<String>, u64) = self.db.query_row(
            "SELECT cover,design,revision FROM passport_settings WHERE account=?1", [me],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        ).optional()?.unwrap_or_else(|| ("Midnight".into(), None, 0));
        let design = design.as_deref().map(serde_json::from_str::<Design>).transpose()?;
        Ok(json!({"cover":cover,"design":design,"revision":revision}))
    }

    // Each design has a distinct key across all five collections. Undated
    // historical grants and retired designs never raise a notification.
    pub(crate) fn create_passport_seen(&self) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        let first: bool = tx.query_row(
            "SELECT NOT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='passport_seen')",
            [], |r| r.get(0),
        )?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS passport_seen (
                account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                stamp TEXT NOT NULL,
                PRIMARY KEY(account,stamp)
             ) WITHOUT ROWID;
             -- Badges describe the present. Passport milestones survive the next
             -- refresh, a wallet unlink, or a transfer. Team is a revocable role.
             CREATE TABLE IF NOT EXISTS passport_milestones (
                account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                stamp TEXT NOT NULL,
                earned INTEGER,
                PRIMARY KEY(account,stamp)
             ) WITHOUT ROWID;
             CREATE TRIGGER IF NOT EXISTS passport_badge_grant AFTER INSERT ON account_badges
             WHEN NEW.kind IN ('early','bughunter','streak','referrer','collector','validator','holder')
             BEGIN
                INSERT INTO passport_milestones VALUES(NEW.account, NEW.kind, NEW.since)
                ON CONFLICT(account,stamp) DO NOTHING;
             END;
             CREATE TRIGGER IF NOT EXISTS passport_wallet_grant AFTER INSERT ON verified_wallets
             WHEN NEW.proven IS NOT NULL BEGIN
                INSERT INTO passport_milestones VALUES(NEW.account,'verified',NEW.proven)
                ON CONFLICT(account,stamp) DO NOTHING;
             END;
             CREATE TRIGGER IF NOT EXISTS passport_wallet_proven AFTER UPDATE OF proven ON verified_wallets
             WHEN NEW.proven IS NOT NULL BEGIN
                INSERT INTO passport_milestones VALUES(NEW.account,'verified',NEW.proven)
                ON CONFLICT(account,stamp) DO NOTHING;
             END;
             INSERT OR IGNORE INTO passport_milestones
                SELECT account,kind,min(since) FROM account_badges
                WHERE kind IN ('early','bughunter','streak','referrer','collector','validator','holder')
                GROUP BY account,kind;
             INSERT OR IGNORE INTO passport_milestones
                SELECT account,'verified',min(proven) FROM verified_wallets WHERE proven IS NOT NULL GROUP BY account;
             -- A receipt was only issued for a confirmed award. Restore missing
             -- milestones without inventing dates or re-announcing them.
             INSERT OR IGNORE INTO passport_milestones
                SELECT account,stamp,NULL FROM passport_seen
                WHERE stamp IN ('verified','early','bughunter','streak','referrer','collector','validator','holder');
             CREATE VIEW IF NOT EXISTS passport_achievements AS
                SELECT account,stamp,earned FROM passport_milestones
                UNION ALL SELECT account,kind,min(since) FROM account_badges WHERE kind='team' GROUP BY account,kind;
             DROP VIEW IF EXISTS passport_awards;
             CREATE VIEW passport_awards AS
              SELECT account,stamp,earned FROM passport_life WHERE stamp<>'arcade' AND earned IS NOT NULL
              UNION ALL SELECT account,stamp,earned FROM passport_orienverse WHERE earned IS NOT NULL
              UNION ALL SELECT account,stamp,earned FROM passport_makers WHERE stamp<>'premiere' AND earned IS NOT NULL
              UNION ALL SELECT account,stamp,earned FROM passport_discoveries WHERE earned IS NOT NULL
              UNION ALL SELECT account,stamp,earned FROM passport_achievements WHERE earned IS NOT NULL;",
        )?;
        // Seed exactly once, after the existing awards have been backfilled.
        // Subsequent restarts must preserve any unread stamps.
        if first {
            tx.execute("INSERT OR IGNORE INTO passport_seen SELECT account,stamp FROM passport_awards", [])?;
        }
        tx.commit()?;
        Ok(())
    }

    fn unread_stamps(&self, me: i64) -> Result<Vec<String>> {
        let mut q = self.db.prepare_cached(
            "SELECT stamp FROM passport_awards a WHERE account=?1
             AND NOT EXISTS (SELECT 1 FROM passport_seen s WHERE s.account=?1 AND s.stamp=a.stamp)
             GROUP BY stamp ORDER BY min(earned) DESC,stamp",
        )?;
        Ok(q.query_map([me], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    fn passport_open(&self, account: i64) -> Result<bool> {
        Ok(self
            .db
            .query_row("SELECT NOT EXISTS(SELECT 1 FROM passport_closed WHERE account=?1)", [account], |r| r.get(0))?)
    }

    fn passport(&self, me: i64, at: u64) -> Result<Value> {
        let mut history = vec![];
        let mut requests = vec![];
        let mut q = self.db.prepare(
            "SELECT e.id,sender,recipient,sent,offer,reply,accepted,a.name
             FROM passport_exchanges e JOIN accounts a ON a.id=CASE WHEN sender=?1 THEN recipient ELSE sender END
             WHERE (sender=?1 OR recipient=?1) AND offer IS NOT NULL
             AND (accepted IS NOT NULL OR sent>?2)
             AND a.id NOT IN (SELECT account FROM suspended)
             AND a.id NOT IN (SELECT blocker FROM blocks WHERE blocked=?1 UNION SELECT blocked FROM blocks WHERE blocker=?1)
             ORDER BY accepted, e.id",
        )?;
        let mut rows = q.query(params![me, at - WEEK])?;
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let sender: i64 = row.get(1)?;
            let recipient: i64 = row.get(2)?;
            let sent: u64 = row.get(3)?;
            let offer: Value = serde_json::from_str(&row.get::<_, String>(4)?)?;
            let name: String = row.get(7)?;
            let incoming = recipient == me;
            let other = if incoming { sender } else { recipient };
            if let Some(time) = row.get::<_, Option<u64>>(6)? {
                let reply: Value = serde_json::from_str(&row.get::<_, String>(5)?)?;
                let (mine, mut theirs) = if incoming { (reply, offer) } else { (offer, reply) };
                theirs["key"] = json!(format!("member:{other}"));
                history.push(json!({"id":id,"time":time*1000,"mine":mine,"theirs":theirs,"profile":name}));
            } else {
                requests.push(json!({"id":id,"other":other,"name":name,"incoming":incoming,"offer":offer,"expires":(sent+WEEK)*1000}));
            }
        }
        Ok(json!({"viewer":me,"achievements":self.passport_achievements(me)?,"unreadStamps":self.unread_stamps(me)?,"settings":self.passport_settings(me)?,"life":self.life_stamps(me)?,"orienverse":self.orienverse_stamps(me, at)?,
            "makers":self.maker_stamps(me)?,"discoveries":self.discoveries(me)?,"history":history,"requests":requests,"enabled":self.passport_open(me)?,"now":at*1000}))
    }

    // Check before screening and again under the writer lock afterwards.
    fn may_exchange(&self, me: i64, change: &Change, at: u64) -> Result<()> {
        match *change {
            Change::Send { to, .. } => {
                ensure!(
                    self.account(to)?.is_some() && self.passport_open(to)? && self.takes_messages(me, to)?,
                    "not taking messages"
                );
                let recent: bool = self.db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM passport_exchanges
                    WHERE ((sender=?1 AND recipient=?2) OR (sender=?2 AND recipient=?1))
                    AND (accepted>?3 OR declined>?4 OR (accepted IS NULL AND offer IS NOT NULL AND sent>?5)
                         OR (sender=?1 AND cancelled IS NOT NULL AND sent>?6)))",
                    params![me, to, at - 365 * DAY, at - 30 * DAY, at - WEEK, at - DAY],
                    |r| r.get(0),
                )?;
                ensure!(!recent, "passport pause");
                let count: i64 = self
                    .db
                    .query_row("SELECT count(*) FROM passport_exchanges WHERE sender=?1 AND sent>?2", params![me, at - DAY], |r| {
                        r.get(0)
                    })?;
                ensure!(count < 20, "stamp request limit reached today");
            }
            Change::Accept { id, .. } | Change::Decline { id } | Change::Cancel { id } => {
                let pair: Option<(i64, i64)> = self
                    .db
                    .query_row(
                        "SELECT sender,recipient FROM passport_exchanges
                    WHERE id=?1 AND offer IS NOT NULL AND accepted IS NULL AND sent>?2",
                        params![id, at - WEEK],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                let (from, to) = pair.unwrap_or((0, 0));
                ensure!(me == if matches!(change, Change::Cancel { .. }) { from } else { to }, "passport stale");
                if matches!(change, Change::Accept { .. }) {
                    ensure!(
                        self.passport_open(to)? && self.takes_messages(from, to)? && !self.is_suspended(from)?,
                        "not taking messages"
                    );
                }
            }
            Change::NightShift { district, ref ticket } => crate::pets::world::night_seal(self, me, district, ticket, at)?,
            Change::Cover { ref cover, .. } => {
                ensure!(matches!(cover.as_str(), "Midnight" | "Bordeaux" | "Evergreen" | "Onyx"), "invalid cover");
            }
            Change::Viewed { ref stamp } => {
                ensure!(!stamp.is_empty() && stamp.len() <= 32 && stamp.bytes().all(|b| b.is_ascii_lowercase()), "invalid stamp");
            }
            Change::SaveDesign { .. } | Change::SavedSeal { .. } | Change::Preference { .. } => {}
        }
        Ok(())
    }

    fn change_passport(&self, me: i64, change: &Change, at: u64) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        self.may_exchange(me, change, at)?;
        let name = self.account(me)?.ok_or_else(|| anyhow::anyhow!("missing account"))?.name;
        let seal = |design: &Design, note: &str, publish: bool| {
            json!({"design":design,"note":note.trim(),"name":name,"publish":publish}).to_string()
        };
        match change {
            Change::Viewed { stamp } => {
                // A client can only acknowledge an award it actually has.
                self.db.execute(
                    "INSERT OR IGNORE INTO passport_seen SELECT account,stamp FROM passport_awards
                     WHERE account=?1 AND stamp=?2 LIMIT 1",
                    params![me, stamp],
                )?;
            }
            Change::SaveDesign { revision, .. } | Change::Cover { revision, .. } => {
                self.db.execute("INSERT OR IGNORE INTO passport_settings(account) VALUES(?1)", [me])?;
                let changed = self.db.execute(
                    "UPDATE passport_settings SET revision=revision+1 WHERE account=?1 AND revision=?2",
                    params![me, revision],
                )?;
                ensure!(changed == 1, "passport stale");
                match change {
                    Change::SaveDesign { design, existing, publish, .. } => {
                        let saved = serde_json::to_string(design)?;
                        self.db.execute("UPDATE passport_settings SET design=?2 WHERE account=?1", params![me, saved])?;
                        if *publish {
                            self.db.execute(
                                "INSERT INTO passport_public_seals(account,design) VALUES(?1,?2)
                                 ON CONFLICT(account) DO UPDATE SET design=excluded.design",
                                params![me, saved],
                            )?;
                        } else {
                            self.db.execute("DELETE FROM passport_public_seals WHERE account=?1", [me])?;
                        }
                        self.discover(me, "signature", (!existing).then_some(at))?;
                    }
                    Change::Cover { cover, .. } => {
                        self.db.execute("UPDATE passport_settings SET cover=?2 WHERE account=?1", params![me, cover])?;
                    }
                    _ => unreachable!(),
                }
            }
            Change::SavedSeal { existing } => self.discover(me, "signature", (!existing).then_some(at))?,
            Change::NightShift { .. } => self.discover(me, "telescope", Some(at))?,
            Change::Send { to, design, note, publish } => {
                self.db.execute(
                    "DELETE FROM passport_exchanges WHERE sender=?1 AND accepted IS NULL AND
                    ((declined IS NULL AND sent<=?2) OR declined<=?3)",
                    params![me, at - WEEK, at - 30 * DAY],
                )?;
                self.db.execute(
                    "DELETE FROM passport_exchanges WHERE sender=?1 AND recipient=?2 AND accepted IS NULL AND declined IS NULL AND sent<=?3",
                    params![to, me, at - WEEK],
                )?;
                self.db.execute(
                    "INSERT INTO passport_exchanges(sender,recipient,sent,offer) VALUES(?1,?2,?3,?4)",
                    params![me, to, at, seal(design, note, *publish)],
                )?;
            }
            Change::Accept { id, design, note, publish } => {
                let sender = self.db.query_row(
                    "UPDATE passport_exchanges SET accepted=?1,reply=?2 WHERE id=?3 RETURNING sender",
                    params![at, seal(design, note, *publish), id], |row| row.get::<_, i64>(0),
                )?;
                self.record_encounters(me)?;
                self.record_encounters(sender)?;
            }
            Change::Decline { id } => {
                self.db.execute("UPDATE passport_exchanges SET declined=?1,offer=NULL WHERE id=?2", params![at, id])?;
            }
            Change::Cancel { id } => {
                self.db
                    .execute("UPDATE passport_exchanges SET cancelled=?1,offer=NULL WHERE id=?2", params![at, id])?;
            }
            Change::Preference { enabled: true } => {
                self.db.execute("DELETE FROM passport_closed WHERE account=?1", [me])?;
            }
            Change::Preference { enabled: false } => {
                self.db.execute("INSERT OR IGNORE INTO passport_closed(account) VALUES(?1)", [me])?;
                self.db.execute(
                    "UPDATE passport_exchanges SET cancelled=?1,offer=NULL WHERE recipient=?2 AND accepted IS NULL AND offer IS NOT NULL",
                    params![at, me],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/community/passport", get(read).post(change))
        .route("/api/market/community/passport/incoming", get(incoming))
}

fn private(value: Value) -> Answer {
    Ok(([(header::CACHE_CONTROL, "private, no-store")], Json(value)).into_response())
}

async fn read(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let me = app.signed_in(&headers)?;
    let at = now();
    app.passport_visit(me, at)?;
    private(app.reading()?.passport(me, at)?)
}

async fn incoming(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let me = app.signed_in(&headers)?;
    let store = app.reading()?;
    let count: i64 = store
        .db
        .query_row(
            "SELECT count(*) FROM passport_exchanges
        WHERE recipient=?1 AND sent>?2 AND accepted IS NULL AND offer IS NOT NULL
        AND sender NOT IN (SELECT account FROM suspended)",
            params![me, now() - WEEK],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    private(json!({"viewer":me,"count":count,"unreadStamps":store.unread_stamps(me)?}))
}

async fn change(State(app): State<Arc<App>>, headers: HeaderMap, Json(change): Json<Change>) -> Answer {
    let me = app.signed_in(&headers)?;
    let _writer = app.writers.lock(me).await;
    let words = change.words().map_err(refused)?;
    if !words.is_empty() {
        app.reading()?.may_exchange(me, &change, now()).map_err(refused)?;
        screened(&app, "stamp", move |s| s.message(&words)).await?;
    }
    if app.signed_in(&headers)? != me {
        return Err(Failure::SignIn);
    }
    let store = app.store();
    let at = now();
    store.change_passport(me, &change, at).map_err(refused)?;
    private(store.passport(me, at)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_only_shows_the_explicitly_published_design() -> Result<()> {
        let store = Store::in_memory()?;
        let me = store.create_account("Finch", "finch")?.id;
        let design = json!({"shape":"Arch","picture":"Rabbit","ink":"Plum","country":"US","motto":"Hello"});
        let mut body = json!({"action":"save_design","design":design,"revision":0,"existing":false});
        let private: Change = serde_json::from_value(body.clone())?;
        assert!(private.words()?.is_empty());
        store.change_passport(me, &private, now())?;
        assert_eq!(store.passport_front(me)?.unwrap().1, None);
        body["revision"] = json!(1);
        body["publish"] = json!(true);
        let public: Change = serde_json::from_value(body)?;
        assert_eq!(public.words()?, "Hello");
        store.change_passport(me, &public, now())?;
        assert!(store.change_passport(me, &private, now()).is_err());
        store.change_passport(me, &Change::Cover { cover: "Onyx".into(), revision: 2 }, now())?;
        assert_eq!(store.passport_front(me)?, Some(("Onyx".into(), Some(design.clone()))));
        let legacy = serde_json::from_value(json!({"action":"save_design","design":design,"revision":3,"existing":true}))?;
        store.change_passport(me, &legacy, now())?;
        assert_eq!(store.passport_front(me)?, Some(("Onyx".into(), None)));
        Ok(())
    }

    #[test]
    fn only_a_valid_observatory_visit_awards_night_shift_once() -> Result<()> {
        let store = Store::in_memory()?;
        let me = store.create_account("Finch", "finch")?.id;
        let (night, ticket) = crate::pets::world::night_visit_for_test(me);
        let claim = Change::NightShift { district: 0, ticket };
        assert!(store.change_passport(me, &claim, night).is_err());
        store.db.execute("INSERT INTO orien_projects VALUES(0,'observatory',10,5)", [])?;
        assert!(store.change_passport(me, &claim, night - 1).is_err());
        assert!(store.unread_stamps(me)?.is_empty());
        store.change_passport(me, &claim, night)?;
        store.change_passport(me, &claim, night + 1)?;
        assert_eq!(store.unread_stamps(me)?, ["telescope"]);
        assert_eq!(store.passport(me, night + 1)?["discoveries"]["awards"], json!({"telescope":night}));
        Ok(())
    }

    #[test]
    fn passport_milestones_survive_upgrade_refresh_and_unlink_without_replaying() -> anyhow::Result<()> {
        let store = Store::in_memory()?;
        let me = store.create_account("Finch", "finch")?.id;
        let db = &store.db;
        // Upgrade a legacy database with one missing but acknowledged badge, a
        // revoked role, a current unread badge and two proofs for one member.
        db.execute_batch(
            "DROP TRIGGER passport_badge_grant;
             DROP TRIGGER passport_wallet_grant;
             DROP TRIGGER passport_wallet_proven;
             DROP VIEW passport_awards;
             CREATE VIEW passport_awards AS SELECT account,kind AS stamp,since AS earned FROM account_badges;",
        )?;
        db.execute("INSERT INTO passport_seen VALUES (?1,'streak'),(?1,'team'),(?1,'verified')", [me])?;
        db.execute("INSERT INTO account_badges VALUES (?1,'holder','auto',10)", [me])?;
        db.execute("INSERT INTO verified_wallets VALUES (?1,'a',0,0,1,2),(?1,'b',0,0,1,3)", [me])?;
        store.create_passport_seen()?;
        let expected = json!(["holder", "streak", "verified"]);
        assert_eq!(store.passport_pages(me)?["achievements"], expected);
        assert_eq!(store.passport(me, now())?["achievements"], expected);
        assert_eq!(store.unread_stamps(me)?, ["holder"]);
        db.execute("DELETE FROM account_badges WHERE source='auto'", [])?;
        db.execute("DELETE FROM verified_wallets WHERE account=?1", [me])?;
        store.give_badge(me, "team", true)?;
        assert!(store.passport_achievements(me)?.contains(&"team".to_string()));
        store.give_badge(me, "team", false)?;
        assert!(store.badges(me)?.is_empty());
        store.change_passport(me, &Change::Viewed { stamp: "holder".into() }, now())?;
        db.execute("INSERT INTO account_badges VALUES (?1,'holder','auto',20),(?1,'streak','auto',20)", [me])?;
        store.create_passport_seen()?;
        assert_eq!(store.passport_pages(me)?["achievements"], expected);
        assert!(store.unread_stamps(me)?.is_empty());
        Ok(())
    }

    #[test]
    fn existing_stamps_are_quiet_and_only_receipts_for_earned_stamps_survive() -> Result<()> {
        let store = Store::in_memory()?;
        let me = store.create_account("Sam", "sam")?.id;
        let t = now();
        store.db.execute("DROP TABLE passport_seen", [])?;
        store.give_badge(me, "team", true)?;
        store.create_passport_seen()?;
        store.discover(me, "signature", None)?;
        assert!(store.unread_stamps(me)?.is_empty());
        let read = Change::Viewed { stamp: "exchange".into() };
        store.change_passport(me, &read, t)?;
        store.discover(me, "exchange", Some(t))?;
        store.give_badge(me, "collector", true)?;
        store.create_passport_seen()?;
        assert_eq!(store.unread_stamps(me)?.len(), 2);
        store.give_badge(me, "collector", false)?;
        assert_eq!(store.unread_stamps(me)?.len(), 2);
        store.change_passport(me, &Change::Viewed { stamp: "collector".into() }, t)?;
        assert_eq!(store.unread_stamps(me)?, ["exchange"]);
        store.change_passport(me, &read, t)?;
        store.change_passport(me, &read, t)?;
        assert!(store.unread_stamps(me)?.is_empty());
        Ok(())
    }

    #[test]
    fn public_pages_show_earned_days_and_only_mutually_published_impressions() -> Result<()> {
        for publish in [false, true] {
            let store = Store::in_memory()?;
            let a = store.create_account("Robin", "robin")?.id;
            let b = store.create_account("Sage", "sage")?.id;
            let t = now();
            let design = json!({"shape":"Round","picture":"Owl","ink":"Plum","country":"","motto":"Hello"});
            store.discover(a, "signature", None)?;
            assert_eq!(store.passport_pages(a)?["awards"].get("signature"), Some(&Value::Null));
            let send = json!({"action":"send","to":b,"design":design,"note":"secret","publish":publish});
            store.change_passport(a, &serde_json::from_value(send)?, t)?;
            let id = store.db.last_insert_rowid();
            assert_eq!(store.passport_pages(b)?["received"], json!([]));
            let accept = json!({"action":"accept","id":id,"design":design,"note":"private","publish":true});
            store.change_passport(b, &serde_json::from_value(accept)?, t+1)?;
            for (me, name) in [(a,"Sage"),(b,"Robin")] {
                let pages = store.passport_pages(me)?;
                let day = (t+1) / DAY * DAY;
                assert_eq!(pages["awards"]["exchange"], day);
                let expected = json!([{"stamp":{"name":name,"design":design},"day":day}]);
                assert_eq!(pages["received"], if publish { expected } else { json!([]) });
            }
        }
        Ok(())
    }

    #[test]
    fn expired_and_cancelled_offers_cannot_be_replayed() {
        let store = Store::in_memory().unwrap();
        let a = store.create_account_with_email("Ana", "ana@example.com").unwrap().id;
        let b = store.create_account_with_email("Sam", "sam@example.com").unwrap().id;
        let design = || Design {
            picture: "Owl".into(),
            shape: "Round".into(),
            ink: "Plum".into(),
            country: String::new(),
            motto: String::new(),
        };
        let send = |to| Change::Send {
            publish: false,
            to,
            design: design(),
            note: String::new(),
        };
        let accept = |id| Change::Accept {
            publish: false,
            id,
            design: design(),
            note: String::new(),
        };
        let t = now();
        store.change_passport(a, &send(b), t).unwrap();
        let id = store.db.last_insert_rowid();
        assert!(store.change_passport(b, &accept(id), t + WEEK).is_err());
        assert_eq!(store.passport(b, t + WEEK).unwrap()["requests"], json!([]));
        store.change_passport(b, &send(a), t + WEEK).unwrap();
        let second = store.db.last_insert_rowid();
        assert_ne!(second, id);
        store.change_passport(b, &Change::Cancel { id: second }, t + WEEK).unwrap();
        assert!(store.change_passport(a, &accept(second), t + WEEK).is_err());
        assert_eq!(store.passport(a, t + WEEK).unwrap()["history"], json!([]));
        store.create_passport_discoveries().unwrap();
        for id in [a, b] {
            assert_eq!(store.discoveries(id).unwrap()["awards"], json!({}));
        }
        store.set_messages_from(b, "nobody").unwrap();
        assert!(store.change_passport(a, &send(b), t + WEEK + DAY).is_err());
    }
}
