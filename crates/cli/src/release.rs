//! Signed releases, and `orien update`.
//!
//! Every release publishes SHA256SUMS, the checksum of each build, and
//! SHA256SUMS.sig, a signature over it made with the Orien release key: a
//! hash-based key tree, quantum-proof like every other signature in Orien.
//! The public half of that key is built into this program, so `orien update`
//! installs only builds the release key vouches for, even if the website that
//! serves them were taken over.

use anyhow::{Context, Result, anyhow, bail};
use orien_crypto::keytree::{self, KeyTree, TreeSignature};
use orien_crypto::{Hash32, Tag, hash};
use orien_net::keys::{OpenError, Sealed, random_seed, seal_bytes, unseal_bytes};
use orien_net::store::write_replacing;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The public half of the Orien release key. The live network checks
/// notices of upgrades against the same key (see `orien_ledger::versions`).
const RELEASE_ROOT: &str = orien_ledger::work::LIVE_RELEASE_ROOT;
const RELEASE_HEIGHT: u8 = orien_ledger::work::LIVE_RELEASE_HEIGHT;

/// Where releases are published.
const DOWNLOADS: &str = "https://orien.network/downloads";

/// The release key's secret, and how many of its one-time keys are used.
/// Once sealed, the seed is kept only inside `sealed`, opened with the
/// release key's password; the counter stays readable, so signing moves it
/// on without sealing again.
#[derive(Serialize, Deserialize)]
struct ReleaseKeyFile {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    seed: String,
    height: u8,
    /// The next one-time key to sign with. Never goes back.
    next: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sealed: Option<Sealed>,
}

/// What a sealed release key's seal is bound to.
const SEAL_BOUND: &[u8] = b"orien release key";

/// Where the release key's password is kept on the Mac that signs: a
/// Keychain item that `security` reads, asked for only after Touch ID.
const KEYCHAIN_SERVICE: &str = "network.orien.release";
const KEYCHAIN_ACCOUNT: &str = "release key";

fn read_key(path: &Path) -> Result<ReleaseKeyFile> {
    let text = fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("{} is not a release key", path.display()))
}

fn write_key(path: &Path, file: &ReleaseKeyFile) -> Result<()> {
    write_replacing(path, (serde_json::to_string_pretty(file)? + "\n").as_bytes(), true)?;
    Ok(())
}

/// The release key's seed, opening its seal if it has one.
fn seed_of(file: &ReleaseKeyFile) -> Result<[u8; 32]> {
    let Some(sealed) = &file.sealed else { return parse_seed(&file.seed) };
    let password = password()?;
    let plain = unseal_bytes(sealed, &password, SEAL_BOUND).map_err(|error| match error.downcast_ref::<OpenError>() {
        Some(OpenError::WrongPassword) => anyhow!("that is not the release key's password"),
        _ => error,
    })?;
    plain.try_into().map_err(|_| anyhow!("the release key's seal holds something damaged"))
}

/// The release key's password: $ORIEN_RELEASE_PASSWORD, else the Keychain
/// after Touch ID, else typed.
fn password() -> Result<String> {
    if let Ok(password) = std::env::var("ORIEN_RELEASE_PASSWORD")
        && !password.is_empty()
    {
        return Ok(password);
    }
    #[cfg(target_os = "macos")]
    if keychain_has() {
        crate::touchid::confirm("sign an Orien release", "Sign an Orien release").map_err(|why| anyhow!("Touch ID: {why}"))?;
        let out = Command::new("/usr/bin/security")
            .args(["find-generic-password", "-s", KEYCHAIN_SERVICE, "-a", KEYCHAIN_ACCOUNT, "-w"])
            .output()?;
        if !out.status.success() {
            bail!("could not read the release key's password from the Keychain");
        }
        let password = String::from_utf8(out.stdout).map_err(|_| anyhow!("the Keychain holds something damaged"))?;
        return Ok(password.trim_end_matches('\n').to_string());
    }
    Ok(rpassword::prompt_password("release key password: ")?)
}

