//! Recent transactions mentioning the owner or one of their accounts for the selected mint.
use super::{FRESH, MAINNET_LOCK_PROGRAM, Pubkey, Rpc, SYSTEM_PROGRAM, Solana, devnet_pool, text};
use crate::{book::MAINNET_BOOK_PROGRAM, order::MAINNET_ORDER_PROGRAM};
use anyhow::{Result, anyhow};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

const RECENT: usize = 8;
const MAX_TOKEN_ACCOUNTS: usize = 8;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Signature {
    signature: String,
    slot: u64,
    block_time: Option<u64>,
    err: Option<Value>,
    confirmation_status: Option<String>,
}

pub struct HistoryEntry {
    pub signature: String,
    pub time: Option<u64>,
    pub failed: bool,
    pub finalized: bool,
    pub movement: Option<Movement>,
}

pub enum Movement {
    Sol { units: i128, peer: String },
    /// `peer` is the other wallet of a plain payment, None for anything else.
    Token { units: i128, peer: Option<String> },
    PoolSwap { sol: i128, token: i128 },
}

/// What SOL was for when it moved to or from the Exchange: "buy" went out to
/// pay for ORN, "exchange" came in (for ORN sold, or back from an order).
/// `paid` are the one-time addresses this wallet paid its orders through.
pub fn trade(peer: &str, sent: bool, paid: &HashSet<String>) -> Option<&'static str> {
    let programs = [Some(MAINNET_LOCK_PROGRAM), MAINNET_ORDER_PROGRAM, MAINNET_BOOK_PROGRAM];
    match sent {
        true => paid.contains(peer).then_some("buy"),
        false => (paid.contains(peer) || programs.contains(&Some(peer))).then_some("exchange"),
    }
}

pub struct History {
    pub entries: Vec<HistoryEntry>,
    pub next: Option<String>,
    pub incomplete: bool,
}

impl Solana {
    /// Read a submitted wallet transaction directly while the address history is being indexed.
    pub fn confirmed_transaction(&self, owner: &Pubkey, signature: &str) -> Result<Option<HistoryEntry>> {
        anyhow::ensure!(
            signature.len() <= 88 && bs58::decode(signature).into_vec()?.len() == 64,
            "Invalid transaction signature"
        );
        let response =
            self.answers(|rpc| rpc.call("getTransaction", transaction_params(signature), None))?;
        let tx = &response[0];
        if !tx["meta"].is_object() {
            return Ok(None);
        }
        let owner = text(owner);
        let payer = &tx["transaction"]["message"]["accountKeys"][0]["pubkey"];
        anyhow::ensure!(
            payer.as_str() == Some(&owner),
            "The transaction belongs to another wallet."
        );
        let failed = !tx["meta"]["err"].is_null();
        let movement = if failed {
            None
        } else {
            transfer(tx, &owner, self.usdc, &[])
        };
        Ok(Some(HistoryEntry {
            signature: signature.to_owned(),
            time: tx["blockTime"].as_u64(),
            finalized: false,
            failed,
            movement,
        }))
    }

    pub fn recent_history(&self, owner: &Pubkey, mint: &Pubkey) -> Result<History> {
        self.history_before(owner, mint, None)
    }

    /// Paginate by the last signature examined, even when the page contained
    /// only failed transactions or movements of another token.
    pub fn history_before(&self, owner: &Pubkey, mint: &Pubkey, before: Option<&str>) -> Result<History> {
        if let Some(id) = before {
            anyhow::ensure!(id.len() <= 88 && bs58::decode(id).into_vec()?.len() == 64, "Invalid cursor");
        }
        let (owner, mint) = (text(owner), text(mint));
        // A token deposit may mention only the receiving token account, never
        // its owner. Not every free service lists token accounts (publicnode
        // wants a paid token for it), so they come from the first that does.
        let (accounts, incomplete) = match self.first(|rpc| token_accounts(rpc, &owner, &mint)) {
            Ok(found) => found,
            Err(_) => (Vec::new(), true),
        };
        let mut addresses = vec![owner.clone()];
        addresses.extend(accounts);
        // The first service that answers is enough: asking the rest only
        // made history slower.
        let mut last = None;
        for rpc in &self.rpcs {
            match recent(self, rpc, &owner, &mint, &addresses, incomplete, before) {
                Ok(history) => return Ok(history),
                Err(error) => last = Some(error),
            }
        }
        Err(last.unwrap_or_else(|| anyhow!("no history response")))
    }
}

