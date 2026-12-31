//! The community feed and its leaderboard.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use orien_market::api::{App, COOKIE, router, sign_in_for_tests, sign_in_without_wallet_for_tests, store_for_tests};
use orien_market::community::{Miner, board, happenings, happenings_from};
use orien_market::explorer::Mined;
use orien_market::images::Folder;
use orien_market::mail::Mailer;
use orien_market::screen::Screener;
use orien_market::store::Store;
use orien_market::wallets::Fake;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use tower::ServiceExt;

const ORN: u64 = 1_000_000_000;

fn address(n: u8) -> String {
    format!("{:064x}", n)
}

/// Checkpoints 10 to 14: a and b mine every hour, c joins at 13, d once at
/// 11, e once at 13. Six-hour blocks: 10 and 11 in the first, 12 and 13 in
/// the second, 14 starts a third.
fn mined() -> Mined {
    let mut by_epoch = BTreeMap::new();
    by_epoch.insert(10, vec![(address(1), 600 * ORN), (address(2), 50 * ORN)]);
    by_epoch.insert(11, vec![(address(1), 300 * ORN), (address(2), 50 * ORN), (address(4), 5 * ORN)]);
    by_epoch.insert(12, vec![(address(1), 200 * ORN), (address(2), 50 * ORN)]);
    by_epoch.insert(13, vec![(address(1), 100 * ORN), (address(2), 50 * ORN), (address(3), 70 * ORN), (address(5), 1 * ORN)]);
    by_epoch.insert(14, vec![(address(1), 10 * ORN), (address(2), 50 * ORN)]);
    let midnight = 1_795_000_000 - (1_795_000_000 % 86_400);
    let hour = |h: u64| midnight + h * 3600;
    let times = BTreeMap::from([(10, hour(0)), (11, hour(1)), (12, hour(6)), (13, hour(7)), (14, hour(12))]);
    Mined { since: 10, upto: 14, by_epoch, times, stakes: None }
}

#[test]
fn the_board_ranks_verified_miners_by_what_they_mined_with_their_streaks() {
    // Alice (account 7) verified addresses 1 and 4; Bob (8) address 2.
    let owners = HashMap::from([(address(1), 7), (address(4), 7), (address(2), 8)]);
    let names = HashMap::from([(7, ("Alice".to_string(), None)), (8, ("Bob".to_string(), None))]);
    let board = board(&mined(), &owners, &names);
    assert_eq!(board.epoch, 14);
    assert_eq!(board.miners[0].name.as_deref(), Some("Alice"));
    assert_eq!(board.miners[0].mined, (1_215 * ORN).to_string(), "both her wallets count");
    assert_eq!(board.miners[0].streak, 5);
    assert_eq!(board.miners[1].name.as_deref(), Some("Bob"));
    // Addresses nobody verified are not ranked.
    assert_eq!(board.miners.len(), 2);
    assert_eq!(board.accounts[&7].rank, 1);
}

#[test]
fn the_network_posts_records_new_miners_and_milestones() {
    let owners = HashMap::from([(address(1), 7), (address(3), 9)]);
    // Nothing to compare the first hour with.
    assert!(happenings(&mined(), &owners, 10).is_empty());
    let said = happenings(&mined(), &owners, 13);
    let kinds: Vec<&str> = said.iter().map(|(kind, _, _)| kind.as_str()).collect();
    // Four addresses paid, beating three: a record.
    assert!(kinds.contains(&"record"));
    // Newcomers are welcomed once their six-hour block ends: Carol (9) and
    // address 5 joined in the block of 12 and 13, so 14 posts the welcome,
    // Carol first. Nobody is welcomed for the block the records begin in.
    assert!(!kinds.contains(&"welcome"));
    let at_14 = happenings(&mined(), &owners, 14);
    let welcome = at_14.iter().find(|(kind, _, _)| kind == "welcome").expect("a welcome at 14");
    assert_eq!(welcome.1, Some(9));
    assert_eq!((welcome.2["count"].as_u64(), welcome.2["from"].as_u64(), welcome.2["to"].as_u64()), (Some(2), Some(12), Some(13)));
    assert_eq!(welcome.2["miners"][0]["account"], 9);
    assert_eq!(welcome.2["miners"][1]["address"], address(5));
    assert!(!happenings(&mined(), &owners, 12).iter().any(|(kind, _, _)| kind == "welcome"), "the first block has no welcome");
    // Alice passed 1,000 ORN at 12 (600+300+200), not at 13; at 13 Carol mined her first ORN.
    assert!(said.iter().any(|(kind, subject, data)| kind == "milestone" && *subject == Some(9) && data["orn"] == 1));
    assert!(!said.iter().any(|(kind, subject, _)| kind == "milestone" && *subject == Some(7)));
    let at_12 = happenings(&mined(), &owners, 12);
    assert!(at_12.iter().any(|(kind, subject, data)| kind == "milestone" && *subject == Some(7) && data["orn"] == 1000));
    let _ = Miner::Account(7);
}