#[cfg(target_os = "macos")]
fn keychain_has() -> bool {
    Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", KEYCHAIN_SERVICE, "-a", KEYCHAIN_ACCOUNT])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Keeps the release key's password in the Mac's Keychain, read from
/// standard input, never from the command line.
pub fn remember_password() -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        use std::io::{Read, Write};
        let mut password = String::new();
        std::io::stdin().read_to_string(&mut password)?;
        let password = password.trim_end_matches(['\r', '\n']);
        if password.chars().count() < 16 {
            bail!("a release key password should be at least 16 characters");
        }
        // Given in hex to `security`'s own command reader, so no character
        // needs quoting and the password never shows in a process list.
        let line = format!(
            "add-generic-password -U -s \"{KEYCHAIN_SERVICE}\" -a \"{KEYCHAIN_ACCOUNT}\" -l \"Orien release key\" -X {}\n",
            hex::encode(password.as_bytes())
        );
        let mut child = Command::new("/usr/bin/security")
            .arg("-i")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()?;
        child.stdin.take().expect("piped").write_all(line.as_bytes())?;
        if !child.wait()?.success() || !keychain_has() {
            bail!("could not keep the password in the Keychain");
        }
        println!("kept the release key's password in the Keychain ({KEYCHAIN_SERVICE})");
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    bail!("the Keychain is on Macs only; set ORIEN_RELEASE_PASSWORD or type the password instead")
}

/// Seals a plain release key with its password (from the Keychain if kept
/// there), checking that it opens again to the very same key first.
pub fn seal(key_path: &Path) -> Result<()> {
    let mut file = read_key(key_path)?;
    if file.sealed.is_some() {
        bail!("{} is already sealed", key_path.display());
    }
    let seed = parse_seed(&file.seed)?;
    let root = KeyTree::generate(seed, file.height).root();
    let password = password()?;
    if password.chars().count() < 16 {
        bail!("a release key password should be at least 16 characters");
    }
    let sealed = seal_bytes(&seed, &password, SEAL_BOUND)?;
    let again: [u8; 32] = unseal_bytes(&sealed, &password, SEAL_BOUND)?.try_into().map_err(|_| anyhow!("seal check failed"))?;
    if KeyTree::generate(again, file.height).root() != root {
        bail!("seal check failed; the key was not changed");
    }
    file.seed = String::new();
    file.sealed = Some(sealed);
    write_key(key_path, &file)?;
    // Read back from disk, the way signing will.
    let back = read_key(key_path)?;
    let opened: Option<[u8; 32]> = back
        .sealed
        .as_ref()
        .and_then(|sealed| unseal_bytes(sealed, &password, SEAL_BOUND).ok())
        .and_then(|plain| plain.try_into().ok());
    if opened.map(|seed| KeyTree::generate(seed, back.height).root()) != Some(root) || back.next != file.next {
        bail!("{} does not read back as the same key", key_path.display());
    }
    println!("sealed {} (release key {}, next one-time key {})", key_path.display(), root.short(), file.next);
    Ok(())
}

/// What a release signature covers: the release's checksums.
fn message(sums: &[u8]) -> Hash32 {
    hash(Tag::Release, &[sums])
}

/// Makes a new release key at `path`. Prints only its public half.
pub fn keygen(path: &Path) -> Result<()> {
    if path.exists() {
        bail!("{} already exists; refusing to overwrite a key", path.display());
    }
    let file = ReleaseKeyFile { seed: hex::encode(random_seed()), height: RELEASE_HEIGHT, next: 0, sealed: None };
    let seed = parse_seed(&file.seed)?;
    let root = KeyTree::generate(seed, file.height).root();
    write_replacing(path, (serde_json::to_string_pretty(&file)? + "\n").as_bytes(), true)?;
    println!("created {} (keep it secret and backed up offline)", path.display());
    println!("public root {root}");
    println!("height      {}", file.height);
    Ok(())
}

