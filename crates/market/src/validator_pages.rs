//! A validator's own name, a few words about it and a picture, apart from
//! the profile of the person who runs it.
//!
//! Someone staking chooses between validators, not between people: an
//! operator may run several, or want theirs known by a name that is not
//! their own. So each validator can have a page of its own, shown in Orien
//! Wallet's list of validators in place of its operator's profile.
//!
//! Only the validator's operator can write it. They prove the validator is
//! theirs the way any wallet is proven: by verifying, on their Orien
//! Network account, the wallet whose stake backs it, which takes a payment
//! only that wallet can sign. The page shows for as long as that wallet
//! stays verified on the account that wrote it. Its words and its picture
//! pass the same checks as a profile's before they are saved.

use crate::api::{Answer, App, Failure, refused, screened};
use crate::images;
use crate::store::{Store, clean_text, now, reserved};
use anyhow::{Result, bail};
use axum::Json;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;

/// A validator's name is this many characters, and the words about it at
/// most this many: enough for a sentence or two under its name.
pub const MIN_NAME: usize = 3;
pub const MAX_NAME: usize = 32;
pub const MAX_ABOUT: usize = 300;

/// What an operator says about their validator.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Page {
    pub name: String,
    pub bio: String,
    /// The picture's file, as the images folder names it.
    pub picture: Option<String>,
}

/// A validator's name and the words about it tidied, or why they cannot
/// be used.
///
/// A name may have spaces and a few marks, unlike an account's: "Aurora
/// Node 2" is a name. It may not pass for Orien or its people, by the same
/// test as an account's name.
pub fn page_text(name: &str, bio: &str) -> Result<(String, String)> {
    let name = clean_text(name).split_whitespace().collect::<Vec<_>>().join(" ");
    let length = name.chars().count();
    let fine = |c: char| c.is_alphanumeric() || " -_.&'".contains(c);
    if !(MIN_NAME..=MAX_NAME).contains(&length) || !name.chars().all(fine) || !name.chars().any(char::is_alphanumeric) {
        bail!("a validator's name is {MIN_NAME} to {MAX_NAME} letters, numbers and spaces");
    }
    // Words apart as an account's name has them, for the test of whether a
    // name could pass for Orien's own.
    let words: String = name.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    if reserved(&words) {
        bail!("that name could be taken for Orien's own: choose another");
    }
    let bio = clean_text(bio);
    if bio.chars().count() > MAX_ABOUT {
        bail!("the words about a validator are at most {MAX_ABOUT} characters");
    }
    Ok((name, bio))
}

/// An Orien address as it is kept: 64 letters and digits, lower case.
fn address_of(text: &str) -> Result<String> {
    let address = text.trim().to_ascii_lowercase();
    if address.len() != 64 || !address.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("that is not an Orien address");
    }
    Ok(address)
}

impl Store {
    pub(crate) fn create_validator_pages(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS validator_pages (
                 address TEXT PRIMARY KEY,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 name TEXT NOT NULL DEFAULT '',
                 bio TEXT NOT NULL DEFAULT '',
                 picture TEXT,
                 changed INTEGER NOT NULL
             );",
        )?;
        Ok(())
    }

    /// The page kept for the validator of `address`, whoever wrote it and
    /// whether or not it shows.
    pub fn validator_page(&self, address: &str) -> Result<Option<Page>> {
        Ok(self
            .db
            .query_row("SELECT name, bio, picture FROM validator_pages WHERE address = ?1", [address], |row| {
                Ok(Page { name: row.get(0)?, bio: row.get(1)?, picture: row.get(2)? })
            })
            .optional()?)
    }

    /// The pages that show, for these validators: each has a name, and the
    /// account that wrote it still has the validator's wallet verified and
    /// is not suspended.
    pub fn validator_pages(&self, addresses: &[String]) -> Result<Vec<(String, Page)>> {
        let mut query = self.db.prepare(
            "SELECT p.name, p.bio, p.picture FROM validator_pages p
             WHERE p.address = ?1 AND p.name != ''
               AND EXISTS (SELECT 1 FROM verified_wallets v
                           WHERE v.account = p.account AND v.address = p.address AND v.proven IS NOT NULL)
               AND NOT EXISTS (SELECT 1 FROM suspended s WHERE s.account = p.account)",
        )?;
        let mut found = Vec::new();
        for address in addresses {
            let page = query
                .query_row([address], |row| Ok(Page { name: row.get(0)?, bio: row.get(1)?, picture: row.get(2)? }))
                .optional()?;
            if let Some(page) = page {
                found.push((address.clone(), page));
            }
        }
        Ok(found)
    }

    /// Writes the name and the words of `address`'s validator, for the
    /// account that has its wallet verified. Its picture stays.
    pub fn set_validator_page(&self, account: i64, address: &str, name: &str, bio: &str) -> Result<Page> {
        anyhow::ensure!(self.is_verified_wallet(account, address)?, "verify this validator's wallet on your account first");
        let taken: bool = self.db.query_row(
            "SELECT COUNT(*) > 0 FROM validator_pages WHERE address != ?1 AND name = ?2 COLLATE NOCASE",
            params![address, name],
            |row| row.get(0),
        )?;
        anyhow::ensure!(!taken, "another validator already goes by that name");
        self.db.execute(
            "INSERT INTO validator_pages (address, account, name, bio, changed) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(address) DO UPDATE SET account = ?2, name = ?3, bio = ?4, changed = ?5",
            params![address, account, name, bio, now() as i64],
        )?;
        Ok(self.validator_page(address)?.unwrap_or_default())
    }

    /// Sets or takes away the picture of `address`'s validator, for the
    /// account that has its wallet verified, and returns the one it
    /// replaces, whose file can go.
    pub fn set_validator_picture(&self, account: i64, address: &str, picture: Option<&str>) -> Result<Option<String>> {
        anyhow::ensure!(self.is_verified_wallet(account, address)?, "verify this validator's wallet on your account first");
        let old = self.validator_page(address)?.and_then(|page| page.picture);
        self.db.execute(
            "INSERT INTO validator_pages (address, account, picture, changed) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(address) DO UPDATE SET account = ?2, picture = ?3, changed = ?4",
            params![address, account, picture, now() as i64],
        )?;
        Ok(old)
    }

    /// Takes a validator's page away (a moderator's call): it shows its
    /// operator's profile again. Returns its picture, whose file can go.
    pub fn clear_validator_page(&self, address: &str) -> Result<Option<String>> {
        let old = self.validator_page(address)?.and_then(|page| page.picture);
        self.db.execute("DELETE FROM validator_pages WHERE address = ?1", [address])?;
        Ok(old)
    }
}

