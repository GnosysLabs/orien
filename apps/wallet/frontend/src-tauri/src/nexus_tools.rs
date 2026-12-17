//! Device-side Nexus sources. No account cookies, wallet headers or credentials.
use serde_json::{json, Value};
use std::{
    io::Read,
    net::{IpAddr, ToSocketAddrs},
    time::{Duration, Instant},
};
use tauri::Url;

#[derive(Debug, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Source {
    Places {
        query: String,
    },
    Weather {
        lat: f64,
        lon: f64,
    },
    Quakes,
    Hacker,
    Rss {
        url: String,
    },
    Ping,
    #[cfg(desktop)]
    System,
}

type Reply = Result<Value, &'static str>;

fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [a, b, c, _] = v.octets();
            !v.is_private()
                && !v.is_loopback()
                && !v.is_link_local()
                && !v.is_documentation()
                && a > 0
                && a < 224
                && !matches!(
                    (a, b, c),
                    (100, 64..=127, _) | (192, 0, 0) | (192, 88, 99) | (198, 18..=19, _)
                )
        }
        IpAddr::V6(v) => {
            let [a, b, ..] = v.segments();
            (0x2000..0x4000).contains(&a)
                && !matches!(
                    (a, b),
                    (0x2001, 0..=0x1ff | 0xdb8) | (0x2002, _) | (0x3fff, _)
                )
        }
    }
}

fn get(url: &str) -> ureq::Request {
    // Filter the addresses used by the actual socket, including after DNS changes.
    ureq::AgentBuilder::new()
        .try_proxy_from_env(false)
        .redirects(0)
        .timeout(Duration::from_secs(12))
        .resolver(|host: &str| {
            Ok(host
                .to_socket_addrs()?
                .filter(|a| public(a.ip()))
                .collect::<Vec<_>>())
        })
        .user_agent("OrienWallet-Nexus/1.0 (+https://orien.network)")
        .build()
        .get(url)
}

fn body(request: ureq::Request) -> Result<String, &'static str> {
    let response = request.call().map_err(|_| "Source unavailable")?;
    if response.status() != 200 {
        return Err("Use the final feed URL");
    }
    let mut text = String::new();
    response
        .into_reader()
        .take(2_000_001)
        .read_to_string(&mut text)
        .map_err(|_| "Invalid feed")?;
    if text.len() > 2_000_000 {
        return Err("Feed too large");
    }
    Ok(text)
}

fn stories(base: &Url, text: &str) -> Reply {
    let doc = roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            nodes_limit: 40000,
            ..Default::default()
        },
    )
    .map_err(|_| "Invalid RSS or Atom")?;
    let list = doc
        .descendants()
        .filter(|n| matches!(n.tag_name().name(), "item" | "entry"))
        .filter_map(|node| {
            let title = node
                .children()
                .find(|n| n.tag_name().name() == "title")?
                .text()?
                .trim();
            let link = node.children().find(|n| {
                n.tag_name().name() == "link"
                    && matches!(n.attribute("rel"), None | Some("alternate"))
            })?;
            let url = base
                .join(link.attribute("href").or_else(|| link.text())?.trim())
                .ok()?;
            if title.is_empty()
                || !matches!(url.scheme(), "http" | "https")
                || url.host_str().is_none()
                || !url.username().is_empty()
                || url.password().is_some()
                || url.as_str().len() > 2048
            {
                return None;
            }
            Some(json!({"title":title.chars().take(240).collect::<String>(),"url":url.as_str()}))
        })
        .take(25)
        .collect::<Vec<_>>();
    if list.is_empty() {
        return Err("No linked articles");
    }
    Ok(Value::Array(list))
}

