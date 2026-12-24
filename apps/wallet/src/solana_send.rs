//! SOL and USDC transfers for the wallet's built-in Solana account.

#[path = "solana_send/conversion.rs"]
mod conversion;
#[path = "solana_swap.rs"]
pub mod swap;

use orien_net::unlock::Signing;
use std::sync::Mutex;
use tauri::AppHandle;

include!("solana_send/transfer.rs");

// Serialize approval and receipt writes. A second submission cannot reuse a
// reviewed transfer or get ahead of an unresolved one.
static REVIEW: Mutex<Option<Prepared>> = Mutex::new(None);

/// Kept apart per network, so a test-network receipt is never looked up on
/// Solana itself.
fn receipt_path(dir: &Path, owner: &str) -> PathBuf {
    let folder = if crate::solswaps::cluster() == "devnet" { "solana-devnet-sends-v1" } else { "solana-sends-v1" };
    dir.join(folder).join(owner)
}

fn active_wallet(app: &AppHandle, expected: &str) -> Result<(PathBuf, PathBuf, String), String> {
    let dir = crate::folder(app)?;
    let path = crate::wallet_file(&dir).ok_or("No wallet is open.")?;
    let owner = crate::peek(&path)?.0.to_string();
    if expected != owner {
        return Err("The open wallet changed. Open Send again.".into());
    }
    Ok((dir, path, owner))
}

fn prepare(
    review: &mut Option<Prepared>,
    network: &Solana,
    dir: &Path,
    path: &Path,
    owner: String,
    to: &str,
    asset: SendAsset,
    amount: Option<&str>,
) -> Result<DevnetQuote, String> {
    let address = owner.clone();
    prepare_transfer(review, network, dir, || crate::assets::devnet_address(dir, path, &address, None), owner, to, asset, amount)
}

#[tauri::command]
pub async fn solana_devnet_quote(app: AppHandle, wallet_address: String, to: String, amount: String, maximum: Option<bool>, asset: Option<SendAsset>) -> Result<DevnetQuote, String> {
    let (dir, path, owner) = active_wallet(&app, &wallet_address)?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut review = REVIEW.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        prepare(&mut review, &crate::solswaps::network().first_answer(), &dir, &path, owner, &to, asset.unwrap_or(SendAsset::Sol), if maximum == Some(true) { None } else { Some(&amount) })
    })
    .await
    .map_err(|error| error.to_string())?
}

fn approve(
    review: &mut Option<Prepared>,
    network: &Solana,
    dir: &Path,
    path: &Path,
    owner: &str,
    quote_id: u64,
    password: Option<&str>,
) -> Result<DevnetReceipt, String> {
    let plan = review.as_ref().filter(|plan| plan.id == quote_id && plan.owner == owner).ok_or("review: again")?;
    let record = receipt_path(dir, owner);
    if refresh_receipt(network, &record)?.is_some_and(|receipt| receipt.state.unresolved()) {
        return Err("A previous Solana transfer is still pending. Check its status from Send.".into());
    }
    let Signing::Here(wallet) = crate::open_signing(path, password)? else { return Err("password: needed".into()) };
    if wallet.address().to_string() != owner {
        return Err("The open wallet changed. Open Send again.".into());
    }
    let signer = Keypair::from_secret(&wallet.solana_devnet_secret());
    if signer.pubkey() != plan.payer {
        return Err("The Solana address on this device doesn’t match this wallet.".into());
    }
    if !network.blockhash_valid(&plan.blockhash).map_err(|error| error.to_string())? {
        return Err("review: again".into());
    }
    let wire = solana::transaction(&signer, &[], &plan.instructions, plan.blockhash).map_err(|error| error.to_string())?;
    let receipt = broadcast(network, &record, &wire, solana::text(&plan.recipient), plan.amount.clone(), Some(plan.asset), plan.last_valid_height)?;
    *review = None;
    Ok(receipt)
}