/// A page as the apps are told of it, in a profile's own words for the
/// same things: its picture by name, and as an address to load.
pub(crate) fn public(origin: &str, page: &Page) -> serde_json::Value {
    json!({
        "name": page.name,
        "bio": page.bio,
        "picture": page.picture,
        "picture_url": page.picture.as_ref().map(|name| format!("{origin}/api/market/images/{name}")),
    })
}

fn answer(app: &App, account: i64, address: &str) -> Answer {
    let store = app.store();
    let page = store.validator_page(address).map_err(refused)?;
    let verified = store.is_verified_wallet(account, address).map_err(refused)?;
    Ok(Json(json!({
        "address": address,
        "verified": verified,
        "page": page.as_ref().map(|page| public(app.origin(), page)),
        "limits": { "name_min": MIN_NAME, "name_max": MAX_NAME, "bio_max": MAX_ABOUT },
    }))
    .into_response())
}

/// `GET /api/market/me/validators/{address}`: the page of the validator
/// this wallet backs, and whether the account may write it.
pub async fn mine(State(app): State<Arc<App>>, headers: HeaderMap, Path(address): Path<String>) -> Answer {
    let account = app.signed_in(&headers)?;
    let address = address_of(&address).map_err(refused)?;
    answer(&app, account, &address)
}

#[derive(Deserialize)]
pub struct PageText {
    name: String,
    #[serde(default)]
    bio: String,
}

/// `PUT /api/market/me/validators/{address}`: the validator's name and the
/// words about it, checked like a profile's.
pub async fn edit(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(address): Path<String>,
    Json(request): Json<PageText>,
) -> Answer {
    let account = app.signed_in(&headers)?;
    let address = address_of(&address).map_err(refused)?;
    let (name, bio) = page_text(&request.name, &request.bio).map_err(refused)?;
    if !app.store().is_verified_wallet(account, &address).map_err(refused)? {
        return Err(Failure::Refused("verify this validator's wallet on your account first".into()));
    }
    let (n, b) = (name.clone(), bio.clone());
    screened(&app, "validator name or description", move |s| s.profile(&n, &b)).await?;
    app.store().set_validator_page(account, &address, &name, &bio).map_err(refused)?;
    app.validators().forget();
    answer(&app, account, &address)
}

/// `POST /api/market/me/validators/{address}/picture`: a new picture for
/// the validator, sent as the request's whole body and checked like a
/// profile picture.
pub async fn set_picture(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(address): Path<String>,
    body: axum::body::Bytes,
) -> Answer {
    let account = app.signed_in(&headers)?;
    let address = address_of(&address).map_err(refused)?;
    if !app.store().is_verified_wallet(account, &address).map_err(refused)? {
        return Err(Failure::Refused("verify this validator's wallet on your account first".into()));
    }
    let jpeg = tokio::task::spawn_blocking(move || images::profile_picture(&body))
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(refused)?;
    let checked = jpeg.clone();
    screened(&app, "picture", move |s| s.picture(&checked)).await?;
    let name = app.images.save(&jpeg)?;
    let old = app.store().set_validator_picture(account, &address, Some(&name)).map_err(refused)?;
    if let Some(old) = old {
        app.images.remove(&old);
    }
    app.validators().forget();
    answer(&app, account, &address)
}

