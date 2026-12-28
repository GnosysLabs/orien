//! Mini apps for Orien Wallet: the catalog the wallet's Discover shows, and
//! each published version of each app, kept exactly as it was published so
//! what people add is what was reviewed.
//!
//! An app is a zip of plain web files with `orien-app.json` at its top:
//! id, name, a one-line description, version, a square icon of at least
//! 512 pixels, screenshots, the servers it talks to and what it may ask the
//! wallet for (`signIn`, `pay`). Every version is checked here before it's
//! kept; the wallet checks the package against the catalog's hash.

use std::io::Read;
use std::path::{Path as FsPath, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::api::{App, Failure};
use crate::store::Store;

/// The largest package, zipped, and all its files unzipped.
const MOST_ZIPPED: u64 = 50 << 20;
const MOST_UNZIPPED: u64 = 150 << 20;
const MOST_FILES: usize = 4000;
/// The icon: square, at least this many pixels a side, at most 1 MB.
pub const ICON_SIDE: u32 = 512;
const MOST_ICON: u64 = 1 << 20;
const MOST_SCREENSHOTS: usize = 8;
/// What an app may ask the wallet for.
const PERMISSIONS: [&str; 5] = ["signIn", "pay", "leaderboard", "folder", "pet"];
/// The categories Discover groups apps by: the id an app's manifest names,
/// and the name people see. An app without one shows under All only.
pub const CATEGORIES: [(&str, &str); 6] =
    [("games", "Games"), ("entertainment", "Entertainment"), ("tools", "Tools"), ("finance", "Finance"), ("social", "Social"), ("education", "Education")];

pub fn valid_category(category: &str) -> bool {
    category.is_empty() || CATEGORIES.iter().any(|(id, _)| *id == category)
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub about: String,
    pub icon: String,
    #[serde(default)]
    pub screenshots: Vec<String>,
    #[serde(default)]
    pub servers: Vec<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
    /// One of `CATEGORIES`, or empty.
    #[serde(default)]
    pub category: String,
    /// Best played with a game controller: the app's page says so, and the
    /// wallet asks for one as the app opens.
    #[serde(default, rename = "bestWithController")]
    pub best_with_controller: bool,
    /// How its leaderboards rank scores (see `app_scores`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leaderboard: Option<crate::app_scores::Spec>,
    /// The oldest Orien Wallet it runs in, such as "1.11.0".
    #[serde(default, rename = "minWallet", skip_serializing_if = "Option::is_none")]
    pub min_wallet: Option<String>,
}

/// An app's developer as Discover shows them: their profile's name and
/// picture (under /api/market/images/), and its id to open it.
#[derive(Serialize, Debug, Clone)]
pub struct Developer {
    pub id: i64,
    pub name: String,
    pub picture: Option<String>,
}

/// An app as Discover shows it.
#[derive(Serialize, Debug, Clone)]
pub struct Listed {
    pub id: String,
    pub name: String,
    pub description: String,
    pub about: String,
    pub version: String,
    pub servers: Vec<String>,
    pub permissions: Vec<String>,
    /// Its category: the one Orien set for it, else its manifest's.
    pub category: String,
    #[serde(rename = "bestWithController")]
    pub best_with_controller: bool,
    /// Who made it: the Orien Network account that submitted it, if known.
    pub developer: Option<Developer>,
    pub icon: String,
    pub screenshots: Vec<String>,
    /// The package's BLAKE3 hash and size, which the wallet checks.
    pub hash: String,
    pub size: u64,
    pub updated: u64,
    /// The founder's signature over this version (see `app_signing`), and
    /// the key it's by: wallets install only signed versions.
    pub signature: Option<String>,
    pub signer: Option<String>,
    /// The oldest Orien Wallet it runs in: a wallet older than this shows
    /// "Update Orien Wallet to Add" (from 1.11) or doesn't see it at all.
    #[serde(rename = "minWallet", skip_serializing_if = "Option::is_none")]
    pub min_wallet: Option<String>,
}

/// A version's three numbers, for comparing.
fn numbers(version: &str) -> (u64, u64, u64) {
    let mut parts = version.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0), parts.next().unwrap_or(0))
}

