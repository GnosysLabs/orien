//! Phones: no mini apps (as in 1.x). Only the profile folder and the guard
//! that keeps the wallet's commands to the wallet's own page.
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

pub(crate) fn profile_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .data_dir()
        .map_err(|_| "profile")?
        .join(crate::profile::FOLDER))
}

pub fn wallet_only<R: tauri::Runtime>(
    handler: impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke| {
        if invoke.message.webview_ref().label() != "main" {
            invoke
                .resolver
                .reject("Use window.orien to ask the wallet.");
            return true;
        }
        handler(invoke)
    }
}

#[tauri::command]
pub async fn apps_request(_generation: u64, _request: serde_json::Value) -> Result<(), String> {
    Err("Apps are on the desktop wallet.".into())
}
