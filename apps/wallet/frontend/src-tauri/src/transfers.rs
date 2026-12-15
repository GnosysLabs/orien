//! SOL and USDC share one mainnet account and outstanding receipt with 1.x.
//! Keep the exact quoted transaction in Rust until its one-time approval.
use crate::{authenticate, check_session, payments};
use std::sync::Mutex;
use tauri::AppHandle;

include!("../../../src/solana_send/transfer.rs");

#[path = "../../../src/solana_send/conversion.rs"]
mod conversion;

fn receipt_path(dir: &Path, owner: &str) -> PathBuf {
    dir.join("solana-sends-v1").join(owner)
}

struct Review {
    generation: u64,
    plan: Prepared,
    quote: DevnetQuote,
}

static SWAP: Mutex<Option<(u64, conversion::Review)>> = Mutex::new(None);
const EXPIRED: &str = "Your quote expired. Review the current rate to continue.";
static REVIEW: Mutex<Option<Review>> = Mutex::new(None);
const AGAIN: &str = "This quote expired. Review the payment again.";
const CHANGED: &str = "The wallet changed. Review the transaction again.";

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Setup,
    SwapMax {
        asset: SendAsset,
    },
    SwapQuote {
        asset: SendAsset,
        amount: String,
    },
    SwapApprove {
        id: u64,
    },
    SwapStatus,
    Quote {
        asset: SendAsset,
        to: String,
        amount: Option<String>,
    },
    Send {
        id: u64,
    },
    Receipt,
}

#[tauri::command]
pub async fn transfer(
    app: AppHandle,
    generation: u64,
    owner: String,
    request: Request,
) -> Result<serde_json::Value, String> {
    check_session(app.clone(), generation)?;
    let task = app.clone();
    let failure = match &request {
        Request::SwapApprove { .. } => "Check the swap status in Swap before trying again.",
        _ => "Check the transfer status in Send before trying again.",
    };
    let result =
        tauri::async_runtime::spawn_blocking(move || run(task, generation, owner, request))
            .await
            .map_err(|_| failure)?;
    check_session(app, generation)?;
    result
}

