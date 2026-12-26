//! Solana requests from connected websites, such as a checkout paid in USDC
//! or USDT. They are untrusted: `orien_swap::solana::dapp` reads each
//! transaction and has Solana test it, and only the reviewed bytes are signed.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use orien_swap::solana::{
    self as net, Keypair, MAINNET_USDC, Solana,
    dapp::{self, Review},
    devnet_usdc::MAINNET_USDT,
};

const BAD: &str = "Invalid or unsupported WalletConnect request.";
const SIGN_IN: &str = "The sign-in does not match this website or your address.";
const WAITING: &str = "Your last Solana payment is still being checked. Try again in a minute.";
const OWN_PROGRAM: &str =
    "This app uses its own Solana program. Orien tested it, but cannot guarantee what it will do.";
const NOTHING: &str = "Nothing leaves your wallet in this test.";
const MAX_MESSAGE: usize = 8192;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    method: String,
    account: String,
    origin: String,
    params: Value,
    binding: String,
    expires: u64,
}

enum Plan {
    Sign(Review),
    Send(Review),
    Message(String),
}

struct Pending {
    id: u64,
    owner: String,
    generation: u64,
    addresses: Addresses,
    call: Call,
    summary: Summary,
    plan: Plan,
    at: Instant,
}

static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

// The same rule as the EVM messages.
fn readable(s: &str) -> bool {
    !s.chars().any(|c| {
        (c.is_control() && c != '\n')
            || matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    })
}

/// The text of a message, once a sign-in in it is for this site and address.
fn message(encoded: &str, origin: &str, account: &str) -> Result<String> {
    let body = dapp::message_text(encoded, MAX_MESSAGE)?;
    ensure!(readable(&body) && !body.trim().is_empty(), BAD);
    let marker = " wants you to sign in with your Solana account:";
    if body.contains(marker.trim_end_matches(':')) {
        let mut lines = body.lines();
        let domain = lines.next().and_then(|l| l.strip_suffix(marker));
        let same = |uri: &str| {
            tauri::Url::parse(uri.trim()).is_ok_and(|u| u.origin().ascii_serialization() == origin)
        };
        ensure!(
            domain.is_some()
                && domain == origin.strip_prefix("https://")
                && lines.next() == Some(account)
                && lines.filter_map(|l| l.strip_prefix("URI:")).all(same),
            SIGN_IN
        );
    }
    Ok(body)
}

/// An amount and its unit. Coins this wallet doesn't know are shown raw.
fn priced(coin: &dapp::Coin, units: u128) -> (String, &'static str) {
    match coin.as_ref().map(|mint| net::text(mint)).as_deref() {
        None => (show(units, 9), "SOL"),
        Some(MAINNET_USDC) => (show(units, 6), "USDC"),
        Some(MAINNET_USDT) => (show(units, 6), "USDT"),
        Some(_) => (units.to_string(), "raw units"),
    }
}

/// What the person reads. The app translates each line by its exact words.
fn details(review: &Review) -> String {
    let moves = |verb: &str, paying: bool| {
        let mut lines = Vec::new();
        for (coin, units) in review
            .changes
            .iter()
            .filter(|(_, units)| (*units < 0) == paying)
        {
            let (amount, unit) = priced(coin, units.unsigned_abs());
            lines.push(format!("{verb} {amount} {unit}"));
            if let (Some(mint), "raw units") = (coin, unit) {
                lines.push(format!("Token {}", net::text(mint)));
            }
        }
        lines
    };
    let mut paid = moves("You pay", true);
    paid.extend(
        review
            .paid
            .iter()
            .map(|who| format!("To {}", net::text(who))),
    );
    let deposits: Vec<_> = review
        .deposits
        .iter()
        .map(|d| {
            format!(
                "Opens a token account. Deposit {} SOL",
                show((*d).into(), 9)
            )
        })
        .collect();
    if deposits.is_empty() && !review.changes.iter().any(|(_, units)| *units < 0) {
        paid.push(NOTHING.into());
    }
    let mut programs: Vec<_> = review
        .programs
        .iter()
        .map(|p| format!("Program {}", net::text(p)))
        .collect();
    if !programs.is_empty() {
        programs.push(OWN_PROGRAM.into());
    }
    let memos = review
        .memos
        .iter()
        .map(|memo| format!("Memo {memo}"))
        .collect();
    [paid, deposits, moves("You receive", false), memos, programs]
        .into_iter()
        .filter(|part| !part.is_empty())
        .map(|part| part.join("\n"))
        .collect::<Vec<_>>()
        .join("\n\n")
}

