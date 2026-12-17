//! The webview selects registered wallets by public address. Recovery material
//! and wallet passwords are typed or shown only in the wallet's own prompt
//! (prompt.rs), never sent back to the webview after that.
pub(crate) mod names;
pub mod receive;
pub mod setup;
mod verification;

use crate::{
    authenticate, biometric, check_session, contacts, device,
    payment_auth::{self, Remember},
    payments,
    profile::Profile,
};
use orien_net::{
    keys::{Wallet, random_seed},
    phrase,
};
use orien_swap::solana;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};
use tauri::AppHandle;
use zeroize::Zeroizing;

// Keep boolean requests from older frontends. New restores carry the account
// inside the existing argument so an older native host cannot ignore it.
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Restore {
    Legacy(bool),
    Account { account: std::num::NonZeroU32 },
}

impl Restore {
    fn number(&self) -> Option<u32> {
        match self {
            Self::Legacy(false) => None,
            Self::Legacy(true) => Some(1),
            Self::Account { account } => Some(account.get()),
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Add {
        name: String,
        restore: Restore,
    },
    Rename {
        address: String,
        name: String,
    },
    Icon {
        address: String,
        emoji: String,
    },
    Forget {
        address: String,
    },
    /// Shows the wallet's 24 recovery words in the in-app prompt, after the
    /// same system approval that forgetting a wallet needs.
    Recovery {
        address: String,
    },
    List,
    OrnApprovalStatus,
    // An old ORN-only request must never grant broader signing permission.
    #[cfg_attr(target_os = "macos", serde(rename = "touch_id_approval"))]
    #[cfg_attr(not(target_os = "macos"), serde(rename = "orn_approval"))]
    SigningApproval {
        enabled: bool,
    },
    Quote {
        address: String,
        account: i64,
    },
    Confirm {
        address: String,
        account: i64,
        challenge: orien_swap::profile::Challenge,
    },
    Unlink {
        address: String,
        account: i64,
    },
}

#[tauri::command]
pub async fn wallet_request(
    app: AppHandle,
    generation: u64,
    owner: Option<String>,
    request: Request,
) -> Result<Value, String> {
    check_session(app.clone(), generation)?;
    let changed = matches!(
        request,
        Request::Add { .. } | Request::Forget { .. } | Request::Unlink { .. }
    );
    let edited = match &request {
        Request::Rename { address, .. } | Request::Confirm { address, .. } => Some(address.clone()),
        _ => None,
    };
    let task = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        run(&task, generation, owner.as_deref(), request)
    })
    .await
    .map_err(|_| "Refresh to check the wallet status.")?;
    check_session(app.clone(), generation)?;
    if result.is_ok() && (changed || edited.is_some()) {
        names::schedule(&app, generation, true, edited);
    }
    result
}

pub(crate) fn encrypted(path: &Path) -> crate::Result<bool> {
    #[derive(Deserialize)]
    struct Header {
        sealed: Option<serde::de::IgnoredAny>,
    }
    let header: Header = fs::File::open(path)
        .ok()
        .and_then(|file| serde_json::from_reader(file).ok())
        .ok_or("storage")?;
    Ok(header.sealed.is_some())
}

