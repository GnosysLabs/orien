//! Updates on Android. Android copies come from orien.network, not the Play
//! Store, so the app asks orien.network itself whether a newer version is
//! out: the same latest.json the desktop app reads, whose
//! "android-aarch64" entry names the new APK and its signature.
//!
//! The APK is signed twice. Orien's update key (the one the desktop app
//! trusts, its public half in tauri.conf.json) is checked here before
//! Android sees the file, so a broken-into server can't even get a false
//! copy offered; and Android installs it only if it carries the same
//! Android signing key as this copy.
//!
//! Android doesn't let an app install itself: once the file is checked,
//! Android's installer opens on it and the person taps Install. Their
//! wallets stay. The commands match the desktop's, so the page asks the same
//! way on every system.

use base64::Engine;
use serde::Serialize;
use std::io::Read as _;
use std::time::Duration;
use tauri::AppHandle;

/// Where to ask, when tauri.conf.json names no updater endpoint.
const LATEST: &str = "https://orien.network/wallet/latest.json";
/// Android phones with 64-bit Arm chips: nearly all of them since 2017.
const PLATFORM: &str = "android-aarch64";

/// What the window shows about a newer version.
#[derive(Serialize)]
pub struct Available {
    pub version: String,
    pub notes: Option<String>,
    /// This copy is older than the network now accepts.
    pub required: bool,
}

/// A newer version's download, from latest.json.
struct Found {
    version: String,
    url: String,
    signature: String,
    available: Available,
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .user_agent(concat!("orien-wallet/", env!("CARGO_PKG_VERSION")))
        .build()
}

/// latest.json's address: the updater endpoint in tauri.conf.json (the
/// desktop's), without its query, which is filled in here.
fn latest_url(app: &AppHandle) -> String {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|u| u["endpoints"][0].as_str())
        .and_then(|e| e.split('?').next())
        .unwrap_or(LATEST)
        .to_string()
}

fn current(app: &AppHandle) -> String {
    app.package_info().version.to_string()
}

/// Asks orien.network for the newest version; None when this copy is it.
fn newest(app: &AppHandle) -> Result<Option<Found>, String> {
    let current = current(app);
    let latest: serde_json::Value = agent()
        .get(&latest_url(app))
        .query("v", &current)
        .query("os", "android")
        .call()
        .map_err(|error| error.to_string())?
        .into_json()
        .map_err(|error| error.to_string())?;
    let (Some(version), Some(entry)) = (latest["version"].as_str(), latest["platforms"].get(PLATFORM)) else {
        return Ok(None);
    };
    let (Ok(newer), Ok(have)) = (semver::Version::parse(version), semver::Version::parse(&current)) else {
        return Ok(None);
    };
    if newer <= have {
        return Ok(None);
    }
    let (Some(url), Some(signature)) = (entry["url"].as_str(), entry["signature"].as_str()) else {
        return Ok(None);
    };
    let required = latest["minimum"].as_str().and_then(|m| semver::Version::parse(m).ok()).is_some_and(|minimum| have < minimum);
    Ok(Some(Found {
        version: version.to_string(),
        url: url.to_string(),
        signature: signature.to_string(),
        available: Available { version: version.to_string(), notes: latest["notes"].as_str().map(str::to_string), required },
    }))
}

/// Whether `bytes` carry Orien's update signature, as the desktop updater
/// checks it: base64 of minisign's key and signature files.
fn signed(app: &AppHandle, bytes: &[u8], signature: &str) -> Result<(), String> {
    let pubkey = app.config().plugins.0.get("updater").and_then(|u| u.get("pubkey")).and_then(|p| p.as_str()).ok_or("no update key in this copy")?;
    let text = |b64: &str| {
        base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok().and_then(|b| String::from_utf8(b).ok()).ok_or("an update signature that can't be read")
    };
    let key = minisign_verify::PublicKey::decode(&text(pubkey)?).map_err(|error| error.to_string())?;
    let signature = minisign_verify::Signature::decode(&text(signature)?).map_err(|error| error.to_string())?;
    key.verify(bytes, &signature, true).map_err(|_| "The download isn't signed by Orien, so it wasn't installed.".to_string())
}

/// Where the downloaded copy is kept (the app's cache), beside the version
/// it is.
fn files() -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    let path = crate::java::with("network.orien.wallet.Updates", |env, class| {
        let found = env.call_static_method(class, "file", "()Ljava/lang/String;", &[])?.l()?;
        if found.is_null() {
            return Ok(None);
        }
        let found = jni::objects::JString::from(found);
        let text: String = env.get_string(&found)?.into();
        Ok(Some(text))
    })?
    .ok_or("the app isn't open")?;
    let apk = std::path::PathBuf::from(path);
    let version = apk.with_extension("version");
    Ok((apk, version))
}

/// Downloads and checks the newest version, unless it is here already.
/// The version that is ready, or None when this copy is the newest.
fn download(app: &AppHandle) -> Result<Option<String>, String> {
    let (apk, version) = files()?;
    let Some(found) = newest(app)? else {
        // Installed, or never needed: the cache needn't keep it.
        let _ = std::fs::remove_file(&apk);
        let _ = std::fs::remove_file(&version);
        return Ok(None);
    };
    if std::fs::read_to_string(&version).is_ok_and(|v| v == found.version) {
        if let Ok(bytes) = std::fs::read(&apk) {
            if signed(app, &bytes, &found.signature).is_ok() {
                return Ok(Some(found.version));
            }
        }
    }
    let mut bytes = Vec::new();
    agent().get(&found.url).call().map_err(|error| error.to_string())?.into_reader().take(300 << 20).read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    signed(app, &bytes, &found.signature)?;
    let part = apk.with_extension("part");
    std::fs::write(&part, &bytes).map_err(|error| error.to_string())?;
    std::fs::rename(&part, &apk).map_err(|error| error.to_string())?;
    std::fs::write(&version, &found.version).map_err(|error| error.to_string())?;
    Ok(Some(found.version))
}


#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<Available>, String> {
    tauri::async_runtime::spawn_blocking(move || newest(&app).map(|found| found.map(|f| f.available)))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn download_update(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || download(&app)).await.map_err(|error| error.to_string())?
}

/// Downloads and checks the newest version, then opens Android's installer
/// on it. Returns once the installer is open; installing ends this copy.
#[tauri::command]
pub async fn install_update(app: AppHandle, quiet: Option<bool>) -> Result<(), String> {
    let _ = quiet;
    tauri::async_runtime::spawn_blocking(move || {
        download(&app)?.ok_or("This is already the newest Orien Wallet.")?;
        let (apk, _) = files()?;
        let path = apk.to_string_lossy().to_string();
        let opened = crate::java::with("network.orien.wallet.Updates", |env, class| {
            let path = env.new_string(&path)?;
            env.call_static_method(class, "install", "(Ljava/lang/String;)Z", &[jni::objects::JValue::Object(&path)])?.z()
        })?;
        if opened { Ok(()) } else { Err("Android's installer didn't open. Try again.".to_string()) }
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The app is never installed by itself here: Android asks first.
#[tauri::command]
pub fn away_seconds() -> u64 {
    0
}
