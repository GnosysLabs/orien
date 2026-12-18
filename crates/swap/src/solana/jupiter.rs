//! SOL swaps with USDC or USDT on Solana's main network, routed by Jupiter.
//! Jupiter builds the transaction; before the wallet signs it, Solana
//! simulates it and the wallet checks that only the expected SOL and USDC
//! (or USDT) would move.
//!
//! A wallet that pays with its own SOL uses Jupiter's free route
//! ([`quote`]). One with too little SOL for Solana's fee can still swap
//! USDC or USDT into SOL through Jupiter's gasless route ([`gasless`]):
//! Jupiter (or a market maker) signs as the fee payer and keeps a small
//! share of the swap instead, and Jupiter sends it ([`execute`]).
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};

/// Jupiter, at the free address it's retiring first, then at its main one,
/// which needs no key but answers each address only once every two seconds.
const SERVICES: [&str; 2] = ["https://lite-api.jup.ag", MAIN];
const MAIN: &str = "https://api.jup.ag";
const QUOTE: &str = "/swap/v1/quote";
const BUILD: &str = "/swap/v1/swap";
/// Jupiter's swaps that someone else pays Solana's fee for: an order,
/// then Jupiter sends it with the fee payer's signature added.
const ORDER: &str = "/swap/v2/order";
const EXECUTE: &str = "/swap/v2/execute";
/// The most Jupiter may keep of a swap it pays Solana's fee for: 1%.
const MAX_JUPITER_FEE_BPS: u64 = 100;
/// How long Jupiter may take to send a gasless swap and see it land.
const EXECUTE_WAIT: Duration = Duration::from_secs(60);
/// A market maker's quote is used only with this many seconds still left.
const EXPIRY_MARGIN: u64 = 5;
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

    /// The other stablecoin.
    fn other(self) -> Coin {
        match self {
            Coin::Usdc => Coin::Usdt,
            Coin::Usdt => Coin::Usdc,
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
    ask_on(&agent(), base, send)
}

fn ask_on(agent: &ureq::Agent, base: &str, send: impl Fn(&ureq::Agent) -> Result<ureq::Response>) -> Result<Value> {
    let mut answer = send(agent);
    if base == MAIN && answer.as_ref().is_err_and(|error| status(error) == Some(429)) {
        std::thread::sleep(BUSY_WAIT);
        answer = send(agent);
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

// ---- Gasless: Jupiter pays Solana's fee ----------------------------------

/// A swap of USDC or USDT into SOL that someone else signs for as the fee
/// payer (Jupiter's gas wallet, or a market maker), and Jupiter sends. For a
/// wallet with too little SOL to pay Solana's fee itself: Jupiter keeps a
/// small share of the swap instead. Simulated and checked like [`Swap`].
pub struct Gasless {
    pub payer: Pubkey,
    pub coin: Coin,
    pub blockhash: Pubkey,
    /// The block height after which it can no longer land, when Jupiter says.
    pub last_valid_height: Option<u64>,
    /// When a market maker's quote lapses (a Unix time, in seconds), when
    /// Jupiter says.
    pub expire_at: Option<u64>,
    pub output: u64,
    pub minimum: u64,
    /// Jupiter's whole fee, gas included, in hundredths of a percent.
    pub fee_bps: u64,
    request_id: String,
    wire: Vec<u8>,
    message: std::ops::Range<usize>,
    /// Where the wallet's signature goes.
    slot: usize,
}

impl Gasless {
    /// The transaction with the wallet's signature in its place; the fee
    /// payer's is added by Jupiter.
    pub fn signed(&self, signer: &Keypair) -> Result<Vec<u8>> {
        anyhow::ensure!(signer.pubkey() == self.payer, "The active Solana wallet changed.");
        let mut wire = self.wire.clone();
        let signature = signer.sign(&wire[self.message.clone()]);
        wire[self.slot..self.slot + 64].copy_from_slice(&signature);
        Ok(wire)
    }

    /// The wallet's own signature in `signed`, as base58. Not the
    /// transaction's ID, which is the fee payer's signature.
    pub fn signature(&self, signed: &[u8]) -> Result<String> {
        Ok(text(signed.get(self.slot..self.slot + 64).context("The swap transaction is cut short.")?))
    }

    /// Whether the market maker's quote has lapsed, or nearly.
    pub fn expired(&self) -> bool {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        self.expire_at.is_some_and(|at| now + EXPIRY_MARGIN >= at)
    }
}

/// What Jupiter said when it sent a gasless swap.
pub struct Executed {
    /// The transaction's ID, when Jupiter gave one.
    pub signature: Option<String>,
    /// Whether Jupiter saw it land and succeed.
    pub landed: bool,
    /// Why it didn't, in words for the wallet's owner.
    pub message: String,
}

/// A whole number Jupiter may give as JSON text or as a number.
fn whole(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str().and_then(|n| n.trim().parse().ok()))
}

/// What a gasless order promises.
struct Order {
    request_id: String,
    wire: Vec<u8>,
    output: u64,
    minimum: u64,
    fee_bps: u64,
    last_valid_height: Option<u64>,
    expire_at: Option<u64>,
}

/// Checks Jupiter's order for paying `amount` of `input` (`name`) for
/// `output`, for `taker`: none if Jupiter won't pay Solana's fee for it.
fn check_order(found: &Value, taker: &str, input: &str, output: &str, amount: u64, name: &str) -> Result<Option<Order>> {
    let transaction = found["transaction"].as_str().unwrap_or_default();
    let refused = found.get("errorCode").is_some_and(|code| !code.is_null());
    // Jupiter's own words for a taker without enough of the coin.
    if refused && whole(&found["errorCode"]) == Some(1) {
        bail!("This wallet doesn't hold enough {name} for this swap.");
    }
    if refused || transaction.is_empty() || found["gasless"] != true {
        return Ok(None);
    }
    anyhow::ensure!(found["inputMint"] == input && found["outputMint"] == output, "The swap quote uses a different token.");
    anyhow::ensure!(found.get("swapMode").is_none_or(|mode| mode == "ExactIn"), "The swap quote doesn't match the amount.");
    anyhow::ensure!(found.get("inAmount").is_none_or(|n| whole(n) == Some(amount)), "The swap quote doesn't match the amount.");
    anyhow::ensure!(found.get("taker").is_none_or(|t| t.is_null() || t == taker), "The swap quote is for a different wallet.");
    let number = |key: &str| whole(&found[key]).with_context(|| format!("The swap quote has no {key}."));
    let (out, minimum) = (number("outAmount")?, number("otherAmountThreshold")?);
    let floor = u128::from(out) * u128::from(10_000 - SLIPPAGE_BPS) / 10_000;
    anyhow::ensure!(minimum > 0 && minimum <= out && u128::from(minimum) >= floor, "The swap quote is invalid.");
    let fee_bps = whole(&found["feeBps"])
        .or_else(|| whole(&found["platformFee"]["feeBps"]))
        .context("Jupiter didn't say what its fee for this swap is. Refused.")?;
    anyhow::ensure!(fee_bps <= MAX_JUPITER_FEE_BPS, "Jupiter's fee for this swap is too high. Refused.");
    let version = &found["transactionVersion"];
    let known = version.is_null() || whole(version) == Some(0) || version.as_str().is_some_and(|v| v.eq_ignore_ascii_case("v0") || v == "legacy");
    anyhow::ensure!(known, "Jupiter offered a kind of Solana transaction this wallet can't check. Refused.");
    let request_id = found["requestId"].as_str().filter(|id| !id.is_empty()).context("Jupiter sent no order ID.")?;
    let wire = STANDARD.decode(transaction).context("The swap service sent a damaged transaction.")?;
    // A market maker's quote lapses at a Unix time, given in seconds or
    // in milliseconds.
    let expire_at = whole(&found["expireAt"]).map(|at| if at > 100_000_000_000 { at / 1000 } else { at });
    Ok(Some(Order { request_id: request_id.into(), wire, output: out, minimum, fee_bps, last_valid_height: whole(&found["lastValidBlockHeight"]), expire_at }))
}

/// Where the message starts, where the wallet's signature goes and the
/// recent blockhash, after checking someone else signs first and pays the
/// fee, and the wallet is one of two or three signers and hasn't signed yet.
fn inspect_gasless(wire: &[u8], wallet: &Pubkey) -> Result<(std::ops::Range<usize>, usize, Pubkey)> {
    const SHORT: &str = "The swap transaction is cut short.";
    let (signatures, first) = read_compact(wire, 0)?;
    anyhow::ensure!((2..=3).contains(&signatures), "The swap asks for unexpected signatures. Refused.");
    let start = first + 64 * signatures;
    let mut at = start;
    let version = *wire.get(at).context(SHORT)?;
    if version & 0x80 != 0 {
        anyhow::ensure!(version == 0x80, "Unknown Solana transaction version.");
        at += 1;
    }
    let header = wire.get(at..at + 3).context(SHORT)?;
    anyhow::ensure!(usize::from(header[0]) == signatures, "The swap transaction is malformed.");
    let (keys, after) = read_compact(wire, at + 3)?;
    anyhow::ensure!(keys >= signatures, "The swap transaction is malformed.");
    let key = |i: usize| wire.get(after + 32 * i..after + 32 * (i + 1)).context(SHORT);
    anyhow::ensure!(key(0)? != wallet, "This swap would have this wallet pay Solana's fee. Refused.");
    let mut signers = 1..signatures;
    let index = signers.find(|&i| key(i).is_ok_and(|k| k == wallet)).context("The swap isn't signed by this wallet. Refused.")?;
    let slot = first + 64 * index;
    anyhow::ensure!(wire[slot..slot + 64].iter().all(|&b| b == 0), "The swap already carries a signature for this wallet. Refused.");
    let at = after + 32 * keys;
    let blockhash: Pubkey = wire.get(at..at + 32).context(SHORT)?.try_into()?;
    Ok((start..wire.len(), slot, blockhash))
}

/// The amount in a token account as Solana shows it (jsonParsed), after
/// checking it's `owner`'s own account for `mint`; none if there's none.
fn token_amount(account: &Value, owner: &Pubkey, mint: &str, name: &str) -> Result<Option<u64>> {
    if account.is_null() {
        return Ok(None);
    }
    let info = &account["data"]["parsed"]["info"];
    anyhow::ensure!(account["owner"] == devnet_usdc::TOKEN && info["owner"] == text(owner) && info["mint"] == mint, "Unexpected {name} account.");
    Ok(Some(whole(&info["tokenAmount"]["amount"]).with_context(|| format!("Unexpected {name} account."))?))
}

/// Checks what Solana's simulation says the wallet would hold after a
/// gasless swap against what it holds now. `before` and `after` are, in
/// order, the wallet, its account for the coin paid and its account for
/// the other stablecoin, as Solana shows them (jsonParsed): only `amount`
/// of the coin paid may leave, at least `minimum` SOL must arrive, and
/// nothing else of the wallet's may change.
fn check_gasless_outcome(before: &[Value], after: &[Value], payer: &Pubkey, paid: (&str, &str), other: (&str, &str), amount: u64, minimum: u64) -> Result<()> {
    let ([wallet_before, paid_before, other_before], [wallet_after, paid_after, other_after]) = (before, after) else {
        bail!("Solana didn't show the swap's result.")
    };
    anyhow::ensure!(!wallet_after.is_null() && wallet_after["owner"] == text(&SYSTEM_PROGRAM), "The swap would hand this wallet to a program. Refused.");
    anyhow::ensure!(whole(&wallet_after["space"]).unwrap_or(0) == 0, "The swap would change this wallet's account. Refused.");
    for ((name, _), before, after) in [(paid, paid_before, paid_after), (other, other_before, other_after)] {
        let info = &after["data"]["parsed"]["info"];
        anyhow::ensure!(info.get("delegate").is_none_or(Value::is_null), "The swap would let someone else spend this wallet's {name}. Refused.");
        let closer = |info: &Value| info.get("closeAuthority").filter(|c| !c.is_null()).cloned();
        anyhow::ensure!(closer(info) == closer(&before["data"]["parsed"]["info"]), "The swap would let someone else close this wallet's {name} account. Refused.");
    }
    let held = |account: &Value, (name, mint): (&str, &str)| token_amount(account, payer, mint, name);
    let (paid_was, paid_now) = (held(paid_before, paid)?.unwrap_or(0), held(paid_after, paid)?.unwrap_or(0));
    anyhow::ensure!(i128::from(paid_was) - i128::from(paid_now) == i128::from(amount), "The swap would take a different amount of {}. Refused.", paid.0);
    anyhow::ensure!(held(other_before, other)? == held(other_after, other)?, "The swap would change this wallet's {}. Refused.", other.0);
    let lamports = |account: &Value| if account.is_null() { Ok(0) } else { account["lamports"].as_u64().map(i128::from).context("Solana didn't show the swap's result.") };
    // Someone else pays the fee and any deposit: the wallet's SOL only grows.
    anyhow::ensure!(lamports(wallet_after)? - lamports(wallet_before)? >= i128::from(minimum), "The swap would give less SOL than quoted. Refused.");
    Ok(())
}

/// A gasless swap paying `amount` of `coin` (its millionths) for SOL,
/// simulated and checked; none if Jupiter won't pay Solana's fee for it
/// (it pays for swaps worth about $10 or more by wallets with little SOL,
/// and for market makers' quotes).
pub fn gasless(network: &Solana, payer: Pubkey, coin: Coin, amount: u64) -> Result<Option<Gasless>> {
    anyhow::ensure!(amount > 0, "Enter an amount to swap.");
    let (name, mint_text) = (coin.name(), coin.mint(network));
    let taker = text(&payer);
    let found = ask(MAIN, |agent| {
        Ok(agent
            .get(&format!("{MAIN}{ORDER}"))
            .query("inputMint", mint_text)
            .query("outputMint", WRAPPED_SOL)
            .query("amount", &amount.to_string())
            .query("taker", &taker)
            .query("slippageBps", &SLIPPAGE_BPS.to_string())
            .query("maxSupportedTransactionVersion", "0")
            .call()?)
    })
    .map_err(|error| {
        if status(&error) == Some(400) {
            anyhow!("No swap route for that amount. Try a different amount.")
        } else {
            anyhow!("Couldn't reach the swap service. Try again in a moment. ({error})")
        }
    })?;
    let Some(order) = check_order(&found, &taker, mint_text, WRAPPED_SOL, amount, name)? else { return Ok(None) };
    let (message, slot, blockhash) = inspect_gasless(&order.wire, &payer)?;

    // What the wallet holds now and what Solana says it would hold after,
    // from the same service: the wallet and both its stablecoin accounts.
    let other = coin.other();
    let watched = [taker.clone(), text(&holding(network, payer, coin)?.0), text(&holding(network, payer, other)?.0)];
    let encoded = STANDARD.encode(&order.wire);
    let (now, simulated) = network.first(|rpc| {
        let now = rpc.call("getMultipleAccounts", json!([watched, { "commitment": "confirmed", "encoding": "jsonParsed" }]), None)?;
        let simulated = rpc.call(
            "simulateTransaction",
            json!([encoded, {
                "sigVerify": false, "replaceRecentBlockhash": false, "commitment": "confirmed", "encoding": "base64",
                "accounts": { "encoding": "jsonParsed", "addresses": watched },
            }]),
            None,
        )?;
        Ok((now, simulated))
    })?;
    let value = &simulated["value"];
    anyhow::ensure!(value["err"].is_null(), "Solana says this swap would fail right now. Try again in a moment.");
    let before = now["value"].as_array().context("Solana didn't show this wallet's balances.")?;
    let after = value["accounts"].as_array().context("Solana didn't show the swap's result.")?;
    check_gasless_outcome(before, after, &payer, (name, mint_text), (other.name(), other.mint(network)), amount, order.minimum)?;
    Ok(Some(Gasless {
        payer,
        coin,
        blockhash,
        last_valid_height: order.last_valid_height,
        expire_at: order.expire_at,
        output: order.output,
        minimum: order.minimum,
        fee_bps: order.fee_bps,
        request_id: order.request_id,
        wire: order.wire,
        message,
        slot,
    }))
}

/// What Jupiter's answer to a gasless swap says.
fn executed(found: &Value) -> Executed {
    let code = found["code"].as_i64();
    let signature = found["signature"].as_str().filter(|s| bs58::decode(s).into_vec().is_ok_and(|b| b.len() == 64)).map(str::to_owned);
    let message = match code {
        Some(6001) => "the price moved more than half a percent before it went through".to_owned(),
        Some(-1005) => "the quote expired before it was sent".to_owned(),
        _ => match found["error"].as_str().map(str::trim).filter(|e| !e.is_empty()) {
            Some(error) => format!("Jupiter says \"{error}\""),
            None => code.map_or_else(|| "Jupiter gave no reason".to_owned(), |code| format!("Jupiter's code {code}")),
        },
    };
    Executed { signature, landed: found["status"] == "Success" && code.unwrap_or(0) == 0, message }
}

/// Hands the swap, signed by the wallet, to Jupiter, which adds the fee
/// payer's signature, sends it and waits for it to land. An error only
/// when Jupiter gave no clear answer: the swap may then still land.
pub fn execute(order: &Gasless, wire: &[u8]) -> Result<Executed> {
    let agent = ureq::AgentBuilder::new().timeout(EXECUTE_WAIT).user_agent("orien-wallet").build();
    let request = json!({ "signedTransaction": STANDARD.encode(wire), "requestId": order.request_id });
    match ask_on(&agent, MAIN, |agent| Ok(agent.post(&format!("{MAIN}{EXECUTE}")).send_json(&request)?)) {
        Ok(found) => Ok(executed(&found)),
        Err(error) => match error.downcast::<ureq::Error>() {
            // Turned away (busy twice, or the request refused): Jupiter
            // didn't take it, unless its answer names a transaction.
            Ok(ureq::Error::Status(code, response)) if (400..500).contains(&code) && code != 408 => {
                let found: Value = response.into_json().unwrap_or(Value::Null);
                let mut answer = executed(&found);
                answer.landed = false;
                if found["error"].is_null() && found["code"].is_null() {
                    answer.message = if code == 429 { "Jupiter is busy".to_owned() } else { format!("Jupiter turned it away ({code})") };
                }
                Ok(answer)
            }
            Ok(error) => Err(error.into()),
            Err(error) => Err(error),
        },
    }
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
        assert_eq!((Coin::Usdc.other(), Coin::Usdt.other()), (Coin::Usdt, Coin::Usdc));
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

    /// A transaction with `signers` signature slots (all empty) and
    /// `keys` (the signers first), its message `prefix`ed with a version
    /// byte if any, and a recent blockhash of 5s.
    fn gasless_wire(signers: usize, keys: &[Pubkey], prefix: Option<u8>) -> Vec<u8> {
        let mut wire = vec![signers as u8];
        wire.extend(vec![0; 64 * signers]);
        wire.extend(prefix);
        wire.extend([signers as u8, 0, 1, keys.len() as u8 + 1]);
        for key in keys {
            wire.extend(key);
        }
        wire.extend([9; 32]);
        wire.extend([5; 32]);
        wire.push(0);
        if prefix.is_some() {
            wire.push(0);
        }
        wire
    }

    #[test]
    fn gasless_swaps_are_paid_for_by_someone_else_and_signed_in_the_wallets_own_slot() {
        let key = Keypair::from_secret(&[7; 32]);
        let wallet = key.pubkey();
        let (jupiter, maker, other) = ([1; 32], [2; 32], [3; 32]);
        // Two signers, the wallet second; legacy and version 0.
        for prefix in [None, Some(0x80)] {
            let wire = gasless_wire(2, &[jupiter, wallet], prefix);
            let (message, slot, blockhash) = inspect_gasless(&wire, &wallet).unwrap();
            assert_eq!((message.start, slot, blockhash), (1 + 128, 1 + 64, [5; 32]));
        }
        // Three: the market maker's and the wallet's, either way round.
        let wire = gasless_wire(3, &[jupiter, wallet, maker], Some(0x80));
        assert_eq!(inspect_gasless(&wire, &wallet).unwrap().1, 1 + 64);
        let wire = gasless_wire(3, &[jupiter, maker, wallet], Some(0x80));
        let (message, slot, blockhash) = inspect_gasless(&wire, &wallet).unwrap();
        assert_eq!((message.start, slot), (1 + 192, 1 + 128));

        // The wallet signs its own slot, and nothing else.
        let order = Gasless {
            payer: wallet, coin: Coin::Usdt, blockhash, last_valid_height: None, expire_at: None, output: 0, minimum: 0, fee_bps: 2,
            request_id: "r".into(), wire: wire.clone(), message: message.clone(), slot,
        };
        let signed = order.signed(&key).unwrap();
        assert_eq!(&signed[slot..slot + 64], &key.sign(&wire[message.clone()])[..]);
        assert_eq!((&signed[..slot], &signed[slot + 64..]), (&wire[..slot], &wire[slot + 64..]));
        assert_eq!(order.signature(&signed).unwrap(), text(&key.sign(&wire[message])));
        assert!(order.signed(&Keypair::from_secret(&[8; 32])).is_err());

        let refused = |wire: &[u8]| inspect_gasless(wire, &wallet).unwrap_err().to_string();
        // The wallet as the fee payer, or not a signer at all.
        assert_eq!(refused(&gasless_wire(2, &[wallet, jupiter], Some(0x80))), "This swap would have this wallet pay Solana's fee. Refused.");
        assert_eq!(refused(&gasless_wire(2, &[jupiter, maker], Some(0x80))), "The swap isn't signed by this wallet. Refused.");
        assert_eq!(refused(&gasless_wire(2, &[jupiter, maker, wallet], Some(0x80))), "The swap isn't signed by this wallet. Refused.");
        // Already signed for the wallet.
        let mut signed = gasless_wire(2, &[jupiter, wallet], Some(0x80));
        signed[65] = 1;
        assert_eq!(refused(&signed), "The swap already carries a signature for this wallet. Refused.");
        // One signer, or four.
        assert!(refused(&gasless_wire(1, &[wallet], Some(0x80))).contains("unexpected signatures"));
        assert!(refused(&gasless_wire(4, &[jupiter, maker, other, wallet], Some(0x80))).contains("unexpected signatures"));
        // A header that disagrees with the signatures given.
        let mut header = gasless_wire(2, &[jupiter, wallet], Some(0x80));
        header[1 + 128 + 1] = 3;
        assert_eq!(refused(&header), "The swap transaction is malformed.");
        // Version 1.
        assert_eq!(refused(&gasless_wire(2, &[jupiter, wallet], Some(0x81))), "Unknown Solana transaction version.");
        // Cut short.
        let whole = gasless_wire(2, &[jupiter, wallet], Some(0x80));
        assert!(inspect_gasless(&whole[..whole.len() - 40], &wallet).is_err());
    }

    fn usdt_order(taker: &str) -> Value {
        json!({
            "inputMint": devnet_usdc::MAINNET_USDT, "outputMint": WRAPPED_SOL, "swapMode": "ExactIn", "inAmount": "20000000",
            "outAmount": "100000000", "otherAmountThreshold": "100000000", "slippageBps": 0, "feeBps": 2,
            "platformFee": { "amount": "20000", "feeBps": 2, "feeMint": WRAPPED_SOL }, "gasless": true, "router": "jupiterz",
            "transaction": STANDARD.encode([1, 2, 3]), "requestId": "abc", "transactionVersion": 0, "lastValidBlockHeight": "321", "taker": taker,
        })
    }

    #[test]
    fn gasless_orders_bind_the_pair_amount_minimum_and_fee() {
        let check = |found: &Value| check_order(found, "me", devnet_usdc::MAINNET_USDT, WRAPPED_SOL, 20_000_000, "USDT");
        let order = check(&usdt_order("me")).unwrap().unwrap();
        assert_eq!((order.output, order.minimum, order.fee_bps, order.last_valid_height, order.expire_at), (100_000_000, 100_000_000, 2, Some(321), None));
        assert_eq!((order.request_id.as_str(), order.wire.as_slice()), ("abc", &[1, 2, 3][..]));

        // Jupiter won't pay the fee: not gasless, no transaction, or refused.
        let changed = |key: &str, value: Value| {
            let mut found = usdt_order("me");
            found[key] = value;
            check(&found)
        };
        assert!(changed("gasless", json!(false)).unwrap().is_none());
        assert!(changed("gasless", Value::Null).unwrap().is_none());
        assert!(changed("transaction", json!("")).unwrap().is_none());
        assert!(changed("transaction", Value::Null).unwrap().is_none());
        assert!(changed("errorCode", json!(3)).unwrap().is_none());
        assert!(changed("errorCode", json!(2)).unwrap().is_none());
        assert_eq!(changed("errorCode", json!(1)).err().unwrap().to_string(), "This wallet doesn't hold enough USDT for this swap.");

        // Jupiter's fee: up to 1%.
        assert!(changed("feeBps", json!(100)).unwrap().is_some());
        assert_eq!(changed("feeBps", json!(101)).err().unwrap().to_string(), "Jupiter's fee for this swap is too high. Refused.");
        let mut unsaid = usdt_order("me");
        unsaid.as_object_mut().unwrap().remove("feeBps");
        assert_eq!(check(&unsaid).unwrap().unwrap().fee_bps, 2);
        unsaid.as_object_mut().unwrap().remove("platformFee");
        assert!(check(&unsaid).is_err());

        // The least it may give: above zero, at most the quote, within half a percent.
        assert!(changed("otherAmountThreshold", json!("99500000")).unwrap().is_some());
        assert!(changed("otherAmountThreshold", json!("99499999")).is_err());
        assert!(changed("otherAmountThreshold", json!("100000001")).is_err());
        assert!(changed("otherAmountThreshold", json!("0")).is_err());
        assert!(changed("outAmount", Value::Null).is_err());

        // The pair, the amount, the wallet and the kind of transaction.
        assert!(changed("inputMint", json!(MAINNET_USDC)).is_err());
        assert!(changed("outputMint", json!(MAINNET_USDC)).is_err());
        assert!(changed("swapMode", json!("ExactOut")).is_err());
        assert!(changed("inAmount", json!("20000001")).is_err());
        assert!(check(&usdt_order("someone else")).is_err());
        assert!(changed("transactionVersion", json!(1)).is_err());
        assert!(changed("transactionVersion", json!("v0")).unwrap().is_some());
        assert!(changed("requestId", json!("")).is_err());
        // A market maker's quote lapses: in seconds, or milliseconds.
        assert_eq!(changed("expireAt", json!("1800000000")).unwrap().unwrap().expire_at, Some(1_800_000_000));
        assert_eq!(changed("expireAt", json!(1_800_000_000_000_u64)).unwrap().unwrap().expire_at, Some(1_800_000_000));
    }

    #[test]
    fn gasless_swaps_only_take_the_coin_paid_and_give_sol() {
        let payer = Keypair::from_secret(&[7; 32]).pubkey();
        let usdt = ("USDT", devnet_usdc::MAINNET_USDT);
        let usdc = ("USDC", MAINNET_USDC);
        let wallet = |lamports: u64| json!({ "owner": text(&SYSTEM_PROGRAM), "lamports": lamports, "space": 0, "data": ["", "base64"] });
        let token = |mint: &str, amount: u64| json!({ "owner": devnet_usdc::TOKEN, "lamports": 2_039_280, "data": { "parsed": { "info": {
            "owner": text(&payer), "mint": mint, "state": "initialized", "tokenAmount": { "amount": amount.to_string(), "decimals": 6 } } } } });
        let before = [Value::Null, token(usdt.1, 50_000_000), token(usdc.1, 7)];
        let after = [wallet(99_800_000), token(usdt.1, 30_000_000), token(usdc.1, 7)];
        let check = |after: &[Value]| check_gasless_outcome(&before, after, &payer, usdt, usdc, 20_000_000, 99_500_000).map_err(|e| e.to_string());
        assert_eq!(check(&after), Ok(()));
        let with = |at: usize, value: Value| {
            let mut after = after.clone();
            after[at] = value;
            check(&after)
        };
        assert_eq!(with(0, wallet(99_499_999)), Err("The swap would give less SOL than quoted. Refused.".into()));
        assert_eq!(with(0, Value::Null), Err("The swap would hand this wallet to a program. Refused.".into()));
        let mut owned = wallet(99_800_000);
        owned["owner"] = json!(devnet_usdc::TOKEN);
        assert_eq!(with(0, owned), Err("The swap would hand this wallet to a program. Refused.".into()));
        let mut grown = wallet(99_800_000);
        grown["space"] = json!(8);
        assert_eq!(with(0, grown), Err("The swap would change this wallet's account. Refused.".into()));
        assert_eq!(with(1, token(usdt.1, 29_999_999)), Err("The swap would take a different amount of USDT. Refused.".into()));
        assert_eq!(with(1, token(usdt.1, 30_000_001)), Err("The swap would take a different amount of USDT. Refused.".into()));
        assert_eq!(with(2, token(usdc.1, 6)), Err("The swap would change this wallet's USDC. Refused.".into()));
        assert_eq!(with(2, Value::Null), Err("The swap would change this wallet's USDC. Refused.".into()));
        assert_eq!(with(1, token(usdc.1, 30_000_000)), Err("Unexpected USDT account.".into()));
        for (at, coin) in [(1, usdt), (2, usdc)] {
            let mut lent = after[at].clone();
            lent["data"]["parsed"]["info"]["delegate"] = json!(text(&[4; 32]));
            assert_eq!(with(at, lent), Err(format!("The swap would let someone else spend this wallet's {}. Refused.", coin.0)));
            let mut closable = after[at].clone();
            closable["data"]["parsed"]["info"]["closeAuthority"] = json!(text(&[4; 32]));
            assert_eq!(with(at, closable), Err(format!("The swap would let someone else close this wallet's {} account. Refused.", coin.0)));
        }
        assert!(check(&after[..2]).is_err());
    }

    #[test]
    fn jupiters_answer_to_a_gasless_swap_says_whether_it_landed() {
        let signature = text(&[3; 64]);
        let landed = executed(&json!({ "status": "Success", "code": 0, "signature": signature }));
        assert_eq!((landed.landed, landed.signature.as_deref()), (true, Some(signature.as_str())));
        let slipped = executed(&json!({ "status": "Failed", "code": 6001, "signature": signature, "error": "custom program error: 0x1771" }));
        assert_eq!((slipped.landed, slipped.signature.is_some()), (false, true));
        assert_eq!(slipped.message, "the price moved more than half a percent before it went through");
        let lapsed = executed(&json!({ "status": "Failed", "code": -1005, "error": "Transaction expired" }));
        assert_eq!((lapsed.landed, lapsed.signature, lapsed.message.as_str()), (false, None, "the quote expired before it was sent"));
        assert_eq!(executed(&json!({ "status": "Failed", "code": -1, "error": "Order not found" })).message, "Jupiter says \"Order not found\"");
        assert!(!executed(&json!({ "status": "Success", "code": -1, "signature": signature })).landed);
        assert!(executed(&json!({ "status": "Success", "signature": "not a signature" })).signature.is_none());
        assert!(executed(&json!({ "status": "Success", "signature": text(&[3; 32]) })).signature.is_none());
    }

    #[test]
    fn a_market_makers_quote_is_used_only_while_it_has_time_left() {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let order = |expire_at| Gasless {
            payer: [0; 32], coin: Coin::Usdc, blockhash: [0; 32], last_valid_height: None, expire_at, output: 0, minimum: 0, fee_bps: 0,
            request_id: String::new(), wire: Vec::new(), message: 0..0, slot: 0,
        };
        assert!(!order(None).expired());
        assert!(!order(Some(now + 30)).expired());
        assert!(order(Some(now + 2)).expired());
        assert!(order(Some(now - 1)).expired());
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

    /// Asks Jupiter for a gasless swap of 20 USDT for SOL, for a wallet
    /// named in ORIEN_SOL_WALLET (holding 20 USDT and under 0.01 SOL, for
    /// Jupiter's gas wallet; any wallet, for a market maker's quote), and
    /// simulates and checks it; signs and sends nothing.
    #[test]
    #[ignore]
    fn simulates_a_real_gasless_swap() {
        let Ok(owner) = std::env::var("ORIEN_SOL_WALLET") else { return };
        let network = Solana::mainnet();
        match gasless(&network, address(&owner).unwrap(), Coin::Usdt, 20_000_000).unwrap() {
            Some(order) => eprintln!(
                "20 USDT -> {} lamports (at least {}), Jupiter's fee {} bps, last valid height {:?}, expires {:?}",
                order.output, order.minimum, order.fee_bps, order.last_valid_height, order.expire_at
            ),
            None => eprintln!("Jupiter won't pay Solana's fee for this wallet's swap."),
        }
    }
}
