//! Paying in a mini app with Rays, over HTTP, as the wallet and an app's
//! server do.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use orien_market::api::{App, COOKIE, router, sign_in_for_tests, sign_in_without_wallet_for_tests};
use orien_market::images::Folder;
use orien_market::mail::Mailer;
use orien_market::screen::Screener;
use orien_market::store::Store;
use orien_market::wallets::Fake;
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;

fn market(folder: &std::path::Path) -> Arc<App> {
    let app = App::new(
        Store::open(&folder.join("market.db")).unwrap(),
        Folder::open(&folder.join("images")).unwrap(),
        "https://orien.network",
        true,
        Mailer::log_only(),
        Screener::refusing_for_tests("scam"),
        Arc::new(Fake::default()),
        "0000000000000000000000000000000000000000000000000000000000000abc",
    )
    .unwrap();
    Arc::new(app)
}

async fn ask(app: &Arc<App>, method: &str, path: &str, cookie: Option<&str>, body: Option<Value>) -> (StatusCode, Value, Option<String>) {
    let mut request = Request::builder().method(method).uri(path);
    if let Some(token) = cookie {
        request = request.header(header::COOKIE, format!("{COOKIE}={token}"));
    }
    let body = match body {
        Some(body) => {
            request = request.header(header::CONTENT_TYPE, "application/json");
            Body::from(body.to_string())
        }
        None => Body::empty(),
    };
    let response = router(app.clone()).oneshot(request.body(body).unwrap()).await.unwrap();
    let status = response.status();
    let cache = response.headers().get(header::CACHE_CONTROL).map(|v| v.to_str().unwrap().to_string());
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null), cache)
}

