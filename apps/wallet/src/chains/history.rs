//! Read-only activity. Indexer data is never used for balances, signing or
//! settling a pending send. The host supplies the open wallet's addresses.
use super::*;
use orien_swap::solana::{self, Solana, history::Movement};

#[derive(Serialize, Default)]
pub(super) struct Page {
    entries: Vec<Transfer>,
    next: Option<String>,
    incomplete: bool,
    since: Option<u64>,
    through: Option<u64>,
}

#[derive(Serialize)]
struct Transfer {
    hash: String,
    time: u64,
    sent: bool,
    amount: String,
    peer: Option<String>,
    fee: Option<String>,
    finalized: bool,
    /// SOL of a trade on the Exchange: "buy" or "exchange" (`solana::history::trade`).
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<&'static str>,
}

pub(super) fn read(
    host: &impl Host,
    addresses: Option<Addresses>,
    chain: i64,
    unit: &str,
    cursor: Option<&str>,
) -> Result<Page> {
    ensure!(
        cursor.is_none_or(|s| !s.is_empty() && s.len() <= 88),
        OFFLINE
    );
    if chain == -1 {
        ensure!(
            matches!(unit, "SOL" | "USDC" | "USDT"),
            "Unsupported token."
        );
        let address = host.solana_address().ok_or(SETUP)?;
        let owner = solana::address(&address).map_err(|_| SETUP)?;
        let network = Solana::mainnet();
        let mint = solana::address(if unit == "USDT" {
            solana::devnet_usdc::MAINNET_USDT
        } else {
            network.usdc
        })
        .map_err(|_| OFFLINE)?;
        let history = network
            .history_before(&owner, &mint, cursor)
            .map_err(|_| OFFLINE)?;
        let mut page = Page {
            incomplete: history.incomplete,
            next: history.next,
            ..Page::default()
        };
        let paid = if unit == "SOL" { host.exchange_addresses() } else { HashSet::new() };
        for item in history.entries {
            if item.failed {
                continue;
            }
            let (units, peer) = match (unit, item.movement) {
                ("SOL", Some(Movement::Sol { units, peer })) => (units, Some(peer)),
                ("SOL", Some(Movement::PoolSwap { sol, .. })) => (sol, None),
                ("USDC" | "USDT", Some(Movement::Token { units, peer })) => (units, peer),
                ("USDC" | "USDT", Some(Movement::PoolSwap { token, .. })) => (token, None),
                _ => continue,
            };
            let Some(time) = item.time else {
                page.incomplete = true;
                continue;
            };
            page.entries.push(Transfer {
                hash: item.signature,
                time,
                sent: units < 0,
                note: peer.as_deref().filter(|_| unit == "SOL").and_then(|peer| solana::history::trade(peer, units < 0, &paid)),
                amount: show(units.unsigned_abs(), if unit == "SOL" { 9 } else { 6 }),
                peer,
                fee: None,
                finalized: item.finalized,
            });
        }
        return Ok(page);
    }
    let addresses = addresses.ok_or(SETUP)?;
    if chain == 0 {
        ensure!(unit == "BTC", "Unsupported token.");
        let mut path = format!("address/{}/txs/chain", addresses.bitcoin);
        if let Some(last) = cursor {
            ensure!(hex_id(last, 64), OFFLINE);
            path.push('/');
            path.push_str(last);
        }
        let rows: Vec<Value> = btc::get(&path)?.into_json().map_err(|_| OFFLINE)?;
        ensure!(rows.len() <= 25, OFFLINE);
        let mut page = Page::default();
        if rows.len() == 25 {
            page.next = Some(txid(&rows[24]["txid"], false)?);
        }
        for row in rows {
            match bitcoin_payment(&row, &addresses.bitcoin) {
                Ok(Some(entry)) => page.entries.push(entry),
                Ok(None) => (),
                Err(_) => page.incomplete = true,
            }
        }
        return Ok(page);
    }
    let net = evm::network(chain.try_into().map_err(|_| OFFLINE)?)?;
    evm_page(
        net,
        &addresses.evm.to_ascii_lowercase(),
        net.contract(unit)?,
        cursor,
    )
}

fn hex_id(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|c| c.is_ascii_hexdigit())
}
fn txid(value: &Value, evm: bool) -> Result<String> {
    let id = value.as_str().ok_or(OFFLINE)?;
    ensure!(
        hex_id(
            if evm {
                id.strip_prefix("0x").ok_or(OFFLINE)?
            } else {
                id
            },
            64
        ),
        OFFLINE
    );
    Ok(id.to_ascii_lowercase())
}
fn timestamp(time: Option<u64>) -> Result<u64> {
    time.filter(|t| (1..=253402300799).contains(t))
        .ok_or_else(|| OFFLINE.into())
}

