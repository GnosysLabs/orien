//! SOL ↔ USDC and SOL ↔ USDT plans are held natively until approval on both
//! wallet hosts.
use super::{NEXT_REVIEW, SendAsset, refresh_receipt};
use orien_swap::solana::{
    self, Keypair, Solana, devnet_pool,
    jupiter::{self, Coin},
};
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
    /// The coin swapped with SOL, "USDC" or "USDT": whose account the
    /// deposit opens.
    pub token: String,
}

fn name(asset: SendAsset) -> &'static str {
    match asset {
        SendAsset::Sol => "SOL",
        SendAsset::Usdc => "USDC",
        SendAsset::Usdt => "USDT",
    }
}

/// `amount` in `unit`'s smallest units (lamports, or millionths of a
/// stablecoin), shown in whole ones with its name.
fn display(amount: u64, unit: SendAsset) -> String {
    let scale = if matches!(unit, SendAsset::Sol) {
        1
    } else {
        1000
    };
    format!(
        "{} {}",
        crate::money::show(i128::from(amount) * scale),
        name(unit)
    )
}

fn coin(stablecoin: SendAsset) -> Coin {
    if matches!(stablecoin, SendAsset::Usdt) {
        Coin::Usdt
    } else {
        Coin::Usdc
    }
}

/// What paying with `asset` buys: SOL buys USDC unless `to` names USDT;
/// USDC and USDT buy SOL. The test network has no USDT to swap.
fn counterpart(asset: SendAsset, to: Option<SendAsset>, devnet: bool) -> Result<SendAsset, String> {
    let to = match (asset, to) {
        (SendAsset::Sol, None) => SendAsset::Usdc,
        (SendAsset::Sol, Some(to @ (SendAsset::Usdc | SendAsset::Usdt))) => to,
        (SendAsset::Usdc | SendAsset::Usdt, None | Some(SendAsset::Sol)) => SendAsset::Sol,
        _ => return Err("Swaps are between SOL and USDC or USDT.".into()),
    };
    if devnet && [asset, to].iter().any(|a| matches!(a, SendAsset::Usdt)) {
        return Err("USDT swaps are only on Solana's main network.".into());
    }
    Ok(to)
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
        SendAsset::Sol => Ok(units),
        SendAsset::Usdc | SendAsset::Usdt if units % 1000 == 0 => Ok(units / 1000),
        SendAsset::Usdc | SendAsset::Usdt => Err(format!(
            "{} supports up to six decimal places.",
            name(asset)
        )),
    }
}

pub fn prepare(
    network: &Solana,
    payer: solana::Pubkey,
    owner: String,
    asset: SendAsset,
    to: Option<SendAsset>,
    amount: &str,
    devnet: bool,
) -> Result<Review, String> {
    let to = counterpart(asset, to, devnet)?;
    let sol_in = matches!(asset, SendAsset::Sol);
    let stablecoin = if sol_in { to } else { asset };
    let units = swap_units(asset, amount)?;
    let id = NEXT_REVIEW.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (swap, output, minimum, fee, deposit) = if devnet {
        let s = devnet_pool::quote(network, payer, sol_in, units).map_err(|e| format!("{e:#}"))?;
        let figures = (s.output, s.minimum, s.fee, s.account_deposit);
        (Planned::Pool(s), figures.0, figures.1, figures.2, figures.3)
    } else {
        let s = jupiter::quote(network, payer, sol_in, coin(stablecoin), units)
            .map_err(|e| format!("{e:#}"))?;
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
        pay: display(units, asset),
        receive: display(output, to),
        minimum: display(minimum, to),
        fee: display(fee, SendAsset::Sol),
        deposit: display(deposit, SendAsset::Sol),
        token: name(stablecoin).into(),
    };

    Ok(Review {
        owner,
        payer,
        quote,
        created: Instant::now(),
        swap,
    })
}

