//! WalletConnect requests are untrusted. Build the review and signing input together.
//! No RPC passthrough, prehashed signing, arbitrary calldata or change of sender.
use super::*;
use alloy_dyn_abi::TypedData;

const BAD: &str = "Invalid or unsupported WalletConnect request.";
const WRONG: &str = "The account or network does not match this request.";
const OPAQUE: &str = "Orien cannot safely decode this contract call.";
const GAS: &str = "Invalid fee settings or gas limit.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub chain: u64,
    pub account: String,
    pub method: String,
    pub origin: String,
    pub params: Value,
    pub binding: String,
    pub expires: u64,
}

pub fn current(expires: u64) -> bool {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .is_ok_and(|now| now.as_secs() < expires)
}

fn quantity(v: &Value) -> Result<u128> {
    if let Some(n) = v.as_u64() {
        return Ok(n.into());
    }
    let s = v.as_str().ok_or(BAD)?;
    if let Some(hex) = s.strip_prefix("0x") {
        u128::from_str_radix(hex, 16).map_err(|_| BAD.into())
    } else {
        s.parse().map_err(|_| BAD.into())
    }
}
fn bytes(s: &str) -> Result<Vec<u8>> {
    hex::decode(s.strip_prefix("0x").ok_or(BAD)?).map_err(|_| BAD.into())
}
fn readable(s: &str) -> bool {
    !s.chars().any(|c| (c.is_control() && c!='\n') ||
        matches!(c,'\u{061c}'|'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2060}'..='\u{206f}'|'\u{feff}'))
}

fn message(text: &str, origin: &str, from: &str, chain: u64) -> Result<([u8; 32], String)> {
    let body = if text.starts_with("0x") {
        String::from_utf8(bytes(text)?).map_err(|_| BAD)?
    } else {
        text.to_owned()
    };
    ensure!(
        readable(&body) && !body.trim().is_empty() && body.len() <= 8192,
        BAD
    );
    let marker = " wants you to sign in with your Ethereum account:";
    if body.contains(marker) {
        let mut lines = body.lines();
        let domain = lines
            .next()
            .and_then(|l| l.strip_suffix(marker))
            .ok_or(BAD)?;
        let uri = body
            .lines()
            .find_map(|l| l.strip_prefix("URI: "))
            .ok_or(BAD)?;
        ensure!(
            (domain == origin || Some(domain) == origin.strip_prefix("https://"))
                && tauri::Url::parse(uri)
                    .is_ok_and(|url| url.origin().ascii_serialization() == origin)
                && lines.next().is_some_and(|a| a.eq_ignore_ascii_case(from))
                && body
                    .lines()
                    .filter(|l| l.starts_with("Chain ID: "))
                    .eq([format!("Chain ID: {chain}")].iter().map(String::as_str))
                && body.lines().any(|l| l
                    .strip_prefix("Nonce: ")
                    .is_some_and(|n| n.len() >= 8 && n.bytes().all(|b| b.is_ascii_alphanumeric()))),
            "Sign-in origin, account, nonce or chain does not match."
        );
    }
    let hash =
        Keccak256::digest(format!("\x19Ethereum Signed Message:\n{}{body}", body.len()).as_bytes());
    Ok((hash.into(), body))
}

// Limit recursive and array types before invoking the ABI resolver. Every
// displayed object member must also occur in the declared signed structure.
fn fields(types: &Value, name: &str, val: &Value, depth: u8, budget: &mut usize) -> Result<()> {
    ensure!(depth < 12 && *budget > 0 && name.len() < 96, BAD);
    *budget -= 1;
    if let Some((elem, size)) = name.strip_suffix(']').and_then(|s| s.rsplit_once('[')) {
        let list = val.as_array().ok_or(BAD)?;
        ensure!(size.is_empty() || size.parse() == Ok(list.len()), BAD);
        for item in list {
            fields(types, elem, item, depth + 1, budget)?;
        }
    } else if let Some(schema) = types.get(name) {
        let members = schema.as_array().ok_or(BAD)?;
        let obj = val.as_object().ok_or(BAD)?;
        ensure!(obj.len() == members.len(), BAD);
        let mut seen = std::collections::HashSet::new();
        for field in members {
            let key = field["name"].as_str().ok_or(BAD)?;
            ensure!(
                field.as_object().is_some_and(|o| o.len() == 2)
                    && seen.insert(key)
                    && !key.is_empty(),
                BAD
            );
            fields(
                types,
                field["type"].as_str().ok_or(BAD)?,
                obj.get(key).ok_or(BAD)?,
                depth + 1,
                budget,
            )?;
        }
    } else {
        ensure!(
            val.is_string() || val.is_boolean() || val.is_i64() || val.is_u64(),
            BAD
        );
    }
    Ok(())
}

