//! The list of outside exchanges Orien Wallet offers beside Orien Exchange.
//! The founder's main wallet signs it in Orien Approvals, as it signs app
//! versions: a sign-in for the dashboard's address whose one-time value
//! names the list's exact text. Wallets show only a list signed so, so a
//! list this server serves but the founder didn't sign never reaches anyone.
//!
//! The list waits here as a draft (`orien-market exchanges-draft FILE`)
//! until it's signed; then it's served at orien.network/exchanges.json as
//! `{ "list": <the exact text signed>, "signer", "signature" }`.

use anyhow::{Context, Result, bail, ensure};
use axum::extract::State;
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use base64::Engine;
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use std::sync::Arc;

use crate::api::{App, Answer, Failure};
use crate::app_signing::DASHBOARD;
use crate::store::Store;

/// How far ahead a list may expire: the wallet refuses more.
const LONGEST: u64 = 400 * 24 * 3600;
/// The most a logo may weigh.
const LOGO_MAX: u64 = 512 * 1024;

/// The one-time value a list's signature names.
pub fn message(list: &str) -> String {
    format!("orien-exchanges/1 {}", blake3::hash(list.as_bytes()).to_hex())
}

/// Checks a list's text as the wallet will read it, at `now`.
pub fn check(list: &str, now: u64) -> Result<()> {
    let parsed: Value = serde_json::from_str(list).context("the list isn't JSON")?;
    ensure!(parsed["v"] == 1, "the list's v must be 1");
    let expires = parsed["expires"].as_u64().context("the list needs expires, in unix seconds")?;
    ensure!(expires > now, "the list has already expired");
    ensure!(expires <= now + LONGEST, "the list may expire at most 400 days ahead");
    ensure!(!has_control(&parsed), "the list has control characters in its text");
    let exchanges = parsed["exchanges"].as_array().context("the list needs an exchanges array")?;
    ensure!(exchanges.len() <= 12, "the list may hold at most 12 exchanges");
    let mut ids = std::collections::HashSet::new();
    for e in exchanges {
        let id = e["id"].as_str().filter(|s| !s.is_empty()).context("every exchange needs an id")?;
        ensure!(
            id.len() <= 40 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "{id}: an id is 1 to 40 lowercase letters, digits or -"
        );
        ensure!(ids.insert(id), "{id} is listed twice");
        ensure!(id != "orien", "Orien Exchange isn't listed: the wallet always shows it first");
        ensure!(e["name"].as_str().is_some_and(|s| !s.is_empty() && s.chars().count() <= 40), "{id} needs a name of 1 to 40 characters");
        let about = e["about"].as_str().with_context(|| format!("{id} needs about"))?;
        ensure!(about.chars().count() <= 80, "{id}'s about is longer than 80 characters");
        let logo = e["logo"].as_str().with_context(|| format!("{id} needs a logo"))?;
        ensure!(logo.starts_with("https://orien.network/"), "{id}'s logo must be on https://orien.network/");
        let lower = logo.to_ascii_lowercase();
        ensure!([".png", ".jpg", ".jpeg", ".webp"].iter().any(|x| lower.ends_with(x)), "{id}'s logo must be PNG, JPEG or WebP");
        let hash = e["logoHash"].as_str().with_context(|| format!("{id} needs logoHash"))?;
        ensure!(hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()), "{id}'s logoHash isn't a BLAKE3 hash");
        let pairs = e["pairs"].as_array().filter(|p| !p.is_empty()).with_context(|| format!("{id} needs pairs"))?;
        ensure!(pairs.len() <= 8, "{id} has more than 8 pairs");
        for p in pairs {
            ensure!(p["pair"].as_str().is_some_and(|s| !s.is_empty() && s.chars().count() <= 20), "{id} has a pair name that isn't 1 to 20 characters");
            let url = p["url"].as_str().unwrap_or("");
            let host = url.strip_prefix("https://").and_then(|rest| rest.split(['/', '?', '#']).next()).unwrap_or("");
            ensure!(
                !host.is_empty() && url.len() <= 512 && !url.contains(['@', '\\', ' ']) && !url.chars().any(char::is_whitespace),
                "{id}'s pair urls must be https with a host, no @, backslash or spaces, 512 characters at most"
            );
        }
    }
    Ok(())
}

/// Whether any string in `value` holds a control character.
fn has_control(value: &Value) -> bool {
    match value {
        Value::String(s) => s.chars().any(char::is_control),
        Value::Array(a) => a.iter().any(has_control),
        Value::Object(o) => o.iter().any(|(k, v)| k.chars().any(char::is_control) || has_control(v)),
        _ => false,
    }
}