/// The first Orien Wallet that understands `minWallet` (it says its version
/// when it asks for Discover, and labels apps it's too old for). Wallets
/// before it say only "orien-wallet": they never see an app that needs this
/// version or later, so they never add or update into one they can't run.
const FIRST_AWARE: (u64, u64, u64) = (1, 11, 0);

/// Whether this request comes from a wallet too old to know `minWallet`,
/// and so must not be offered `listed`.
fn hidden_from(user_agent: &str, listed: &Listed) -> bool {
    user_agent == "orien-wallet" && listed.min_wallet.as_deref().is_some_and(|v| numbers(v) >= FIRST_AWARE)
}

fn valid_id(id: &str) -> bool {
    (3..=40).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
        && !id.ends_with('-')
}

fn valid_version(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.len() <= 6 && p.bytes().all(|b| b.is_ascii_digit()))
}

/// A server as an https or wss origin, nothing more.
fn valid_server(server: &str) -> bool {
    url::Url::parse(server).is_ok_and(|url| {
        matches!(url.scheme(), "https" | "wss") && url.host_str().is_some() && url.path() == "/" && url.query().is_none()
    }) && !server.ends_with('/')
}

/// A file name inside a package: no going up, no hidden files, no
/// backslashes, nothing absolute.
fn safe_path(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && !name.starts_with('/')
        && !name.contains('\\')
        && name.split('/').all(|part| !part.is_empty() && part != "." && part != ".." && !part.starts_with('.'))
}

