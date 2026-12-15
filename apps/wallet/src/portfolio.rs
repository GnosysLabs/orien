//! iPhone and Android host. Use the same open-wallet and password policy
//! as the phone's Solana payments. Never accept a wallet file from the UI.
use crate::{
    assets,
    chains::{self, Request},
    folder, open_signing, peek, wallet_file,
};
use orien_net::{keys::Wallet, unlock::Signing};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tauri::AppHandle;
use zeroize::Zeroizing;
type Result<T> = std::result::Result<T, String>;
const CHANGED: &str = "The open wallet changed. Review again.";

struct Phone {
    root: PathBuf,
    file: PathBuf,
    owner: String,
    password: Option<Zeroizing<String>>,
}

impl chains::Host for Phone {
    fn root(&self) -> &Path {
        &self.root
    }
    fn solana_address(&self) -> Option<String> {
        assets::cached_devnet_address(&self.root, &self.owner)
    }
    fn can_send(&self) -> bool {
        true
    }
    fn check(&self) -> Result<()> {
        if wallet_file(&self.root).as_ref() != Some(&self.file)
            || peek(&self.file)?.0.to_string() != self.owner
        {
            return Err(CHANGED.into());
        }
        Ok(())
    }
    fn writer(&self, _payment: bool) -> Result<fs::File> {
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.root.join(".portfolio.lock"))
            .map_err(|_| "Unable to open transfer records.")?;
        file.try_lock()
            .map_err(|_| "A transfer is already being reviewed.")?;
        Ok(file)
    }
    fn unlock(&self, _prompt: &str) -> Result<Wallet> {
        self.check()?;
        let Signing::Here(wallet) =
            open_signing(&self.file, self.password.as_ref().map(|p| p.as_str()))?
        else {
            return Err("password: needed".into());
        };
        if wallet.address().to_string() != self.owner {
            return Err(CHANGED.into());
        }
        Ok(wallet)
    }
    fn available(&self) -> Result<()> {
        self.check()
    }
}

#[tauri::command]
pub async fn chain_request(
    window: tauri::WebviewWindow,
    app: AppHandle,
    owner: String,
    request: Request,
    password: Option<String>,
) -> Result<serde_json::Value> {
    if window.label() != "main" || !cfg!(mobile) || crate::solswaps::cluster() != "mainnet" {
        return Err("Unavailable in this build.".into());
    }
    let root = folder(&app)?;
    let file = wallet_file(&root).ok_or(CHANGED)?;
    let phone = Phone {
        root,
        file,
        owner,
        password: password.map(Zeroizing::new),
    };
    tauri::async_runtime::spawn_blocking(move || {
        use chains::Host;
        let result = chains::run(&phone, 0, &phone.owner, request)?;
        phone.check()?;
        Ok(result)
    })
    .await
    .map_err(|_| "Check your last transfer before sending again.")?
}
