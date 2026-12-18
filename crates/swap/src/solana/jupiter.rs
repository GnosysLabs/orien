//! SOL swaps with USDC or USDT on Solana's main network, routed by Jupiter.
//! Jupiter builds the transaction; before the wallet signs it, Solana
//! simulates it and the wallet checks that only the expected SOL and USDC
//! (or USDT) would move.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};

/// Jupiter, at the free address it's retiring first, then at its main one,
/// which needs no key but answers each address only once every two seconds.
const SERVICES: [&str; 2] = ["https://lite-api.jup.ag", MAIN];
const MAIN: &str = "https://api.jup.ag";
const QUOTE: &str = "/swap/v1/quote";
const BUILD: &str = "/swap/v1/swap";
/// How long to wait when the main address says it's busy (429) before
/// asking it once more: a little over its two seconds.
const BUSY_WAIT: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 2_200 });
const WRAPPED_SOL: &str = "So11111111111111111111111111111111111111112";
/// Half a percent: the least the swap may give before it fails instead.
const SLIPPAGE_BPS: u64 = 50;
/// Network and priority fees allowed on top of the amount paid, in lamports.
const MAX_FEES: i128 = 3_000_000;

/// The coin swapped with SOL. Both are classic SPL tokens with six decimals.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Coin {
    Usdc,
    Usdt,
}

impl Coin {
    pub fn name(self) -> &'static str {
        match self {
            Coin::Usdc => "USDC",
            Coin::Usdt => "USDT",
        }
    }

    /// Its mint on `network`. USDT's is on the main network only.
    pub fn mint(self, network: &Solana) -> &'static str {
        match self {
            Coin::Usdc => network.usdc,
            Coin::Usdt => devnet_usdc::MAINNET_USDT,
        }
    }
}

/// The wallet's own account for `coin`, and the token program it's under.
fn holding(network: &Solana, owner: Pubkey, coin: Coin) -> Result<(Pubkey, Pubkey)> {
    let token = address(devnet_usdc::TOKEN)?;
    let account = devnet_usdc::associated(owner, address(coin.mint(network))?, token, address(devnet_usdc::ASSOCIATED)?)?;
    Ok((account, token))
}

/// Whether `owner` already has its account for `coin` (a swap into the coin
/// opens one otherwise, for a deposit).
pub fn has_account(network: &Solana, owner: Pubkey, coin: Coin) -> Result<bool> {
    Ok(network.account(&holding(network, owner, coin)?.0)?.is_some())
}

pub struct Swap {
    pub payer: Pubkey,
    pub blockhash: Pubkey,
    pub last_valid_height: u64,
    pub output: u64,
    pub minimum: u64,
    pub fee: u64,
    pub account_deposit: u64,
    wire: Vec<u8>,
    message: std::ops::Range<usize>,
}

impl Swap {
    /// The transaction, signed by the wallet's Solana key.
    pub fn signed(&self, signer: &Keypair) -> Result<Vec<u8>> {
        anyhow::ensure!(signer.pubkey() == self.payer, "The active Solana wallet changed.");
        let mut wire = self.wire.clone();
        let signature = signer.sign(&wire[self.message.clone()]);
        // One signer, the payer: its signature is the first.
        let (_, at) = read_compact(&wire, 0)?;
        wire[at..at + 64].copy_from_slice(&signature);
        Ok(wire)
    }
}

fn read_compact(bytes: &[u8], mut at: usize) -> Result<(usize, usize)> {
    let mut value = 0usize;
    for shift in [0, 7, 14] {
        let byte = *bytes.get(at).context("The swap transaction is cut short.")?;
        at += 1;
        value |= usize::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok((value, at));
        }
    }
    bail!("The swap transaction is malformed.")
}

/// Where the message starts, its one signer and its recent blockhash, after
/// checking the wallet is the only one that signs and pays.
fn inspect(wire: &[u8], payer: &Pubkey) -> Result<(std::ops::Range<usize>, Pubkey)> {
    let (signatures, at) = read_compact(wire, 0)?;
    anyhow::ensure!(signatures == 1, "The swap asks for more than this wallet's signature.");
    let start = at + 64;
    let mut at = start;
    let version = *wire.get(at).context("The swap transaction is cut short.")?;
    if version & 0x80 != 0 {
        anyhow::ensure!(version == 0x80, "Unknown Solana transaction version.");
        at += 1;
    }
    let header = wire.get(at..at + 3).context("The swap transaction is cut short.")?;
    anyhow::ensure!(header[0] == 1, "The swap asks for more than this wallet's signature.");
    at += 3;
    let (keys, after) = read_compact(wire, at)?;
    anyhow::ensure!(keys >= 1, "The swap transaction is malformed.");
    let first = wire.get(after..after + 32).context("The swap transaction is cut short.")?;
    anyhow::ensure!(first == payer, "The swap isn't paid by this wallet.");
    let at = after + 32 * keys;
    let blockhash: Pubkey = wire.get(at..at + 32).context("The swap transaction is cut short.")?.try_into()?;
    Ok((start..wire.len(), blockhash))
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(20)).user_agent("orien-wallet").build()
}