/// A package checked from top to bottom: its manifest, its files and its
/// icon. Returns the manifest and every file, by name.
pub fn check(zipped: &[u8]) -> Result<(Manifest, Vec<(String, Vec<u8>)>)> {
    ensure!(zipped.len() as u64 <= MOST_ZIPPED, "the package is over 50 MB");
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zipped)).context("that isn't a zip file")?;
    ensure!(archive.len() <= MOST_FILES, "the package has over {MOST_FILES} files");
    let mut files = Vec::new();
    let mut total = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        // macOS adds these to zips it makes: not part of the app.
        if name.starts_with("__MACOSX/") || name.ends_with("/.DS_Store") || name == ".DS_Store" {
            continue;
        }
        ensure!(safe_path(&name), "the package has a file name that isn't allowed: {name}");
        ensure!(!entry.is_symlink(), "the package has a link, which isn't allowed: {name}");
        // Counted as it unzips: the size a zip gives for a file can be wrong.
        let left = MOST_UNZIPPED - total;
        let mut bytes = Vec::with_capacity(entry.size().min(left).min(1 << 20) as usize);
        (&mut entry).take(left + 1).read_to_end(&mut bytes)?;
        total += bytes.len() as u64;
        ensure!(total <= MOST_UNZIPPED, "the package is over 150 MB unzipped");
        files.push((name, bytes));
    }
    let manifest_bytes = files.iter().find(|(n, _)| n == "orien-app.json").map(|(_, b)| b).context("the package has no orien-app.json at its top")?;
    let manifest: Manifest = serde_json::from_slice(manifest_bytes).context("orien-app.json isn't valid")?;
    ensure!(valid_id(&manifest.id), "the id must be 3 to 40 lowercase letters, digits and dashes");
    ensure!(!manifest.name.trim().is_empty() && manifest.name.chars().count() <= 30, "the name must be 1 to 30 characters");
    ensure!(valid_version(&manifest.version), "the version must look like 1.0.0");
    ensure!(
        !manifest.description.trim().is_empty() && manifest.description.chars().count() <= 80,
        "the description must be one line of up to 80 characters"
    );
    ensure!(manifest.about.chars().count() <= 4000, "about is up to 4,000 characters");
    ensure!(manifest.servers.len() <= 20 && manifest.servers.iter().all(|s| valid_server(s)), "each server must be an https:// or wss:// address with nothing after the name, such as https://api.example.com");
    ensure!(manifest.permissions.iter().all(|p| PERMISSIONS.contains(&p.as_str())), "permissions can be signIn, pay, leaderboard, folder and pet");
    if let Some(leaderboard) = &manifest.leaderboard {
        leaderboard.check()?;
    }
    if let Some(wallet) = &manifest.min_wallet {
        ensure!(valid_version(wallet), "minWallet must be an Orien Wallet version, such as 1.11.0");
    }
    ensure!(
        valid_category(&manifest.category),
        "the category must be one of {}",
        CATEGORIES.iter().map(|(id, _)| *id).collect::<Vec<_>>().join(", ")
    );
    ensure!(files.iter().any(|(n, _)| n == "index.html"), "the package has no index.html at its top");
    // The icon: there, an image, square, big enough.
    let icon = files.iter().find(|(n, _)| *n == manifest.icon).map(|(_, b)| b).context("the icon named in orien-app.json isn't in the package")?;
    ensure!(icon.len() as u64 <= MOST_ICON, "the icon is over 1 MB");
    let _slot = crate::images::slot()?;
    let (width, height) = crate::images::size(icon).context("the icon must be a PNG, JPEG or WebP picture")?;
    ensure!(width == height, "the icon must be square");
    ensure!(width >= ICON_SIDE, "the icon must be at least {ICON_SIDE}×{ICON_SIDE} pixels");
    ensure!(
        (1..=MOST_SCREENSHOTS).contains(&manifest.screenshots.len()),
        "add 1 to {MOST_SCREENSHOTS} screenshots, so people can see the app before adding it"
    );
    for shot in &manifest.screenshots {
        let bytes = files.iter().find(|(n, _)| n == shot).map(|(_, b)| b).with_context(|| format!("the screenshot {shot} isn't in the package"))?;
        crate::images::size(bytes).with_context(|| format!("the screenshot {shot} isn't a picture"))?;
    }
    Ok((manifest, files))
}

impl Store {
    pub(crate) fn create_app_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS mini_apps (
                id TEXT PRIMARY KEY, manifest TEXT NOT NULL, version TEXT NOT NULL, hash TEXT NOT NULL,
                size INTEGER NOT NULL, live INTEGER NOT NULL DEFAULT 1, created INTEGER NOT NULL, updated INTEGER NOT NULL
            );",
        )?;
        // The category Orien set for an app, over its manifest's: added later.
        let has: bool = self.db.query_row("SELECT COUNT(*) FROM pragma_table_info('mini_apps') WHERE name = 'category'", [], |r| r.get::<_, i64>(0))? > 0;
        if !has {
            self.db.execute_batch("ALTER TABLE mini_apps ADD COLUMN category TEXT")?;
        }
        Ok(())
    }

    /// Sets an app's category in Discover, over its manifest's; empty puts
    /// it back to the manifest's.
    pub fn app_set_category(&self, id: &str, category: &str) -> Result<()> {
        ensure!(valid_category(category), "that isn't a category");
        let set = (!category.is_empty()).then_some(category);
        let changed = self.db.execute("UPDATE mini_apps SET category = ?2 WHERE id = ?1", params![id, set])?;
        ensure!(changed == 1, "no app {id}");
        Ok(())
    }

    /// The apps people can add, by name.
    pub fn apps_live(&self) -> Result<Vec<Listed>> {
        let mut query = self.db.prepare(&format!("{LISTED} WHERE m.live = 1"))?;
        let mut apps: Vec<Listed> = query.query_map([], listed_row)?.filter_map(|row| row.ok()).flatten().collect();
        apps.sort_by_key(|a| a.name.to_lowercase());
        Ok(apps)
    }

    fn app_live(&self, id: &str) -> Result<Option<Listed>> {
        Ok(self
            .db
            .query_row(&format!("{LISTED} WHERE m.id = ?1 AND m.live = 1"), [id], listed_row)
            .optional()?
            .flatten())
    }

    fn app_save(&self, m: &Manifest, hash: &str, size: u64) -> Result<()> {
        let at = crate::store::now();
        self.db.execute(
            "INSERT INTO mini_apps (id, manifest, version, hash, size, live, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?6)
             ON CONFLICT(id) DO UPDATE SET manifest = excluded.manifest, version = excluded.version, hash = excluded.hash,
                size = excluded.size, live = 1, updated = excluded.updated,
                signature = CASE WHEN version = excluded.version AND hash = excluded.hash THEN signature END,
                signer = CASE WHEN version = excluded.version AND hash = excluded.hash THEN signer END",
            params![m.id, serde_json::to_string(m)?, m.version, hash, size as i64, at],
        )?;
        Ok(())
    }

    /// Takes an app out of Discover at once; copies people added stop
    /// being offered updates.
    pub fn app_pull(&self, id: &str) -> Result<()> {
        let changed = self.db.execute("UPDATE mini_apps SET live = 0 WHERE id = ?1", [id])?;
        ensure!(changed == 1, "no app {id}");
        Ok(())
    }
}

