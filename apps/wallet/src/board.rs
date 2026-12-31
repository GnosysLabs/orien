//! The swap board on the marketplace server: offers of ORN for Bitcoin, and
//! the codes the two wallets pass each other through it. The board only
//! carries messages; the swap itself runs here, as any other swap does.
//!
//! The app signs in with the same account as the website (an emailed code),
//! keeps the session cookie in a private file, and, while it is open, moves
//! each of its board swaps along: the seller's wallet locks the ORN once
//! someone takes the offer and posts its offer code; the buyer's wallet
//! takes up that code and posts its reply; the seller's wallet takes up the
//! reply; and either side marks the swap finished at the end.

use crate::swaps::{self, AppOrien, Kept};
use orien_net::store::write_replacing;
use orien_swap::swap::Stage;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

/// The marketplace, live. Debug builds can be pointed at a test copy with
/// `ORIEN_MARKET`, such as http://localhost:7200.
const LIVE: &str = "https://orien.network";
const COOKIE: &str = "orien_market";

/// Reports a mini app to Orien, with the person's account when signed in.
pub fn app_report(dir: &Path, id: &str, reason: &str) -> Result<(), String> {
    match call(dir, "POST", &format!("/apps/{id}/report"), Some(serde_json::json!({ "reason": reason }))) {
        Ok(_) => Ok(()),
        Err(failed) => Err(failed.into()),
    }
}

/// Whether this app is signed in to Orien Network.
pub fn signed_in(dir: &Path) -> bool {
    load(dir).cookie.is_some()
}

/// Sends this computer's added and removed apps, and the order it keeps
/// them in, and gets the account's back, merged: `{ apps, order }`. None
/// when signed out.
pub fn apps_synced(dir: &Path, lines: &Value, order: &Value) -> Result<Option<Value>, String> {
    if load(dir).cookie.is_none() {
        return Ok(None);
    }
    match call(dir, "PUT", "/me/apps", Some(json!({ "apps": lines, "order": order }))) {
        Ok(answer) => Ok(Some(answer)),
        Err(Failed::SignIn) => Ok(None),
        Err(failed) => Err(failed.into()),
    }
}

/// What an app saved, as kept with the account: `{ data, changed }`.
pub fn app_data(dir: &Path, id: &str) -> Result<Option<Value>, String> {
    if load(dir).cookie.is_none() {
        return Ok(None);
    }
    match call(dir, "GET", &format!("/me/apps/{id}/data"), None) {
        Ok(answer) => Ok(Some(answer)),
        Err(Failed::SignIn) => Ok(None),
        Err(failed) => Err(failed.into()),
    }
}

/// Keeps what an app saved with the account. The answer says if a later
/// copy was there instead.
pub fn save_app_data(dir: &Path, id: &str, data: &Value, changed: i64) -> Result<Option<Value>, String> {
    if load(dir).cookie.is_none() {
        return Ok(None);
    }
    match call(dir, "PUT", &format!("/me/apps/{id}/data"), Some(json!({ "data": data, "changed": changed }))) {
        Ok(answer) => Ok(Some(answer)),
        Err(Failed::SignIn) => Ok(None),
        Err(failed) => Err(failed.into()),
    }
}

/// Puts a score on an app's leaderboard for the person: `{ best, rank,
/// improved }`. None when signed out.
pub fn post_app_score(dir: &Path, id: &str, board: &str, score: i64) -> Result<Option<Value>, String> {
    if load(dir).cookie.is_none() {
        return Ok(None);
    }
    match call(dir, "PUT", &format!("/me/apps/{id}/scores"), Some(json!({ "board": board, "score": score }))) {
        Ok(answer) => Ok(Some(answer)),
        Err(Failed::SignIn) => Ok(None),
        Err(failed) => Err(failed.into()),
    }
}

/// The top of an app's leaderboard, `{ top, you, signedIn }`; signed in, the
/// person is marked on it.
pub fn app_scores(dir: &Path, id: &str, board: &str, limit: usize) -> Result<Value, String> {
    call(dir, "GET", &format!("/apps/{id}/scores?board={board}&limit={limit}"), None).map_err(String::from)
}

include!("miniapps/catalog.rs");

/// Records a mini app's ORN payment receipt. An answer the server refused
/// starts "refused:".
pub fn app_payment_receipt(app: &str, body: &Value) -> Result<(), String> {
    match agent().post(&format!("{}/api/market/apps/{app}/payments", base())).send_json(body.clone()) {
        Ok(_) => Ok(()),
        Err(ureq::Error::Status(code, response)) if (400..500).contains(&code) => Err(format!("refused: {}", response.into_string().unwrap_or_default())),
        Err(error) => Err(error.to_string()),
    }
}

pub fn base() -> String {
    if cfg!(debug_assertions)
        && let Ok(base) = std::env::var("ORIEN_MARKET")
    {
        return base.trim_end_matches('/').to_string();
    }
    LIVE.to_string()
}

/// One of this wallet's board swaps, as the app remembers it.
#[derive(Clone, Serialize, Deserialize)]
pub struct Link {
    /// The offer's number on the board.
    pub offer: i64,
    pub selling: bool,
    /// The seller's payout address, or the buyer's refund address: a
    /// Bitcoin one, or for a SOL offer a Solana one.
    pub bitcoin: String,
    /// "btc" or "sol". Links from before SOL swaps are Bitcoin ones.
    #[serde(default = "btc")]
    pub coin: String,
    /// The swap this app runs for it, once there is one.
    #[serde(default)]
    pub swap: Option<String>,
    /// Marked finished on the board.
    #[serde(default)]
    pub finished: bool,
    /// The wallet that posted or took the offer, which its swap runs with
    /// whichever is open later. None for links from before several wallets:
    /// the open one.
    #[serde(default)]
    pub wallet: Option<PathBuf>,
}

fn btc() -> String {
    "btc".into()
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    /// The session cookie's value; private, like the wallet.
    cookie: Option<String>,
    email: Option<String>,
    #[serde(default)]
    links: Vec<Link>,
    /// This app's own name for itself on the board, made up once: of all
    /// the account's devices, only the one that claimed a taken offer runs
    /// it, so two can never lock the same ORN twice.
    #[serde(default)]
    device: Option<String>,
}

/// This app's device name, made up and saved the first time it's wanted.
fn device(dir: &Path) -> Result<String, String> {
    let mut saved = load(dir);
    if let Some(device) = &saved.device {
        return Ok(device.clone());
    }
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
    let device: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    saved.device = Some(device.clone());
    save(dir, &saved)?;
    Ok(device)
}

/// Which of the app's wallets has `address`, if any: every device with the
/// same recovery phrase has the same wallet, under its own file.
fn wallet_with(dir: &Path, address: &str) -> Option<PathBuf> {
    crate::known_wallets(dir)
        .into_iter()
        .map(|w| w.path)
        .find(|path| orien_net::keys::Wallet::peek(path).is_ok_and(|(own, _)| own.to_string() == address))
}

fn file(dir: &Path) -> PathBuf {
    dir.join("board.json")
}

