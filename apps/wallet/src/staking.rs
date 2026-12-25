//! Staking behind validators: what this wallet has behind validators other
//! people run, the terms on which others stake behind its own, and the
//! three orders that change them.
//!
//! Two rules shape this file. An order validators refuse holds the account
//! up, because the one-time key that signed it cannot sign another in its
//! place: so every order is checked against the last checkpoint before it
//! is signed, never after. And the Staking screens stay out of sight until
//! the network takes these orders, which a wallet learns from the
//! validators themselves, so a wallet released before the opening epoch was
//! chosen still opens on time.

use crate::money;
use orien_ledger::delegation::{MAX_BACKED, MAX_COMMISSION, WEIGHT_CAP};
use orien_ledger::{Account, AccountId, Delegations, Genesis, Income, Kind, Operator};
use orien_net::client::{Backing, Caution, Client, NotReady};
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The least the app stakes behind a validator at a time, in units: 10 ORN.
/// The network's rules have no least; this keeps a stake worth its fee and
/// its place among the eight validators an account may be behind.
pub const LEAST: u64 = 10_000_000_000;

/// How often a wallet asks whether staking behind validators has opened,
/// while it has not. Once open it stays open.
const ASK_AGAIN: Duration = Duration::from_secs(300);

/// Whether the network took these orders when last asked, and when that was.
static OPEN: Mutex<Option<(Instant, bool)>> = Mutex::new(None);

/// The epoch this copy of the app knows staking behind validators to open
/// at, from the network it was built for: `u64::MAX` when none was set.
fn built_in(genesis: &str) -> u64 {
    serde_json::from_str::<Genesis>(genesis).map_or(u64::MAX, |genesis| genesis.delegation_from())
}

/// The epoch the orders are taken from: what validators holding two thirds
/// of the vote say, or failing that what this copy of the app was built
/// with.
fn opens_at(listed: Option<&orien_net::client::Operators>, genesis: &str) -> u64 {
    listed.filter(|listed| listed.agreed).map_or(built_in(genesis), |listed| listed.from)
}

/// Whether the network takes orders to stake behind validators. Asked of
/// the validators at most every few minutes until it does.
pub fn open(client: &Client, genesis: &str) -> bool {
    let mut known = OPEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((asked, open)) = *known
        && (open || asked.elapsed() < ASK_AGAIN)
    {
        return open;
    }
    let listed = client.operators();
    let open = client.epoch() >= opens_at(listed.as_ref(), genesis);
    *known = Some((Instant::now(), open));
    open
}

/// The most orders of the hour under way read back, to keep a look quick.
const MOST_FRESH: u64 = 16;

/// What the account's own orders of the hour under way changed. The proofs
/// the screens start from are of the last checkpoint, which these orders
/// came after; the checkpoint that closes the hour settles them. Until then
/// they are counted here, so that a stake shows the moment it is made.
#[derive(Default)]
pub struct Fresh {
    /// Coins newly staked behind each validator, and on the wallet's own.
    pub behind: Vec<(AccountId, u64)>,
    pub own: u64,
    /// Whether a commission was set this hour.
    pub rate_set: bool,
    orders: Vec<orien_ledger::Order>,
}

impl Fresh {
    /// Coins newly locked: stake, here or behind validators.
    pub fn added(&self) -> u128 {
        self.own as u128 + self.behind.iter().map(|(_, amount)| *amount as u128).sum::<u128>()
    }

    /// The record of coins behind validators with this hour's orders in it.
    fn apply_to(&self, record: &mut Delegations) {
        for order in &self.orders {
            match order.kind {
                Kind::Delegate => add(&mut record.behind, &order.to, order.amount),
                Kind::Undelegate => {
                    let moved = take(&mut record.behind, &order.to, order.amount);
                    add(&mut record.leaving, &order.to, moved);
                }
                _ => {}
            }
        }
    }

    /// A newly funded wallet can already have a certified stake even if
    /// it didn't exist at the last checkpoint. Replay its orders from zero.
    fn own_position(&self, account: Option<&Account>) -> (u64, u64) {
        let (mut staked, mut unstaking) = account.map_or((0, 0), |a| (a.staked, a.unstaking));
        for order in &self.orders {
            match order.kind {
                Kind::Stake { .. } => staked = staked.saturating_add(order.amount),
                Kind::Unstake => {
                    let amount = order.amount.min(staked);
                    staked -= amount;
                    unstaking = unstaking.saturating_add(amount);
                }
                _ => {}
            }
        }
        (staked, unstaking)
    }
}

