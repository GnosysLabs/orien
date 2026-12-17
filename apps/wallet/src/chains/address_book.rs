//! Only native wallet derivation writes this cache. Authenticate the public
//! addresses independently of the profile so a copied record cannot redirect
//! Receive. The installation key has no wallet or payment privileges.
use super::{Addresses, Path, PathBuf, Zeroizing, fs, write_replacing};
use std::io::Read;

type Key = Zeroizing<[u8; 32]>;
const DOMAIN: &str = "network.orien.wallet.receive.v2";
// Live (the Mac hot-reload app, `--features live`) is signed again, ad hoc,
// on every Rust rebuild, so macOS no longer lets it read the Keychain key it
// saved, and it shares the installed wallet's profile folder. It keeps its
// own key file and its own records, so a rebuild keeps them and the installed
// wallet's records are never replaced by ones it can't check.
pub(super) const RECORDS: &str = if cfg!(feature = "live") {
    "receive-v2-live"
} else {
    "receive-v2"
};

fn profile(root: &Path) -> String {
    // iOS relocates the container on updates.
    #[cfg(target_os = "ios")]
    if let Some(home) = std::env::var_os("HOME")
        && let Ok(relative) = root.strip_prefix(home)
    {
        return format!("~/{}", relative.display());
    }
    root.to_string_lossy().into_owned()
}

fn location(root: &Path, owner: &str) -> PathBuf {
    root.join(RECORDS)
        .join(blake3::hash(owner.as_bytes()).to_hex().as_str())
}

fn fresh_key() -> Option<Key> {
    let mut key = Zeroizing::new([0; 32]);
    getrandom::fill(key.as_mut()).ok()?;
    Some(key)
}

#[cfg(all(
    not(test),
    not(feature = "live"),
    any(target_os = "ios", target_os = "macos")
))]
fn installation_key(root: &Path, create: bool) -> Option<Key> {
    use security_framework::passwords::{get_generic_password, set_generic_password};
    let id = blake3::hash(profile(root).as_bytes()).to_hex();
    // Never prompt for Keychain access during background balance refresh.
    match crate::keychain::offer_access(false, || get_generic_password(DOMAIN, &id)) {
        Ok(bytes) => Some(Zeroizing::new(
            Zeroizing::new(bytes).as_slice().try_into().ok()?,
        )),
        Err(e) if create && e.code() == -25300 => {
            let key = fresh_key()?;
            crate::keychain::offer_access(false, || {
                set_generic_password(DOMAIN, &id, key.as_ref())
            })
            .ok()?;
            Some(key)
        }
        _ => None,
    }
}

#[cfg(any(
    test,
    feature = "live",
    not(any(target_os = "ios", target_os = "macos"))
))]
fn installation_key(root: &Path, create: bool) -> Option<Key> {
    use std::io::Write;
    #[cfg(test)]
    let dir = root.join(".test-state");
    // Live's own app folder, outside the shared profile folder.
    #[cfg(all(not(test), feature = "live"))]
    let dir = PathBuf::from(std::env::var_os("HOME")?)
        .join("Library/Application Support/network.orien.wallet2.live")
        .join(DOMAIN);
    #[cfg(all(not(test), not(feature = "live"), target_os = "android"))]
    let dir = root.parent()?.join("no_backup").join(DOMAIN);
    #[cfg(all(not(test), not(feature = "live"), windows))]
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(DOMAIN);
    #[cfg(all(
        not(test),
        not(feature = "live"),
        not(any(windows, target_os = "android"))
    ))]
    let dir = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state")))?
        .join(DOMAIN);
    let path = dir.join(blake3::hash(profile(root).as_bytes()).to_hex().as_str());
    if create && !path.exists() {
        fs::create_dir_all(&dir).ok()?;
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let key = fresh_key()?;
        let mut file = options.open(&path).ok()?;
        file.write_all(key.as_ref()).ok()?;
        file.sync_all().ok()?;
        return Some(key);
    }
    let mut key = Zeroizing::new([0; 32]);
    let mut file = fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() != 32 {
        return None;
    }
    file.read_exact(key.as_mut()).ok()?;
    Some(key)
}

fn tag(key: &Key, root: &Path, owner: &str, addresses: &Addresses) -> Option<blake3::Hash> {
    let message = serde_json::to_vec(&(DOMAIN, profile(root), owner, addresses)).ok()?;
    Some(blake3::keyed_hash(key, &message))
}

pub(super) fn load(root: &Path, owner: &str) -> Option<Addresses> {
    let file = fs::File::open(location(root, owner)).ok()?;
    let (addresses, proof): (Addresses, String) = serde_json::from_reader(file.take(1024)).ok()?;
    let expected = tag(&installation_key(root, false)?, root, owner, &addresses)?;
    (blake3::Hash::from_hex(proof).ok()? == expected).then_some(addresses)
}

pub(super) fn save(root: &Path, owner: &str, addresses: &Addresses) -> Option<()> {
    let proof = tag(&installation_key(root, true)?, root, owner, addresses)?;
    let bytes = serde_json::to_vec(&(addresses, proof.to_hex().as_str())).ok()?;
    let file = location(root, owner);
    fs::create_dir_all(file.parent()?).ok()?;
    write_replacing(&file, &bytes, true).ok()
}

pub(super) fn remove(root: &Path, owner: &str) {
    let _ = fs::remove_file(location(root, owner));
}