fn load(dir: &Path) -> Saved {
    fs::read(file(dir)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn save(dir: &Path, saved: &Saved) -> Result<(), String> {
    let text = serde_json::to_string_pretty(saved).map_err(|error| error.to_string())?;
    write_replacing(&file(dir), text.as_bytes(), true).map_err(|error| format!("could not save the swap board's details: {error}"))
}

/// An answer from the board, or why there is none: `None` when it wants
/// the app to sign in (again).
enum Failed {
    SignIn,
    Said(String),
}

impl From<Failed> for String {
    fn from(failed: Failed) -> String {
        match failed {
            Failed::SignIn => "signin: sign in to the swap board".into(),
            Failed::Said(text) => text,
        }
    }
}

/// One shared agent: its connection pool keeps TLS connections to the Market
/// open, so each request and picture reuses one instead of a new handshake.
fn agent() -> ureq::Agent {
    // The version too: the Market server keeps apps that need a newer wallet
    // from wallets that don't say theirs (those before 1.11).
    static SHARED: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    SHARED.get_or_init(|| ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).user_agent(concat!("orien-wallet/", env!("CARGO_PKG_VERSION"))).build()).clone()
}

/// The same, with a long wait, for AI Support answers and problem reports.
fn slow_agent() -> ureq::Agent {
    static SHARED: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    SHARED.get_or_init(|| ureq::AgentBuilder::new().timeout(Duration::from_secs(75)).user_agent("orien-wallet").build()).clone()
}

/// Asks the board, sending the session cookie and keeping any renewed one.
fn call(dir: &Path, method: &str, path: &str, body: Option<Value>) -> Result<Value, Failed> {
    let mut saved = load(dir);
    // AI support and pet replies can take a minute. Reports also need
    // time to upload and check screenshots.
    let agent = if path.starts_with("/support") || path.starts_with("/app-reports")
        || (method == "POST" && matches!(path, "/pets/messages" | "/pets/name" | "/pets/feed"))
    {
        slow_agent()
    } else {
        agent()
    };
    let mut request = agent.request(method, &format!("{}/api/market{path}", base()));
    if let Some(cookie) = &saved.cookie {
        request = request.set("Cookie", &format!("{COOKIE}={cookie}"));
    }
    let answer = match body {
        Some(body) => request.send_json(body),
        // Community can open while the last inbox requests are still in flight.
        // Give only these reads one retry, under the same signed-in session.
        None if method == "GET" && (matches!(path.split('?').next(), Some("/community/feed" | "/community/board"))
            || path.starts_with("/community/posts/")) => {
            match request.clone().call() {
                Err(ureq::Error::Status(429, _)) => {
                    std::thread::sleep(Duration::from_millis(1500));
                    if load(dir).cookie != saved.cookie {
                        return Err(Failed::SignIn);
                    }
                    request.call()
                }
                result => result,
            }
        }
        None => request.call(),
    };
    let response = match answer {
        Ok(response) => response,
        Err(ureq::Error::Status(404, _)) if path == "/me/referrals" && method == "GET" => {
            return Ok(json!({ "active": false, "open": false }));
        }
        // A Market from before chats could be searched: the app reads back
        // through the chat instead.
        Err(ureq::Error::Status(404, _)) if method == "GET" && chat_search(path) => {
            return Ok(json!({ "unsupported": true }));
        }
        Err(ureq::Error::Status(404 | 405, _)) if path == "/rigs/remove" => return Ok(json!({})),
        Err(ureq::Error::Status(401, _)) => {
            if saved.cookie.take().is_some() {
                let _ = save(dir, &saved);
            }
            return Err(Failed::SignIn);
        }
        Err(ureq::Error::Status(_, response)) => {
            let said = response.into_json::<Value>().ok().and_then(|v| v["error"].as_str().map(capital));
            return Err(Failed::Said(said.unwrap_or_else(|| "Orien Network couldn't do that just now. Try again in a moment.".into())));
        }
        Err(_) => return Err(Failed::Said("Orien Network can't be reached. Check your internet connection.".into())),
    };
    let renewed = response.all("set-cookie").into_iter().find_map(|header| {
        let (pair, _) = header.split_once(';').unwrap_or((header, ""));
        let (name, value) = pair.trim().split_once('=')?;
        (name == COOKIE).then(|| value.to_string())
    });
    if let Some(value) = renewed {
        saved.cookie = (!value.is_empty()).then_some(value);
        save(dir, &saved).map_err(Failed::Said)?;
    }
    response.into_json().map_err(|_| Failed::Said("The swap board sent an answer this app can't read.".into()))
}

/// Whether `path` searches the group chat or a private group.
fn chat_search(path: &str) -> bool {
    let page = path.split('?').next().unwrap_or_default();
    page == "/room/search" || (page.starts_with("/groups/") && page.ends_with("/search"))
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    let mut out: String = chars.next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    out.extend(chars);
    if !out.ends_with('.') {
        out.push('.');
    }
    out
}

/// The open SOL offers (sell and buy), and SOL's dollar price.
pub fn offers(dir: &Path) -> Result<Value, String> {
    let mut answer = call(dir, "GET", "/swaps?coins=sol&sides=sell,buy", None)?;
    // Where traders' pictures come from.
    answer["base"] = json!(base());
    Ok(answer)
}

/// Who is signed in: `None` when no one is.
pub fn me(dir: &Path) -> Result<Option<Value>, String> {
    if load(dir).cookie.is_none() {
        return Ok(None);
    }
    match call(dir, "GET", "/me", None) {
        Ok(me) => {
            let account = &me["account"];
            let mut result = json!({
                "id": account["id"],
                "name": account["name"],
                "picture": account["picture"],
                "bio": account["bio"],
                "banner": account["banner"],
                "contact": account["contact"],
                // The wallet the account has proven, for selling on the
                // marketplace. Swaps don't need one.
                "wallet": account["wallet"],
                "wallet_verified": account["wallet_verified"],
                // Who can start a conversation with them.
                "messages_from": if account["messages_from"].is_null() { me["messages_from"].clone() } else { account["messages_from"].clone() },
                // Conversations with something new from the other side.
                "unread": me["unread"],
                // New lines under the website's bell: replies, reactions,
                // the network's posts about them, messages.
                "notices": me["notices"],
                // How far they've read the group chat, on any device.
                "room_read": me["room_read"],
                // Private groups with something new.
                "group_unread": me["group_unread"],
                // Their own listings, open first.
                "listings": me["listings"],
                "email": load(dir).email,
            });
            // /me can omit the shop look. Only an explicit null means the
            // account took everything off. Preserve that distinction for the UI.
            if let Some(look) = account.get("look") {
                result["look"] = look.clone();
            }
            Ok(Some(result))
        }
        Err(Failed::SignIn) => Ok(None),
        Err(failed) => Err(failed.into()),
    }
}

pub fn email_start(dir: &Path, email: &str) -> Result<(), String> {
    call(dir, "POST", "/email/start", Some(json!({ "email": email.trim() })))?;
    Ok(())
}

/// Signs in with the emailed code. `Ok(false)` means the email has no
/// account yet, and a name is wanted to make one.
pub fn email_finish(dir: &Path, email: &str, code: &str, name: Option<&str>) -> Result<bool, String> {
    let mut body = json!({ "email": email.trim(), "code": code.trim() });
    if let Some(name) = name {
        body["name"] = json!(name.trim());
    }
    let answer = call(dir, "POST", "/email/finish", Some(body))?;
    if answer["needs_name"].as_bool() == Some(true) {
        return Ok(false);
    }
    let mut saved = load(dir);
    if saved.cookie.is_none() {
        return Err("The swap board did not sign this app in. Try again.".into());
    }
    saved.email = Some(email.trim().to_string());
    save(dir, &saved)?;
    // A fresh sign-in, perhaps to another account: tell it the wallets anew.
    *REPORTED.lock().unwrap() = None;
    Ok(true)
}

/// What the Market was last told about this app's wallets, so it is told
/// again only on a change.
static REPORTED: std::sync::Mutex<Option<Value>> = std::sync::Mutex::new(None);

/// Tells the Market which wallets this device has and their names here, so
/// the website can offer them by name ("Sell from"). Only while signed in;
/// each device's list replaces only its own. `empty` withdraws them all.
pub fn report_wallets(dir: &Path, empty: bool) -> Result<(), String> {
    if load(dir).cookie.is_none() {
        return Ok(());
    }
    let wallets: Vec<Value> = if empty {
        Vec::new()
    } else {
        crate::known_wallets(dir)
            .into_iter()
            .filter_map(|w| {
                let address = orien_net::keys::Wallet::peek(&w.path).ok()?.0.to_string();
                Some(json!({ "address": address, "name": w.name }))
            })
            .take(50)
            .collect()
    };
    let body = json!({ "device": device(dir)?, "wallets": wallets });
    if REPORTED.lock().unwrap().as_ref() == Some(&body) {
        return Ok(());
    }
    call(dir, "PUT", "/me/wallets", Some(body.clone())).map_err(String::from)?;
    *REPORTED.lock().unwrap() = if empty { None } else { Some(body) };
    Ok(())
}

pub fn sign_out(dir: &Path) -> Result<(), String> {
    let _ = report_wallets(dir, true);
    let _ = call(dir, "POST", "/signout", Some(json!({})));
    let mut saved = load(dir);
    saved.cookie = None;
    save(dir, &saved)
}

/// The Market sign-in, if this app is signed in: for registering the
/// iPhone's push token to the account too, and for the Safari extension.
#[allow(dead_code)]
pub fn session(dir: &Path) -> Option<String> {
    load(dir).cookie
}

/// A single-use pass, good for a minute, that signs a browser in to this
/// Orien Network account on orien.network: Sign in with Orien Wallet.
pub fn sign_in_pass(dir: &Path) -> Result<String, String> {
    let answer = call(dir, "POST", "/oidc/pass", Some(json!({})))?;
    answer["pass"].as_str().filter(|p| p.starts_with("ornp_")).map(str::to_string).ok_or_else(|| "Orien Network gave no sign-in pass.".into())
}

/// Deletes the signed-in account for good: profile, listings and messages.
/// `confirm` is the account's name, typed to be sure. Signed out after.
pub fn delete_account(dir: &Path, confirm: &str) -> Result<(), String> {
    call(dir, "POST", "/me/delete", Some(json!({ "confirm": confirm.trim() })))?;
    let mut saved = load(dir);
    saved.cookie = None;
    save(dir, &saved)
}

/// Links this wallet, `address`, to the signed-in account, as signing in
/// through the app does, so the account's buyers pay this wallet. Nothing
/// is paid: the app names its own address, so it can't be mistyped, and
/// naming someone else's wallet would only pay them. Returns whether a
/// link was made (or was already there); `false` when no one is signed in.
pub fn link_wallet(dir: &Path, address: &str) -> Result<bool, String> {
    if load(dir).cookie.is_none() {
        return Ok(false);
    }
    match call(dir, "POST", "/me/wallet", Some(json!({ "address": address, "app": true }))) {
        Ok(answer) if answer["wallet"].as_str() == Some(address) => Ok(true),
        Ok(_) => Err("The Market did not link this wallet.".into()),
        Err(Failed::SignIn) => Ok(false),
        Err(failed) => Err(failed.into()),
    }
}

fn bitcoin_address(text: &str, network: orien_swap::bitcoin::Network) -> Result<String, String> {
    let text = text.trim();
    orien_swap::bitcoin::Address::from_str(text)
        .ok()
        .and_then(|address| address.require_network(network).ok())
        .map(|_| text.to_string())
        .ok_or_else(|| "That is not a Bitcoin address.".into())
}

/// Puts an offer on the board, with the Bitcoin address to be paid at.
/// Posts an offer, approved with `password` (the wallet's, or None for a
/// wallet with no lock): when it's taken, this app accepts by itself.
pub fn post(dir: &Path, wallet: &Path, orn: u64, sats: u64, payout: &str, password: Option<&str>) -> Result<(), String> {
    let offer = post_on(dir, wallet, swaps::bitcoin().0, orn, sats, payout)?;
    crate::approval::approve(dir, offer, orn, wallet, password);
    Ok(())
}

pub fn post_on(dir: &Path, wallet: &Path, network: orien_swap::bitcoin::Network, orn: u64, sats: u64, payout: &str) -> Result<i64, String> {
    let payout = bitcoin_address(payout, network)?;
    // The payout address and the wallet go on the offer too, so any of the
    // account's devices with this wallet can run the swap once it's taken.
    let address = orien_net::keys::Wallet::peek(wallet).map_err(|error| error.to_string())?.0.to_string();
    let posted = call(dir, "POST", "/swaps", Some(json!({ "orn": orn, "sats": sats, "payout": payout, "wallet": address })))?;
    let offer = posted["offer"]["id"].as_i64().ok_or("The swap board did not say which offer it posted.")?;
    let mut saved = load(dir);
    saved.links.push(Link { offer, selling: true, bitcoin: payout, coin: btc(), swap: None, finished: false, wallet: Some(wallet.to_path_buf()) });
    save(dir, &saved)?;
    Ok(offer)
}

/// Takes an offer for this wallet, `address`, with the Bitcoin address a
/// refund would go to. The seller locks the ORN for `address`.
pub fn take(dir: &Path, wallet: &Path, offer: i64, address: &str, refund: &str) -> Result<(), String> {
    take_on(dir, wallet, swaps::bitcoin().0, offer, address, refund)
}

pub fn take_on(dir: &Path, wallet: &Path, network: orien_swap::bitcoin::Network, offer: i64, address: &str, refund: &str) -> Result<(), String> {
    let refund = bitcoin_address(refund, network)?;
    // Version 4: shorter locks, SOL swaps, and buy offers.
    call(dir, "POST", &format!("/swaps/{offer}/take"), Some(json!({ "address": address, "swap_version": 4 })))?;
    let mut saved = load(dir);
    saved.links.retain(|link| link.offer != offer);
    saved.links.push(Link { offer, selling: false, bitcoin: refund, coin: btc(), swap: None, finished: false, wallet: Some(wallet.to_path_buf()) });
    save(dir, &saved)
}

/// Puts a SOL offer on the board: `orn` units for `lamports`, paid at
/// `payout`, the seller's own SOL wallet. Approved with `password`, as for
/// Bitcoin: when it's taken, this app accepts by itself.
pub fn post_sol(dir: &Path, wallet: &Path, orn: u64, lamports: u64, payout: &str, password: Option<&str>) -> Result<(), String> {
    let payout = payout.trim();
    crate::solswaps::payout_problem(payout).map_or(Ok(()), Err)?;
    let address = orien_net::keys::Wallet::peek(wallet).map_err(|error| error.to_string())?.0.to_string();
    // Already selling from this wallet at this price, paid to this address:
    // the ORN go into that order, so a buyer takes it all in one swap.
    if let Ok(mine) = mine(dir)
        && let Some(&(id, had, _)) = own_sol_sales(&mine, &address, payout).iter().find(|&&(_, o, l)| same_price(o, l, orn, lamports))
        && let Ok(grown) = call(dir, "POST", &format!("/swaps/{id}/add"), Some(json!({ "orn": orn, "lamports": lamports })))
    {
        let total = grown["offer"]["orn"].as_u64().unwrap_or(had + orn);
        let mut saved = load(dir);
        if !saved.links.iter().any(|link| link.offer == id) {
            saved.links.push(Link { offer: id, selling: true, bitcoin: payout.into(), coin: "sol".into(), swap: None, finished: false, wallet: Some(wallet.to_path_buf()) });
            save(dir, &saved)?;
        }
        crate::approval::approve(dir, id, total, wallet, password);
        return Ok(());
    }
    // Rules 5: this wallet sells part of an order when someone buys part.
    let posted = call(dir, "POST", "/swaps", Some(json!({ "coin": "sol", "orn": orn, "lamports": lamports, "payout": payout, "wallet": address, "swap_version": 5 })))?;
    let offer = posted["offer"]["id"].as_i64().ok_or("The swap board did not say which offer it posted.")?;
    let mut saved = load(dir);
    saved.links.push(Link { offer, selling: true, bitcoin: payout.into(), coin: "sol".into(), swap: None, finished: false, wallet: Some(wallet.to_path_buf()) });
    save(dir, &saved)?;
    crate::approval::approve(dir, offer, orn, wallet, password);
    Ok(())
}

/// Whether two orders' prices per ORN are the same, to a hundredth of a
/// percent (as the board judges it: lamports round a little by amount).
fn same_price(orn_a: u64, lamports_a: u64, orn_b: u64, lamports_b: u64) -> bool {
    let (a, b) = (lamports_a as u128 * orn_b as u128, lamports_b as u128 * orn_a as u128);
    a.abs_diff(b) * 10_000 <= a.max(b)
}

/// This account's whole open SOL sell orders from Orien address `address`,
/// paid at `payout`, as (id, orn, lamports), oldest first.
fn own_sol_sales(mine: &Value, address: &str, payout: &str) -> Vec<(i64, u64, u64)> {
    let mut found: Vec<(i64, u64, u64)> = mine
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| {
            let offer = &item["offer"];
            item["selling"].as_bool() == Some(true)
                && offer["state"] == "open"
                && offer["side"] == "sell"
                && offer["coin"] == "sol"
                && offer["parent"].is_null()
                && item["short_of_orn"].as_bool() != Some(true)
                && item["wallet"].as_str() == Some(address)
                && item["payout"].as_str() == Some(payout)
        })
        .filter_map(|item| Some((item["offer"]["id"].as_i64()?, item["offer"]["orn"].as_u64()?, item["offer"]["sats"].as_u64()?)))
        .collect();
    found.sort();
    found
}

