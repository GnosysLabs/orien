//! Portfolio RPC lives behind the same wallet-only guard as native payments.
//! Only public addresses and review summaries cross the webview boundary.

use bitcoin::secp256k1::{Secp256k1, SecretKey};
use orien_net::{keys::Wallet, store::write_replacing};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use zeroize::Zeroizing;

type Result<T> = std::result::Result<T, String>;
const OFFLINE: &str = "Network unavailable. Refresh to try again.";
const EXPIRED: &str = "Transfer changed or expired. Review again.";
const SETUP: &str = "Unlock once to derive the public addresses for this wallet.";
const RECORD: &str =
    "Could not verify the last transfer. Check the transaction before sending again.";
macro_rules! ensure {
    ($condition:expr,$message:expr) => {
        if !($condition) {
            return Err($message.into());
        }
    };
}
mod btc;
mod evm;
mod history;

fn client() -> &'static ureq::Agent {
    static HTTP: OnceLock<ureq::Agent> = OnceLock::new();
    HTTP.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(9))
            .redirects(0)
            .build()
    })
}

fn parse(raw: &str, decimals: usize) -> Result<u128> {
    let bad = "Enter a positive decimal amount within the asset’s precision.";
    let (whole, frac) = raw.split_once('.').unwrap_or((raw, ""));
    ensure!(
        !whole.is_empty()
            && raw.len() <= 48
            && frac.len() <= decimals
            && whole
                .bytes()
                .chain(frac.bytes())
                .all(|c| c.is_ascii_digit()),
        bad
    );
    format!("{whole}{frac:0<decimals$}")
        .parse::<u128>()
        .ok()
        .filter(|v| *v > 0)
        .ok_or_else(|| bad.into())
}
fn show(value: u128, decimals: usize) -> String {
    let scale = 10u128.pow(decimals as u32);
    format!("{}.{:0decimals$}", value / scale, value % scale)
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
}

#[derive(Serialize, Deserialize, PartialEq)]
struct Addresses {
    bitcoin: String,
    evm: String,
}

fn with_key<T>(
    wallet: &Wallet,
    bitcoin: bool,
    f: impl FnOnce(&SecretKey) -> Result<T>,
) -> Result<T> {
    let bytes = Zeroizing::new(if bitcoin {
        wallet.bitcoin_secret()
    } else {
        wallet.evm_secret()
    });
    let mut key = SecretKey::from_slice(bytes.as_ref()).map_err(|_| SETUP)?;
    let result = f(&key);
    key.non_secure_erase();
    result
}
impl Addresses {
    fn new(wallet: &Wallet) -> Result<Self> {
        Ok(Self {
            bitcoin: with_key(wallet, true, |k| Ok(btc::address(k).to_string()))?,
            evm: with_key(wallet, false, |k| Ok(evm::address(k)))?,
        })
    }
    fn load(root: &Path, owner: &str) -> Option<Self> {
        let raw = fs::read(root.join("chains-v1").join(owner)).ok()?;
        let a: Self = serde_json::from_slice(&raw).ok()?;
        (btc::validate(&a.bitcoin).ok()?.script_pubkey().is_p2wpkh()
            && evm::recipient(&a.evm).ok()? == a.evm)
            .then_some(a)
    }
}
pub fn cache(root: &Path, wallet: &Wallet) -> Result<()> {
    let dir = root.join("chains-v1");
    let bytes = serde_json::to_vec(&Addresses::new(wallet)?).map_err(|_| SETUP)?;
    fs::create_dir_all(&dir)
        .and_then(|_| write_replacing(&dir.join(wallet.address().to_string()), &bytes, true))
        .map_err(|_| SETUP.into())
}

