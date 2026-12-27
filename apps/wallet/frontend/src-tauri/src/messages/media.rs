use super::{Network, Result, check_session, decode};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{io::Read, time::Duration};
use tauri::AppHandle;

#[tauri::command]
pub async fn save_postcard(app: AppHandle, generation: u64, png: String) -> Result<bool> {
    export(app, generation, png, true).await
}

#[tauri::command]
pub async fn save_image(app: AppHandle, generation: u64, data: String) -> Result<bool> {
    export(app, generation, data, false).await
}

async fn export(app: AppHandle, generation: u64, data: String, postcard: bool) -> Result<bool> {
    tauri::async_runtime::spawn_blocking(move || {
        check_session(app.clone(), generation)?;
        let (ext, bytes) = crate::image_export::decode(&data)?;
        if postcard && !bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") {
            return Err("invalid");
        }
        let title = if postcard { "Orienverse" } else { "Orien" };
        let name = format!("{title}.{ext}");
        #[cfg(target_os = "ios")]
        {
            let caption = if postcard { title } else { "" };
            app.run_on_main_thread(move || crate::ios::share_file(caption, Some(&bytes), &name))
                .map_err(|_| "unavailable")?;
        }
        #[cfg(desktop)]
        {
            use tauri_plugin_dialog::DialogExt;
            let extensions: &[&str] = if ext == "jpg" {
                &["jpg", "jpeg"]
            } else {
                &[ext]
            };
            let Some(file) = app
                .dialog()
                .file()
                .set_file_name(name)
                .add_filter(ext.to_ascii_uppercase(), extensions)
                .blocking_save_file()
            else {
                return Ok(false);
            };
            let path = file.into_path().map_err(|_| "invalid")?;
            if !path
                .extension()
                .is_some_and(|suffix| extensions.iter().any(|e| suffix.eq_ignore_ascii_case(e)))
            {
                return Err("invalid");
            }
            check_session(app, generation)?;
            std::fs::write(path, bytes).map_err(|_| "unavailable")?;
        }
        Ok(true)
    })
    .await
    .map_err(|_| "unavailable")?
}

pub(crate) fn photo_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

// Picked files are re-encoded by the composer; a GIF is sent whole. No file paths reach this command.
pub(super) fn upload(network: &Network, data: &str) -> Result<Value> {
    let (gif, encoded) = match data.strip_prefix("data:image/gif;base64,") {
        Some(encoded) => (true, encoded),
        None => (
            false,
            data.strip_prefix("data:image/jpeg;base64,")
                .ok_or("invalid")?,
        ),
    };
    if encoded.len() > 12 * 1024 * 1024 {
        return Err("invalid");
    }
    let bytes = STANDARD.decode(encoded).map_err(|_| "invalid")?;
    let kind = if gif {
        bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")
    } else {
        bytes.starts_with(&[0xff, 0xd8, 0xff])
    };
    if bytes.len() > 8 * 1024 * 1024 || !kind {
        return Err("invalid");
    }
    decode(
        network
            .request("POST", "community/pictures")
            .send_bytes(&bytes),
        true,
    )
}