/// Makes this account's SOL sell orders at one price, from one wallet and
/// paid to one address, one order: the newer ones go into the oldest, with
/// their approvals, so nothing needs approving again. Orders only one of
/// which is approved stay apart (merged, the whole would need unlocking).
/// Says whether it merged any.
fn merge_own_sales(dir: &Path, mine: &Value) -> bool {
    let mut groups: Vec<(String, String)> = mine
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| Some((item["wallet"].as_str()?.to_string(), item["payout"].as_str()?.to_string())))
        .collect();
    groups.sort();
    groups.dedup();
    let mut merged = false;
    for (address, payout) in groups {
        let Some(wallet) = wallet_with(dir, &address) else { continue };
        let mut sales = own_sol_sales(mine, &address, &payout);
        while let Some((into, into_orn, into_lamports)) = sales.first().copied() {
            sales.remove(0);
            let (same, rest): (Vec<_>, Vec<_>) = sales.into_iter().partition(|&(_, o, l)| same_price(into_orn, into_lamports, o, l));
            sales = rest;
            let mut total = into_orn;
            let mut password = crate::approval::approved(dir, into, into_orn, &wallet);
            for (from, from_orn, _) in same {
                let from_password = crate::approval::approved(dir, from, from_orn, &wallet);
                if password.is_some() != from_password.is_some() {
                    continue;
                }
                let Ok(grown) = call(dir, "POST", &format!("/swaps/{into}/merge"), Some(json!({ "from": from }))) else { continue };
                merged = true;
                total = grown["offer"]["orn"].as_u64().unwrap_or(total + from_orn);
                // Either password opens the wallet; keep one that does.
                if let (Some(kept), Some(other)) = (&password, &from_password)
                    && kept != other
                    && crate::open_signing(&wallet, kept.as_deref()).is_err()
                {
                    password = from_password.clone();
                }
                if let Some(found) = &password {
                    crate::approval::approve(dir, into, total, &wallet, found.as_deref());
                }
                crate::approval::forget(dir, from, Some(&wallet));
                let mut saved = load(dir);
                saved.links.retain(|link| link.offer != from);
                let _ = save(dir, &saved);
            }
        }
    }
    merged
}

/// How far a price may be off what was shown, in lamports: each part taken
/// from an order rounds what is left of it.
const ROUNDING: u64 = 10;
const PRICE_CHANGED: &str = "The price just changed. Look at it again before you buy.";

/// Whether a buy is what the buyer was shown, each as (ORN units, lamports):
/// the same ORN, for no more SOL.
fn as_shown(shown: (u64, u64), now: (u64, u64)) -> bool {
    now.0 == shown.0 && now.1 <= shown.1.saturating_add(ROUNDING)
}

/// Takes `orn` units of a SOL offer for this wallet, `address`: all of it,
/// or part, which the board splits off as a swap of its own (its id is
/// returned, with the ORN units it is for). The buyer pays from `refund`,
/// their own SOL wallet, and anything left over or refunded goes back
/// there; it must already hold SOL. `lamports`: the price the buyer was
/// shown for `orn`. A take the board answers with any other is given back,
/// and never paid.
pub fn take_sol(dir: &Path, wallet: &Path, offer: i64, orn: u64, lamports: u64, address: &str, refund: &str) -> Result<(i64, u64), String> {
    let refund = check_sol_refund(refund)?;
    let most = lamports.saturating_add(ROUNDING);
    let taken = call(dir, "POST", &format!("/swaps/{offer}/take"), Some(json!({ "address": address, "swap_version": 4, "orn": orn, "most": most })))?;
    let part = &taken["swap"]["offer"];
    let offer = part["id"].as_i64().unwrap_or(offer);
    if !as_shown((orn, lamports), (part["orn"].as_u64().unwrap_or(orn), part["lamports"].as_u64().unwrap_or(u64::MAX))) {
        let _ = call(dir, "POST", &format!("/swaps/{offer}/release"), Some(json!({})));
        return Err(PRICE_CHANGED.into());
    }
    let mut saved = load(dir);
    saved.links.retain(|link| link.offer != offer);
    saved.links.push(Link { offer, selling: false, bitcoin: refund, coin: "sol".into(), swap: None, finished: false, wallet: Some(wallet.to_path_buf()) });
    save(dir, &saved)?;
    Ok((offer, orn))
}

pub(crate) fn check_sol_refund(refund: &str) -> Result<String, String> {
    let refund = refund.trim();
    let key = orien_swap::solana::address(refund).map_err(|_| "That is not a SOL address.".to_string())?;
    let solana = crate::solswaps::solana(crate::solswaps::cluster());
    match orien_swap::sol::payable(&solana, &key).map_err(|error| error.to_string())? {
        None => Err(crate::solswaps::NOT_A_WALLET.into()),
        Some(0) => Err("That SOL address has never held SOL. Give the address of the SOL wallet you'll pay from.".into()),
        Some(_) => Ok(refund.into()),
    }
}

/// Posts a buy offer for `orn` units paying `lamports` SOL; `refund` is the
/// buyer's own SOL wallet where leftovers or refunds return.
pub fn post_buy_sol(dir: &Path, wallet: &Path, orn: u64, lamports: u64, refund: &str, password: Option<&str>) -> Result<(), String> {
    let refund = check_sol_refund(refund)?;
    let address = orien_net::keys::Wallet::peek(wallet).map_err(|error| error.to_string())?.0.to_string();
    let posted = call(dir, "POST", "/swaps", Some(json!({ "side": "buy", "coin": "sol", "orn": orn, "lamports": lamports, "address": address })))?;
    let offer = posted["offer"]["id"].as_i64().ok_or("The swap board did not say which offer it posted.")?;
    let mut saved = load(dir);
    saved.links.push(Link { offer, selling: false, bitcoin: refund, coin: "sol".into(), swap: None, finished: false, wallet: Some(wallet.to_path_buf()) });
    save(dir, &saved)?;
    crate::approval::approve(dir, offer, orn, wallet, password);
    Ok(())
}

/// Posts a buy offer for `orn` units paying `sats` Bitcoin; `refund` is the
/// buyer's own Bitcoin address.
pub fn post_buy(dir: &Path, wallet: &Path, orn: u64, sats: u64, refund: &str, password: Option<&str>) -> Result<(), String> {
    let refund = bitcoin_address(refund, swaps::bitcoin().0)?;
    let address = orien_net::keys::Wallet::peek(wallet).map_err(|error| error.to_string())?.0.to_string();
    let posted = call(dir, "POST", "/swaps", Some(json!({ "side": "buy", "coin": "btc", "orn": orn, "sats": sats, "address": address })))?;
    let offer = posted["offer"]["id"].as_i64().ok_or("The swap board did not say which offer it posted.")?;
    let mut saved = load(dir);
    saved.links.push(Link { offer, selling: false, bitcoin: refund, coin: btc(), swap: None, finished: false, wallet: Some(wallet.to_path_buf()) });
    save(dir, &saved)?;
    crate::approval::approve(dir, offer, orn, wallet, password);
    Ok(())
}

/// Takes a SOL buy offer: this wallet locks `orn` ORN for the buyer and is
/// paid SOL at `payout`.
pub fn take_buy_sol(dir: &Path, wallet: &Path, offer: i64, orn: u64, payout: &str, password: Option<&str>) -> Result<(), String> {
    let payout = payout.trim();
    crate::solswaps::payout_problem(payout).map_or(Ok(()), Err)?;
    let address = orien_net::keys::Wallet::peek(wallet).map_err(|error| error.to_string())?.0.to_string();
    call(dir, "POST", &format!("/swaps/{offer}/take"), Some(json!({ "payout": payout, "wallet": address, "swap_version": 4 })))?;
    let mut saved = load(dir);
    saved.links.retain(|link| link.offer != offer);
    saved.links.push(Link { offer, selling: true, bitcoin: payout.into(), coin: "sol".into(), swap: None, finished: false, wallet: Some(wallet.to_path_buf()) });
    save(dir, &saved)?;
    crate::approval::approve(dir, offer, orn, wallet, password);
    Ok(())
}

/// Takes a Bitcoin buy offer: this wallet locks `orn` ORN for the buyer and is
/// paid Bitcoin at `payout`.
pub fn take_buy(dir: &Path, wallet: &Path, offer: i64, orn: u64, payout: &str, password: Option<&str>) -> Result<(), String> {
    let payout = bitcoin_address(payout, swaps::bitcoin().0)?;
    let address = orien_net::keys::Wallet::peek(wallet).map_err(|error| error.to_string())?.0.to_string();
    call(dir, "POST", &format!("/swaps/{offer}/take"), Some(json!({ "payout": payout, "wallet": address, "swap_version": 4 })))?;
    let mut saved = load(dir);
    saved.links.retain(|link| link.offer != offer);
    saved.links.push(Link { offer, selling: true, bitcoin: payout, coin: btc(), swap: None, finished: false, wallet: Some(wallet.to_path_buf()) });
    save(dir, &saved)?;
    crate::approval::approve(dir, offer, orn, wallet, password);
    Ok(())
}

/// Makes `address` the wallet Market buyers pay (a verified one, once the
/// account has any).
pub fn set_paid_wallet(dir: &Path, address: &str) -> Result<(), String> {
    call(dir, "POST", "/me/wallet", Some(json!({ "address": address.trim().to_lowercase(), "app": true })))?;
    Ok(())
}

/// Takes a wallet off the profile, verified or waiting.
pub fn remove_wallet(dir: &Path, address: &str) -> Result<(), String> {
    call(dir, "POST", "/me/wallet/remove", Some(json!({ "address": address.trim().to_lowercase() })))?;
    Ok(())
}

/// Articles from Orien, newest first (anyone may read them).
pub fn articles(dir: &Path) -> Result<Value, String> {
    Ok(call(dir, "GET", "/articles", None)?)
}

/// One article, with its blocks of words and pictures.
pub fn article(dir: &Path, slug: &str) -> Result<Value, String> {
    let slug: String = slug.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(120).collect();
    Ok(call(dir, "GET", &format!("/articles/{slug}"), None)?)
}

pub fn wallet_states(dir: &Path) -> Result<Value, String> {
    Ok(call(dir, "GET", "/me/wallet", None)?["wallets"].clone())
}

pub(crate) fn profile_link(dir: &Path, step: &str, body: Value) -> Result<Value, String> {
    Ok(call(dir, "POST", &format!("/me/wallet/link/{step}"), Some(body))?)
}

/// This account's mining machines, its pairing code and the network's
/// shares an hour, for Your rigs. None when signed out.
pub fn rigs(dir: &Path) -> Result<Option<Value>, String> {
    if load(dir).cookie.is_none() {
        return Ok(None);
    }
    let machine = orien_net::machine::tag().map(|tag| format!("&machine={tag}")).unwrap_or_default();
    match call(dir, "GET", &format!("/rigs?device={}{machine}", device(dir)?), None) {
        Ok(answer) => Ok(Some(answer)),
        Err(Failed::SignIn) => Ok(None),
        Err(failed) => Err(failed.into()),
    }
}