// Esplora returns every input and output, including the wallet's change.
// With mixed ownership we cannot attribute the fee or infer a single peer.
fn bitcoin_payment(row: &Value, owner: &str) -> Result<Option<Transfer>> {
    ensure!(row["status"]["confirmed"] == true, OFFLINE);
    let mut spent = 0u128;
    let mut returned = 0u128;
    let mut senders = HashSet::new();
    let mut recipients = HashSet::new();
    for input in row["vin"].as_array().ok_or(OFFLINE)? {
        if input["is_coinbase"] == true {
            continue;
        }
        let prev = &input["prevout"];
        let value = prev["value"].as_u64().ok_or(OFFLINE)?;
        let address = prev["scriptpubkey_address"].as_str();
        if address == Some(owner) {
            spent += u128::from(value);
        } else {
            senders.insert(address);
        }
    }
    for output in row["vout"].as_array().ok_or(OFFLINE)? {
        let value = output["value"].as_u64().ok_or(OFFLINE)?;
        let address = output["scriptpubkey_address"].as_str();
        if address == Some(owner) {
            returned += u128::from(value);
        } else if value != 0 {
            recipients.insert(address);
        }
    }
    let sent = spent > returned;
    let mut amount = spent.abs_diff(returned);
    let fee = if sent && senders.is_empty() {
        let fee = u128::from(row["fee"].as_u64().ok_or(OFFLINE)?);
        amount = amount.checked_sub(fee).ok_or(OFFLINE)?;
        Some(show(fee, 8))
    } else {
        None
    };
    if amount == 0 {
        return Ok(None);
    }
    let peers = if sent { recipients } else { senders };
    let peer = if peers.len() == 1 && (spent == 0 || fee.is_some()) {
        peers
            .into_iter()
            .next()
            .flatten()
            .filter(|a| btc::validate(a).is_ok())
            .map(str::to_owned)
    } else {
        None
    };
    Ok(Some(Transfer {
        note: None,
        hash: txid(&row["txid"], false)?,
        time: timestamp(row["status"]["block_time"].as_u64())?,
        sent,
        amount: show(amount, 8),
        peer,
        fee,
        finalized: true,
    }))
}

fn fetch(url: &str) -> Result<Value> {
    client()
        .get(url)
        .set("User-Agent", "OrienWallet/2.0")
        .call()
        .map_err(|_| OFFLINE)?
        .into_json()
        .map_err(|_| OFFLINE.into())
}

fn decimal(v: &Value) -> Result<u128> {
    v.as_str()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| OFFLINE.into())
}

fn evm_page(
    net: &evm::Network,
    owner: &str,
    contract: Option<&str>,
    cursor: Option<&str>,
) -> Result<Page> {
    let (explorer, dataset) = match net.id {
        1 => ("eth.blockscout.com/api", None),
        10 => ("explorer.optimism.io/api", None),
        43114 => (
            "api.routescan.io/v2/network/mainnet/evm/43114/etherscan/api",
            None,
        ),
        8453 => ("base.blockscout.com/api", Some("base-mainnet")),
        42161 => ("arbitrum.blockscout.com/api", Some("arbitrum-one")),
        137 => ("polygon.blockscout.com/api", Some("polygon-mainnet")),
        56 => return binance(owner, cursor),
        _ => return Err(OFFLINE.into()),
    };
    if let Some(height) = cursor.and_then(|c| c.strip_prefix('b')) {
        let end = height.parse().map_err(|_| OFFLINE)?;
        return blocks(dataset.ok_or(OFFLINE)?, owner, contract, Some(end));
    }
    let end = cursor
        .map(|s| s.parse::<u64>().map_err(|_| OFFLINE))
        .transpose()?;
    let bound = end
        .map(|height| format!("&endblock={height}"))
        .unwrap_or_default();
    let action = contract.map_or_else(
        || "txlist".to_owned(),
        |token| format!("tokentx&contractaddress=0x{token}"),
    );
    let page_from = |host: &str| {
        let url = format!(
            "https://{host}?module=account&action={action}&address={owner}&sort=desc&page=1&offset=25{bound}"
        );
        explorer_page(&fetch(&url)?, owner, contract, end)
    };
    let result = page_from(explorer);
    // Ethereum's index may fail even for a valid token query. Routescan
    // accepts the same inclusive block bound, including on later pages.
    if net.id == 1 && result.is_err() {
        return page_from("api.routescan.io/v2/network/mainnet/evm/1/etherscan/api");
    }
    match (result, dataset, cursor) {
        (Err(_), Some(dataset), None) => blocks(dataset, owner, contract, None),
        (result, _, _) => result,
    }
}

