//! Single-address native SegWit. Check the full funding transactions against
//! their txids and our script before using any input value in a fee quote.
use super::*;
use bitcoin::{
    Address, Amount, CompressedPublicKey, Network, OutPoint, ScriptBuf, Sequence, Transaction,
    TxIn, TxOut, Txid, Witness, absolute, consensus, ecdsa,
    hashes::Hash,
    secp256k1::Message,
    sighash::{EcdsaSighashType, SighashCache},
    transaction,
};
use std::collections::HashSet;

const API: &str = "https://blockstream.info/api";
const BAD: &str = "Could not verify the Bitcoin inputs.";

pub fn address(key: &SecretKey) -> Address {
    Address::p2wpkh(
        &CompressedPublicKey(key.public_key(&Secp256k1::new())),
        Network::Bitcoin,
    )
}
pub fn validate(raw: &str) -> Result<Address> {
    raw.parse::<Address<_>>()
        .ok()
        .and_then(|a| a.require_network(Network::Bitcoin).ok())
        .ok_or_else(|| "Enter a Bitcoin mainnet address.".into())
}
pub(super) fn get(path: &str) -> Result<ureq::Response> {
    client()
        .get(&format!("{API}/{path}"))
        .call()
        .map_err(|_| OFFLINE.into())
}

#[derive(Deserialize)]
struct Output {
    txid: Txid,
    vout: u32,
    value: u64,
    status: Status,
}
#[derive(Deserialize)]
struct Status {
    confirmed: bool,
}

fn outputs(from: &str) -> Result<Vec<Output>> {
    let mut items: Vec<Output> = get(&format!("address/{from}/utxo"))?
        .into_json()
        .map_err(|_| OFFLINE)?;
    let mut seen = HashSet::new();
    items.retain(|o| o.status.confirmed);
    ensure!(
        items
            .iter()
            .all(|o| seen.insert((o.txid, o.vout)) && o.value <= Amount::MAX_MONEY.to_sat()),
        BAD
    );
    items.sort_by_key(|o| std::cmp::Reverse(o.value));
    Ok(items)
}

pub fn balance(from: &str) -> Result<Value> {
    let sats = outputs(from)?.iter().map(|o| o.value as u128).sum();
    Ok(json!({"BTC":show(sats,8)}))
}

pub struct Plan {
    tx: Transaction,
    values: Vec<Amount>,
    script: ScriptBuf,
}

