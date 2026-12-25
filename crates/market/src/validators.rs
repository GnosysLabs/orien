//! The validators people can stake behind, for Orien Wallet's Staking
//! screen: what stands behind each, the commission it takes, who runs it,
//! and whether it is fit to be staked behind.
//!
//! The network's rules take a stake behind any validator. This list is
//! stricter on purpose: a wallet offers a validator only when every check
//! here passes, and shows the others greyed out with the reason in plain
//! words, so that its operator knows what to fix. The checks run here and
//! not in the network because validators could never all agree on, say,
//! whether a port is open.
//!
//! A validator's name, picture and "about" are the page its operator wrote
//! for it (see `validator_pages`), or failing that the operator's own Orien
//! Network profile. Either way the operator proves the validator is theirs
//! the way any wallet is proven: by verifying the wallet whose stake backs
//! it, which takes a payment only that wallet can sign. So nobody can put a
//! name on someone else's validator, and the words are screened like any
//! profile's.

use crate::api::{App, Failure};
use crate::validator_health::{self, Access};
use crate::wallets::{MinersSay, Payments, Probe};
use axum::Json;
use axum::extract::State;
use axum::http::header;
use axum::response::IntoResponse;
use orien_ledger::delegation::{MAX_COMMISSION, WEIGHT_CAP};
use orien_ledger::{AccountId, Kind, Member, Operator, coins};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The names validators go by, by account: the validator's own page, or
/// failing that its operator's profile, as the Staking screen shows them.
/// Validators nobody has named are left out.
pub(crate) fn names(store: &crate::store::Store, accounts: &[String]) -> HashMap<String, String> {
    if accounts.is_empty() {
        return HashMap::new();
    }
    let profiles: HashMap<String, crate::proofs::WalletProfile> =
        store.wallet_profiles(accounts, None).unwrap_or_default().into_iter().collect();
    let pages: HashMap<String, crate::validator_pages::Page> =
        store.validator_pages(accounts).unwrap_or_default().into_iter().collect();
    profiles
        .into_iter()
        .map(|(account, profile)| {
            // Only a page whose writer is still the wallet's owner counts.
            let name = pages.get(&account).map_or(profile.name, |page| page.name.clone());
            (account, name)
        })
        .filter(|(_, name)| !name.trim().is_empty())
        .collect()
}

/// An unset commission always charges the maximum. A lower rate agreed
/// by quorum (including zero) proves the operator chose it. At the cap
/// the record is needed to distinguish an explicit choice from the default.
fn checkpoint_commission(operator: &Operator, agreed: bool, lookup: impl FnOnce() -> Option<bool>) -> Option<bool> {
    if agreed && operator.commission < MAX_COMMISSION {
        Some(true)
    } else {
        lookup()
    }
}

/// A validator with a commission set since the last checkpoint, as the
/// network now holds it: a cut, or a first setting, holds at once and drops
/// a raise on its way; a raise waits, as the list already shows it.
fn with_fresh(operator: &Operator, fresh: Option<u32>) -> Operator {
    let mut operator = operator.clone();
    if let Some(rate) = fresh
        && rate <= operator.commission
    {
        operator.commission = rate;
        operator.raise = None;
    }
    operator
}

/// What the orders of the hour under way changed for each validator: its
/// own stake, what others have behind it, and how many others that is.
#[derive(Default)]
struct Hour {
    own: HashMap<AccountId, i128>,
    delegated: HashMap<AccountId, i128>,
    backers: HashMap<AccountId, i64>,
}

impl Hour {
    fn read(payments: &dyn Payments, orders: &[orien_ledger::Order]) -> Hour {
        let mut hour = Hour::default();
        // Each staker's coins behind each validator: at the checkpoint, and now.
        let mut pairs: HashMap<(AccountId, AccountId), (u64, i128)> = HashMap::new();
        for order in orders {
            match order.kind {
                Kind::Stake { .. } => *hour.own.entry(order.from).or_default() += order.amount as i128,
                Kind::Unstake => *hour.own.entry(order.from).or_default() -= order.amount as i128,
                Kind::Delegate | Kind::Undelegate => {
                    let pair = pairs.entry((order.from, order.to)).or_insert_with(|| {
                        let before = payments.behind(&order.from, &order.to);
                        (before, before as i128)
                    });
                    let change = if matches!(order.kind, Kind::Delegate) {
                        order.amount as i128
                    } else {
                        -(order.amount as i128).min(pair.1)
                    };
                    pair.1 += change;
                    *hour.delegated.entry(order.to).or_default() += change;
                }
                _ => {}
            }
        }
        for ((_, operator), (before, now)) in pairs {
            let change = i64::from(now > 0) - i64::from(before > 0);
            *hour.backers.entry(operator).or_default() += change;
        }
        hour
    }

