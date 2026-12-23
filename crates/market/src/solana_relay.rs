//! Solana for Orien Wallet, as a backup. The wallet asks free public Solana
//! services first and comes here when they turn it away; requests go on to a
//! Solana service whose key stays on this server. Swaps ask it together with
//! the public services.
use crate::api::App;
use axum::{
    Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use serde_json::Value;
use std::{sync::Arc, time::Duration};

/// Only what the wallet asks Solana, so the key can't be used for anything else.
const ALLOWED: &[&str] = &[
    "getAccountInfo",
    "getBalance",
    "getBlockHeight",
    "getBlockTime",
    "getFeeForMessage",
    "getLatestBlockhash",
    "getMinimumBalanceForRentExemption",
    "getMultipleAccounts",
    "getSignatureStatuses",
    "getSignaturesForAddress",
    "getSlot",
    "getTokenAccountsByOwner",
    "getTransaction",
    "isBlockhashValid",
    "sendTransaction",
    "simulateTransaction",
];

pub fn routes() -> Router<Arc<App>> {
    Router::new().route(
        "/api/market/solana",
        post(relay).layer(axum::extract::DefaultBodyLimit::max(16 * 1024)),
    )
}

fn refuse(status: StatusCode, message: &str) -> Response {
    (status, axum::Json(serde_json::json!({ "error": message }))).into_response()
}

/// The request as it is passed on: written again from what was read here, so
/// the service can't take it for another method (a name given twice, or in
/// other letters).
fn passed_on(request: &Value) -> Option<String> {
    let method = request.get("method")?.as_str().filter(|method| ALLOWED.contains(method))?;
    let mut out = serde_json::json!({ "jsonrpc": "2.0", "id": request.get("id").unwrap_or(&Value::Null), "method": method });
    if let Some(params) = request.get("params") {
        out["params"] = params.clone();
    }
    Some(out.to_string())
}

/// Told to ask again soon: the wallet turns to the other services meanwhile.
fn busy(message: &str) -> Response {
    let mut response = refuse(StatusCode::TOO_MANY_REQUESTS, message);
    response.headers_mut().insert(header::RETRY_AFTER, header::HeaderValue::from_static("5"));
    response
}

async fn relay(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Response {
    let Some(upstream) = app.solana_relay().map(str::to_owned) else {
        return refuse(StatusCode::NOT_FOUND, "no Solana relay here");
    };
    // One request at a time, never a batch, and only a method the wallet uses.
    let Ok(request) = serde_json::from_slice::<Value>(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "not JSON");
    };
    let Some(body) = passed_on(&request) else {
        return refuse(StatusCode::FORBIDDEN, "that Solana method isn't relayed");
    };
    let quota = if request["method"] == "sendTransaction" { &app.quotas.solana_sends } else { &app.quotas.solana_reads };
    if !quota.take(&crate::quota::visitor(&headers)) {
        return busy("too many Solana requests today; try again tomorrow");
    }
    // A place among those under way, waited for a moment.
    let place = app.quotas.solana_busy.clone().acquire_owned();
    let Ok(Ok(place)) = tokio::time::timeout(Duration::from_secs(3), place).await else {
        return busy("too many Solana requests right now; try again in a moment");
    };
    let answer = tokio::task::spawn_blocking(move || -> Result<(u16, String), String> {
        let _place = place;
        let response = ureq::post(&upstream)
            .config()
            .timeout_global(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .build()
            .header("Content-Type", "application/json")
            .send(&body)
            .map_err(|error| error.to_string())?;
        let status = response.status().as_u16();
        let text = response.into_body().read_to_string().map_err(|error| error.to_string())?;
        Ok((status, text))
    })
    .await;
    match answer {
        Ok(Ok((status, text))) => (
            StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY),
            [(header::CONTENT_TYPE, "application/json"), (header::CACHE_CONTROL, "no-store")],
            text,
        )
            .into_response(),
        // Never the upstream's address: it holds the key.
        _ => refuse(StatusCode::BAD_GATEWAY, "Solana didn't answer"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_passed_on_is_what_was_checked() {
        let read = |text: &str| passed_on(&serde_json::from_str::<Value>(text).unwrap()).map(|out| serde_json::from_str::<Value>(&out).unwrap());
        let asked = r#"{"jsonrpc":"2.0","id":1,"method":"getBalance","params":["abc",{"commitment":"confirmed"}]}"#;
        assert_eq!(read(asked).unwrap(), serde_json::from_str::<Value>(asked).unwrap());
        // A name given twice, or once more in other letters.
        assert!(read(r#"{"method":"getBalance","method":"getProgramAccounts"}"#).is_none());
        let twice = passed_on(&serde_json::from_str(r#"{"method":"getProgramAccounts","method":"getBalance","Method":"getProgramAccounts"}"#).unwrap()).unwrap();
        assert!(!twice.contains("getProgramAccounts"), "{twice}");
        assert!(read(r#"[{"method":"getBalance"}]"#).is_none(), "never a batch");
        assert!(read(r#"{"method":"requestAirdrop"}"#).is_none());
    }
}
