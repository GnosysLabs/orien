//! Receive v1-compatible wallet bundles. Only the invitation, comparison emoji
//! and final public selection cross the bridge. A locked, nonempty profile can
//! never use first-run setup to import wallets or open a session.
use super::{new_password, new_wallet_path, setup::pristine, *};
use crate::{LOCKED, Session, pair, session};
use std::{collections::HashSet, path::PathBuf, sync::Mutex};
use tauri::ipc::Channel;

// pair.rs has one receiving mailbox per process. Keep its polls and cleanup
// together so a late response cannot be consumed by another invitation.
static MAILBOX: Mutex<()> = Mutex::new(());

struct Invitation {
    token: String,
    generation: u64,
    first: bool,
    owner: Option<String>,
}

impl Invitation {
    fn check(&self, state: &Session) -> Result<(), String> {
        if state.receiving.as_ref() != Some(&self.token)
            || state.generation != self.generation
            || state.open == self.first
            || state.payment_owner != self.owner
        {
            return Err(LOCKED.into());
        }
        Ok(())
    }
}

#[tauri::command]
pub fn cancel_receiving(app: AppHandle, token: String) {
    let mut state = session(&app);
    if state.receiving.as_ref() == Some(&token) {
        state.receiving = None;
    }
}

#[tauri::command]
pub async fn receive_wallets(
    app: AppHandle,
    generation: u64,
    owner: Option<String>,
    token: String,
    progress: Channel<Value>,
) -> Result<Value, String> {
    if token.is_empty() || token.len() > 64 || !payments::CAN_SEND_ORN {
        return Err("Open the bundled desktop app to link this device.".into());
    }
    let invite = {
        let mut state = session(&app);
        if state.receiving.is_some() {
            return Err("busy".into());
        }
        let first = generation == 0;
        if first {
            if state.open || owner.is_some() {
                return Err(LOCKED.into());
            }
            state.lock();
        } else {
            state.check(generation)?;
            if state.payment_owner != owner {
                return Err("changed".into());
            }
        }
        state.receiving = Some(token.clone());
        Invitation {
            generation: state.generation,
            first,
            token: token.clone(),
            owner,
        }
    };
    let task = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _guard = MAILBOX.lock().map_err(|_| "busy")?;
        let result = receive(&task, &invite, &progress);
        pair::cancel_receiving();
        result
    })
    .await;
    cancel_receiving(app, token);
    result.map_err(|_| "Could not finish linking this device.")?
}

fn receive(
    app: &AppHandle,
    invite: &Invitation,
    progress: &Channel<Value>,
) -> Result<Value, String> {
    let root = device::root(app)?;
    let shared = Profile::shared_file()?;
    let check = || invite.check(&session(app));
    let known = |pending: &[&Path]| -> Result<(PathBuf, HashSet<String>), String> {
        if invite.first {
            if !pristine(&root, &shared, pending).unwrap_or(false) {
                return Err("changed".into());
            }
            return Ok((shared.clone(), HashSet::new()));
        }
        match Profile::open(&root, invite.owner.as_deref()) {
            Ok(profile) if invite.owner.is_some() => Ok((
                profile.file,
                profile.wallets.into_iter().map(|w| w.address).collect(),
            )),
            Err("empty") if invite.owner.is_none() => Ok((shared.clone(), HashSet::new())),
            _ => Err("changed".into()),
        }
    };
    check()?;
    let (file, existing) = known(&[])?;
    payments::available(&file)?;
    let code = pair::invite()?;
    check()?;
    progress.send(json!({"code":code})).map_err(|_| LOCKED)?;
    let emoji = loop {
        check()?;
        if let Some(emoji) = pair::invite_wait()? {
            break emoji;
        }
    };
    check()?;
    progress.send(json!({"emoji":emoji})).map_err(|_| LOCKED)?;
    let parcels = loop {
        check()?;
        if let Some(parcels) = pair::join_wait()? {
            break parcels;
        }
    };
    check()?;
    let _writer = payments::lock_directory(&root, &file)?;
    if known(&[])? != (file.clone(), existing.clone()) {
        return Err("changed".into());
    }
    #[cfg(not(target_os = "macos"))]
    if !invite.first {
        authenticate("add wallets from your other device").map_err(|_| "cancelled")?;
    }
    let (password, remember) = new_password(
        app,
        &format!(
            "Only continue if both devices show {emoji}. Choose one password to encrypt the incoming wallets on this computer."
        ),
        check,
    )?;
    #[cfg(target_os = "macos")]
    if !invite.first {
        authenticate("add wallets from your other device").map_err(|_| "cancelled")?;
        check()?;
    }
    let mut batch = Batch::default();
    batch.stage(&root, parcels, &password, &existing, check)?;
    check()?;
    let pending: Vec<_> = batch.files.iter().map(|f| f.path.as_path()).collect();
    if known(&pending)? != (file.clone(), existing) {
        return Err("changed".into());
    }
    payments::available(&file)?;
    {
        let mut state = session(app);
        invite.check(&state)?;
        batch.register(&root)?;
        if invite.first {
            state.open = true;
        }
    }
    let mut failed = false;
    for item in &batch.files {
        let address = item.wallet.address().to_string();
        let _ = cache_address(&root, &item.wallet);
        if let Some(icon) = &item.icon
            && payments::verify_file::<BTreeMap<String, contacts::Icon>>(
                &root.join("wallet-icons.json"),
            )
            .is_ok()
        {
            let _ = contacts::set_icon(&root, &address, icon);
        }
        if remember == Remember::Device && !payment_auth::save(app, &address, &item.path, &password)
        {
            failed = true;
        }
    }
    if failed {
        use tauri_plugin_dialog::DialogExt;
        app.dialog().message("Wallets added. This computer couldn’t remember every password. Keep your password for future payments.").blocking_show();
    }
    Ok(
        json!({"generation":invite.generation, "address":batch.files[0].wallet.address().to_string()}),
    )
}