    fn apply(&self, operator: &Operator) -> Operator {
        let mut operator = operator.clone();
        let moved = |value: u64, change: Option<&i128>| (value as i128 + change.copied().unwrap_or(0)).clamp(0, u64::MAX as i128) as u64;
        operator.own = moved(operator.own, self.own.get(&operator.account));
        operator.delegated = moved(operator.delegated, self.delegated.get(&operator.account));
        let backers = operator.backers as i64 + self.backers.get(&operator.account).copied().unwrap_or(0);
        operator.backers = backers.clamp(0, u32::MAX as i64) as u32;
        operator
    }
}

/// How long one look at the validators is good for.
const FRESH: Duration = Duration::from_secs(60);
/// How long a validator may stay on the release before the newest: a day,
/// which is longer than validators that update themselves ever take.
const GRACE: Duration = Duration::from_secs(24 * 3600);
/// A validator must have served this many of the latest checkpoints before
/// its record says anything.
const SERVED_ENOUGH: usize = 3;

/// One thing a validator must get right before a wallet offers it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Check {
    /// A fixed word for the check, for apps: reachable, agreeing, current,
    /// chosen, room, named, priced, steady.
    pub id: &'static str,
    pub ok: bool,
    /// What was found, in plain words. For a failing check, what to fix.
    pub says: String,
}