/// A new pairing code: rigs can no longer join with the old one.
pub fn rigs_new_code(dir: &Path) -> Result<String, String> {
    Ok(call(dir, "POST", "/rigs/code", Some(json!({})))?["code"].as_str().unwrap_or_default().to_string())
}

pub fn rig_rename(dir: &Path, id: &str, name: &str) -> Result<(), String> {
    call(dir, "PUT", &format!("/rigs/{id}"), Some(json!({ "name": name })))?;
    Ok(())
}

pub fn rig_remove(dir: &Path, id: &str) -> Result<(), String> {
    call(dir, "DELETE", &format!("/rigs/{id}"), None)?;
    Ok(())
}

/// Takes every offline rig of `ids` off the list at once, and gives the ids
/// that went. None from a Market that can only take them one by one.
pub fn rigs_remove(dir: &Path, ids: &[String]) -> Result<Option<Vec<String>>, String> {
    match call(dir, "POST", "/rigs/remove", Some(json!({ "ids": ids }))) {
        Ok(answer) => Ok(serde_json::from_value(answer["removed"].clone()).ok()),
        Err(failed) => Err(failed.into()),
    }
}

/// This app's own line in Your rigs: how it's mining now, as this device.
/// Quietly nothing when signed out.
/// Its id in the list, so this app can tell itself apart there.
pub fn rig_report_app(dir: &Path, mut report: Value) -> Result<Option<String>, String> {
    if load(dir).cookie.is_none() {
        return Ok(None);
    }
    report["device"] = json!(device(dir)?);
    match call(dir, "POST", "/rigs/app", Some(report)) {
        Ok(answer) => Ok(answer["rig"].as_str().map(str::to_string)),
        Err(Failed::SignIn) => Ok(None),
        Err(failed) => Err(failed.into()),
    }
}

/// Listens to the account's machines as they change, for as long as the app
/// runs: each update (`{"rig": …}` or `{"removed": id}`) goes to `each`. One
/// open line to Orien Network, opened again a few seconds after it drops;
/// while signed out it waits.
pub fn rigs_live(dir: &Path, each: impl Fn(Value)) -> ! {
    use std::io::BufRead;
    loop {
        let Some(cookie) = load(dir).cookie else {
            std::thread::sleep(Duration::from_secs(10));
            continue;
        };
        // No overall timeout: the line stays open; the server writes every
        // 15 seconds, so a dead one is noticed within a minute.
        let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(60)).user_agent("orien-wallet").build();
        if let Ok(response) = agent.get(&format!("{}/api/market/rigs/live", base())).set("Cookie", &format!("{COOKIE}={cookie}")).call() {
            for line in std::io::BufReader::new(response.into_reader()).lines() {
                let Ok(line) = line else { break };
                if let Some(data) = line.strip_prefix("data: ")
                    && let Ok(value) = serde_json::from_str::<Value>(data)
                {
                    each(value);
                }
            }
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}

/// This computer's name, as its system shows it.
pub fn machine_name() -> String {
    let run = |program: &str, args: &[&str]| {
        std::process::Command::new(program)
            .args(args)
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
    };
    let named = if cfg!(target_os = "macos") {
        run("scutil", &["--get", "ComputerName"])
    } else if cfg!(target_os = "android") {
        // The phone's model, "Pixel 8" say: its hostname is "localhost".
        run("getprop", &["ro.product.model"])
    } else {
        None
    };
    named
        .or_else(|| std::env::var("COMPUTERNAME").ok().filter(|n| !n.is_empty()))
        .or_else(|| run("hostname", &[]))
        .map(|n| n.trim_end_matches(".local").to_string())
        // Nothing rather than a stand-in: Orien Network keeps the first name
        // it hears, so a made-up one would stick.
        .unwrap_or_default()
}

/// Saves the signed-in account's name, bio and public usernames.
pub fn save_profile(dir: &Path, name: &str, bio: &str, telegram: &str, x: &str, discord: &str, messages_from: Option<&str>) -> Result<(), String> {
    let mut profile = json!({
        "name": name.trim(),
        "bio": bio.trim(),
        "contact": { "telegram": telegram.trim(), "x": x.trim(), "discord": discord.trim() },
    });
    // Who can start a conversation: "everyone", "talked" or "nobody".
    if let Some(from) = messages_from.filter(|f| ["everyone", "talked", "nobody"].contains(f)) {
        profile["messages_from"] = json!(from);
    }
    call(dir, "PUT", "/me", Some(profile))?;
    Ok(())
}

/// Takes the profile's banner away.
pub fn remove_banner(dir: &Path) -> Result<(), String> {
    call(dir, "DELETE", "/me/banner", None)?;
    Ok(())
}

/// Sends a new profile picture, the file at `path`; the server makes it a
/// square and checks it.
pub fn set_picture(dir: &Path, bytes: &[u8], banner: bool) -> Result<(), String> {
    if bytes.len() > 10 * 1024 * 1024 {
        return Err("That picture is too big. Pick one under 10 MB.".into());
    }
    send_picture(dir, if banner { "banner" } else { "picture" }, bytes)
}

/// Makes the picture the one for the validator the wallet at `address`
/// backs, apart from the account's own picture. The Market crops it square.
pub fn set_validator_picture(dir: &Path, address: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > 10 * 1024 * 1024 {
        return Err("That picture is too big. Pick one under 10 MB.".into());
    }
    if address.len() != 64 || !address.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("That is not a validator's address.".into());
    }
    send_picture(dir, &format!("validators/{}/picture", address.to_ascii_lowercase()), bytes)
}

/// Sends a picture as the body of a request to the signed-in account's
/// `what`: "picture", "banner", or a validator's picture.
fn send_picture(dir: &Path, what: &str, bytes: &[u8]) -> Result<(), String> {
    let saved = load(dir);
    let mut request = agent().post(&format!("{}/api/market/me/{what}", base()));
    if let Some(cookie) = &saved.cookie {
        request = request.set("Cookie", &format!("{COOKIE}={cookie}"));
    }
    match request.send_bytes(bytes) {
        Ok(_) => Ok(()),
        Err(ureq::Error::Status(401, _)) => Err("Sign in again to change your picture.".into()),
        Err(ureq::Error::Status(_, response)) => Err(response
            .into_json::<Value>()
            .ok()
            .and_then(|v| v["error"].as_str().map(capital))
            .unwrap_or_else(|| "That picture couldn't be used.".into())),
        Err(error) => Err(error.to_string()),
    }
}

/// A marketplace picture, as a data: URL, kept on disk after the first
/// fetch: picture names are new for every new picture, so a kept one never
/// goes stale. None for a name that isn't a picture's or can't be fetched.
pub fn image(dir: &Path, name: &str) -> Option<String> {
    use base64::Engine;
    if name.is_empty() || name.len() > 100 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_') || name.starts_with('.') {
        return None;
    }
    let kept = dir.join("pictures");
    let file = kept.join(name);
    let bytes = match std::fs::read(&file) {
        Ok(bytes) => bytes,
        Err(_) => {
            let response = agent().get(&format!("{}/api/market/images/{name}", base())).call().ok()?;
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut std::io::Read::take(response.into_reader(), 9 * 1024 * 1024), &mut bytes).ok()?;
            let _ = std::fs::create_dir_all(&kept);
            let _ = std::fs::write(&file, &bytes);
            bytes
        }
    };
    let kind = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) { "image/png" } else if bytes.starts_with(b"RIFF") { "image/webp" } else if bytes.starts_with(b"GIF8") { "image/gif" } else { "image/jpeg" };
    Some(format!("data:{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)))
}

/// A Theme Store picture by name, as a data: URL, fetched each time and
/// never kept: trying a theme leaves nothing behind on this computer (a
/// theme someone takes is kept with their own themes instead).
pub fn passing_image(name: &str) -> Option<String> {
    use base64::Engine;
    if name.is_empty() || name.len() > 100 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_') || name.starts_with('.') {
        return None;
    }
    let response = agent().get(&format!("{}/api/market/images/{name}", base())).call().ok()?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(response.into_reader(), 8 * 1024 * 1024), &mut bytes).ok()?;
    let kind = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) { "image/png" } else if bytes.starts_with(b"RIFF") { "image/webp" } else if bytes.starts_with(b"GIF8") { "image/gif" } else { "image/jpeg" };
    Some(format!("data:{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)))
}

/// What the Market knows of the signed-in account's trades, and whether it
/// could be asked. Signed out, or from a Market that doesn't say, nothing.
pub fn trades(dir: &Path) -> (crate::activity::Trades, bool) {
    let Some(cookie) = load(dir).cookie else { return (Default::default(), true) };
    let request = agent().get(&format!("{}/api/market/{}", base(), crate::activity::TRADES));
    match request.set("Cookie", &format!("{COOKIE}={cookie}")).call() {
        Ok(answer) => answer.into_json().map_or_else(|_| (Default::default(), false), |said| (crate::activity::Trades::from_market(&said), true)),
        Err(ureq::Error::Status(401 | 404, _)) => (Default::default(), true),
        Err(_) => (Default::default(), false),
    }
}

/// A Market read, with the sign-in cookie when there is one (so a listing
/// says whether it's yours), and `query` added to the address.
fn market_get(dir: &Path, path: &str, query: &[(&str, &str)]) -> Result<Value, String> {
    let saved = load(dir);
    let mut request = agent().get(&format!("{}/api/market{path}", base()));
    for (key, value) in query {
        request = request.query(key, value);
    }
    if let Some(cookie) = &saved.cookie {
        request = request.set("Cookie", &format!("{COOKIE}={cookie}"));
    }
    match request.call() {
        Ok(answer) => answer.into_json().map_err(|error| error.to_string()),
        Err(ureq::Error::Status(404, _)) => Err("This is gone or closed.".into()),
        Err(ureq::Error::Status(_, response)) => Err(response
            .into_json::<Value>()
            .ok()
            .and_then(|v| v["error"].as_str().map(capital))
            .unwrap_or_else(|| "The Market could not do that.".into())),
        Err(_) => Err("Can't reach Orien Network right now.".into()),
    }
}

/// A page of listings, newest first: in `category` (empty for all), with
/// `text` in the title or description, from `offset`.
pub fn listings(dir: &Path, category: &str, text: &str, offset: u32) -> Result<Value, String> {
    let offset = offset.to_string();
    market_get(dir, "/listings", &[("category", category), ("q", text.trim()), ("offset", &offset)])
}

/// The Market routes the wallet may ask for only while signed in, each one
/// spelled out: its method, its exact path, and the shape of any number or
/// query in it. The Market checks every request again on its side.
fn session_route(method: &str, path: &str) -> bool {
    let number = |prefix: &str| path.strip_prefix(prefix).is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()));
    // The shared village accepts a numeric district. Pet queries also carry
    // the reader's language, local day, read marker and pagination.
    // A twin-egg request by number: the one asked accepts or declines it,
    // the one who asked takes it back.
    let numbered = |id: &str| !id.is_empty() && id.len() <= 19 && !id.starts_with('0') && id.bytes().all(|b| b.is_ascii_digit());
    let nest_req = |rest: &str| {
        let Some((id, tail)) = rest.split_once('/') else { return false };
        numbered(id) && matches!(tail, "accept" | "decline" | "cancel")
    };
    let egg_hatch = |rest: &str| {
        let Some((id, tail)) = rest.split_once('/') else { return false };
        numbered(id) && tail == "hatch"
    };
    let pets = match method {
        "GET" => path == "/pets/summary" || path == "/pets/world" || path == "/pets/nest" || number("/pets/world?district=") || matches!(path.split('?').next(), Some("/pets/me" | "/pets/messages")),
        "POST" => {
            // Nesting: your own nest, another player's Oriens to ask about
            // (the name goes in the body, never in the path), asking, and
            // who may ask you.
            matches!(path, "/pets/world/help" | "/pets/messages" | "/pets/name" | "/pets/feed" | "/pets/orders" | "/pets/forget" | "/pets/memory" | "/pets/active" | "/pets/house" | "/pets/nest" | "/pets/nest/partner" | "/pets/nest/request" | "/pets/nest/setting")
                || path.strip_prefix("/pets/nest/requests/").is_some_and(nest_req)
                || path.strip_prefix("/pets/eggs/").is_some_and(egg_hatch)
        }
        "DELETE" => number("/pets/facts/"),
        _ => false,
    };
    // The adventure: its map (with the reader's minutes from UTC), starting
    // a battle, and one battle by number (read, play a round, leave).
    let battle_of = |rest: &str| {
        let (id, tail) = match rest.split_once('/') {
            Some((id, tail)) => (id, Some(tail)),
            None => (rest, None),
        };
        numbered(id) && matches!((method, tail), ("GET", None) | ("POST", Some("round" | "leave")))
    };
    let zone = |tz: &str| tz.strip_prefix('-').unwrap_or(tz).parse::<u16>().is_ok_and(|m| m <= 840) && tz.len() <= 4;
    let battle = match path.strip_prefix("/battle/") {
        Some("start") => method == "POST",
        // The Carnival Arena: the season's ranking, saving a team, a fight.
        Some("arena") => method == "GET",
        Some("arena/defence" | "arena/fight") => method == "POST",
        Some(rest) => match rest.strip_prefix("adventure?tz=") {
            Some(tz) => method == "GET" && zone(tz),
            None => rest != "adventure" && battle_of(rest),
        },
        None => false,
    };
    // The Rays shop, exactly the calls the shop makes. The
    // Market checks every item, price and wallet again on its side.
    let shop = (path == "/me/shop" && method == "GET")
        || (number("/me/shop/gift/") && method == "GET")
        || (matches!(path, "/me/shop/buy" | "/me/shop/wear") && method == "POST");
    // Crews, exactly the calls the desktop app makes. A search term comes
    // URL-encoded; an invite code is 8 hex digits.
    let term = |q: &str| q.len() <= 480 && q.bytes().all(|b| b.is_ascii_alphanumeric() || b"%-_.~+".contains(&b));
    let invite = |code: &str| code.len() == 8 && code.bytes().all(|b| b.is_ascii_hexdigit());
    let crew = match method {
        "GET" => path == "/me/crew" || path == "/crews"
            || path.strip_prefix("/crews?q=").is_some_and(term)
            || path.strip_prefix("/crews/invite/").is_some_and(invite),
        "POST" => matches!(path, "/crews" | "/crews/join" | "/me/crew/leave"),
        "PUT" => path == "/me/crew" || number("/me/crew/members/"),
        "DELETE" => number("/me/crew/members/"),
        _ => false,
    } && !path.contains("..");
    // The lucky wheel: `?unit=rays` asks for the Rays prizes; the bare path
    // is the old ORN wheel.
    (matches!(path, "/me/referrals" | "/me/wheel" | "/me/wheel?unit=rays") && matches!(method, "GET" | "POST"))
        || (path == "/me/rays" && method == "GET")
        // Spotlight: where it stands, and putting a post of your own in it.
        || (path == "/me/spotlight" && matches!(method, "GET" | "POST"))
        || (method == "POST" && matches!(path, "/orientube/feed" | "/orientube/watch" | "/orientube/upload" | "/orientube/edit" | "/orientube/remove" | "/orientube/comments"))
        || shop
        || crew
        || pets
        || battle
        || (path == "/me/wallet/sol-devnet" && method == "DELETE")
}

