//! Signed app versions. When the founder approves a version on the
//! dashboard, their browser signs it with a key that never leaves that
//! browser (Ed25519, kept by WebCrypto, not extractable). Wallets install
//! and update only versions signed by a key they carry themselves, so a
//! version this server offers, but the founder didn't sign, never reaches
//! anyone, even if this server is taken over.
//!
//! What's signed: `orien-app/1`, the app's id, its version and the BLAKE3
//! hash of its package, one per line.

use anyhow::{Context, Result, ensure};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use rusqlite::params;

use crate::store::Store;

/// The text a signature covers.
pub fn message(app: &str, version: &str, hash: &str) -> String {
    format!("orien-app/1\n{app}\n{version}\n{hash}")
}

/// Whether `signature` (hex) is `key`'s (hex) over this version.
pub fn check(app: &str, version: &str, hash: &str, key: &str, signature: &str) -> Result<()> {
    let key: [u8; 32] = hex::decode(key).ok().and_then(|k| k.try_into().ok()).context("the signing key isn't 32 bytes of hex")?;
    let signature: [u8; 64] = hex::decode(signature).ok().and_then(|s| s.try_into().ok()).context("the signature isn't 64 bytes of hex")?;
    let key = VerifyingKey::from_bytes(&key).context("the signing key isn't valid")?;
    key.verify(message(app, version, hash).as_bytes(), &Signature::from_bytes(&signature)).context("the signature doesn't match this version")?;
    Ok(())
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

    /// Keeps the signature for an app's offered version, once checked.
    pub fn app_sign(&self, app: &str, version: &str, key: &str, signature: &str) -> Result<()> {
        let (offered, hash) = self.app_to_sign(app)?;
        ensure!(offered == version, "{app} offers version {offered}, not {version}");
        check(app, version, &hash, key, signature)?;
        self.db.execute("UPDATE mini_apps SET signature = ?2, signer = ?3 WHERE id = ?1", params![app, signature.to_lowercase(), key.to_lowercase()])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn a_signature_covers_the_app_its_version_and_its_package() {
        let key = SigningKey::from_bytes(&[7; 32]);
        let public = hex::encode(key.verifying_key().to_bytes());
        let signed = hex::encode(key.sign(message("game", "1.0.0", "abc").as_bytes()).to_bytes());
        assert!(check("game", "1.0.0", "abc", &public, &signed).is_ok());
        assert!(check("game", "1.0.1", "abc", &public, &signed).is_err());
        assert!(check("game", "1.0.0", "abd", &public, &signed).is_err());
        assert!(check("other", "1.0.0", "abc", &public, &signed).is_err());
        assert!(check("game", "1.0.0", "abc", &hex::encode([9; 32]), &signed).is_err());
    }

    #[test]
    fn a_signature_made_by_safaris_webcrypto_checks_out() {
        // Made in WebKit (the dashboard's signing) over message("game", "1.0.0", "abc").
        let key = "f546c60b41859557c9bfed8db78e894fa6be0e64764227e10c5f81a6bf94e2a2";
        let signature = "9899d379a19bdfa44bb934f720346298c546bd6eaac1b0ae9517dd37d09df30e660139a79a5d719169dafe7209d9782e71ccb720ac0dabc5e08888b65ca70e06";
        assert!(check("game", "1.0.0", "abc", key, signature).is_ok());
        assert!(check("game", "1.0.0", "abd", key, signature).is_err());
    }
}
