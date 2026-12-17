//! One approval publishes every receiving address under the reviewed profile.
use super::{Request, cache_address};
use crate::{
    authenticate, board, chains, check_session,
    messages::{Network, decode, still_current},
    payments,
    profile::Profile,
};
use orien_ledger::AccountId;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{fs, sync::Mutex};
use tauri::AppHandle;

const CHANGED: &str = "The wallet link request changed. Review it again.";
static VERIFYING: Mutex<()> = Mutex::new(());

#[derive(Deserialize)]
struct Proof {
    address: String,
    verified: bool,
    solana_devnet: Option<String>,
    bitcoin: Option<String>,
    evm: Option<String>,
    name: Option<String>,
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
            rows.push(
                json!({"address":p.address,"name":p.name,"solanaAddress":p.solana_devnet,
                "bitcoin":p.bitcoin, "evm":p.evm,
                "verified":p.verified}),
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
    if orn
        .parse::<AccountId>()
        .ok()
        .is_none_or(|a| a.to_string() != *orn)
    {
        return Err(CHANGED.into());
    }
    let file = active.root.join(format!("profile-link-{account}-{orn}"));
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
    if matches!(request, Request::Quote { .. }) {
        let challenge = post(
            &net,
            "me/wallet/link/challenge",
            json!({"account":account,"orn":orn}),
        )?;
        let challenge = serde_json::from_value(challenge).map_err(|_| CHANGED)?;
        chains::check_profile(&challenge, account, name, orn)?;
        still_current(app, generation, &net)?;
        return Ok(json!({"challenge":challenge}));
    }
    let Request::Confirm { challenge, .. } = &request else {
        return Err(CHANGED.into());
    };
    chains::check_profile(challenge, account, name, orn)?;
    let _writer = payments::writer(&profile)?;
    let prompt = format!(
        "publish the ORN, Solana, Bitcoin and shared EVM addresses for {orn} on @{name}’s ORIEN Network profile"
    );
    #[cfg(not(target_os = "macos"))]
    authenticate(&prompt).map_err(|_| "Cancelled.")?;
    still_current(app, generation, &net)?;
    #[cfg(target_os = "macos")]
    let active_owner = active.address.to_string();
    #[cfg(target_os = "macos")]
    let mut wallet = payments::mac::open(
        app,
        generation,
        &profile,
        &prompt,
        payments::mac::Purpose::ProfileLink {
            active: &active_owner,
            reviewed: &challenge.orn,
        },
    )?
    .wallet;
    #[cfg(not(target_os = "macos"))]
    let mut wallet = payments::open_wallet(app, generation, &profile, &prompt)?;
    still_current(app, generation, &net)?;
    if payments::current(app, generation, orn)?.file != profile.file
        || wallet.address() != profile.address
    {
        return Err(CHANGED.into());
    }
    payments::available(&profile.file)?;
    cache_address(&profile.root, &wallet)?;
    let signed =
        chains::profile_proof(&profile.root, &mut wallet, board::base(), challenge.clone())?;
    drop(wallet);
    still_current(app, generation, &net)?;
    #[cfg(target_os = "macos")]
    crate::session(app).check_payment(generation, &active_owner)?;
    post(&net, "me/wallet/link/confirm", json!(signed))?;
    check_session(app.clone(), generation)?;
    let _ = fs::remove_file(file.with_extension("attempt"));
    let _ = fs::remove_file(file);
    Ok(Value::Null)
}
