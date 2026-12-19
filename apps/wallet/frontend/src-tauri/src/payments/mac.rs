//! A routine action gets either a fresh Touch ID approval or one wallet
//! password prompt. An approved but stale credential fails this request.
use super::{CHANGED, Profile, Result, authenticate, payment_auth};
use crate::{biometric, device, wallets};
use orien_net::keys::{OpenError, Wallet};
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
const LEGACY_UNREADABLE: &str =
    "Couldn’t read this wallet’s Touch ID key from Keychain. Try again and allow access if your Mac asks.";
const LEGACY_STALE: &str = "This wallet’s Touch ID key from Wallet 1.x no longer opens it.";
const WRONG: &str = "Could not unlock this wallet. Check your password.";
const UNREADABLE: &str = "Could not open the selected wallet.";

/// Where the password that opens the wallet came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    /// Typed by the person just now.
    Typed,
    /// The separate 2.0 Touch ID enrollment for routine signing.
    Saved,
    /// Wallet 1.x's Touch ID key. On a Mac, 1.x never let anyone choose a
    /// password: it sealed every new, restored or unprotected wallet with a
    /// long random one kept only in Keychain behind Touch ID. Nobody has
    /// ever seen or typed it, so asking for a typed password there can
    /// never succeed.
    Legacy,
}

impl Source {
    /// What to say when this password doesn't open the wallet file.
    fn failure(self, error: &anyhow::Error) -> &'static str {
        match self {
            Self::Saved => STALE,
            Self::Legacy => LEGACY_STALE,
            Self::Typed => match error.downcast_ref::<OpenError>() {
                Some(OpenError::WrongPassword) => WRONG,
                // A missing, unreadable or damaged file is not a typing
                // mistake: never tell the person to check their password.
                _ => UNREADABLE,
            },
        }
    }
}

fn credential(
    saved: impl FnOnce() -> Result<Option<(Secret, Source)>>,
    ask: impl FnOnce() -> Result<Secret>,
) -> Result<(Secret, Source)> {
    if let Some((secret, source)) = saved()? {
        if secret.is_empty() {
            return Err(match source {
                Source::Legacy => LEGACY_UNREADABLE,
                _ => STALE,
            }
            .into());
        }
        return Ok((secret, source));
    }
    let password = ask()?;
    if password.is_empty() {
        return Err(CANCEL.into());
    }
    Ok((password, Source::Typed))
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
    // 1.x's Touch ID key, after a fresh Touch ID or Mac password check, as
    // 1.x itself used it for payments and as recovery already does here.
    let legacy = || -> Result<Option<(Secret, Source)>> {
        approve()?;
        check()?;
        let password = biometric::kept_password(&profile.file).ok_or(LEGACY_UNREADABLE)?;
        Ok(Some((Zeroizing::new(password), Source::Legacy)))
    };
    let (password, source) = if encrypted {
        let (secret, source) = credential(
            || match purpose {
                Purpose::Signing | Purpose::ProfileLink { .. } => {
                    match payment_auth::touch_id::password(&owner, &profile.file, prompt, check)? {
                        Some(saved) => Ok(Some((saved, Source::Saved))),
                        // No 2.0 enrollment: a wallet 1.x locked with Touch ID
                        // has no password anyone could type.
                        None if biometric::enabled(&profile.file) => legacy(),
                        None => Ok(None),
                    }
                }
                Purpose::Recovery if biometric::enabled(&profile.file) => legacy(),
                Purpose::Recovery => Ok(None),
            },
            || {
                check()?;
                device::wallet_password(app, format!("Enter your wallet password to {prompt}."))
                    .map(Zeroizing::new)
                    .map_err(|_| CANCEL.into())
            },
        )?;
        (Some(secret), source)
    } else {
        approve()?;
        (None, Source::Typed)
    };
    check()?;
    let wallet = Wallet::open(&profile.file, password.as_deref().map(String::as_str))
        .map_err(|error| source.failure(&error))?;
    if wallet.address() != profile.address || wallet.has_password() != encrypted {
        return Err(CHANGED.into());
    }
    if purpose == Purpose::Recovery && encrypted && source == Source::Typed {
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
        let (typed, source) =
            credential(|| Ok(None), || Ok(Zeroizing::new("typed".into()))).unwrap();
        assert_eq!(typed.as_str(), "typed");
        assert_eq!(source, Source::Typed);
        for kept in [Source::Saved, Source::Legacy] {
            let secret = || Ok(Some((Zeroizing::new("kept".into()), kept)));
            let (value, source) = credential(secret, unexpected).unwrap();
            assert_eq!(value.as_str(), "kept");
            assert_eq!(source, kept);
        }
        for error in [CANCEL, STALE, LEGACY_UNREADABLE] {
            assert!(credential(|| Err(error.into()), unexpected).is_err());
        }
        assert_eq!(
            credential(|| Ok(Some((Zeroizing::new(String::new()), Source::Saved))), unexpected).err().as_deref(),
            Some(STALE)
        );
        assert_eq!(
            credential(|| Ok(Some((Zeroizing::new(String::new()), Source::Legacy))), unexpected).err().as_deref(),
            Some(LEGACY_UNREADABLE)
        );
        assert!(credential(|| Ok(None), || Ok(Zeroizing::new(String::new()))).is_err());
    }

    #[test]
    fn only_a_wrong_typed_password_is_called_a_wrong_password() {
        let wrong = anyhow::Error::from(OpenError::WrongPassword);
        let missing = anyhow::anyhow!("cannot read wallet /nowhere");
        assert_eq!(Source::Typed.failure(&wrong), WRONG);
        assert_eq!(Source::Typed.failure(&missing), UNREADABLE);
        assert_eq!(Source::Saved.failure(&wrong), STALE);
        assert_eq!(Source::Legacy.failure(&wrong), LEGACY_STALE);
    }

    #[test]
    fn a_wallet_sealed_by_1x_touch_id_opens_with_its_kept_password() {
        // 1.x on a Mac: a new wallet sealed with a random password kept only
        // in Keychain. The person's own password can never open it; the
        // kept one does, which is what the Touch ID path now uses.
        let dir = std::env::temp_dir().join(format!("orien-mac-legacy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("wallet");
        let kept: String = orien_net::keys::random_seed().iter().map(|b| format!("{b:02x}")).collect();
        let mut wallet = Wallet::create(&file).unwrap();
        wallet.set_password(Some(&kept)).unwrap();
        let typed = Wallet::open(&file, Some("the password I know"))
            .err()
            .expect("a typed password must not open it");
        assert_eq!(Source::Typed.failure(&typed), WRONG);
        assert_eq!(Wallet::open(&file, Some(&kept)).unwrap().address(), wallet.address());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