fn add(list: &mut Vec<(AccountId, u64)>, operator: &AccountId, amount: u64) {
    match list.binary_search_by(|(account, _)| account.cmp(operator)) {
        Ok(at) => list[at].1 = list[at].1.saturating_add(amount),
        Err(at) => list.insert(at, (*operator, amount)),
    }
}

fn take(list: &mut Vec<(AccountId, u64)>, operator: &AccountId, amount: u64) -> u64 {
    let Ok(at) = list.binary_search_by(|(account, _)| account.cmp(operator)) else { return 0 };
    let moved = list[at].1.min(amount);
    list[at].1 -= moved;
    if list[at].1 == 0 {
        list.remove(at);
    }
    moved
}

/// The account's orders since the last checkpoint, from `from` (its payment
/// number then) up to `until` when known, read back from the validators'
/// certificates, which they keep for the hour under way.
pub fn fresh(client: &Client, address: &AccountId, from: u64, until: Option<u64>) -> Fresh {
    let mut found = Fresh::default();
    let last = until.unwrap_or(u64::MAX).min(from.saturating_add(MOST_FRESH));
    for seq in from..last {
        let certificate = if until.is_none() {
            client.staking_certificate(address, seq)
        } else {
            client.certificate(address, seq)
        };
        let Some(certificate) = certificate else { break };
        let order = certificate.order;
        match order.kind {
            Kind::Delegate => add(&mut found.behind, &order.to, order.amount),
            Kind::Stake { .. } => found.own = found.own.saturating_add(order.amount),
            Kind::Commission { .. } => found.rate_set = true,
            _ => {}
        }
        found.orders.push(order);
    }
    found
}

/// Everything the account has behind validators or on its way back, in
/// units. None when no validator proved a record, which is also the answer
/// for an account that has never staked behind one.
pub fn held(client: &Client, address: &AccountId) -> Option<u128> {
    client.proven_delegations(address).map(|record| record.holdings()).filter(|held| *held > 0)
}