fn run(
    app: AppHandle,
    generation: u64,
    owner: String,
    request: Request,
) -> Result<serde_json::Value, String> {
    let mut slot = REVIEW
        .lock()
        .map_err(|_| "Reopen the wallet to check the previous transfer.")?;
    let profile = payments::current(&app, generation, &owner)?;
    let network = Solana::mainnet().first_answer();
    let record = receipt_path(&profile.root, &owner);
    let swap_record = conversion::record(&profile.root, &owner, false);
    let payer = || {
        let address = profile
            .solana_address()
            .ok_or("Set up Solana for this wallet first.")?;
        solana::address(&address).map_err(|error| error.to_string())
    };
    match request {
        Request::SwapStatus => {
            if !swap_record.exists() {
                return Ok(serde_json::Value::Null);
            }
            let _writer = payments::writer(&profile)?;
            Ok(serde_json::json!(refresh_receipt(&network, &swap_record)?))
        }
        Request::SwapMax { asset } => {
            crate::session(&app).check_payment(generation, &owner)?;
            Ok(serde_json::json!(conversion::maximum(
                &network,
                payer()?,
                asset
            )?))
        }
        Request::SwapQuote { asset, amount } => {
            crate::session(&app).check_payment(generation, &owner)?;
            let _writer = payments::writer(&profile)?;
            let mut swap = SWAP.lock().map_err(|_| EXPIRED)?;
            *swap = None;
            conversion::ready(&network, &swap_record)?;
            let plan = conversion::prepare(&network, payer()?, owner, asset, &amount, false)?;
            crate::session(&app).check_payment(generation, &plan.owner)?;
            let quote = serde_json::json!(plan.quote);
            *swap = Some((generation, plan));
            Ok(quote)
        }
        Request::SwapApprove { id } => {
            crate::session(&app).check_payment(generation, &owner)?;
            let _writer = payments::writer(&profile)?;
            let (_, plan) = SWAP
                .lock()
                .map_err(|_| EXPIRED)?
                .take()
                .filter(|(g, p)| *g == generation && p.owner == owner && p.quote.id == id)
                .ok_or(EXPIRED)?;
            conversion::ready(&network, &swap_record)?;
            if plan.payer != payer()? {
                return Err(CHANGED.into());
            }
            plan.valid(&network).map_err(|_| EXPIRED)?;
            let q = &plan.quote;
            let prompt = format!(
                "swap {} for about {} (minimum {}) via Jupiter from {} with a fee of {} and a USDC account deposit of {}",
                q.pay,
                q.receive,
                q.minimum,
                solana::text(&plan.payer),
                q.fee,
                q.deposit
            );
            crate::session(&app).check_payment(generation, &owner)?;
            authenticate(&prompt).map_err(|_| "Swap approval cancelled.")?;
            crate::session(&app).check_payment(generation, &owner)?;
            let wallet = payments::open_wallet(&app, generation, &profile, &prompt)?;
            let signer = Keypair::from_secret(&wallet.solana_devnet_secret());
            drop(wallet);
            plan.valid(&network).map_err(|_| EXPIRED)?;
            let current = payments::current(&app, generation, &owner)?;
            if current.file != profile.file
                || current.solana_address() != Some(solana::text(&plan.payer))
                || signer.pubkey() != plan.payer
            {
                return Err(CHANGED.into());
            }
            payments::available(&profile.file)?;
            crate::session(&app).check_payment(generation, &owner)?;
            let wire = plan.signed(&signer).map_err(|_| EXPIRED)?;
            crate::session(&app).check_payment(generation, &owner)?;
            Ok(serde_json::json!(plan.broadcast(
                &network,
                &swap_record,
                &wire
            )?))
        }
        Request::Setup => {
            if profile.solana_address().is_none() {
                let _writer = payments::writer(&profile)?;
                let prompt = format!("save the public Solana address for {owner} on this Mac");
                authenticate(&prompt).map_err(|_| "Address setup cancelled.")?;
                check_session(app.clone(), generation)?;
                let wallet = payments::open_wallet(&app, generation, &profile, &prompt)?;
                let signer = Keypair::from_secret(&wallet.solana_devnet_secret());
                let address = solana::text(&signer.pubkey());
                let dir = profile.root.join("solana-devnet-addresses-v1");
                check_session(app, generation)?;
                fs::create_dir_all(&dir)
                    .and_then(|()| write_replacing(&dir.join(&owner), address.as_bytes(), true))
                    .map_err(|_| "Could not save the public Solana address.")?;
            }
            Ok(serde_json::Value::Null)
        }
        Request::Receipt => {
            if !record.exists() {
                return Ok(serde_json::Value::Null);
            }
            let _writer = payments::writer(&profile)?;
            let receipt = refresh_receipt(&network, &record)?;
            Ok(serde_json::json!(receipt))
        }
        Request::Quote { asset, to, amount } => {
            *slot = None;
            let _writer = payments::writer(&profile)?;
            let mut plan = None;
            let quote = prepare_transfer(
                &mut plan,
                &network,
                &profile.root,
                || {
                    profile
                        .solana_address()
                        .ok_or_else(|| "No Solana address is saved for this wallet.".into())
                },
                owner,
                to.trim(),
                asset,
                amount.as_deref(),
            )?;
            check_session(app, generation)?;
            *slot = Some(Review {
                generation,
                plan: plan.ok_or(AGAIN)?,
                quote: quote.clone(),
            });
            Ok(serde_json::json!(quote))
        }
        Request::Send { id } => {
            let _writer = payments::writer(&profile)?;
            let Review { plan, quote, .. } = slot
                .take()
                .filter(|r| r.generation == generation && r.plan.owner == owner && r.plan.id == id)
                .ok_or(AGAIN)?;
            if refresh_receipt(&network, &record)?.is_some_and(|r| r.state.unresolved()) {
                return Err("Check the previous transfer in Send first.".into());
            }
            let unit = match plan.asset {
                SendAsset::Sol => "SOL",
                SendAsset::Usdc => "USDC",
                SendAsset::Usdt => "USDT",
            };
            let deposit = quote
                .account_deposit
                .map(|d| format!(" and a {d} SOL account deposit"))
                .unwrap_or_default();
            let (from, to) = payments::payment_names(
                &app,
                &profile,
                &solana::text(&plan.payer),
                &solana::text(&plan.recipient),
            );
            let prompt = format!(
                "send {} {unit} from {from} to {to} with a fee of {} SOL{deposit}",
                plan.amount, quote.fee
            );
            check_session(app.clone(), generation)?;
            authenticate(&prompt).map_err(|_| "Payment approval cancelled.")?;
            check_session(app.clone(), generation)?;
            let wallet = payments::open_wallet(&app, generation, &profile, &prompt)?;
            let signer = Keypair::from_secret(&wallet.solana_devnet_secret());
            drop(wallet);
            if signer.pubkey() != plan.payer {
                return Err(CHANGED.into());
            }
            if !network
                .blockhash_valid(&plan.blockhash)
                .map_err(|e| e.to_string())?
            {
                return Err(AGAIN.into());
            }
            let current = payments::current(&app, generation, &owner)?;
            if current.file != profile.file
                || current.solana_address() != Some(solana::text(&plan.payer))
            {
                return Err(CHANGED.into());
            }
            payments::available(&profile.file)?;
            let wire = solana::transaction(&signer, &[], &plan.instructions, plan.blockhash)
                .map_err(|e| e.to_string())?;
            check_session(app, generation)?;
            let receipt = broadcast(
                &network,
                &record,
                &wire,
                solana::text(&plan.recipient),
                plan.amount,
                Some(plan.asset),
                plan.last_valid_height,
            )?;
            Ok(serde_json::json!(receipt))
        }
    }
}
