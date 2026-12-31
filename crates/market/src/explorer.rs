//! The explorer: what anyone can look up about the network, for the
//! website's explorer pages. The network as it is now (validators, supply),
//! each hourly checkpoint, and any address's balance and activity.
//!
//! For showing only. Checkpoints are taken as validators hand them out and
//! kept in order: each must name the one before it, so a validator cannot
//! slip in one that does not fit the chain. Wallets check signatures
//! themselves and never rely on this.

use crate::api::{App, Failure};
use crate::store::Store;
use crate::swaps::SELL;
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use borsh::{BorshDeserialize, BorshSerialize};
use orien_ledger::{AccountId, Income};
use orien_net::history::Received;
use orien_net::wire::CHECKPOINTS_PAGE;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path as FilePath, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long the network's figures are kept before asking again, so a busy
/// page never sends validators more than a few questions a minute.
const FRESH: Duration = Duration::from_secs(15);
/// How long an address's figures are kept.
const FRESH_ADDRESS: Duration = Duration::from_secs(20);
/// Most addresses kept at once.
const MAX_ADDRESSES: usize = 2000;
/// Checkpoints on the overview, newest first.
const RECENT: usize = 24;
/// Hours the network's hashrate is averaged over, and how far back to look
/// for them.
const HASHRATE_HOURS: usize = 6;
const HASHRATE_LOOK_BACK: usize = 12;
/// Checkpoints per page of the list.
const PAGE: u64 = 50;
/// The form `Explorer::file` is written in. One in another form is not read.
const FORM: u32 = 1;
/// Most activity entries shown for one address, newest first.
const MAX_ENTRIES: usize = 500;

/// An address as the network knows it.
#[derive(Clone, Debug, Default)]
pub struct Looked {
    /// Spendable now.
    pub balance: i128,
    pub staked: u64,
    /// Unstaked and on its way back.
    pub returning: u64,
    /// How many payments it has sent.
    pub payments_made: u64,
    /// Oldest first.
    pub entries: Vec<Received>,
    /// The first epoch the answering validator kept history for.
    pub since: u64,
}

/// One hourly checkpoint.
#[derive(Clone, Debug, Serialize, BorshSerialize, BorshDeserialize)]
pub struct Checkpoint {
    pub epoch: u64,
    /// When it was made, in seconds since 1970.
    pub time: u64,
    pub payments: u64,
    /// New ORN released with it, in units.
    pub released: String,
    /// Which validators hold this very checkpoint, by seat, and how many
    /// there were. The checkpoint keeps only the signatures it needed (more
    /// than two thirds of the stake), so each validator is asked. One whose
    /// vote is suspended is in neither figure.
    pub agreed: Vec<u16>,
    /// Statements actually used for attendance and rewards. Holding a copy
    /// after catch-up does not count as participating in the close.
    pub merged: Vec<u16>,
    pub of: usize,
    /// The voting round it was settled in.
    pub round: u32,
    /// The root of every account's state after it, and its own digest.
    pub state: String,
    pub digest: String,
    /// Every seat of its hour, suspended ones too, and which were suspended.
    #[serde(skip)]
    seats: usize,
    #[serde(skip)]
    out: Vec<u16>,
    /// Validators named for the next epoch.
    #[serde(skip)]
    next: Vec<orien_ledger::Member>,
    /// The next epoch's work target, which the shares found set.
    #[serde(skip)]
    target: u64,
    #[serde(skip)]
    digest_bytes: orien_crypto::Hash32,
}

impl Checkpoint {
    /// Expected tries per share for the epoch following this checkpoint.
    pub(crate) fn difficulty(&self) -> Option<f64> {
        (self.target > 0).then(|| (u64::MAX as f64 / self.target as f64).round())
    }

