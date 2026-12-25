//! Sending a payment, with the same safety rules as `orien send`.
//!
//! These rules live in the `orien` command's own code today, not in the
//! shared library, so this is a copy of them. They should move into
//! `orien-net` one day, so both places use one copy.
//!
//! The rule that matters most: a wallet never signs two different payments
//! under one number, because two signatures from one one-time key leak
//! enough to forge a third.

use orien_net::client::{AccountStatus, Client, Done, TransferError, Unfinished};
use orien_net::unlock::Signing;
use orien_ledger::{AccountId, FEES, FORFEITED, Fees, Kind, MINT, REWARDS, Signature, SignedOrder, Signer};
use serde::Serialize;
use std::time::{Duration, Instant};

/// What the window shows once a payment is final.
#[derive(Serialize)]
pub struct Sent {
    pub amount: u64,
    pub fee: u64,
    /// The amount and fee as people read them.
    pub amount_text: String,
    pub fee_text: String,
    pub to: String,
    pub seconds: f64,
    /// Set when the app finished an earlier payment instead of sending the
    /// one asked for, which then still has to be sent.
    pub earlier: bool,
    /// The order's number in its account: with the address, the name of a
    /// locked payment.
    pub seq: u64,
    /// What the order was, when it staked behind a validator, asked coins
    /// back from behind one or set a commission: "staked", "unstake" or
    /// "commission". None for a payment.
    pub note: Option<&'static str>,
}

/// True when a checkpoint cancelled the number `signed` was made under and
/// retired the key that signed it.
pub(crate) fn retired(status: &AccountStatus, signed: &SignedOrder) -> bool {
    match &status.signer {
        Some(Signer::Spare(leaf)) if signed.order.seq == status.seq => {
            !matches!(&signed.signature, Signature::Spare(signature) if signature.leaf == *leaf)
        }
        _ => false,
    }
}

/// Payments under the account's current number that this wallet signed
/// and that are not final yet.
fn unfinished(client: &Client, wallet: &Signing, status: &AccountStatus) -> Vec<Unfinished> {
    let committee = client.committee();
    let network = committee.network();
    let mut found: Vec<Unfinished> = client
        .unfinished(&wallet.address(), status)
        .into_iter()
        .filter(|payment| wallet.signed_by_this_wallet(&payment.signed, network))
        .collect();
    let live = |own: &&SignedOrder| own.order.seq == status.seq && !retired(status, own);
    if let Some(own) = wallet.pending().filter(live) {
        let digest = own.order.digest(network);
        if !found.iter().any(|payment| payment.digest == digest) {
            found.push(Unfinished { signed: own.clone(), digest, stake: 0 });
        }
    }
    found
}

/// Said when the wallet's next payment is a lock Orien now refuses.
pub const STUCK_LOCK: &str = "This wallet signed an ORN lock for a sale that reached Orien too late, so Orien \
     refuses it, and Orien takes an account's payments strictly in order. Until that is sorted out, this \
     wallet can't send ORN. Your ORN are safe: nothing has moved. Contact Orien support to free it \
     (docs/locked-payments.md, \"A lock that reached Orien too late\").";

/// True when `kind` is a lock, or a sale, whose end is now too close for
/// Orien to take it (`epoch`: the network's current epoch, which only goes up).
pub(crate) fn too_late(kind: &Kind, epoch: u64) -> bool {
    use orien_ledger::types::{LOCK_EPOCHS, SALE_EPOCHS};
    match kind {
        Kind::Lock { until, .. } => *until < epoch + LOCK_EPOCHS.start(),
        Kind::Sell { until, .. } => *until < epoch + SALE_EPOCHS.start(),
        _ => false,
    }
}

/// Whether an error is `send_order_checked`'s, or a validator's, for a
/// balance that doesn't cover an order. Wallet 2.0 only.
#[allow(dead_code)]
pub(crate) fn short_of_funds(error: &str) -> bool {
    let error = error.to_lowercase();
    error.contains("not enough funds") || error.contains("insufficient funds")
}

fn explain(error: TransferError) -> String {
    match error {
        TransferError::NotConfirmed { .. } => format!(
            "{error}. Nothing is lost: the payment keeps its place and nothing else can take it. \
             Press Send again to finish it."
        ),
        other if other.closing() => "The network was pausing for its hourly checkpoint and did not \
             finish in time. Nothing is lost. Press Send again in a minute to finish it."
            .to_string(),
        other => other.to_string(),
    }
}