fn from_klipy(url: &str) -> bool {
    url.len() <= 500
        && url
            .strip_prefix("https://")
            .and_then(|rest| rest.split_once('/'))
            .and_then(|(host, _)| host.strip_prefix("static")?.strip_suffix(".klipy.com"))
            .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gif {
    id: String,
    url: String,
    preview: String,
    width: u32,
    height: u32,
}

impl Gif {
    pub(super) fn valid(&self) -> bool {
        (1..=40).contains(&self.id.len())
            && from_klipy(&self.url)
            && from_klipy(&self.preview)
            && (1..=4000).contains(&self.width)
            && (1..=4000).contains(&self.height)
    }

    fn pick(item: &Value) -> Option<Self> {
        let pick = |size: &str| {
            ["webp", "gif"].into_iter().find_map(|format| {
                let file = &item["file"][size][format];
                let url = file["url"].as_str().filter(|url| from_klipy(url))?;
                Some((
                    url.to_string(),
                    u32::try_from(file["width"].as_u64()?).ok()?,
                    u32::try_from(file["height"].as_u64()?).ok()?,
                ))
            })
        };
        let (url, width, height) = pick("md").or_else(|| pick("hd"))?;
        let preview = pick("sm").map(|p| p.0).unwrap_or_else(|| url.clone());
        let id = item["id"].as_u64().map(|n| n.to_string()).or_else(|| {
            item["id"]
                .as_str()
                .or_else(|| item["slug"].as_str())
                .map(String::from)
        })?;
        let gif = Self {
            id,
            url,
            preview,
            width,
            height,
        };
        gif.valid().then_some(gif)
    }
}

// Like 1.x, contact KLIPY from this device. Never send an Orien cookie off-site.
pub(super) fn gifs(network: &Network, term: &str, page: u32) -> Result<Value> {
    if !(1..=1000).contains(&page) || term.chars().count() > 100 {
        return Err("invalid");
    }
    super::guard_words(term)?;
    let credentials = network.get("community/gifs/key")?;
    let key = credentials["key"]
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        })
        .ok_or("unavailable")?;
    let mode = if term.trim().is_empty() {
        "trending"
    } else {
        "search"
    };
    let mut request = network
        .agent
        .get(&format!("https://api.klipy.com/api/v1/{key}/gifs/{mode}"))
        .query("page", &page.to_string())
        .query("per_page", "24")
        .query("content_filter", "high")
        .query(
            "customer_id",
            credentials["customer_id"].as_str().unwrap_or(""),
        );
    if mode == "search" {
        request = request.query("q", term.trim());
    }
    let answer = serde_json::from_reader::<_, Value>(
        request
            .call()
            .map_err(|_| "unavailable")?
            .into_reader()
            .take(5 * 1024 * 1024),
    )
    .map_err(|_| "unavailable")?;
    let data = &answer["data"];
    let gifs: Vec<Gif> = data["data"]
        .as_array()
        .ok_or("unavailable")?
        .iter()
        .filter_map(Gif::pick)
        .collect();
    let more = data["has_next"]
        .as_bool()
        .or_else(|| answer["has_next"].as_bool())
        .unwrap_or(gifs.len() >= 24);
    Ok(json!({"gifs":gifs,"next":more.then_some(page+1)}))
}

// Never load arbitrary images embedded in text or follow redirects.
#[tauri::command]
pub async fn chat_picture(app: AppHandle, generation: u64, name: String) -> Result<String> {
    check_session(app.clone(), generation)?;
    let url = if from_klipy(&name) {
        name
    } else if photo_name(&name) {
        format!("https://orien.network/api/market/images/{name}")
    } else {
        return Err("invalid");
    };
    let data = tauri::async_runtime::spawn_blocking(move || public_picture(&url))
        .await
        .map_err(|_| "unavailable")?;
    check_session(app, generation)?;
    data
}

// Callers select an allowed public endpoint. No account cookie or redirects.
pub(crate) fn public_picture(url: &str) -> Result<String> {
    const LIMIT: u64 = 8 * 1024 * 1024;
    // Shared so pictures reuse open connections (no cookies are ever stored).
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    let agent = AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(12))
            .user_agent(concat!("orien-wallet/", env!("CARGO_PKG_VERSION")))
            .build()
    });
    let response = agent.get(url).call().map_err(|_| "unavailable")?;
    if response.status() != 200 {
        return Err("unavailable");
    }
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "unavailable")?;
    if bytes.len() as u64 > LIMIT {
        return Err("invalid");
    }
    let kind = if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        "jpeg"
    } else if bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]) {
        "png"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(&b"WEBP"[..]) {
        "webp"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "gif"
    } else {
        return Err("invalid");
    };
    Ok(format!(
        "data:image/{kind};base64,{}",
        STANDARD.encode(bytes)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn media_stays_on_known_hosts() {
        assert!(from_klipy("https://static.klipy.com/a.gif"));
        assert!(from_klipy("https://static2.klipy.com/a.webp"));
        assert!(!from_klipy("https://static.klipy.com@other.example/a.gif"));
        assert!(!from_klipy("https://static.klipy.com.other.example/a.gif"));
        assert!(photo_name("a-1.png"));
        assert!(!photo_name("../profile"));
    }
}
