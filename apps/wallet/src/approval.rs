//! Approving a swap offer once, as it's posted. Touch ID or the wallet's
//! password then counts as consent to lock exactly that offer's ORN, for
//! that offer only, and to finish its swap: when someone takes it, the
//! wallet accepts within seconds, with nobody at the computer.
//!
//! What's kept is what unlocks the wallet: on Macs and iPhones in the
//! Keychain (only this app can read it), elsewhere in a file only this user
//! can read, as the app keeps its other keys. It's used only for
//! the approved offer's swap, and erased when that offer ends: sold,
//! withdrawn or gone from the board.

use orien_net::store::write_replacing;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// One approved offer, as listed (nothing secret on Macs and iPhones).
#[derive(Clone, Serialize, Deserialize)]
struct Approved {
    /// The ORN approved, in units: only an offer for exactly this many.
    orn: u64,
    wallet: PathBuf,
    /// Elsewhere than Macs and iPhones, the wallet's password itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    password: Option<String>,
    // A missing credential for a protected offer is different from a wallet
    // that had no password. Old entries have no marker.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    requires_password: bool,
}

#[cfg(all(not(test), any(target_os = "macos", target_os = "ios")))]
// Tests never reach the Keychain: approvals keep the password in the file.
// Test builds and Live keep their own items (scripts/mac.mjs).
const KEYCHAIN_SERVICE: &str = match option_env!("ORIEN_TEST_ID") {
    Some(id) => id,
    None => "network.orien.wallet.offer",
};

#[cfg(all(not(test), any(target_os = "macos", target_os = "ios")))]
fn keychain_get(key: &str) -> security_framework::base::Result<Vec<u8>> {
    crate::keychain::offer_access(false, || {
        security_framework::passwords::get_generic_password(KEYCHAIN_SERVICE, key)
    })
}

#[cfg(all(not(test), any(target_os = "macos", target_os = "ios")))]
fn keychain_set(key: &str, password: &[u8]) -> security_framework::base::Result<()> {
    keychain_save(key, password, false)
}

#[cfg(all(not(test), any(target_os = "macos", target_os = "ios")))]
fn keychain_save(key: &str, password: &[u8], interactive: bool) -> security_framework::base::Result<()> {
    crate::keychain::offer_access(interactive, || {
        security_framework::passwords::set_generic_password(KEYCHAIN_SERVICE, key, password)
    })
}

#[cfg(all(not(test), any(target_os = "macos", target_os = "ios")))]
fn keychain_delete(key: &str) -> security_framework::base::Result<()> {
    crate::keychain::offer_access(false, || {
        security_framework::passwords::delete_generic_password(KEYCHAIN_SERVICE, key)
    })
}

fn file(dir: &Path) -> PathBuf {
    dir.join("offer-approvals.json")
}

/// Where an approval is kept: by offer and wallet, so two wallets in this
/// app never take each other's (an offer of one and a take of the other
/// can share a number). Also its Keychain item's name.
fn slot(offer: i64, wallet: &Path) -> String {
    let hash = wallet.to_string_lossy().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3));
    format!("{offer}@{hash:016x}")
}

/// The offer an approval's slot is for.
fn offer_of(slot: &str) -> Option<i64> {
    slot.split('@').next()?.parse().ok()
}