#[derive(Serialize)]
struct Summary {
    network: &'static str,
    unit: String,
    recipient: String,
    amount: String,
    fee: String,
    estimate: bool,
}
enum Plan {
    Bitcoin(btc::Plan),
    Evm(evm::Plan),
}
struct Review {
    id: u64,
    owner: String,
    generation: u64,
    chain: u64,
    addresses: Addresses,
    summary: Summary,
    plan: Plan,
    at: Instant,
}
static REVIEW: Mutex<Option<Review>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Catalog,
    Setup,
    Prices,
    SolanaUsdt,
    History {
        chain: i64,
        unit: String,
        cursor: Option<String>,
    },
    Balances {
        chain: u64,
    },
    Quote {
        chain: u64,
        unit: String,
        to: String,
        amount: String,
    },
    Send {
        id: u64,
    },
    Receipt {
        chain: u64,
    },
    Rebroadcast {
        chain: u64,
        hash: String,
    },
}

fn prices() -> Result<Value> {
    const URL: &str = concat!(
        "https://api.coingecko.com/api/v3/simple/price?",
        "ids=ethereum,bitcoin,solana,binancecoin,avalanche-2,polygon-ecosystem-token,usd-coin,tether&vs_currencies=usd"
    );
    let res: Value = client()
        .get(URL)
        .call()
        .map_err(|_| OFFLINE)?
        .into_json()
        .map_err(|_| OFFLINE)?;
    let mut out = json!({});
    for (ticker, id) in [
        ("BTC", "bitcoin"),
        ("ETH", "ethereum"),
        ("SOL", "solana"),
        ("POL", "polygon-ecosystem-token"),
        ("BNB", "binancecoin"),
        ("AVAX", "avalanche-2"),
        ("USDC", "usd-coin"),
        ("USDT", "tether"),
    ] {
        out[ticker] = json!(res[id]["usd"].as_f64().filter(|n| *n > 0.0));
    }
    Ok(out)
}

fn receipt(path: &Path, chain: u64) -> Result<Value> {
    let raw = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Value::Null),
        Err(_) => return Err(RECORD.into()),
    };
    let mut last: Value = serde_json::from_slice(&raw).map_err(|_| RECORD)?;
    // The signed wire is only for recovering a lost submission. Never return it to JS.
    last.as_object_mut().ok_or(RECORD)?.remove("wire");
    let hash = last["hash"].as_str().ok_or(RECORD)?;
    let status = if chain == 0 {
        btc::status(hash)
    } else {
        evm::network(chain)?.status(hash)
    };
    last["status"] = json!(status.unwrap_or("Unknown"));
    Ok(last)
}
fn ready(path: &Path, chain: u64) -> Result<Value> {
    let last = receipt(path, chain)?;
    ensure!(
        last.is_null() || matches!(last["status"].as_str(), Some("Confirmed" | "Failed")),
        "Check the previous payment on this network before sending again."
    );
    Ok(last)
}

pub trait Host {
    fn root(&self) -> &Path;
    fn solana_address(&self) -> Option<String>;
    fn can_send(&self) -> bool;
    fn check(&self) -> Result<()>;
    fn writer(&self, payment: bool) -> Result<fs::File>;
    fn unlock(&self, prompt: &str) -> Result<Wallet>;
    fn available(&self) -> Result<()>;
}