/// An app as Discover lists it, with its developer's account beside it.
const LISTED: &str = "SELECT m.manifest, m.hash, m.size, m.updated, m.category, a.id, a.name, a.picture, m.signature, m.signer FROM mini_apps m \
     LEFT JOIN app_owners o ON o.app = m.id LEFT JOIN accounts a ON a.id = o.account";

fn listed_row(r: &rusqlite::Row) -> rusqlite::Result<Option<Listed>> {
    let manifest: String = r.get(0)?;
    let developer = match (r.get::<_, Option<i64>>(5)?, r.get::<_, Option<String>>(6)?) {
        (Some(id), Some(name)) => Some(Developer { id, name, picture: r.get::<_, Option<String>>(7)?.map(|p| format!("/api/market/images/{p}")) }),
        _ => None,
    };
    let Ok(m) = serde_json::from_str::<Manifest>(&manifest) else { return Ok(None) };
    let mut shown = listed(m, r.get(1)?, r.get::<_, i64>(2)? as u64, r.get::<_, i64>(3)? as u64, r.get(4)?, developer);
    shown.signature = r.get(8)?;
    shown.signer = r.get(9)?;
    Ok(Some(shown))
}

fn listed(m: Manifest, hash: String, size: u64, updated: u64, category: Option<String>, developer: Option<Developer>) -> Listed {
    let base = format!("/api/market/apps/{}/{}", m.id, m.version);
    Listed {
        developer,
        category: category.filter(|c| valid_category(c)).unwrap_or_else(|| m.category.clone()),
        best_with_controller: m.best_with_controller,
        icon: format!("{base}/asset/{}", m.icon),
        screenshots: m.screenshots.iter().map(|s| format!("{base}/asset/{s}")).collect(),
        id: m.id,
        name: m.name,
        description: m.description,
        about: m.about,
        version: m.version,
        servers: m.servers,
        permissions: m.permissions,
        hash,
        size,
        updated,
        signature: None,
        signer: None,
        min_wallet: m.min_wallet,
    }
}

/// Where versions are kept: `<data>/apps/<id>/<version>/package.zip`, with
/// the icon and screenshots beside it for Discover.
pub fn folder(data: &FsPath) -> PathBuf {
    data.join("apps")
}

/// Checks a package and publishes it: the version is kept as it is, and
/// becomes the one Discover offers.
pub fn publish(store: &Store, data: &FsPath, zipped: &[u8]) -> Result<Manifest> {
    keep(store, data, zipped, check(zipped)?)
}