impl Source {
    pub fn read(self) -> Reply {
        let request = match self {
            #[cfg(desktop)]
            Self::System => return system(),
            Self::Ping => {
                let start = Instant::now();
                body(get("https://orien.network/robots.txt"))?;
                return Ok(json!(start.elapsed().as_millis()));
            }
            Self::Hacker => {
                return Self::Rss {
                    url: "https://news.ycombinator.com/rss".into(),
                }
                .read()
            }
            Self::Rss { url } => {
                let base = Url::parse(&url).map_err(|_| "Invalid URL")?;
                if url.len() > 2048
                    || base.scheme() != "https"
                    || !base.username().is_empty()
                    || base.password().is_some()
                    || base.port().is_some()
                    || !base.domain().is_some_and(|s| {
                        s.contains('.') && !s.trim_end_matches('.').ends_with(".local")
                    })
                {
                    return Err("Use a public HTTPS feed");
                }
                return stories(&base, &body(get(base.as_str()))?);
            }
            Self::Quakes => {
                let data: Value = serde_json::from_str(&body(get(
                    "https://earthquake.usgs.gov/earthquakes/feed/v1.0/summary/2.5_day.geojson",
                ))?)
                .map_err(|_| "Invalid response")?;
                return Ok(Value::Array(data["features"].as_array().ok_or("Missing events")?.iter().take(500).map(|q|{
                    let p=&q["properties"];
                    let c=&q["geometry"]["coordinates"];
                    json!({"place":p["place"],"mag":p["mag"],"time":p["time"],"lat":c[1],"lon":c[0]})
                }).collect()));
            }
            Self::Places { query } => {
                if !(2..=120).contains(&query.trim().len()) {
                    return Err("Invalid search");
                }
                get("https://geocoding-api.open-meteo.com/v1/search")
                    .query("name", query.trim())
                    .query("count", "8")
            }
            Self::Weather { lat, lon } => {
                if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
                    return Err("Invalid coordinates");
                }
                get("https://api.open-meteo.com/v1/forecast")
                    .query("latitude",&format!("{lat:.4}")).query("longitude",&format!("{lon:.4}"))
                    .query("timezone","auto").query("timeformat","unixtime")
                    .query("current","temperature_2m,relative_humidity_2m,apparent_temperature,weather_code,wind_speed_10m,is_day")
                    .query("minutely_15","precipitation").query("forecast_minutely_15","10")
                    .query("hourly","temperature_2m,precipitation_probability,weather_code,is_day,wind_speed_10m,relative_humidity_2m")
                    .query("daily","temperature_2m_max,temperature_2m_min,weather_code,precipitation_probability_max,uv_index_max")
                    .query("forecast_days","7")
            }
        };
        serde_json::from_str(&body(request)?).map_err(|_| "Invalid response")
    }
}

#[cfg(desktop)]
fn system() -> Reply {
    use std::sync::{LazyLock, Mutex};
    use sysinfo::{Disks, Networks, System};
    static SAMPLE: LazyLock<Mutex<(System, Networks, Disks, Instant)>> = LazyLock::new(|| {
        Mutex::new((
            System::new(),
            Networks::new_with_refreshed_list(),
            Disks::new_with_refreshed_list(),
            Instant::now(),
        ))
    });
    let mut sample = SAMPLE.lock().map_err(|_| "Monitor unavailable")?;
    let (system, nets, disks, last) = &mut *sample;
    system.refresh_memory();
    system.refresh_cpu_usage();
    disks.refresh(true);
    nets.refresh(true);
    let elapsed = last.elapsed().as_secs_f64();
    *last = Instant::now();
    let exe = std::env::current_exe().map_err(|_| "Drive unavailable")?;
    let disk = disks
        .list()
        .iter()
        .filter(|d| exe.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len());
    let ready = (0.25..15.).contains(&elapsed);
    Ok(json!({
        "cpu":ready.then(||system.global_cpu_usage()),"memory":system.used_memory(),"total":system.total_memory(),
        "space":disk.map(|d|d.total_space()),"free":disk.map(|d|d.available_space()),
        "down":ready.then(||nets.iter().map(|(_,n)|n.received()).sum::<u64>() as f64/elapsed),
        "up":ready.then(||nets.iter().map(|(_,n)|n.transmitted()).sum::<u64>() as f64/elapsed)
    }))
}
