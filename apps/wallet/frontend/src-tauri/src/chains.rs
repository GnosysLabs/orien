//! Only the wallet webview can invoke this command.
#[path = "../../../src/chains/mod.rs"]
mod engine;
#[cfg(not(target_os = "macos"))]
use crate::authenticate;
use crate::{payments, profile::Profile, session};
#[cfg(feature = "native-walletconnect")]
pub(crate) use engine::OrnPayment;
pub(crate) use engine::{Request, cache, forget, profile_proof, verified_solana};
use orien_net::keys::Wallet;
use serde_json::Value;
use std::path::Path;
use tauri::AppHandle;
type Result<T> = std::result::Result<T, String>;

#[cfg(any(desktop, feature = "native-walletconnect"))]
/// The next one-time key this device uses for `address`, counted and saved
/// before it signs. A new random bottom tree once one is used up (or on the
/// first sign-in), so devices sharing a wallet never share a key.
pub(crate) fn next_sign_in_key(root: &Path, address: &str) -> Result<(u32, u32)> {
    let mut used = (0, 0);
    crate::device::patch(&root.join("settings.json"), |saved| {
        let count = &mut saved["sign_ins"][address];
        let mut slot = count["slot"].as_u64().unwrap_or(0) as u32;
        let mut next = count["next"].as_u64().unwrap_or(0) as u32;
        if next == 0 || next >= 1 << orien_crypto::signin::BOTTOM_HEIGHT {
            let random = orien_net::keys::random_seed();
            slot = u32::from_le_bytes([random[0], random[1], random[2], 0]);
            next = 0;
        }
        used = (slot, next);
        count["slot"] = slot.into();
        count["next"] = (next + 1).into();
        Ok(())
    })?;
    Ok(used)
}

struct Desktop<'a> {
    app: &'a AppHandle,
    generation: u64,
    owner: &'a str,
    profile: Profile,
    mobile_dapp: bool,
}
impl engine::Host for Desktop<'_> {
    fn root(&self) -> &Path {
        &self.profile.root
    }
    fn solana_address(&self) -> Option<String> {
        self.profile.solana_address()
    }
    fn can_send(&self) -> bool {
        payments::CAN_SEND_ORN || self.mobile_dapp
    }
    fn check(&self) -> Result<()> {
        session(self.app)
            .check_payment(self.generation, self.owner)
            .map_err(String::from)
    }
    fn writer(&self, payment: bool) -> Result<std::fs::File> {
        if payment && !self.mobile_dapp {
            payments::writer(&self.profile)
        } else {
            payments::lock_profile(&self.profile.root)
        }
    }
    fn unlock(&self, prompt: &str) -> Result<Wallet> {
        self.check()?;
        #[cfg(not(target_os = "macos"))]
        authenticate(prompt).map_err(|_| "Approval cancelled.")?;
        self.check()?;
        payments::open_wallet(self.app, self.generation, &self.profile, prompt)
    }
    #[cfg(all(target_os = "macos", feature = "native-walletconnect"))]
    fn unlock_sign_in(&self, prompt: &str) -> Result<Wallet> {
        self.available()?;
        if !crate::wallets::encrypted(&self.profile.file)? {
            // A wallet without a password still requires explicit Mac approval.
            return self.unlock(prompt);
        }
        crate::payment_auth::signin::unlock(self.app, self.owner, &self.profile.file, prompt, || self.available())
    }
    #[cfg(feature = "native-walletconnect")]
    fn orn_terms(&self) -> Result<(orien_ledger::Fees, u64, i128)> {
        self.available()?;
        let client = self.profile.client();
        let status = client.account(&self.profile.address, self.profile.next());
        Ok((self.profile.genesis.fee, status.seq, status.spendable.ok_or("Could not verify the ORN balance.")?))
    }
    #[cfg(feature = "native-walletconnect")]
    fn pay_orn(&self, payment: &OrnPayment) -> Result<()> {
        payments::walletconnect_payment(self.app, self.generation, self.owner, payment)
    }
    fn available(&self) -> Result<()> {
        self.check()?;
        if payments::current(self.app, self.generation, self.owner)?.file != self.profile.file {
            return Err("The wallet changed.".into());
        }
        if self.mobile_dapp {
            // The separate phone shell has no CLI or desktop payment enrollment.
            return Ok(());
        }
        payments::available(&self.profile.file)
    }
}

#[tauri::command]
pub async fn chain_request(
    app: AppHandle,
    generation: u64,
    owner: String,
    request: Request,
) -> Result<Value> {
    session(&app).check_payment(generation, &owner)?;
    let task = app.clone();
    let address = owner.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let profile = payments::current(&task, generation, &address)?;
        if profile.address.to_string() != address {
            return Err("The wallet changed.".into());
        }
        let mobile_dapp = match &request {
            Request::DappReview { .. } | Request::DappApprove { .. } => cfg!(target_os = "ios"),
            #[cfg(feature = "native-walletconnect")]
            Request::OrienApprove { .. } => cfg!(mobile),
            _ => false,
        };
        let host = Desktop { app: &task, generation, owner: &address, profile, mobile_dapp };
        engine::run(&host, generation, &address, request)
    })
    .await
    .map_err(|_| "Check your last transfer before sending again.")?;
    session(&app).check_payment(generation, &owner)?;
    result
}
