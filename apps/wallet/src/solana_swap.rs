use super::{
    DevnetReceipt, SendAsset, Signing, active_wallet,
    conversion::{self, Quote, Review},
    refresh_receipt,
};
use crate::solswaps::{cluster, network};
use orien_swap::solana::{self, Keypair};
use std::sync::Mutex;
use tauri::AppHandle;

static REVIEW: Mutex<Option<Review>> = Mutex::new(None);

#[tauri::command]
pub async fn devnet_swap_quote(
    app: AppHandle,
    wallet_address: String,
    asset: SendAsset,
    amount: String,
    // The coin bought, where there's a choice; older windows leave it out.
    to: Option<SendAsset>,
) -> Result<Quote, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (dir, path, owner) = active_wallet(&app, &wallet_address)?;
        let mut review = REVIEW.lock().unwrap_or_else(|p| p.into_inner());
        *review = None;
        let network = network();
        let devnet = cluster() == "devnet";
        conversion::ready(&network, &conversion::record(&dir, &owner, devnet))?;
        let payer = solana::address(&crate::assets::devnet_address(&dir, &path, &owner, None)?)
            .map_err(|e| e.to_string())?;
        let plan = conversion::prepare(&network, payer, owner, asset, to, &amount, devnet)?;
        let quote = plan.quote.clone();
        *review = Some(plan);
        Ok(quote)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn devnet_swap_max(
    app: AppHandle,
    wallet_address: String,
    asset: SendAsset,
    to: Option<SendAsset>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (dir, path, owner) = active_wallet(&app, &wallet_address)?;
        let payer = solana::address(&crate::assets::devnet_address(&dir, &path, &owner, None)?)
            .map_err(|e| e.to_string())?;
        conversion::maximum(&network(), payer, asset, to)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn devnet_swap_approve(
    app: AppHandle,
    wallet_address: String,
    quote_id: u64,
    password: Option<String>,
) -> Result<DevnetReceipt, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut review = REVIEW.lock().unwrap_or_else(|p| p.into_inner());
        let (dir, path, owner) = active_wallet(&app, &wallet_address)?;
        let plan = review
            .as_ref()
            .filter(|p| p.quote.id == quote_id && p.owner == owner)
            .ok_or("review: again")?;
        let network = network();
        let record = conversion::record(&dir, &owner, cluster() == "devnet");
        conversion::ready(&network, &record)?;
        let Signing::Here(wallet) = crate::open_signing(&path, password.as_deref())? else {
            return Err("password: needed".into());
        };
        active_wallet(&app, &owner)?;
        plan.valid(&network)?;
        let wire = plan.signed(&Keypair::from_secret(&wallet.solana_devnet_secret()))?;
        active_wallet(&app, &owner)?;
        let receipt = plan.broadcast(&network, &record, &wire)?;
        *review = None;
        Ok(receipt)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn devnet_swap_status(
    app: AppHandle,
    wallet_address: String,
) -> Result<Option<DevnetReceipt>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (dir, _, owner) = active_wallet(&app, &wallet_address)?;
        let _guard = REVIEW.lock().unwrap_or_else(|p| p.into_inner());
        refresh_receipt(
            &network(),
            &conversion::record(&dir, &owner, cluster() == "devnet"),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}
