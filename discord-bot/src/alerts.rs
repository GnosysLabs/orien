//! Network alerts for the founder: a private #network-alerts channel that
//! only the server's owner and the bot can see, and an inbox on this
//! computer where the project's own services (the Market server first) hand
//! the bot a problem to post there. Problem reports from Orien Wallet go
//! the same way to a second private channel, #app-reports. The inbox
//! listens on 127.0.0.1 only and nginx never passes anything to it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use serde::Deserialize;
use serenity::all::{
    ChannelId, ChannelType, CreateAllowedMentions, CreateChannel, CreateMessage, MessageFlags, Nonce, PermissionOverwrite,
    PermissionOverwriteType, Permissions, RoleId,
};
use serenity::http::Http;
use tokio::sync::Mutex;

/// The channel's name, as Discord shows it.
pub const CHANNEL: &str = "network-alerts";

/// What the channel says it is for.
const TOPIC: &str = "Problems with the Orien network and its services, posted by the bot. Only the server's owner can see this channel.";

/// The channel for newly shared themes from the theme store, and what it is for.
pub const THEMES: &str = "new-themes";
const THEMES_TOPIC: &str =
    "Themes people share in Orien Wallet's theme store, posted by the bot as they come. Only the server's owner can see this channel.";

/// The channel for problem reports from Orien Wallet, and what it is for.
pub const REPORTS: &str = "app-reports";
const REPORTS_TOPIC: &str =
    "Problem reports people send from Orien Wallet, posted by the bot. Only the server's owner can see this channel.";

/// The longest alert posted; longer ones are cut.
const MOST: usize = 1800;

/// Alerts said at most once a day, however often they come, by how they
/// start. The Market says low OpenRouter credit again every few hours and
/// forgets it said it each time it restarts; the founder wants it once a day.
const DAILY: &[&str] = &["🔴 OpenRouter credit is low"];
const DAY: std::time::Duration = std::time::Duration::from_secs(86_400);

struct Inbox {
    http: Arc<Http>,
    /// The bot's state folder, where each channel's id is kept so a
    /// renamed channel is still found.
    state: Option<PathBuf>,
    /// The alerts channel, once found or made.
    channel: Mutex<Option<ChannelId>>,
    /// The problem reports channel, once found or made.
    reports: Mutex<Option<ChannelId>>,
    /// The new themes channel, once found or made.
    themes: Mutex<Option<ChannelId>>,
    /// When each `DAILY` alert was last posted, in seconds since 1970, kept
    /// in the state folder so a restart doesn't say it again.
    daily: Mutex<std::collections::HashMap<String, u64>>,
}

/// Where the `DAILY` alerts' last times are kept.
fn daily_file(state: Option<&Path>) -> Option<PathBuf> {
    state.map(|dir| dir.join("daily-alerts.json"))
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The `DAILY` prefix `text` starts with, if any.
fn daily_kind(text: &str) -> Option<&'static str> {
    DAILY.iter().copied().find(|prefix| text.starts_with(prefix))
}

/// Whether an alert last posted at `last` may be posted again at `now`.
fn daily_due(last: Option<u64>, now: u64) -> bool {
    last.is_none_or(|last| now.saturating_sub(last) >= DAY.as_secs())
}

/// The private alerts channel.
pub async fn channel(http: &Http, state: Option<&Path>) -> Result<ChannelId> {
    private_channel(http, CHANNEL, TOPIC, state).await
}

/// Where a private channel's id is kept, in the bot's state folder.
fn kept_id(state: Option<&Path>, name: &str) -> Option<PathBuf> {
    state.map(|dir| dir.join(format!("channel-{name}")))
}

