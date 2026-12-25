//! Tells people that a validator they staked behind stopped: it left the list,
//! or has been down for a day. Their ORN earn nothing from then on, and nobody
//! gives them back: they have to unstake them. Said to everyone, signed in to
//! Orien Network or not, whatever they chose about staking rewards.
//!
//! Orien Network only gives the public list of stopped validators. What this
//! computer's wallets have behind them is read from the network and compared
//! here, so no address is sent to Orien Network.
use crate::{Result, device, exchange_cmd::ai::in_language, messages::Network, profile::{GENESIS, Profile}, staking};
use orien_ledger::AccountId;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::ErrorKind,
    path::Path,
    time::Duration,
};
use tauri::AppHandle;

/// Late enough for the window to have sent the person's language.
const FIRST: Duration = Duration::from_secs(30);
const EVERY: Duration = Duration::from_secs(3600);
/// How soon again when something couldn't be read, such as with no internet.
const AGAIN: Duration = Duration::from_secs(600);

/// A validator that stopped with other people's ORN behind it.
struct Stop {
    id: u64,
    validator: AccountId,
    left: bool,
    name: Option<String>,
}

/// The stops in Orien Network's answer, without any this release has no words for.
fn listed(answer: &Value) -> Result<Vec<Stop>> {
    let stops = answer["stopped"].as_array().ok_or("unavailable")?;
    Ok(stops
        .iter()
        .filter_map(|stop| {
            Some(Stop {
                id: stop["id"].as_u64()?,
                validator: stop["validator"].as_str()?.parse().ok()?,
                left: match stop["why"].as_str()? {
                    "left" => true,
                    "down" => false,
                    _ => return None,
                },
                name: stop["name"].as_str().map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned),
            })
        })
        .collect())
}

/// What to say, and the stop it is about: each stop not told before of a
/// validator in `behind`, the ones this computer's wallets have ORN behind.
fn news(stops: &[Stop], behind: &BTreeSet<AccountId>, told: &BTreeSet<u64>) -> Vec<(u64, String)> {
    let mut said = told.clone();
    stops
        .iter()
        .filter(|stop| behind.contains(&stop.validator) && said.insert(stop.id))
        .map(|stop| {
            let text = match (&stop.name, stop.left) {
                (Some(name), true) => format!("{name} is no longer a validator. Your ORN behind it has stopped earning. Unstake it to stake elsewhere."),
                (Some(name), false) => format!("{name} has been down for a day. Your ORN behind it has stopped earning. Unstake it to stake elsewhere."),
                (None, true) => "A validator you staked behind has left. Your ORN there has stopped earning. Unstake it to stake elsewhere.".into(),
                (None, false) => "A validator you staked behind has been down for a day. Your ORN there has stopped earning. Unstake it to stake elsewhere.".into(),
            };
            (stop.id, text)
        })
        .collect()
}

