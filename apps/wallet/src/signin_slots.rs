//! WalletConnect and the extension may ask the same wallet to sign in at
//! once. Serialize reservations across processes and keep a durable floor
//! independent of settings.json, which other preferences can overwrite.
use orien_net::store::write_replacing;
use std::{fs, io::ErrorKind, path::Path};

const FAILED: &str = "Could not safely reserve a one-time sign-in key.";

pub(crate) fn reserve(root: &Path, owner: &str) -> Result<(u32, u32), String> {
    if owner.len() != 64 || !owner.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(FAILED.into());
    }
    let guard = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join(".signin.lock"))
        .map_err(|_| FAILED)?;
    guard
        .try_lock()
        .map_err(|_| "Another sign-in is in progress.")?;

    let (slot, leaf) = crate::next_sign_in_key(root, owner)?;
    if slot >= orien_crypto::signin::SLOTS || leaf >= 1 << orien_crypto::signin::BOTTOM_HEIGHT {
        return Err(FAILED.into());
    }
    let path = root.join(format!(".signin-{owner}-{slot}"));
    match fs::read(&path) {
        Ok(bytes) => {
            let previous = u32::from_le_bytes(bytes.try_into().map_err(|_| FAILED)?);
            if leaf <= previous {
                return Err(FAILED.into());
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(_) => return Err(FAILED.into()),
    }
    write_replacing(&path, &leaf.to_le_bytes(), true).map_err(|_| FAILED)?;
    Ok((slot, leaf))
}
