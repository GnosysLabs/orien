//! An app that never heard its message arrived sends it again with the same
//! id. The server may have restarted in between: it is still posted once.

use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use orien_market::api::{App, COOKIE, router, sign_in_for_tests, store_for_tests};
use orien_market::store::Store;
use serde_json::{Value, json};
use tower::ServiceExt;

/// The server started on what `folder` holds, as after every deploy.
fn start(folder: &Path) -> Arc<App> {
    std::fs::create_dir_all(folder).unwrap();
    let app = App::new(
        Store::open(&folder.join("market.db")).unwrap(),
        orien_market::images::Folder::open(&folder.join("images")).unwrap(),
        "https://orien.network",
        true,
        orien_market::mail::Mailer::log_only(),
        orien_market::screen::Screener::off(),
        Arc::new(orien_market::wallets::Fake::default()),
        &"0".repeat(64),
    );
    Arc::new(app.unwrap())
}

fn folder(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("orien-send-once-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

async fn ask(app: &Arc<App>, method: &str, uri: &str, token: &str, body: Option<Value>) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .header("cookie", format!("{COOKIE}={token}"))
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap();
    let answer = router(app.clone()).oneshot(request).await.unwrap();
    let status = answer.status();
    let bytes = answer.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn gif() -> Value {
    json!({ "id": "1", "url": "https://static.klipy.com/a.gif", "preview": "https://static.klipy.com/b.gif", "width": 100, "height": 80 })
}

fn bodies(page: &Value) -> Vec<String> {
    page["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap_or_default().to_string()).collect()
}

#[tokio::test]
async fn a_message_sent_again_after_a_restart_is_posted_once() {
    let folder = folder("restart");
    let app = start(&folder);
    let maya = sign_in_for_tests(&app, "Maya");
    // One of the accounts for which the shop, its stickers and shouts are free.
    let cypher = sign_in_for_tests(&app, "cyph3r");
    store_for_tests(&app, |s| {
        let id = s.account_by_name("cyph3r").unwrap().unwrap();
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        s.pet_free(id, "adopt", 0, 0, at).unwrap();
    });
    let (status, made) = ask(&app, "POST", "/api/market/groups", &cypher, Some(json!({ "name": "Us", "members": ["Maya"] }))).await;
    assert!(status.is_success(), "{made}");
    let group = made["id"].as_i64().unwrap();
    let (_, post) = ask(&app, "POST", "/api/market/community/posts", &maya, Some(json!({ "body": "A post worth sharing with everyone" }))).await;
    let post = post["id"].as_i64().unwrap();

    let direct = "/api/market/users/maya/messages".to_string();
    let to_group = format!("/api/market/groups/{group}/messages");
    let room = "/api/market/room/messages".to_string();
    let sends = [
        (&direct, json!({ "body": "Our exchange has improved a lot", "client_id": "same-id-1" })),
        (&direct, json!({ "gif": gif(), "client_id": "direct-gif" })),
        (&direct, json!({ "sticker": "love", "client_id": "direct-sticker" })),
        // The same id elsewhere is another message.
        (&to_group, json!({ "body": "Our exchange has improved a lot", "client_id": "same-id-1" })),
        (&to_group, json!({ "sticker": "love", "client_id": "group-sticker" })),
        (&room, json!({ "body": "Our exchange has improved a lot", "client_id": "same-id-1" })),
        (&room, json!({ "sticker": "love", "client_id": "room-sticker" })),
        (&room, json!({ "body": "Look", "post": post, "client_id": "room-post" })),
        (&room, json!({ "body": "Hear this", "shout": true, "client_id": "room-shout" })),
    ];
    let mut first = Vec::new();
    for (path, body) in &sends {
        let (status, answer) = ask(&app, "POST", path, &cypher, Some(body.clone())).await;
        assert_eq!(status, StatusCode::OK, "{body}: {answer}");
        first.push(answer);
    }
    let conversation = first[0]["conversation"].as_i64().unwrap();
    let pages = [format!("/api/market/conversations/{conversation}"), to_group.replace("/messages", ""), room.clone()];
    let mut before = Vec::new();
    for page in &pages {
        let (status, read) = ask(&app, "GET", page, &cypher, None).await;
        assert_eq!(status, StatusCode::OK, "{page}: {read}");
        before.push(bodies(&read));
    }
    // A group starts with a line that it was made.
    assert_eq!(before.iter().map(Vec::len).collect::<Vec<_>>(), [3, 3, 4], "{before:?}");
    drop(app);

    // The server forgot every answer, but not what was sent.
    let app = start(&folder);
    for ((path, body), said) in sends.iter().zip(&first) {
        let (status, answer) = ask(&app, "POST", path, &cypher, Some(body.clone())).await;
        assert_eq!(status, StatusCode::OK, "{body}: {answer}");
        assert_eq!((&answer["id"], &answer["message"]["id"], &answer["conversation"]), (&said["id"], &said["message"]["id"], &said["conversation"]), "{body}");
        assert_eq!(answer["message"]["body"], said["message"]["body"]);
        assert_eq!(answer["shout"]["id"], said["shout"]["id"], "the same shout, paid for once");
    }
    for (page, before) in pages.iter().zip(&before) {
        assert_eq!(&bodies(&ask(&app, "GET", page, &cypher, None).await.1), before, "{page}");
    }

    // Someone else's message with that id, and the same words written again, are new.
    assert_eq!(ask(&app, "POST", &to_group, &maya, Some(json!({ "body": "Yes", "client_id": "same-id-1" }))).await.0, StatusCode::OK);
    assert_eq!(ask(&app, "POST", &direct, &cypher, Some(json!({ "body": "Our exchange has improved a lot", "client_id": "new-id-2" }))).await.0, StatusCode::OK);
    assert_eq!(bodies(&ask(&app, "GET", &pages[0], &cypher, None).await.1).len(), 4);
    assert_eq!(bodies(&ask(&app, "GET", &pages[1], &cypher, None).await.1).len(), 4);
    drop(app);
    let _ = std::fs::remove_dir_all(&folder);
}

#[tokio::test]
async fn a_message_and_its_id_are_saved_together_or_not_at_all() {
    let folder = folder("together");
    let app = start(&folder);
    sign_in_for_tests(&app, "Maya");
    let sam = sign_in_for_tests(&app, "Sam");
    let other = || rusqlite::Connection::open(folder.join("market.db")).unwrap();
    other().execute_batch("CREATE TRIGGER full BEFORE INSERT ON sent_ids BEGIN SELECT RAISE(ABORT, 'disk full'); END;").unwrap();
    let count = |table: &str| -> i64 { other().query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap() };
    let sends = [
        ("/api/market/users/maya/messages", json!({ "body": "Hi Maya", "client_id": "id-1" })),
        ("/api/market/room/messages", json!({ "body": "Hi all", "client_id": "id-2" })),
    ];
    for (path, body) in &sends {
        assert!(!ask(&app, "POST", path, &sam, Some(body.clone())).await.0.is_success());
    }
    assert_eq!((count("messages"), count("room_messages")), (0, 0), "nothing is left half sent");
    // Tried again once it can be saved, it goes.
    other().execute_batch("DROP TRIGGER full").unwrap();
    for (path, body) in &sends {
        assert_eq!(ask(&app, "POST", path, &sam, Some(body.clone())).await.0, StatusCode::OK);
    }
    assert_eq!((count("messages"), count("room_messages"), count("sent_ids")), (1, 1, 2));
    drop(app);
    let _ = std::fs::remove_dir_all(&folder);
}

#[tokio::test]
async fn a_payment_request_marked_paid_again_after_a_restart_is_marked_once() {
    let folder = folder("paid");
    let app = start(&folder);
    let maya = sign_in_for_tests(&app, "Maya");
    let sam = sign_in_for_tests(&app, "Sam");
    let listing = json!({ "title": "Logo design", "description": "Clean, simple logos.", "category": "design", "price": 200_000_000_000u64,
        "pay_to": "be5b7cc81cbe475fe002bee2597c30b0ae4f030434e93f12ade7f1a266c6258b" });
    let (_, listed) = ask(&app, "POST", "/api/market/listings", &maya, Some(listing)).await;
    let listing = listed["listing"]["id"].as_i64().unwrap();
    let (_, first) = ask(&app, "POST", &format!("/api/market/listings/{listing}/messages"), &sam, Some(json!({ "body": "I'll take it" }))).await;
    let chat = format!("/api/market/conversations/{}", first["conversation"].as_i64().unwrap());
    let (status, asked) = ask(&app, "POST", &format!("{chat}/request"), &maya, Some(json!({ "amount": 200_000_000_000u64 }))).await;
    assert_eq!(status, StatusCode::OK, "{asked}");
    let paid = json!({ "request": asked["message"]["id"], "client_id": "paid-2-14" });
    let (status, one) = ask(&app, "POST", &format!("{chat}/paid"), &sam, Some(paid.clone())).await;
    assert_eq!((status, one["message"]["kind"].as_str()), (StatusCode::OK, Some("paid")), "{one}");
    drop(app);
    let app = start(&folder);
    let (status, two) = ask(&app, "POST", &format!("{chat}/paid"), &sam, Some(paid)).await;
    assert_eq!((status, &two["message"]["id"]), (StatusCode::OK, &one["message"]["id"]));
    let (_, read) = ask(&app, "GET", &chat, &sam, None).await;
    assert_eq!(read["messages"].as_array().unwrap().iter().filter(|m| m["kind"] == "paid").count(), 1);
    drop(app);
    let _ = std::fs::remove_dir_all(&folder);
}