/// Millionths as a percentage, without needless decimals: 75,000 is "7.5".
pub fn percent(rate: u32) -> String {
    let text = format!("{}.{:04}", rate / 10_000, rate % 10_000);
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Reads a commission someone typed, such as "7.5" or "7,5%", as millionths.
pub fn read_percent(text: &str) -> Result<u32, String> {
    let wrong = || "Enter a commission from 0 to 50, such as 5 or 7.5.".to_string();
    let clean = text.trim().trim_end_matches('%').trim().replace(',', ".");
    let (whole, fraction) = clean.split_once('.').unwrap_or((clean.as_str(), ""));
    let digits = |part: &str| part.chars().all(|c| c.is_ascii_digit());
    if whole.is_empty() || whole.len() > 3 || fraction.len() > 4 || !digits(whole) || !digits(fraction) {
        return Err(wrong());
    }
    let whole: u32 = whole.parse().map_err(|_| wrong())?;
    let fraction: u32 = format!("{fraction:0<4}").parse().map_err(|_| wrong())?;
    let rate = whole * 10_000 + fraction;
    if rate > MAX_COMMISSION {
        return Err(format!("A commission can be {}% at most.", percent(MAX_COMMISSION)));
    }
    Ok(rate)
}

/// A commission raise on its way.
#[derive(Serialize)]
pub struct Raise {
    pub percent: String,
    /// The first epoch that pays at the new rate, and about how many hours
    /// away it is.
    pub epoch: u64,
    pub hours: u64,
}

/// A validator as the network reports it: enough for the screens to work
/// when Orien Network, which adds names and health checks, can't be reached.
#[derive(Serialize)]
pub struct Validator {
    pub account: String,
    pub own: String,
    pub delegated: String,
    pub backers: u32,
    /// How much more behind it would still earn in full, as people read it, and
    /// whether that is nothing.
    pub room: String,
    pub full: bool,
    pub commission: String,
    pub raise: Option<Raise>,
    /// One of this epoch's validators: coins behind it earn.
    pub chosen: bool,
}

/// Coins this wallet has behind one validator.
#[derive(Serialize)]
pub struct Behind {
    pub validator: String,
    pub amount: String,
    /// The same amount written plainly, for the amount box.
    pub plain: String,
    /// What of it was staked this hour: it counts, and earns, from the
    /// checkpoint that closes the hour.
    pub fresh: Option<String>,
}

/// Coins on their way back to the balance.
#[derive(Serialize)]
pub struct Returning {
    pub validator: String,
    pub amount: String,
    /// About how many hours until they can be spent.
    pub hours: u64,
}

/// What the Staking screens show.
#[derive(Serialize)]
pub struct Staking {
    /// The network takes these orders.
    pub open: bool,
    /// The epoch it takes them from, when one is set and still ahead.
    pub opens_at: Option<u64>,
    pub epoch: u64,
    /// Validators holding two thirds of the vote gave this one list.
    pub agreed: bool,
    pub address: String,
    pub behind: Vec<Behind>,
    pub returning: Vec<Returning>,
    /// Everything behind validators, and everything on its way back.
    pub staked: String,
    pub coming: String,
    pub validators: Vec<Validator>,
    /// This wallet's own validator, when it runs one.
    pub own: Option<Validator>,
    /// The wallet's own stake, as a validator, when it has one. Counted in
    /// `staked`, as Home counts it.
    pub own_stake: Option<Behind>,
    /// None when the checkpoint record could not be verified. The directory
    /// can still confirm the status independently.
    pub rate_set: Option<bool>,
    /// The flat fee each of these orders pays.
    pub fee: String,
    /// The least the app stakes at a time, and the most validators one
    /// account may be behind.
    pub least: String,
    pub most_validators: usize,
    /// How long released coins wait, and a commission raise, in hours.
    pub wait_hours: u64,
    pub raise_hours: u64,
    /// Coins behind a validator count up to this many times its own stake.
    pub weight_cap: u64,
    pub most_commission: String,
}

fn new_part(fresh: &[(AccountId, u64)], operator: &AccountId) -> Option<String> {
    fresh.iter().find(|(account, _)| account == operator).map(|(_, amount)| money::show(*amount as i128))
}

fn hours(epochs: u64, epoch_seconds: u64) -> u64 {
    (epochs.saturating_mul(epoch_seconds)).div_ceil(3600).max(1)
}

fn validator(operator: &Operator, room: u64, client: &Client, epoch: u64, epoch_seconds: u64) -> Validator {
    Validator {
        account: operator.account.to_string(),
        own: money::show(operator.own as i128),
        delegated: money::show(operator.delegated as i128),
        backers: operator.backers,
        room: money::show(room as i128),
        full: room == 0,
        commission: percent(operator.commission),
        raise: operator.raise.map(|(from, rate)| Raise {
            percent: percent(rate),
            epoch: from,
            hours: hours(from.saturating_sub(epoch), epoch_seconds),
        }),
        chosen: client.committee().members().iter().any(|member| member.account == Some(operator.account)),
    }
}

/// The account's coins on their way back, soonest first: the epoch whose
/// checkpoint brings them, the validator they were behind and how many.
/// `unstaking` is what it released of its own stake this hour.
fn returning(
    record: &Delegations,
    account: Option<&Account>,
    unstaking: u64,
    address: &AccountId,
    epoch: u64,
    unstake_epochs: u64,
) -> Vec<(u64, AccountId, u64)> {
    let mut returning = record.releases.clone();
    // Released this hour: dated by the checkpoint that closes it.
    let until = epoch.saturating_add(unstake_epochs);
    returning.extend(record.leaving.iter().map(|(operator, amount)| (until, *operator, *amount)));
    if let Some(account) = account {
        returning.extend(account.releases.iter().map(|(until, amount)| (*until, *address, *amount)));
    }
    if unstaking > 0 {
        returning.push((until, *address, unstaking));
    }
    returning.sort();
    returning
}

/// What the wallet at `address` has to do with staking behind validators.
pub fn now(client: &Client, address: &AccountId, genesis: &str) -> Result<Staking, String> {
    let parsed: Genesis = serde_json::from_str(genesis).map_err(|error| error.to_string())?;
    let listed = client.operators();
    let epoch = client.epoch();
    let from = opens_at(listed.as_ref(), genesis);
    let proof = client.proven_delegations(address);
    let rate_set = proof.as_ref().map(|record| record.commission.is_some());
    let mut record = proof.unwrap_or_default();
    // The wallet's own stake as a validator lives on its account, beside
    // what it has behind others, and so does what it has unstaked.
    let account = client.proven(address);
    let fresh = fresh(client, address, account.as_ref().map_or(0, |account| account.seq), None);
    fresh.apply_to(&mut record);
    let seconds = parsed.epoch_seconds.max(1);
    let operators = listed.as_ref().map(|listed| listed.operators.as_slice()).unwrap_or_default();
    let rooms = client.rooms(operators);
    let fee = money::fees(genesis).on(&Kind::Delegate, 0);

    let (own_staked, unstaking) = fresh.own_position(account.as_ref());
    let returning = returning(&record, account.as_ref(), unstaking, address, epoch, parsed.unstake_epochs);
    let coming: u128 = returning.iter().map(|(_, _, amount)| *amount as u128).sum();
    let staked: u128 = record.behind.iter().map(|(_, amount)| *amount as u128).sum::<u128>() + own_staked as u128;

    Ok(Staking {
        open: epoch >= from,
        opens_at: (from != u64::MAX && epoch < from).then_some(from),
        epoch,
        agreed: listed.as_ref().is_some_and(|listed| listed.agreed),
        address: address.to_string(),
        behind: record
            .behind
            .iter()
            .map(|(operator, amount)| Behind {
                validator: operator.to_string(),
                amount: money::show(*amount as i128),
                plain: orien_ledger::coins(*amount as i128),
                fresh: new_part(&fresh.behind, operator),
            })
            .collect(),
        returning: returning
            .iter()
            .map(|(until, operator, amount)| Returning {
                validator: operator.to_string(),
                amount: money::show(*amount as i128),
                // Back at the checkpoint that closes the epoch named.
                hours: hours(until.saturating_sub(epoch).saturating_add(1), seconds),
            })
            .collect(),
        staked: money::show(staked.min(i128::MAX as u128) as i128),
        coming: money::show(coming.min(i128::MAX as u128) as i128),
        validators: operators.iter().zip(&rooms).map(|(operator, room)| validator(operator, *room, client, epoch, seconds)).collect(),
        own: operators.iter().zip(&rooms).find(|(operator, _)| operator.account == *address).map(|(operator, room)| validator(operator, *room, client, epoch, seconds)),
        own_stake: (own_staked > 0).then(|| Behind {
            validator: address.to_string(),
            amount: money::show(own_staked as i128),
            plain: orien_ledger::coins(own_staked as i128),
            fresh: (fresh.own > 0).then(|| money::show(fresh.own as i128)),
        }),
        rate_set: if fresh.rate_set { Some(true) } else { rate_set },
        fee: money::show(fee as i128),
        least: money::show(LEAST as i128),
        most_validators: MAX_BACKED,
        wait_hours: hours(parsed.unstake_epochs, seconds),
        raise_hours: hours(orien_ledger::delegation::RAISE_EPOCHS, seconds),
        weight_cap: WEIGHT_CAP,
        most_commission: percent(MAX_COMMISSION),
    })
}

/// Coins an account has behind one validator, in units.
#[derive(Serialize)]
pub struct Position {
    pub validator: String,
    pub units: String,
}

/// Coins on their way back from one validator, in units, and about how many
/// hours until they can be spent.
#[derive(Serialize)]
pub struct Leaving {
    pub validator: String,
    pub units: String,
    pub hours: u64,
}

/// Everything one wallet has staked, this hour's orders counted.
#[derive(Serialize)]
pub struct Held {
    pub behind: Vec<Position>,
    /// Its own stake as a validator, in units.
    pub own: String,
    pub returning: Vec<Leaving>,
    /// What staking has earned it so far, in units. None when no validator's
    /// history could be read.
    pub earned: Option<String>,
}

/// What `address` has staked. `None` when the validators didn't settle it,
/// which is not the same as nothing. Call `Client::follow` first.
fn held_by(client: &Client, address: &AccountId, genesis: &Genesis) -> Option<Held> {
    let mut record = client.settled_delegations(address)?.unwrap_or_default();
    let account = client.proven(address);
    let fresh = fresh(client, address, account.as_ref().map_or(0, |account| account.seq), None);
    fresh.apply_to(&mut record);
    let (own, unstaking) = fresh.own_position(account.as_ref());
    let epoch = client.epoch();
    Some(Held {
        behind: record
            .behind
            .iter()
            .map(|(operator, amount)| Position { validator: operator.to_string(), units: amount.to_string() })
            .collect(),
        own: own.to_string(),
        returning: returning(&record, account.as_ref(), unstaking, address, epoch, genesis.unstake_epochs)
            .iter()
            .map(|(until, operator, amount)| Leaving {
                validator: operator.to_string(),
                units: amount.to_string(),
                hours: hours(until.saturating_sub(epoch).saturating_add(1), genesis.epoch_seconds.max(1)),
            })
            .collect(),
        earned: earned(client, address).map(|units| units.to_string()),
    })
}

/// What each account's staking has earned up to an epoch, not included: a
/// long history is read once, and after that only what is new.
static EARNED: Mutex<BTreeMap<AccountId, (u64, u128)>> = Mutex::new(BTreeMap::new());
/// The latest epochs are read again each time, for a validator that had not
/// recorded them yet.
const EARNED_AGAIN: u64 = 3;

/// Everything staking has earned the account: shares of fees and new coins,
/// as the validators' history has them. None if it can't all be read now.
fn earned(client: &Client, address: &AccountId) -> Option<u128> {
    let known = EARNED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(address).copied();
    let (start, before) = match known {
        Some(known) => known,
        None => (client.history(address, 0, 1)?.since, 0),
    };
    let mut from = start;
    let mut found = Vec::new();
    // Pages are whole epochs; a long history takes a few of them.
    for _ in 0..200 {
        let page = client.history(address, from, orien_net::history::MAX_ENTRIES)?;
        found.extend(page.entries.iter().filter(|entry| entry.income == Income::Fees).map(|entry| (entry.epoch, entry.amount)));
        if let Some(next) = page.next.filter(|next| *next > from) {
            from = next;
            continue;
        }
        let settled = page.epoch.saturating_sub(EARNED_AGAIN).max(start);
        let sum = |part: &dyn Fn(u64) -> bool| -> u128 {
            found.iter().filter(|(epoch, _)| part(*epoch)).map(|(_, amount)| *amount as u128).sum()
        };
        let old = before + sum(&|epoch| epoch < settled);
        EARNED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(*address, (settled, old));
        return Some(old + sum(&|epoch| epoch >= settled));
    }
    None
}

/// The most wallets read at once: far more than anyone links.
const MOST_WALLETS: usize = 40;

/// What each of these wallets has staked, `None` for one that couldn't be
/// read: for the owner's total over every wallet, those linked to their
/// profile from other devices too.
pub fn positions_of(client: &Client, addresses: Vec<String>, genesis: &str) -> Result<BTreeMap<String, Option<Held>>, String> {
    let genesis: Genesis = serde_json::from_str(genesis).map_err(|error| error.to_string())?;
    client.follow();
    Ok(std::thread::scope(|scope| {
        let reads: Vec<_> = addresses
            .into_iter()
            .take(MOST_WALLETS)
            .filter_map(|text| text.parse().ok().map(|address: AccountId| (text, address)))
            .map(|(text, address)| (text, {
                let genesis = &genesis;
                scope.spawn(move || held_by(client, &address, genesis))
            }))
            .collect();
        reads.into_iter().map(|(text, read)| (text, read.join().ok().flatten())).collect()
    }))
}

/// An order the Staking screens make.
pub struct Asked {
    pub kind: Asking,
    pub to: AccountId,
    /// What the order names: the coins to stake or to release, nothing for
    /// a commission.
    pub amount: u64,
}

/// The orders as asked for. More of the wallet's own stake needs its
/// validator's word before it is an order (see `Asked::order`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asking {
    Delegate,
    Undelegate,
    Commission { rate: u32 },
    /// More of the wallet's own stake, on the validator it already runs.
    /// Without an amount, the window only wants to know whether and how much.
    Add,
}