fn load(dir: &Path) -> BTreeMap<String, Approved> {
    // Entry by entry: one this build can't read (a newer build's) is left
    // out here and kept in the file, since writes change only their own
    // entries. A file not readable now reads as none here, and is never
    // written from that read.
    let mut all: BTreeMap<String, Approved> = raw(dir)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(key, value)| Some((key, serde_json::from_value::<Approved>(value).ok()?)))
        .collect();
    // What moved, to be written back below: (old slot, new slot).
    let mut moved: Vec<(String, String)> = Vec::new();
    #[allow(unused_mut)]
    let mut cleared: Vec<String> = Vec::new();
    // Kept by offer alone before (2.0.4-exchange.2 and older): moved to the
    // offer's and wallet's slot, the Keychain item with it.
    for old in all.keys().filter(|key| !key.contains('@')).cloned().collect::<Vec<_>>() {
        let Some(approved) = all.remove(&old) else { continue };
        let Ok(offer) = old.parse::<i64>() else { continue };
        let new = slot(offer, &approved.wallet);
        // Already given again in its slot (since): that one is newer. The
        // old entry only goes, its password never copied over the new one.
        if all.contains_key(&new) {
            moved.push((old, String::new()));
            continue;
        }
        // The Keychain item moves first, and the old one goes only once the
        // copy reads back the same. Unreadable now (a locked Keychain): the
        // approval stays as it was, to be moved on a later try.
        #[cfg(all(not(test), any(target_os = "macos", target_os = "ios")))]
        match keychain_get(&old) {
            Ok(password) => {
                let copied = keychain_set(&new, &password).is_ok()
                    && keychain_get(&new).is_ok_and(|back| back == password);
                if !copied {
                    all.insert(old, approved);
                    continue;
                }
                let _ = keychain_delete(&old);
            }
            // Nothing kept there (a wallet with no lock): only the entry moves.
            Err(error) if error.code() == -25300 => {}
            Err(_) => {
                all.insert(old, approved);
                continue;
            }
        }
        all.insert(new.clone(), approved);
        moved.push((old, new));
    }
    // Kept in the file by an earlier iPhone copy: moved into the Keychain.
    #[cfg(all(not(test), any(target_os = "macos", target_os = "ios")))]
    for (key, approved) in all.iter_mut() {
        if let Some(password) = approved.password.as_deref() {
            if keychain_set(key, password.as_bytes()).is_ok() {
                drop_cached(key);
                approved.requires_password = true;
                approved.password = None;
                cleared.push(key.clone());
            }
        }
    }
    // Written back under the write lock, which no caller of `load` holds,
    // changing only the entries moved here.
    if !moved.is_empty() || !cleared.is_empty() {
        let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = change(dir, |entries| {
            for (old, new) in &moved {
                // Never over a slot written since it was read.
                if let Some(value) = entries.remove(old)
                    && !new.is_empty()
                    && !entries.contains_key(new)
                {
                    entries.insert(new.clone(), value);
                }
            }
            for key in &cleared {
                if let Some(serde_json::Value::Object(entry)) = entries.get_mut(key) {
                    entry.insert("password".into(), serde_json::Value::Null);
                    entry.insert("requires_password".into(), serde_json::Value::Bool(true));
                }
            }
        });
    }
    all
}

/// The file as it stands, entry by entry: None when there is one and it
/// isn't readable at all (then nothing is ever saved over it).
fn raw(dir: &Path) -> Option<serde_json::Map<String, serde_json::Value>> {
    match fs::read(file(dir)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(serde_json::Map::new()),
        // Not readable just now (locked by another program on Windows):
        // left alone, and read again next time.
        Err(_) => None,
        Ok(bytes) => serde_json::from_slice(&bytes).ok(),
    }
}

/// Said when an approval couldn't be kept.
pub const NOT_SAVED: &str = "Orien Wallet couldn't save this approval because its approvals file can't be read just now. Try again in a moment.";

