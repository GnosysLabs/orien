//! Public YouTube uploads for Nexus. No wallet headers, Network cookies or arbitrary URLs.
type Result<T> = std::result::Result<T, &'static str>;
use serde_json::{Value, json};
use std::{io::Read, time::Duration};

fn id(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

fn get(path: &str, limit: u64) -> Result<String> {
    let response = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(12))
        .redirects(0)
        .build()
        .get(&format!("https://www.youtube.com/{path}"))
        .call()
        .map_err(|err| match err {
            ureq::Error::Status(404, _) => "not-found",
            _ => "unavailable",
        })?;
    if response.status() != 200 {
        return Err("unavailable");
    }
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(limit)
        .read_to_end(&mut bytes)
        .map_err(|_| "unavailable")?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

// Discover the advertised RSS identifier once per handle. Never follow returned URLs.
fn channel_id(input: &str) -> Result<String> {
    if input.starts_with("UC") && id(input, 24) {
        return Ok(input.to_owned());
    }
    let handle = input.strip_prefix('@').ok_or("invalid")?;
    if handle.is_empty()
        || handle.chars().count() > 60
        || !handle
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '·'))
    {
        return Err("invalid");
    }
    let page = get(input, 2_000_000)?;
    page.split_once("/feeds/videos.xml?channel_id=")
        .and_then(|(_, rest)| rest.split('"').next())
        .filter(|value| value.starts_with("UC") && id(value, 24))
        .map(str::to_owned)
        .ok_or("not-found")
}

fn field<'a>(node: roxmltree::Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.children()
        .find(|n| n.is_element() && n.tag_name().name() == name)?
        .text()
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn parse(xml: &str, channel: &str) -> Result<Value> {
    let doc = roxmltree::Document::parse(xml).map_err(|_| "unavailable")?;
    let root = doc.root_element();
    // YouTube sometimes omits UC from the feed-level ID, but includes it on entries.
    let owner = field(root, "channelId").ok_or("unavailable")?;
    if !root.has_tag_name("feed") || (owner != channel && Some(owner) != channel.strip_prefix("UC"))
    {
        return Err("unavailable");
    }
    let title = field(root, "title").ok_or("unavailable")?;
    let videos: Vec<_> = root
        .children()
        .filter(|n| n.has_tag_name("entry"))
        .filter_map(|entry| {
            let video = field(entry, "videoId")?;
            if !id(video, 11) || field(entry, "channelId")? != channel {
                return None;
            }
            Some(json!({"id":video,"title":field(entry,"title")?,"date":field(entry,"published")?}))
        })
        .take(15)
        .collect();
    Ok(json!({"id":channel,"name":title,"videos":videos}))
}

pub fn uploads(input: &str) -> Result<Value> {
    let channel = channel_id(input)?;
    parse(
        &get(&format!("feeds/videos.xml?channel_id={channel}"), 512_000)?,
        &channel,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn channel_and_video_ids_stay_scoped() {
        let channel = "UCyzIILxPmYH94f15MBIXHog";
        for input in ["@../foo", "@", "https://example.org", "UC?x=y"] {
            assert_eq!(channel_id(input), Err("invalid"));
        }
        let feed = format!(
            "<feed xmlns:yt='test'><yt:channelId>{}</yt:channelId><title>ORIEN</title><entry><yt:channelId>{channel}</yt:channelId><yt:videoId>CN6bQx2AoDA</yt:videoId><published>2026-12-01</published><title>A &amp; B</title></entry></feed>",
            &channel[2..]
        );
        assert_eq!(
            parse(&feed, channel).unwrap()["videos"][0]["title"],
            "A & B"
        );
        assert_eq!(
            parse(&feed.replace("CN6bQx2AoDA", "../bad-link"), channel).unwrap()["videos"],
            json!([])
        );
        assert!(parse(&feed, "UCaaaaaaaaaaaaaaaaaaaaaa").is_err());
    }
}
