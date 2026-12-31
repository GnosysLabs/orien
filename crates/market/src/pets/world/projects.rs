use super::*;
use rusqlite::params;

const COOLDOWN: i64 = 24 * 60 * 60;
const VILLAGE_DAY: i64 = life::TURN * life::DAY;

const SITES: [(&str, i64); 5] = [
    ("fountain", 6),
    ("playground", 8),
    ("observatory", 10),
    ("lighthouse", 12),
    ("carnival", 16),
];

pub(super) fn create(store: &Store) -> Result<()> {
    store.db.execute_batch(
        "CREATE TABLE IF NOT EXISTS orien_projects(
           district INTEGER NOT NULL, project TEXT NOT NULL, progress INTEGER NOT NULL,
           finished INTEGER, PRIMARY KEY(district,project)
         ) WITHOUT ROWID;
         CREATE TABLE IF NOT EXISTS orien_helpers(
           account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
           day INTEGER NOT NULL, helped_at INTEGER
         );",
    )?;
    let has_time: bool = store.db.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('orien_helpers') WHERE name='helped_at')",
        [],
        |row| row.get(0),
    )?;
    if !has_time {
        store
            .db
            .execute("ALTER TABLE orien_helpers ADD COLUMN helped_at INTEGER", [])?;
    }
    // Older servers only saved a 12-minute window. Use its last possible
    // second once, including if an old binary ran during a rollback.
    store.db.execute(
        "UPDATE orien_helpers SET helped_at=MIN(?1,(day+1)*?2-1)
         WHERE helped_at IS NULL OR day>helped_at/?2",
        params![crate::store::now() as i64, VILLAGE_DAY],
    )?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::pets) struct Help {
    district: u32,
    project: String,
    day: u64,
}

pub(in crate::pets) async fn help(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    axum::Json(request): axum::Json<Help>,
) -> Result<Response, Failure> {
    let viewer = owner_of(&app, &headers)?;
    let Some((_, goal)) = SITES.iter().find(|(key, _)| *key == request.project) else {
        return Err(Failure::Refused("Unknown village project.".into()));
    };
    let store = app.store();
    let now = crate::store::now() as i64;
    let district = i64::from(request.district);
    let exists = store
        .db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM orien_homes WHERE plot>?1 AND plot<=?2)",
            [district * SIZE, (district + 1) * SIZE],
            |r| r.get::<_, bool>(0),
        )
        .map_err(anyhow::Error::from)?;
    if !exists {
        return Err(Failure::NotFound);
    }
    // Existing clients echo a village day. It only guards against stale
    // requests. Allow a refresh interval on either side of village midnight.
    if request.day == (now / VILLAGE_DAY) as u64 || request.day == ((now - 60) / VILLAGE_DAY) as u64
    {
        contribute(&store, viewer, district, &request.project, *goal, now)?;
    }
    Ok(fresh(status(&store, viewer, district, now)?))
}

fn contribute(
    store: &Store,
    viewer: i64,
    district: i64,
    project: &str,
    goal: i64,
    now: i64,
) -> Result<()> {
    let tx = store.db.unchecked_transaction()?;
    if tx.execute(
        "INSERT INTO orien_helpers(account,day,helped_at) VALUES(?1,?2,?3)
         ON CONFLICT(account) DO UPDATE SET day=excluded.day, helped_at=excluded.helped_at
         WHERE helped_at<=?4",
        [viewer, now / VILLAGE_DAY, now, now - COOLDOWN],
    )? == 1
        && tx.execute(
            "INSERT INTO orien_projects(district,project,progress) VALUES(?1,?2,1)
         ON CONFLICT(district,project) DO UPDATE SET progress=progress+1,
         finished=CASE WHEN progress+1=?3 THEN ?4 END WHERE progress<?3",
            params![district, project, goal, now / life::TURN],
        )? == 1
    {
        // The helper cooldown alone cannot prove which site accepted the help.
        tx.execute(
            "INSERT OR IGNORE INTO passport_projects(account,project,at) VALUES(?1,?2,?3)",
            params![viewer, project, now],
        )?;
        tx.commit()?;
    }
    // Dropping the transaction releases the daily claim if the site was full.
    Ok(())
}