pub fn prepare(from: &str, to: &str, amount: &str) -> Result<(Plan, Summary)> {
    let script = validate(from)?.script_pubkey();
    let destination = validate(to)?;
    let amount = parse(amount, 8)?;
    ensure!(
        amount <= Amount::MAX_MONEY.to_sat() as u128,
        "Invalid Bitcoin amount."
    );
    let value = Amount::from_sat(amount as u64);
    let output = TxOut {
        value,
        script_pubkey: destination.script_pubkey(),
    };
    ensure!(
        output.script_pubkey != script,
        "Choose a different address."
    );
    ensure!(
        value >= output.script_pubkey.minimal_non_dust(),
        "Amount below the Bitcoin dust limit."
    );
    let rates: Value = get("fee-estimates")?.into_json().map_err(|_| OFFLINE)?;
    let rate = rates["3"]
        .as_f64()
        .filter(|r| *r > 0.0)
        .ok_or(OFFLINE)?
        .ceil();
    ensure!(
        (1.0..=1000.0).contains(&rate),
        "Bitcoin fee rate unavailable or unusually high."
    );
    let mut tx = Transaction {
        version: transaction::Version::TWO,
        lock_time: absolute::LockTime::ZERO,
        input: vec![],
        output: vec![output],
    };
    let mut values = vec![];
    let mut total = Amount::ZERO;
    for item in outputs(from)?.into_iter().take(32) {
        if item.value <= 69 * rate as u64 {
            break;
        }
        let raw = get(&format!("tx/{}/hex", item.txid))?
            .into_string()
            .map_err(|_| BAD)?;
        let prev: Transaction =
            consensus::deserialize(&hex::decode(raw.trim()).map_err(|_| BAD)?).map_err(|_| BAD)?;
        let prevout = prev.output.get(item.vout as usize).ok_or(BAD)?;
        ensure!(
            prev.compute_txid() == item.txid
                && prevout.script_pubkey == script
                && prevout.value.to_sat() == item.value,
            BAD
        );
        total = total.checked_add(prevout.value).ok_or(BAD)?;
        ensure!(total <= Amount::MAX_MONEY, BAD);
        values.push(prevout.value);
        tx.input.push(TxIn {
            previous_output: OutPoint::new(item.txid, item.vout),
            script_sig: ScriptBuf::new(),
            sequence: Sequence::ENABLE_RBF_NO_LOCKTIME,
            witness: Witness::from_slice(&[&[0u8; 73][..], &[0u8; 33][..]]),
        });
        let Some(left) = total.checked_sub(value) else {
            continue;
        };
        if left.to_sat() < tx.vsize() as u64 * rate as u64 {
            continue;
        }
        tx.output.push(TxOut {
            script_pubkey: script.clone(),
            value: Amount::ZERO,
        });
        let fee = Amount::from_sat(tx.vsize() as u64 * rate as u64);
        let fee = if let Some(change) = left
            .checked_sub(fee)
            .filter(|c| *c >= script.minimal_non_dust())
        {
            tx.output[1].value = change;
            fee
        } else {
            tx.output.pop();
            left
        };
        return Ok((
            Plan { tx, values, script },
            Summary {
                network: "Bitcoin",
                unit: "BTC".into(),
                amount: show(amount, 8),
                fee: format!("{} BTC", show(fee.to_sat() as u128, 8)),
                recipient: destination.to_string(),
                estimate: false,
            },
        ));
    }
    Err("Insufficient confirmed BTC, including fees, in the largest 32 spendable inputs.".into())
}

impl Plan {
    pub fn sign(mut self, key: &SecretKey) -> Result<(String, String)> {
        ensure!(self.script == address(key).script_pubkey(), BAD);
        let secp = Secp256k1::new();
        let mut cache = SighashCache::new(&mut self.tx);
        for (i, value) in self.values.into_iter().enumerate() {
            let hash = cache
                .p2wpkh_signature_hash(i, &self.script, value, EcdsaSighashType::All)
                .map_err(|_| BAD)?;
            let signature = ecdsa::Signature::sighash_all(
                secp.sign_ecdsa_low_r(&Message::from_digest(hash.to_byte_array()), key),
            );
            *cache.witness_mut(i).ok_or(BAD)? = Witness::p2wpkh(&signature, &key.public_key(&secp));
        }
        Ok((
            self.tx.compute_txid().to_string(),
            consensus::encode::serialize_hex(&self.tx),
        ))
    }
}

pub fn broadcast(raw: &str, hash: &str) -> bool {
    client()
        .post(&format!("{API}/tx"))
        .send_string(raw)
        .ok()
        .and_then(|r| r.into_string().ok())
        .is_some_and(|s| s.trim() == hash)
}

#[derive(Deserialize)]
struct Outspend {
    spent: bool,
    txid: Option<Txid>,
    status: Option<Status>,
}

fn conflict(
    input: OutPoint,
    id: Txid,
    spent: Outspend,
    fetch: impl FnOnce(Txid) -> Result<Transaction>,
) -> Result<Option<Txid>> {
    if !spent.spent || !spent.status.is_some_and(|s| s.confirmed) {
        return Ok(None);
    }
    let other = spent.txid.ok_or(OFFLINE)?;
    if other == id {
        return Ok(None);
    }
    let replacement = fetch(other)?;
    ensure!(
        replacement.compute_txid() == other
            && replacement.input.iter().any(|i| i.previous_output == input),
        OFFLINE
    );
    Ok(Some(other))
}

