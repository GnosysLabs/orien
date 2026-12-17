//! Nexus. Public feeds share a bounded cache. A board is private to its owner.
//! Never forward client-supplied symbols, locations or URLs to providers.
use crate::{
    api::{Answer, App, Failure},
    store::now,
};
use anyhow::{Result, ensure};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Query, State},
    http::HeaderMap,
    response::IntoResponse,
    routing::get,
};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, UNIX_EPOCH},
};

pub(crate) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/nexus", get(feeds))
        .route("/api/market/me/nexus", get(load).post(save))
        .layer(DefaultBodyLimit::max(8192))
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Board {
    tiles: Vec<String>,
    stars: Vec<u64>,
    cities: Vec<String>,
    clocks: Vec<String>,
    alerts: Vec<Alert>,
    fahrenheit: bool,
    // Older boards have no preference. The wallet defaults to Xendris.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    orn_source: Option<OrnSource>,
    // Absent uses the starter channel. An explicit empty list follows nobody.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    youtube: Option<Vec<String>>,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum OrnSource {
    Xendris,
    Orien,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Alert {
    coin: u64,
    above: bool,
    usd: f64,
    fired: bool,
}

fn unique<T: Eq + std::hash::Hash>(items: &[T]) -> bool {
    items.iter().collect::<HashSet<_>>().len() == items.len()
}
fn city(name: &str) -> Option<&'static City> {
    CITIES.iter().find(|c| c.0 == name)
}
const EXTRA: &[&str] = &[
    "earth",
    "moon",
    "sunrise",
    "daylight",
    "heatmap",
    "converter",
    "village",
    "pet",
    "validators",
    "activity",
    "goals",
    "rss",
    "hacker",
    "countdowns",
    "system",
    "internet",
    "bookmarks",
];

impl Board {
    fn valid(&self) -> bool {
        unique(&self.tiles)
            && self.tiles.first().is_some_and(|v| v == "orn")
            && self.tiles.iter().all(|t| {
                matches!(
                    t.as_str(),
                    "orn"
                        | "watch"
                        | "top"
                        | "alerts"
                        | "network"
                        | "mining"
                        | "staking"
                        | "rays"
                        | "weather"
                        | "crypto"
                        | "news"
                        | "clocks"
                        | "youtube"
                ) || EXTRA.contains(&t.as_str())
            })
            && self.youtube.as_ref().is_none_or(|channels| {
                channels.len() <= 12
                    && unique(channels)
                    && channels.iter().all(|id| {
                        id.len() == 24
                            && id.starts_with("UC")
                            && id
                                .bytes()
                                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
                    })
            })
            && self.stars.len() <= 100
            && unique(&self.stars)
            && self.stars.iter().all(|&id| id > 0 && id <= u32::MAX as u64)
            && !self.cities.is_empty()
            && self.cities.len() <= 2
            && unique(&self.cities)
            && !self.clocks.is_empty()
            && self.clocks.len() <= 8
            && unique(&self.clocks)
            && self
                .cities
                .iter()
                .chain(&self.clocks)
                .all(|c| city(c).is_some())
            && self.alerts.len() <= 3
            && self
                .alerts
                .iter()
                .all(|a| a.coin > 0 && a.coin <= u32::MAX as u64 && a.usd.is_finite() && a.usd > 0.)
    }
}
#[derive(Deserialize)]
struct Update {
    revision: u32,
    board: Board,
}

#[derive(Deserialize)]
struct Layout {
    layout: Option<u8>,
}