    /// Adds validators found to hold it, by seat; suspended ones don't count.
    fn agree(&mut self, seats: impl IntoIterator<Item = u16>) {
        self.agreed.extend(seats);
        self.agreed.retain(|seat| !self.out.contains(seat));
        self.agreed.sort_unstable();
        self.agreed.dedup();
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Validator {
    pub seat: usize,
    pub name: String,
    pub up: bool,
    /// The epoch it says it is in: behind the others when catching up.
    pub epoch: u64,
    /// Of the latest checkpoints (up to 24), how many it holds too.
    pub agreed: usize,
    pub of: usize,
    /// Its weight in the vote, which the network's rules may set far below
    /// what is staked: next to nothing while its vote is suspended.
    pub stake: String,
    /// The ORN staked with it, its operator's own and everyone else's; none
    /// for the launch seats and when no validator says.
    pub staked: Option<String>,
    /// Whether its vote is suspended.
    pub suspended: bool,
    /// The account behind its stake; none for the launch seats.
    pub account: Option<String>,
    /// The name its operator chose for it, as the Staking screen shows it;
    /// none for the launch seats and validators nobody has named.
    pub known_as: Option<String>,
    /// Where it listens (host:port), as the network's seat list names it:
    /// public, like the genesis file's addresses.
    pub address: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Supply {
    pub cap: String,
    pub released: String,
    pub per_hour: String,
    pub in_wallets: String,
    pub staked: String,
    pub stakers: u64,
    pub holding: u64,
    pub holding_one: u64,
    pub burned: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Overview {
    pub epoch: u64,
    pub epoch_started: u64,
    pub epoch_seconds: u64,
    pub mining: String,
    pub validators: Vec<Validator>,
    pub supply: Option<Supply>,
    pub miners: Option<Miners>,
    pub hashrate: Option<Hashrate>,
    pub checkpoints: Vec<Checkpoint>,
}

/// The network's mining speed, estimated: tries a second, averaged over
/// `hours` hours up to checkpoint `epoch`.
#[derive(Clone, Debug, Serialize)]
pub struct Hashrate {
    pub epoch: u64,
    pub per_second: f64,
    pub hours: usize,
}

/// How many wallets were paid for mining, at the latest checkpoint whose
/// rewards are gathered, and at least once in the day up to it.
#[derive(Clone, Debug, Serialize)]
pub struct Miners {
    pub epoch: u64,
    pub last_hour: usize,
    pub last_day: usize,
    /// Checkpoints the day's figure covers: 24, or fewer where validators'
    /// records start later.
    pub hours: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    pub epoch: u64,
    /// When its hour's checkpoint was made; none for the hour under way.
    pub time: Option<u64>,
    /// "received", "sent", "mined", "fees", "claimed", "refunded" or
    /// "unstaked".
    pub kind: &'static str,
    pub amount: String,
    pub counterparty: Option<String>,
    /// The payment's number in its payer's account: with the payer, it
    /// names exactly one payment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seq: Option<u64>,
    /// For what was sent in a trade on the Exchange: "sell" for ORN locked
    /// in a sell order, "sold" for ORN sold into someone's buy order. Never
    /// which order it was, or whose.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<&'static str>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Address {
    pub address: String,
    pub balance: String,
    pub staked: String,
    pub returning: String,
    pub payments_made: u64,
    /// Newest first.
    pub activity: Vec<Entry>,
    /// Whether older activity was left out.
    pub more: bool,
    /// Validators' records start at this checkpoint, made at `since_time`.
    pub since: u64,
    pub since_time: Option<u64>,
}

/// What the explorer has already asked the network.
#[derive(Default)]
pub struct Explorer {
    overview: Mutex<Option<(Instant, Overview)>>,
    /// Held by the one ask that brings the overview up to date. After a
    /// start that reads every checkpoint there is from every validator: done
    /// once for each visitor waiting, it takes more memory than there is.
    refreshing: Mutex<()>,
    /// Where the checkpoints are kept, if anywhere. Validators hand one
    /// address the old ones only so many times a day.
    file: Option<PathBuf>,
    checkpoints: Mutex<BTreeMap<u64, Checkpoint>>,
    /// When validators missing from recent checkpoints were last asked again.
    rechecked: Mutex<Option<Instant>>,
    addresses: Mutex<HashMap<String, (Instant, Address)>>,
    earned: Mutex<Earned>,
}

/// Every account's mining rewards and fee shares, by checkpoint, gathered
/// from validators' records of what each account received. Nothing else
/// keeps them: the work shares themselves are deleted once an hour closes.
#[derive(Default)]
struct Earned {
    /// Each account has been asked about up to this epoch, not included.
    asked: HashMap<AccountId, u64>,
    /// By epoch: who got what.
    by_epoch: BTreeMap<u64, Vec<(AccountId, Income, u64)>>,
    /// The first checkpoint validators' records cover.
    since: Option<u64>,
    /// Gathered up to this checkpoint, included.
    upto: Option<u64>,
    /// The checkpoint each account first appeared in, as found.
    first: HashMap<AccountId, u64>,
    /// Accounts whose first checkpoint was found since they were last
    /// handed out to be named.
    unnamed: Vec<(AccountId, u64)>,
}

impl Earned {
    /// The wallets paid for mining at the last checkpoint gathered and in
    /// the 24 up to it.
    fn miners(&self) -> Option<Miners> {
        let upto = self.upto?;
        let from = upto.saturating_sub(23).max(self.since?);
        if from > upto {
            return None;
        }
        let paid = |epoch: &u64| {
            self.by_epoch.get(epoch).into_iter().flatten().filter(|(_, income, _)| *income == Income::Mining).map(|(id, _, _)| *id)
        };
        let last_hour: std::collections::HashSet<AccountId> = paid(&upto).collect();
        let last_day: std::collections::HashSet<AccountId> = (from..=upto).flat_map(|epoch| paid(&epoch).collect::<Vec<_>>()).collect();
        Some(Miners { epoch: upto, last_hour: last_hour.len(), last_day: last_day.len(), hours: upto - from + 1 })
    }

    /// Asks about every account for the checkpoints up to `latest` not asked
    /// about yet.
    fn gather(&mut self, payments: &dyn crate::wallets::Payments, latest: u64) -> anyhow::Result<()> {
        if self.upto.is_some_and(|upto| upto >= latest) {
            return Ok(());
        }
        let ids = payments.tokenomics()?.ids;
        let asks: Vec<(AccountId, u64)> = ids.iter().map(|id| (*id, self.asked.get(id).copied().unwrap_or(0))).collect();
        let found: Vec<Option<(u64, Vec<(u64, Income, u64)>, Option<u64>)>> = std::thread::scope(|scope| {
            asks.chunks(asks.len().div_ceil(16).max(1))
                .map(|chunk| scope.spawn(move || chunk.iter().map(|(id, from)| earnings(payments, id, *from, latest)).collect::<Vec<_>>()))
                .collect::<Vec<_>>()
                .into_iter()
                .flat_map(|ask| ask.join().unwrap_or_default())
                .collect()
        });
        for ((id, _), answer) in asks.iter().zip(found) {
            // An account no validator answered for is asked again next time.
            let Some((since, entries, first)) = answer else { continue };
            self.since = Some(self.since.map_or(since, |known| known.min(since)));
            if let Some(first) = first
                && !self.first.contains_key(id)
            {
                self.first.insert(*id, first);
                self.unnamed.push((*id, first));
            }
            for (epoch, income, amount) in entries {
                self.by_epoch.entry(epoch).or_default().push((*id, income, amount));
            }
            self.asked.insert(*id, latest + 1);
        }
        self.upto = Some(latest);
        Ok(())
    }

    /// Who each checkpoint paid for staking, and which of `ids` no validator
    /// has answered for.
    fn staking(&self, ids: &[AccountId]) -> (BTreeMap<u64, Vec<String>>, std::collections::HashSet<String>) {
        let address = |id: &AccountId| hex::encode(id.as_bytes());
        let paid = |entries: &Vec<(AccountId, Income, u64)>| {
            entries.iter().filter(|(_, income, _)| *income == Income::Fees).map(|(id, ..)| address(id)).collect()
        };
        let staked = self.by_epoch.iter().map(|(epoch, entries)| (*epoch, paid(entries))).collect();
        (staked, ids.iter().filter(|id| !self.asked.contains_key(id)).map(address).collect())
    }
}

/// The network's hashrate, from the targets checkpoints set. Each hour's
/// target moves the one before towards the shares wanted, by how many were
/// found: so the shares found, times the tries each took on average, are
/// the tries made that hour. Hours where the move hit its limit of four
/// times (a validator restart losing shares, say) say only that the speed
/// was beyond the limit, and are left out, as are hours where the math
/// changes.
fn hashrate(kept: &BTreeMap<u64, Checkpoint>, payments: &dyn crate::wallets::Payments, epoch_seconds: u64) -> Option<Hashrate> {
    let latest = *kept.keys().next_back()?;
    let math = payments.work_rules(latest)?.math;
    let (mut tries, mut seconds, mut hours) = (0f64, 0f64, 0usize);
    for (epoch, checkpoint) in kept.range(..=latest).rev().take(HASHRATE_LOOK_BACK) {
        if hours == HASHRATE_HOURS {
            break;
        }
        let Some(before) = epoch.checked_sub(1).and_then(|b| kept.get(&b)) else { break };
        let (Some(rules), Some(after)) = (payments.work_rules(*epoch), payments.work_rules(epoch + 1)) else { break };
        if rules.math != math || rules.switches {
            continue;
        }
        let target = before.target as f64;
        // The target the shares asked for, before scaling to the next
        // hour's shares wanted.
        let moved = checkpoint.target as f64 * rules.wanted as f64 / after.wanted.max(1) as f64;
        if target <= 0.0 || moved <= 0.0 || moved >= target * 3.999 || moved <= target / 3.999 {
            continue;
        }
        let shares = target * rules.wanted as f64 / moved;
        let per_share = u64::MAX as f64 / target;
        let took = checkpoint.time.checked_sub(before.time).filter(|s| *s > 0).unwrap_or(epoch_seconds);
        tries += shares * per_share;
        seconds += took as f64;
        hours += 1;
    }
    (hours > 0 && seconds > 0.0).then(|| Hashrate { epoch: latest, per_second: tries / seconds, hours })
}

/// What `account` earned from mining and fees in the checkpoints from
/// `from` to `latest`, where the validator's records start, and, asked from
/// the start, the checkpoint it first appeared in: that of its first entry
/// of any kind (the start of the records for an account there from launch,
/// with none).
fn earnings(
    payments: &dyn crate::wallets::Payments,
    account: &AccountId,
    from: u64,
    latest: u64,
) -> Option<(u64, Vec<(u64, Income, u64)>, Option<u64>)> {
    let mut found = Vec::new();
    let mut since = None;
    let mut first: Option<u64> = None;
    let mut any = false;
    let mut next = Some(from);
    while let Some(at) = next.filter(|at| *at <= latest) {
        let page = payments.earnings(account, at)?;
        since.get_or_insert(page.since);
        any |= !page.entries.is_empty();
        if let Some(entry) = page.entries.iter().filter(|e| e.time.is_some() && e.epoch <= latest).min_by_key(|e| e.epoch) {
            first = Some(first.map_or(entry.epoch, |f| f.min(entry.epoch)));
        }
        found.extend(
            page.entries
                .iter()
                .filter(|entry| entry.time.is_some() && entry.epoch >= from && entry.epoch <= latest)
                .filter(|entry| matches!(entry.income, Income::Mining | Income::Fees))
                .map(|entry| (entry.epoch, entry.income, entry.amount)),
        );
        next = page.next.filter(|n| *n > at);
    }
    let since = since.unwrap_or(0);
    let first = if from == 0 { first.or((!any).then_some(since)) } else { first };
    Some((since, found, first))
}

/// The checkpoints kept in `file`: none when there is no file yet.
fn read_kept(file: &FilePath) -> anyhow::Result<BTreeMap<u64, Checkpoint>> {
    let bytes = match std::fs::read(file) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        bytes => bytes?,
    };
    let (form, kept): (u32, BTreeMap<u64, Checkpoint>) = borsh::from_slice(&bytes)?;
    anyhow::ensure!(form == FORM, "they are in form {form}, not {FORM}");
    anyhow::ensure!(kept.iter().enumerate().all(|(at, (epoch, c))| at as u64 == *epoch && c.epoch == *epoch), "some are missing");
    Ok(kept)
}

/// The mining rewards and fee shares of one checkpoint.
fn rewards_of(
    explorer: &Explorer,
    payments: &dyn crate::wallets::Payments,
    epoch: u64,
    target: Option<u64>,
    next: u64,
) -> serde_json::Value {
    let latest = explorer.checkpoints.lock().unwrap().keys().next_back().copied().unwrap_or(0);
    let mut earned = explorer.earned.lock().unwrap();
    let gathered = earned.gather(payments, latest);
    let rules = payments.work_rules(epoch);
    let target = target.or(rules.as_ref().map(|r| r.first_target));
    let since = earned.since;
    let known = gathered.is_ok() && since.is_some_and(|since| epoch >= since);
    let entries = earned.by_epoch.get(&epoch).cloned().unwrap_or_default();
    drop(earned);
    let mut mined: Vec<(AccountId, u64)> =
        entries.iter().filter(|(_, income, _)| *income == Income::Mining).map(|(id, _, amount)| (*id, *amount)).collect();
    mined.sort_by_key(|(id, amount)| (std::cmp::Reverse(*amount), *id));
    let mut fees: Vec<(AccountId, u64)> =
        entries.iter().filter(|(_, income, _)| *income == Income::Fees).map(|(id, _, amount)| (*id, *amount)).collect();
    fees.sort_by_key(|(id, amount)| (std::cmp::Reverse(*amount), *id));
    let paid: u128 = mined.iter().map(|(_, amount)| *amount as u128).sum();
    let switches = rules.as_ref().is_some_and(|r| r.switches);
    // Rewards follow work shares, but validators delete the shares when the
    // hour closes, so only each wallet's part of the rewards is shown.
    let miners: Vec<serde_json::Value> = mined
        .iter()
        .map(|(id, amount)| {
            serde_json::json!({
                "address": hex::encode(id.as_bytes()),
                "amount": amount.to_string(),
                "part": if paid == 0 { 0.0 } else { *amount as f64 / paid as f64 },
            })
        })
        .collect();
    let stakers: Vec<serde_json::Value> = fees
        .iter()
        .map(|(id, amount)| serde_json::json!({ "address": hex::encode(id.as_bytes()), "amount": amount.to_string() }))
        .collect();
    serde_json::json!({
        "known": known,
        "since": since,
        "math": rules.as_ref().map(|r| r.math.clone()),
        "harder": target.filter(|_| !switches && next > 0).map(|target| target as f64 / next as f64 - 1.0),
        "mined": paid.to_string(),
        "miners": miners,
        "fees": fees.iter().map(|(_, amount)| *amount as u128).sum::<u128>().to_string(),
        "stakers": stakers,
    })
}

impl Explorer {
    /// An explorer that goes on from the checkpoints in `file`, and keeps
    /// those it reads there.
    pub fn keeping(file: PathBuf) -> Explorer {
        let checkpoints = match read_kept(&file) {
            Ok(kept) => kept,
            Err(error) => {
                eprintln!("explorer: the checkpoints in {} are read again: {error:#}", file.display());
                BTreeMap::new()
            }
        };
        Explorer { checkpoints: Mutex::new(checkpoints), file: Some(file), ..Explorer::default() }
    }

    /// An explorer that goes on from the checkpoints the running Market keeps
    /// in `file`, and leaves the file alone. Without them it is an error:
    /// reading them all again uses up what validators hand this address in a
    /// day, which the Market needs itself.
    pub(crate) fn beside(file: &FilePath) -> anyhow::Result<Explorer> {
        let kept = read_kept(file)?;
        anyhow::ensure!(!kept.is_empty(), "there are no checkpoints in {}: open the explorer once, then try again", file.display());
        Ok(Explorer { checkpoints: Mutex::new(kept), ..Explorer::default() })
    }

    /// Reads every checkpoint there is into the file, and gives the epoch
    /// of the last one kept and the epoch under way.
    pub fn fill(&self, payments: &dyn crate::wallets::Payments) -> anyhow::Result<(Option<u64>, u64)> {
        let epoch = self.overview(payments)?.epoch;
        Ok((self.checkpoints.lock().unwrap().keys().next_back().copied(), epoch))
    }

    /// Writes the checkpoints down, whole or not at all.
    fn keep(&self) {
        let Some(file) = &self.file else { return };
        let bytes = borsh::to_vec(&(FORM, &*self.checkpoints.lock().unwrap()));
        let part = file.with_extension("part");
        let done = bytes.and_then(|bytes| std::fs::write(&part, bytes)).and_then(|()| std::fs::rename(&part, file));
        if let Err(error) = done {
            eprintln!("explorer: could not keep the checkpoints in {}: {error}", file.display());
        }
    }

    /// Fetches the checkpoints after the last one kept, up to `epoch`, and
    /// asks again about validators that did not answer for recent ones.
    fn catch_up(&self, payments: &dyn crate::wallets::Payments, epoch: u64) {
        let before = self.checkpoints.lock().unwrap().len();
        self.catch_up_to(payments, epoch);
        self.recheck(payments);
        if self.checkpoints.lock().unwrap().len() > before {
            self.keep();
        }
    }

    fn catch_up_to(&self, payments: &dyn crate::wallets::Payments, epoch: u64) {
        loop {
            let (from, previous) = {
                let kept = self.checkpoints.lock().unwrap();
                match kept.last_key_value() {
                    Some((last, checkpoint)) => (last + 1, Some(checkpoint.clone())),
                    None => (0, None),
                }
            };
            if from >= epoch {
                break;
            }
            let answers = payments.checkpoints_each(from, CHECKPOINTS_PAGE);
            // The chain comes from the first answer that has any; the others
            // only say whether they hold the same checkpoints.
            let Some(found) = answers.iter().flatten().find(|found| !found.is_empty()) else { break };
            let holds = holdings(&answers);
            let mut previous = previous;
            let mut kept = self.checkpoints.lock().unwrap();
            let mut added = false;
            for decided in found {
                let checkpoint = &decided.checkpoint;
                let expected = previous.as_ref().map_or(from, |p| p.epoch + 1);
                if checkpoint.epoch != expected {
                    break;
                }
                if let Some(previous) = &previous
                    && checkpoint.previous != previous.digest_bytes
                {
                    break;
                }
                let (seats, out) = previous
                    .as_ref()
                    .map_or_else(|| (payments.launch_seats().len(), vec![]), |p| (p.next.len(), suspended_seats(&p.next)));
                let digest = checkpoint.digest();
                let mut row = Checkpoint {
                    epoch: checkpoint.epoch,
                    time: checkpoint.time,
                    payments: checkpoint.payments,
                    released: checkpoint.released.to_string(),
                    agreed: vec![],
                    merged: checkpoint.merged.iter().map(|(place, _)| *place).collect(),
                    of: seats - out.len(),
                    round: decided.round,
                    state: hex::encode(checkpoint.state.as_bytes()),
                    digest: hex::encode(digest.as_bytes()),
                    seats,
                    out,
                    next: checkpoint.validators.clone(),
                    target: checkpoint.target,
                    digest_bytes: digest,
                };
                // Those whose signatures it carries, and those of its hour holding it.
                row.agree(decided.precommits.iter().map(|vote| vote.validator));
                row.agree(holders(&holds, checkpoint.epoch, &digest, seats));
                kept.insert(row.epoch, row.clone());
                previous = Some(row);
                added = true;
            }
            if !added {
                break;
            }
        }
    }

    /// Asks again, at most once a minute, about recent checkpoints some
    /// validator did not answer for: one restarting a moment ago holds them
    /// once it is back.
    fn recheck(&self, payments: &dyn crate::wallets::Payments) {
        {
            let mut rechecked = self.rechecked.lock().unwrap();
            if rechecked.is_some_and(|at| at.elapsed() < Duration::from_secs(60)) {
                return;
            }
            *rechecked = Some(Instant::now());
        }
        let from = {
            let kept = self.checkpoints.lock().unwrap();
            kept.values().rev().take(64).filter(|c| c.agreed.len() < c.of).map(|c| c.epoch).min()
        };
        let Some(from) = from else { return };
        let until = self.checkpoints.lock().unwrap().last_key_value().map_or(from, |(last, _)| last + 1);
        for from in (from..until).step_by(CHECKPOINTS_PAGE as usize) {
            let holds = holdings(&payments.checkpoints_each(from, CHECKPOINTS_PAGE));
            let mut kept = self.checkpoints.lock().unwrap();
            for checkpoint in kept.range_mut(from..from + u64::from(CHECKPOINTS_PAGE)).map(|(_, c)| c) {
                let digest = checkpoint.digest_bytes;
                let seats = checkpoint.seats;
                checkpoint.agree(holders(&holds, checkpoint.epoch, &digest, seats));
            }
        }
    }

    /// For each staked validator, by its operator's account: how many of
    /// the latest checkpoints (up to 24) it was a validator for, and how
    /// many included its statement. None while the checkpoints are first
    /// read: those read so far are old ones.
    pub(crate) fn agreement(&self, payments: &dyn crate::wallets::Payments) -> Option<HashMap<AccountId, (usize, usize)>> {
        // Catches up with the checkpoints; with no network there are none.
        if self.overview(payments).is_err()
            && self.overview.lock().unwrap().is_none()
            && matches!(self.refreshing.try_lock(), Err(std::sync::TryLockError::WouldBlock))
        {
            return None;
        }
        let kept = self.checkpoints.lock().unwrap();
        let recent: Vec<&Checkpoint> = kept.values().rev().take(RECENT + 1).collect();
        let mut found: HashMap<AccountId, (usize, usize)> = HashMap::new();
        // Newest first: each checkpoint's validators are the ones the
        // checkpoint before it named.
        for pair in recent.windows(2) {
            let (checkpoint, before) = (pair[0], pair[1]);
            if checkpoint.epoch != before.epoch + 1 {
                continue;
            }
            for (seat, member) in before.next.iter().enumerate() {
                let Some(account) = member.account else { continue };
                let (served, agreed) = found.entry(account).or_default();
                *served += 1;
                if checkpoint.merged.contains(&(seat as u16)) {
                    *agreed += 1;
                }
            }
        }
        Some(found)
    }

    pub(crate) fn overview(&self, payments: &dyn crate::wallets::Payments) -> anyhow::Result<Overview> {
        if let Some((at, known)) = self.overview.lock().unwrap().as_ref()
            && at.elapsed() < FRESH
        {
            return Ok(known.clone());
        }
        // One at a time, and nobody waits in line: the others get what was
        // last known, or are told to come back when nothing is yet.
        let _refreshing = match self.refreshing.try_lock() {
            Ok(mine) => mine,
            // One that panicked left nothing half done that matters here.
            Err(std::sync::TryLockError::Poisoned(left)) => left.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                let known = self.overview.lock().unwrap().as_ref().map(|(_, known)| known.clone());
                return known.ok_or_else(|| anyhow::anyhow!("the explorer is still reading the checkpoints, try again in a minute"));
            }
        };
        // Another may have finished between the two looks.
        if let Some((at, known)) = self.overview.lock().unwrap().as_ref()
            && at.elapsed() < FRESH
        {
            return Ok(known.clone());
        }
        let status = payments.status()?;
        self.catch_up(payments, status.epoch);
        let staked: HashMap<AccountId, u128> = payments
            .operators()
            .into_iter()
            .flat_map(|listed| listed.operators)
            .map(|operator| (operator.account, operator.own as u128 + operator.delegated as u128))
            .collect();
        let kept = self.checkpoints.lock().unwrap();
        let members = kept.values().next_back().map(|last| last.next.clone()).unwrap_or_default();
        let recent: Vec<&Checkpoint> = kept.values().rev().take(RECENT).collect();
        let validators = members
            .iter()
            .enumerate()
            .map(|(seat, member)| {
                let answered = status.validators.iter().find(|v| v.up && v.seat == Some(seat as u16));
                Validator {
                    seat,
                    name: answered.map_or_else(|| format!("Validator {}", seat + 1), |v| v.name.clone()),
                    up: answered.is_some(),
                    epoch: answered.map_or(0, |v| v.epoch),
                    agreed: recent.iter().filter(|c| c.agreed.contains(&(seat as u16))).count(),
                    of: recent.len(),
                    stake: member.stake.to_string(),
                    staked: member.account.and_then(|account| staked.get(&account)).map(u128::to_string),
                    suspended: crate::validators::suspended(member),
                    account: member.account.map(|id| hex::encode(id.as_bytes())),
                    known_as: None,
                    address: member.address.clone(),
                }
            })
            .collect();
        let checkpoints = kept.values().rev().take(RECENT).cloned().collect();
        let hashrate = hashrate(&kept, payments, status.epoch_seconds);
        drop(kept);
        let supply = payments.tokenomics().ok().map(|t| Supply {
            cap: t.cap.to_string(),
            released: t.released.to_string(),
            per_hour: t.per_hour.to_string(),
            in_wallets: t.in_wallets.to_string(),
            staked: t.staked.to_string(),
            stakers: t.stakers,
            holding: t.holding,
            holding_one: t.holding_one,
            burned: t.burned.to_string(),
        });
        // Gathering rewards asks about every account, so it runs apart from
        // this page (see `gather_rewards`). Except the hourly step: when only
        // the newest checkpoint is missing, it is gathered here (some seconds,
        // once an hour), so the page never shows the hour before's figure
        // under the new checkpoint and then changes. The first gathering after
        // a start, from the beginning, is not waited for.
        let latest = self.checkpoints.lock().unwrap().keys().next_back().copied();
        let one_behind = |earned: &Earned| matches!((earned.upto, latest), (Some(upto), Some(latest)) if upto + 1 == latest);
        let shown = || self.overview.lock().unwrap().as_ref().and_then(|(_, known)| known.miners.clone());
        let miners = match self.earned.try_lock() {
            Ok(mut earned) => {
                if one_behind(&earned)
                    && let Some(latest) = latest
                {
                    let _ = earned.gather(payments, latest);
                }
                earned.miners()
            }
            // Being gathered right now: wait for it when it is the hourly
            // step (the figure shown is the hour before's).
            Err(_) if shown().zip(latest).is_some_and(|(miners, latest)| miners.epoch + 1 == latest) => {
                self.earned.lock().unwrap().miners()
            }
            Err(_) => None,
        }
        .or_else(shown);
        let overview = Overview {
            epoch: status.epoch,
            epoch_started: status.epoch_started,
            epoch_seconds: status.epoch_seconds,
            mining: status.math,
            validators,
            supply,
            miners,
            hashrate,
            checkpoints,
        };
        *self.overview.lock().unwrap() = Some((Instant::now(), overview.clone()));
        Ok(overview)
    }

    fn address(&self, payments: &dyn crate::wallets::Payments, address: &str) -> anyhow::Result<Address> {
        if let Some((at, known)) = self.addresses.lock().unwrap().get(address)
            && at.elapsed() < FRESH_ADDRESS
        {
            return Ok(known.clone());
        }
        // The checkpoints, for when the records start.
        let _ = self.overview(payments);
        let bytes: [u8; 32] = hex::decode(address)?.try_into().map_err(|_| anyhow::anyhow!("not an address"))?;
        let looked = payments.lookup(&orien_crypto::Hash32(bytes))?;
        let more = looked.entries.len() > MAX_ENTRIES;
        let activity = activity(&looked.entries);
        let found = Address {
            address: address.to_string(),
            balance: looked.balance.max(0).to_string(),
            staked: looked.staked.to_string(),
            returning: looked.returning.to_string(),
            payments_made: looked.payments_made,
            activity,
            more,
            since: looked.since,
            since_time: self.checkpoints.lock().unwrap().get(&looked.since).map(|c| c.time),
        };
        let mut kept = self.addresses.lock().unwrap();
        if kept.len() >= MAX_ADDRESSES {
            kept.clear();
        }
        kept.insert(address.to_string(), (Instant::now(), found.clone()));
        Ok(found)
    }
}

/// An address's latest entries, newest first, of all it has, oldest first.
fn activity(entries: &[Received]) -> Vec<Entry> {
    // Orders whose ORN came back. Only the Exchange locks ORN, so these were
    // sell orders, unless the Exchange says otherwise.
    let back: HashSet<(AccountId, u64)> = entries.iter().filter(|e| e.income == Income::Refund).filter_map(|e| e.order).collect();
    entries
        .iter()
        .rev()
        .take(MAX_ENTRIES)
        .map(|entry| Entry {
            epoch: entry.epoch,
            time: entry.time,
            kind: match entry.income {
                Income::Payment => "received",
                Income::Sent => "sent",
                Income::Mining => "mined",
                Income::Fees => "fees",
                Income::Claim => "claimed",
                Income::Refund => "refunded",
                Income::Unstaked => "unstaked",
            },
            amount: entry.amount.to_string(),
            counterparty: entry.counterparty.map(|id| hex::encode(id.as_bytes())),
            seq: entry.order.map(|(_, seq)| seq),
            note: entry.order.filter(|order| entry.income == Income::Sent && back.contains(order)).map(|_| SELL),
        })
        .collect()
}

impl Address {
    /// Says which of the entries sent were trades, for all the Exchange knows.
    fn note_trades(&mut self, store: &Store) -> anyhow::Result<()> {
        let mut sent: Vec<&mut Entry> = self.activity.iter_mut().filter(|entry| entry.kind == "sent").collect();
        let orders: Vec<(Option<u64>, Option<&str>)> = sent.iter().map(|entry| (entry.seq, entry.counterparty.as_deref())).collect();
        let words = store.trades_among(&self.address, &orders)?;
        for (entry, word) in sent.iter_mut().zip(words) {
            entry.note = word.or(entry.note);
        }
        Ok(())
    }
}

/// Each answering validator's checkpoints, by seat: epoch to digest.
fn holdings(answers: &[Option<Vec<orien_ledger::close::Decided>>]) -> Vec<(u16, HashMap<u64, orien_crypto::Hash32>)> {
    answers
        .iter()
        .enumerate()
        .filter_map(|(seat, found)| {
            let found = found.as_ref()?;
            Some((seat as u16, found.iter().map(|d| (d.checkpoint.epoch, d.checkpoint.digest())).collect()))
        })
        .collect()
}

/// The seats, among validators named for an hour, whose vote is suspended.
fn suspended_seats(members: &[orien_ledger::Member]) -> Vec<u16> {
    let out = members.iter().enumerate().filter(|(_, member)| crate::validators::suspended(member));
    out.map(|(seat, _)| seat as u16).collect()
}

/// The seats of its hour (the first `of`) holding the checkpoint of
/// `epoch` with this digest. A validator that checkpoint names for the
/// next hour holds it too, but was not one of those agreeing to it.
fn holders<'a>(
    holds: &'a [(u16, HashMap<u64, orien_crypto::Hash32>)],
    epoch: u64,
    digest: &'a orien_crypto::Hash32,
    of: usize,
) -> impl Iterator<Item = u16> + 'a {
    holds
        .iter()
        .filter(move |(seat, known)| usize::from(*seat) < of && known.get(&epoch) == Some(digest))
        .map(|(seat, _)| *seat)
}

