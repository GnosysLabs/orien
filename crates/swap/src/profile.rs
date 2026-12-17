//! A single approval proves all three receiving keys for one ORN wallet.
//! Every signature binds the site, account, ORN address, public keys and nonce.
use crate::solana;
use anyhow::Result;
use bitcoin::{
    Address, CompressedPublicKey, Network,
    hashes::{Hash, sha256},
    secp256k1::{Message, PublicKey, Secp256k1, SecretKey, ecdsa::Signature},
};
use serde::{Deserialize, Serialize};
use sha3::{Digest, Keccak256};

#[derive(Serialize, Deserialize)]
pub struct Proof {
    sol: String,
    sol_signature: String,
    bitcoin_key: String,
    evm_key: String,
    bitcoin_signature: String,
    evm_signature: String,
}

fn statement(
    origin: &str,
    account: i64,
    orn: &str,
    nonce: &[u8; 32],
    sol: &str,
    btc: &PublicKey,
    evm: &PublicKey,
) -> Message {
    let body = serde_json::to_vec(&(
        "Orien Network / publish receiving addresses / v1",
        origin.trim_end_matches('/'),
        account,
        sol,
        orn,
        hex::encode(nonce),
        btc.to_string(),
        evm.to_string(),
    ))
    .expect("serialize profile statement");
    Message::from_digest(sha256::Hash::hash(&body).to_byte_array())
}

pub fn sign(
    origin: &str,
    account: i64,
    orn: &str,
    nonce: &[u8; 32],
    key: &solana::Keypair,
    btc: &SecretKey,
    evm: &SecretKey,
) -> Proof {
    let secp = Secp256k1::new();
    let (a, b) = (btc.public_key(&secp), evm.public_key(&secp));
    let sol = solana::text(&key.pubkey());
    let message = statement(origin, account, orn, nonce, &sol, &a, &b);
    Proof {
        sol,
        sol_signature: hex::encode(solana::profile::sign(
            key,
            origin,
            account,
            orn,
            message.as_ref(),
        )),
        bitcoin_key: a.to_string(),
        evm_key: b.to_string(),
        bitcoin_signature: secp.sign_ecdsa(&message, btc).to_string(),
        evm_signature: secp.sign_ecdsa(&message, evm).to_string(),
    }
}

pub fn checksum(bytes: &[u8]) -> String {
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

pub fn evm_address(key: &PublicKey) -> String {
    checksum(&Keccak256::digest(&key.serialize_uncompressed()[1..])[12..])
}

impl Proof {
    // Derive both destinations here. Never take an address on trust from the client.
    pub fn verify(
        &self,
        origin: &str,
        account: i64,
        orn: &str,
        nonce: &[u8; 32],
    ) -> Result<(String, String, String)> {
        let btc: PublicKey = self.bitcoin_key.parse()?;
        let evm: PublicKey = self.evm_key.parse()?;
        let sol = solana::address(&self.sol)?;
        anyhow::ensure!(
            solana::is_wallet_key(&sol) && solana::text(&sol) == self.sol,
            "invalid Solana wallet"
        );
        let message = statement(origin, account, orn, nonce, &self.sol, &btc, &evm);
        let mut signature = [0; 64];
        hex::decode_to_slice(&self.sol_signature, &mut signature)?;
        anyhow::ensure!(
            solana::profile::valid(&sol, origin, account, orn, message.as_ref(), &signature),
            "invalid Solana signature"
        );
        let secp = Secp256k1::verification_only();
        secp.verify_ecdsa(
            &message,
            &self.bitcoin_signature.parse::<Signature>()?,
            &btc,
        )?;
        secp.verify_ecdsa(&message, &self.evm_signature.parse::<Signature>()?, &evm)?;
        Ok((
            self.sol.clone(),
            Address::p2wpkh(&CompressedPublicKey(btc), Network::Bitcoin).to_string(),
            evm_address(&evm),
        ))
    }
}

/// The exact profile and wallet reviewed by the user. The server keeps one
/// short-lived challenge per account, including for wallets with no ORN yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Challenge {
    pub account: i64,
    pub name: String,
    pub orn: String,
    pub nonce: String,
    pub expires: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Publication {
    pub challenge: Challenge,
    pub proof: Proof,
    pub signature: String,
}

impl Challenge {
    pub fn nonce_bytes(&self) -> Result<[u8; 32]> {
        let mut bytes = [0; 32];
        hex::decode_to_slice(&self.nonce, &mut bytes)?;
        Ok(bytes)
    }

    /// This purpose cannot be an HTTPS sign-in origin. Bind the ORN signature
    /// to the entire signed set so even another valid set cannot be swapped in.
    pub fn statement(&self, origin: &str, proof: &Proof) -> (String, String) {
        let purpose = format!("orien-profile-link:v1:{}", origin.trim_end_matches('/'));
        let body = serde_json::to_vec(&(self, proof)).expect("serialize profile link");
        (purpose, sha256::Hash::hash(&body).to_string())
    }
}
