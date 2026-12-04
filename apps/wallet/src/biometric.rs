//! Touch ID and Face ID instead of typing the wallet's password, on Macs and
//! iPhones, and a fingerprint on Android phones (see `android` below). The
//! password itself is kept in the Keychain; the app reads it
//! only after the system's own Touch ID or Face ID prompt (or the device's
//! passcode) succeeds, and then keeps it in memory for a few minutes, so a
//! swap's next step doesn't ask again. Windows and Linux keep the typed
//! password.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long an unlock lasts.
const UNLOCKED_FOR: Duration = Duration::from_secs(10 * 60);

/// Passwords unlocked by Touch ID or Face ID, by wallet, and until when.
static UNLOCKED: Mutex<Option<HashMap<String, (String, Instant)>>> = Mutex::new(None);

/// A Touch ID or Face ID answered just now, by wallet: good for one
/// payment, within a short while. A payment needs one of its own; the
/// few minutes an unlock lasts are for the later steps of a swap or an
/// order already approved, never for another payment.
static FRESH: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
const FRESH_FOR: Duration = Duration::from_secs(120);

/// Android: the fingerprint prompt and the sealed passwords live in the
/// app's Kotlin (`Bio.kt`), on Android's own key store.
#[cfg(target_os = "android")]
mod android {
    use jni::objects::{JByteArray, JObject, JValue};
    use jni::JNIEnv;

    fn with<R>(work: impl FnOnce(&mut JNIEnv, &jni::objects::JClass) -> jni::errors::Result<R>) -> Result<R, String> {
        let context = ndk_context::android_context();
        let vm = unsafe { jni::JavaVM::from_raw(context.vm().cast()) }.map_err(|error| error.to_string())?;
        let mut env = vm.attach_current_thread().map_err(|error| error.to_string())?;
        let outcome = (|| {
            let app = unsafe { JObject::from_raw(context.context().cast()) };
            let loader = env.call_method(&app, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
            let name = env.new_string("network.orien.wallet.Bio")?;
            let class = env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&name)])?.l()?;
            work(&mut env, &class.into())
        })();
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        outcome.map_err(|error| error.to_string())
    }

    pub fn can() -> bool {
        with(|env, class| env.call_static_method(class, "can", "()Z", &[])?.z()).unwrap_or(false)
    }
    pub fn has(name: &str) -> bool {
        with(|env, class| {
            let name = env.new_string(name)?;
            env.call_static_method(class, "has", "(Ljava/lang/String;)Z", &[JValue::Object(&name)])?.z()
        })
        .unwrap_or(false)
    }
    pub fn forget(name: &str) {
        let _ = with(|env, class| {
            let name = env.new_string(name)?;
            env.call_static_method(class, "forget", "(Ljava/lang/String;)V", &[JValue::Object(&name)]).map(|_| ())
        });
    }
    pub fn keep(name: &str, secret: &[u8]) -> bool {
        with(|env, class| {
            let name = env.new_string(name)?;
            let bytes = env.byte_array_from_slice(secret)?;
            env.call_static_method(class, "keep", "(Ljava/lang/String;[B)Z", &[JValue::Object(&name), JValue::Object(&bytes)])?.z()
        })
        .unwrap_or(false)
    }
    pub fn read(name: &str) -> Option<Vec<u8>> {
        with(|env, class| {
            let name = env.new_string(name)?;
            let found = env.call_static_method(class, "read", "(Ljava/lang/String;)[B", &[JValue::Object(&name)])?.l()?;
            if found.is_null() {
                return Ok(None);
            }
            env.convert_byte_array(JByteArray::from(found)).map(Some)
        })
        .ok()
        .flatten()
    }
    /// The system's prompt; blocks until answered.
    pub fn ask(title: &str, subtitle: &str) -> bool {
        with(|env, class| {
            let title = env.new_string(title)?;
            let subtitle = env.new_string(subtitle)?;
            env.call_static_method(class, "ask", "(Ljava/lang/String;Ljava/lang/String;)Z", &[JValue::Object(&title), JValue::Object(&subtitle)])?.z()
        })
        .unwrap_or(false)
    }
}

