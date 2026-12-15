//! Native sends and issuer contracts only. No arbitrary calldata or RPC URLs from the UI.
use super::*;
use alloy_rlp::{Encodable, Header};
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

fn checksum(bytes: &[u8]) -> String {
    let lower = hex::encode(bytes);
    let digest = Keccak256::digest(lower.as_bytes());
    let mut out = String::from("0x");
    for (i, c) in lower.chars().enumerate() {
        out.push(if digest[i / 2] & (if i % 2 == 0 { 128 } else { 8 }) != 0 {
            c.to_ascii_uppercase()
        } else {
            c
        });
    }
    out
}

pub fn address(key: &SecretKey) -> String {
    let public = key.public_key(&Secp256k1::new()).serialize_uncompressed();
    checksum(&Keccak256::digest(&public[1..])[12..])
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
    fn rpc(&self, method: &str, params: Value) -> Result<Value> {
        let res: Value = client()
            .post(&format!("https://{}-rpc.publicnode.com", self.host))
            .send_json(json!({"jsonrpc":"2.0","method":method,"params":params,"id":1}))
            .map_err(|_| OFFLINE)?
            .into_json()
            .map_err(|_| OFFLINE)?;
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
            limit,
            target: hex::decode(&target[2..]).map_err(|_| OFFLINE)?,
            value,
            data: hex::decode(data).map_err(|_| OFFLINE)?,
        };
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
    pub fn broadcast(&self, raw: &str, hash: &str) -> bool {
        self.rpc("eth_sendRawTransaction", json!([format!("0x{raw}")]))
            .is_ok_and(|v| v == hash)
    }
    pub fn status(&self, hash: &str) -> Result<&'static str> {
        self.check()?;
        let receipt = self.rpc("eth_getTransactionReceipt", json!([hash]))?;
        if receipt.is_null() {
            let pending = self.rpc("eth_getTransactionByHash", json!([hash]))?;
            return Ok(if pending["hash"] == hash {
                "Pending"
            } else {
                "Unknown"
            });
        }
        ensure!(receipt["transactionHash"] == hash, OFFLINE);
        match receipt["status"].as_str() {
            Some("0x1") => Ok("Confirmed"),
            Some("0x0") => Ok("Failed"),
            _ => Err(OFFLINE.into()),
        }
    }
}

pub struct Plan {
    chain: u64,
    nonce: u128,
    price: u128,
    limit: u128,
    target: Vec<u8>,
    value: u128,
    data: Vec<u8>,
}

impl Plan {
    // EIP-155 legacy transfers. RLP integers use minimal big-endian encoding.
    fn payload(&self, key: Option<&SecretKey>) -> Result<Vec<u8>> {
        let mut fields = Vec::new();
        self.nonce.encode(&mut fields);
        self.price.encode(&mut fields);
        self.limit.encode(&mut fields);
        self.target.as_slice().encode(&mut fields);
        self.value.encode(&mut fields);
        self.data.as_slice().encode(&mut fields);
        if let Some(key) = key {
            let msg = bitcoin::secp256k1::Message::from_digest(
                Keccak256::digest(self.payload(None)?).into(),
            );
            let (rec, sig) = Secp256k1::new()
                .sign_ecdsa_recoverable(&msg, key)
                .serialize_compact();
            ensure!(rec.to_i32() < 2, "Unexpected signature.");
            (self.chain * 2 + 35 + rec.to_i32() as u64).encode(&mut fields);
            for half in sig.chunks_exact(32) {
                half[half.iter().take_while(|&&b| b == 0).count()..].encode(&mut fields);
            }
        } else {
            self.chain.encode(&mut fields);
            0u8.encode(&mut fields);
            0u8.encode(&mut fields);
        }
        let mut out = Vec::new();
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
    fn eip155_reference_and_network_binding() {
        let key = SecretKey::from_slice(&[0x46; 32]).unwrap();
        let mut plan = Plan {
            chain: 1,
            nonce: 9,
            price: 20_000_000_000,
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