pub fn collection_preview(dir: &Path, asset: crate::draft_media::DraftMedia) -> Result<tauri::ipc::Response, String> {
    let cookie = load(dir).cookie.ok_or("signed-out")?;
    let response = asset.read(&cookie)?;
    if load(dir).cookie.as_ref() != Some(&cookie) {
        return Err("account-changed".into());
    }
    Ok(response)
}

/// The Exchange's open offers, both sides: what a card for a shared offer reads.
/// Read only, and nothing else of the swap board.
fn board_route(method: &str, path: &str) -> bool {
    method == "GET" && path == "/swaps?coins=sol&sides=sell,buy"
}

/// Cards for shared mini apps read Discover and its translations, both
/// public. Adding or paying in an app stays out of reach of these pages.
fn apps_route(method: &str, path: &str) -> bool {
    matches!((method, path), ("GET", "/apps") | ("POST", "/app-translations"))
}

/// Allow only the Market routes used by the wallet with its session cookie.
pub fn market_call(dir: &Path, method: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
    if session_route(method, path) {
        if load(dir).cookie.is_none() {
            return Err(Failed::SignIn.into());
        }
        return call(dir, method, path, body).map_err(String::from);
    }
    let allowed = ["/listings", "/conversations", "/reports", "/app-reports", "/support", "/accounts", "/community", "/users", "/notices", "/me/blocked", "/me/validators", "/swaps/history", "/room", "/groups", "/translation", "/envelopes", "/announcements", "/collectables"].iter().any(|p| path == *p || path.starts_with(&format!("{p}/")) || path.starts_with(&format!("{p}?")))
        || board_route(method, path)
        || apps_route(method, path);
    if !allowed || path.contains("..") || !["GET", "POST", "PUT", "DELETE"].contains(&method) {
        return Err("not a Market call".into());
    }
    call(dir, method, path, body).map_err(String::from)
}

/// The explorer's public figures, as on explorer.orien.network: read only,
/// and only its own pages.
pub fn explorer_get(path: &str) -> Result<Value, String> {
    let page = path.split('?').next().unwrap_or_default();
    let known = page == "/overview" || page == "/top" || page == "/checkpoints" || page.starts_with("/checkpoints/") || page.starts_with("/address/");
    if !known || path.contains("..") {
        return Err("not an explorer page".into());
    }
    match agent().get(&format!("{}/api/explorer{path}", base())).call() {
        Ok(response) => response.into_json::<Value>().map_err(|_| "The explorer sent an answer this app can't read.".into()),
        Err(ureq::Error::Status(404, _)) => Err("Not found.".into()),
        Err(ureq::Error::Status(_, response)) => Err(response
            .into_json::<Value>()
            .ok()
            .and_then(|v| v["error"].as_str().map(capital))
            .unwrap_or_else(|| "The network isn't answering right now. Try again in a moment.".into())),
        Err(_) => Err("The explorer can't be reached. Check your internet connection.".into()),
    }
}

/// The validators people can stake behind, as Orien Network lists them:
/// each with its operator's profile and the checks it must pass before the
/// app offers it. Public.
pub fn validators() -> Result<Value, String> {
    match agent().get(&format!("{}/api/market/validators", base())).call() {
        Ok(response) => response.into_json::<Value>().map_err(|_| "Orien Network sent an answer this app can't read.".into()),
        Err(ureq::Error::Status(..)) => Err("Orien Network can't list the validators right now. Try again in a moment.".into()),
        Err(_) => Err("Orien Network can't be reached. Check your internet connection.".into()),
    }
}

/// Adds the picture at `path` to listing `id`; the Market crops it to 16:9.
pub fn listing_picture(dir: &Path, id: i64, bytes: &[u8]) -> Result<Value, String> {
    upload_picture(dir, &format!("/api/market/listings/{id}/pictures"), bytes)
}

/// Sends a picture for a Community post; the server checks it as it does
/// every picture, and answers its name and size.
pub fn community_picture(dir: &Path, bytes: &[u8]) -> Result<Value, String> {
    upload_picture(dir, "/api/market/community/pictures", bytes)
}

fn upload_picture(dir: &Path, route: &str, bytes: &[u8]) -> Result<Value, String> {
    if bytes.len() > 8 * 1024 * 1024 {
        return Err("That picture is too big. Pick one under 8 MB.".into());
    }
    let saved = load(dir);
    let mut request = agent().post(&format!("{}{route}", base()));
    if let Some(cookie) = &saved.cookie {
        request = request.set("Cookie", &format!("{COOKIE}={cookie}"));
    }
    match request.send_bytes(bytes) {
        Ok(answer) => answer.into_json().map_err(|error| error.to_string()),
        Err(ureq::Error::Status(401, _)) => Err("signin: sign in to the swap board".into()),
        Err(ureq::Error::Status(_, response)) => Err(response
            .into_json::<Value>()
            .ok()
            .and_then(|v| v["error"].as_str().map(capital))
            .unwrap_or_else(|| "That picture couldn't be used.".into())),
        Err(error) => Err(error.to_string()),
    }
}

/// KLIPY's key and this person's handle for it, from orien.network, kept
/// while the app runs.
static KLIPY: std::sync::Mutex<Option<(String, String)>> = std::sync::Mutex::new(None);

/// GIFs from KLIPY, asked by this device itself as KLIPY's rules require:
/// trending when `q` is empty, else a search, in KLIPY's order. Each as
/// KLIPY gives it: its id, a picture to post (md) and a smaller one to pick
/// from (sm).
pub fn klipy(dir: &Path, q: &str, page: u32) -> Result<Value, String> {
    let known = KLIPY.lock().unwrap_or_else(|p| p.into_inner()).clone();
    let (key, customer) = match known {
        Some(pair) => pair,
        None => {
            let answer = market_get(dir, "/community/gifs/key", &[]).map_err(|_| "GIFs aren't available right now.".to_string())?;
            let key = answer["key"].as_str().ok_or("GIFs aren't available right now.")?.to_string();
            let customer = answer["customer_id"].as_str().unwrap_or("").to_string();
            *KLIPY.lock().unwrap_or_else(|p| p.into_inner()) = Some((key.clone(), customer.clone()));
            (key, customer)
        }
    };
    if !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("GIFs aren't available right now.".into());
    }
    let page = page.max(1).to_string();
    let url = if q.trim().is_empty() {
        format!("https://api.klipy.com/api/v1/{key}/gifs/trending")
    } else {
        format!("https://api.klipy.com/api/v1/{key}/gifs/search")
    };
    let mut request = agent().get(&url).query("page", &page).query("per_page", "24").query("customer_id", &customer).query("content_filter", "high");
    if !q.trim().is_empty() {
        request = request.query("q", q.trim());
    }
    let answer: Value = match request.call() {
        Ok(answer) => answer.into_json().map_err(|error| error.to_string())?,
        Err(ureq::Error::Status(401 | 403, _)) => {
            *KLIPY.lock().unwrap_or_else(|p| p.into_inner()) = None;
            return Err("GIFs aren't available right now.".into());
        }
        Err(ureq::Error::Status(429, _)) => return Err("Too many GIF searches for now. Try again in a little while.".into()),
        Err(_) => return Err("KLIPY can't be reached right now.".into()),
    };
    let from_klipy = |url: &str| {
        url.strip_prefix("https://").and_then(|rest| rest.split('/').next()).is_some_and(|host| {
            host.strip_prefix("static").and_then(|n| n.strip_suffix(".klipy.com")).is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()))
        })
    };
    let pick = |file: &Value, size: &str| -> Option<(String, u64, u64)> {
        for format in ["webp", "gif"] {
            let f = &file[size][format];
            if let Some(url) = f["url"].as_str().filter(|u| from_klipy(u)) {
                return Some((url.to_string(), f["width"].as_u64().unwrap_or(0), f["height"].as_u64().unwrap_or(0)));
            }
        }
        None
    };
    let data = &answer["data"];
    let gifs: Vec<Value> = data["data"].as_array().into_iter().flatten().filter_map(|item| {
        let file = &item["file"];
        let (url, width, height) = pick(file, "md").or_else(|| pick(file, "hd"))?;
        let preview = pick(file, "sm").map(|p| p.0).unwrap_or_else(|| url.clone());
        let id = item["id"].as_i64().map(|n| n.to_string()).or_else(|| item["id"].as_str().map(str::to_string)).or_else(|| item["slug"].as_str().map(str::to_string))?;
        Some(json!({ "id": id, "url": url, "preview": preview, "width": width, "height": height }))
    }).collect();
    // More after this page: KLIPY says so, or (when it doesn't say) the
    // page came back full.
    let asked: u64 = page.parse().unwrap_or(1);
    let more = match data["has_next"].as_bool().or_else(|| answer["has_next"].as_bool()) {
        Some(more) => more,
        None => gifs.len() >= 24,
    };
    let next = more.then(|| data["current_page"].as_u64().unwrap_or(asked) + 1);
    Ok(json!({ "gifs": gifs, "next": next }))
}