type Answer = Result<Response, Failure>;

fn unavailable(error: anyhow::Error) -> Failure {
    Failure::Unavailable(format!("the network did not answer: {error:#}"))
}

/// Mining rewards by checkpoint, as gathered so far: for each epoch, each
/// address paid and how much. With the first checkpoint the records cover
/// and the last gathered.
pub struct Mined {
    pub since: u64,
    pub upto: u64,
    pub by_epoch: BTreeMap<u64, Vec<(String, u64)>>,
    /// When each checkpoint was made, in seconds since 1970.
    pub times: BTreeMap<u64, u64>,
    /// What each staking wallet had behind which validator (by operator)
    /// at the start of an epoch, when a snapshot was at hand.
    pub stakes: Option<Stakes>,
}

/// What the recap cards (recap.rs) are worked out from.
pub(crate) struct YearRecord {
    pub mined: Mined,
    /// Who each checkpoint paid for staking.
    pub staked: BTreeMap<u64, Vec<String>>,
    /// Addresses no validator answered for: what they were paid isn't here.
    pub unanswered: std::collections::HashSet<String>,
}

/// Stake at the start of `epoch`, by wallet: (validator, amount) pairs.
pub struct Stakes {
    pub epoch: u64,
    pub by_wallet: Vec<(String, Vec<(String, u64)>)>,
}

