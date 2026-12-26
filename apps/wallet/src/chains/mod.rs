//! Portfolio RPC lives behind the same wallet-only guard as native payments.
//! Only public addresses and review summaries cross the webview boundary.

// Both wallet hosts use this catalog. Without ORIEN, website verification
// cannot even reach the profile challenge review.
#[cfg(all(not(debug_assertions), not(feature = "native-walletconnect")))]
compile_error!("Wallet releases require native-walletconnect for ORIEN verification.");

use bitcoin::secp256k1::{Secp256k1, SecretKey};
use orien_net::{keys::Wallet, store::write_replacing};
use orien_swap::profile::{Challenge as ProfileChallenge, Publication};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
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
const SETUP: &str = "Unlock once to verify your receiving addresses.";
const RECORD: &str =
    "Could not verify the last transfer. Check the transaction before sending again.";
macro_rules! ensure {
    ($condition:expr,$message:expr) => {
        if !($condition) {
            return Err($message.into());
        }
    };
}
mod address_book;
mod btc;
mod dapp_icon;
mod evm;
mod history;
#[cfg(feature = "native-walletconnect")]
mod orien;
#[cfg(feature = "native-walletconnect")]
pub(crate) use orien::payment::OrnPayment;
mod recovery;
mod solana;
use recovery::{Outcome, inspect, ready};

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

// Keep verified addresses warm for balance and activity requests.
// Never promote legacy files or profile links to verified receive addresses.
struct VerifiedEntry {
    addresses: Addresses,
    persisted: bool,
}
type Verified = HashMap<(PathBuf, String), VerifiedEntry>;
static VERIFIED: OnceLock<Mutex<Verified>> = OnceLock::new();
fn verified() -> &'static Mutex<Verified> {
    VERIFIED.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Addresses {
    solana: String,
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

pub(crate) fn check_profile(
    c: &ProfileChallenge,
    account: i64,
    name: &str,
    owner: &str,
) -> Result<u64> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| EXPIRED)?
        .as_secs();
    ensure!(
        c.account == account
            && account > 0
            && c.name == name
            && c.orn == owner
            && (3..=20).contains(&name.len())
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && c.nonce_bytes().is_ok()
            && c.expires > now
            && c.expires <= now + 420,
        "This profile link changed or expired. Review it again."
    );
    Ok(now)
}

/// Sign exactly the reviewed group. Reserve an ORN identity key before use,
/// even if submission subsequently fails. Never create a spending order.
pub(crate) fn profile_proof(
    root: &Path,
    wallet: &mut Wallet,
    origin: &str,
    challenge: ProfileChallenge,
) -> Result<Publication> {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    let owner = wallet.address().to_string();
    let now = check_profile(&challenge, challenge.account, &challenge.name, &owner)?;
    let nonce = challenge.nonce_bytes().map_err(|_| EXPIRED)?;
    let sol = orien_swap::solana::Keypair::from_secret(&wallet.solana_devnet_secret());
    let proof = with_key(wallet, true, |btc| {
        with_key(wallet, false, |evm| {
            Ok(orien_swap::profile::sign(
                origin,
                challenge.account,
                &owner,
                &nonce,
                &sol,
                btc,
                evm,
            ))
        })
    })?;
    let (purpose, digest) = challenge.statement(origin, &proof);
    let (slot, leaf) = crate::signin_slots::reserve(root, &owner)?;
    let signature = wallet
        .sign_in(slot, leaf, &purpose, &digest, now, challenge.expires)
        .map_err(|_| "Could not sign the profile link with this wallet.")?;
    let signature = URL_SAFE_NO_PAD.encode(borsh::to_vec(&signature).map_err(|_| EXPIRED)?);
    Ok(Publication {
        challenge,
        proof,
        signature,
    })
}

