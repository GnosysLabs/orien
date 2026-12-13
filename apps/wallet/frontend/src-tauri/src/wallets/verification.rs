//! Orien Network links an ORN proof payment and a Solana challenge to the
//! same account. Use the 1.x receipt format so either app can resume a link.
use super::{Request, cache_address};
use crate::{
    authenticate, board, check_session,
    messages::{Network, decode, still_current},
    money, payments,
    profile::Profile,
    send,
};
use orien_ledger::{AccountId, Kind};
use orien_net::{store::write_replacing, unlock::Signing};
use orien_swap::solana;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use tauri::AppHandle;

const CHANGED: &str = "The wallet link request changed. Review it again.";
const WAIT: &str = "Waiting for ORN confirmation. You can finish linking later.";
static VERIFYING: Mutex<()> = Mutex::new(());

#[derive(Deserialize)]
struct Proof {
    address: String,
    to: String,
    orn: String,
    verified: bool,
    solana_devnet: Option<String>,
    name: Option<String>,
}

fn address(text: &str) -> Result<AccountId, String> {
    text.parse::<AccountId>()
        .ok()
        .filter(|a| a.to_string() == text)
        .ok_or("Invalid address for the wallet linking payment.".into())
}

fn receipt(root: &Path, account: i64, orn: &str) -> Result<PathBuf, String> {
    address(orn)?;
    Ok(root.join(format!("profile-link-{account}-{orn}")))
}

fn read(file: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(file) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("Could not check the previous wallet linking payment.".into()),
    }
}

impl Proof {
    fn fingerprint(&self) -> String {
        format!("{} {} {}", board::base(), self.to, self.orn)
    }

    fn submitted(&self, file: &Path) -> Result<bool, String> {
        Ok(read(file)?.as_deref() == Some(&self.fingerprint()))
    }

    fn cost(&self, profile: &Profile, file: &Path) -> Result<Option<(u64, u64)>, String> {
        if self.address != profile.address.to_string() {
            return Err(CHANGED.into());
        }
        if self.verified || self.submitted(file)? {
            return Ok(None);
        }
        self.payment(profile.address, profile.genesis.fee).map(Some)
    }

    fn payment(&self, owner: AccountId, fees: orien_ledger::Fees) -> Result<(u64, u64), String> {
        let amount = money::read(&self.orn)?;
        let fee = fees.on(&Kind::Payment, amount);
        if address(&self.to)? == owner
            || amount == 0
            || amount.saturating_add(fee) >= money::read("0.001")?
        {
            return Err("Invalid wallet linking payment.".into());
        }
        Ok((amount, fee))
    }
}

fn proofs(net: &Network) -> Result<Vec<Proof>, String> {
    serde_json::from_value(net.get("me/wallet")?["wallets"].take())
        .map_err(|_| "Could not read your linked wallets.".into())
}

fn find(net: &Network, orn: &str) -> Result<Proof, String> {
    proofs(net)?
        .into_iter()
        .find(|p| p.address == orn)
        .ok_or(CHANGED.into())
}

fn post(net: &Network, path: &str, body: Value) -> Result<Value, String> {
    Ok(decode(net.request("POST", path).send_json(body), true)?)
}

