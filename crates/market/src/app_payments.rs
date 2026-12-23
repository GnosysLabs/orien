//! Receipts for ORN paid in mini apps: which app, and which of its orders,
//! each payment was for. An ORN payment carries no memo on the network; it
//! is named by its payer and number (`from`, `seq`). When someone pays in an
//! app, their Orien Wallet records here, signed by the paying wallet, that
//! this payment was for this app and order. The app's server then asks
//! about that exact payment and serves it once, so:
//!
//! - an old payment can't be counted as a new purchase (it has no receipt
//!   for that order, or one the server has already used);
//! - apps sharing a receiving address never count each other's payments.
//!
//! - One receipt per payment, the first kept: only the paying wallet can
//!   sign one, so nobody else can claim a payment for another app.
//! - The amount and recipient a receipt names are what the wallet says;
//!   what's answered is what the network shows, once it shows the payment.

use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use axum::extract::{Path, State};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::api::{Answer, App, Failure, refused};
use crate::store::{Store, now, orien_address};

/// What the paying wallet signs, as a sign-in for the app's origin: the
/// payment's number and the app's order.
pub const PREFIX: &str = "orien-pay/1 ";
/// The longest order an app may name.
pub const MOST_ORDER: usize = 120;

/// The sign-in origin of a mini app.
pub fn origin(app: &str) -> String {
    format!("https://{app}.apps.orien.network")
}

/// The one-time value a receipt signs.
pub fn nonce(seq: u64, order: &str) -> String {
    format!("{PREFIX}{seq} {order}")
}

fn valid_app(id: &str) -> bool {
    (3..=40).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
        && !id.ends_with('-')
}

fn valid_order(order: &str) -> bool {
    order.chars().count() <= MOST_ORDER && !order.chars().any(char::is_control)
}

/// A receipt as kept, and as an app's server is told it.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Receipt {
    pub app: String,
    pub from: String,
    pub seq: u64,
    pub to: String,
    /// In ORN's smallest units, as a string (12.5 ORN = "12500000000").
    pub amount: String,
    pub order: String,
    pub memo: String,
    /// The network shows the payment: final, to `to`, for `amount`.
    #[serde(rename = "final")]
    pub settled: bool,
    /// When the wallet recorded it, in seconds since 1970.
    pub recorded: u64,
    #[serde(skip)]
    epoch: u64,
}

/// A wallet's receipt, as posted.
#[derive(Deserialize)]
pub struct Posted {
    /// The paying wallet's sign-in proof (base64) for the app's origin,
    /// over `orien-pay/1 <seq> <order>`.
    pub proof: String,
    pub to: String,
    pub amount: String,
    #[serde(default)]
    pub memo: String,
}

/// The paying wallet, payment number and order a receipt's proof names,
/// checked: signed by that wallet, for this app, recently.
pub fn signed(app: &str, proof: &str, now: u64) -> Result<(String, u64, String)> {
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(proof.trim_end_matches('=')).context("the receipt's signature isn't valid")?;
    let proof: orien_crypto::signin::Proof = borsh::from_slice(&bytes).context("the receipt's signature isn't valid")?;
    let said = proof.message.nonce.clone();
    let rest = said.strip_prefix(PREFIX).context("that isn't a payment receipt")?;
    let (seq, order) = rest.split_once(' ').context("that isn't a payment receipt")?;
    let seq: u64 = seq.parse().context("that isn't a payment receipt")?;
    ensure!(valid_order(order), "an order is up to {MOST_ORDER} characters");
    let from = orien_crypto::signin::verify(&proof, &origin(app), &said, now)
        .map_err(|why| anyhow::anyhow!("the receipt isn't signed for this app ({why:?})"))?;
    Ok((from.to_string(), seq, order.to_string()))
}