async fn load(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Query(version): Query<Layout>,
) -> Answer {
    let user = app.signed_in(&headers)?;
    let row = app
        .store()
        .db
        .query_row(
            "SELECT revision,board FROM nexus_boards WHERE account=?1",
            [user],
            |r| Ok((r.get::<_, u32>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(anyhow::Error::from)?;
    let (revision, board) = row.unwrap_or((0, "null".into()));
    let mut board: Value = serde_json::from_str(&board).map_err(anyhow::Error::from)?;
    // Older wallets index their icon table using every returned tile.
    if version.layout != Some(2) {
        if let Some(tiles) = board.get_mut("tiles").and_then(Value::as_array_mut) {
            tiles.retain(|t| !EXTRA.contains(&t.as_str().unwrap_or_default()));
        }
    }
    Ok(Json(json!({"revision":revision,"board":board})).into_response())
}
async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Query(version): Query<Layout>,
    Json(mut update): Json<Update>,
) -> Answer {
    let user = app.signed_in(&headers)?;
    if !update.board.valid() {
        return Err(Failure::Refused("Invalid Nexus board".into()));
    }
    let store = app.store();
    if version.layout != Some(2) && update.revision > 0 {
        let previous: Option<String> = store
            .db
            .query_row(
                "SELECT board FROM nexus_boards WHERE account=?1 AND revision=?2",
                (user, update.revision),
                |row| row.get(0),
            )
            .optional()
            .map_err(anyhow::Error::from)?;
        if let Some(data) = previous {
            let old: Board = serde_json::from_str(&data).map_err(anyhow::Error::from)?;
            for (index, tile) in old.tiles.into_iter().enumerate() {
                if EXTRA.contains(&tile.as_str()) && !update.board.tiles.contains(&tile) {
                    update
                        .board
                        .tiles
                        .insert(index.min(update.board.tiles.len()), tile);
                }
            }
        }
    }
    let data = serde_json::to_string(&update.board).map_err(anyhow::Error::from)?;
    let changed = if update.revision == 0 {
        store.db.execute(
            "INSERT OR IGNORE INTO nexus_boards VALUES (?1,1,?2)",
            (user, data),
        )
    } else {
        store.db.execute(
            "UPDATE nexus_boards SET board=?2,revision=revision+1 WHERE account=?1 AND revision=?3",
            (user, data, update.revision),
        )
    }
    .map_err(anyhow::Error::from)?;
    Ok(Json(json!({"saved":changed==1,"revision":u64::from(update.revision)+1})).into_response())
}

// Fixed forecast locations also keep cache keys finite. Longitude follows latitude.
type City = (&'static str, &'static str, f64, f64);
const CITIES: &[City] = &[
    ("Amsterdam", "Europe/Amsterdam", 52.37, 4.90),
    ("Athens", "Europe/Athens", 37.98, 23.73),
    ("Auckland", "Pacific/Auckland", -36.85, 174.76),
    ("Bangkok", "Asia/Bangkok", 13.76, 100.50),
    ("Beijing", "Asia/Shanghai", 39.90, 116.41),
    ("Berlin", "Europe/Berlin", 52.52, 13.41),
    ("Bogotá", "America/Bogota", 4.71, -74.07),
    (
        "Buenos Aires",
        "America/Argentina/Buenos_Aires",
        -34.60,
        -58.38,
    ),
    ("Cairo", "Africa/Cairo", 30.04, 31.24),
    ("Cape Town", "Africa/Johannesburg", -33.92, 18.42),
    ("Chicago", "America/Chicago", 41.88, -87.63),
    ("Dallas", "America/Chicago", 32.78, -96.80),
    ("Delhi", "Asia/Kolkata", 28.61, 77.21),
    ("Denver", "America/Denver", 39.74, -104.99),
    ("Dubai", "Asia/Dubai", 25.20, 55.27),
    ("Dublin", "Europe/Dublin", 53.35, -6.26),
    ("Hanoi", "Asia/Ho_Chi_Minh", 21.03, 105.85),
    ("Hong Kong", "Asia/Hong_Kong", 22.32, 114.17),
    ("Honolulu", "Pacific/Honolulu", 21.31, -157.86),
    ("Istanbul", "Europe/Istanbul", 41.01, 28.98),
    ("Jakarta", "Asia/Jakarta", -6.21, 106.85),
    ("Kyiv", "Europe/Kyiv", 50.45, 30.52),
    ("Lagos", "Africa/Lagos", 6.52, 3.38),
    ("Lisbon", "Europe/Lisbon", 38.72, -9.14),
    ("London", "Europe/London", 51.51, -0.13),
    ("Los Angeles", "America/Los_Angeles", 34.05, -118.24),
    ("Madrid", "Europe/Madrid", 40.42, -3.70),
    ("Manila", "Asia/Manila", 14.60, 120.98),
    ("Melbourne", "Australia/Melbourne", -37.81, 144.96),
    ("Mexico City", "America/Mexico_City", 19.43, -99.13),
    ("Miami", "America/New_York", 25.76, -80.19),
    ("Moscow", "Europe/Moscow", 55.76, 37.62),
    ("Mumbai", "Asia/Kolkata", 19.08, 72.88),
    ("Nairobi", "Africa/Nairobi", -1.29, 36.82),
    ("New York", "America/New_York", 40.71, -74.01),
    ("Oslo", "Europe/Oslo", 59.91, 10.75),
    ("Paris", "Europe/Paris", 48.86, 2.35),
    ("Phoenix", "America/Phoenix", 33.45, -112.07),
    ("Rome", "Europe/Rome", 41.90, 12.50),
    ("San Francisco", "America/Los_Angeles", 37.77, -122.42),
    ("São Paulo", "America/Sao_Paulo", -23.55, -46.63),
    ("Seattle", "America/Los_Angeles", 47.61, -122.33),
    ("Seoul", "Asia/Seoul", 37.57, 126.98),
    ("Singapore", "Asia/Singapore", 1.35, 103.82),
    ("Stockholm", "Europe/Stockholm", 59.33, 18.07),
    ("Sydney", "Australia/Sydney", -33.87, 151.21),
    ("Taipei", "Asia/Taipei", 25.03, 121.57),
    ("Tokyo", "Asia/Tokyo", 35.68, 139.69),
    ("Toronto", "America/Toronto", 43.65, -79.38),
    ("Vancouver", "America/Vancouver", 49.28, -123.12),
    ("Warsaw", "Europe/Warsaw", 52.23, 21.01),
    ("Zurich", "Europe/Zurich", 47.38, 8.54),
];

#[derive(Default)]
struct Cached {
    value: Value,
    fetched: u64,
    expires: u64,
    retry: u64,
    loading: bool,
}
static CACHE: LazyLock<Mutex<HashMap<String, Cached>>> = LazyLock::new(Default::default);
static WEATHER: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
static CLIENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .max_redirects(0)
        .user_agent("OrienWallet/2.0 (https://orien.network)")
        .build()
        .new_agent()
});

