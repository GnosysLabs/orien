//! No Exchange on phones: nothing to list, nothing to open.
use serde::Serialize;
use tauri::AppHandle;

#[derive(Serialize)]
pub struct Exchange {}

pub async fn exchanges_list(_app: AppHandle) -> Result<Vec<Exchange>, String> {
    Ok(Vec::new())
}

pub fn exchange_open(_app: AppHandle, _id: String) -> Result<(), String> {
    Err("Not on this device.".into())
}
