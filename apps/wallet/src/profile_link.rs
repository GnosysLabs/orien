//! One signature approval publishes the selected wallet's receiving addresses.
use crate::{Signing, biometric, board, chains, folder, known, open_signing, peek};
use orien_swap::profile::Challenge;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tauri::AppHandle;

pub(crate) fn check_account(dir: &Path, account: i64) -> Result<(), String> {
    if board::me(dir)?.and_then(|me| me["id"].as_i64()) != Some(account) {
        return Err("The signed-in profile changed. Open the wallet card again.".into());
    }
    Ok(())
}

fn receipt(dir: &Path, account: i64, orn: &str) -> PathBuf {
    dir.join(format!("profile-link-{account}-{orn}"))
}

pub(crate) fn clear_attempt(dir: &Path, account: i64, orn: &str) {
    // Only construct receipt paths from a canonical Orien address.
    if orn.parse::<orien_ledger::AccountId>().is_err() {
        return;
    }
    let file = receipt(dir, account, orn);
    let _ = fs::remove_file(file.with_extension("attempt"));
    let _ = fs::remove_file(file);
}

#[tauri::command]
pub async fn profile_link_quote(
    app: AppHandle,
    account: i64,
    path: String,
    orn: String,
) -> Result<Value, String> {
    let dir = folder(&app)?;
    let path = known(&dir, &path)?;
    tauri::async_runtime::spawn_blocking(move || {
        if peek(&path)?.0.to_string() != orn {
            return Err("The wallet changed.".into());
        }
        check_account(&dir, account)?;
        let challenge: Challenge = serde_json::from_value(board::profile_link(
            &dir,
            "challenge",
            json!({"account":account,"orn":orn}),
        )?)
        .map_err(|_| "Invalid profile link.")?;
        chains::check_profile(&challenge, account, &challenge.name, &orn)?;
        Ok(
            json!({"challenge":challenge, "biometric":biometric::enabled(&path),
                  "locked":crate::has_password(&path)}),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn profile_link_confirm(
    app: AppHandle,
    account: i64,
    path: String,
    orn: String,
    challenge: Challenge,
    password: Option<String>,
) -> Result<(), String> {
    let dir = folder(&app)?;
    let path = known(&dir, &path)?;
    tauri::async_runtime::spawn_blocking(move || {
        let password = password.map(zeroize::Zeroizing::new);
        let me = board::me(&dir)?.ok_or("Sign in again.")?;
        if me["id"].as_i64() != Some(account) {
            return Err("The signed-in profile changed.".into());
        }
        chains::check_profile(
            &challenge,
            account,
            me["name"].as_str().unwrap_or_default(),
            &orn,
        )?;
        let signed = {
            let _turn = crate::TURNS.lock().unwrap_or_else(|e| e.into_inner());
            if peek(&path)?.0.to_string() != orn {
                return Err("The wallet changed.".into());
            }
            let typed = password
                .as_ref()
                .map(|p| p.as_str())
                .filter(|s| !s.is_empty());
            if typed.is_none()
                && crate::has_password(&path)
                && (!biometric::enabled(&path) || !biometric::take_fresh(&path))
            {
                return Err("Unlock this wallet to link its addresses.".into());
            }
            let Signing::Here(mut wallet) = open_signing(&path, typed)? else {
                return Err("Unlock this local wallet to link all addresses.".into());
            };
            drop(password);
            let signed = chains::profile_proof(&dir, &mut wallet, &board::base(), challenge)?;
            crate::assets::remember_devnet_address(&dir, &wallet);
            signed
        };
        check_account(&dir, account)?;
        if peek(&path)?.0.to_string() != orn {
            return Err("The wallet changed.".into());
        }
        board::profile_link(&dir, "confirm", json!(signed))?;
        clear_attempt(&dir, account, &orn);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