/// Downloads each logo and checks it against its hash and size, so a list
/// is never signed with a logo the wallet would refuse.
pub fn check_logos(list: &str) -> Result<()> {
    let parsed: Value = serde_json::from_str(list)?;
    for e in parsed["exchanges"].as_array().into_iter().flatten() {
        let (id, logo, hash) = (e["id"].as_str().unwrap_or(""), e["logo"].as_str().unwrap_or(""), e["logoHash"].as_str().unwrap_or(""));
        let response = ureq::get(logo)
            .config()
            .timeout_global(Some(std::time::Duration::from_secs(15)))
            .build()
            .call()
            .with_context(|| format!("{id}'s logo doesn't download"))?;
        let bytes = response.into_body().with_config().limit(LOGO_MAX + 1).read_to_vec().with_context(|| format!("{id}'s logo is over 512 KB"))?;
        ensure!(bytes.len() as u64 <= LOGO_MAX, "{id}'s logo is over 512 KB");
        ensure!(blake3::hash(&bytes).to_hex().as_str() == hash.to_ascii_lowercase(), "{id}'s logo doesn't match its logoHash");
    }
    Ok(())
}

/// The wallet whose proof (base64) signs exactly this list on the dashboard,
/// made no more than five minutes before `now`.
pub fn signer(list: &str, proof: &str, now: u64) -> Result<String> {
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(proof.trim_end_matches('=')).context("the signature isn't valid")?;
    let proof: orien_crypto::signin::Proof = borsh::from_slice(&bytes).context("the signature isn't valid")?;
    let origin = DASHBOARD.iter().find(|o| **o == proof.message.origin).context("the list wasn't signed on the dashboard")?;
    let address = orien_crypto::signin::verify(&proof, origin, &message(list), now).map_err(|why| anyhow::anyhow!("the signature doesn't match this list ({why:?})"))?;
    Ok(address.to_string())
}

impl Store {
    pub(crate) fn create_exchange_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS exchange_lists (
                which TEXT PRIMARY KEY,   -- 'draft' or 'signed'
                list TEXT NOT NULL,
                signer TEXT,
                signature TEXT,
                at INTEGER NOT NULL
            );",
        )?;
        Ok(())
    }

    /// Sets the list waiting to be signed, once checked.
    pub fn exchanges_draft(&self, list: &str, now: u64) -> Result<()> {
        check(list, now)?;
        self.db.execute(
            "INSERT INTO exchange_lists (which, list, at) VALUES ('draft', ?1, ?2)
             ON CONFLICT(which) DO UPDATE SET list = excluded.list, at = excluded.at",
            params![list, now],
        )?;
        Ok(())
    }

    fn exchange_list(&self, which: &str) -> Result<Option<(String, Option<String>, Option<String>)>> {
        Ok(self
            .db
            .query_row("SELECT list, signer, signature FROM exchange_lists WHERE which = ?1", [which], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?)
    }

    /// The draft, if it waits for a signature (differs from the signed list).
    pub fn exchanges_to_sign(&self) -> Result<Option<String>> {
        let Some((draft, _, _)) = self.exchange_list("draft")? else { return Ok(None) };
        let signed = self.exchange_list("signed")?.map(|s| s.0);
        Ok((signed.as_deref() != Some(draft.as_str())).then_some(draft))
    }

    /// Keeps the founder's signature over the draft whose hash is `hash`,
    /// once checked: the signed list is then what's served.
    pub fn exchanges_sign(&self, hash: &str, proof: &str, now: u64) -> Result<String> {
        let Some(draft) = self.exchanges_to_sign()? else { bail!("no exchange list waits to be signed") };
        ensure!(blake3::hash(draft.as_bytes()).to_hex().as_str() == hash, "the exchange list changed since it was shown; look again");
        check(&draft, now)?;
        let address = signer(&draft, proof, now)?;
        self.db.execute(
            "INSERT INTO exchange_lists (which, list, signer, signature, at) VALUES ('signed', ?1, ?2, ?3, ?4)
             ON CONFLICT(which) DO UPDATE SET list = excluded.list, signer = excluded.signer, signature = excluded.signature, at = excluded.at",
            params![draft, address, proof, now],
        )?;
        Ok(address)
    }

    /// The served file: the signed list, its signer and signature.
    pub fn exchanges_file(&self) -> Result<Option<Value>> {
        Ok(self.exchange_list("signed")?.map(|(list, signer, signature)| serde_json::json!({ "list": list, "signer": signer, "signature": signature })))
    }
}

