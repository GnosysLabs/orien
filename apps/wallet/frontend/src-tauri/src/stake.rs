//! Wallet 2.0 staking behind validators. The rules and the JSON shapes are
//! the shared `staking.rs` of 1.x; this file only adds the 2.0 session,
//! approval and wallet-file guards that payments use.
//!
//! Nothing here signs without `Client::before_delegating` having accepted the
//! order first (through `staking::check`), because an order the validators
//! refuse holds the account up: its one-time key cannot sign another.
use crate::{
    activity, check_session,
    messages::Network,
    payments,
    profile::{GENESIS, Profile},
    send, staking,
};
use orien_net::unlock::Signing;
#[cfg(not(target_os = "macos"))]
use orien_net::keys::{OpenError, Wallet};
#[cfg(not(target_os = "macos"))]
use crate::{authenticate, biometric};
use serde::Serialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, io::Read};
use tauri::AppHandle;

type Result<T> = std::result::Result<T, String>;

fn blocking<T: Send + 'static>(
    app: &AppHandle,
    generation: u64,
    owner: &str,
    work: impl FnOnce(Profile) -> Result<T> + Send + 'static,
) -> impl Future<Output = Result<T>> {
    let (task, owner) = (app.clone(), owner.to_owned());
    let after = app.clone();
    async move {
        let result = tauri::async_runtime::spawn_blocking(move || {
            let profile = payments::current(&task, generation, &owner)?;
            work(profile)
        })
        .await
        .map_err(|_| "unavailable".to_string())?;
        check_session(after, generation)?;
        result
    }
}

/// What this wallet has behind validators, and the validators the network
/// lists. Read only.
#[tauri::command]
pub async fn staking_now(app: AppHandle, generation: u64, owner: String) -> Result<staking::Staking> {
    blocking(&app, generation, &owner, |profile| {
        let client = profile.client();
        client.follow();
        staking::now(&client, &profile.address, GENESIS)
    })
    .await
}

/// What each of these wallets has staked and earned, null for one that
/// couldn't be read: for the owner's total over every wallet, those linked
/// to their profile from other devices too. Public records, read only.
#[tauri::command]
pub async fn staking_positions(
    app: AppHandle,
    generation: u64,
    owner: String,
    addresses: Vec<String>,
) -> Result<BTreeMap<String, Option<staking::Held>>> {
    blocking(&app, generation, &owner, move |profile| {
        staking::positions_of(&profile.client(), addresses, GENESIS)
    })
    .await
}

/// The validators as Orien Network lists them: who runs each, and the
/// checks each must pass before the app offers it. Public.
#[tauri::command]
pub async fn staking_validators(app: AppHandle, generation: u64) -> Result<Value> {
    check_session(app.clone(), generation)?;
    let task = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        Network::new(&task)?.get("validators").map_err(|code| match code {
            "unavailable" => "Orien Network can't list the validators right now. Try again in a moment.".to_string(),
            other => other.to_string(),
        })
    })
    .await
    .map_err(|_| "unavailable".to_string())?;
    check_session(app, generation)?;
    result
}

/// Whether validators would take the order, before anything is signed: the
/// fee, and anything the owner should know first.
#[tauri::command]
pub async fn staking_check(
    app: AppHandle,
    generation: u64,
    owner: String,
    action: String,
    validator: Option<String>,
    amount: Option<String>,
    percent: Option<String>,
) -> Result<staking::Checked> {
    blocking(&app, generation, &owner, move |profile| {
        let asked = staking::asked(&action, &profile.address, validator.as_deref(), amount.as_deref(), percent.as_deref())?;
        let client = profile.client();
        let status = client.account(&profile.address, profile.next());
        staking::check(&client, &profile.address, &asked, status.spendable, GENESIS)
    })
    .await
}

#[derive(Serialize)]
pub struct Staked {
    #[serde(flatten)]
    sent: send::Sent,
    /// `{wallet}/{order number}`, as Activity names the order.
    reference: String,
    warning: Option<&'static str>,
}

fn describe(action: &str, validator: &Option<String>, amount: &Option<String>, percent: &Option<String>) -> String {
    let who = validator.as_deref().unwrap_or_default();
    match action {
        "add" => format!("add {} ORN to the stake of this wallet's validator", amount.as_deref().unwrap_or_default()),
        "stake" => format!("stake {} ORN behind {who}", amount.as_deref().unwrap_or_default()),
        "unstake" => format!("ask {} ORN back from behind {who}", amount.as_deref().unwrap_or_default()),
        _ => format!("set the commission to {}%", percent.as_deref().unwrap_or_default()),
    }
}

