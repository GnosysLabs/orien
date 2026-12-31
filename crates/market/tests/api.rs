//! The marketplace server, asked the way its pages ask it.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use orien_market::api::{store_for_tests, sign_in_without_wallet_for_tests, App, COOKIE, router, sign_in_for_tests};
use orien_market::images::Folder;
use orien_market::mail::Mailer;
use orien_market::prices::Prices;
use orien_market::screen::Screener;
use orien_market::store::Store;
use orien_market::wallets::{Fake, MinersSay};
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;

/// The marketplace's own address in tests.
const MARKET: &str = "0000000000000000000000000000000000000000000000000000000000000abc";

/// A fresh folder for a test's pictures, which the system clears in time.
fn folder() -> Folder {
    let mut random = [0u8; 8];
    getrandom::fill(&mut random).unwrap();
    Folder::open(&std::env::temp_dir().join(format!("orien-market-test-{}", hex::encode(random)))).unwrap()
}

struct Market {
    app: Arc<App>,
}

impl Market {
    fn screened(word: &str) -> Market {
        let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::refusing_for_tests(word), Arc::new(Fake::default()), MARKET);
        Market { app: Arc::new(app.unwrap().with_prices(Prices::fixed_for_tests(65_000.0))) }
    }

    fn new() -> Market {
        Market { app: Arc::new(App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), Arc::new(Fake::default()), MARKET).unwrap().with_prices(Prices::fixed_for_tests(65_000.0))) }
    }

    async fn ask(&self, method: &str, path: &str, token: Option<&str>, body: Option<Value>) -> (StatusCode, Value) {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(token) = token {
            request = request.header(header::COOKIE, format!("theme=dark; {COOKIE}={token}"));
        }
        let body = match body {
            Some(body) => {
                request = request.header(header::CONTENT_TYPE, "application/json");
                Body::from(body.to_string())
            }
            None => Body::empty(),
        };
        let response = router(self.app.clone()).oneshot(request.body(body).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }
}

fn logo() -> Value {
    json!({
        "title": "Logo design",
        "description": "Clean, simple logos.",
        "category": "design",
        "price": 200_000_000_000u64,
        "pay_to": "be5b7cc81cbe475fe002bee2597c30b0ae4f030434e93f12ade7f1a266c6258b"
    })
}