/// The owner's token accounts for `mint`, at most [`MAX_TOKEN_ACCOUNTS`], and
/// whether there are more.
fn token_accounts(rpc: &Rpc, owner: &str, mint: &str) -> Result<(Vec<String>, bool)> {
    let result = rpc.call(
        "getTokenAccountsByOwner",
        json!([owner, {"mint": mint}, {"commitment":"confirmed","encoding":"jsonParsed"}]),
        Some(FRESH),
    )?;
    let accounts = result["value"]
        .as_array()
        .ok_or_else(|| anyhow!("missing token accounts"))?;
    let listed = accounts
        .iter()
        .take(MAX_TOKEN_ACCOUNTS)
        .map(|account| {
            account["pubkey"]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| anyhow!("missing token address"))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((listed, accounts.len() > MAX_TOKEN_ACCOUNTS))
}

/// `ask` of every item at the same time, the answers in the items' order.
/// Solana's own service takes 2 to 10 seconds for each answer about
/// history, so one after another they add up to a minute and more. There are
/// never more than [`MAX_TOKEN_ACCOUNTS`] + 1 at once.
fn at_once<I: Sync, T: Send>(items: &[I], ask: impl Fn(&I) -> T + Sync) -> Vec<T> {
    let ask = &ask;
    std::thread::scope(|scope| {
        let asked: Vec<_> = items.iter().map(|item| scope.spawn(move || ask(item))).collect();
        asked.into_iter().map(|one| one.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
    })
}

fn transaction_params(signature: &str) -> Value {
    json!([signature, {"encoding":"jsonParsed","commitment":"confirmed","maxSupportedTransactionVersion":1}])
}

/// `addresses` is the owner, then their token accounts for `mint`. `rpc`
/// lists what happened; a transaction it can't show is asked of the others.
fn recent(
    network: &Solana,
    rpc: &Rpc,
    owner: &str,
    mint: &str,
    addresses: &[String],
    mut incomplete: bool,
    before: Option<&str>,
) -> Result<History> {
    let mut signatures = Vec::new();
    let mut responded = false;
    let mut options = json!({"limit": RECENT, "commitment":"confirmed"});
    if let Some(id) = before {
        options["before"] = json!(id);
    }
    let pages = at_once(addresses, |address| {
        rpc.call(
            "getSignaturesForAddress",
            json!([address, options]),
            Some(FRESH),
        )
        .and_then(|value| Ok(serde_json::from_value::<Vec<Signature>>(value)?))
    });
    for page in pages {
        match page {
            Ok(rows) => {
                responded = true;
                signatures.extend(rows);
            }
            Err(_) => incomplete = true,
        }
    }
    anyhow::ensure!(responded, "Solana activity is unavailable");
    // Preserve the RPC's newest-first ordering within each slot.
    signatures.sort_by_key(|entry| std::cmp::Reverse(entry.slot));
    let mut seen = HashSet::new();
    signatures.retain(|s| seen.insert(s.signature.clone()));
    signatures.truncate(RECENT);
    let finalized = |sig: &Signature| sig.confirmation_status.as_deref() == Some("finalized");
    // None for a failed transaction: it moved nothing, so it isn't read.
    let transactions = at_once(&signatures, |sig| {
        sig.err.is_none().then(|| {
            let fresh = if finalized(sig) { Duration::from_secs(300) } else { FRESH };
            let ask = |rpc: &Rpc| {
                let tx = rpc.call("getTransaction", transaction_params(&sig.signature), Some(fresh)).ok()?;
                tx["meta"].is_object().then_some(tx)
            };
            ask(rpc).or_else(|| network.rpcs.iter().filter(|other| other.base != rpc.base).find_map(ask))
        })
    });
    let mut entries = Vec::new();
    for (sig, tx) in signatures.into_iter().zip(transactions) {
        let movement = match &tx {
            None => None,
            Some(Some(tx)) => transfer(tx, owner, mint, &addresses[1..]),
            Some(None) => {
                incomplete = true;
                None
            }
        };
        entries.push(HistoryEntry {
            finalized: finalized(&sig),
            signature: sig.signature,
            time: sig.block_time,
            failed: tx.is_none(),
            movement,
        });
    }
    let next = entries.last()
        .filter(|e| entries.len() == RECENT && Some(e.signature.as_str()) != before)
        .map(|e| e.signature.clone());
    Ok(History {
        next,
        entries,
        incomplete,
    })
}

fn transfer(tx: &Value, owner: &str, mint: &str, accounts: &[String]) -> Option<Movement> {
    let message = &tx["transaction"]["message"];
    let keys = message["accountKeys"].as_array()?;
    let token_total = |balances: &Value| -> Option<i128> {
        let mut total = 0_i128;
        for balance in balances.as_array()? {
            if balance["mint"].as_str() != Some(mint) {
                continue;
            }
            let owned = match balance["owner"].as_str() {
                Some(address) => address == owner,
                None => {
                    let index = usize::try_from(balance["accountIndex"].as_u64()?).ok()?;
                    let address = keys.get(index)?["pubkey"].as_str()?;
                    accounts.iter().any(|a| a == address)
                }
            };
            if owned {
                total += i128::from(
                    balance["uiTokenAmount"]["amount"]
                        .as_str()?
                        .parse::<u64>()
                        .ok()?,
                );
            }
        }
        Some(total)
    };
    if let (Some(pre), Some(post)) = (
        token_total(&tx["meta"]["preTokenBalances"]),
        token_total(&tx["meta"]["postTokenBalances"]),
    ) && pre != post
    {
        let token = post - pre;
        if mint == devnet_pool::USDC
            && let Some(sol) = swapped_sol(tx, owner, token)
        {
            return Some(Movement::PoolSwap { sol, token });
        }
        if mint != devnet_pool::USDC
            && let Some(sol) = traded_sol(tx, owner, token)
        {
            return Some(Movement::PoolSwap { sol, token });
        }
        return Some(Movement::Token { units: token, peer: token_peer(tx, owner, mint, token) });
    }
    // SOL a program paid back to this wallet, in a transaction someone else
    // paid for: an Orien buy order's refund, a swap lock's leftovers. Shown
    // as received from that program.
    if let Some(returned) = returned_sol(tx, owner) {
        return Some(returned);
    }
    // Only label a simple System transfer as sent/received. Fees, rent changes
    // and arbitrary program calls should never appear as payments.
    let mut instructions = message["instructions"].as_array()?.iter().filter(|ix| {
        ix["programId"].as_str() != Some("ComputeBudget111111111111111111111111111111")
    });
    let ix = instructions.next()?;
    if instructions.next().is_some()
        || ix["programId"].as_str()? != text(&SYSTEM_PROGRAM)
        || ix["parsed"]["type"].as_str()? != "transfer"
    {
        return None;
    }
    let info = &ix["parsed"]["info"];
    let (source, destination) = (info["source"].as_str()?, info["destination"].as_str()?);
    let amount = i128::from(info["lamports"].as_u64()?);
    if destination == source || amount == 0 {
        return None;
    }
    let (units, peer) = if source == owner {
        (-amount, destination)
    } else if destination == owner {
        (amount, source)
    } else {
        return None;
    };
    Some(Movement::Sol {
        units,
        peer: peer.to_owned(),
    })
}

/// Who sent `owner` these tokens, or got them from it. Only for a payment: a
/// swap moves another token of the owner's too, or is paid for by whoever
/// receives. One payer may pay many at once, as senders of dust do.
fn token_peer(tx: &Value, owner: &str, mint: &str, units: i128) -> Option<String> {
    let mut moved: BTreeMap<(&str, &str), i128> = BTreeMap::new();
    for (side, sign) in [("preTokenBalances", -1), ("postTokenBalances", 1)] {
        for balance in tx["meta"][side].as_array()? {
            let amount = balance["uiTokenAmount"]["amount"].as_str()?.parse::<u64>().ok()?;
            *moved.entry((balance["mint"].as_str()?, balance["owner"].as_str()?)).or_default() += sign * i128::from(amount);
        }
    }
    moved.retain(|_, units| *units != 0);
    let payer = tx["transaction"]["message"]["accountKeys"][0]["pubkey"].as_str()?;
    if (units > 0 && payer == owner) || moved.keys().any(|(of, _)| *of != mint) {
        return None;
    }
    let mut others = moved.iter().filter(|((_, who), change)| *who != owner && (**change < 0) == (units > 0));
    let ((_, peer), change) = others.next()?;
    let whole = if units > 0 { -change >= units } else { *change == -units };
    (others.next().is_none() && whole).then(|| (*peer).to_owned())
}

fn returned_sol(tx: &Value, owner: &str) -> Option<Movement> {
    let message = &tx["transaction"]["message"];
    let keys = message["accountKeys"].as_array()?;
    let index = keys.iter().position(|k| k["pubkey"].as_str() == Some(owner))?;
    if index == 0 {
        return None;
    }
    let meta = &tx["meta"];
    let change = i128::from(meta["postBalances"][index].as_u64()?) - i128::from(meta["preBalances"][index].as_u64()?);
    if change <= 0 {
        return None;
    }
    // Only a single program call that isn't the System Program's: a plain
    // transfer is labelled as one below.
    let mut calls = message["instructions"].as_array()?.iter().filter(|ix| ix["programId"].as_str() != Some("ComputeBudget111111111111111111111111111111"));
    let program = calls.next()?["programId"].as_str()?;
    if calls.next().is_some() || program == text(&SYSTEM_PROGRAM) {
        return None;
    }
    Some(Movement::Sol { units: change, peer: program.to_owned() })
}

// A swap on Solana's main network, through any route: the wallet paid for
// the transaction itself, and its SOL (fee aside) moved the other way from
// its USDC. A USDC payment never looks like this: the sender's SOL only
// falls, the receiver's doesn't move.
fn traded_sol(tx: &Value, owner: &str, token: i128) -> Option<i128> {
    let keys = tx["transaction"]["message"]["accountKeys"].as_array()?;
    if keys.first()?["pubkey"].as_str()? != owner {
        return None;
    }
    let meta = &tx["meta"];
    let before = i128::from(meta["preBalances"][0].as_u64()?);
    let after = i128::from(meta["postBalances"][0].as_u64()?);
    let sol = after - before + i128::from(meta["fee"].as_u64()?);
    ((token > 0 && sol < 0) || (token < 0 && sol > 0)).then_some(sol)
}

// Native SOL passes through a temporary wrapped-SOL account. Its transfer
// inside the pool instruction excludes the fee and any token-account deposit.
fn swapped_sol(tx: &Value, owner: &str, token: i128) -> Option<i128> {
    let instructions = tx["transaction"]["message"]["instructions"].as_array()?;
    let (index, swap) = instructions.iter().enumerate().find(|(_, ix)| {
        ix["programId"] == devnet_pool::PROGRAM
            && ix["accounts"][0] == owner
            && ix["accounts"][3] == devnet_pool::POOL
    })?;
    let accounts = &swap["accounts"];
    let paying_sol = token > 0;
    let (native, vault, native_mint, usd_mint) = if paying_sol {
        (4, 6, 10, 11)
    } else {
        (5, 7, 11, 10)
    };
    if accounts[native_mint] != devnet_pool::WRAPPED_SOL || accounts[usd_mint] != devnet_pool::USDC
    {
        return None;
    }
    let temporary = accounts[native].as_str()?;
    // A swap of persistent wrapped tokens is distinct from a native SOL payment.
    if !instructions[..index].iter().any(|ix| {
        ix["programId"] == devnet_pool::TOKEN
            && ix["parsed"]["type"] == "initializeAccount3"
            && ix["parsed"]["info"]["account"] == temporary
            && ix["parsed"]["info"]["mint"] == devnet_pool::WRAPPED_SOL
            && ix["parsed"]["info"]["owner"] == owner
    }) || !instructions[index + 1..].iter().any(|ix| {
        ix["programId"] == devnet_pool::TOKEN
            && ix["parsed"]["type"] == "closeAccount"
            && ix["parsed"]["info"]["account"] == temporary
            && ix["parsed"]["info"]["destination"] == owner
    }) {
        return None;
    }
    let vault = accounts[vault].as_str()?;
    let (source, destination) = if paying_sol {
        (temporary, vault)
    } else {
        (vault, temporary)
    };
    let group = tx["meta"]["innerInstructions"]
        .as_array()?
        .iter()
        .find(|g| g["index"].as_u64() == Some(index as u64))?;
    let transfer = group["instructions"].as_array()?.iter().find(|ix| {
        let info = &ix["parsed"]["info"];
        ix["programId"] == devnet_pool::TOKEN
            && ix["parsed"]["type"] == "transferChecked"
            && info["source"] == source
            && info["destination"] == destination
            && info["mint"] == devnet_pool::WRAPPED_SOL
    })?;
    let units = i128::from(
        transfer["parsed"]["info"]["tokenAmount"]["amount"]
            .as_str()?
            .parse::<u64>()
            .ok()?,
    );
    Some(if paying_sol { -units } else { units })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pretend service that takes `slow` over every answer: eight payments
    /// of 1 to 8 lamports to "alice", newest first, the third one failed.
    /// With `lists_only` it has no transactions to show.
    fn slow_service(slow: Duration, lists_only: bool) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                std::thread::spawn(move || {
                    let (mut request, mut chunk) = (Vec::new(), [0u8; 2048]);
                    let asked: Value = loop {
                        match stream.read(&mut chunk) {
                            Ok(0) | Err(_) => return,
                            Ok(read) => request.extend_from_slice(&chunk[..read]),
                        }
                        let text = String::from_utf8_lossy(&request);
                        if let Some((_, body)) = text.split_once("\r\n\r\n")
                            && let Ok(asked) = serde_json::from_str(body)
                        {
                            break asked;
                        }
                    };
                    std::thread::sleep(slow);
                    let result = if asked["method"] == "getSignaturesForAddress" {
                        (1..=8_u64)
                            .map(|n| json!({"signature": n.to_string(), "slot": 100 - n, "blockTime": 1_000 - n,
                                "err": if n == 3 { json!("failed") } else { Value::Null }, "confirmationStatus": "finalized"}))
                            .collect()
                    } else if lists_only {
                        Value::Null
                    } else {
                        let lamports: u64 = asked["params"][0].as_str().unwrap().parse().unwrap();
                        json!({"transaction":{"message":{"accountKeys":[{"pubkey":"bob"},{"pubkey":"alice"}],
                            "instructions":[{"programId":text(&SYSTEM_PROGRAM),"parsed":{"type":"transfer",
                            "info":{"source":"bob","destination":"alice","lamports":lamports}}}]}},
                            "meta":{"fee":5000,"preBalances":[9,0],"postBalances":[0,9],"preTokenBalances":[],"postTokenBalances":[]}})
                    };
                    let body = json!({"jsonrpc":"2.0","id":1,"result":result}).to_string();
                    let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                });
            }
        });
        at
    }

    #[test]
    fn sol_of_a_trade_is_told_from_a_payment() {
        let paid = HashSet::from(["one-time".to_owned()]);
        assert_eq!(trade("one-time", true, &paid), Some("buy"));
        assert_eq!(trade("one-time", false, &paid), Some("exchange"));
        assert_eq!(trade(MAINNET_LOCK_PROGRAM, false, &paid), Some("exchange"));
        assert_eq!(trade(MAINNET_BOOK_PROGRAM.unwrap(), false, &paid), Some("exchange"));
        assert_eq!(trade("alice", false, &paid), None);
        assert_eq!(trade("alice", true, &paid), None);
    }

    #[test]
    fn a_slow_service_is_asked_for_every_transaction_at_once() {
        let slow = Duration::from_millis(400);
        let network = Solana::with(&[&slow_service(slow, false)], None);
        let began = std::time::Instant::now();
        let history = recent(&network, &network.rpcs[0], "alice", "mint", &["alice".into(), "tokens".into()], false, None).unwrap();
        // Two answers' time (the lists, then the transactions), not nine.
        assert!(began.elapsed() < slow * 5, "took {:?}", began.elapsed());
        assert!(!history.incomplete);
        assert_eq!(history.next.as_deref(), Some("8"));
        let shown: Vec<_> = history.entries.iter()
            .map(|e| (e.signature.as_str(), e.failed, match e.movement { Some(Movement::Sol { units, .. }) => units, _ => 0 }))
            .collect();
        assert_eq!(shown, [("1", false, 1), ("2", false, 2), ("3", true, 0), ("4", false, 4),
            ("5", false, 5), ("6", false, 6), ("7", false, 7), ("8", false, 8)]);
    }

    #[test]
    fn a_transaction_one_service_cannot_show_is_asked_of_another() {
        let (lists, whole) = (slow_service(Duration::ZERO, true), slow_service(Duration::ZERO, false));
        let read = |network: &Solana| recent(network, &network.rpcs[0], "alice", "mint", &["alice".into()], false, None).unwrap();
        let history = read(&Solana::with(&[&lists, &whole], None));
        assert!(!history.incomplete);
        assert!(history.entries.iter().all(|e| e.failed || e.movement.is_some()));
        assert!(read(&Solana::with(&[&lists], None)).incomplete);
    }

    #[test]
    fn a_mainnet_swap_is_shown_as_one_and_a_usdc_payment_is_not() {
        let tx = |payer: &str, pre: u64, post: u64| json!({"transaction":{"message":{"accountKeys":[{"pubkey":payer}]}},
            "meta":{"fee":5000,"preBalances":[pre],"postBalances":[post]}});
        // Paid 0.01 SOL (and the fee) for USDC.
        assert_eq!(traded_sol(&tx("me", 50_000_000, 39_995_000), "me", 720_000), Some(-10_000_000));
        // Sold USDC for SOL.
        assert_eq!(traded_sol(&tx("me", 10_000_000, 19_995_000), "me", -720_000), Some(10_000_000));
        // Sent USDC: only the fee left.
        assert_eq!(traded_sol(&tx("me", 10_000_000, 9_995_000), "me", -720_000), None);
        // Received USDC from someone who paid.
        assert_eq!(traded_sol(&tx("them", 10_000_000, 9_995_000), "me", 720_000), None);
    }

    #[test]
    fn reports_the_transfer_amount_without_fees_and_does_not_invent_payments() {
        let mut tx = json!({"transaction":{"message":{"accountKeys":[{"pubkey":"alice"},{"pubkey":"bob"}],
            "instructions":[{"programId":text(&SYSTEM_PROGRAM),"parsed":{"type":"transfer",
            "info":{"source":"alice","destination":"bob","lamports":123456789}}}]}},
            "meta":{"fee":5000, "preTokenBalances":[], "postTokenBalances":[]}});
        assert!(
            matches!(transfer(&tx, "alice", "mint", &[]), Some(Movement::Sol { units: -123456789, peer }) if peer == "bob")
        );
        assert!(matches!(
            transfer(&tx, "bob", "mint", &[]),
            Some(Movement::Sol {
                units: 123456789,
                ..
            })
        ));
        tx["transaction"]["message"]["instructions"][0]["parsed"]["type"] = json!("createAccount");
        assert!(transfer(&tx, "alice", "mint", &[]).is_none());
    }

    #[test]
    fn token_changes_follow_the_owner_across_opened_and_closed_token_accounts() {
        let tx = json!({"transaction":{"message":{"accountKeys":[{"pubkey":"token-a"},{"pubkey":"token-b"}]}},
            "meta":{"preTokenBalances":[{"owner":"alice","mint":"mint","accountIndex":0,"uiTokenAmount":{"amount":"9200000"}}],
            "postTokenBalances":[{"owner":"bob","mint":"mint","accountIndex":1,"uiTokenAmount":{"amount":"9200000"}}]}});
        assert!(matches!(
            transfer(&tx, "alice", "mint", &[]),
            Some(Movement::Token { units: -9200000, peer: Some(peer) }) if peer == "bob"
        ));
        assert!(matches!(
            transfer(&tx, "bob", "mint", &[]),
            Some(Movement::Token { units: 9200000, peer: Some(peer) }) if peer == "alice"
        ));
        assert!(transfer(&tx, "alice", "other", &[]).is_none());
    }

    #[test]
    fn a_token_payment_names_who_sent_it_but_a_swap_names_nobody() {
        let held = |who: &str, mint: &str, amount: u64| json!({"owner":who,"mint":mint,"accountIndex":0,"uiTokenAmount":{"amount":amount.to_string()}});
        let tx = |payer: &str, pre: Vec<Value>, post: Vec<Value>| json!({"transaction":{"message":{"accountKeys":[{"pubkey":payer}]}},
            "meta":{"preTokenBalances":pre,"postTokenBalances":post}});
        let peer = |tx: &Value, units| token_peer(tx, "alice", "usdc", units);
        // Dust goes to many wallets at once.
        let dust = tx("scam", vec![held("scam", "usdc", 900)],
            vec![held("scam", "usdc", 700), held("alice", "usdc", 100), held("carol", "usdc", 100)]);
        assert_eq!(peer(&dust, 100).as_deref(), Some("scam"));
        let swap = tx("relayer", vec![held("pool", "usdc", 900), held("pool", "sol", 5)],
            vec![held("pool", "usdc", 800), held("pool", "sol", 6), held("alice", "usdc", 100)]);
        assert_eq!(peer(&swap, 100), None);
        let bought = tx("alice", vec![held("pool", "usdc", 900)], vec![held("pool", "usdc", 800), held("alice", "usdc", 100)]);
        assert_eq!(peer(&bought, 100), None);
        // Several were paid: no single one to name.
        let split = tx("alice", vec![held("alice", "usdc", 200)], vec![held("bob", "usdc", 100), held("carol", "usdc", 100)]);
        assert_eq!(peer(&split, -200), None);
    }
}