fn record(profile: &Profile, owner: &str, sent: &send::Sent, reference: &str) -> bool {
    if payments::available(&profile.file).is_err()
        || payments::verify_file::<BTreeMap<String, activity::Account>>(&profile.root.join("activity.json")).is_err()
    {
        return false;
    }
    let present = || activity::list(&profile.root, owner).iter().any(|e| e.order.as_deref() == Some(reference));
    if present() {
        return true;
    }
    // Only coins staked leave the balance; the rest paid just the fee.
    let left = match sent.note {
        Some("unstake" | "commission") => 0,
        _ => sent.amount,
    };
    activity::sent_as(&profile.root, owner, left, sent.fee, &sent.to, Some(sent.seq), sent.note);
    present()
}

#[allow(clippy::too_many_arguments)]
fn submit(
    task: AppHandle,
    generation: u64,
    owner: String,
    action: String,
    validator: Option<String>,
    amount: Option<String>,
    percent: Option<String>,
    password: Option<String>,
) -> Result<Staked> {
    let profile = payments::current(&task, generation, &owner)?;
    if cfg!(feature = "live") {
        return Err("Open the bundled Mac app to approve staking changes.".into());
    }
    let _writer = payments::writer(&profile)?;
    let asked = staking::asked(&action, &profile.address, validator.as_deref(), amount.as_deref(), percent.as_deref())?;
    asked.sendable()?;
    let prompt = format!("{} from {owner}", describe(&action, &validator, &amount, &percent));
    #[cfg(not(target_os = "macos"))]
    authenticate(&prompt).map_err(|_| "Staking approval cancelled.".to_string())?;
    check_session(task.clone(), generation)?;
    let modified = || {
        fs::metadata(&profile.file)
            .and_then(|m| m.modified())
            .map_err(|_| "The wallet changed. Check Activity and try again.".to_string())
    };
    let opened = modified()?;

    // Never reuse the app unlock or an earlier order's authentication.
    #[cfg(target_os = "macos")]
    let wallet = {
        drop(password);
        payments::open_wallet(&task, generation, &profile, &prompt)?
    };
    #[cfg(not(target_os = "macos"))]
    let wallet = {
        let typed = password.filter(|p| !p.is_empty());
        let saved = if typed.is_none() && biometric::enabled(&profile.file) {
            biometric::kept_password(&profile.file)
        } else {
            None
        };
        let wallet = Wallet::open(&profile.file, typed.as_deref().or(saved.as_deref())).map_err(|e| {
            match e.downcast_ref::<OpenError>() {
                Some(OpenError::NeedsPassword) => "password: needed",
                Some(OpenError::WrongPassword) => "password: wrong",
                None => "Could not open the selected wallet.",
            }
            .to_string()
        })?;
        drop(saved);
        payments::verify_addresses(&profile, &wallet);
        wallet
    };
    if wallet.address() != profile.address {
        return Err("The wallet changed. Check Activity and try again.".into());
    }
    let mut signing = Signing::Here(wallet);
    let client = profile.client();
    let kind = asked.order(&client, &profile.address)?;
    let sent = send::send_order_checked(
        &client,
        &mut signing,
        profile.genesis.fee,
        kind,
        asked.to,
        asked.amount,
        None,
        |status, unfinished| {
            // A signed order still waiting is finished as it is: nothing new
            // is signed then. Anything new is checked with the validators
            // (`Client::before_delegating`, inside `staking::check`) and
            // the balance first, so a refused order never spends the key.
            if unfinished.is_empty() {
                staking::check(&client, &profile.address, &asked, status.spendable, GENESIS)?;
            }
            if payments::current(&task, generation, &owner)?.file != profile.file || opened != modified()? {
                return Err("The wallet changed. Check Activity and try again.".into());
            }
            payments::available(&profile.file)?;
            check_session(task.clone(), generation)?;
            Ok(())
        },
    )
    .map_err(|error| {
        if error.contains(profile.file.to_string_lossy().as_ref()) {
            "Could not update the wallet. Check Activity before ordering again.".into()
        } else if signing.pending().is_some() && error.contains("Press Send again") {
            "A signed order is still waiting. Refresh and check Activity before ordering again.".to_string()
        } else {
            error
        }
    })?;
    let reference = format!("{owner}/{}", sent.seq);
    let warning = (!record(&profile, &owner, &sent, &reference)).then_some("Order final. Refresh to load the network record.");
    Ok(Staked { sent, reference, warning })
}

