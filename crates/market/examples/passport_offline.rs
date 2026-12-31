//! Disposable Market for the two-client passport check. No listener or real accounts.
//! Only the test runner can access the router, through its private stdin/stdout pipes.
use anyhow::{Result, bail};
use axum::{
    body::Body,
    http::{Request, header},
};
use http_body_util::BodyExt;
use orien_market::{
    api::{self, App, COOKIE, sign_in_for_tests, store_for_tests},
    images::Folder,
    mail::Mailer,
    screen::Screener,
    store::Store,
    wallets::Fake,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, BufRead, Write},
    path::Path,
    sync::Arc,
};
use tower::ServiceExt;

fn market(dir: &Path) -> Result<Arc<App>> {
    Ok(Arc::new(App::new(
        Store::open(&dir.join("passport.db"))?,
        Folder::open(&dir.join("images"))?,
        "https://offline.invalid",
        false,
        Mailer::log_only(),
        Screener::refusing_for_tests("blocked-test-phrase"),
        Arc::new(Fake::default()),
        &format!("{:064x}", 99),
    )?))
}

fn reply(data: Value) -> Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{data}")?;
    out.flush()?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    // The runner supplies an empty working directory and removes it on exit.
    let dir = std::env::current_dir()?;
    anyhow::ensure!(
        dir.read_dir()?.next().is_none(),
        "expected an empty temporary directory"
    );
    let app = market(&dir)?;
    let mut sessions = BTreeMap::new();
    let mut ids = BTreeMap::new();
    for name in ["Robin", "Sage", "Fern", "Piper", "Ash", "Ivy", "Lark"] {
        let session = sign_in_for_tests(&app, name);
        ids.insert(
            name,
            store_for_tests(&app, |s| s.account_id_for_tests(name)),
        );
        sessions.insert(name, session);
    }
    let mut routes = api::router(app);
    reply(json!(ids))?;
    for line in io::stdin().lock().lines() {
        let input: Value = serde_json::from_str(&line?)?;
        if input["restart"] == true {
            drop(routes);
            routes = api::router(market(&dir)?);
            reply(json!({"restarted":true}))?;
            continue;
        }
        let user = input["user"].as_str().unwrap_or_default();
        let path = input["path"].as_str().unwrap_or_default();
        let Some(token) = sessions.get(user) else {
            bail!("unknown test member")
        };
        let post = !input["body"].is_null();
        let allowed = match (post, path) {
            (_, "community/passport")
            | (false, "community/passport/incoming")
            | (true, "notices/seen") => true,
            (false, p) => p.starts_with("users/") || p.starts_with("notices?") || p.starts_with("community/members?q="),
            (true, p) => p.starts_with("accounts/") && p.ends_with("/block"),
        };
        anyhow::ensure!(allowed, "unexpected test route");
        let request = Request::builder()
            .method(if post { "POST" } else { "GET" })
            .uri(format!("/api/market/{path}"))
            .header(header::COOKIE, format!("{COOKIE}={token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(if post {
                Body::from(input["body"].to_string())
            } else {
                Body::empty()
            })?;
        let response = routes.clone().oneshot(request).await?;
        let status = response.status().as_u16();
        let bytes = response.into_body().collect().await?.to_bytes();
        let data: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        reply(json!({"status":status,"data":data}))?;
    }
    Ok(())
}