/// Signs a release's SHA256SUMS with the release key, writing SHA256SUMS.sig
/// beside it. The key's counter moves on and is saved before the signature
/// exists, so no one-time key ever signs twice, even after a crash.
pub fn sign(key_path: &Path, sums_path: &Path) -> Result<()> {
    let mut file = read_key(key_path)?;
    let tree = KeyTree::generate(seed_of(&file)?, file.height);
    if file.next >= tree.capacity() {
        bail!("this release key has signed all {} releases it can", tree.capacity());
    }
    let leaf = file.next;
    file.next += 1;
    write_key(key_path, &file)?;

    let sums = fs::read(sums_path).with_context(|| format!("cannot read {}", sums_path.display()))?;
    let signature = tree.sign_with_leaf(leaf, message(&sums).as_bytes());
    let out = signature_path(sums_path);
    fs::write(&out, hex::encode(borsh::to_vec(&signature)?) + "\n")?;
    println!("signed {} with release key {} (one-time key {leaf})", sums_path.display(), tree.root().short());
    Ok(())
}

/// Signs a notice that from epoch `from` on, validators of `network` need
/// release `version` or later (see `orien_ledger::versions`), and prints
/// it as a line for `LIVE_NOTICES`. Like a release signature it uses one of
/// the release key's one-time keys, counted off before it is made.
pub fn notice(key_path: &Path, network: &Hash32, from: u64, version: &str) -> Result<()> {
    let version = orien_ledger::versions::Version::parse(version)
        .ok_or_else(|| anyhow!("'{version}' is not a version such as 1.12.0"))?;
    let mut file = read_key(key_path)?;
    let tree = KeyTree::generate(seed_of(&file)?, file.height);
    if file.next >= tree.capacity() {
        bail!("this release key has signed all {} things it can", tree.capacity());
    }
    let leaf = file.next;
    file.next += 1;
    write_key(key_path, &file)?;

    let notice = orien_ledger::versions::Notice::sign(&tree, leaf, network, from, version);
    let key = orien_ledger::versions::ReleaseKey { root: tree.root(), height: tree.height() };
    if !notice.holds(network, &key) {
        bail!("the notice does not check out against the key that signed it");
    }
    let signature = hex::encode(borsh::to_vec(&notice.signature)?);
    println!("signed: from epoch {from}, validators need {version} or later (release key {}, one-time key {leaf})", tree.root().short());
    println!("for LIVE_NOTICES in crates/ledger/src/work.rs:");
    println!("    ({from}, \"{version}\", \"{signature}\"),");
    println!("on a test network, for orien node --rehearse-notice:");
    println!("    {from}:{version}:{signature}");
    Ok(())
}

fn signature_path(sums_path: &Path) -> PathBuf {
    let mut name = sums_path.as_os_str().to_owned();
    name.push(".sig");
    PathBuf::from(name)
}

fn parse_seed(text: &str) -> Result<[u8; 32]> {
    hex::decode(text.trim())
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| anyhow!("the key file's seed is not 64 hexadecimal characters"))
}

/// Whether `signature` is the release key's over `sums`.
pub fn verify(sums: &[u8], signature: &str, root: &Hash32) -> bool {
    let Ok(bytes) = hex::decode(signature.trim()) else { return false };
    let Ok(signature) = borsh::from_slice::<TreeSignature>(&bytes) else { return false };
    keytree::verify(root, RELEASE_HEIGHT, &signature, message(sums).as_bytes())
}

/// This computer's build name, as the release files name it.
fn platform() -> Result<&'static str> {
    Ok(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "macos-arm64",
        ("macos", "x86_64") => "macos-x86_64",
        ("linux", "x86_64") => "linux-x86_64",
        ("linux", "aarch64") => "linux-arm64",
        ("windows", "x86_64") => "windows-x86_64",
        (os, arch) => bail!("there is no orien build for {os} on {arch}"),
    })
}