fn explorer_page(
    response: &Value,
    owner: &str,
    contract: Option<&str>,
    end: Option<u64>,
) -> Result<Page> {
    let rows = response["result"].as_array().ok_or(OFFLINE)?;
    ensure!(
        rows.len() <= 25
            && (response["status"] == "1"
                || (rows.is_empty()
                    && matches!(
                        response["message"].as_str(),
                        Some("No transactions found" | "No token transfers found")
                    ))),
        OFFLINE
    );
    let mut page = Page::default();
    // An offset can split one payment's logs and drift when new blocks
    // arrive. Read the boundary block in full on the following page.
    let mut complete = rows.as_slice();
    if rows.len() == 25 {
        let last = &rows[24]["blockNumber"];
        let height = last
            .as_str()
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or(OFFLINE)?;
        let boundary = rows
            .iter()
            .position(|row| row["blockNumber"] == *last)
            .ok_or(OFFLINE)?;
        if boundary > 0 {
            complete = &rows[..boundary];
            page.next = Some(height.to_string());
        } else {
            // A single unusually busy block fills a page. Avoid showing
            // partial token amounts or getting stuck at this same block.
            if contract.is_some() {
                complete = &[];
            }
            page.incomplete = true;
            page.next = height.checked_sub(1).map(|n| n.to_string());
        }
    }
    let mut payments = Payments::default();
    for row in complete {
        let block = decimal(&row["blockNumber"])?;
        ensure!(
            block > 0 && end.is_none_or(|limit| block <= u128::from(limit)),
            OFFLINE
        );
        if row["isError"] == "1" || row["txreceipt_status"] == "0" {
            continue;
        }
        if let Some(token) = contract {
            if !row["contractAddress"]
                .as_str()
                .is_some_and(|a| a.eq_ignore_ascii_case(&format!("0x{token}")))
            {
                page.incomplete = true;
                continue;
            }
        } else if row["isError"] != "0" && row["txreceipt_status"] != "1" {
            page.incomplete = true;
            continue;
        }
        let amount = decimal(&row["value"])?;
        if amount == 0 {
            continue;
        }
        let time = timestamp(row["timeStamp"].as_str().and_then(|s| s.parse().ok()))?;
        payments.add(owner, &row["hash"], time, &row["from"], &row["to"], amount)?;
    }
    payments.finish(&mut page, contract.is_some());
    Ok(page)
}

// Binplorer timestamps are inclusive. Repeat the boundary second and merge
// by transaction ID. A full second of results cannot be paged reliably.
fn binance(owner: &str, cursor: Option<&str>) -> Result<Page> {
    let mut url =
        format!("https://api.binplorer.com/getAddressTransactions/{owner}?apiKey=freekey&limit=10");
    let before = cursor.map(|s| timestamp(s.parse().ok())).transpose()?;
    if let Some(t) = before {
        url.push_str(&format!("&timestamp={t}"));
    }
    let response = fetch(&url)?;
    let rows = response.as_array().ok_or(OFFLINE)?;
    let mut page = Page::default();
    let mut payments = Payments::default();
    for row in rows {
        let time = timestamp(row["timestamp"].as_u64())?;
        ensure!(before.is_none_or(|limit| time <= limit), OFFLINE);
        if row["success"].as_bool().ok_or(OFFLINE)? {
            payments.add(
                owner,
                &row["hash"],
                time,
                &row["from"],
                &row["to"],
                decimal(&row["rawValue"])?,
            )?;
        }
        if rows.len() == 10 {
            page.next = Some(time.to_string());
        }
    }
    if cursor.is_some() && page.next.as_deref() == cursor {
        page.incomplete = true;
        page.next = before
            .and_then(|n| n.checked_sub(1))
            .filter(|n| *n > 0)
            .map(|n| n.to_string());
    }
    payments.finish(&mut page, false);
    Ok(page)
}

