// Shared by the desktop wallets. Each host supplies its own receipt_path,
// payer lookup and authentication. No account selection or UI lives here.
use orien_net::store::write_replacing;
use orien_swap::solana::{self, Keypair, Landed, Pubkey, Solana};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_REVIEW: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum SendAsset { Sol, Usdc, Usdt }

struct Prepared {
    id: u64,
    owner: String,
    payer: Pubkey,
    recipient: Pubkey,
    instructions: Vec<solana::Instruction>,
    asset: SendAsset,
    amount: String,
    blockhash: Pubkey,
    last_valid_height: u64,
}

#[derive(Clone, Serialize)]
pub struct DevnetQuote {
    id: u64,
    recipient: String,
    amount: String,
    fee: String,
    total: String,
    after: String,
    account_deposit: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum State {
    Pending,
    Confirmed,
    Finalized,
    Failed,
    Expired,
}

impl State {
    fn unresolved(self) -> bool {
        matches!(self, Self::Pending | Self::Confirmed)
    }
}

#[derive(Serialize, Deserialize)]
pub struct DevnetReceipt {
    #[serde(default)]
    time: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    asset: Option<SendAsset>,
    signature: String,
    recipient: String,
    amount: String,
    last_valid_height: u64,
    state: State,
    acknowledged: bool,
}

fn save_receipt(path: &Path, receipt: &DevnetReceipt) -> Result<(), String> {
    let bytes = serde_json::to_vec(receipt).map_err(|error| error.to_string())?;
    fs::create_dir_all(path.parent().expect("receipt directory"))
        .and_then(|()| write_replacing(path, &bytes, true))
        .map_err(|error| format!("Could not save the Solana transfer receipt: {error}"))
}

fn refresh_receipt(network: &Solana, path: &Path) -> Result<Option<DevnetReceipt>, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Could not read the previous Solana transfer: {error}")),
    };
    let mut receipt: DevnetReceipt = serde_json::from_slice(&bytes).map_err(|_| "The previous Solana transfer receipt could not be read.")?;
    if !receipt.state.unresolved() {
        return Ok(Some(receipt));
    }
    let state = match network.transaction_status(&receipt.signature) {
        Ok(Some(status)) if status.level == Landed::Finalized => {
            if status.error.is_some() { State::Failed } else { State::Finalized }
        }
        Ok(Some(status)) if status.level == Landed::Confirmed && status.error.is_none() => State::Confirmed,
        Ok(None) if network.finalized_block_height().is_ok_and(|height| height > receipt.last_valid_height) => State::Expired,
        _ => receipt.state,
    };
    if receipt.state != state {
        receipt.state = state;
        save_receipt(path, &receipt)?;
    }
    Ok(Some(receipt))
}

/// Starts every refusal of a payment that leaves the payer too little SOL.
const TOO_LITTLE_LEFT: &str = "This leaves too little SOL in your wallet.";

/// Why Solana is sure to refuse `units` lamports out of a wallet holding
/// `balance`, for a `fee`, into one holding `held`. Any wallet it touches
/// must end up with at least `least`, or the payer with nothing at all.
fn sure_to_fail(balance: u64, units: u64, fee: u64, held: u64, least: u64) -> Option<String> {
    if held.saturating_add(units) < least {
        return Some(format!("That wallet is empty. Send it at least {} SOL.", crate::money::show((least - held).into())));
    }
    let after = balance.saturating_sub(fee).saturating_sub(units);
    if after == 0 || after >= least {
        return None;
    }
    // The most that leaves enough behind, if the receiver can take that little.
    let most = balance.saturating_sub(fee).saturating_sub(least);
    Some(if most > 0 && held.saturating_add(most) >= least {
        format!("{TOO_LITTLE_LEFT} Press Max to send it all, or send {} SOL or less.", crate::money::show(most.into()))
    } else {
        format!("{TOO_LITTLE_LEFT} Press Max to send it all.")
    })
}