/// Up to a second for a file another program holds just now.
fn retried<T>(mut work: impl FnMut() -> Option<T>) -> Option<T> {
    for _ in 0..10 {
        if let Some(done) = work() {
            return Some(done);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    work()
}

/// Reads the file, applies `edit` to its entries and writes them back, all
/// from that one read: entries `edit` doesn't touch (other approvals, a
/// newer build's) are written back as read. Not readable: nothing is
/// written. The caller holds `WRITING`.
fn change(dir: &Path, edit: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>)) -> Result<(), String> {
    let mut entries = retried(|| raw(dir)).ok_or(NOT_SAVED)?;
    edit(&mut entries);
    if entries.is_empty() {
        return match fs::remove_file(file(dir)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(NOT_SAVED.into()),
            _ => Ok(()),
        };
    }
    let text = serde_json::to_vec_pretty(&entries).map_err(|e| e.to_string())?;
    // Readable by this user only (0600).
    retried(|| write_replacing(&file(dir), &text, true).ok()).ok_or_else(|| NOT_SAVED.to_string())
}

/// Keychain reads of this run, so a step or poll asks the Keychain once per
/// offer, not every time. None is cached too (nothing is kept there). Kept
/// ten minutes at most, and wiped from memory when dropped.
#[cfg(all(not(test), any(target_os = "macos", target_os = "ios")))]
static READ: std::sync::Mutex<Option<BTreeMap<String, (Option<Wiped>, std::time::Instant)>>> = std::sync::Mutex::new(None);

#[cfg(all(not(test), any(target_os = "macos", target_os = "ios")))]
const KEPT_FOR: std::time::Duration = std::time::Duration::from_secs(600);

/// A password held in memory, overwritten with zeros when dropped.
#[cfg(all(not(test), any(target_os = "macos", target_os = "ios")))]
struct Wiped(String);

#[cfg(all(not(test), any(target_os = "macos", target_os = "ios")))]
impl Drop for Wiped {
    fn drop(&mut self) {
        // SAFETY: zero bytes are valid UTF-8, and the string is dropped next.
        unsafe { self.0.as_bytes_mut() }.iter_mut().for_each(|b| unsafe { std::ptr::write_volatile(b, 0) });
    }
}

#[cfg(all(not(test), any(target_os = "macos", target_os = "ios")))]
fn read_cached(offer: &str, required: bool) -> Result<Option<String>, ()> {
    let mut guard = READ.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let cache = guard.get_or_insert_with(BTreeMap::new);
    cache.retain(|_, (_, at)| at.elapsed() < KEPT_FOR);
    if let Some((known, _)) = cache.get(offer)
        && (known.is_some() || !required)
    {
        return Ok(known.as_ref().map(|w| w.0.clone()));
    }
    // Only cache successful reads and definite absence. If the Keychain is
    // locked or access was denied, the approval is temporarily unavailable.
    match keychain_get(offer) {
        Ok(bytes) => {
            let password = Some(String::from_utf8(bytes).map_err(|_| ())?);
            cache.insert(offer.to_string(), (password.clone().map(Wiped), std::time::Instant::now()));
            Ok(password)
        }
        Err(error) if error.code() == -25300 => {
            // errSecItemNotFound: there is none.
            if !required {
                cache.insert(offer.to_string(), (None, std::time::Instant::now()));
            }
            Ok(None)
        }
        Err(_) => Err(()),
    }
}

#[cfg(all(not(test), any(target_os = "macos", target_os = "ios")))]
fn drop_cached(offer: &str) {
    if let Some(cache) = READ.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_mut() {
        cache.remove(offer);
    }
}

/// Held while the file is read, changed and written back, so an approval
/// given while another is erased is never lost between the two.
static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Each approval given in this run, by slot, with its number in `GIVEN_SEQ`.
static GIVEN: std::sync::Mutex<BTreeMap<String, (u64, std::time::Instant)>> = std::sync::Mutex::new(BTreeMap::new());

/// How long an approval given in this run is never trimmed, whatever a
/// step read: what it is for (a take's link) may land just after the read.
const FRESH: std::time::Duration = std::time::Duration::from_secs(120);
static GIVEN_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Where the approvals given so far end: a step that reads what is live
/// takes this first, and its `keep_only_since` spares any approval given
/// after (an offer taken or posted while it ran, not in what it read).
pub fn mark() -> u64 {
    GIVEN_SEQ.load(std::sync::atomic::Ordering::SeqCst)
}

/// Keeps the approval for `offer`: `orn` units from `wallet`, unlocked with
/// `password` (None for a wallet with no lock).
pub fn approve(dir: &Path, offer: i64, orn: u64, wallet: &Path, password: Option<&str>) -> Result<(), String> {
    approve_with(dir, offer, orn, wallet, password, false)
}

/// Saves an approval after the person explicitly chose to approve it.
#[allow(dead_code)]
pub fn approve_interactive(dir: &Path, offer: i64, orn: u64, wallet: &Path, password: Option<&str>) -> Result<(), String> {
    approve_with(dir, offer, orn, wallet, password, true)
}

fn approve_with(dir: &Path, offer: i64, orn: u64, wallet: &Path, password: Option<&str>, interactive: bool) -> Result<(), String> {
    let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let key = slot(offer, wallet);
    #[cfg(all(not(test), any(target_os = "macos", target_os = "ios")))]
    let kept = {
        if let Some(password) = password {
            keychain_save(&key, password.as_bytes(), interactive)
                .map_err(|_| "Orien Wallet couldn't save this exchange approval in the Keychain.")?;
        }
        drop_cached(&key);
        None
    };
    #[cfg(any(test, not(any(target_os = "macos", target_os = "ios"))))]
    let kept = {
        let _ = interactive;
        password.map(str::to_string)
    };
    let value = serde_json::to_value(Approved {
        orn,
        wallet: wallet.to_path_buf(),
        password: kept,
        requires_password: password.is_some(),
    }).map_err(|e| e.to_string())?;
    // Only this approval's own entry changes.
    change(dir, |entries| {
        entries.insert(key.clone(), value);
    })?;
    let seq = GIVEN_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    GIVEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(key.clone(), (seq, std::time::Instant::now()));
    Ok(())
}

// An unavailable credential store never grants permission. In particular,
// a denied lookup is distinct from an unprotected wallet.
fn resolve_approval(required: bool, result: Result<Option<String>, ()>) -> Option<Option<String>> {
    let password = result.ok()?;
    if required && password.is_none() { return None; }
    Some(password)
}

/// What unlocks the wallet for `offer`'s swap, if it was approved for
/// `orn` units or more from `wallet` (selling part of an approved order is
/// approved too): Some(None) for a wallet with no lock.
pub fn approved(dir: &Path, offer: i64, orn: u64, wallet: &Path) -> Option<Option<String>> {
    let key = slot(offer, wallet);
    let approved = load(dir).remove(&key)?;
    if approved.orn < orn || approved.wallet != wallet {
        return None;
    }
    #[cfg(all(not(test), any(target_os = "macos", target_os = "ios")))]
    {
        let required = approved.requires_password || approved.password.is_some();
        resolve_approval(required, read_cached(&key, required))
    }
    #[cfg(any(test, not(any(target_os = "macos", target_os = "ios"))))]
    resolve_approval(approved.requires_password, Ok(approved.password))
}

/// What unlocks `wallet` by any approval still kept for it, if one is:
/// for the wallet's own upkeep while the person has an exchange action
/// going (finding SOL left at its own addresses and sending it home).
pub fn any_for(dir: &Path, wallet: &Path) -> Option<Option<String>> {
    let (key, approved) = load(dir).into_iter().find(|(_, a)| a.wallet == wallet)?;
    self::approved(dir, offer_of(&key)?, approved.orn, wallet)
}

/// Erases `offer`'s approval for `wallet`; for every wallet when None.
pub fn forget(dir: &Path, offer: i64, wallet: Option<&Path>) {
    let all = load(dir);
    for key in all.keys().filter(|key| offer_of(key) == Some(offer) && wallet.is_none_or(|w| **key == slot(offer, w))) {
        forget_slot(dir, key, None);
    }
}

fn forget_slot(dir: &Path, key: &str, trim: Option<(u64, std::time::Duration)>) {
    let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // A Keychain prompt can delay a save past the start of a background trim.
    // Recheck under the writer lock so the trim cannot erase a newer approval.
    if let Some((since, fresh)) = trim {
        let given = GIVEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if given.get(key).is_some_and(|&(seq, at)| seq > since || at.elapsed() < fresh) {
            return;
        }
    }
    let _ = change(dir, |entries| {
        entries.remove(key);
    });
    #[cfg(all(not(test), any(target_os = "macos", target_os = "ios")))]
    {
        let _ = keychain_delete(key);
        drop_cached(key);
    }
}

/// Erases every approval but those for offers in `live`.
pub fn keep_only(dir: &Path, live: &[i64]) {
    trim(dir, live, u64::MAX, std::time::Duration::ZERO);
}

/// As `keep_only`, sparing approvals given after `since` (from `mark`):
/// `live` was read before them, so their offers can't be in it yet. Nor
/// one given in the last two minutes: a take approved just before the
/// mark may have its link written just after the step read the links.
pub fn keep_only_since(dir: &Path, live: &[i64], since: u64) {
    trim(dir, live, since, FRESH);
}

/// Tests: the approvals given for `wallet` count as given long ago.
#[cfg(test)]
pub fn as_if_old(wallet: &Path) {
    let end = slot(0, wallet).split_once('@').map(|(_, h)| format!("@{h}")).unwrap_or_default();
    let long_ago = std::time::Instant::now().checked_sub(FRESH * 2).unwrap_or_else(std::time::Instant::now);
    for (key, (_, at)) in GIVEN.lock().unwrap_or_else(|p| p.into_inner()).iter_mut() {
        if key.ends_with(&end) {
            *at = long_ago;
        }
    }
}

fn trim(dir: &Path, live: &[i64], since: u64, fresh: std::time::Duration) {
    for key in load(dir).into_keys().filter(|key| offer_of(key).is_none_or(|offer| !live.contains(&offer))) {
        forget_slot(dir, &key, Some((since, fresh)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inaccessible_or_missing_required_credentials_never_approve() {
        assert!(resolve_approval(false, Err(())).is_none());
        assert!(resolve_approval(true, Err(())).is_none());
        assert!(resolve_approval(true, Ok(None)).is_none());
        assert_eq!(resolve_approval(false, Ok(None)), Some(None));
        assert!(resolve_approval(true, Ok(Some("fixture".into()))).flatten().is_some());
    }

    #[test]
    fn an_approval_covers_one_offer_and_amount_and_is_erased() {
        let dir = std::env::temp_dir().join(format!("orien-approval-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let wallet = dir.join("w.wallet");
        // A wallet with no lock: nothing secret kept, on any system.
        let _ = approve(&dir, 7, 5_000, &wallet, None);
        assert_eq!(approved(&dir, 7, 5_000, &wallet), Some(None));
        assert_eq!(approved(&dir, 7, 5_001, &wallet), None, "another amount");
        assert_eq!(approved(&dir, 8, 5_000, &wallet), None, "another offer");
        assert_eq!(approved(&dir, 7, 5_000, &dir.join("other.wallet")), None, "another wallet");
        keep_only(&dir, &[7]);
        assert!(approved(&dir, 7, 5_000, &wallet).is_some());
        keep_only(&dir, &[]);
        assert_eq!(approved(&dir, 7, 5_000, &wallet), None);
        assert!(!file(&dir).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_trim_never_erases_an_approval_given_after_it_read_what_is_live() {
        let dir = std::env::temp_dir().join(format!("orien-approval-since-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let wallet = dir.join("w.wallet");
        let _ = approve(&dir, 3, 5, &wallet, None);
        // A step reads what is live (offer 3 is gone)...
        let since = mark();
        // ...a take is approved meanwhile, before its offer is anywhere a
        // step can see it...
        let _ = approve(&dir, 4, 5, &wallet, None);
        // ...and the step trims with what it read: only the old one goes
        // (both given long enough ago not to count as just given).
        as_if_old(&wallet);
        keep_only_since(&dir, &[], since);
        assert_eq!(approved(&dir, 3, 5, &wallet), None);
        assert_eq!(approved(&dir, 4, 5, &wallet), Some(None), "given after the step read, so kept");
        // Given just before a step's mark (its take's link not yet written
        // when the step read): kept, being fresh.
        let _ = approve(&dir, 5, 5, &wallet, None);
        keep_only_since(&dir, &[4], mark());
        assert_eq!(approved(&dir, 5, 5, &wallet), Some(None), "just given, so kept");
        forget(&dir, 5, Some(&wallet));
        // The next step, which sees it live, keeps it; once ended it goes.
        keep_only_since(&dir, &[4], mark());
        assert_eq!(approved(&dir, 4, 5, &wallet), Some(None));
        as_if_old(&wallet);
        keep_only_since(&dir, &[], mark());
        assert_eq!(approved(&dir, 4, 5, &wallet), None);
        // Given and erased from two threads at once: none is lost.
        let threads: Vec<_> = (100..120)
            .map(|i| {
                let (dir, wallet) = (dir.clone(), wallet.clone());
                std::thread::spawn(move || {
                    let _ = approve(&dir, i, 5, &wallet, None);
                    forget(&dir, i + 1000, Some(&wallet));
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert!((100..120).all(|i| approved(&dir, i, 5, &wallet).is_some()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_wallets_keep_their_own_approval_of_the_same_number_and_old_ones_move() {
        let dir = std::env::temp_dir().join(format!("orien-approval-two-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.wallet"), dir.join("b.wallet"));
        let _ = approve(&dir, 9, 100, &a, None);
        let _ = approve(&dir, 9, 200, &b, None);
        assert_eq!(approved(&dir, 9, 100, &a), Some(None), "not overwritten by the other wallet's");
        assert_eq!(approved(&dir, 9, 200, &b), Some(None));
        // Forgotten for one wallet: the other's stays.
        forget(&dir, 9, Some(&a));
        assert_eq!(approved(&dir, 9, 100, &a), None);
        assert_eq!(approved(&dir, 9, 200, &b), Some(None));
        // Kept by offer alone by an older build: still found, now by wallet.
        let old = format!(r#"{{"12": {{"orn": 50, "wallet": {}}}}}"#, serde_json::to_string(&a).unwrap());
        fs::write(file(&dir), old).unwrap();
        assert_eq!(approved(&dir, 12, 50, &a), Some(None));
        assert_eq!(approved(&dir, 12, 50, &b), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unreadable_file_is_never_written_over_and_a_newer_entry_is_kept() {
        let dir = std::env::temp_dir().join(format!("approval-keep-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let wallet = dir.join("w.wallet");
        // A newer build's entry beside ours: kept through our saves.
        let newer = slot(5, &wallet);
        fs::write(file(&dir), format!(r#"{{"{newer}": {{"orn": "lots", "wallet": 3, "kind": "new"}}}}"#)).unwrap();
        let _ = approve(&dir, 7, 10, &wallet, None);
        keep_only(&dir, &[]);
        let back: serde_json::Value = serde_json::from_slice(&fs::read(file(&dir)).unwrap()).unwrap();
        assert_eq!(back[&newer]["kind"], "new", "a newer build's entry is never lost");
        // A file that isn't readable at all is left exactly as it is.
        fs::write(file(&dir), b"{ not json").unwrap();
        let _ = approve(&dir, 8, 10, &wallet, None);
        keep_only(&dir, &[]);
        assert_eq!(fs::read(file(&dir)).unwrap(), b"{ not json");
    }

    #[test]
    fn a_file_that_cant_be_opened_just_now_is_never_written_over() {
        let dir = std::env::temp_dir().join(format!("approval-busy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        // Unreadable but there (as a file another program holds on Windows).
        fs::create_dir_all(file(&dir)).unwrap();
        let wallet = dir.join("w.wallet");
        assert_eq!(approve(&dir, 7, 10, &wallet, None).unwrap_err(), NOT_SAVED, "said, never lost quietly");
        keep_only(&dir, &[]);
        assert!(file(&dir).is_dir(), "left alone");
        assert!(raw(&dir).is_none());
    }

    #[test]
    fn an_approval_changes_only_its_own_entry_even_when_the_file_was_busy_a_moment() {
        // The file is held by another program while the approval is given,
        // then readable again: the approval lands and every other one stays.
        let dir = std::env::temp_dir().join(format!("approval-busy-moment-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.wallet"), dir.join("b.wallet"));
        approve(&dir, 1, 10, &a, None).unwrap();
        approve(&dir, 2, 20, &b, None).unwrap();
        let kept = fs::read(file(&dir)).unwrap();
        fs::remove_file(file(&dir)).unwrap();
        fs::create_dir_all(file(&dir)).unwrap();
        let path = file(&dir);
        let back = std::thread::spawn(move || {
            // Between two tries, a tenth of a second apart: at one, it would
            // find no file at all here instead of a busy one.
            std::thread::sleep(std::time::Duration::from_millis(250));
            fs::remove_dir(&path).unwrap();
            fs::write(&path, kept).unwrap();
        });
        approve(&dir, 3, 30, &a, None).unwrap();
        back.join().unwrap();
        assert_eq!(approved(&dir, 1, 10, &a), Some(None), "never wiped by the busy read");
        assert_eq!(approved(&dir, 2, 20, &b), Some(None));
        assert_eq!(approved(&dir, 3, 30, &a), Some(None));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_old_entry_moves_to_its_slot_and_is_never_lost_by_an_approval_meanwhile() {
        let dir = std::env::temp_dir().join(format!("approval-move-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.wallet");
        let old = format!(r#"{{"12": {{"orn": 50, "wallet": {}}}}}"#, serde_json::to_string(&a).unwrap());
        fs::write(file(&dir), &old).unwrap();
        // An approval given first changes only its own entry: the old one stays.
        approve(&dir, 13, 5, &a, None).unwrap();
        let back: serde_json::Value = serde_json::from_slice(&fs::read(file(&dir)).unwrap()).unwrap();
        assert!(back.get("12").is_some(), "{back}");
        // Read: moved to its slot in the file, the other approval kept.
        assert_eq!(approved(&dir, 12, 50, &a), Some(None));
        let back: serde_json::Value = serde_json::from_slice(&fs::read(file(&dir)).unwrap()).unwrap();
        assert!(back.get(slot(12, &a)).is_some() && back.get("12").is_none(), "{back}");
        assert_eq!(approved(&dir, 12, 50, &a), Some(None));
        assert_eq!(approved(&dir, 13, 5, &a), Some(None));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_old_entry_never_moves_over_an_approval_given_since() {
        let dir = std::env::temp_dir().join(format!("approval-move-over-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.wallet");
        approve(&dir, 12, 80, &a, None).unwrap();
        let mut entries = raw(&dir).unwrap();
        entries.insert("12".into(), serde_json::json!({ "orn": 50, "wallet": a }));
        fs::write(file(&dir), serde_json::to_vec(&entries).unwrap()).unwrap();
        assert_eq!(approved(&dir, 12, 80, &a), Some(None), "the newer one stands");
        let back: serde_json::Value = serde_json::from_slice(&fs::read(file(&dir)).unwrap()).unwrap();
        assert_eq!(back[slot(12, &a)]["orn"], 80);
        assert!(back.get("12").is_none(), "{back}");
        let _ = fs::remove_dir_all(&dir);
    }
}