pub(super) fn status(store: &Store, viewer: i64, district: i64, now: i64) -> Result<Value> {
    let day = now / VILLAGE_DAY;
    let retry_after: i64 = store
        .db
        .query_row(
            "SELECT MAX(0,helped_at+?2-?3) FROM orien_helpers WHERE account=?1",
            [viewer, COOLDOWN, now],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(0);
    let mut query = store.db.prepare_cached(
        "SELECT progress,finished FROM orien_projects WHERE district=?1 AND project=?2",
    )?;
    let mut items = Vec::new();
    for (kind, goal) in SITES {
        let (progress, finished): (i64, Option<i64>) = query
            .query_row(params![district, kind], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .unwrap_or_default();
        items.push(json!({"kind":kind,"goal":goal,"progress":progress,"finished":finished}));
    }
    Ok(json!({"day":day,"helped":retry_after>0,"retryAfter":retry_after,"items":items}))
}

#[test]
fn cooldown_is_rolling_across_projects_districts_and_midnight() {
    let store = Store::in_memory().unwrap();
    let a = crate::pets::tests::hatched(&store, "maya");
    let b = crate::pets::tests::hatched(&store, "sam");
    let at = 86_399;
    contribute(&store, a, 0, "fountain", 6, at).unwrap();
    assert_eq!(status(&store, a, 1, at).unwrap()["retryAfter"], 86_400);
    for elapsed in [0, 1, 720, 86_399] {
        contribute(&store, a, 1, "playground", 8, at + elapsed).unwrap();
        let state = status(&store, a, 1, at + elapsed).unwrap();
        assert_eq!(state["helped"], true);
        assert_eq!(state["retryAfter"], 86_400 - elapsed);
        assert_eq!(state["items"][1]["progress"], 0);
    }
    contribute(&store, b, 1, "playground", 8, at + 1).unwrap();
    assert_eq!(status(&store, a, 1, at + 86_400).unwrap()["helped"], false);
    contribute(&store, a, 1, "playground", 8, at + 86_400).unwrap();
    assert_eq!(
        status(&store, a, 1, at + 86_400).unwrap()["items"][1]["progress"],
        2
    );
}

#[test]
fn completion_is_final_and_a_full_site_does_not_consume_help() {
    let store = Store::in_memory().unwrap();
    let a = crate::pets::tests::hatched(&store, "maya");
    for day in 0..=6 {
        contribute(&store, a, 0, "fountain", 6, day * COOLDOWN).unwrap();
    }
    let state = status(&store, a, 0, 6 * COOLDOWN).unwrap();
    assert_eq!(state["items"][0]["progress"], 6);
    assert_eq!(state["items"][0]["finished"], 5 * COOLDOWN / life::TURN);
    assert_eq!(state["helped"], false);
    contribute(&store, a, 0, "playground", 8, 6 * COOLDOWN).unwrap();
    assert_eq!(
        status(&store, a, 0, 6 * COOLDOWN).unwrap()["items"][1]["progress"],
        1
    );
}

#[test]
fn existing_village_day_claims_are_migrated_once() {
    let store = Store::in_memory().unwrap();
    let a = crate::pets::tests::hatched(&store, "maya");
    store
        .db
        .execute_batch(
            "DROP TABLE orien_helpers;
        CREATE TABLE orien_helpers(account INTEGER PRIMARY KEY, day INTEGER NOT NULL);",
        )
        .unwrap();
    store
        .db
        .execute("INSERT INTO orien_helpers(account,day) VALUES(?1,1)", [a])
        .unwrap();
    create(&store).unwrap();
    let latest = 2 * VILLAGE_DAY - 1;
    assert_eq!(
        status(&store, a, 0, latest).unwrap()["retryAfter"],
        COOLDOWN
    );
    let at = latest + COOLDOWN + 10;
    contribute(&store, a, 0, "fountain", 6, at).unwrap();
    create(&store).unwrap();
    assert_eq!(
        status(&store, a, 0, at + 1).unwrap()["retryAfter"],
        COOLDOWN - 1
    );
}

#[test]
fn builder_counts_only_distinct_accepted_project_types() {
    let store = Store::in_memory().unwrap();
    let a = crate::pets::tests::hatched(&store, "maya");
    contribute(&store, a, 0, "fountain", 6, COOLDOWN).unwrap();
    contribute(&store, a, 0, "lighthouse", 12, COOLDOWN).unwrap();
    contribute(&store, a, 1, "fountain", 6, 2 * COOLDOWN).unwrap();
    contribute(&store, a, 0, "playground", 8, 3 * COOLDOWN).unwrap();
    let award = || store.db.query_row(
        "SELECT earned FROM passport_orienverse WHERE account=?1 AND stamp='builder'",
        [a],
        |row| row.get::<_, i64>(0),
    ).optional().unwrap();
    assert_eq!(award(), None);
    contribute(&store, a, 0, "observatory", 10, 4 * COOLDOWN).unwrap();
    assert_eq!(award(), Some(4 * COOLDOWN));
}