fn typed(input: &Value, chain: u64) -> Result<([u8; 32], String)> {
    let value: Value = match input.as_str() {
        Some(s) => serde_json::from_str(s).map_err(|_| BAD)?,
        None => input.clone(),
    };
    let types = &value["types"];
    let primary = value["primaryType"].as_str().ok_or(BAD)?;
    ensure!(
        value.as_object().is_some_and(|o| o.len() == 4)
            && primary != "EIP712Domain"
            && types.get(primary).is_some()
            && types.as_object().is_some_and(|o| o.len() <= 32),
        BAD
    );
    let domain = &value["domain"];
    ensure!(quantity(&domain["chainId"])? == chain as u128, WRONG);
    ensure!(
        domain
            .as_object()
            .is_some_and(|o| o.keys().all(|k| matches!(
                k.as_str(),
                "name" | "version" | "chainId" | "verifyingContract" | "salt"
            ))),
        BAD
    );
    if types.get("EIP712Domain").is_some() {
        fields(types, "EIP712Domain", domain, 0, &mut 64)?;
    }
    fields(types, primary, &value["message"], 0, &mut 512)?;
    let display = serde_json::to_string_pretty(&value).map_err(|_| BAD)?;
    ensure!(readable(&display) && display.len() <= 32768, BAD);
    let typed: TypedData = serde_json::from_value(value).map_err(|_| BAD)?;
    // Alloy hashes the canonical domain. Reject conflicting declarations
    // instead of showing a schema that differs from the signed bytes.
    if typed.resolver.contains_type_name("EIP712Domain") {
        ensure!(
            typed
                .resolver
                .encode_type("EIP712Domain")
                .map_err(|_| BAD)?
                == typed.domain.encode_type(),
            BAD
        );
    }
    ensure!(
        typed.domain.chain_id == Some(alloy_primitives::U256::from(chain)),
        WRONG
    );
    let hash = typed.eip712_signing_hash().map_err(|_| BAD)?;
    Ok((hash.into(), display))
}

pub fn sign(hash: [u8; 32], key: &SecretKey) -> Result<Value> {
    let (parity, sig) = Secp256k1::new()
        .sign_ecdsa_recoverable(&bitcoin::secp256k1::Message::from_digest(hash), key)
        .serialize_compact();
    ensure!(parity.to_i32() < 2, BAD);
    Ok(json!(format!(
        "0x{}{:02x}",
        hex::encode(sig),
        27 + parity.to_i32()
    )))
}

impl Call {
    pub(in super::super) fn prepare(
        &self,
        from: &str,
    ) -> Result<(super::super::Plan, Summary, String)> {
        let net = network(self.chain)?;
        ensure!(self.account.eq_ignore_ascii_case(from), WRONG);
        ensure!(current(self.expires), EXPIRED);
        ensure!(
            self.binding.len() <= 120
                && !self.binding.is_empty()
                && self.origin.len() <= 300
                && tauri::Url::parse(&self.origin).is_ok_and(|url| url.scheme() == "https"
                    && url.origin().ascii_serialization() == self.origin)
                && self.params.to_string().len() <= 65536,
            BAD
        );
        let args = self.params.as_array().ok_or(BAD)?;
        let (hash, text) = match self.method.as_str() {
            "personal_sign" if args.len() == 2 => {
                let (text, addr) = if args[1]
                    .as_str()
                    .is_some_and(|s| s.eq_ignore_ascii_case(from))
                {
                    (&args[0], &args[1])
                } else {
                    (&args[1], &args[0])
                };
                ensure!(
                    addr.as_str().is_some_and(|s| s.eq_ignore_ascii_case(from)),
                    WRONG
                );
                message(text.as_str().ok_or(BAD)?, &self.origin, from, self.chain)?
            }
            "eth_signTypedData_v4" if args.len() == 2 => {
                ensure!(
                    args[0]
                        .as_str()
                        .is_some_and(|s| s.eq_ignore_ascii_case(from)),
                    WRONG
                );
                typed(&args[1], self.chain)?
            }
            "eth_sendTransaction" if args.len() == 1 => {
                let (plan, summary, details) = transaction(net, from, &args[0])?;
                return Ok((super::super::Plan::Evm(plan), summary, details));
            }
            _ => return Err(BAD.into()),
        };
        Ok((
            super::super::Plan::Message(hash),
            Summary {
                network: net.name,
                unit: String::new(),
                amount: String::new(),
                recipient: self.origin.clone(),
                fee: String::new(),
                estimate: false,
            },
            text,
        ))
    }
}

