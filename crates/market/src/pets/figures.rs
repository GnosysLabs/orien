//! The public figures the Discord bot looks up, plus Orien Exchange history.
//! Supply a snapshot even for casual conversation: a pet can bring up the
//! network without anyone asking. No model-selected URLs or account queries.

use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::api::App;
use crate::explorer::Overview;
use crate::store::{Store, now, orn};
use crate::validators::Directory;

const KEEP: Duration = Duration::from_secs(30);
const WAIT: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(crate) struct Live {
    network: Cache,
    validators: Cache,
}

#[derive(Default)]
struct Cache(Mutex<Option<(Instant, Value)>>);

impl Cache {
    fn read(&self, fetch: impl FnOnce() -> Option<Value>) -> Value {
        let mut kept = self.0.lock().unwrap();
        if let Some((at, data)) = kept.as_ref()
            && at.elapsed() < KEEP
        {
            return data.clone();
        }
        let data = fetch().unwrap_or(Value::Null);
        *kept = Some((Instant::now(), data.clone()));
        data
    }
}

/// Called from the blocking chat workers, always outside the store lock.
/// A slow validator probe can finish for the next chat without holding up
/// this one. Independent results let us keep the figures that did arrive.
pub(super) fn snapshot(app: &Arc<App>) -> Value {
    let (send, receive) = mpsc::channel();
    let started = Instant::now();
    let explorer = app.clone();
    let stats = send.clone();
    tokio::task::spawn_blocking(move || {
        let data = explorer.pet_live.network.read(|| {
            let view = explorer.explorer().overview(explorer.payments().as_ref()).ok()?;
            network(&view, now())
        });
        let _ = stats.send(("network", data));
    });
    let market = app.clone();
    tokio::task::spawn_blocking(move || {
        let data = market
            .pet_live
            .validators
            .read(|| market.validators().directory(&market).ok().map(|d| validators(&d)));
        let _ = send.send(("validators", data));
    });
    let mut figures = json!({
        "network": null,
        "validators": null,
        "orien_exchange": exchange(&app.store(), now()).ok(),
    });
    while let Ok((source, data)) = receive.recv_timeout(WAIT.saturating_sub(started.elapsed())) {
        figures[source] = data;
    }
    if let (Some(current), Some(listed)) = (figures["network"]["current_epoch"].as_u64(), figures["validators"]["epoch"].as_u64())
        && current != listed
    {
        figures["validators"] = Value::Null;
    }
    figures
}

/// The same three types of completed, publicly priced trades shown by
/// /api/market/swaps/history. A single aggregate covers every page.
fn exchange(store: &Store, at: u64) -> rusqlite::Result<Value> {
    store.db.query_row(
        "WITH trades AS (
             SELECT finished FROM swap_offers WHERE state = 'done' AND usd IS NOT NULL
             UNION ALL
             SELECT finished FROM funded_orders WHERE state = 'done' AND usd IS NOT NULL
             UNION ALL
             SELECT finished FROM book_parts WHERE state = 'done' AND usd IS NOT NULL
         )
         SELECT count(*) FILTER (WHERE finished > ?1 - 3600),
                count(*) FILTER (WHERE finished > ?1 - 86400), max(finished)
         FROM trades WHERE finished <= ?1",
        [at],
        |row| {
            let last = row.get::<_, Option<u64>>(2)?;
            Ok(json!({
                "published_trades_last_60_minutes": row.get::<_, u64>(0)?,
                "published_trades_last_24_hours": row.get::<_, u64>(1)?,
                "minutes_since_last_published_trade": last.map(|when| (at - when) / 60),
            }))
        },
    )
}

fn coins(units: &str) -> Option<String> {
    units.parse().ok().map(orn)
}

