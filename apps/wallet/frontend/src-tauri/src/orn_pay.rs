//! An app asks the person using it to pay in ORN (`window.orien.pay` with no
//! currency, or "ORN"), to the address the app gives.
//!
//! It's asked in the same window as a payment in Rays (rays_pay.rs), and paid
//! as every ORN payment is, with the wallet's own approval (payments.rs). The
//! wallet then signs a receipt: this payment was for this app and its order
//! (crates/market/src/app_payments.rs). A payment that also signs the person
//! in to the app needs no second approval.
//!
//! An app is never told a balance: when there isn't enough ORN the question
//! still comes up, with no way to pay.
use crate::messages::Network;
use crate::rays_pay::{ANSWER, AppShown, ENDED, Heard, NOT_DONE, Pays, Put, SAID_NO, Short, Shown, Turn, hear};
use crate::{bridge, money, payments, sitesignin};
use orien_ledger::AccountId;
use serde::Serialize;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::time::Duration;
use tauri::{AppHandle, Manager};

const LONGEST: usize = 120;
/// What a receipt signs begins with this. An app must never have the wallet
/// sign one as if it were a sign-in.
const RECEIPT: &str = "orien-pay/1 ";

const NO_WALLET: &str = "Open a wallet in Orien Wallet to pay with ORN.";
const EARLIER: &str = "An earlier ORN payment hasn't finished yet. Open Send in Orien Wallet to finish it, then try again.";
const UNSURE: &str = "The payment was sent, but Orien hasn't confirmed it yet. Open Send in Orien Wallet to finish it, and don't pay again.";

/// What this wallet pays apps in.
pub fn currencies() -> &'static [&'static str] {
    if payments::CAN_SEND_ORN { &["ORN", "RAYS"] } else { &["RAYS"] }
}

/// What the app asks for, checked.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    to: AccountId,
    units: u64,
    item: String,
    order: String,
    nonce: Option<String>,
}

impl Asked {
    pub fn read(asked: &Value) -> Result<Asked, String> {
        let line = |name: &str| match &asked[name] {
            Value::Null => Some(String::new()),
            Value::String(text) if text.chars().count() <= LONGEST => Some(text.clone()),
            _ => None,
        };
        let to = asked["to"]
            .as_str()
            .filter(|to| to.len() == 64 && to.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|to| to.to_ascii_lowercase().parse().ok())
            .ok_or("That is not an Orien address.")?;
        let units = asked["amount"]
            .as_str()
            .filter(|text| text.bytes().all(|b| b.is_ascii_digit() || b == b'.') && text.starts_with(|c: char| c.is_ascii_digit()))
            .and_then(|text| money::read(text).ok())
            .ok_or("pay needs an amount of ORN above zero, such as \"12.5\", with up to 9 decimals.")?;
        // Shown to the person, so on one line.
        let item = line("memo").ok_or("A memo is up to 120 characters.")?;
        let item = item.split(|c: char| c.is_control() || c.is_whitespace()).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
        let order = line("order")
            .filter(|order| !order.chars().any(char::is_control))
            .ok_or("An order is up to 120 characters, on one line.")?;
        let nonce = match &asked["nonce"] {
            Value::Null => None,
            Value::String(nonce) if !nonce.is_empty() && nonce.len() <= 200 && !nonce.chars().any(char::is_control) && !nonce.starts_with(RECEIPT) => {
                Some(nonce.clone())
            }
            _ => return Err("The app's sign-in value isn't valid.".into()),
        };
        Ok(Asked { to, units, item, order, nonce })
    }

    pub fn signs_in(&self) -> bool {
        self.nonce.is_some()
    }
}

/// A payment as the window shows it. Amounts are finished text.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OrnShown {
    pub amount: String,
    pub fee: String,
    pub total: String,
    pub to: String,
    /// What this person knows the address as.
    pub name: Option<String>,
    /// The wallet that pays.
    pub wallet: String,
    /// How much more ORN it takes, when there isn't enough.
    pub missing: Option<String>,
    pub signs_in: bool,
    /// The app is loaded from a folder. The ORN is real all the same.
    pub dev: bool,
}

/// The wallet's words for why it wasn't paid, when they're for an app to
/// show: none with a figure or a path, which could give away a balance or
/// where the wallet is kept.
fn for_app(problem: &str) -> String {
    let private = problem.is_empty() || problem.len() > 200 || problem.contains(['/', '\\']) || problem.chars().any(|c| c.is_ascii_digit() || c.is_control());
    match problem {
        "Payment approval cancelled." => SAID_NO,
        // Its words are for the Send screen.
        _ if private || problem.starts_with("The payment or balance changed") || crate::send::short_of_funds(problem) => NOT_DONE,
        _ => problem,
    }
    .into()
}

