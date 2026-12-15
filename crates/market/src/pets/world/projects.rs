use super::*;
use rusqlite::params;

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
           day INTEGER NOT NULL
         );",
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
    let turn = crate::store::now() as i64 / life::TURN;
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
    // A delayed retry across midnight must never spend tomorrow's turn.
    if request.day == (turn / life::DAY) as u64 {
        contribute(&store, viewer, district, &request.project, *goal, turn)?;
    }
    Ok(fresh(status(&store, viewer, district, turn)?))
}

fn contribute(
    store: &Store,
    viewer: i64,
    district: i64,
    project: &str,
    goal: i64,
    turn: i64,
) -> Result<()> {
    let tx = store.db.unchecked_transaction()?;
    if tx.execute(
        "INSERT INTO orien_helpers(account,day) VALUES(?1,?2)
         ON CONFLICT(account) DO UPDATE SET day=excluded.day WHERE day<excluded.day",
        [viewer, turn / life::DAY],
    )? == 1
        && tx.execute(
            "INSERT INTO orien_projects(district,project,progress) VALUES(?1,?2,1)
         ON CONFLICT(district,project) DO UPDATE SET progress=progress+1,
         finished=CASE WHEN progress+1=?3 THEN ?4 END WHERE progress<?3",
            params![district, project, goal, turn],
        )? == 1
    {
        tx.commit()?;
    }
    // Dropping the transaction releases the daily claim if the site was full.
    Ok(())
}

pub(super) fn status(store: &Store, viewer: i64, district: i64, turn: i64) -> Result<Value> {
    let day = turn / life::DAY;
    let helped: bool = store.db.query_row(
        "SELECT EXISTS(SELECT 1 FROM orien_helpers WHERE account=?1 AND day>=?2)",
        [viewer, day],
        |r| r.get(0),
    )?;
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
    Ok(json!({"day":day,"helped":helped,"items":items}))
}

#[test]
fn help_is_free_once_per_day_across_districts_and_completion_is_final() {
    let store = Store::in_memory().unwrap();
    let a = crate::pets::tests::hatched(&store, "maya");
    for day in 0..6 {
        contribute(&store, a, 0, "fountain", 6, day * 8).unwrap();
        contribute(&store, a, 1, "playground", 8, day * 8 + 7).unwrap();
    }
    assert_eq!(status(&store, a, 1, 47).unwrap()["items"][1]["progress"], 0);
    contribute(&store, a, 0, "fountain", 6, 48).unwrap();
    let state = status(&store, a, 0, 48).unwrap();
    assert_eq!(state["items"][0]["progress"], 6);
    assert_eq!(state["items"][0]["finished"], 40);
    assert_eq!(state["helped"], false);
    contribute(&store, a, 0, "playground", 8, 48).unwrap();
    assert_eq!(status(&store, a, 0, 48).unwrap()["items"][1]["progress"], 1);
}