pub fn run(host: &impl Host, generation: u64, owner: &str, request: Request) -> Result<Value> {
    let check = || host.check();
    check()?;
    let root = host.root();
    let addresses = Addresses::load(root, owner);
    let records = root.join("chain-sends-v1").join(owner);
    let record = |chain: u64| records.join(chain.to_string());
    match request {
        Request::Prices => prices(),
        Request::History { chain, unit, cursor } => {
            let page = history::read(host, addresses, chain, &unit, cursor.as_deref())?;
            Ok(json!(page))
        }
        Request::SolanaUsdt => {
            use orien_swap::solana::{self, Solana};
            let address = host.solana_address().ok_or(SETUP)?;
            let payer = solana::address(&address).map_err(|_| SETUP)?;
            let mint = solana::address(solana::devnet_usdc::MAINNET_USDT).map_err(|_| OFFLINE)?;
            let balance = Solana::mainnet()
                .token_balance(&payer, &mint)
                .map_err(|_| OFFLINE)?;
            Ok(json!(show(balance.into(), 6)))
        }
        Request::Catalog => {
            let mut networks = vec![json!({"chain":0,"name":"Bitcoin","units":["BTC"]})];
            networks.extend(
                evm::CHAINS
                    .iter()
                    .map(|n| json!({"chain":n.id,"name":n.name,"units":n.units()})),
            );
            Ok(json!({"networks":networks,"addresses":addresses,"canSend":host.can_send()}))
        }
        Request::Setup => {
            // Only public metadata is written here. Payment commands still require writer().
            let _writer = host.writer(false)?;
            let prompt = "derive this wallet’s public Bitcoin and Ethereum-compatible addresses";
            let wallet = host.unlock(prompt)?;
            check()?;
            cache(root, &wallet)?;
            Ok(Value::Null)
        }
        Request::Balances { chain } => {
            let addresses = addresses.ok_or(SETUP)?;
            if chain == 0 {
                btc::balance(&addresses.bitcoin)
            } else {
                evm::network(chain)?.balances(&addresses.evm)
            }
        }
        Request::Receipt { chain } => receipt(&record(chain), chain),
        Request::Rebroadcast { chain, hash } => {
            let _writer = host.writer(true)?;
            let path = record(chain);
            let mut last = receipt(&path, chain)?;
            ensure!(last["hash"] == hash, EXPIRED);
            if !matches!(last["status"].as_str(), Some("Unknown" | "Pending")) {
                return Ok(last);
            }
            let saved: Value = serde_json::from_slice(&fs::read(&path).map_err(|_| RECORD)?)
                .map_err(|_| RECORD)?;
            let raw = saved["wire"].as_str().ok_or(RECORD)?;
            let bytes = hex::decode(raw).map_err(|_| RECORD)?;
            if chain == 0 {
                let tx: bitcoin::Transaction =
                    bitcoin::consensus::deserialize(&bytes).map_err(|_| RECORD)?;
                ensure!(tx.compute_txid().to_string() == hash, RECORD);
            } else {
                use sha3::{Digest, Keccak256};
                ensure!(
                    format!("0x{}", hex::encode(Keccak256::digest(&bytes))) == hash,
                    RECORD
                );
                evm::network(chain)?.check()?;
            }
            host.available()?;
            check()?;
            let accepted = if chain == 0 {
                btc::broadcast(raw, &hash)
            } else {
                evm::network(chain)?.broadcast(raw, &hash)
            };
            ensure!(
                accepted,
                "No acknowledgement. Check the original transaction ID before trying again."
            );
            last["status"] = json!("Pending");
            Ok(last)
        }
        Request::Quote {
            chain,
            unit,
            to,
            amount,
        } => {
            let addresses = addresses.ok_or(SETUP)?;
            ready(&record(chain), chain)?;
            let (plan, summary) = if chain == 0 {
                ensure!(unit == "BTC", "Invalid asset.");
                let (p, s) = btc::prepare(&addresses.bitcoin, to.trim(), amount.trim())?;
                (Plan::Bitcoin(p), s)
            } else {
                let (p, s) = evm::network(chain)?.prepare(
                    &addresses.evm,
                    &unit,
                    to.trim(),
                    amount.trim(),
                )?;
                (Plan::Evm(p), s)
            };
            check()?;
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let view = json!({"id":id,"summary":summary});
            *REVIEW.lock().map_err(|_| EXPIRED)? = Some(Review {
                id,
                owner: owner.to_string(),
                generation,
                chain,
                addresses,
                summary,
                plan,
                at: Instant::now(),
            });
            Ok(view)
        }
        Request::Send { id } => {
            let _writer = host.writer(true)?;
            let r = REVIEW
                .lock()
                .map_err(|_| EXPIRED)?
                .take()
                .filter(|r| {
                    r.generation == generation
                        && r.owner == owner
                        && r.id == id
                        && addresses.as_ref() == Some(&r.addresses)
                })
                .ok_or(EXPIRED)?;
            let path = record(r.chain);
            let mut previous = ready(&path, r.chain)?;
            let mut history = previous
                .get_mut("history")
                .and_then(Value::as_array_mut)
                .map(std::mem::take)
                .unwrap_or_default();
            if let Some(row) = previous.as_object_mut() {
                row.remove("history");
                history.insert(0, previous);
                history.truncate(99);
            }
            let q = &r.summary;
            let prompt = format!(
                "send {} {} on {} to {} with {} {}",
                q.amount,
                q.unit,
                q.network,
                q.recipient,
                if q.estimate {
                    "estimated fees of"
                } else {
                    "a fee limit of"
                },
                q.fee
            );
            check()?;
            ensure!(r.at.elapsed() < Duration::from_secs(120), EXPIRED);
            let wallet = host.unlock(&prompt)?;
            ensure!(Addresses::new(&wallet)? == r.addresses, EXPIRED);
            check()?;
            let (hash, wire) = with_key(&wallet, r.chain == 0, |k| match r.plan {
                Plan::Bitcoin(p) => p.sign(k),
                Plan::Evm(p) => p.sign(k),
            })?;
            drop(wallet);
            ensure!(r.at.elapsed() < Duration::from_secs(120), EXPIRED);
            host.available()?;
            check()?;
            // A timeout is ambiguous. Save the local hash durably before the
            // first network write, and never sign again on a retry.
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|_| RECORD)?
                .as_secs();
            let mut last = json!({"summary":q,"hash":hash,"status":"Unknown","wire":wire,"time":time,"history":history});
            fs::create_dir_all(&records)
                .and_then(|_| write_replacing(&path, last.to_string().as_bytes(), true))
                .map_err(|_| RECORD)?;
            last.as_object_mut().ok_or(RECORD)?.remove("wire");
            check()?;
            let accepted = if r.chain == 0 {
                btc::broadcast(&wire, &hash)
            } else {
                evm::network(r.chain)?.broadcast(&wire, &hash)
            };
            if accepted {
                last["status"] = json!("Pending")
            }
            Ok(last)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_wallet_upgrade_and_phrase_restore_preserve_addresses() {
        use orien_net::phrase;
        use orien_swap::solana::Keypair;

        let root = std::env::temp_dir().join(format!("orien-upgrade-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let file = root.join("fixture");
        let password = Some("disposable test fixture");
        let original = Wallet::from_master_with_password(&file, [97; 32], 1, password).unwrap();
        let owner = original.address().to_string();
        let expected = Addresses::new(&original).unwrap();
        let solana = |w: &Wallet| Keypair::from_secret(&w.solana_devnet_secret()).pubkey();

        // Existing installations have an encrypted wallet but no chain cache.
        let before = fs::read(&file).unwrap();
        assert!(Addresses::load(&root, &owner).is_none());
        let reopened = Wallet::open(&file, password).unwrap();
        cache(&root, &reopened).unwrap();
        assert!(fs::read(&file).unwrap() == before);
        assert!(Addresses::load(&root, &owner).unwrap() == expected);

        let words = original.phrase().unwrap().join(" ");
        let restored =
            Wallet::from_master(&root.join("restored"), phrase::from_words(&words).unwrap(), 1)
                .unwrap();
        assert!(original.address() == restored.address());
        assert!(solana(&original) == solana(&restored));
        assert!(Addresses::new(&restored).unwrap() == expected);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn precision_and_restore() {
        assert_eq!(parse("0.000000000000000001", 18).unwrap(), 1);
        assert_eq!(show(parse("1.200", 8).unwrap(), 8), "1.2");
        for s in ["0", "-1", "+1", "2.0000001", "1e4", "NaN", "1..0"] {
            assert!(parse(s, 6).is_err());
        }
        let root = std::env::temp_dir().join(format!("orien-chain-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let make =
            |path: &str, index| Wallet::from_master(&root.join(path), [27; 32], index).unwrap();
        let a = make("a", 1);
        let addresses = Addresses::new(&a).unwrap();
        cache(&root, &a).unwrap();
        assert!(Addresses::load(&root, &a.address().to_string()).unwrap() == addresses);
        assert!(Addresses::new(&make("restored", 1)).unwrap() == addresses);
        let other = Addresses::new(&make("b", 2)).unwrap();
        assert!(other.bitcoin != addresses.bitcoin && other.evm != addresses.evm);
        fs::remove_dir_all(root).unwrap();
    }
}