impl Explorer {
    /// Brings the checkpoints and their rewards up to date, as a visit to
    /// the explorer would, and gives the mining rewards.
    pub(crate) fn mined(&self, payments: &dyn crate::wallets::Payments) -> Option<Mined> {
        self.overview(payments).ok()?;
        let kept = self.checkpoints.lock().unwrap();
        let latest = kept.keys().next_back().copied()?;
        let times: BTreeMap<u64, u64> = kept.iter().map(|(epoch, c)| (*epoch, c.time)).collect();
        drop(kept);
        let mut earned = self.earned.lock().unwrap();
        earned.gather(payments, latest).ok()?;
        let by_epoch = earned
            .by_epoch
            .iter()
            .map(|(epoch, entries)| {
                let paid = entries
                    .iter()
                    .filter(|(_, income, _)| *income == Income::Mining)
                    .map(|(id, _, amount)| (hex::encode(id.as_bytes()), *amount))
                    .collect();
                (*epoch, paid)
            })
            .collect();
        let stakes = payments.tokenomics().ok().map(|t| Stakes {
            epoch: t.epoch,
            by_wallet: t
                .backing
                .iter()
                .map(|(id, behind)| (hex::encode(id.as_bytes()), behind.iter().map(|(v, amount)| (hex::encode(v.as_bytes()), *amount)).collect()))
                .collect(),
        });
        Some(Mined { since: earned.since?, upto: earned.upto?, by_epoch, times, stakes })
    }

