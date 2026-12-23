//! The address older wallets still ask for Solana. It passed their requests
//! on to a paid service; now every wallet asks the free public services by
//! itself, and this only turns them away.
//!
//! Kept because the old wallets keep asking: those from before 17 December
//! 2026 look nowhere else, and later ones come here after the free services. "Busy, ask
//! again soon" (429) is the answer all of them know: they rest it, then use
//! another service or show the balance as unavailable. Any other refusal
//! they would ask again at once, and an answer could be taken for Solana's.
use crate::api::App;
use axum::{
    Router,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use std::sync::Arc;

pub fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/market/solana", post(gone))
}

/// What was asked isn't even read. The oldest wallets wait 5 s at most,
/// whatever is said here.
async fn gone() -> Response {
    let message = "This address no longer reads Solana. Update Orien Wallet to see your balance.";
    (StatusCode::TOO_MANY_REQUESTS, [(header::RETRY_AFTER, "600"), (header::CACHE_CONTROL, "no-store")], axum::Json(serde_json::json!({ "error": message }))).into_response()
}
