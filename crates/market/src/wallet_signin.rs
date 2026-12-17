//! One ORIEN sign-in proof for an existing, unambiguous wallet link.
//! The nonce goes to the wallet. A separate secret stays in the requesting
//! browser, so a proof obtained in another browser cannot log this one in.
use crate::{
    api::{App, Failure, named_cookie},
    store::{COOKIE_SECONDS, Store, now, orien_address, random, token_hash},
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, HeaderValue, header},
    response::{IntoResponse, Response},
    routing::post,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use orien_crypto::signin;
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

const BROWSER: &str = "__Host-orien_wallet_login";
const LIFETIME: u64 = 120;
const PREVIEW: &str = "__Host-orien_login_preview";
const LINK: &str = "Use a wallet verified on exactly one ORIEN account, or sign in with email.";
const STALE: &str = "This sign-in expired or changed. Start again from the same browser.";
const INVALID: &str = "Could not verify this wallet signature. Start a new sign-in.";

pub(crate) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/wallet/sign-in/preview", post(preview))
        .route("/api/market/wallet/sign-in/challenge", post(challenge))
        .route("/api/market/wallet/sign-in/finish", post(finish))
        .layer(DefaultBodyLimit::max(68 * 1024))
}

impl Store {
    pub(crate) fn create_wallet_signins(&self) -> anyhow::Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS wallet_signins (
                browser TEXT PRIMARY KEY,
                nonce TEXT NOT NULL UNIQUE,
                account INTEGER NOT NULL,
                address TEXT NOT NULL,
                expires INTEGER NOT NULL,
                FOREIGN KEY(account,address) REFERENCES verified_wallets(account,address) ON DELETE CASCADE
             );
             CREATE INDEX IF NOT EXISTS wallet_signins_expiry ON wallet_signins(expires);",
        )?;
        Ok(())
    }

    // Never choose between legacy owners, even when one is suspended.
    fn login_owner(&self, address: &str) -> anyhow::Result<Option<i64>> {
        Ok(self
            .db
            .query_row(
                "SELECT MIN(account) FROM verified_wallets
             WHERE address=? AND proven IS NOT NULL HAVING COUNT(*)=1",
                [address],
                |r| r.get(0),
            )
            .optional()?)
    }

    fn begin_login(
        &self,
        address: &str,
        previous: Option<String>,
    ) -> Result<(String, String), Failure> {
        let browser = hex::encode(random::<32>()?);
        let nonce = hex::encode(random::<32>()?);
        let tx = self
            .db
            .unchecked_transaction()
            .map_err(anyhow::Error::from)?;
        tx.execute(
            "DELETE FROM wallet_signins WHERE expires<=? OR browser=?",
            params![now(), previous.as_deref().map(token_hash)],
        )
        .map_err(anyhow::Error::from)?;
        let account = self
            .login_owner(address)?
            .ok_or_else(|| Failure::Refused(LINK.into()))?;
        if self.is_suspended(account)? {
            return Err(Failure::Refused(LINK.into()));
        }
        tx.execute(
            "INSERT INTO wallet_signins(browser,nonce,account,address,expires) VALUES(?,?,?,?,?)",
            params![
                token_hash(&browser),
                nonce,
                account,
                address,
                now() + LIFETIME
            ],
        )
        .map_err(anyhow::Error::from)?;
        tx.commit().map_err(anyhow::Error::from)?;
        Ok((browser, nonce))
    }

    fn finish_login(&self, browser: &str, address: &str, nonce: &str) -> Result<String, Failure> {
        let tx = self
            .db
            .unchecked_transaction()
            .map_err(anyhow::Error::from)?;
        let account: i64 = tx
            .query_row(
                "DELETE FROM wallet_signins WHERE browser=? AND nonce=? AND address=? AND expires>?
             RETURNING account",
                params![token_hash(browser), nonce, address, now()],
                |row| row.get(0),
            )
            .optional()
            .map_err(anyhow::Error::from)?
            .ok_or_else(|| Failure::Refused(STALE.into()))?;
        if self.login_owner(address)? != Some(account) || self.is_suspended(account)? {
            tx.commit().map_err(anyhow::Error::from)?;
            return Err(Failure::Refused(LINK.into()));
        }
        let token = self.start_session(account)?;
        tx.commit().map_err(anyhow::Error::from)?;
        Ok(token)
    }
}