#[tokio::test]
async fn the_wallet_pays_and_the_apps_server_looks_it_up() {
    let mut random = [0u8; 8];
    getrandom::fill(&mut random).unwrap();
    let folder = std::env::temp_dir().join(format!("orien-app-rays-test-{}", hex::encode(random)));
    std::fs::create_dir_all(&folder).unwrap();
    let app = market(&folder);
    let dev = sign_in_for_tests(&app, "Dev");
    let maya = sign_in_for_tests(&app, "Maya");
    let nobody = sign_in_without_wallet_for_tests(&app, "Nobody");
    let db = rusqlite::Connection::open(folder.join("market.db")).unwrap();
    db.execute_batch(
        r#"INSERT INTO mini_apps (id, manifest, version, hash, size, live, created, updated)
             VALUES ('game', '{"id":"game","name":"Game","version":"1.0.0","icon":"i.png"}', '1.0.0', 'h', 1, 1, 0, 0);
           INSERT INTO app_owners (app, account, created) SELECT 'game', id, 0 FROM accounts WHERE name = 'Dev';
           INSERT INTO rays_balances (account, carry, total) SELECT id, 10050, 10050 FROM accounts WHERE name = 'Maya';"#,
    )
    .unwrap();
    let path = "/api/market/me/apps/game/rays";
    let body = json!({ "rays": 25, "item": "50 gems", "order": "order-1", "key": "0123456789abcdef0123456789abcdef", "test": false });

    // Signed out: neither.
    assert_eq!(ask(&app, "GET", path, None, None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(ask(&app, "POST", path, None, Some(body.clone())).await.0, StatusCode::UNAUTHORIZED);

    let (status, seen, cache) = ask(&app, "GET", path, Some(&maya), None).await;
    assert_eq!((status, cache.as_deref()), (StatusCode::OK, Some("no-store")));
    assert_eq!(
        seen,
        json!({ "app": { "id": "game", "name": "Game" }, "developer": { "name": "Dev", "picture": null }, "balance": 100.5, "test": false,
                "reason": null, "most": 1000, "left_today": 2000, "payments": [] })
    );

    let (status, paid, _) = ask(&app, "POST", path, Some(&maya), Some(body.clone())).await;
    assert_eq!(status, StatusCode::OK, "{paid}");
    let id = paid["id"].as_str().unwrap().to_string();
    assert_eq!(paid, json!({ "id": id, "app": "game", "rays": 25, "item": "50 gems", "order": "order-1", "test": false, "at": paid["at"] }));
    // Sent again after a lost answer.
    let (status, again, _) = ask(&app, "POST", path, Some(&maya), Some(body.clone())).await;
    assert_eq!((status, &again), (StatusCode::OK, &paid));
    // Sent many times at once with one key: still one payment.
    let mut many = json!(body);
    many["key"] = json!("fedcba9876543210fedcba9876543210");
    let sent = (0..8).map(|_| tokio::spawn({
        let (app, maya, many) = (app.clone(), maya.clone(), many.clone());
        async move { ask(&app, "POST", path, Some(&maya), Some(many)).await.1["id"].clone() }
    }));
    let mut ids = std::collections::HashSet::new();
    for one in sent.collect::<Vec<_>>() {
        ids.insert(one.await.unwrap().to_string());
    }
    assert_eq!(ids.len(), 1);

    let (_, seen, _) = ask(&app, "GET", path, Some(&maya), None).await;
    assert_eq!((seen["balance"].as_f64(), &seen["left_today"], seen["payments"].as_array().unwrap().len()), (Some(50.5), &json!(1950), 2));
    let (_, status, _) = ask(&app, "GET", "/api/market/me/rays", Some(&dev), None).await;
    assert_eq!((status["balance"].as_f64(), &status["apps"][0]["got"], &status["apps"][0]["rays"]), (Some(50.0), &json!(true), &json!(25)));
    assert!(!status["apps"].to_string().contains("Maya"));

    // The app's server, signed in as nobody.
    let (code, receipt, cache) = ask(&app, "GET", &format!("/api/market/apps/game/rays/{id}"), None, None).await;
    assert_eq!((code, cache.as_deref()), (StatusCode::OK, Some("no-store")));
    assert_eq!(receipt, paid);
    for wrong in [format!("/api/market/apps/other/rays/{id}"), "/api/market/apps/game/rays/1".into()] {
        assert_eq!(ask(&app, "GET", &wrong, None, None).await.0, StatusCode::NOT_FOUND);
    }

    // Refusals say why, in plain words.
    let with = |field: &str, value: Value| {
        let mut changed = body.clone();
        changed["key"] = json!("00000000000000000000000000000001");
        changed[field] = value;
        changed
    };
    let refused = async |who: &str, body: Value| {
        let (status, said, _) = ask(&app, "POST", path, Some(who), Some(body)).await;
        (status, said["error"].as_str().unwrap_or_default().to_string())
    };
    assert_eq!(refused(&maya, with("rays", json!(60))).await, (StatusCode::BAD_REQUEST, "You need 10 more Rays for this.".into()));
    assert_eq!(refused(&maya, with("rays", json!(-60))).await, (StatusCode::BAD_REQUEST, "A payment is 1 to 1000 whole Rays.".into()));
    assert_eq!(refused(&maya, with("test", json!(true))).await, (StatusCode::BAD_REQUEST, "Something changed. Try again.".into()));
    assert_eq!(refused(&nobody, with("rays", json!(5))).await, (StatusCode::BAD_REQUEST, "You can't pay with Rays right now: verify a wallet to earn Rays.".into()));
    // Not a whole number at all.
    assert!(ask(&app, "POST", path, Some(&maya), Some(with("rays", json!(2.5)))).await.0.is_client_error());

    // The developer only tests, and nothing moves.
    assert_eq!(ask(&app, "GET", path, Some(&dev), None).await.1["test"], true);
    let (status, test, _) = ask(&app, "POST", path, Some(&dev), Some(with("test", json!(true)))).await;
    assert_eq!((status, &test["test"]), (StatusCode::OK, &json!(true)));
    let sums: (i64, i64) = db.query_row("SELECT SUM(carry), MIN(carry) FROM rays_balances", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(sums, (10_050, 5_000));
    drop((app, db));
    let _ = std::fs::remove_dir_all(folder);
}
