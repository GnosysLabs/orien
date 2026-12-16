//! Earn 10 free ORN: a campaign at orien.network/xpromo. Someone signed in
//! to Orien Network with a verified wallet posts on X about Orien, with a
//! link carrying their own code, and pastes the post's link. The server
//! reads the post from X's public embed feed and checks it: written by the
//! X account they named, at least 30 days old, saying "10 free ORN",
//! naming @OrienNetwork and linking to orien.network/xpromo with their code.
//! The code proves the post is theirs, so nobody can claim with someone
//! else's post.
//!
//! One reward per Orien Network account, per wallet (counted by the wallet's
//! first owner, so a wallet can't be passed around) and per X account, and
//! a post counts once. The campaign ends when its budget is spent.

use crate::api::{App, Failure, refused};
use crate::store::{Store, now, random};
use anyhow::{Context, Result, bail, ensure};
use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const UNIT: u64 = 1_000_000_000;
/// Each reward, in units.
pub const REWARD: u64 = 10 * UNIT;
/// How many rewards the campaign pays: 1,000 ORN.
pub const CLAIMS: u64 = 100;
/// The campaign has ended (2026-12): its wallet now pays Rays, which also
/// pays any reward still owed here.
pub const ENDED: bool = true;
/// The youngest X account that counts.
const X_AGE: u64 = 30 * 24 * 3600;
/// The account the posts must name.
const HANDLE: &str = "oriennetwork";
const PHRASE: &str = "10 free orn";
const PAGE: &str = "orien.network/xpromo";

/// Who wrote an X post, as the post check found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Author {
    /// X's number for the account, which stays when it is renamed.
    pub id: String,
    pub handle: String,
}

/// A post's address split into its author's handle and its number:
/// x.com/NAME/status/NUMBER (or twitter.com, with or without www or
/// mobile, and anything after).
pub fn post_link(link: &str) -> Result<(String, String)> {
    let link = link.trim();
    let parsed = url::Url::parse(link).or_else(|_| url::Url::parse(&format!("https://{link}"))).context("paste the link to your post")?;
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    let host = host.trim_start_matches("www.").trim_start_matches("mobile.");
    ensure!(host == "x.com" || host == "twitter.com", "paste the link to your post on X");
    let parts: Vec<&str> = parsed.path_segments().map(|s| s.collect()).unwrap_or_default();
    match parts.as_slice() {
        [name, "status", number, ..] if valid_handle(name) && !number.is_empty() && number.len() <= 20 && number.bytes().all(|b| b.is_ascii_digit()) => {
            Ok((name.to_ascii_lowercase(), number.to_string()))
        }
        _ => bail!("paste the link to your post on X: x.com/your-name/status/…"),
    }
}