impl Addresses {
    fn new(wallet: &Wallet) -> Result<Self> {
        Ok(Self {
            solana: {
                use orien_swap::solana::{self, Keypair};
                let key = Keypair::from_secret(&wallet.solana_devnet_secret());
                solana::text(&key.pubkey())
            },
            bitcoin: with_key(wallet, true, |k| Ok(btc::address(k).to_string()))?,
            evm: with_key(wallet, false, |k| Ok(evm::address(k)))?,
        })
    }
    fn load(root: &Path, owner: &str) -> Option<Self> {
        let id = (root.to_owned(), owner.to_owned());
        let mut book = verified().lock().ok()?;
        if let Some(entry) = book.get(&id) {
            return Some(entry.addresses.clone());
        }
        let addresses = address_book::load(root, owner)?;
        book.insert(
            id,
            VerifiedEntry {
                addresses: addresses.clone(),
                persisted: true,
            },
        );
        Some(addresses)
    }
}

pub fn verified_solana(root: &Path, owner: &str) -> Option<String> {
    Addresses::load(root, owner).map(|a| a.solana)
}

pub fn cache(root: &Path, wallet: &Wallet) -> Result<()> {
    let addresses = Addresses::new(wallet)?;
    let owner = wallet.address().to_string();
    let mut book = verified().lock().map_err(|_| SETUP)?;
    let id = (root.to_owned(), owner.clone());
    if !book
        .get(&id)
        .is_some_and(|entry| entry.persisted && entry.addresses == addresses)
    {
        // A storage failure must not prevent access to an unlocked wallet.
        // Never substitute a plain file if protected storage is unavailable.
        let persisted = address_book::save(root, &owner, &addresses).is_some();
        book.insert(
            id,
            VerifiedEntry {
                addresses,
                persisted,
            },
        );
    }
    Ok(())
}

pub fn forget(root: &Path, owner: &str) {
    if let Ok(mut book) = verified().lock() {
        book.remove(&(root.to_owned(), owner.to_owned()));
        address_book::remove(root, owner);
    }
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
    Message([u8; 32]),
}
struct Review {
    id: u64,
    owner: String,
    generation: u64,
    chain: u64,
    addresses: Addresses,
    summary: Summary,
    plan: Plan,
    dapp: Option<evm::dapp::Call>,
    at: Instant,
}
static REVIEW: Mutex<Option<Review>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    #[cfg(feature = "native-walletconnect")]
    OrienReview {
        call: orien::Challenge,
    },
    #[cfg(feature = "native-walletconnect")]
    OrienLinkReview {
        call: orien::link::Call,
    },
    #[cfg(feature = "native-walletconnect")]
    OrienLinkApprove {
        id: u64,
        binding: String,
    },
    #[cfg(feature = "native-walletconnect")]
    OrienPaymentReview {
        call: orien::payment::Call,
    },
    #[cfg(feature = "native-walletconnect")]
    OrienPaymentApprove {
        id: u64,
        binding: String,
    },
    #[cfg(feature = "native-walletconnect")]
    OrienApprove {
        id: u64,
        binding: String,
    },
    DappIcon {
        origin: String,
        icons: Vec<String>,
    },
    DappReview {
        call: evm::dapp::Call,
    },
    DappApprove {
        id: u64,
        binding: String,
    },
    SolanaDappReview {
        call: solana::Call,
    },
    SolanaDappApprove {
        id: u64,
        binding: String,
    },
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

pub trait Host {
    fn root(&self) -> &Path;
    fn solana_address(&self) -> Option<String>;
    fn can_send(&self) -> bool;
    fn check(&self) -> Result<()>;
    fn writer(&self, payment: bool) -> Result<fs::File>;
    fn unlock(&self, prompt: &str) -> Result<Wallet>;
    #[cfg(feature = "native-walletconnect")]
    fn unlock_profile(&self, prompt: &str) -> Result<Wallet> {
        self.unlock(prompt)
    }
    #[cfg(feature = "native-walletconnect")]
    fn unlock_sign_in(&self, prompt: &str) -> Result<Wallet> {
        self.unlock(prompt)
    }
    #[cfg(feature = "native-walletconnect")]
    fn orn_terms(&self) -> Result<(orien_ledger::Fees, u64, i128)> {
        Err("ORN payments unavailable.".into())
    }
    #[cfg(feature = "native-walletconnect")]
    fn pay_orn(&self, _payment: &OrnPayment) -> Result<()> {
        Err("ORN payments unavailable.".into())
    }
    fn available(&self) -> Result<()>;
    /// The one-time Solana addresses the open wallet paid its trades on the
    /// Exchange through.
    fn exchange_addresses(&self) -> HashSet<String> {
        HashSet::new()
    }
}