fn run(
    app: &AppHandle,
    generation: u64,
    owner: Option<&str>,
    request: Request,
) -> Result<Value, String> {
    if let Request::Add { name, restore } = request {
        return add(app, generation, owner, valid_name(&name)?, restore);
    }
    let profile = payments::current(app, generation, owner.ok_or("missing")?)?;
    if let Request::OrnApprovalStatus = request {
        if !payments::CAN_SEND_ORN {
            return Ok(Value::Null);
        }
        let owner = profile.address.to_string();
        crate::session(app).check_payment(generation, &owner)?;
        if !encrypted(&profile.file)? {
            return Ok(Value::Null);
        }
        #[cfg(target_os = "macos")]
        let enabled = payment_auth::touch_id::enabled(&owner, &profile.file)?;
        #[cfg(not(target_os = "macos"))]
        let enabled = payment_auth::remembered(app, &owner, &profile.file)?;
        let state = crate::session(app);
        state.check_payment(generation, &owner)?;
        #[cfg(windows)]
        let temporary = !enabled && state.payment_unlock.remembers(&owner, &profile.file);
        #[cfg(not(windows))]
        let temporary = false;
        return Ok(json!({ "windows": cfg!(windows), "enabled": enabled, "temporary": temporary, "touchId": cfg!(target_os = "macos") }));
    }
    if let Request::SigningApproval { enabled } = request {
        payments::manage_approval(app, generation, &profile, enabled)?;
        return Ok(Value::Null);
    }
    if let Request::Recovery { address } = &request {
        let target = payments::current(app, generation, address)?;
        payments::available(&target.file)?;
        let prompt = format!("show the recovery words of {address}");
        #[cfg(target_os = "macos")]
        let wallet = payments::mac::open(app, generation, &target, &prompt, payments::mac::Purpose::Recovery)?.wallet;
        #[cfg(not(target_os = "macos"))]
        let wallet = {
            authenticate(&prompt).map_err(|_| "Cancelled.")?;
            check_session(app.clone(), generation)?;
            payments::open_wallet(app, generation, &target, &prompt)?
        };
        let words = wallet
            .phrase()
            .ok_or("This wallet was brought in from a file, so it has no recovery phrase.")?;
        show_backup(app, &words, wallet.account_number().ok_or("Missing account number.")?)?;
        return Ok(Value::Null);
    }
    let address = match &request {
        Request::Rename { address, .. }
        | Request::Icon { address, .. }
        | Request::Forget { address } => address,
        _ => return verification::run(app, generation, profile, request),
    };
    let _lock = payments::writer(&profile)?;
    let target = payments::current(app, generation, address)?;
    let file = &target.file;
    payments::available(file)?;
    match &request {
        Request::Rename { name, .. } => register(&profile.root, file, Some(valid_name(name)?))?,
        Request::Icon { emoji, .. } => {
            if emoji.chars().count() > 8 || emoji.chars().any(char::is_control) {
                return Err("Choose a single emoji.".into());
            }
            payments::verify_file::<BTreeMap<String, contacts::Icon>>(
                &profile.root.join("wallet-icons.json"),
            )?;
            contacts::set_icon(&profile.root, address, emoji.trim())
                .map_err(|_| "Could not save the wallet icon.")?;
        }
        Request::Forget { .. } => {
            if profile.address == target.address {
                return Err("Switch to another wallet first.".into());
            }
            if file == &Profile::shared_file()? {
                return Err("The shared command-line wallet stays on this Mac.".into());
            }
            authenticate(&format!(
                "forget {address} on this Mac and keep its wallet file"
            ))
            .map_err(|_| "Cancelled.")?;
            if payments::current(app, generation, address)?.file != *file {
                return Err("The wallet changed.".into());
            }
            payments::available(file)?;
            #[cfg(target_os = "macos")]
            if !payment_auth::touch_id::forget(address, file) {
                return Err("Could not remove the Touch ID password. Try again.".into());
            }
            if !payment_auth::forget(app, address, file) {
                return Err("Could not remove the saved wallet password. Try again.".into());
            }
            register(&profile.root, file, None)?;
            crate::chains::forget(&profile.root, address);
            biometric::forget(file);
            let key = biometric::name(file);
            #[cfg(target_os = "macos")]
            let _ = crate::keychain::passwords::delete_generic_password(
                &crate::profile::keychain("network.orien.wallet.vault"),
                &key,
            );
            let vault = profile.root.join("vault-keys.json");
            if vault.exists() {
                device::patch(&vault, |v| {
                    v.as_object_mut().ok_or("storage")?.remove(&key);
                    Ok(())
                })
                .map_err(|_| "Wallet forgotten. Could not clear the old vault cache.")?;
            }
        }
        _ => unreachable!(),
    }
    Ok(Value::Null)
}

fn valid_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 24 || name.chars().any(char::is_control) {
        return Err("Use a wallet name of 1 to 24 characters.".into());
    }
    Ok(name)
}

