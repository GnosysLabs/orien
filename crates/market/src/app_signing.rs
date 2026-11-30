//! Signed app versions. When the founder approves a version on the
//! dashboard, their Orien wallet signs it, asked through the Orien browser
//! extension exactly as a website asks it to sign in (`window.orien.signIn`)
//! with a one-time value that names the version. Wallets install and update
//! only versions signed by the founder's wallet, from the dashboard's
//! address, so a version this server offers but the founder didn't approve
//! never reaches anyone, even if this server is taken over. The key is the
//! wallet's own: backed up by its recovery phrase, nothing new to keep.
//!
//! What's signed: the sign-in message for the dashboard's address, with the
//! one-time value `orien-app/1 <app> <version> <package BLAKE3 hash>`.

use anyhow::{Context, Result, ensure};
use base64::Engine;
use rusqlite::params;

use crate::store::Store;

/// Where approvals are signed: the founder's dashboard, on the tailnet.
/// The browser reports a page's address, so no other website can ask for
/// one of these.
pub const DASHBOARD: &[&str] = &["https://cyphers-vps.yakalo-lizard.ts.net:8448"];

/// The one-time value a version's approval signs.
pub fn message(app: &str, version: &str, hash: &str) -> String {
    format!("orien-app/1 {app} {version} {hash}")
}

/// The wallet whose proof (base64) approves this version, if it's good:
/// signed on the dashboard, over exactly this app, version and package.
/// `now` limits how old a fresh approval may be; None takes a kept one.
pub fn signer(app: &str, version: &str, hash: &str, proof: &str, now: Option<u64>) -> Result<String> {
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(proof.trim_end_matches('=')).context("the signature isn't valid")?;
    let proof: orien_crypto::signin::Proof = borsh::from_slice(&bytes).context("the signature isn't valid")?;
    let origin = DASHBOARD.iter().find(|o| **o == proof.message.origin).context("the approval wasn't signed on the dashboard")?;
    let at = now.unwrap_or(proof.message.issued);
    let address = orien_crypto::signin::verify(&proof, origin, &message(app, version, hash), at).map_err(|why| anyhow::anyhow!("the signature doesn't match this version ({why:?})"))?;
    Ok(address.to_string())
}

impl Store {
    pub(crate) fn create_app_signing_columns(&self) -> Result<()> {
        for column in ["signature", "signer"] {
            let has: bool = self.db.query_row("SELECT COUNT(*) FROM pragma_table_info('mini_apps') WHERE name = ?1", [column], |r| r.get::<_, i64>(0))? > 0;
            if !has {
                self.db.execute_batch(&format!("ALTER TABLE mini_apps ADD COLUMN {column} TEXT"))?;
            }
        }
        Ok(())
    }

    /// An app's offered version, as it's signed: (version, hash).
    pub fn app_to_sign(&self, app: &str) -> Result<(String, String)> {
        Ok(self.db.query_row("SELECT version, hash FROM mini_apps WHERE id = ?1", [app], |r| Ok((r.get(0)?, r.get(1)?)))?)
    }

    /// Keeps the approval for an app's offered version, once checked: the
    /// proof, and the wallet that signed it.
    pub fn app_sign(&self, app: &str, version: &str, proof: &str, now: u64) -> Result<String> {
        let (offered, hash) = self.app_to_sign(app)?;
        ensure!(offered == version, "{app} offers version {offered}, not {version}");
        let address = signer(app, version, &hash, proof, Some(now))?;
        self.db.execute("UPDATE mini_apps SET signature = ?2, signer = ?3 WHERE id = ?1", params![app, proof, address])?;
        Ok(address)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use orien_crypto::keytree::KeyTree;
    use orien_crypto::signin::{BINDING_SPARE, Message, SPARE_HEIGHT, SignInKey, address, key_message};
    use orien_crypto::{Kdf, prf};

    /// A stand-in wallet's approval, as the dashboard gets it from the extension.
    pub(crate) fn approval(seed: u8, origin: &str, nonce: &str, issued: u64) -> (String, String) {
        let seed = [seed; 32];
        let first_key = orien_crypto::ots::SecretKey::from_seed(prf(&seed, Kdf::WalletKey, 0)).commitment();
        let spares = KeyTree::generate(prf(&seed, Kdf::WalletSpare, 0), SPARE_HEIGHT);
        let key = SignInKey::from_wallet_seed(&seed);
        let wallet = address(&first_key, &spares.root());
        let message = Message { origin: origin.into(), address: wallet, nonce: nonce.into(), issued, expires: issued + 300 };
        let binding = spares.sign_with_leaf(BINDING_SPARE, key_message(&key.top()).as_bytes());
        let proof = key.sign(3, 0, message, binding, first_key);
        (wallet.to_string(), base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(borsh::to_vec(&proof).unwrap()))
    }

    #[test]
    fn an_approval_is_the_wallets_signature_over_exactly_this_version_on_the_dashboard() {
        let (wallet, proof) = approval(7, DASHBOARD[0], &message("game", "1.0.0", "abc"), 1_000);
        assert_eq!(signer("game", "1.0.0", "abc", &proof, Some(1_010)).unwrap(), wallet);
        // Kept, it stays good after the sign-in would have expired.
        assert_eq!(signer("game", "1.0.0", "abc", &proof, None).unwrap(), wallet);
        assert!(signer("game", "1.0.1", "abc", &proof, None).is_err());
        assert!(signer("game", "1.0.0", "abd", &proof, None).is_err());
        assert!(signer("other", "1.0.0", "abc", &proof, None).is_err());
        // A fresh approval can't be an old one.
        assert!(signer("game", "1.0.0", "abc", &proof, Some(9_999)).is_err());
        // Signed anywhere but the dashboard, it isn't an approval.
        let (_, elsewhere) = approval(7, "https://example.com", &message("game", "1.0.0", "abc"), 1_000);
        assert!(signer("game", "1.0.0", "abc", &elsewhere, None).is_err());
    }
}