pub fn run(host: &impl Host, generation: u64, owner: &str, request: Request) -> Result<Value> {
    let check = || host.check();
    check()?;
    let root = host.root();
    let addresses = Addresses::load(root, owner);
    let records = root.join("chain-sends-v1").join(owner);
    let record = |chain: u64| records.join(chain.to_string());
    match request {
        #[cfg(feature = "native-walletconnect")]
        Request::OrienLinkReview { call } => orien::link::review(owner, generation, call),
        #[cfg(feature = "native-walletconnect")]
        Request::OrienLinkApprove { id, binding } => {
            orien::link::approve(host, owner, generation, id, &binding)
        }
        #[cfg(feature = "native-walletconnect")]
        Request::OrienReview { call } => orien::review(owner, generation, call),
        #[cfg(feature = "native-walletconnect")]
        Request::OrienPaymentReview { call } => {
            orien::payment::review(host, owner, generation, call)
        }
        #[cfg(feature = "native-walletconnect")]
        Request::OrienPaymentApprove { id, binding } => {
            orien::payment::approve(host, owner, generation, id, &binding)
        }
        #[cfg(feature = "native-walletconnect")]
        Request::OrienApprove { id, binding } => {
            orien::approve(host, owner, generation, id, &binding)
        }
        Request::SolanaDappReview { call } => {
            let network = orien_swap::solana::Solana::mainnet();
            let path = records.join("solana");
            solana::review(&network, host, owner, generation, addresses, &path, call)
        }
        Request::SolanaDappApprove { id, binding } => {
            let network = orien_swap::solana::Solana::mainnet();
            let path = records.join("solana");
            solana::approve(
                &network, host, owner, generation, addresses, &path, id, &binding,
            )
        }
        Request::DappIcon { origin, icons } => Ok(json!(dapp_icon::load(&origin, &icons))),
        Request::Prices => prices(),
        Request::History {
            chain,
            unit,
            cursor,
        } => {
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
            Ok(
                json!({"networks":networks,"addresses":addresses,"canSend":host.can_send(),
                "orien": cfg!(feature = "native-walletconnect").then_some(owner)}),
            )
        }
        Request::Setup => {
            // Approval derives public addresses only.
            let _writer = host.writer(false)?;
            let prompt = "verify and save this wallet’s public receiving addresses on this device";
            let wallet = host.unlock(prompt)?;
            check()?;
            ensure!(wallet.address().to_string() == owner, EXPIRED);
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
        Request::Receipt { chain } => {
            Ok(
                inspect(&record(chain), chain, addresses.as_ref().ok_or(SETUP)?)?
                    .map_or(Value::Null, |last| last.view),
            )
        }
        Request::Rebroadcast { chain, hash } => {
            let _writer = host.writer(true)?;
            let path = record(chain);
            let checked =
                inspect(&path, chain, addresses.as_ref().ok_or(SETUP)?)?.ok_or(EXPIRED)?;
            let mut last = checked.view;
            ensure!(last["hash"] == hash, EXPIRED);
            if !checked.retry {
                return Ok(last);
            }
            let raw = &checked.wire;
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
            last["canRetry"] = json!(false);
            Ok(last)
        }
        Request::Quote {
            chain,
            unit,
            to,
            amount,
        } => {
            let addresses = addresses.ok_or(SETUP)?;
            ready(&record(chain), chain, &addresses)?;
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
                dapp: None,
                at: Instant::now(),
            });
            Ok(view)
        }
        Request::DappReview { call } => {
            ensure!(host.can_send(), "Signing is unavailable in this build.");
            let addresses = addresses.ok_or(SETUP)?;
            let chain = call.chain;
            let (plan, summary, details) = call.prepare(&addresses.evm)?;
            if matches!(plan, Plan::Evm(_)) {
                ready(&record(chain), chain, &addresses)?;
            }
            check()?;
            ensure!(evm::dapp::current(call.expires), EXPIRED);
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let view = json!({"id":id,"summary":summary,"details":details});
            *REVIEW.lock().map_err(|_| EXPIRED)? = Some(Review {
                id,
                owner: owner.into(),
                generation,
                chain,
                addresses,
                summary,
                plan,
                dapp: Some(call),
                at: Instant::now(),
            });
            Ok(view)
        }
        Request::Send { id } | Request::DappApprove { id, .. } => {
            let binding = match &request {
                Request::DappApprove { binding, .. } => Some(binding.as_str()),
                _ => None,
            };
            let _writer = host.writer(true)?;
            let r = REVIEW
                .lock()
                .map_err(|_| EXPIRED)?
                .take()
                .filter(|r| {
                    r.generation == generation
                        && r.owner == owner
                        && r.id == id
                        && r.dapp.as_ref().map(|c| c.binding.as_str()) == binding
                        && addresses.as_ref() == Some(&r.addresses)
                })
                .ok_or(EXPIRED)?;
            let live = || {
                r.at.elapsed() < Duration::from_secs(120)
                    && r.dapp
                        .as_ref()
                        .is_none_or(|c| evm::dapp::current(c.expires))
            };
            ensure!(live(), EXPIRED);
            if let Plan::Message(hash) = r.plan {
                host.available()?;
                let call = r.dapp.as_ref().ok_or(EXPIRED)?;
                let wallet = host.unlock(&format!(
                    "sign {} for {} on {}",
                    call.method, call.origin, r.summary.network
                ))?;
                ensure!(Addresses::new(&wallet)? == r.addresses, EXPIRED);
                check()?;
                ensure!(live(), EXPIRED);
                return with_key(&wallet, false, |k| evm::dapp::sign(hash, k));
            }
            let path = record(r.chain);
            let mut previous = ready(&path, r.chain, &r.addresses)?;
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
            let prompt = if let Some(call) = &r.dapp {
                format!(
                    "approve the reviewed transaction for {} on {} to {} with fees of {}",
                    call.origin, q.network, q.recipient, q.fee
                )
            } else {
                prompt
            };
            check()?;
            ensure!(live(), EXPIRED);
            let wallet = host.unlock(&prompt)?;
            ensure!(Addresses::new(&wallet)? == r.addresses, EXPIRED);
            check()?;
            let (hash, wire) = with_key(&wallet, r.chain == 0, |k| match r.plan {
                Plan::Bitcoin(p) => p.sign(k),
                Plan::Evm(p) => p.sign(k),
                Plan::Message(_) => Err(EXPIRED.into()),
            })?;
            drop(wallet);
            ensure!(live(), EXPIRED);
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
        // Simulate a cold start. Reload without opening the encrypted wallet.
        verified()
            .lock()
            .unwrap()
            .remove(&(root.clone(), owner.clone()));
        assert!(Addresses::load(&root, &owner).unwrap() == expected);

        let words = original.phrase().unwrap().join(" ");
        let restored = Wallet::from_master(
            &root.join("restored"),
            phrase::from_words(&words).unwrap(),
            1,
        )
        .unwrap();
        assert!(original.address() == restored.address());
        assert!(solana(&original) == solana(&restored));
        assert!(Addresses::new(&restored).unwrap() == expected);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn profile_proof_matches_receive_for_the_selected_wallet() {
        let root = std::env::temp_dir().join(format!("orien-link-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let mut wallet = Wallet::from_master(&root.join("fixture"), [72; 32], 2).unwrap();
        let owner = wallet.address().to_string();
        let expected = Addresses::new(&wallet).unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let mut challenge = ProfileChallenge {
            account: 42,
            name: "Maya".into(),
            orn: "different".into(),
            nonce: hex::encode([7; 32]),
            expires: now + 300,
        };
        let origin = "https://orien.network";
        assert!(profile_proof(&root, &mut wallet, origin, challenge.clone()).is_err());
        challenge.orn = owner.clone();
        let publication = profile_proof(&root, &mut wallet, origin, challenge).unwrap();
        let proof = publication.proof;
        use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
        let signature =
            borsh::from_slice(&URL_SAFE_NO_PAD.decode(publication.signature).unwrap()).unwrap();
        let (purpose, digest) = publication.challenge.statement(origin, &proof);
        assert_eq!(
            orien_crypto::signin::verify(&signature, &purpose, &digest, now)
                .unwrap()
                .to_string(),
            owner
        );
        let (sol, btc, evm) = proof.verify(origin, 42, &owner, &[7; 32]).unwrap();
        assert_eq!(
            (sol, btc, evm),
            (expected.solana, expected.bitcoin, expected.evm)
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn restoring_a_numbered_account_recovers_all_four_address_families() {
        let root = std::env::temp_dir().join(format!("orien-numbered-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let original = Wallet::from_master(&root.join("original"), [81; 32], 2).unwrap();
        let backup = original.phrase().unwrap().join(" ");
        let master = orien_net::phrase::from_words(&backup).unwrap();
        let expected = Addresses::new(&original).unwrap();
        let first = Wallet::from_master(&root.join("first"), master, 1).unwrap();
        let different = Addresses::new(&first).unwrap();
        assert!(first.address() != original.address());
        assert!(different.solana != expected.solana);
        assert!(different.bitcoin != expected.bitcoin);
        assert!(different.evm != expected.evm);
        let account = original.account_number().unwrap();
        let password = Some("disposable fixture");
        let file = root.join("restored");
        Wallet::from_master_with_password(&file, master, account, password).unwrap();
        let restored = Wallet::open(&file, password).unwrap();
        assert_eq!(restored.account_number(), Some(2));
        assert!(restored.address() == original.address());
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
        let owner = a.address().to_string();
        let other = Addresses::new(&make("b", 2)).unwrap();
        for (dir, bytes) in [
            (
                "chains-v1",
                serde_json::to_vec(&json!({"bitcoin":other.bitcoin, "evm":other.evm})).unwrap(),
            ),
            (
                "solana-devnet-addresses-v1",
                other.solana.as_bytes().to_vec(),
            ),
        ] {
            fs::create_dir(root.join(dir)).unwrap();
            fs::write(root.join(dir).join(&owner), bytes).unwrap();
        }
        assert!(Addresses::load(&root, &owner).is_none());
        assert!(verified_solana(&root, &owner).is_none());
        cache(&root, &a).unwrap();
        assert!(Addresses::load(&root.join("different-profile"), &owner).is_none());
        assert_eq!(verified_solana(&root, &owner).unwrap(), addresses.solana);
        assert!(Addresses::load(&root, &a.address().to_string()).unwrap() == addresses);
        let cold = || {
            verified()
                .lock()
                .unwrap()
                .remove(&(root.clone(), owner.clone()));
        };
        let file = root
            .join(address_book::RECORDS)
            .join(blake3::hash(owner.as_bytes()).to_hex().as_str());
        let saved = fs::read_to_string(&file).unwrap();
        cold();
        fs::write(&file, saved.replace(&addresses.bitcoin, &other.bitcoin)).unwrap();
        assert!(Addresses::load(&root, &owner).is_none());
        let b = make("second", 2);
        let second = b.address().to_string();
        cache(&root, &b).unwrap();
        let second_file = root
            .join(address_book::RECORDS)
            .join(blake3::hash(second.as_bytes()).to_hex().as_str());
        fs::copy(second_file, &file).unwrap();
        assert!(Addresses::load(&root, &owner).is_none());
        cache(&root, &a).unwrap();
        cold();
        assert!(Addresses::load(&root, &owner).unwrap() == addresses);
        forget(&root, &owner);
        assert!(Addresses::load(&root, &owner).is_none());
        assert!(Addresses::load(&root, &second).unwrap() == other);
        assert!(Addresses::new(&make("restored", 1)).unwrap() == addresses);
        assert!(other.bitcoin != addresses.bitcoin && other.evm != addresses.evm);
        fs::remove_dir_all(root).unwrap();
    }
}