impl Call {
    fn prepare(&self, network: &Solana, address: &str) -> Result<(Plan, Summary, String)> {
        ensure!(self.account == address, dapp::NOT_OURS);
        ensure!(evm::dapp::current(self.expires), EXPIRED);
        ensure!(
            self.binding.len() <= 120
                && !self.binding.is_empty()
                && self.origin.len() <= 300
                && tauri::Url::parse(&self.origin).is_ok_and(|url| url.scheme() == "https"
                    && url.origin().ascii_serialization() == self.origin)
                && self.params.to_string().len() <= 65536,
            BAD
        );
        // Some apps wrap the one object in a list.
        let params = match self.params.as_array().map(Vec::as_slice) {
            Some([only]) => only,
            Some(_) => return Err(BAD.into()),
            None => &self.params,
        }
        .as_object()
        .ok_or(BAD)?;
        let text = |key: &str| params.get(key).and_then(Value::as_str).ok_or(BAD);
        let mut summary = Summary {
            network: "Solana",
            unit: String::new(),
            recipient: self.origin.clone(),
            amount: String::new(),
            fee: String::new(),
            estimate: false,
        };
        let send = match self.method.as_str() {
            "solana_signMessage" => {
                ensure!(params.keys().all(|k| k == "message" || k == "pubkey"), BAD);
                ensure!(text("pubkey")? == address, dapp::NOT_OURS);
                let body = message(text("message")?, &self.origin, address)?;
                return Ok((Plan::Message(body.clone()), summary, body));
            }
            "solana_signTransaction" => false,
            "solana_signAndSendTransaction" => {
                // How to send it is the wallet's to decide.
                ensure!(
                    params
                        .get("sendOptions")
                        .is_none_or(|o| o.is_object() || o.is_null()),
                    BAD
                );
                true
            }
            _ => return Err(BAD.into()),
        };
        // Older fields beside it repeat the transaction. Only it is signed,
        // so nothing they say can matter.
        let encoded = text("transaction")?;
        ensure!(
            encoded.len() <= dapp::MAX_WIRE.div_ceil(3) * 4,
            dapp::UNREADABLE
        );
        let wire = STANDARD.decode(encoded).map_err(|_| dapp::UNREADABLE)?;
        let wallet = net::address(address).map_err(|_| SETUP)?;
        let review = dapp::review(network, wallet, &wire, send)?;
        let paid: Vec<_> = review
            .changes
            .iter()
            .filter(|(_, units)| *units < 0)
            .collect();
        if let [(coin, units)] = paid[..] {
            let (amount, unit) = priced(coin, units.unsigned_abs());
            (summary.amount, summary.unit) = (amount, unit.into());
        }
        if let Some(who) = &review.recipient {
            summary.recipient = net::text(who);
        }
        summary.fee = format!("{} SOL", show(review.fee.into(), 9));
        let details = details(&review);
        Ok((
            if send {
                Plan::Send(review)
            } else {
                Plan::Sign(review)
            },
            summary,
            details,
        ))
    }
}

fn now() -> Result<u64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| RECORD.into())
}

/// Nothing new is sent while the last payment could still go through: a
/// website that lost the answer may ask for the same payment again.
fn settled(network: &Solana, path: &Path) -> Result<()> {
    let raw = match fs::read(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(RECORD.into()),
    };
    let last: Value = serde_json::from_slice(&raw).map_err(|_| RECORD)?;
    let wire = last["wire"]
        .as_str()
        .and_then(|w| STANDARD.decode(w).ok())
        .ok_or(RECORD)?;
    let blockhash = dapp::blockhash_of(&wire).ok_or(RECORD)?;
    let (hash, time) = last["hash"]
        .as_str()
        .zip(last["time"].as_u64())
        .ok_or(RECORD)?;
    ensure!(
        dapp::settled(network, hash, &blockhash, now()?.abs_diff(time)),
        WAITING
    );
    Ok(())
}