    /// `mined`, with who was paid for staking and who couldn't be asked about.
    pub(crate) fn year(&self, payments: &dyn crate::wallets::Payments) -> Option<YearRecord> {
        let mined = self.mined(payments)?;
        let ids = payments.tokenomics().ok()?.ids;
        let (staked, unanswered) = self.earned.lock().unwrap().staking(&ids);
        Some(YearRecord { mined, staked, unanswered })
    }
}

/// Gathers the rewards of checkpoints made since the last time, unless that
/// is already under way, and names the wallets that turned up.
fn gather_rewards(app: &App) {
    let explorer = app.explorer();
    let Some(latest) = explorer.checkpoints.lock().unwrap().keys().next_back().copied() else { return };
    let Ok(mut earned) = explorer.earned.try_lock() else { return };
    let _ = earned.gather(app.payments().as_ref(), latest);
    drop(earned);
    name_new_wallets(app);
}

/// Gives each wallet found since last time its nickname, in order of first
/// appearance. Kept for the next time if the store can't take them now.
pub(crate) fn name_new_wallets(app: &App) {
    let unnamed = std::mem::take(&mut app.explorer().earned.lock().unwrap().unnamed);
    if unnamed.is_empty() {
        return;
    }
    let seen: Vec<(String, u64)> = unnamed.iter().map(|(id, epoch)| (hex::encode(id.as_bytes()), *epoch)).collect();
    if let Err(error) = app.store().name_wallets(&seen) {
        eprintln!("explorer: could not name new wallets: {error:#}");
        app.explorer().earned.lock().unwrap().unnamed.extend(unnamed);
    }
}

