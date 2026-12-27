//! Only the native picker chooses the destination. Preserve original bytes
//! (including animation) and derive the file extension from verified content.
use base64::{Engine, engine::general_purpose::STANDARD};

pub(crate) fn decode(data: &str) -> Result<(&'static str, Vec<u8>), &'static str> {
    const MAX: usize = 8 << 20;
    let (kind, payload) = data.split_once(',').ok_or("invalid")?;
    if payload.len() > MAX.div_ceil(3) * 4 {
        return Err("invalid");
    }
    let bytes = STANDARD.decode(payload).map_err(|_| "invalid")?;
    if bytes.len() > MAX {
        return Err("invalid");
    }
    let ext = match kind {
        "data:image/jpeg;base64" if bytes.starts_with(&[255, 216, 255]) => "jpg",
        "data:image/png;base64" if bytes.starts_with(b"\x89PNG\r\n\x1a\n") => "png",
        "data:image/gif;base64" if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") => {
            "gif"
        }
        "data:image/webp;base64"
            if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") =>
        {
            "webp"
        }
        _ => return Err("invalid"),
    };
    Ok((ext, bytes))
}