/// Collects votes and confirmations until the payment is final.
fn finish(client: &Client, wallet: &mut Signing, signed: &SignedOrder, earlier: bool) -> Result<Sent, String> {
    let started = Instant::now();
    // A checkpoint pauses payments for a few seconds. Wait it out.
    match client.pay(signed, Duration::from_secs(90)).map_err(explain)? {
        Done::Receipt(_) | Done::InCheckpoint(_) => {}
    }
    wallet.confirm(signed.order.seq).map_err(|error| error.to_string())?;
    Ok(Sent {
        amount: signed.order.amount,
        fee: signed.order.max_fee,
        amount_text: crate::money::show(signed.order.amount as i128),
        fee_text: crate::money::show(signed.order.max_fee as i128),
        to: signed.order.to.to_string(),
        seconds: started.elapsed().as_secs_f64(),
        earlier,
        seq: signed.order.seq,
        note: (signed.order.kind.is_delegation() || matches!(signed.order.kind, Kind::Stake { .. })).then(|| crate::staking::note(&signed.order.kind)),
    })
}

pub fn send(client: &Client, wallet: &mut Signing, fees: Fees, to: AccountId, amount: u64) -> Result<Sent, String> {
    send_order(client, wallet, fees, Kind::Payment, to, amount)
}

/// Sends an order of any kind a wallet makes by itself: a payment, a locked
/// payment, or the claim of one (whose `to` is the wallet itself, and which
/// can come from an account that holds nothing yet).
pub fn send_order(client: &Client, wallet: &mut Signing, fees: Fees, kind: Kind, to: AccountId, amount: u64) -> Result<Sent, String> {
    send_order_at(client, wallet, fees, kind, to, amount, None)
}

/// Like `send_order`, but only as order number `at`, when given: a swap's
/// lock is made under the number saved before it, or not at all, so that a
/// lock made just before a crash is never made again under another number.
pub fn send_order_at(
    client: &Client,
    wallet: &mut Signing,
    fees: Fees,
    kind: Kind,
    to: AccountId,
    amount: u64,
    at: Option<u64>,
) -> Result<Sent, String> {
    send_order_checked(client, wallet, fees, kind, to, amount, at, |_, _| Ok(()))
}