#[derive(Deserialize, Default)]
#[serde(default)]
struct Feeds {
    markets: bool,
    news: bool,
    first: String,
    second: String,
    directory: bool,
}

async fn feeds(Query(q): Query<Feeds>) -> Answer {
    let mut out = json!({});
    if q.directory {
        out["cities"] = json!(CITIES.iter().map(|c| (c.0, c.1)).collect::<Vec<_>>());
    }
    if q.markets {
        // Keep price and trade history independent: an empty tape or a slow
        // history response should never hide a good quote.
        out["xendris"] = cached("xendris", || {
            let data = get_json("https://xendris.com/api/public/v1/summary")?;
            Ok((xendris_quote(&data)?, 15))
        });
        out["xendris_trades"] = cached("xendris_trades", || {
            let data = get_json("https://xendris.com/api/public/v1/trades/ORN_USDT")?;
            Ok((xendris_trades(&data)?, 15))
        });
        out["markets"] = cached("markets", quotes);
        let history = HISTORY.lock().unwrap();
        if let Some(rows) = out
            .pointer_mut("/markets/data/coins")
            .and_then(Value::as_array_mut)
        {
            for row in rows {
                if let Some(line) = row["id"].as_u64().and_then(|id| history.lines.get(&id)) {
                    row["line"] = line.clone();
                }
            }
        }
    }
    if q.news {
        out["bitcoin"] = cached("bitcoin", || headlines("bitcoinops.org", "/feed.xml"));
        out["ethereum"] = cached("ethereum", || {
            headlines("blog.ethereum.org", "/en/feed.xml")
        });
    }
    for name in [&q.first, &q.second] {
        if let Some(location) = city(name) {
            out["weather"][name] = cached(name, move || forecast(location));
        }
    }
    Ok(Json(out).into_response())
}