// Collapse multiple Transfer logs into the net movement for this asset.
// Never use the explorer's token symbol, decimals, USD value or floating point.
#[derive(Default)]
struct Payments(std::collections::BTreeMap<String, Net>);
struct Net {
    time: u64,
    sent: u128,
    received: u128,
    peer: Option<String>,
}
impl Payments {
    fn add(
        &mut self,
        owner: &str,
        hash: &Value,
        time: u64,
        from: &Value,
        to: &Value,
        amount: u128,
    ) -> Result<()> {
        if amount == 0 {
            return Ok(());
        }
        let from = from.as_str().ok_or(OFFLINE)?;
        let to = to.as_str().ok_or(OFFLINE)?;
        let sent = from.eq_ignore_ascii_case(owner);
        let received = to.eq_ignore_ascii_case(owner);
        if sent == received {
            return Ok(());
        }
        let other = if sent { to } else { from };
        let peer = if other.is_empty() || other == "0x0000000000000000000000000000000000000000" {
            None
        } else {
            Some(evm::recipient(&other.to_ascii_lowercase()).map_err(|_| OFFLINE)?)
        };
        let net = self.0.entry(txid(hash, true)?).or_insert_with(|| Net {
            time,
            sent: 0,
            received: 0,
            peer: peer.clone(),
        });
        if net.peer != peer {
            net.peer = None;
        }
        let total = if sent {
            &mut net.sent
        } else {
            &mut net.received
        };
        *total = total.checked_add(amount).ok_or(OFFLINE)?;
        Ok(())
    }
    fn finish(self, page: &mut Page, token: bool) {
        for (hash, net) in self.0 {
            if net.sent == net.received {
                continue;
            }
            page.entries.push(Transfer {
                note: None,
                hash,
                sent: net.sent > net.received,
                time: net.time,
                peer: net.peer,
                amount: show(net.sent.abs_diff(net.received), if token { 6 } else { 18 }),
                fee: None,
                finalized: true,
            });
        }
        page.entries.sort_by_key(|e| std::cmp::Reverse(e.time));
    }
}

// When the address index is unavailable, scan bounded finalized ranges via
// SQD Portal. The stream may stop early. Never advance over unread blocks.
fn blocks(dataset: &str, owner: &str, token: Option<&str>, end: Option<u64>) -> Result<Page> {
    const TRANSFER: &str = "0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef";
    let base = format!("https://portal.sqd.dev/datasets/{dataset}");
    let end = match end {
        Some(height) => height,
        None => fetch(&format!("{base}/finalized-head"))?["number"]
            .as_u64()
            .ok_or(OFFLINE)?,
    };
    ensure!(end < u32::MAX as u64, OFFLINE);
    let start = end.saturating_sub(if dataset == "polygon-mainnet" {
        1535
    } else {
        8191
    });
    let mut query = json!({"type":"evm","toBlock":end,"fields":{
        "block":{"number":true,"timestamp":true},
        "transaction":{"hash":true,"from":true,"to":true,"value":true,"status":true},
        "log":{"transactionHash":true,"address":true,"topics":true,"data":true}
    }});
    if let Some(contract) = token {
        let contract = format!("0x{contract}");
        let topic = format!("0x{:0>64}", &owner[2..]);
        query["logs"] = json!([
            {"address":[contract],"topic0":[TRANSFER],"topic1":[topic]},
            {"address":[contract],"topic0":[TRANSFER],"topic2":[topic]}
        ]);
    } else {
        query["transactions"] = json!([{"from":[owner]},{"to":[owner]}]);
    }
    let mut page = Page::default();
    let mut payments = Payments::default();
    let mut next = start;
    let mut retried = false;
    for _ in 0..5 {
        query["fromBlock"] = json!(next);
        let response = match client()
            .post(&format!("{base}/stream"))
            .set("User-Agent", "OrienWallet/2.0")
            .send_json(&query)
        {
            Ok(response) => response,
            Err(ureq::Error::Status(429 | 503, response)) if !retried => {
                let seconds = response
                    .header("retry-after")
                    .map_or(Ok(2), |v| v.parse::<u64>())
                    .map_err(|_| OFFLINE)?;
                ensure!(seconds <= 3, OFFLINE);
                retried = true;
                std::thread::sleep(Duration::from_secs(seconds.max(1)));
                continue;
            }
            Err(_) => return Err(OFFLINE.into()),
        };
        use std::io::Read;
        let mut body = String::new();
        const MAX: u64 = 2_000_000;
        response
            .into_reader()
            .take(MAX + 1)
            .read_to_string(&mut body)
            .map_err(|_| OFFLINE)?;
        ensure!(body.len() <= MAX as usize && !body.is_empty(), OFFLINE);
        for line in body.lines() {
            let block: Value = serde_json::from_str(line).map_err(|_| OFFLINE)?;
            let height = block["header"]["number"].as_u64().ok_or(OFFLINE)?;
            ensure!((next..=end).contains(&height), OFFLINE);
            next = height + 1;
            let time = timestamp(block["header"]["timestamp"].as_u64())?;
            page.since.get_or_insert(time);
            page.through = Some(time);
            let hex = |v: &Value| {
                let raw = v
                    .as_str()
                    .and_then(|s| s.strip_prefix("0x"))
                    .ok_or(OFFLINE)?;
                u128::from_str_radix(raw, 16).map_err(|_| OFFLINE)
            };
            if let Some(contract) = token {
                for log in block["logs"].as_array().into_iter().flatten() {
                    let topics = &log["topics"];
                    ensure!(
                        log["address"] == format!("0x{contract}") && topics[0] == TRANSFER,
                        OFFLINE
                    );
                    let address = |i: usize| -> Result<Value> {
                        let raw = topics[i]
                            .as_str()
                            .and_then(|s| s.strip_prefix("0x000000000000000000000000"))
                            .ok_or(OFFLINE)?;
                        ensure!(hex_id(raw, 40), OFFLINE);
                        Ok(json!(format!("0x{raw}")))
                    };
                    payments.add(
                        owner,
                        &log["transactionHash"],
                        time,
                        &address(1)?,
                        &address(2)?,
                        hex(&log["data"])?,
                    )?;
                }
            } else {
                for tx in block["transactions"].as_array().into_iter().flatten() {
                    if tx["status"] == 1 && !tx["to"].is_null() {
                        payments.add(
                            owner,
                            &tx["hash"],
                            time,
                            &tx["from"],
                            &tx["to"],
                            hex(&tx["value"])?,
                        )?;
                    }
                }
            }
        }
        if next > end {
            break;
        }
    }
    ensure!(next > end, OFFLINE);
    page.next = start.checked_sub(1).map(|height| format!("b{height}"));
    payments.finish(&mut page, token.is_some());
    Ok(page)
}