#[tokio::test]
async fn sellers_post_and_anyone_browses() {
    let market = Market::new();
    let (status, body) = market.ask("GET", "/api/market/listings", None, None).await;
    assert_eq!((status, body["listings"].as_array().unwrap().len()), (StatusCode::OK, 0));

    // Posting needs signing in.
    let (status, _) = market.ask("POST", "/api/market/listings", None, Some(logo())).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = market.ask("POST", "/api/market/listings", Some("forged"), Some(logo())).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let maya = sign_in_for_tests(&market.app, "Maya");
    let (status, body) = market.ask("POST", "/api/market/listings", Some(&maya), Some(logo())).await;
    assert_eq!(status, StatusCode::CREATED);
    let id = body["listing"]["id"].as_i64().unwrap();
    assert_eq!(body["listing"]["seller_name"], "Maya");

    let (_, body) = market.ask("GET", "/api/market/listings?category=design&q=logo", None, None).await;
    assert_eq!(body["listings"][0]["id"], id);
    let (_, body) = market.ask("GET", &format!("/api/market/listings/{id}"), None, None).await;
    assert_eq!((body["listing"]["title"].as_str(), body["mine"].as_bool()), (Some("Logo design"), Some(false)));

    let (status, body) = market.ask("GET", "/api/market/me", Some(&maya), None).await;
    assert_eq!((status, body["account"]["name"].as_str()), (StatusCode::OK, Some("Maya")));
    assert_eq!(body["listings"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn only_the_seller_changes_a_listing_and_a_closed_one_is_hidden() {
    let market = Market::new();
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let (_, body) = market.ask("POST", "/api/market/listings", Some(&maya), Some(logo())).await;
    let id = body["listing"]["id"].as_i64().unwrap();
    let path = format!("/api/market/listings/{id}");

    let mut changed = logo();
    changed["title"] = json!("Mine now");
    let (status, _) = market.ask("PUT", &path, Some(&sam), Some(changed.clone())).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = market.ask("PUT", &path, Some(&maya), Some(changed)).await;
    assert_eq!((status, body["listing"]["title"].as_str()), (StatusCode::OK, Some("Mine now")));

    let close = json!({ "open": false });
    let (status, _) = market.ask("POST", &format!("{path}/open"), Some(&sam), Some(close.clone())).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = market.ask("POST", &format!("{path}/open"), Some(&maya), Some(close)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(market.ask("GET", &path, None, None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(market.ask("GET", &path, Some(&sam), None).await.0, StatusCode::NOT_FOUND);
    let (status, body) = market.ask("GET", &path, Some(&maya), None).await;
    assert_eq!((status, body["mine"].as_bool()), (StatusCode::OK, Some(true)));
}

#[tokio::test]
async fn a_bad_listing_is_refused_in_plain_words() {
    let market = Market::new();
    let maya = sign_in_for_tests(&market.app, "Maya");
    let mut bad = logo();
    bad["category"] = json!("weapons");
    let (status, body) = market.ask("POST", "/api/market/listings", Some(&maya), Some(bad)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("categories"));
}

#[tokio::test]
async fn signing_out_ends_the_session() {
    let market = Market::new();
    let maya = sign_in_for_tests(&market.app, "Maya");
    assert_eq!(market.ask("GET", "/api/market/me", Some(&maya), None).await.0, StatusCode::OK);
    assert_eq!(market.ask("POST", "/api/market/signout", Some(&maya), None).await.0, StatusCode::OK);
    assert_eq!(market.ask("GET", "/api/market/me", Some(&maya), None).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn an_email_code_signs_in_and_a_new_email_is_asked_for_a_name() {
    let market = Market::new();
    let start = json!({ "email": "Maya@Example.com" });
    let (status, body) = market.ask("POST", "/api/market/email/start", None, Some(start.clone())).await;
    assert_eq!((status, body["sent"].as_str()), (StatusCode::OK, Some("maya@example.com")));
    let (status, _) = market.ask("POST", "/api/market/email/start", None, Some(start)).await;
    assert_eq!(status, StatusCode::OK, "asking again within a minute sends nothing new, and the first code still works");
    let (status, _) =
        market.ask("POST", "/api/market/email/start", None, Some(json!({ "email": "nonsense" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // The code was printed, not sent; the store makes another to test with.
    let code = market.app.code_for_tests("maya@example.com");
    let wrong = if code == "000000" { "111111" } else { "000000" };
    let finish = |code: &str, name: &str| json!({ "email": "maya@example.com", "code": code, "name": name });
    let (status, _) = market.ask("POST", "/api/market/email/finish", None, Some(finish(wrong, ""))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = market.ask("POST", "/api/market/email/finish", None, Some(finish(&code, ""))).await;
    assert_eq!((status, body["needs_name"].as_bool()), (StatusCode::OK, Some(true)));
    let request = Request::builder()
        .method("POST")
        .uri("/api/market/email/finish")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(finish(&code, "Maya").to_string()))
        .unwrap();
    let response = router(market.app.clone()).oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = response.headers()[header::SET_COOKIE].to_str().unwrap().to_string();
    assert!(cookie.contains("HttpOnly") && cookie.contains("Secure") && cookie.contains("SameSite=Strict"));
    let token = cookie.split(';').next().unwrap().split_once('=').unwrap().1.to_string();
    let (_, body) = market.ask("GET", "/api/market/me", Some(&token), None).await;
    assert_eq!(body["account"]["name"], "Maya");

    // The code is used up; a fresh one signs the same account in, no name asked.
    let (status, _) = market.ask("POST", "/api/market/email/finish", None, Some(finish(&code, ""))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let code = market.app.code_for_tests("maya@example.com");
    let (status, body) = market.ask("POST", "/api/market/email/finish", None, Some(finish(&code, ""))).await;
    assert_eq!((status, body["account"]["name"].as_str()), (StatusCode::OK, Some("Maya")));
}

#[tokio::test]
async fn the_screening_model_keeps_bad_listings_and_names_out_and_nothing_unchecked_gets_in() {
    let market = Market::screened("stolen");
    let maya = sign_in_for_tests(&market.app, "Maya");
    let mut bad = logo();
    bad["description"] = json!("Selling stolen accounts");
    let (status, body) = market.ask("POST", "/api/market/listings", Some(&maya), Some(bad)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("illegal goods or services"), "{body}");

    // When the model cannot be asked, nothing is saved.
    let mut unchecked = logo();
    unchecked["description"] = json!("this will fail to be checked");
    let (status, body) = market.ask("POST", "/api/market/listings", Some(&maya), Some(unchecked)).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(body["error"].as_str().unwrap().contains("cannot be checked right now"));
    let (_, body) = market.ask("GET", "/api/market/listings", None, None).await;
    assert_eq!(body["listings"].as_array().unwrap().len(), 0);

    // A good listing goes through, and an edit is checked too.
    let (status, body) = market.ask("POST", "/api/market/listings", Some(&maya), Some(logo())).await;
    assert_eq!(status, StatusCode::CREATED);
    let id = body["listing"]["id"].as_i64().unwrap();
    let mut edit = logo();
    edit["title"] = json!("stolen logos");
    let (status, _) = market.ask("PUT", &format!("/api/market/listings/{id}"), Some(&maya), Some(edit)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // A new account's name is checked before the account is made.
    let email = "sam@example.com";
    market.ask("POST", "/api/market/email/start", None, Some(json!({ "email": email }))).await;
    let code = market.app.code_for_tests(email);
    let finish = json!({ "email": email, "code": code, "name": "stolen goods" });
    let (status, _) = market.ask("POST", "/api/market/email/finish", None, Some(finish)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let finish = json!({ "email": email, "code": code, "name": "Sam" });
    let (status, body) = market.ask("POST", "/api/market/email/finish", None, Some(finish)).await;
    assert_eq!((status, body["account"]["name"].as_str()), (StatusCode::OK, Some("Sam")), "the code still works after a refused name");
}

#[tokio::test]
async fn a_seller_sets_up_a_profile_with_a_picture() {
    let market = Market::new();
    let maya = sign_in_for_tests(&market.app, "Maya");
    let (status, body) =
        market.ask("PUT", "/api/market/me", Some(&maya), Some(json!({ "name": "Maya_Lin", "bio": "Designer in Lisbon.", "contact": { "telegram": "@maya_designs" } }))).await;
    assert_eq!((status, body["account"]["bio"].as_str()), (StatusCode::OK, Some("Designer in Lisbon.")));
    let id = body["account"]["id"].as_i64().unwrap();
    // Names are usernames, unique whatever the case.
    let sam = sign_in_for_tests(&market.app, "Sam");
    for (bad, why) in [("", "empty"), ("Maya Lin", "a space"), ("Mа", "too short"), ("Mаya", "a Cyrillic а"), ("maya_lin", "taken")] {
        let (status, body) = market.ask("PUT", "/api/market/me", Some(&sam), Some(json!({ "name": bad }))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{why}: {body}");
    }
    let (status, _) = market.ask("PUT", "/api/market/me", Some(&maya), Some(json!({ "name": "maya_LIN", "bio": "Designer in Lisbon.", "contact": { "telegram": "@maya_designs" } }))).await;
    assert_eq!(status, StatusCode::OK, "changing the case of your own name is fine");
    let (status, body) = market.ask("GET", "/api/market/users/MAYA_lin", None, None).await;
    assert_eq!((status, body["account"]["id"].as_i64()), (StatusCode::OK, Some(id)), "{body}");
    let (status, _) = market.ask("GET", "/api/market/users/nobody", None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A picture is sent as the body, and comes back as a square JPEG.
    let mut png = Vec::new();
    image::DynamicImage::new_rgb8(900, 600).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let send = |bytes: Vec<u8>, token: Option<String>| {
        let mut request = Request::builder().method("POST").uri("/api/market/me/picture");
        if let Some(token) = token {
            request = request.header(header::COOKIE, format!("{COOKIE}={token}"));
        }
        router(market.app.clone()).oneshot(request.body(Body::from(bytes)).unwrap())
    };
    assert_eq!(send(png.clone(), None).await.unwrap().status(), StatusCode::UNAUTHORIZED);
    assert_eq!(send(b"not a picture".to_vec(), Some(maya.clone())).await.unwrap().status(), StatusCode::BAD_REQUEST);
    let response = send(png, Some(maya.clone())).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let picture = body["account"]["picture"].as_str().unwrap().to_string();

    let response = router(market.app.clone())
        .oneshot(Request::builder().uri(format!("/api/market/images/{picture}")).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/jpeg");
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(image::load_from_memory(&bytes).unwrap().width(), orien_market::images::PICTURE);

    // The public profile shows the open listings only.
    let (_, posted) = market.ask("POST", "/api/market/listings", Some(&maya), Some(logo())).await;
    let mut other = logo();
    other["title"] = json!("Icons");
    let (_, closed) = market.ask("POST", "/api/market/listings", Some(&maya), Some(other)).await;
    let closed = closed["listing"]["id"].as_i64().unwrap();
    market.ask("POST", &format!("/api/market/listings/{closed}/open"), Some(&maya), Some(json!({ "open": false }))).await;
    let (status, body) = market.ask("GET", &format!("/api/market/profiles/{id}"), None, None).await;
    assert_eq!((status, body["account"]["name"].as_str()), (StatusCode::OK, Some("maya_LIN")));
    assert_eq!(body["listings"].as_array().unwrap().len(), 1);
    assert_eq!(body["listings"][0]["id"], posted["listing"]["id"]);
    assert!(body["account"].get("email").is_none(), "a profile never shows the email used to sign in");
    assert_eq!(body["account"]["contact"]["telegram"], "maya_designs");
    let (_, body) = market.ask("GET", &format!("/api/market/listings/{}", posted["listing"]["id"]), None, None).await;
    assert_eq!(body["seller"]["contact"]["telegram"], "maya_designs", "a listing shows how to reach its seller");
    assert_eq!(market.ask("GET", "/api/market/images/..%2Fmarket.db", None, None).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_seller_links_their_wallet_before_listing() {
    let payments = Arc::new(Fake::default());
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), payments.clone(), MARKET);
    let market = Market { app: Arc::new(app.unwrap().with_prices(Prices::fixed_for_tests(65_000.0))) };
    let email = "maya@example.com";
    market.ask("POST", "/api/market/email/start", None, Some(json!({ "email": email }))).await;
    let code = market.app.code_for_tests(email);
    let finish = json!({ "email": email, "code": code, "name": "Maya" });
    let request = Request::builder()
        .method("POST")
        .uri("/api/market/email/finish")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(finish.to_string()))
        .unwrap();
    let response = router(market.app.clone()).oneshot(request).await.unwrap();
    let cookie = response.headers()[header::SET_COOKIE].to_str().unwrap().to_string();
    let maya = cookie.split(';').next().unwrap().split_once('=').unwrap().1.to_string();

    // No listing before a wallet is linked.
    let (status, body) = market.ask("POST", "/api/market/listings", Some(&maya), Some(logo())).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("verify a wallet"), "{body}");

    // Typed on the website: an address that never held ORN is likely a typo.
    let wallet = "be5b7cc81cbe475fe002bee2597c30b0ae4f030434e93f12ade7f1a266c6258b";
    let (status, body) = market.ask("POST", "/api/market/me/wallet", Some(&maya), Some(json!({ "address": wallet }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("never held any ORN"), "{body}");

    // Orien Wallet names its own address, which may be brand new: linked at once.
    let (status, body) = market.ask("POST", "/api/market/me/wallet", Some(&maya), Some(json!({ "address": wallet, "app": true }))).await;
    assert_eq!((status, body["wallet"].as_str()), (StatusCode::OK, Some(wallet)));

    // A typed address that has held ORN is linked at once too.
    let other = "d".repeat(64);
    payments.held.lock().unwrap().push(other.parse().unwrap());
    let (status, body) = market.ask("POST", "/api/market/me/wallet", Some(&maya), Some(json!({ "address": other }))).await;
    assert_eq!((status, body["wallet"].as_str()), (StatusCode::OK, Some(other.as_str())));
    market.ask("POST", "/api/market/me/wallet", Some(&maya), Some(json!({ "address": wallet, "app": true }))).await;
    let (_, body) = market.ask("GET", "/api/market/me/wallet", Some(&maya), None).await;
    assert_eq!(body["wallet"], wallet);

    // Linked but not verified: still no listing.
    let reach = json!({ "name": "Maya", "contact": { "x": "maya" } });
    assert_eq!(market.ask("PUT", "/api/market/me", Some(&maya), Some(reach)).await.0, StatusCode::OK);
    let mut listing = logo();
    listing.as_object_mut().unwrap().remove("pay_to");
    let (status, _) = market.ask("POST", "/api/market/listings", Some(&maya), Some(listing.clone())).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "the wallet isn't verified yet");

    // Verified by its small payment: listings pay to it, whatever the form says.
    let (_, body) = market.ask("POST", "/api/market/me/wallet/verify", Some(&maya), None).await;
    let amount = body["proof"]["amount"].as_u64().unwrap();
    let id = |hex: &str| orien_crypto::Hash32(hex::decode(hex).unwrap().try_into().unwrap());
    payments.payments.lock().unwrap().push((id(MARKET), orien_market::wallets::Incoming { from: id(wallet), amount, epoch: 0 }));
    orien_market::proofs::check_once(&market.app).unwrap();
    // Now only another verified wallet can be the one paid at.
    let (status, _) = market.ask("POST", "/api/market/me/wallet", Some(&maya), Some(json!({ "address": other }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = market.ask("POST", "/api/market/listings", Some(&maya), Some(listing)).await;
    assert_eq!((status, body["listing"]["pay_to"].as_str()), (StatusCode::CREATED, Some(wallet)));
    let (_, body) = market.ask("GET", "/api/market/me", Some(&maya), None).await;
    assert_eq!(body["account"]["wallet"], wallet);
}

#[tokio::test]
async fn buyers_message_sellers_and_bad_messages_are_kept_out() {
    let market = Market::screened("stolen");
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let (_, posted) = market.ask("POST", "/api/market/listings", Some(&maya), Some(logo())).await;
    let listing = posted["listing"]["id"].as_i64().unwrap();
    let path = format!("/api/market/listings/{listing}/messages");

    assert_eq!(market.ask("POST", &path, None, Some(json!({ "body": "Hi" }))).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(market.ask("POST", &path, Some(&maya), Some(json!({ "body": "Hi" }))).await.0, StatusCode::BAD_REQUEST);
    let (status, body) = market.ask("POST", &path, Some(&sam), Some(json!({ "body": "Want some stolen accounts?" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("message cannot be posted"), "{body}");

    let (status, body) = market.ask("POST", &path, Some(&sam), Some(json!({ "body": "Hi! By Friday?" }))).await;
    assert_eq!(status, StatusCode::OK);
    let conversation = body["conversation"].as_i64().unwrap();

    let (_, me) = market.ask("GET", "/api/market/me", Some(&maya), None).await;
    assert_eq!(me["unread"], 1);
    let (_, list) = market.ask("GET", "/api/market/conversations", Some(&maya), None).await;
    assert_eq!(list["conversations"][0]["with_name"], "Sam");
    assert_eq!(list["conversations"][0]["listing_title"], "Logo design");

    let thread = format!("/api/market/conversations/{conversation}");
    let (_, read) = market.ask("GET", &thread, Some(&maya), None).await;
    assert_eq!(read["messages"][0]["body"], "Hi! By Friday?");
    let (_, me) = market.ask("GET", "/api/market/me", Some(&maya), None).await;
    assert_eq!(me["unread"], 0);
    let (status, _) = market.ask("POST", &format!("{thread}/messages"), Some(&maya), Some(json!({ "body": "Yes!" }))).await;
    assert_eq!(status, StatusCode::OK);

    let eve = sign_in_for_tests(&market.app, "Eve");
    assert_eq!(market.ask("GET", &thread, Some(&eve), None).await.0, StatusCode::NOT_FOUND);

    market.ask("POST", &format!("{thread}/block"), Some(&maya), Some(json!({ "block": true }))).await;
    let (status, body) = market.ask("POST", &format!("{thread}/messages"), Some(&sam), Some(json!({ "body": "Hello?" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("not taking messages"));
}

#[tokio::test]
async fn a_direct_message_can_be_a_klipy_gif() {
    let market = Market::screened("stolen");
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let gif = |url: &str| json!({ "id": 8041071659142944u64, "url": url, "preview": "https://static1.klipy.com/ii/a/b/c.webp", "width": 498, "height": 300 });
    let path = "/api/market/users/maya/messages";

    let (status, _) = market.ask("POST", path, Some(&sam), Some(json!({ "gif": gif("https://evil.example/a.gif") }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "only KLIPY's own addresses");
    let (_, list) = market.ask("GET", "/api/market/conversations", Some(&sam), None).await;
    assert!(list["conversations"].as_array().unwrap().is_empty(), "a refused GIF starts no conversation");

    // The first message may be a GIF, with no words.
    let (status, body) = market.ask("POST", path, Some(&sam), Some(json!({ "gif": gif("https://static.klipy.com/ii/a/b/c.webp") }))).await;
    assert_eq!(status, StatusCode::OK);
    let conversation = body["conversation"].as_i64().unwrap();
    assert_eq!((body["message"]["kind"].as_str(), body["message"]["body"].as_str()), (Some("gif"), Some("GIF")));
    let shown = json!({ "id": "8041071659142944", "url": "https://static.klipy.com/ii/a/b/c.webp", "preview": "https://static1.klipy.com/ii/a/b/c.webp", "width": 498, "height": 300 });
    assert_eq!(body["message"]["gif"], shown);

    let thread = format!("/api/market/conversations/{conversation}");
    let (status, _) = market.ask("POST", &format!("{thread}/messages"), Some(&maya), Some(json!({ "gif": gif("https://static2.klipy.com/ii/d/e/f.gif") }))).await;
    assert_eq!(status, StatusCode::OK);
    market.ask("POST", &format!("{thread}/messages"), Some(&maya), Some(json!({ "body": "Ha" }))).await;
    let (_, read) = market.ask("GET", &thread, Some(&sam), None).await;
    let messages = read["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[0]["gif"], shown);
    assert_eq!(messages[1]["gif"]["url"], "https://static2.klipy.com/ii/d/e/f.gif");
    assert!(messages[2].get("gif").is_none(), "words carry no GIF");
    assert_eq!(market.ask("POST", &format!("{thread}/messages"), Some(&maya), Some(json!({}))).await.0, StatusCode::BAD_REQUEST, "nothing to send");
}

#[tokio::test]
async fn direct_messages_take_reactions_and_replies_as_the_group_chat_does() {
    let market = Market::screened("stolen");
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let lea = sign_in_for_tests(&market.app, "Lea");
    let (_, body) = market.ask("POST", "/api/market/users/maya/messages", Some(&sam), Some(json!({ "body": "Are you coming to the meetup tonight?" }))).await;
    let conversation = body["conversation"].as_i64().unwrap();
    let first = body["message"]["id"].as_i64().unwrap();
    let thread = format!("/api/market/conversations/{conversation}");

    // A reply quotes what it answers; older apps still read its own words.
    let (status, body) = market.ask("POST", &format!("{thread}/messages"), Some(&maya), Some(json!({ "body": "Yes!", "reply_to": first }))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["message"]["body"], "Yes!");
    assert_eq!(body["message"]["reply_to"]["author_name"], "Sam");
    assert_eq!(body["message"]["reply_to"]["body"], "Are you coming to the meetup tonight?");
    let answer = body["message"]["id"].as_i64().unwrap();
    // Only a message of the same conversation.
    let (_, other) = market.ask("POST", "/api/market/users/lea/messages", Some(&sam), Some(json!({ "body": "hi" }))).await;
    let elsewhere = other["message"]["id"].as_i64().unwrap();
    let (status, _) = market.ask("POST", &format!("{thread}/messages"), Some(&maya), Some(json!({ "body": "?", "reply_to": elsewhere }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Reactions toggle, and both sides see who left them.
    let react = |id: i64| format!("{thread}/messages/{id}/react");
    let (status, body) = market.ask("POST", &react(answer), Some(&sam), Some(json!({ "emoji": "🔥" }))).await;
    assert_eq!((status, body["on"].as_bool()), (StatusCode::OK, Some(true)));
    market.ask("POST", &react(answer), Some(&maya), Some(json!({ "emoji": "🔥" }))).await;
    market.ask("POST", &react(first), Some(&maya), Some(json!({ "emoji": "👏" }))).await;
    let (_, read) = market.ask("GET", &thread, Some(&sam), None).await;
    let messages = read["messages"].as_array().unwrap();
    assert_eq!(messages[0]["reactions"], json!([{ "emoji": "👏", "count": 1, "me": false, "names": ["Maya"] }]));
    assert_eq!(messages[1]["reactions"], json!([{ "emoji": "🔥", "count": 2, "me": true, "names": ["Sam", "Maya"] }]));
    assert_eq!(messages[1]["reply_to"]["id"], first);
    let (_, body) = market.ask("POST", &react(answer), Some(&sam), Some(json!({ "emoji": "🔥" }))).await;
    assert_eq!(body["on"].as_bool(), Some(false), "a second tap takes it back");
    let (_, read) = market.ask("GET", &thread, Some(&maya), None).await;
    assert_eq!(read["messages"][1]["reactions"], json!([{ "emoji": "🔥", "count": 1, "me": true, "names": ["Maya"] }]));

    // Not an emoji, not one's conversation, or not its message: refused.
    assert_eq!(market.ask("POST", &react(answer), Some(&sam), Some(json!({ "emoji": "hi" }))).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(market.ask("POST", &react(answer), Some(&lea), Some(json!({ "emoji": "🔥" }))).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(market.ask("POST", &react(elsewhere), Some(&maya), Some(json!({ "emoji": "🔥" }))).await.0, StatusCode::BAD_REQUEST);
    // A message without reactions or a reply carries neither field.
    assert!(read["messages"][0].get("reply_to").is_none());
}

#[tokio::test]
async fn anyone_messages_anyone_by_name() {
    let market = Market::screened("stolen");
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let path = "/api/market/users/maya/messages";

    assert_eq!(market.ask("POST", path, None, Some(json!({ "body": "Hi" }))).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(market.ask("POST", path, Some(&maya), Some(json!({ "body": "Hi" }))).await.0, StatusCode::BAD_REQUEST, "not oneself");
    let (status, _) = market.ask("POST", "/api/market/users/nobody/messages", Some(&sam), Some(json!({ "body": "Hi" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = market.ask("POST", path, Some(&sam), Some(json!({ "body": "Want some stolen accounts?" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "screened");

    let (status, body) = market.ask("POST", path, Some(&sam), Some(json!({ "body": "Hi Maya" }))).await;
    assert_eq!(status, StatusCode::OK);
    let conversation = body["conversation"].as_i64().unwrap();
    assert_eq!((body["message"]["body"].as_str(), body["message"]["kind"].as_str()), (Some("Hi Maya"), Some("text")));
    let (_, again) = market.ask("POST", "/api/market/users/Sam/messages", Some(&maya), Some(json!({ "body": "Hi Sam" }))).await;
    assert_eq!(again["conversation"].as_i64(), Some(conversation), "the same conversation either way");

    let (_, list) = market.ask("GET", "/api/market/conversations", Some(&sam), None).await;
    let direct = &list["conversations"][0];
    assert_eq!((direct["id"].as_i64(), direct["with_name"].as_str()), (Some(conversation), Some("Maya")));
    assert!(direct["listing"].is_null() && direct["listing_title"].is_null() && direct["price"].is_null() && direct["pay_to"].is_null());
    let (status, read) = market.ask("GET", &format!("/api/market/conversations/{conversation}"), Some(&sam), None).await;
    assert_eq!((status, read["messages"].as_array().unwrap().len()), (StatusCode::OK, 2));
    assert!(read["conversation"]["listing"].is_null());
    let (status, _) = market
        .ask("POST", &format!("/api/market/conversations/{conversation}/request"), Some(&maya), Some(json!({ "amount": 5 })))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "payment requests need a listing");

    // Who may message: kept when an older app leaves it out, shown on /me,
    // and told to viewers of the profile.
    let (_, me) = market.ask("GET", "/api/market/me", Some(&maya), None).await;
    assert_eq!(me["account"]["messages_from"], "everyone");
    let (status, _) = market.ask("PUT", "/api/market/me", Some(&maya), Some(json!({ "name": "Maya", "messages_from": "anyone" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    market.ask("PUT", "/api/market/me", Some(&maya), Some(json!({ "name": "Maya", "messages_from": "nobody" }))).await;
    market.ask("PUT", "/api/market/me", Some(&maya), Some(json!({ "name": "Maya", "bio": "Hello" }))).await;
    let (_, me) = market.ask("GET", "/api/market/me", Some(&maya), None).await;
    assert_eq!(me["account"]["messages_from"], "nobody");
    let eve = sign_in_for_tests(&market.app, "Eve");
    let (_, profile) = market.ask("GET", "/api/market/users/Maya", Some(&eve), None).await;
    assert_eq!(profile["takes_messages"], false);
    let (status, body) = market.ask("POST", path, Some(&eve), Some(json!({ "body": "Hi" }))).await;
    assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some("Maya isn't taking new messages")));
    let (_, profile) = market.ask("GET", "/api/market/users/Maya", Some(&sam), None).await;
    assert_eq!(profile["takes_messages"], true, "Sam's conversation goes on");
    assert_eq!(market.ask("POST", path, Some(&sam), Some(json!({ "body": "Still there?" }))).await.0, StatusCode::OK);

    market.ask("POST", &format!("/api/market/conversations/{conversation}/block"), Some(&maya), Some(json!({ "block": true }))).await;
    let (status, body) = market.ask("POST", path, Some(&sam), Some(json!({ "body": "Hello?" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("not taking messages"), "{body}");
}

#[tokio::test]
async fn pressing_send_again_with_the_same_message_id_never_posts_twice() {
    let market = Market::screened("stolen");
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let path = "/api/market/users/maya/messages";
    let first = json!({ "body": "Hi Maya", "client_id": "a1-b2" });
    let (status, one) = market.ask("POST", path, Some(&sam), Some(first.clone())).await;
    assert_eq!(status, StatusCode::OK);
    let (status, two) = market.ask("POST", path, Some(&sam), Some(first)).await;
    assert_eq!((status, &two), (StatusCode::OK, &one), "the same answer again");
    let conversation = one["conversation"].as_i64().unwrap();
    let (_, read) = market.ask("GET", &format!("/api/market/conversations/{conversation}"), Some(&sam), None).await;
    assert_eq!(read["messages"].as_array().unwrap().len(), 1, "posted once");
    // A new id is a new message, and a refused one can be tried again.
    let (_, three) = market.ask("POST", path, Some(&sam), Some(json!({ "body": "Hi again", "client_id": "c3" }))).await;
    assert_ne!(three["message"]["id"], one["message"]["id"]);
    let bad = json!({ "body": "Want some stolen accounts?", "client_id": "d4" });
    assert_eq!(market.ask("POST", path, Some(&sam), Some(bad.clone())).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(market.ask("POST", path, Some(&sam), Some(bad)).await.0, StatusCode::BAD_REQUEST);
    let _ = maya;
}

#[tokio::test]
async fn a_message_goes_with_a_send_effect_its_sender_owns() {
    let market = Market::screened("stolen");
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let cypher = sign_in_for_tests(&market.app, "cyph3r");
    let path = "/api/market/users/maya/messages";
    // Not his, or not a send effect: refused, in words the app translates.
    let (status, body) = market.ask("POST", path, Some(&sam), Some(json!({ "body": "Hi", "effect": "send-confetti" }))).await;
    assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some("You don't have that effect yet.")));
    let (status, body) = market.ask("POST", path, Some(&sam), Some(json!({ "body": "Hi", "effect": "frame-eclipse" }))).await;
    assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some("That effect isn't in the shop.")));
    let (_, list) = market.ask("GET", "/api/market/conversations", Some(&sam), None).await;
    assert!(list["conversations"].as_array().unwrap().is_empty(), "nothing sent");
    // The free accounts have every one. Sent again with the same id, it's the same message.
    let boom = json!({ "body": "Hi Maya", "effect": "send-supernova", "client_id": "fx1" });
    let (status, one) = market.ask("POST", path, Some(&cypher), Some(boom.clone())).await;
    assert_eq!((status, one["message"]["effect"].as_str()), (StatusCode::OK, Some("send-supernova")));
    let (_, two) = market.ask("POST", path, Some(&cypher), Some(boom)).await;
    assert_eq!(two, one);
    let conversation = one["conversation"].as_i64().unwrap();
    let (_, plain) = market.ask("POST", &format!("/api/market/conversations/{conversation}/messages"), Some(&maya), Some(json!({ "body": "Wow" }))).await;
    assert!(plain["message"].get("effect").is_none());
    let (_, read) = market.ask("GET", &format!("/api/market/conversations/{conversation}"), Some(&maya), None).await;
    let effects: Vec<Value> = read["messages"].as_array().unwrap().iter().map(|m| m["effect"].clone()).collect();
    assert_eq!(effects, vec![json!("send-supernova"), Value::Null], "posted once, and only it plays");
}

#[tokio::test]
async fn a_seller_adds_pictures_to_a_listing() {
    let market = Market::screened("never");
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let (_, posted) = market.ask("POST", "/api/market/listings", Some(&maya), Some(logo())).await;
    let id = posted["listing"]["id"].as_i64().unwrap();
    let mut png = Vec::new();
    image::DynamicImage::new_rgb8(800, 800).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let upload = |token: &str| {
        let request = Request::builder()
            .method("POST")
            .uri(format!("/api/market/listings/{id}/pictures"))
            .header(header::COOKIE, format!("{COOKIE}={token}"))
            .body(Body::from(png.clone()))
            .unwrap();
        router(market.app.clone()).oneshot(request)
    };
    assert_eq!(upload(&sam).await.unwrap().status(), StatusCode::NOT_FOUND, "only the seller");
    let response = upload(&maya).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let picture = body["listing"]["pictures"][0].as_str().unwrap().to_string();
    let (_, shown) = market.ask("GET", "/api/market/listings", None, None).await;
    assert_eq!(shown["listings"][0]["pictures"][0], picture.as_str());
    let response = router(market.app.clone())
        .oneshot(Request::builder().uri(format!("/api/market/images/{picture}")).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let back = image::load_from_memory(&bytes).unwrap();
    assert_eq!((back.width(), back.height()), (orien_market::images::LISTING_WIDTH, orien_market::images::LISTING_HEIGHT));
    let (status, body) = market.ask("DELETE", &format!("/api/market/listings/{id}/pictures/{picture}"), Some(&maya), None).await;
    assert_eq!((status, body["listing"]["pictures"].as_array().unwrap().len()), (StatusCode::OK, 0));
}

/// The verified wallet a test account was made with.
async fn verified_wallet(market: &Market, token: &str) -> String {
    let (_, body) = market.ask("GET", "/api/market/me/wallet", Some(token), None).await;
    body["wallet"].as_str().unwrap().to_string()
}

/// A free account (it owns the whole Rays shop, the sticker pack too) with
/// an Orien, adopted as the app adopts one.
async fn sticker_sender(market: &Market) -> String {
    let token = sign_in_for_tests(&market.app, "cyph3r");
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    store_for_tests(&market.app, |store| {
        let id = store.account_by_name("cyph3r").unwrap().unwrap();
        store.pet_free(id, "adopt", 0, 0, at).unwrap();
    });
    token
}

#[tokio::test]
async fn orien_stickers_are_sent_in_every_chat_and_read_back() {
    let market = Market::screened("stolen");
    let cypher = sticker_sender(&market).await;
    let sam = sign_in_for_tests(&market.app, "Sam");
    let refusal = |body: &Value| body["error"].as_str().unwrap_or_default().to_string();

    // The group chat. Only with the pack, on its own, and one of its moods.
    let room = "/api/market/room/messages";
    let (status, body) = market.ask("POST", room, Some(&sam), Some(json!({ "sticker": "love" }))).await;
    assert_eq!((status, refusal(&body).as_str()), (StatusCode::BAD_REQUEST, "Get the Orien sticker pack in the Rays shop first."));
    let (status, body) = market.ask("POST", room, Some(&cypher), Some(json!({ "sticker": "love", "body": "hi" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, body) = market.ask("POST", room, Some(&cypher), Some(json!({ "sticker": "dance" }))).await;
    assert_eq!((status, refusal(&body).as_str()), (StatusCode::BAD_REQUEST, "That sticker isn't in the pack."));
    let (status, body) = market.ask("POST", room, Some(&cypher), Some(json!({ "sticker": "love", "body": "" }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let id = body["id"].as_i64().unwrap();
    let (_, page) = market.ask("GET", room, Some(&sam), None).await;
    let sent = page["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap().clone();
    assert_eq!(sent["body"], "🥰 Orien sticker");
    assert_eq!((sent["sticker"]["pack"].as_str(), sent["sticker"]["mood"].as_str()), (Some("orien"), Some("love")));
    assert_eq!((sent["sticker"]["stage"].as_str(), sent["sticker"]["outfit"].clone()), (Some("Visitor"), Value::Null));
    assert!(sent["sticker"]["seed"].is_i64());
    let (status, body) = market.ask("PUT", &format!("{room}/{id}"), Some(&cypher), Some(json!({ "body": "changed" }))).await;
    assert_eq!((status, refusal(&body).as_str()), (StatusCode::BAD_REQUEST, "Stickers can't be edited."));

    // A direct message, the first one to someone and in reply.
    let (status, body) = market.ask("POST", "/api/market/users/Sam/messages", Some(&cypher), Some(json!({ "sticker": "haha" }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!((body["message"]["kind"].as_str(), body["message"]["body"].as_str()), (Some("text"), Some("😂 Orien sticker")));
    assert_eq!(body["message"]["sticker"]["mood"], "haha");
    let conversation = body["conversation"].as_i64().unwrap();
    let thread = format!("/api/market/conversations/{conversation}");
    let (status, body) = market.ask("POST", &format!("{thread}/messages"), Some(&sam), Some(json!({ "sticker": "sad" }))).await;
    assert_eq!((status, refusal(&body).as_str()), (StatusCode::BAD_REQUEST, "Get the Orien sticker pack in the Rays shop first."));
    market.ask("POST", &format!("{thread}/messages"), Some(&sam), Some(json!({ "body": "ha" }))).await;
    let (_, read) = market.ask("GET", &thread, Some(&sam), None).await;
    let messages = read["messages"].as_array().unwrap();
    assert_eq!((messages[0]["sticker"]["mood"].as_str(), messages[1].get("sticker")), (Some("haha"), None));
    let first = messages[0]["id"].as_i64().unwrap();
    let (status, body) = market.ask("PUT", &format!("{thread}/messages/{first}"), Some(&cypher), Some(json!({ "body": "changed" }))).await;
    assert_eq!((status, refusal(&body).as_str()), (StatusCode::BAD_REQUEST, "Stickers can't be edited."));

    // A private group.
    let (status, body) = market.ask("POST", "/api/market/groups", Some(&cypher), Some(json!({ "name": "Night shift", "members": ["Sam"] }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let group = format!("/api/market/groups/{}", body["id"].as_i64().unwrap());
    let (status, body) = market.ask("POST", &format!("{group}/messages"), Some(&cypher), Some(json!({ "sticker": "cool", "reply_to": null }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let id = body["id"].as_i64().unwrap();
    let (_, page) = market.ask("GET", &group, Some(&sam), None).await;
    let sent = page["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap().clone();
    assert_eq!((sent["body"].as_str(), sent["sticker"]["mood"].as_str()), (Some("😎 Orien sticker"), Some("cool")));
    let (status, _) = market.ask("PUT", &format!("{group}/messages/{id}"), Some(&cypher), Some(json!({ "body": "changed" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = market.ask("DELETE", &format!("{group}/messages/{id}"), Some(&cypher), None).await;
    assert_eq!(status, StatusCode::OK);
    let (_, page) = market.ask("GET", &group, Some(&sam), None).await;
    let gone = page["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap().clone();
    assert_eq!((gone["kind"].as_str(), gone.get("sticker")), (Some("deleted"), None));
}

#[tokio::test]
async fn swap_offers_go_on_the_board_and_are_taken_through_requests() {
    let market = Market::new();
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let (status, _) = market.ask("POST", "/api/market/swaps", None, Some(json!({ "orn": 1, "sats": 20000 }))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // New offers come from one of the seller's verified wallets.
    let refused = "Verify this wallet on your Orien Network profile before offering a swap from it.";
    let (status, body) = market.ask("POST", "/api/market/swaps", Some(&maya), Some(json!({ "swap_version": 5, "orn": 500_000_000_000u64, "sats": 1_000_000 }))).await;
    assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some(refused)), "no wallet named");
    let (status, body) = market.ask("POST", "/api/market/swaps", Some(&maya), Some(json!({ "swap_version": 5, "orn": 500_000_000_000u64, "sats": 1_000_000, "wallet": "cd".repeat(32) }))).await;
    assert_eq!((status, body["error"].as_str()), (StatusCode::BAD_REQUEST, Some(refused)), "not verified");
    let sams_wallet = verified_wallet(&market, &sam).await;
    let (status, _) = market.ask("POST", "/api/market/swaps", Some(&maya), Some(json!({ "swap_version": 5, "orn": 500_000_000_000u64, "sats": 1_000_000, "wallet": sams_wallet }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "someone else's verified wallet");
    let wallet = verified_wallet(&market, &maya).await;
    let (status, body) = market.ask("POST", "/api/market/swaps", Some(&maya), Some(json!({ "swap_version": 5, "orn": 500_000_000_000u64, "sats": 1_000_000, "wallet": wallet }))).await;
    assert_eq!(status, StatusCode::CREATED);
    let id = body["offer"]["id"].as_i64().unwrap();
    let (_, board) = market.ask("GET", "/api/market/swaps", None, None).await;
    assert_eq!(board["offers"][0]["seller_name"], "Maya");
    assert_eq!(board["bitcoin"]["usd"], 65_000.0, "with Bitcoin's dollar price");
    let (status, history) = market.ask("GET", "/api/market/swaps/history", None, None).await;
    assert_eq!((status, history), (StatusCode::OK, json!({ "last": null, "swaps": [], "more": false, "since": orien_market::swaps::TRADES_SINCE })), "public, and empty with no swap done");

    let mayas_phone = "ab".repeat(32);
    market.ask("POST", "/api/market/push/register", Some(&maya), Some(json!({ "token": mayas_phone, "addresses": [] }))).await;
    // Maya's wallet isn't open: the offer shows so, and can't be taken.
    assert_eq!(board["offers"][0]["seller_online"], false);
    let (status, body) = market.ask("POST", &format!("/api/market/swaps/{id}/take"), Some(&sam), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "The seller's Orien Wallet isn't open right now, so this swap can't start. Try again later.");
    // Her wallet asks about its swaps, as it does every few seconds while open.
    market.ask("GET", "/api/market/swaps/mine", Some(&maya), None).await;
    let (_, board) = market.ask("GET", "/api/market/swaps", None, None).await;
    assert_eq!(board["offers"][0]["seller_online"], true);
    let (status, body) = market.ask("POST", &format!("/api/market/swaps/{id}/take"), Some(&sam), None).await;
    assert_eq!((status, body["swap"]["offer"]["state"].as_str()), (StatusCode::OK, Some("held")));
    let notebook = Notebook::default();
    assert_eq!(orien_market::push::check_once(&market.app, &notebook).unwrap(), 1, "the seller's phone hears");
    let told: Value = serde_json::from_str(&notebook.0.lock().unwrap()[0].2).unwrap();
    assert_eq!((told["aps"]["alert"]["body"].as_str(), told["swap"].as_i64()), (Some("Sam took your offer of 500 ORN"), Some(id)));
    let (status, _) = market.ask("POST", &format!("/api/market/swaps/{id}/take"), Some(&sam), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "already held");
    let (_, mine) = market.ask("GET", "/api/market/swaps/mine", Some(&maya), None).await;
    assert_eq!((mine["swaps"][0]["selling"].as_bool(), mine["swaps"][0]["taker_name"].as_str()), (Some(true), Some("Sam")));
    let (status, _) = market.ask("POST", &format!("/api/market/swaps/{id}/offer"), Some(&maya), Some(json!({ "code": "orien-offer:junk" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = market.ask("POST", &format!("/api/market/swaps/{id}/close"), Some(&maya), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "a held offer cannot be withdrawn");

    // Unfunded buy offers via /api/market/swaps are strictly refused.
    let (status, _) = market
        .ask(
            "POST",
            "/api/market/swaps",
            Some(&sam),
            Some(json!({ "side": "buy", "coin": "sol", "orn": 100_000_000_000u64, "lamports": 50_000_000u64, "address": "ab".repeat(32) })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "unfunded buy offers are refused");
}

#[tokio::test]
async fn funded_buy_orders_verify_on_chain_settle_automatically_and_never_leak_secret() {
    use orien_market::orders::{FakeOrderChain, settle_once};
    use orien_swap::order::{OrderAccount, OrderTerms, STATE_FILLED, STATE_OPEN};
    use orien_swap::solana;

    const ORN: u64 = 1_000_000_000;
    const SOL: u64 = 1_000_000_000;
    let now_unix = 1_800_000_000i64;
    let payments = Arc::new(Fake::default());
    *payments.epoch.lock().unwrap() = 300;
    let chain = Arc::new(FakeOrderChain::new(now_unix));
    let app = App::new(
        Store::in_memory().unwrap(),
        folder(),
        "https://orien.network",
        true,
        Mailer::log_only(),
        Screener::off(),
        payments.clone(),
        MARKET,
    )
    .unwrap()
    .with_prices(Prices::fixed_for_tests(65_000.0))
    .with_order_chain(chain.clone())
    .with_max_order_lamports(5 * SOL);
    let market = Market { app: Arc::new(app) };
    let sam = sign_in_for_tests(&market.app, "Sam"); // buyer
    let maya = sign_in_for_tests(&market.app, "Maya"); // seller

    let secret = [0x55u8; 32];
    let hash = orien_ledger::types::lock_hash(&secret);
    let secret_hex = hex::encode(secret);
    let buyer_orien = [0xabu8; 32];
    let buyer_orien_id = orien_crypto::Hash32(buyer_orien);
    let seller_orien = [0xcdu8; 32];
    let seller_orien_id = orien_crypto::Hash32(seller_orien);
    let order_pk = [0x11u8; 32];
    let buyer_sol = [0x22u8; 32];
    let seller_sol = [0x33u8; 32];
    let order_pubkey = solana::text(&order_pk);

    // Put an open funded order on FakeOrderChain.
    let acct = OrderAccount {
        state: STATE_OPEN,
        terms: OrderTerms {
            hash,
            buyer: buyer_sol,
            authority: buyer_sol,
            buyer_orien,
            orn_amount: 100 * ORN,
            amount: SOL / 2,
            expiry: now_unix + 7 * 24 * 3600,
            min_bond: 0,
            max_fill_window: 4 * 3600,
        },
        base_lamports: SOL / 2 + 1_752_600,
        seller: [0u8; 32],
        fill_deadline: 0,
    };
    chain.orders.lock().unwrap().insert(order_pk, acct.clone());

    // Wrong secret is refused.
    let (status, _) = market
        .ask("POST", "/api/market/orders", Some(&sam), Some(json!({ "order_pubkey": order_pubkey, "secret": hex::encode([0x99u8; 32]) })))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "wrong secret refused");

    // Over per-order cap (> 5 SOL) is refused.
    let big_pk = [0x44u8; 32];
    let mut big_acct = acct.clone();
    big_acct.terms.amount = 6 * SOL;
    chain.orders.lock().unwrap().insert(big_pk, big_acct);
    let (status, _) = market
        .ask("POST", "/api/market/orders", Some(&sam), Some(json!({ "order_pubkey": solana::text(&big_pk), "secret": secret_hex })))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "over SOL cap refused");

    // Valid funded buy order succeeds and NEVER leaks secret in any response.
    let (status, created) = market
        .ask("POST", "/api/market/orders", Some(&sam), Some(json!({ "order_pubkey": order_pubkey, "secret": secret_hex })))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert!(!created.to_string().contains(&secret_hex), "secret must never be returned");
    let order_id = created["order"]["id"].as_i64().unwrap();

    // Hidden from old clients (without sides=buy), shown with sides=sell,buy as funded & online.
    let (_, old_board) = market.ask("GET", "/api/market/swaps?coins=sol", None, None).await;
    assert!(old_board["offers"].as_array().unwrap().is_empty());
    let (_, full_board) = market.ask("GET", "/api/market/swaps?coins=sol&sides=sell,buy", None, None).await;
    assert!(!full_board.to_string().contains(&secret_hex));
    assert_eq!(full_board["order_program"], orien_swap::order::DEVNET_ORDER_PROGRAM);
    let bid = &full_board["offers"][0];
    assert_eq!((bid["id"].as_i64(), bid["side"].as_str(), bid["funded"].as_bool(), bid["seller_online"].as_bool()), (Some(order_id), Some("buy"), Some(true), Some(true)));

    // Seller with 0 SOL can reserve via /reserve (refused if short on ORN, succeeds with enough ORN).
    let short_orien = [0xeeu8; 32];
    payments.spendable.lock().unwrap().push((orien_crypto::Hash32(short_orien), 50 * ORN));
    let (status, _) = market
        .ask("POST", &format!("/api/market/orders/{order_id}/reserve"), Some(&maya), Some(json!({ "seller_sol": solana::text(&seller_sol), "wallet": hex::encode(short_orien) })))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "cannot reserve without enough ORN");
    payments.spendable.lock().unwrap().push((seller_orien_id, 200 * ORN));
    let (status, res) = market
        .ask("POST", &format!("/api/market/orders/{order_id}/reserve"), Some(&maya), Some(json!({ "seller_sol": solana::text(&seller_sol), "wallet": hex::encode(seller_orien) })))
        .await;
    assert_eq!(status, StatusCode::OK, "reserve relays fill on Solana: {res}");
    assert_eq!(chain.orders.lock().unwrap().get(&order_pk).unwrap().state, STATE_FILLED);

    // Seller fills on Solana WITHOUT locking ORN on Orien: refused, secret never used!
    let (status, _) = market
        .ask("POST", &format!("/api/market/orders/{order_id}/fill"), Some(&maya), Some(json!({ "lock_from": hex::encode(seller_orien), "lock_seq": 7 })))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "must not accept fill without proven ORN lock");
    assert!(chain.claims.lock().unwrap().is_empty(), "secret must not be released without ORN lock");

    // Seller locks the WRONG amount on Orien: still refused!
    payments.locks.lock().unwrap().push((
        seller_orien_id,
        7,
        orien_ledger::Escrow { to: buyer_orien_id, amount: 50 * ORN, hash, until: 305 },
    ));
    let (status, _) = market
        .ask("POST", &format!("/api/market/orders/{order_id}/fill"), Some(&maya), Some(json!({ "lock_from": hex::encode(seller_orien), "lock_seq": 7 })))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "wrong ORN amount refused");
    assert!(chain.claims.lock().unwrap().is_empty());

    // Seller locks the EXACT ORN on Orien for buyer_orien with hash H: accepted and auto-settled!
    payments.locks.lock().unwrap().push((
        seller_orien_id,
        8,
        orien_ledger::Escrow { to: buyer_orien_id, amount: 100 * ORN, hash, until: 305 },
    ));
    let (status, body) = market
        .ask("POST", &format!("/api/market/orders/{order_id}/fill"), Some(&maya), Some(json!({ "lock_from": hex::encode(seller_orien), "lock_seq": 8 })))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // Run settlement deterministically (background task may also run it; idempotent).
    let _ = settle_once(&market.app).unwrap();
    assert_eq!(payments.claimed_locks.lock().unwrap().len(), 1, "server claimed ORN for buyer");
    assert_eq!(payments.claimed_locks.lock().unwrap()[0].2, buyer_orien_id);
    assert_eq!(chain.claims.lock().unwrap().len(), 1, "server relayed SOL claim to seller");
    assert_eq!(chain.claims.lock().unwrap()[0].1, seller_sol);

    let (_, mine) = market.ask("GET", "/api/market/orders/mine", Some(&sam), None).await;
    assert!(!mine.to_string().contains(&secret_hex));
    assert_eq!(mine["orders"][0]["state"], "done");
    assert_eq!(mine["orders"][0]["orn_claimed"], true);
    assert_eq!(mine["orders"][0]["sol_claimed"], true);

    // Cancelled order syncs cleanly.
    let order_pk2 = [0x77u8; 32];
    chain.orders.lock().unwrap().insert(order_pk2, acct.clone());
    let (_, c2) = market
        .ask("POST", "/api/market/orders", Some(&sam), Some(json!({ "order_pubkey": solana::text(&order_pk2), "secret": secret_hex })))
        .await;
    let id2 = c2["order"]["id"].as_i64().unwrap();
    chain.orders.lock().unwrap().remove(&order_pk2);
    let (status, synced) = market.ask("POST", &format!("/api/market/orders/{id2}/sync"), Some(&sam), None).await;
    assert_eq!((status, synced["order"]["state"].as_str()), (StatusCode::OK, Some("cancelled")));

    // Lapsed fill -> settle_once relays reopen -> returns to open on board.
    let order_pk3 = [0x88u8; 32];
    let mut acct3 = acct.clone();
    acct3.terms.expiry = now_unix + 7 * 24 * 3600;
    chain.orders.lock().unwrap().insert(order_pk3, acct3.clone());
    let (_, c3) = market
        .ask("POST", "/api/market/orders", Some(&sam), Some(json!({ "order_pubkey": solana::text(&order_pk3), "secret": secret_hex })))
        .await;
    let id3 = c3["order"]["id"].as_i64().unwrap();
    let deadline3 = now_unix + 3600;
    {
        let mut map = chain.orders.lock().unwrap();
        let o = map.get_mut(&order_pk3).unwrap();
        o.state = STATE_FILLED;
        o.seller = seller_sol;
        o.fill_deadline = deadline3;
    }
    // Simulate a filled row whose ORN was never claimed before fill_deadline elapsed.
    payments.locks.lock().unwrap().push((
        seller_orien_id,
        99,
        orien_ledger::Escrow { to: buyer_orien_id, amount: 100 * ORN, hash, until: 305 },
    ));
    store_for_tests(&market.app, |s| {
        s.mark_funded_filled(id3, 1, &solana::text(&seller_sol), &hex::encode(seller_orien), 99, deadline3, None).unwrap();
    });
    *chain.clock.lock().unwrap() = deadline3 + 1;
    let _ = settle_once(&market.app).unwrap();
    assert!(chain.reopens.lock().unwrap().is_empty(), "not while Orien may still let the lock be claimed");
    *payments.epoch.lock().unwrap() = 305;
    let _ = settle_once(&market.app).unwrap();
    assert_eq!(chain.reopens.lock().unwrap().as_slice(), &[order_pk3], "server relayed reopen on lapsed fill");
    let reopened = store_for_tests(&market.app, |s| s.funded_order(id3).unwrap().unwrap());
    assert_eq!(reopened.state, "open");

    // Expired order -> settle_once relays expire -> closed as expired.
    *chain.clock.lock().unwrap() = acct3.terms.expiry + 1;
    let _ = settle_once(&market.app).unwrap();
    assert_eq!(chain.expires.lock().unwrap().as_slice(), &[order_pk3], "server relayed expire after expiry");
    let expired = store_for_tests(&market.app, |s| s.funded_order(id3).unwrap().unwrap());
    assert_eq!(expired.state, "expired");

    // Finished funded buy order is priced (either automatically by the background task or via price_funded_order) and appears in public swap history.
    store_for_tests(&market.app, |s| s.price_funded_order(order_id, 75.0).unwrap());
    let (status, history) = market.ask("GET", "/api/market/swaps/history", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(history["swaps"].as_array().unwrap().len(), 1);
    assert_eq!(history["swaps"][0]["coin"], "sol");
    assert!(history["swaps"][0]["usd"].as_f64().unwrap() > 0.0);
}

#[tokio::test]
async fn an_offer_whose_wallet_no_longer_holds_the_orn_leaves_the_board() {
    const ORN: u64 = 1_000_000_000;
    let payments = Arc::new(Fake::default());
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), payments.clone(), MARKET);
    let market = Market { app: Arc::new(app.unwrap().with_prices(Prices::fixed_for_tests(65_000.0))) };
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let wallet = verified_wallet(&market, &maya).await;
    let id = |hex: &str| orien_crypto::Hash32(hex::decode(hex).unwrap().try_into().unwrap());
    let offer = |orn: u64| json!({ "swap_version": 5, "orn": orn, "sats": 1_000_000, "wallet": wallet, "payout": "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq" });
    let (status, body) = market.ask("POST", "/api/market/swaps", Some(&maya), Some(offer(500 * ORN))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let big = body["offer"]["id"].as_i64().unwrap();
    let (_, body) = market.ask("POST", "/api/market/swaps", Some(&maya), Some(offer(100 * ORN))).await;
    let small = body["offer"]["id"].as_i64().unwrap();
    // An old offer naming no wallet, from before they had to, stays as before.
    let maya_id = store_for_tests(&market.app, |s| s.account_id_for_tests("Maya"));
    let old = store_for_tests(&market.app, |s| s.post_swap(maya_id, 900 * ORN, 1_000_000).unwrap().id);

    // The wallet holds 200 ORN: the 500 ORN offer leaves the board, the 100 stays.
    payments.spendable.lock().unwrap().push((id(&wallet), 200 * ORN));
    market.ask("GET", "/api/market/swaps/mine", Some(&maya), None).await;
    let (_, board) = market.ask("GET", "/api/market/swaps", None, None).await;
    let shown: Vec<i64> = board["offers"].as_array().unwrap().iter().map(|o| o["id"].as_i64().unwrap()).collect();
    assert!(!shown.contains(&big) && shown.contains(&small) && shown.contains(&old), "{shown:?}");
    let (status, body) = market.ask("POST", &format!("/api/market/swaps/{big}/take"), Some(&sam), Some(json!({ "address": "ab".repeat(32), "swap_version": 3 }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "That offer isn't available any more: the seller's wallet no longer holds enough ORN.");

    // Its seller sees which offer their wallet can't cover.
    let (_, mine) = market.ask("GET", "/api/market/swaps/mine", Some(&maya), None).await;
    let flag = |offer: i64| mine["swaps"].as_array().unwrap().iter().find(|s| s["offer"]["id"] == offer).unwrap()["short_of_orn"].clone();
    assert_eq!((flag(big), flag(small), flag(old)), (json!(true), json!(false), json!(false)));
    let (_, theirs) = market.ask("GET", "/api/market/swaps/mine", Some(&sam), None).await;
    assert!(theirs["swaps"].as_array().unwrap().is_empty());

    // The smaller one can still be taken.
    let (status, _) = market.ask("POST", &format!("/api/market/swaps/{small}/take"), Some(&sam), Some(json!({ "address": "ab".repeat(32), "swap_version": 3 }))).await;
    assert_eq!(status, StatusCode::OK);
    // Maya's wallet then can't lock it after all: it withdraws the taken
    // offer, which only works so, and Sam isn't counted for it.
    let close = format!("/api/market/swaps/{small}/close");
    assert_eq!(market.ask("POST", &close, Some(&maya), None).await.0, StatusCode::BAD_REQUEST, "held, so not without short");
    assert_eq!(market.ask("POST", &close, Some(&sam), Some(json!({ "short": true }))).await.0, StatusCode::BAD_REQUEST, "only the seller");
    assert_eq!(market.ask("POST", &close, Some(&maya), Some(json!({ "short": true }))).await.0, StatusCode::OK);
    let (_, theirs) = market.ask("GET", "/api/market/swaps/mine", Some(&sam), None).await;
    assert!(theirs["swaps"].as_array().unwrap().is_empty(), "closed offers leave his list");
    let lapses = store_for_tests(&market.app, |s| s.lapses_for_tests());
    assert_eq!(lapses, 0, "the buyer isn't counted");
}

#[tokio::test]
async fn the_contact_form_sends_and_keeps_floods_and_bad_messages_out() {
    let market = Market::new();
    let message = |email: &str, text: &str| json!({ "name": "Ada", "email": email, "message": text });
    let (status, answer) = market.ask("POST", "/api/market/contact", None, Some(message("ada@example.com", "Hello, I have a question about mining."))).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["sent"], true);

    let (status, _) = market.ask("POST", "/api/market/contact", None, Some(message("ada@example.com", "hi"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "too short");
    let (status, _) = market.ask("POST", "/api/market/contact", None, Some(message("not an email", "Hello there, a question."))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "not an email");

    // A program filling in the hidden field is told it worked, and nothing counts.
    let mut trap = message("bot@example.com", "Buy cheap things here now!");
    trap["website"] = json!("https://spam.example");
    let (status, _) = market.ask("POST", "/api/market/contact", None, Some(trap)).await;
    assert_eq!(status, StatusCode::OK);

    for _ in 0..2 {
        let (status, _) = market.ask("POST", "/api/market/contact", None, Some(message("ada@example.com", "Another question for you."))).await;
        assert_eq!(status, StatusCode::OK);
    }
    let (status, answer) = market.ask("POST", "/api/market/contact", None, Some(message("ada@example.com", "And yet another question."))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(answer["error"].as_str().unwrap().contains("too many"), "{answer}");
}

/// Notifications written down instead of sent to Apple.
#[derive(Default)]
struct Notebook(std::sync::Mutex<Vec<(String, bool, String)>>, std::sync::atomic::AtomicBool);

impl orien_market::push::Notify for Notebook {
    fn notify(&self, token: &str, sandbox: bool, payload: &str) -> orien_market::push::Sent {
        self.0.lock().unwrap().push((token.into(), sandbox, payload.into()));
        if self.1.load(std::sync::atomic::Ordering::Relaxed) { orien_market::push::Sent::Gone } else { orien_market::push::Sent::Delivered }
    }
}

#[tokio::test]
async fn android_phones_register_with_firebase_tokens() {
    use orien_market::push::check_once;
    use orien_market::wallets::Incoming;
    let payments = Arc::new(Fake::default());
    *payments.epoch.lock().unwrap() = 30;
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), payments.clone(), MARKET);
    let market = Market { app: Arc::new(app.unwrap().with_prices(Prices::fixed_for_tests(65_000.0))) };
    let phone = "eXaMpLe:APA91bF-Token_".repeat(6);
    let wallet = "cd".repeat(32);
    let (status, body) = market.ask("POST", "/api/market/push/register", None, Some(json!({ "token": phone, "platform": "android", "addresses": [wallet] }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _) = market.ask("POST", "/api/market/push/register", None, Some(json!({ "token": phone, "addresses": [wallet] }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "not an Apple token");
    let notebook = Notebook::default();
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 0);
    let id = orien_crypto::Hash32(hex::decode(&wallet).unwrap().try_into().unwrap());
    let from = orien_crypto::Hash32([7; 32]);
    payments.payments.lock().unwrap().push((id, Incoming { from, amount: 25_000_000_000, epoch: 30 }));
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 1);
    assert_eq!(notebook.0.lock().unwrap()[0].0, format!("fcm:{phone}"), "case kept, marked as Android's");
    let (status, _) = market.ask("POST", "/api/market/push/unregister", None, Some(json!({ "token": phone, "platform": "android" }))).await;
    assert_eq!(status, StatusCode::OK);
    payments.payments.lock().unwrap().push((id, Incoming { from, amount: 1_000_000_000, epoch: 30 }));
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 0, "forgotten");
}

#[tokio::test]
async fn phones_hear_about_payments_to_their_wallets_once() {
    use orien_market::push::check_once;
    use orien_market::wallets::Incoming;
    let payments = Arc::new(Fake::default());
    *payments.epoch.lock().unwrap() = 30;
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), payments.clone(), MARKET);
    let market = Market { app: Arc::new(app.unwrap().with_prices(Prices::fixed_for_tests(65_000.0))) };
    let phone = "ab".repeat(32);
    let wallet = "cd".repeat(32);
    let other = "ef".repeat(32);
    let id = |hex: &str| orien_crypto::Hash32(hex::decode(hex).unwrap().try_into().unwrap());
    let pay = |to: &str, amount: u64| payments.payments.lock().unwrap().push((id(to), Incoming { from: id(&other), amount, epoch: 30 }));

    // Already there when the phone registers: not told about.
    pay(&wallet, 5_000_000_000);
    let (status, body) = market.ask("POST", "/api/market/push/register", None, Some(json!({ "token": phone, "sandbox": true, "addresses": [wallet, wallet.to_uppercase()] }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["addresses"], 1, "the same address twice is one");
    let notebook = Notebook::default();
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 0);

    // A new payment: told once, to the phone, as a sandbox build.
    pay(&wallet, 25_000_000_000);
    pay(&other, 1_000_000_000);
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 1);
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 0, "not twice");
    let sent = notebook.0.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].0.as_str(), sent[0].1), (phone.as_str(), true));
    let payload: Value = serde_json::from_str(&sent[0].2).unwrap();
    assert_eq!(payload["aps"]["alert"]["body"], "You received 25 ORN");
    assert_eq!(payload["address"], wallet);

    // Bad requests are refused in words.
    let too_many: Vec<String> = (0..51).map(|i| format!("{i:064x}")).collect();
    for bad in [json!({ "token": "nothex", "addresses": [] }), json!({ "token": phone, "addresses": ["123"] }), json!({ "token": phone, "addresses": too_many })] {
        let (status, body) = market.ask("POST", "/api/market/push/register", None, Some(bad)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }

    // Apple says the phone is gone: it is forgotten.
    notebook.1.store(true, std::sync::atomic::Ordering::Relaxed);
    pay(&wallet, 2_000_000_000);
    check_once(&market.app, &notebook).unwrap();
    notebook.1.store(false, std::sync::atomic::Ordering::Relaxed);
    pay(&wallet, 3_000_000_000);
    let before = notebook.0.lock().unwrap().len();
    check_once(&market.app, &notebook).unwrap();
    assert_eq!(notebook.0.lock().unwrap().len(), before, "a forgotten phone hears nothing");

    // Registering again, then unregistering, ends it too.
    market.ask("POST", "/api/market/push/register", None, Some(json!({ "token": phone, "sandbox": false, "addresses": [wallet] }))).await;
    check_once(&market.app, &notebook).unwrap();
    let (status, _) = market.ask("POST", "/api/market/push/unregister", None, Some(json!({ "token": phone }))).await;
    assert_eq!(status, StatusCode::OK);
    pay(&wallet, 4_000_000_000);
    let before = notebook.0.lock().unwrap().len();
    check_once(&market.app, &notebook).unwrap();
    assert_eq!(notebook.0.lock().unwrap().len(), before);
}

#[tokio::test]
async fn phones_hear_about_mining_rewards_merged() {
    use orien_market::push::check_once;
    let payments = Arc::new(Fake::default());
    *payments.epoch.lock().unwrap() = 30;
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), payments.clone(), MARKET);
    let market = Market { app: Arc::new(app.unwrap().with_prices(Prices::fixed_for_tests(65_000.0))) };
    let (phone, miner) = ("ab".repeat(32), "cd".repeat(32));
    let id = orien_crypto::Hash32(hex::decode(&miner).unwrap().try_into().unwrap());
    let mine = |amount: u64, epoch: u64| payments.mined.lock().unwrap().push((id, amount, epoch));

    mine(9_000_000_000, 30);
    market.ask("POST", "/api/market/push/register", None, Some(json!({ "token": phone, "sandbox": true, "addresses": [miner] }))).await;
    let notebook = Notebook::default();
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 0, "rewards from before registering are not told");

    // Muting "received" leaves mining alone; muting "mining" stops it.
    market.ask("POST", "/api/market/push/register", None, Some(json!({ "token": phone, "sandbox": true, "addresses": [miner], "mute": ["received", "mining"] }))).await;
    mine(1_000_000_000, 30);
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 0, "mining muted");
    market.ask("POST", "/api/market/push/register", None, Some(json!({ "token": phone, "sandbox": true, "addresses": [miner], "mute": ["received"] }))).await;

    // Two rewards seen at once: one notification with their sum.
    mine(4_000_000_000, 30);
    mine(8_004_000_000, 31);
    *payments.epoch.lock().unwrap() = 31;
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 1);
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 0, "not twice");
    let sent = notebook.0.lock().unwrap().clone();
    let payload: Value = serde_json::from_str(&sent[0].2).unwrap();
    assert_eq!(payload["aps"]["alert"]["title"], "Orien Wallet");
    assert_eq!(payload["aps"]["alert"]["body"], "You mined 12 ORN");
    assert_eq!(payload["address"], miner);
}

#[tokio::test]
async fn wallets_on_older_swap_rules_cannot_take_once_the_gate_is_on() {
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), Arc::new(Fake::default()), MARKET)
        .unwrap()
        .with_prices(Prices::fixed_for_tests(65_000.0))
        .with_min_swap_version(2);
    let market = Market { app: Arc::new(app) };
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let wallet = verified_wallet(&market, &maya).await;
    let (_, body) = market.ask("POST", "/api/market/swaps", Some(&maya), Some(json!({ "swap_version": 5, "orn": 5_000_000_000u64, "sats": 15_000, "wallet": wallet }))).await;
    let id = body["offer"]["id"].as_i64().unwrap();
    let buyer = "bb".repeat(32);
    let path = format!("/api/market/swaps/{id}/take");
    market.ask("GET", "/api/market/swaps/mine", Some(&maya), None).await;
    let (status, body) = market.ask("POST", &path, Some(&sam), Some(json!({ "address": buyer }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("update Orien Wallet"), "{body}");
    let (status, body) = market.ask("POST", &path, Some(&sam), Some(json!({ "address": buyer, "swap_version": 2 }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn sol_offers_are_shown_and_taken_only_by_wallets_that_know_them() {
    use orien_swap::sol::{SolOffer, SolReply};
    use orien_swap::swap::LockRef;
    let market = Market::new();
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let payout = "99zcMPAgZwXxoLDwor424zro9BGMATTsMk8djqov2qKf";
    let wallet = verified_wallet(&market, &maya).await;
    // Too small, or with no payout address: refused in words.
    let (status, _) = market.ask("POST", "/api/market/swaps", Some(&maya), Some(json!({ "swap_version": 5, "coin": "sol", "orn": 5_000_000_000u64, "lamports": 1000, "payout": payout, "wallet": wallet }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = market.ask("POST", "/api/market/swaps", Some(&maya), Some(json!({ "swap_version": 5, "coin": "sol", "orn": 5_000_000_000u64, "lamports": 200_000_000u64, "wallet": wallet }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = market.ask("POST", "/api/market/swaps", Some(&maya), Some(json!({ "swap_version": 5, "coin": "sol", "orn": 5_000_000_000u64, "lamports": 200_000_000u64, "payout": payout, "wallet": wallet }))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!((body["offer"]["coin"].as_str(), body["offer"]["lamports"].as_u64(), body["offer"]["sats"].as_u64()), (Some("sol"), Some(200_000_000), Some(0)));
    let id = body["offer"]["id"].as_i64().unwrap();
    market.ask("POST", "/api/market/swaps", Some(&maya), Some(json!({ "swap_version": 5, "orn": 1_000_000_000u64, "sats": 20_000, "wallet": wallet }))).await;

    // Wallets from before SOL swaps see Bitcoin only; newer ones ask for both, SOL first.
    let (_, board) = market.ask("GET", "/api/market/swaps", None, None).await;
    assert!(board["offers"].as_array().unwrap().iter().all(|o| o["coin"] == "btc"));
    let (_, board) = market.ask("GET", "/api/market/swaps?coins=sol,btc", None, None).await;
    let coins: Vec<&str> = board["offers"].as_array().unwrap().iter().map(|o| o["coin"].as_str().unwrap()).collect();
    assert_eq!(coins, ["sol", "btc"]);
    assert_eq!(board["solana"]["usd"], 70.0);

    let path = format!("/api/market/swaps/{id}/take");
    let buyer = "bb".repeat(32);
    market.ask("GET", "/api/market/swaps/mine", Some(&maya), None).await;
    let (status, body) = market.ask("POST", &path, Some(&sam), Some(json!({ "address": buyer, "swap_version": 2 }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("SOL"), "{body}");
    let (status, body) = market.ask("POST", &path, Some(&sam), Some(json!({ "address": buyer, "swap_version": 3 }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // The seller's wallet posts a SOL offer code, checked against the offer.
    let offer = |lamports: u64, payout: &str| SolOffer {
        network: "orien".into(),
        orn: 5_000_000_000,
        lamports,
        hash: [7; 32],
        lock: LockRef { from: MARKET.parse().unwrap(), seq: 1 },
        buyer: buyer.parse().unwrap(),
        payout: payout.into(),
        fee: payout.into(),
    };
    let code_path = format!("/api/market/swaps/{id}/offer");
    let (status, _) = market.ask("POST", &code_path, Some(&maya), Some(json!({ "code": offer(100_000_000, payout).code() }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "another price");
    let (status, _) = market.ask("POST", &code_path, Some(&maya), Some(json!({ "code": offer(200_000_000, "11111111111111111111111111111111").code() }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "another payout");
    let (status, body) = market.ask("POST", &code_path, Some(&maya), Some(json!({ "code": offer(200_000_000, payout).code() }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let reply = |hash: [u8; 32]| SolReply { hash, lock: payout.into(), refund: payout.into() }.code();
    let good_reply = SolReply { hash: [7; 32], lock: payout.into(), refund: "11111111111111111111111111111111".into() }.code();
    let reply_path = format!("/api/market/swaps/{id}/reply");
    let (status, _) = market.ask("POST", &reply_path, Some(&sam), Some(json!({ "code": reply([8; 32]) }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "another swap's reply");
    // The reply helper pays refunds to the payout itself: refused.
    let (status, body) = market.ask("POST", &reply_path, Some(&sam), Some(json!({ "code": reply([7; 32]) }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "refund = payout: {body}");
    let (status, body) = market.ask("POST", &reply_path, Some(&sam), Some(json!({ "code": good_reply }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn a_wallet_is_verified_by_a_small_payment_and_then_named() {
    use orien_market::wallets::Incoming;
    let payments = Arc::new(Fake::default());
    *payments.epoch.lock().unwrap() = 40;
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), payments.clone(), MARKET);
    let market = Market { app: Arc::new(app.unwrap().with_prices(Prices::fixed_for_tests(65_000.0))) };
    let id = |hex: &str| orien_crypto::Hash32(hex::decode(hex).unwrap().try_into().unwrap());
    let (maya, eve) = (sign_in_without_wallet_for_tests(&market.app, "Maya"), sign_in_without_wallet_for_tests(&market.app, "Eve"));
    let wallet = "7a".repeat(32);
    market.ask("POST", "/api/market/me/wallet", Some(&maya), Some(json!({ "address": wallet, "app": true }))).await;
    // Eve names Maya's wallet as her own: allowed for payouts, never verified.
    market.ask("POST", "/api/market/me/wallet", Some(&eve), Some(json!({ "address": wallet, "app": true }))).await;

    let (status, _) = market.ask("GET", &format!("/api/market/wallets/{wallet}"), None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "nobody has verified it yet");

    let (status, body) = market.ask("POST", "/api/market/me/wallet/verify", Some(&maya), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let amount = body["proof"]["amount"].as_u64().unwrap();
    assert!((100_000..1_000_000).contains(&amount) && amount % 1_000 == 0, "{amount}");
    assert_eq!(body["proof"]["to"], MARKET);
    assert_eq!(body["proof"]["address"], wallet);
    assert_eq!(body["proof"]["verified"], false);
    let (_, again) = market.ask("POST", "/api/market/me/wallet/verify", Some(&maya), None).await;
    assert_eq!(again["proof"]["amount"], amount, "the same amount until it is paid");
    let (_, theirs) = market.ask("POST", "/api/market/me/wallet/verify", Some(&eve), None).await;
    assert_ne!(theirs["proof"]["amount"], amount, "each waiting proof has its own amount");

    // A wrong amount, or the right one from another wallet, proves nothing.
    let pay = |from: &str, amount: u64| payments.payments.lock().unwrap().push((id(MARKET), Incoming { from: id(from), amount, epoch: 40 }));
    pay(&wallet, amount + 1);
    pay(&"11".repeat(32), amount);
    orien_market::proofs::check_once(&market.app).unwrap();
    let (_, body) = market.ask("GET", "/api/market/me/wallet", Some(&maya), None).await;
    assert_eq!(body["verified"], false);

    pay(&wallet, amount);
    assert_eq!(orien_market::proofs::check_once(&market.app).unwrap(), 1);
    let (_, body) = market.ask("GET", "/api/market/me/wallet", Some(&maya), None).await;
    assert_eq!(body["verified"], true);
    let (_, body) = market.ask("GET", "/api/market/me/wallet", Some(&eve), None).await;
    assert_eq!(body["verified"], false, "Eve never paid from it");
    // Competing payment challenges stop working as soon as a wallet is verified.
    pay(&wallet, theirs["proof"]["amount"].as_u64().unwrap());
    assert_eq!(orien_market::proofs::check_once(&market.app).unwrap(), 0);
    let (status, _) = market.ask("POST", "/api/market/me/wallet/verify", Some(&eve), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, body) = market.ask("GET", &format!("/api/market/wallets/{}", wallet.to_uppercase()), None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["name"], "Maya");
    let (_, body) = market.ask("POST", "/api/market/wallets/lookup", None, Some(json!({ "addresses": [wallet, "22".repeat(32), "nonsense"] }))).await;
    assert_eq!(body["profiles"].as_object().unwrap().len(), 1);
    assert_eq!(body["profiles"][&wallet]["name"], "Maya");

    // Websites get the public profile: bio, full picture and profile
    // addresses, and the usernames Maya shows. No email, ever.
    let (status, _) = market
        .ask("PUT", "/api/market/me", Some(&maya), Some(json!({ "name": "Maya", "bio": "I draw logos.", "contact": { "x": "@maya_draws", "telegram": "", "discord": "maya.draws" } })))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, body) = market.ask("GET", &format!("/api/market/wallets/{wallet}"), None, None).await;
    assert_eq!(body["bio"], "I draw logos.");
    assert_eq!(body["profile_url"], "https://orien.network/u/Maya/");
    assert_eq!(body["picture_url"], Value::Null, "she has no picture yet");
    assert_eq!(body["banner_url"], Value::Null);
    assert_eq!(body["links"], json!([
        { "kind": "x", "handle": "maya_draws", "url": "https://x.com/maya_draws" },
        { "kind": "discord", "handle": "maya.draws", "url": null },
    ]));
    assert!(!body.to_string().contains('@'), "no email: {body}");
    let (_, listed) = market.ask("POST", "/api/market/wallets/lookup", None, Some(json!({ "addresses": [wallet] }))).await;
    assert_eq!(listed["profiles"][&wallet], body);

    // Any website may read them from a visitor's browser.
    for (method, path) in [("GET", format!("/api/market/wallets/{wallet}")), ("OPTIONS", "/api/market/wallets/lookup".to_string())] {
        let response = router(market.app.clone())
            .oneshot(Request::builder().method(method).uri(path).header(header::ORIGIN, "https://example.com").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert!(response.status().is_success(), "{method}: {}", response.status());
        assert_eq!(response.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN], "*", "{method}");
    }
    let too_many: Vec<String> = (0..101).map(|i| format!("{i:064x}")).collect();
    let (status, _) = market.ask("POST", "/api/market/wallets/lookup", None, Some(json!({ "addresses": too_many }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // A second wallet, named in her app: verified by choice, by its own payment.
    let savings = "33".repeat(32);
    let (status, body) = market
        .ask("PUT", "/api/market/me/wallets", Some(&maya), Some(json!({ "device": "mac", "wallets": [{ "address": savings, "name": "Savings" }] })))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = market.ask("POST", "/api/market/me/wallet/verify", Some(&maya), Some(json!({ "address": savings }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["proof"]["name"], "Savings");
    pay(&savings, body["proof"]["amount"].as_u64().unwrap());
    orien_market::proofs::check_once(&market.app).unwrap();
    let (_, body) = market.ask("POST", "/api/market/wallets/lookup", None, Some(json!({ "addresses": [wallet, savings] }))).await;
    assert_eq!(body["profiles"][&savings]["name"], "Maya");
    assert_eq!(body["profiles"][&savings]["wallet_name"], "Savings");
    let (_, mine) = market.ask("GET", "/api/market/me/wallet", Some(&maya), None).await;
    assert_eq!(mine["wallets"].as_array().unwrap().len(), 2);
    let maya_id = body["profiles"][&savings]["id"].as_i64().unwrap();
    let (_, profile) = market.ask("GET", &format!("/api/market/profiles/{maya_id}"), None, None).await;
    assert_eq!(profile["wallets"].as_array().unwrap().len(), 2, "{profile}");
    assert_eq!(profile["account"]["wallet_verified"], true);

    // Linking another wallet to be paid at keeps the verified ones.
    market.ask("POST", "/api/market/me/wallet", Some(&maya), Some(json!({ "address": savings, "app": true }))).await;
    let (status, _) = market.ask("GET", &format!("/api/market/wallets/{wallet}"), None, None).await;
    assert_eq!(status, StatusCode::OK);

    // Removing one stops it being named.
    let (status, _) = market.ask("POST", "/api/market/me/wallet/remove", Some(&maya), Some(json!({ "address": wallet }))).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = market.ask("GET", &format!("/api/market/wallets/{wallet}"), None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Found by name to pay: only people with a verified wallet.
    let (status, body) = market.ask("GET", "/api/market/profiles?q=MA", None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let found = body["profiles"].as_array().unwrap();
    assert_eq!(found.len(), 1, "{body}");
    assert_eq!(found[0]["name"], "Maya");
    assert_eq!(found[0]["wallets"][0]["name"], "Savings");
    let (_, body) = market.ask("GET", "/api/market/profiles?q=eve", None, None).await;
    assert_eq!(body["profiles"].as_array().unwrap().len(), 0, "Eve verified nothing");
    let (_, body) = market.ask("GET", "/api/market/profiles?q=m", None, None).await;
    assert_eq!(body["profiles"].as_array().unwrap().len(), 0, "one letter finds nobody");
    let (_, body) = market.ask("GET", "/api/market/profiles?q=%25", None, None).await;
    assert_eq!(body["profiles"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn a_signed_in_phone_hears_about_messages_and_payment_requests() {
    use orien_market::push::check_once;
    let market = Market::new();
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let phone = "ab".repeat(32);
    // Maya's phone, signed in, with no wallets of its own yet.
    let (status, body) = market.ask("POST", "/api/market/push/register", Some(&maya), Some(json!({ "token": phone, "addresses": [] }))).await;
    assert_eq!((status, body["account"].as_bool()), (StatusCode::OK, Some(true)), "{body}");

    let (_, posted) = market.ask("POST", "/api/market/listings", Some(&maya), Some(logo())).await;
    let listing = posted["listing"]["id"].as_i64().unwrap();
    let long = format!("Hi! {}", "Can you do it by Friday? ".repeat(10));
    let (_, body) = market.ask("POST", &format!("/api/market/listings/{listing}/messages"), Some(&sam), Some(json!({ "body": long }))).await;
    let conversation = body["conversation"].as_i64().unwrap();
    let notebook = Notebook::default();
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 1);
    let sent = notebook.0.lock().unwrap().clone();
    let payload: Value = serde_json::from_str(&sent[0].2).unwrap();
    let text = payload["aps"]["alert"]["body"].as_str().unwrap();
    assert!(text.starts_with("Sam: Hi! Can you do it by Friday?") && text.ends_with('…') && text.chars().count() < 140, "{text}");
    assert_eq!((payload["kind"].as_str(), payload["conversation"].as_i64()), (Some("message"), Some(conversation)));

    // Sam's own messages don't reach Sam; Maya's request reaches only Sam's phones (none).
    let (status, _) = market.ask("POST", &format!("/api/market/conversations/{conversation}/request"), Some(&maya), Some(json!({ "amount": 2_500_000_000u64 }))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 0);

    // Sam's phone signs in, and hears Maya's next request.
    let sams_phone = "cd".repeat(32);
    market.ask("POST", "/api/market/push/register", Some(&sam), Some(json!({ "token": sams_phone, "addresses": [] }))).await;
    market.ask("POST", &format!("/api/market/conversations/{conversation}/request"), Some(&maya), Some(json!({ "amount": 2_500_000_000u64 }))).await;
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 1);
    let last: Value = serde_json::from_str(&notebook.0.lock().unwrap().last().unwrap().2).unwrap();
    assert_eq!(last["aps"]["alert"]["body"], "Maya asks you to pay 2.5 ORN");

    // Registered again signed out, with no wallets: the phone is forgotten.
    market.ask("POST", "/api/market/push/register", None, Some(json!({ "token": phone, "addresses": [] }))).await;
    market.ask("POST", &format!("/api/market/conversations/{conversation}/messages"), Some(&sam), Some(json!({ "body": "Ok" }))).await;
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 0);
}

#[tokio::test]
async fn blocking_a_person_from_their_profile_works_everywhere() {
    let market = Market::new();
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let (_, posted) = market.ask("POST", "/api/market/listings", Some(&maya), Some(logo())).await;
    let listing = posted["listing"]["id"].as_i64().unwrap();
    let maya_id = posted["listing"]["seller"].as_i64().unwrap();
    let (_, me) = market.ask("GET", "/api/market/me", Some(&sam), None).await;
    let sam_id = me["account"]["id"].as_i64().unwrap();

    let (_, profile) = market.ask("GET", &format!("/api/market/profiles/{maya_id}"), Some(&sam), None).await;
    assert_eq!(profile["blocked"], false);
    let (_, public) = market.ask("GET", &format!("/api/market/profiles/{maya_id}"), None, None).await;
    assert!(public.get("blocked").is_none(), "only for someone signed in");

    // Maya blocks Sam from his profile: he can't write, and nothing is made.
    let (status, _) = market.ask("POST", &format!("/api/market/accounts/{sam_id}/block"), Some(&maya), Some(json!({ "block": true }))).await;
    assert_eq!(status, StatusCode::OK);
    // Once blocked, he is nobody to her too, until she unblocks him.
    assert_eq!(market.ask("GET", "/api/market/users/sam", Some(&maya), None).await.0, StatusCode::NOT_FOUND);
    let (status, body) = market.ask("POST", &format!("/api/market/listings/{listing}/messages"), Some(&sam), Some(json!({ "body": "Hi" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("not taking messages"), "{body}");
    let (_, list) = market.ask("GET", "/api/market/conversations", Some(&sam), None).await;
    assert_eq!(list["conversations"].as_array().unwrap().len(), 0, "no empty conversation left behind");

    // Sam blocks Maya: her listings leave his browse, not anyone else's.
    market.ask("POST", &format!("/api/market/accounts/{maya_id}/block"), Some(&sam), Some(json!({ "block": true }))).await;
    let (_, browse) = market.ask("GET", "/api/market/listings", Some(&sam), None).await;
    assert_eq!(browse["listings"].as_array().unwrap().len(), 0);
    let (_, browse) = market.ask("GET", "/api/market/listings", None, None).await;
    assert_eq!(browse["listings"].as_array().unwrap().len(), 1);

    // Both unblock: messages flow again.
    market.ask("POST", &format!("/api/market/accounts/{sam_id}/block"), Some(&maya), Some(json!({ "block": false }))).await;
    market.ask("POST", &format!("/api/market/accounts/{maya_id}/block"), Some(&sam), Some(json!({ "block": false }))).await;
    let (status, _) = market.ask("POST", &format!("/api/market/listings/{listing}/messages"), Some(&sam), Some(json!({ "body": "Hi" }))).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = market.ask("POST", &format!("/api/market/accounts/{sam_id}/block"), Some(&sam), Some(json!({ "block": true }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "not yourself");
}

#[tokio::test]
async fn two_devices_pass_sealed_bytes_through_a_pairing_mailbox() {
    use base64::Engine;
    let market = Market::new();
    let b64 = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    let (status, body) = market.ask("POST", "/api/market/pair", None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let code = body["code"].as_u64().unwrap();
    assert!((1..=9999).contains(&code));
    let slot = |s: &str| format!("/api/market/pair/{code}/{s}");

    // Nothing there yet: keep polling.
    assert_eq!(market.ask("GET", &slot("a"), None, None).await.0, StatusCode::ACCEPTED);
    let (status, _) = market.ask("PUT", &slot("a"), None, Some(json!({ "data": b64(b"spake a") }))).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = market.ask("GET", &slot("a"), None, None).await;
    assert_eq!((status, body["data"].as_str()), (StatusCode::OK, Some(b64(b"spake a").as_str())));
    // Write-once.
    assert_eq!(market.ask("PUT", &slot("a"), None, Some(json!({ "data": b64(b"other") }))).await.0, StatusCode::CONFLICT);
    // Bad slots, bad data, too much data.
    assert_eq!(market.ask("PUT", &slot("e"), None, Some(json!({ "data": b64(b"x") }))).await.0, StatusCode::NOT_FOUND);
    assert_eq!(market.ask("PUT", &slot("b"), None, Some(json!({ "data": "not base64!" }))).await.0, StatusCode::BAD_REQUEST);
    let big = vec![7u8; 16 * 1024 + 1];
    assert_eq!(market.ask("PUT", &slot("d"), None, Some(json!({ "data": b64(&big) }))).await.0, StatusCode::PAYLOAD_TOO_LARGE);
    let full = vec![7u8; 16 * 1024];
    assert_eq!(market.ask("PUT", &slot("d"), None, Some(json!({ "data": b64(&full) }))).await.0, StatusCode::OK);
    // An unknown code.
    let other = if code == 9999 { 1 } else { code + 1 };
    assert_eq!(market.ask("GET", &format!("/api/market/pair/{other}/a"), None, None).await.0, StatusCode::NOT_FOUND);

    // Closed by a device: gone.
    assert_eq!(market.ask("DELETE", &format!("/api/market/pair/{code}"), None, None).await.0, StatusCode::OK);
    assert_eq!(market.ask("GET", &slot("a"), None, None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(market.ask("DELETE", &format!("/api/market/pair/{code}"), None, None).await.0, StatusCode::NOT_FOUND);

    // Ten minutes on, a mailbox lapses by itself.
    let (_, body) = market.ask("POST", "/api/market/pair", None, None).await;
    let code = body["code"].as_u64().unwrap();
    market.app.pairs().age_for_tests(std::time::Duration::from_secs(601));
    assert_eq!(market.ask("GET", &format!("/api/market/pair/{code}/a"), None, None).await.0, StatusCode::NOT_FOUND);

    // At most 20 codes an hour from one address (two used above).
    for _ in 0..18 {
        assert_eq!(market.ask("POST", "/api/market/pair", None, None).await.0, StatusCode::OK);
    }
    assert_eq!(market.ask("POST", "/api/market/pair", None, None).await.0, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn only_phones_that_ask_hear_about_staking_rewards() {
    use orien_market::push::check_once;
    use orien_market::wallets::Incoming;
    let payments = Arc::new(Fake::default());
    *payments.epoch.lock().unwrap() = 30;
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), payments.clone(), MARKET);
    let market = Market { app: Arc::new(app.unwrap().with_prices(Prices::fixed_for_tests(65_000.0))) };
    let (old, new, staker) = ("ab".repeat(32), "ba".repeat(32), "cd".repeat(32));
    let id = |hex: &str| orien_crypto::Hash32(hex::decode(hex).unwrap().try_into().unwrap());
    let earn = |amount: u64, epoch: u64| payments.earned.lock().unwrap().push((id(&staker), amount, epoch));
    let register = |token: &str, more: Value| {
        let mut body = json!({ "token": token, "addresses": [staker] });
        body.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        body
    };
    let notebook = Notebook::default();
    let told = || -> Vec<(String, String)> {
        std::mem::take(&mut *notebook.0.lock().unwrap())
            .into_iter()
            .map(|(token, _, payload)| (token, serde_json::from_str::<Value>(&payload).unwrap()["aps"]["alert"]["body"].as_str().unwrap().to_string()))
            .collect()
    };

    // An app from before the switch says nothing about staking.
    earn(9_000_000_000, 30);
    market.ask("POST", "/api/market/push/register", None, Some(register(&old, json!({})))).await;
    let (status, body) = market.ask("POST", "/api/market/push/register", None, Some(register(&new, json!({ "staking": true })))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 0, "rewards from before registering are not told");

    // Two rewards seen at once: one notification with their sum, once, and
    // only on the phone that asked.
    earn(1_000_000_000, 30);
    earn(1_504_000_000, 31);
    *payments.epoch.lock().unwrap() = 31;
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 1);
    assert_eq!(told(), [(new.clone(), "You earned 2.5 ORN from staking".to_string())]);
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 0, "not twice");

    // Payments and mining rewards still reach both, apart from staking.
    payments.payments.lock().unwrap().push((id(&staker), Incoming { from: id(&"ef".repeat(32)), amount: 5_000_000_000, epoch: 31 }));
    payments.mined.lock().unwrap().push((id(&staker), 3_000_000_000, 31));
    earn(2_000_000_000, 31);
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 5);
    let all = told();
    for phone in [&old, &new] {
        for text in ["You received 5 ORN", "You mined 3 ORN"] {
            assert!(all.contains(&(phone.clone(), text.to_string())), "{text}: {all:?}");
        }
    }
    assert!(all.contains(&(new.clone(), "You earned 2 ORN from staking".to_string())), "{all:?}");

    // Turned off, as the app says it (or muted): nothing, and what was
    // earned meanwhile is not told on turning it on again.
    for off in [json!({ "staking": false, "mute": ["staking"] }), json!({ "staking": true, "mute": ["staking"] })] {
        market.ask("POST", "/api/market/push/register", None, Some(register(&new, off))).await;
        earn(6_000_000_000, 31);
        assert_eq!(check_once(&market.app, &notebook).unwrap(), 0);
    }
    market.ask("POST", "/api/market/push/register", None, Some(register(&new, json!({ "staking": true })))).await;
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 0);

    // An older app on the same phone again: staking stops with it.
    market.ask("POST", "/api/market/push/register", None, Some(register(&new, json!({})))).await;
    earn(7_000_000_000, 31);
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 0);
}

#[tokio::test]
async fn a_phone_can_mute_kinds_of_notification() {
    use orien_market::push::check_once;
    use orien_market::wallets::Incoming;
    let payments = Arc::new(Fake::default());
    *payments.epoch.lock().unwrap() = 30;
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), payments.clone(), MARKET);
    let market = Market { app: Arc::new(app.unwrap().with_prices(Prices::fixed_for_tests(65_000.0))) };
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let (phone, wallet) = ("ab".repeat(32), "cd".repeat(32));
    let id = |hex: &str| orien_crypto::Hash32(hex::decode(hex).unwrap().try_into().unwrap());
    let register = |mute: Option<Value>| {
        let mut body = json!({ "token": phone, "addresses": [wallet] });
        if let Some(mute) = mute {
            body["mute"] = mute;
        }
        body
    };
    let notebook = Notebook::default();
    market.ask("POST", "/api/market/push/register", Some(&maya), Some(register(Some(json!(["market", "received", "nonsense"]))))).await;
    check_once(&market.app, &notebook).unwrap(); // primes the wallet

    // Muted: a message and a payment are not told.
    let (_, posted) = market.ask("POST", "/api/market/listings", Some(&maya), Some(logo())).await;
    let listing = posted["listing"]["id"].as_i64().unwrap();
    market.ask("POST", &format!("/api/market/listings/{listing}/messages"), Some(&sam), Some(json!({ "body": "Hi" }))).await;
    payments.payments.lock().unwrap().push((id(&wallet), Incoming { from: id(&"ef".repeat(32)), amount: 5_000_000_000, epoch: 30 }));
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 0);

    // Registered again without the field: nothing muted any more.
    market.ask("POST", "/api/market/push/register", Some(&maya), Some(register(None))).await;
    let (_, list) = market.ask("GET", "/api/market/conversations", Some(&sam), None).await;
    let conversation = list["conversations"][0]["id"].as_i64().unwrap();
    market.ask("POST", &format!("/api/market/conversations/{conversation}/messages"), Some(&sam), Some(json!({ "body": "Still there?" }))).await;
    payments.payments.lock().unwrap().push((id(&wallet), Incoming { from: id(&"ef".repeat(32)), amount: 7_000_000_000, epoch: 30 }));
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 2, "the message and the payment");
}

#[tokio::test]
async fn the_review_email_signs_in_with_its_fixed_code_again_and_again() {
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), Arc::new(Fake::default()), MARKET)
        .unwrap()
        .with_review("Review@Example.com", "482913\n")
        .unwrap();
    let market = Market { app: Arc::new(app) };
    let finish = |code: &str, name: &str| json!({ "email": "review@example.com", "code": code, "name": name });
    // The cookie a sign-in sets.
    let sign_in = |body: Value| {
        let request = Request::builder()
            .method("POST")
            .uri("/api/market/email/finish")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let router = router(market.app.clone());
        async move {
            let response = router.oneshot(request).await.unwrap();
            let cookie = response.headers().get(header::SET_COOKIE).map(|c| c.to_str().unwrap().split(';').next().unwrap().split('=').nth(1).unwrap().to_string());
            (response.status(), cookie)
        }
    };

    for round in 0..2 {
        // No code is made or sent; the fixed one works, a wrong one doesn't.
        let (status, body) = market.ask("POST", "/api/market/email/start", None, Some(json!({ "email": "review@example.com" }))).await;
        assert_eq!((status, body["sent"].as_str()), (StatusCode::OK, Some("review@example.com")));
        assert_eq!(market.ask("POST", "/api/market/email/finish", None, Some(finish("111111", ""))).await.0, StatusCode::BAD_REQUEST);
        let (status, body) = market.ask("POST", "/api/market/email/finish", None, Some(finish("482913", ""))).await;
        assert_eq!((status, body["needs_name"].as_bool()), (StatusCode::OK, Some(true)), "round {round}: a fresh account asks for a name");
        let (status, cookie) = sign_in(finish("482913", "Apple_Review")).await;
        assert_eq!(status, StatusCode::OK);
        // The reviewer deletes the account; the next round starts afresh.
        let token = cookie.unwrap();
        let (status, body) = market.ask("POST", "/api/market/me/delete", Some(&token), Some(json!({ "confirm": "Apple_Review" }))).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    // Other emails still need their own emailed code, never the fixed one.
    market.ask("POST", "/api/market/email/start", None, Some(json!({ "email": "sam@example.com" }))).await;
    let other = json!({ "email": "sam@example.com", "code": "482913", "name": "" });
    assert_eq!(market.ask("POST", "/api/market/email/finish", None, Some(other)).await.0, StatusCode::BAD_REQUEST);

    // Guessing stops after ten wrong codes in an hour, even the right one.
    for _ in 0..8 {
        market.ask("POST", "/api/market/email/finish", None, Some(finish("000000", ""))).await;
    }
    let (status, body) = market.ask("POST", "/api/market/email/finish", None, Some(finish("482913", ""))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("too many"), "{body}");
}

#[tokio::test]
async fn solana_devnet_profile_link_round_trip() {
    use orien_swap::solana;
    let market = Market::new();
    let token = sign_in_for_tests(&market.app, "Maya");
    let orn = verified_wallet(&market, &token).await;
    let (_, me) = market.ask("GET", "/api/market/me", Some(&token), None).await;
    let account = me["account"]["id"].as_i64().unwrap();
    let signer = solana::Keypair::random();
    let link = json!({ "account":account, "orn":orn, "sol":solana::text(&signer.pubkey()) });
    let root = "/api/market/me/wallet/sol-devnet";
    let challenge = format!("{root}/challenge");
    assert_eq!(market.ask("POST", &challenge, None, Some(link.clone())).await.0, StatusCode::UNAUTHORIZED);
    let (status, reply) = market.ask("POST", &challenge, Some(&token), Some(link.clone())).await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    let mut nonce = [0; 32];
    hex::decode_to_slice(reply["nonce"].as_str().unwrap(), &mut nonce).unwrap();
    let mut signed = link.clone();
    signed["signature"] = json!(hex::encode(solana::profile::sign(&signer, "https://orien.network", account, &orn, &nonce)));
    let (status, reply) = market.ask("POST", &format!("{root}/confirm"), Some(&token), Some(signed)).await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    let profile = format!("/api/market/profiles/{account}");
    let (_, data) = market.ask("GET", &profile, None, None).await;
    assert_eq!(data["wallets"][0]["solana_devnet"], link["sol"]);
    let (_, personal) = market.ask("GET", "/api/market/me/wallet", Some(&token), None).await;
    assert_eq!(personal["wallets"][0]["solana_devnet"], link["sol"]);
    assert_eq!(market.ask("DELETE", root, Some(&token), Some(link)).await.0, StatusCode::OK);
    let (_, data) = market.ask("GET", &profile, None, None).await;
    assert!(data["wallets"][0].get("solana_devnet").is_none());
    assert_eq!(data["wallets"][0]["address"], orn);
}

#[tokio::test]
async fn book_orders_fill_in_parts_settle_each_part_and_never_leak_secrets() {
    use orien_market::books::{FakeBookChain, settle_once};
    use orien_swap::book::{BookAccount, BookTerms, MIN_PART, Secrets};
    use orien_swap::solana;

    const ORN: u64 = 1_000_000_000;
    const SOL: u64 = 1_000_000_000;
    let now_unix = 1_800_000_000i64;
    let payments = Arc::new(Fake::default());
    *payments.epoch.lock().unwrap() = 300;
    let filler = [0x99u8; 32];
    let chain = Arc::new(FakeBookChain::new(now_unix, filler));
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), payments.clone(), MARKET)
        .unwrap()
        .with_prices(Prices::fixed_for_tests(65_000.0))
        .with_book_chain(chain.clone())
        .with_max_order_lamports(5 * SOL);
    let market = Market { app: Arc::new(app) };
    let sam = sign_in_for_tests(&market.app, "Sam"); // buyer
    let maya = sign_in_for_tests(&market.app, "Maya"); // seller
    let ivy = sign_in_for_tests(&market.app, "Ivy"); // a seller who never locks

    let secrets: Vec<[u8; 32]> = (0..64u8).map(|i| [i ^ 0x5a; 32]).collect();
    let secret_hex: Vec<String> = secrets.iter().map(hex::encode).collect();
    let tree = Secrets::from_secrets(&secrets).unwrap();
    let buyer_orien = [0xabu8; 32];
    let buyer_orien_id = orien_crypto::Hash32(buyer_orien);
    let seller_orien = [0xcdu8; 32];
    let seller_orien_id = orien_crypto::Hash32(seller_orien);
    let (order_pk, buyer_sol, seller_sol, ivy_sol) = ([0x11u8; 32], [0x22u8; 32], [0x33u8; 32], [0x44u8; 32]);
    let order_pubkey = solana::text(&order_pk);
    let leaked = |body: &Value| secret_hex.iter().any(|s| body.to_string().contains(s.as_str()));

    // 1,000 ORN for 0.5 SOL.
    let acct = BookAccount {
        terms: BookTerms {
            root: tree.root(),
            buyer: buyer_sol,
            authority: buyer_sol,
            filler,
            buyer_orien,
            orn_total: 1000 * ORN,
            lamports_total: SOL / 2,
            expiry: now_unix + 7 * 24 * 3600,
            max_fill_window: 4 * 3600,
            min_part: MIN_PART,
        },
        orn_left: 1000 * ORN,
        lamports_left: SOL / 2,
        used: 0,
        parts: Vec::new(),
    };
    chain.orders.lock().unwrap().insert(order_pk, acct.clone());

    // Someone else's secrets, or an order another server fills: refused.
    let wrong: Vec<String> = (0..64u8).map(|i| hex::encode([i; 32])).collect();
    let (status, _) = market.ask("POST", "/api/market/books", Some(&sam), Some(json!({ "order_pubkey": order_pubkey, "secrets": wrong }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "wrong secrets refused");
    let other_pk = [0x55u8; 32];
    let mut other = acct.clone();
    other.terms.filler = [0x01u8; 32];
    chain.orders.lock().unwrap().insert(other_pk, other);
    let (status, _) = market.ask("POST", "/api/market/books", Some(&sam), Some(json!({ "order_pubkey": solana::text(&other_pk), "secrets": secret_hex }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "another filler refused");

    let (status, created) = market.ask("POST", "/api/market/books", Some(&sam), Some(json!({ "order_pubkey": order_pubkey, "secrets": secret_hex }))).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert!(!leaked(&created));
    let order_id = created["order"]["id"].as_i64().unwrap();

    let (_, board) = market.ask("GET", "/api/market/swaps?coins=sol&sides=sell,buy", None, None).await;
    assert!(!leaked(&board));
    assert_eq!(board["book_filler"], solana::text(&filler));
    let bid = &board["offers"][0];
    assert_eq!((bid["id"].as_i64(), bid["book"].as_bool(), bid["orn"].as_u64()), (Some(order_id), Some(true), Some(1000 * ORN)));

    // Maya sells 400 of the 1,000.
    let (status, res) = market
        .ask("POST", &format!("/api/market/books/{order_id}/reserve"), Some(&maya), Some(json!({ "seller_sol": solana::text(&seller_sol), "wallet": hex::encode(seller_orien), "orn": 400 * ORN })))
        .await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert!(!leaked(&res));
    let part = res["part"]["id"].as_i64().unwrap();
    let hash: [u8; 32] = hex::decode(res["part"]["hash"].as_str().unwrap()).unwrap().try_into().unwrap();
    assert_eq!(res["part"]["lamports"].as_u64(), Some(SOL / 5));
    assert_eq!(chain.orders.lock().unwrap()[&order_pk].orn_left, 600 * ORN);

    // Reported before any ORN are locked, or locked short: refused, no secret used.
    let fill = json!({ "lock_from": hex::encode(seller_orien), "lock_seq": 7 });
    let (status, _) = market.ask("POST", &format!("/api/market/books/parts/{part}/fill"), Some(&maya), Some(fill.clone())).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    payments.locks.lock().unwrap().push((seller_orien_id, 7, orien_ledger::Escrow { to: buyer_orien_id, amount: 300 * ORN, hash, until: 305 }));
    let (status, _) = market.ask("POST", &format!("/api/market/books/parts/{part}/fill"), Some(&maya), Some(fill)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "short lock refused");
    let _ = settle_once(&market.app).unwrap();
    assert!(chain.paid.lock().unwrap().is_empty() && payments.claimed_locks.lock().unwrap().is_empty());
    // Someone else can't report Maya's part.
    let fill = json!({ "lock_from": hex::encode(seller_orien), "lock_seq": 8 });
    let (status, _) = market.ask("POST", &format!("/api/market/books/parts/{part}/fill"), Some(&ivy), Some(fill.clone())).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // The exact lock: the buyer gets the ORN, Maya the SOL.
    payments.locks.lock().unwrap().push((seller_orien_id, 8, orien_ledger::Escrow { to: buyer_orien_id, amount: 400 * ORN, hash, until: 305 }));
    let (status, body) = market.ask("POST", &format!("/api/market/books/parts/{part}/fill"), Some(&maya), Some(fill)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // The first SOL claim never lands: the part isn't done, and the claim
    // is sent again after a while.
    *chain.lose_claims.lock().unwrap() = true;
    let _ = settle_once(&market.app).unwrap();
    assert_eq!(payments.claimed_locks.lock().unwrap().len(), 1);
    assert!(chain.paid.lock().unwrap().is_empty());
    assert_eq!(store_for_tests(&market.app, |s| s.book_part(part).unwrap().unwrap().state), "orn_claimed");
    *chain.lose_claims.lock().unwrap() = false;
    let _ = settle_once(&market.app).unwrap();
    assert_eq!(chain.claims.lock().unwrap().len(), 1, "not sent again at once");
    *chain.clock.lock().unwrap() += 90;
    let _ = settle_once(&market.app).unwrap();
    assert_eq!(chain.paid.lock().unwrap().as_slice(), &[(order_pk, seller_sol, SOL / 5)]);
    assert_eq!(store_for_tests(&market.app, |s| s.book_part(part).unwrap().unwrap().state), "orn_claimed", "done only once it landed");
    let _ = settle_once(&market.app).unwrap();
    assert_eq!(store_for_tests(&market.app, |s| s.book_part(part).unwrap().unwrap().state), "done");
    assert_eq!(payments.claimed_locks.lock().unwrap().len(), 1);

    // Ivy takes 200 and never locks: after the part's time it goes back.
    let (status, res) = market
        .ask("POST", &format!("/api/market/books/{order_id}/reserve"), Some(&ivy), Some(json!({ "seller_sol": solana::text(&ivy_sol), "wallet": hex::encode([0xeeu8; 32]), "orn": 200 * ORN })))
        .await;
    assert_eq!(status, StatusCode::OK, "{res}");
    let ivy_part = res["part"]["id"].as_i64().unwrap();
    *chain.clock.lock().unwrap() += 4 * 3600 + 1;
    let _ = settle_once(&market.app).unwrap();
    let _ = settle_once(&market.app).unwrap();
    assert_eq!(chain.released.lock().unwrap().len(), 1);
    assert_eq!(store_for_tests(&market.app, |s| s.book_part(ivy_part).unwrap().unwrap().state), "released");
    let (_, board) = market.ask("GET", "/api/market/swaps?coins=sol&sides=buy", None, None).await;
    assert_eq!(board["offers"][0]["orn"].as_u64(), Some(600 * ORN));

    // Maya sells the rest: a new secret, and the order closes.
    let (status, res) = market
        .ask("POST", &format!("/api/market/books/{order_id}/reserve"), Some(&maya), Some(json!({ "seller_sol": solana::text(&seller_sol), "wallet": hex::encode(seller_orien), "orn": 600 * ORN })))
        .await;
    assert_eq!(status, StatusCode::OK, "{res}");
    let last = res["part"]["id"].as_i64().unwrap();
    let hash2: [u8; 32] = hex::decode(res["part"]["hash"].as_str().unwrap()).unwrap().try_into().unwrap();
    assert_ne!(hash2, hash, "a new secret for each part");
    payments.locks.lock().unwrap().push((seller_orien_id, 9, orien_ledger::Escrow { to: buyer_orien_id, amount: 600 * ORN, hash: hash2, until: 305 }));
    let (status, _) = market.ask("POST", &format!("/api/market/books/parts/{last}/fill"), Some(&maya), Some(json!({ "lock_from": hex::encode(seller_orien), "lock_seq": 9 }))).await;
    assert_eq!(status, StatusCode::OK);
    let _ = settle_once(&market.app).unwrap();
    let _ = settle_once(&market.app).unwrap();
    // Closed on Solana: known only on a second "no account" read 30 s on.
    *chain.clock.lock().unwrap() += 30;
    let _ = settle_once(&market.app).unwrap();
    let paid: u64 = chain.paid.lock().unwrap().iter().map(|p| p.2).sum();
    assert_eq!(paid, SOL / 2, "the parts add up to the order");
    assert!(!chain.orders.lock().unwrap().contains_key(&order_pk));

    let (_, mine) = market.ask("GET", "/api/market/books/mine", Some(&sam), None).await;
    assert!(!leaked(&mine));
    assert_eq!(mine["orders"][0]["state"], "done");
    let (_, theirs) = market.ask("GET", "/api/market/books/mine", Some(&maya), None).await;
    assert!(theirs["parts"].as_array().unwrap().iter().all(|p| p["state"] == "done"));

    // The seller's other devices learn which of their orders were these
    // sales; nobody else is told.
    let (status, own) = market.ask("GET", "/api/market/swaps/locks", Some(&maya), None).await;
    assert_eq!(status, StatusCode::OK);
    let sold: Vec<_> = own["sold"].as_array().unwrap().iter().map(|o| o.as_str().unwrap()).collect();
    assert_eq!(sold.len(), 2);
    assert!(sold.contains(&format!("{seller_orien_id}/9").as_str()), "{sold:?}");
    assert_eq!(own["agents"], json!([]));
    let (_, other) = market.ask("GET", "/api/market/swaps/locks", Some(&sam), None).await;
    assert_eq!(other, json!({ "agents": [], "sold": [] }));
    let (status, _) = market.ask("GET", "/api/market/swaps/locks", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Each finished part is a trade in the history.
    store_for_tests(&market.app, |s| {
        for id in [part, last] {
            s.price_book_part(id, 10.0).unwrap();
        }
    });
    let (_, history) = market.ask("GET", "/api/market/swaps/history", None, None).await;
    assert_eq!(history["swaps"].as_array().unwrap().len(), 2);
    // Both sides of each part find it among their own; Ivy, who gave hers up, has none.
    for (who, side) in [(&sam, Some("buy")), (&maya, Some("sell")), (&ivy, None)] {
        let (_, own) = market.ask("GET", "/api/market/swaps/history?mine=1", Some(who), None).await;
        let own = own["swaps"].as_array().unwrap();
        assert_eq!(own.len(), if side.is_some() { 2 } else { 0 });
        assert!(own.iter().all(|t| t["mine"].as_str() == side));
    }
}

#[tokio::test]
async fn only_ones_own_trades_are_told_apart_in_the_history() {
    const ORN: u64 = 1_000_000_000;
    let market = Market::new();
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let ivy = sign_in_for_tests(&market.app, "Ivy");
    let id = |name: &str| store_for_tests(&market.app, |s| s.account_by_name(name).unwrap().unwrap());
    let (maya_id, sam_id, ivy_id) = (id("Maya"), id("Sam"), id("Ivy"));
    store_for_tests(&market.app, |s| {
        for (seller, buyer, orn) in [(maya_id, sam_id, 100), (ivy_id, maya_id, 200), (ivy_id, sam_id, 300)] {
            let swap = s.swap_done_for_tests(seller, buyer, orn * ORN, "sol", orn * 1_000_000);
            s.price_swap(swap, 10.0).unwrap();
        }
    });
    // The public list says nothing of who traded, signed in or not.
    for who in [None, Some(maya.as_str())] {
        let (_, public) = market.ask("GET", "/api/market/swaps/history", who, None).await;
        let rows = public["swaps"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|r| r.as_object().unwrap().keys().all(|k| ["orn", "coin", "lamports", "usd", "at"].contains(&k.as_str()))));
    }
    let own = async |who: &str| {
        let (status, page) = market.ask("GET", "/api/market/swaps/history?mine=1", Some(who), None).await;
        assert_eq!(status, StatusCode::OK);
        let rows = page["swaps"].as_array().unwrap();
        assert!(rows.iter().all(|r| r.as_object().unwrap().keys().all(|k| ["orn", "coin", "lamports", "at", "mine"].contains(&k.as_str()))));
        let mut rows: Vec<_> = rows.iter().map(|r| (r["orn"].as_u64().unwrap() / ORN, r["mine"].as_str().unwrap().to_string())).collect();
        rows.sort();
        rows
    };
    let said = |rows: &[(u64, &str)]| rows.iter().map(|(orn, side)| (*orn, side.to_string())).collect::<Vec<_>>();
    assert_eq!(own(&maya).await, said(&[(100, "sell"), (200, "buy")]));
    assert_eq!(own(&sam).await, said(&[(100, "buy"), (300, "buy")]));
    assert_eq!(own(&ivy).await, said(&[(200, "sell"), (300, "sell")]));
    let (status, _) = market.ask("GET", "/api/market/swaps/history?mine=1", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

/// A small PNG, as base64, standing in for a screenshot.
fn screenshot() -> String {
    use base64::Engine;
    let mut png = Vec::new();
    image::RgbImage::from_fn(64, 40, |x, y| image::Rgb([x as u8 * 4, y as u8 * 6, 90]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png))
}

fn problem_report(shots: Vec<String>) -> Value {
    json!({
        "where": "send",
        "what": "The Send button stays grey.",
        "app": { "version": "1.9.39", "system": "macOS" },
        "screenshots": shots,
    })
}

/// The dashboard's answer to GET `path`, as its own Tailscale login sees it.
async fn dashboard(market: &Market, path: &str) -> (StatusCode, Vec<u8>) {
    let request = Request::builder().uri(path).header("tailscale-user-login", "founder@example.com").body(Body::empty()).unwrap();
    let response = orien_market::admin::admin_router(market.app.clone(), orien_market::admin::Admins(Vec::new()), None)
        .oneshot(request)
        .await
        .unwrap();
    let status = response.status();
    (status, response.into_body().collect().await.unwrap().to_bytes().to_vec())
}

async fn reports_on_dashboard(market: &Market) -> Vec<Value> {
    let (status, bytes) = dashboard(market, "/api/admin/app-reports").await;
    assert_eq!(status, StatusCode::OK);
    serde_json::from_slice::<Value>(&bytes).unwrap()["reports"].as_array().unwrap().clone()
}

#[tokio::test]
async fn a_problem_report_keeps_its_checked_screenshots_out_of_public_pictures() {
    let market = Market::new();
    let (status, answer) = market.ask("POST", "/api/market/app-reports", None, Some(problem_report(vec![screenshot(), screenshot()]))).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let kept = reports_on_dashboard(&market).await;
    let names: Vec<String> = serde_json::from_value(kept[0]["screenshots"].clone()).unwrap();
    assert_eq!(names.len(), 2);
    // The dashboard shows them, as plain JPEGs...
    let (status, bytes) = dashboard(&market, &format!("/api/admin/app-reports/shots/{}", names[0])).await;
    assert_eq!(status, StatusCode::OK);
    assert!(bytes.starts_with(&[0xFF, 0xD8]), "a JPEG");
    // ...but they are never served with the public pictures.
    let (status, _) = market.ask("GET", &format!("/api/market/images/{}", names[0]), None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Not a picture: refused in plain words, and nothing is kept.
    let (status, answer) = market.ask("POST", "/api/market/app-reports", None, Some(problem_report(vec!["bm90IGEgcGljdHVyZQ==".into()]))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(answer["error"].as_str().unwrap().contains("picture"), "{answer}");
    assert_eq!(reports_on_dashboard(&market).await.len(), 1);
}

#[tokio::test]
async fn a_screenshot_the_checker_refuses_stops_the_report() {
    // This checker refuses anything about a bug report: every screenshot.
    let market = Market::screened("bug report");
    let (status, answer) = market.ask("POST", "/api/market/app-reports", None, Some(problem_report(vec![screenshot()]))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    assert!(answer["error"].as_str().unwrap().contains("this screenshot cannot be sent"), "{answer}");
    assert!(reports_on_dashboard(&market).await.is_empty());
    // Without screenshots the same report goes through.
    let (status, _) = market.ask("POST", "/api/market/app-reports", None, Some(problem_report(vec![]))).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn the_group_chat_is_translated_once_per_language_and_kept() {
    use orien_market::translate::Translator;
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), Arc::new(Fake::default()), MARKET)
        .unwrap()
        .with_translator(Translator::ForTests);
    let market = Market { app: Arc::new(app) };
    let (hello, same, emoji, gone) = store_for_tests(&market.app, |store| {
        let maya = store.create_account_with_email("Maya", "maya@example.com").unwrap().id;
        store.verified_wallet_for_tests(maya, &"1".repeat(64)).unwrap();
        let send = |body: &str| store.room_send(maya, body, &[], None, None).unwrap();
        let ids = (send("hello everyone"), send("same words"), send("🚀🚀 100"), send("bye"));
        store.room_remove(None, ids.3).unwrap();
        ids
    });
    let ask = json!({ "lang": "zh", "ids": [hello, same, emoji, gone, 999_999] });
    // Anyone can read the chat, signed in or not.
    let (status, answer) = market.ask("POST", "/api/market/room/translate", None, Some(ask.clone())).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let t = &answer["translations"];
    assert_eq!(t[hello.to_string()], "[zh] hello everyone");
    // Already in the reader's language, or nothing to translate: null.
    assert!(t[same.to_string()].is_null() && t.get(same.to_string()).is_some());
    assert!(t[emoji.to_string()].is_null() && t.get(emoji.to_string()).is_some());
    // Removed and unknown messages are never translated.
    assert!(t.get(gone.to_string()).is_none() && t.get("999999").is_none());

    // Kept: the next reader gets the same copy, with no second translation.
    let again = store_for_tests(&market.app, |store| {
        store.translation_today().unwrap()
    });
    assert_eq!(again.1, 2, "two messages went to the translator: {again:?}");
    let (_, answer) = market.ask("POST", "/api/market/room/translate", None, Some(ask)).await;
    assert_eq!(answer["translations"][hello.to_string()], "[zh] hello everyone");
    assert_eq!(store_for_tests(&market.app, |store| store.translation_today().unwrap()).1, 2, "nothing translated twice");

    // Another language is its own translation; unknown languages are refused.
    let (_, answer) = market.ask("POST", "/api/market/room/translate", None, Some(json!({ "lang": "ja", "ids": [hello] }))).await;
    assert_eq!(answer["translations"][hello.to_string()], "[ja] hello everyone");
    let (status, _) = market.ask("POST", "/api/market/room/translate", None, Some(json!({ "lang": "xx", "ids": [hello] }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn community_posts_and_replies_are_translated_once_per_language_and_kept() {
    use orien_market::translate::Translator;
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), Arc::new(Fake::default()), MARKET)
        .unwrap()
        .with_translator(Translator::ForTests);
    let market = Market { app: Arc::new(app) };
    let (post, reply, gone) = store_for_tests(&market.app, |store| {
        let maya = store.create_account_with_email("Maya", "maya@example.com").unwrap().id;
        store.verified_wallet_for_tests(maya, &"1".repeat(64)).unwrap();
        let post = store.add_post(maya, "good morning miners", None).unwrap();
        let reply = store.add_post(maya, "same here", Some(post)).unwrap();
        let gone = store.add_post(maya, "deleted", None).unwrap();
        store.remove_post(gone).unwrap();
        (post, reply, gone)
    });
    let ask = json!({ "lang": "es", "ids": [post, reply, gone, 999_999] });
    // Public, like the group chat: no sign-in needed.
    let (status, answer) = market.ask("POST", "/api/market/community/translate", None, Some(ask.clone())).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let t = &answer["translations"];
    assert_eq!(t[post.to_string()], "[es] good morning miners");
    assert!(t[reply.to_string()].is_null() && t.get(reply.to_string()).is_some());
    assert!(t.get(gone.to_string()).is_none() && t.get("999999").is_none());
    let spent = store_for_tests(&market.app, |store| store.translation_today().unwrap()).1;
    let (_, answer) = market.ask("POST", "/api/market/community/translate", None, Some(ask)).await;
    assert_eq!(answer["translations"][post.to_string()], "[es] good morning miners");
    assert_eq!(store_for_tests(&market.app, |store| store.translation_today().unwrap()).1, spent, "nothing translated twice");
}

#[tokio::test]
async fn direct_messages_are_translated_only_for_their_two_people_and_never_when_off() {
    use orien_market::translate::Translator;
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), Arc::new(Fake::default()), MARKET)
        .unwrap()
        .with_translator(Translator::ForTests);
    let market = Market { app: Arc::new(app) };
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let lena = sign_in_for_tests(&market.app, "Lena");
    let ids = |name: &str| store_for_tests(&market.app, |store| store.account_by_name(name).unwrap().unwrap());
    let (maya_id, sam_id) = (ids("Maya"), ids("Sam"));
    let (conversation, from_sam, from_maya) = store_for_tests(&market.app, |store| {
        let c = store.direct_conversation(sam_id, "Maya").unwrap();
        let a = store.send(c, sam_id, "你好，我想买", None).unwrap().0.id;
        let b = store.send(c, maya_id, "hello", None).unwrap().0.id;
        (c, a, b)
    });
    let path = format!("/api/market/conversations/{conversation}/translate");
    let ask = json!({ "lang": "en", "ids": [from_sam, from_maya] });
    let (status, answer) = market.ask("POST", &path, Some(&maya), Some(ask.clone())).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["translations"][from_sam.to_string()], "[en] 你好，我想买");
    // Her own message too, for reading back in her language.
    assert_eq!(answer["translations"][from_maya.to_string()], "[en] hello");
    // Not for anyone outside the conversation, nor signed out.
    let (status, _) = market.ask("POST", &path, Some(&lena), Some(ask.clone())).await;
    assert_ne!(status, StatusCode::OK);
    let (status, _) = market.ask("POST", &path, None, Some(ask.clone())).await;
    assert_ne!(status, StatusCode::OK);

    // Sam turns translation off: nothing from his conversations is translated, whoever asks.
    let (_, on) = market.ask("GET", "/api/market/translation", Some(&sam), None).await;
    assert_eq!(on["on"], true, "on unless turned off");
    market.ask("POST", "/api/market/translation", Some(&sam), Some(json!({ "on": false }))).await;
    let (_, on) = market.ask("GET", "/api/market/translation", Some(&sam), None).await;
    assert_eq!(on["on"], false);
    let (status, answer) = market.ask("POST", &path, Some(&maya), Some(json!({ "lang": "ja", "ids": [from_sam] }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    market.ask("POST", "/api/market/translation", Some(&sam), Some(json!({ "on": true }))).await;
    let (status, _) = market.ask("POST", &path, Some(&maya), Some(json!({ "lang": "ja", "ids": [from_sam] }))).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn group_chats_are_translated_for_their_members_only() {
    use orien_market::translate::Translator;
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), Arc::new(Fake::default()), MARKET)
        .unwrap()
        .with_translator(Translator::ForTests);
    let market = Market { app: Arc::new(app) };
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let lena = sign_in_for_tests(&market.app, "Lena");
    let ids = |name: &str| store_for_tests(&market.app, |store| store.account_by_name(name).unwrap().unwrap());
    let (maya_id, sam_id) = (ids("Maya"), ids("Sam"));
    let (group, from_sam, from_maya) = store_for_tests(&market.app, |store| {
        let g = store.create_group(maya_id, "Miners", &["Sam".to_string()]).unwrap();
        let a = store.group_send(g, sam_id, "你好，大家好", None, &[], None, None).unwrap().0;
        let b = store.group_send(g, maya_id, "hello", None, &[], None, None).unwrap().0;
        (g, a, b)
    });
    let path = format!("/api/market/groups/{group}/translate");
    let ask = json!({ "lang": "en", "ids": [from_sam, from_maya] });
    let (status, answer) = market.ask("POST", &path, Some(&maya), Some(ask.clone())).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["translations"][from_sam.to_string()], "[en] 你好，大家好");
    assert_eq!(answer["translations"][from_maya.to_string()], "[en] hello");
    // Not for anyone outside the group, nor signed out.
    let (status, _) = market.ask("POST", &path, Some(&lena), Some(ask.clone())).await;
    assert_ne!(status, StatusCode::OK);
    let (status, _) = market.ask("POST", &path, None, Some(ask.clone())).await;
    assert_ne!(status, StatusCode::OK);
    // An edit is translated again.
    store_for_tests(&market.app, |store| store.group_edit(group, sam_id, from_sam, "早上好").unwrap());
    let (_, answer) = market.ask("POST", &path, Some(&maya), Some(json!({ "lang": "en", "ids": [from_sam] }))).await;
    assert_eq!(answer["translations"][from_sam.to_string()], "[en] 早上好");
    // Sam turns translation off: his messages are left as written.
    market.ask("POST", "/api/market/translation", Some(&sam), Some(json!({ "on": false }))).await;
    let (status, answer) = market.ask("POST", &path, Some(&maya), Some(json!({ "lang": "ja", "ids": [from_sam, from_maya] }))).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(answer["translations"].get(from_sam.to_string()).is_none(), "{answer}");
    assert_eq!(answer["translations"][from_maya.to_string()], "[ja] hello");
}

#[tokio::test]
async fn validators_are_not_judged_by_an_old_hours_set_while_catching_up() {
    use orien_ledger::{Member, Operator};
    const COIN: u64 = 1_000_000_000;
    let fake = Arc::new(Fake::default());
    let app = App::new(
        Store::in_memory().unwrap(),
        folder(),
        "https://orien.network",
        true,
        Mailer::log_only(),
        Screener::off(),
        fake.clone(),
        MARKET,
    );
    let market = Market {
        app: Arc::new(app.unwrap().with_prices(Prices::fixed_for_tests(65_000.0))),
    };
    let joined = orien_crypto::Hash32([9; 32]);
    *fake.operators.lock().unwrap() = Some(orien_net::client::Operators {
        epoch: 800,
        from: 690,
        operators: vec![Operator {
            account: joined,
            address: "203.0.113.9:7101".into(),
            key: orien_crypto::Hash32([1; 32]),
            own: 10_000 * COIN,
            delegated: 0,
            backers: 0,
            commission: 50_000,
            raise: None,
        }],
        agreed: true,
    });
    // Just after a restart the checkpoints are followed only to epoch 700,
    // whose set the newcomer had not joined yet: no list beats a wrong one.
    let seat = Member {
        root: orien_crypto::Hash32([1; 32]),
        height: 16,
        stake: 2_940_000 * COIN,
        address: "seat:7101".into(),
        account: None,
        seat: Some(0),
    };
    *fake.members.lock().unwrap() = vec![seat.clone()];
    *fake.followed.lock().unwrap() = Some(700);
    let (status, body) = market
        .ask("GET", "/api/market/validators", None, None)
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");

    // Caught up, the newcomer is one of this hour's validators.
    let newcomer = Member {
        stake: 60_000 * COIN,
        address: "203.0.113.9:7101".into(),
        account: Some(joined),
        seat: None,
        ..seat.clone()
    };
    *fake.members.lock().unwrap() = vec![seat, newcomer];
    *fake.followed.lock().unwrap() = Some(800);
    let (status, body) = market
        .ask("GET", "/api/market/validators", None, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let chosen = body["validators"][0]["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|check| check["id"] == "chosen")
        .unwrap()
        .clone();
    assert_eq!(chosen["ok"], true, "{chosen}");
}

#[tokio::test]
async fn validators_are_listed_with_their_checks_and_their_operators_profile() {
    use orien_ledger::{Member, Operator};
    const COIN: u64 = 1_000_000_000;
    let fake = Arc::new(Fake::default());
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), fake.clone(), MARKET);
    let market = Market { app: Arc::new(app.unwrap().with_prices(Prices::fixed_for_tests(65_000.0))) };

    // Nothing to show while no validator can list them.
    let (status, _) = market.ask("GET", "/api/market/validators", None, None).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);

    // Aurora runs a validator, and has verified the wallet whose stake
    // backs it. Nobody has put a name to the other one, and it is neither
    // reachable nor among this hour's validators.
    let token = sign_in_for_tests(&market.app, "Aurora");
    let (_, me) = market.ask("GET", "/api/market/me", Some(&token), None).await;
    let wallet = me["account"]["wallet"].as_str().expect("the account's wallet").to_string();
    let (aurora, other) = (wallet.parse().unwrap(), orien_crypto::Hash32([9; 32]));
    let operator = |account, address: &str, delegated, commission| Operator {
        account,
        address: address.into(),
        key: orien_crypto::Hash32([1; 32]),
        own: 10_000 * COIN,
        delegated,
        backers: (delegated > 0) as u32,
        commission,
        raise: None,
    };
    let member = |account, stake, address: &str| Member {
        root: orien_crypto::Hash32([1; 32]),
        height: 16,
        stake,
        address: address.into(),
        account,
        seat: account.is_none().then_some(0),
    };
    *fake.members.lock().unwrap() =
        vec![member(None, 2_940_000 * COIN, "seat:7101"), member(Some(aurora), 60_000 * COIN, "203.0.113.5:7101")];
    *fake.answering.lock().unwrap() = vec![("203.0.113.5:7101".into(), Some("1.11.0".into()))];
    *fake.operators.lock().unwrap() = Some(orien_net::client::Operators {
        epoch: 700,
        from: 690,
        operators: vec![
            operator(aurora, "203.0.113.5:7101", 50_000 * COIN, 50_000),
            operator(other, "203.0.113.9:7101", 0, 500_000),
        ],
        agreed: true,
    });
    let say = MinersSay { shares: 900, reports: 900, against: 80, miners: 80, miners_against: 7, ..Default::default() };
    fake.miners_say.lock().unwrap().insert(aurora, say);

    let (status, body) = market.ask("GET", "/api/market/validators", None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!((body["epoch"].clone(), body["open"].clone(), body["opens_at"].clone()), (json!(700), json!(true), json!(690)));
    assert_eq!(body["newest_release"], "1.11.0");
    let failing = |listed: &Value| -> Vec<String> {
        let checks = listed["checks"].as_array().unwrap();
        checks.iter().filter(|check| check["ok"] == false).map(|check| check["id"].as_str().unwrap().to_string()).collect()
    };
    let first = &body["validators"][0];
    assert_eq!(first["account"], wallet);
    assert_eq!(first["profile"]["name"], "Aurora");
    assert_eq!((first["commission_percent"].clone(), first["backers"].clone()), (json!("5"), json!(1)));
    assert_eq!(first["staked_behind"], (50_000 * COIN).to_string());
    assert_eq!(first["room"], (150_000 * COIN).to_string());
    assert!((first["vote_share"].as_f64().unwrap() - 0.02).abs() < 1e-9);
    // No checkpoints are known in this test, so its record is too short to
    // go by; everything else about it is in order.
    assert_eq!(failing(first), ["agreeing"]);
    assert_eq!(first["stakeable"], false);
    // Wallets that put `miner_reports` on every card are not sent it.
    assert_eq!(first["operator_reports"]["miners_against"], 7);
    assert!(first.get("miner_reports").is_none());

    let second = &body["validators"][1];
    assert_eq!(second["profile"], Value::Null);
    assert_eq!(failing(second), ["reachable", "agreeing", "current", "chosen", "named"]);
    assert!(second["checks"][0]["says"].as_str().unwrap().contains("203.0.113.9:7101"));
    assert_eq!((second["weight"].clone(), second["stakeable"].clone()), (Value::Null, json!(false)));

    // Until its operator writes it a page of its own, a validator goes by
    // its operator's profile.
    assert_eq!((first["own_page"].clone(), first["operator"]["name"].clone()), (json!(false), json!("Aurora")));
    let page = format!("/api/market/me/validators/{wallet}");
    let (status, body) = market.ask("GET", &page, Some(&token), None).await;
    assert_eq!((status, body["verified"].clone(), body["page"].clone()), (StatusCode::OK, json!(true), Value::Null));
    let (status, _) = market.ask("GET", &page, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Only the account that verified the validator's wallet writes it.
    let stranger = sign_in_for_tests(&market.app, "Stranger");
    let words = json!({ "name": "Northern Lights", "bio": "Two machines, one in Oslo. Online since launch." });
    let (status, body) = market.ask("PUT", &page, Some(&stranger), Some(words.clone())).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    for bad in ["", "ab", "Orien Official", "Northern <b>Lights</b>"] {
        let (status, body) = market.ask("PUT", &page, Some(&token), Some(json!({ "name": bad }))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}: {body}");
    }
    let (status, body) = market.ask("PUT", &page, Some(&token), Some(words)).await;
    assert_eq!((status, body["page"]["name"].clone()), (StatusCode::OK, json!("Northern Lights")), "{body}");

    // A picture of its own, sent as the body and kept as a square JPEG.
    let mut png = Vec::new();
    image::DynamicImage::new_rgb8(900, 600).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let send = |bytes: Vec<u8>, who: &str| {
        let request = Request::builder().method("POST").uri(format!("{page}/picture")).header(header::COOKIE, format!("{COOKIE}={who}"));
        router(market.app.clone()).oneshot(request.body(Body::from(bytes)).unwrap())
    };
    assert_eq!(send(png.clone(), &stranger).await.unwrap().status(), StatusCode::BAD_REQUEST);
    assert_eq!(send(b"not a picture".to_vec(), &token).await.unwrap().status(), StatusCode::BAD_REQUEST);
    let response = send(png, &token).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let saved: Value = serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let picture = saved["page"]["picture"].as_str().expect("the picture's name").to_string();

    // The list shows the page at once, with the operator still named
    // beside it, and the name check is met by the page.
    let (_, body) = market.ask("GET", "/api/market/validators", None, None).await;
    let first = &body["validators"][0];
    assert_eq!((first["own_page"].clone(), first["profile"]["name"].clone()), (json!(true), json!("Northern Lights")));
    assert_eq!(first["profile"]["bio"], "Two machines, one in Oslo. Online since launch.");
    assert_eq!(first["profile"]["picture"], picture);
    assert_eq!(first["profile"]["picture_url"], format!("https://orien.network/api/market/images/{picture}"));
    assert_eq!(first["operator"]["name"], "Aurora");
    assert!(first["checks"][5]["says"].as_str().unwrap().contains("Northern Lights"));

    // Without its picture it keeps its name; without its wallet verified
    // on that account, the page no longer shows.
    let (status, body) = market.ask("DELETE", &format!("{page}/picture"), Some(&token), None).await;
    assert_eq!((status, body["page"]["picture"].clone()), (StatusCode::OK, Value::Null));
    store_for_tests(&market.app, |store| store.clear_validator_page(&wallet)).unwrap();
    market.app.validators_forget_for_tests();
    let (_, body) = market.ask("GET", "/api/market/validators", None, None).await;
    assert_eq!((body["validators"][0]["own_page"].clone(), body["validators"][0]["profile"]["name"].clone()), (json!(false), json!("Aurora")));
}

#[tokio::test]
async fn a_validators_own_words_are_screened_like_a_profile() {
    let market = Market::screened("casino");
    let token = sign_in_for_tests(&market.app, "Aurora");
    let (_, me) = market.ask("GET", "/api/market/me", Some(&token), None).await;
    let page = format!("/api/market/me/validators/{}", me["account"]["wallet"].as_str().unwrap());
    let (status, body) = market.ask("PUT", &page, Some(&token), Some(json!({ "name": "Lucky casino Node" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, body) = market.ask("PUT", &page, Some(&token), Some(json!({ "name": "Aurora Node", "bio": "Visit my casino." }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (_, body) = market.ask("GET", &page, Some(&token), None).await;
    assert_eq!(body["page"], Value::Null, "nothing refused is kept");
    let (status, _) = market.ask("PUT", &page, Some(&token), Some(json!({ "name": "Aurora Node", "bio": "Steady." }))).await;
    assert_eq!(status, StatusCode::OK);
}

/// A book order on a fake Solana, posted by Sam, for the round-4 tests.
struct Book {
    market: Market,
    payments: Arc<Fake>,
    chain: Arc<orien_market::books::FakeBookChain>,
    order_pk: [u8; 32],
    order_id: i64,
    secrets: Vec<[u8; 32]>,
    buyer_orien: [u8; 32],
    /// The order's buyer.
    sam: String,
    maya: String,
    ivy: String,
}

const BOOK_ORN: u64 = 1_000_000_000;
const BOOK_NOW: i64 = 1_800_000_000;

async fn book_with_window(max_fill_window: i64) -> Book {
    use orien_market::books::FakeBookChain;
    use orien_swap::book::{BookAccount, BookTerms, MIN_PART, Secrets};
    use orien_swap::solana;
    let payments = Arc::new(Fake::default());
    *payments.epoch.lock().unwrap() = 300;
    let filler = [0x99u8; 32];
    let chain = Arc::new(FakeBookChain::new(BOOK_NOW, filler));
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), payments.clone(), MARKET)
        .unwrap()
        .with_prices(Prices::fixed_for_tests(65_000.0))
        .with_book_chain(chain.clone())
        .with_max_order_lamports(5_000_000_000);
    let market = Market { app: Arc::new(app) };
    let sam = sign_in_for_tests(&market.app, "Sam");
    let maya = sign_in_for_tests(&market.app, "Maya");
    let ivy = sign_in_for_tests(&market.app, "Ivy");
    let secrets: Vec<[u8; 32]> = (0..64u8).map(|i| [i ^ 0x3c; 32]).collect();
    let tree = Secrets::from_secrets(&secrets).unwrap();
    let buyer_orien = [0xabu8; 32];
    let order_pk = [0x11u8; 32];
    let acct = BookAccount {
        terms: BookTerms {
            root: tree.root(),
            buyer: [0x22u8; 32],
            authority: [0x22u8; 32],
            filler,
            buyer_orien,
            orn_total: 1000 * BOOK_ORN,
            lamports_total: 500_000_000,
            expiry: BOOK_NOW + 7 * 24 * 3600,
            max_fill_window,
            min_part: MIN_PART,
        },
        orn_left: 1000 * BOOK_ORN,
        lamports_left: 500_000_000,
        used: 0,
        parts: Vec::new(),
    };
    chain.orders.lock().unwrap().insert(order_pk, acct);
    let secret_hex: Vec<String> = secrets.iter().map(hex::encode).collect();
    let (status, created) = market.ask("POST", "/api/market/books", Some(&sam), Some(json!({ "order_pubkey": solana::text(&order_pk), "secrets": secret_hex }))).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let order_id = created["order"]["id"].as_i64().unwrap();
    Book { market, payments, chain, order_pk, order_id, secrets, buyer_orien, sam, maya, ivy }
}

impl Book {
    /// `who` reserves `orn` ORN, paid to SOL address `sol`: the answer.
    async fn reserve(&self, who: &str, sol: u8, orn: u64) -> (StatusCode, Value) {
        let body = json!({ "seller_sol": orien_swap::solana::text(&[sol; 32]), "wallet": hex::encode([0xcdu8; 32]), "orn": orn });
        self.market.ask("POST", &format!("/api/market/books/{}/reserve", self.order_id), Some(who), Some(body)).await
    }

    /// Maya reserves 400 ORN and her lock (`seq`, ending at epoch `until`)
    /// is recorded as reported, without settling: the part's id, its
    /// index and its deadline on Solana.
    async fn filled_part(&self, seq: u64, until: u64) -> (i64, u8, i64) {
        self.filled_part_of(400 * BOOK_ORN, seq, until).await
    }

    /// As `filled_part`, for `orn` ORN.
    async fn filled_part_of(&self, orn: u64, seq: u64, until: u64) -> (i64, u8, i64) {
        let (status, res) = self.reserve(&self.maya, 0x33, orn).await;
        assert_eq!(status, StatusCode::OK, "{res}");
        let part = res["part"]["id"].as_i64().unwrap();
        let seller = res["part"]["seller"].as_i64().unwrap();
        let index = res["part"]["index"].as_u64().unwrap() as u8;
        let hash: [u8; 32] = hex::decode(res["part"]["hash"].as_str().unwrap()).unwrap().try_into().unwrap();
        let seller_orien = orien_crypto::Hash32([0xcdu8; 32]);
        self.payments.locks.lock().unwrap().push((seller_orien, seq, orien_ledger::Escrow { to: orien_crypto::Hash32(self.buyer_orien), amount: orn, hash, until }));
        store_for_tests(&self.market.app, |s| s.book_part_locked(part, seller, &hex::encode([0xcdu8; 32]), seq, Some(until)).unwrap());
        (part, index, self.deadline(index))
    }

    fn deadline(&self, index: u8) -> i64 {
        self.chain.orders.lock().unwrap()[&self.order_pk].parts.iter().find(|p| p.index == index).unwrap().deadline
    }

    fn state(&self, part: i64) -> String {
        store_for_tests(&self.market.app, |s| s.book_part(part).unwrap().unwrap().state)
    }

    fn set_clock(&self, t: i64) {
        *self.chain.clock.lock().unwrap() = t;
    }
}

/// Seen live: a seller with 131.507933248 ORN sold 131.5079. The ORN could
/// never be locked, and the buyer's SOL was held for four hours.
#[tokio::test]
async fn a_sale_the_seller_cant_pay_the_fee_of_holds_none_of_the_buyers_sol() {
    let book = book_with_window(4 * 3600).await;
    let seller = orien_crypto::Hash32([0xcdu8; 32]);
    let holds = |orn: u64| *book.payments.spendable.lock().unwrap() = vec![(seller, orn)];
    let untouched = || {
        let orders = book.chain.orders.lock().unwrap();
        orders[&book.order_pk].parts.is_empty() && orders[&book.order_pk].orn_left == 1000 * BOOK_ORN
    };
    holds(131_507_933_248);
    let (status, said) = book.reserve(&book.maya, 0x33, 131_507_900_000).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(said.to_string().contains("The most it can list is 131.376556692 ORN"), "{said}");
    assert!(untouched());
    // One unit past what the fee leaves, and then exactly that.
    let (status, _) = book.reserve(&book.maya, 0x33, 131_376_556_693).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(untouched());
    let (status, said) = book.reserve(&book.maya, 0x33, 131_376_556_692).await;
    assert_eq!(status, StatusCode::OK, "{said}");

    // Its ORN locked, the wallet is asked about again, not remembered.
    holds(0);
    let (status, _) = book.reserve(&book.maya, 0x33, 50 * BOOK_ORN).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Nobody can say what it holds: as before, the sale goes on.
    *book.payments.balances_unreadable.lock().unwrap() = true;
    let (status, said) = book.reserve(&book.maya, 0x33, 50 * BOOK_ORN).await;
    assert_eq!(status, StatusCode::OK, "{said}");
}

#[tokio::test]
async fn a_filled_part_whose_secret_got_out_is_claimed_for_the_seller_and_never_released() {
    use orien_market::books::settle_once;
    let book = book_with_window(4 * 3600).await;
    let (part, index, deadline) = book.filled_part(8, 310).await;
    // The server's own ORN claim landed on Orien but its answer was lost;
    // now too close to the deadline to claim ORN again, not yet too close
    // to claim the SOL.
    let seller_orien = orien_crypto::Hash32([0xcdu8; 32]);
    book.payments.claimed_locks.lock().unwrap().push((seller_orien, 8, orien_crypto::Hash32(book.buyer_orien), 400 * BOOK_ORN, book.secrets[index as usize]));
    book.set_clock(deadline - 300);
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.state(part), "orn_claimed");
    assert_eq!(book.chain.paid.lock().unwrap().len(), 1, "the seller's SOL claimed");
    assert!(book.chain.released.lock().unwrap().is_empty());
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.state(part), "done");
}

#[tokio::test]
async fn an_order_is_closed_only_on_two_no_account_reads_30_s_apart_and_a_filled_part_is_never_done_without_evidence() {
    use orien_market::books::settle_once;
    let book = book_with_window(4 * 3600).await;
    // A lock too short to claim from: the server never sends the secret.
    let (part, _, _) = book.filled_part(8, 300).await;
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.state(part), "filled");
    let order_state = || store_for_tests(&book.market.app, |s| s.book_order(book.order_id).unwrap().unwrap().state);
    let live = book.chain.orders.lock().unwrap()[&book.order_pk].clone();

    // One service says "no account": nothing changes.
    book.chain.orders.lock().unwrap().remove(&book.order_pk);
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!((order_state(), book.state(part)), ("open".to_string(), "filled".to_string()), "one read changes nothing");
    // It's there again: the read is forgotten.
    book.chain.orders.lock().unwrap().insert(book.order_pk, live);
    let _ = settle_once(&book.market.app).unwrap();
    book.chain.orders.lock().unwrap().remove(&book.order_pk);
    let t = *book.chain.clock.lock().unwrap();
    book.set_clock(t + 30);
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(order_state(), "open", "a read between said it was there");
    book.set_clock(t + 50);
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(order_state(), "open", "only 20 s apart");

    // Two reads 30 s apart: closed. The filled part went before its
    // deadline, but its secret never got out: not counted done.
    book.set_clock(t + 60);
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(order_state(), "closing", "a part is undecided: not final yet");
    assert_eq!(book.state(part), "filled", "no evidence it was sold");
    assert!(book.chain.paid.lock().unwrap().is_empty() && book.payments.claimed_locks.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_orn_claimed_part_is_not_done_on_one_no_account_read() {
    use orien_market::books::settle_once;
    let book = book_with_window(4 * 3600).await;
    let (part, _, _) = book.filled_part(8, 310).await;
    // The ORN go to the buyer; the seller's SOL claim is lost.
    *book.chain.lose_claims.lock().unwrap() = true;
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.state(part), "orn_claimed");
    book.chain.orders.lock().unwrap().remove(&book.order_pk);
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.state(part), "orn_claimed", "one read: still owed its SOL claim");
    let order_state = store_for_tests(&book.market.app, |s| s.book_order(book.order_id).unwrap().unwrap().state);
    assert_eq!(order_state, "open");
}

#[tokio::test]
async fn a_filled_part_past_its_deadline_is_released_only_once_orien_says_its_orn_were_not_claimed() {
    use orien_market::books::settle_once;
    let book = book_with_window(4 * 3600).await;
    // A lock too short to claim from: the server never sends the secret.
    let (part, _, deadline) = book.filled_part(8, 300).await;
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.state(part), "filled");
    assert!(book.payments.claimed_locks.lock().unwrap().is_empty());
    // Past the deadline while Orien can't be read: held.
    book.set_clock(deadline);
    *book.payments.locks_unreadable.lock().unwrap() = true;
    let _ = settle_once(&book.market.app).unwrap();
    let _ = settle_once(&book.market.app).unwrap();
    assert!(book.chain.released.lock().unwrap().is_empty(), "not released unchecked");
    assert_eq!(book.state(part), "filled");
    // Orien says the lock is still unclaimed: released.
    *book.payments.locks_unreadable.lock().unwrap() = false;
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.chain.released.lock().unwrap().len(), 1);
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.state(part), "released");
}

#[tokio::test]
async fn a_filled_part_is_not_released_before_its_locks_until_however_long_after_the_markets_claim() {
    use orien_market::books::settle_once;
    let book = book_with_window(4 * 3600).await;
    let (part, _, deadline) = book.filled_part(8, 310).await;
    // The server's ORN claim goes out at epoch 300, its outcome unknown:
    // anyone may finish it until epoch 310 begins.
    *book.payments.orn_claims_fail.lock().unwrap() = true;
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.state(part), "filled");
    book.set_clock(deadline + 10);
    for epoch in [303, 305, 309] {
        *book.payments.epoch.lock().unwrap() = epoch;
        let _ = settle_once(&book.market.app).unwrap();
        assert!(book.chain.released.lock().unwrap().is_empty(), "epoch {epoch}: the lock can still be claimed");
        assert_eq!(book.state(part), "filled");
    }
    // Its until begins, and a proof of that epoch's state shows no secret: released.
    *book.payments.epoch.lock().unwrap() = 310;
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.chain.released.lock().unwrap().len(), 1);
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.state(part), "released");
}

#[tokio::test]
async fn a_filled_part_is_not_released_on_a_certificate_fallback_answer() {
    use orien_market::books::settle_once;
    let book = book_with_window(4 * 3600).await;
    let (part, _, deadline) = book.filled_part(8, 300).await;
    *book.payments.epoch.lock().unwrap() = 305;
    *book.payments.locks_unproven.lock().unwrap() = true;
    book.set_clock(deadline);
    let _ = settle_once(&book.market.app).unwrap();
    let _ = settle_once(&book.market.app).unwrap();
    assert!(book.chain.released.lock().unwrap().is_empty(), "no secret seen proves nothing without the state's proof");
    assert_eq!(book.state(part), "filled");
    *book.payments.locks_unproven.lock().unwrap() = false;
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.chain.released.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_failed_epoch_read_never_keeps_a_filled_part_from_release() {
    use orien_market::books::settle_once;
    let book = book_with_window(4 * 3600).await;
    let (part, _, deadline) = book.filled_part(8, 310).await;
    // Orien's epoch can't be read when the ORN claim is tried, nor after.
    *book.payments.epoch_unreadable.lock().unwrap() = true;
    *book.payments.orn_claims_fail.lock().unwrap() = true;
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.state(part), "filled");
    book.set_clock(deadline + 10);
    *book.payments.epoch.lock().unwrap() = 311;
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.chain.released.lock().unwrap().len(), 1);
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.state(part), "released");
}

#[tokio::test]
async fn a_filled_part_the_sellers_wallet_claimed_before_its_deadline_is_done() {
    use orien_market::books::{BookChain, settle_once};
    let book = book_with_window(4 * 3600).await;
    let (part, index, _) = book.filled_part(8, 310).await;
    // The server's ORN claim lands, its answer lost: still filled here.
    *book.payments.orn_claim_answers_lost.lock().unwrap() = true;
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.payments.claimed_locks.lock().unwrap().len(), 1);
    assert_eq!(book.state(part), "filled");
    // The seller's wallet sees the secret on Orien and claims its SOL.
    let slot = book.chain.orders.lock().unwrap()[&book.order_pk].parts.iter().find(|p| p.index == index).unwrap().slot;
    book.chain.claim(&book.order_pk, slot, &[0x33u8; 32], &[0x22u8; 32], &book.secrets[index as usize]).unwrap();
    *book.chain.clock.lock().unwrap() += 30;
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.state(part), "done", "paid by its own claim: not released, no alarm");
    assert!(book.chain.released.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_part_is_held_only_as_long_as_the_sellers_lock_needs_and_can_be_abandoned() {
    use orien_market::books::settle_once;
    let book = book_with_window(4 * 3600).await;
    let (_, board) = book.market.ask("GET", "/api/market/swaps?coins=sol&sides=buy", None, None).await;
    assert_eq!(board["offers"].as_array().unwrap().len(), 1);
    // Held three hour-long epochs and an hour: the order's four hours.
    let (status, res) = book.reserve(&book.ivy, 0x44, 200 * BOOK_ORN).await;
    assert_eq!(status, StatusCode::OK, "{res}");
    let part = res["part"]["id"].as_i64().unwrap();
    let index = res["part"]["index"].as_u64().unwrap() as u8;
    assert_eq!(book.deadline(index), BOOK_NOW + 4 * 3600);
    // Only the seller who reserved it may give it up.
    let path = format!("/api/market/books/parts/{part}/abandon");
    let (status, _) = book.market.ask("POST", &path, Some(&book.maya), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, res) = book.market.ask("POST", &path, Some(&book.ivy), None).await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert_eq!(res["part"]["state"], "released");
    let (status, _) = book.market.ask("POST", &path, Some(&book.ivy), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "not twice");
    // Its lock can no longer be reported.
    let (status, _) = book.market.ask("POST", &format!("/api/market/books/parts/{part}/fill"), Some(&book.ivy), Some(json!({ "lock_from": hex::encode([0xcdu8; 32]), "lock_seq": 1 }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // A part with its lock reported can't be given up.
    let (filled, _, _) = book.filled_part(8, 310).await;
    let (status, _) = book.market.ask("POST", &format!("/api/market/books/parts/{filled}/abandon"), Some(&book.maya), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // On Solana the abandoned part goes back to the order at its deadline.
    let _ = settle_once(&book.market.app).unwrap();
    assert!(book.chain.released.lock().unwrap().is_empty(), "not before its deadline");
    book.set_clock(BOOK_NOW + 4 * 3600);
    let _ = settle_once(&book.market.app).unwrap();
    assert!(book.chain.released.lock().unwrap().iter().any(|(_, slot)| *slot == 0));
    assert_eq!(book.state(part), "released");
}

#[tokio::test]
async fn an_order_its_buyer_is_cancelling_leaves_the_board_and_is_not_sold_into() {
    let book = book_with_window(4 * 3600).await;
    let path = format!("/api/market/books/{}/cancelling", book.order_id);
    let listed = async || {
        let (_, board) = book.market.ask("GET", "/api/market/swaps?coins=sol&sides=buy", None, None).await;
        board["offers"].as_array().unwrap().len()
    };
    // Only its buyer may say so.
    assert_eq!(book.market.ask("POST", &path, None, None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(book.market.ask("POST", &path, Some(&book.maya), None).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(book.market.ask("POST", "/api/market/books/999/cancelling", Some(&book.sam), None).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(listed().await, 1);
    let (status, res) = book.market.ask("POST", &path, Some(&book.sam), Some(json!({}))).await;
    assert_eq!((status, &res["order"]["state"]), (StatusCode::OK, &json!("open")), "{res}");
    assert_eq!(listed().await, 0);
    let (status, res) = book.reserve(&book.maya, 0x33, 400 * BOOK_ORN).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(res["error"].as_str().unwrap().contains("being cancelled"), "{res}");
    // Its buyer still sees it, open until Solana shows it closed.
    let (_, mine) = book.market.ask("GET", "/api/market/books/mine", Some(&book.sam), None).await;
    assert_eq!(mine["orders"][0]["state"], "open");
}

#[tokio::test]
async fn an_order_that_cant_hold_a_part_long_enough_is_hidden_and_refused() {
    let book = book_with_window(2 * 3600).await;
    let (_, board) = book.market.ask("GET", "/api/market/swaps?coins=sol&sides=buy", None, None).await;
    assert!(board["offers"].as_array().unwrap().is_empty(), "{board}");
    let (status, res) = book.reserve(&book.maya, 0x33, 400 * BOOK_ORN).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(res["error"], "This buy order doesn't have enough time left to sell into.", "{res}");
    assert!(book.chain.orders.lock().unwrap()[&book.order_pk].parts.is_empty());
}

#[tokio::test]
async fn a_part_counts_done_when_any_of_its_sol_claims_landed() {
    use orien_market::books::settle_once;
    let book = book_with_window(4 * 3600).await;
    let (part, _, deadline) = book.filled_part(8, 310).await;
    // The first SOL claim seems lost, the second lands.
    *book.chain.lose_claims.lock().unwrap() = true;
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.state(part), "orn_claimed");
    *book.chain.lose_claims.lock().unwrap() = false;
    *book.chain.clock.lock().unwrap() += 90;
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.chain.claims.lock().unwrap().len(), 2);
    // As Solana turns out to have it: the first landed, the last didn't;
    // noticed only after the deadline.
    {
        let mut claims = book.chain.claims.lock().unwrap();
        claims[0].1 = true;
        claims[1].1 = false;
    }
    book.set_clock(deadline + 10);
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.state(part), "done", "paid, so no alarm and not released");
}

#[tokio::test]
async fn an_order_closed_with_an_undecided_last_part_becomes_done_once_that_part_proves_done() {
    use orien_market::books::{BookChain, settle_once};
    let book = book_with_window(4 * 3600).await;
    // Maya sells all 1000 ORN. The server's ORN claim lands, its answer lost.
    let (part, index, _) = book.filled_part_of(1000 * BOOK_ORN, 8, 310).await;
    *book.payments.orn_claim_answers_lost.lock().unwrap() = true;
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.state(part), "filled");
    // Her wallet claims the SOL itself: the order is fully bought and gone.
    let slot = book.chain.orders.lock().unwrap()[&book.order_pk].parts.iter().find(|p| p.index == index).unwrap().slot;
    book.chain.claim(&book.order_pk, slot, &[0x33u8; 32], &[0x22u8; 32], &book.secrets[index as usize]).unwrap();
    assert!(!book.chain.orders.lock().unwrap().contains_key(&book.order_pk));
    // Closed while Orien can't be read: the part is undecided, so closing.
    *book.payments.locks_unreadable.lock().unwrap() = true;
    let _ = settle_once(&book.market.app).unwrap();
    *book.chain.clock.lock().unwrap() += 30;
    let _ = settle_once(&book.market.app).unwrap();
    let order = || store_for_tests(&book.market.app, |s| s.book_order(book.order_id).unwrap().unwrap());
    assert_eq!(book.state(part), "filled");
    assert_eq!((order().state.as_str(), order().orn_left), ("closing", 1000 * BOOK_ORN), "nothing proven bought yet");
    let (_, mine) = book.market.ask("GET", "/api/market/books/mine", Some(&book_buyer(&book)), None).await;
    assert!(mine["orders"].as_array().unwrap().iter().any(|o| o["id"] == book.order_id && o["state"] == "closing"), "{mine}");
    let (status, _) = book.reserve(&book.maya, 0x33, 400 * BOOK_ORN).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "never reserved while closing");
    // Orien shows the secret out: the part is done, and so is the order.
    *book.payments.locks_unreadable.lock().unwrap() = false;
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(book.state(part), "done");
    let (status, mine) = book.market.ask("GET", "/api/market/books/mine", Some(&book_buyer(&book)), None).await;
    assert_eq!(status, StatusCode::OK);
    let o = mine["orders"].as_array().unwrap().iter().find(|o| o["id"] == book.order_id).unwrap().clone();
    assert_eq!((o["state"].as_str(), o["orn_left"].as_u64(), o["lamports_left"].as_u64()), (Some("done"), Some(0), Some(0)), "{o}");
    // Later passes change nothing.
    let _ = settle_once(&book.market.app).unwrap();
    assert_eq!(order().state, "done");
}

#[tokio::test]
async fn a_buyer_sees_how_far_each_sale_into_their_own_orders_is_and_nobody_else_does() {
    let book = book_with_window(4 * 3600).await;
    let buyer = book_buyer(&book);
    let filling = async |who: &str| {
        let (status, mine) = book.market.ask("GET", "/api/market/books/mine", Some(who), None).await;
        assert_eq!(status, StatusCode::OK);
        mine["filling"].as_array().unwrap().clone()
    };
    assert!(filling(&buyer).await.is_empty());
    // Ivy takes a part and gives it up; Maya's ORN lock is reported.
    let (status, res) = book.reserve(&book.ivy, 0x44, 200 * BOOK_ORN).await;
    assert_eq!(status, StatusCode::OK, "{res}");
    let ivys = res["part"]["id"].as_i64().unwrap();
    assert_eq!(filling(&buyer).await[0]["state"], "reserved");
    let (status, _) = book.market.ask("POST", &format!("/api/market/books/parts/{ivys}/abandon"), Some(&book.ivy), Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK);
    let (mayas, index, _) = book.filled_part(8, 310).await;

    let seen = filling(&buyer).await;
    let states: Vec<_> = seen.iter().map(|p| (p["id"].as_i64().unwrap(), p["state"].as_str().unwrap())).collect();
    assert_eq!(states, [(ivys, "released"), (mayas, "filled")], "one given up is still held on Solana, so still told");
    assert_eq!((seen[1]["order"].as_i64(), seen[1]["index"].as_u64(), seen[1]["orn"].as_u64()), (Some(book.order_id), Some(index.into()), Some(400 * BOOK_ORN)));
    // Nothing of who sells, or of the part's hash.
    for part in &seen {
        let mut keys: Vec<_> = part.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(keys, ["created", "id", "index", "lamports", "order", "orn", "state"]);
    }
    // The sellers see their own parts as before, not the buyer's view.
    assert!(filling(&book.maya).await.is_empty() && filling(&book.ivy).await.is_empty());
}

/// A session for the buyer of `book`'s order.
fn book_buyer(book: &Book) -> String {
    let buyer = store_for_tests(&book.market.app, |s| s.book_order(book.order_id).unwrap().unwrap().buyer);
    store_for_tests(&book.market.app, |s| s.start_session(buyer).unwrap())
}

#[tokio::test]
async fn a_stored_take_is_answered_as_taken_even_when_lookups_after_it_fail() {
    let market = Market::new();
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let payout = "99zcMPAgZwXxoLDwor424zro9BGMATTsMk8djqov2qKf";
    let wallet = verified_wallet(&market, &maya).await;
    let (status, body) = market.ask("POST", "/api/market/swaps", Some(&maya), Some(json!({ "swap_version": 5, "coin": "sol", "orn": 5_000_000_000u64, "lamports": 200_000_000u64, "payout": payout, "wallet": wallet }))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let id = body["offer"]["id"].as_i64().unwrap();
    market.ask("GET", "/api/market/swaps/mine", Some(&maya), None).await;
    market.app.fail_lookups_after_take_for_tests(true);
    let (status, body) = market.ask("POST", &format!("/api/market/swaps/{id}/take"), Some(&sam), Some(json!({ "address": "bb".repeat(32), "swap_version": 3 }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["swap"]["offer"]["id"], id, "{body}");
    // The take stands: the seller's wallet sees it taken.
    let (_, mine) = market.ask("GET", "/api/market/swaps/mine", Some(&maya), None).await;
    assert!(mine["swaps"].as_array().unwrap().iter().any(|s| s["offer"]["id"] == id && s["taker_name"] == "Sam"), "{mine}");
}

#[tokio::test]
async fn nexus_boards_are_private_and_reject_stale_writes() {
    let market = Market::new();
    let maya = sign_in_for_tests(&market.app, "Maya");
    let sam = sign_in_for_tests(&market.app, "Sam");
    let path = "/api/market/me/nexus";
    assert_eq!(market.ask("GET", path, None, None).await.0, StatusCode::UNAUTHORIZED);
    let mut update = json!({"revision":0,"board":{
        "tiles":["orn","watch","network","mining","weather","crypto",
                 "top","alerts","staking","rays","news","clocks"],
        "stars":[90,80],"cities":["London"],
        "clocks":["Tokyo"],"alerts":[{"coin":90,"usd":50000.0,"above":true,"fired":false}],
        "fahrenheit":false
    }});
    let (_, saved) = market.ask("POST", path, Some(&maya), Some(update.clone())).await;
    assert_eq!(saved, json!({"revision":1,"saved":true}));
    let (_, other) = market.ask("GET", path, Some(&sam), None).await;
    assert_eq!(other, json!({"revision":0,"board":null}));
    let (_, read) = market.ask("GET", path, Some(&maya), None).await;
    assert_eq!(read["board"], update["board"]);
    update["board"]["tiles"].as_array_mut().unwrap().push(json!("youtube"));
    update["board"]["youtube"] = json!(["UCyzIILxPmYH94f15MBIXHog"]);
    update["board"]["orn_source"] = json!("orien");
    let (_, stale) = market.ask("POST", path, Some(&maya), Some(update.clone())).await;
    assert_eq!(stale["saved"], false);
    update["revision"] = json!(1);
    let (_, saved) = market.ask("POST", path, Some(&maya), Some(update)).await;
    assert_eq!(saved, json!({"revision":2,"saved":true}));
    let (_, read) = market.ask("GET", path, Some(&maya), None).await;
    assert_eq!(read["board"]["youtube"], json!(["UCyzIILxPmYH94f15MBIXHog"]));
    assert_eq!(read["board"]["orn_source"], "orien");

    // An older phone must not receive unknown tiles or erase them on save.
    let v2 = "/api/market/me/nexus?layout=2";
    let mut expanded = read.clone();
    expanded["board"]["tiles"].as_array_mut().unwrap().insert(1, json!("earth"));
    expanded["board"]["tiles"].as_array_mut().unwrap().push(json!("system"));
    let (_, saved) = market.ask("POST", v2, Some(&maya), Some(expanded.clone())).await;
    assert_eq!(saved["saved"], true);
    let (_, mut older) = market.ask("GET", path, Some(&maya), None).await;
    assert_eq!(older["board"], read["board"]);
    older["board"]["fahrenheit"] = json!(true);
    let (_, saved) = market.ask("POST", path, Some(&maya), Some(older)).await;
    assert_eq!(saved["saved"], true);
    let (_, current) = market.ask("GET", v2, Some(&maya), None).await;
    assert_eq!(current["board"]["tiles"], expanded["board"]["tiles"]);
    assert_eq!(current["board"]["fahrenheit"], true);
}

#[tokio::test]
async fn orien_announcements_are_posted_by_announcers_and_read_by_everyone() {
    use orien_market::push::check_once;
    let market = Market::new();
    let orien = sign_in_for_tests(&market.app, "spaceface");
    let maya = sign_in_for_tests(&market.app, "Maya");

    // Signed out, the channel reads empty.
    let (status, body) = market.ask("GET", "/api/market/announcements", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "messages": [], "more": false, "can_post": false, "read": 0, "latest": null }));

    // Only announcers post, edit and delete.
    let news = json!({ "body": "Mainnet launches on Friday." });
    assert_eq!(market.ask("POST", "/api/market/announcements", None, Some(news.clone())).await.0, StatusCode::UNAUTHORIZED);
    let (status, body) = market.ask("POST", "/api/market/announcements", Some(&maya), Some(news.clone())).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(body["error"].as_str().unwrap().contains("only Orien"));

    // Maya's phone hears of a new announcement, from the channel.
    market.ask("POST", "/api/market/push/register", Some(&maya), Some(json!({ "token": "ab".repeat(32), "addresses": [] }))).await;
    let (status, body) = market.ask("POST", "/api/market/announcements", Some(&orien), Some(news)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let id = body["id"].as_i64().unwrap();
    let notebook = Notebook::default();
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 1);
    let payload: Value = serde_json::from_str(&notebook.0.lock().unwrap()[0].2).unwrap();
    assert_eq!(payload["aps"]["alert"]["title"], "Orien Announcements");
    assert_eq!(payload["aps"]["alert"]["body"], "Mainnet launches on Friday.");
    assert_eq!((payload["kind"].as_str(), payload["announcement"].as_i64()), (Some("announcement"), Some(id)));

    let path = format!("/api/market/announcements/{id}");
    assert_eq!(market.ask("PUT", &path, Some(&maya), Some(json!({ "body": "mine" }))).await.0, StatusCode::FORBIDDEN);
    assert_eq!(market.ask("DELETE", &path, Some(&maya), None).await.0, StatusCode::FORBIDDEN);
    assert_eq!(market.ask("PUT", &path, Some(&orien), Some(json!({ "body": "Mainnet launches on Saturday." }))).await.0, StatusCode::OK);
    let second = market.ask("POST", "/api/market/announcements", Some(&orien), Some(json!({ "body": "Wallet 2.0 is out." }))).await.1["id"].as_i64().unwrap();

    // Signed out: everything to read, nothing unread, nothing to post.
    let (_, body) = market.ask("GET", "/api/market/announcements", None, None).await;
    assert_eq!(body["messages"][0], json!({ "id": id, "body": "Mainnet launches on Saturday.", "pictures": [], "created": body["messages"][0]["created"], "edited": true }));
    assert_eq!((body["latest"].as_i64(), body["can_post"].as_bool()), (Some(second), Some(false)));
    let (_, body) = market.ask("GET", "/api/market/announcements/summary", None, None).await;
    assert_eq!((body["latest"]["id"].as_i64(), body["unread"].as_i64()), (Some(second), Some(0)));

    // Maya reads the first; one left unread. Marking back changes nothing.
    let (_, body) = market.ask("GET", "/api/market/announcements/summary", Some(&maya), None).await;
    assert_eq!((body["unread"].as_i64(), body["can_post"].as_bool()), (Some(2), Some(false)));
    let (_, body) = market.ask("POST", "/api/market/announcements/read", Some(&maya), Some(json!({ "upto": id }))).await;
    assert_eq!(body["read"], id);
    let (_, body) = market.ask("POST", "/api/market/announcements/read", Some(&maya), Some(json!({ "upto": 0 }))).await;
    assert_eq!(body["read"], id);
    assert_eq!(market.ask("GET", "/api/market/announcements/summary", Some(&maya), None).await.1["unread"], 1);
    assert_eq!(market.ask("GET", "/api/market/announcements", Some(&maya), None).await.1["read"], id);
    assert_eq!(market.ask("POST", "/api/market/announcements/read", None, Some(json!({ "upto": id }))).await.0, StatusCode::UNAUTHORIZED);
    let (_, body) = market.ask("GET", "/api/market/announcements", Some(&orien), None).await;
    assert_eq!(body["can_post"], true);

    assert_eq!(market.ask("DELETE", &path, Some(&orien), None).await.0, StatusCode::OK);
    assert_eq!(market.ask("DELETE", &path, Some(&orien), None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(market.ask("GET", "/api/market/announcements/summary", Some(&maya), None).await.1["unread"], 1);
}

#[tokio::test]
async fn apps_in_discover_are_described_in_the_readers_language_and_again_after_an_edit() {
    use orien_market::translate::Translator;
    use std::io::Write;
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), Arc::new(Fake::default()), MARKET)
        .unwrap()
        .with_translator(Translator::ForTests);
    let market = Market { app: Arc::new(app) };
    let data = std::env::temp_dir().join(format!("orien-app-words-{}", std::process::id()));
    let publish = |id: &str, version: &str, description: &str, about: &str| {
        let mut picture = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(512, 512, image::Rgba([90, 200, 60, 255])).write_to(&mut picture, image::ImageFormat::Png).unwrap();
        let manifest = json!({ "id": id, "name": "Tiny Tower", "version": version, "description": description, "about": about, "icon": "i.png", "screenshots": ["i.png"] });
        let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, bytes) in [("orien-app.json", manifest.to_string().into_bytes()), ("index.html", b"x".to_vec()), ("i.png", picture.into_inner())] {
            out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            out.write_all(&bytes).unwrap();
        }
        let zipped = out.finish().unwrap().into_inner();
        store_for_tests(&market.app, |store| orien_market::apps::publish(store, &data, &zipped).unwrap());
    };
    publish("tower", "1.0.0", "Build a tower.", "Stack floors.\nEarn Rays.");
    publish("translate", "1.0.0", "same words", "");
    let path = "/api/market/app-translations";
    let ask = json!({ "lang": "es", "ids": ["tower", "translate", "missing"] });
    let (status, answer) = market.ask("POST", path, None, Some(ask.clone())).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["descriptions"], json!({ "tower": "[es] Build a tower.", "translate": null }));
    assert_eq!(answer["about"], json!({}), "long texts only when asked for");
    let (_, answer) = market.ask("POST", path, None, Some(json!({ "lang": "es", "about": "tower" }))).await;
    assert_eq!(answer["about"]["tower"], "[es] Stack floors.\nEarn Rays.");

    // Kept: asked again, nothing goes to the translator.
    let spent = || store_for_tests(&market.app, |store| store.translation_today().unwrap()).1;
    assert_eq!(spent(), 3);
    market.ask("POST", path, None, Some(ask.clone())).await;
    assert_eq!(spent(), 3);
    // A new version with the same words is not translated again; new words are.
    publish("tower", "1.0.1", "Build a tower.", "Stack floors.\nEarn Rays.");
    market.ask("POST", path, None, Some(ask.clone())).await;
    assert_eq!(spent(), 3);
    publish("tower", "1.1.0", "Build a taller tower.", "Stack floors.\nEarn Rays.");
    let (_, answer) = market.ask("POST", path, None, Some(ask.clone())).await;
    assert_eq!(answer["descriptions"]["tower"], "[es] Build a taller tower.");
    assert_eq!(spent(), 4);

    // The store itself keeps the maker's words, and an app may be called "translate".
    let (_, listed) = market.ask("GET", "/api/market/apps/translate", None, None).await;
    assert_eq!(listed["app"]["description"], "same words");
    // Out of Discover, it is not translated; nor into a language there isn't.
    store_for_tests(&market.app, |store| store.app_pull("tower").unwrap());
    let (_, answer) = market.ask("POST", path, None, Some(ask)).await;
    assert!(answer["descriptions"].get("tower").is_none());
    assert_eq!(market.ask("POST", path, None, Some(json!({ "lang": "xx", "ids": [] }))).await.0, StatusCode::BAD_REQUEST);
    let _ = std::fs::remove_dir_all(&data);
}

#[tokio::test]
async fn orien_announcements_are_translated_once_per_language_and_again_after_an_edit() {
    use orien_market::translate::Translator;
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), Arc::new(Fake::default()), MARKET)
        .unwrap()
        .with_translator(Translator::ForTests);
    let market = Market { app: Arc::new(app) };
    let orien = sign_in_for_tests(&market.app, "cyph3r");
    let news = market.ask("POST", "/api/market/announcements", Some(&orien), Some(json!({ "body": "Mainnet launches on Friday." }))).await.1["id"].as_i64().unwrap();
    let same = market.ask("POST", "/api/market/announcements", Some(&orien), Some(json!({ "body": "same words" }))).await.1["id"].as_i64().unwrap();
    let gone = market.ask("POST", "/api/market/announcements", Some(&orien), Some(json!({ "body": "deleted soon" }))).await.1["id"].as_i64().unwrap();
    assert_eq!(market.ask("DELETE", &format!("/api/market/announcements/{gone}"), Some(&orien), None).await.0, StatusCode::OK);

    // Anyone reads the channel, signed in or not, so anyone may ask.
    let ask = json!({ "lang": "zh", "ids": [news, same, gone, 999_999] });
    let (status, answer) = market.ask("POST", "/api/market/announcements/translate", None, Some(ask.clone())).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["lang"], "zh");
    let t = &answer["translations"];
    assert_eq!(t[news.to_string()], "[zh] Mainnet launches on Friday.");
    assert!(t[same.to_string()].is_null() && t.get(same.to_string()).is_some());
    assert!(t.get(gone.to_string()).is_none() && t.get("999999").is_none());

    // Kept: asked again, nothing goes to the translator.
    let spent = store_for_tests(&market.app, |store| store.translation_today().unwrap()).1;
    assert_eq!(spent, 2);
    let (_, answer) = market.ask("POST", "/api/market/announcements/translate", None, Some(ask.clone())).await;
    assert_eq!(answer["translations"][news.to_string()], "[zh] Mainnet launches on Friday.");
    assert_eq!(store_for_tests(&market.app, |store| store.translation_today().unwrap()).1, spent, "nothing translated twice");
    let (_, answer) = market.ask("POST", "/api/market/announcements/translate", None, Some(json!({ "lang": "ja", "ids": [news] }))).await;
    assert_eq!(answer["translations"][news.to_string()], "[ja] Mainnet launches on Friday.");

    // An edit drops the kept translations: the new words are translated.
    let path = format!("/api/market/announcements/{news}");
    assert_eq!(market.ask("PUT", &path, Some(&orien), Some(json!({ "body": "Mainnet launches on Saturday." }))).await.0, StatusCode::OK);
    let (_, answer) = market.ask("POST", "/api/market/announcements/translate", None, Some(ask)).await;
    assert_eq!(answer["translations"][news.to_string()], "[zh] Mainnet launches on Saturday.");
    let (_, answer) = market.ask("POST", "/api/market/announcements/translate", None, Some(json!({ "lang": "ja", "ids": [news] }))).await;
    assert_eq!(answer["translations"][news.to_string()], "[ja] Mainnet launches on Saturday.");

    // A delete takes its translations with it; unknown languages are refused.
    assert_eq!(market.ask("DELETE", &path, Some(&orien), None).await.0, StatusCode::OK);
    let (_, answer) = market.ask("POST", "/api/market/announcements/translate", None, Some(json!({ "lang": "ja", "ids": [news] }))).await;
    assert!(answer["translations"].get(news.to_string()).is_none());
    let (status, _) = market.ask("POST", "/api/market/announcements/translate", None, Some(json!({ "lang": "xx", "ids": [same] }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // The edit and delete routes are untouched by the new one.
    assert_eq!(market.ask("PUT", "/api/market/announcements/translate", Some(&orien), Some(json!({ "body": "x" }))).await.0, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn simultaneous_community_and_room_posts_are_allowed_but_room_repeats_are_not() {
    let market = Market::new();
    let ana = sign_in_for_tests(&market.app, "Ana");
    let room = "/api/market/room/messages";
    let feed = "/api/market/community/posts";
    let draft = json!({"body":"Let players build houses, trade goods and manage shops!", "client_id":"one"});
    let post = json!({"body":draft["body"]});
    let (a, b) = tokio::join!(
        market.ask("POST", room, Some(&ana), Some(draft.clone())),
        market.ask("POST", feed, Some(&ana), Some(post))
    );
    assert_eq!(a.0, StatusCode::OK, "{a:?}");
    assert_eq!(b.0, StatusCode::OK, "{b:?}");
    // A retry with the same client ID replays the receipt. A fresh copy
    // in the same destination still gets the normal duplicate warning.
    let retry = market.ask("POST", room, Some(&ana), Some(draft)).await;
    assert_eq!(retry, a);
    let copy = json!({"body":"LET players build houses trade goods AND manage shops."});
    let refused = market.ask("POST", room, Some(&ana), Some(copy)).await;
    assert_eq!(refused.0, StatusCode::BAD_REQUEST);
    assert!(refused.1["error"].as_str().unwrap().contains("already shared"));
    let (status, _) = market.ask("POST", room, Some(&ana), Some(json!({"body":"What about fixing the lag while typing?"}))).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn memes_are_posted_remixed_and_read_with_their_parts() {
    let market = Market::screened("stolen");
    let cypher = sticker_sender(&market).await;
    let sam = sign_in_for_tests(&market.app, "Sam");
    let posts = "/api/market/community/posts";
    let refusal = |body: &Value| body["error"].as_str().unwrap_or_default().to_string();
    let meme = |more: Value| {
        let mut meme = json!({ "template": "the-talk", "lang": "de", "words": ["  The fans\nare loud ", ""], "moods": [null, "sad"] });
        meme.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        json!({ "body": "", "meme": meme })
    };

    // Refused: an unknown scene, words that don't fit it, none at all, too many, another mood or language, stolen words.
    for (bad, why) in [
        (json!({ "template": "nope" }), "that scene isn't in the meme maker"),
        (json!({ "words": ["one"] }), "that meme doesn't fit its scene"),
        (json!({ "words": [" ", ""] }), "write something on it first"),
        (json!({ "words": ["a".repeat(121), ""] }), "those captions have too many words"),
        (json!({ "moods": ["dance"] }), "an Orien can't make that face"),
        (json!({ "lang": "xx" }), "no such language"),
        (json!({ "friend": 99_999 }), "that Orien can't be in your meme"),
        (json!({ "from": 99_999 }), "the meme you're remixing is gone"),
    ] {
        let (status, body) = market.ask("POST", posts, Some(&sam), Some(meme(bad))).await;
        assert_eq!((status, refusal(&body).to_lowercase()), (StatusCode::BAD_REQUEST, why.to_lowercase()));
    }
    let (status, body) = market.ask("POST", posts, Some(&sam), Some(meme(json!({ "words": ["stolen", ""] })))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "screened: {body}");
    let mut both = meme(json!({}));
    both["body"] = json!("hello");
    assert_eq!(market.ask("POST", posts, Some(&sam), Some(both)).await.0, StatusCode::BAD_REQUEST, "a meme goes alone");

    // cyph3r's meme, starring their own Orien.
    let (status, body) = market.ask("POST", posts, Some(&cypher), Some(meme(json!({})))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let first = body["id"].as_i64().unwrap();

    // Who can be in Sam's memes: a stand-in for Sam, and the Oriens of people Sam follows.
    let troupe = "/api/market/community/memes/troupe";
    assert_eq!(market.ask("GET", troupe, None, None).await.0, StatusCode::UNAUTHORIZED);
    let (_, cast) = market.ask("GET", troupe, Some(&sam), None).await;
    assert_eq!(cast["friends"], json!([]), "cyph3r posted, but Sam doesn't follow them");
    let (_, feed) = market.ask("GET", "/api/market/community/feed", Some(&sam), None).await;
    let id = feed["posts"].as_array().unwrap().iter().find(|p| p["id"] == first).unwrap()["author"]["id"].clone();
    let follow = format!("/api/market/community/people/{id}/follow");
    assert_eq!(market.ask("POST", &follow, Some(&sam), None).await.0, StatusCode::OK);
    let (_, cast) = market.ask("GET", troupe, Some(&sam), None).await;
    assert_eq!(cast["you"]["adopted"], false);
    assert_eq!(cast["friends"].as_array().unwrap().len(), 1);
    assert_eq!(cast["friends"][0]["name"], "cyph3r");
    let friend = cast["friends"][0]["id"].clone();
    let (status, body) = market.ask("POST", posts, Some(&sam), Some(meme(json!({ "friend": friend, "from": first, "words": ["Same here", "Louder"] })))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let second = body["id"].as_i64().unwrap();
    // A remix keeps its scene.
    let other = meme(json!({ "template": "moon-launch", "from": first }));
    assert_eq!(market.ask("POST", posts, Some(&sam), Some(other)).await.0, StatusCode::BAD_REQUEST);

    let (_, feed) = market.ask("GET", "/api/market/community/feed", Some(&sam), None).await;
    let find = |feed: &Value, id: i64| feed["posts"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap().clone();
    let made = find(&feed, first);
    assert_eq!(made["body"], "The fans are loud");
    assert_eq!((made["meme"]["words"].clone(), made["meme"]["moods"].clone()), (json!(["The fans are loud", ""]), json!([null, "sad"])));
    assert_eq!((made["meme"]["remixes"].as_i64(), made["meme"]["from"].clone(), made["meme"]["lang"].as_str()), (Some(1), Value::Null, Some("de")));
    let remix = find(&feed, second);
    assert_eq!(remix["body"], "Same here\nLouder");
    assert_eq!(remix["meme"]["from"], json!({ "id": first, "name": "cyph3r" }));
    let actors = remix["meme"]["actors"].as_array().unwrap();
    assert_eq!((actors.len(), actors[0]["seed"].clone()), (2, cast["you"]["seed"].clone()));
    assert_eq!(actors[1]["seed"], made["meme"]["actors"][0]["seed"]);

    // Shared in the group chat, it comes with its parts, so the chat can draw it in the reader's language.
    let room = "/api/market/room/messages";
    let (status, body) = market.ask("POST", room, Some(&cypher), Some(json!({ "body": "", "post": second }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, page) = market.ask("GET", room, Some(&sam), None).await;
    assert_eq!(page["messages"].as_array().unwrap().last().unwrap()["post"]["meme"], remix["meme"]);

    // The credit goes with the post it remixed, and a deleted remix no longer counts.
    market.ask("DELETE", &format!("{posts}/{first}"), Some(&cypher), None).await;
    let (_, feed) = market.ask("GET", "/api/market/community/feed", Some(&sam), None).await;
    assert_eq!(find(&feed, second)["meme"]["from"], Value::Null);
}

#[tokio::test]
async fn anyone_can_ask_what_became_of_orders_but_not_who_traded() {
    const ORN: u64 = 1_000_000_000;
    let market = Market::new();
    sign_in_for_tests(&market.app, "Maya");
    sign_in_for_tests(&market.app, "Sam");
    let id = |name: &str| store_for_tests(&market.app, |s| s.account_by_name(name).unwrap().unwrap());
    let (maya, sam) = (id("Maya"), id("Sam"));
    let (sold, open) = store_for_tests(&market.app, |s| {
        let sold = s.swap_done_for_tests(maya, sam, 100 * ORN, "sol", 50_000_000);
        s.price_swap(sold, 4.5).unwrap();
        (sold, s.post_offer(maya, "sol", 200 * ORN, 100_000_000, Some("FoEVrwapoHbNbxLaDCGbwnbeoszu6LHB3ps1BvSZyDh1"), None).unwrap().id)
    });
    // No sign-in; what isn't an order, or isn't known, is passed over.
    let path = format!("/api/market/swaps/history/orders?of=sell-{open},sell-{sold},sell-{sold},sell-999,buy-999,sell-0,nonsense");
    let (status, answer) = market.ask("GET", &path, None, None).await;
    assert_eq!(status, StatusCode::OK);
    let at = answer["orders"][1]["at"].as_u64().unwrap();
    assert_eq!(
        answer,
        json!({ "orders": [
            { "side": "sell", "id": open, "state": "open", "orn": 200 * ORN, "lamports": 100_000_000, "filled": 0, "filled_lamports": 0, "usd": null, "at": null },
            { "side": "sell", "id": sold, "state": "filled", "orn": 100 * ORN, "lamports": 50_000_000, "filled": 100 * ORN, "filled_lamports": 50_000_000, "usd": 4.5, "at": at },
        ] }),
        "exactly this: nothing of either side"
    );
    for none in ["/api/market/swaps/history/orders?of=", "/api/market/swaps/history/orders"] {
        let (status, answer) = market.ask("GET", none, None, None).await;
        assert_eq!((status, answer), (StatusCode::OK, json!({ "orders": [] })));
    }
    let request = Request::builder().uri(&path).body(Body::empty()).unwrap();
    let response = router(market.app.clone()).oneshot(request).await.unwrap();
    assert_eq!(response.headers()[header::CACHE_CONTROL], "public, max-age=10");
}

/// Asks as the visitor at `from`.
async fn ask_from(market: &Market, from: &str, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
    let request = Request::builder().method(method).uri(path).header("cf-connecting-ip", from).header(header::CONTENT_TYPE, "application/json");
    let response = router(market.app.clone()).oneshot(request.body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test]
async fn a_pairing_is_closed_only_from_where_its_devices_are() {
    let market = Market::new();
    let (_, body) = ask_from(&market, "203.0.113.1", "POST", "/api/market/pair", json!({})).await;
    let mailbox = format!("/api/market/pair/{}", body["code"]);
    let (status, _) = ask_from(&market, "203.0.113.2", "PUT", &format!("{mailbox}/b"), json!({ "data": "eA==" })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ask_from(&market, "198.51.100.9", "DELETE", &mailbox, json!({})).await.0, StatusCode::NOT_FOUND);
    assert_eq!(ask_from(&market, "203.0.113.1", "GET", &format!("{mailbox}/b"), json!({})).await.0, StatusCode::OK, "still open");
    assert_eq!(ask_from(&market, "203.0.113.2", "DELETE", &mailbox, json!({})).await.0, StatusCode::OK);
    assert_eq!(ask_from(&market, "203.0.113.1", "GET", &format!("{mailbox}/b"), json!({})).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_visitor_starts_so_many_vaults_a_day_and_kept_ones_go_on() {
    let market = Market::new();
    let write = json!({ "token": "a".repeat(64), "blob": "eA==" });
    let vault = |i: usize| format!("/api/market/vault/{i:064x}");
    for i in 0..300 {
        assert_eq!(ask_from(&market, "203.0.113.1", "PUT", &vault(i), write.clone()).await.0, StatusCode::OK);
    }
    let (status, body) = ask_from(&market, "203.0.113.1", "PUT", &vault(300), write.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("tomorrow"), "{body}");
    assert_eq!(ask_from(&market, "203.0.113.1", "PUT", &vault(5), write.clone()).await.0, StatusCode::OK, "one already kept");
    assert_eq!(ask_from(&market, "203.0.113.2", "PUT", &vault(300), write.clone()).await.0, StatusCode::OK, "someone else");
    // Pictures are counted apart.
    for i in 0..300 {
        let (status, body) = ask_from(&market, "203.0.113.1", "PUT", &format!("{}/pictures/p", vault(i)), write.clone()).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let (status, _) = ask_from(&market, "203.0.113.1", "PUT", &format!("{}/pictures/p", vault(0)), write).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn another_sites_page_cant_change_anything_on_the_dashboard_or_frame_it() {
    let market = Market::new();
    let ask = |method: &str, origin: Option<&str>| {
        let mut request = Request::builder().method(method).uri("/api/admin/trades-goal").header("host", "vps.example.ts.net:8448").header("tailscale-user-login", "founder@example.com");
        if let Some(origin) = origin {
            request = request.header("origin", origin);
        }
        orien_market::admin::admin_router(market.app.clone(), orien_market::admin::Admins(Vec::new()), None).oneshot(request.body(Body::empty()).unwrap())
    };
    let refused = ask("POST", Some("https://evil.example")).await.unwrap();
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    for origin in [None, Some("https://vps.example.ts.net:8448")] {
        assert_ne!(ask("POST", origin).await.unwrap().status(), StatusCode::FORBIDDEN);
    }
    let page = ask("GET", Some("https://evil.example")).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    assert_eq!(page.headers()["x-frame-options"], "DENY");
    assert_eq!(page.headers()["content-security-policy"], "frame-ancestors 'none'");
}

/// A whole-fill order of Sam's on a fake Solana, for the old program's tests.
struct Funded {
    market: Market,
    payments: Arc<Fake>,
    chain: Arc<orien_market::orders::FakeOrderChain>,
    sam: String,
    maya: String,
    hash: [u8; 32],
}

const FUNDED_NOW: i64 = 1_800_000_000;

fn funded_market() -> Funded {
    let payments = Arc::new(Fake::default());
    *payments.epoch.lock().unwrap() = 300;
    let chain = Arc::new(orien_market::orders::FakeOrderChain::new(FUNDED_NOW));
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), payments.clone(), MARKET)
        .unwrap()
        .with_prices(Prices::fixed_for_tests(65_000.0))
        .with_order_chain(chain.clone());
    let market = Market { app: Arc::new(app) };
    let (sam, maya) = (sign_in_for_tests(&market.app, "Sam"), sign_in_for_tests(&market.app, "Maya"));
    Funded { market, payments, chain, sam, maya, hash: orien_ledger::types::lock_hash(&[0x55; 32]) }
}

impl Funded {
    /// Sam's order at Solana address `[pk; 32]`, and what posting it says.
    async fn post(&self, pk: u8, max_fill_window: i64) -> (StatusCode, Value) {
        use orien_swap::order::{OrderAccount, OrderTerms, STATE_OPEN};
        let terms = OrderTerms {
            hash: self.hash,
            buyer: [0x22; 32],
            authority: [0x22; 32],
            buyer_orien: [0xab; 32],
            orn_amount: 100 * BOOK_ORN,
            amount: 500_000_000,
            expiry: *self.chain.clock.lock().unwrap() + 7 * 24 * 3600,
            min_bond: 0,
            max_fill_window,
        };
        let acct = OrderAccount { state: STATE_OPEN, terms, base_lamports: 501_752_600, seller: [0; 32], fill_deadline: 0 };
        self.chain.orders.lock().unwrap().insert([pk; 32], acct);
        let body = json!({ "order_pubkey": orien_swap::solana::text(&[pk; 32]), "secret": hex::encode([0x55u8; 32]) });
        self.market.ask("POST", "/api/market/orders", Some(&self.sam), Some(body)).await
    }

    async fn reserve(&self, id: i64) -> (StatusCode, Value) {
        let body = json!({ "seller_sol": orien_swap::solana::text(&[0x33; 32]), "wallet": hex::encode([0xcdu8; 32]) });
        self.market.ask("POST", &format!("/api/market/orders/{id}/reserve"), Some(&self.maya), Some(body)).await
    }

    /// Posts an order, has Maya reserve it and records her lock without settling.
    async fn filled(&self, pk: u8) -> i64 {
        let (_, created) = self.post(pk, 4 * 3600).await;
        let id = created["order"]["id"].as_i64().unwrap();
        let (status, res) = self.reserve(id).await;
        assert_eq!(status, StatusCode::OK, "{res}");
        let escrow = orien_ledger::Escrow { to: orien_crypto::Hash32([0xab; 32]), amount: 100 * BOOK_ORN, hash: self.hash, until: 304 };
        self.payments.locks.lock().unwrap().push((orien_crypto::Hash32([0xcd; 32]), id as u64, escrow));
        let sol = orien_swap::solana::text(&[0x33; 32]);
        store_for_tests(&self.market.app, |s| s.mark_funded_filled(id, 2, &sol, &hex::encode([0xcdu8; 32]), id as u64, FUNDED_NOW + 4 * 3600, None).unwrap());
        id
    }

    fn settle(&self, t: i64) {
        *self.chain.clock.lock().unwrap() = t;
        orien_market::orders::settle_once(&self.market.app).unwrap();
    }

    fn state(&self, id: i64) -> (String, bool) {
        let order = store_for_tests(&self.market.app, |s| s.funded_order(id).unwrap().unwrap());
        (order.state, order.orn_claimed)
    }
}

#[tokio::test]
async fn an_old_orders_seller_is_paid_by_a_claim_that_landed_not_one_sent() {
    let f = funded_market();
    let id = f.filled(0x11).await;
    *f.chain.lose_claims.lock().unwrap() = true;
    f.settle(FUNDED_NOW);
    assert_eq!(f.state(id), ("filled".into(), true), "sent, not landed");
    f.settle(FUNDED_NOW + 60);
    assert_eq!(f.chain.sent.lock().unwrap().len(), 1, "given time to land");
    *f.chain.lose_claims.lock().unwrap() = false;
    f.settle(FUNDED_NOW + 90);
    assert_eq!(f.chain.sent.lock().unwrap().len(), 2, "sent again");
    assert_eq!(f.state(id), ("done".into(), true));
    assert_eq!(f.chain.claims.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn an_old_orders_orn_are_not_claimed_when_its_sol_might_not_follow() {
    let f = funded_market();
    // Too near the deadline.
    let late = f.filled(0x11).await;
    f.settle(FUNDED_NOW + 4 * 3600 - 600);
    assert_eq!(f.state(late), ("filled".into(), false));
    assert!(f.payments.claimed_locks.lock().unwrap().is_empty());
    // Past it, back on the board only once the lock can't be claimed any more.
    f.settle(FUNDED_NOW + 4 * 3600);
    assert!(f.chain.reopens.lock().unwrap().is_empty());
    *f.payments.epoch.lock().unwrap() = 304;
    f.settle(FUNDED_NOW + 4 * 3600);
    assert_eq!(f.state(late), ("open".into(), false));
    // Reopened on Solana behind this server's back: the SOL isn't held for Maya.
    let f = funded_market();
    let gone = f.filled(0x11).await;
    f.chain.orders.lock().unwrap().get_mut(&[0x11; 32]).unwrap().seller = [0x77; 32];
    f.settle(FUNDED_NOW);
    assert_eq!(f.state(gone), ("filled".into(), false));
    assert!(f.payments.claimed_locks.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_old_order_closed_after_its_deadline_is_not_called_paid() {
    let f = funded_market();
    let id = f.filled(0x11).await;
    *f.chain.lose_claims.lock().unwrap() = true;
    f.settle(FUNDED_NOW);
    f.settle(FUNDED_NOW + 4 * 3600);
    f.chain.orders.lock().unwrap().clear();
    let (_, synced) = f.market.ask("POST", &format!("/api/market/orders/{id}/sync"), Some(&f.maya), None).await;
    assert_eq!(synced["order"]["state"], "cancelled", "{synced}");
    // Gone before its deadline: only a claim does that.
    let f = funded_market();
    let id = f.filled(0x12).await;
    *f.chain.lose_claims.lock().unwrap() = true;
    f.settle(FUNDED_NOW + 60);
    f.chain.orders.lock().unwrap().clear();
    f.settle(FUNDED_NOW + 120);
    assert_eq!(f.state(id), ("done".into(), true));
}

#[tokio::test]
async fn an_old_order_is_reserved_only_with_time_to_settle_and_not_again_at_once() {
    let f = funded_market();
    let (status, res) = f.post(0x11, 2_399).await;
    assert_eq!((status, res["error"].as_str()), (StatusCode::BAD_REQUEST, Some("a buy order must give its seller at least 40 minutes")));
    let (_, created) = f.post(0x12, 2_400).await;
    let id = created["order"]["id"].as_i64().unwrap();
    assert_eq!(f.reserve(id).await.0, StatusCode::OK);
    assert_eq!(f.reserve(id).await.0, StatusCode::OK, "asked again: theirs already");
    // Never locked: it reopens, and Maya must leave it to others for a while.
    f.settle(FUNDED_NOW + 2_400);
    assert_eq!(f.chain.reopens.lock().unwrap().len(), 1);
    let (status, res) = f.reserve(id).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(res["error"].as_str().unwrap().contains("try again in an hour"), "{res}");
    // Nor right before the order expires.
    let (_, created) = f.post(0x13, 4 * 3600).await;
    *f.chain.clock.lock().unwrap() = FUNDED_NOW + 2_400 + 7 * 24 * 3600 - 2_000;
    let (status, res) = f.reserve(created["order"]["id"].as_i64().unwrap()).await;
    assert_eq!((status, res["error"].as_str()), (StatusCode::BAD_REQUEST, Some("This buy order doesn't have enough time left to sell into.")));
}

#[tokio::test]
async fn one_account_cant_hold_an_order_with_parts_it_never_locks() {
    use orien_market::books::settle_once;
    let book = book_with_window(4 * 3600).await;
    let (_, first) = book.reserve(&book.maya, 0x33, 100 * BOOK_ORN).await;
    let (status, _) = book.reserve(&book.maya, 0x33, 100 * BOOK_ORN).await;
    assert_eq!(status, StatusCode::OK);
    // Giving one up frees nothing on Solana before its deadline.
    let part = first["part"]["id"].as_i64().unwrap();
    assert_eq!(book.market.ask("POST", &format!("/api/market/books/parts/{part}/abandon"), Some(&book.maya), None).await.0, StatusCode::OK);
    let (status, res) = book.reserve(&book.maya, 0x33, 100 * BOOK_ORN).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(res["error"].as_str().unwrap().contains("already hold 2 parts"), "{res}");
    assert_eq!(book.reserve(&book.ivy, 0x44, 100 * BOOK_ORN).await.0, StatusCode::OK, "others still can");
    // Its time out, the order goes to others for an hour.
    let _ = settle_once(&book.market.app).unwrap();
    book.set_clock(BOOK_NOW + 4 * 3600);
    let _ = settle_once(&book.market.app).unwrap();
    let _ = settle_once(&book.market.app).unwrap();
    let (status, res) = book.reserve(&book.maya, 0x33, 100 * BOOK_ORN).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(res["error"].as_str().unwrap().contains("try again in an hour"), "{res}");
    book.set_clock(BOOK_NOW + 5 * 3600);
    assert_eq!(book.reserve(&book.maya, 0x33, 100 * BOOK_ORN).await.0, StatusCode::OK);
}

#[tokio::test]
async fn parts_with_their_orn_locked_dont_count_against_a_seller() {
    let book = book_with_window(4 * 3600).await;
    for seq in 0..3 {
        book.filled_part_of(100 * BOOK_ORN, seq, 304).await;
    }
    assert_eq!(book.reserve(&book.maya, 0x33, 100 * BOOK_ORN).await.0, StatusCode::OK);
}

impl Funded {
    /// Locks the order's ORN as Maya's lock `seq` until epoch `until`, and
    /// reports it: the answer.
    async fn report(&self, id: i64, seq: u64, until: u64) -> (StatusCode, Value) {
        let escrow = orien_ledger::Escrow { to: orien_crypto::Hash32([0xab; 32]), amount: 100 * BOOK_ORN, hash: self.hash, until };
        self.payments.locks.lock().unwrap().push((orien_crypto::Hash32([0xcd; 32]), seq, escrow));
        let body = json!({ "lock_from": hex::encode([0xcdu8; 32]), "lock_seq": seq });
        self.market.ask("POST", &format!("/api/market/orders/{id}/fill"), Some(&self.maya), Some(body)).await
    }
}

#[tokio::test]
async fn an_old_orders_lock_too_long_or_too_late_is_refused_and_the_buyer_isnt_kept_waiting() {
    let f = funded_market();
    let (_, created) = f.post(0x11, 4 * 3600).await;
    let id = created["order"]["id"].as_i64().unwrap();
    assert_eq!(f.reserve(id).await.0, StatusCode::OK);
    let (status, res) = f.report(id, 1, 307).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(res["error"].as_str().unwrap().contains("at most 6 epochs"), "{res}");
    // With exactly the margin left it can no longer settle.
    *f.chain.clock.lock().unwrap() = FUNDED_NOW + 4 * 3600 - 600;
    let (status, res) = f.report(id, 2, 306).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(res["error"].as_str().unwrap().contains("too little time"), "{res}");
    assert_eq!(f.state(id), ("open".into(), false));
    // At the deadline the buyer has the order back, whatever the lock says.
    f.settle(FUNDED_NOW + 4 * 3600);
    assert_eq!(f.chain.reopens.lock().unwrap().len(), 1);
    // It isn't sold again while Maya's locks could be claimed with its secret.
    f.settle(FUNDED_NOW + 6 * 3600);
    *f.payments.epoch.lock().unwrap() = 306;
    let ivy = sign_in_for_tests(&f.market.app, "Ivy");
    let body = json!({ "seller_sol": orien_swap::solana::text(&[0x44; 32]), "wallet": hex::encode([0xceu8; 32]) });
    let path = format!("/api/market/orders/{id}/reserve");
    let (status, res) = f.market.ask("POST", &path, Some(&ivy), Some(body.clone())).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(res["error"].as_str().unwrap().contains("still locked"), "{res}");
    *f.payments.epoch.lock().unwrap() = 307;
    assert_eq!(f.market.ask("POST", &path, Some(&ivy), Some(body)).await.0, StatusCode::OK);
}

#[tokio::test]
async fn an_old_orders_seller_is_paid_only_for_their_own_lock() {
    let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let f = funded_market();
    *f.chain.clock.lock().unwrap() = clock;
    let (_, created) = f.post(0x11, 4 * 3600).await;
    let id = created["order"]["id"].as_i64().unwrap();
    assert_eq!(f.reserve(id).await.0, StatusCode::OK);
    // Maya locks, but her time runs out before she reports it.
    let escrow = orien_ledger::Escrow { to: orien_crypto::Hash32([0xab; 32]), amount: 100 * BOOK_ORN, hash: f.hash, until: 304 };
    f.payments.locks.lock().unwrap().push((orien_crypto::Hash32([0xcd; 32]), 1, escrow));
    let late = clock + 5 * 3600;
    f.settle(late);
    assert_eq!(f.chain.reopens.lock().unwrap().len(), 1);

    let ivy = sign_in_for_tests(&f.market.app, "Ivy");
    let ask = async |who: &str, what: &str, body: Value| f.market.ask("POST", &format!("/api/market/orders/{id}/{what}"), Some(who), Some(body)).await;
    let sol = orien_swap::solana::text(&[0x44; 32]);
    let (maya_wallet, ivy_wallet) = (hex::encode([0xcdu8; 32]), hex::encode([0xceu8; 32]));
    let fill = |wallet: &str| json!({ "lock_from": wallet, "lock_seq": 1 });
    let refused = |(status, res): (StatusCode, Value), why: &str| {
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(res["error"].as_str().unwrap().contains(why), "{res}");
    };
    // Ivy can't pass Maya's lock off as hers, nor reserve with Maya's wallet.
    refused(ask(&ivy, "fill", fill(&maya_wallet)).await, "haven't reserved");
    refused(ask(&ivy, "reserve", json!({ "seller_sol": sol, "wallet": maya_wallet })).await, "another account");
    assert_eq!(ask(&ivy, "reserve", json!({ "seller_sol": sol, "wallet": ivy_wallet })).await.0, StatusCode::OK);
    refused(ask(&ivy, "fill", fill(&maya_wallet)).await, "isn't from the wallet");
    // Maya's own late report isn't paid to Ivy, and Ivy's sale waits for it.
    refused(ask(&f.maya, "fill", fill(&maya_wallet)).await, "ran out");
    let escrow = orien_ledger::Escrow { to: orien_crypto::Hash32([0xab; 32]), amount: 100 * BOOK_ORN, hash: f.hash, until: 304 };
    f.payments.locks.lock().unwrap().push((orien_crypto::Hash32([0xce; 32]), 1, escrow));
    refused(ask(&ivy, "fill", fill(&ivy_wallet)).await, "earlier seller");
    f.settle(late + 60);
    assert_eq!(f.state(id), ("open".into(), false));
    assert!(f.payments.claimed_locks.lock().unwrap().is_empty());
    assert!(f.chain.claims.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_old_order_filled_with_a_long_lock_before_the_limit_goes_back_if_its_secret_never_left() {
    let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let sol = orien_swap::solana::text(&[0x33; 32]);
    // Reported `left` seconds before its deadline, with a lock of 700 epochs.
    let filled = async |left: i64| {
        let f = funded_market();
        *f.chain.clock.lock().unwrap() = clock;
        let (_, created) = f.post(0x11, 4 * 3600).await;
        let id = created["order"]["id"].as_i64().unwrap();
        assert_eq!(f.reserve(id).await.0, StatusCode::OK);
        f.chain.orders.lock().unwrap().get_mut(&[0x11; 32]).unwrap().fill_deadline = clock + left;
        let _ = f.report(id, 1, 1_000).await;
        store_for_tests(&f.market.app, |s| s.mark_funded_filled(id, 2, &sol, &hex::encode([0xcdu8; 32]), 1, clock + left, None).unwrap());
        (f, id)
    };
    let (f, id) = filled(60).await;
    f.settle(clock + 30);
    assert_eq!(f.state(id), ("filled".into(), false), "not before its deadline");
    f.settle(clock + 60);
    assert_eq!((f.state(id), f.chain.reopens.lock().unwrap().len()), (("open".into(), false), 1));
    assert!(f.payments.claimed_locks.lock().unwrap().is_empty());
    let ivy = sign_in_for_tests(&f.market.app, "Ivy");
    let body = json!({ "seller_sol": orien_swap::solana::text(&[0x44; 32]), "wallet": hex::encode([0xceu8; 32]) });
    assert_eq!(f.market.ask("POST", &format!("/api/market/orders/{id}/reserve"), Some(&ivy), Some(body)).await.0, StatusCode::BAD_REQUEST, "not sold again before the lock ends");

    // Reported in time: a claim may have been tried, so it waits and the founder is told.
    let (f, id) = filled(3_600).await;
    f.settle(clock + 3_600);
    assert_eq!(f.state(id), ("filled".into(), false));
    assert!(f.chain.reopens.lock().unwrap().is_empty());
    assert!(f.market.app.alerts().in_trouble(&format!("funded-order-{id}-long-lock")));
    // Nor does one whose secret is out go back.
    let (f, id) = filled(60).await;
    f.payments.claimed_locks.lock().unwrap().push((orien_crypto::Hash32([0xcd; 32]), 1, orien_crypto::Hash32([0xab; 32]), 100 * BOOK_ORN, [0x55; 32]));
    f.settle(clock + 60);
    assert_eq!(f.state(id), ("filled".into(), true));
    assert!(f.chain.reopens.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_reservation_solana_refuses_doesnt_count_against_the_seller() {
    let f = funded_market();
    let (_, created) = f.post(0x11, 4 * 3600).await;
    let id = created["order"]["id"].as_i64().unwrap();
    let refused = Some("https://x: Transaction simulation failed: Error processing Instruction 0".to_string());
    *f.chain.fill_error.lock().unwrap() = refused.clone();
    for _ in 0..101 {
        let (_, res) = f.reserve(id).await;
        assert!(res["error"].as_str().unwrap().contains("simulation failed"), "{res}");
    }
    *f.chain.fill_error.lock().unwrap() = None;
    assert_eq!(f.reserve(id).await.0, StatusCode::OK);

    let book = book_with_window(4 * 3600).await;
    *book.chain.fill_error.lock().unwrap() = refused;
    let (_, res) = book.reserve(&book.maya, 0x33, 100 * BOOK_ORN).await;
    assert!(res["error"].as_str().unwrap().contains("Solana didn't take the part"), "{res}");
    *book.chain.fill_error.lock().unwrap() = None;
    assert_eq!(book.reserve(&book.maya, 0x33, 100 * BOOK_ORN).await.0, StatusCode::OK);
}

#[tokio::test]
async fn a_stranger_cant_lock_an_email_out_of_sign_in() {
    let market = Market::new();
    let try_from = |from: &'static str, code: String| {
        let body = json!({ "email": "maya@example.com", "code": code }).to_string();
        let request = Request::builder().method("POST").uri("/api/market/email/finish").header(header::CONTENT_TYPE, "application/json").header("cf-connecting-ip", from);
        router(market.app.clone()).oneshot(request.body(Body::from(body)).unwrap())
    };
    let mut code = market.app.code_for_tests("maya@example.com");
    let bad = |code: &str| if code == "000000" { "111111".to_string() } else { "000000".to_string() };
    for n in 0..30 {
        if n % 4 == 0 {
            code = market.app.another_code_for_tests("maya@example.com");
        }
        assert_eq!(try_from("203.0.113.9", bad(&code)).await.unwrap().status(), StatusCode::BAD_REQUEST);
    }
    assert_eq!(try_from("203.0.113.9", code.clone()).await.unwrap().status(), StatusCode::BAD_REQUEST, "out of tries, even with the right code");
    assert_eq!(try_from("198.51.100.4", code).await.unwrap().status(), StatusCode::OK, "someone else still signs in");
}

#[tokio::test]
async fn people_staked_behind_a_validator_that_left_are_told_once() {
    use orien_market::push::check_once;
    use orien_market::validator_stops::{Backing, look};
    let payments = Arc::new(Fake::default());
    *payments.epoch.lock().unwrap() = 30;
    let app = App::new(Store::in_memory().unwrap(), folder(), "https://orien.network", true, Mailer::log_only(), Screener::off(), payments.clone(), MARKET);
    let market = Market { app: Arc::new(app.unwrap().with_prices(Prices::fixed_for_tests(65_000.0))) };
    let id = |byte: u8| orien_crypto::Hash32([byte; 32]);
    let (operator, one, two, other) = (id(7), id(1), id(2), id(3));
    // A phone with two wallets behind the validator and hourly staking
    // rewards turned off, and a phone with none.
    let (phone, bystander) = ("ab".repeat(32), "cd".repeat(32));
    for (token, wallets) in [(&phone, vec![one.to_string(), two.to_string()]), (&bystander, vec![other.to_string()])] {
        let body = json!({ "token": token, "addresses": wallets, "mute": ["staking"], "staking": false });
        let (status, body) = market.ask("POST", "/api/market/push/register", None, Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let (status, body) = market.ask("GET", "/api/market/validators/stopped", None, None).await;
    assert_eq!((status, &body["stopped"]), (StatusCode::OK, &json!([])));

    let backing = Backing { epoch: 30, backers: [(operator, vec![one, two])].into(), ..Backing::default() };
    *payments.backing.lock().unwrap() = Some(backing);
    let last = look(&market.app, None).unwrap();
    assert_eq!(last, Some(30));
    assert_eq!(look(&market.app, last).unwrap(), Some(30));
    let notebook = Notebook::default();
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 1, "one phone, once, for both its wallets");
    assert_eq!(check_once(&market.app, &notebook).unwrap(), 0);
    let (token, _, payload) = notebook.0.lock().unwrap()[0].clone();
    assert_eq!(token, phone);
    let payload: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!((payload["kind"].as_str(), payload["stake"].as_str()), (Some("staking"), Some(operator.to_string().as_str())));
    let said = payload["aps"]["alert"]["body"].as_str().unwrap();
    assert_eq!(said, "A validator you staked behind has left. Your ORN there has stopped earning. Unstake it to stake elsewhere.");

    let (_, body) = market.ask("GET", "/api/market/validators/stopped", None, None).await;
    let stop = &body["stopped"][0];
    assert_eq!((stop["id"].as_i64(), stop["validator"].as_str(), stop["why"].as_str()), (Some(1), Some(operator.to_string().as_str()), Some("left")));
    assert!(stop["name"].is_null() && stop["since"].as_u64().is_some(), "{stop}");
    assert!(!body.to_string().contains(&one.to_string()), "it never says who has coins there");
}