/// Stakes behind a validator, asks coins back from behind one, or sets this
/// wallet's validator's commission, and waits until the order is final.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn staking_send(
    app: AppHandle,
    generation: u64,
    owner: String,
    action: String,
    validator: Option<String>,
    amount: Option<String>,
    percent: Option<String>,
    password: Option<String>,
) -> Result<Staked> {
    let task = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        submit(task, generation, owner, action, validator, amount, percent, password)
    })
    .await
    .map_err(|_| "Result unknown. Check Activity before ordering again.".to_string())?;
    check_session(app, generation)?;
    result
}

// ---- Your validator page: name, words, website and picture ----

fn account(owner: &str) -> Result<()> {
    if owner.len() == 64 && owner.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err("That is not a validator's address.".into())
    }
}

/// Orien Network's own words for why it refused, where it gave any.
fn market(result: std::result::Result<ureq::Response, ureq::Error>) -> Result<Value> {
    match result {
        Ok(response) => serde_json::from_reader(response.into_reader().take(1024 * 1024))
            .map_err(|_| "Orien Network sent an answer this app can't read.".to_string()),
        Err(ureq::Error::Status(401, _)) => Err("signed-out".into()),
        Err(ureq::Error::Status(_, response)) => {
            let said = serde_json::from_reader::<_, Value>(response.into_reader().take(4096)).unwrap_or_default();
            Err(said["error"].as_str().map_or_else(|| "Orien Network refused that.".to_string(), str::to_owned))
        }
        Err(_) => Err("Orien Network can't be reached. Check your internet connection.".into()),
    }
}

async fn page<T: Send + 'static>(
    app: AppHandle,
    generation: u64,
    owner: String,
    call: impl FnOnce(&Network, &str) -> Result<T> + Send + 'static,
) -> Result<T> {
    account(&owner)?;
    check_session(app.clone(), generation)?;
    let task = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        // Only the wallet shown here may edit its own validator's page.
        payments::current(&task, generation, &owner)?;
        let network = Network::new(&task)?;
        if !network.signed_in() {
            return Err("signed-out".to_string());
        }
        call(&network, &owner.to_ascii_lowercase())
    })
    .await
    .map_err(|_| "unavailable".to_string())?;
    check_session(app, generation)?;
    result
}

/// What Orien Network holds on this wallet's validator: whether the wallet is
/// linked to the signed-in profile (`verified`) and its `page`.
#[tauri::command]
pub async fn validator_page_read(app: AppHandle, generation: u64, owner: String) -> Result<Value> {
    page(app, generation, owner, |network, account| {
        market(network.request("GET", &format!("me/validators/{account}")).call())
    })
    .await
}

/// Saves the validator's name, words and website. Answers the saved `page`.
#[tauri::command]
pub async fn validator_page_save(
    app: AppHandle,
    generation: u64,
    owner: String,
    name: String,
    bio: String,
    website: String,
) -> Result<Value> {
    if name.chars().count() > 64 || bio.chars().count() > 1000 || website.len() > 300 {
        return Err("That is too long.".into());
    }
    page(app, generation, owner, move |network, account| {
        market(
            network
                .request("PUT", &format!("me/validators/{account}"))
                .send_json(json!({"name": name, "bio": bio, "website": website})),
        )
    })
    .await
}

/// Uploads the selected image to the validator page, separate from the operator profile.
#[tauri::command]
pub async fn validator_picture_upload(app: AppHandle, generation: u64, owner: String, data: String) -> Result<Value> {
    page(app, generation, owner, move |network, account| {
        let bytes = crate::community::image_bytes(&data)?;
        market(network.request("POST", &format!("me/validators/{account}/picture")).send_bytes(&bytes))
    })
    .await
}

/// Takes the validator's own picture away. Answers the saved `page`.
#[tauri::command]
pub async fn validator_picture_remove(app: AppHandle, generation: u64, owner: String) -> Result<Value> {
    page(app, generation, owner, |network, account| {
        market(network.request("DELETE", &format!("me/validators/{account}/picture")).call())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_validator_page_belongs_to_one_address() {
        assert!(account(&"ab".repeat(32)).is_ok());
        assert!(account("../me").is_err());
        assert!(account(&"zz".repeat(32)).is_err());
    }

    #[test]
    fn the_approval_prompt_says_what_is_signed() {
        let who = Some("cd".repeat(32));
        assert!(describe("stake", &who, &Some("25".into()), &None).starts_with("stake 25 ORN behind cd"));
        assert!(describe("unstake", &who, &Some("5".into()), &None).contains("5 ORN back"));
        assert!(describe("add", &None, &Some("500".into()), &None).starts_with("add 500 ORN to the stake"));
        assert_eq!(describe("commission", &None, &None, &Some("7.5".into())), "set the commission to 7.5%");
    }
}