/// `DELETE /api/market/me/validators/{address}/picture`: the validator
/// goes without a picture of its own.
pub async fn remove_picture(State(app): State<Arc<App>>, headers: HeaderMap, Path(address): Path<String>) -> Answer {
    let account = app.signed_in(&headers)?;
    let address = address_of(&address).map_err(refused)?;
    let old = app.store().set_validator_picture(account, &address, None).map_err(refused)?;
    if let Some(old) = old {
        app.images.remove(&old);
    }
    app.validators().forget();
    answer(&app, account, &address)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_validators_name_may_have_spaces_but_not_pass_for_oriens() {
        assert_eq!(page_text("  Aurora   Node 2 ", " Fast and steady.\n").unwrap(), ("Aurora Node 2".into(), "Fast and steady.".into()));
        assert!(page_text("Nord-Stern & Co.", "").is_ok());
        assert_eq!(page_text("Aurora\nNode", "").unwrap().0, "Aurora Node", "one line");
        assert!(page_text("Узел Москва", "").is_ok(), "any alphabet");
        for wrong in ["", "ab", "---", "a".repeat(33).as_str(), "Aurora <b>", "Aurora/Node", "🚀🚀🚀"] {
            assert!(page_text(wrong, "").is_err(), "{wrong:?}");
        }
        for taken in ["Orien Validator", "0rien node", "Official Node", "Aurora Support", "The Team", "Admin node"] {
            assert!(page_text(taken, "").is_err(), "{taken}");
        }
        assert!(page_text("Steamboat", "").is_ok(), "a word within a word is no claim");
        assert!(page_text("Aurora", &"a".repeat(MAX_ABOUT)).is_ok());
        assert!(page_text("Aurora", &"a".repeat(MAX_ABOUT + 1)).is_err());
    }

    #[test]
    fn only_the_account_that_verified_the_wallet_writes_its_page() {
        let store = Store::in_memory().unwrap();
        let maya = store.create_account("Maya", "maya").unwrap().id;
        let ravi = store.create_account("Ravi", "ravi").unwrap().id;
        let (hers, other) = ("ab".repeat(32), "cd".repeat(32));
        assert!(store.set_validator_page(maya, &hers, "Aurora", "").is_err(), "not verified yet");
        store.verified_wallet_for_tests(maya, &hers).unwrap();
        assert!(store.set_validator_page(ravi, &hers, "Mine now", "").is_err(), "not his wallet");
        let page = store.set_validator_page(maya, &hers, "Aurora", "Fast and steady.").unwrap();
        assert_eq!(page, Page { name: "Aurora".into(), bio: "Fast and steady.".into(), picture: None });

        // A picture is kept across edits, and the one it replaces is handed back.
        assert_eq!(store.set_validator_picture(maya, &hers, Some("one.jpg")).unwrap(), None);
        assert_eq!(store.set_validator_picture(maya, &hers, Some("two.jpg")).unwrap().as_deref(), Some("one.jpg"));
        store.set_validator_page(maya, &hers, "Aurora Node", "").unwrap();
        assert_eq!(store.validator_page(&hers).unwrap().unwrap().picture.as_deref(), Some("two.jpg"));

        // No two validators go by one name, whatever the capitals.
        store.verified_wallet_for_tests(ravi, &other).unwrap();
        assert!(store.set_validator_page(ravi, &other, "aurora node", "").is_err());
        store.set_validator_page(ravi, &other, "Borealis", "").unwrap();

        let both = [hers.clone(), other.clone(), "ef".repeat(32)];
        let shown: Vec<String> = store.validator_pages(&both).unwrap().into_iter().map(|(_, page)| page.name).collect();
        assert_eq!(shown, ["Aurora Node", "Borealis"]);

        // The page stops showing once the wallet is no longer hers, and a
        // picture alone is not a page.
        store.remove_proof(maya, &hers).unwrap();
        assert_eq!(store.validator_pages(&both).unwrap().len(), 1);
        let third = "ef".repeat(32);
        store.verified_wallet_for_tests(ravi, &third).unwrap();
        store.set_validator_picture(ravi, &third, Some("three.jpg")).unwrap();
        assert_eq!(store.validator_pages(&both).unwrap().len(), 1);

        // A moderator takes one away, picture and all.
        assert_eq!(store.clear_validator_page(&third).unwrap().as_deref(), Some("three.jpg"));
        assert_eq!(store.validator_page(&third).unwrap(), None);
    }
}