fn valid_handle(name: &str) -> bool {
    (1..=15).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// An X handle as typed, without the @.
pub fn x_handle(typed: &str) -> Result<String> {
    let name = typed.trim().trim_start_matches('@');
    let name = name.rsplit('/').next().unwrap_or(name);
    ensure!(valid_handle(name), "enter your X name, such as @yourname");
    Ok(name.to_ascii_lowercase())
}

/// When an X account was made, from its number: numbers given since 2013
/// carry the time they were made. Older accounts have small numbers and
/// are old enough anyway, so they read as 2010.
fn x_account_made(id: &str) -> Option<u64> {
    let id: u64 = id.parse().ok()?;
    if id < 1_000_000_000_000_000 {
        return Some(1_262_304_000);
    }
    Some(((id >> 22) + 1_288_834_974_657) / 1000)
}

/// Checks a post as X's embed feed gives it (see `fetch_post`) against the
/// campaign's rules, and says who wrote it.
pub fn check_post(post: &serde_json::Value, handle: &str, code: &str, at: u64) -> Result<Author> {
    let user = &post["user"];
    let (Some(id), Some(name)) = (user["id_str"].as_str(), user["screen_name"].as_str()) else {
        bail!("that post wasn't found. Check it is public and the link is right");
    };
    ensure!(name.eq_ignore_ascii_case(handle), "that post is by @{name}, not @{handle}");
    let made = x_account_made(id).context("that X account couldn't be checked")?;
    ensure!(at.saturating_sub(made) >= X_AGE, "your X account needs to be at least 30 days old");
    let text = post["text"].as_str().unwrap_or("").to_lowercase();
    ensure!(text.contains(PHRASE), "your post needs to say \"10 free ORN\"");
    let mentioned = text.contains(&format!("@{HANDLE}"))
        || post["entities"]["user_mentions"].as_array().is_some_and(|all| {
            all.iter().any(|m| m["screen_name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(HANDLE)))
        });
    ensure!(mentioned, "your post needs to mention @OrienNetwork");
    let links: Vec<String> = post["entities"]["urls"]
        .as_array()
        .map(|all| all.iter().filter_map(|u| u["expanded_url"].as_str()).map(str::to_lowercase).collect())
        .unwrap_or_default();
    let code = code.to_lowercase();
    let yours = links.iter().chain(std::iter::once(&text)).any(|l| {
        l.contains(PAGE) && l.split(|c: char| !c.is_ascii_alphanumeric()).any(|word| word == code)
    });
    if !yours {
        ensure!(links.iter().chain(std::iter::once(&text)).any(|l| l.contains(PAGE)), "your post needs the link to orien.network/xpromo");
        bail!("your post needs your own link from this page, with your code {}", code.to_uppercase());
    }
    Ok(Author { id: id.to_string(), handle: name.to_ascii_lowercase() })
}

/// Reads a post from X's public embed feed, the one embedded posts use.
fn fetch_post(number: &str) -> Result<serde_json::Value> {
    crate::links::fetch_json(&format!("https://cdn.syndication.twimg.com/tweet-result?id={number}&lang=en&token=a"), 256 << 10)
        .context("X didn't answer. Try again in a minute")
}

#[derive(Serialize)]
pub(crate) struct Status {
    /// Rewards given so far, of `of`.
    claimed: u64,
    of: u64,
    reward: u64,
    open: bool,
    signed_in: bool,
    /// The wallet the reward would go to; none without a verified wallet.
    wallet: Option<String>,
    /// The code for this person's link.
    code: Option<String>,
    link: Option<String>,
    claim: Option<Claimed>,
}

#[derive(Serialize)]
pub(crate) struct Claimed {
    post: String,
    x: String,
    wallet: String,
    /// "paying" until the 10 ORN are sent, then "paid".
    status: &'static str,
}

/// One claim, for the dashboard.
#[derive(Serialize)]
pub(crate) struct Entry {
    pub id: i64,
    pub name: Option<String>,
    pub account: String,
    pub x: String,
    pub post: String,
    pub wallet: String,
    pub claimed: u64,
    pub sequence: Option<u64>,
    /// How the last payment run ended, while unpaid: "sent" or "failed".
    pub outcome: Option<String>,
    pub suspended: bool,
}

/// A claim the payer still has to pay.
pub(crate) struct Unpaid {
    pub id: i64,
    pub wallet: String,
    pub epoch: u64,
    pub tried: Option<u64>,
    pub outcome: Option<String>,
}

impl Store {
    pub(crate) fn create_earn_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS earn_codes (
                account TEXT PRIMARY KEY,
                code TEXT NOT NULL UNIQUE
             );
             CREATE TABLE IF NOT EXISTS earn_claims (
                id INTEGER PRIMARY KEY,
                account TEXT NOT NULL UNIQUE,
                wallet TEXT NOT NULL UNIQUE,
                x_user TEXT NOT NULL UNIQUE,
                x_handle TEXT NOT NULL,
                post TEXT NOT NULL UNIQUE,
                claimed INTEGER NOT NULL,
                epoch INTEGER NOT NULL DEFAULT 0,
                sequence INTEGER UNIQUE,
                -- The last time the payer ran a payment for it, and how it
                -- ended: 'sent' or 'failed'.
                tried INTEGER,
                outcome TEXT
             );",
        )?;
        Ok(())
    }

    pub(crate) fn earn_handle(&self, id: i64) -> Result<String> {
        Ok(self.db.query_row("SELECT handle FROM accounts WHERE id = ?1", [id], |r| r.get(0))?)
    }

    /// The verified wallet a reward goes to: one this account was the first
    /// to verify, the one it is paid at first.
    pub(crate) fn earn_wallet(&self, handle: &str) -> Result<Option<String>> {
        Ok(self
            .db
            .query_row(
                "SELECT v.address FROM verified_wallets v JOIN accounts a ON a.id = v.account
                 JOIN referral_wallets w ON w.address = v.address AND w.account = a.handle
                 WHERE a.handle = ?1 AND v.proven IS NOT NULL
                   AND NOT EXISTS (SELECT 1 FROM suspended s WHERE s.account = a.id)
                 ORDER BY v.address IS NOT a.payout, w.proven, v.address LIMIT 1",
                [handle],
                |row| row.get(0),
            )
            .optional()?)
    }

    fn earn_code(&self, handle: &str) -> Result<String> {
        loop {
            if let Some(code) = self.db.query_row("SELECT code FROM earn_codes WHERE account = ?1", [handle], |r| r.get(0)).optional()? {
                return Ok(code);
            }
            let code = hex::encode_upper(random::<3>()?);
            self.db.execute("INSERT OR IGNORE INTO earn_codes (account, code) VALUES (?1, ?2)", params![handle, code])?;
        }
    }

    fn earn_claimed(&self) -> Result<u64> {
        Ok(self.db.query_row("SELECT COUNT(*) FROM earn_claims", [], |r| r.get(0))?)
    }

    pub(crate) fn earn_status(&self, id: Option<i64>, origin: &str) -> Result<Status> {
        let claimed = self.earn_claimed()?;
        let open = !ENDED && claimed < CLAIMS;
        let mut status = Status { claimed, of: CLAIMS, reward: REWARD / UNIT, open, signed_in: id.is_some(), wallet: None, code: None, link: None, claim: None };
        let Some(id) = id else { return Ok(status) };
        let handle = self.earn_handle(id)?;
        status.claim = self
            .db
            .query_row("SELECT post, x_handle, wallet, sequence FROM earn_claims WHERE account = ?1", [&handle], |r| {
                Ok(Claimed {
                    post: r.get(0)?,
                    x: r.get(1)?,
                    wallet: r.get(2)?,
                    status: if r.get::<_, Option<u64>>(3)?.is_some() { "paid" } else { "paying" },
                })
            })
            .optional()?;
        status.wallet = self.earn_wallet(&handle)?;
        if status.claim.is_none() && open {
            let code = self.earn_code(&handle)?;
            status.link = Some(format!("{origin}/xpromo/?c={code}"));
            status.code = Some(code);
        }
        Ok(status)
    }

    /// What a claim needs before the post is read: the campaign open, no
    /// reward yet, a verified wallet not rewarded before, and the post and
    /// X account not used. Gives the account, its wallet and its code.
    fn earn_ready(&self, id: i64, x: &str, post: &str) -> Result<(String, String, String)> {
        let handle = self.earn_handle(id)?;
        ensure!(!ENDED, "this campaign has ended. Earn ORN with Rays in the Community instead");
        ensure!(self.earn_claimed()? < CLAIMS, "all the rewards have been claimed. The campaign has ended");
        let taken = |sql: &str, value: &str| -> Result<bool> { Ok(self.db.query_row(sql, [value], |r| r.get(0))?) };
        ensure!(!taken("SELECT EXISTS(SELECT 1 FROM earn_claims WHERE account = ?1)", &handle)?, "you have already claimed your 10 ORN");
        let wallet = self.earn_wallet(&handle)?.context("verify a wallet first, under Your account › Verified wallets")?;
        ensure!(!taken("SELECT EXISTS(SELECT 1 FROM earn_claims WHERE wallet = ?1)", &wallet)?, "this wallet has already been rewarded");
        ensure!(!taken("SELECT EXISTS(SELECT 1 FROM earn_claims WHERE x_handle = ?1)", x)?, "this X account has already been rewarded");
        ensure!(!taken("SELECT EXISTS(SELECT 1 FROM earn_claims WHERE post = ?1)", post)?, "this post has already been used");
        let code = self.db.query_row("SELECT code FROM earn_codes WHERE account = ?1", [&handle], |r| r.get(0)).optional()?;
        let code = code.context("open the Earn page again to get your link")?;
        Ok((handle, wallet, code))
    }

    /// Records a checked claim, once more checking everything that could
    /// have changed while the post was read.
    fn earn_record(&self, id: i64, author: &Author, post: &str, epoch: u64) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        let (handle, wallet, _) = self.earn_ready(id, &author.handle, post)?;
        let user_taken: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM earn_claims WHERE x_user = ?1)", [&author.id], |r| r.get(0))?;
        ensure!(!user_taken, "this X account has already been rewarded");
        tx.execute(
            "INSERT INTO earn_claims (account, wallet, x_user, x_handle, post, claimed, epoch) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![handle, wallet, author.id, author.handle, post, now(), epoch],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Every claim, newest first, for the dashboard.
    pub(crate) fn earn_claims(&self) -> Result<Vec<Entry>> {
        let mut query = self.db.prepare(
            "SELECT c.id, a.name, c.account, c.x_handle, c.post, c.wallet, c.claimed, c.sequence, c.outcome,
                    EXISTS (SELECT 1 FROM suspended s WHERE s.account = a.id)
             FROM earn_claims c LEFT JOIN accounts a ON a.handle = c.account ORDER BY c.id DESC",
        )?;
        let rows = query.query_map([], |r| {
            Ok(Entry {
                id: r.get(0)?,
                name: r.get(1)?,
                account: r.get(2)?,
                x: r.get(3)?,
                post: r.get(4)?,
                wallet: r.get(5)?,
                claimed: r.get(6)?,
                sequence: r.get(7)?,
                outcome: r.get(8)?,
                suspended: r.get(9)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Claims still to be paid, oldest first.
    pub(crate) fn earn_unpaid(&self) -> Result<Vec<Unpaid>> {
        let mut query = self.db.prepare("SELECT id, wallet, epoch, tried, outcome FROM earn_claims WHERE sequence IS NULL ORDER BY id")?;
        let rows = query.query_map([], |r| Ok(Unpaid { id: r.get(0)?, wallet: r.get(1)?, epoch: r.get(2)?, tried: r.get(3)?, outcome: r.get(4)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn earn_tried(&self, id: i64, outcome: &str) -> Result<()> {
        self.db.execute("UPDATE earn_claims SET tried = ?2, outcome = ?3 WHERE id = ?1", params![id, now(), outcome])?;
        Ok(())
    }

    pub(crate) fn earn_paid(&self, id: i64, sequence: u64) -> Result<()> {
        self.db.execute("UPDATE earn_claims SET sequence = ?2 WHERE id = ?1 AND sequence IS NULL", params![id, sequence])?;
        Ok(())
    }
}

type Answer = Result<Response, Failure>;

/// The campaign: how many are claimed, and for someone signed in, their
/// link and their claim.
pub(crate) async fn status(State(app): State<Arc<App>>, headers: HeaderMap) -> Answer {
    let id = app.signed_in(&headers).ok();
    let status = app.store().earn_status(id, app.origin())?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(status)).into_response())
}

#[derive(Deserialize)]
pub(crate) struct Claim {
    /// The X account, as typed; the post link's own name when left out.
    #[serde(default)]
    x: Option<String>,
    /// The post's link.
    post: String,
}

pub(crate) async fn claim(State(app): State<Arc<App>>, headers: HeaderMap, Json(body): Json<Claim>) -> Answer {
    let id = app.signed_in(&headers)?;
    let (author, number) = post_link(&body.post).map_err(refused)?;
    let x = match body.x.as_deref().filter(|x| !x.trim().is_empty()) {
        Some(typed) => x_handle(typed).map_err(refused)?,
        None => author.clone(),
    };
    ensure_author(&author, &x).map_err(refused)?;
    let post = format!("https://x.com/{author}/status/{number}");
    let (_, _, code) = app.store().earn_ready(id, &x, &post).map_err(refused)?;
    let read = tokio::task::spawn_blocking(move || fetch_post(&number)).await.map_err(|e| Failure::Broken(e.into()))?;
    let found = read.map_err(|e| Failure::Unavailable(e.to_string()))?;
    let author = check_post(&found, &x, &code, now()).map_err(refused)?;
    let epoch = crate::api::network(&app, |p| p.epoch()).await?;
    let store = app.store();
    store.earn_record(id, &author, &post, epoch).map_err(refused)?;
    let status = store.earn_status(Some(id), app.origin())?;
    drop(store);
    Ok(Json(status).into_response())
}

fn ensure_author(author: &str, x: &str) -> Result<()> {
    ensure!(author == x, "that post's link is from @{author}, not @{x}");
    Ok(())
}

/// Pays the rewards from the campaign's own wallet, which only this server
/// holds, with the `orien` program, which keeps the wallet's one-time keys
/// straight. Each round, a claim is first looked for on the network: a
/// payment of exactly 10 ORN from the campaign wallet to its wallet since
/// the claim. Only when none is there is one sent. A payment that went
/// through ("sent") is never sent again, even if the network doesn't show
/// it yet; the dashboard shows it. After a failed one the wallet first
/// finishes anything left waiting (`orien resume`), and a new one is sent
/// only once the network still shows nothing, 15 minutes on.
pub struct Payer {
    /// The `orien` program.
    pub program: std::path::PathBuf,
    pub wallet: std::path::PathBuf,
    pub genesis: std::path::PathBuf,
    /// Where `orien` keeps its files.
    pub home: std::path::PathBuf,
}

const RETRY_AFTER: u64 = 15 * 60;

/// The campaign wallet's address, once the payer has read it.
pub static WALLET: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// The claims and the campaign wallet, for the dashboard.
pub(crate) async fn dashboard(app: &App) -> Result<serde_json::Value, Failure> {
    let (claims, claimed) = {
        let store = app.store();
        (store.earn_claims()?, store.earn_claimed()?)
    };
    let wallet = WALLET.get().cloned();
    let balance = match wallet.clone() {
        Some(address) => {
            let id = crate::referrals::address_id(&address).map_err(Failure::Broken)?;
            crate::api::network(app, move |p| p.spendable(&id)).await.ok()
        }
        None => None,
    };
    let fee = app.payments().payment_fee(REWARD);
    Ok(serde_json::json!({
        "wallet": wallet,
        "balance": balance,
        "reward": REWARD,
        "fee": fee,
        "of": CLAIMS,
        "claimed": claimed,
        "claims": claims,
    }))
}

impl Payer {
    pub(crate) fn run(&self, args: &[&str]) -> Result<String> {
        let output = std::process::Command::new(&self.program)
            .args(args)
            .arg("--wallet")
            .arg(&self.wallet)
            .arg("--genesis")
            .arg(&self.genesis)
            .env("ORIEN_HOME", &self.home)
            .env("HOME", &self.home)
            .stdin(std::process::Stdio::null())
            .output()
            .context("cannot run orien")?;
        let said = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        ensure!(output.status.success(), "orien {}: {}", args[0], said.trim());
        Ok(said)
    }

    /// The campaign wallet's address.
    pub fn address(&self) -> Result<String> {
        let output = std::process::Command::new(&self.program)
            .args(["wallet", "address"])
            .arg(&self.wallet)
            .env("ORIEN_HOME", &self.home)
            .env("HOME", &self.home)
            .stdin(std::process::Stdio::null())
            .output()
            .context("cannot run orien")?;
        let said = String::from_utf8_lossy(&output.stdout);
        said.split_whitespace()
            .find(|w| w.len() == 64 && w.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(str::to_lowercase)
            .context("orien didn't give the campaign wallet's address")
    }
}

/// The payment numbers of 10 ORN payments from `from` to `to` since `epoch`.
fn paid(network: &dyn crate::wallets::Payments, from: &orien_ledger::AccountId, to: &orien_ledger::AccountId, epoch: u64) -> Vec<u64> {
    let mut start = epoch;
    let mut found = Vec::new();
    while let Some(history) = network.earnings(to, start) {
        found.extend(history.entries.into_iter().filter_map(|entry| {
            let (sender, sequence) = entry.order?;
            (sender == *from && entry.income == orien_ledger::Income::Payment && entry.amount == REWARD && entry.epoch >= epoch).then_some(sequence)
        }));
        let Some(next) = history.next.filter(|next| *next > start) else { break };
        start = next;
    }
    found
}

pub(crate) fn pay_round(app: &App, payer: &Payer, from: &orien_ledger::AccountId) -> Result<()> {
    let unpaid = app.store().earn_unpaid()?;
    if unpaid.is_empty() {
        return Ok(());
    }
    let network = app.payments();
    // Numbers already given to other claims don't count twice.
    let mut used: std::collections::HashSet<u64> = app.store().earn_claims()?.iter().filter_map(|c| c.sequence).collect();
    let mut resumed = false;
    for claim in unpaid {
        let to = crate::referrals::address_id(&claim.wallet)?;
        if let Some(sequence) = paid(network.as_ref(), from, &to, claim.epoch).into_iter().find(|s| !used.contains(s)) {
            app.store().earn_paid(claim.id, sequence)?;
            used.insert(sequence);
            continue;
        }
        match claim.outcome.as_deref() {
            Some("sent") => continue,
            Some(_) if now().saturating_sub(claim.tried.unwrap_or(0)) < RETRY_AFTER => continue,
            Some(_) if !resumed => {
                payer.run(&["resume"])?;
                resumed = true;
                // What it finished may be this very payment: look again
                // next round.
                continue;
            }
            _ => {}
        }
        let spendable = network.spendable(from)?;
        ensure!(spendable >= REWARD + network.payment_fee(REWARD), "the campaign wallet is out of ORN");
        // Marked before running, so a crash part-way counts as failed and
        // goes through `resume`, never straight to a second payment.
        app.store().earn_tried(claim.id, "failed")?;
        let amount = (REWARD / UNIT).to_string();
        match payer.run(&["send", "--to", &claim.wallet, "--amount", &amount]) {
            Ok(_) => app.store().earn_tried(claim.id, "sent")?,
            Err(error) => {
                eprintln!("earn: paying claim {} failed: {error:#}", claim.id);
                return Ok(());
            }
        }
    }
    Ok(())
}

/// Pays claims as they come in, every 30 seconds.
pub fn watch(app: Arc<App>, payer: Payer) {
    std::thread::spawn(move || {
        let from = loop {
            match payer.address().and_then(|a| crate::referrals::address_id(&a)) {
                Ok(from) => break from,
                Err(error) => eprintln!("earn: {error:#}"),
            }
            std::thread::sleep(std::time::Duration::from_secs(60));
        };
        println!("earn: paying rewards from {}", hex::encode(from.as_bytes()));
        let _ = WALLET.set(hex::encode(from.as_bytes()));
        loop {
            if let Err(error) = pay_round(&app, &payer, &from) {
                eprintln!("earn: {error:#}");
            }
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: u64 = 1_796_550_000;

    fn post(text: &str, link: &str) -> serde_json::Value {
        json!({
            "text": text,
            "user": { "id_str": "12", "screen_name": "Someone" },
            "entities": { "urls": [{ "expanded_url": link }], "user_mentions": [{ "screen_name": "OrienNetwork" }] }
        })
    }

    #[test]
    fn a_post_links_are_read_from_x_and_twitter_addresses() {
        assert_eq!(post_link("https://x.com/Someone/status/123?s=20").unwrap(), ("someone".into(), "123".into()));
        assert_eq!(post_link("twitter.com/someone/status/45").unwrap(), ("someone".into(), "45".into()));
        assert!(post_link("https://example.com/someone/status/45").is_err());
        assert!(post_link("https://x.com/someone").is_err());
        assert_eq!(x_handle("@Some_One").unwrap(), "some_one");
        assert_eq!(x_handle("https://x.com/someone").unwrap(), "someone");
        assert!(x_handle("not a name").is_err());
    }

    #[test]
    fn a_post_needs_the_words_the_mention_and_its_own_link() {
        let good = post("I just earned 10 free ORN from @OrienNetwork https://t.co/x", "https://orien.network/xpromo/?c=A1B2C3");
        assert_eq!(check_post(&good, "someone", "A1B2C3", NOW).unwrap().id, "12");
        assert!(check_post(&good, "other", "A1B2C3", NOW).unwrap_err().to_string().contains("@Someone"));
        assert!(check_post(&good, "someone", "FFFFFF", NOW).unwrap_err().to_string().contains("your own link"));
        let no_words = post("Free ORN from @OrienNetwork", "https://orien.network/xpromo/?c=A1B2C3");
        assert!(check_post(&no_words, "someone", "A1B2C3", NOW).is_err());
        let mut no_mention = post("10 free ORN", "https://orien.network/xpromo/?c=A1B2C3");
        no_mention["entities"]["user_mentions"] = json!([]);
        assert!(check_post(&no_mention, "someone", "A1B2C3", NOW).unwrap_err().to_string().contains("@OrienNetwork"));
        let no_link = post("10 free ORN @OrienNetwork", "https://example.com");
        assert!(check_post(&no_link, "someone", "A1B2C3", NOW).unwrap_err().to_string().contains("orien.network/xpromo"));
        assert!(check_post(&json!({}), "someone", "A1B2C3", NOW).is_err());
    }

    #[test]
    fn new_x_accounts_wait_thirty_days() {
        // A number made from a time: (ms since X's epoch) << 22.
        let made = |seconds: u64| ((seconds * 1000 - 1_288_834_974_657) << 22).to_string();
        let mut young = post("10 free ORN @OrienNetwork", "https://orien.network/xpromo/?c=A1B2C3");
        young["user"]["id_str"] = json!(made(NOW - 29 * 24 * 3600));
        assert!(check_post(&young, "someone", "A1B2C3", NOW).unwrap_err().to_string().contains("30 days"));
        young["user"]["id_str"] = json!(made(NOW - 31 * 24 * 3600));
        assert!(check_post(&young, "someone", "A1B2C3", NOW).is_ok());
    }

    fn signed_up(store: &Store, name: &str, wallet: &str) -> i64 {
        let id = store.create_account(name, name).unwrap().id;
        store
            .db
            .execute("INSERT INTO verified_wallets (account, address, amount, epoch, created, proven) VALUES (?1, ?2, 1, 1, 1, 1)", params![id, wallet])
            .unwrap();
        store.note_referral_wallet(id, wallet, 1).unwrap();
        id
    }

    #[test]
    fn the_ended_campaign_takes_no_claims_and_still_pays_old_ones() {
        let store = Store::in_memory().unwrap();
        let first = signed_up(&store, "first", &"a".repeat(64));
        let second = signed_up(&store, "second", &"b".repeat(64));
        let status = store.earn_status(Some(first), "https://orien.network").unwrap();
        // The campaign has ended: no new links and no new claims.
        assert!(status.wallet.is_some() && status.link.is_none() && !status.open);
        let ended = store.earn_ready(first, "one", "https://x.com/one/status/1").unwrap_err();
        assert!(ended.to_string().contains("ended"));
        store.earn_status(Some(second), "https://orien.network").unwrap();
        // Claims made before it ended are still paid, by the Rays payer.
        for (n, (handle, wallet)) in [("first", "a".repeat(64)), ("second", "b".repeat(64))].into_iter().enumerate() {
            store
                .db
                .execute(
                    "INSERT INTO earn_claims (account, wallet, x_user, x_handle, post, claimed, epoch) SELECT handle, ?2, ?3, 'x', ?4, 1, 5 FROM accounts WHERE name = ?1",
                    params![handle, wallet, n.to_string(), format!("https://x.com/x/status/{n}")],
                )
                .unwrap();
        }
        assert_eq!(store.earn_unpaid().unwrap().len(), 2);
        store.earn_paid(store.earn_unpaid().unwrap()[0].id, 7).unwrap();
        assert_eq!(store.earn_unpaid().unwrap().len(), 1);
        assert_eq!(store.earn_status(Some(first), "x").unwrap().claim.unwrap().status, "paid");
    }

    #[test]
    fn a_wallet_passed_to_another_account_is_not_rewarded_again() {
        let store = Store::in_memory().unwrap();
        let wallet = "c".repeat(64);
        let first = signed_up(&store, "first", &wallet);
        // Seed a shared wallet from before the single-owner rule, then migrate.
        store.db.execute_batch("DROP TRIGGER verified_orn_insert").unwrap();
        let second = signed_up(&store, "second", &wallet);
        store.create_proof_table().unwrap();
        assert!(store.earn_status(Some(first), "x").unwrap().wallet.is_some());
        assert!(store.earn_status(Some(second), "x").unwrap().wallet.is_none());
    }
}
