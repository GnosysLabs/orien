//! The battle API, for signed-in people, JSON in and out, never cached:
//!
//! - GET /api/market/battle/adventure: chapters and stages, your Oriens,
//!   Oriens to borrow, the last team, battle Rays today, the sky, the cards
//!   and traits, and an unfinished battle to carry on.
//! - POST /api/market/battle/start {"chapter","stage","team":[{"id","borrowed"}]}
//! - GET /api/market/battle/{id}: a battle as it stands.
//! - POST /api/market/battle/{id}/round {"round","picks":[n]}: `round` is
//!   the state's step, `n` one number: a move 0 to 3, or a swap 4 to 6.
//! - POST /api/market/battle/{id}/leave: it ends as lost.
//!
//! Refusals are short sentences (adventure.rs lists them) the apps
//! translate. Someone else's battle is not found.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::Value;

use super::adventure::{Missing, Refusal, Slot};
use crate::api::{App, Failure};
use crate::store::now;

type Answer = Result<Response, Failure>;

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/battle/adventure", get(adventure))
        .route("/api/market/battle/start", post(start))
        .route("/api/market/battle/{id}", get(read))
        .route("/api/market/battle/{id}/round", post(round))
        .route("/api/market/battle/{id}/leave", post(leave))
        .merge(super::arena::routes())
}

fn fresh(value: Value) -> Response {
    ([(header::CACHE_CONTROL, "no-store")], Json(value)).into_response()
}

fn failure(error: anyhow::Error) -> Failure {
    if let Some(refusal) = error.downcast_ref::<Refusal>() {
        return Failure::Refused(refusal.0.clone());
    }
    if error.downcast_ref::<Missing>().is_some() {
        return Failure::NotFound;
    }
    Failure::Broken(error)
}

/// Asked with `?tz=`, as pets are. Each Orien's day is its owner's as pets
/// keep it, so the adventure doesn't need it.
async fn adventure(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let account = app.signed_in(&headers)?;
    Ok(fresh(app.store().battle_adventure(account, now()).map_err(failure)?))
}

#[derive(Deserialize)]
struct Start {
    chapter: u8,
    stage: u8,
    team: Vec<Slot>,
}

async fn start(State(app): State<Arc<App>>, headers: HeaderMap, Json(ask): Json<Start>) -> Answer {
    let account = app.signed_in(&headers)?;
    Ok(fresh(app.store().battle_start(account, ask.chapter, ask.stage, &ask.team, now()).map_err(failure)?))
}

#[derive(Deserialize)]
struct Round {
    round: u32,
    #[serde(default)]
    picks: Vec<u8>,
}

async fn round(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(ask): Json<Round>) -> Answer {
    let account = app.signed_in(&headers)?;
    // The daily goal is paid once a day per connection, as the lucky wheel's spins are.
    let connection = crate::wheel::connection(&app, &headers)?;
    let answer = app.store().battle_round(account, id, ask.round, &ask.picks, connection.as_deref(), now());
    Ok(fresh(answer.map_err(failure)?))
}

async fn leave(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    let account = app.signed_in(&headers)?;
    Ok(fresh(app.store().battle_leave(account, id, now()).map_err(failure)?))
}

async fn read(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    let account = app.signed_in(&headers)?;
    Ok(fresh(app.store().battle_read(account, id).map_err(failure)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::adventure::tests::player;
    use crate::battle::adventure::{STAGE_LOCKED, STALE_ROUND};
    use crate::store::Store;
    use axum::http::StatusCode;
    use serde_json::json;

    fn app_with(store: Store) -> Arc<App> {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).unwrap();
        let folder = crate::images::Folder::open(&std::env::temp_dir().join(format!("orien-battle-test-{}", hex::encode(random)))).unwrap();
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

    /// Asks as the app does, signed in with `session` (none if empty).
    async fn ask(app: &Arc<App>, session: &str, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let mut request = axum::http::Request::builder().method(method).uri(path).header(header::CONTENT_TYPE, "application/json");
        if !session.is_empty() {
            request = request.header(header::COOKIE, format!("{}={session}", crate::api::COOKIE));
        }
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
    async fn the_api_plays_your_battles_and_nobody_elses() {
        let store = Store::in_memory().unwrap();
        let (maya, sam) = (player(&store, "maya"), player(&store, "sam"));
        let (mine, theirs) = (store.start_session(maya).unwrap(), store.start_session(sam).unwrap());
        let orien = crate::battle::adventure::tests::orien(&store, maya);
        let app = app_with(store);
        assert_eq!(ask(&app, "", "GET", "/api/market/battle/adventure", None).await.0, StatusCode::UNAUTHORIZED);
        let (status, adventure) = ask(&app, &mine, "GET", "/api/market/battle/adventure?tz=300", None).await;
        assert_eq!(status, StatusCode::OK, "{adventure}");
        for key in ["chapters", "oriens", "lenders", "team", "rays", "sky", "cards", "traits", "battle"] {
            assert!(adventure.get(key).is_some(), "{key}");
        }
        assert_eq!((adventure["cards"].as_array().unwrap().len(), adventure["traits"].as_array().unwrap().len()), (24, 8));
        let team = json!([{ "id": orien, "borrowed": false }]);
        let locked = ask(&app, &mine, "POST", "/api/market/battle/start", Some(json!({ "chapter": 1, "stage": 2, "team": team }))).await;
        assert_eq!(locked, (StatusCode::BAD_REQUEST, json!({ "error": STAGE_LOCKED })));
        let (status, started) = ask(&app, &mine, "POST", "/api/market/battle/start", Some(json!({ "chapter": 1, "stage": 1, "team": team }))).await;
        assert_eq!(status, StatusCode::OK, "{started}");
        let id = started["id"].as_i64().unwrap();
        let path = format!("/api/market/battle/{id}");
        assert_eq!(ask(&app, &theirs, "GET", &path, None).await.0, StatusCode::NOT_FOUND);
        let round = json!({ "round": 1, "picks": [0] });
        assert_eq!(ask(&app, &theirs, "POST", &format!("{path}/round"), Some(round.clone())).await.0, StatusCode::NOT_FOUND);
        assert_eq!(ask(&app, &theirs, "POST", &format!("{path}/leave"), None).await.0, StatusCode::NOT_FOUND);
        let stale = ask(&app, &mine, "POST", &format!("{path}/round"), Some(json!({ "round": 2, "picks": [0] }))).await;
        assert_eq!(stale, (StatusCode::BAD_REQUEST, json!({ "error": STALE_ROUND })));
        let (status, played) = ask(&app, &mine, "POST", &format!("{path}/round"), Some(round)).await;
        assert_eq!((status, &played["state"]["round"]), (StatusCode::OK, &json!(2)), "{played}");
        let (status, read) = ask(&app, &mine, "GET", &path, None).await;
        assert_eq!((status, &read["state"], &read["log"]), (StatusCode::OK, &played["state"], &json!([])));
        let (status, left) = ask(&app, &mine, "POST", &format!("{path}/leave"), None).await;
        assert_eq!((status, &left["result"]["outcome"]), (StatusCode::OK, &json!("lost")));
    }
}
