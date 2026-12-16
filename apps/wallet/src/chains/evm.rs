//! Local transfers and explicitly decoded dApp calls. RPCs always come from this module.
pub(super) mod dapp;
use super::*;
use alloy_rlp::{Decodable, Encodable, Header};
use sha3::{Digest, Keccak256};

pub struct Network {
    pub id: u64,
    pub name: &'static str,
    host: &'static str,
    pub coin: &'static str,
    usdc: Option<&'static str>,
}

// https://developers.circle.com/stablecoins/usdc-contract-addresses
// https://tether.to/en/supported-protocols/
const ARBITRUM_RPC: &str = "https://arb1.arbitrum.io/rpc";
const USDT: &str = "dac17f958d2ee523a2206206994597c13d831ec7";
pub const CHAINS: &[Network] = &[
    Network {
        id: 1,
        name: "Ethereum",
        host: "ethereum",
        coin: "ETH",
        usdc: Some("a0b86991c6218b36c1d19d4a2e9eb0ce3606eb48"),
    },
    Network {
        id: 56,
        name: "BNB Smart Chain",
        host: "bsc",
        coin: "BNB",
        usdc: None,
    },
    Network {
        id: 8453,
        name: "Base",
        host: "base",
        coin: "ETH",
        usdc: Some("833589fcd6edb6e08f4c7c32d4f71b54bda02913"),
    },
    Network {
        id: 42161,
        name: "Arbitrum One",
        host: "arbitrum-one",
        coin: "ETH",
        usdc: Some("af88d065e77c8cc2239327c5edb3a432268e5831"),
    },
    Network {
        id: 137,
        name: "Polygon",
        host: "polygon-bor",
        coin: "POL",
        usdc: Some("3c499c542cef5e3811e1192ce70d8cc03d5c3359"),
    },
    Network {
        id: 43114,
        name: "Avalanche C-Chain",
        host: "avalanche-c-chain",
        coin: "AVAX",
        usdc: Some("b97ef9ef8734c71904d8002f8b6bc66dd9c48a6e"),
    },
    Network {
        id: 10,
        name: "OP Mainnet",
        host: "optimism",
        coin: "ETH",
        usdc: Some("0b2c639c533813f4aa9d7837caf62653d097ff85"),
    },
];

pub fn network(id: u64) -> Result<&'static Network> {
    CHAINS
        .iter()
        .find(|n| n.id == id)
        .ok_or_else(|| "Unknown network.".into())
}

use orien_swap::profile::checksum;

pub fn address(key: &SecretKey) -> String {
    orien_swap::profile::evm_address(&key.public_key(&Secp256k1::new()))
}

pub fn recipient(raw: &str) -> Result<String> {
    let bad = "Check the address and its capitalization.";
    let text = raw
        .strip_prefix("0x")
        .filter(|s| s.len() == 40)
        .ok_or(bad)?;
    let bytes = hex::decode(text).map_err(|_| bad)?;
    ensure!(bytes.iter().any(|b| *b != 0), bad);
    let checked = checksum(&bytes);
    ensure!(
        raw == checked || text == text.to_lowercase() || text == text.to_uppercase(),
        bad
    );
    Ok(checked)
}

fn number(v: Value) -> Result<u128> {
    let raw = v
        .as_str()
        .and_then(|s| s.strip_prefix("0x"))
        .ok_or(OFFLINE)?;
    u128::from_str_radix(raw, 16).map_err(|_| OFFLINE.into())
}