fn word_address(word: &[u8]) -> Result<String> {
    ensure!(word.len() == 32 && word[..12] == [0; 12], OPAQUE);
    recipient(&checksum(&word[12..]))
}
fn units(word: &[u8]) -> String {
    alloy_primitives::U256::from_be_slice(word).to_string()
}
fn describe(net: &Network, to: &str, value: u128, data: &[u8]) -> Result<String> {
    if data.is_empty() {
        return Ok(format!("Send {} {} to\n{to}", show(value, 18), net.coin));
    }
    ensure!(data.len() >= 4 && data.len() % 32 == 4, OPAQUE);
    let words: Vec<_> = data[4..].chunks_exact(32).collect();
    let selector = hex::encode(&data[..4]);
    let details = match (selector.as_str(), words.as_slice()) {
        ("a9059cbb" | "095ea7b3", [who, amount]) if value == 0 => {
            let target = word_address(who)?;
            let unit = ["USDC", "USDT"].into_iter().find(|u| {
                net.contract(u)
                    .ok()
                    .flatten()
                    .is_some_and(|c| to[2..].eq_ignore_ascii_case(c))
            });
            let qty = match unit {
                Some(u) if amount[..16] == [0; 16] => format!(
                    "{} {u}",
                    show(u128::from_be_bytes(amount[16..].try_into().unwrap()), 6)
                ),
                _ => format!("{} raw units", units(amount)),
            };
            if selector == "095ea7b3" {
                let limit = if amount.iter().all(|b| *b == 255) {
                    "UNLIMITED".into()
                } else {
                    qty
                };
                format!(
                    "Approve spender\n{target}\nAllowance or NFT ID\n{limit}\nThis may allow future transfers without another prompt."
                )
            } else {
                format!("Transfer {qty} to\n{target}")
            }
        }
        ("23b872dd", [source, dest, amount]) if value == 0 => format!(
            "Transfer from {}\nTo {}\nRaw amount or NFT ID {}",
            word_address(source)?,
            word_address(dest)?,
            units(amount)
        ),
        ("a22cb465", [operator, flag]) if value == 0 && flag[..31] == [0; 31] && flag[31] <= 1 => {
            format!(
                "{} ALL assets in this collection for operator\n{}",
                if flag[31] == 1 {
                    "Approve"
                } else {
                    "Revoke approval for"
                },
                word_address(operator)?
            )
        }
        ("d0e30db0", []) if value > 0 => "Deposit native currency".into(),
        ("2e1a7d4d", [amount]) if value == 0 => format!("Withdraw {} raw units", units(amount)),
        ("414bf389" | "04e45aaf", w)
            if (selector == "414bf389" && w.len() == 8)
                || (selector == "04e45aaf" && w.len() == 7) =>
        {
            let i = w.len() - 3;
            format!(
                "Exact input swap\nFrom {}\nTo {}\nPool fee {}\nRecipient {}\nInput {} raw units\nMinimum output {} raw units\nPrice limit {}{}",
                word_address(w[0])?,
                word_address(w[1])?,
                units(w[2]),
                word_address(w[3])?,
                units(w[i]),
                units(w[i + 1]),
                units(w[i + 2]),
                if i == 5 {
                    format!("\nDeadline {}", units(w[4]))
                } else {
                    String::new()
                }
            )
        }
        ("38ed1739" | "7ff36ab5" | "18cbafe5", w) if w.len() >= 7 => {
            let native = selector == "7ff36ab5";
            let i = if native { 1 } else { 2 };
            ensure!(
                units(w[i]) == ((i + 3) * 32).to_string()
                    && units(w[i + 3]) == (w.len() - i - 4).to_string()
                    && w.len() >= i + 6
                    && (native || value == 0),
                OPAQUE
            );
            let route = w[i + 4..]
                .iter()
                .map(|a| word_address(a))
                .collect::<Result<Vec<_>>>()?
                .join("\n→ ");
            format!(
                "Exact input swap\nInput {} raw units\nMinimum output {} raw units\nRecipient {}\nDeadline {}\nRoute\n{route}",
                if native {
                    value.to_string()
                } else {
                    units(w[0])
                },
                units(w[i - 1]),
                word_address(w[i + 1])?,
                units(w[i + 2])
            )
        }
        _ => return Err(OPAQUE.into()),
    };
    Ok(format!(
        "{details}\n\nContract\n{to}\nNative value {} {}\nSelector 0x{selector}\nCheck the contract address. Decoding cannot guarantee what it will do.",
        show(value, 18),
        net.coin
    ))
}

