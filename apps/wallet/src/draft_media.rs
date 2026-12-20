//! Private review files travel over the native Market session. Neither the
//! cookie nor a shareable access URL is handed to the webview.
use std::{io::Read, sync::OnceLock, time::Duration};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraftMedia {
    viewer: u64,
    id: String,
    revision: u64,
    n: u32,
    file: String,
}

impl DraftMedia {
    pub fn read(self, cookie: &str) -> Result<tauri::ipc::Response, &'static str> {
        let Self {
            viewer,
            id,
            revision,
            n,
            file,
        } = self;
        let mime = match file.as_str() {
            "large.mp4" | "small.mp4" => "video/mp4",
            "still.jpg" | "wide.jpg" | "square.jpg" => "image/jpeg",
            "wide.webp" | "square.webp" => "image/webp",
            _ => return Err("invalid"),
        };
        if viewer == 0
            || revision == 0
            || !(1..=999).contains(&n)
            || id.len() != 17
            || !id.starts_with('c')
            || !id.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("invalid");
        }
        static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
        let response = AGENT.get_or_init(|| ureq::AgentBuilder::new()
            .redirects(0).timeout(Duration::from_secs(60)).build())
            .get(&format!("https://orien.network/api/market/collectables/media/drafts/{viewer}/{id}/{revision}/{n}/{file}"))
            .set("Cookie", &format!("orien_market={cookie}"))
            .call().map_err(|_| "unavailable")?;
        if response.status() != 200 || response.content_type() != mime {
            return Err("unavailable");
        }
        const MAX: u64 = 64 * 1024 * 1024;
        let mut bytes = Vec::new();
        response
            .into_reader()
            .take(MAX + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "unavailable")?;
        if bytes.is_empty() || bytes.len() as u64 > MAX {
            return Err("unavailable");
        }
        Ok(tauri::ipc::Response::new(bytes))
    }
}
