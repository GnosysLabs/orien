//! iPhones never mine: Apple doesn't allow it, as in 1.x. The Mining page
//! there watches the person's rigs (rigs.rs) and has nothing to start.
use crate::Result;
use tauri::AppHandle;

#[tauri::command]
pub async fn miner(
    _app: AppHandle,
    _generation: u64,
    _owner: String,
    _action: serde_json::Value,
) -> Result<()> {
    Err("unavailable")
}

pub fn active() -> bool {
    false
}
