//! SOL and USDC share one mainnet account and outstanding receipt with 1.x.
//! Keep the exact quoted transaction in Rust until its one-time approval.
use crate::{authenticate, check_session, payments};
use std::sync::Mutex;
use tauri::AppHandle;

include!("../../../src/solana_send/transfer.rs");

fn receipt_path(dir: &Path, owner: &str) -> PathBuf {
    dir.join("solana-sends-v1").join(owner)
}

struct Review {
    generation: u64,
    plan: Prepared,
    quote: DevnetQuote,
}

static REVIEW: Mutex<Option<Review>> = Mutex::new(None);
const AGAIN: &str = "This quote expired. Review the payment again.";
const CHANGED: &str = "The wallet changed. Open Send again.";

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Setup,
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
    let result =
        tauri::async_runtime::spawn_blocking(move || run(task, generation, owner, request))
            .await
            .map_err(|_| "Check the transfer status in Send before trying again.")?;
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
    match request {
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