/// orien.network/exchanges.json.
async fn served(State(app): State<Arc<App>>) -> Answer {
    let file = app.store().exchanges_file()?.ok_or(Failure::NotFound)?;
    Ok((
        [(header::CACHE_CONTROL, "public, max-age=300"), (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")],
        axum::Json(file),
    )
        .into_response())
}

pub fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/market/exchanges.json", get(served))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_signing::tests::approval;

    fn list(exchanges: &str, expires: u64) -> String {
        format!(r#"{{"v":1,"expires":{expires},"exchanges":[{exchanges}]}}"#)
    }

    const ONE: &str = r#"{"id":"noirtrade","name":"NoirTrade","about":"An exchange","logo":"https://orien.network/exchanges/noirtrade.png","logoHash":"e2fbdeac64f243a25874b19396e079bcd5660a9f37b3ee66d67320e9090589b3","pairs":[{"pair":"ORN/USDT","url":"https://noirtrade.example/trade/ORN_USDT"}]}"#;

    #[test]
    fn lists_are_checked_as_the_wallet_reads_them() {
        assert!(check(&list("", 2_000), 1_000).is_ok());
        assert!(check(&list(ONE, 2_000), 1_000).is_ok());
        assert!(check(&list("", 999), 1_000).is_err());
        assert!(check(&list("", 1_000 + LONGEST + 1), 1_000).is_err());
        assert!(check(&list(&ONE.replace("https://orien.network/", "https://elsewhere.com/"), 2_000), 1_000).is_err());
        assert!(check(&list(&ONE.replace("https://noirtrade", "http://noirtrade"), 2_000), 1_000).is_err());
        assert!(check(&list(&ONE.replace("noirtrade.png", "noirtrade.gif"), 2_000), 1_000).is_err());
        assert!(check(&list(&ONE.replace("\"noirtrade\",\"name\"", "\"orien\",\"name\""), 2_000), 1_000).is_err());
        assert!(check(&list(&format!("{ONE},{ONE}"), 2_000), 1_000).is_err());
        assert!(check(&list(&ONE.replace("An exchange", &"x".repeat(81)), 2_000), 1_000).is_err());
        assert!(check(&list(&ONE.replace("\"noirtrade\",\"name\"", "\"Noir\",\"name\""), 2_000), 1_000).is_err());
        assert!(check(&list(&ONE.replace("NoirTrade", &"N".repeat(41)), 2_000), 1_000).is_err());
        assert!(check(&list(&ONE.replace("ORN/USDT", &"P".repeat(21)), 2_000), 1_000).is_err());
        assert!(check(&list(&ONE.replace("https://noirtrade.example", "https://a@noirtrade.example"), 2_000), 1_000).is_err());
        assert!(check(&list(&ONE.replace("https://noirtrade.example", "https:///"), 2_000), 1_000).is_err());
        assert!(check(&list(&ONE.replace("An exchange", "An\\u0007exchange"), 2_000), 1_000).is_err());
        let many: Vec<String> = (0..13).map(|i| ONE.replace("\"noirtrade\",\"name\"", &format!("\"x{i}\",\"name\""))).collect();
        assert!(check(&list(&many.join(","), 2_000), 1_000).is_err());
    }

    #[test]
    fn only_the_draft_signed_on_the_dashboard_is_served() {
        let store = Store::in_memory().unwrap();
        assert!(store.exchanges_file().unwrap().is_none());
        let draft = list("", 5_000);
        store.exchanges_draft(&draft, 1_000).unwrap();
        assert_eq!(store.exchanges_to_sign().unwrap().as_deref(), Some(draft.as_str()));
        let hash = blake3::hash(draft.as_bytes()).to_hex().to_string();
        let (_, elsewhere) = approval(7, "https://example.com", &message(&draft), 1_000);
        assert!(store.exchanges_sign(&hash, &elsewhere, 1_010).is_err());
        let (_, other) = approval(7, DASHBOARD[0], &message(&list("", 5_001)), 1_000);
        assert!(store.exchanges_sign(&hash, &other, 1_010).is_err());
        let (wallet, proof) = approval(7, DASHBOARD[0], &message(&draft), 1_000);
        assert!(store.exchanges_sign("0", &proof, 1_010).is_err());
        assert_eq!(store.exchanges_sign(&hash, &proof, 1_010).unwrap(), wallet);
        let served = store.exchanges_file().unwrap().unwrap();
        assert_eq!(served["list"], draft.as_str());
        assert_eq!(served["signer"], wallet.as_str());
        assert!(store.exchanges_to_sign().unwrap().is_none());
    }
}