fn network(view: &Overview, at: u64) -> Option<Value> {
    // A responding but stuck validator can still report an old epoch.
    if view.epoch_started == 0 || view.epoch_started > at || at - view.epoch_started > view.epoch_seconds.saturating_add(300) {
        return None;
    }
    let latest = view.checkpoints.first().filter(|c| c.epoch.checked_add(1) == Some(view.epoch));
    let miners = view.miners.as_ref().filter(|m| m.epoch.checked_add(1) == Some(view.epoch));
    let speed = view.hashrate.as_ref().filter(|h| h.epoch.checked_add(1) == Some(view.epoch));
    let supply = view.supply.as_ref().map(|s| {
        let released = s.released.parse::<u64>().ok();
        let burned = s.burned.parse::<u64>().ok();
        json!({
            "total_orn": released.zip(burned).and_then(|(r, b)| r.checked_sub(b)).map(orn),
            "staked_orn": coins(&s.staked),
            "next_hour_orn": coins(&s.per_hour),
        })
    });
    Some(json!({
        "current_epoch": view.epoch,
        "latest_checkpoint": latest.map(|c| json!({
            "epoch": c.epoch, "payments": c.payments, "released_orn": coins(&c.released),
        })),
        "validators_in_committee": latest.map(|_| view.validators.len()),
        "validators_responding": latest.map(|_| view.validators.iter().filter(|v| v.up).count()),
        "share_difficulty": latest.and_then(|c| c.difficulty()),
        "hashrate": speed.map(|h| json!({"hashes_per_second": h.per_second.round(), "hours_averaged": h.hours})),
        "mining_wallets_paid_last_checkpoint": miners.map(|m| m.last_hour),
        "mining_wallets_paid_last_24_checkpoints": miners.filter(|m| m.hours == 24).map(|m| m.last_day),
        "supply": supply,
    }))
}

/// Only public staking fields. In particular skip profile text, photos,
/// wallet addresses, network addresses and free-form diagnostics.
fn validators(directory: &Directory) -> Value {
    let listed: Vec<Value> = directory
        .validators
        .iter()
        .map(|v| {
            let name = v
                .profile
                .as_ref()
                .and_then(|p| p["name"].as_str())
                .or_else(|| v.operator.as_ref()?.get("name")?.as_str());
            let failed: Vec<_> = v.checks.iter().filter(|c| !c.ok).map(|c| c.id).collect();
            json!({
                "name": name,
                "operator_orn": coins(&v.own_stake), "delegated_orn": coins(&v.staked_behind),
                "backers": v.backers, "room_orn": coins(&v.room),
                "commission_percent": v.commission_percent, "commission_set": v.commission_set, "commission_raise": v.raise,
                "vote_percent": v.vote_share.map(|s| (s * 1000.0).round() / 10.0),
                "agreed": v.agreed, "served": v.served, "version": v.release,
                "stakeable": v.stakeable, "failed_checks": failed,
            })
        })
        .collect();
    json!({
        "epoch": directory.epoch, "delegation_open": directory.open,
        "minimum_operator_stake_orn": coins(&directory.min_stake),
        "staking_directory": listed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exchange_counts_only_published_trades_in_each_window() {
        let store = Store::in_memory().unwrap();
        let seller = store.create_account("maya", "maya").unwrap().id;
        let buyer = store.create_account("sam", "sam").unwrap().id;
        let at = now();
        for (age, state, priced) in [(3600, "done", true), (86400, "done", true), (10, "open", true), (5, "done", false)] {
            let id = store.swap_done_for_tests(seller, buyer, 100, "sol", 10);
            store
                .db
                .execute(
                    "UPDATE swap_offers SET finished = ?1, state = ?2, usd = ?3 WHERE id = ?4",
                    rusqlite::params![at - age, state, priced.then_some(1.0), id],
                )
                .unwrap();
        }
        let quiet = exchange(&store, at).unwrap();
        assert_eq!(quiet["published_trades_last_60_minutes"], 0);
        assert_eq!(quiet["published_trades_last_24_hours"], 1);
        assert_eq!(quiet["minutes_since_last_published_trade"], 60);
        let id = store.swap_done_for_tests(seller, buyer, 100, "sol", 10);
        store.price_swap(id, 1.0).unwrap();
        assert_eq!(exchange(&store, now()).unwrap()["published_trades_last_60_minutes"], 1);
    }

    #[test]
    fn missing_or_lagging_mining_data_is_unknown() {
        let mut view = Overview {
            epoch: 40,
            epoch_started: 10000,
            epoch_seconds: 3600,
            mining: "RandomX".into(),
            validators: vec![],
            supply: None,
            hashrate: None,
            checkpoints: vec![],
            miners: Some(crate::explorer::Miners {
                epoch: 38,
                last_hour: 12,
                last_day: 25,
                hours: 23,
            }),
        };
        let data = network(&view, 10010).unwrap();
        assert!(data["mining_wallets_paid_last_checkpoint"].is_null());
        assert!(data["latest_checkpoint"].is_null());
        view.miners.as_mut().unwrap().epoch = 39;
        let fresh = network(&view, 10010).unwrap();
        assert_eq!(fresh["mining_wallets_paid_last_checkpoint"], 12);
        assert!(fresh["mining_wallets_paid_last_24_checkpoints"].is_null());
        assert!(network(&view, 15000).is_none());
    }
}
