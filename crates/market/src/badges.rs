//! Badges beside people's names: what they've done on Orien, worked out
//! from what the Market and the network already know, every few minutes.
//! A few are given by hand from the command line (the team, and anything
//! the automatic ones can't see). Each account's badges go out with its
//! profile, in a fixed order: the apps show the first three and the rest
//! behind a "+".

use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::{Result, bail};
use rusqlite::params;

use crate::store::{Store, now};

/// Every kind, in the order they're shown: Verified first, then the rarer.
pub const KINDS: [&str; 9] = ["verified", "team", "collector", "validator", "early", "streak", "holder", "referrer", "bughunter"];

/// Linked a wallet before this time (14 December 2026, UTC): Orien's
/// first month, the network having opened on 14 November.
pub const EARLY_UNTIL: u64 = 1_797_206_400;
/// Hours mined in a row for the streak: a week.
pub const STREAK_HOURS: u64 = 168;
/// ORN held across linked wallets for Holder, in the smallest units.
pub const HOLDER_ORN: u64 = 10_000 * 1_000_000_000;

impl Store {
    pub(crate) fn create_badge_table(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS account_badges (
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 kind TEXT NOT NULL,
                 -- 'auto', worked out; 'given', from the command line.
                 source TEXT NOT NULL,
                 since INTEGER NOT NULL,
                 PRIMARY KEY (account, kind, source)
             );
             -- Trader went with the Exchange: no one has it any more.
             DELETE FROM account_badges WHERE kind = 'trader';",
        )?;
        Ok(())
    }

    /// An account's badges, in the order they're shown.
    pub fn badges(&self, account: i64) -> Result<Vec<String>> {
        let mut have: BTreeSet<String> = self
            .db
            .prepare("SELECT kind FROM account_badges WHERE account = ?1")?
            .query_map([account], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<_>>()?;
        // Verified at once, as soon as a wallet is linked.
        let verified: bool = self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM verified_wallets WHERE account = ?1 AND proven IS NOT NULL)",
            [account],
            |row| row.get(0),
        )?;
        if verified {
            have.insert("verified".into());
        }
        Ok(shuffled(account, KINDS.iter().filter(|kind| have.contains(**kind)).map(|kind| kind.to_string()).collect()))
    }

    /// Gives a badge by hand, or with `on` false takes a given one away.
    pub fn give_badge(&self, account: i64, kind: &str, on: bool) -> Result<()> {
        if !KINDS.contains(&kind) || kind == "verified" {
            bail!("there is no badge called {kind} to give; the kinds are {}", KINDS[1..].join(", "));
        }
        if on {
            self.db.execute(
                "INSERT OR IGNORE INTO account_badges (account, kind, source, since) VALUES (?1, ?2, 'given', ?3)",
                params![account, kind, now() as i64],
            )?;
        } else {
            self.db.execute("DELETE FROM account_badges WHERE account = ?1 AND kind = ?2 AND source = 'given'", params![account, kind])?;
        }
        Ok(())
    }

    /// Accounts and their linked wallets.
    fn linked_wallets(&self) -> Result<Vec<(i64, String)>> {
        Ok(self
            .db
            .prepare("SELECT account, address FROM verified_wallets WHERE proven IS NOT NULL")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// The badges the Market's own records give.
    fn recorded_badges(&self) -> Result<Vec<(i64, &'static str)>> {
        let mut found = Vec::new();
        let mut each = |kind: &'static str, sql: &str, value: Option<i64>| -> Result<()> {
            let mut statement = self.db.prepare(sql)?;
            let rows: Vec<i64> = match value {
                Some(value) => statement.query_map([value], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?,
                None => statement.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?,
            };
            found.extend(rows.into_iter().map(|account| (account, kind)));
            Ok(())
        };
        each("early", "SELECT DISTINCT account FROM verified_wallets WHERE proven IS NOT NULL AND proven < ?1", Some(EARLY_UNTIL as i64))?;
        // Someone they brought in linked a wallet and mined long enough to
        // earn the referral.
        each(
            "referrer",
            "SELECT DISTINCT a.id FROM referral_claims c JOIN accounts a ON a.handle = c.inviter WHERE c.earned_epoch IS NOT NULL",
            None,
        )?;
        // Match the name emblem in Store::collects for every owner.
        each("collector", "SELECT DISTINCT owner FROM collectables", None)?;
        each("bughunter", "SELECT DISTINCT account FROM app_reports WHERE done IS NOT NULL AND account IS NOT NULL", None)?;
        Ok(found)
    }

    /// Puts the worked-out badges in place of the last ones, keeping when
    /// each was first earned.
    fn set_auto_badges(&self, earned: &BTreeSet<(i64, &'static str)>) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        let before: HashMap<(i64, String), i64> = tx
            .prepare("SELECT account, kind, since FROM account_badges WHERE source = 'auto'")?
            .query_map([], |row| Ok(((row.get(0)?, row.get(1)?), row.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        tx.execute("DELETE FROM account_badges WHERE source = 'auto'", [])?;
        let at = now() as i64;
        for (account, kind) in earned {
            let since = before.get(&(*account, kind.to_string())).copied().unwrap_or(at);
            tx.execute(
                "INSERT OR IGNORE INTO account_badges (account, kind, source, since)
                 SELECT ?1, ?2, 'auto', ?3 WHERE EXISTS (SELECT 1 FROM accounts WHERE id = ?1)",
                params![account, kind, since],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

/// Verified, Orien team and the collector's gem first (the gem always shows beside a name); the rest in an order of each person's own,
/// the same wherever they show, so the first three differ from one person
/// to the next.
pub fn shuffled(account: i64, mut kinds: Vec<String>) -> Vec<String> {
    use std::hash::{Hash, Hasher};
    let fixed = kinds.iter().take_while(|k| matches!(k.as_str(), "verified" | "team" | "collector")).count();
    kinds[fixed..].sort_by_key(|kind| {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (account, kind.as_str()).hash(&mut hasher);
        hasher.finish()
    });
    kinds
}

/// The longest run of hours in a row each address was paid for mining.
pub fn longest_runs(by_epoch: &BTreeMap<u64, Vec<(String, u64)>>) -> HashMap<String, u64> {
    let (mut runs, mut best): (HashMap<String, (u64, u64)>, HashMap<String, u64>) = (HashMap::new(), HashMap::new());
    for (epoch, paid) in by_epoch {
        for (address, amount) in paid {
            if *amount == 0 {
                continue;
            }
            let run = runs.entry(address.clone()).or_insert((*epoch, 0));
            run.1 = if run.0 + 1 == *epoch || run.1 == 0 { run.1 + 1 } else { 1 };
            run.0 = *epoch;
            let top = best.entry(address.clone()).or_insert(0);
            *top = (*top).max(run.1);
        }
    }
    best
}

/// Works out everyone's badges once.
pub fn refresh(app: &crate::api::App) -> Result<()> {
    let (wallets, recorded) = {
        let store = app.store();
        (store.linked_wallets()?, store.recorded_badges()?)
    };
    let mut earned: BTreeSet<(i64, &'static str)> = recorded.into_iter().collect();
    let payments = app.payments();
    // Validators: a linked wallet is the account behind a validator's stake.
    if let Ok(overview) = app.explorer().overview(payments.as_ref()) {
        let stakers: BTreeSet<String> = overview.validators.iter().filter_map(|v| v.account.clone()).collect();
        for (account, address) in &wallets {
            if stakers.contains(address) {
                earned.insert((*account, "validator"));
            }
        }
    }
    // A week of mining without a break, on any linked wallet.
    if let Some(mined) = app.explorer().mined(payments.as_ref()) {
        let runs = longest_runs(&mined.by_epoch);
        for (account, address) in &wallets {
            if runs.get(address).is_some_and(|run| *run >= STREAK_HOURS) {
                earned.insert((*account, "streak"));
            }
        }
    }
    // Holders: what all of an account's linked wallets hold together.
    let mut held: HashMap<i64, u64> = HashMap::new();
    for (account, address) in &wallets {
        if let Ok(id) = address.parse::<orien_ledger::AccountId>()
            && let Ok(balance) = payments.spendable(&id)
        {
            *held.entry(*account).or_insert(0) += balance;
        }
    }
    earned.extend(held.into_iter().filter(|(_, total)| *total >= HOLDER_ORN).map(|(account, _)| (account, "holder")));
    app.store().set_auto_badges(&earned)
}

/// Works the badges out again every ten minutes.
pub fn watch(app: std::sync::Arc<crate::api::App>) {
    std::thread::spawn(move || {
        loop {
            if let Err(error) = refresh(&app) {
                eprintln!("badges: {error:#}");
            }
            std::thread::sleep(std::time::Duration::from_secs(600));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_get_their_own_order_after_verified_and_team() {
        let all: Vec<String> = KINDS.iter().map(|k| k.to_string()).collect();
        let orders: std::collections::HashSet<Vec<String>> = (1..20).map(|id| shuffled(id, all.clone())).collect();
        assert!(orders.len() > 5, "different people, different orders");
        for order in &orders {
            assert_eq!(&order[..3], ["verified", "team", "collector"]);
        }
    }

    #[test]
    fn the_house_and_other_owners_earn_the_same_collector_gem() {
        let store = Store::in_memory().unwrap();
        let house = store.create_account("cyph3r", "cyph3r").unwrap().id;
        let maya = store.create_account("Maya", "maya").unwrap().id;
        let add = |owner: i64, n: i64| {
            store.db.execute("INSERT INTO collectables (collection, n, owner, price, hold_by, hold_until) VALUES ('1', ?1, ?2, NULL, NULL, 0)", params![n, owner]).unwrap();
        };
        add(house, 1);
        assert!(!store.recorded_badges().unwrap().contains(&(maya, "collector")));
        assert!(store.look(maya).unwrap().is_null());
        add(maya, 2);
        let earned = store.recorded_badges().unwrap().into_iter().collect();
        store.set_auto_badges(&earned).unwrap();
        for owner in [house, maya] {
            assert!(store.badges(owner).unwrap().iter().any(|kind| kind == "collector"));
            assert_eq!(store.look(owner).unwrap()["gem"], "1", "the gem goes after their name");
        }
        store.feature_collectable(house, Some(("1", 1)), crate::store::now()).unwrap();
        assert_eq!(store.look(house).unwrap()["gem"], "1/1");
        store.feature_collectable(maya, Some(("1", 2)), crate::store::now()).unwrap();
        assert_eq!(store.look(maya).unwrap()["gem"], "1/2", "the gem names the piece they feature");
        store.db.execute("UPDATE collectables SET owner = ?1 WHERE owner = ?2", params![maya, house]).unwrap();
        assert!(store.look(house).unwrap().is_null(), "no permanent founder override");
        assert!(!store.recorded_badges().unwrap().contains(&(house, "collector")));
    }

    #[test]
    fn a_streak_is_hours_in_a_row() {
        let paid = |who: &str| vec![(who.to_string(), 5)];
        let mut by_epoch = BTreeMap::new();
        for epoch in 1..=170 {
            by_epoch.insert(epoch, if epoch == 100 { paid("b") } else { [paid("a"), paid("b")].concat() });
        }
        let runs = longest_runs(&by_epoch);
        assert_eq!(runs["b"], 170);
        assert_eq!(runs["a"], 99, "one hour missed starts the count again");
    }

    #[test]
    fn badges_come_in_order_and_given_ones_stay() {
        let store = Store::in_memory().unwrap();
        let maya = store.create_account("Maya", "maya").unwrap().id;
        store.give_badge(maya, "validator", true).unwrap();
        store.give_badge(maya, "team", true).unwrap();
        assert!(store.give_badge(maya, "verified", true).is_err(), "Verified is only ever earned");
        assert!(store.give_badge(maya, "wizard", true).is_err());
        store.set_auto_badges(&[(maya, "holder"), (maya, "early")].into_iter().collect()).unwrap();
        let mut got = store.badges(maya).unwrap();
        assert_eq!(got[0], "team", "Orien team comes first");
        assert_eq!(got, store.badges(maya).unwrap(), "the same order every time");
        got[1..].sort();
        assert_eq!(got, ["team", "early", "holder", "validator"]);
        // Worked out again without Holder: it goes, the given ones stay.
        store.set_auto_badges(&[(maya, "early")].into_iter().collect()).unwrap();
        assert_eq!(store.badges(maya).unwrap().len(), 3);
        store.give_badge(maya, "team", false).unwrap();
        let mut left = store.badges(maya).unwrap();
        left.sort();
        assert_eq!(left, ["early", "validator"]);
        assert!(store.give_badge(maya, "trader", true).is_err(), "Trader went with the Exchange");
    }
}