pub(super) fn status(hash: &str, wire: &[u8], owner: &str) -> Result<Outcome> {
    let tx: Transaction = consensus::deserialize(wire).map_err(|_| RECORD)?;
    let id = tx.compute_txid();
    ensure!(
        id.to_string() == hash && (1..=32).contains(&tx.input.len()),
        RECORD
    );
    for input in &tx.input {
        let key = CompressedPublicKey::from_slice(input.witness.last().ok_or(RECORD)?)
            .map_err(|_| RECORD)?;
        ensure!(
            Address::p2wpkh(&key, Network::Bitcoin).to_string() == owner,
            RECORD
        );
    }
    // Only a genuine missing transaction warrants an input search. An
    // unavailable service cannot clear the guard or authorize a resubmit.
    match client().get(&format!("{API}/tx/{id}/status")).call() {
        Ok(response) => {
            let status: Status = response.into_json().map_err(|_| OFFLINE)?;
            return Ok(if status.confirmed {
                Outcome::Confirmed
            } else {
                Outcome::Pending
            });
        }
        Err(ureq::Error::Status(404, _)) => (),
        Err(_) => return Err(OFFLINE.into()),
    }
    let started = Instant::now();
    for input in tx.input {
        ensure!(started.elapsed() < Duration::from_secs(15), OFFLINE);
        let prev = input.previous_output;
        let spent: Outspend = get(&format!("tx/{}/outspend/{}", prev.txid, prev.vout))?
            .into_json()
            .map_err(|_| OFFLINE)?;
        if let Some(other) = conflict(prev, id, spent, |other| {
            let raw = get(&format!("tx/{other}/hex"))?
                .into_string()
                .map_err(|_| OFFLINE)?;
            consensus::deserialize(&hex::decode(raw.trim()).map_err(|_| OFFLINE)?)
                .map_err(|_| OFFLINE.into())
        })? {
            return Ok(Outcome::Replaced(other.to_string()));
        }
    }
    Ok(Outcome::Unknown)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn witness_pays_exact_outputs() {
        let k = SecretKey::from_slice(&[7; 32]).unwrap();
        let dest = SecretKey::from_slice(&[8; 32]).unwrap();
        let secp = Secp256k1::new();
        let pk = k.public_key(&secp);
        let testnet = Address::p2wpkh(&CompressedPublicKey(pk), Network::Testnet);
        assert!(validate(&testnet.to_string()).is_err());
        let script = address(&k).script_pubkey();
        let value = Amount::from_sat(90000);
        let tx = Transaction {
            version: transaction::Version::TWO,
            lock_time: absolute::LockTime::ZERO,
            input: vec![TxIn {
                previous_output: OutPoint::new(Txid::from_byte_array([1; 32]), 1),
                ..Default::default()
            }],
            output: vec![TxOut {
                value: Amount::from_sat(89000),
                script_pubkey: address(&dest).script_pubkey(),
            }],
        };
        let (id, raw) = Plan {
            tx,
            values: vec![value],
            script: script.clone(),
        }
        .sign(&k)
        .unwrap();
        let mut tx: Transaction = consensus::deserialize(&hex::decode(raw).unwrap()).unwrap();
        assert_eq!(id, tx.compute_txid().to_string());
        let sig = ecdsa::Signature::from_slice(&tx.input[0].witness[0]).unwrap();
        let verify = |tx: &Transaction| {
            let h = SighashCache::new(tx)
                .p2wpkh_signature_hash(0, &script, value, sig.sighash_type)
                .unwrap();
            secp.verify_ecdsa(
                &Message::from_digest(h.to_byte_array()),
                &sig.signature,
                &pk,
            )
        };
        assert!(verify(&tx).is_ok());
        tx.output[0].value = Amount::from_sat(88999);
        assert!(verify(&tx).is_err());

        let original = id.parse().unwrap();
        let input = tx.input[0].previous_output;
        let other = tx.compute_txid();
        let spend = |confirmed| Outspend {
            spent: true,
            txid: Some(other),
            status: Some(Status { confirmed }),
        };
        assert_eq!(
            conflict(input, original, spend(false), |_| panic!()).unwrap(),
            None
        );
        assert_eq!(
            conflict(input, other, spend(true), |_| panic!()).unwrap(),
            None
        );
        assert!(conflict(OutPoint::null(), original, spend(true), |_| Ok(tx.clone())).is_err());
        assert_eq!(
            conflict(input, original, spend(true), |_| Ok(tx)).unwrap(),
            Some(other)
        );
    }
}
