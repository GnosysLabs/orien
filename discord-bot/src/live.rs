//! Live figures the helpers may look up while answering: the network's
//! mining numbers and supply, and the validators people stake behind, with
//! each one's stake, backers, commission and health. They come from the
//! same public answers the explorer and Orien Wallet's Staking screen read,
//! so nothing here is private, and nothing can be changed through it.
//!
//! The model is offered these as tools; it asks for one when a question
//! needs a number from right now, and gets back a short, plain summary in
//! whole ORN. Answers are kept for half a minute, so a busy chat asks the
//! site no more than twice a minute for each.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

/// Where the public answers are.
const SITE: &str = "https://orien.network";
/// How long an answer is kept.
const KEEP: Duration = Duration::from_secs(30);
/// Base units in one ORN.
const COIN: f64 = 1_000_000_000.0;

pub struct Live {
    client: reqwest::Client,
    kept: Mutex<Vec<(String, Instant, Value)>>,
}

/// The tools, as OpenRouter (OpenAI's format) takes them.
pub fn tools() -> Value {
    json!([
        {
            "type": "function",
            "function": {
                "name": "network_stats",
                "description": "Orien's live network figures: mining speed (hashrate), how many wallets mined in the last hour and day, share difficulty, the current hour (epoch) and how much ORN its checkpoint releases, and the supply (ORN in existence, the cap). Use it for any question about how the network or mining is doing right now.",
                "parameters": { "type": "object", "properties": {}, "additionalProperties": false }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "validators",
                "description": "Every validator people can stake behind, live: its name, commission, its operator's own stake, the ORN staked behind it by others and by how many backers, its share of the vote, how many of the latest checkpoints it signed, its version, whether Orien Wallet offers it for staking right now, and any check it fails with the reason. Use it for any question about a validator by name (match names loosely: 'the hornets' is 'The hORNets'), about staking, or about validators in general.",
                "parameters": { "type": "object", "properties": {}, "additionalProperties": false }
            }
        }
    ])
}