/// The network now: validators, supply and the latest checkpoints.
pub async fn overview(State(app): State<Arc<App>>) -> Answer {
    let gatherer = app.clone();
    let found = tokio::task::spawn_blocking(move || -> anyhow::Result<Overview> {
        let mut found = app.explorer().overview(app.payments().as_ref())?;
        // Named afresh each time: an operator may have just renamed theirs.
        let accounts: Vec<String> = found.validators.iter().filter_map(|v| v.account.clone()).collect();
        let names = crate::validators::names(&*app.reading()?, &accounts);
        for validator in &mut found.validators {
            validator.known_as = validator.account.as_ref().and_then(|account| names.get(account).cloned());
        }
        Ok(found)
    })
    .await
    .map_err(|e| Failure::Broken(e.into()))?
    .map_err(unavailable)?;
    // Not waited for: after a start, the miners' figures catch up on a later
    // visit (the hourly step is gathered in `overview` itself).
    tokio::task::spawn_blocking(move || gather_rewards(&gatherer));
    Ok(([(header::CACHE_CONTROL, "public, max-age=15")], Json(found)).into_response())
}

#[derive(Deserialize)]
pub struct Before {
    before: Option<u64>,
}

/// Checkpoints, newest first, a page at a time: those before `before`.
pub async fn checkpoints(State(app): State<Arc<App>>, Query(query): Query<Before>) -> Answer {
    let found = tokio::task::spawn_blocking(move || -> anyhow::Result<serde_json::Value> {
        let explorer = app.explorer();
        explorer.overview(app.payments().as_ref())?;
        let kept = explorer.checkpoints.lock().unwrap();
        let before = query.before.unwrap_or(u64::MAX);
        let page: Vec<Checkpoint> = kept.range(..before).rev().take(PAGE as usize).map(|(_, c)| c.clone()).collect();
        let more = page.last().is_some_and(|last| last.epoch > 0);
        Ok(serde_json::json!({ "checkpoints": page, "more": more }))
    })
    .await
    .map_err(|e| Failure::Broken(e.into()))?
    .map_err(unavailable)?;
    Ok(([(header::CACHE_CONTROL, "public, max-age=15")], Json(found)).into_response())
}

/// One checkpoint, with the validators of its hour.
pub async fn checkpoint(State(app): State<Arc<App>>, Path(epoch): Path<u64>) -> Answer {
    let found = tokio::task::spawn_blocking(move || -> anyhow::Result<Option<serde_json::Value>> {
        let explorer = app.explorer();
        explorer.overview(app.payments().as_ref())?;
        let kept = explorer.checkpoints.lock().unwrap();
        let Some(checkpoint) = kept.get(&epoch) else { return Ok(None) };
        // Its hour's validators: those the checkpoint before named.
        let members = match epoch.checked_sub(1) {
            Some(before) => kept.get(&before).map(|c| c.next.clone()).unwrap_or_default(),
            None => app.payments().launch_seats(),
        };
        let accounts: Vec<String> = members.iter().filter_map(|m| m.account.map(|id| hex::encode(id.as_bytes()))).collect();
        let names = crate::validators::names(&*app.reading()?, &accounts);
        let validators: Vec<serde_json::Value> = members
            .iter()
            .enumerate()
            .map(|(seat, member)| {
                let account = member.account.map(|id| hex::encode(id.as_bytes()));
                serde_json::json!({
                    "seat": seat,
                    // Its weight in that hour's vote (see `Validator::stake`):
                    // what was staked then is not kept.
                    "stake": member.stake.to_string(),
                    "suspended": crate::validators::suspended(member),
                    "known_as": account.as_ref().and_then(|account| names.get(account)),
                    "account": account,
                    "agreed": checkpoint.agreed.contains(&(seat as u16)),
                })
            })
            .collect();
        let target = epoch.checked_sub(1).and_then(|b| kept.get(&b)).map(|c| c.target);
        let next = checkpoint.target;
        let found = serde_json::json!({
            "checkpoint": checkpoint,
            "previous": hex::encode(
                epoch.checked_sub(1).and_then(|b| kept.get(&b)).map(|c| c.digest_bytes).unwrap_or_default().as_bytes()
            ),
            "validators": validators,
            "latest": kept.keys().next_back(),
        });
        drop(kept);
        let mut found = found;
        found["rewards"] = rewards_of(explorer, app.payments().as_ref(), epoch, target, next);
        Ok(Some(found))
    })
    .await
    .map_err(|e| Failure::Broken(e.into()))?
    .map_err(unavailable)?
    .ok_or(Failure::NotFound)?;
    Ok(([(header::CACHE_CONTROL, "public, max-age=60")], Json(found)).into_response())
}

/// The largest holders, from the latest checkpoint.
pub async fn top(State(app): State<Arc<App>>) -> Answer {
    let found = tokio::task::spawn_blocking(move || app.payments().tokenomics())
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(unavailable)?;
    let holders: Vec<serde_json::Value> = found
        .top
        .iter()
        .map(|holder| {
            serde_json::json!({
                "address": holder.address,
                "holds": holder.holds.to_string(),
                "staked": holder.staked.to_string(),
                "sent": holder.sent,
                "share": holder.share,
            })
        })
        .collect();
    let body = serde_json::json!({
        "epoch": found.epoch,
        "in_wallets": found.in_wallets.to_string(),
        "holding": found.holding,
        "holders": holders,
    });
    Ok(([(header::CACHE_CONTROL, "public, max-age=60")], Json(body)).into_response())
}

