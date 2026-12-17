//! A routine action gets either a fresh Touch ID approval or one wallet
//! password prompt. An approved but stale credential fails this request.
use super::{CHANGED, Profile, Result, authenticate, payment_auth};
use crate::{biometric, device, wallets};
use orien_net::keys::Wallet;
use tauri::AppHandle;
use zeroize::Zeroizing;

type Secret = Zeroizing<String>;

pub(crate) struct Approved {
    pub wallet: Wallet,
    pub password: Option<Secret>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Purpose<'a> {
    Signing,
    // Manage Wallets can link a different row without switching the active wallet.
    ProfileLink { active: &'a str, reviewed: &'a str },
    Recovery,
}

impl Purpose<'_> {
    fn check(self, session: &crate::Session, generation: u64, owner: &str) -> crate::Result<()> {
        match self {
            Self::Signing => session.check_payment(generation, owner),
            Self::ProfileLink { active, reviewed } => {
                session.check_payment(generation, active)?;
                if owner != reviewed {
                    return Err("The wallet link request changed. Review it again.");
                }
                Ok(())
            }
            Self::Recovery => session.check(generation),
        }
    }
}

const CANCEL: &str = "Payment approval cancelled.";
const STALE: &str = "The saved password couldn’t unlock this wallet. Check Keychain or turn off Use Touch ID in Settings and try again.";

fn credential(
    saved: impl FnOnce() -> Result<Option<Secret>>,
    ask: impl FnOnce() -> Result<Secret>,
) -> Result<(Secret, bool)> {
    if let Some(secret) = saved()? {
        if secret.is_empty() {
            return Err(STALE.into());
        }
        return Ok((secret, true));
    }
    let password = ask()?;
    if password.is_empty() {
        return Err(CANCEL.into());
    }
    Ok((password, false))
}

pub(crate) fn open(
    app: &AppHandle,
    generation: u64,
    profile: &Profile,
    prompt: &str,
    purpose: Purpose<'_>,
) -> Result<Approved> {
    let owner = profile.address.to_string();
    let check = || -> Result<()> {
        purpose.check(&crate::session(app), generation, &owner)?;
        if super::current(app, generation, &owner)?.file != profile.file {
            return Err(CHANGED.into());
        }
        Ok(())
    };
    check()?;
    let encrypted = wallets::encrypted(&profile.file)?;
    let approve = || authenticate(prompt).map_err(|_| CANCEL.to_string());
    let (password, remembered) = if encrypted {
        let (secret, saved) = credential(
            || match purpose {
                Purpose::Signing | Purpose::ProfileLink { .. } => {
                    payment_auth::touch_id::password(&owner, &profile.file, prompt, check)
                }
                // Only legacy general-purpose entries can unlock recovery.
                Purpose::Recovery if biometric::enabled(&profile.file) => {
                    approve()?;
                    check()?;
                    let password = biometric::kept_password(&profile.file).ok_or(STALE)?;
                    Ok(Some(Zeroizing::new(password)))
                }
                Purpose::Recovery => Ok(None),
            },
            || {
                check()?;
                device::wallet_password(app, format!("Enter your wallet password to {prompt}."))
                    .map(Zeroizing::new)
                    .map_err(|_| CANCEL.into())
            },
        )?;
        (Some(secret), saved)
    } else {
        approve()?;
        (None, false)
    };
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
    if purpose == Purpose::Recovery && encrypted && !remembered {
        approve()?;
    }
    check()?;
    super::verify_addresses(profile, &wallet);
    Ok(Approved { wallet, password })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_link_checks_the_active_wallet_and_the_reviewed_row_separately() {
        let mut session = crate::Session {
            generation: 3,
            open: true,
            payment_owner: Some("main".into()),
            ..Default::default()
        };
        let link = Purpose::ProfileLink {
            active: "main",
            reviewed: "second",
        };
        assert!(link.check(&session, 3, "second").is_ok());
        assert!(link.check(&session, 3, "main").is_err());
        assert!(link.check(&session, 2, "second").is_err());
        assert!(Purpose::Signing.check(&session, 3, "second").is_err());
        session.payment_owner = Some("second".into());
        assert!(link.check(&session, 3, "second").is_err());
    }

    #[test]
    fn mac_approval_chooses_only_one_prompt() {
        let unexpected = || panic!("unexpected second prompt");
        let (typed, saved) =
            credential(|| Ok(None), || Ok(Zeroizing::new("typed".into()))).unwrap();
        assert_eq!(typed.as_str(), "typed");
        assert!(!saved);
        let secret = || Ok(Some(Zeroizing::new("saved".into())));
        let (value, saved) = credential(secret, unexpected).unwrap();
        assert_eq!(value.as_str(), "saved");
        assert!(saved);
        for error in [CANCEL, STALE] {
            assert!(credential(|| Err(error.into()), unexpected).is_err());
        }
        assert!(credential(|| Ok(Some(Zeroizing::new(String::new()))), unexpected).is_err());
        assert!(credential(|| Ok(None), || Ok(Zeroizing::new(String::new()))).is_err());
    }
}