impl Asked {
    /// Refuses to sign what only asked how much can be added.
    pub fn sendable(&self) -> Result<(), String> {
        if self.kind == Asking::Add && self.amount == 0 {
            return Err(format!("The least you can stake is {} ORN.", money::show(LEAST as i128)));
        }
        Ok(())
    }

    /// The order to sign. For more own stake, the wallet's validator is
    /// asked to sign that it backs it, and its answer is checked.
    pub fn order(&self, client: &Client, own: &AccountId) -> Result<Kind, String> {
        Ok(match self.kind {
            Asking::Delegate => Kind::Delegate,
            Asking::Undelegate => Kind::Undelegate,
            Asking::Commission { rate } => Kind::Commission { rate },
            Asking::Add => {
                let backing = client.stake_again(own);
                let issue = not_ready(&backing);
                backing.kind.map_err(|_| issue.unwrap_or_default())?
            }
        })
    }
}

/// Reads what the window asked for: "add" with an amount, or without one to
/// learn how much can be added, "stake" or "unstake" with a validator
/// and an amount, or "commission" with a percentage.
pub fn asked(action: &str, own: &AccountId, validator: Option<&str>, amount: Option<&str>, rate: Option<&str>) -> Result<Asked, String> {
    let named = || -> Result<AccountId, String> {
        validator.unwrap_or_default().trim().parse().map_err(|_| "That is not a validator's address.".to_string())
    };
    match action {
        "stake" => {
            let amount = money::read(amount.unwrap_or_default())?;
            if amount < LEAST {
                return Err(format!("The least you can stake is {} ORN.", money::show(LEAST as i128)));
            }
            Ok(Asked { kind: Asking::Delegate, to: named()?, amount })
        }
        "add" => {
            let amount = amount.map_or(Ok(0), money::read)?;
            if amount != 0 && amount < LEAST {
                return Err(format!("The least you can stake is {} ORN.", money::show(LEAST as i128)));
            }
            Ok(Asked { kind: Asking::Add, to: *own, amount })
        }
        "unstake" => Ok(Asked { kind: Asking::Undelegate, to: named()?, amount: money::read(amount.unwrap_or_default())? }),
        "commission" => Ok(Asked { kind: Asking::Commission { rate: read_percent(rate.unwrap_or_default())? }, to: *own, amount: 0 }),
        _ => Err("not a staking order".into()),
    }
}