fn market() -> Arc<App> {
    let mut random = [0u8; 8];
    getrandom::fill(&mut random).unwrap();
    let folder = Folder::open(&std::env::temp_dir().join(format!("orien-community-test-{}", hex::encode(random)))).unwrap();
    let app = App::new(
        Store::in_memory().unwrap(),
        folder,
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

async fn ask(app: &Arc<App>, method: &str, path: &str, cookie: Option<&str>, body: Option<Value>) -> (StatusCode, Value) {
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
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test]
async fn verified_accounts_post_reply_and_react_and_screening_holds() {
    let app = market();
    let alice = sign_in_for_tests(&app, "Alice");
    let nobody = sign_in_without_wallet_for_tests(&app, "Nobody");

    // Signed out, or without a verified wallet: no posting.
    assert_eq!(ask(&app, "POST", "/api/market/community/posts", None, Some(json!({ "body": "hi" }))).await.0, StatusCode::UNAUTHORIZED);
    let (status, body) = ask(&app, "POST", "/api/market/community/posts", Some(&nobody), Some(json!({ "body": "hi" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    // Screening turns away what it should.
    let (status, _) = ask(&app, "POST", "/api/market/community/posts", Some(&alice), Some(json!({ "body": "a scam" }))).await;
    assert_ne!(status, StatusCode::OK);
    // Too long.
    let long = "x".repeat(501);
    assert_eq!(ask(&app, "POST", "/api/market/community/posts", Some(&alice), Some(json!({ "body": long }))).await.0, StatusCode::BAD_REQUEST);

    let (status, posted) = ask(&app, "POST", "/api/market/community/posts", Some(&alice), Some(json!({ "body": "First block-free hour!" }))).await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    let id = posted["id"].as_i64().unwrap();
    let (_, reply) = ask(&app, "POST", "/api/market/community/posts", Some(&alice), Some(json!({ "body": "and a reply", "parent": id }))).await;
    // No replies to replies.
    let (status, _) =
        ask(&app, "POST", "/api/market/community/posts", Some(&alice), Some(json!({ "body": "deeper", "parent": reply["id"] }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Anyone signed in reacts; again takes it back.
    let path = format!("/api/market/community/posts/{id}/react");
    assert_eq!(ask(&app, "POST", &path, Some(&nobody), Some(json!({ "emoji": "🔥" }))).await.1["on"], true);
    assert_eq!(ask(&app, "POST", &path, Some(&alice), Some(json!({ "emoji": "🔥" }))).await.1["on"], true);
    assert_eq!(ask(&app, "POST", &path, Some(&alice), Some(json!({ "emoji": "hi" }))).await.0, StatusCode::BAD_REQUEST);

    let (_, feed) = ask(&app, "GET", "/api/market/community/feed", Some(&nobody), None).await;
    let posts = feed["posts"].as_array().unwrap();
    assert_eq!(posts.len(), 1, "replies stay under their post");
    assert_eq!(posts[0]["author"]["name"], "Alice");
    assert_eq!(posts[0]["replies"], 1);
    assert_eq!(posts[0]["reactions"][0]["count"], 2);
    assert_eq!(posts[0]["reactions"][0]["me"], true);
    let (_, replies) = ask(&app, "GET", &format!("/api/market/community/posts/{id}"), None, None).await;
    assert_eq!(replies["replies"][0]["body"], "and a reply");

    assert_eq!(ask(&app, "POST", &path, Some(&nobody), Some(json!({ "emoji": "🔥" }))).await.1["on"], false);

    // Reported, then taken down: it leaves the feed.
    let (status, _) =
        ask(&app, "POST", "/api/market/reports", Some(&nobody), Some(json!({ "kind": "post", "id": id, "reason": "rude" }))).await;
    assert_eq!(status, StatusCode::OK);
    assert!(store_for_tests(&app, |s| s.remove_post(id).unwrap()));
    let (_, feed) = ask(&app, "GET", "/api/market/community/feed", None, None).await;
    assert!(feed["posts"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn for_you_starts_with_what_the_reader_has_not_seen() {
    let app = market();
    let alice = sign_in_for_tests(&app, "Alice");
    let bob = sign_in_for_tests(&app, "Bob");
    let reader = sign_in_without_wallet_for_tests(&app, "Reader");
    let mut posts = Vec::new();
    for (who, words) in [(&alice, "First"), (&bob, "Second")] {
        let (status, posted) = ask(&app, "POST", "/api/market/community/posts", Some(who), Some(json!({ "body": words }))).await;
        assert_eq!(status, StatusCode::OK, "{posted}");
        posts.push(posted["id"].as_i64().unwrap());
    }
    // Signed in only.
    assert_eq!(ask(&app, "POST", "/api/market/community/seen", None, Some(json!({ "posts": posts }))).await.0, StatusCode::UNAUTHORIZED);
    // Two readers, each with the other post seen: it comes second, in any mix.
    let other = sign_in_without_wallet_for_tests(&app, "Other");
    for (who, seen) in [(&reader, posts[0]), (&other, posts[1])] {
        let (status, _) = ask(&app, "POST", "/api/market/community/seen", Some(who), Some(json!({ "posts": [seen] }))).await;
        assert_eq!(status, StatusCode::OK);
        for mix in 0..10 {
            let (_, feed) = ask(&app, "GET", &format!("/api/market/community/feed?only=foryou&mix={mix}"), Some(who), None).await;
            assert!(feed["at"].as_u64().is_some());
            assert_eq!(feed["posts"][1]["id"], seen, "{mix}");
        }
    }
}

#[tokio::test]
async fn the_networks_story_is_backfilled_and_dated_at_its_checkpoints() {
    let app = market();
    let alice = sign_in_for_tests(&app, "Alice");
    // Alice posts first, now; then the network's story since the records began is filled in.
    ask(&app, "POST", "/api/market/community/posts", Some(&alice), Some(json!({ "body": "hello" }))).await;
    sign_in_for_tests(&app, "Carol");
    let (alice_id, carol_id) = store_for_tests(&app, |s| (s.account_id_for_tests("Alice"), s.account_id_for_tests("Carol")));
    let owners = HashMap::from([(address(1), alice_id), (address(3), carol_id)]);
    store_for_tests(&app, |s| s.tell(&mined(), &happenings_from(&mined(), &owners, 11)).unwrap());
    let (_, feed) = ask(&app, "GET", "/api/market/community/feed", None, None).await;
    let posts = feed["posts"].as_array().unwrap();
    // Newest first by time: Alice's post today, then the news in checkpoint order.
    assert_eq!(posts[0]["body"], "hello");
    let record = posts.iter().find(|p| p["kind"] == "record" && p["data"]["epoch"] == 13).expect("the record at 13");
    let midnight = 1_795_000_000 - (1_795_000_000 % 86_400);
    assert_eq!(record["created"], midnight + 7 * 3600, "dated when checkpoint 13 was made");
    assert!(posts.iter().any(|p| p["kind"] == "milestone" && p["data"]["epoch"] == 12));
    // Faces are named at read time.
    let welcome = posts.iter().find(|p| p["kind"] == "welcome").expect("a welcome");
    assert_eq!(welcome["data"]["miners"][0]["name"], "Carol");
    // Only the network, only people.
    let (_, network) = ask(&app, "GET", "/api/market/community/feed?only=network", None, None).await;
    assert!(network["posts"].as_array().unwrap().iter().all(|p| p["kind"] != "post"));
    let (_, people) = ask(&app, "GET", "/api/market/community/feed?only=people", None, None).await;
    assert_eq!(people["posts"].as_array().unwrap().len(), 1);
    // About one person: their own posts, and the network's posts that name them.
    let (_, about) = ask(&app, "GET", "/api/market/community/feed?about=Alice", None, None).await;
    let about = about["posts"].as_array().unwrap();
    assert!(about.iter().any(|p| p["body"] == "hello"));
    assert!(about.iter().any(|p| p["kind"] == "milestone" && p["subject"]["name"] == "Alice"));
    assert!(about.iter().all(|p| p["kind"] != "welcome"), "Alice was mining before the records began");
    let (_, about) = ask(&app, "GET", "/api/market/community/feed?about=Carol", None, None).await;
    let about = about["posts"].as_array().unwrap();
    assert!(about.iter().any(|p| p["kind"] == "welcome"), "Carol's face is in a welcome");
    assert!(about.iter().all(|p| p["body"] != "hello"));
    assert_eq!(ask(&app, "GET", "/api/market/community/feed?about=Nobody", None, None).await.0, StatusCode::NOT_FOUND);
    // Members are found by part of their name, the closest first.
    let (_, found) = ask(&app, "GET", "/api/market/community/members?q=aro", None, None).await;
    assert_eq!(found["members"][0]["name"], "Carol");
    let (_, found) = ask(&app, "GET", "/api/market/community/members?q=a", None, None).await;
    let offered: Vec<&str> = found["members"].as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap()).collect();
    assert_eq!(offered, ["Alice"], "one letter offers those who posted lately, not everyone");
    let (_, found) = ask(&app, "GET", "/api/market/community/members?q=", None, None).await;
    assert_eq!(found["members"][0]["name"], "Alice", "nor does a bare @ need any");
    let (_, found) = ask(&app, "GET", "/api/market/community/search?q=a", None, None).await;
    assert!(found["people"].as_array().unwrap().is_empty(), "a search needs two letters at least");
    // Told once, nothing is told twice.
    let before = network["posts"].as_array().unwrap().len();
    store_for_tests(&app, |s| s.tell(&mined(), &happenings_from(&mined(), &owners, 11)).unwrap());
    let (_, again) = ask(&app, "GET", "/api/market/community/feed?only=network", None, None).await;
    assert_eq!(again["posts"].as_array().unwrap().len(), before);
}

#[tokio::test]
async fn past_days_top_miners_are_filled_in_once_the_rule_knows_them() {
    let app = market();
    sign_in_for_tests(&app, "Alice");
    let alice_id = store_for_tests(&app, |s| s.account_id_for_tests("Alice"));
    let mut by_epoch = BTreeMap::new();
    for e in 10..=34u64 {
        by_epoch.insert(e, vec![(address(1), 10 * ORN), (address(2), 1 * ORN)]);
    }
    let base = 1_795_000_000 - (1_795_000_000 % 86_400);
    let times: BTreeMap<u64, u64> = (10..=34).map(|e| (e, base + (e - 10) * 3600 + 4 * 3600)).collect();
    let closed_the_day = times[&30];
    let mined = Mined { since: 10, upto: 34, by_epoch, times, stakes: None };
    // Told with nobody verified: no top miner of the day, since only members count.
    store_for_tests(&app, |s| s.tell(&mined, &happenings_from(&mined, &HashMap::new(), 11)).unwrap());
    let (_, feed) = ask(&app, "GET", "/api/market/community/feed?only=network", None, None).await;
    assert!(feed["posts"].as_array().unwrap().iter().all(|p| p["kind"] != "top_day"));
    // Alice verifies address 1 later: the day is filled in, dated at the
    // checkpoint that closed it, with her milestones and streak, each where
    // it happened. Once: told again, nothing is added.
    let owners = HashMap::from([(address(1), alice_id)]);
    assert_eq!(store_for_tests(&app, |s| s.tell_late(&mined, &happenings_from(&mined, &owners, 11)).unwrap()), 4);
    assert_eq!(store_for_tests(&app, |s| s.tell_late(&mined, &happenings_from(&mined, &owners, 11)).unwrap()), 0);
    let (_, feed) = ask(&app, "GET", "/api/market/community/feed?only=network", None, None).await;
    let posts = feed["posts"].as_array().unwrap();
    let tops: Vec<&Value> = posts.iter().filter(|p| p["kind"] == "top_day").collect();
    assert_eq!(tops.len(), 1);
    assert_eq!(tops[0]["created"], closed_the_day);
    assert_eq!(tops[0]["subject"]["name"], "Alice");
    let hers = |kind: &str| -> Vec<(Value, Value)> {
        posts
            .iter()
            .filter(|p| p["kind"] == kind && p["subject"]["name"] == "Alice")
            .map(|p| (p["data"]["epoch"].clone(), p["created"].clone()))
            .collect()
    };
    let mut milestones = hers("milestone");
    milestones.sort_by_key(|(e, _)| e.as_u64());
    assert_eq!(milestones, vec![(json!(19), json!(times_at(&mined, 19))), (json!(34), json!(times_at(&mined, 34)))], "100 and 250 ORN");
    assert_eq!(hers("streak"), vec![(json!(33), json!(times_at(&mined, 33)))], "24 hours in a row");
}

fn times_at(mined: &Mined, epoch: u64) -> u64 {
    mined.times[&epoch]
}

#[tokio::test]
async fn a_welcome_card_shows_who_verified_its_wallet_since() {
    let app = market();
    sign_in_for_tests(&app, "Cara");
    let cara = store_for_tests(&app, |s| s.account_id_for_tests("Cara"));
    // Told while nobody had verified address 3: its face is just the address.
    store_for_tests(&app, |s| s.tell(&mined(), &happenings_from(&mined(), &HashMap::new(), 11)).unwrap());
    let face = |feed: &Value| {
        let welcome = feed["posts"].as_array().unwrap().iter().find(|p| p["kind"] == "welcome").expect("a welcome card").clone();
        welcome["data"]["miners"].as_array().unwrap().iter().find(|m| m["address"] == address(3)).expect("c on it").clone()
    };
    let (_, feed) = ask(&app, "GET", "/api/market/community/feed?only=network", None, None).await;
    assert!(face(&feed)["name"].is_null());
    store_for_tests(&app, |s| s.verified_wallet_for_tests(cara, &address(3)).unwrap());
    let (_, feed) = ask(&app, "GET", "/api/market/community/feed?only=network", None, None).await;
    assert_eq!(face(&feed)["name"], "Cara");
}

#[test]
fn streaks_and_the_days_top_miner_are_posted() {
    // Alice mines every hour from 10 to 34: a 24-hour streak at 33 (10..=33).
    let mut by_epoch = BTreeMap::new();
    for e in 10..=34u64 {
        by_epoch.insert(e, vec![(address(1), 10 * ORN), (address(2), 1 * ORN)]);
    }
    // Checkpoints at 23:00 and 00:00 across a day boundary: 12 → day n, 13 → day n+1 ... make 20 the first of a new day.
    let base = 1_795_000_000 - (1_795_000_000 % 86_400) + 20 * 3600 - 20 * 3600; // midnight
    let times = (10..=34).map(|e| (e, base + (e - 10) * 3600 + 4 * 3600)).collect(); // epoch 30 is the first past midnight
    let mined = Mined { since: 10, upto: 34, by_epoch, times, stakes: None };
    let owners = HashMap::from([(address(1), 7)]);
    let at_33 = happenings(&mined, &owners, 33);
    assert!(at_33.iter().any(|(kind, subject, data)| kind == "streak" && *subject == Some(7) && data["hours"] == 24), "{at_33:?}");
    assert!(!happenings(&mined, &owners, 32).iter().any(|(kind, _, _)| kind == "streak"));
    // Epoch 30 starts a new day: yesterday's top miner is posted then, and only then.
    let at_30 = happenings(&mined, &owners, 30);
    let top = at_30.iter().find(|(kind, _, _)| kind == "top_day").expect("a top miner for the day before");
    assert_eq!(top.1, Some(7));
    assert_eq!(top.2["miner"]["account"], 7);
    assert_eq!(top.2["hours"], 20);
    assert!(!happenings(&mined, &owners, 31).iter().any(|(kind, _, _)| kind == "top_day"));
    // Only members count for the day's top miner, however much an address mined;
    // with no member paid that day, nothing is posted.
    let bob_only = HashMap::from([(address(2), 8)]);
    let top = happenings(&mined, &bob_only, 30).into_iter().find(|(kind, _, _)| kind == "top_day").unwrap();
    assert_eq!(top.1, Some(8));
    assert_eq!(top.2["miners"], 2, "the day's totals still count everyone");
    assert!(!happenings(&mined, &HashMap::new(), 30).iter().any(|(kind, _, _)| kind == "top_day"));
}

#[tokio::test]
async fn a_block_makes_two_people_nobody_to_each_other() {
    let app = market();
    let maya = sign_in_for_tests(&app, "Maya");
    let sam = sign_in_for_tests(&app, "Sam");
    let maya_id = store_for_tests(&app, |s| s.account_id_for_tests("Maya"));
    let sam_id = store_for_tests(&app, |s| s.account_id_for_tests("Sam"));
    let (status, _) = ask(&app, "POST", "/api/market/community/posts", Some(&maya), Some(json!({ "body": "Hello, miners" }))).await;
    assert_eq!(status, StatusCode::OK);
    let listing = json!({ "title": "Logo design", "description": "Clean logos.", "category": "design", "price": ORN, "unit": "" });
    let (_, posted) = ask(&app, "POST", "/api/market/listings", Some(&maya), Some(listing)).await;
    let listing = posted["listing"]["id"].as_i64().unwrap();
    let (_, me) = ask(&app, "GET", "/api/market/me/wallet", Some(&maya), None).await;
    let wallet = me["wallet"].as_str().unwrap().to_string();

    // Everything Sam can see of Maya before.
    let sees = |sam: String, wallet: String| {
        let app = app.clone();
        async move {
            let ok = |s: StatusCode| s == StatusCode::OK;
            let profile = ok(ask(&app, "GET", "/api/market/users/maya", Some(&sam), None).await.0);
            let by_id = ok(ask(&app, "GET", &format!("/api/market/profiles/{maya_id}"), Some(&sam), None).await.0);
            let (_, feed) = ask(&app, "GET", "/api/market/community/feed", Some(&sam), None).await;
            let post = feed["posts"].as_array().unwrap().iter().any(|p| p["author"]["name"] == "Maya");
            let (_, members) = ask(&app, "GET", "/api/market/community/members?q=may", Some(&sam), None).await;
            let member = !members["members"].as_array().unwrap().is_empty();
            let (_, payees) = ask(&app, "GET", "/api/market/profiles?q=may", Some(&sam), None).await;
            let payee = !payees["profiles"].as_array().unwrap().is_empty();
            let (_, lookup) = ask(&app, "POST", "/api/market/wallets/lookup", Some(&sam), Some(json!({ "addresses": [wallet] }))).await;
            let looked_up = !lookup["profiles"].as_object().unwrap().is_empty();
            let one = ok(ask(&app, "GET", &format!("/api/market/listings/{listing}"), Some(&sam), None).await.0);
            let (_, browse) = ask(&app, "GET", "/api/market/listings", Some(&sam), None).await;
            let listed = !browse["listings"].as_array().unwrap().is_empty();
            [profile, by_id, post, member, payee, looked_up, one, listed]
        }
    };
    assert_eq!(sees(sam.clone(), wallet.clone()).await, [true; 8]);

    // Maya blocks Sam: to him, she is gone everywhere.
    let (status, _) = ask(&app, "POST", &format!("/api/market/accounts/{sam_id}/block"), Some(&maya), Some(json!({ "block": true }))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(sees(sam.clone(), wallet.clone()).await, [false; 8]);
    let (status, _) = ask(&app, "GET", "/api/market/community/feed?about=Maya", Some(&sam), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Everyone else still sees her, signed out included.
    assert_eq!(ask(&app, "GET", "/api/market/users/maya", None, None).await.0, StatusCode::OK);
    let eve = sign_in_for_tests(&app, "Eve");
    assert_eq!(sees(eve, wallet.clone()).await, [true; 8]);

    // Both ways: Maya no longer sees Sam either, and he is on her list.
    assert_eq!(ask(&app, "GET", "/api/market/users/sam", Some(&maya), None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(ask(&app, "GET", &format!("/api/market/profiles/{sam_id}"), Some(&maya), None).await.0, StatusCode::NOT_FOUND);
    let (_, members) = ask(&app, "GET", "/api/market/community/members?q=sam", Some(&maya), None).await;
    assert!(members["members"].as_array().unwrap().is_empty());
    let (_, payees) = ask(&app, "GET", "/api/market/profiles?q=sam", Some(&maya), None).await;
    assert!(payees["profiles"].as_array().unwrap().is_empty());
    let (_, list) = ask(&app, "GET", "/api/market/me/blocked", Some(&maya), None).await;
    let list = list["blocked"].as_array().unwrap().clone();
    assert_eq!((list.len(), list[0]["id"].as_i64(), list[0]["name"].as_str()), (1, Some(sam_id), Some("Sam")));
    assert!(list[0]["blocked_at"].as_u64().unwrap() > 0 && list[0]["picture"].is_null());
    let (_, his) = ask(&app, "GET", "/api/market/me/blocked", Some(&sam), None).await;
    assert!(his["blocked"].as_array().unwrap().is_empty(), "only the blocker's list");
    assert_eq!(ask(&app, "GET", "/api/market/me/blocked", None, None).await.0, StatusCode::UNAUTHORIZED);

    // Unblocked, each is back for the other.
    ask(&app, "POST", &format!("/api/market/accounts/{sam_id}/block"), Some(&maya), Some(json!({ "block": false }))).await;
    assert_eq!(sees(sam, wallet).await, [true; 8]);
    assert_eq!(ask(&app, "GET", "/api/market/users/sam", Some(&maya), None).await.0, StatusCode::OK);
    let (_, list) = ask(&app, "GET", "/api/market/me/blocked", Some(&maya), None).await;
    assert!(list["blocked"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn the_network_posts_orn_mined_new_validators_and_swaps_to_apps_that_know_them() {
    use orien_market::community::next_supply_mark;
    let app = market();
    let at = 1_795_000_000;
    // ORN mined: the first look notes where things stand, then each round
    // number passed is posted once.
    assert_eq!((next_supply_mark(424_238), next_supply_mark(900_000), next_supply_mark(1_000_000)), (500_000, 1_000_000, 2_000_000));
    assert!(!store_for_tests(&app, |s| s.tell_supply(424_238, 100_000_000, at).unwrap()), "nothing on the first look");
    assert!(!store_for_tests(&app, |s| s.tell_supply(499_999, 100_000_000, at).unwrap()));
    assert!(store_for_tests(&app, |s| s.tell_supply(500_100, 100_000_000, at).unwrap()), "500,000 passed");
    assert!(!store_for_tests(&app, |s| s.tell_supply(500_200, 100_000_000, at).unwrap()), "once");
    // Validators: the ones there are noted; a new one is posted once.
    let four: Vec<(String, usize)> = (0..4).map(|i| (format!("{i:064x}"), i)).collect();
    assert_eq!(store_for_tests(&app, |s| s.tell_validators(&four, at).unwrap()), 0);
    let mut five = four.clone();
    five.push((format!("{:064x}", 9), 4));
    assert_eq!(store_for_tests(&app, |s| s.tell_validators(&five, at).unwrap()), 1);
    assert_eq!(store_for_tests(&app, |s| s.tell_validators(&five, at).unwrap()), 0);
    // A swap, posted when it's priced: no names.
    sign_in_for_tests(&app, "Maya");
    sign_in_for_tests(&app, "Sam");
    let (maya, sam) = (store_for_tests(&app, |s| s.account_id_for_tests("Maya")), store_for_tests(&app, |s| s.account_id_for_tests("Sam")));
    let id = store_for_tests(&app, |s| s.swap_done_for_tests(maya, sam, 500_000_000_000, "sol", 500_000_000));
    store_for_tests(&app, |s| s.price_swap(id, 36.5).unwrap());
    store_for_tests(&app, |s| s.price_swap(id, 99.0).unwrap());

    // Apps that don't ask for them never see them; those that ask do.
    let (_, old) = ask(&app, "GET", "/api/market/community/feed?only=network", None, None).await;
    assert!(old["posts"].as_array().unwrap().is_empty(), "{old}");
    let (_, new) = ask(&app, "GET", "/api/market/community/feed?only=network&kinds=swap,supply,validator", None, None).await;
    let posts = new["posts"].as_array().unwrap();
    let kinds: Vec<&str> = posts.iter().map(|p| p["kind"].as_str().unwrap()).collect();
    // Finished swaps are no longer posted: they crowded out everything else.
    assert_eq!(kinds.iter().filter(|k| **k == "swap").count(), 0, "no swap posts: {kinds:?}");
    assert!(kinds.contains(&"supply") && kinds.contains(&"validator"));
    let supply = posts.iter().find(|p| p["kind"] == "supply").unwrap();
    assert_eq!((supply["data"]["orn"].as_u64(), supply["data"]["share"].as_f64()), (Some(500_000), Some(0.5)));
    let validator = posts.iter().find(|p| p["kind"] == "validator").unwrap();
    assert_eq!((validator["data"]["seat"].as_u64(), validator["data"]["seats"].as_u64()), (Some(5), Some(5)));
    let (_, some) = ask(&app, "GET", "/api/market/community/feed?only=network&kinds=validator", None, None).await;
    assert!(some["posts"].as_array().unwrap().iter().all(|p| p["kind"] == "validator"), "only the kinds asked for");
}

#[tokio::test]
async fn tips_are_counted_once_the_network_shows_them_and_only_the_author_hears_who() {
    let payments = Arc::new(Fake::default());
    let mut random = [0u8; 8];
    getrandom::fill(&mut random).unwrap();
    let folder = Folder::open(&std::env::temp_dir().join(format!("orien-community-test-{}", hex::encode(random)))).unwrap();
    let app = Arc::new(
        App::new(Store::in_memory().unwrap(), folder, "https://orien.network", true, Mailer::log_only(), Screener::refusing_for_tests("scam"), payments.clone(), "0000000000000000000000000000000000000000000000000000000000000abc")
            .unwrap(),
    );
    let alice = sign_in_for_tests(&app, "Alice");
    let sam = sign_in_for_tests(&app, "Sam");
    let (_, posted) = ask(&app, "POST", "/api/market/community/posts", Some(&alice), Some(json!({ "body": "Hello, miners" }))).await;
    let post = posted["id"].as_i64().unwrap_or_else(|| posted["post"]["id"].as_i64().unwrap());
    let alice_id = store_for_tests(&app, |s| s.account_id_for_tests("Alice"));
    let sam_id = store_for_tests(&app, |s| s.account_id_for_tests("Sam"));
    let wallet_of = |id: i64| store_for_tests(&app, |s| s.verified_wallets(id).unwrap()[0].address.clone());
    let (alices, sams) = (wallet_of(alice_id), wallet_of(sam_id));
    let account = |hex: &str| hex.parse::<orien_ledger::AccountId>().unwrap();

    // The post says where a tip goes, and has none yet.
    let (_, feed) = ask(&app, "GET", "/api/market/community/feed", None, None).await;
    let shown = feed["posts"].as_array().unwrap().iter().find(|p| p["id"] == post).unwrap().clone();
    assert_eq!(shown["author"]["tip_to"], alices);
    assert_eq!(shown["tips"], json!({ "count": 0, "orn": 0 }));

    let path = format!("/api/market/community/posts/{post}/tips");
    let tip = json!({ "from": sams, "seq": 7 });
    assert_eq!(ask(&app, "POST", &path, None, Some(tip.clone())).await.0, StatusCode::UNAUTHORIZED);
    let (status, body) = ask(&app, "POST", &path, Some(&sam), Some(tip.clone())).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "not on the network yet: {body}");
    // Paid to someone else: not a tip for her.
    payments.orders.lock().unwrap().push((account(&"ee".repeat(32)), account(&sams), 7, 5 * ORN));
    assert_eq!(ask(&app, "POST", &path, Some(&sam), Some(tip.clone())).await.0, StatusCode::BAD_REQUEST);
    // Paid to her verified wallet: counted, once.
    payments.orders.lock().unwrap().push((account(&alices), account(&sams), 8, 5 * ORN));
    let tip = json!({ "from": sams, "seq": 8 });
    let (status, totals) = ask(&app, "POST", &path, Some(&sam), Some(tip.clone())).await;
    assert_eq!((status, totals.clone()), (StatusCode::OK, json!({ "count": 1, "orn": 5 * ORN })));
    let (status, again) = ask(&app, "POST", &path, Some(&sam), Some(tip)).await;
    assert_eq!((status, again), (StatusCode::OK, totals), "the same payment counts once");
    assert_eq!(ask(&app, "POST", &path, Some(&alice), Some(json!({ "from": alices, "seq": 1 }))).await.0, StatusCode::BAD_REQUEST, "not your own");

    // Everyone sees the totals; only Alice hears who.
    let (_, feed) = ask(&app, "GET", "/api/market/community/feed", None, None).await;
    let shown = feed["posts"].as_array().unwrap().iter().find(|p| p["id"] == post).unwrap().clone();
    assert_eq!(shown["tips"], json!({ "count": 1, "orn": 5 * ORN }));
    let (_, notices) = ask(&app, "GET", "/api/market/notices", Some(&alice), None).await;
    let line = notices["notices"].as_array().unwrap().iter().find(|l| l["kind"] == "tip").expect("a tip line").clone();
    assert_eq!((line["name"].as_str(), line["orn"].as_u64(), line["post"].as_i64()), (Some("Sam"), Some(5 * ORN), Some(post)));
    let (_, theirs) = ask(&app, "GET", "/api/market/notices", Some(&sam), None).await;
    assert!(theirs["notices"].as_array().unwrap().iter().all(|l| l["kind"] != "tip"));
}

/// Sends raw bytes, as a photo upload does.
async fn upload(app: &Arc<App>, path: &str, cookie: &str, bytes: Vec<u8>) -> (StatusCode, Value) {
    let request = Request::builder().method("POST").uri(path).header(header::COOKIE, format!("{COOKIE}={cookie}")).body(Body::from(bytes)).unwrap();
    let response = router(app.clone()).oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test]
async fn an_uploaded_gif_keeps_moving_and_is_served_as_a_gif() {
    let app = market();
    let alice = sign_in_for_tests(&app, "Alice");
    let mut gif = Vec::new();
    {
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut gif);
        for i in 0..4u8 {
            let pixels = image::RgbaImage::from_pixel(1000, 500, image::Rgba([i * 60, 90, 30, 255]));
            encoder.encode_frame(image::Frame::from_parts(pixels, 0, 0, image::Delay::from_numer_denom_ms(80, 1))).unwrap();
        }
    }
    let (status, photo) = upload(&app, "/api/market/community/pictures", &alice, gif).await;
    assert_eq!(status, StatusCode::OK, "{photo}");
    assert!(photo["name"].as_str().unwrap().ends_with(".gif"));
    assert_eq!((photo["width"].as_u64(), photo["height"].as_u64()), (Some(800), Some(400)));
}

#[tokio::test]
async fn posts_carry_photos_or_a_poll() {
    let app = market();
    let alice = sign_in_for_tests(&app, "Alice");
    let sam = sign_in_for_tests(&app, "Sam");
    let mut png = Vec::new();
    image::DynamicImage::new_rgb8(3000, 1500).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();

    // Photos: uploaded, then put on a post, kept whole and at most 2000 across.
    let (status, photo) = upload(&app, "/api/market/community/pictures", &alice, png.clone()).await;
    assert_eq!(status, StatusCode::OK, "{photo}");
    assert_eq!((photo["width"].as_u64(), photo["height"].as_u64()), (Some(2000), Some(1000)));
    let name = photo["name"].as_str().unwrap().to_string();
    assert_eq!(upload(&app, "/api/market/community/pictures", &alice, b"not a picture".to_vec()).await.0, StatusCode::BAD_REQUEST);
    let (status, _) = ask(&app, "POST", "/api/market/community/posts", Some(&sam), Some(json!({ "body": "", "pictures": [name] }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "someone else's photo");
    let (status, posted) = ask(&app, "POST", "/api/market/community/posts", Some(&alice), Some(json!({ "body": "", "pictures": [name] }))).await;
    assert_eq!(status, StatusCode::OK, "words are optional with a photo: {posted}");
    let photo_post = posted["id"].as_i64().unwrap();
    let (status, _) = ask(&app, "POST", "/api/market/community/posts", Some(&alice), Some(json!({ "body": "again", "pictures": [name] }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "a photo goes on one post");

    // Polls: 2 to 4 short choices, a day, three days or a week.
    let poll = |options: Value, hours: u64| json!({ "body": "Best mining hour?", "poll": { "options": options, "hours": hours } });
    for bad in [poll(json!(["One"]), 24), poll(json!(["A", "B", "C", "D", "E"]), 24), poll(json!(["A", "B"]), 12), poll(json!(["A", "this choice is far too long to fit"]), 24)] {
        assert_eq!(ask(&app, "POST", "/api/market/community/posts", Some(&alice), Some(bad)).await.0, StatusCode::BAD_REQUEST);
    }
    let (status, posted) = ask(&app, "POST", "/api/market/community/posts", Some(&alice), Some(poll(json!(["Morning", "Night"]), 72))).await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    let poll_post = posted["id"].as_i64().unwrap();

    let find = |feed: &Value, id: i64| feed["posts"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap().clone();
    let (_, feed) = ask(&app, "GET", "/api/market/community/feed", Some(&sam), None).await;
    assert_eq!(find(&feed, photo_post)["pictures"], json!([{ "name": name, "width": 2000, "height": 1000 }]));
    let shown = find(&feed, poll_post)["poll"].clone();
    assert_eq!((shown["total"].as_i64(), shown["closed"].as_bool(), shown["voted"].clone()), (Some(0), Some(false), Value::Null));
    assert!(shown["options"][0]["votes"].is_null(), "hidden until you vote");
    assert!(shown["ends"].as_i64().unwrap() > 0);

    // Voting: once, final; then the counts show.
    let vote = format!("/api/market/community/posts/{poll_post}/vote");
    assert_eq!(ask(&app, "POST", &vote, Some(&sam), Some(json!({ "option": 5 }))).await.0, StatusCode::BAD_REQUEST);
    let (status, after) = ask(&app, "POST", &vote, Some(&sam), Some(json!({ "option": 1 }))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!((after["voted"].as_i64(), after["total"].as_i64(), after["options"][1]["votes"].as_i64()), (Some(1), Some(1), Some(1)));
    assert_eq!(ask(&app, "POST", &vote, Some(&sam), Some(json!({ "option": 0 }))).await.0, StatusCode::BAD_REQUEST, "final");
    let (_, feed) = ask(&app, "GET", "/api/market/community/feed", Some(&alice), None).await;
    assert_eq!(find(&feed, poll_post)["poll"]["options"][1]["votes"], 1, "the author sees the counts");
    let (_, feed) = ask(&app, "GET", "/api/market/community/feed", None, None).await;
    assert!(find(&feed, poll_post)["poll"]["options"][1]["votes"].is_null(), "others don't until they vote");
    assert_eq!(ask(&app, "POST", &vote, None, Some(json!({ "option": 0 }))).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_polls_answers_are_translated_with_its_post() {
    let app = Arc::new(Arc::into_inner(market()).unwrap().with_translator(orien_market::translate::Translator::ForTests));
    let post = |name: &'static str, body: Value| {
        let app = app.clone();
        async move {
            let author = sign_in_for_tests(&app, name);
            let (status, posted) = ask(&app, "POST", "/api/market/community/posts", Some(&author), Some(body)).await;
            assert_eq!(status, StatusCode::OK, "{posted}");
            posted["id"].as_i64().unwrap()
        }
    };
    let poll = post("Alice", json!({ "body": "要改变吗", "poll": { "options": ["保持不变", "增加奖励"], "hours": 24 } })).await;
    let numbers = post("Sam", json!({ "body": "多少", "poll": { "options": ["1", "2"], "hours": 24 } })).await;
    let plain = post("Maya", json!({ "body": "早上好" })).await;
    let wanted = json!({ "lang": "en", "ids": [poll, numbers, plain] });
    // The second time they are the kept ones.
    for _ in 0..2 {
        let (status, answer) = ask(&app, "POST", "/api/market/community/translate", None, Some(wanted.clone())).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        assert_eq!(answer["translations"][poll.to_string()], "[en] 要改变吗", "the words stay apart from the answers");
        // One for each answer, in the poll's order.
        assert_eq!(answer["polls"][poll.to_string()], json!(["[en] 保持不变", "增加奖励"]));
        assert_eq!(answer["polls"].get(numbers.to_string()), Some(&Value::Null), "nothing to translate");
        assert_eq!(answer["polls"].get(plain.to_string()), None, "no poll");
    }
    store_for_tests(&app, |store| store.remove_post(poll).unwrap());
    let (_, answer) = ask(&app, "POST", "/api/market/community/translate", None, Some(wanted)).await;
    assert_eq!(answer["polls"].get(poll.to_string()), None, "a removed post's poll is gone too");
}

#[tokio::test]
async fn a_post_can_carry_a_klipy_gif_and_apps_get_the_key_to_search() {
    let mut random = [0u8; 8];
    getrandom::fill(&mut random).unwrap();
    let folder = Folder::open(&std::env::temp_dir().join(format!("orien-community-test-{}", hex::encode(random)))).unwrap();
    let app = Arc::new(
        App::new(Store::in_memory().unwrap(), folder, "https://orien.network", true, Mailer::log_only(), Screener::refusing_for_tests("scam"), Arc::new(Fake::default()), "0000000000000000000000000000000000000000000000000000000000000abc")
            .unwrap()
            .with_klipy_key("test-key".into()),
    );
    let alice = sign_in_for_tests(&app, "Alice");
    assert_eq!(ask(&app, "GET", "/api/market/community/gifs/key", None, None).await.0, StatusCode::UNAUTHORIZED);
    let (status, key) = ask(&app, "GET", "/api/market/community/gifs/key", Some(&alice), None).await;
    assert_eq!((status, key["key"].as_str(), key["placeholder"].as_str()), (StatusCode::OK, Some("test-key"), Some("Search KLIPY")));
    assert!(key["customer_id"].as_str().unwrap().len() >= 8, "the account's random handle");

    let gif = |url: &str| json!({ "id": 8041071659142944u64, "url": url, "preview": "https://static1.klipy.com/ii/a/b/c.webp", "width": 498, "height": 300 });
    let post = |gif: Value| json!({ "body": "", "gif": gif });
    for bad in ["https://evil.example/a.gif", "http://static.klipy.com/a.gif", "https://staticevil.klipy.com/a.gif"] {
        assert_eq!(ask(&app, "POST", "/api/market/community/posts", Some(&alice), Some(post(gif(bad)))).await.0, StatusCode::BAD_REQUEST, "{bad}");
    }
    let both = json!({ "body": "hi", "gif": gif("https://static.klipy.com/ii/a/b/c.webp"), "poll": { "options": ["a", "b"], "hours": 24 } });
    assert_eq!(ask(&app, "POST", "/api/market/community/posts", Some(&alice), Some(both)).await.0, StatusCode::BAD_REQUEST, "one kind per post");
    let (status, posted) = ask(&app, "POST", "/api/market/community/posts", Some(&alice), Some(post(gif("https://static.klipy.com/ii/a/b/c.webp")))).await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    let id = posted["id"].as_i64().unwrap();
    let (_, feed) = ask(&app, "GET", "/api/market/community/feed", None, None).await;
    let shown = feed["posts"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap().clone();
    assert_eq!(shown["gif"], json!({ "id": "8041071659142944", "url": "https://static.klipy.com/ii/a/b/c.webp", "preview": "https://static1.klipy.com/ii/a/b/c.webp", "width": 498, "height": 300 }));
}

#[tokio::test]
async fn a_posts_first_link_gets_one_checked_preview() {
    let app = market();
    let alice = sign_in_for_tests(&app, "Alice");
    let sam = sign_in_for_tests(&app, "Sam");
    let link = "https://news.example.invalid/story";
    let (_, a) = ask(&app, "POST", "/api/market/community/posts", Some(&alice), Some(json!({ "body": format!("read this {link}") }))).await;
    let (_, b) = ask(&app, "POST", "/api/market/community/posts", Some(&sam), Some(json!({ "body": format!("same: {link}.") }))).await;
    let (a, b) = (a["id"].as_i64().unwrap(), b["id"].as_i64().unwrap());
    // Fetched once for both posts: the second finds it claimed.
    assert!(!store_for_tests(&app, |s| s.link_post(b, link).unwrap()), "claimed by the first post");

    // Until it's fetched and passes its checks, no card.
    let find = |feed: &Value, id: i64| feed["posts"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap().clone();
    let (_, feed) = ask(&app, "GET", "/api/market/community/feed", None, None).await;
    assert!(find(&feed, a).get("link").is_none());

    let page = orien_market::links::Page { site: "Example News".into(), title: "A story".into(), description: "What happened".into(), image: None };
    store_for_tests(&app, |s| s.save_preview(link, &page, Some(("ab.jpg", 1200, 630)), true).unwrap());
    let (_, feed) = ask(&app, "GET", "/api/market/community/feed", None, None).await;
    let expected = json!({ "url": link, "site": "Example News", "title": "A story", "description": "What happened", "image": { "name": "ab.jpg", "width": 1200, "height": 630 } });
    assert_eq!(find(&feed, a)["link"], expected);
    assert_eq!(find(&feed, b)["link"], expected, "both posts show it");

    // Words that didn't pass hide it.
    store_for_tests(&app, |s| s.save_preview(link, &page, None, false).unwrap());
    let (_, feed) = ask(&app, "GET", "/api/market/community/feed", None, None).await;
    assert!(find(&feed, a).get("link").is_none());
}

#[tokio::test]
async fn replies_answer_replies_one_deep_and_their_authors_hear() {
    let app = market();
    let alice = sign_in_for_tests(&app, "Alice");
    let sam = sign_in_for_tests(&app, "Sam");
    let maya = sign_in_for_tests(&app, "Maya");
    let say = |who: String, body: Value| {
        let app = app.clone();
        async move { ask(&app, "POST", "/api/market/community/posts", Some(&who), Some(body)).await }
    };
    let (_, post) = say(alice.clone(), json!({ "body": "Hello, miners" })).await;
    let post = post["id"].as_i64().unwrap();
    let (_, other) = say(alice.clone(), json!({ "body": "Another post" })).await;
    let other = other["id"].as_i64().unwrap();
    let (_, sams) = say(sam.clone(), json!({ "body": "Hi Alice", "parent": post })).await;
    let sams = sams["id"].as_i64().unwrap();

    // Maya answers Sam's reply; then answers her own answer: still under Sam's.
    let (status, answer) = say(maya.clone(), json!({ "body": "Hi Sam", "parent": post, "reply_to": sams })).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let answer = answer["id"].as_i64().unwrap();
    let (_, deeper) = say(maya.clone(), json!({ "body": "And again", "parent": post, "reply_to": answer })).await;
    let deeper = deeper["id"].as_i64().unwrap();
    assert_eq!(say(maya.clone(), json!({ "body": "x", "parent": other, "reply_to": sams })).await.0, StatusCode::BAD_REQUEST, "another post's reply");
    assert_eq!(say(maya.clone(), json!({ "body": "x", "reply_to": sams })).await.0, StatusCode::BAD_REQUEST, "only a reply answers");

    let (_, thread) = ask(&app, "GET", &format!("/api/market/community/posts/{post}"), None, None).await;
    let reply_to = |id: i64| thread["replies"].as_array().unwrap().iter().find(|r| r["id"] == id).unwrap()["reply_to"].clone();
    assert_eq!((reply_to(sams), reply_to(answer), reply_to(deeper)), (Value::Null, json!(sams), json!(sams)), "one deep");
    assert_eq!(thread["post"]["replies"], 3, "all count as the post's replies");

    // Sam hears "replied to your reply" once; Alice hears about her post.
    let (_, bell) = ask(&app, "GET", "/api/market/notices", Some(&sam), None).await;
    let lines = bell["notices"].as_array().unwrap();
    let to_his_reply: Vec<&Value> = lines.iter().filter(|l| l["kind"] == "reply" && l["reply"] == true).collect();
    assert_eq!(to_his_reply.len(), 1, "{lines:?}");
    assert!(lines.iter().all(|l| l["kind"] != "also"), "not told twice");
    let (_, bell) = ask(&app, "GET", "/api/market/notices", Some(&alice), None).await;
    assert!(bell["notices"].as_array().unwrap().iter().any(|l| l["kind"] == "reply" && l["reply"] == false));
}

#[tokio::test]
async fn replies_and_answers_can_carry_a_gif_but_not_a_poll() {
    let app = market();
    let alice = sign_in_for_tests(&app, "Alice");
    let sam = sign_in_for_tests(&app, "Sam");
    let say = |who: String, body: Value| {
        let app = app.clone();
        async move { ask(&app, "POST", "/api/market/community/posts", Some(&who), Some(body)).await }
    };
    let gif = json!({ "id": 8041071659142944u64, "url": "https://static.klipy.com/ii/a/b/c.webp", "preview": "https://static1.klipy.com/ii/a/b/c.webp", "width": 498, "height": 300 });
    let (_, post) = say(alice.clone(), json!({ "body": "Hello, miners" })).await;
    let post = post["id"].as_i64().unwrap();
    let (status, reply) = say(sam.clone(), json!({ "body": "", "parent": post, "gif": gif })).await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    let reply = reply["id"].as_i64().unwrap();
    let (status, answer) = say(alice.clone(), json!({ "body": "ha", "parent": post, "reply_to": reply, "gif": gif })).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let answer = answer["id"].as_i64().unwrap();
    let poll = json!({ "body": "which?", "parent": post, "poll": { "options": ["a", "b"], "hours": 24 } });
    assert_eq!(say(sam.clone(), poll).await.0, StatusCode::BAD_REQUEST, "polls are for posts");

    let (_, thread) = ask(&app, "GET", &format!("/api/market/community/posts/{post}"), None, None).await;
    let find = |id: i64| thread["replies"].as_array().unwrap().iter().find(|r| r["id"] == id).unwrap().clone();
    assert_eq!(find(reply)["gif"]["url"], "https://static.klipy.com/ii/a/b/c.webp");
    assert_eq!((find(answer)["reply_to"].clone(), find(answer)["gif"]["width"].clone()), (json!(reply), json!(498)));
    assert_eq!(thread["post"]["replies"], 2);
    let (_, bell) = ask(&app, "GET", "/api/market/notices", Some(&alice), None).await;
    assert!(bell["notices"].as_array().unwrap().iter().any(|l| l["kind"] == "reply"), "Alice hears of the reply");
}

#[tokio::test]
async fn a_failing_screening_service_is_noted_and_cleared_when_back() {
    let app = market();
    let alice = sign_in_for_tests(&app, "Alice");
    let (status, _) = ask(&app, "POST", "/api/market/community/posts", Some(&alice), Some(json!({ "body": "this check will fail" }))).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(app.alerts().failing("screening"));
    // The alert itself waits for ten minutes of failures in a row (screened).
    assert!(!app.alerts().in_trouble("screening"), "one failure says nothing yet");
    let (status, _) = ask(&app, "POST", "/api/market/community/posts", Some(&alice), Some(json!({ "body": "Hello, miners" }))).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!app.alerts().failing("screening"), "a good check clears it");
}

#[tokio::test]
async fn the_shop_takes_rays_only_and_still_gives_what_orn_paid_for_before() {
    let payments = Arc::new(Fake::default());
    let mut random = [0u8; 8];
    getrandom::fill(&mut random).unwrap();
    let folder = Folder::open(&std::env::temp_dir().join(format!("orien-community-test-{}", hex::encode(random)))).unwrap();
    let app = Arc::new(
        App::new(Store::in_memory().unwrap(), folder, "https://orien.network", true, Mailer::log_only(), Screener::off(), payments.clone(), "0000000000000000000000000000000000000000000000000000000000000abc")
            .unwrap(),
    );
    // ORN orders from before were paid to the Rays wallet, once the Rays watcher knew it.
    let _ = orien_market::rays::WALLET.set("ab".repeat(32));
    let rays = orien_market::rays::WALLET.get().unwrap().clone();
    let maya = sign_in_for_tests(&app, "Maya");
    let sam = sign_in_for_tests(&app, "Sam");
    let maya_id = store_for_tests(&app, |s| s.account_id_for_tests("Maya"));
    let mayas = store_for_tests(&app, |s| s.verified_wallets(maya_id).unwrap()[0].address.clone());
    let account = |hex: &str| hex.parse::<orien_ledger::AccountId>().unwrap();

    // The shop offers no ORN, and a new ORN order is refused.
    let (_, shop) = ask(&app, "GET", "/api/market/me/shop", Some(&maya), None).await;
    assert!(shop.get("orn").is_none() && shop["items"].is_array(), "{shop}");
    let order = json!({ "items": ["frame-eclipse"], "from": mayas, "seq": 3 });
    assert_eq!(ask(&app, "POST", "/api/market/me/shop/orn", None, Some(order.clone())).await.0, StatusCode::UNAUTHORIZED);
    let (status, refused) = ask(&app, "POST", "/api/market/me/shop/orn", Some(&maya), Some(order)).await;
    assert_eq!(
        (status, refused),
        (StatusCode::BAD_REQUEST, json!({ "error": "The Rays shop takes Rays only now. Update Orien Wallet to buy with Rays." }))
    );
    let gift = json!({ "items": ["sign-leo"], "to": maya_id, "from": mayas, "seq": 4 });
    assert_eq!(ask(&app, "POST", "/api/market/me/shop/orn", Some(&sam), Some(gift)).await.0, StatusCode::BAD_REQUEST);

    // An order made before the switch still finishes once paid.
    let at = orien_market::store::now();
    let id = store_for_tests(&app, |s| s.shop_order_for_tests(maya_id, &["frame-eclipse"], None, &mayas, 3, 1, at).unwrap());
    let path = format!("/api/market/me/shop/orn/{id}");
    // Not on the network yet; then paid to someone else: still waiting.
    let (status, check) = ask(&app, "POST", &path, Some(&maya), None).await;
    assert_eq!((status, check["order"]["status"].as_str(), check["order"]["orn"].as_str()), (StatusCode::OK, Some("waiting"), Some("400")));
    payments.orders.lock().unwrap().push((account(&"ee".repeat(32)), account(&mayas), 3, 400 * ORN));
    assert_eq!(ask(&app, "POST", &path, Some(&maya), None).await.1["order"]["status"], "waiting");
    // Paid to the Rays wallet: hers, and worn.
    payments.orders.lock().unwrap().push((account(&rays), account(&mayas), 3, 400 * ORN));
    let (_, done) = ask(&app, "POST", &path, Some(&maya), None).await;
    assert_eq!((done["order"]["status"].as_str(), done["shop"]["worn"]["frame"].as_str()), (Some("done"), Some("frame-eclipse")));
    assert_eq!(done["shop"]["balance"], 0.0, "no Rays spent");
    assert!(done["shop"].get("orn").is_none());
    let eclipse = done["shop"]["items"].as_array().unwrap().iter().find(|i| i["id"] == "frame-eclipse").unwrap().clone();
    assert_eq!(eclipse["owned"], true, "kept for good");
    // The Rays activity still shows it was paid in ORN.
    let (_, activity) = ask(&app, "GET", "/api/market/me/rays", Some(&maya), None).await;
    let line = activity["shop"].as_array().unwrap().iter().find(|a| a["item"] == "frame-eclipse").expect("the purchase").clone();
    assert_eq!((line["orn"].as_str(), line["rays"].as_i64()), (Some("400"), Some(0)));
    // Nobody else sees the order.
    assert_eq!(ask(&app, "POST", &path, Some(&sam), None).await.0, StatusCode::NOT_FOUND);
}

/// A long history, gone over whenever someone verifies a wallet while
/// everyone waits for nothing: in one pass, saying what each checkpoint says
/// by itself.
#[test]
fn a_long_history_is_gone_over_in_one_pass() {
    let miners = 150u64;
    let mut random = 7u64;
    let mut next = |n: u64| {
        random = random.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (random >> 33) % n
    };
    let addresses: Vec<String> = (0..miners).map(|n| format!("{n:064x}")).collect();
    let mut by_epoch = BTreeMap::new();
    for epoch in 10..=1_000u64 {
        let here = 10 + epoch * miners / 1_100;
        let mut paid = Vec::new();
        for n in 0..here {
            if next(20) > 0 {
                paid.push((addresses[n as usize].clone(), (1 + next(30)) * ORN));
            }
        }
        by_epoch.insert(epoch, paid);
    }
    let start = 1_795_000_000 - (1_795_000_000 % 86_400);
    let times = by_epoch.keys().map(|e| (*e, start + e * 3_600)).collect();
    let mined = Mined { since: 10, upto: 1_000, by_epoch, times, stakes: None };
    let owners: HashMap<String, i64> = addresses.iter().step_by(2).enumerate().map(|(n, a)| (a.clone(), n as i64 / 2)).collect();
    let started = std::time::Instant::now();
    let said = happenings_from(&mined, &owners, 11);
    assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
    assert_eq!(said.len(), 990);
    let sorted = |mut said: Vec<(String, Option<i64>, Value)>| {
        said.sort_by_key(|one| format!("{one:?}"));
        said
    };
    for epoch in [11, 100, 552, 1_000] {
        let all = said.iter().find(|(e, _)| *e == epoch).unwrap().1.clone();
        assert_eq!(sorted(all), sorted(happenings(&mined, &owners, epoch)), "{epoch}");
    }
    assert!(said.iter().flat_map(|(_, said)| said).filter(|(kind, _, _)| kind == "top_day").count() > 35);
}

#[tokio::test]
async fn passport_exchanges_are_private_mutual_and_bound_to_the_signed_in_member() {
    let app = market();
    let path = "/api/market/community/passport";
    let sam = sign_in_for_tests(&app, "Sam");
    let maya = sign_in_for_tests(&app, "Maya");
    let ana = sign_in_for_tests(&app, "Ana");
    let id = |name| store_for_tests(&app, |s| s.account_id_for_tests(name));
    let design = json!({"shape":"Arch","picture":"Rabbit","ink":"Forest","country":"CA","motto":"Hello"});
    let send = |to| json!({"action":"send","to":to,"design":design,"note":"Welcome"});
    let post = |who, data| ask(&app, "POST", path, Some(who), Some(data));
    let read = |who| ask(&app, "GET", path, Some(who), None);
    assert_eq!(ask(&app, "GET", path, None, None).await.0, StatusCode::UNAUTHORIZED);
    // sign_in_for_tests links a verified wallet for each new account.
    for who in [&sam, &maya] {
        assert_eq!(read(who).await.1["unreadStamps"], json!(["verified"]));
        assert_eq!(post(who, json!({"action":"viewed","stamp":"verified"})).await.1["unreadStamps"], json!([]));
    }
    let save = json!({"action":"save_design","revision":0,"existing":false,"design":design});
    assert_eq!(post(&sam, save.clone()).await.0, StatusCode::OK);
    assert!(!post(&sam, save).await.0.is_success());
    assert!(!post(&sam, json!({"action":"cover","revision":1,"cover":"invalid"})).await.0.is_success());
    assert_eq!(post(&sam, json!({"action":"cover","revision":1,"cover":"Onyx"})).await.0, StatusCode::OK);
    assert_eq!(read(&sam).await.1["settings"], json!({"revision":2,"cover":"Onyx","design":design}));
    let alerts = |who| ask(&app, "GET", "/api/market/community/passport/incoming", Some(who), None);
    assert_eq!(alerts(&sam).await.1["unreadStamps"], json!(["signature"]));
    assert_eq!(alerts(&maya).await.1["unreadStamps"], json!([]));
    let viewed = json!({"action":"viewed","stamp":"signature"});
    post(&maya, viewed.clone()).await;
    assert_eq!(read(&sam).await.1["unreadStamps"], json!(["signature"]));
    assert_eq!(post(&sam, viewed).await.1["unreadStamps"], json!([]));
    assert_eq!(alerts(&sam).await.1["unreadStamps"], json!([]));
    assert_eq!(read(&maya).await.1["settings"], json!({"revision":0,"cover":"Midnight","design":null}));
    let profile = ask(&app, "GET", "/api/market/users/sam", Some(&maya), None).await.1;
    assert_eq!(profile["account"]["passportCover"], "Onyx");
    assert!(!profile.to_string().contains("Rabbit"));
    assert!(read(&maya).await.1["requests"].as_array().unwrap().is_empty());
    assert!(!post(&sam, send(id("Sam"))).await.0.is_success());
    let mut spam = send(id("Maya"));
    spam["note"] = json!("scam");
    assert!(!post(&sam, spam).await.0.is_success());
    let (status, out) = post(&sam, send(id("Maya"))).await;
    assert_eq!(status, StatusCode::OK, "{out}");
    assert_eq!(out["requests"][0]["incoming"], false);
    let request = &out["requests"][0]["id"];
    assert!(!post(&maya, send(id("Sam"))).await.0.is_success());
    assert_eq!(read(&maya).await.1["requests"][0]["offer"]["note"], "Welcome");
    assert_eq!(read(&ana).await.1["requests"], json!([]));
    assert_eq!(ask(&app, "GET", &format!("{path}/incoming"), Some(&maya), None).await.1["count"], 1);
    let accept = json!({"action":"accept","id":request,"design":design,"note":"Thank you"});
    for other in [&ana, &sam] {
        assert!(!post(other, accept.clone()).await.0.is_success());
    }
    assert!(!post(&maya, json!({"action":"cancel","id":request})).await.0.is_success());
    let (status, book) = post(&maya, accept.clone()).await;
    assert_eq!(status, StatusCode::OK, "{book}");
    assert_eq!(book["history"][0]["theirs"]["name"], "Sam");
    assert_eq!(book["history"][0]["mine"]["note"], "Thank you");
    assert!(!post(&maya, accept).await.0.is_success());
    let other = read(&sam).await.1;
    assert_eq!(other["history"][0]["id"], *request);
    assert_eq!(other["history"][0]["time"], book["history"][0]["time"]);
    assert_eq!(other["history"][0]["theirs"]["note"], "Thank you");
    assert_eq!(other["requests"], json!([]));
    assert_eq!(read(&ana).await.1["history"], json!([]));
    assert!(!post(&maya, send(id("Sam"))).await.0.is_success());
    let pending = post(&ana, send(id("Sam"))).await.1;
    let decline = json!({"action":"decline","id":pending["requests"][0]["id"]});
    assert_eq!(post(&sam, decline).await.0, StatusCode::OK);
    assert!(!post(&ana, send(id("Sam"))).await.0.is_success());
    assert_eq!(post(&ana, send(id("Maya"))).await.0, StatusCode::OK);
    let (a, m) = (id("Ana"), id("Maya"));
    store_for_tests(&app, |s| s.block_account(m, a, true).unwrap());
    assert_eq!(read(&ana).await.1["requests"], json!([]));
    assert!(!post(&maya, send(a)).await.0.is_success());
    assert_eq!(post(&ana, json!({"action":"preference","enabled":false})).await.1["enabled"], false);
    assert!(!post(&sam, send(a)).await.0.is_success());
}