/// A private channel: the one whose id was kept, so renaming it in Discord
/// changes nothing; else found by name (emoji and symbols aside) or by its
/// topic; else made once with only the owner and the bot able to see it.
/// Its id is kept for next time. Says which permission is missing when
/// Discord refuses.
async fn private_channel(http: &Http, name: &str, topic: &str, state: Option<&Path>) -> Result<ChannelId> {
    let guilds = http.get_guilds(None, None).await?;
    let [guild] = guilds.as_slice() else {
        bail!("the bot is in {} servers; it should be in exactly one", guilds.len());
    };
    let channels = guild.id.channels(http).await?;
    let file = kept_id(state, name);
    let keep = |id: ChannelId| {
        if let Some(file) = &file
            && let Err(error) = std::fs::write(file, id.get().to_string())
        {
            eprintln!("alerts: cannot keep #{name}'s id: {error}");
        }
        id
    };
    let kept = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| t.trim().parse::<u64>().ok());
    if let Some(id) = kept.map(ChannelId::new)
        && channels.contains_key(&id)
    {
        return Ok(id);
    }
    let text = |c: &&serenity::all::GuildChannel| c.kind == ChannelType::Text;
    if let Some(found) = channels.values().filter(text).find(|c| crate::bot::plain(&c.name) == name) {
        return Ok(keep(found.id));
    }
    if let Some(found) = channels.values().filter(text).find(|c| c.topic.as_deref() == Some(topic)) {
        return Ok(keep(found.id));
    }
    let owner = http.get_guild(guild.id).await?.owner_id;
    let me = http.get_current_user().await?.id;
    let see = Permissions::VIEW_CHANNEL | Permissions::READ_MESSAGE_HISTORY;
    let overwrites = vec![
        // @everyone's role has the server's own id.
        PermissionOverwrite { allow: Permissions::empty(), deny: Permissions::VIEW_CHANNEL, kind: PermissionOverwriteType::Role(RoleId::new(guild.id.get())) },
        PermissionOverwrite { allow: see, deny: Permissions::empty(), kind: PermissionOverwriteType::Member(owner) },
        PermissionOverwrite {
            allow: see | Permissions::SEND_MESSAGES,
            deny: Permissions::empty(),
            kind: PermissionOverwriteType::Member(me),
        },
    ];
    let made = guild
        .id
        .create_channel(http, CreateChannel::new(name).kind(ChannelType::Text).topic(topic).permissions(overwrites))
        .await;
    match made {
        Ok(channel) => {
            eprintln!("alerts: made the private #{name}");
            Ok(keep(channel.id))
        }
        Err(error) if format!("{error}").contains("Missing Permissions") || format!("{error}").contains("Missing Access") => bail!(
            "Discord refused to make #{name}: in Server Settings → Roles, give the bot's role \"Manage Channels\" and \"Manage Roles\", then restart the bot ({error})"
        ),
        Err(error) => Err(error).context(format!("cannot make #{name}")),
    }
}

#[derive(Deserialize)]
struct Alert {
    text: String,
    nonce: Option<String>,
}

async fn alert(State(inbox): State<Arc<Inbox>>, Json(alert): Json<Alert>) -> Response {
    let text: String = alert.text.trim().chars().take(MOST).collect();
    if text.is_empty() {
        return (StatusCode::BAD_REQUEST, "an alert needs words").into_response();
    }
    let mut known = inbox.channel.lock().await;
    let channel = match *known {
        Some(channel) => channel,
        None => match channel(&inbox.http, inbox.state.as_deref()).await {
            Ok(channel) => *known.insert(channel),
            Err(error) => {
                eprintln!("alerts: {error:#}");
                return (StatusCode::BAD_GATEWAY, format!("{error:#}")).into_response();
            }
        },
    };
    drop(known);
    let daily = daily_kind(&text);
    if let Some(kind) = daily {
        let last = inbox.daily.lock().await.get(kind).copied();
        if !daily_due(last, now_secs()) {
            eprintln!("alerts: not posted, said less than a day ago: {}", text.lines().next().unwrap_or(""));
            return StatusCode::NO_CONTENT.into_response();
        }
    }
    // Nothing in an alert can ping anyone, and links show no card.
    let mut message = CreateMessage::new().content(&text).allowed_mentions(CreateAllowedMentions::new()).flags(MessageFlags::SUPPRESS_EMBEDS);
    if let Some(nonce) = alert.nonce {
        message = message.nonce(Nonce::String(nonce)).enforce_nonce(true);
    }
    match channel.send_message(&inbox.http, message).await {
        Ok(_) => {
            eprintln!("alerts: posted: {}", text.lines().next().unwrap_or(""));
            if let Some(kind) = daily {
                let mut times = inbox.daily.lock().await;
                times.insert(kind.to_string(), now_secs());
                if let Some(file) = daily_file(inbox.state.as_deref())
                    && let Err(error) = std::fs::write(&file, serde_json::to_string(&*times).unwrap_or_default())
                {
                    eprintln!("alerts: cannot keep when a daily alert was said: {error}");
                }
            }
            StatusCode::NO_CONTENT.into_response()
        }
        Err(error) => {
            // The channel may have been deleted: find or make it again next time.
            *inbox.channel.lock().await = None;
            eprintln!("alerts: could not post: {error}");
            (StatusCode::BAD_GATEWAY, format!("could not post: {error}")).into_response()
        }
    }
}

