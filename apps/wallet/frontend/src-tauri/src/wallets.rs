//! The webview selects registered wallets by public address. Recovery material
//! and wallet passwords stay in native dialogs, including in the Live build.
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
    store::write_replacing,
};
use orien_swap::solana;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};
use tauri::AppHandle;
use zeroize::Zeroizing;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Add {
        name: String,
        restore: bool,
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
    /// Shows the wallet's 24 recovery words in a native dialog, after the
    /// same system approval that forgetting a wallet needs.
    Recovery {
        address: String,
    },
    List,
    OrnApprovalStatus,
    OrnApproval {
        enabled: bool,
    },
    Quote {
        address: String,
        account: i64,
    },
    Confirm {
        address: String,
        account: i64,
        to: String,
        payment: Option<String>,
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
    let task = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        run(&task, generation, owner.as_deref(), request)
    })
    .await
    .map_err(|_| "Refresh to check the wallet status.")?;
    check_session(app, generation)?;
    result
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
        #[derive(Deserialize)]
        struct Header {
            sealed: Option<serde::de::IgnoredAny>,
        }
        let header: Header = fs::File::open(&profile.file)
            .ok()
            .and_then(|file| serde_json::from_reader(file).ok())
            .ok_or("storage")?;
        if header.sealed.is_none() {
            return Ok(Value::Null);
        }
        let enabled = payment_auth::remembered(app, &owner, &profile.file)?;
        let state = crate::session(app);
        state.check_payment(generation, &owner)?;
        #[cfg(windows)]
        let temporary = !enabled && state.payment_unlock.remembers(&owner, &profile.file);
        #[cfg(not(windows))]
        let temporary = false;
        return Ok(json!({ "windows": cfg!(windows), "enabled": enabled, "temporary": temporary }));
    }
    if let Request::OrnApproval { enabled } = request {
        payments::manage_approval(app, generation, &profile, enabled)?;
        return Ok(Value::Null);
    }
    if let Request::Recovery { address } = &request {
        let target = payments::current(app, generation, address)?;
        payments::available(&target.file)?;
        authenticate(&format!("show the recovery words of {address}")).map_err(|_| "Cancelled.")?;
        check_session(app.clone(), generation)?;
        let wallet = payments::open_wallet(app, generation, &target, "show its recovery words")?;
        let words = wallet
            .phrase()
            .ok_or("This wallet was brought in from a file, so it has no recovery phrase.")?;
        show_backup(app, &words)?;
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
            if !payment_auth::forget(app, address, file) {
                return Err("Could not remove the saved wallet password. Try again.".into());
            }
            register(&profile.root, file, None)?;
            biometric::forget(file);
            let key = biometric::name(file);
            #[cfg(target_os = "macos")]
            let _ = security_framework::passwords::delete_generic_password(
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
    restore: bool,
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
    let action = if restore { "restore" } else { "create" };
    authenticate(&format!("{action} a wallet on this computer")).map_err(|_| "Cancelled.")?;
    create(app, &root, name, restore, |pending| {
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

// Both flows use the same native prompts and encrypted storage. The caller
// holds the writer lock and supplies the checks for its kind of access.
fn create(
    app: &AppHandle,
    root: &Path,
    name: &str,
    restore: bool,
    check: impl Fn(Option<(&Path, &str)>) -> Result<(), String>,
) -> Result<String, String> {
    let input = |title, detail: &str| -> Result<String, String> {
        check(None)?;
        device::secure_input(app, title, detail.into()).map_err(|_| "Cancelled.".into())
    };
    let master = if restore {
        let words = input(
            "Restore Orien wallet",
            "Enter all 24 Orien recovery words in order, separated by spaces. This restores the first account.",
        )?;
        phrase::from_words(words.trim()).map_err(|_| "Check the 24 words and their order.")?
    } else {
        random_seed()
    };
    let password = Zeroizing::new(input(
        "Set wallet password",
        "Choose a password to encrypt this wallet. Keep it safe even if you use system approval.",
    )?);
    check(None)?;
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
    check(None)?;
    if !restore {
        show_backup(app, &phrase::to_words(&master))?;
    }
    check(None)?;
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
    let wallet = Wallet::from_master_with_password(&path, master, 1, Some(&password))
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
    let key = solana::Keypair::from_secret(&wallet.solana_devnet_secret());
    let dir = root.join("solana-devnet-addresses-v1");
    fs::create_dir_all(&dir)
        .and_then(|_| {
            write_replacing(
                &dir.join(wallet.address().to_string()),
                solana::text(&key.pubkey()).as_bytes(),
                true,
            )
        })
        .map_err(|_| "Could not save the public Solana address.")?;
    Ok(key)
}

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
fn backup_text(words: &[&str]) -> String {
    let words = words
        .chunks(4)
        .enumerate()
        .map(|(i, chunk)| format!("{:02}    {}", i * 4 + 1, chunk.join("   ")))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "Read each line from left to right. Store these words offline. Anyone with them can spend your funds.\n\n{words}"
    )
}

#[cfg(target_os = "macos")]
fn show_backup(app: &AppHandle, words: &[&str]) -> Result<(), String> {
    use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn};
    use objc2_foundation::{MainThreadMarker, NSString};
    let detail = backup_text(words);
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    app.run_on_main_thread(move || {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str("Write down your 24 recovery words"));
        alert.setInformativeText(&NSString::from_str(&detail));
        alert.addButtonWithTitle(&NSString::from_str("I saved my words"));
        alert.addButtonWithTitle(&NSString::from_str("Cancel"));
        let _ = tx.send(alert.runModal() == NSAlertFirstButtonReturn);
    })
    .map_err(|_| "Could not show the recovery words.")?;
    if rx.recv() != Ok(true) {
        return Err("Cancelled.".into());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn show_backup(app: &AppHandle, words: &[&str]) -> Result<(), String> {
    device::linux_dialog(
        app,
        "Write down your 24 recovery words",
        backup_text(words),
        true,
    )
    .map(|_| ())
    .map_err(|_| "Cancelled.".into())
}

#[cfg(windows)]
fn show_backup(app: &AppHandle, words: &[&str]) -> Result<(), String> {
    let detail = backup_text(words).replace('\n', "\r\n");
    device::windows_dialog(app, "Write down your 24 recovery words", detail, true)
        .map(|_| ())
        .map_err(|_| "Cancelled.".into())
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn show_backup(_: &AppHandle, _: &[&str]) -> Result<(), String> {
    Err("unavailable".into())
}

#[cfg(test)]
mod tests {
    use super::*;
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