/// A commission raise on its way.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Raise {
    /// The first epoch that pays at the new rate.
    pub from_epoch: u64,
    pub percent: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Listed {
    /// The operator's account: what an order to stake behind it names.
    pub account: String,
    /// Where the validator is reached.
    pub address: String,
    /// Amounts are in ORN's smallest units, written out.
    pub own_stake: String,
    pub staked_behind: String,
    pub backers: u32,
    /// How many more units behind it would still earn in full.
    pub room: String,
    pub commission_percent: String,
    /// None means temporarily unverified. Only an established absence is false.
    pub commission_set: Option<bool>,
    pub raise: Option<Raise>,
    /// Its weight in this epoch's vote and its share of it, from 0 to 1.
    /// None when it is not one of this epoch's validators.
    pub weight: Option<String>,
    pub vote_share: Option<f64>,
    /// Of the latest checkpoints, how many it was a validator for and how
    /// many included its statement.
    pub served: usize,
    pub agreed: usize,
    /// The release it runs, if it says.
    pub release: Option<String>,
    pub node_epoch: Option<u64>,
    pub public_access: Access,
    /// What miners say about reaching it, for its operator to read.
    /// Wallets up to 2.9.3 look for this as `miner_reports`, and warn
    /// everyone about it on the validator's card. It is often a bad route,
    /// no fault of the validator's, so it is not sent by that name.
    pub operator_reports: Option<MinersSay>,
    /// What it goes by: the name, the words about it and the picture its
    /// operator gave it, or their own Orien Network profile when they gave
    /// it none. None until they have verified the validator's wallet.
    pub profile: Option<serde_json::Value>,
    /// Whether that is the validator's own page rather than its operator's
    /// profile.
    pub own_page: bool,
    /// Its operator's Orien Network profile, once they have verified the
    /// validator's wallet: who stands behind it, whatever it goes by.
    pub operator: Option<serde_json::Value>,
    pub checks: Vec<Check>,
    /// Every check passes and the network takes these orders: a wallet may
    /// offer it.
    pub stakeable: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Directory {
    /// The epoch the list is for: things as the checkpoint before it left
    /// them.
    pub epoch: u64,
    /// Whether the network takes orders to stake behind validators yet,
    /// and the epoch it does from, once one is set.
    pub open: bool,
    pub opens_at: Option<u64>,
    /// The least stake of its own a validator needs, in units.
    pub min_stake: String,
    /// Coins behind a validator count up to this many times its own stake.
    pub weight_cap: u64,
    /// The newest release any listed validator runs.
    pub newest_release: Option<String>,
    pub validators: Vec<Listed>,
}

/// What the directory remembers between looks.
#[derive(Default)]
pub struct Validators {
    refresh: Mutex<()>,
    known: Mutex<Option<Known>>,
    /// The newest release seen, and when it was first seen.
    newest: Mutex<Option<(String, Instant)>>,
}

/// The last look, with each operator as the checkpoint and this hour's
/// commission left it, before this hour's stakes: those are read again
/// every few seconds, so a stake shows on the card almost at once.
struct Known {
    at: Instant,
    found: Directory,
    base: Vec<Operator>,
    hour_at: Instant,
}

/// How long one read of this hour's stakes is good for.
const HOUR_FRESH: Duration = Duration::from_secs(2);

/// Millionths as a percentage, without needless decimals: 75,000 is "7.5".
pub fn percent(rate: u32) -> String {
    let text = format!("{}.{:04}", rate / 10_000, rate % 10_000);
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A release as numbers, to tell newer from older: "1.11.0" is [1, 11, 0].
fn numbers(release: &str) -> Option<Vec<u64>> {
    let parts: Option<Vec<u64>> = release.trim().split('.').map(|part| part.parse().ok()).collect();
    parts.filter(|parts| !parts.is_empty())
}

/// The newer of two releases; one that does not read as numbers loses.
fn newer<'a>(one: &'a str, other: &'a str) -> &'a str {
    match (numbers(one), numbers(other)) {
        (Some(a), Some(b)) if b > a => other,
        (None, Some(_)) => other,
        _ => one,
    }
}

/// Everything known about one validator when it is checked.
pub struct Seen<'a> {
    pub operator: &'a Operator,
    /// How many more coins behind it would still earn in full.
    pub room: u64,
    /// Its place among this epoch's validators, if it has one.
    pub member: Option<&'a Member>,
    pub validators: usize,
    pub min_stake: u64,
    /// Checkpoints it was a validator for, and those of them it holds.
    pub served: usize,
    pub agreed: usize,
    /// What it said when asked as a wallet asks; None when it did not.
    pub probe: Option<&'a Probe>,
    /// What miners report about reaching it this hour.
    pub miners: MinersSay,
    /// The newest release any validator runs, and whether it has been out
    /// long enough that every validator should be on it.
    pub newest: Option<&'a str>,
    pub settled: bool,
    /// The name its operator goes by, if they have put one to it.
    pub named: Option<&'a str>,
    /// Whether its operator has ever set its commission; None when no
    /// validator could say.
    pub priced: Option<bool>,
}

/// Whether more coins behind it would still earn in full.
fn room_check(operator: &Operator, room: u64) -> Check {
    let says = match room {
        0 if operator.room() == 0 => format!(
            "Full: coins behind it count up to {WEIGHT_CAP} times its own stake, and it is there. More would \
             not count or earn."
        ),
        0 => "Full: it has reached an eighth of the vote.".into(),
        room => format!("It has room for {} more ORN.", coins(room as i128)),
    };
    Check { id: "room", ok: room > 0, says }
}

/// The checks, in the order a wallet shows them.
pub fn checks(seen: &Seen) -> Vec<Check> {
    let operator = seen.operator;
    let orn = |units: u64| coins(units as i128);
    let mut checks = Vec::new();
    let mut check = |id, ok: bool, says: String| checks.push(Check { id, ok, says });

    match seen.probe {
        // It answers this server, whose address is a validator's, but the
        // miners say it does not answer them: it lets in only validators, or
        // too few connections for everyone. Said in miners, as the rule
        // counts them, with their share of the reports.
        Some(_) if seen.miners.out_of_reach => check(
            "reachable",
            false,
            format!(
                "{} could not reach this validator at {} this hour. Open that port to everyone, and allow enough \
                 connections for all of them.",
                match seen.miners.miners {
                    0 => format!("Miners in {} of {} reports", seen.miners.against, seen.miners.reports),
                    miners => format!(
                        "{} of {} miners ({}% of the mining)",
                        seen.miners.miners_against,
                        miners,
                        seen.miners.against * 100 / seen.miners.reports.max(1)
                    ),
                },
                operator.address
            ),
        ),
        Some(_) => check("reachable", true, "It answered the directory server.".into()),
        None => check(
            "reachable",
            false,
            format!(
                "The directory server could not reach {}. Check public access and server limits.",
                operator.address
            ),
        ),
    }

    // 22 of 24, or the same share of fewer.
    let (served, agreed) = (seen.served, seen.agreed);
    if seen.member.is_none() && served == 0 {
        check("agreeing", false, "It has not been one of the validators in the last day.".into());
    } else if served < SERVED_ENOUGH {
        check(
            "agreeing",
            false,
            format!("New: it has been a validator for {served} checkpoint(s). It needs {SERVED_ENOUGH} to show it keeps up."),
        );
    } else if agreed * 12 >= served * 11 {
        check("agreeing", true, format!("Agreed on {agreed} of its last {served} checkpoints."));
    } else {
        check(
            "agreeing",
            false,
            format!("Agreed on only {agreed} of its last {served} checkpoints. It is often offline or behind."),
        );
    }

    match (seen.probe, seen.probe.and_then(|probe| probe.release.as_deref()), seen.newest) {
        (None, ..) => check("current", false, "It did not answer, so the release it runs is unknown.".into()),
        (Some(_), None, _) => check(
            "current",
            false,
            "It runs a release from before staking behind validators. Update it with `orien update`.".into(),
        ),
        (Some(_), Some(release), Some(newest)) if newer(release, newest) != release && seen.settled => check(
            "current",
            false,
            format!("It runs release {release}; the newest is {newest}. Update it with `orien update`."),
        ),
        (Some(_), Some(release), _) => check("current", true, format!("Runs release {release}.")),
    }

    match seen.member {
        Some(_) => check("chosen", true, format!("One of this hour's {} validators.", seen.validators)),
        None if operator.own < seen.min_stake => check(
            "chosen",
            false,
            format!(
                "Its own stake is {} ORN, under the {} ORN a validator needs. Coins behind it would earn nothing.",
                orn(operator.own),
                orn(seen.min_stake)
            ),
        ),
        None => check(
            "chosen",
            false,
            "It is not one of this hour's validators, so coins behind it would earn nothing.".into(),
        ),
    }

    let room = room_check(operator, seen.room);
    check(room.id, room.ok, room.says);

    match seen.named {
        Some(name) => check("named", true, format!("Run by {name}.")),
        None => check(
            "named",
            false,
            "Nobody has put a name to it. Its operator verifies the validator's wallet in Orien Wallet, and their \
             profile shows here."
                .into(),
        ),
    }

    match seen.priced {
        Some(true) => check("priced", true, format!("Its commission is {}%.", percent(operator.commission))),
        Some(false) => check(
            "priced",
            false,
            format!(
                "Its operator has not set a commission, so it would take the most allowed, {}%. Set one in Orien \
                 Wallet, under Staking, or with `orien commission`. It shows here after the next checkpoint.",
                percent(operator.commission)
            ),
        ),
        None => check("priced", false, "Whether its operator has set a commission could not be read just now.".into()),
    }

    match operator.raise {
        None => check("steady", true, "No commission raise on the way.".into()),
        Some((from, rate)) => check(
            "steady",
            false,
            format!(
                "Its commission rises from {}% to {}% with epoch {from}. Staking opens again once it has.",
                percent(operator.commission),
                percent(rate)
            ),
        ),
    }
    checks
}

/// Whether a staked validator's vote is suspended: it then weighs next to
/// nothing, whatever is staked with it.
pub(crate) fn suspended(member: &Member) -> bool {
    member.account.is_some() && member.stake == orien_ledger::attendance::OUT_WEIGHT
}

// Directory eligibility only. One failed outside observer cannot veto a listing.
fn availability(checks: &mut Vec<Check>, network: u64, reported: Option<u64>, access: Access, member: Option<&Member>) {
    if let Some(epoch) = reported.filter(|epoch| *epoch != network) {
        checks.push(Check { id: "sync", ok: false, says: format!(
            "This validator reports epoch {epoch}. The network is on epoch {network}. Check synchronization and the running release."
        ) });
    }
    if access.tested.saturating_sub(access.current) >= 2 {
        checks.push(Check { id: "public", ok: false, says: format!(
            "{} of {} outside networks received a current response. Check public access and server limits.",
            access.current, access.tested
        ) });
    }
    if member.is_some_and(suspended) {
        checks.push(Check { id: "suspended", ok: false, says:
            "Voting weight is suspended. Either six checkpoints in a row went without its statement, and six in a row with it restore it, or it runs a release older than an upgrade the network has begun needs, and it comes back once it runs that release.".into() });
    }
}

impl Validators {
    /// Forgets the last look, so that the next one shows a page an operator
    /// just changed.
    pub(crate) fn forget(&self) {
        *self.known.lock().unwrap() = None;
    }

    /// The list, looked up afresh at most once a minute; this hour's stakes
    /// on it every few seconds.
    pub(crate) fn directory(&self, app: &App) -> anyhow::Result<Directory> {
        // Coalesce simultaneous requests, including the full share scan.
        let _refresh = self.refresh.lock().unwrap();
        let payments = app.payments();
        let base = match self.known.lock().unwrap().as_ref() {
            Some(known) if known.at.elapsed() < FRESH => {
                if known.hour_at.elapsed() < HOUR_FRESH {
                    return Ok(known.found.clone());
                }
                Some((known.found.clone(), known.base.clone()))
            }
            _ => None,
        };
        if let Some((mut found, base)) = base {
            let hour = Hour::read(payments.as_ref(), &payments.epoch_orders());
            let now: Vec<Operator> = base.iter().map(|operator| hour.apply(operator)).collect();
            let rooms = payments.rooms(&now);
            for ((listed, now), room) in found.validators.iter_mut().zip(&now).zip(rooms) {
                listed.own_stake = now.own.to_string();
                listed.staked_behind = now.delegated.to_string();
                listed.backers = now.backers;
                listed.room = room.to_string();
                // A validator that filled up, or made room, this hour.
                if let Some(check) = listed.checks.iter_mut().find(|check| check.id == "room") {
                    *check = room_check(now, room);
                }
                listed.stakeable = found.open && listed.checks.iter().all(|check| check.ok);
            }
            if let Some(known) = self.known.lock().unwrap().as_mut() {
                known.found = found.clone();
                known.hour_at = Instant::now();
            }
            return Ok(found);
        }
        let (found, base) = self.look(app, payments.as_ref())?;
        let now = Instant::now();
        *self.known.lock().unwrap() = Some(Known { at: now, found: found.clone(), base, hour_at: now });
        Ok(found)
    }

    fn look(&self, app: &App, payments: &dyn Payments) -> anyhow::Result<(Directory, Vec<Operator>)> {
        let Some(listed) = payments.operators() else {
            anyhow::bail!("no validator could list them");
        };
        let members = payments.members();
        // Until the checkpoints are followed up to the validators' own
        // epoch (for minutes after a restart), the members known are an
        // older hour's: saying who is chosen from them would be wrong.
        if let Some(followed) = payments.followed_epoch()
            && followed < listed.epoch
        {
            anyhow::bail!("still checking the checkpoints: at epoch {followed} of {}", listed.epoch);
        }
        let total: u128 = members.iter().map(|member| member.stake as u128).sum();
        let agreement = app.explorer().agreement(payments);
        // Every hour's shares start over, so for a while they hold only a few
        // of the miners: the last full hour's are shown until then.
        let fresh = payments.miners_report(listed.epoch);
        let miners = app.store().miners_said(listed.epoch, &fresh).unwrap_or(fresh);
        let samples = payments.public_observations(listed.epoch);
        // Every validator is asked at once, as a wallet would ask it.
        let probes: Vec<Option<Probe>> = std::thread::scope(|scope| {
            let asks: Vec<_> =
                listed.operators.iter().map(|operator| scope.spawn(|| payments.probe(&operator.address))).collect();
            asks.into_iter().map(|ask| ask.join().ok().flatten()).collect()
        });
        let newest = probes
            .iter()
            .flatten()
            .filter_map(|probe| probe.release.as_deref())
            .filter(|release| numbers(release).is_some())
            .fold(None, |newest: Option<&str>, release| Some(newest.map_or(release, |newest| newer(newest, release))));
        // A release counts as settled once it has been seen for a day:
        // until then a validator on the one before is only mid-update.
        let settled = {
            let mut seen = self.newest.lock().unwrap();
            match (newest, seen.as_ref()) {
                (Some(newest), Some((known, since))) if known == newest => since.elapsed() >= GRACE,
                (Some(newest), _) => {
                    *seen = Some((newest.to_string(), Instant::now()));
                    false
                }
                (None, _) => false,
            }
        };
        // A commission set since the last checkpoint counts at once, as the
        // network applies it: so a validator is offered as soon as its
        // operator has set one, not an hour later.
        let asked: Vec<(Option<bool>, Option<u32>)> = std::thread::scope(|scope| {
            let asks: Vec<_> = listed
                .operators
                .iter()
                .map(|operator| {
                    scope.spawn(|| {
                        let set = checkpoint_commission(operator, listed.agreed, || {
                            payments.commission_set(&operator.account)
                        });
                        let fresh = if set == Some(true) && operator.raise.is_none() {
                            None
                        } else {
                            payments.fresh_commission(&operator.account)
                        };
                        (set, fresh)
                    })
                })
                .collect();
            asks.into_iter().map(|ask| ask.join().unwrap_or((None, None))).collect()
        });
        let priced: Vec<Option<bool>> =
            asked.iter().map(|(set, fresh)| if fresh.is_some() { Some(true) } else { *set }).collect();
        // Stakes made since the checkpoint count at once too, everyone's.
        let hour = Hour::read(payments, &payments.epoch_orders());
        let base: Vec<Operator> =
            listed.operators.iter().zip(&asked).map(|(operator, (_, fresh))| with_fresh(operator, *fresh)).collect();
        let listed = orien_net::client::Operators { operators: base.iter().map(|operator| hour.apply(operator)).collect(), ..listed };
        let addresses: Vec<String> = listed.operators.iter().map(|operator| operator.account.to_string()).collect();
        let profiles: HashMap<String, crate::proofs::WalletProfile> =
            app.wallet_profiles(&addresses).unwrap_or_default().into_iter().collect();
        let pages: HashMap<String, crate::validator_pages::Page> =
            app.store().validator_pages(&addresses).unwrap_or_default().into_iter().collect();
        let open = listed.from <= listed.epoch;
        let rooms = payments.rooms(&listed.operators);
        let validators = listed
            .operators
            .iter()
            .zip(&probes)
            .zip(&priced)
            .zip(&rooms)
            .map(|(((operator, probe), priced), room)| {
                let account: AccountId = operator.account;
                let member = members.iter().find(|member| member.account == Some(account));
                let (served, agreed) = agreement.get(&account).copied().unwrap_or((0, 0));
                let profile = profiles.get(&account.to_string());
                // Only a page whose writer is still the wallet's owner shows.
                let page = pages.get(&account.to_string()).filter(|_| profile.is_some());
                let mut checks = checks(&Seen {
                    operator,
                    room: *room,
                    member,
                    validators: members.len(),
                    min_stake: payments.min_stake(),
                    served,
                    agreed,
                    probe: probe.as_ref(),
                    miners: miners.get(&account).copied().unwrap_or_default(),
                    newest,
                    settled,
                    named: page.map(|page| page.name.as_str()).or(profile.map(|profile| profile.name.as_str())),
                    priced: *priced,
                });
                let public_access = validator_health::access(&samples, &operator.address);
                let node_epoch = probe.as_ref().and_then(|p| p.epoch);
                availability(&mut checks, listed.epoch, node_epoch, public_access, member);
                Listed {
                    public_access,
                    node_epoch,
                    operator_reports: miners.get(&account).copied(),
                    account: account.to_string(),
                    address: operator.address.clone(),
                    own_stake: operator.own.to_string(),
                    staked_behind: operator.delegated.to_string(),
                    backers: operator.backers,
                    room: room.to_string(),
                    commission_percent: percent(operator.commission),
                    commission_set: *priced,
                    raise: operator.raise.map(|(from_epoch, rate)| Raise { from_epoch, percent: percent(rate) }),
                    weight: member.map(|member| member.stake.to_string()),
                    vote_share: member.map(|member| if total == 0 { 0.0 } else { member.stake as f64 / total as f64 }),
                    served,
                    agreed,
                    release: probe.as_ref().and_then(|probe| probe.release.clone()),
                    profile: match page {
                        Some(page) => Some(crate::validator_pages::public(app.origin(), page)),
                        None => profile.map(|profile| app.public_wallet_profile(profile.clone())),
                    },
                    own_page: page.is_some(),
                    operator: profile.map(|profile| app.public_wallet_profile(profile.clone())),
                    stakeable: open && checks.iter().all(|check| check.ok),
                    checks,
                }
            })
            .collect();
        let found = Directory {
            epoch: listed.epoch,
            open,
            opens_at: (listed.from != u64::MAX).then_some(listed.from),
            min_stake: payments.min_stake().to_string(),
            weight_cap: WEIGHT_CAP,
            newest_release: newest.map(str::to_string),
            validators,
        };
        Ok((found, base))
    }
}

/// `GET /api/market/validators`: the validators people can stake behind,
/// with each one's checks. Open to anyone, from anywhere.
pub async fn list(State(app): State<Arc<App>>) -> Result<axum::response::Response, Failure> {
    let found = tokio::task::spawn_blocking(move || app.validators().directory(&app))
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(|error| Failure::Unavailable(format!("the network did not answer: {error:#}")))?;
    Ok((
        [(header::CACHE_CONTROL, "public, max-age=2"), (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")],
        Json(found),
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use orien_crypto::Hash32;

    const COIN: u64 = 1_000_000_000;

    fn operator() -> Operator {
        Operator {
            account: Hash32([7; 32]),
            address: "203.0.113.5:7101".into(),
            key: Hash32([8; 32]),
            own: 10_000 * COIN,
            delegated: 50_000 * COIN,
            backers: 12,
            commission: 50_000,
            raise: None,
        }
    }

    fn member() -> Member {
        Member {
            root: Hash32([8; 32]),
            height: 16,
            stake: 60_000 * COIN,
            address: "203.0.113.5:7101".into(),
            account: Some(Hash32([7; 32])),
            seat: None,
        }
    }

    fn failing(checks: &[Check]) -> Vec<&'static str> {
        checks.iter().filter(|check| !check.ok).map(|check| check.id).collect()
    }

    #[test]
    fn a_healthy_validator_passes_every_check() {
        let (operator, member, probe) = (operator(), member(), Probe { epoch: None, release: Some("1.11.0".into()) });
        let seen = Seen {
            operator: &operator,
            room: 150_000 * COIN,
            member: Some(&member),
            validators: 5,
            min_stake: 10_000 * COIN,
            served: 24,
            agreed: 22,
            probe: Some(&probe),
            miners: MinersSay { shares: 900, observed_at: 1, reports: 900, against: 3, miners: 40, miners_against: 1, out_of_reach: false },
            newest: Some("1.11.0"),
            settled: true,
            named: Some("Aurora"),
            priced: Some(true),
        };
        let found = checks(&seen);
        assert_eq!(failing(&found), Vec::<&str>::new(), "{found:?}");
        let ids: Vec<&str> = found.iter().map(|check| check.id).collect();
        assert_eq!(ids, ["reachable", "agreeing", "current", "chosen", "room", "named", "priced", "steady"]);
        assert_eq!(found[4].says, "It has room for 150000 more ORN.");
    }

    #[test]
    fn each_failing_says_what_is_wrong() {
        let (healthy, member, probe) = (operator(), member(), Probe { epoch: None, release: Some("1.11.0".into()) });
        let seen = |operator: &'static Operator| Seen {
            operator,
            room: 150_000 * COIN,
            member: None,
            validators: 5,
            min_stake: 10_000 * COIN,
            served: 24,
            agreed: 24,
            probe: None,
            miners: MinersSay::default(),
            newest: Some("1.11.0"),
            settled: true,
            named: None,
            priced: Some(true),
        };
        // Unreachable, unnamed and outside the list: everything that can
        // be told without an answer fails, and says why.
        let leaked: &'static Operator = Box::leak(Box::new(healthy.clone()));
        let found = checks(&seen(leaked));
        assert_eq!(failing(&found), ["reachable", "current", "chosen", "named"]);
        assert!(found[0].says.contains("203.0.113.5:7101"), "{}", found[0].says);

        let with = |change: &dyn Fn(&mut Seen)| {
            let mut seen = Seen { member: Some(&member), probe: Some(&probe), named: Some("Aurora"), ..seen(leaked) };
            change(&mut seen);
            failing(&checks(&seen))
        };
        assert_eq!(with(&|_| {}), Vec::<&str>::new());
        // 21 of 24 is one too few; 11 of 12 is the same share as 22 of 24.
        assert_eq!(with(&|seen| seen.agreed = 21), ["agreeing"]);
        assert_eq!(with(&|seen| (seen.served, seen.agreed) = (12, 11)), Vec::<&str>::new());
        assert_eq!(with(&|seen| (seen.served, seen.agreed) = (2, 2)), ["agreeing"], "too new to tell");
        // On the release before: fine while the newest is fresh, not after.
        let older: &'static Probe = Box::leak(Box::new(Probe { epoch: None, release: Some("1.10.12".into()) }));
        assert_eq!(with(&|seen| seen.probe = Some(older)), ["current"]);
        assert_eq!(with(&|seen| (seen.probe, seen.settled) = (Some(older), false)), Vec::<&str>::new());
        let silent: &'static Probe = Box::leak(Box::new(Probe { epoch: None, release: None }));
        assert_eq!(with(&|seen| seen.probe = Some(silent)), ["current"]);
        // It answers this server, but most miners say it does not answer them.
        let shut = MinersSay {
            shares: 900,
            observed_at: 1,
            reports: 900,
            against: 340,
            miners: 85,
            miners_against: 61,
            out_of_reach: true,
        };
        assert_eq!(with(&|seen| seen.miners = shut), ["reachable"]);
        let found = checks(&Seen { member: Some(&member), probe: Some(&probe), named: Some("Aurora"), miners: shut, ..seen(leaked) });
        assert!(found[0].says.starts_with("61 of 85 miners (37% of the mining) could not reach"), "{}", found[0].says);
        // Cut on the reports alone, before any account counts as a miner.
        let unnamed = MinersSay { miners: 0, miners_against: 0, against: 700, ..shut };
        let found = checks(&Seen { member: Some(&member), probe: Some(&probe), named: Some("Aurora"), miners: unnamed, ..seen(leaked) });
        assert!(found[0].says.starts_with("Miners in 700 of 900 reports could not reach"), "{}", found[0].says);

        let full: &'static Operator = Box::leak(Box::new(Operator { delegated: 200_000 * COIN, ..healthy.clone() }));
        assert_eq!(with(&|seen| (seen.operator, seen.room) = (full, 0)), ["room"]);
        // At an eighth of the vote, with coins to spare under its own limit.
        assert_eq!(with(&|seen| seen.room = 0), ["room"]);
        assert!(room_check(&healthy, 0).says.contains("an eighth of the vote"));
        assert!(room_check(full, 0).says.contains("20 times its own stake"));
        let raising: &'static Operator = Box::leak(Box::new(Operator { raise: Some((900, 200_000)), ..healthy.clone() }));
        let found = checks(&Seen { member: Some(&member), probe: Some(&probe), named: Some("Aurora"), ..seen(raising) });
        assert_eq!(failing(&found), ["steady"]);
        assert!(found[7].says.contains("from 5% to 20% with epoch 900"), "{}", found[7].says);
        // Never set: it would take the most there is, so it is not offered.
        let unset: &'static Operator = Box::leak(Box::new(Operator { commission: 500_000, ..healthy.clone() }));
        let found = checks(&Seen { member: Some(&member), probe: Some(&probe), named: Some("Aurora"), priced: Some(false), ..seen(unset) });
        assert_eq!(failing(&found), ["priced"]);
        assert!(found[6].says.contains("the most allowed, 50%"), "{}", found[6].says);
        assert_eq!(with(&|seen| seen.priced = None), ["priced"], "nobody could say");
        let small: &'static Operator = Box::leak(Box::new(Operator { own: 9_000 * COIN, ..healthy }));
        let found = checks(&Seen { probe: Some(&probe), named: Some("Aurora"), ..seen(small) });
        assert!(found[3].says.contains("9000 ORN, under the 10000 ORN"), "{}", found[3].says);
    }

    #[test]
    fn releases_compare_as_numbers() {
        assert_eq!(newer("1.9.0", "1.10.0"), "1.10.0");
        assert_eq!(newer("1.10.12", "1.10.2"), "1.10.12");
        assert_eq!(newer("1.11.0", "1.11.0"), "1.11.0");
        assert_eq!(newer("nonsense", "1.0.0"), "1.0.0");
        assert_eq!(percent(75_000), "7.5");
    }

    /// Stakes as the last checkpoint left them, and nothing else.
    struct Before(Vec<((AccountId, AccountId), u64)>);

    impl Payments for Before {
        fn epoch(&self) -> anyhow::Result<u64> { unimplemented!() }
        fn received(&self, _: &AccountId, _: u64) -> anyhow::Result<Vec<crate::wallets::Incoming>> { unimplemented!() }
        fn has_held(&self, _: &AccountId) -> anyhow::Result<bool> { unimplemented!() }
        fn spendable(&self, _: &AccountId) -> anyhow::Result<u64> { unimplemented!() }
        fn status(&self) -> anyhow::Result<crate::wallets::NetworkStatus> { unimplemented!() }
        fn tokenomics(&self) -> anyhow::Result<crate::tokenomics::Tokenomics> { unimplemented!() }
        fn behind(&self, account: &AccountId, operator: &AccountId) -> u64 {
            self.0.iter().find(|(pair, _)| *pair == (*account, *operator)).map_or(0, |(_, amount)| *amount)
        }
    }

    #[test]
    fn stakes_made_this_hour_show_on_the_validator_at_once() {
        let op = operator().account;
        let (ana, ben, cy) = (Hash32([1; 32]), Hash32([2; 32]), Hash32([3; 32]));
        let order = |kind: Kind, from: AccountId, to: AccountId, amount: u64| orien_ledger::Order {
            kind,
            from,
            seq: 0,
            to,
            amount,
            max_fee: 0,
            next_key: Hash32([0; 32]),
            spare: Hash32([0; 32]),
        };
        // Ben had 500 behind it at the checkpoint and takes it all out; Ana
        // joins with 100 then 50; Cy adds to what he had; the operator
        // unstakes 1,000 of its own.
        let payments = Before(vec![((ben, op), 500 * COIN), ((cy, op), 200 * COIN)]);
        let orders = [
            order(Kind::Delegate, ana, op, 100 * COIN),
            order(Kind::Delegate, ana, op, 50 * COIN),
            order(Kind::Undelegate, ben, op, 900 * COIN),
            order(Kind::Delegate, cy, op, 10 * COIN),
            order(Kind::Unstake, op, op, 1_000 * COIN),
        ];
        let now = Hour::read(&payments, &orders).apply(&operator());
        assert_eq!(now.own, 9_000 * COIN);
        assert_eq!(now.delegated, (50_000 + 150 - 500 + 10) * COIN, "an unstake takes no more than was there");
        assert_eq!(now.backers, 12, "Ana joined, Ben left, Cy stayed");
        assert_eq!(Hour::read(&payments, &[]).apply(&operator()), operator());
    }

    #[test]
    fn commission_requires_evidence_and_keeps_an_unavailable_check_distinct() {
        for rate in [0, 200_000] {
            let op = Operator { commission: rate, ..operator() };
            assert_eq!(checkpoint_commission(&op, true, || panic!("redundant lookup")), Some(true));
            assert_eq!(checkpoint_commission(&op, false, || None), None);
            assert_eq!(checkpoint_commission(&op, false, || Some(true)), Some(true));
        }
        let cap = Operator { commission: MAX_COMMISSION, ..operator() };
        for status in [None, Some(false), Some(true)] {
            assert_eq!(checkpoint_commission(&cap, true, || status), status);
        }
    }

    #[test]
    fn a_commission_set_this_hour_shows_at_once_unless_it_is_a_raise() {
        let unset = Operator { commission: 500_000, raise: Some((900, 500_000)), ..operator() };
        let cut = with_fresh(&unset, Some(50_000));
        assert_eq!((cut.commission, cut.raise), (50_000, None), "a first setting holds at once");
        let raise = with_fresh(&operator(), Some(200_000));
        assert_eq!((raise.commission, raise.raise), (50_000, None), "a raise waits, as the list shows");
        assert_eq!(with_fresh(&operator(), None), operator());
    }
}

#[test]
fn one_bad_region_is_advisory_and_a_lagging_node_fails() {
    let mut checks = vec![];
    let mut access = Access { tested: 3, current: 2, ..Access::default() };
    availability(&mut checks, 786, Some(786), access, None);
    assert!(checks.is_empty());
    availability(&mut checks, 786, Some(779), access, None);
    assert_eq!(checks[0].id, "sync");
    access.current = 1;
    availability(&mut checks, 786, Some(786), access, None);
    assert_eq!(checks[1].id, "public");
}