struct Incoming {
    wallet: Wallet,
    path: PathBuf,
    name: String,
    icon: Option<String>,
}

#[derive(Default)]
struct Batch {
    files: Vec<Incoming>,
    registered: bool,
}

impl Drop for Batch {
    fn drop(&mut self) {
        if !self.registered {
            for item in &self.files {
                let _ = fs::remove_file(&item.path);
            }
        }
    }
}

impl Batch {
    fn stage(
        &mut self,
        root: &Path,
        parcels: Vec<pair::Parcel>,
        password: &str,
        existing: &HashSet<String>,
        check: impl Fn() -> Result<(), String>,
    ) -> Result<(), String> {
        let mut seen = existing.clone();
        for parcel in parcels {
            check()?;
            let words = Zeroizing::new(parcel.words);
            let master = Zeroizing::new(
                phrase::from_words(words.trim())
                    .map_err(|_| "Invalid wallet received. Nothing was added.")?,
            );
            let path = new_wallet_path(root)?;
            let wallet = Wallet::from_master_with_password(
                &path,
                *master,
                parcel.account.max(1),
                Some(password),
            )
            .map_err(|_| "Could not create the encrypted wallet.")?;
            if !seen.insert(wallet.address().to_string()) {
                fs::remove_file(&path).map_err(|_| "Could not remove a duplicate wallet file.")?;
                continue;
            }
            let name: String = parcel
                .name
                .trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(24)
                .collect();
            self.files.push(Incoming {
                wallet,
                path,
                name: if name.trim().is_empty() {
                    "Wallet".into()
                } else {
                    name
                },
                icon: parcel.icon.filter(|s| {
                    !s.is_empty() && s.chars().count() <= 8 && !s.chars().any(char::is_control)
                }),
            });
        }
        if self.files.is_empty() {
            return Err("These wallets are already on this device.".into());
        }
        Ok(())
    }

    fn register(&mut self, root: &Path) -> Result<(), String> {
        // One settings write for the whole set. Keep existing names and selection.
        device::patch(&root.join("settings.json"), |settings| {
            if settings.get("wallets").is_none() {
                settings["wallets"] = json!([]);
            }
            let list = settings["wallets"].as_array_mut().ok_or("storage")?;
            for item in &self.files {
                list.push(json!({"path":item.path, "name":item.name}));
            }
            Ok(())
        })?;
        self.registered = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_encrypted_accounts_once_and_rolls_back_incomplete_imports() {
        let root = std::env::temp_dir().join(format!("orien-link-{}", getrandom::u64().unwrap()));
        let shared = root.with_extension("wallet");
        let seed = random_seed();
        let parcel = |account| pair::Parcel {
            words: phrase::to_words(&seed).join(" "),
            account,
            name: format!("Account {account}"),
            icon: Some("🌙".into()),
        };
        let mut batch = Batch::default();
        batch
            .stage(
                &root,
                vec![parcel(2), parcel(1), parcel(2)],
                "local",
                &HashSet::new(),
                || Ok(()),
            )
            .unwrap();
        let pending: Vec<_> = batch.files.iter().map(|file| file.path.as_path()).collect();
        assert_eq!(pending.len(), 2);
        assert!(pristine(&root, &shared, &pending).unwrap());
        assert!(!pristine(&root, &shared, &pending[..1]).unwrap());
        assert!(Wallet::load(pending[0]).is_err());
        assert_eq!(
            Wallet::open(pending[0], Some("local"))
                .unwrap()
                .account_number(),
            Some(2)
        );
        batch.register(&root).unwrap();
        let known = batch
            .files
            .iter()
            .map(|file| file.wallet.address().to_string())
            .collect();
        drop(batch);
        let original = fs::read(root.join("settings.json")).unwrap();
        let mut extra = Batch::default();
        let mut bad = parcel(4);
        bad.words.clear();
        assert!(
            extra
                .stage(
                    &root,
                    vec![parcel(1), parcel(3), bad],
                    "another",
                    &known,
                    || Ok(())
                )
                .is_err()
        );
        assert_eq!(extra.files.len(), 1);
        drop(extra);
        assert_eq!(fs::read_dir(root.join("wallets")).unwrap().count(), 2);
        assert_eq!(fs::read(root.join("settings.json")).unwrap(), original);
        fs::remove_dir_all(root).unwrap();
    }
}