/// Let callers with a separate review step reject stale approvals before
/// either finishing an existing order or signing a new one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn send_order_checked(
    client: &Client,
    wallet: &mut Signing,
    fees: Fees,
    kind: Kind,
    to: AccountId,
    amount: u64,
    at: Option<u64>,
    check: impl FnOnce(&AccountStatus, &[Unfinished]) -> Result<(), String>,
) -> Result<Sent, String> {
    let claiming = matches!(kind, Kind::Claim { .. });
    let network = *client.committee().network();
    // The network's own accounts cannot be paid. Refuse before signing, so
    // no one-time key is spent on a payment the network would refuse.
    if [MINT, REWARDS, FEES, FORFEITED].contains(&to) {
        return Err("That address belongs to the network itself, and nobody can pay it.".into());
    }
    // Every payment carries the network's fee; without it validators refuse it.
    wallet.accept_fee(fees);
    let fee = fees.on(&kind, amount);
    // Coins an order releases from behind a validator stay where they are,
    // and a commission names none: those spend their fee and nothing else.
    let spends = match kind {
        Kind::Undelegate | Kind::Commission { .. } => fee as i128,
        // Taking back a sale that is still there is free: a seller who listed
        // every coin has nothing left to pay with (`State::fee_of`). The
        // wallet withdraws no other kind, and validators check it.
        Kind::Withdraw { .. } => 0,
        _ => amount as i128 + fee as i128,
    };
    let status = client.account(&wallet.address(), wallet.next_seq());
    if status.views.iter().all(Option::is_none) && !claiming {
        return Err("no validator could be reached".into());
    }
    let seq = status.seq;

    // Inspect the current live orders before mutating even stale local state.
    // unfinished already excludes retired orders and earlier sequence numbers.
    let unfinished = unfinished(client, wallet, &status);
    check(&status, &unfinished)?;

    // A payment a checkpoint cancelled: let go of it.
    if let Some(pending) = wallet.pending().filter(|pending| retired(&status, pending)).cloned() {
        wallet.forget(pending.order.seq).map_err(|error| error.to_string())?;
    }
    // A payment signed earlier that has become final since.
    if let Some(earlier) = wallet.pending().filter(|earlier| earlier.order.seq < seq).cloned() {
        wallet.confirm(earlier.order.seq).map_err(|error| error.to_string())?;
    }

    // A lock this wallet signed that reached the network too late: its end
    // is now closer than Orien allows, so it can never finish, and no other
    // payment can take its number. Said plainly rather than tried forever.
    if unfinished.iter().any(|payment| payment.stake == 0 && too_late(&payment.signed.order.kind, client.epoch())) {
        return Err(STUCK_LOCK.into());
    }

    // Votes for a payment this wallet cannot account for mean its key for
    // this number may be in use elsewhere. Signing now could reuse it.
    if status.locks.iter().any(|lock| !unfinished.iter().any(|payment| payment.digest == *lock)) {
        return Err("Validators are holding a payment from this account that this wallet did not sign \
                    here. To keep your key safe, nothing was signed. Check again in a minute."
            .into());
    }

    match unfinished.as_slice() {
        // A claim's fee comes out of what it claims.
        [] if claiming => {}
        [] => match status.spendable {
            Some(balance) if balance < spends => {
                return Err(format!(
                    "Not enough funds: this wallet holds {}, and the payment with its fee is {}.",
                    crate::money::show(balance),
                    crate::money::show(spends)
                ));
            }
            None => return Err("Too few validators are caught up on this account. Try again shortly.".into()),
            _ => {}
        },
        // The same payment is already signed: finish it rather than sign again.
        [one]
            if one.signed.order.kind == kind
                && one.signed.order.to == to
                && one.signed.order.amount == amount
                && at.is_none_or(|at| one.signed.order.seq == at) =>
        {
            if wallet.pending().is_none_or(|own| own.order != one.signed.order) {
                wallet.adopt(&one.signed, &network).map_err(|error| error.to_string())?;
            }
            return finish(client, wallet, &one.signed.clone(), false);
        }
        // A different payment is signed and waiting. It has to finish before
        // anything new can be signed, so finish it first, if it still can.
        [one] if client.can_still_finish(&unfinished, one) => {
            if wallet.pending().is_none_or(|own| own.order != one.signed.order) {
                wallet.adopt(&one.signed, &network).map_err(|error| error.to_string())?;
            }
            return finish(client, wallet, &one.signed.clone(), true);
        }
        _ => {
            return Err("This account has two different payments signed under one number, so neither \
                        can finish. The network's next hourly checkpoint cancels both and frees the \
                        account. Nothing has moved."
                .into());
        }
    }

    if at.is_some_and(|at| at != seq) {
        return Err(format!(
            "Order number {} is not this account's next ({seq}): the lock may already be made. Checking again shortly.",
            at.unwrap_or_default()
        ));
    }
    let signed = wallet
        .sign(kind, seq, to, amount, status.signer.as_ref(), &network)
        .map_err(|error| error.to_string())?;
    finish(client, wallet, &signed, false)
}

#[cfg(test)]
mod lock_tests {
    use super::*;

    #[test]
    fn a_lock_whose_end_is_now_too_close_is_known_as_stuck() {
        let lock = |until| Kind::Lock { hash: [1; 32], until };
        assert!(!too_late(&lock(13), 10), "three epochs on: fine");
        assert!(!too_late(&lock(12), 10), "two epochs on: Orien's least, fine");
        assert!(too_late(&lock(11), 10), "one epoch on: Orien refuses it for good");
        assert!(!too_late(&Kind::Payment, 10));
        let sale = |until| Kind::Sell { root: [1; 32], until };
        assert!(!too_late(&sale(12), 10));
        assert!(too_late(&sale(11), 10), "a sale has the same least");
    }

    #[test]
    fn a_balance_too_small_is_known_by_either_wording() {
        assert!(short_of_funds("Not enough funds: this wallet holds 1, and the payment with its fee is 2."));
        assert!(short_of_funds("the validators refused it: insufficient funds"));
        assert!(!short_of_funds("no validator could be reached"));
    }
}