pub(super) fn review(
    network: &Solana,
    host: &impl Host,
    owner: &str,
    generation: u64,
    addresses: Option<Addresses>,
    record: &Path,
    call: Call,
) -> Result<Value> {
    ensure!(host.can_send(), "Signing is unavailable in this build.");
    let addresses = addresses.ok_or(SETUP)?;
    // The two minutes start before the test run, not after it.
    let at = Instant::now();
    let (plan, summary, details) = call.prepare(network, &addresses.solana)?;
    if matches!(plan, Plan::Send(_)) {
        settled(network, record)?;
    }
    host.check()?;
    ensure!(evm::dapp::current(call.expires), EXPIRED);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let view = json!({"id":id,"summary":summary,"details":details});
    *PENDING.lock().map_err(|_| EXPIRED)? = Some(Pending {
        id,
        owner: owner.into(),
        generation,
        addresses,
        call,
        summary,
        plan,
        at,
    });
    Ok(view)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn approve(
    network: &Solana,
    host: &impl Host,
    owner: &str,
    generation: u64,
    addresses: Option<Addresses>,
    record: &Path,
    id: u64,
    binding: &str,
) -> Result<Value> {
    let _writer = host.writer(true)?;
    // Taken whatever comes next: a review is good for one approval.
    let p = PENDING
        .lock()
        .map_err(|_| EXPIRED)?
        .take()
        .filter(|p| {
            p.generation == generation
                && p.owner == owner
                && p.id == id
                && p.call.binding == binding
                && addresses.as_ref() == Some(&p.addresses)
        })
        .ok_or(EXPIRED)?;
    let live = || -> Result<()> {
        host.check()?;
        ensure!(
            p.at.elapsed() < Duration::from_secs(120) && evm::dapp::current(p.call.expires),
            EXPIRED
        );
        Ok(())
    };
    live()?;
    if matches!(p.plan, Plan::Send(_)) {
        settled(network, record)?;
    }
    host.available()?;
    live()?;
    let q = &p.summary;
    let wallet = host.unlock(&match p.plan {
        Plan::Message(_) => format!("sign a message for {} on Solana", p.call.origin),
        _ => format!(
            "approve the reviewed transaction for {} on Solana to {} with fees of {}",
            p.call.origin, q.recipient, q.fee
        ),
    })?;
    ensure!(Addresses::new(&wallet)? == p.addresses, EXPIRED);
    let key = Keypair::from_secret(&Zeroizing::new(wallet.solana_devnet_secret()));
    drop(wallet);
    ensure!(net::text(&key.pubkey()) == p.call.account, EXPIRED);
    live()?;
    let review = match &p.plan {
        Plan::Message(body) => return Ok(json!({"signature": dapp::sign_message(&key, body)?})),
        Plan::Sign(review) => {
            let signed = review.signed(&key)?;
            return Ok(
                json!({"signature": signed.signature, "transaction": STANDARD.encode(&signed.wire)}),
            );
        }
        Plan::Send(review) => review,
    };
    // Too late to land: say so rather than send it for nothing.
    ensure!(
        network
            .blockhash_valid(&review.blockhash)
            .map_err(|_| dapp::SILENT)?,
        dapp::LAPSED
    );
    let signed = review.signed(&key)?;
    drop(key);
    host.available()?;
    live()?;
    // A lost answer is ambiguous. Save the signed bytes durably before the
    // first network write, and never sign again.
    let hash = signed.id;
    let saved = json!({"summary":q,"origin":p.call.origin,"hash":hash,"status":"Unknown",
        "wire":STANDARD.encode(&signed.wire),"time":now()?});
    fs::create_dir_all(record.parent().ok_or(RECORD)?)
        .and_then(|_| write_replacing(record, saved.to_string().as_bytes(), true))
        .map_err(|_| RECORD)?;
    host.check()?;
    let accepted = network.send(&signed.wire).is_ok_and(|id| id == hash);
    Ok(json!({"hash":hash,"status":if accepted { "Pending" } else { "Unknown" }}))
}

#[cfg(test)]
#[path = "solana_tests.rs"]
mod tests;
