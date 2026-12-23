//! A validator's own name, a few words about it, a website and a picture,
//! apart from the profile of the person who runs it.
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
//! stays verified on the account that wrote it. Its words, its website's
//! address and its picture pass the same checks as a profile's before they
//! are saved.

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
/// A validator's website is an address at most this long.
pub const MAX_WEBSITE: usize = 100;

/// What an operator says about their validator.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Page {
    pub name: String,
    pub bio: String,
    /// Its official website, as an https address; empty when it has none.
    pub website: String,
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

/// A validator's website as it is kept, or why it cannot be used. Empty
/// stays empty: a validator need not have one.
///
/// It is shown to people choosing where to stake, who may open it, so it
/// is a plain https address of a named site: "aurora.example" becomes
/// "https://aurora.example". No sign-in names, ports or bare numbers,
/// which are how a link is made to look like somewhere it is not, and not
/// Orien's own site, which no validator speaks for.
pub fn page_website(text: &str) -> Result<String> {
    let typed = clean_text(text);
    if typed.is_empty() {
        return Ok(String::new());
    }
    let wrong = || anyhow::anyhow!("a website is an address like https://example.com, at most {MAX_WEBSITE} characters");
    if typed.chars().any(|c| c.is_whitespace() || c.is_control() || !c.is_ascii() || "<>\"'`\\^{}|".contains(c)) {
        return Err(wrong());
    }
    let lower = typed.to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        &typed[8..]
    } else if lower.starts_with("http://") {
        bail!("a website's address starts with https://");
    } else if lower.contains("://") {
        return Err(wrong());
    } else {
        typed.as_str()
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, path) = (rest[..end].to_ascii_lowercase(), &rest[end..]);
    let label = |label: &str| {
        !label.is_empty()
            && label.len() <= 63
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    };
    let labels: Vec<&str> = host.split('.').collect();
    // A name with an ending, such as aurora.example: not a bare word, not
    // numbers alone, no "name@" and no ":port".
    let named = labels.len() >= 2
        && labels.iter().all(|part| label(part))
        && labels.last().is_some_and(|ending| ending.len() >= 2 && ending.chars().all(|c| c.is_ascii_alphabetic() || c == '-'));
    if !named {
        return Err(wrong());
    }
    if host == "orien.network" || host.ends_with(".orien.network") {
        bail!("that is Orien's own website: give your validator's");
    }
    let path = if path == "/" { "" } else { path };
    let website = format!("https://{host}{path}");
    if website.len() > MAX_WEBSITE {
        return Err(wrong());
    }
    Ok(website)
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
                 website TEXT NOT NULL DEFAULT '',
                 picture TEXT,
                 changed INTEGER NOT NULL
             );",
        )?;
        // Tables made before a validator could name its website.
        let has_website: bool = self.db.query_row(
            "SELECT COUNT(*) > 0 FROM pragma_table_info('validator_pages') WHERE name = 'website'",
            [],
            |row| row.get(0),
        )?;
        if !has_website {
            self.db.execute("ALTER TABLE validator_pages ADD COLUMN website TEXT NOT NULL DEFAULT ''", [])?;
        }
        Ok(())
    }

    /// The page kept for the validator of `address`, whoever wrote it and
    /// whether or not it shows.
    pub fn validator_page(&self, address: &str) -> Result<Option<Page>> {
        Ok(self
            .db
            .query_row("SELECT name, bio, website, picture FROM validator_pages WHERE address = ?1", [address], |row| {
                Ok(Page { name: row.get(0)?, bio: row.get(1)?, website: row.get(2)?, picture: row.get(3)? })
            })
            .optional()?)
    }

    /// The pages that show, for these validators: each has a name, and the
    /// account that wrote it still has the validator's wallet verified and
    /// is not suspended.
    pub fn validator_pages(&self, addresses: &[String]) -> Result<Vec<(String, Page)>> {
        let mut query = self.db.prepare(
            "SELECT p.name, p.bio, p.website, p.picture FROM validator_pages p
             WHERE p.address = ?1 AND p.name != ''
               AND EXISTS (SELECT 1 FROM verified_wallets v
                           WHERE v.account = p.account AND v.address = p.address AND v.proven IS NOT NULL)
               AND NOT EXISTS (SELECT 1 FROM suspended s WHERE s.account = p.account)",
        )?;
        let mut found = Vec::new();
        for address in addresses {
            let page = query
                .query_row([address], |row| {
                    Ok(Page { name: row.get(0)?, bio: row.get(1)?, website: row.get(2)?, picture: row.get(3)? })
                })
                .optional()?;
            if let Some(page) = page {
                found.push((address.clone(), page));
            }
        }
        Ok(found)
    }

    /// Writes the name, the words and the website of `address`'s validator,
    /// for the account that has its wallet verified. Its picture stays.
    pub fn set_validator_page(&self, account: i64, address: &str, name: &str, bio: &str, website: &str) -> Result<Page> {
        anyhow::ensure!(self.is_verified_wallet(account, address)?, "verify this validator's wallet on your account first");
        let taken: bool = self.db.query_row(
            "SELECT COUNT(*) > 0 FROM validator_pages WHERE address != ?1 AND name = ?2 COLLATE NOCASE",
            params![address, name],
            |row| row.get(0),
        )?;
        anyhow::ensure!(!taken, "another validator already goes by that name");
        self.db.execute(
            "INSERT INTO validator_pages (address, account, name, bio, website, changed) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(address) DO UPDATE SET account = ?2, name = ?3, bio = ?4, website = ?5, changed = ?6",
            params![address, account, name, bio, website, now() as i64],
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
        "website": page.website,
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
        "limits": { "name_min": MIN_NAME, "name_max": MAX_NAME, "bio_max": MAX_ABOUT, "website_max": MAX_WEBSITE },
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
    #[serde(default)]
    website: String,
}

/// `PUT /api/market/me/validators/{address}`: the validator's name, the
/// words about it and its website, checked like a profile's.
pub async fn edit(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(address): Path<String>,
    Json(request): Json<PageText>,
) -> Answer {
    let account = app.signed_in(&headers)?;
    let address = address_of(&address).map_err(refused)?;
    let (name, bio) = page_text(&request.name, &request.bio).map_err(refused)?;
    let website = page_website(&request.website).map_err(refused)?;
    if !app.store().is_verified_wallet(account, &address).map_err(refused)? {
        return Err(Failure::Refused("verify this validator's wallet on your account first".into()));
    }
    // The website's address is read with the words: a name can be as
    // unwelcome in an address as anywhere else.
    let (n, b) = (name.clone(), if website.is_empty() { bio.clone() } else { format!("{bio}\n{website}").trim().to_string() });
    screened(&app, "validator name, description or website", move |s| s.profile(&n, &b)).await?;
    app.store().set_validator_page(account, &address, &name, &bio, &website).map_err(refused)?;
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
    app.quotas.picture(account).map_err(refused)?;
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
    fn a_website_is_a_plain_https_address_of_a_named_site() {
        assert_eq!(page_website("").unwrap(), "");
        assert_eq!(page_website("  ").unwrap(), "");
        assert_eq!(page_website("aurora.example").unwrap(), "https://aurora.example");
        assert_eq!(page_website(" HTTPS://Aurora.Example/ ").unwrap(), "https://aurora.example");
        assert_eq!(page_website("https://nodes.aurora.example/Validator?x=1").unwrap(), "https://nodes.aurora.example/Validator?x=1");
        assert_eq!(page_website("xn--80ak6aa92e.com").unwrap(), "https://xn--80ak6aa92e.com", "names in other alphabets, as kept");
        for wrong in [
            "http://aurora.example",
            "ftp://aurora.example",
            "javascript:alert(1)",
            "aurora",
            "localhost",
            "203.0.113.5",
            "https://203.0.113.5/",
            "aurora.example:8443",
            "https://orien.network@aurora.example",
            "https://aurora.example/<script>",
            "aurora .example",
            "аврора.example",
            "-aurora.example",
            "aurora..example",
        ] {
            assert!(page_website(wrong).is_err(), "{wrong:?}");
        }
        for ours in ["orien.network", "https://explorer.orien.network/x", "ORIEN.NETWORK"] {
            assert!(page_website(ours).is_err(), "{ours}");
        }
        assert!(page_website("orien.network.aurora.example").is_ok(), "only Orien's own site is Orien's");
        assert!(page_website(&format!("https://aurora.example/{}", "a".repeat(MAX_WEBSITE))).is_err());
    }

    #[test]
    fn only_the_account_that_verified_the_wallet_writes_its_page() {
        let store = Store::in_memory().unwrap();
        let maya = store.create_account("Maya", "maya").unwrap().id;
        let ravi = store.create_account("Ravi", "ravi").unwrap().id;
        let (hers, other) = ("ab".repeat(32), "cd".repeat(32));
        assert!(store.set_validator_page(maya, &hers, "Aurora", "", "").is_err(), "not verified yet");
        store.verified_wallet_for_tests(maya, &hers).unwrap();
        assert!(store.set_validator_page(ravi, &hers, "Mine now", "", "").is_err(), "not his wallet");
        let page = store.set_validator_page(maya, &hers, "Aurora", "Fast and steady.", "https://aurora.example").unwrap();
        assert_eq!(
            page,
            Page { name: "Aurora".into(), bio: "Fast and steady.".into(), website: "https://aurora.example".into(), picture: None }
        );

        // A picture is kept across edits, and the one it replaces is handed back.
        assert_eq!(store.set_validator_picture(maya, &hers, Some("one.jpg")).unwrap(), None);
        assert_eq!(store.set_validator_picture(maya, &hers, Some("two.jpg")).unwrap().as_deref(), Some("one.jpg"));
        store.set_validator_page(maya, &hers, "Aurora Node", "", "").unwrap();
        let kept = store.validator_page(&hers).unwrap().unwrap();
        assert_eq!(kept.picture.as_deref(), Some("two.jpg"));
        assert_eq!(kept.website, "", "a website is taken away by saving none");

        // No two validators go by one name, whatever the capitals.
        store.verified_wallet_for_tests(ravi, &other).unwrap();
        assert!(store.set_validator_page(ravi, &other, "aurora node", "", "").is_err());
        store.set_validator_page(ravi, &other, "Borealis", "", "").unwrap();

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