/// A version number as three numbers, for comparing.
pub fn version(text: &str) -> Option<(u64, u64, u64)> {
    let mut parts = text.trim().trim_start_matches('v').split('.').map(|part| part.parse().ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

/// Fetches a URL with the system's curl, which Mac, Linux and Windows 10 or
/// later all have.
fn fetch(url: &str, out: &Path) -> Result<()> {
    let status = Command::new("curl")
        .args(["-fsSL", "--retry", "2", "-o"])
        .arg(out)
        .arg(url)
        .status()
        .context("cannot run curl, which orien update needs")?;
    if !status.success() {
        bail!("could not download {url}");
    }
    Ok(())
}

/// Replaces this program with the newest signed release, if there is one.
pub fn update() -> Result<()> {
    let (base, root) = source()?;
    let current = env!("CARGO_PKG_VERSION");
    let work = std::env::temp_dir().join(format!("orien-update-{}", std::process::id()));
    fs::create_dir_all(&work)?;
    let outcome = update_in(&base, &root, current, &work);
    let _ = fs::remove_dir_all(&work);
    outcome
}

fn update_in(base: &str, root: &Hash32, current: &str, work: &Path) -> Result<()> {
    let Some((latest, program)) = newer_release(base, root, current, work)? else {
        println!("orien {current} is the newest version");
        return Ok(());
    };
    let me = std::env::current_exe()?;
    install(&program, &me)?;
    println!("updated orien from {current} to {latest}");
    Ok(())
}

/// The newest release, if it is newer than `current`: its version, and its
/// program for this computer, unpacked into `work`. Only a release whose
/// checksums carry the release key's signature, and whose program matches
/// its checksum and says it is that version, comes back.
pub fn newer_release(base: &str, root: &Hash32, current: &str, work: &Path) -> Result<Option<(String, PathBuf)>> {
    fetch(&format!("{base}/latest"), &work.join("latest"))?;
    let latest = fs::read_to_string(work.join("latest"))?.trim().to_string();
    match (version(&latest), version(current)) {
        (Some(new), Some(have)) if new > have => {}
        (Some(_), Some(_)) => return Ok(None),
        _ => bail!("cannot read the version numbers {latest:?} and {current:?}"),
    }

    // The checksums must carry the release key's signature before anything
    // they list is trusted.
    fetch(&format!("{base}/SHA256SUMS"), &work.join("SHA256SUMS"))?;
    fetch(&format!("{base}/SHA256SUMS.sig"), &work.join("SHA256SUMS.sig"))?;
    let sums = fs::read(work.join("SHA256SUMS"))?;
    let signature = fs::read_to_string(work.join("SHA256SUMS.sig"))?;
    if !verify(&sums, &signature, root) {
        bail!("the release is not signed with the Orien release key; nothing was changed");
    }

    let platform = platform()?;
    let windows = platform.starts_with("windows");
    let archive = format!("orien-{latest}-{platform}.{}", if windows { "zip" } else { "tar.gz" });
    let expected = String::from_utf8_lossy(&sums)
        .lines()
        .find_map(|line| line.strip_suffix(&format!("  {archive}")).map(str::to_string))
        .ok_or_else(|| anyhow!("the signed checksums list no {archive}"))?;
    fetch(&format!("{base}/{archive}"), &work.join(&archive))?;
    let actual = hex::encode(Sha256::digest(fs::read(work.join(&archive))?));
    if actual != expected.trim() {
        bail!("{archive} does not match its signed checksum; nothing was changed");
    }

    let status = Command::new("tar").arg("-xf").arg(work.join(&archive)).arg("-C").arg(work).status()?;
    if !status.success() {
        bail!("could not unpack {archive}");
    }
    let program = work.join(if windows { "orien.exe" } else { "orien" });
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755))?;
    }
    // It must run on this computer, and be the version it claims.
    if installed_version(&program).as_deref() != Some(latest.as_str()) {
        bail!("orien {latest} does not run on this computer; nothing was changed");
    }
    Ok(Some((latest, program)))
}