// Use the same relocated paths as Profile::open. Preserve unrelated 1.x
// settings and leave its selected wallet alone unless it was forgotten.
fn register(root: &Path, file: &Path, name: Option<&str>) -> Result<(), String> {
    let shared = Profile::shared_file().ok();
    let folder = |p: &Path| p.parent().and_then(Path::file_name).map(ToOwned::to_owned);
    let matches = |path: &Value| {
        path.as_str().is_some_and(|s| {
            let p = Path::new(s);
            p == file
                || (!p.is_file()
                    && p.parent()
                        .and_then(Path::file_name)
                        .is_some_and(|n| n == "wallets")
                    && p.file_name()
                        .is_some_and(|n| root.join("wallets").join(n) == file))
                // The main wallet, saved from the iPhone app's old folder.
                || (!p.is_file()
                    && shared.as_deref() == Some(file)
                    && p.file_name() == file.file_name()
                    && folder(p).is_some()
                    && folder(p) == folder(file))
        })
    };
    device::patch(&root.join("settings.json"), |settings| {
        if settings.get("wallets").is_none() {
            settings["wallets"] = json!([]);
        }
        let list = settings["wallets"].as_array_mut().ok_or("storage")?;
        if let Some(name) = name {
            if let Some(row) = list.iter_mut().find(|w| matches(&w["path"])) {
                row["name"] = json!(name);
                row["path"] = json!(file);
            } else {
                list.push(json!({"path":file, "name":name}));
            }
        } else {
            list.retain(|w| !matches(&w["path"]));
            for field in ["wallet", "current"] {
                if matches(&settings[field]) {
                    settings[field] = Value::Null;
                }
            }
        }
        Ok(())
    })
    .map_err(|_| "Could not update the wallet list. Refresh and try again.".into())
}

fn add(
    app: &AppHandle,
    generation: u64,
    owner: Option<&str>,
    name: &str,
    restore: Restore,
) -> Result<Value, String> {
    let root = device::root(app)?;
    let file = match owner {
        Some(id) => payments::current(app, generation, id)?.file,
        None => Profile::shared_file()?,
    };
    let _lock = payments::lock_directory(&root, &file)?;
    let known = || match Profile::open(&root, owner) {
        Ok(p) if owner.is_some() => Ok(p.wallets),
        Err("empty") if owner.is_none() => Ok(Vec::new()),
        _ => Err("The wallet list changed. Unlock again."),
    };
    known()?;
    create(app, &root, name, restore, true, |pending| {
        check_session(app.clone(), generation)?;
        if let Some((_, address)) = pending {
            if known()?.iter().any(|w| w.address == address) {
                return Err("That wallet is already on this computer.".into());
            }
        }
        payments::available(&file)
    })
    .map(Value::String)
}

fn new_password(
    app: &AppHandle,
    detail: &str,
    check: impl Fn() -> Result<(), String>,
) -> Result<(Zeroizing<String>, Remember), String> {
    let input = |title, detail: &str| -> Result<String, String> {
        check()?;
        device::secure_input(app, title, detail.into()).map_err(|_| "Cancelled.".into())
    };
    let password = Zeroizing::new(input("Set wallet password", detail)?);
    check()?;
    let (confirmation, remember) = if payments::CAN_SEND_ORN {
        device::confirm_password(app).map_err(|_| "Cancelled.")?
    } else {
        (
            input("Confirm wallet password", "Enter the same password again.")?,
            Remember::Never,
        )
    };
    let confirmation = Zeroizing::new(confirmation);
    if password.trim().is_empty() || password != confirmation {
        return Err("The passwords didn’t match. Start again.".into());
    }
    drop(confirmation);
    check()?;
    Ok((password, remember))
}

fn new_wallet_path(root: &Path) -> Result<std::path::PathBuf, String> {
    let dir = root.join("wallets");
    fs::create_dir_all(&dir).map_err(|_| "Could not open the wallet folder.")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))
            .map_err(|_| "Could not secure the wallet folder.")?;
    }
    let path = dir.join(format!(
        "wallet-{:016x}.wallet",
        getrandom::u64().map_err(|_| "Could not allocate a wallet file.")?
    ));
    Ok(path)
}

