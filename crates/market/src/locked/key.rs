//! The key the secrets of the sales are sealed with in the database. Whoever
//! has a sale's secrets and its agent's seed can hand its ORN out, so a copy
//! of the database alone must not hold them. The key is a file of its own,
//! outside the data folder, and in no backup of the database.
//!
//! Without it, or with another one than the sales were sealed with, nothing
//! is lost: no new sale is taken and none goes on until it is back, and every
//! seller's own wallet can still take its ORN back.

use anyhow::{Context as _, Result, anyhow, bail};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use orien_ledger::AccountId;

const NONCE: usize = 24;

/// What a sealed value is, so that one is never taken for the other.
#[derive(Clone, Copy)]
pub(super) enum What {
    Secrets,
    Seed,
}

pub struct SaleKey {
    cipher: XChaCha20Poly1305,
    /// Tells one key from another, and nothing about either.
    mark: [u8; 8],
}

impl SaleKey {
    /// Reads the key's file: 64 hex characters.
    pub fn read(path: &std::path::Path) -> Result<SaleKey> {
        let text = std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
        let bytes = hex::decode(text.trim()).ok().and_then(|bytes| <[u8; 32]>::try_from(bytes).ok());
        Ok(SaleKey::new(bytes.ok_or_else(|| anyhow!("{} isn't 64 hex characters", path.display()))?))
    }

    pub fn new(key: [u8; 32]) -> SaleKey {
        let mark = blake3::derive_key("orien market sale key mark", &key);
        SaleKey { cipher: XChaCha20Poly1305::new(&key.into()), mark: mark[..8].try_into().expect("8 of 32 bytes") }
    }

    pub(super) fn mark(&self) -> &[u8; 8] {
        &self.mark
    }

    /// Seals a value of the sale with this agent: nothing opens it as another
    /// sale's, or as something else of this one's.
    pub(super) fn seal(&self, what: What, agent: &AccountId, plain: &[u8]) -> Result<Vec<u8>> {
        let nonce: [u8; NONCE] = crate::store::random()?;
        let aad = bound(what, agent);
        let sealed = self.cipher.encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad: &aad }).map_err(|_| anyhow!("could not seal a sale's secrets"))?;
        Ok([&nonce[..], &sealed].concat())
    }

    pub(super) fn open(&self, what: What, agent: &AccountId, sealed: &[u8]) -> Result<Vec<u8>> {
        if sealed.len() < NONCE {
            bail!("a sale's sealed secrets are damaged");
        }
        let (nonce, sealed) = sealed.split_at(NONCE);
        let aad = bound(what, agent);
        self.cipher.decrypt(XNonce::from_slice(nonce), Payload { msg: sealed, aad: &aad }).map_err(|_| anyhow!("a sale's sealed secrets are damaged"))
    }
}

fn bound(what: What, agent: &AccountId) -> Vec<u8> {
    let what: &[u8] = match what {
        What::Secrets => b"orien sale secrets",
        What::Seed => b"orien sale seed",
    };
    [what, agent.as_bytes()].concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    use orien_crypto::Hash32;

    #[test]
    fn what_is_sealed_opens_as_itself_only() {
        let (key, one, other) = (SaleKey::new([1; 32]), Hash32([2; 32]), Hash32([3; 32]));
        let sealed = key.seal(What::Seed, &one, &[7; 32]).unwrap();
        assert_ne!(sealed, key.seal(What::Seed, &one, &[7; 32]).unwrap());
        assert_eq!(key.open(What::Seed, &one, &sealed).unwrap(), [7; 32]);
        assert!(key.open(What::Seed, &other, &sealed).is_err(), "another sale's");
        assert!(key.open(What::Secrets, &one, &sealed).is_err(), "something else");
        assert!(SaleKey::new([9; 32]).open(What::Seed, &one, &sealed).is_err(), "another key");
        assert!(key.open(What::Seed, &one, &sealed[..10]).is_err() && key.open(What::Seed, &one, &[7; 32]).is_err());
    }
}