/// The first letter a capital and a full stop at the end: the network's
/// reasons are written to follow other words.
fn sentence(text: String) -> String {
    let mut letters = text.chars();
    let mut out: String = letters.next().map(|first| first.to_uppercase().collect()).unwrap_or_default();
    out.extend(letters);
    if !out.ends_with('.') {
        out.push('.');
    }
    out
}

/// What the review shows before an order is signed.
#[derive(Serialize)]
pub struct Checked {
    pub fee: String,
    /// Something the owner should know first, when there is something.
    pub caution: Option<String>,
    /// For more of the wallet's own stake.
    #[serde(flatten)]
    pub adding: Option<Adding>,
}

/// What adding to the wallet's own stake does, and whether its validator is
/// ready to sign for it.
#[derive(Serialize)]
pub struct Adding {
    pub room: Room,
    /// In whole ORN, plainly written: how much more still makes room for
    /// others, and how much more still earns.
    pub helps: String,
    pub fits: String,
    pub own: OwnNode,
}

/// The room behind the wallet's validator now, and with the amount added.
#[derive(Serialize)]
pub struct Room {
    pub before: String,
    pub after: String,
}

/// What the wallet's own validator says of itself.
#[derive(Serialize)]
pub struct OwnNode {
    pub release: Option<String>,
    /// None from a release that can't say.
    pub updates_itself: Option<bool>,
    /// Why nothing can be added to its stake right now.
    pub issue: Option<String>,
}

