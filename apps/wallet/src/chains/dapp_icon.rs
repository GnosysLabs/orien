//! Connected apps supply untrusted URLs. Keep the webview's image policy
//! closed and fetch only small, same-origin public images, without redirects.
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    io::Read,
    net::{IpAddr, ToSocketAddrs},
    time::Duration,
};
use tauri::Url;

fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [a, b, c, _] = v.octets();
            !v.is_private()
                && !v.is_loopback()
                && !v.is_link_local()
                && !v.is_documentation()
                && a != 0
                && a < 224
                && !(a == 100 && (64..128).contains(&b))
                && !(a == 198 && (18..20).contains(&b))
                && !(a == 192 && ((b == 0 && c == 0) || (b == 88 && c == 99)))
        }
        IpAddr::V6(v) => {
            let [a, b, ..] = v.segments();
            (0x2000..0x4000).contains(&a)
                && a != 0x2002
                && !(a == 0x2001 && (b <= 0x1ff || b == 0xdb8))
        }
    }
}

fn source(origin: &Url, icon: &str) -> Option<Url> {
    if icon.len() > 1024 {
        return None;
    }
    let url = origin.join(icon).ok()?;
    if url.scheme() != "https"
        || url.port().is_some()
        || url.origin() != origin.origin()
        || !url.username().is_empty()
        || url.password().is_some()
        || !url.domain()?.contains('.')
        || url.path().to_ascii_lowercase().ends_with(".svg")
    {
        return None;
    }
    Some(url)
}

pub(super) fn load(origin: &str, icons: &[String]) -> Option<String> {
    let origin = Url::parse(origin).ok()?;
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(4))
        .resolver(|addr: &str| Ok(addr.to_socket_addrs()?.filter(|s| public(s.ip())).collect()))
        .build();
    let mut tried = Vec::new();
    for path in icons
        .iter()
        .take(6)
        .map(String::as_str)
        .chain(["/favicon.png", "/apple-touch-icon.png", "/favicon.ico"])
    {
        let Some(url) = source(&origin, path) else {
            continue;
        };
        if tried.contains(&url) {
            continue;
        }
        if tried.len() == 4 {
            break;
        }
        tried.push(url.clone());
        let Ok(res) = agent.get(url.as_str()).call() else {
            continue;
        };
        let mut bytes = Vec::new();
        const MAX: u64 = 256 * 1024;
        if res
            .into_reader()
            .take(MAX + 1)
            .read_to_end(&mut bytes)
            .is_err()
            || bytes.len() as u64 > MAX
        {
            continue;
        }
        let kind = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            "png"
        } else if bytes.starts_with(b"\xff\xd8\xff") {
            "jpeg"
        } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            "webp"
        } else if bytes.starts_with(&[0, 0, 1, 0]) {
            "x-icon"
        } else {
            continue;
        };
        return Some(format!(
            "data:image/{kind};base64,{}",
            STANDARD.encode(bytes)
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_public_same_origin_icons() {
        let url = Url::parse("https://app.example.org").unwrap();
        assert!(source(&url, "/icon.png").is_some());
        for path in [
            "//other.example.org/icon.jpg",
            "data:image/svg+xml,foo",
            "file:///logo",
            "/image.svg",
            "http://app.example.org/",
        ] {
            assert!(source(&url, path).is_none());
        }
        for ip in [
            "127.0.0.1",
            "::1",
            "::ffff:10.0.0.1",
            "169.254.169.254",
            "fc00::1",
            "192.168.0.1",
            "100.64.0.1",
        ] {
            assert!(!public(ip.parse().unwrap()));
        }
    }
}
