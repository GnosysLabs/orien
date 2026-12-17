//! Market replaces a device's whole report on PUT. Give Wallet 2 its own
//! report and include only this account's verified addresses held locally.
use crate::{
    Result, device,
    messages::{Network, decode, still_current},
    profile::Profile,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::AppHandle;

type Names = BTreeMap<String, String>;

#[derive(Default, Deserialize, Serialize)]
struct Report {
    device: String,
    // Last observed local names, not the names reported by another device.
    local: Names,
}

#[derive(Deserialize)]
struct Link {
    address: String,
    verified: bool,
    name: Option<String>,
}

fn plan(
    previous: &Names,
    wallets: impl Iterator<Item = (String, String)>,
    links: Vec<Link>,
    edited: Option<&str>,
) -> (Names, Option<Names>) {
    let verified: BTreeMap<_, _> = links
        .into_iter()
        .filter(|w| w.verified)
        .map(|w| (w.address, w.name.unwrap_or_default()))
        .collect();
    let mut local = Names::new();
    let mut report = Names::new();
    let mut changed = false;
    for (address, name) in wallets {
        let Some(remote) = verified.get(&address) else {
            continue;
        };
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            continue;
        }
        // An idle phone must not undo a rename from the desktop when it
        // next adds a wallet. Explicit edits and missing names take priority.
        let renamed = previous.get(&address).is_some_and(|old| old != &name);
        let publish = remote.is_empty() || renamed || edited == Some(&address);
        let public = if publish { &name } else { remote };
        changed |= public != remote;
        report.insert(address.clone(), public.clone());
        local.insert(address, name);
    }
    changed |= previous.keys().any(|address| !local.contains_key(address));
    (local, changed.then_some(report))
}

fn sync(app: &AppHandle, generation: u64, edited: Option<&str>) -> Result<()> {
    let net = Network::new(app)?;
    if !net.signed_in() {
        return Ok(());
    }
    still_current(app, generation, &net)?;
    let account = net.get("me")?["account"]["id"]
        .as_u64()
        .filter(|id| *id > 0)
        .ok_or("signed-out")?;
    let links = serde_json::from_value(net.get("me/wallet")?["wallets"].take())
        .map_err(|_| "unavailable")?;
    still_current(app, generation, &net)?;
    let root = device::root(app)?;
    let path = root.join(format!("wallet-names-{account}.json"));
    let mut state: Report = match fs::read(&path) {
        Ok(data) => serde_json::from_slice(&data).map_err(|_| "storage")?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Report::default(),
        Err(_) => return Err("storage"),
    };
    let owner = crate::unlocked_wallet(app).ok_or("locked")?.1;
    let profile = Profile::open(&root, Some(&owner))?;
    let wallets = profile.wallets.into_iter().map(|w| (w.address, w.name));
    let (local, update) = plan(&state.local, wallets, links, edited);
    if update.is_none() && state.local == local {
        return Ok(());
    }
    if state.device.is_empty() {
        let mut id = [0; 16];
        getrandom::fill(&mut id).map_err(|_| "storage")?;
        state.device = format!("linked-v2-{}", hex::encode(id));
        // Keep the same device ID even if the response is lost.
        device::patch(&path, |v| {
            *v = json!(state);
            Ok(())
        })?;
    }
    if let Some(names) = update {
        let rows: Vec<_> = names
            .into_iter()
            .map(|(address, name)| json!({ "address":address, "name":name }))
            .collect();
        still_current(app, generation, &net)?;
        let answer = decode(
            net.request("PUT", "me/wallets")
                .send_json(json!({"device":state.device, "wallets":rows})),
            true,
        )?;
        if answer["wallets"].as_u64() != Some(rows.len() as u64) {
            return Err("unconfirmed");
        }
    }
    still_current(app, generation, &net)?;
    state.local = local;
    device::patch(&path, |v| {
        *v = json!(state);
        Ok(())
    })
}

// Never hold up unlocking, signing or a local edit for Market. Serialize
// reports and retry failures on the next regular profile refresh.
pub(crate) fn schedule(app: &AppHandle, generation: u64, force: bool, edited: Option<String>) {
    static LAST: Mutex<Option<(u64, Instant)>> = Mutex::new(None);
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut last = if force {
            LAST.lock().unwrap_or_else(|e| e.into_inner())
        } else {
            let Ok(last) = LAST.try_lock() else { return };
            last
        };
        if !force
            && last
                .is_some_and(|(g, at)| g == generation && at.elapsed() < Duration::from_secs(300))
        {
            return;
        }
        *last = sync(&app, generation, edited.as_deref())
            .ok()
            .map(|_| (generation, Instant::now()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(address: &str, name: Option<&str>) -> Link {
        Link {
            address: address.into(),
            name: name.map(String::from),
            verified: true,
        }
    }

    fn wallets(rows: &[(&str, &str)]) -> Names {
        rows.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn backfills_only_verified_local_wallets_and_skips_repeat_writes() {
        let saved = wallets(&[
            ("a", "Main"),
            ("b", "The  UnicORNs"),
            ("c", "Private"),
            ("d", "Pending"),
        ]);
        let mut pending = link("d", None);
        pending.verified = false;
        let links = vec![
            link("a", Some("Main")),
            link("b", None),
            link("other", None),
            pending,
        ];
        let (seen, write) = plan(&Names::new(), saved.clone().into_iter(), links, None);
        assert_eq!(seen, wallets(&[("a", "Main"), ("b", "The UnicORNs")]));
        assert_eq!(write, Some(seen.clone()));
        let links = vec![link("a", Some("Main")), link("b", Some("The UnicORNs"))];
        assert!(plan(&seen, saved.into_iter(), links, None).1.is_none());
    }

    #[test]
    fn first_sync_keeps_existing_public_labels_when_devices_disagree() {
        let saved = wallets(&[("a", "Phone"), ("b", "Savings")]);
        let links = vec![link("a", Some("Main")), link("b", None)];
        let (_, write) = plan(&Names::new(), saved.into_iter(), links, None);
        assert_eq!(write, Some(wallets(&[("a", "Main"), ("b", "Savings")])));
    }

    #[test]
    fn offline_rename_retries_without_undoing_another_devices_edit() {
        let before = wallets(&[("a", "Main"), ("b", "Old")]);
        let after = wallets(&[("a", "Main"), ("b", "New")]);
        let links = vec![link("a", Some("Renamed elsewhere")), link("b", Some("Old"))];
        let (_, write) = plan(&before, after.into_iter(), links, None);
        assert_eq!(
            write,
            Some(wallets(&[("a", "Renamed elsewhere"), ("b", "New")]))
        );
    }

    #[test]
    fn explicit_edit_wins_and_unlink_withdraws_the_device_report() {
        let saved = wallets(&[("a", "New")]);
        let (_, write) = plan(
            &Names::new(),
            saved.clone().into_iter(),
            vec![link("a", Some("Old"))],
            Some("a"),
        );
        assert_eq!(write, Some(saved.clone()));
        assert_eq!(
            plan(&saved, saved.clone().into_iter(), vec![], None).1,
            Some(Names::new())
        );
    }
}