/// Publishes a package that `check` has passed, giving what it found.
pub(crate) fn keep(store: &Store, data: &FsPath, zipped: &[u8], (manifest, files): (Manifest, Vec<(String, Vec<u8>)>)) -> Result<Manifest> {
    let dir = folder(data).join(&manifest.id).join(&manifest.version);
    if dir.exists() {
        let kept = std::fs::read(dir.join("package.zip")).unwrap_or_default();
        ensure!(kept == zipped, "version {} of {} was already published: give this one a new version", manifest.version, manifest.id);
    }
    std::fs::create_dir_all(dir.join("asset"))?;
    std::fs::write(dir.join("package.zip"), zipped)?;
    for wanted in std::iter::once(&manifest.icon).chain(manifest.screenshots.iter()) {
        if let Some((_, bytes)) = files.iter().find(|(n, _)| n == wanted) {
            let target = dir.join("asset").join(wanted);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(target, bytes)?;
        }
    }
    let hash = blake3::hash(zipped).to_hex().to_string();
    store.app_save(&manifest, &hash, zipped.len() as u64)?;
    Ok(manifest)
}

fn picture_kind(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "application/octet-stream",
    }
}

fn user_agent(headers: &axum::http::HeaderMap) -> &str {
    headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("").trim()
}

async fn list(State(app): State<Arc<App>>, headers: axum::http::HeaderMap) -> Result<Json<serde_json::Value>, Failure> {
    let mut apps = app.store().apps_live().map_err(crate::api::refused)?;
    apps.retain(|listed| !hidden_from(user_agent(&headers), listed));
    let categories: Vec<serde_json::Value> = CATEGORIES.iter().map(|(id, name)| json!({ "id": id, "name": name })).collect();
    Ok(Json(json!({ "apps": apps, "categories": categories })))
}

async fn one(State(app): State<Arc<App>>, Path(id): Path<String>, headers: axum::http::HeaderMap) -> Result<Json<serde_json::Value>, Failure> {
    match app.store().app_live(&id).map_err(crate::api::refused)? {
        Some(listed) if !hidden_from(user_agent(&headers), &listed) => Ok(Json(json!({ "app": listed }))),
        _ => Err(crate::api::refused(anyhow::anyhow!("no such app"))),
    }
}

fn kept_file(app: &App, id: &str, version: &str, inner: &str) -> Option<Vec<u8>> {
    if !valid_id(id) || !valid_version(version) || !safe_path(inner) {
        return None;
    }
    std::fs::read(folder(&app.data_dir()).join(id).join(version).join(inner)).ok()
}

async fn package(State(app): State<Arc<App>>, Path((id, version)): Path<(String, String)>) -> Response {
    match kept_file(&app, &id, &version, "package.zip") {
        Some(bytes) => (
            [(header::CONTENT_TYPE, "application/zip"), (header::CACHE_CONTROL, "public, max-age=31536000, immutable")],
            bytes,
        )
            .into_response(),
        None => axum::http::StatusCode::NOT_FOUND.into_response(),
    }
}