// Both flows use the same in-app prompts and encrypted storage. The caller
// holds the writer lock and supplies the checks for its kind of access.
fn create(
    app: &AppHandle,
    root: &Path,
    name: &str,
    restore: Restore,
    confirm: bool,
    check: impl Fn(Option<(&Path, &str)>) -> Result<(), String>,
) -> Result<String, String> {
    let approve = || -> Result<(), String> {
        if confirm {
            let action = if restore.number().is_some() { "restore" } else { "create" };
            authenticate(&format!("{action} a wallet on this computer")).map_err(|_| "Cancelled.")?;
            check(None)?;
        }
        Ok(())
    };
    #[cfg(not(target_os = "macos"))]
    approve()?;
    let master = if let Some(account) = restore.number() {
        check(None)?;
        let words = Zeroizing::new(device::recovery_words(
            app,
            "Restore Orien wallet",
            format!("Restoring account {account}. Enter all 24 Orien recovery words in order, separated by spaces."),
        )
        .map_err(|_| "Cancelled.")?);
        phrase::from_words(words.trim()).map_err(|_| "Check the 24 words and their order.")?
    } else {
        random_seed()
    };
    let (password, remember) = new_password(
        app,
        "Choose a password to encrypt this wallet. Keep it safe even if you use system approval.",
        || check(None),
    )?;
    #[cfg(target_os = "macos")]
    approve()?;
    if restore.number().is_none() {
        show_backup(app, &phrase::to_words(&master), 1)?;
    }
    check(None)?;
    let path = new_wallet_path(root)?;
    let wallet = Wallet::from_master_with_password(&path, master, restore.number().unwrap_or(1), Some(&password))
        .map_err(|_| "Could not create the encrypted wallet.")?;
    let address = wallet.address().to_string();
    let commit = || -> Result<(), String> {
        check(Some((&path, &address)))?;
        register(root, &path, Some(name))
    };
    if let Err(error) = commit() {
        // Only discard the new, unregistered file created by this invocation.
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    // Only save after a matching password and a successful registration.
    // A vault failure must not undo setup or ask the user to create it again.
    if remember == Remember::Device && !payment_auth::save(app, &address, &path, &password) {
        use tauri_plugin_dialog::DialogExt;
        app.dialog().message("Wallet created. This computer couldn’t remember the wallet password. You can try again the next time you send.").blocking_show();
    }
    let _ = cache_address(root, &wallet);
    Ok(address)
}

pub(crate) fn cache_address(root: &Path, wallet: &Wallet) -> Result<solana::Keypair, String> {
    crate::chains::cache(root, wallet)?;
    Ok(solana::Keypair::from_secret(&wallet.solana_devnet_secret()))
}

fn show_backup(app: &AppHandle, words: &[&str], account: u32) -> Result<(), String> {
    device::show_words(
        app,
        "Back up your 24 recovery words",
        format!("Account {account}. Keep this number and the words in order offline. Anyone with the words can spend your funds."),
        account,
        words.iter().map(|w| w.to_string()).collect(),
    )
    .map_err(|_| "Cancelled.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_account_is_explicit_and_never_defaults_on_invalid_input() {
        let parse = |value| serde_json::from_value::<Restore>(value).map(|r| r.number());
        assert_eq!(parse(json!(false)).unwrap(), None);
        assert_eq!(parse(json!(true)).unwrap(), Some(1));
        assert_eq!(parse(json!({"account": 2})).unwrap(), Some(2));
        for bad in [json!({}), json!({"account":0}), json!({"account":4294967296u64}),
                    json!({"account":1.5}), json!({"account":2,"words":"invalid"})] {
            assert!(parse(bad).is_err());
        }
    }

    #[test]
    fn edits_preserve_other_settings_and_forget_leaves_the_file() {
        let root = std::env::temp_dir().join(format!("orien-list-{}", getrandom::u64().unwrap()));
        let file = root.join("wallets").join("demo");
        let settings = root.join("settings.json");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "sample").unwrap();
        let previous = root.join("old/wallets/demo");
        fs::write(&settings,json!({"wallets":[{"path":previous,"name":"Old"}],"current":previous,"wallet":file,"extra":7}).to_string()).unwrap();
        register(&root, &file, Some(valid_name(" New ").unwrap())).unwrap();
        let load = || serde_json::from_slice::<Value>(&fs::read(&settings).unwrap()).unwrap();
        assert_eq!(load()["wallets"], json!([{"path":file,"name":"New"}]));
        register(&root, &file, None).unwrap();
        assert_eq!(
            load(),
            json!({"wallets":[],"current":null,"wallet":null,"extra":7})
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), "sample");
        assert!(valid_name(" ").is_err());
        assert!(valid_name(&"a".repeat(25)).is_err());
        assert!(
            serde_json::from_value::<Request>(
                json!({"kind":"add","name":"Demo","restore":true,"words":"invalid"})
            )
            .is_err()
        );
        fs::remove_dir_all(root).unwrap();
    }
}