/// One listing, its seller, and whether it's this account's.
pub fn listing(dir: &Path, id: i64) -> Result<Value, String> {
    market_get(dir, &format!("/listings/{id}"), &[])
}

/// A seller's profile and what they offer.
pub fn profile(dir: &Path, id: i64) -> Result<Value, String> {
    market_get(dir, &format!("/profiles/{id}"), &[])
}

/// Profiles whose name matches `text`, with their verified wallets, for
/// paying someone by name. Public, so asked without the sign-in cookie.
/// Signed in, a public question carries the sign-in cookie, so people who
/// blocked this account are left out of the answer.
fn as_viewer(request: ureq::Request, dir: Option<&Path>) -> ureq::Request {
    match dir.and_then(|dir| load(dir).cookie) {
        Some(cookie) => request.set("Cookie", &format!("{COOKIE}={cookie}")),
        None => request,
    }
}

pub fn search(dir: Option<&Path>, text: &str) -> Result<Value, String> {
    let answer = as_viewer(agent().get(&format!("{}/api/market/profiles", base())), dir)
        .query("q", text.trim())
        .call()
        .map_err(|error| error.to_string())?;
    let body: Value = answer.into_json().map_err(|error| error.to_string())?;
    Ok(body["profiles"].clone())
}

/// Marketplace profiles for wallet addresses: name and picture for each
/// address an account has proven, keyed by address; others are left out.
/// Public; signed in, people who blocked this account are left out.
pub fn profiles(dir: Option<&Path>, addresses: &[String]) -> Result<Value, String> {
    Ok(lookup(dir, addresses)?["profiles"].clone())
}

/// The same, under "profiles", with the explorer's nicknames for the other
/// Orien addresses under "nicknames".
pub fn lookup(dir: Option<&Path>, addresses: &[String]) -> Result<Value, String> {
    // Orien addresses, lower case; Solana addresses as they are (base58).
    let addresses: Vec<String> = addresses
        .iter()
        .map(|a| a.trim())
        .filter_map(|a| match a.len() {
            64 => Some(a.to_lowercase()),
            32..=44 if orien_swap::solana::address(a).is_ok() => Some(a.to_string()),
            _ => None,
        })
        .take(100)
        .collect();
    if addresses.is_empty() {
        return Ok(json!({ "profiles": {}, "nicknames": {} }));
    }
    let answer = as_viewer(agent().post(&format!("{}/api/market/wallets/lookup", base())), dir)
        .send_json(json!({ "addresses": addresses }))
        .map_err(|error| error.to_string())?;
    answer.into_json().map_err(|error| error.to_string())
}

/// Offers this app took down because the wallet couldn't lock their ORN,
/// for the window to tell the seller: (offer, ORN units).
static WITHDRAWN: std::sync::Mutex<Vec<(i64, u64)>> = std::sync::Mutex::new(Vec::new());

/// The offers taken down since last asked.
pub fn withdrawn() -> Vec<(i64, u64)> {
    std::mem::take(&mut *WITHDRAWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
}

/// Whether locking failed because the wallet no longer holds the ORN.
fn short_of_orn(problem: Option<&String>) -> bool {
    problem.is_some_and(|p| p.to_lowercase().contains("insufficient funds"))
}

/// A taken offer whose ORN the wallet can't lock (the wallet no longer
/// holds them): the offer comes off the board at once, so the buyer (who
/// has paid nothing) isn't kept waiting, and the seller is told.
fn give_up_short(dir: &Path, offer: i64, orn: u64) -> bool {
    if call(dir, "POST", &format!("/swaps/{offer}/close"), Some(json!({ "short": true }))).is_err() {
        return false;
    }
    crate::approval::forget(dir, offer, None);
    WITHDRAWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push((offer, orn));
    true
}

pub fn withdraw(dir: &Path, offer: i64) -> Result<(), String> {
    call(dir, "POST", &format!("/swaps/{offer}/close"), Some(json!({})))?;
    crate::approval::forget(dir, offer, None);
    Ok(())
}

/// Board swaps of this account that have no swap in this app yet, as the
/// window shows them: offers on the board, and ones taken but not started.
/// Each says whether this app can run it (`here`): only the device that
/// posted or took an offer knows its Bitcoin address and wallet.
pub fn waiting(dir: &Path, mine: &Value) -> Vec<Value> {
    let saved = load(dir);
    mine.as_array()
        .into_iter()
        .flatten()
        .filter(|item| {
            let id = item["offer"]["id"].as_i64();
            !saved.links.iter().any(|link| Some(link.offer) == id && link.swap.is_some())
        })
        .filter(|item| matches!(item["offer"]["state"].as_str(), Some("open" | "held" | "swapping")))
        .map(|item| {
            let id = item["offer"]["id"].as_i64();
            let mut item = item.clone();
            // This app can run it: it posted or took it, or the offer names
            // a wallet this app has.
            let here = saved.links.iter().any(|link| Some(link.offer) == id)
                || item["wallet"].as_str().is_some_and(|address| item["payout"].is_string() && wallet_with(dir, address).is_some());
            // Another of the account's devices claimed it.
            let elsewhere = item["runner"].as_str().is_some_and(|runner| saved.device.as_deref() != Some(runner));
            item["here"] = json!(here);
            // Waiting for its wallet to be unlocked, and whether Touch ID can.
            let needs = NEEDS_UNLOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(wallet) = id.and_then(|id| needs.get(&id)) {
                item["needs_unlock"] = json!(true);
                item["unlock_wallet"] = json!(wallet.display().to_string());
                item["unlock_biometric"] = json!(crate::biometric::enabled(wallet));
            }
            item["elsewhere"] = json!(elsewhere);
            if let Some(why) = id.and_then(|id| CANT_START.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(&id).cloned()) {
                item["problem"] = json!(why);
            }
            item
        })
        .collect()
}

/// Taken offers this app would start but for a locked wallet: offer, and
/// the wallet that must be unlocked.
/// Why an offer's swap couldn't be started here, so the window can say so
/// instead of waiting in silence: offer, and the reason.
pub static CANT_START: std::sync::Mutex<std::collections::BTreeMap<i64, String>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

pub static NEEDS_UNLOCK: std::sync::Mutex<std::collections::BTreeMap<i64, PathBuf>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Whether this device can start a taken offer at once: it holds the
/// approval given when the offer was posted, or the wallet is open here
/// without a password. Only then does it claim the swap, so a device that
/// would sit waiting for a password never keeps the one that can go ahead
/// from it. When it can't, it says the wallet needs unlocking here.
/// What approves selling offer `id` (`orn` units from `wallet`): its own
/// approval or, for a part someone bought of an order, the order's, which
/// covers any part of it. The part then keeps an approval of its own, for
/// its later steps.
fn approval_for(dir: &Path, id: i64, item: &Value, orn: u64, wallet: &Path) -> Option<Option<String>> {
    if let Some(found) = crate::approval::approved(dir, id, orn, wallet) {
        return Some(found);
    }
    let parent = item["offer"]["parent"].as_i64()?;
    let found = crate::approval::approved(dir, parent, orn, wallet)?;
    crate::approval::approve(dir, id, orn, wallet, found.as_deref());
    Some(found)
}

fn ready(orien: &AppOrien, dir: &Path, id: i64, item: &Value, wallet: Option<&Path>) -> bool {
    let wallet = wallet.map(Path::to_path_buf).unwrap_or_else(|| orien.wallet_file.clone());
    let orn = item["offer"]["orn"].as_u64().unwrap_or(0);
    let password = match approval_for(dir, id, item, orn, &wallet) {
        Some(password) => password,
        None if wallet == orien.wallet_file => orien.password.clone(),
        None => None,
    };
    let ready = crate::open_signing(&wallet, password.as_deref()).is_ok();
    let mut needs = NEEDS_UNLOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if ready {
        needs.remove(&id);
    } else {
        needs.insert(id, wallet);
    }
    ready
}

/// Whether this device runs offer `id`, asking the board to make it the
/// runner if no other device is.
fn runs(dir: &Path, id: i64, device: &str) -> bool {
    call(dir, "POST", &format!("/swaps/{id}/run"), Some(json!({ "device": device })))
        .is_ok_and(|answer| answer["run"].as_bool() == Some(true))
}

/// This account's swaps on the board, as the board sees them.
pub fn mine(dir: &Path) -> Result<Value, String> {
    if load(dir).cookie.is_none() {
        return Ok(json!([]));
    }
    match call(dir, "GET", "/swaps/mine", None) {
        Ok(mine) => Ok(mine["swaps"].clone()),
        Err(Failed::SignIn) => Ok(json!([])),
        Err(failed) => Err(failed.into()),
    }
}

/// Moves this wallet's board swaps along as far as the board allows now,
/// starting swaps in `all` as their turn comes. Returns the board's list.
pub fn drive(orien: &AppOrien, dir: &Path, all: &mut Vec<Kept>) -> Result<Value, String> {
    let (network, chain) = swaps::bitcoin();
    drive_on(orien, network, &chain, dir, all)
}

/// `drive`, on a given Bitcoin network.
pub fn drive_on(
    orien: &AppOrien,
    network: orien_swap::bitcoin::Network,
    chain: &orien_swap::chain::Explorers,
    dir: &Path,
    all: &mut Vec<Kept>,
) -> Result<Value, String> {
    let mine = mine(dir)?;
    let mine = if merge_own_sales(dir, &mine) { self::mine(dir)? } else { mine };
    let device = device(dir)?;
    let mut saved = load(dir);
    for item in mine.as_array().into_iter().flatten() {
        let Some(id) = item["offer"]["id"].as_i64() else { continue };
        let state = item["offer"]["state"].as_str().unwrap_or_default();
        // A taken offer posted elsewhere (another device, or the website)
        // that names a wallet this app has: this app can run it, if it gets
        // there first.
        if state == "held"
            && !saved.links.iter().any(|link| link.offer == id)
            && let (Some(payout), Some(address)) = (item["payout"].as_str(), item["wallet"].as_str())
            && let Some(wallet) = wallet_with(dir, address)
            && let Ok(bitcoin) = bitcoin_address(payout, network)
        {
            saved.links.push(Link { offer: id, selling: true, bitcoin, coin: btc(), swap: None, finished: false, wallet: Some(wallet) });
        }
        let Some(link) = saved.links.iter_mut().find(|link| link.offer == id) else { continue };
        // SOL offers are run by `drive_sol`.
        if link.coin == "sol" {
            continue;
        }
        // The board says whether this side has reported the end already.
        if item["finished"].as_bool() == Some(true) {
            link.finished = true;
        }
        let kept = link.swap.as_ref().and_then(|swap| all.iter().position(|kept| &kept.id == swap));
        // The wallet that posted or took the offer, not necessarily the open one.
        let orien = &orien.with_wallet(link.wallet.as_deref().unwrap_or(&orien.wallet_file));
        let result = match (link.selling, kept) {
            // Seller: someone took the offer. Start the swap: it is saved
            // with its secret, then the regular steps lock the ORN.
            // Only once the board says this device runs it: the first of the
            // account's devices to ask.
            (true, None) if state == "held" && !(ready(orien, dir, id, item, link.wallet.as_deref()) && runs(dir, id, &device)) => Ok(()),
            (true, None) if state == "held" => {
                let buyer = item["taker_wallet"].as_str().unwrap_or_default();
                let (orn, sats) = (item["offer"]["orn"].as_u64().unwrap_or(0), item["offer"]["sats"].as_u64().unwrap_or(0));
                let wallet = link.wallet.clone().unwrap_or_else(|| orien.wallet_file.clone());
                // Approved when posted, for exactly this many ORN: no one
                // needs to be at the computer.
                let approved = approval_for(dir, id, item, orn, &wallet);
                let orien = &match (&orien.password, approved) {
                    (None, Some(password)) => orien.with_password(password),
                    _ => orien.with_wallet(&orien.wallet_file),
                };
                let started = swaps::sell_on(orien, network, buyer, orn, sats, &link.bitcoin).map(|mut kept| {
                    kept.board = Some(id);
                    link.swap = Some(kept.id.clone());
                    all.push(kept);
                });
                // A locked wallet waits for its owner: Touch ID, or the
                // password typed, and the next step goes on.
                let mut needs = NEEDS_UNLOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                match started {
                    Err(error) if error.starts_with("password:") => {
                        needs.insert(id, wallet);
                        Ok(())
                    }
                    other => {
                        needs.remove(&id);
                        other
                    }
                }
            }
            // Seller: the wallet no longer holds the ORN to lock. Nothing
            // is locked and nothing was paid: the offer comes down.
            (true, Some(index)) if state == "held" && item["offer_code"].is_null() && short_of_orn(all[index].problem.as_ref()) => {
                if give_up_short(dir, id, item["offer"]["orn"].as_u64().unwrap_or(0)) {
                    link.finished = true;
                    let gone = all[index].id.clone();
                    link.swap = None;
                    all.retain(|kept| kept.id != gone);
                }
                Ok(())
            }
            // Seller: the ORN are locked; pass the offer code on.
            (true, Some(index)) if state == "held" && item["offer_code"].is_null() => match all[index].offer.clone() {
                Some(code) => call(dir, "POST", &format!("/swaps/{id}/offer"), Some(json!({ "code": code, "device": device }))).map(|_| ()).map_err(String::from),
                None => Ok(()),
            },
            // Seller: the buyer replied; take it up.
            (true, Some(index)) if matches!(all[index].swap.stage, Stage::WaitingForReply) => match item["reply_code"].as_str() {
                Some(reply) => swaps::accept_on(orien, chain, &mut all[index], reply),
                None => Ok(()),
            },
            // Buyer: the seller's wallet locked the ORN; check its code and
            // reply. Paying the Bitcoin is the buyer's to do.
            (false, None) if state == "swapping" => match item["offer_code"].as_str() {
                Some(code) => swaps::buy_on(orien, network, chain, code, &link.bitcoin).map(|mut kept| {
                    kept.board = Some(id);
                    link.swap = Some(kept.id.clone());
                    all.push(kept);
                }),
                None => Ok(()),
            },
            (false, Some(index)) if state == "swapping" && item["reply_code"].is_null() => match all[index].reply.clone() {
                Some(code) => call(dir, "POST", &format!("/swaps/{id}/reply"), Some(json!({ "code": code }))).map(|_| ()).map_err(String::from),
                None => Ok(()),
            },
            _ => Ok(()),
        };
        if let Err(error) = result {
            if let Some(index) = link.swap.as_ref().and_then(|swap| all.iter().position(|kept| &kept.id == swap)) {
                all[index].problem = Some(error);
            } else {
                eprintln!("swap board offer {id}: {error}");
            }
        }
        // Either side, at the end.
        if let Some(index) = link.swap.as_ref().and_then(|swap| all.iter().position(|kept| &kept.id == swap))
            && !link.finished
            && state == "swapping"
        {
            let done = match &all[index].swap.stage {
                Stage::Done => Some(true),
                Stage::Cancelled { .. } => Some(false),
                _ => None,
            };
            if let Some(done) = done
                && call(dir, "POST", &format!("/swaps/{id}/finish"), Some(json!({ "done": done }))).is_ok()
            {
                link.finished = true;
            }
        }
        if matches!(state, "done" | "cancelled") {
            link.finished = true;
        }
    }
    // Approvals last as long as their offer: on the board, or its swap not
    // yet finished.
    let mut live: Vec<i64> = mine
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| matches!(item["offer"]["state"].as_str(), Some("open" | "held" | "swapping")))
        .filter_map(|item| item["offer"]["id"].as_i64())
        .collect();
    live.extend(all.iter().filter(|kept| !kept.swap.finished()).filter_map(|kept| kept.board));
    live.extend(crate::solswaps::load(dir).iter().filter(|kept| !kept.swap.finished()).filter_map(|kept| kept.board));
    live.extend(crate::orders::load(dir).iter().filter(|kept| !kept.finished()).filter_map(|kept| kept.approval_key()));
    crate::approval::keep_only(dir, &live);
    swaps::save(dir, all)?;
    save(dir, &saved)?;
    Ok(mine)
}