// Return immediately, even on a cold start. One refresh per key, retaining old
// data with its original timestamp if an upstream times out or returns junk.
fn cached(key: &str, fetch: impl FnOnce() -> Result<(Value, u64)> + Send + 'static) -> Value {
    let mut cache = CACHE.lock().unwrap();
    let entry = cache.entry(key.to_owned()).or_default();
    let t = now();
    if !entry.loading && t >= entry.retry && t >= entry.expires {
        entry.loading = true;
        let key = key.to_owned();
        tokio::spawn(async move {
            let _permit = if city(&key).is_some() {
                WEATHER.acquire().await.ok()
            } else {
                None
            };
            let result = tokio::task::spawn_blocking(fetch).await;
            let mut cache = CACHE.lock().unwrap();
            let entry = cache.get_mut(&key).unwrap();
            entry.loading = false;
            if let Ok(Ok((value, ttl))) = result {
                entry.value = value;
                entry.fetched = now();
                entry.expires = now() + ttl;
            } else {
                entry.retry = now() + 60;
                eprintln!("Nexus: failed to refresh {key}: {result:?}");
            }
        });
    }
    json!({"data":entry.value,"at":entry.fetched,"loading":entry.loading,"stale":t>=entry.expires})
}

fn get_json(url: &str) -> Result<Value> {
    Ok(CLIENT
        .get(url)
        .call()?
        .body_mut()
        .with_config()
        .limit(2_000_000)
        .read_json()?)
}
fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|v| v.is_finite())
}
// Xendris public v1: only ORN/USDT, volume in base units, time in ms.
// A zero bid or ask means the book has no orders on that side.
fn xendris_quote(data: &Value) -> Result<Value> {
    let pair = data
        .as_array()
        .into_iter()
        .flatten()
        .find(|row| {
            row["trading_pairs"] == "ORN_USDT"
                && row["base_currency"] == "ORN"
                && row["quote_currency"] == "USDT"
        })
        .ok_or_else(|| anyhow::anyhow!("no ORN/USDT summary"))?;
    let positive = |field: &str| number(&pair[field]).filter(|n| *n > 0.);
    let price = positive("last_price").ok_or_else(|| anyhow::anyhow!("invalid ORN price"))?;
    Ok(json!({
        "last": price, "bid": positive("highest_bid"), "ask": positive("lowest_ask"),
        "volume": number(&pair["base_volume"]).filter(|n| *n >= 0.),
        "change": number(&pair["price_change_percent_24h"])
    }))
}

fn xendris_trades(data: &Value) -> Result<Value> {
    let rows = data
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("no ORN trades array"))?;
    // Limit the wallet payload independently of the exchange's daily limit.
    let trades: Vec<_> = rows
        .iter()
        .filter_map(|row| {
            let time = row["timestamp"]
                .as_u64()
                .filter(|t| (1_000_000_000_000..10_000_000_000_000).contains(t))?;
            let price = number(&row["price"]).filter(|n| *n > 0.)?;
            let orn = number(&row["base_volume"]).filter(|n| *n > 0.)?;
            Some(json!({"time": time, "price": price, "orn": orn}))
        })
        .take(120)
        .collect();
    ensure!(rows.is_empty() || !trades.is_empty());
    Ok(json!(trades))
}