fn transaction(net: &Network, from: &str, tx: &Value) -> Result<(Plan, Summary, String)> {
    let obj = tx.as_object().ok_or(BAD)?;
    ensure!(
        obj.keys().all(|k| matches!(
            k.as_str(),
            "from"
                | "to"
                | "value"
                | "data"
                | "input"
                | "gas"
                | "gasLimit"
                | "gasPrice"
                | "maxPriorityFeePerGas"
                | "maxFeePerGas"
                | "nonce"
                | "chainId"
                | "type"
                | "accessList"
        )),
        BAD
    );
    let get = |k: &str| obj.get(k).map(quantity).transpose();
    ensure!(
        tx["from"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(from))
            && get("chainId")?.is_none_or(|v| v == net.id as u128),
        WRONG
    );
    ensure!(
        obj.get("accessList").is_none_or(|v| v == &json!([]))
            && !(obj.contains_key("data") && obj.contains_key("input"))
            && !(obj.contains_key("gas") && obj.contains_key("gasLimit")),
        BAD
    );
    let to = recipient(tx["to"].as_str().ok_or(OPAQUE)?)?;
    let value = get("value")?.unwrap_or(0);
    let data = match obj.get("data").or(obj.get("input")) {
        None => vec![],
        Some(v) => bytes(v.as_str().ok_or(BAD)?)?,
    };
    ensure!(data.len() <= 4096, OPAQUE);
    let details = describe(net, &to, value, &data)?;
    let kind = get("type")?;
    let cap = get("maxFeePerGas")?;
    let priority = get("maxPriorityFeePerGas")?;
    let dynamic = priority.is_some() || cap.is_some() || kind == Some(2);
    ensure!(
        kind.is_none_or(|v| v == if dynamic { 2 } else { 0 })
            && !(dynamic && obj.contains_key("gasPrice")),
        GAS
    );
    net.check()?;
    let nonce = net.nonce(from)?;
    ensure!(
        get("nonce")?.is_none_or(|v| v == nonce),
        "Unexpected transaction nonce."
    );
    let suggested = number(net.rpc("eth_gasPrice", json!([]))?)?;
    let price = cap.or(get("gasPrice")?).unwrap_or(suggested);
    ensure!(
        (1..=2_000_000_000_000).contains(&price) && price <= suggested.saturating_mul(10),
        GAS
    );
    let tip = if dynamic {
        Some(match priority {
            Some(t) => t,
            None => number(net.rpc("eth_maxPriorityFeePerGas", json!([]))?)?.min(price),
        })
    } else {
        None
    };
    ensure!(tip.is_none_or(|t| t <= price), GAS);
    let call = json!({"from":from,"to":to,"value":format!("0x{value:x}"),"data":format!("0x{}",hex::encode(&data))});
    let estimate = number(net.rpc("eth_estimateGas", json!([call]))?)?;
    ensure!((21000..=2_000_000).contains(&estimate), GAS);
    let limit = get("gas")?
        .or(get("gasLimit")?)
        .unwrap_or(if estimate == 21000 {
            estimate
        } else {
            estimate * 12 / 10
        });
    ensure!((estimate..=2_400_000).contains(&limit), GAS);
    let plan = Plan {
        chain: net.id,
        nonce,
        price,
        tip,
        limit,
        target: bytes(&to)?,
        value,
        data,
    };
    let (fee, op) = net.fees(&plan)?;
    ensure!(
        net.balance(from, None)? >= value.checked_add(fee).ok_or(GAS)?,
        "Insufficient balance for payment and fees."
    );
    Ok((
        plan,
        Summary {
            network: net.name,
            unit: net.coin.into(),
            amount: show(value, 18),
            recipient: to,
            fee: format!("{} {}", show(fee, 18), net.coin),
            estimate: op,
        },
        details,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walletconnect_eip712_reference_and_scope() {
        let mut mail = json!({
            "types": {
              "EIP712Domain": [{"name":"name","type":"string"},{"name":"version","type":"string"},
                 {"name":"chainId","type":"uint256"},{"name":"verifyingContract","type":"address"}],
              "Person": [{"name":"name","type":"string"},{"name":"wallet","type":"address"}],
              "Mail": [{"name":"from","type":"Person"},{"name":"to","type":"Person"},{"name":"contents","type":"string"}]
            },
            "primaryType":"Mail",
            "domain":{"name":"Ether Mail","version":"1","chainId":1,"verifyingContract":"0xCcCCccccCCCCcCCCCCCcCcCccCcCCCcCcccccccC"},
            "message":{"from":{"name":"Cow","wallet":"0xCD2a3d9F938E13CD947Ec05AbC7FE734Df8DD826"},
                "to":{"name":"Bob","wallet":"0xbBbBBBBbbBBBbbbBbbBbbbbBBbBbbbbBbBbbBBbB"},
                "contents":"Hello, Bob!"}
        });
        let (hash, _) = typed(&mail, 1).unwrap();
        assert_eq!(
            hex::encode(hash),
            "be609aee343fb3c4b28e1df9e632fca64fcfaede20f02e86244efddf30957bd2"
        );
        assert!(typed(&mail, 8453).is_err());
        let mut invalid = mail.clone();
        invalid["types"]["EIP712Domain"][2]["type"] = json!("string");
        assert!(typed(&invalid, 1).is_err());
        mail["message"]["extra"] = json!("unsigned");
        assert!(typed(&mail, 1).is_err());
    }

    #[test]
    fn walletconnect_personal_and_contract_boundaries() {
        let origin = "https://app.test";
        let acct = "0x1111111111111111111111111111111111111111";
        let (digest, text) = message("0x68656c6c6f", origin, acct, 1).unwrap();
        assert_eq!(text, "hello");
        assert_eq!(
            hex::encode(digest),
            "50b2c43fd39106bafbba0da34fc430e1f91e3c96ea2acee2bc34119f92b37750"
        );
        let login = format!(
            "app.test wants you to sign in with your Ethereum account:\n{acct}\n\nURI: https://app.test/\nVersion: 1\nChain ID: 1\nNonce: 12345678"
        );
        assert!(message(&login, origin, acct, 1).is_ok());
        assert!(message(&login, "https://other.test", acct, 1).is_err());
        assert!(message("0x00", origin, acct, 1).is_err());
        let net = network(1).unwrap();
        let approval = bytes(&format!("0x095ea7b3{:0>64}{}", &acct[2..], "ff".repeat(32))).unwrap();
        assert!(
            describe(net, acct, 0, &approval)
                .unwrap()
                .contains("UNLIMITED")
        );
        assert!(describe(net, acct, 1, &approval).is_err());
        assert!(describe(net, acct, 0, &[0xde, 0xad, 0xbe, 0xef]).is_err());
        assert!(transaction(net, acct, &json!({"from":acct,"to":acct,"chainId":"0xa"})).is_err());
    }

    #[test]
    fn walletconnect_type_two_senders_and_recovery() {
        let key = SecretKey::from_slice(&[0x46; 32]).unwrap();
        for net in CHAINS {
            let plan = Plan {
                chain: net.id,
                nonce: 3,
                price: 1_000_000_000,
                tip: Some(1_000_000),
                limit: 21000,
                target: vec![0x35; 20],
                value: 5,
                data: vec![],
            };
            let wire = plan.payload(Some(&key)).unwrap();
            assert_eq!(wire[0], 2);
            let hash = format!("0x{}", hex::encode(Keccak256::digest(&wire)));
            assert_eq!(net.signed_nonce(&wire, &hash, &address(&key)).unwrap(), 3);
            assert!(
                network(if net.id == 1 { 10 } else { 1 })
                    .unwrap()
                    .signed_nonce(&wire, &hash, &address(&key))
                    .is_err()
            );
        }
    }
}