/// Android: the password once the prompt has been answered, kept for a
/// few minutes like the Keychain's.
#[cfg(target_os = "android")]
fn android_unlock(wallet: &Path, what: &str) -> Result<(), String> {
    if !android::ask("Orien Wallet", &capital(what)) {
        return Err("Not unlocked.".into());
    }
    let password = android::read(&name(wallet)).ok_or("This wallet's password isn't kept on this phone any more. Type it instead.")?;
    let password = String::from_utf8(password).map_err(|_| "The phone holds something damaged.".to_string())?;
    UNLOCKED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(name(wallet), (password, Instant::now() + UNLOCKED_FOR));
    FRESH.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get_or_insert_with(HashMap::new).insert(name(wallet), Instant::now());
    Ok(())
}

/// "unlock your Orien wallet" as a prompt line: "Unlock your Orien wallet".
#[cfg(target_os = "android")]
fn capital(what: &str) -> String {
    let mut letters = what.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// Uses up the Touch ID or Face ID just answered for this wallet, if any.
pub fn take_fresh(wallet: &Path) -> bool {
    FRESH
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get_or_insert_with(HashMap::new)
        .remove(&name(wallet))
        .is_some_and(|at| at.elapsed() < FRESH_FOR)
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
const SERVICE: &str = "network.orien.wallet";

/// The name a wallet's password is kept under in the Keychain. On an
/// iPhone, relative to the app's home folder, which the phone moves when
/// the app is installed again; on a Mac, the full path, which the `orien`
/// command looks up too.
pub fn name(wallet: &Path) -> String {
    #[cfg(target_os = "ios")]
    if let Some(home) = std::env::var_os("HOME")
        && let Ok(inside) = wallet.strip_prefix(&home)
    {
        return format!("~/{}", inside.display());
    }
    wallet.display().to_string()
}

/// On an iPhone, a password kept by an earlier test copy under the full
/// path of a folder the phone has since moved: kept again under the name
/// that lasts. Found by what follows the app's own folder in the path.
#[cfg(target_os = "ios")]
fn moved(wallet: &Path) {
    use security_framework::item::{ItemClass, ItemSearchOptions, Limit, SearchResult};
    let lasting = name(wallet);
    let Some(tail) = lasting.strip_prefix("~/") else { return };
    if security_framework::passwords::get_generic_password(SERVICE, &lasting).is_ok() {
        return;
    }
    let Ok(found) = ItemSearchOptions::new()
        .class(ItemClass::generic_password())
        .service(SERVICE)
        .load_attributes(true)
        .limit(Limit::All)
        .search()
    else {
        return;
    };
    for item in found {
        let SearchResult::Dict(_) = &item else { continue };
        let Some(attributes) = item.simplify_dict() else { continue };
        let Some(account) = attributes.get("acct") else { continue };
        if account.starts_with('/') && account.ends_with(&format!("/{tail}"))
            && let Ok(password) = security_framework::passwords::get_generic_password(SERVICE, account)
            && security_framework::passwords::set_generic_password(SERVICE, &lasting, &password).is_ok()
        {
            let _ = security_framework::passwords::delete_generic_password(SERVICE, account);
            return;
        }
    }
}

/// Whether this system offers Touch ID or Face ID here.
pub fn available() -> bool {
    #[cfg(target_os = "android")]
    return android::can();
    #[allow(unreachable_code)]
    cfg!(any(target_os = "macos", target_os = "ios"))
}

/// Whether this wallet's password is kept behind Touch ID or Face ID.
pub fn enabled(wallet: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        // The overview refreshes in the background. Checking whether Touch ID
        // is configured only needs the item's attributes.
        use security_framework::item::{ItemClass, ItemSearchOptions};
        ItemSearchOptions::new()
            .class(ItemClass::generic_password())
            .service(SERVICE)
            .account(&name(wallet))
            .load_attributes(true)
            .skip_authenticated_items(true)
            .search()
            .is_ok_and(|items| !items.is_empty())
    }
    #[cfg(target_os = "ios")]
    {
        moved(wallet);
        security_framework::passwords::get_generic_password(SERVICE, &name(wallet)).is_ok()
    }
    #[cfg(target_os = "android")]
    {
        android::has(&name(wallet))
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android")))]
    {
        let _ = wallet;
        false
    }
}

/// Keeps the wallet's password behind Touch ID or Face ID.
pub fn remember(wallet: &Path, password: &str) -> Result<(), String> {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        security_framework::passwords::set_generic_password(SERVICE, &name(wallet), password.as_bytes())
            .map_err(|error| format!("could not keep the password in the Keychain: {error}"))
    }
    #[cfg(target_os = "android")]
    {
        if android::keep(&name(wallet), password.as_bytes()) {
            Ok(())
        } else {
            Err("This phone can't keep the password: set a screen lock or a fingerprint first.".into())
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android")))]
    {
        let _ = (wallet, password);
        Err("Touch ID and Face ID are on Macs and iPhones only.".into())
    }
}

/// Stops using Touch ID or Face ID for this wallet.
pub fn forget(wallet: &Path) {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let _ = security_framework::passwords::delete_generic_password(SERVICE, &name(wallet));
    #[cfg(target_os = "android")]
    android::forget(&name(wallet));
    if let Some(all) = UNLOCKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_mut() {
        all.remove(&name(wallet));
    }
}

/// The password, if Touch ID or Face ID unlocked it a moment ago.
pub fn unlocked(wallet: &Path) -> Option<String> {
    let mut guard = UNLOCKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let all = guard.get_or_insert_with(HashMap::new);
    match all.get(&name(wallet)) {
        Some((password, until)) if Instant::now() < *until => Some(password.clone()),
        Some(_) => {
            all.remove(&name(wallet));
            None
        }
        None => None,
    }
}

/// Asks for Touch ID or Face ID (or the device's passcode), and on success
/// keeps the wallet unlocked for a few minutes. Blocks until answered.
pub fn unlock(wallet: &Path) -> Result<(), String> {
    unlock_for(wallet, "unlock your Orien wallet")
}

/// As `unlock`, with the prompt saying what for ("sign in to example.com").
pub fn unlock_for(wallet: &Path, what: &str) -> Result<(), String> {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        use robius_authentication::{AndroidText, BiometricStrength, Context, PolicyBuilder, Text, WindowsText};
        let text = Text {
            android: AndroidText { title: "Orien Wallet", subtitle: None, description: None },
            apple: what,
            windows: WindowsText::new("Orien Wallet", "Unlock your wallet").ok_or("prompt text too long")?,
        };
        let policy = PolicyBuilder::new()
            .biometrics(Some(BiometricStrength::Strong))
            .password(true)
            .companion(true)
            .build()
            .ok_or("Touch ID and Face ID aren't available here")?;
        let (tx, rx) = std::sync::mpsc::channel();
        Context::new(())
            .authenticate(text, &policy, move |result| {
                let _ = tx.send(result);
            })
            .map_err(|error| format!("could not ask for Touch ID or Face ID: {error:?}"))?;
        match rx.recv() {
            Ok(Ok(_)) => {}
            _ => return Err("Not unlocked.".into()),
        }
        let password = security_framework::passwords::get_generic_password(SERVICE, &name(wallet))
            .map_err(|_| "This wallet's password isn't in the Keychain any more. Type it instead.".to_string())?;
        let password = String::from_utf8(password).map_err(|_| "The Keychain holds something damaged.".to_string())?;
        UNLOCKED
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get_or_insert_with(HashMap::new)
            .insert(name(wallet), (password, Instant::now() + UNLOCKED_FOR));
        FRESH.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get_or_insert_with(HashMap::new).insert(name(wallet), Instant::now());
        Ok(())
    }
    #[cfg(target_os = "android")]
    {
        android_unlock(wallet, what)
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android")))]
    {
        let _ = (wallet, what);
        Err("Touch ID and Face ID are on Macs and iPhones only.".into())
    }
}

/// The password Touch ID keeps for this wallet, read without asking: for
/// making a wallet's website sign-in key, which can't move ORN.
pub fn kept_password(wallet: &Path) -> Option<String> {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        let password = security_framework::passwords::get_generic_password(SERVICE, &name(wallet)).ok()?;
        String::from_utf8(password).ok()
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    {
        let _ = wallet;
        None
    }
}

/// One Touch ID or Face ID for several wallets: on success, each that keeps
/// its password in the Keychain is unlocked for a few minutes.
pub fn unlock_all(wallets: &[std::path::PathBuf]) -> Result<(), String> {
    ask("send your wallets to your new device", "Send your wallets to your new device")?;
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    for wallet in wallets {
        if let Ok(password) = security_framework::passwords::get_generic_password(SERVICE, &name(wallet))
            && let Ok(password) = String::from_utf8(password)
        {
            UNLOCKED
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get_or_insert_with(HashMap::new)
                .insert(name(wallet), (password, Instant::now() + UNLOCKED_FOR));
        }
    }
    #[cfg(target_os = "android")]
    for wallet in wallets {
        if let Some(password) = android::read(&name(wallet))
            && let Ok(password) = String::from_utf8(password)
        {
            UNLOCKED
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get_or_insert_with(HashMap::new)
                .insert(name(wallet), (password, Instant::now() + UNLOCKED_FOR));
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android")))]
    let _ = wallets;
    Ok(())
}

/// Asks for Touch ID or Face ID (or the device's passcode) to open the app,
/// with nothing unlocked by it. Blocks until answered.
pub fn check() -> Result<(), String> {
    ask("open Orien Wallet", "Open Orien Wallet")
}

/// Asks for Touch ID or Face ID (or the device's passcode), saying why.
fn ask(apple: &str, windows: &str) -> Result<(), String> {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        use robius_authentication::{AndroidText, BiometricStrength, Context, PolicyBuilder, Text, WindowsText};
        let text = Text {
            android: AndroidText { title: "Orien Wallet", subtitle: None, description: None },
            apple,
            windows: WindowsText::new("Orien Wallet", windows).ok_or("prompt text too long")?,
        };
        let policy = PolicyBuilder::new()
            .biometrics(Some(BiometricStrength::Strong))
            .password(true)
            .companion(true)
            .build()
            .ok_or("Touch ID and Face ID aren't available here")?;
        let (tx, rx) = std::sync::mpsc::channel();
        Context::new(())
            .authenticate(text, &policy, move |result| {
                let _ = tx.send(result);
            })
            .map_err(|error| format!("could not ask for Touch ID or Face ID: {error:?}"))?;
        match rx.recv() {
            Ok(Ok(_)) => Ok(()),
            _ => Err("Not unlocked.".into()),
        }
    }
    #[cfg(target_os = "android")]
    {
        let _ = apple;
        if android::ask("Orien Wallet", windows) { Ok(()) } else { Err("Not unlocked.".into()) }
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android")))]
    {
        let _ = (apple, windows);
        Err("Touch ID and Face ID are on Macs and iPhones only.".into())
    }
}

/// A new password for a wallet that will only ever be unlocked by Touch ID
/// or Face ID: long and random, never shown.
pub fn new_password() -> String {
    orien_net::keys::random_seed().iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Keychain side: kept, found, removed. The Touch ID prompt itself
    /// needs a person, so it's tried by hand.
    #[test]
    #[cfg(target_os = "macos")]
    #[ignore = "writes to this Mac's Keychain"]
    fn keeps_and_forgets_a_password_in_the_keychain() {
        let wallet = std::env::temp_dir().join(format!("orien-bio-{}.wallet", std::process::id()));
        assert!(!enabled(&wallet));
        remember(&wallet, "a long random password").unwrap();
        assert!(enabled(&wallet));
        forget(&wallet);
        assert!(!enabled(&wallet));
        assert_eq!(new_password().len(), 64);
    }
}