fn coin(v: &Value) -> Option<Value> {
    let id = v["id"].as_str()?.parse::<u32>().ok()?;
    let price = number(&v["price_usd"])?;
    let symbol = v["symbol"].as_str()?;
    if price <= 0. || symbol.is_empty() || symbol.len() > 24 {
        return None;
    }
    Some(json!({
        "id": id, "name": v["name"].as_str()?, "symbol": symbol,
        "rank": v["rank"].as_u64()?, "price": price,
        "hour": number(&v["percent_change_1h"]),
        "day": number(&v["percent_change_24h"]),
        "week": number(&v["percent_change_7d"]),
        "cap": number(&v["market_cap_usd"]),
        "volume": number(&v["volume_24h_usd"])
    }))
}

fn quotes() -> Result<(Value, u64)> {
    let data = get_json("https://api.coinlore.net/api/v2/tickers/?start=0&limit=100")?;
    let coins: Vec<_> = data["data"]
        .as_array()
        .into_iter()
        .flatten()
        .take(100)
        .filter_map(coin)
        .collect();
    ensure!(!coins.is_empty() && data["meta"]["synced_at"].is_string());
    history(coins.iter().filter_map(|c| c["id"].as_u64()).collect());
    Ok((
        json!({"coins":coins,"synced":data["meta"]["synced_at"]}),
        60,
    ))
}

#[derive(Default)]
struct History {
    next: u64,
    lines: HashMap<u64, Value>,
}
static HISTORY: LazyLock<Mutex<History>> = LazyLock::new(Default::default);
// Warm a single shared set of daily closes, never one request per user's star.
fn history(ids: Vec<u64>) {
    let mut history = HISTORY.lock().unwrap();
    if now() < history.next {
        return;
    }
    history.next = now() + 86400;
    history.lines.retain(|id, _| ids.contains(id));
    tokio::spawn(async move {
        let mut failures = 0;
        for id in ids {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let result = tokio::task::spawn_blocking(move || {
                get_json(&format!(
                    "https://api.coinlore.net/api/v2/coin/ohlcv/?coin={id}&limit=7"
                ))
            })
            .await;
            if let Ok(Ok(ohlc)) = result {
                let mut points: Vec<_> = ohlc["data"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|c| Some((c["time"].as_str()?, number(&c["close"])?)))
                    .take(7)
                    .collect();
                points.sort_by_key(|p| p.0);
                if points.len() >= 2 {
                    HISTORY.lock().unwrap().lines.insert(
                        id,
                        json!(points.into_iter().map(|p| p.1).collect::<Vec<_>>()),
                    );
                    failures = 0;
                    continue;
                }
            }
            failures += 1;
            if failures >= 4 {
                HISTORY.lock().unwrap().next = now() + 3600;
                break;
            }
        }
    });
}
fn forecast(location: &City) -> Result<(Value, u64)> {
    let mut response = CLIENT
        .get(format!(
            "https://api.met.no/weatherapi/locationforecast/2.0/compact?lat={}&lon={}",
            location.2, location.3
        ))
        .call()?;
    let expires = response
        .headers()
        .get("expires")
        .and_then(|v| httpdate::parse_http_date(v.to_str().ok()?).ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |t| t.as_secs());
    let data: Value = response
        .body_mut()
        .with_config()
        .limit(2_000_000)
        .read_json()?;
    let hours: Vec<_> = data["properties"]["timeseries"]
        .as_array()
        .into_iter()
        .flatten()
        .take(240)
        .filter_map(|v| {
            let d = &v["data"];
            let symbol = ["next_1_hours", "next_6_hours", "next_12_hours"]
                .iter()
                .find_map(|k| d[*k]["summary"]["symbol_code"].as_str());
            Some(json!([
                v["time"].as_str()?,
                number(&d["instant"]["details"]["air_temperature"])?,
                symbol.unwrap_or("")
            ]))
        })
        .collect();
    ensure!(!hours.is_empty());
    Ok((json!(hours), expires.saturating_sub(now()).max(1800)))
}