/// The wallet's own Solana fee key, which pays the small Solana fees of its
/// SOL sales and funded-order cancels: opened with the password, or Touch ID a moment ago.
pub(crate) fn fee_secret(wallet: &Path, password: Option<&str>) -> Result<[u8; 32], String> {
    match crate::open_signing(wallet, password)? {
        orien_net::unlock::Signing::Here(wallet) => Ok(wallet.solana_secret()),
        _ => Err("password: needed".into()),
    }
}

/// Registers a finalized funded Solana buy order on the Market server.
/// Secret S is sent over TLS so the server can auto-settle after verifying
/// the seller's ORN lock on Orien; it is never returned or logged.
pub fn register_funded_order(dir: &Path, order_pubkey: &str, secret_hex: &str) -> Result<i64, String> {
    let answer = call(dir, "POST", "/orders", Some(json!({ "order_pubkey": order_pubkey, "secret": secret_hex })))?;
    answer["order"]["id"].as_i64().ok_or_else(|| "The Market did not return the order ID.".into())
}

/// Lists this account's funded buy orders (buyer or seller) from the Market.
#[allow(dead_code)]
pub fn my_funded_orders(dir: &Path) -> Result<Value, String> {
    if load(dir).cookie.is_none() {
        return Ok(json!([]));
    }
    match call(dir, "GET", "/orders/mine", None) {
        Ok(answer) => Ok(answer["orders"].clone()),
        Err(Failed::SignIn) => Ok(json!([])),
        Err(failed) => Err(failed.into()),
    }
}

/// Asks the Market relayer to submit `Fill` on Solana (when `min_bond == 0`)
/// so sellers with 0 SOL can reserve a funded buy order before locking ORN.
pub fn reserve_funded_order(dir: &Path, id: i64, seller_sol: &str, wallet: &str) -> Result<Option<String>, String> {
    let answer = call(
        dir,
        "POST",
        &format!("/orders/{id}/reserve"),
        Some(json!({ "seller_sol": seller_sol, "wallet": wallet })),
    )?;
    Ok(answer["sig"].as_str().map(str::to_string))
}

/// Reports the seller's proven Orien ORN lock for funded buy order `id`,
/// triggering automatic ~1-minute settlement on both chains.
pub fn report_funded_fill(dir: &Path, id: i64, lock_from: &str, lock_seq: u64) -> Result<Value, String> {
    let answer = call(
        dir,
        "POST",
        &format!("/orders/{id}/fill"),
        Some(json!({ "lock_from": lock_from, "lock_seq": lock_seq })),
    )?;
    Ok(answer["order"].clone())
}

/// Registers a part-filling buy order on the Market with its 64 secrets
/// (over TLS; the Market never shows them), returning its number there.
pub fn register_book_order(dir: &Path, order_pubkey: &str, secrets: &[String]) -> Result<i64, String> {
    let answer = call(dir, "POST", "/books", Some(json!({ "order_pubkey": order_pubkey, "secrets": secrets })))?;
    answer["order"]["id"].as_i64().ok_or_else(|| "The Market did not return the order ID.".into())
}

/// This account's part-filling orders (as buyer) and parts (as seller).
pub fn my_book_orders(dir: &Path) -> Result<Value, String> {
    Ok(call(dir, "GET", "/books/mine", None)?)
}

/// Asks the Market to reserve `orn` of book order `id` for this seller on
/// Solana, paid to `seller_sol`. Returns the part (its hash and lamports).
pub fn reserve_book_part(dir: &Path, id: i64, seller_sol: &str, wallet: &str, orn: u64) -> Result<Value, String> {
    let answer = call(dir, "POST", &format!("/books/{id}/reserve"), Some(json!({ "seller_sol": seller_sol, "wallet": wallet, "orn": orn })))?;
    Ok(answer["part"].clone())
}

/// Reports the seller's ORN lock for part `part`: the Market settles it.
pub fn report_book_fill(dir: &Path, part: i64, lock_from: &str, lock_seq: u64) -> Result<Value, String> {
    let answer = call(dir, "POST", &format!("/books/parts/{part}/fill"), Some(json!({ "lock_from": lock_from, "lock_seq": lock_seq })))?;
    Ok(answer["part"].clone())
}

/// Syncs a funded buy order's on-chain state with the Market server.
pub fn sync_funded_order(dir: &Path, id: i64) -> Result<Value, String> {
    let answer = call(dir, "POST", &format!("/orders/{id}/sync"), None)?;
    Ok(answer["order"].clone())
}

