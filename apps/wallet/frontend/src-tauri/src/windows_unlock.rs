//! A single opt-in ORN unlock, scoped to this app session and wallet.
//! Only opened after Windows approves a specific, validated payment.
use std::path::{Path, PathBuf};
use windows_sys::Win32::Security::Cryptography::{
    CRYPTPROTECTMEMORY_BLOCK_SIZE, CRYPTPROTECTMEMORY_SAME_PROCESS, CryptProtectMemory,
    CryptUnprotectMemory,
};
use zeroize::Zeroizing;

#[derive(Default)]
pub struct Unlock {
    owner: String,
    saved: Option<(PathBuf, Zeroizing<Vec<u8>>)>,
}

impl Unlock {
    pub fn select(&mut self, owner: String) {
        if self.owner != owner {
            self.saved = None;
            self.owner = owner;
        }
    }

    pub fn clear(&mut self) {
        self.saved = None;
    }

    // Nothing chooses an in-memory unlock since the in-app prompt (one
    // "Remember" choice). Kept for the tests and the clearing paths.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn keep(&mut self, owner: &str, file: &Path, password: &str) -> bool {
        if self.owner != owner || password.is_empty() {
            return false;
        }
        let block = CRYPTPROTECTMEMORY_BLOCK_SIZE as usize;
        let size = password.len().next_multiple_of(block);
        let Ok(len) = u32::try_from(size) else {
            return false;
        };
        let mut bytes = Zeroizing::new(vec![0; size]);
        bytes[..password.len()].copy_from_slice(password.as_bytes());
        // SAFETY: len is the allocated block-aligned length. The dialog is
        // a Win32 edit control, so the password contains no NUL padding.
        if unsafe {
            CryptProtectMemory(
                bytes.as_mut_ptr().cast(),
                len,
                CRYPTPROTECTMEMORY_SAME_PROCESS,
            )
        } == 0
        {
            return false;
        }
        self.saved = Some((file.to_owned(), bytes));
        true
    }

    pub fn remembers(&self, owner: &str, file: &Path) -> bool {
        self.owner == owner && self.saved.as_ref().is_some_and(|(path, _)| path == file)
    }

    pub fn password(&self, owner: &str, file: &Path) -> Option<Zeroizing<String>> {
        let (path, protected) = self.saved.as_ref()?;
        if self.owner != owner || path != file {
            return None;
        }
        let mut bytes = protected.clone();
        // SAFETY: exact copy of a buffer successfully protected above.
        if unsafe {
            CryptUnprotectMemory(
                bytes.as_mut_ptr().cast(),
                bytes.len() as u32,
                CRYPTPROTECTMEMORY_SAME_PROCESS,
            )
        } == 0
        {
            return None;
        }
        let password = std::str::from_utf8(&bytes).ok()?.trim_end_matches('\0');
        Some(Zeroizing::new(password.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_unlock_is_bound_to_one_wallet() {
        let mut unlock = Unlock::default();
        let file = Path::new("a.wallet");
        unlock.select("a".into());
        assert!(unlock.keep("a", file, "a test with spaces 🪙"));
        assert!(unlock.remembers("a", file));
        assert!(!unlock.remembers("b", file));
        assert!(!unlock.remembers("a", Path::new("b.wallet")));
        assert!(unlock.password("b", file).is_none());
        assert!(unlock.password("a", Path::new("b.wallet")).is_none());
        assert_eq!(
            unlock.password("a", file).unwrap().as_str(),
            "a test with spaces 🪙"
        );
        unlock.select("b".into());
        assert!(!unlock.keep("a", file, "late result"));
        unlock.select("a".into());
        assert!(!unlock.remembers("a", file));
        assert!(unlock.password("a", file).is_none());
    }
}