/// Whole ORN, rounded for reading: "1,234,567" or "12.5".
fn orn(units: f64) -> String {
    let whole = units / COIN;
    let rounded = if whole >= 100.0 { whole.round() } else { (whole * 10.0).round() / 10.0 };
    let text = format!("{rounded}");
    let (int, frac) = text.split_once('.').map_or((text.as_str(), None), |(a, b)| (a, Some(b)));
    let mut grouped = String::new();
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 && ch != '-' {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    match frac {
        Some(frac) => format!("{grouped}.{frac}"),
        None => grouped,
    }
}

fn units(value: &Value) -> f64 {
    match value {
        Value::String(text) => text.parse().unwrap_or(0.0),
        Value::Number(number) => number.as_f64().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// A hashrate in words: "1.23 MH/s".
fn speed(per_second: f64) -> String {
    match per_second {
        s if s >= 1e9 => format!("{:.2} GH/s", s / 1e9),
        s if s >= 1e6 => format!("{:.2} MH/s", s / 1e6),
        s if s >= 1e3 => format!("{:.1} kH/s", s / 1e3),
        s => format!("{s:.0} H/s"),
    }
}

/// The network's figures, from /api/explorer/stats (amounts in whole ORN).
pub fn summarize_stats(stats: &Value) -> Value {
    let whole = |v: &Value| v.as_f64().map(|n| orn(n * COIN));
    json!({
        "hashrate": stats["hashrate"].as_f64().map(speed),
        "hashrate_averaged_over_hours": stats["hashrate_hours"],
        "wallets_that_mined_last_hour": stats["miners"],
        "wallets_that_mined_last_day": stats["miners_day"],
        "share_difficulty": stats["difficulty"],
        "current_hour_epoch": stats["epoch"],
        "latest_checkpoint": {
            "epoch": stats["latest"]["epoch"],
            "orn_released": whole(&stats["latest"]["released"]),
        },
        "supply": {
            "orn_in_existence": whole(&stats["supply"]["total"]),
            "orn_cap": whole(&stats["supply"]["max"]),
            "orn_released_each_hour": whole(&stats["supply"]["per_epoch"]),
        },
    })
}

/// The validators, from /api/market/validators.
pub fn summarize_validators(directory: &Value) -> Value {
    let list: Vec<Value> = directory["validators"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|v| {
            let name = v["profile"]["name"].as_str().or(v["operator"]["name"].as_str()).unwrap_or("(no name yet)");
            let failing: Vec<&str> = v["checks"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .filter(|check| check["ok"] == false)
                .filter_map(|check| check["says"].as_str())
                .collect();
            let own = units(&v["own_stake"]);
            let behind = units(&v["staked_behind"]);
            let mut entry = json!({
                "name": name,
                "commission": format!("{}%", v["commission_percent"].as_str().unwrap_or("?")),
                "operator_own_stake_orn": orn(own),
                "staked_behind_by_others_orn": orn(behind),
                "backers": v["backers"],
                "total_stake_orn": orn(own + behind),
                "room_left_orn": orn(units(&v["room"])),
                "share_of_the_vote": v["vote_share"].as_f64().map(|share| format!("{:.1}%", share * 100.0)),
                "signed_latest_checkpoints": format!("{} of {}", v["agreed"], v["served"]),
                "version": v["release"],
                "offered_for_staking_now": v["stakeable"],
                "failing_checks": failing,
                "address": v["account"],
            });
            if let Some(raise) = v["raise"].as_object() {
                entry["commission_rising"] = json!(format!("to {}% from hour {}", raise["percent"].as_str().unwrap_or("?"), raise["from_epoch"]));
            }
            entry
        })
        .collect();
    json!({
        "staking_open": directory["open"],
        "minimum_stake_orn": orn(units(&directory["min_stake"])),
        "newest_validator_version": directory["newest_release"],
        "validators": list,
        "explorer": "https://explorer.orien.network",
    })
}

impl Live {
    pub fn new(client: reqwest::Client) -> Live {
        Live { client, kept: Mutex::new(Vec::new()) }
    }

    async fn fetch(&self, path: &str) -> Result<Value> {
        if let Some((_, _, value)) = self.kept.lock().unwrap().iter().find(|(p, at, _)| p == path && at.elapsed() < KEEP) {
            return Ok(value.clone());
        }
        let response = self
            .client
            .get(format!("{SITE}{path}"))
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .with_context(|| format!("cannot reach {path}"))?;
        if !response.status().is_success() {
            bail!("{path} answered {}", response.status());
        }
        let value: Value = response.json().await.with_context(|| format!("{path} is not JSON"))?;
        let mut kept = self.kept.lock().unwrap();
        kept.retain(|(p, _, _)| p != path);
        kept.push((path.to_string(), Instant::now(), value.clone()));
        Ok(value)
    }

    /// Runs the tool `name`, giving what the model reads back.
    pub async fn call(&self, name: &str) -> String {
        let found = match name {
            "network_stats" => self.fetch("/api/explorer/stats").await.map(|v| summarize_stats(&v)),
            "validators" => self.fetch("/api/market/validators").await.map(|v| summarize_validators(&v)),
            _ => Err(anyhow::anyhow!("there is no lookup called {name}")),
        };
        match found {
            Ok(value) => value.to_string(),
            Err(error) => {
                eprintln!("live: {name}: {error:#}");
                json!({ "error": "The live figures can't be read right now. Say so, and point to https://explorer.orien.network." }).to_string()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_read_as_whole_orn() {
        assert_eq!(orn(1_234_567.0 * COIN), "1,234,567");
        assert_eq!(orn(12.46 * COIN), "12.5");
        assert_eq!(orn(0.0), "0");
        assert_eq!(speed(1_234_567.0), "1.23 MH/s");
    }

    #[test]
    fn a_validator_is_summed_up_in_plain_words() {
        let directory = json!({
            "open": true, "min_stake": "10000000000000", "newest_release": "1.12.0",
            "validators": [{
                "account": "ab12", "own_stake": "10000000000000", "staked_behind": "52500000000000", "backers": 14,
                "room": "150000000000000", "commission_percent": "5", "vote_share": 0.1234, "served": 24, "agreed": 23,
                "release": "1.12.0", "stakeable": false, "raise": { "from_epoch": 900, "percent": "7" },
                "profile": { "name": "The hORNets" },
                "checks": [{ "id": "reachable", "ok": true, "says": "fine" }, { "id": "current", "ok": false, "says": "It runs an older version." }]
            }]
        });
        let found = summarize_validators(&directory);
        let v = &found["validators"][0];
        assert_eq!(v["name"], "The hORNets");
        assert_eq!(v["total_stake_orn"], "62,500");
        assert_eq!(v["share_of_the_vote"], "12.3%");
        assert_eq!(v["signed_latest_checkpoints"], "23 of 24");
        assert_eq!(v["failing_checks"], json!(["It runs an older version."]));
        assert_eq!(v["commission_rising"], "to 7% from hour 900");
        assert_eq!(found["minimum_stake_orn"], "10,000");
    }

    #[test]
    fn network_figures_are_summed_up() {
        let stats = json!({ "hashrate": 2_500_000.0, "hashrate_hours": 6, "miners": 310, "miners_day": 900, "difficulty": 120000.0,
            "epoch": 700, "latest": { "epoch": 699, "released": 1000.0 }, "supply": { "total": 930943.87, "max": 100000000.0, "per_epoch": 1000.0 } });
        let found = summarize_stats(&stats);
        assert_eq!(found["hashrate"], "2.50 MH/s");
        assert_eq!(found["supply"]["orn_in_existence"], "930,944");
        assert_eq!(found["latest_checkpoint"]["orn_released"], "1,000");
    }
}