/// The most that can be swapped from `asset` (for `to`) right now: all the
/// USDC or USDT; for SOL, the balance less what the swap itself needs from
/// it. That is the highest network and priority fee a swap may take, the
/// deposit for the short-lived account that holds the SOL while it's swapped
/// (back in the same transaction), the deposit for an account for the coin
/// bought if the wallet has none yet, and the least an account may keep
/// (Solana refuses a swap that would leave the wallet with less, unless it's
/// left with nothing).
pub fn maximum(
    network: &Solana,
    payer: solana::Pubkey,
    asset: SendAsset,
    to: Option<SendAsset>,
) -> Result<String, String> {
    // Only the main network's USDC is Circle's own.
    let devnet = network.usdc != solana::MAINNET_USDC;
    let to = counterpart(asset, to, devnet)?;
    if !matches!(asset, SendAsset::Sol) {
        let mint = solana::address(coin(asset).mint(network)).map_err(|e| e.to_string())?;
        let units = network
            .token_balance(&payer, &mint)
            .map_err(|e| e.to_string())?;
        return Ok(crate::money::show(i128::from(units) * 1000));
    }
    let balance = network.shown_balance(&payer).map_err(|e| e.to_string())?;
    let token_rent = network.rent(165).map_err(|e| e.to_string())?;
    let new_account =
        if jupiter::has_account(network, payer, coin(to)).map_err(|e| e.to_string())? {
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
        assert_eq!(swap_units(SendAsset::Usdt, "1.000001").unwrap(), 1_000_001);
        assert_eq!(swap_units(SendAsset::Usdt, "100").unwrap(), 100_000_000);
        for bad in ["0.0000001", "1,5", "0", "-1", "1e2"] {
            assert!(swap_units(SendAsset::Usdc, bad).is_err());
            assert!(swap_units(SendAsset::Usdt, bad).is_err());
        }
        assert_eq!(
            swap_units(SendAsset::Usdt, "0.0000001").unwrap_err(),
            "USDT supports up to six decimal places."
        );
    }

    #[test]
    fn amounts_are_shown_in_their_own_coin() {
        assert_eq!(display(1_827_500_000, SendAsset::Sol), "1.8275 SOL");
        assert_eq!(display(100_000_000, SendAsset::Usdt), "100 USDT");
        assert_eq!(display(1_500_000, SendAsset::Usdc), "1.5 USDC");
    }

    #[test]
    fn sol_swaps_with_usdc_unless_usdt_is_chosen() {
        let to = |asset, to, devnet| counterpart(asset, to, devnet).map(name);
        assert_eq!(to(SendAsset::Sol, None, false), Ok("USDC"));
        assert_eq!(to(SendAsset::Sol, Some(SendAsset::Usdc), false), Ok("USDC"));
        assert_eq!(to(SendAsset::Sol, Some(SendAsset::Usdt), false), Ok("USDT"));
        assert_eq!(to(SendAsset::Usdc, None, false), Ok("SOL"));
        assert_eq!(to(SendAsset::Usdt, None, false), Ok("SOL"));
        assert_eq!(to(SendAsset::Usdt, Some(SendAsset::Sol), false), Ok("SOL"));
        for (asset, wanted) in [
            (SendAsset::Sol, SendAsset::Sol),
            (SendAsset::Usdc, SendAsset::Usdt),
            (SendAsset::Usdt, SendAsset::Usdc),
            (SendAsset::Usdc, SendAsset::Usdc),
        ] {
            assert!(to(asset, Some(wanted), false).is_err());
        }
        // The test network swaps SOL and its own USDC only.
        assert_eq!(to(SendAsset::Sol, None, true), Ok("USDC"));
        assert_eq!(to(SendAsset::Usdc, None, true), Ok("SOL"));
        let only = Err("USDT swaps are only on Solana's main network.".into());
        assert_eq!(to(SendAsset::Sol, Some(SendAsset::Usdt), true), only);
        assert_eq!(to(SendAsset::Usdt, None, true), only);
        assert!(matches!(coin(SendAsset::Usdt), Coin::Usdt));
        assert!(matches!(coin(SendAsset::Usdc), Coin::Usdc));
    }
}
