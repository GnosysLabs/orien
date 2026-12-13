//! Device-local enrollment for ORN payments. The webview never supplies or
//! receives this secret. A saved password is not authorization to sign.
use std::path::Path;
use zeroize::Zeroizing;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Remember {
    Never,
    #[cfg(windows)]
    Session,
    Device,
}

// Separate from 1.x's general-purpose biometric entry. Saving an ORN
// password must not opt the wallet into device pairing or other operations.
fn account(owner: &str, file: &Path) -> String {
    let path = blake3::hash(file.as_os_str().as_encoded_bytes());
    format!("Orien Wallet 2.0/ORN/{owner}/{path}")
}

pub(crate) fn after_approval(owner: &str, file: &Path) -> Option<Zeroizing<String>> {
    store::read(&account(owner, file))
}

pub(crate) fn save(owner: &str, file: &Path, password: &str) -> bool {
    !password.is_empty() && store::save(&account(owner, file), password)
}

pub(crate) fn disable(owner: &str, file: &Path) -> bool {
    // Do not remove an enrollment used for other actions or by Wallet 1.x.
    // An empty value shadows it for ORN only, never a usable password.
    #[cfg(target_os = "macos")]
    if crate::biometric::enabled(file) {
        return store::save(&account(owner, file), "");
    }
    forget(owner, file)
}

pub(crate) fn forget(owner: &str, file: &Path) -> bool {
    store::forget(&account(owner, file))
}

#[cfg(target_os = "macos")]
mod store {
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };
    use zeroize::Zeroizing;

    const SERVICE: &str = "network.orien.wallet2.orn";

    pub(super) fn read(account: &str) -> Option<Zeroizing<String>> {
        let bytes = Zeroizing::new(get_generic_password(SERVICE, account).ok()?);
        Some(Zeroizing::new(std::str::from_utf8(&bytes).ok()?.to_owned()))
    }

    pub(super) fn save(account: &str, password: &str) -> bool {
        set_generic_password(SERVICE, account, password.as_bytes()).is_ok()
    }

    pub(super) fn forget(account: &str) -> bool {
        match delete_generic_password(SERVICE, account) {
            Ok(()) => true,
            Err(e) => e.code() == -25300, // errSecItemNotFound
        }
    }
}

#[cfg(windows)]
mod store {
    use std::{ptr, slice};
    use windows_sys::Win32::{
        Foundation::{ERROR_NOT_FOUND, GetLastError},
        Security::Credentials::{
            CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
            CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW,
        },
    };
    use zeroize::{Zeroize, Zeroizing};

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain([0]).collect()
    }

    pub(super) fn read(account: &str) -> Option<Zeroizing<String>> {
        let mut entry: *mut CREDENTIALW = ptr::null_mut();
        // SAFETY: CredReadW returns one allocation, including the blob.
        // Copy only the stated byte count, wipe it and free that allocation.
        unsafe {
            if CredReadW(wide(account).as_ptr(), CRED_TYPE_GENERIC, 0, &mut entry) == 0
                || entry.is_null()
            {
                return None;
            }
            let ptr = (*entry).CredentialBlob;
            let len = (*entry).CredentialBlobSize;
            let result = if !ptr.is_null() && (1..=CRED_MAX_CREDENTIAL_BLOB_SIZE).contains(&len) {
                let bytes = slice::from_raw_parts_mut(ptr, len as usize);
                let secret = std::str::from_utf8(bytes)
                    .ok()
                    .map(|s| Zeroizing::new(s.to_owned()));
                bytes.zeroize();
                secret
            } else {
                None
            };
            CredFree(entry.cast());
            result
        }
    }

    pub(super) fn save(account: &str, password: &str) -> bool {
        if password.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
            return false;
        }
        let mut target = wide(account);
        let mut user = wide("Orien Wallet");
        let mut blob = Zeroizing::new(password.as_bytes().to_vec());
        // A generic credential for the current Windows user on this PC.
        // Do not roam a wallet password to other computers.
        let entry = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            UserName: user.as_mut_ptr(),
            CredentialBlob: blob.as_mut_ptr(),
            CredentialBlobSize: blob.len() as u32,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // SAFETY: all pointers remain valid throughout this synchronous call.
        unsafe { CredWriteW(&entry, 0) != 0 }
    }

    pub(super) fn forget(account: &str) -> bool {
        // SAFETY: the target is a NUL-terminated string valid for the call.
        unsafe {
            CredDeleteW(wide(account).as_ptr(), CRED_TYPE_GENERIC, 0) != 0
                || GetLastError() == ERROR_NOT_FOUND
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod store {
    pub(super) fn read(_: &str) -> Option<zeroize::Zeroizing<String>> {
        None
    }
    pub(super) fn save(_: &str, _: &str) -> bool {
        false
    }
    pub(super) fn forget(_: &str) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payment_credentials_are_scoped_to_both_wallet_and_file() {
        let key = account("a", Path::new("wallets/one.wallet"));
        assert_eq!(key, account("a", Path::new("wallets/one.wallet")));
        assert_ne!(key, account("b", Path::new("wallets/one.wallet")));
        assert_ne!(key, account("a", Path::new("wallets/two.wallet")));
        assert!(!key.contains("one.wallet"));
    }
}