/// Jupiter's answer at `base`. The main address turns away a second request
/// within two seconds (429) when asked without a key: wait, and ask once more.
fn ask(base: &str, send: impl Fn(&ureq::Agent) -> Result<ureq::Response>) -> Result<Value> {
    let agent = agent();
    let mut answer = send(&agent);
    if base == MAIN && answer.as_ref().is_err_and(|error| status(error) == Some(429)) {
        std::thread::sleep(BUSY_WAIT);
        answer = send(&agent);
    }
    Ok(answer?.into_json()?)
}

/// The first answer from Jupiter's addresses, tried in `order`, and the
/// address that gave it; otherwise every failure, last first.
fn first_answer<'a>(order: impl IntoIterator<Item = &'a str>, send: impl Fn(&ureq::Agent, &str) -> Result<ureq::Response>) -> std::result::Result<(&'a str, Value), Vec<anyhow::Error>> {
    let mut failures = Vec::new();
    for base in order {
        match ask(base, |agent| send(agent, base)) {
            Ok(answer) => return Ok((base, answer)),
            Err(error) => failures.insert(0, error),
        }
    }
    Err(failures)
}

/// The HTTP status Jupiter turned a request away with, if it answered at
/// all: 400 is no route, 429 is busy.
fn status(error: &anyhow::Error) -> Option<u16> {
    match error.downcast_ref::<ureq::Error>() {
        Some(ureq::Error::Status(code, _)) => Some(*code),
        _ => None,
    }
}

/// The addresses to build a swap at: the one that quoted it first, so one
/// swap stays with one address where it can, then the others.
fn builders(quoted_by: &str) -> impl Iterator<Item = &str> {
    std::iter::once(quoted_by).chain(SERVICES.into_iter().filter(move |base| *base != quoted_by))
}

fn check_quote(found: &Value, input: &str, output: &str, amount: u64) -> Result<(u64, u64)> {
    let number = |key: &str| found[key].as_str().and_then(|n| n.parse::<u64>().ok()).with_context(|| format!("The swap quote has no {key}."));
    let (out, minimum) = (number("outAmount")?, number("otherAmountThreshold")?);
    anyhow::ensure!(number("inAmount")? == amount && found["swapMode"] == "ExactIn", "The swap quote doesn't match the amount.");
    anyhow::ensure!(found["inputMint"] == input && found["outputMint"] == output, "The swap quote uses a different token.");
    let floor = u128::from(out) * u128::from(10_000 - SLIPPAGE_BPS) / 10_000;
    anyhow::ensure!(minimum > 0 && minimum <= out && u128::from(minimum) >= floor, "The swap quote is invalid.");
    Ok((out, minimum))
}