impl Network {
    // PublicNode can classify an older or absent hash as an archive request.
    // Only these two reads may send a public transaction hash to another RPC.
    fn lookup_fallback(&self, method: &str) -> Option<&'static str> {
        if !matches!(
            method,
            "eth_getTransactionReceipt" | "eth_getTransactionByHash"
        ) {
            return None;
        }
        match self.id {
            10 => Some("https://mainnet.optimism.io"),
            56 => Some("https://bsc-dataseed.bnbchain.org"),
            137 => Some("https://polygon.drpc.org"),
            8453 => Some("https://mainnet.base.org"),
            42161 => Some(ARBITRUM_RPC),
            _ => None,
        }
    }

    fn rpc(&self, method: &str, params: Value) -> Result<Value> {
        let url = format!("https://{}-rpc.publicnode.com", self.host);
        match Self::request(&url, method, &params) {
            Err(ureq::Error::Status(403, _)) => {
                let fallback = self.lookup_fallback(method).ok_or(OFFLINE)?;
                self.checked_rpc(fallback, method, &params)
            }
            response => Self::result(response.map_err(|_| OFFLINE)?),
        }
    }

    fn checked_rpc(&self, url: &str, method: &str, params: &Value) -> Result<Value> {
        let chain = Self::request(url, "eth_chainId", &json!([])).map_err(|_| OFFLINE)?;
        ensure!(number(Self::result(chain)?)? == self.id as u128, OFFLINE);
        Self::result(Self::request(url, method, params).map_err(|_| OFFLINE)?)
    }

    fn request(
        url: &str,
        method: &str,
        params: &Value,
    ) -> std::result::Result<ureq::Response, ureq::Error> {
        client()
            .post(url)
            .send_json(json!({"jsonrpc":"2.0","method":method,"params":params,"id":1}))
    }

    fn result(response: ureq::Response) -> Result<Value> {
        let res: Value = response.into_json().map_err(|_| OFFLINE)?;
        ensure!(
            res["id"] == 1 && res.get("error").is_none(),
            "Network request failed. Check the balance and try again."
        );
        res.get("result").cloned().ok_or_else(|| OFFLINE.into())
    }
    pub fn check(&self) -> Result<()> {
        ensure!(
            number(self.rpc("eth_chainId", json!([]))?)? == self.id as u128,
            "Wrong network. Transfer blocked."
        );
        Ok(())
    }
    pub(super) fn contract(&self, unit: &str) -> Result<Option<&'static str>> {
        match unit {
            "USDC" if self.usdc.is_some() => Ok(self.usdc),
            "USDT" if self.id == 1 => Ok(Some(USDT)),
            _ if unit == self.coin => Ok(None),
            _ => Err("Unsupported token.".into()),
        }
    }
    pub fn units(&self) -> Vec<&'static str> {
        [self.coin, "USDC", "USDT"]
            .into_iter()
            .filter(|u| self.contract(u).is_ok())
            .collect()
    }
    fn balance(&self, from: &str, token: Option<&str>) -> Result<u128> {
        if let Some(c) = token {
            number(self.rpc("eth_call",json!([{"to":format!("0x{c}"),"data":format!("0x70a08231{:0>64}",&from[2..])},"latest"]))?)
        } else {
            number(self.rpc("eth_getBalance", json!([from, "latest"]))?)
        }
    }
    pub fn balances(&self, from: &str) -> Result<Value> {
        self.check()?;
        let mut result = json!({});
        for unit in self.units() {
            let token = self.contract(unit)?;
            result[unit] = json!(
                self.balance(from, token)
                    .ok()
                    .map(|v| show(v, if token.is_some() { 6 } else { 18 }))
            );
        }
        Ok(result)
    }
    fn nonce(&self, from: &str) -> Result<u128> {
        let nonce = number(self.rpc("eth_getTransactionCount", json!([from, "latest"]))?)?;
        ensure!(
            nonce == number(self.rpc("eth_getTransactionCount", json!([from, "pending"]))?)?,
            "Wait for your pending transfer to confirm."
        );
        Ok(nonce)
    }
    pub fn prepare(
        &self,
        from: &str,
        unit: &str,
        to: &str,
        amount: &str,
    ) -> Result<(Plan, Summary)> {
        let recipient = recipient(to)?;
        ensure!(recipient != from, "Choose a different address.");
        let token = self.contract(unit)?;
        let decimals = if token.is_some() { 6 } else { 18 };
        let amount = parse(amount, decimals)?;
        let (target, value, data) = if let Some(contract) = token {
            (
                format!("0x{contract}"),
                0,
                format!("a9059cbb{:0>64}{amount:064x}", &recipient[2..]),
            )
        } else {
            (recipient.clone(), amount, String::new())
        };
        self.check()?;
        let nonce = self.nonce(from)?;
        let native = self.balance(from, None)?;
        if token.is_some() {
            ensure!(
                self.balance(from, token)? >= amount,
                "Insufficient token balance."
            );
        }
        ensure!(native > value, "Insufficient balance for payment and fees.");
        let price = number(self.rpc("eth_gasPrice", json!([]))?)?;
        let call = json!({"from":from,"to":target,"value":format!("0x{value:x}"),"data":format!("0x{data}")});
        let gas = number(self.rpc("eth_estimateGas", json!([call]))?)?;
        ensure!(
            (21000..=2_000_000).contains(&gas) && (1..=2_000_000_000_000).contains(&price),
            "Unexpected network fee. Try again later."
        );
        let limit = if gas == 21000 { gas } else { gas * 12 / 10 };
        let plan = Plan {
            chain: self.id,
            nonce,
            price,
            tip: None,
            limit,
            target: hex::decode(&target[2..]).map_err(|_| OFFLINE)?,
            value,
            data: hex::decode(data).map_err(|_| OFFLINE)?,
        };
        let (fee, op) = self.fees(&plan)?;
        ensure!(
            fee <= native - value,
            "Insufficient balance for network fees."
        );
        Ok((
            plan,
            Summary {
                network: self.name,
                unit: unit.into(),
                amount: show(amount, decimals),
                recipient,
                fee: format!("{} {}", show(fee, 18), self.coin),
                estimate: op,
            },
        ))
    }

    fn fees(&self, plan: &Plan) -> Result<(u128, bool)> {
        let limit = plan.limit;
        let price = plan.price;
        // OP Stack charges L1 data separately, outside the execution gas limit.
        let op = matches!(self.id, 10 | 8453);
        let mut fee = limit * price;
        if op {
            let oracle = "0x420000000000000000000000000000000000000F";
            for (method, arg) in [
                (
                    "getL1FeeUpperBound(uint256)",
                    plan.payload(None)?.len() as u128,
                ),
                ("getOperatorFee(uint256)", limit),
            ] {
                let selector = hex::encode(&Keccak256::digest(method.as_bytes())[..4]);
                let cost = number(self.rpc(
                    "eth_call",
                    json!([{"to":oracle,"data":format!("0x{selector}{arg:064x}")},"latest"]),
                )?)?;
                fee = fee.checked_add(cost).ok_or(OFFLINE)?;
            }
        }
        Ok((fee, op))
    }
    pub fn broadcast(&self, raw: &str, hash: &str) -> bool {
        self.rpc("eth_sendRawTransaction", json!([format!("0x{raw}")]))
            .is_ok_and(|v| v == hash)
    }
    // Recover the sender and counter from the original signed EIP-155 payload.
    // This also handles pre-upgrade receipts, which store no separate nonce.
    fn signed_nonce(&self, wire: &[u8], hash: &str, owner: &str) -> Result<u128> {
        use bitcoin::secp256k1::{
            Message,
            ecdsa::{RecoverableSignature, RecoveryId},
        };
        ensure!(
            format!("0x{}", hex::encode(Keccak256::digest(wire))) == hash,
            RECORD
        );
        let typed = wire.first() == Some(&2);
        let mut input = if typed { &wire[1..] } else { wire };
        let mut fields = Header::decode_bytes(&mut input, true).map_err(|_| RECORD)?;
        ensure!(input.is_empty(), RECORD);
        if typed {
            ensure!(
                u64::decode(&mut fields).map_err(|_| RECORD)? == self.id,
                RECORD
            );
        }
        let nonce = u128::decode(&mut fields).map_err(|_| RECORD)?;
        let tip = if typed {
            Some(u128::decode(&mut fields).map_err(|_| RECORD)?)
        } else {
            None
        };
        let price = u128::decode(&mut fields).map_err(|_| RECORD)?;
        let limit = u128::decode(&mut fields).map_err(|_| RECORD)?;
        let target = Header::decode_bytes(&mut fields, false)
            .map_err(|_| RECORD)?
            .to_vec();
        let value = u128::decode(&mut fields).map_err(|_| RECORD)?;
        let data = Header::decode_bytes(&mut fields, false)
            .map_err(|_| RECORD)?
            .to_vec();
        if typed {
            ensure!(
                Header::decode_bytes(&mut fields, true)
                    .map_err(|_| RECORD)?
                    .is_empty(),
                RECORD
            );
        }
        let v = u64::decode(&mut fields).map_err(|_| RECORD)?;
        let parity = v
            .checked_sub(if typed { 0 } else { self.id * 2 + 35 })
            .filter(|p| *p <= 1)
            .ok_or(RECORD)?;
        let mut compact = [0u8; 64];
        for half in compact.chunks_mut(32) {
            let part = Header::decode_bytes(&mut fields, false).map_err(|_| RECORD)?;
            ensure!(!part.is_empty() && part.len() <= 32 && part[0] != 0, RECORD);
            half[32 - part.len()..].copy_from_slice(part);
        }
        ensure!(fields.is_empty() && target.len() == 20, RECORD);
        let plan = Plan {
            chain: self.id,
            nonce,
            price,
            tip,
            limit,
            target,
            value,
            data,
        };
        let digest = Message::from_digest(Keccak256::digest(plan.payload(None)?).into());
        let id = RecoveryId::from_i32(parity as i32).map_err(|_| RECORD)?;
        let signature = RecoverableSignature::from_compact(&compact, id).map_err(|_| RECORD)?;
        let public = Secp256k1::new()
            .recover_ecdsa(&digest, &signature)
            .map_err(|_| RECORD)?
            .serialize_uncompressed();
        ensure!(
            checksum(&Keccak256::digest(&public[1..])[12..]) == owner,
            RECORD
        );
        Ok(nonce)
    }

    fn mined(&self, hash: &str) -> Result<Option<Outcome>> {
        let receipt = self.rpc("eth_getTransactionReceipt", json!([hash]))?;
        if receipt.is_null() {
            return Ok(None);
        }
        ensure!(receipt["transactionHash"] == hash, OFFLINE);
        match receipt["status"].as_str() {
            Some("0x1") => Ok(Some(Outcome::Confirmed)),
            Some("0x0") => Ok(Some(Outcome::Failed)),
            _ => Err(OFFLINE.into()),
        }
    }

    fn recovery_count(&self, owner: &str, tag: &str) -> Result<u128> {
        let params = json!([owner, tag]);
        // PublicNode treats Arbitrum finalized state as a restricted archive
        // query. Check the official endpoint's chain before trusting its count.
        if self.id == 42161 && tag == "finalized" {
            return number(self.checked_rpc(ARBITRUM_RPC, "eth_getTransactionCount", &params)?);
        }
        number(self.rpc("eth_getTransactionCount", params)?)
    }

    pub(super) fn status(&self, hash: &str, wire: &[u8], owner: &str) -> Result<Outcome> {
        let nonce = self.signed_nonce(wire, hash, owner)?;
        self.check()?;
        if let Some(result) = self.mined(hash)? {
            return Ok(result);
        }
        let pending = self.rpc("eth_getTransactionByHash", json!([hash]))?;
        ensure!(pending.is_null() || pending["hash"] == hash, OFFLINE);
        let count = |tag: &str| self.recovery_count(owner, tag);
        Self::reconcile(nonce, pending.is_null(), count, || self.mined(hash))
    }

    fn reconcile(
        nonce: u128,
        missing: bool,
        count: impl Fn(&str) -> Result<u128>,
        recheck: impl FnOnce() -> Result<Option<Outcome>>,
    ) -> Result<Outcome> {
        // A newer pending transaction is not proof. Require both the current
        // and finalized account counters, then recheck the original receipt.
        let latest = count("latest")?;
        if latest > nonce {
            let finalized = count("finalized")?;
            ensure!(finalized <= latest, OFFLINE);
            if finalized > nonce {
                return Ok(recheck()?.unwrap_or(Outcome::NonceUsed));
            }
            return Ok(Outcome::Pending);
        }
        Ok(if missing {
            Outcome::Unknown
        } else {
            Outcome::Pending
        })
    }
}