#[cfg(test)]
mod tests {
    use super::*;
    const OWNER: &str = "0x0000000000000000000000000000000000000042";
    const OTHER: &str = "0x0000000000000000000000000000000000000001";

    #[test]
    fn btc_excludes_change_and_fee() {
        let row = json!({"txid":"a".repeat(64),"status":{"confirmed":true,"block_time":100},"fee":500,
            "vin":[{"prevout":{"value":100000,"scriptpubkey_address":"me"}}],
            "vout":[{"value":90000,"scriptpubkey_address":"me"},{"value":9500,"scriptpubkey_address":"you"}]});
        let debit = bitcoin_payment(&row, "me").unwrap().unwrap();
        assert!(debit.sent);
        assert_eq!(debit.amount, "0.000095");
        assert_eq!(debit.fee.as_deref(), Some("0.000005"));
        let credit = bitcoin_payment(&row, "you").unwrap().unwrap();
        assert!(!credit.sent);
        assert_eq!(credit.amount, debit.amount);
        assert!(credit.fee.is_none());
    }

    #[test]
    fn pagination_keeps_the_last_block_together() {
        let mut rows = vec![json!({"blockNumber":"12","value":"0","isError":"0"}); 25];
        rows[23]["blockNumber"] = json!("11");
        rows[24]["blockNumber"] = json!("11");
        let response = json!({"status":"1","result":rows});
        let page = explorer_page(&response, OWNER, None, None).unwrap();
        assert_eq!(page.next.as_deref(), Some("11"));
        assert!(!page.incomplete);
        assert!(explorer_page(&response, OWNER, None, Some(11)).is_err());
    }

    #[test]
    fn refuses_other_mints_and_failed_payments() {
        let hash = format!("0x{}", "1".repeat(64));
        let mut row = json!({"hash":hash,"timeStamp":"100","blockNumber":"9","value":"1234567","from":OTHER,"to":OWNER,
            "isError":"1","contractAddress":format!("0x{}","a".repeat(40))});
        let page = |rows: Value, token| {
            explorer_page(&json!({"status":"1","result":rows}), OWNER, token, None).unwrap()
        };
        assert!(page(json!([row]), None).entries.is_empty());
        row["isError"] = json!("0");
        assert!(
            page(
                json!([row]),
                Some(evm::network(1).unwrap().contract("USDC").unwrap().unwrap())
            )
            .entries
            .is_empty()
        );
        let mut back = row.clone();
        back["from"] = json!(OWNER);
        back["to"] = json!(OTHER);
        back["value"] = json!("1");
        let result = page(
            json!([row, back]),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        );
        assert_eq!(result.entries.len(), 1);
        assert_eq!(result.entries[0].amount, "1.234566");
        assert!(!result.entries[0].sent);
        row["value"] = json!("1000000000000000001");
        assert_eq!(
            page(json!([row]), None).entries[0].amount,
            "1.000000000000000001"
        );
        assert!(
            explorer_page(
                &json!({"status":"0","message":"rate limited","result":[]}),
                OWNER,
                None,
                None
            )
            .is_err()
        );
    }
}