pub(super) fn run(
    app: &AppHandle,
    generation: u64,
    active: Profile,
    request: Request,
) -> Result<Value, String> {
    let net = Network::new(app)?;
    if !net.signed_in() {
        return Err("signed-out".into());
    }
    let me = net.get("me")?;
    let account = me["account"]["id"]
        .as_i64()
        .filter(|id| *id > 0)
        .ok_or("signed-out")?;
    let name = me["account"]["name"].as_str().ok_or("signed-out")?;
    if matches!(request, Request::List) {
        let mut rows = Vec::new();
        for p in proofs(&net)? {
            let file = receipt(&active.root, account, &p.address)?;
            rows.push(
                json!({"address":p.address,"name":p.name,"solanaAddress":p.solana_devnet,
                "verified":p.verified,"submitted":!p.verified && p.submitted(&file)?}),
            );
        }
        still_current(app, generation, &net)?;
        return Ok(json!({
            "account": account, "name": name, "picture": me["account"]["picture"].as_str(),
            "wallets": rows
        }));
    }
    let (orn, viewer) = match &request {
        Request::Unlink { address, account }
        | Request::Confirm {
            address, account, ..
        }
        | Request::Quote { address, account } => (address, *account),
        _ => return Err("invalid".into()),
    };
    if viewer != account {
        return Err("account-changed".into());
    }
    let _turn = VERIFYING
        .try_lock()
        .map_err(|_| "A wallet is already being linked. Check back shortly.")?;
    let file = receipt(&active.root, account, orn)?;
    still_current(app, generation, &net)?;
    if matches!(request, Request::Unlink { .. }) {
        let _writer = payments::writer(&active)?;
        find(&net, orn)?;
        authenticate(&format!("unlink {orn} from @{name} on Orien Network"))
            .map_err(|_| "Cancelled.")?;
        still_current(app, generation, &net)?;
        post(&net, "me/wallet/remove", json!({"address":orn}))?;
        let _ = fs::remove_file(file.with_extension("attempt"));
        let _ = fs::remove_file(file);
        return Ok(Value::Null);
    }
    let profile = payments::current(app, generation, orn)?;
    let writer = payments::writer(&profile)?;
    if matches!(request, Request::Quote { .. }) {
        let p: Proof = serde_json::from_value(
            post(&net, "me/wallet/verify", json!({"address":orn}))?["proof"].take(),
        )
        .map_err(|_| "Could not read the wallet link request.")?;
        still_current(app, generation, &net)?;
        let cost = p.cost(&profile, &file)?;
        return Ok(json!({"to":p.to,"payment":cost.map(|_| &p.orn),
            "fee":cost.map(|(_,fee)|money::show(fee.into())),
            "total":cost.map(|(amount,fee)|money::show((amount+fee).into())),
            "waiting": !p.verified && cost.is_none()}));
    }
    let Request::Confirm { to, payment, .. } = &request else {
        return Err("invalid".into());
    };
    let p = find(&net, orn)?;
    if p.to != *to || payment.as_ref().is_some_and(|a| a != &p.orn) {
        return Err(CHANGED.into());
    }
    if p.verified && p.solana_devnet.is_some() {
        return Ok(Value::Null);
    }
    let cost = p.cost(&profile, &file)?;
    let (wallet_name, destination) = payments::payment_names(app, &profile, orn, &p.to);
    let mut prompt =
        format!("link {wallet_name} to @{name} on Orien Network and sign its Solana address");
    if let Some((amount, fee)) = cost {
        if payment.as_ref() != Some(&p.orn) {
            return Err(CHANGED.into());
        }
        prompt.push_str(&format!(
            " and pay {} ORN including fees to {destination}",
            money::show((amount + fee).into())
        ));
    }
    authenticate(&prompt).map_err(|_| "Cancelled.")?;
    still_current(app, generation, &net)?;
    let modified = || {
        fs::metadata(&profile.file)
            .and_then(|m| m.modified())
            .map_err(|_| CHANGED)
    };
    let opened = modified()?;
    let wallet = payments::open_wallet(app, generation, &profile, &prompt)?;
    still_current(app, generation, &net)?;
    let key = cache_address(&profile.root, &wallet)?;
    let fingerprint = p.fingerprint();
    let checked = || -> Result<Proof, String> {
        still_current(app, generation, &net)?;
        let p = find(&net, orn)?;
        if p.fingerprint() != fingerprint {
            return Err(CHANGED.into());
        }
        Ok(p)
    };
    let mut current = checked()?;
    if let Some((amount, _)) = current.cost(&profile, &file)? {
        if cost.is_none() {
            return Err(CHANGED.into());
        }
        let mut signing = Signing::Here(wallet);
        pay(&profile, &mut signing, &current, amount, &file, || {
            still_current(app, generation, &net)?;
            if payments::current(app, generation, orn)?.file != profile.file
                || opened != modified()?
            {
                return Err(CHANGED.into());
            }
            payments::available(&profile.file)
        })?;
    } else {
        drop(wallet);
    }
    drop(writer);
    // No open ORN signer or wallet write lock during Network finality.
    for _ in 0..36 {
        if current.verified {
            break;
        }
        std::thread::sleep(Duration::from_secs(5));
        current = checked()?;
    }
    if !current.verified {
        return Err(WAIT.into());
    }
    if current.solana_devnet.is_none() {
        let mut link = json!({"account":account,"orn":orn,"sol":solana::text(&key.pubkey())});
        let challenge = post(&net, "me/wallet/sol-devnet/challenge", link.clone())?;
        let mut nonce = [0; 32];
        hex::decode_to_slice(challenge["nonce"].as_str().unwrap_or(""), &mut nonce)
            .map_err(|_| "Invalid challenge for linking this wallet.")?;
        still_current(app, generation, &net)?;
        if payments::current(app, generation, orn)?.file != profile.file {
            return Err(CHANGED.into());
        }
        let signature = solana::profile::sign(&key, board::base(), account, orn, &nonce);
        link["signature"] = json!(hex::encode(signature));
        post(&net, "me/wallet/sol-devnet/confirm", link)?;
    }
    check_session(app.clone(), generation)?;
    let _ = fs::remove_file(file.with_extension("attempt"));
    let _ = fs::remove_file(file);
    Ok(Value::Null)
}