pub struct Plan {
    chain: u64,
    nonce: u128,
    price: u128,
    tip: Option<u128>,
    limit: u128,
    target: Vec<u8>,
    value: u128,
    data: Vec<u8>,
}

impl Plan {
    // EIP-155 legacy transfers and EIP-1559 with empty access lists. RLP integers use minimal big-endian encoding.
    fn payload(&self, key: Option<&SecretKey>) -> Result<Vec<u8>> {
        let mut fields = Vec::new();
        if self.tip.is_some() {
            self.chain.encode(&mut fields);
        }
        self.nonce.encode(&mut fields);
        if let Some(tip) = self.tip {
            tip.encode(&mut fields);
        }
        self.price.encode(&mut fields);
        self.limit.encode(&mut fields);
        self.target.as_slice().encode(&mut fields);
        self.value.encode(&mut fields);
        self.data.as_slice().encode(&mut fields);
        if self.tip.is_some() {
            fields.push(0xc0);
        }
        if let Some(key) = key {
            let msg = bitcoin::secp256k1::Message::from_digest(
                Keccak256::digest(self.payload(None)?).into(),
            );
            let (rec, sig) = Secp256k1::new()
                .sign_ecdsa_recoverable(&msg, key)
                .serialize_compact();
            ensure!(rec.to_i32() < 2, "Unexpected signature.");
            let base = if self.tip.is_some() {
                0
            } else {
                self.chain * 2 + 35
            };
            (base + rec.to_i32() as u64).encode(&mut fields);
            for half in sig.chunks_exact(32) {
                half[half.iter().take_while(|&&b| b == 0).count()..].encode(&mut fields);
            }
        } else if self.tip.is_none() {
            self.chain.encode(&mut fields);
            0u8.encode(&mut fields);
            0u8.encode(&mut fields);
        }
        let mut out = Vec::new();
        if self.tip.is_some() {
            out.push(2);
        }
        Header {
            list: true,
            payload_length: fields.len(),
        }
        .encode(&mut out);
        out.extend(fields);
        Ok(out)
    }
    pub fn sign(self, key: &SecretKey) -> Result<(String, String)> {
        let net = network(self.chain)?;
        net.check()?;
        ensure!(net.nonce(&address(key))? == self.nonce, EXPIRED);
        let wire = self.payload(Some(key))?;
        Ok((
            format!("0x{}", hex::encode(Keccak256::digest(&wire))),
            hex::encode(wire),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restricted_lookups_only_fall_back_for_transaction_hashes() {
        for net in CHAINS {
            let supported = matches!(net.id, 10 | 56 | 137 | 8453 | 42161);
            for method in ["eth_getTransactionReceipt", "eth_getTransactionByHash"] {
                assert_eq!(net.lookup_fallback(method).is_some(), supported);
            }
            for method in [
                "eth_sendRawTransaction",
                "eth_call",
                "eth_getTransactionCount",
                "eth_getBalance",
            ] {
                assert_eq!(net.lookup_fallback(method), None);
            }
        }
    }

    #[test]
    fn missing_receipt_needs_finalized_nonce_and_a_second_lookup() {
        let check = |latest, finalized, receipt| {
            Network::reconcile(
                9,
                true,
                |tag| Ok(if tag == "latest" { latest } else { finalized }),
                || Ok(receipt),
            )
        };
        assert_eq!(check(9, 9, None).unwrap(), Outcome::Unknown);
        assert_eq!(check(10, 9, None).unwrap(), Outcome::Pending);
        assert_eq!(check(10, 10, None).unwrap(), Outcome::NonceUsed);
        assert_eq!(
            check(10, 10, Some(Outcome::Confirmed)).unwrap(),
            Outcome::Confirmed
        );
        assert!(check(10, 11, None).is_err());
    }
    #[test]
    fn eip155_reference_and_network_binding() {
        let key = SecretKey::from_slice(&[0x46; 32]).unwrap();
        let mut plan = Plan {
            chain: 1,
            nonce: 9,
            price: 20_000_000_000,
            tip: None,
            limit: 21_000,
            target: vec![0x35; 20],
            value: 1_000_000_000_000_000_000,
            data: vec![],
        };
        let wire = plan.payload(Some(&key)).unwrap();
        assert_eq!(
            hex::encode(&wire),
            "f86c098504a817c800825208943535353535353535353535353535353535353535880de0b6b3a76400008025a028ef61340bd939bc2195fe537567866003e1a15d3c71ff63e1590620aa636276a067cbe9d8997f761aecb703304b3800ccf555c9f3dc64214b297fb1966a3b6d83"
        );
        let hash = format!("0x{}", hex::encode(Keccak256::digest(&wire)));
        let owner = address(&key);
        let eth = network(1).unwrap();
        assert_eq!(eth.signed_nonce(&wire, &hash, &owner).unwrap(), 9);
        assert!(eth.signed_nonce(&wire, "wrong", &owner).is_err());
        assert!(eth.signed_nonce(&wire, &hash, "wrong").is_err());
        assert!(
            network(8453)
                .unwrap()
                .signed_nonce(&wire, &hash, &owner)
                .is_err()
        );
        plan.chain = 8453;
        assert_ne!(plan.payload(Some(&key)).unwrap(), wire);
        assert!(recipient("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed").is_ok());
        assert!(recipient("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAeD").is_err());
        assert!(recipient("0x0000000000000000000000000000000000000000").is_err());
        assert!(network(56).unwrap().contract("USDC").is_err());
        for n in CHAINS {
            for unit in n.units() {
                if let Some(c) = n.contract(unit).unwrap() {
                    assert_eq!(hex::decode(c).unwrap().len(), 20);
                }
            }
        }
    }
}