fn prepare_transfer(
    review: &mut Option<Prepared>,
    network: &Solana,
    dir: &Path,
    payer_address: impl FnOnce() -> Result<String, String>,
    owner: String,
    to: &str,
    asset: SendAsset,
    amount: Option<&str>,
) -> Result<DevnetQuote, String> {
    *review = None;
    let requested = amount.map(crate::money::read).transpose()?;
    let recipient = solana::address(to).map_err(|_| "Enter a Solana wallet address.")?;
    if !solana::is_wallet_key(&recipient) {
        return Err("Enter a Solana wallet address.".into());
    }
    let payer = solana::address(&payer_address()?).map_err(|error| error.to_string())?;
    if payer == recipient {
        return Err("Enter a different Solana wallet address.".into());
    }
    if refresh_receipt(network, &receipt_path(dir, &owner))?.is_some_and(|receipt| receipt.state.unresolved()) {
        return Err("A previous Solana transfer is still pending. Check its status from Send.".into());
    }
    if orien_swap::sol::payable(network, &recipient).map_err(|error| error.to_string())?.is_none() {
        return Err("This address belongs to a program or token account. Enter the recipient’s Solana wallet address.".into());
    }
    let balance = network.balance(&payer).map_err(|error| error.to_string())?;
    let (blockhash, last_valid_height) = network.blockhash_lifetime().map_err(|error| error.to_string())?;
    let (instructions, amount, fee, total, after, account_deposit) = match asset {
        SendAsset::Sol => {
            let fee_for = |units| network.fee_for_message(&payer, &[solana::transfer(&payer, &recipient, units)], blockhash).map_err(|e| e.to_string());
            let units = match requested {
                Some(units) => units,
                None => balance.checked_sub(fee_for(balance)?).filter(|units| *units > 0)
                    .ok_or("You don’t have enough SOL to cover the network fee.")?,
            };
            let fee = fee_for(units)?;
            let total = units.checked_add(fee).ok_or("That amount is too large.")?;
            let after = balance.checked_sub(total).ok_or("You don’t have enough SOL for this amount and the network fee.")?;
            let least = network.rent(0).map_err(|error| error.to_string())?;
            // What the receiver holds only matters to an amount this small.
            let held = if units < least { network.balance(&recipient).map_err(|error| error.to_string())? } else { 0 };
            if let Some(problem) = sure_to_fail(balance, units, fee, held, least) {
                return Err(problem);
            }
            (vec![solana::transfer(&payer, &recipient, units)], crate::money::show(units.into()), fee, crate::money::show(total.into()), crate::money::show(after.into()), None)
        }
        SendAsset::Usdc | SendAsset::Usdt => {
            let usdt = matches!(asset, SendAsset::Usdt);
            let name = if usdt { "USDT" } else { "USDC" };
            if requested.is_some_and(|n| n % 1000 != 0) {
                return Err(format!("{name} supports up to six decimal places."));
            }
            let units = requested.map(|n| n / 1000);
            let transfer = if usdt {
                solana::devnet_usdc::transfer_usdt(network, payer, recipient, units)
            } else {
                solana::devnet_usdc::transfer(network, payer, recipient, units)
            }.map_err(|e| format!("{e:#}").replace("USDC", name))?;
            let fee = network.fee_for_message(&payer, &transfer.instructions, blockhash).map_err(|e| e.to_string())?;
            if balance < fee.checked_add(transfer.deposit).ok_or("That amount is too large.")? {
                return Err(if transfer.deposit > 0 { "You need more SOL for the network fee and the recipient’s token account deposit." }
                    else { "You need SOL to pay the network fee." }.into());
            }
            let check = network.simulate_unsigned(&payer, &transfer.instructions, blockhash).map_err(|e| format!("{e:#}"))?;
            if !check["err"].is_null() { return Err(format!("Solana could not complete this {name} transfer in preflight ({}).", check["err"])); }
            let show = |units: u64| crate::money::show(i128::from(units) * 1000);
            (transfer.instructions, show(transfer.amount), fee, show(transfer.amount), show(transfer.balance_after),
                (transfer.deposit > 0).then(|| crate::money::show(transfer.deposit.into())))
        }
    };
    let id = NEXT_REVIEW.fetch_add(1, Ordering::Relaxed);
    *review = Some(Prepared { id, owner, payer, recipient, instructions, asset, amount: amount.clone(), blockhash, last_valid_height });
    Ok(DevnetQuote { id, recipient: solana::text(&recipient), amount, fee: crate::money::show(fee.into()), total, after, account_deposit })
}

/// A pending receipt for a transaction about to go out, saved before it
/// does so a lost response cannot cause a duplicate: it's followed by
/// `signature` until it lands, fails or passes `last_valid_height`.
fn save_pending(record: &Path, signature: String, recipient: String, amount: String, asset: Option<SendAsset>, last_valid_height: u64) -> Result<DevnetReceipt, String> {
    let receipt = DevnetReceipt {
        time: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs(),
        signature, recipient, amount, asset, last_valid_height,
        state: State::Pending, acknowledged: false,
    };
    save_receipt(record, &receipt)?;
    Ok(receipt)
}

/// What came of a transaction someone else sent for the wallet (Jupiter's
/// gasless swaps), whose ID was only known once they had: `signature`, and
/// how far it got.
fn settle_receipt(record: &Path, receipt: &mut DevnetReceipt, signature: String, state: State) -> Result<(), String> {
    receipt.signature = signature;
    receipt.state = state;
    receipt.acknowledged = true;
    save_receipt(record, receipt)
}

fn broadcast(network: &Solana, record: &Path, wire: &[u8], recipient: String, amount: String, asset: Option<SendAsset>, last_valid_height: u64) -> Result<DevnetReceipt, String> {
    // Persist before broadcasting so a lost response cannot cause a duplicate.
    let mut receipt = save_pending(record, solana::signature_of(wire), recipient, amount, asset, last_valid_height)?;
    if network.send(wire).is_ok_and(|signature| signature == receipt.signature) {
        receipt.acknowledged = true;
        let _ = save_receipt(record, &receipt);
    }
    Ok(receipt)
}
