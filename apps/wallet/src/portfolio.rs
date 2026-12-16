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
    #[cfg(feature = "native-walletconnect")]
    fn unlock_profile(&self, prompt: &str) -> Result<Wallet> {
        if self.password.as_ref().is_none_or(|p| p.is_empty()) && crate::has_password(&self.file)
            && (!crate::biometric::enabled(&self.file) || !crate::biometric::take_fresh(&self.file)) {
            return Err("Approve this profile link again.".into());
        }
        self.unlock(prompt)
    }
    #[cfg(feature = "native-walletconnect")]
    fn orn_terms(&self) -> Result<(orien_ledger::Fees, u64, i128)> {
        self.check()?;
        let (owner, next) = peek(&self.file)?;
        let client = crate::wallet_client(&crate::genesis_file(&self.root)?)?;
        let status = client.account(&owner, next);
        Ok((
            crate::money::fees(crate::GENESIS),
            status.seq,
            status
                .spendable
                .ok_or("Could not verify the ORN balance.")?,
        ))
    }
    #[cfg(feature = "native-walletconnect")]
    fn pay_orn(&self, payment: &chains::OrnPayment) -> Result<()> {
        // Serialize with Send and require fresh approval, even if a swap
        // already has a temporary unlock for its own later steps.
        let _turn = crate::TURNS.lock().unwrap_or_else(|e| e.into_inner());
        self.check()?;
        payment.check()?;
        if self.password.as_ref().is_none_or(|p| p.is_empty())
            && crate::biometric::enabled(&self.file)
            && !crate::biometric::take_fresh(&self.file)
        {
            return Err("password: needed".into());
        }
        let mut signing = Signing::Here(self.unlock(payment.origin())?);
        let genesis = crate::genesis_file(&self.root)?;
        let client = crate::wallet_client(&genesis)?;
        let fees = crate::money::fees(crate::GENESIS);
        let kind = orien_ledger::Kind::Payment;
        if fees.on(&kind, payment.amount) != payment.fee {
            return Err(CHANGED.into());
        }
        let sent = crate::send::send_order_checked(
            &client,
            &mut signing,
            fees,
            kind,
            payment.to,
            payment.amount,
            Some(payment.sequence),
            |status, pending| {
                self.check()?;
                payment.check()?;
                if status.seq != payment.sequence
                    || !pending.is_empty()
                    || status.spendable != Some(payment.balance)
                {
                    return Err("Payment changed. Check Activity before trying again.".into());
                }
                Ok(())
            },
        );
        let sent = sent.map_err(|_| "Payment unconfirmed. Check Activity before trying again.")?;
        crate::record_sent(&self.root, &self.owner, &sent);
        Ok(())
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
        // The first identity signature persists a key binding in the wallet
        // file. Serialize that write with direct profile links and ORN sends.
        #[cfg(feature = "native-walletconnect")]
        let _link_turn = matches!(&request, Request::OrienLinkApprove { .. })
            .then(|| crate::TURNS.lock().unwrap_or_else(|e| e.into_inner()));
        let result = chains::run(&phone, 0, &phone.owner, request)?;
        phone.check()?;
        Ok(result)
    })
    .await
    .map_err(|_| "Check your last transfer before sending again.")?
}
