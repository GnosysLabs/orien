//! Fixed profile paths, read-only inputs and explicit projections for the webview.
use crate::{Result, activity, money, payments, seen, staking};
use orien_ledger::{AccountId, Genesis, Kind};
use orien_net::{
    client::Client,
    history::{MAX_ENTRIES, Received},
    keys::Wallet,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

/// Asks the Market about the signed-in account's trades. None when it can't be
/// reached.
pub type Ask<'a> = dyn Fn() -> Option<activity::Trades> + 'a;
/// How long until an order that may be a trade is asked about again.
const ASK_EVERY: Duration = Duration::from_secs(30);

pub(crate) const GENESIS: &str = include_str!("../../../../../web/public/network/genesis.json");

#[derive(Deserialize, Default)]
#[serde(default)]
struct Settings {
    current: Option<PathBuf>,
    wallets: Vec<Named>,
    wallet: Option<PathBuf>,
    network: Option<String>,
}

#[derive(Deserialize)]
struct Named {
    name: String,
    path: PathBuf,
}

#[derive(Deserialize)]
struct Contact {
    address: String,
    name: String,
}

#[derive(Deserialize)]
struct Pref {
    value: String,
}

fn json<T: Default + DeserializeOwned>(file: &Path) -> Result<T> {
    match fs::read(file) {
        Ok(raw) => serde_json::from_slice(&raw).map_err(|_| "profile"),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(T::default()),
        Err(_) => Err("profile"),
    }
}

#[derive(Deserialize)]
struct Icon {
    emoji: String,
}

#[derive(Clone, Serialize)]
pub(crate) struct WalletSummary {
    pub address: String,
    pub name: String,
    pub icon: Option<String>,
    pub shared: bool,
    #[serde(rename = "solanaAddress")]
    pub solana_address: Option<String>,
    #[serde(skip)]
    next: u64,
    #[serde(skip)]
    pub file: PathBuf,
}

pub struct Profile {
    pub root: PathBuf,
    pub address: AccountId,
    name: String,
    next: u64,
    pub wallets: Vec<WalletSummary>,
    pub genesis: Genesis,
    pub file: PathBuf,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    overview: Overview,
    payment: payments::State,
    entries: Vec<Row>,
    contacts: BTreeMap<String, String>,
    /// Orien Network members saved as contacts, each with the wallets their
    /// profile listed. Every one of those addresses is in `contacts` too.
    people: Vec<Person>,
    wallet_name: String,
    hidden: bool,
    language: Option<String>,
    history_local: bool,
    solana_address: Option<String>,
    wallets: Vec<WalletSummary>,
}

#[derive(Serialize)]
struct Person {
    id: i64,
    name: String,
    wallets: Vec<crate::contacts::MemberWallet>,
}

#[derive(Serialize)]
struct Overview {
    address: String,
    balance: Option<String>,
    staked: Option<String>,
    answered: usize,
    validators: usize,
    epoch: u64,
    quorum: bool,
    offline: bool,
}

#[derive(Serialize)]
pub struct Row {
    pub direction: activity::Direction,
    pub kind: Option<activity::Kind>,
    pub amount: String,
    pub fee: Option<String>,
    pub counterparty: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<String>,
    pub note: Option<String>,
    pub time: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finalized: Option<bool>,
}

impl Snapshot {
    pub fn owner(&self) -> String {
        self.overview.address.clone()
    }

    /// What the browser extensions show: address, balance, most sendable.
    pub fn shared(&self) -> Option<(String, String, Option<String>)> {
        let balance = self.overview.balance.clone().filter(|_| !self.overview.offline)?;
        Some((self.overview.address.clone(), balance, self.payment.most()))
    }

    /// The newest `count` rows, as the extension lists them.
    pub fn recent(&self, count: usize) -> serde_json::Value {
        serde_json::to_value(&self.entries[..count.min(self.entries.len())]).unwrap_or_default()
    }
}

/// Set only by `scripts/mac.mjs --test` and `--live`. Such a build keeps its own
/// profile folder, command-line wallet and Keychain items, and never adds a
/// login item or installs updates, so it can never read, change or prompt for
/// the installed Orien Wallet's. Release builds leave it unset (release.sh
/// refuses to run with it).
pub const TEST_ID: Option<&str> = option_env!("ORIEN_TEST_ID");
/// The installed wallet's profile folder name, shared with 1.x.
const REAL_FOLDER: &str = "network.orien.wallet";
/// The profile folder name under the system data folder.
pub const FOLDER: &str = folder_for(TEST_ID);
const fn folder_for(test: Option<&'static str>) -> &'static str {
    match test {
        // Inside Live's app folder, whose window and mining settings would
        // otherwise hide first-wallet setup.
        Some(_) if cfg!(feature = "live") => "network.orien.wallet2.live/profile",
        Some(id) => id,
        None => REAL_FOLDER,
    }
}
/// A Keychain service name, kept apart for test builds.
pub fn keychain(service: &str) -> String {
    keychain_for(TEST_ID, service)
}
fn keychain_for(test: Option<&str>, service: &str) -> String {
    match test {
        Some(id) => format!("{id}/{service}"),
        None => service.to_owned(),
    }
}
/// Bundle ids that may only run as an isolated build (`*.test` and Live).
pub fn is_test_identifier(identifier: &str) -> bool {
    identifier.ends_with(".test")
        || identifier.contains(".test.")
        || identifier == "network.orien.wallet2.live"
}
/// Why this copy must not start, if its bundle id and build don't agree:
/// a test build under any id but its own, or a `*.test` or Live bundle
/// built without ORIEN_TEST_ID (it would read the real wallet).
pub fn identity_problem(test: Option<&str>, identifier: &str) -> Option<&'static str> {
    match test {
        Some(id) if id != identifier || !is_test_identifier(id) => {
            Some("This test build has the wrong bundle id.")
        }
        None if is_test_identifier(identifier) => Some(
            "This test copy was built without its own profile. Rebuild it with scripts/mac.mjs --test or --live.",
        ),
        _ => None,
    }
}
fn shared_file_for(
    test: Option<&str>,
    orien_home: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> Result<PathBuf> {
    let cli = match test {
        Some(id) => format!(".{id}"),
        None => ".orien".to_owned(),
    };
    let home = orien_home
        .filter(|_| test.is_none())
        .map(PathBuf::from)
        .or_else(|| home.map(|h| PathBuf::from(h).join(&cli)))
        .ok_or("profile")?;
    Ok(home.join("wallet"))
}

/// An iPhone app may write only inside its own folder, and no `orien`
/// command shares the wallet there: 1.x keeps it in the app's support
/// folder (backed up with the phone), at `Library/Application Support/orien/
/// wallet`. 2.0 must read that very file, or an update would lose the
/// person's wallet. A test build has its own folder beside it.
fn phone_file_for(test: Option<&str>, home: Option<std::ffi::OsString>) -> Result<PathBuf> {
    let folder = match test {
        Some(id) => format!("{id}-wallet"),
        None => "orien".to_owned(),
    };
    Ok(PathBuf::from(home.ok_or("profile")?)
        .join("Library/Application Support")
        .join(folder)
        .join("wallet"))
}

impl Profile {
    pub fn shared_file() -> Result<PathBuf> {
        if cfg!(target_os = "ios") {
            return phone_file_for(TEST_ID, std::env::var_os("HOME"));
        }
        shared_file_for(
            TEST_ID,
            std::env::var_os("ORIEN_HOME"),
            std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")),
        )
    }

    pub fn open(root: &Path, owner: Option<&str>) -> Result<Self> {
        Self::from_paths(root, &Self::shared_file()?, owner)
    }

    fn from_paths(root: &Path, shared: &Path, owner: Option<&str>) -> Result<Self> {
        let genesis: Genesis = serde_json::from_str(GENESIS).map_err(|_| "network")?;
        genesis.validate().map_err(|_| "network")?;
        let mut settings: Settings = json(&root.join("settings.json"))?;
        // Follow 1.x's wallet ordering, local relocations and network check.
        // An iPhone moves an app's folder each time the app is installed, so
        // the paths 1.x saved point into the old folder: find each file in
        // the folder as it is now, by name. That covers the main wallet too
        // (`orien/wallet`), which the open wallet usually is.
        let resolve = |path: &mut PathBuf| {
            if path.is_file() {
                return;
            }
            let folder = path.parent().and_then(Path::file_name);
            if folder.is_some_and(|name| name == "wallets")
                && let Some(file) = path.file_name()
            {
                let local = root.join("wallets").join(file);
                if local.is_file() {
                    *path = local;
                }
            } else if folder.is_some()
                && folder == shared.parent().and_then(Path::file_name)
                && path.file_name() == shared.file_name()
                && shared.is_file()
            {
                *path = shared.to_owned();
            }
        };
        for named in &mut settings.wallets {
            resolve(&mut named.path);
        }
        if let Some(path) = &mut settings.current {
            resolve(path);
        }
        let mut paths = vec![shared];
        if let Some(chosen) = &settings.wallet
            && settings.network.as_ref() == Some(&genesis.id().to_string())
        {
            paths.push(chosen);
        }
        paths.extend(settings.wallets.iter().map(|named| named.path.as_path()));
        let icons: BTreeMap<String, Icon> =
            json(&root.join("wallet-icons.json")).unwrap_or_default();
        let mut wallets = Vec::new();
        let mut current = None;
        let mut seen = std::collections::HashSet::new();
        for path in paths {
            if !path.is_file() || !seen.insert(path) {
                continue;
            }
            // Only the fixed 1.x directory and its registered wallets can be read.
            // The webview selects by public address and never supplies a path.
            let Ok((id, next)) = Wallet::peek(path) else {
                continue;
            };
            let address = id.to_string();
            // 1.x on the iPhone opened the first wallet when the open one was
            // gone; the desktop never switches account by itself.
            let stale = cfg!(target_os = "ios")
                && settings.current.as_ref().is_some_and(|path| !path.is_file());
            if settings.current.as_deref() == Some(path)
                || ((settings.current.is_none() || stale) && current.is_none())
            {
                current = Some(address.clone());
            }
            if wallets.iter().any(|w: &WalletSummary| w.address == address) {
                continue;
            }
            let name = settings
                .wallets
                .iter()
                .find(|w| w.path == path)
                .map(|w| w.name.clone())
                .unwrap_or_else(|| if path == shared { "Main" } else { "Wallet" }.into());
            let icon = icons
                .get(&address)
                .map(|icon| icon.emoji.clone())
                .filter(|icon| !icon.is_empty());
            wallets.push(WalletSummary {
                shared: path == shared,
                solana_address: Self::cached_address(root, &address),
                address,
                name,
                icon,
                next,
                file: path.to_owned(),
            });
        }
        if owner.is_none()
            && wallets.is_empty()
            && settings.current.is_none()
            && settings.wallets.is_empty()
            && settings.wallet.is_none()
            && !shared.exists()
        {
            return Err("empty");
        }
        // An explicit selection is scoped to the currently unlocked 2.0 view.
        // Never fall back to a different account if one disappears.
        let selected = owner.or(current.as_deref()).ok_or("missing")?;
        let wallet = wallets
            .iter()
            .find(|w| w.address == selected)
            .ok_or("missing")?;
        Ok(Self {
            address: selected.parse().map_err(|_| "profile")?,
            next: wallet.next,
            file: wallet.file.clone(),
            name: wallet.name.clone(),
            wallets,
            root: root.to_owned(),
            genesis,
        })
    }

    /// For tests on a network of their own (`exchange_cmd::e2e`): the wallet
    /// in `file`, kept in `root`, on the network `genesis` describes.
    #[cfg(test)]
    pub fn for_tests(root: &Path, file: &Path, genesis: Genesis) -> Result<Self> {
        let (id, next) = Wallet::peek(file).map_err(|_| "profile")?;
        let address = id.to_string();
        let summary = WalletSummary {
            shared: false,
            solana_address: Self::cached_address(root, &address),
            address: address.clone(),
            name: "Wallet".into(),
            icon: None,
            next,
            file: file.to_owned(),
        };
        Ok(Self { address: id, next, file: file.to_owned(), name: "Wallet".into(), wallets: vec![summary], root: root.to_owned(), genesis })
    }

    /// The wallet's next order number as last read from disk.
    pub fn next(&self) -> u64 {
        self.next
    }

    pub fn client(&self) -> Client {
        self.mining_client(&self.root.join("mining.head")).brisk()
    }

    // The 1.x checkpoint is read-only. Live and preview builds may also
    // have a separate mining directory. Never look outside this profile.
    pub fn mining_client(&self, cache: &Path) -> Client {
        Client::cached(
            &self.genesis,
            self.root.join("wallet-v2.head"),
            &[self.root.join("genesis.json.head"), cache.to_owned()],
        )
    }

    // Other balances are requested only while opening the switcher.
    pub fn balances(self) -> Result<BTreeMap<String, String>> {
        let client = self.client();
        let (mut names, mut others) = (Vec::new(), Vec::new());
        for wallet in self.wallets {
            let address = wallet.address.parse().map_err(|_| "profile")?;
            if address != self.address {
                names.push(wallet.address);
                others.push((address, wallet.next));
            }
        }
        let read = client.accounts(&others);
        Ok(names.into_iter().zip(read).filter_map(|(name, status)| Some((name, money::show(status.spendable?)))).collect())
    }

    pub fn solana_address(&self) -> Option<String> {
        Self::cached_address(&self.root, &self.address.to_string())
    }

    fn cached_address(root: &Path, address: &str) -> Option<String> {
        crate::chains::verified_solana(root, address)
    }

    pub fn snapshot(&self, online: bool) -> Result<Snapshot> {
        self.snapshot_asking(online, &|| Some(activity::Trades::default()))
    }

    pub fn snapshot_asking(&self, online: bool, market: &Ask) -> Result<Snapshot> {
        let address = self.address.to_string();
        let prefs: BTreeMap<String, Pref> = json(&self.root.join("prefs.json"))?;
        let contacts: Vec<Contact> = json(&self.root.join("contacts.json")).unwrap_or_default();
        let contacts = contacts
            .into_iter()
            .filter(|c| {
                c.address.parse::<AccountId>().is_ok()
                    || orien_swap::solana::address(&c.address).is_ok()
            })
            .map(|c| (c.address, c.name))
            .collect::<BTreeMap<_, _>>();
        // Only wallets still in the address book: a removed one stays removed.
        let people = crate::contacts::members(&self.root)
            .into_iter()
            .map(|m| Person {
                id: m.id,
                name: m.name,
                wallets: m
                    .wallets
                    .into_iter()
                    .filter(|w| contacts.contains_key(&w.address))
                    .map(|mut w| {
                        w.solana = w.solana.filter(|s| contacts.contains_key(s));
                        w
                    })
                    .collect(),
            })
            .collect();
        let mut history: BTreeMap<String, activity::Account> =
            json(&self.root.join("activity.json")).map_err(|_| "history")?;
        let mut account = history.remove(&address).unwrap_or_default();
        drop(history);
        let mut overview = Overview {
            address,
            balance: None,
            staked: None,
            answered: 0,
            validators: 0,
            epoch: 0,
            quorum: false,
            offline: false,
        };
        let mut history_local = true;
        let mut payment = payments::State::local(self, self.next);
        if online {
            let client = self.client();
            let status = client.account(&self.address, self.next);
            payment.reconcile(self, &client, &status);
            let committee = client.committee();
            let reached: u64 = status
                .views
                .iter()
                .enumerate()
                .filter(|(_, v)| v.is_some())
                .map(|(index, _)| committee.stake_of(index as u16))
                .sum();
            overview.answered = client.answering(&self.address, &status);
            overview.offline = overview.answered == 0;
            overview.quorum = committee.has_quorum(reached);
            overview.validators = client.validators();
            overview.epoch = client.epoch();
            if !overview.offline {
                overview.balance = status.spendable.map(money::show);
                let own = status.proven.as_ref().map_or(0, |a| {
                    a.staked as u128
                        + a.unstaking as u128
                        + a.releases
                            .iter()
                            .map(|(_, units)| *units as u128)
                            .sum::<u128>()
                });
                let since = status.proven.as_ref().map_or(0, |a| a.seq);
                let fresh = staking::fresh(&client, &self.address, since, Some(status.seq)).added();
                let stake = own + staking::held(&client, &self.address).unwrap_or(0) + fresh;
                overview.staked = (stake > 0).then(|| money::show(stake as i128));
                history_local = self.update_history(&client, &mut account, market).is_none();
            }
        }
        let entries = activity::newest_first(account)
            .into_iter()
            .map(|entry| {
                // The amount on a commission or unstake request isn't an extra debit.
                let total = (entry.direction == activity::Direction::Sent
                    && entry.fee > 0
                    && !matches!(entry.note.as_deref(), Some("unstake" | "commission")))
                .then(|| money::show(i128::from(entry.amount) + i128::from(entry.fee)));
                Row {
                    reference: entry.order,
                    total,
                    time: entry.time,
                    kind: entry.kind,
                    note: entry.note,
                    direction: entry.direction,
                    counterparty: entry.counterparty,
                    amount: money::show(entry.amount.into()),
                    fee: (entry.fee > 0).then(|| money::show(entry.fee.into())),
                    finalized: None,
                }
            })
            .collect();
        Ok(Snapshot {
            overview,
            payment,
            entries,
            contacts,
            people,
            history_local,
            wallet_name: self.name.clone(),
            hidden: prefs.get("hide").is_some_and(|p| p.value == "on"),
            language: prefs.get("lang").map(|p| p.value.clone()),
            solana_address: self.solana_address(),
            wallets: self.wallets.clone(),
        })
    }

    /// What is known of this wallet's trades: from this computer's own files,
    /// and from the network and the Market when an order it sent may be one
    /// made on another device. They are asked once about each order.
    fn trades(&self, client: &Client, account: &activity::Account, received: &[Received], market: &Ask) -> activity::Trades {
        /// By wallet: what they said, how far they were asked, and when last.
        type Heard = (activity::Trades, u64, Option<Instant>);
        static HEARD: Mutex<BTreeMap<String, Heard>> = Mutex::new(BTreeMap::new());
        let owner = self.address.to_string();
        let heard = || HEARD.lock().unwrap_or_else(|e| e.into_inner());
        let mut trades = crate::exchange::trades(&self.root, &owner);
        let (known, asked, last) = heard().get(&owner).cloned().unwrap_or_default();
        trades.add(known);
        if activity::unexplained(account, received, &trades, asked) && last.is_none_or(|at| at.elapsed() >= ASK_EVERY) {
            let (said, selling) = (market(), client.sales(&self.address));
            let whole = said.is_some() && selling.is_ok();
            let mut found = said.unwrap_or_default();
            found.agents.extend(selling.iter().flat_map(|now| &now.sales).map(|(_, sale, _)| sale.agent.to_string()));
            trades.add(found.clone());
            let mut heard = heard();
            let known = heard.entry(owner).or_default();
            known.0.add(found);
            known.2 = Some(Instant::now());
            if whole {
                known.1 = known.1.max(activity::asked_to(account, received));
            }
        }
        trades
    }

    // Only merge a complete reply. Never call the 1.x persistence routines.
    fn update_history(&self, client: &Client, account: &mut activity::Account, market: &Ask) -> Option<()> {
        // The hours this app has read since it opened aren't asked for again.
        static KEPT: Mutex<BTreeMap<(PathBuf, AccountId), Past>> = Mutex::new(BTreeMap::new());
        let kept = || KEPT.lock().unwrap_or_else(|e| e.into_inner());
        let key = (self.root.clone(), self.address);
        let start = account.history.unwrap_or(0);
        let before = kept().get(&key).filter(|past| past.start == start).cloned();
        let last_since = before.as_ref().map(|past| past.since);
        let mut past = before.filter(Past::good).unwrap_or(Past::from(start));
        let (mut from, mut received, mut unknown) =
            (past.next, std::mem::take(&mut past.entries), std::mem::take(&mut past.unknown));
        for _ in 0..200 {
            let page = client.activity(&self.address, from, MAX_ENTRIES)?;
            if page.epoch < from {
                return None;
            }
            if from == start {
                past.at = Instant::now();
                past.since = page.since;
                past.sure = page.since <= start || last_since == Some(page.since);
            }
            received.extend(page.entries);
            unknown.extend(page.unknown);
            match page.next {
                Some(next) if next > from => from = next,
                Some(_) => return None,
                None => {
                    // As the validators said it: the lines below date it anew.
                    past.keep(page.epoch, &received, &unknown);
                    kept().insert(key, past);
                    let trades = self.trades(client, account, &received, market);
                    let owner = self.address.to_string();
                    // After `trades`, which tells the hour under way by its missing times.
                    seen::date(&self.root, &owner, &mut received, &crate::exchange::placed(&self.root, &owner));
                    activity::merge_history(
                        account,
                        page.epoch,
                        &unknown,
                        received,
                        &|amount| self.genesis.fee.on(&Kind::Payment, amount),
                        &trades,
                    );
                    return Some(());
                }
            }
        }
        None
    }
}

/// The part of a wallet's activity that no longer changes, kept while the app
/// is open: closed hours, as the validators recorded them.
#[derive(Clone)]
struct Past {
    /// The first epoch read.
    start: u64,
    /// Since when the validator that told it has kept a record.
    since: u64,
    /// Whether `since` is the best anyone has, and not one that joined later
    /// answering while the others couldn't be reached.
    sure: bool,
    at: Instant,
    /// The epoch to ask from now.
    next: u64,
    entries: Vec<Received>,
    unknown: Vec<u64>,
}

impl Past {
    /// The last closed hours are read again, as validators may still be
    /// writing them down, and so are ones missing among the last two days.
    const AGAIN: u64 = 2;
    const MISSING: u64 = 48;

    fn from(start: u64) -> Self {
        Self { start, since: 0, sure: false, at: Instant::now(), next: start, entries: Vec::new(), unknown: Vec::new() }
    }

    /// Keeps what won't change of everything read from `start` up to `epoch`,
    /// the one under way.
    fn keep(&mut self, epoch: u64, entries: &[Received], unknown: &[u64]) {
        let recent = epoch.saturating_sub(Self::MISSING);
        let undated = entries.iter().filter(|item| item.time.is_none()).map(|item| item.epoch);
        self.next = unknown
            .iter()
            .copied()
            .filter(|missing| *missing >= recent)
            .chain(undated)
            .chain([epoch.saturating_sub(Self::AGAIN)])
            .min()
            .unwrap_or(epoch)
            .max(self.start);
        self.entries = entries.iter().filter(|item| item.epoch < self.next).cloned().collect();
        self.unknown = unknown.iter().copied().filter(|missing| *missing < self.next).collect();
    }

    fn good(&self) -> bool {
        self.sure || self.at.elapsed() < Duration::from_secs(600)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Reading on from what is kept gives the same as reading it all again,
    /// also while validators are still writing down an hour.
    #[test]
    fn kept_activity_is_what_reading_it_all_again_gives() {
        use orien_ledger::Income;
        // What a validator says from an epoch on: two entries an hour, `gap`
        // not written down.
        let read = |from: u64, epoch: u64, gap: &[u64]| {
            let hours = (from..=epoch).filter(|e| !gap.contains(e));
            let entries: Vec<Received> = hours
                .flat_map(|e| {
                    [1, 2].map(|n| Received { epoch: e, time: (e < epoch).then_some(e * 3_600), income: Income::Payment, amount: e * 10 + n, counterparty: None, order: None })
                })
                .collect();
            (entries, gap.iter().copied().filter(|e| *e >= from).collect::<Vec<_>>())
        };
        let mut past = Past::from(5);
        // Epoch 7 was never written down; 99 and 100 are late.
        for (epoch, gap) in [(99, vec![7]), (99, vec![7]), (100, vec![7, 99]), (101, vec![7, 99, 100]), (102, vec![7]), (160, vec![7])] {
            let (fresh, missing) = read(past.next, epoch, &gap);
            let (mut entries, mut unknown) = (past.entries.clone(), past.unknown.clone());
            entries.extend(fresh);
            unknown.extend(missing);
            assert_eq!((entries.clone(), unknown.clone()), read(5, epoch, &gap), "epoch {epoch}");
            past.keep(epoch, &entries, &unknown);
            assert!(past.next <= epoch - 2 && past.entries.iter().all(|item| item.time.is_some()));
        }
        assert_eq!(past.next, 158, "only the last hours are asked for again");
    }

    #[test]
    fn test_builds_never_name_the_real_wallets_files() {
        let id = Some("network.orien.wallet.test");
        assert_eq!(folder_for(None), "network.orien.wallet");
        assert_eq!(folder_for(id), "network.orien.wallet.test");
        let services = [
            concat!("network.orien.wallet2", ".orn"),
            concat!("network.orien.wallet", ".vault"),
        ];
        for service in services {
            assert_eq!(keychain_for(None, service), service);
            let test = keychain_for(id, service);
            assert!(test.starts_with("network.orien.wallet.test/"), "{test}");
        }
        let home = Some("/Users/someone".into());
        assert_eq!(
            shared_file_for(None, None, home.clone()).unwrap(),
            PathBuf::from("/Users/someone/.orien/wallet")
        );
        assert_eq!(
            shared_file_for(None, Some("/elsewhere".into()), home.clone()).unwrap(),
            PathBuf::from("/elsewhere/wallet")
        );
        // ORIEN_HOME (the real command-line wallet) is ignored by a test build.
        assert_eq!(
            shared_file_for(id, Some("/Users/someone/.orien".into()), home).unwrap(),
            PathBuf::from("/Users/someone/.network.orien.wallet.test/wallet")
        );
    }

    /// The iPhone wallet is the very file 1.x keeps (an update over 1.x must
    /// find it), and a test build's is somewhere else.
    #[test]
    fn the_iphone_wallet_is_where_1x_keeps_it() {
        let home = Some("/var/mobile/Containers/Data/Application/ABC".into());
        assert_eq!(
            phone_file_for(None, home.clone()).unwrap(),
            PathBuf::from("/var/mobile/Containers/Data/Application/ABC/Library/Application Support/orien/wallet")
        );
        let test = phone_file_for(Some("network.orien.wallet.test"), home).unwrap();
        assert!(!test.starts_with("/var/mobile/Containers/Data/Application/ABC/Library/Application Support/orien"));
        assert!(phone_file_for(None, None).is_err());
    }

    /// After an update the iPhone gives the app a new folder, so every path
    /// 1.x saved points into the old one. The open wallet (the main one, or
    /// one in `wallets/`) must still be found, by name.
    #[test]
    fn iphone_paths_from_an_old_app_folder_are_found() {
        let dir = std::env::temp_dir().join(format!("orien-moved-test-{}", std::process::id()));
        let root = dir.join(REAL_FOLDER);
        fs::create_dir_all(root.join("wallets")).unwrap();
        fs::create_dir_all(dir.join("orien")).unwrap();
        let shared = dir.join("orien/wallet");
        let main = "ab".repeat(32);
        let extra = "cd".repeat(32);
        fs::write(&shared, json!({"address": main, "next_seq": 1}).to_string()).unwrap();
        fs::write(root.join("wallets/wallet-1.wallet"), json!({"address": extra, "next_seq": 2}).to_string()).unwrap();
        let old = PathBuf::from("/var/mobile/Containers/Data/Application/OLD/Library/Application Support");
        let settings = |current: PathBuf| {
            json!({"current": current, "wallets": [
                {"path": old.join("orien/wallet"), "name": "Spending"},
                {"path": old.join("network.orien.wallet/wallets/wallet-1.wallet"), "name": "Savings"}]})
        };
        fs::write(root.join("settings.json"), settings(old.join("orien/wallet")).to_string()).unwrap();
        let profile = Profile::from_paths(&root, &shared, None).unwrap();
        assert_eq!(profile.address.to_string(), main);
        assert_eq!(profile.name, "Spending");
        assert_eq!(profile.wallets.len(), 2);
        assert_eq!(profile.wallets[1].name, "Savings");
        fs::write(
            root.join("settings.json"),
            settings(old.join("network.orien.wallet/wallets/wallet-1.wallet")).to_string(),
        )
        .unwrap();
        let profile = Profile::from_paths(&root, &shared, None).unwrap();
        assert_eq!(profile.address.to_string(), extra);
        assert_eq!(profile.name, "Savings");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_wallet_password_also_verifies_its_receiving_addresses() {
        let dir = std::env::temp_dir().join(format!("orien-verify-{}", getrandom::u64().unwrap()));
        let root = dir.join(REAL_FOLDER);
        fs::create_dir_all(&root).unwrap();
        let shared = dir.join("wallet");
        let password = Some("disposable test fixture");
        Wallet::from_master_with_password(&shared, [61; 32], 1, password).unwrap();
        let other = Wallet::from_master(&dir.join("other"), [62; 32], 1).unwrap();
        let profile = Profile::from_paths(&root, &shared, None).unwrap();
        // Nothing verified on this device yet: the strip shows.
        assert!(profile.solana_address().is_none());
        // Another wallet's unlock never verifies this one's addresses.
        crate::payments::verify_addresses(&profile, &other);
        assert!(profile.solana_address().is_none());
        assert!(crate::chains::verified_solana(&root, &other.address().to_string()).is_none());
        // Opening this wallet with its password for any action does.
        let opened = Wallet::open(&shared, password).unwrap();
        crate::payments::verify_addresses(&profile, &opened);
        use orien_swap::solana::{Keypair, text};
        let expected = text(&Keypair::from_secret(&opened.solana_devnet_secret()).pubkey());
        assert_eq!(profile.solana_address().as_deref(), Some(expected.as_str()));
        let reread = Profile::from_paths(&root, &shared, None).unwrap().snapshot(false).unwrap();
        assert_eq!(reread.solana_address.as_deref(), Some(expected.as_str()));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bundle_id_and_build_must_agree() {
        let test = Some("network.orien.wallet.test");
        assert!(identity_problem(None, "network.orien.wallet").is_none());
        // Live has its own wallet too, and won't start on the real one.
        let live = Some("network.orien.wallet2.live");
        assert!(identity_problem(live, "network.orien.wallet2.live").is_none());
        assert!(identity_problem(None, "network.orien.wallet2.live").is_some());
        assert!(identity_problem(live, "network.orien.wallet").is_some());
        assert!(identity_problem(test, "network.orien.wallet.test").is_none());
        // A test build under the real (or any other) id.
        assert!(identity_problem(test, "network.orien.wallet").is_some());
        assert!(identity_problem(test, "network.orien.wallet2.preview").is_some());
        assert!(identity_problem(Some("network.orien.wallet"), "network.orien.wallet").is_some());
        // A .test bundle compiled without ORIEN_TEST_ID would read the real
        // profile: it must refuse to start.
        assert!(identity_problem(None, "network.orien.wallet.test").is_some());
    }

    /// Every profile folder and Keychain name in the 2.0 sources goes through
    /// FOLDER / keychain(), so a test build can't reach the real ones.
    #[test]
    fn no_hard_coded_profile_or_keychain_names() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = vec![here.join("../../src/biometric.rs"), here.join("../../src/approval.rs")];
        let mut dirs = vec![here.join("src")];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    files.push(path);
                }
            }
        }
        let banned = [
            ".join(\"network.orien.wallet\")",
            "\"network.orien.wallet.vault\"",
            "\"network.orien.wallet2.orn\"",
            "join(\".orien\")",
            "SERVICE: &str = \"network.orien.wallet\"",
            "SERVICE: &str = \"network.orien.wallet.offer\"",
        ];
        for file in files {
            let text = fs::read_to_string(&file).unwrap();
            for (n, line) in text.lines().enumerate() {
                let allowed = line.contains("keychain(\"") || line.contains("\\\"");
                for bad in banned {
                    assert!(
                        allowed || !line.contains(bad),
                        "{}:{}: use profile::FOLDER / profile::keychain(): {line}",
                        file.display(),
                        n + 1
                    );
                }
            }
        }
    }

    #[test]
    fn selected_account_only_and_no_profile_changes() {
        let dir = std::env::temp_dir().join(format!("orien-reader-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let address = "ab".repeat(32);
        let peer = "cd".repeat(32);
        let file = dir.join("selected.wallet");
        let shared = dir.join("shared.wallet");
        let fixtures = [
            (file.clone(), json!({"address":address, "next_seq":1})),
            (shared.clone(), json!({"address":peer, "next_seq":5})),
            (
                dir.join("settings.json"),
                json!({"current":file,"wallets":[{"path":file,"name":"Selected"}]}),
            ),
            (
                dir.join("activity.json"),
                json!({
                    address.clone(): {"entries":[{"direction":"sent","fee":2500000,"amount":2500000000_u64,"time":9,"counterparty":peer,"order":format!("{address}/8")}],
                        "open":[{"direction":"received","kind":"mining","amount":1,"time":10}]},
                    peer.clone(): {"entries":[{"direction":"sent","amount":42,"time":100,"note":"unstake","fee":1}]}
                }),
            ),
            (
                dir.join("contacts.json"),
                json!([{"name":"Alice","address":peer}]),
            ),
            (
                dir.join("wallet-icons.json"),
                json!({peer.clone():{"emoji":"🌙","updated":1}}),
            ),
            (
                dir.join("members.json"),
                json!([{"id":7,"name":"alice","updated":1,"wallets":[
                    {"address":peer,"solana":"DAeXj31NAoSgno7SiFX7t4tWoMDBtpN9rn8c2X7WNtYE"},
                    {"address":"ef".repeat(32),"name":"Removed"}]}]),
            ),
            (dir.join("prefs.json"), json!({"hide":{"value":"on"}})),
        ];
        for (path, value) in &fixtures {
            fs::write(path, value.to_string()).unwrap();
        }
        let profile = Profile::from_paths(&dir, &shared, None).unwrap();
        let result = profile.snapshot(false).unwrap();
        assert_eq!(result.overview.address, address);
        assert_eq!(result.wallet_name, "Selected");
        assert_eq!(result.wallets.len(), 2);
        assert_eq!(result.wallets[0].icon.as_deref(), Some("🌙"));
        let alternate = Profile::from_paths(&dir, &shared, Some(&peer))
            .unwrap()
            .snapshot(false)
            .unwrap();
        assert_eq!(alternate.overview.address, peer);
        assert_eq!(alternate.entries.len(), 1);
        assert_eq!(alternate.entries[0].amount, "0.000000042");
        assert!(alternate.entries[0].total.is_none());
        assert_eq!(
            Profile::from_paths(&dir, &shared, None)
                .unwrap()
                .address
                .to_string(),
            address
        );
        assert!(Profile::from_paths(&dir, &shared, Some("/tmp/not-a-wallet")).is_err());
        assert!(Profile::from_paths(&dir, &shared, Some(&"ff".repeat(32))).is_err());
        assert!(result.hidden && result.history_local && result.overview.balance.is_none());
        assert_eq!(result.entries.len(), 2);
        assert_eq!(result.entries[0].amount, "0.000000001");
        assert_eq!(result.contacts[&peer], "Alice");
        // A member's wallets, as far as they're still in the address book.
        assert_eq!((result.people[0].id, result.people[0].name.as_str()), (7, "alice"));
        assert_eq!(result.people[0].wallets.len(), 1);
        assert_eq!(result.people[0].wallets[0].address, peer);
        assert!(result.people[0].wallets[0].solana.is_none());
        assert_eq!(
            result.entries[1].reference.as_ref().unwrap(),
            &format!("{address}/8")
        );
        assert_eq!(result.entries[1].total.as_deref(), Some("2.5025"));
        assert_eq!(result.entries[1].fee.as_deref(), Some("0.0025"));
        let payload = serde_json::to_string(&result).unwrap();
        assert!(!payload.contains("selected.wallet") && !payload.contains("next_seq"));
        for (path, value) in &fixtures {
            assert_eq!(fs::read_to_string(path).unwrap(), value.to_string());
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), fixtures.len());
        fs::remove_file(file).unwrap();
        assert!(matches!(
            Profile::from_paths(&dir, &shared, None),
            Err("missing")
        ));
        fs::remove_dir_all(dir).unwrap();
    }
}
