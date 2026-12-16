//! A one-shot ORN payment review. Nothing supplied by the website can set
//! fees, resume a pending order or select an order number.
use super::{Host, NEXT, Result, now, validate_request};
use orien_ledger::{AccountId, FEES, FORFEITED, Kind, MINT, REWARDS, coins, parse_coins};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{Mutex, atomic::Ordering};
use std::time::Instant;

const INVALID: &str = "Invalid ORN payment request.";
const STALE: &str = "Payment changed or expired. Request a new payment.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    account: String,
    origin: String,
    binding: String,
    expires: u64,
    to: String,
    amount: String,
}

pub struct OrnPayment {
    id: u64,
    generation: u64,
    started: Instant,
    call: Call,
    pub to: AccountId,
    pub amount: u64,
    pub fee: u64,
    pub sequence: u64,
    pub balance: i128,
}

impl OrnPayment {
    pub fn origin(&self) -> &str {
        &self.call.origin
    }

    pub fn check(&self) -> Result<()> {
        ensure!(
            self.started.elapsed().as_secs() < 120 && self.call.expires > now()?,
            STALE
        );
        Ok(())
    }
}

static PENDING: Mutex<Option<OrnPayment>> = Mutex::new(None);

pub(in super::super) fn review(
    host: &impl Host,
    owner: &str,
    generation: u64,
    call: Call,
) -> Result<Value> {
    let started = Instant::now();
    validate_request(
        owner,
        &call.account,
        &call.binding,
        &call.origin,
        call.expires,
    )?;
    ensure!(call.to.len() == 64 && call.to != owner, INVALID);
    let to = call.to.parse::<AccountId>().map_err(|_| INVALID)?;
    ensure!(
        to.to_string() == call.to && ![MINT, REWARDS, FEES, FORFEITED].contains(&to),
        INVALID
    );
    ensure!(call.amount.len() <= 21, INVALID);
    let amount = parse_coins(&call.amount).map_err(|_| INVALID)?;
    ensure!(amount > 0 && coins(amount.into()) == call.amount, INVALID);
    host.available()?;
    let (fees, sequence, balance) = host.orn_terms()?;
    let fee = fees.on(&Kind::Payment, amount);
    let total = amount.checked_add(fee).ok_or(INVALID)?;
    ensure!(
        balance >= i128::from(total),
        "Insufficient spendable ORN for this payment and fee."
    );
    host.check()?;
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let result = json!({
        "id":id, "account":owner, "origin":call.origin, "to":call.to, "amount":call.amount,
        "fee":coins(fee.into()), "total":coins(total.into()), "sequence":sequence.to_string()
    });
    let payment = OrnPayment {
        id,
        generation,
        started,
        call,
        to,
        amount,
        fee,
        sequence,
        balance,
    };
    payment.check()?;
    *PENDING.lock().map_err(|_| STALE)? = Some(payment);
    Ok(result)
}

pub(in super::super) fn approve(
    host: &impl Host,
    owner: &str,
    generation: u64,
    id: u64,
    binding: &str,
) -> Result<Value> {
    let payment = PENDING.lock().map_err(|_| STALE)?.take().ok_or(STALE)?;
    ensure!(
        payment.id == id
            && payment.generation == generation
            && payment.call.account == owner
            && payment.call.binding == binding,
        STALE
    );
    payment.check()?;
    host.available()?;
    host.pay_orn(&payment)?;
    Ok(json!({ "reference": format!("{owner}/{}", payment.sequence) }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use orien_ledger::Fees;
    use std::cell::Cell;

    struct Mock(Cell<usize>);

    impl Host for Mock {
        fn root(&self) -> &std::path::Path {
            unreachable!()
        }
        fn solana_address(&self) -> Option<String> {
            None
        }
        fn can_send(&self) -> bool {
            true
        }
        fn check(&self) -> Result<()> {
            Ok(())
        }
        fn available(&self) -> Result<()> {
            Ok(())
        }
        fn writer(&self, _: bool) -> Result<std::fs::File> {
            unreachable!()
        }
        fn unlock(&self, _: &str) -> Result<orien_net::keys::Wallet> {
            unreachable!()
        }
        fn orn_terms(&self) -> Result<(Fees, u64, i128)> {
            Ok((Fees::default(), 42, 2_000_000_000))
        }
        fn pay_orn(&self, p: &OrnPayment) -> Result<()> {
            p.check()?;
            assert_eq!(p.to.to_string(), "b".repeat(64));
            assert_eq!(
                (p.amount, p.fee, p.sequence),
                (1_250_000_000, 1_250_000, 42)
            );
            self.0.set(self.0.get() + 1);
            Ok(())
        }
    }

    #[test]
    fn simulated_transfer_needs_one_matching_fresh_review() {
        let host = Mock(Cell::new(0));
        let owner = "a".repeat(64);
        let binding = format!("{}:42", "c".repeat(64));
        let call = || Call {
            account: owner.clone(),
            to: "b".repeat(64),
            amount: "1.25".into(),
            origin: "https://checkout.example".into(),
            expires: now().unwrap() + 120,
            binding: binding.clone(),
        };
        for amount in [
            "0",
            "1.0000000001",
            "1,2",
            "1e-2",
            "-1",
            "1.0",
            "2",
            "18446744073.709551615",
        ] {
            assert!(
                review(
                    &host,
                    &owner,
                    1,
                    Call {
                        amount: amount.into(),
                        ..call()
                    }
                )
                .is_err()
            );
        }
        for to in [owner.clone(), MINT.to_string(), "abc".into()] {
            assert!(review(&host, &owner, 1, Call { to, ..call() }).is_err());
        }
        let prepare = || {
            let quote = review(&host, &owner, 1, call()).unwrap();
            assert_eq!(quote["fee"], "0.00125");
            assert_eq!(quote["total"], "1.25125");
            quote["id"].as_u64().unwrap()
        };
        assert!(approve(&host, &owner, 1, prepare(), "different").is_err());
        assert!(approve(&host, &owner, 2, prepare(), &binding).is_err());
        assert!(approve(&host, &"d".repeat(64), 1, prepare(), &binding).is_err());
        let stale = prepare();
        PENDING.lock().unwrap().as_mut().unwrap().call.expires = 0;
        assert!(approve(&host, &owner, 1, stale, &binding).is_err());
        assert_eq!(host.0.get(), 0);
        let id = prepare();
        assert_eq!(
            approve(&host, &owner, 1, id, &binding).unwrap()["reference"],
            format!("{owner}/42")
        );
        assert!(approve(&host, &owner, 1, id, &binding).is_err());
        assert_eq!(host.0.get(), 1);
    }
}
