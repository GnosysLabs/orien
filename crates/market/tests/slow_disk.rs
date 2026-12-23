//! A save can take seconds when the server's disk is slow. Pages that only
//! read, and everything that isn't about the database, go on meanwhile.

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use orien_market::api::{App, COOKIE, router, sign_in_for_tests, store_for_tests};
use orien_market::store::Store;
use serde_json::{Value, json};
use tower::ServiceExt;

const SLOW: Duration = Duration::from_secs(4);
const QUICK: Duration = Duration::from_secs(2);

async fn ask(app: &Arc<App>, method: &str, uri: &str, token: &str, body: Option<Value>) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .header("origin", "https://orien.network")
        .header("cookie", format!("{COOKIE}={token}"))
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap();
    let answer = router(app.clone()).oneshot(request).await.unwrap();
    let status = answer.status();
    let bytes = answer.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pages_that_read_never_wait_for_a_slow_save() {
    let folder = std::env::temp_dir().join(format!("orien-slow-disk-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let app = Arc::new(
        App::new(
            Store::open(&folder.join("market.db")).unwrap(),
            orien_market::images::Folder::open(&folder.join("images")).unwrap(),
            "https://orien.network",
            true,
            orien_market::mail::Mailer::log_only(),
            orien_market::screen::Screener::off(),
            Arc::new(orien_market::wallets::Fake::default()),
            &"0".repeat(64),
        )
        .unwrap(),
    );
    let maya = sign_in_for_tests(&app, "Maya");
    let report = json!({ "device": "mac", "name": "Mac", "mining": true, "tries_per_second": 5.0 });
    let pages = [
        "/api/market/me",
        "/api/market/swaps/mine",
        "/api/market/swaps?coins=sol&sides=sell,buy",
        "/api/market/swaps/history",
        "/api/market/swaps/goal",
        "/api/market/room/messages?here=true",
        "/api/market/announcements/summary",
        "/api/market/rigs?device=mac&machine=0123456789abcdef",
        "/api/market/groups",
        "/api/market/notices",
        "/api/market/community/board",
        "/api/market/community/feed",
        "/api/market/conversations",
        "/api/market/pets/summary",
        "/api/market/me/wallet",
    ];
    // Once before, as an open wallet has.
    assert_eq!(ask(&app, "POST", "/api/market/rigs/app", &maya, Some(report.clone())).await.0, StatusCode::OK);
    for page in pages {
        assert_eq!(ask(&app, "GET", page, &maya, None).await.0, StatusCode::OK, "{page}");
    }

    // One save takes long, and more of them wait behind it than the server
    // has threads.
    let slow = {
        let app = app.clone();
        std::thread::spawn(move || store_for_tests(&app, |_| std::thread::sleep(SLOW)))
    };
    std::thread::sleep(Duration::from_millis(200));
    let started = Instant::now();
    let saves: Vec<_> = (0..8)
        .map(|n| {
            let (app, maya) = (app.clone(), maya.clone());
            tokio::spawn(async move { ask(&app, "PUT", "/api/market/me", &maya, Some(json!({ "name": "Maya", "bio": format!("{n}") }))).await })
        })
        .collect();
    tokio::time::sleep(Duration::from_millis(200)).await;
    for page in pages {
        let asked = Instant::now();
        assert_eq!(ask(&app, "GET", page, &maya, None).await.0, StatusCode::OK, "{page}");
        assert!(asked.elapsed() < QUICK, "{page} took {:?}", asked.elapsed());
    }
    let asked = Instant::now();
    assert_eq!(ask(&app, "POST", "/api/market/rigs/app", &maya, Some(report)).await.0, StatusCode::OK);
    assert!(asked.elapsed() < QUICK, "a report took {:?}", asked.elapsed());
    assert!(started.elapsed() < SLOW - Duration::from_millis(500), "all of it while the save went on: {:?}", started.elapsed());
    assert!(!slow.is_finished());

    // The saves went through once it was over, and are read at once.
    for save in saves {
        let (status, said) = save.await.unwrap();
        assert_eq!(status, StatusCode::OK, "{said}");
    }
    assert!(started.elapsed() >= SLOW - Duration::from_millis(500));
    let (_, me) = ask(&app, "GET", "/api/market/me", &maya, None).await;
    assert_ne!(me["account"]["bio"], "", "{me}");
    // Signed out, the next request is refused right away.
    assert_eq!(ask(&app, "POST", "/api/market/signout", &maya, None).await.0, StatusCode::OK);
    assert_eq!(ask(&app, "GET", "/api/market/me", &maya, None).await.0, StatusCode::UNAUTHORIZED);
    drop(app);
    let _ = std::fs::remove_dir_all(&folder);
}