impl Store {
    pub(crate) fn create_app_payment_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS app_payments (
                payer TEXT NOT NULL, seq INTEGER NOT NULL,
                app TEXT NOT NULL, recipient TEXT NOT NULL, amount INTEGER NOT NULL,
                order_ref TEXT NOT NULL, memo TEXT NOT NULL,
                epoch INTEGER NOT NULL, recorded INTEGER NOT NULL,
                settled INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (payer, seq)
            );",
        )?;
        Ok(())
    }

    /// Keeps a wallet's receipt, checked. The first receipt for a payment
    /// stays: the same one again is fine; a different one is refused.
    pub fn record_app_payment(&self, app: &str, posted: &Posted, epoch: u64, now: u64) -> Result<Receipt> {
        ensure!(valid_app(app), "no such app");
        let (from, seq, order) = signed(app, &posted.proof, now)?;
        let to = orien_address(&posted.to)?;
        ensure!(to != from, "a wallet can't pay itself");
        let amount: u64 = posted.amount.parse().ok().filter(|a| *a > 0).context("the amount is in ORN's smallest units, a whole number")?;
        ensure!(valid_order(&posted.memo), "a memo is up to {MOST_ORDER} characters");
        if let Some(kept) = self.app_payment(&from, seq)? {
            ensure!(kept.app == app && kept.order == order && kept.to == to && kept.amount == amount.to_string(), "this payment already has a receipt");
            return Ok(kept);
        }
        self.db.execute(
            "INSERT INTO app_payments (payer, seq, app, recipient, amount, order_ref, memo, epoch, recorded) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![from, seq as i64, app, to, amount as i64, order, posted.memo, epoch as i64, now as i64],
        )?;
        self.app_payment(&from, seq)?.context("the receipt wasn't kept")
    }

    /// A payment's receipt, whichever app it's for.
    pub fn app_payment(&self, from: &str, seq: u64) -> Result<Option<Receipt>> {
        Ok(self
            .db
            .query_row(
                "SELECT app, payer, seq, recipient, amount, order_ref, memo, settled, recorded, epoch FROM app_payments WHERE payer = ?1 AND seq = ?2",
                params![from, seq as i64],
                |r| {
                    Ok(Receipt {
                        app: r.get(0)?,
                        from: r.get(1)?,
                        seq: r.get::<_, i64>(2)? as u64,
                        to: r.get(3)?,
                        amount: r.get::<_, i64>(4)?.to_string(),
                        order: r.get(5)?,
                        memo: r.get(6)?,
                        settled: r.get::<_, i64>(7)? != 0,
                        recorded: r.get::<_, i64>(8)? as u64,
                        epoch: r.get::<_, i64>(9)? as u64,
                    })
                },
            )
            .optional()?)
    }

    fn app_payment_settled(&self, from: &str, seq: u64, amount: u64) -> Result<()> {
        self.db.execute("UPDATE app_payments SET settled = 1, amount = ?3 WHERE payer = ?1 AND seq = ?2", params![from, seq as i64, amount as i64])?;
        Ok(())
    }
}

/// The amount the network shows paid to `to` by payment (`from`, `seq`),
/// once final, looking from a little before `epoch`.
fn on_network(payments: &dyn crate::wallets::Payments, from: &str, seq: u64, to: &str, epoch: u64) -> Result<Option<u64>> {
    let to: [u8; 32] = hex::decode(to)?.try_into().map_err(|_| anyhow::anyhow!("not an address"))?;
    let key = format!("{from}:{seq}");
    let credits = payments.credits(&orien_crypto::Hash32(to), epoch.saturating_sub(2))?;
    Ok(credits.into_iter().find(|c| !c.mined && c.key == key).map(|c| c.amount))
}

/// A receipt for this app, as the network shows it now.
pub fn look(store: &std::sync::Mutex<Store>, payments: &dyn crate::wallets::Payments, app: &str, from: &str, seq: u64) -> Result<Option<Receipt>> {
    let kept = crate::api::lock_store(&store).app_payment(from, seq)?;
    let Some(mut receipt) = kept.filter(|r| r.app == app) else { return Ok(None) };
    if !receipt.settled
        && let Some(amount) = on_network(payments, from, seq, &receipt.to, receipt.epoch)?
    {
        crate::api::lock_store(&store).app_payment_settled(from, seq, amount)?;
        receipt.amount = amount.to_string();
        receipt.settled = true;
    }
    Ok(Some(receipt))
}

async fn record(State(app): State<Arc<App>>, Path(id): Path<String>, Json(posted): Json<Posted>) -> Answer {
    let payments = app.payments();
    let epoch = tokio::task::spawn_blocking(move || payments.epoch()).await.map_err(|e| Failure::Broken(e.into()))?.unwrap_or(0);
    let receipt = app.store().record_app_payment(&id, &posted, epoch, now()).map_err(refused)?;
    Ok(Json(receipt).into_response())
}

