//! A separate opt-in for routine Mac signing. Neither the old payment
//! password nor the old sign-in password grants this broader permission.
use super::store;
use robius_authentication::{AndroidText, Context, Error, PolicyBuilder, Text, WindowsText};
use std::{path::Path, sync::mpsc, time::Duration};
use zeroize::Zeroizing;

type Result<T> = std::result::Result<T, String>;
const CANCELLED: &str = "Approval cancelled.";
const STALE: &str =
    "The saved wallet password is unavailable. Turn off Use Touch ID in Settings and try again.";

fn account(owner: &str, file: &Path) -> String {
    let path = blake3::hash(file.as_os_str().as_encoded_bytes());
    format!("Orien Wallet 2.0/TouchID/signing/{owner}/{path}")
}

fn old_sign_in(owner: &str, file: &Path) -> String {
    let path = blake3::hash(file.as_os_str().as_encoded_bytes());
    format!("Orien Wallet 2.0/WalletConnect/orien_signIn/{owner}/{path}")
}

pub(crate) fn enabled(owner: &str, file: &Path) -> crate::Result<bool> {
    store::present(&account(owner, file))
}

pub(crate) fn save(app: &tauri::AppHandle, owner: &str, file: &Path, password: &str) -> bool {
    !password.is_empty()
        && store::forget(&old_sign_in(owner, file))
        && super::forget(app, owner, file)
        && store::save(&account(owner, file), password)
}

pub(crate) fn forget(owner: &str, file: &Path) -> bool {
    store::forget(&account(owner, file)) && store::forget(&old_sign_in(owner, file))
}

// Ok(false) permits a typed wallet password, never a Keychain read.
// Cancelling, interrupting or timing out the prompt cancels the request.
fn outcome(answer: robius_authentication::Result<()>) -> Result<bool> {
    match answer {
        Ok(()) => Ok(true),
        Err(
            Error::Unavailable
            | Error::NotEnrolled
            | Error::BiometryDisconnected
            | Error::NotPaired,
        ) => Ok(false),
        Err(_) => Err(CANCELLED.into()),
    }
}

pub(crate) fn approve(reason: &str) -> Result<bool> {
    let text = Text {
        android: AndroidText {
            title: "ORIEN Wallet",
            subtitle: None,
            description: None,
        },
        apple: reason,
        windows: WindowsText::new("ORIEN Wallet", "Approve this request").ok_or(CANCELLED)?,
    };
    let policy = PolicyBuilder::new()
        .password(false)
        .companion(false)
        .build()
        .ok_or(CANCELLED)?;
    let (tx, rx) = mpsc::channel();
    if let Err(error) = Context::new(()).authenticate(text, &policy, move |answer| {
        let _ = tx.send(answer);
    }) {
        return outcome(Err(error));
    }
    outcome(
        rx.recv_timeout(Duration::from_secs(120))
            .map_err(|_| CANCELLED)?,
    )
}

fn approved_password(
    enrolled: bool,
    approve: impl FnOnce() -> Result<bool>,
    read: impl FnOnce() -> Result<Option<Zeroizing<String>>>,
) -> Result<Option<Zeroizing<String>>> {
    if enrolled && approve()? {
        return read()?
            .filter(|p| !p.is_empty())
            .map(Some)
            .ok_or_else(|| STALE.into());
    }
    Ok(None)
}

pub(crate) fn password(
    owner: &str,
    file: &Path,
    prompt: &str,
    check: impl Fn() -> Result<()>,
) -> Result<Option<Zeroizing<String>>> {
    approved_password(
        enabled(owner, file).map_err(|_| STALE)?,
        || approve(prompt),
        || {
            check()?;
            Ok(store::read(&account(owner, file)))
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_explicit_mac_setting_can_request_enrollment() {
        for (kind, accepted) in [
            ("orn_approval", false),
            ("wallet_connect_sign_in", false),
            ("touch_id_approval", true),
        ] {
            let request = serde_json::json!({"kind": kind, "enabled": true});
            assert_eq!(
                serde_json::from_value::<crate::wallets::Request>(request).is_ok(),
                accepted,
            );
        }
    }

    #[test]
    fn signing_credentials_are_separate_and_per_wallet() {
        let file = Path::new("one.wallet");
        let key = account("a", file);
        assert_ne!(key, super::super::account("a", file));
        assert_ne!(key, old_sign_in("a", file));
        assert_ne!(key, account("b", file));
        assert_ne!(key, account("a", Path::new("two.wallet")));
    }

    #[test]
    fn only_explicit_enrollment_and_fresh_touch_allow_a_read() {
        let denied = || panic!("must not read Keychain");
        assert!(
            approved_password(false, || panic!("must not prompt"), denied)
                .unwrap()
                .is_none()
        );
        for error in [Error::Unavailable, Error::NotEnrolled] {
            assert!(
                approved_password(true, || outcome(Err(error)), denied)
                    .unwrap()
                    .is_none()
            );
        }
        for error in [
            Error::UserFallback,
            Error::Exhausted,
            Error::Authentication,
            Error::UserCanceled,
            Error::SystemCanceled,
            Error::AppCanceled,
        ] {
            assert!(approved_password(true, || outcome(Err(error)), denied).is_err());
        }
        assert!(approved_password(true, || outcome(Ok(())), || Ok(None)).is_err());
        let saved = approved_password(
            true,
            || outcome(Ok(())),
            || Ok(Some(Zeroizing::new("sample".into()))),
        );
        assert!(saved.unwrap().is_some());
    }
}
