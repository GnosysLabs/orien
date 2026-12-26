//! When this wallet first saw each order of its activity.
//!
//! Validators give no time for the hour under way, and date everything in a
//! closed hour by the checkpoint that closed it. The time an order was first
//! seen here is nearer the truth, so it is kept, in `activity-times.json`.

use orien_net::history::Received;
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

const FILE: &str = "activity-times.json";

/// By wallet, then by order.
type Times = BTreeMap<String, BTreeMap<String, u64>>;

/// Dates what the validators said `owner` received and sent. `placed` is when
/// its sell orders were placed on this computer, by the account each locks
/// its ORN to.
pub fn date(dir: &Path, owner: &str, received: &mut [Received], placed: &BTreeMap<String, u64>) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
    // Two looks at once would each drop what the other saw.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let file = dir.join(FILE);
    let mut times: Times = fs::read(&file).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default();
    if date_at(times.entry(owner.to_owned()).or_default(), received, placed, now) {
        let fresh = dir.join(format!("{FILE}.new"));
        // Not saved, it is only dated afresh on the next look.
        if let Ok(raw) = serde_json::to_vec(&times)
            && fs::write(&fresh, raw).is_ok()
        {
            let _ = fs::rename(fresh, file);
        }
    }
}

/// Whether `times` changed.
fn date_at(times: &mut BTreeMap<String, u64>, received: &mut [Received], placed: &BTreeMap<String, u64>, now: u64) -> bool {
    let mut changed = false;
    let mut same: BTreeMap<String, u32> = BTreeMap::new();
    for item in received {
        // Rewards have no order, and are paid by the checkpoint that dates them.
        let Some((from, seq)) = item.order else { continue };
        // Parts of one sell order come back under its number, at different times.
        let name = format!("{}/{:?}/{from}/{seq}/{}", item.epoch, item.income, item.amount);
        let count = same.entry(name.clone()).or_default();
        *count += 1;
        let name = if *count > 1 { format!("{name}/{count}") } else { name };
        let placed = item.counterparty.and_then(|agent| placed.get(&agent.to_string())).filter(|_| !item.income.incoming()).copied();
        let known = times.get(&name).copied();
        // Each of these is at or after the moment itself, so the earliest is
        // the nearest. Only the hour under way can be seen for the first time.
        let first = item.time.is_none().then_some(now);
        let Some(time) = [known, placed, first].into_iter().flatten().min() else { continue };
        if known != Some(time) {
            times.insert(name, time);
            changed = true;
        }
        item.time = Some(item.time.map_or(time, |closed| closed.min(time)));
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use orien_ledger::{AccountId, Income};

    fn id(byte: &str) -> AccountId {
        byte.repeat(32).parse().unwrap()
    }

    fn item(epoch: u64, time: Option<u64>, income: Income, amount: u64) -> Received {
        Received { epoch, time, income, amount, counterparty: Some(id("ab")), order: Some((id("cd"), 52)) }
    }

    /// Looks at `items` at `now`, and says how each is dated.
    fn look(times: &mut BTreeMap<String, u64>, mut items: Vec<Received>, placed: &BTreeMap<String, u64>, now: u64) -> Vec<Option<u64>> {
        date_at(times, &mut items, placed, now);
        items.iter().map(|item| item.time).collect()
    }

    #[test]
    fn a_payment_keeps_the_time_it_was_first_seen() {
        let (mut times, none) = (BTreeMap::new(), BTreeMap::new());
        let open = || vec![item(9, None, Income::Payment, 5)];
        assert_eq!(look(&mut times, open(), &none, 1_000), [Some(1_000)]);
        assert_eq!(look(&mut times, open(), &none, 1_060), [Some(1_000)]);
        // Its hour closed: not the checkpoint's time either.
        let closed = vec![item(9, Some(3_600), Income::Payment, 5)];
        assert_eq!(look(&mut times, closed.clone(), &none, 9_999), [Some(1_000)]);
        // One this wallet never saw under way has only the checkpoint's, and
        // so does one a fast clock saw later than that.
        assert_eq!(look(&mut BTreeMap::new(), closed.clone(), &none, 9_999), [Some(3_600)]);
        let mut fast = BTreeMap::new();
        look(&mut fast, open(), &none, 5_000);
        assert_eq!(look(&mut fast, closed, &none, 9_999), [Some(3_600)]);
    }

    #[test]
    fn a_sell_order_has_the_time_it_was_placed() {
        let placed = BTreeMap::from([(id("ab").to_string(), 900)]);
        let mut times = BTreeMap::new();
        assert_eq!(look(&mut times, vec![item(9, None, Income::Sent, 5)], &placed, 1_000), [Some(900)]);
        // Also one placed before this file was kept, and after its offer is
        // no longer in the wallet's files.
        assert_eq!(look(&mut BTreeMap::new(), vec![item(9, Some(3_600), Income::Sent, 5)], &placed, 9_999), [Some(900)]);
        assert_eq!(look(&mut times, vec![item(9, Some(3_600), Income::Sent, 5)], &BTreeMap::new(), 9_999), [Some(900)]);
        // What comes back of it came back later.
        assert_eq!(look(&mut times, vec![item(9, None, Income::Refund, 5)], &placed, 2_000), [Some(2_000)]);
    }

    #[test]
    fn parts_that_came_back_are_told_apart_and_rewards_left_alone() {
        let (mut times, none) = (BTreeMap::new(), BTreeMap::new());
        let part = |epoch| item(epoch, None, Income::Refund, 5);
        look(&mut times, vec![part(9)], &none, 1_000);
        assert_eq!(look(&mut times, vec![part(9), part(9)], &none, 1_500), [Some(1_000), Some(1_500)]);
        assert_eq!(look(&mut times, vec![part(10)], &none, 4_000), [Some(4_000)]);
        let mining = Received { order: None, ..item(9, Some(3_600), Income::Mining, 7) };
        assert_eq!(look(&mut times, vec![mining], &none, 1_000), [Some(3_600)]);
    }

    #[test]
    fn times_are_kept_per_wallet() {
        let dir = std::env::temp_dir().join(format!("orien-seen-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let _ = fs::remove_file(dir.join(FILE));
        let none = BTreeMap::new();
        let mut items = vec![item(9, None, Income::Payment, 5)];
        date(&dir, "me", &mut items, &none);
        let first = items[0].time.unwrap();
        let mut kept: Times = serde_json::from_slice(&fs::read(dir.join(FILE)).unwrap()).unwrap();
        assert_eq!(kept["me"].values().copied().collect::<Vec<_>>(), [first]);
        kept.get_mut("me").unwrap().values_mut().for_each(|time| *time -= 600);
        fs::write(dir.join(FILE), serde_json::to_vec(&kept).unwrap()).unwrap();
        let look = |owner| {
            let mut items = vec![item(9, None, Income::Payment, 5)];
            date(&dir, owner, &mut items, &none);
            items[0].time.unwrap()
        };
        assert_eq!(look("me"), first - 600);
        assert!(look("other") >= first);
        assert_eq!(look("me"), first - 600);
        fs::remove_dir_all(dir).unwrap();
    }

    /// As the wallet does it: the saved book never changes, and is read again
    /// on every look.
    #[test]
    fn activity_shows_the_time_an_order_was_placed_at_every_look() {
        let placed = BTreeMap::from([(id("ab").to_string(), 900)]);
        let mut times = BTreeMap::new();
        let mut look = |epoch, closed: Option<u64>, now| {
            let mut account: crate::activity::Account = serde_json::from_str(r#"{"expected":null,"entries":[],"history":3}"#).unwrap();
            let mut items = vec![item(9, closed, Income::Sent, 5), Received { counterparty: Some(id("ef")), ..item(9, closed, Income::Payment, 7) }];
            date_at(&mut times, &mut items, &placed, now);
            crate::activity::merge_history(&mut account, epoch, &[], items, &|_| 0, &Default::default());
            crate::activity::newest_first(account).iter().map(|line| line.time).collect::<Vec<_>>()
        };
        assert_eq!(look(9, None, 1_000), [1_000, 900]);
        assert_eq!(look(9, None, 1_600), [1_000, 900]);
        assert_eq!(look(10, Some(3_600), 4_000), [1_000, 900]);
    }
}