/// The first release of orien whose validators sign for more stake.
const SIGNS_FROM: &str = "1.13.2";

const UNREAD: &str = "Your stake can't be read right now. Try again in a minute.";

/// Why the wallet's validator can't sign for more stake, in the window's words.
fn not_ready(backing: &Backing) -> Option<String> {
    let reason = backing.kind.as_ref().err()?;
    Some(match (reason, &backing.release) {
        (NotReady::OldRelease, Some(release)) => {
            format!("Your validator needs version {SIGNS_FROM} first. It's on {release}.")
        }
        (NotReady::OldRelease, None) => format!("Your validator needs version {SIGNS_FROM} first."),
        (NotReady::Away, _) => "Your validator isn't answering right now.".into(),
        (NotReady::ChangingKeys, _) => "Your validator is changing its keys. Try again in an hour.".into(),
        (NotReady::Refused, _) => "Your validator didn't confirm this. Check that it runs as it should.".into(),
        (NotReady::NoValidator, _) => "Your validator isn't on the network right now.".into(),
        (NotReady::Unread, _) => UNREAD.into(),
    })
}

/// What adding `amount` to the stake of the wallet's own validator does.
/// Nothing is refused here when no amount is given: what is in the way is
/// told in `own.issue`, for a window that wants to know before it asks for
/// one.
fn adding(client: &Client, own: &AccountId, amount: u64) -> Result<(Adding, Option<String>), String> {
    let backing = client.stake_again(own);
    let listed = client.operators();
    let known = listed.is_some();
    let mut operators = listed.map(|listed| listed.operators).unwrap_or_default();
    let place = operators.iter().position(|operator| operator.account == *own);
    let mut issue = not_ready(&backing);
    let (mut before, mut after, mut helps, mut fits) = (0, 0, 0, 0);
    if let Some(place) = place {
        // The list is of the last checkpoint: what was staked and released
        // since counts from the next one, and has taken its room already.
        let account = client.proven(own);
        let since = fresh(client, own, account.as_ref().map_or(0, |account| account.seq), None);
        if let Some(account) = &account {
            let (staked, _) = since.own_position(Some(account));
            operators[place].own = staked;
        }
        let whole = |units: u64| units - units % orien_ledger::COIN;
        before = client.rooms(&operators)[place];
        (helps, fits) = client.own_room(own, &operators).unwrap_or_default();
        (helps, fits) = (whole(helps), whole(fits));
        operators[place].own = operators[place].own.saturating_add(amount);
        after = client.rooms(&operators)[place];
    }
    issue = issue.or_else(|| match place {
        None if !known => Some(UNREAD.into()),
        None => Some("Your validator isn't on the network right now.".into()),
        Some(_) if fits < LEAST => Some("This validator is full.".into()),
        Some(_) => None,
    });
    if amount > 0 {
        if let Some(issue) = issue {
            return Err(issue);
        }
        if amount > fits {
            return Err(format!("Only {} ORN fits.", money::show(fits as i128)));
        }
    }
    let caution = (amount > helps).then(|| match helps {
        helps if helps < LEAST => "This won't add room right now.".into(),
        helps => format!("Only the first {} ORN adds room right now.", money::show(helps as i128)),
    });
    let plain = |units: u64| orien_ledger::coins(units as i128);
    let own = OwnNode { release: backing.release, updates_itself: backing.updates_itself, issue };
    let room = Room { before: money::show(before as i128), after: money::show(after as i128) };
    Ok((Adding { room, helps: plain(helps), fits: plain(fits), own }, caution))
}