async fn verify(State(app): State<Arc<App>>, Path((id, from, seq)): Path<(String, String, u64)>) -> Answer {
    let from = orien_address(&from).map_err(|e| Failure::Refused(e.to_string()))?;
    let found = tokio::task::spawn_blocking(move || look(app.store_cell(), app.payments().as_ref(), &id, &from, seq))
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(|e| Failure::Unavailable(format!("the network did not answer: {e:#}")))?;
    let receipt = found.ok_or(Failure::NotFound)?;
    Ok(([(axum::http::header::CACHE_CONTROL, "no-store")], Json(receipt)).into_response())
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/apps/{id}/payments", post(record))
        .route("/api/market/apps/{id}/payments/{from}/{seq}", get(verify))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_signing::tests::approval;
    use crate::wallets::Fake;

    fn hash(hex_text: &str) -> orien_crypto::Hash32 {
        orien_crypto::Hash32(hex::decode(hex_text).unwrap().try_into().unwrap())
    }

    #[test]
    fn a_payment_is_tied_to_one_app_and_order_and_answered_as_the_network_shows_it() {
        let store = std::sync::Mutex::new(Store::in_memory().unwrap());
        let shop = "a".repeat(64);
        let (payer, proof) = approval(7, &origin("alexandria"), &nonce(4, "book-118"), 1_000);
        let posted = Posted { proof: proof.clone(), to: shop.clone(), amount: "2500000000".into(), memo: "One book".into() };
        let kept = crate::api::lock_store(&store).record_app_payment("alexandria", &posted, 50, 1_010).unwrap();
        assert_eq!((kept.from.as_str(), kept.seq, kept.order.as_str(), kept.settled), (payer.as_str(), 4, "book-118", false));
        // The same receipt again is fine; another app can't claim it.
        assert!(crate::api::lock_store(&store).record_app_payment("alexandria", &posted, 50, 1_020).is_ok());
        assert!(crate::api::lock_store(&store).record_app_payment("other-app", &posted, 50, 1_020).is_err());
        // Nor can the same payment be named for another order.
        let (_, other_order) = approval(7, &origin("alexandria"), &nonce(4, "book-119"), 1_000);
        let changed = Posted { proof: other_order, to: shop.clone(), amount: "2500000000".into(), memo: String::new() };
        assert!(crate::api::lock_store(&store).record_app_payment("alexandria", &changed, 50, 1_020).is_err());

        // Not on the network yet: not final. Another app's server never sees it.
        let network = Fake::default();
        assert!(!look(&store, &network, "alexandria", &payer, 4).unwrap().unwrap().settled);
        assert!(look(&store, &network, "other-app", &payer, 4).unwrap().is_none());
        assert!(look(&store, &network, "alexandria", &payer, 5).unwrap().is_none());
        // On the network: final, at the amount the network shows.
        network.orders.lock().unwrap().push((hash(&shop), hash(&payer), 4, 2_500_000_000));
        let seen = look(&store, &network, "alexandria", &payer, 4).unwrap().unwrap();
        assert!(seen.settled);
        assert_eq!(seen.amount, "2500000000");
    }

    #[test]
    fn only_the_paying_wallet_signs_a_receipt_for_that_app_recently() {
        let store = Store::in_memory().unwrap();
        let shop = "b".repeat(64);
        let post = |proof: String| Posted { proof, to: shop.clone(), amount: "1".into(), memo: String::new() };
        // Signed for another app's origin.
        let (_, elsewhere) = approval(7, &origin("other-app"), &nonce(1, ""), 1_000);
        assert!(store.record_app_payment("alexandria", &post(elsewhere), 0, 1_010).is_err());
        // Not a receipt at all: a sign-in.
        let (_, sign_in) = approval(7, &origin("alexandria"), "abc123", 1_000);
        assert!(store.record_app_payment("alexandria", &post(sign_in), 0, 1_010).is_err());
        // Too old.
        let (_, old) = approval(7, &origin("alexandria"), &nonce(1, ""), 1_000);
        assert!(store.record_app_payment("alexandria", &post(old.clone()), 0, 9_999).is_err());
        // Good, with no order.
        assert!(store.record_app_payment("alexandria", &post(old), 0, 1_010).is_ok());
    }
}