#[tauri::command]
pub async fn solana_devnet_send(app: AppHandle, wallet_address: String, quote_id: u64, password: Option<String>) -> Result<DevnetReceipt, String> {
    let (dir, path, owner) = active_wallet(&app, &wallet_address)?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut review = REVIEW.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        approve(&mut review, &crate::solswaps::network().first_answer(), &dir, &path, &owner, quote_id, password.as_deref())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn solana_devnet_receipt(app: AppHandle, wallet_address: String) -> Result<Option<DevnetReceipt>, String> {
    let (dir, _, owner) = active_wallet(&app, &wallet_address)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _review = REVIEW.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        refresh_receipt(&crate::solswaps::network().first_answer(), &receipt_path(&dir, &owner))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use orien_net::keys::Wallet;
    use serde_json::{Value, json};
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    #[test]
    fn sends_solana_is_sure_to_refuse_are_stopped() {
        const LEAST: u64 = 890_880;
        const FEE: u64 = 5_000;
        let empty = |balance, units| sure_to_fail(balance, units, FEE, 0, LEAST);
        // The transfer that failed on 24 December 2026: 0.00010855 SOL left.
        let had = 1_069_113_550;
        assert_eq!(empty(had, 1_069_000_000).unwrap(), "This leaves too little SOL in your wallet. Press Max to send it all, or send 1.06821767 SOL or less.");
        // The amount it offers goes through, and one lamport more doesn't.
        assert_eq!(empty(had, 1_068_217_670), None);
        assert!(empty(had, 1_068_217_671).is_some());
        // Max leaves nothing, which Solana allows.
        assert_eq!(empty(had, had - FEE), None);
        assert!(empty(had, had - FEE - 1).is_some());
        // An empty wallet can't be given less than the least, others can.
        assert_eq!(empty(had, LEAST - 1).unwrap(), "That wallet is empty. Send it at least 0.00089088 SOL.");
        assert_eq!(empty(had, LEAST), None);
        assert_eq!(sure_to_fail(had, 1, FEE, LEAST, LEAST), None);
        // No smaller amount would do either: only Max is offered.
        assert_eq!(empty(1_500_000, 1_000_000).unwrap(), "This leaves too little SOL in your wallet. Press Max to send it all.");
        assert_eq!(sure_to_fail(LEAST, 1_000, FEE, LEAST, LEAST).unwrap(), "This leaves too little SOL in your wallet. Press Max to send it all.");
    }

    #[test]
    fn reviews_once_and_recovers_an_unacknowledged_transfer() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let recipient = solana::text(&Keypair::random().pubkey());
        let paid = recipient.clone();
        let worker = std::thread::spawn(move || {
            let mut message = String::new();
            loop {
                let (stream, _) = listener.accept().unwrap();
                let mut input = BufReader::new(stream);
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    assert_ne!(input.read_line(&mut line).unwrap(), 0);
                    if line == "\r\n" { break; }
                    if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                input.read_exact(&mut body).unwrap();
                let request: Value = serde_json::from_slice(&body).unwrap();
                let method = request["method"].as_str().unwrap();
                let result = match method {
                    "getAccountInfo" => json!({ "value": null }),
                    "getBalance" if request["params"][0] == paid => json!({ "value": 0 }),
                    "getBalance" => json!({ "value": 2_000_000_000_u64 }),
                    "getLatestBlockhash" => json!({ "value": { "blockhash": solana::text(&[7; 32]), "lastValidBlockHeight": 99 } }),
                    "getMinimumBalanceForRentExemption" => json!(890_880),
                    "getFeeForMessage" => {
                        message = request["params"][0].as_str().unwrap().to_string();
                        json!({ "value": 5_000 })
                    }
                    "isBlockhashValid" => json!({ "value": true }),
                    "sendTransaction" => {
                        let wire = STANDARD.decode(request["params"][0].as_str().unwrap()).unwrap();
                        assert_eq!(&wire[65..], STANDARD.decode(&message).unwrap());
                        Value::Null
                    }
                    "getSignatureStatuses" => json!({ "value": [{ "confirmationStatus": "finalized", "err": null }] }),
                    _ => unreachable!(),
                };
                let body = if method == "sendTransaction" {
                    json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": -32000, "message": "response lost" } })
                } else {
                    json!({ "jsonrpc": "2.0", "id": 1, "result": result })
                }.to_string();
                write!(input.get_mut(), "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
                if method == "getSignatureStatuses" { break; }
            }
        });

        let dir = std::env::temp_dir().join(format!("orien-devnet-send-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("test-wallet");
        let mut wallet = Wallet::create(&path).unwrap();
        let owner = wallet.address().to_string();
        let _ = crate::assets::devnet_address(&dir, &path, &owner, None).unwrap();
        wallet.set_password(Some("fixture-password")).unwrap();
        let network = Solana::with(&[&url], None);
        let mut review = None;
        let quote = prepare(&mut review, &network, &dir, &path, owner.clone(), &recipient, SendAsset::Sol, Some("1.25")).unwrap();
        assert_eq!(quote.fee, "0.000005");
        assert_eq!(quote.total, "1.250005");
        assert_eq!(quote.after, "0.749995");
        // Sends Solana is sure to refuse never get as far as a review.
        let mut refused = |amount| prepare(&mut review, &network, &dir, &path, owner.clone(), &recipient, SendAsset::Sol, Some(amount)).err().unwrap();
        assert_eq!(refused("1.9999"), "This leaves too little SOL in your wallet. Press Max to send it all, or send 1.99910412 SOL or less.");
        assert_eq!(refused("0.0005"), "That wallet is empty. Send it at least 0.00089088 SOL.");
        assert!(review.is_none());
        let quote = prepare(&mut review, &network, &dir, &path, owner.clone(), &recipient, SendAsset::Sol, None).unwrap();
        assert_eq!(quote.amount, "1.999995");
        assert_eq!(quote.after, "0");
        assert!(approve(&mut review, &network, &dir, &path, &owner, quote.id, None).is_err());
        let sent = approve(&mut review, &network, &dir, &path, &owner, quote.id, Some("fixture-password")).unwrap();
        assert!(sent.state == State::Pending && !sent.acknowledged);
        assert!(approve(&mut review, &network, &dir, &path, &owner, quote.id, Some("fixture-password")).is_err());
        let found = refresh_receipt(&network, &receipt_path(&dir, &owner)).unwrap().unwrap();
        assert!(found.state == State::Finalized);
        assert_eq!(found.signature, sent.signature);
        worker.join().unwrap();
        fs::remove_dir_all(&dir).unwrap();
    }
}

/// Payments that apps ask for, in SOL or USDC, from the wallet's own Solana
/// account. Kept apart from the Send screen's review, so one never replaces
/// the other; the pending receipt is shared, so neither can send while the
/// other's transfer is unresolved.
static APP_REVIEW: Mutex<Option<(Prepared, String)>> = Mutex::new(None);

/// Solana's Memo program: the app's note goes on Solana with the payment,
/// so its server can match the payment to an order.
const MEMO_PROGRAM: &str = "MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr";

/// A payment an app asked for, ready for the person to approve.
pub struct AppQuote {
    pub id: u64,
    /// The wallet's Solana address, which pays.
    pub from: String,
    pub amount: String,
    /// Solana's network fee, in SOL.
    pub fee: String,
    /// SOL set aside to open the receiver's USDC account, when it has none.
    pub deposit: Option<String>,
}

/// [`prepare`] for an app's payment, whose amount the person can't change:
/// there's no Max to press.
fn prepare_for_app(
    review: &mut Option<Prepared>,
    network: &Solana,
    dir: &Path,
    path: &Path,
    owner: String,
    to: &str,
    asset: SendAsset,
    amount: &str,
) -> Result<DevnetQuote, String> {
    prepare(review, network, dir, path, owner, to, asset, Some(amount))
        .map_err(|problem| if problem.starts_with(TOO_LITTLE_LEFT) { format!("{TOO_LITTLE_LEFT} Add some SOL first.") } else { problem })
}

/// Checks and prices a payment an app asked for.
pub fn app_quote(app: &AppHandle, to: &str, asset: SendAsset, amount: &str, memo: &str) -> Result<AppQuote, String> {
    let dir = crate::folder(app)?;
    let path = crate::wallet_file(&dir).ok_or("Make a wallet in Orien Wallet first.")?;
    let owner = crate::peek(&path)?.0.to_string();
    let network = crate::solswaps::network().first_answer();
    let mut slot = APP_REVIEW.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut review = None;
    let quote = prepare_for_app(&mut review, &network, &dir, &path, owner, to, asset, amount)?;
    let mut plan = review.ok_or("The payment couldn't be prepared.")?;
    if !memo.is_empty() {
        let program = solana::address(MEMO_PROGRAM).map_err(|error| error.to_string())?;
        plan.instructions.push(solana::Instruction { program, accounts: vec![], data: memo.as_bytes().to_vec() });
    }
    let from = solana::text(&plan.payer);
    *slot = Some((plan, memo.to_string()));
    Ok(AppQuote { id: quote.id, from, amount: quote.amount, fee: quote.fee, deposit: quote.account_deposit })
}

/// Sends a payment the person approved, and waits (up to a minute) for
/// Solana to confirm it: { currency, from, to, amount, fee, memo, signature,
/// state }. A blockhash that ran out while the person decided is fetched
/// again, for the same payment.
pub fn app_send(app: &AppHandle, quote_id: u64, password: Option<&str>) -> Result<serde_json::Value, String> {
    let dir = crate::folder(app)?;
    let path = crate::wallet_file(&dir).ok_or("No wallet is open.")?;
    let owner = crate::peek(&path)?.0.to_string();
    let network = crate::solswaps::network().first_answer();
    let mut slot = APP_REVIEW.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (plan, memo) = slot.take().filter(|(plan, _)| plan.id == quote_id).ok_or("The app stopped waiting.")?;
    let (asset, recipient, amount, payer) = (plan.asset, solana::text(&plan.recipient), plan.amount.clone(), plan.payer);
    let fee_was = network.fee_for_message(&payer, &plan.instructions, plan.blockhash).map(|fee| crate::money::show(fee.into())).unwrap_or_default();
    let mut review = Some(plan);
    let receipt = match approve(&mut review, &network, &dir, &path, &owner, quote_id, password) {
        Err(problem) if problem == "review: again" => {
            // The same payment, with a fresh blockhash.
            let mut again = None;
            let fresh = prepare_for_app(&mut again, &network, &dir, &path, owner.clone(), &recipient, asset, &amount)?;
            let mut plan = again.ok_or("The payment couldn't be prepared.")?;
            if !memo.is_empty() {
                let program = solana::address(MEMO_PROGRAM).map_err(|error| error.to_string())?;
                plan.instructions.push(solana::Instruction { program, accounts: vec![], data: memo.as_bytes().to_vec() });
            }
            let mut review = Some(plan);
            approve(&mut review, &network, &dir, &path, &owner, fresh.id, password)
        }
        Err(problem) if problem.starts_with("password:") => {
            // Kept, to try again with the password.
            *slot = review.map(|plan| (plan, memo));
            return Err(problem);
        }
        other => other,
    }?;
    drop(slot);
    let record = receipt_path(&dir, &owner);
    let mut state = receipt.state;
    for _ in 0..40 {
        if !state.unresolved() || state == State::Confirmed {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1500));
        if let Ok(Some(now)) = refresh_receipt(&network, &record) {
            state = now.state;
        }
    }
    match state {
        State::Failed => return Err("Solana refused the payment. Nothing was paid.".into()),
        State::Expired => return Err("The payment didn't reach Solana in time. Nothing was paid.".into()),
        _ => {}
    }
    Ok(serde_json::json!({
        "currency": match asset { SendAsset::Sol => "SOL", SendAsset::Usdc => "USDC", SendAsset::Usdt => "USDT" },
        "from": solana::text(&payer),
        "to": recipient,
        "amount": amount,
        "fee": fee_was,
        "memo": memo,
        "signature": receipt.signature,
        "state": match state { State::Finalized => "finalized", State::Confirmed => "confirmed", _ => "pending" },
    }))
}

/// Whether `to` is a Solana wallet address.
pub fn is_solana_wallet(to: &str) -> bool {
    solana::address(to).is_ok_and(|key| solana::is_wallet_key(&key))
}