/// Asks the person to pay `asked` in the app `id`, open in `window`, and
/// pays. Blocks until the payment is final: never on the main thread.
pub fn pay(app: &AppHandle, id: &str, window: &str, shown: AppShown, asked: Asked, dev: bool) -> Result<Value, String> {
    let _turn = Turn::take(window)?;
    let (generation, owner) = crate::unlocked_wallet(app).ok_or(NO_WALLET)?;
    let stands = || crate::session(app).check_payment(generation, &owner).is_ok() && app.get_webview_window(window).is_some();
    let network = Network::new(app).map_err(|_| "Orien Network is unavailable.")?;
    let profile = payments::current(app, generation, &owner)?;
    if asked.to == profile.address {
        return Err("This wallet gets this app's payments, so it can't pay them. Pay from another wallet.".into());
    }
    if !payments::payable(profile.address, asked.to) {
        return Err("This address cannot receive this payment.".into());
    }
    let seen = payments::now(&profile, asked.to, asked.units)?;
    if seen.waiting {
        return Err(EARLIER.into());
    }
    let total = i128::from(asked.units) + i128::from(seen.fee);
    let missing = (total > seen.balance).then(|| money::show(total - seen.balance));
    let to = asked.to.to_string();
    let orn = OrnShown {
        amount: money::show(asked.units.into()),
        fee: money::show(seen.fee.into()),
        total: money::show(total),
        name: payments::known_name(app, &network, &profile, &to),
        to: to.clone(),
        wallet: profile.wallets.iter().find(|w| w.address == owner).map(|w| w.name.clone()).unwrap_or_default(),
        signs_in: asked.signs_in(),
        missing,
        dev,
    };
    if !stands() {
        return Err(ENDED.into());
    }
    let name = shown.name.clone();
    let short = orn.missing.as_ref().map(|_| Short::Orn);
    crate::device::show(app);
    let question = Put::new(Shown { id: 0, app: shown, item: asked.item.clone(), short, pays: Pays::Orn(orn) });
    let back = || {
        if let Some(window) = app.get_webview_window(window) {
            let _ = window.set_focus();
        }
    };
    if !question.wait(ANSWER, stands)? {
        back();
        return Err(if short.is_some() { NOT_DONE } else { SAID_NO }.into());
    }

    let origin = format!("https://{id}.apps.orien.network");
    let (proof, receipt) = (RefCell::new(None), RefCell::new(None));
    let sent = {
        let _signing = bridge::Signing::start();
        // Read again: what the wallet holds may have changed while it was
        // asked. What was said yes to, the amount and its fee, can't.
        payments::now(&profile, asked.to, asked.units).and_then(|now| {
            if now.fee != seen.fee {
                return Err(ENDED.into());
            }
            payments::submit_for_app(
                app,
                generation,
                &owner,
                now.review,
                &name,
                || if stands() { Ok(()) } else { Err(ENDED.into()) },
                // Signed in first, so nothing is paid without the proof.
                |profile, wallet| {
                    if let Some(nonce) = &asked.nonce {
                        *proof.borrow_mut() = Some(sitesignin::beside_payment(profile, wallet, &origin, nonce)?);
                    }
                    Ok(())
                },
                |profile, wallet, seq| {
                    let signed = sitesignin::beside_payment(profile, wallet, &origin, &format!("{RECEIPT}{seq} {}", asked.order));
                    *receipt.borrow_mut() = Some((seq, signed.ok()));
                },
            )
        })
    };
    // The window stops saying it's paying, and the app is back in front.
    drop(question);
    back();

    let signed = receipt.into_inner();
    let kept = signed.as_ref().and_then(|(_, proof)| proof.as_ref()).is_some_and(|signed| {
        let body = json!({ "proof": signed["proof"], "to": to, "amount": asked.units.to_string(), "memo": asked.item });
        keep_receipt(|| hear(network.request("POST", &format!("apps/{id}/payments")).send_json(body.clone())), Duration::from_secs(2))
    });
    let sent = match (sent, &signed) {
        (Ok(sent), _) => serde_json::to_value(sent).map_err(|_| UNSURE)?,
        // Signed, and it may still be paid.
        (Err(_), Some(_)) => return Err(UNSURE.into()),
        (Err(problem), None) if problem.starts_with("Another order is waiting") => return Err(EARLIER.into()),
        (Err(problem), None) => return Err(for_app(&problem)),
    };
    let seq = signed.map(|(seq, _)| seq);
    Ok(told(&sent, &owner, seq, &asked.order, kept, proof.into_inner()))
}

/// Records the receipt. The payment is made either way: false when it
/// couldn't be kept.
fn keep_receipt(mut send: impl FnMut() -> Heard, pause: Duration) -> bool {
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(pause);
        }
        match send() {
            Heard::Yes(_) => return true,
            Heard::No(_) | Heard::SignedOut => return false,
            Heard::Nothing => {}
        }
    }
    false
}

/// The payment as `window.orien` gives it.
fn told(sent: &Value, from: &str, seq: Option<u64>, order: &str, receipt: bool, proof: Option<Value>) -> Value {
    // Plain numbers: an app may count with them.
    let plain = |name: &str| sent[name].as_str().unwrap_or_default().replace(',', "");
    let mut paid = json!({
        "currency": "ORN",
        "from": from,
        "to": sent["to"],
        "amount": plain("amount"),
        "fee": plain("fee"),
        "seq": seq,
        "order": order,
        "receipt": receipt,
    });
    if let Some(proof) = proof {
        paid["address"] = proof["address"].clone();
        paid["proof"] = proof["proof"].clone();
    }
    paid
}

#[cfg(test)]
mod tests;