async fn asset(State(app): State<Arc<App>>, Path((id, version, name)): Path<(String, String, String)>) -> Response {
    match kept_file(&app, &id, &version, &format!("asset/{name}")) {
        Some(bytes) => (
            [
                (header::CONTENT_TYPE, picture_kind(&name)),
                (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
                (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
            ],
            bytes,
        )
            .into_response(),
        None => axum::http::StatusCode::NOT_FOUND.into_response(),
    }
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/apps", get(list))
        .route("/api/market/apps/{id}", get(one))
        .route("/api/market/apps/{id}/{version}/package.zip", get(package))
        .route("/api/market/apps/{id}/{version}/asset/{*name}", get(asset))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn icon(side: u32, height: u32) -> Vec<u8> {
        let picture = image::RgbaImage::from_pixel(side, height, image::Rgba([90, 200, 60, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn package(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, bytes) in files {
            out.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            out.write_all(bytes).unwrap();
        }
        out.finish().unwrap().into_inner()
    }

    fn manifest(icon: &str) -> Vec<u8> {
        json!({ "id": "demo", "name": "Demo", "version": "1.0.0", "description": "Tries things.", "icon": icon,
                "screenshots": ["shot.png"], "servers": ["https://api.example.com"], "permissions": ["pay"] })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn an_app_needing_a_newer_wallet_is_kept_from_older_ones() {
        let store = Store::in_memory().unwrap();
        let data = std::env::temp_dir().join(format!("orien-apps-min-{}", std::process::id()));
        let mut m: serde_json::Value = serde_json::from_slice(&manifest("icon.png")).unwrap();
        m["minWallet"] = json!("1.11.0");
        let zipped = package(&[("orien-app.json", m.to_string().into_bytes()), ("index.html", b"<p>hi</p>".to_vec()), ("icon.png", icon(512, 512)), ("shot.png", icon(800, 500))]);
        publish(&store, &data, &zipped).unwrap();
        let listed = &store.apps_live().unwrap()[0];
        assert_eq!(listed.min_wallet.as_deref(), Some("1.11.0"));
        assert!(hidden_from("orien-wallet", listed));
        assert!(!hidden_from("orien-wallet/1.11.0", listed));
        assert!(!hidden_from("Mozilla/5.0", listed));
        m["minWallet"] = json!("next");
        let zipped = package(&[("orien-app.json", m.to_string().into_bytes()), ("index.html", b"<p>hi</p>".to_vec()), ("icon.png", icon(512, 512)), ("shot.png", icon(800, 500))]);
        assert!(check(&zipped).unwrap_err().to_string().contains("minWallet"));
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_good_package_is_published_and_listed() {
        let store = Store::in_memory().unwrap();
        let data = std::env::temp_dir().join(format!("orien-apps-{}", std::process::id()));
        let zipped = package(&[("orien-app.json", manifest("icon.png")), ("index.html", b"<p>hi</p>".to_vec()), ("icon.png", icon(512, 512)), ("shot.png", icon(800, 500))]);
        let m = publish(&store, &data, &zipped).unwrap();
        assert_eq!(m.id, "demo");
        let apps = store.apps_live().unwrap();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].hash, blake3::hash(&zipped).to_hex().to_string());
        assert_eq!(apps[0].icon, "/api/market/apps/demo/1.0.0/asset/icon.png");
        // The same version can't change.
        let changed = package(&[("orien-app.json", manifest("icon.png")), ("index.html", b"<p>changed</p>".to_vec()), ("icon.png", icon(512, 512)), ("shot.png", icon(800, 500))]);
        assert!(publish(&store, &data, &changed).is_err());
        store.app_pull("demo").unwrap();
        assert!(store.apps_live().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_category_is_checked_and_orien_can_set_another() {
        let with = |category: &str| {
            let mut m: serde_json::Value = serde_json::from_slice(&manifest("icon.png")).unwrap();
            m["category"] = json!(category);
            package(&[("orien-app.json", m.to_string().into_bytes()), ("index.html", b"x".to_vec()), ("icon.png", icon(512, 512)), ("shot.png", icon(800, 500))])
        };
        let wrong = check(&with("casino")).unwrap_err().to_string();
        assert!(wrong.contains("category"), "{wrong}");
        let store = Store::in_memory().unwrap();
        let data = std::env::temp_dir().join(format!("orien-apps-cat-{}", std::process::id()));
        publish(&store, &data, &with("games")).unwrap();
        assert_eq!(store.apps_live().unwrap()[0].category, "games");
        assert!(!store.apps_live().unwrap()[0].best_with_controller);
        assert!(store.apps_live().unwrap()[0].developer.is_none());
        store.db.execute("INSERT INTO accounts (name, handle, email, picture, created) VALUES ('Ada', 'ada', 'ada@example.com', 'p.jpg', 0)", []).unwrap();
        let ada = store.db.last_insert_rowid();
        store.db.execute("INSERT INTO app_owners (app, account, created) VALUES ('demo', ?1, 0)", [ada]).unwrap();
        let dev = store.apps_live().unwrap()[0].developer.clone().unwrap();
        assert_eq!((dev.name.as_str(), dev.picture.as_deref()), ("Ada", Some("/api/market/images/p.jpg")));
        store.app_set_category("demo", "tools").unwrap();
        assert_eq!(store.apps_live().unwrap()[0].category, "tools");
        store.app_set_category("demo", "").unwrap();
        assert_eq!(store.apps_live().unwrap()[0].category, "games");
        assert!(store.app_set_category("demo", "casino").is_err());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn an_app_can_ask_for_the_persons_orien_but_not_for_what_isnt_there() {
        let with = |permission: &str| {
            let mut m: serde_json::Value = serde_json::from_slice(&manifest("icon.png")).unwrap();
            m["permissions"] = json!(["signIn", permission]);
            package(&[("orien-app.json", m.to_string().into_bytes()), ("index.html", b"x".to_vec()), ("icon.png", icon(512, 512)), ("shot.png", icon(800, 500))])
        };
        assert!(check(&with("pet")).is_ok());
        let unknown = check(&with("messages")).unwrap_err().to_string();
        assert!(unknown.contains("permissions can be signIn, pay, leaderboard, folder and pet"), "{unknown}");
    }

    #[test]
    fn packages_without_a_proper_icon_or_with_unsafe_files_are_refused() {
        let base = |extra: (&str, Vec<u8>), icon_bytes: Vec<u8>| {
            package(&[("orien-app.json", manifest("icon.png")), ("index.html", b"x".to_vec()), ("icon.png", icon_bytes), ("shot.png", icon(800, 500)), extra])
        };
        let small = check(&base(("a.txt", vec![1]), icon(256, 256))).unwrap_err().to_string();
        assert!(small.contains("at least 512"), "{small}");
        let oblong = check(&base(("a.txt", vec![1]), icon(600, 512))).unwrap_err().to_string();
        assert!(oblong.contains("square"), "{oblong}");
        let no_icon = check(&package(&[("orien-app.json", manifest("missing.png")), ("index.html", b"x".to_vec())])).unwrap_err().to_string();
        assert!(no_icon.contains("icon"), "{no_icon}");
        let climbing = check(&base(("../evil.js", vec![1]), icon(512, 512))).unwrap_err().to_string();
        assert!(climbing.contains("isn't allowed"), "{climbing}");
        assert!(check(&base(("a.txt", vec![1]), icon(512, 512))).is_ok());
    }

    #[test]
    fn a_package_is_measured_by_what_it_unzips_to_not_what_it_says() {
        let big = vec![0u8; MOST_UNZIPPED as usize + 10];
        let mut zipped = package(&[("orien-app.json", manifest("icon.png")), ("index.html", b"x".to_vec()), ("big.bin", big)]);
        // The size `big.bin` says it has, in the zip's directory and before
        // the file, made small.
        let claimed = (MOST_UNZIPPED as u32 + 10).to_le_bytes();
        let places: Vec<usize> = (0..zipped.len() - 4).filter(|&i| zipped[i..i + 4] == claimed).collect();
        assert!(!places.is_empty());
        for place in places {
            zipped[place..place + 4].copy_from_slice(&5u32.to_le_bytes());
        }
        assert_eq!(zip::ZipArchive::new(std::io::Cursor::new(&zipped)).unwrap().by_name("big.bin").unwrap().size(), 5);
        let error = check(&zipped).unwrap_err().to_string();
        assert!(error.contains("150 MB unzipped"), "{error}");
    }
}