/// A problem report from Orien Wallet, for #app-reports. Its words are
/// never written to the log.
async fn report(State(inbox): State<Arc<Inbox>>, Json(alert): Json<Alert>) -> Response {
    post_in(&inbox, &inbox.reports, REPORTS, REPORTS_TOPIC, alert.text, false).await
}

/// A newly shared theme, for #new-themes. Its picture's link shows a preview.
async fn theme(State(inbox): State<Arc<Inbox>>, Json(alert): Json<Alert>) -> Response {
    post_in(&inbox, &inbox.themes, THEMES, THEMES_TOPIC, alert.text, true).await
}

/// Posts `text` in a private channel, found or made on first use. Nothing in
/// it can ping anyone; links show a card only with `cards`.
async fn post_in(inbox: &Inbox, slot: &Mutex<Option<ChannelId>>, name: &str, topic: &str, text: String, cards: bool) -> Response {
    let text: String = text.trim().chars().take(MOST).collect();
    if text.is_empty() {
        return (StatusCode::BAD_REQUEST, "nothing to post").into_response();
    }
    let mut known = slot.lock().await;
    let channel = match *known {
        Some(channel) => channel,
        None => match private_channel(&inbox.http, name, topic, inbox.state.as_deref()).await {
            Ok(channel) => *known.insert(channel),
            Err(error) => {
                eprintln!("#{name}: {error:#}");
                return (StatusCode::BAD_GATEWAY, format!("{error:#}")).into_response();
            }
        },
    };
    drop(known);
    let mut message = CreateMessage::new().content(&text).allowed_mentions(CreateAllowedMentions::new());
    if !cards {
        message = message.flags(MessageFlags::SUPPRESS_EMBEDS);
    }
    match channel.send_message(&inbox.http, message).await {
        Ok(_) => {
            eprintln!("#{name}: posted one");
            StatusCode::NO_CONTENT.into_response()
        }
        Err(error) => {
            *slot.lock().await = None;
            eprintln!("#{name}: could not post: {error}");
            (StatusCode::BAD_GATEWAY, format!("could not post: {error}")).into_response()
        }
    }
}

/// Makes sure the channel is there, then takes alerts on `listen` until the
/// bot stops.
pub async fn serve(http: Arc<Http>, listen: String, state: Option<PathBuf>) -> Result<()> {
    let first = match channel(&http, state.as_deref()).await {
        Ok(channel) => Some(channel),
        Err(error) => {
            eprintln!("alerts: {error:#}");
            None
        }
    };
    let daily = daily_file(state.as_deref())
        .and_then(|file| std::fs::read_to_string(file).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let inbox = Arc::new(Inbox {
        http,
        state,
        channel: Mutex::new(first),
        reports: Mutex::new(None),
        themes: Mutex::new(None),
        daily: Mutex::new(daily),
    });
    let app = axum::Router::new()
        .route("/alert", post(alert))
        .route("/report", post(report))
        .route("/theme", post(theme))
        .with_state(inbox);
    let listener = tokio::net::TcpListener::bind(&listen).await?;
    eprintln!("alerts: listening on {listen} for #{CHANNEL}");
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_credit_is_said_once_a_day() {
        assert_eq!(daily_kind("🔴 OpenRouter credit is low: $4.20 left."), Some("🔴 OpenRouter credit is low"));
        assert_eq!(daily_kind("🟢 OpenRouter credit is topped up: $50.00 left."), None);
        assert_eq!(daily_kind("🔴 Validator 3 isn't answering."), None);
        assert!(daily_due(None, 1_000_000));
        assert!(!daily_due(Some(1_000_000), 1_000_000 + 6 * 3600));
        assert!(daily_due(Some(1_000_000), 1_000_000 + 86_400));
    }
}
