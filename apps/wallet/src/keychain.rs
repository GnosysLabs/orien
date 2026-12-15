//! Coordinate the file-based Keychain's process-wide UI setting on macOS.

#[cfg(all(not(test), target_os = "macos"))]
use security_framework::base::Result;
#[cfg(all(not(test), target_os = "macos"))]
use security_framework::os::macos::keychain::SecKeychain;
#[cfg(target_os = "macos")]
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

#[cfg(target_os = "macos")]
static QUIET_OFFER_ACCESS: AtomicBool = AtomicBool::new(false);
#[cfg(target_os = "macos")]
static KEYCHAIN: Mutex<()> = Mutex::new(());

/// Enable before starting workers, including when Live falls back to embedded assets.
#[cfg(target_os = "macos")]
#[allow(dead_code)]
pub fn quiet_offer_access() {
    QUIET_OFFER_ACCESS.store(true, Ordering::Relaxed);
}

#[cfg(target_os = "macos")]
fn offer_access_is_quiet() -> bool {
    QUIET_OFFER_ACCESS.load(Ordering::Relaxed)
}

pub fn with_interaction<T>(work: impl FnOnce() -> T) -> T {
    #[cfg(target_os = "macos")]
    let _keychain =
        offer_access_is_quiet().then(|| KEYCHAIN.lock().unwrap_or_else(|e| e.into_inner()));
    work()
}

#[cfg(not(test))]
pub fn offer_access<T>(
    interactive: bool,
    work: impl FnOnce() -> security_framework::base::Result<T>,
) -> security_framework::base::Result<T> {
    #[cfg(target_os = "macos")]
    if !interactive && offer_access_is_quiet() {
        let _keychain = KEYCHAIN.lock().unwrap_or_else(|e| e.into_inner());
        return without_interaction(work);
    }
    let _ = interactive;
    with_interaction(work)
}

#[cfg(all(not(test), target_os = "macos"))]
fn without_interaction<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    // The offer items are in the file-based Keychain. Suppress its ACL
    // dialogs for this operation and restore the prior setting on return.
    let _ui = if SecKeychain::user_interaction_allowed()? {
        Some(SecKeychain::disable_user_interaction()?)
    } else {
        None
    };
    work()
}

pub mod passwords {
    use security_framework::{base::Result, passwords};

    pub fn get_generic_password(service: &str, account: &str) -> Result<Vec<u8>> {
        super::with_interaction(|| passwords::get_generic_password(service, account))
    }

    pub fn set_generic_password(service: &str, account: &str, password: &[u8]) -> Result<()> {
        super::with_interaction(|| passwords::set_generic_password(service, account, password))
    }

    pub fn delete_generic_password(service: &str, account: &str) -> Result<()> {
        super::with_interaction(|| passwords::delete_generic_password(service, account))
    }
}
