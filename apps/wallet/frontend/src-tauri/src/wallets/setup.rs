//! Before the first wallet exists, only a presence check and first creation
//! are available. Neither operation loads a profile or starts an unlock.
use super::{Profile, create, device, valid_name};
use crate::{LOCKED, session};
use orien_net::unlock::session_path;
use std::{fs, io, path::Path};
use tauri::AppHandle;

// Fail closed on unreadable or unrecognized data, including a saved Network
// login, missing registered wallets, and unregistered wallet files. A failed
// attempt can leave an empty wallets directory or a writer lock.
fn pristine(root: &Path, shared: &Path, pending: Option<&Path>) -> io::Result<bool> {
    for path in [shared, &session_path(shared)] {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
            Ok(_) => return Ok(false),
        }
    }
    match fs::symlink_metadata(root) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(pending.is_none()),
        Err(e) => return Err(e),
        Ok(meta) if !meta.is_dir() => return Ok(false),
        _ => {}
    }
    let mut found = false;
    for item in fs::read_dir(root)? {
        let item = item?;
        let kind = item.file_type()?;
        match item.file_name().to_str() {
            Some(".DS_Store") if kind.is_file() => {}
            #[cfg(any(windows, target_os = "linux"))]
            Some(".setup.lock") if kind.is_file() && item.metadata()?.len() == 0 => {}
            Some("wallets") if kind.is_dir() => {
                for wallet in fs::read_dir(item.path())? {
                    let wallet = wallet?;
                    if Some(wallet.path().as_path()) != pending || !wallet.file_type()?.is_file() {
                        return Ok(false);
                    }
                    found = true;
                }
            }
            _ => return Ok(false),
        }
    }
    Ok(found == pending.is_some())
}

#[tauri::command]
pub fn needs_setup(app: AppHandle) -> crate::Result<bool> {
    let root = device::root(&app)?;
    let shared = Profile::shared_file()?;
    Ok(!session(&app).open && pristine(&root, &shared, None).unwrap_or(false))
}

#[derive(serde::Serialize)]
pub struct Created {
    generation: u64,
    address: String,
}

#[tauri::command]
pub async fn create_first_wallet(
    app: AppHandle,
    name: String,
    restore: bool,
) -> Result<Created, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let name = valid_name(&name)?;
        let root = device::root(&app)?;
        let shared = Profile::shared_file()?;
        let verify = |pending: Option<&Path>| {
            if pristine(&root, &shared, pending).unwrap_or(false) {
                Ok(())
            } else {
                Err("changed".to_string())
            }
        };
        verify(None)?;
        #[cfg(not(any(windows, target_os = "linux")))]
        let _writer = crate::payments::lock_directory(&root, &shared)?;
        #[cfg(any(windows, target_os = "linux"))]
        let _writer = setup_lock(&root)?;
        verify(None)?;

        // Retire any stale unlock result. The ordinary session checks must
        // continue to fail while the user is choosing a password or backing up.
        let generation = {
            let mut state = session(&app);
            if state.open {
                return Err(LOCKED.into());
            }
            state.lock();
            state.generation
        };
        let address = create(&app, &root, name, restore, |pending| {
            let state = session(&app);
            if state.open || state.generation != generation {
                return Err(LOCKED.into());
            }
            drop(state);
            #[cfg(not(any(windows, target_os = "linux")))]
            crate::payments::available(&shared)?;
            verify(pending.map(|(path, _)| path))
        })?;
        let mut state = session(&app);
        if state.open || state.generation != generation {
            return Err(LOCKED.into());
        }
        state.open = true;
        Ok(Created {
            generation,
            address,
        })
    })
    .await
    .map_err(|_| "Could not finish wallet setup.")?
}

// Serialize setup independently of the Mac payment writer. This lock
// only protects first creation and never enables payment commands.
#[cfg(any(windows, target_os = "linux"))]
fn setup_lock(root: &Path) -> Result<fs::File, String> {
    if tauri::is_dev() {
        return Err("Open the bundled app to set up your wallet.".into());
    }
    fs::create_dir_all(root).map_err(|_| "Could not open the wallet folder.")?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join(".setup.lock"))
        .map_err(|_| "Could not open the wallet folder.")?;
    lock.try_lock()
        .map_err(|_| "Wallet setup is already in progress.")?;
    Ok(lock)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pristine_profiles_can_start_without_unlocking() {
        let base = std::env::temp_dir().join(format!("orien-first-{}", getrandom::u64().unwrap()));
        let root = base.join("profile");
        let shared = base.join("cli.wallet");
        let wallet = root.join("wallets").join("sample.wallet");
        let fresh = || pristine(&root, &shared, None).unwrap();
        assert!(fresh());
        fs::create_dir_all(wallet.parent().unwrap()).unwrap();
        assert!(fresh());
        for file in [
            shared.clone(),
            session_path(&shared),
            root.join("board.json"),
            root.join("settings.json"),
            wallet.clone(),
        ] {
            fs::write(&file, "sample").unwrap();
            assert!(!fresh());
            fs::remove_file(file).unwrap();
        }
        fs::write(&wallet, "new").unwrap();
        assert!(pristine(&root, &shared, Some(&wallet)).unwrap());
        fs::write(root.join("settings.json"), "{}").unwrap();
        assert!(!pristine(&root, &shared, Some(&wallet)).unwrap());
        fs::remove_dir_all(base).unwrap();
    }
}