/// A quote for paying `amount` (lamports, or the coin's millionths) to swap
/// SOL for `coin` (`sol_in`) or back, signed into a transaction that has
/// been simulated and checked.
pub fn quote(network: &Solana, payer: Pubkey, sol_in: bool, coin: Coin, amount: u64) -> Result<Swap> {
    anyhow::ensure!(amount > 0, "Enter an amount to swap.");
    let (name, mint_text) = (coin.name(), coin.mint(network));
    let (input, output) = if sol_in { (WRAPPED_SOL, mint_text) } else { (mint_text, WRAPPED_SOL) };
    let (quoted_by, found) = first_answer(SERVICES, |agent, base| {
        Ok(agent
            .get(&format!("{base}{QUOTE}"))
            .query("inputMint", input)
            .query("outputMint", output)
            .query("amount", &amount.to_string())
            .query("slippageBps", &SLIPPAGE_BPS.to_string())
            // One pool, straight from one coin to the other: a route through a
            // third coin leaves an empty account behind, holding some SOL.
            .query("onlyDirectRoutes", "true")
            .call()?)
    })
    .map_err(|failures| {
        if failures.iter().any(|failure| status(failure) == Some(400)) {
            anyhow!("No swap route for that amount. Try a different amount.")
        } else {
            anyhow!("Couldn't reach the swap service. Try again in a moment. ({})", failures[0])
        }
    })?;
    let (out, minimum) = check_quote(&found, input, output, amount)?;

    let request = json!({
        "quoteResponse": found,
        "userPublicKey": text(&payer),
        "wrapAndUnwrapSol": true,
        "dynamicComputeUnitLimit": true,
        "prioritizationFeeLamports": { "priorityLevelWithMaxLamports": { "maxLamports": 1_000_000, "priorityLevel": "medium" } },
    });
    let (_, built) = first_answer(builders(quoted_by), |agent, base| Ok(agent.post(&format!("{base}{BUILD}")).send_json(&request)?))
        .map_err(|failures| anyhow!("Couldn't prepare the swap. Try again in a moment. ({})", failures[0]))?;
    let wire = STANDARD.decode(built["swapTransaction"].as_str().context("The swap service sent no transaction.")?)?;
    let last_valid_height = built["lastValidBlockHeight"].as_u64().context("The swap service sent no expiry.")?;
    let (message, blockhash) = inspect(&wire, &payer)?;

    // What the wallet holds now, and what Solana says it would hold after.
    let (coin_account, token) = holding(network, payer, coin)?;
    let sol_before = i128::from(network.shown_balance(&payer)?);
    let coin_existing = network.account(&coin_account)?;
    let coin_before = i128::from(coin_existing.as_ref().filter(|a| a.owner == token).map_or(Ok(0), |a| {
        a.data.get(64..72).map(|b| u64::from_le_bytes(b.try_into().expect("8 bytes"))).with_context(|| format!("Unexpected {name} account."))
    })?);
    let simulated = network.first(|rpc| {
        rpc.call(
            "simulateTransaction",
            json!([STANDARD.encode(&wire), {
                "sigVerify": false, "replaceRecentBlockhash": false, "commitment": "confirmed", "encoding": "base64",
                "accounts": { "encoding": "jsonParsed", "addresses": [text(&payer), text(&coin_account)] },
            }]),
            None,
        )
    })?;
    let value = &simulated["value"];
    anyhow::ensure!(value["err"].is_null(), "Solana says this swap would fail right now. Try again in a moment.");
    let after = value["accounts"].as_array().context("Solana didn't show the swap's result.")?;
    let wallet = after.first().context("Solana didn't show the swap's result.")?;
    anyhow::ensure!(wallet["owner"] == text(&SYSTEM_PROGRAM), "The swap would hand this wallet to a program. Refused.");
    let sol_after = i128::from(wallet["lamports"].as_u64().context("Solana didn't show the swap's result.")?);
    let coin_after = match after.get(1) {
        Some(account) if !account.is_null() => {
            let info = &account["data"]["parsed"]["info"];
            anyhow::ensure!(info["owner"] == text(&payer) && info["mint"] == mint_text, "Unexpected {name} account.");
            anyhow::ensure!(info.get("delegate").is_none_or(Value::is_null), "The swap would let someone else spend this wallet's {name}. Refused.");
            i128::from(info["tokenAmount"]["amount"].as_str().and_then(|n| n.parse::<u64>().ok()).with_context(|| format!("Unexpected {name} account."))?)
        }
        _ => 0,
    };
    let (sol_change, coin_change) = (sol_after - sol_before, coin_after - coin_before);
    // The network fee, as Solana's own simulation counts it; the deposit is
    // a new USDC (or USDT) account's, kept in this wallet's own account.
    // Older RPC nodes omit the simulated fee. Price the exact versioned
    // message instead of assuming a base fee and ignoring priority fees.
    let fee = match value["fee"].as_u64() {
        Some(fee) => fee,
        None => network.first(|rpc| {
            let encoded = STANDARD.encode(&wire[message.clone()]);
            let result = rpc.call("getFeeForMessage", json!([encoded, {"commitment":"confirmed"}]), None)?;
            result["value"].as_u64().context("Solana could not quote the swap fee.")
        })?,
    };
    let fee = i128::from(fee);
    anyhow::ensure!(fee <= MAX_FEES, "The swap fee is too high. Refused.");
    let deposit = if sol_in && coin_existing.is_none() { i128::from(network.rent(165)?) } else { 0 };
    let amount = i128::from(amount);
    if sol_in {
        anyhow::ensure!(coin_change >= i128::from(minimum), "The swap would give less {name} than quoted. Refused.");
        anyhow::ensure!(-sol_change >= amount && -sol_change <= amount + deposit + fee, "The swap would take more SOL than shown. Refused.");
    } else {
        anyhow::ensure!(-coin_change == amount, "The swap would take a different amount of {name}. Refused.");
        anyhow::ensure!(sol_change + fee >= i128::from(minimum), "The swap would give less SOL than quoted. Refused.");
    }
    Ok(Swap {
        payer,
        blockhash,
        last_valid_height,
        output: out,
        minimum,
        fee: u64::try_from(fee.max(0)).unwrap_or(0),
        account_deposit: u64::try_from(deposit).unwrap_or(0),
        wire,
        message,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swap_quotes_bind_the_pair_amount_and_minimum() {
        let quote = json!({"inputMint":"a", "outputMint":"b", "swapMode":"ExactIn",
            "inAmount":"123", "outAmount":"10000", "otherAmountThreshold":"9950"});
        assert_eq!(check_quote(&quote, "a", "b", 123).unwrap(), (10000, 9950));
        assert!(check_quote(&quote, "b", "a", 123).is_err());
        assert!(check_quote(&quote, "a", "b", 124).is_err());
        let mut low = quote;
        low["otherAmountThreshold"] = json!("9949");
        assert!(check_quote(&low, "a", "b", 123).is_err());
    }

    #[test]
    fn signs_only_a_transaction_this_wallet_alone_pays_for() {
        let key = Keypair::from_secret(&[7; 32]);
        let mut wire = vec![1];
        wire.extend([0; 64]);
        wire.extend([0x80, 1, 0, 1, 2]);
        wire.extend(key.pubkey());
        wire.extend([9; 32]);
        wire.extend([5; 32]);
        wire.extend([0, 0]);
        let (message, blockhash) = inspect(&wire, &key.pubkey()).unwrap();
        assert_eq!(blockhash, [5; 32]);
        let swap = Swap { payer: key.pubkey(), blockhash, last_valid_height: 0, output: 0, minimum: 0, fee: 0, account_deposit: 0, wire: wire.clone(), message: message.clone() };
        let signed = swap.signed(&key).unwrap();
        assert_eq!(&signed[1..65], &key.sign(&wire[message])[..]);
        assert!(inspect(&wire, &[1; 32]).is_err());
        let mut two = wire.clone();
        two[0] = 2;
        assert!(inspect(&two, &key.pubkey()).is_err());
    }

    #[test]
    fn each_coin_is_its_own_mint() {
        let network = Solana::mainnet();
        assert_eq!(Coin::Usdc.mint(&network), MAINNET_USDC);
        assert_eq!(Coin::Usdt.mint(&network), devnet_usdc::MAINNET_USDT);
        assert_eq!((Coin::Usdc.name(), Coin::Usdt.name()), ("USDC", "USDT"));
        let owner = Keypair::from_secret(&[7; 32]).pubkey();
        assert_ne!(holding(&network, owner, Coin::Usdc).unwrap().0, holding(&network, owner, Coin::Usdt).unwrap().0);
    }

    #[test]
    fn jupiter_falls_back_to_its_main_address() {
        let refused = |code| Err(ureq::Error::Status(code, ureq::Response::new(code, "Refused", "").unwrap()).into());
        let asked = std::cell::RefCell::new(Vec::new());
        // The retiring address is busy: the main one answers.
        let found = first_answer(SERVICES, |_, base| {
            asked.borrow_mut().push(base.to_owned());
            if base == MAIN { Ok(ureq::Response::new(200, "OK", "{\"a\":1}")?) } else { refused(429) }
        });
        assert_eq!(found.unwrap(), (MAIN, json!({"a": 1})));
        assert_eq!(*asked.borrow(), [SERVICES[0], MAIN]);
        // The main address is asked once more when it's busy, then given up.
        asked.borrow_mut().clear();
        let failures = first_answer(SERVICES, |_, base| {
            asked.borrow_mut().push(base.to_owned());
            if base == MAIN { refused(429) } else { refused(400) }
        })
        .unwrap_err();
        assert_eq!(*asked.borrow(), [SERVICES[0], MAIN, MAIN]);
        assert_eq!(failures.iter().map(status).collect::<Vec<_>>(), [Some(429), Some(400)]);
        // A swap is built where it was quoted, then elsewhere.
        assert_eq!(builders(MAIN).collect::<Vec<_>>(), [MAIN, SERVICES[0]]);
        assert_eq!(builders(SERVICES[0]).collect::<Vec<_>>(), SERVICES);
    }

    /// Quotes and simulates real swaps of 0.01 SOL for USDC and for USDT, for
    /// a wallet named in ORIEN_SOL_WALLET; signs and sends nothing.
    #[test]
    #[ignore]
    fn simulates_a_real_swap() {
        let Ok(owner) = std::env::var("ORIEN_SOL_WALLET") else { return };
        let network = Solana::mainnet();
        for coin in [Coin::Usdc, Coin::Usdt] {
            let swap = quote(&network, address(&owner).unwrap(), true, coin, 10_000_000).unwrap();
            eprintln!("0.01 SOL -> {} {} units (at least {}), fee {} lamports, deposit {}", swap.output, coin.name(), swap.minimum, swap.fee, swap.account_deposit);
        }
    }
}
