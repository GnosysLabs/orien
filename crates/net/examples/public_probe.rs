//! Run off the validator network. Only the verified committee supplies targets.
//! Output one JSON snapshot on stdout. No wallet, signatures or server keys.
use orien_net::observation::{Observation, wallet_reply};
use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

// Market reads only Observation. The optional detail is for operators.
#[derive(serde::Serialize)]
struct Report {
    #[serde(flatten)]
    observation: Observation,
    failures: BTreeMap<String, &'static str>,
}

fn public(address: &str) -> bool {
    let Ok(addr) = address.parse::<SocketAddr>() else {
        return false;
    };
    match addr.ip() {
        IpAddr::V4(ip) => {
            let [a, b, _, _] = ip.octets();
            a != 0
                && a < 224
                && !ip.is_loopback()
                && !ip.is_private()
                && !ip.is_link_local()
                && !ip.is_documentation()
                && !(a == 100 && (64..128).contains(&b))
                && !(a == 198 && matches!(b, 18 | 19))
        }
        IpAddr::V6(ip) => ip.segments()[0] & 0xe000 == 0x2000 && !ip.is_multicast(),
    }
}

fn main() -> anyhow::Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("supply the public genesis file"))?;
    let genesis = orien_net::keys::load_genesis(std::path::Path::new(&path))?;
    // Only the observer owns the cache. A stale observer cannot cast a
    // failure vote as Market requires its own network and epoch.
    let client = match std::env::args_os().nth(2) {
        Some(path) => orien_net::client::Client::cached(&genesis, path.into(), &[]),
        None => orien_net::client::Client::new(&genesis),
    };
    client.follow();
    let committee = client.committee();
    let network = genesis.id();
    let observed_at = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let mut answers = BTreeMap::new();
    let mut failures = BTreeMap::new();
    std::thread::scope(|scope| {
        let probes: Vec<_> = committee
            .members()
            .iter()
            .filter(|m| public(&m.address))
            .map(|m| {
                (
                    &m.address,
                    scope.spawn(|| wallet_reply(&m.address, &network, Duration::from_secs(4))),
                )
            })
            .collect();
        for (address, probe) in probes {
            let result = probe.join().unwrap();
            if let Err(reason) = result {
                failures.insert(address.clone(), reason);
            }
            answers.insert(address.clone(), result.ok());
        }
    });
    println!(
        "{}",
        serde_json::to_string(&Report {
            observation: Observation {
                network: network.to_string(),
                epoch: committee.epoch(),
                observed_at,
                answers,
            },
            failures,
        })?
    );
    Ok(())
}