/// The stops told before. A damaged file counts as none; one that can't be
/// read just now is an error, so nothing is said twice.
fn told_in(file: &Path) -> Result<BTreeSet<u64>> {
    match fs::read(file) {
        Ok(raw) => Ok(serde_json::from_slice(&raw).unwrap_or_default()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(BTreeSet::new()),
        Err(_) => Err("storage"),
    }
}

/// Which of `stopped` this computer's wallets have ORN behind, and whether
/// every wallet could be read. Needs no password: stakes are public records.
fn holdings(profile: &Profile, stopped: &BTreeSet<AccountId>) -> (BTreeSet<AccountId>, bool) {
    let client = profile.client();
    client.follow();
    let mut behind = BTreeSet::new();
    let mut complete = true;
    for wallet in &profile.wallets {
        let Ok(address) = wallet.address.parse::<AccountId>() else { continue };
        match client.settled_delegations(&address) {
            Some(Some(record)) if stopped.iter().any(|operator| record.behind(operator) > 0) => {}
            Some(_) => continue,
            None => {
                complete = false;
                continue;
            }
        }
        // That record is of the last checkpoint. Someone who unstaked since
        // then has nothing left to do, so this hour's orders count too.
        let held: BTreeMap<String, Option<staking::Held>> =
            staking::positions_of(&client, vec![wallet.address.clone()], GENESIS).unwrap_or_default();
        match held.into_values().next().flatten() {
            Some(held) => behind.extend(
                held.behind.iter().filter_map(|b| b.validator.parse().ok()).filter(|operator| stopped.contains(operator)),
            ),
            None => complete = false,
        }
    }
    (behind, complete)
}

/// One look. An error means that something couldn't be read. `told` also
/// holds what was told since the app started, should the file not be written.
fn look(app: &AppHandle, told: &mut BTreeSet<u64>) -> Result<()> {
    let answer = match Network::new(app)?.get("validators/stopped") {
        // An Orien Network from before this list.
        Err("not-found") => return Ok(()),
        answer => answer?,
    };
    let mut stops = listed(&answer)?;
    let root = device::root(app)?;
    let file = root.join("stopped-validators.json");
    told.extend(told_in(&file)?);
    stops.retain(|stop| !told.contains(&stop.id));
    if stops.is_empty() {
        return Ok(());
    }
    // Without a wallet there is nobody to tell.
    let Ok(profile) = Profile::open(&root, None) else { return Ok(()) };
    let (behind, complete) = holdings(&profile, &stops.iter().map(|stop| stop.validator).collect());
    for (id, text) in news(&stops, &behind, told) {
        super::tell_as(app, &in_language(&text), "orien-staking-alert");
        told.insert(id);
        if let Ok(text) = serde_json::to_vec(told) {
            let _ = orien_net::store::write_replacing(&file, &text, true);
        }
    }
    if complete { Ok(()) } else { Err("unavailable") }
}

/// On a thread of its own: reading the stakes can be slow, and the messages
/// are looked at every 10 seconds.
pub(super) fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let mut told = BTreeSet::new();
        std::thread::sleep(FIRST);
        loop {
            let done = look(&app, &mut told).is_ok();
            std::thread::sleep(if done { EVERY } else { AGAIN });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hex(byte: u8) -> String {
        format!("{byte:02x}").repeat(32)
    }
    fn id(byte: u8) -> AccountId {
        hex(byte).parse().unwrap()
    }
    fn stops() -> Vec<Stop> {
        listed(&json!({"stopped": [
            {"id": 7, "validator": hex(1), "why": "left", "name": "Northstar", "since": 1},
            {"id": 8, "validator": hex(2), "why": "down", "name": "Harbor", "since": 1},
            {"id": 9, "validator": hex(3), "why": "left", "name": null, "since": 1},
            {"id": 10, "validator": hex(4), "why": "down", "name": " ", "since": 1},
            {"id": 11, "validator": hex(5), "why": "something new", "name": "Later", "since": 1},
            {"id": 12, "validator": "damaged", "why": "left", "name": null, "since": 1},
        ]}))
        .unwrap()
    }

    #[test]
    fn each_stop_with_orn_behind_it_is_told() {
        let behind = BTreeSet::from([id(1), id(2), id(3), id(4), id(5)]);
        assert_eq!(
            news(&stops(), &behind, &BTreeSet::new()),
            [
                (7, "Northstar is no longer a validator. Your ORN behind it has stopped earning. Unstake it to stake elsewhere."),
                (8, "Harbor has been down for a day. Your ORN behind it has stopped earning. Unstake it to stake elsewhere."),
                (9, "A validator you staked behind has left. Your ORN there has stopped earning. Unstake it to stake elsewhere."),
                (10, "A validator you staked behind has been down for a day. Your ORN there has stopped earning. Unstake it to stake elsewhere."),
            ]
            .map(|(id, text)| (id, text.to_string()))
        );
    }

    #[test]
    fn nothing_is_told_without_orn_behind_it_or_twice() {
        assert!(news(&stops(), &BTreeSet::new(), &BTreeSet::new()).is_empty());
        assert!(news(&stops(), &BTreeSet::from([id(6)]), &BTreeSet::new()).is_empty());
        let ids = |told: &[u64]| -> Vec<u64> {
            news(&stops(), &BTreeSet::from([id(1), id(2)]), &told.iter().copied().collect()).into_iter().map(|(id, _)| id).collect()
        };
        assert_eq!(ids(&[]), [7, 8]);
        assert_eq!(ids(&[7]), [8]);
        assert!(ids(&[7, 8]).is_empty());
        // The same validator stopping again is a new stop.
        let mut again = stops();
        again[0].id = 20;
        assert_eq!(news(&again, &BTreeSet::from([id(1)]), &BTreeSet::from([7])).len(), 1);
        // A list that repeats a stop still says it once.
        again.extend(stops().into_iter().map(|stop| Stop { id: 20, ..stop }).take(1));
        assert_eq!(news(&again, &BTreeSet::from([id(1)]), &BTreeSet::new()).len(), 1);
    }

    #[test]
    fn an_answer_without_a_list_is_a_failure() {
        assert!(listed(&json!({"error": "busy"})).is_err());
        assert!(listed(&json!({"stopped": []})).unwrap().is_empty());
    }

    #[test]
    fn what_was_told_is_remembered_on_disk() {
        let dir = std::env::temp_dir().join(format!("orien-stops-{}", getrandom::u64().unwrap()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("stopped-validators.json");
        assert_eq!(told_in(&file), Ok(BTreeSet::new()));
        let told = BTreeSet::from([7, 9]);
        orien_net::store::write_replacing(&file, &serde_json::to_vec(&told).unwrap(), true).unwrap();
        assert_eq!(told_in(&file), Ok(told));
        // A folder in its place can't be read: not the same as nothing told.
        assert!(told_in(&dir).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
