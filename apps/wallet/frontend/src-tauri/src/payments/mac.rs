//! Choose the approval before asking macOS. A successful device approval
//! never falls through to a password dialog, even if Keychain has changed.
use super::{CHANGED, Profile, Remember, Result, authenticate, check_session, payment_auth};
use crate::{biometric, device, wallets};
use orien_net::keys::Wallet;
use tauri::AppHandle;
use zeroize::Zeroizing;

pub(crate) struct Approved {
    pub wallet: Wallet,
    pub password: Option<Zeroizing<String>>,
    pub remember: Remember,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Purpose {
    Orn,
    Other,
    Recovery,
}

const CANCEL: &str = "Payment approval cancelled.";
const STALE: &str = "The saved password couldn’t unlock this wallet. Check Keychain or turn off Remember wallet password and try again.";

type Secret = Zeroizing<String>;

fn credential(
    encrypted: bool,
    remembered: bool,
    approve: impl FnOnce() -> Result<()>,
    read: impl FnOnce() -> Result<Option<Secret>>,
    ask: impl FnOnce() -> Result<(Secret, Remember)>,
) -> Result<(Option<Secret>, Remember)> {
    if encrypted && !remembered {
        let (password, remember) = ask()?;
        if password.is_empty() {
            return Err(CANCEL.into());
        }
        return Ok((Some(password), remember));
    }
    approve()?;
    let password = if encrypted {
        Some(read()?.filter(|s| !s.is_empty()).ok_or(STALE)?)
    } else {
        None
    };
    Ok((password, Remember::Never))
}

pub(crate) fn open(
    app: &AppHandle,
    generation: u64,
    profile: &Profile,
    prompt: &str,
    purpose: Purpose,
) -> Result<Approved> {
    let owner = profile.address.to_string();
    let orn = purpose == Purpose::Orn;
    let check = || -> Result<()> {
        check_session(app.clone(), generation)?;
        if super::current(app, generation, &owner)?.file != profile.file {
            return Err(CHANGED.into());
        }
        Ok(())
    };
    check()?;
    let encrypted = wallets::encrypted(&profile.file)?;
    // Inspect attributes only. ORN enrollment must never authorize another purpose.
    let remembered = encrypted
        && if orn {
            payment_auth::remembered(app, &owner, &profile.file).unwrap_or(false)
        } else {
            biometric::enabled(&profile.file)
        };
    let approve = || authenticate(prompt).map_err(|_| CANCEL.to_string());
    let (password, remember) = credential(
        encrypted,
        remembered,
        approve,
        || {
            check()?;
            super::password_sources(app, generation, profile, &owner, None, orn)
        },
        || {
            let detail = format!("Enter your wallet password to {prompt}.");
            let (value, choice) = if orn {
                device::payment_password(app, detail)
            } else {
                device::wallet_password(app, detail).map(|s| (s, Remember::Never))
            }
            .map_err(|_| CANCEL)?;
            Ok((Zeroizing::new(value), choice))
        },
    )?;
    check()?;
    let wallet =
        Wallet::open(&profile.file, password.as_deref().map(String::as_str)).map_err(|_| {
            if remembered {
                STALE
            } else {
                "Could not unlock this wallet. Check your password."
            }
        })?;
    if wallet.address() != profile.address || wallet.has_password() != encrypted {
        return Err(CHANGED.into());
    }
    // Recovery export retains its independent Mac confirmation. Collect
    // any necessary decryption password before that confirmation.
    if purpose == Purpose::Recovery && encrypted && !remembered {
        approve()?;
    }
    check()?;
    Ok(Approved {
        wallet,
        password,
        remember,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_approval_chooses_only_one_prompt() {
        let unexpected = || panic!("unexpected second prompt");
        let no_read = || panic!("unexpected Keychain read");
        let typed = || Ok((Zeroizing::new("typed".into()), Remember::Device));
        let (secret, remember) = credential(
            true,
            false,
            || panic!("unexpected Touch ID"),
            no_read,
            typed,
        )
        .unwrap();
        assert_eq!(secret.unwrap().as_str(), "typed");
        assert!(remember == Remember::Device);
        let saved = || Ok(Some(Zeroizing::new("saved".into())));
        let (secret, remember) = credential(true, true, || Ok(()), saved, unexpected).unwrap();
        assert_eq!(secret.unwrap().as_str(), "saved");
        assert!(remember == Remember::Never);
        assert!(credential(true, true, || Err(CANCEL.into()), no_read, unexpected).is_err());
        assert!(credential(true, true, || Ok(()), || Ok(None), unexpected).is_err());
        assert!(
            credential(
                true,
                true,
                || Ok(()),
                || Ok(Some(Zeroizing::new(String::new()))),
                unexpected
            )
            .is_err()
        );
        assert!(credential(false, false, || Err(CANCEL.into()), no_read, unexpected).is_err());
        assert!(
            credential(false, false, || Ok(()), no_read, unexpected)
                .unwrap()
                .0
                .is_none()
        );
    }
}