/// The version a program file says it is, if it runs.
pub fn installed_version(program: &Path) -> Option<String> {
    let output = Command::new(program).arg("--version").output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    text.trim().strip_prefix("orien ").map(|v| v.trim().to_string())
}

/// Puts `program` in place of the program at `me`, in one step: whoever
/// starts `me` next starts the new one. Something running from it keeps
/// running the old one until it starts again.
pub fn install(program: &Path, me: &Path) -> Result<()> {
    // A name of its own, so two installs at once cannot mix their files.
    let new = me.with_extension(format!("new-{}", std::process::id()));
    fs::copy(program, &new).with_context(|| format!("cannot write beside {}", me.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&new, fs::Permissions::from_mode(0o755))?;
    }
    if cfg!(windows) {
        // A running program cannot be overwritten on Windows, but it can be
        // moved aside.
        let old = me.with_extension("old.exe");
        let _ = fs::remove_file(&old);
        fs::rename(me, &old)?;
    }
    fs::rename(&new, me)?;
    Ok(())
}

/// Where releases come from, and the key they must be signed with.
pub fn source() -> Result<(String, Hash32)> {
    let base = std::env::var("ORIEN_DOWNLOADS").unwrap_or_else(|_| DOWNLOADS.to_string());
    // A test build may trust another key, to try updates without the real one.
    #[cfg(debug_assertions)]
    let root_text = std::env::var("ORIEN_RELEASE_ROOT").unwrap_or_else(|_| RELEASE_ROOT.to_string());
    #[cfg(not(debug_assertions))]
    let root_text = RELEASE_ROOT.to_string();
    let root = root_text.parse().map_err(|_| anyhow!("this build has no release key"))?;
    Ok((base, root))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A release folder as deploy/release.sh makes one, with a program for
    /// this computer that says it is `version`, signed with `tree`.
    #[cfg(unix)]
    fn release_folder(dir: &Path, version: &str, says: &str, tree: &KeyTree) {
        use std::os::unix::fs::PermissionsExt;
        let build = dir.join("build");
        fs::create_dir_all(&build).unwrap();
        fs::write(build.join("orien"), format!("#!/bin/sh\necho 'orien {says}'\n")).unwrap();
        fs::set_permissions(build.join("orien"), fs::Permissions::from_mode(0o755)).unwrap();
        let archive = format!("orien-{version}-{}.tar.gz", platform().unwrap());
        let status = Command::new("tar").arg("-czf").arg(dir.join(&archive)).arg("-C").arg(&build).arg("orien").status().unwrap();
        assert!(status.success());
        let sum = hex::encode(Sha256::digest(fs::read(dir.join(&archive)).unwrap()));
        let sums = format!("{sum}  {archive}\n");
        fs::write(dir.join("SHA256SUMS"), &sums).unwrap();
        let signature = hex::encode(borsh::to_vec(&tree.sign_with_leaf(0, message(sums.as_bytes()).as_bytes())).unwrap());
        fs::write(dir.join("SHA256SUMS.sig"), signature).unwrap();
        fs::write(dir.join("latest"), format!("{version}\n")).unwrap();
    }

    #[cfg(unix)]
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orien-release-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(unix)]
    #[test]
    fn a_newer_signed_release_is_found_checked_and_installed() {
        let tree = KeyTree::generate([7; 32], RELEASE_HEIGHT);
        let dir = folder("good");
        let (site, work) = (dir.join("site"), dir.join("work"));
        fs::create_dir_all(&site).unwrap();
        fs::create_dir_all(&work).unwrap();
        release_folder(&site, "9.9.9", "9.9.9", &tree);
        let base = format!("file://{}", site.display());

        let (version, program) = newer_release(&base, &tree.root(), "1.3.1", &work).unwrap().unwrap();
        assert_eq!(version, "9.9.9");
        assert_eq!(installed_version(&program).as_deref(), Some("9.9.9"));
        assert!(newer_release(&base, &tree.root(), "9.9.9", &work).unwrap().is_none(), "nothing newer");

        // Installed in one step over the old program.
        let me = dir.join("orien");
        fs::write(&me, "old").unwrap();
        install(&program, &me).unwrap();
        assert_eq!(installed_version(&me).as_deref(), Some("9.9.9"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_release_that_is_not_genuine_is_refused() {
        let tree = KeyTree::generate([7; 32], RELEASE_HEIGHT);
        let stranger = KeyTree::generate([8; 32], RELEASE_HEIGHT);
        let attempt = |name: &str, setup: &dyn Fn(&Path)| {
            let dir = folder(name);
            let (site, work) = (dir.join("site"), dir.join("work"));
            fs::create_dir_all(&site).unwrap();
            fs::create_dir_all(&work).unwrap();
            setup(&site);
            let outcome = newer_release(&format!("file://{}", site.display()), &tree.root(), "1.3.1", &work);
            fs::remove_dir_all(&dir).unwrap();
            outcome
        };
        // Signed with another key.
        assert!(attempt("stranger", &|site| release_folder(site, "9.9.9", "9.9.9", &stranger)).is_err());
        // A program swapped after signing.
        assert!(attempt("swapped", &|site| {
            release_folder(site, "9.9.9", "9.9.9", &tree);
            let archive = fs::read_dir(site).unwrap().map(|e| e.unwrap().path()).find(|p| p.to_string_lossy().ends_with(".tar.gz")).unwrap();
            fs::write(archive, b"something else").unwrap();
        })
        .is_err());
        // A program that is not the version it is published as.
        assert!(attempt("mislabelled", &|site| release_folder(site, "9.9.9", "1.0.0", &tree)).is_err());
    }

    /// A notice uses up a one-time key, like a release signature, so the
    /// same key never signs two different things.
    #[cfg(unix)]
    #[test]
    fn a_notice_uses_the_next_one_time_key_and_moves_the_counter_on() {
        let dir = folder("notice");
        let path = dir.join("release.key");
        let file = ReleaseKeyFile { seed: hex::encode([7u8; 32]), height: RELEASE_HEIGHT, next: 3, sealed: None };
        write_key(&path, &file).unwrap();
        let network = Hash32([5; 32]);
        notice(&path, &network, 900, "1.13.0").unwrap();
        assert_eq!(read_key(&path).unwrap().next, 4);
        assert!(notice(&path, &network, 900, "not a version").is_err());
        assert_eq!(read_key(&path).unwrap().next, 4, "nothing signed, nothing used");
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(version("1.10.0") > version("1.9.3"));
        assert!(version("v2.0.0") > version("1.99.99"));
        assert_eq!(version("1.0"), None);
    }

    #[test]
    fn only_the_release_keys_signature_over_these_checksums_counts() {
        let tree = KeyTree::generate([7; 32], RELEASE_HEIGHT);
        let sums = b"abc  orien-1.0.1-macos-arm64.tar.gz\n";
        let signature = hex::encode(borsh::to_vec(&tree.sign_with_leaf(0, message(sums).as_bytes())).unwrap());
        assert!(verify(sums, &signature, &tree.root()));
        // Other checksums, another key, or no signature at all: refused.
        assert!(!verify(b"abd  orien-1.0.1-macos-arm64.tar.gz\n", &signature, &tree.root()));
        assert!(!verify(sums, &signature, &KeyTree::generate([8; 32], RELEASE_HEIGHT).root()));
        assert!(!verify(sums, "not a signature", &tree.root()));
    }
}