/// An address's balance and activity.
pub async fn address(State(app): State<Arc<App>>, Path(address): Path<String>) -> Answer {
    let address = crate::store::orien_address(&address).map_err(|e| Failure::Refused(e.to_string()))?;
    let found = tokio::task::spawn_blocking(move || -> anyhow::Result<Address> {
        let mut found = app.explorer().address(app.payments().as_ref(), &address)?;
        // Asked afresh each time: the Exchange may have just learned of a
        // sale. Without its answer the rest is still right.
        if let Err(error) = app.reading().and_then(|store| found.note_trades(&store)) {
            eprintln!("explorer: could not tell trades from payments: {error:#}");
        }
        Ok(found)
    })
    .await
    .map_err(|e| Failure::Broken(e.into()))?
    .map_err(unavailable)?;
    Ok(([(header::CACHE_CONTROL, "public, max-age=20")], Json(found)).into_response())
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_validator_joining_holds_its_first_checkpoint_without_agreeing_to_it() {
        let digest = orien_crypto::Hash32::default();
        let holding: HashMap<u64, orien_crypto::Hash32> = [(259, digest)].into();
        // Five answer, the fifth named in 259 for the next hour.
        let holds: Vec<(u16, HashMap<u64, orien_crypto::Hash32>)> = (0..5).map(|seat| (seat, holding.clone())).collect();
        assert_eq!(holders(&holds, 259, &digest, 4).collect::<Vec<_>>(), vec![0, 1, 2, 3]);
        assert_eq!(holders(&holds, 259, &digest, 5).count(), 5);
        assert_eq!(holders(&holds, 258, &digest, 5).count(), 0);
    }

    #[test]
    fn a_year_knows_who_staked_and_whom_nobody_answered_for() {
        let id = |n: u8| orien_crypto::Hash32([n; 32]);
        let earned = Earned {
            asked: [(id(1), 8), (id(2), 8)].into(),
            by_epoch: [(6, vec![(id(1), Income::Mining, 5)]), (7, vec![(id(1), Income::Mining, 5), (id(2), Income::Fees, 9)])].into(),
            ..Earned::default()
        };
        let (staked, unanswered) = earned.staking(&[id(1), id(2), id(3)]);
        assert_eq!(staked, [(6, vec![]), (7, vec!["02".repeat(32)])].into());
        assert_eq!(unanswered, ["03".repeat(32)].into());
    }

    #[test]
    fn a_validator_whose_vote_is_suspended_still_shows_what_is_staked_with_it() {
        const COIN: u64 = 1_000_000_000;
        let id = |n: u8| orien_crypto::Hash32([n; 32]);
        let member = |account: Option<AccountId>, stake: u64| orien_ledger::Member {
            root: id(1),
            height: 16,
            stake,
            address: "203.0.113.5:7101".into(),
            account,
            seat: account.is_none().then_some(0),
        };
        let operator = |account: AccountId, own: u64, delegated: u64| orien_ledger::delegation::Operator {
            account,
            address: "203.0.113.5:7101".into(),
            key: id(1),
            own,
            delegated,
            backers: 0,
            commission: 0,
            raise: None,
        };
        let payments = crate::wallets::Fake::default();
        *payments.epoch.lock().unwrap() = 1;
        *payments.operators.lock().unwrap() = Some(orien_net::client::Operators {
            epoch: 1,
            from: 0,
            operators: vec![operator(id(2), 70_000 * COIN, 3_600 * COIN), operator(id(3), 20_000 * COIN, 30_000 * COIN)],
            agreed: true,
        });
        let explorer = Explorer::default();
        let last = Checkpoint {
            epoch: 0,
            time: 0,
            payments: 0,
            released: "0".into(),
            agreed: vec![],
            merged: vec![],
            of: 1,
            seats: 1,
            out: vec![],
            round: 0,
            state: String::new(),
            digest: String::new(),
            next: vec![
                member(None, 1),
                member(Some(id(2)), orien_ledger::attendance::OUT_WEIGHT),
                member(Some(id(3)), 50_000 * COIN),
                member(Some(id(4)), orien_ledger::attendance::OUT_WEIGHT),
            ],
            target: 0,
            digest_bytes: id(0),
        };
        explorer.checkpoints.lock().unwrap().insert(0, last);

        let found = explorer.overview(&payments).unwrap().validators;
        let shown: Vec<_> = found.iter().map(|v| (v.staked.clone(), v.suspended)).collect();
        let units = |orn: u64| Some((orn * COIN).to_string());
        // A launch seat stakes nothing; nobody said what the last one has.
        assert_eq!(shown, vec![(None, false), (units(73_600), true), (units(50_000), false), (None, true)]);
        // Its weight stays as the vote counts it.
        assert_eq!(found[1].stake, "1");

        // The next checkpoint counts neither of the two as one of its
        // validators, nor as agreeing when it holds the checkpoint anyway.
        let mut kept = explorer.checkpoints.lock().unwrap();
        let next = kept.get_mut(&0).unwrap();
        next.out = suspended_seats(&next.next);
        assert_eq!(next.out, vec![1, 3]);
        next.agree([2, 1, 0, 2]);
        next.agree([3]);
        assert_eq!(next.agreed, vec![0, 2]);
    }

    #[test]
    fn what_was_sent_in_a_trade_is_told_from_a_payment() {
        let id = |n: u8| orien_crypto::Hash32([n; 32]);
        let me = id(1);
        let entry = |income: Income, to: AccountId, seq: u64| Received {
            epoch: seq,
            time: None,
            income,
            amount: 5,
            counterparty: Some(to),
            order: Some((me, seq)),
        };
        // A payment, a sell order, a sale into a buy order, and two orders
        // whose ORN came back: one the Exchange no longer knows, one it does.
        let entries = [
            entry(Income::Sent, id(2), 0),
            entry(Income::Sent, id(3), 1),
            entry(Income::Sent, id(4), 2),
            entry(Income::Sent, id(5), 3),
            entry(Income::Sent, id(4), 4),
            entry(Income::Refund, id(5), 3),
            entry(Income::Refund, id(4), 4),
            // Someone else's payment with the number of a sale.
            Received { order: Some((id(6), 2)), ..entry(Income::Payment, id(6), 2) },
        ];
        let mut found = Address {
            address: hex::encode(me.as_bytes()),
            balance: "0".into(),
            staked: "0".into(),
            returning: "0".into(),
            payments_made: 5,
            activity: activity(&entries),
            more: false,
            since: 0,
            since_time: None,
        };
        let notes = |found: &Address| found.activity.iter().rev().map(|e| e.note).collect::<Vec<_>>();
        // From the history alone, only what came back is known.
        assert_eq!(notes(&found), [None, None, None, Some("sell"), Some("sell"), None, None, None]);

        let store = Store::in_memory().unwrap();
        crate::swaps::trades_for_tests(&store, &hex::encode(id(3).as_bytes()), &found.address, &[2, 4]);
        found.note_trades(&store).unwrap();
        assert_eq!(notes(&found), [None, Some("sell"), Some("sold"), Some("sell"), Some("sold"), None, None, None]);

        // The kinds stay as they were, and a payment says nothing new.
        let json = serde_json::to_value(&found.activity).unwrap();
        let kinds: Vec<&str> = json.as_array().unwrap().iter().rev().map(|e| e["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["sent", "sent", "sent", "sent", "sent", "refunded", "refunded", "received"]);
        assert!(json[7].get("note").is_none());
        assert_eq!(json[6]["note"], "sell");
    }

    #[test]
    fn a_start_goes_on_from_the_checkpoints_kept() {
        let file = std::env::temp_dir().join(format!("orien-explorer-{}-{:?}", std::process::id(), Instant::now()));
        let one = |epoch: u64| Checkpoint {
            epoch,
            time: epoch * 3600,
            payments: 1,
            released: "5".into(),
            agreed: vec![0, 2],
            merged: vec![1],
            of: 3,
            seats: 4,
            out: vec![3],
            round: 1,
            state: "ab".into(),
            digest: "cd".into(),
            next: vec![],
            target: 7,
            digest_bytes: orien_crypto::Hash32([epoch as u8; 32]),
        };
        let explorer = Explorer::keeping(file.clone());
        assert!(explorer.checkpoints.lock().unwrap().is_empty(), "no file yet");
        assert!(Explorer::beside(&file).is_err(), "the recap cards don't read them all again");
        explorer.checkpoints.lock().unwrap().extend((0..40).map(|epoch| (epoch, one(epoch))));
        explorer.keep();
        let beside = Explorer::beside(&file).unwrap();
        assert_eq!((beside.checkpoints.lock().unwrap().len(), beside.file.is_none()), (40, true), "read, never written");
        let again = Explorer::keeping(file.clone());
        let (kept, was) = (again.checkpoints.lock().unwrap(), explorer.checkpoints.lock().unwrap());
        assert_eq!(format!("{:?}", *kept), format!("{:?}", *was), "every part of them, also what is never shown");
        drop((kept, was));
        // One with a gap, or that can't be read, is started over.
        explorer.checkpoints.lock().unwrap().remove(&3);
        explorer.keep();
        assert!(Explorer::keeping(file.clone()).checkpoints.lock().unwrap().is_empty());
        std::fs::write(&file, b"no").unwrap();
        assert!(Explorer::keeping(file.clone()).checkpoints.lock().unwrap().is_empty());
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn only_one_visitor_at_a_time_reads_the_checkpoints() {
        let payments = crate::wallets::Fake::default();
        *payments.epoch.lock().unwrap() = 1;
        let explorer = Explorer::default();
        // While the first after a start is reading, the rest are not kept
        // waiting and read nothing themselves.
        let reading = explorer.refreshing.lock().unwrap();
        let said = explorer.overview(&payments).unwrap_err().to_string();
        assert!(said.contains("still reading"), "{said}");
        assert!(explorer.agreement(&payments).is_none(), "old checkpoints say nothing about now");
        drop(reading);
        assert_eq!(explorer.overview(&payments).unwrap().epoch, 1);
        assert!(explorer.agreement(&payments).is_some());
        // Later they get what was last known, however old.
        *payments.epoch.lock().unwrap() = 2;
        let old = Instant::now().checked_sub(FRESH * 2).unwrap();
        explorer.overview.lock().unwrap().as_mut().unwrap().0 = old;
        let reading = explorer.refreshing.lock().unwrap();
        assert_eq!(explorer.overview(&payments).unwrap().epoch, 1);
        drop(reading);
        assert_eq!(explorer.overview(&payments).unwrap().epoch, 2);
    }
}

/// Whole ORN from units (9 decimals), with no trailing zeros: 930943.876618867.
fn whole_orn(units: u128) -> String {
    let (whole, part) = (units / 1_000_000_000, units % 1_000_000_000);
    if part == 0 {
        return whole.to_string();
    }
    format!("{whole}.{part:09}").trim_end_matches('0').to_string()
}

/// Supply as a bare number in whole ORN, for exchange and tracker listings:
/// `circulating` and `total` (released, less burned), and `max` (the cap).
pub async fn supply(State(app): State<Arc<App>>, Path(which): Path<String>) -> Answer {
    if !matches!(which.as_str(), "circulating" | "total" | "max") {
        return Err(Failure::NotFound);
    }
    let found = tokio::task::spawn_blocking(move || app.payments().tokenomics())
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(unavailable)?;
    let units = match which.as_str() {
        "max" => found.cap as u128,
        _ => (found.released as u128).saturating_sub(found.burned),
    };
    Ok((
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=60"),
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
        ],
        whole_orn(units),
    )
        .into_response())
}

/// Checkpoints in the stats answer, newest first.
const STATS_EPOCHS: usize = 24;

/// Whole ORN from units, as a JSON number, for listings that want plain
/// figures.
fn orn(units: u128) -> serde_json::Value {
    whole_orn(units).parse::<f64>().map(serde_json::Value::from).unwrap_or(serde_json::Value::Null)
}

/// The network's public mining figures in one small answer, for mining
/// sites and pool lists to poll: speed, miners, share difficulty, the
/// latest checkpoints with the ORN each released, and supply. Amounts are
/// whole ORN. Nothing about any one wallet.
pub async fn stats(State(app): State<Arc<App>>) -> Answer {
    let gatherer = app.clone();
    let found = tokio::task::spawn_blocking(move || -> anyhow::Result<serde_json::Value> {
        let explorer = app.explorer();
        let overview = explorer.overview(app.payments().as_ref())?;
        let kept = explorer.checkpoints.lock().unwrap();
        // The latest checkpoint sets this hour's target: a share takes
        // 2^64 / target tries on average.
        let difficulty = kept.values().next_back().and_then(Checkpoint::difficulty);
        let epochs: Vec<serde_json::Value> = kept
            .values()
            .rev()
            .take(STATS_EPOCHS)
            .map(|c| {
                serde_json::json!({
                    "epoch": c.epoch,
                    "time": c.time,
                    "released": orn(c.released.parse::<u128>().unwrap_or(0)),
                })
            })
            .collect();
        drop(kept);
        let supply = overview.supply.as_ref().map(|s| {
            let units = |v: &str| v.parse::<u128>().unwrap_or(0);
            serde_json::json!({
                "total": orn(units(&s.released).saturating_sub(units(&s.burned))),
                "max": orn(units(&s.cap)),
                "per_epoch": orn(units(&s.per_hour)),
            })
        });
        Ok(serde_json::json!({
            "coin": "ORN",
            "algorithm": overview.mining,
            "hashrate": overview.hashrate.as_ref().map(|h| h.per_second.round()),
            "hashrate_hours": overview.hashrate.as_ref().map(|h| h.hours),
            "miners": overview.miners.as_ref().map(|m| m.last_hour),
            "miners_day": overview.miners.as_ref().map(|m| m.last_day),
            "difficulty": difficulty,
            "epoch": overview.epoch,
            "epoch_started": overview.epoch_started,
            "epoch_seconds": overview.epoch_seconds,
            "latest": epochs.first(),
            "epochs": epochs,
            "supply": supply,
        }))
    })
    .await
    .map_err(|e| Failure::Broken(e.into()))?
    .map_err(unavailable)?;
    // As for the overview: the miners' figures catch up on a later ask.
    tokio::task::spawn_blocking(move || gather_rewards(&gatherer));
    // Any website may read it: nginx says so, as for the explorer's other
    // figures (saying it here too would send the header twice).
    Ok(([(header::CACHE_CONTROL, "public, max-age=60")], Json(found)).into_response())
}

#[cfg(test)]
mod supply_tests {
    #[test]
    fn whole_orn() {
        assert_eq!(super::whole_orn(930_943_876_618_867), "930943.876618867");
        assert_eq!(super::whole_orn(100_000_000_000_000_000), "100000000");
        assert_eq!(super::whole_orn(1_500_000_000), "1.5");
        assert_eq!(super::whole_orn(5), "0.000000005");
    }
}

#[cfg(test)]
#[path = "passport/profile_tests.rs"]
mod passport_profile;
