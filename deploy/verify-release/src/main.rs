//! Checks that a release's SHA256SUMS carries the Orien release key's
//! signature, in SHA256SUMS.sig beside it. The same check as `orien update`
//! makes (crates/cli/src/release.rs), against the same key.
//!
//!   verify-release path/to/SHA256SUMS

use orien_crypto::keytree::{self, TreeSignature};
use orien_crypto::{Tag, hash};
use orien_ledger::versions::ReleaseKey;
use std::process::ExitCode;

/// Whether `signature`, as SHA256SUMS.sig holds it, is `key`'s over `sums`.
fn signed(sums: &[u8], signature: &str, key: &ReleaseKey) -> bool {
    let Ok(bytes) = hex::decode(signature.trim()) else { return false };
    let Ok(signature) = borsh::from_slice::<TreeSignature>(&bytes) else { return false };
    keytree::verify(&key.root, key.height, &signature, hash(Tag::Release, &[sums]).as_bytes())
}

fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: verify-release SHA256SUMS");
        return ExitCode::from(2);
    };
    let read = |path: &str| std::fs::read(path).map_err(|error| eprintln!("cannot read {path}: {error}"));
    let (Ok(sums), Ok(signature)) = (read(&path), read(&format!("{path}.sig"))) else { return ExitCode::from(2) };
    if signed(&sums, &String::from_utf8_lossy(&signature), &orien_ledger::work::live_release_key()) {
        ExitCode::SUCCESS
    } else {
        eprintln!("{path} is not signed with the Orien release key");
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orien_crypto::keytree::KeyTree;

    #[test]
    fn only_the_keys_own_signature_over_these_checksums_passes() {
        let tree = KeyTree::generate([7; 32], 4);
        let key = ReleaseKey { root: tree.root(), height: tree.height() };
        let signature = tree.sign_with_leaf(3, hash(Tag::Release, &[b"sums"]).as_bytes());
        let signature = hex::encode(borsh::to_vec(&signature).unwrap()) + "\n";
        assert!(signed(b"sums", &signature, &key));
        assert!(!signed(b"other sums", &signature, &key));
        assert!(!signed(b"sums", "", &key));
        let other = KeyTree::generate([8; 32], 4);
        assert!(!signed(b"sums", &signature, &ReleaseKey { root: other.root(), height: 4 }));
        assert!(!signed(b"sums", &signature, &orien_ledger::work::live_release_key()));
    }
}
