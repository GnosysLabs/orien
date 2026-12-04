//! Lists Orien publishes for its apps, such as the exchanges Orien Wallet
//! offers, signed with the Orien release key so an app can trust them even
//! if the website serving them were taken over. A list is a file and a
//! `.sig` beside it: the hex of a key-tree signature over the list's name
//! and its exact bytes. Changing a list means signing it again; no app
//! release is needed.

use crate::keytree::{self, TreeSignature};
use crate::{Hash32, Tag, hash};

/// The public half of the Orien release key.
pub const RELEASE_ROOT: &str = "58f7ebd7712eeeca98f1a66d23046345b462f1a1f500443d362f5a94c116d25f";
/// The height of the release key's tree.
pub const RELEASE_HEIGHT: u8 = 10;

/// What a list's signature covers: its name (such as `exchanges`) and bytes.
pub fn message(name: &str, list: &[u8]) -> Hash32 {
    hash(Tag::SignedList, &[name.as_bytes(), b"\n", list])
}

/// Whether `signature` (the `.sig` file's text) is the Orien release key's
/// over the list `name` with exactly these bytes.
pub fn verify(name: &str, list: &[u8], signature: &str) -> bool {
    let Ok(root) = RELEASE_ROOT.parse::<Hash32>() else { return false };
    verify_with(&root, RELEASE_HEIGHT, name, list, signature)
}

/// As `verify`, for any key tree.
pub fn verify_with(root: &Hash32, height: u8, name: &str, list: &[u8], signature: &str) -> bool {
    let Ok(bytes) = hex::decode(signature.trim()) else { return false };
    let Ok(signature) = borsh::from_slice::<TreeSignature>(&bytes) else { return false };
    keytree::verify(root, height, &signature, message(name, list).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keytree::KeyTree;

    #[test]
    fn only_this_list_with_these_bytes_passes() {
        let tree = KeyTree::generate([7; 32], 2);
        let list = br#"{"exchanges":[]}"#;
        let signature = hex::encode(borsh::to_vec(&tree.sign_with_leaf(0, message("exchanges", list).as_bytes())).unwrap());
        assert!(verify_with(&tree.root(), 2, "exchanges", list, &signature));
        assert!(!verify_with(&tree.root(), 2, "exchanges", br#"{"exchanges":[1]}"#, &signature));
        assert!(!verify_with(&tree.root(), 2, "other", list, &signature));
        assert!(!verify("exchanges", list, &signature));
        assert!(!verify_with(&tree.root(), 2, "exchanges", list, "zz"));
    }

    #[test]
    fn the_release_root_parses() {
        assert!(RELEASE_ROOT.parse::<Hash32>().is_ok());
    }
}