/// Whether validators would take the order, as far as the last checkpoint
/// shows, and whether the balance covers it. Nothing is signed.
pub fn check(client: &Client, own: &AccountId, asked: &Asked, balance: Option<i128>, genesis: &str) -> Result<Checked, String> {
    // Each of these orders pays the same flat fee.
    let fee = money::fees(genesis).on(&Kind::Delegate, asked.amount);
    let stakes = matches!(asked.kind, Asking::Delegate | Asking::Add);
    let spends = if stakes { asked.amount as i128 + fee as i128 } else { fee as i128 };
    if let Some(balance) = balance
        && balance < spends
        && !(asked.kind == Asking::Add && asked.amount == 0)
    {
        return Err(match asked.kind {
            Asking::Delegate | Asking::Add => format!(
                "That is more than this wallet holds once the fee of {} is added. It holds {}.",
                money::show(fee as i128),
                money::show(balance)
            ),
            _ => format!("This wallet needs {} ORN for the fee, and holds {}.", money::show(fee as i128), money::show(balance)),
        });
    }
    let kind = match asked.kind {
        Asking::Delegate => Kind::Delegate,
        Asking::Undelegate => Kind::Undelegate,
        Asking::Commission { rate } => Kind::Commission { rate },
        Asking::Add => {
            client.follow();
            let (adding, caution) = adding(client, own, asked.amount)?;
            return Ok(Checked { fee: money::show(fee as i128), caution, adding: Some(adding) });
        }
    };
    let caution = client.before_delegating(own, &kind, &asked.to, asked.amount).map_err(sentence)?;
    // The network would take it, but it would only lower what everyone behind
    // that validator earns, so the app does not send it.
    match caution {
        Some(Caution::Crowded { room: 0 }) => {
            return Err("This validator is full.".into());
        }
        Some(Caution::Crowded { room }) => {
            return Err(format!("Only {} ORN fits.", money::show((room - room % orien_ledger::COIN) as i128)));
        }
        _ => {}
    }
    Ok(Checked { fee: money::show(fee as i128), caution: caution.map(|caution| sentence(caution.to_string())), adding: None })
}