/// Moves this account's SOL board swaps along, as `drive` does for Bitcoin
/// ones, with `mine`, the board's list from `drive`.
pub fn drive_sol(orien: &AppOrien, dir: &Path, mine: &Value, sol: &mut Vec<crate::solswaps::Kept>) -> Result<(), String> {
    use crate::solswaps;
    use orien_swap::sol::SolStage;
    let device = device(dir)?;
    let cluster = solswaps::cluster();
    let mut saved = load(dir);
    for item in mine.as_array().into_iter().flatten() {
        if item["offer"]["coin"].as_str() != Some("sol") {
            continue;
        }
        let Some(id) = item["offer"]["id"].as_i64() else { continue };
        let state = item["offer"]["state"].as_str().unwrap_or_default();
        // Posted elsewhere, naming a wallet this app has: this app can run it.
        if state == "held"
            && !saved.links.iter().any(|link| link.offer == id)
            && let (Some(payout), Some(address)) = (item["payout"].as_str(), item["wallet"].as_str())
            && let Some(wallet) = wallet_with(dir, address)
            && orien_swap::solana::address(payout).is_ok()
        {
            saved.links.push(Link { offer: id, selling: true, bitcoin: payout.into(), coin: "sol".into(), swap: None, finished: false, wallet: Some(wallet) });
        }
        let Some(link) = saved.links.iter_mut().find(|link| link.offer == id) else { continue };
        if item["finished"].as_bool() == Some(true) {
            link.finished = true;
        }
        let mut kept = link.swap.as_ref().and_then(|swap| sol.iter().position(|kept| &kept.id == swap));
        // Seller: the buyer this swap was started for is gone (their take
        // lapsed and the order went back on the book).
        if link.selling
            && let Some(index) = kept
            && matches!(sol[index].swap.stage, SolStage::Preparing | SolStage::WaitingForReply)
            && item["offer_code"].is_null()
        {
            let taker = item["taker_wallet"].as_str().unwrap_or_default();
            let same_buyer = sol[index].swap.buyer.to_string() == taker;
            if state == "open" && sol[index].swap.lock.is_none() {
                // Nothing was locked: forgotten, so it never locks for nobody.
                let gone = sol[index].id.clone();
                sol.retain(|kept| kept.id != gone);
                link.swap = None;
                kept = None;
            } else if state == "held" && !same_buyer {
                // ORN locked for the earlier buyer come back when that lock
                // ends; this buyer gets a swap of their own.
                sol[index].swap.stage = SolStage::Cancelled { why: "the buyer didn't go on; your ORN come back when the lock ends".into() };
                link.swap = None;
                kept = None;
            }
        }
        let wallet = link.wallet.clone().unwrap_or_else(|| orien.wallet_file.clone());
        let orn = item["offer"]["orn"].as_u64().unwrap_or(0);
        let result = match (link.selling, kept) {
            (true, None) if state == "held" && !(ready(orien, dir, id, item, Some(&wallet)) && runs(dir, id, &device)) => Ok(()),
            // Seller: someone took the offer. Start the swap, approved when
            // posted; the steps then lock the ORN.
            (true, None) if state == "held" => {
                let lamports = item["offer"]["lamports"].as_u64().unwrap_or(0);
                let buyer = item["taker_wallet"].as_str().unwrap_or_default();
                let password = orien.password.clone().or_else(|| approval_for(dir, id, item, orn, &wallet).flatten());
                let orien = orien.with_wallet(&wallet).with_password(password.clone());
                let started = fee_secret(&wallet, password.as_deref()).and_then(|fee| {
                    solswaps::sell(&orien, cluster, buyer, orn, lamports, &link.bitcoin, &fee).map(|mut kept| {
                        kept.board = Some(id);
                        link.swap = Some(kept.id.clone());
                        sol.push(kept);
                    })
                });
                let mut needs = NEEDS_UNLOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                match started {
                    Err(error) if error.starts_with("password:") => {
                        needs.insert(id, wallet);
                        Ok(())
                    }
                    other => {
                        needs.remove(&id);
                        other
                    }
                }
            }
            // Seller: the wallet no longer holds the ORN to lock. Nothing
            // is locked and nothing was paid: the offer comes down.
            (true, Some(index)) if state == "held" && item["offer_code"].is_null() && short_of_orn(sol[index].problem.as_ref()) => {
                if give_up_short(dir, id, orn) {
                    link.finished = true;
                    let gone = sol[index].id.clone();
                    link.swap = None;
                    sol.retain(|kept| kept.id != gone);
                }
                Ok(())
            }
            // Seller: the ORN are locked; pass the offer code on.
            (true, Some(index)) if state == "held" && item["offer_code"].is_null() => match sol[index].offer.clone() {
                Some(code) => call(dir, "POST", &format!("/swaps/{id}/offer"), Some(json!({ "code": code, "device": device }))).map(|_| ()).map_err(String::from),
                None => Ok(()),
            },
            // Seller: the buyer's wallet replied; take it up.
            (true, Some(index)) if sol[index].swap.stage == SolStage::WaitingForReply => match item["reply_code"].as_str() {
                Some(reply) => solswaps::accept(&mut sol[index], reply),
                None => Ok(()),
            },
            // Buyer: the seller's ORN are locked; check them and reply at
            // once. Paying is the buyer's to do, from their own wallet.
            (false, None) if state == "swapping" => match item["offer_code"].as_str() {
                Some(code) => solswaps::buy(&orien.with_wallet(&wallet), cluster, code, &link.bitcoin).and_then(|mut kept| {
                    // The seller's code asks for the price that was taken.
                    if !as_shown((orn, item["offer"]["lamports"].as_u64().unwrap_or(0)), (kept.swap.orn, kept.swap.lamports)) {
                        return Err(PRICE_CHANGED.into());
                    }
                    kept.board = Some(id);
                    link.swap = Some(kept.id.clone());
                    sol.push(kept);
                    Ok(())
                }),
                None => Ok(()),
            },
            (false, Some(index)) if state == "swapping" && item["reply_code"].is_null() => match sol[index].reply.clone() {
                Some(code) => call(dir, "POST", &format!("/swaps/{id}/reply"), Some(json!({ "code": code }))).map(|_| ()).map_err(String::from),
                None => Ok(()),
            },
            _ => Ok(()),
        };
        let mut cant = CANT_START.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match result {
            Err(error) => match link.swap.as_ref().and_then(|swap| sol.iter().position(|kept| &kept.id == swap)) {
                Some(index) => sol[index].problem = Some(error),
                None => {
                    eprintln!("swap board SOL offer {id}: {error}");
                    cant.insert(id, error);
                }
            },
            Ok(()) => {
                cant.remove(&id);
            }
        }
        drop(cant);
        // Either side, at the end.
        if let Some(index) = link.swap.as_ref().and_then(|swap| sol.iter().position(|kept| &kept.id == swap))
            && !link.finished
            && state == "swapping"
        {
            let done = match &sol[index].swap.stage {
                SolStage::Done => Some(true),
                SolStage::Cancelled { .. } => Some(false),
                _ => None,
            };
            if let Some(done) = done
                && call(dir, "POST", &format!("/swaps/{id}/finish"), Some(json!({ "done": done }))).is_ok()
            {
                link.finished = true;
            }
        }
        if matches!(state, "done" | "cancelled") {
            link.finished = true;
        }
    }
    solswaps::save(dir, sol)?;
    save(dir, &saved)
}

#[cfg(any(target_os = "ios", target_os = "android"))]
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NexusRequest {
    Nexus { markets: bool, cities: Vec<String>, directory: bool, news: bool },
    NexusBoard { viewer: i64 },
    NexusSave { viewer: i64, revision: u32, board: Value },
    NexusYoutube { channel: String },
    NexusRead { source: crate::nexus_tools::Source },
    Trades,
}

// Only board sync uses an account. Pin both the identity check and the update
// to the same session even if the user signs out during a refresh.
#[cfg(any(target_os = "ios", target_os = "android"))]
pub fn nexus(dir: &Path, request: NexusRequest) -> Result<Value, String> {
    use NexusRequest::*;
    let client = agent();
    let root = format!("{}/api/market", base());
    let decode = |reply: Result<ureq::Response, ureq::Error>| -> Result<Value, String> {
        reply.map_err(|_| "Nexus unavailable")?.into_json().map_err(|_| "Invalid Nexus data".into())
    };
    let (viewer, update) = match request {
        Nexus { markets, cities, directory, news } => {
            if cities.len() > 2 || cities.iter().any(|s| s.len() > 64) { return Err("invalid".into()); }
            let mut req = client.get(&format!("{root}/nexus?markets={markets}&directory={directory}&news={news}"));
            for (key, city) in ["first", "second"].into_iter().zip(cities) {
                req = req.query(key, &city);
            }
            return decode(req.call());
        }
        Trades => return decode(client.get(&format!("{root}/swaps/history")).call()),
        NexusRead { source } => return source.read().map_err(String::from),
        NexusYoutube { channel } => return crate::youtube::uploads(&channel).map_err(String::from),
        NexusBoard { viewer } => (viewer, None),
        NexusSave { viewer, revision, board } => (viewer, Some(json!({"revision":revision,"board":board}))),
    };
    let cookie = load(dir).cookie.ok_or("signed-out")?;
    let auth = format!("{COOKIE}={cookie}");
    let current = || load(dir).cookie.as_ref() == Some(&cookie);
    let me = decode(client.get(&format!("{root}/me")).set("Cookie", &auth).call())?;
    if me["account"]["id"].as_i64() != Some(viewer) || !current() { return Err("account-changed".into()); }
    let path = format!("{root}/me/nexus?layout=2");
    let result = match update {
        Some(body) => decode(client.post(&path).set("Cookie", &auth).send_json(body)),
        None => decode(client.get(&path).set("Cookie", &auth).call()),
    };
    if !current() { return Err("account-changed".into()); }
    result
}

#[cfg(test)]
mod tests {
    use super::{apps_route, as_shown, board_route, market_call, session_route};

    #[test]
    fn a_buy_is_only_what_was_shown_for_it() {
        assert!(as_shown((500, 20_000_000), (500, 20_000_000)));
        assert!(as_shown((500, 20_000_000), (500, 20_000_001)), "rounded");
        assert!(as_shown((500, 20_000_000), (500, 19_000_000)), "cheaper");
        assert!(!as_shown((500, 20_000_000), (500, 40_000_000)));
        assert!(!as_shown((500, 20_000_000), (400, 16_000_000)), "other ORN");
        assert!(!as_shown((500, 20_000_000), (500, u64::MAX)), "no price said");
    }

    // The phone app asks for nesting and the Carnival Arena through `market_call`.
    // Each route is one method and one exact path; nothing near it gets through.
    #[test]
    fn nesting_and_arena_routes_are_spelled_out() {
        for (method, path) in [
            ("GET", "/pets/nest"), ("POST", "/pets/nest"), ("POST", "/pets/nest/partner"), ("POST", "/pets/nest/request"),
            ("POST", "/pets/nest/setting"), ("POST", "/pets/nest/requests/12/accept"), ("POST", "/pets/nest/requests/12/decline"),
            ("POST", "/pets/nest/requests/12/cancel"), ("POST", "/pets/eggs/7/hatch"), ("POST", "/pets/house"),
            ("GET", "/battle/arena"), ("POST", "/battle/arena/defence"), ("POST", "/battle/arena/fight"),
            // What the pages read beside their own routes: your Oriens, and the adventure's map.
            ("GET", "/pets/me?tz=-480&open=false&lang=en"), ("GET", "/battle/adventure?tz=-480"),
        ] {
            assert!(session_route(method, path), "{method} {path}");
        }
        for (method, path) in [
            ("GET", "/pets/nest/partner"), ("GET", "/pets/nest?x=1"), ("POST", "/pets/nest/"), ("POST", "/pets/nest/partner/3"),
            ("POST", "/pets/nest/partner?name=a"), ("PUT", "/pets/nest"), ("GET", "/pets/house"),
            ("POST", "/pets/nest/requests/12"), ("POST", "/pets/nest/requests/12/accept/"), ("POST", "/pets/nest/requests//accept"),
            ("POST", "/pets/nest/requests/1a/accept"), ("POST", "/pets/nest/requests/12/delete"), ("GET", "/pets/nest/requests/12/cancel"),
            ("POST", "/pets/nest/requests/../setting"),
            ("POST", "/pets/eggs/7"), ("POST", "/pets/eggs/7/hatch/x"), ("POST", "/pets/eggs/-7/hatch"), ("GET", "/pets/eggs/7/hatch"),
            ("POST", "/battle/arena"), ("GET", "/battle/arena/fight"), ("GET", "/battle/arena?season=1"),
            ("POST", "/battle/arena/fight/2"), ("DELETE", "/battle/arena/defence"),
        ] {
            assert!(!session_route(method, path), "{method} {path}");
        }
    }

    #[test]
    fn only_discover_and_its_words_are_read() {
        assert!(apps_route("GET", "/apps") && apps_route("POST", "/app-translations"));
        let nowhere = std::env::temp_dir().join("orien-apps-route-test");
        for (method, path) in [
            ("POST", "/apps"), ("GET", "/apps/"), ("GET", "/apps?x=1"), ("GET", "/app-translations"), ("POST", "/apps/demo/payments"),
            ("POST", "/me/apps/demo/rays"), ("PUT", "/me/apps/demo/scores"), ("POST", "/apps/submissions"), ("GET", "/apps/../wallet"),
        ] {
            assert_eq!(market_call(&nowhere, method, path, None), Err("not a Market call".into()), "{method} {path}");
        }
    }

    // Cards for shared Exchange offers read the open offers. Taking, posting or
    // closing one stays out of reach of the phone's pages.
    #[test]
    fn only_the_list_of_open_offers_is_read() {
        assert!(board_route("GET", "/swaps?coins=sol&sides=sell,buy"));
        let nowhere = std::env::temp_dir().join("orien-board-route-test");
        for (method, path) in [
            ("POST", "/swaps?coins=sol&sides=sell,buy"), ("DELETE", "/swaps?coins=sol&sides=sell,buy"), ("GET", "/swaps"), ("POST", "/swaps"),
            ("GET", "/swaps?coins=btc"), ("GET", "/swaps?coins=sol&sides=sell,buy&x=1"), ("GET", "/swaps/mine"), ("POST", "/swaps/12/take"),
            ("POST", "/swaps/12/close"), ("GET", "/swaps/../wallet"),
        ] {
            assert!(!board_route(method, path), "{method} {path}");
            assert_eq!(market_call(&nowhere, method, path, None), Err("not a Market call".into()), "{method} {path}");
        }
    }
}