fn reserve(attempt: &Path, fingerprint: &str, next: u64) -> Result<u64, String> {
    let seq = if let Some(saved) = read(attempt)? {
        let (previous, number) = saved.split_once('\n').ok_or(CHANGED)?;
        if previous != fingerprint {
            return Err(CHANGED.into());
        }
        number.parse::<u64>().map_err(|_| CHANGED)?
    } else {
        write_replacing(attempt, format!("{fingerprint}\n{}", next).as_bytes(), true)
            .map_err(|_| "Could not save the wallet link request.")?;
        next
    };
    Ok(seq)
}

// Reserve the sequence durably before signing. Even if the app closes between
// finality and saving the receipt, a retry checks that exact certificate.
fn pay(
    profile: &Profile,
    signing: &mut Signing,
    p: &Proof,
    amount: u64,
    file: &Path,
    check: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let to = address(&p.to)?;
    let client = profile.client();
    let status = client.account(&profile.address, signing.next_seq());
    if status.views.iter().all(Option::is_none) {
        return Err("No validator could be reached.".into());
    }
    let attempt = file.with_extension("attempt");
    let fingerprint = p.fingerprint();
    let seq = reserve(&attempt, &fingerprint, status.seq)?;
    if seq < status.seq {
        let cert = client.certificate(&profile.address, seq).ok_or(WAIT)?;
        if cert.order.kind != Kind::Payment || cert.order.to != to || cert.order.amount != amount {
            fs::remove_file(attempt).map_err(|_| CHANGED)?;
            return Err(
                "Another transaction used this order number. Review the wallet link again.".into(),
            );
        }
    } else {
        let sent = send::send_order_checked(
            &client,
            signing,
            profile.genesis.fee,
            Kind::Payment,
            to,
            amount,
            Some(seq),
            |status, pending| {
                if status.seq != seq {
                    return Err(CHANGED.into());
                }
                if pending.iter().any(|one| {
                    let order = &one.signed.order;
                    order.seq != seq
                        || order.kind != Kind::Payment
                        || order.to != to
                        || order.amount != amount
                }) {
                    return Err(
                        "Finish the other pending transaction before linking this wallet.".into(),
                    );
                }
                check()
            },
        )
        .map_err(|e| {
            if e.contains(profile.file.to_string_lossy().as_ref()) {
                "Check Activity before trying to link this wallet again.".into()
            } else {
                e
            }
        })?;
        payments::record(
            profile,
            &p.address,
            &sent,
            &format!("{}/{}", p.address, sent.seq),
        );
    }
    write_replacing(file, fingerprint.as_bytes(), true).map_err(|_| WAIT.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verification_checks_cost_and_reuses_the_original_sequence() {
        let root = std::env::temp_dir().join(format!("orien-proof-{}", getrandom::u64().unwrap()));
        fs::create_dir(&root).unwrap();
        let mut p = Proof {
            address: "ab".repeat(32),
            to: "cd".repeat(32),
            orn: "0.00021".into(),
            verified: false,
            solana_devnet: None,
            name: None,
        };
        let fees = money::fees(crate::profile::GENESIS);
        let owner = address(&p.address).unwrap();
        assert!(p.payment(owner, fees).is_ok());
        assert!(p.payment(address(&p.to).unwrap(), fees).is_err());
        assert!(receipt(&root, 5, "../outside").is_err());
        let file = receipt(&root, 5, &p.address).unwrap();
        let attempt = file.with_extension("attempt");
        assert_eq!(reserve(&attempt, &p.fingerprint(), 12).unwrap(), 12);
        assert_eq!(reserve(&attempt, &p.fingerprint(), 13).unwrap(), 12);
        assert!(!p.submitted(&file).unwrap());
        fs::write(&file, p.fingerprint()).unwrap();
        assert!(p.submitted(&file).unwrap());
        assert!(
            !p.submitted(&receipt(&root, 6, &p.address).unwrap())
                .unwrap()
        );
        p.orn = "0.001".into();
        assert!(!p.submitted(&file).unwrap());
        assert!(reserve(&attempt, &p.fingerprint(), 13).is_err());
        assert!(p.payment(owner, fees).is_err());
        p.orn = "0".into();
        assert!(p.payment(owner, fees).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