/// What is recorded beside a staking order in the wallet's activity.
pub fn note(kind: &Kind) -> &'static str {
    match kind {
        Kind::Delegate | Kind::Stake { .. } => "staked",
        Kind::Undelegate => "unstake",
        _ => "commission",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orien_ledger::delegation::Delegations;

    fn id(byte: u8) -> AccountId {
        format!("{byte:02x}").repeat(32).parse().expect("an address")
    }

    #[test]
    fn a_commission_is_read_as_millionths_and_shown_as_a_percentage() {
        assert_eq!(read_percent("5"), Ok(50_000));
        assert_eq!(read_percent(" 7.5% "), Ok(75_000));
        assert_eq!(read_percent("7,5"), Ok(75_000));
        assert_eq!(read_percent("0"), Ok(0));
        assert_eq!(read_percent("50"), Ok(500_000));
        assert_eq!(read_percent("0.0001"), Ok(1));
        for wrong in ["", "abc", "-1", "50.1", "51", "100", "1.00001", "1e1", ".5"] {
            assert!(read_percent(wrong).is_err(), "{wrong}");
        }
        assert_eq!(percent(75_000), "7.5");
        assert_eq!(percent(500_000), "50");
        assert_eq!(percent(0), "0");
        assert_eq!(percent(1), "0.0001");
    }

    #[test]
    fn orders_are_read_from_what_the_window_asks() {
        let own = id(1);
        let other = id(2).to_string();
        let stake = asked("stake", &own, Some(&other), Some("25"), None).unwrap();
        assert!(matches!(stake.kind, Asking::Delegate) && stake.amount == 25_000_000_000 && stake.to.to_string() == other);
        // Under the app's least, nothing is staked.
        assert!(asked("stake", &own, Some(&other), Some("9.99"), None).is_err());
        // Any amount can come back.
        let back = asked("unstake", &own, Some(&other), Some("0.5"), None).unwrap();
        assert!(matches!(back.kind, Asking::Undelegate) && back.amount == 500_000_000);
        // A commission names the wallet's own account and no coins.
        let rate = asked("commission", &own, None, None, Some("12.5")).unwrap();
        assert!(matches!(rate.kind, Asking::Commission { rate: 125_000 }) && rate.to == own && rate.amount == 0);
        // More of its own names no validator, and no amount only asks.
        let more = asked("add", &own, None, Some("25"), None).unwrap();
        assert!(more.kind == Asking::Add && more.amount == 25_000_000_000 && more.to == own);
        assert_eq!(asked("add", &own, None, None, None).unwrap().amount, 0);
        assert!(asked("add", &own, None, Some("9.99"), None).is_err());
        assert!(asked("stake", &own, Some("nobody"), Some("25"), None).is_err());
        assert!(asked("spend", &own, Some(&other), Some("25"), None).is_err());
        let record = Delegations { behind: vec![(id(2), 40), (id(3), 2)], ..Delegations::default() };
        assert_eq!(record.holdings(), 42);
    }

    #[test]
    fn a_wait_is_told_in_whole_hours() {
        assert_eq!(hours(168, 3600), 168);
        assert_eq!(hours(1, 3600), 1);
        assert_eq!(hours(0, 3600), 1, "never no time at all");
        assert_eq!(hours(100, 6), 1, "a test network's short epochs");
    }

    #[test]
    fn this_hours_orders_count_at_once() {
        let order = |kind: Kind, to: u8, amount: u64| orien_ledger::Order {
            kind,
            from: id(1),
            seq: 0,
            to: id(to),
            amount,
            max_fee: 0,
            next_key: orien_crypto::Hash32([0; 32]),
            spare: orien_crypto::Hash32([0; 32]),
        };
        let fresh = Fresh {
            behind: vec![(id(2), 500)],
            own: 0,
            rate_set: false,
            orders: vec![order(Kind::Delegate, 2, 500), order(Kind::Undelegate, 3, 300)],
        };
        let mut record = Delegations { behind: vec![(id(3), 1_000)], ..Default::default() };
        fresh.apply_to(&mut record);
        assert_eq!(record.behind, vec![(id(2), 500), (id(3), 700)]);
        assert_eq!(record.leaving, vec![(id(3), 300)]);
        assert_eq!(fresh.added(), 500);
        assert_eq!(new_part(&fresh.behind, &id(2)).as_deref(), Some("0.0000005"));
    }

    #[test]
    fn a_new_wallet_shows_its_first_stake_before_the_checkpoint() {
        let tree = orien_crypto::keytree::KeyTree::generate([1; 32], 2);
        let validator = orien_ledger::Validator { root: tree.root(), height: 2, address: "example.org:7100".into() };
        let proof = orien_ledger::sign_stake_proof(&tree, &id(2), &id(1), &validator.address);
        let amount = 10_000 * orien_ledger::COIN;
        let stake = orien_ledger::Order {
            kind: Kind::Stake { validator, proof },
            from: id(1),
            seq: 0,
            to: id(1),
            amount,
            max_fee: 1000,
            next_key: id(3),
            spare: id(4),
        };
        let mut fresh = Fresh::default();
        assert_eq!(fresh.own_position(None), (0, 0));
        fresh.orders.push(stake.clone());
        assert_eq!(fresh.own_position(None), (amount, 0));
        fresh.orders.push(orien_ledger::Order { kind: Kind::Unstake, amount: 1, seq: 1, ..stake });
        assert_eq!(fresh.own_position(None), (amount - 1, 1));
    }

    #[test]
    fn sentences_start_with_a_capital_and_end_with_a_stop() {
        assert_eq!(sentence("that account ran no validator".into()), "That account ran no validator.");
        assert_eq!(sentence("Done.".into()), "Done.");
    }
}