fn headlines(host: &str, path: &str) -> Result<(Value, u64)> {
    let xml = CLIENT
        .get(format!("https://{host}{path}"))
        .call()?
        .body_mut()
        .with_config()
        .limit(3_000_000)
        .read_to_string()?;
    Ok((parse_news(&xml, host)?, 300))
}
fn parse_news(xml: &str, host: &str) -> Result<Value> {
    let doc = roxmltree::Document::parse(xml)?;
    let items: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("entry") || n.has_tag_name("item"))
        .filter_map(|n| {
            let tag = |t: &str| n.children().find(|c| c.has_tag_name(t));
            let link = tag("link")?;
            let url = url::Url::parse(link.attribute("href").or_else(|| link.text())?).ok()?;
            if url.scheme() != "https"
                || url.host_str() != Some(host)
                || !url.path().starts_with("/en/")
                || url.port().is_some()
            {
                return None;
            }
            let title = tag("title")?.text()?.trim();
            let date = tag("published").or_else(|| tag("pubDate"))?.text()?;
            if title.is_empty() || title.len() > 500 {
                return None;
            }
            Some(json!({"title":title,"url":url.as_str(),"date":date}))
        })
        .take(12)
        .collect();
    ensure!(!items.is_empty());
    Ok(json!(items))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn xendris_uses_only_orn_usdt_and_never_displays_empty_orders_as_zero() {
        let data = json!([
            {"trading_pairs":"BTC_USDT","last_price":60000},
            {"trading_pairs":"ORN_USDT","base_currency":"ORN","quote_currency":"USDT",
             "last_price":0.006,"lowest_ask":"0.007","highest_bid":0,"base_volume":90,
             "quote_volume":0.54,"price_change_percent_24h":-1.25}
        ]);
        let q = xendris_quote(&data).unwrap();
        assert_eq!(
            q,
            json!({"last":0.006,"ask":0.007,"bid":null,"volume":90.0,"change":-1.25})
        );
        assert!(xendris_quote(&json!([data[0]])).is_err());
        let trades = json!([{"timestamp":1797430654192_u64,"price":"0.006","base_volume":"4.25"}]);
        assert_eq!(xendris_trades(&trades).unwrap()[0]["orn"], 4.25);
        assert!(xendris_trades(&json!([{"price":"oops"}])).is_err());
    }
    #[test]
    fn free_board_limits() {
        let mut board = Board {
            tiles: vec!["orn".into(), "network".into()],
            stars: vec![90],
            cities: vec!["London".into()],
            clocks: vec!["Tokyo".into()],
            alerts: vec![],
            fahrenheit: false,
            orn_source: None,
            youtube: None,
        };
        assert!(board.valid());
        board.tiles.push("youtube".into());
        board.youtube = Some(vec!["UCyzIILxPmYH94f15MBIXHog".into()]);
        assert!(board.valid());
        board.youtube = Some(vec!["https://example.org".into()]);
        assert!(!board.valid());
        board.youtube = Some(vec![]);
        assert!(board.valid());
        board.cities.push("Tokyo".into());
        assert!(board.valid());
        board.cities.push("Paris".into());
        assert!(!board.valid());
        board.cities.pop();
        board.tiles.push("network".into());
        assert!(!board.valid());
        board.tiles.pop();
        board.alerts = (0..4)
            .map(|_| Alert {
                coin: 90,
                above: true,
                usd: 100.,
                fired: false,
            })
            .collect();
        assert!(!board.valid());
        board.alerts.pop();
        assert!(board.valid());
    }
    #[test]
    fn headlines_keep_only_publisher_links() {
        let xml = r#"<feed><entry><title>A &amp; B</title><link href="https://bitcoinops.org/en/a"/><published>2026</published></entry><entry><title>Wrong</title><link href="https://elsewhere.org/en/"/><published>2026</published></entry></feed>"#;
        let data = parse_news(xml, "bitcoinops.org").unwrap();
        assert_eq!(data.as_array().unwrap().len(), 1);
        assert_eq!(data[0]["title"], "A & B");
    }
}