// Only the standalone test page still uses invitations. Their expiration
// has no effect on public logins or existing account sessions.
fn preview_access(app: &App, ticket: &str) -> Result<u64, Failure> {
    if ticket.len() != 64 || !ticket.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Failure::NotFound);
    }
    let config = std::fs::read_to_string(app.data_dir().join("wallet-signin-preview"))
        .map_err(|_| Failure::NotFound)?;
    let (expiry, digest) = config.trim().split_once(' ').ok_or(Failure::NotFound)?;
    let ttl = expiry
        .parse::<u64>()
        .unwrap_or_default()
        .saturating_sub(now());
    if ttl == 0
        || !openssl::memcmp::eq(
            &openssl::sha::sha256(ticket.as_bytes()),
            &hex::decode(digest)
                .ok()
                .and_then(|v| <[u8; 32]>::try_from(v).ok())
                .ok_or(Failure::NotFound)?,
        )
    {
        return Err(Failure::NotFound);
    }
    Ok(ttl.min(3600))
}

fn check_origin(app: &App, headers: &HeaderMap) -> Result<(), Failure> {
    if !app.origin().starts_with("https://")
        || headers.get(header::ORIGIN).and_then(|h| h.to_str().ok()) != Some(app.origin())
    {
        return Err(Failure::Forbidden("Open sign-in on ORIEN Network.".into()));
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Invite {
    ticket: Option<String>,
}

async fn preview(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(request): Json<Invite>,
) -> Result<Response, Failure> {
    check_origin(&app, &headers)?;
    let ticket = request
        .ticket
        .or_else(|| named_cookie(&headers, PREVIEW))
        .ok_or(Failure::NotFound)?;
    let ttl = preview_access(&app, &ticket)?;
    let cookie = HeaderValue::from_str(&format!(
        "{PREVIEW}={ticket}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age={ttl}"
    ))
    .map_err(|_| Failure::NotFound)?;
    Ok((
        [
            (header::SET_COOKIE, cookie),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        Json(json!({ "access": true })),
    )
        .into_response())
}

fn browser_request(app: &App, headers: &HeaderMap) -> Result<(), Failure> {
    check_origin(app, headers)?;
    match app.signed_in(headers) {
        Ok(_) => Err(Failure::Refused(
            "Already signed in. Refresh this page.".into(),
        )),
        Err(Failure::SignIn) => Ok(()),
        Err(error) => Err(error),
    }
}

fn browser_cookie(value: &str, seconds: u64) -> HeaderValue {
    HeaderValue::from_str(&format!(
        "{BROWSER}={value}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age={seconds}"
    ))
    .expect("hex login cookie")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Begin {
    address: String,
}

async fn challenge(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(request): Json<Begin>,
) -> Result<Response, Failure> {
    browser_request(&app, &headers)?;
    let address = request.address;
    if orien_address(&address).as_ref().ok() != Some(&address) {
        return Err(Failure::Refused("Invalid ORIEN wallet address.".into()));
    }
    let (browser, nonce) = app
        .store()
        .begin_login(&address, named_cookie(&headers, BROWSER))?;
    Ok((
        [
            (header::SET_COOKIE, browser_cookie(&browser, LIFETIME)),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        Json(json!({ "address": address, "nonce": nonce })),
    )
        .into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Finish {
    address: String,
    nonce: String,
    proof: String,
}

async fn finish(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(request): Json<Finish>,
) -> Result<Response, Failure> {
    browser_request(&app, &headers)?;
    let stale = || Failure::Refused(STALE.into());
    let invalid = || Failure::Refused(INVALID.into());
    let browser = named_cookie(&headers, BROWSER).ok_or_else(stale)?;
    let Finish {
        address,
        nonce,
        proof,
    } = request;
    if browser.len() != 64 || nonce.len() != 64 || address.len() != 64 || proof.len() > 65536 {
        return Err(invalid());
    }
    // Only spend CPU on pending requests. Recheck and consume atomically
    // after verification, without holding the database lock while verifying.
    let pending: bool = app.store().db.query_row(
        "SELECT EXISTS(SELECT 1 FROM wallet_signins WHERE browser=? AND nonce=? AND address=? AND expires>?)",
        params![token_hash(&browser), nonce, address, now()], |row| row.get(0),
    ).map_err(anyhow::Error::from)?;
    if !pending {
        return Err(stale());
    }
    let bytes = URL_SAFE_NO_PAD.decode(proof).map_err(|_| invalid())?;
    let signed: signin::Proof = borsh::from_slice(&bytes).map_err(|_| invalid())?;
    let signer = signin::verify(&signed, app.origin(), &nonce, now()).map_err(|_| invalid())?;
    if signer.to_string() != address {
        return Err(invalid());
    }
    let token = app.store().finish_login(&browser, &address, &nonce)?;
    let mut response = Json(json!({ "signedIn": true })).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.append(
        header::SET_COOKIE,
        app.session_cookie(&token, COOKIE_SECONDS),
    );
    headers.append(header::SET_COOKIE, browser_cookie("", 0));
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::{COOKIE, router},
        images::Folder,
        mail::Mailer,
        screen::Screener,
        wallets::Fake,
    };
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use http_body_util::BodyExt;
    use orien_net::keys::Wallet;
    use serde_json::Value;
    use tower::ServiceExt;

    const SITE: &str = "https://orien.network";
    async fn post(
        app: &Arc<App>,
        route: &str,
        cookie: &str,
        origin: &str,
        body: Value,
    ) -> (StatusCode, HeaderMap, Value) {
        let req = Request::post(format!("/api/market/wallet/sign-in/{route}"))
            .header(header::ORIGIN, origin)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = router(app.clone()).oneshot(req).await.unwrap();
        let (parts, body) = response.into_parts();
        let data = body.collect().await.unwrap().to_bytes();
        (
            parts.status,
            parts.headers,
            serde_json::from_slice(&data).unwrap(),
        )
    }

    #[tokio::test]
    async fn standalone_preview_still_requires_a_valid_invite() {
        let root =
            std::env::temp_dir().join(format!("orien-preview-{}", getrandom::u64().unwrap()));
        let app = Arc::new(
            App::new(
                Store::in_memory().unwrap(),
                Folder::open(&root.join("images")).unwrap(),
                SITE,
                true,
                Mailer::log_only(),
                Screener::off(),
                Arc::new(Fake::default()),
                &"a".repeat(64),
            )
            .unwrap(),
        );
        let file = root.join("wallet-signin-preview");
        let ticket = "3".repeat(64);
        let digest = hex::encode(openssl::sha::sha256(ticket.as_bytes()));
        let invite = json!({"ticket": ticket});
        assert_eq!(
            post(&app, "preview", "", SITE, invite.clone()).await.0,
            StatusCode::NOT_FOUND
        );
        std::fs::write(&file, format!("{} {digest}", now() - 1)).unwrap();
        assert_eq!(
            post(&app, "preview", "", SITE, invite.clone()).await.0,
            StatusCode::NOT_FOUND
        );
        std::fs::write(&file, format!("{} {digest}", now() + 3600)).unwrap();
        assert_eq!(
            post(&app, "preview", "", SITE, json!({"ticket":"4".repeat(64)}))
                .await
                .0,
            StatusCode::NOT_FOUND
        );
        let (status, headers, _) = post(&app, "preview", "", SITE, invite).await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            headers[header::SET_COOKIE]
                .to_str()
                .unwrap()
                .starts_with(PREVIEW)
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn signed_challenge_opens_only_the_linked_browser_account_once() {
        let root = std::env::temp_dir().join(format!("orien-login-{}", getrandom::u64().unwrap()));
        let images = Folder::open(&root.join("images")).unwrap();
        let mut wallet = Wallet::from_master(&root.join("test-wallet"), [47; 32], 1).unwrap();
        let address = wallet.address().to_string();
        let store = Store::in_memory().unwrap();
        let id = store.create_account("Alice", "alice").unwrap().id;
        store.verified_wallet_for_tests(id, &address).unwrap();
        let app = Arc::new(
            App::new(
                store,
                images,
                SITE,
                true,
                Mailer::log_only(),
                Screener::off(),
                Arc::new(Fake::default()),
                &"a".repeat(64),
            )
            .unwrap(),
        );
        let begin = json!({"address":address});
        // Public sign-in needs no invite, but still requires the original
        // browser, exact website origin, a fresh signature and one owner.
        assert_eq!(
            post(
                &app,
                "challenge",
                "",
                "https://other.example",
                begin.clone()
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        let (status, headers, challenge) = post(&app, "challenge", "", SITE, begin.clone()).await;
        assert_eq!(status, StatusCode::OK, "{challenge}");
        let cookie = headers[header::SET_COOKIE].to_str().unwrap();
        assert!(cookie.contains("Secure; HttpOnly; SameSite=Strict"));
        let cookie = cookie.split(';').next().unwrap();
        let nonce = challenge["nonce"].as_str().unwrap();
        let signed = |wallet: &mut Wallet, origin: &str, leaf| {
            let proof = wallet
                .sign_in(1, leaf, origin, nonce, now(), now() + 300)
                .unwrap();
            json!({"address":address,"nonce":nonce,"proof":URL_SAFE_NO_PAD.encode(borsh::to_vec(&proof).unwrap())})
        };
        let wrong = signed(&mut wallet, "https://other.example", 0);
        let valid = signed(&mut wallet, SITE, 1);
        let mut other = Wallet::from_master(&root.join("other-wallet"), [48; 32], 1).unwrap();
        let wrong_signer = signed(&mut other, SITE, 0);
        let wrong_browser = format!("{BROWSER}={}", "1".repeat(64));
        assert_eq!(
            post(
                &app,
                "finish",
                cookie,
                "https://other.example",
                valid.clone()
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        let mut tampered = valid.clone();
        tampered["proof"] = json!("invalid");
        let mut wrong_nonce = valid.clone();
        wrong_nonce["nonce"] = json!("b".repeat(64));
        let mut wrong_address = valid.clone();
        wrong_address["address"] = json!("c".repeat(64));
        for (browser, answer) in [
            ("", valid.clone()),
            (wrong_browser.as_str(), valid.clone()),
            (cookie, wrong_signer),
            (cookie, wrong),
            (cookie, tampered),
            (cookie, wrong_nonce),
            (cookie, wrong_address),
        ] {
            let (status, headers, _) = post(&app, "finish", browser, SITE, answer).await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert!(!headers.contains_key(header::SET_COOKIE));
        }
        let (status, headers, result) = post(&app, "finish", cookie, SITE, valid.clone()).await;
        assert_eq!(status, StatusCode::OK, "{result}");
        assert_eq!(result, json!({"signedIn":true}));
        let session = headers
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|v| v.to_str().unwrap())
            .find(|v| v.starts_with(&format!("{COOKIE}=")))
            .unwrap()
            .split(';')
            .next()
            .unwrap();
        assert_eq!(
            app.store()
                .session(session.split_once('=').unwrap().1)
                .unwrap(),
            Some(id)
        );
        assert_eq!(
            post(&app, "finish", cookie, SITE, valid).await.0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            post(&app, "challenge", session, SITE, begin).await.0,
            StatusCode::BAD_REQUEST
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn pending_expired_replaced_ambiguous_unlinked_and_suspended_are_denied() {
        let store = Store::in_memory().unwrap();
        let a = store.create_account("Alice", "alice").unwrap().id;
        let b = store.create_account("Bob", "bob").unwrap().id;
        let address = "f".repeat(64);
        let start = || store.begin_login(&address, None);
        assert!(start().is_err());
        store.start_proof(a, Some(&address), 0, "to").unwrap();
        assert!(start().is_err());
        store.mark_proven(a, &address).unwrap();
        let (browser, nonce) = start().ok().unwrap();
        let (second, next) = store
            .begin_login(&address, Some(browser.clone()))
            .ok()
            .unwrap();
        assert!(store.finish_login(&browser, &address, &nonce).is_err());
        store
            .db
            .execute("UPDATE wallet_signins SET expires=0", [])
            .unwrap();
        assert!(store.finish_login(&second, &address, &next).is_err());
        let (browser, nonce) = start().ok().unwrap();
        // Simulate a database created by a version that allowed two owners.
        let duplicate = "INSERT INTO verified_wallets(account,address,amount,epoch,created,proven) VALUES(?,?,1,1,1,2)";
        assert!(store.db.execute(duplicate, params![b, address]).is_err());
        store
            .db
            .execute_batch("DROP TRIGGER verified_orn_insert")
            .unwrap();
        store.db.execute(duplicate, params![b, address]).unwrap();
        store.create_proof_table().unwrap();
        // Preserve both existing links and the public lookup policy. Neither
        // the payout setting nor the public lookup is a login decision.
        assert!(store.is_verified_wallet(a, &address).unwrap());
        assert!(store.is_verified_wallet(b, &address).unwrap());
        assert!(start().is_err());
        assert!(store.finish_login(&browser, &address, &nonce).is_err());
        store.remove_proof(b, &address).unwrap();
        let (browser, nonce) = start().ok().unwrap();
        store.remove_proof(a, &address).unwrap();
        store.verified_wallet_for_tests(b, &address).unwrap();
        assert!(store.finish_login(&browser, &address, &nonce).is_err());
        let (browser, nonce) = start().ok().unwrap();
        store.suspend(b, "test").unwrap();
        assert!(start().is_err());
        assert!(store.finish_login(&browser, &address, &nonce).is_err());
    }
}
