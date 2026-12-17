//! SOL ↔ USDC plans are held natively until approval on both wallet hosts.
use super::{NEXT_REVIEW, SendAsset, refresh_receipt};
use orien_swap::solana::{self, Keypair, Solana, devnet_pool, jupiter};
use serde::Serialize;
use std::{
    path::Path,
    time::{Duration, Instant},
};

/// A swap through the test network's pool, or through Jupiter on Solana.
enum Planned {
    Pool(devnet_pool::Swap),
    Jupiter(jupiter::Swap),
}

impl Planned {
    fn blockhash(&self) -> &solana::Pubkey {
        match self {
            Planned::Pool(s) => &s.blockhash,
            Planned::Jupiter(s) => &s.blockhash,
        }
    }
    fn last_valid_height(&self) -> u64 {
        match self {
            Planned::Pool(s) => s.last_valid_height,
            Planned::Jupiter(s) => s.last_valid_height,
        }
    }
    fn signed(&self, key: &Keypair) -> anyhow::Result<Vec<u8>> {
        match self {
            Planned::Pool(s) => s.signed(key),
            Planned::Jupiter(s) => s.signed(key),
        }
    }
    fn through(&self) -> String {
        match self {
            Planned::Pool(_) => devnet_pool::POOL.into(),
            Planned::Jupiter(_) => "Jupiter".into(),
        }
    }
}

pub struct Review {
    pub owner: String,
    pub payer: solana::Pubkey,
    pub quote: Quote,
    created: Instant,
    swap: Planned,
}

impl Review {
    pub fn valid(&self, network: &Solana) -> Result<(), String> {
        if self.created.elapsed() >= Duration::from_secs(60)
            || !network
                .blockhash_valid(self.swap.blockhash())
                .map_err(|e| e.to_string())?
        {
            return Err("review: again".into());
        }
        Ok(())
    }

    pub fn signed(&self, key: &Keypair) -> Result<Vec<u8>, String> {
        if key.pubkey() != self.payer || self.created.elapsed() >= Duration::from_secs(60) {
            return Err("review: again".into());
        }
        self.swap.signed(key).map_err(|e| e.to_string())
    }

    pub fn broadcast(
        &self,
        network: &Solana,
        record: &Path,
        wire: &[u8],
    ) -> Result<super::DevnetReceipt, String> {
        super::broadcast(
            network,
            record,
            wire,
            self.swap.through(),
            self.quote.pay.clone(),
            None,
            self.swap.last_valid_height(),
        )
    }
}

#[derive(Clone, Serialize)]
pub struct Quote {
    pub id: u64,
    pub pay: String,
    pub receive: String,
    pub minimum: String,
    pub fee: String,
    pub deposit: String,
}

fn display(amount: u64, sol: bool) -> String {
    let scaled = i128::from(amount) * if sol { 1 } else { 1000 };
    format!(
        "{} {}",
        crate::money::show(scaled),
        if sol { "SOL" } else { "USDC" }
    )
}

pub fn record(dir: &Path, owner: &str, devnet: bool) -> std::path::PathBuf {
    dir.join(if devnet {
        "solana-devnet-swaps-v1"
    } else {
        "solana-swaps-v1"
    })
    .join(owner)
}

pub fn ready(network: &Solana, record: &Path) -> Result<(), String> {
    if refresh_receipt(network, record)?.is_some_and(|r| r.state.unresolved()) {
        return Err("Your previous swap is still confirming.".into());
    }
    Ok(())
}

fn swap_units(asset: SendAsset, amount: &str) -> Result<u64, String> {
    if !amount.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
        return Err("Enter an amount, such as 12 or 0.25.".into());
    }
    let units = crate::money::read(amount)?;
    match asset {
        SendAsset::Usdt => Err("USDT swaps are unavailable.".into()),
        SendAsset::Sol => Ok(units),
        SendAsset::Usdc if units % 1000 == 0 => Ok(units / 1000),
        SendAsset::Usdc => Err("USDC supports up to six decimal places.".into()),
    }
}

pub fn prepare(
    network: &Solana,
    payer: solana::Pubkey,
    owner: String,
    asset: SendAsset,
    amount: &str,
    devnet: bool,
) -> Result<Review, String> {
    let sol_in = matches!(asset, SendAsset::Sol);
    let units = swap_units(asset, amount)?;
    let id = NEXT_REVIEW.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (swap, output, minimum, fee, deposit) = if devnet {
        let s = devnet_pool::quote(network, payer, sol_in, units).map_err(|e| format!("{e:#}"))?;
        let figures = (s.output, s.minimum, s.fee, s.account_deposit);
        (Planned::Pool(s), figures.0, figures.1, figures.2, figures.3)
    } else {
        let s = jupiter::quote(network, payer, sol_in, units).map_err(|e| format!("{e:#}"))?;
        let figures = (s.output, s.minimum, s.fee, s.account_deposit);
        (
            Planned::Jupiter(s),
            figures.0,
            figures.1,
            figures.2,
            figures.3,
        )
    };
    let quote = Quote {
        id,
        pay: display(units, sol_in),
        receive: display(output, !sol_in),
        minimum: display(minimum, !sol_in),
        fee: display(fee, true),
        deposit: display(deposit, true),
    };

    Ok(Review {
        owner,
        payer,
        quote,
        created: Instant::now(),
        swap,
    })
}

/// The most that can be swapped from `asset` right now: all the USDC; for
/// SOL, the balance less what the swap itself needs from it. That is the
/// highest network and priority fee a swap may take, the deposit for the
/// short-lived account that holds the SOL while it's swapped (back in the
/// same transaction), the deposit for a USDC account if the wallet has none
/// yet, and the least an account may keep (Solana refuses a swap that would
/// leave the wallet with less, unless it's left with nothing).
pub fn maximum(
    network: &Solana,
    payer: solana::Pubkey,
    asset: SendAsset,
) -> Result<String, String> {
    if matches!(asset, SendAsset::Usdt) { return Err("USDT swaps are unavailable.".into()); }
    if matches!(asset, SendAsset::Usdc) {
        let mint = solana::address(network.usdc).map_err(|e| e.to_string())?;
        let units = network
            .token_balance(&payer, &mint)
            .map_err(|e| e.to_string())?;
        return Ok(crate::money::show(i128::from(units) * 1000));
    }
    let balance = network.shown_balance(&payer).map_err(|e| e.to_string())?;
    let token_rent = network.rent(165).map_err(|e| e.to_string())?;
    let new_account =
        if solana::devnet_usdc::has_account(network, payer).map_err(|e| e.to_string())? {
            0
        } else {
            token_rent
        };
    let keep = network.rent(0).map_err(|e| e.to_string())?;
    let reserve = 5_000 + 1_000_000 + token_rent + new_account + keep;
    Ok(crate::money::show(i128::from(
        balance.saturating_sub(reserve),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swap_amounts_use_the_input_mint_precision() {
        assert_eq!(swap_units(SendAsset::Sol, "0.000000001").unwrap(), 1);
        assert_eq!(swap_units(SendAsset::Usdc, "1.000001").unwrap(), 1_000_001);
        for bad in ["0.0000001", "1,5", "0", "-1", "1e2"] {
            assert!(swap_units(SendAsset::Usdc, bad).is_err());
        }
    }
}
