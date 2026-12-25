//! What the marketplace asks the Orien network: whether an address typed
//! on the website has ever held ORN (a mistyped one never has), and what
//! came into an address.

use anyhow::{Context, Result};
use orien_ledger::{AccountId, Income};
use crate::tokenomics::Tokenomics;
use serde::Serialize;
use orien_net::client::Client;
use std::path::Path;
use std::sync::Mutex;

/// A payment that came in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Incoming {
    pub from: AccountId,
    pub amount: u64,
    pub epoch: u64,
}

/// Something that came into an address, named by `key` so it is told about
/// once: a payment, a locked payment claimed for it, or a mining reward.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credit {
    pub key: String,
    pub amount: u64,
    pub epoch: u64,
    /// A mining reward, rather than something someone sent.
    pub mined: bool,
    /// A staking reward: only `Payments::income` has these.
    pub staked: bool,
}

/// Where the marketplace learns what was paid to it.
pub trait Payments: Send + Sync {
    /// Payments, claimed locked payments and mining rewards to `to` from
    /// epoch `from` on, final ones only, for notifications.
    fn credits(&self, to: &AccountId, from: u64) -> Result<Vec<Credit>> {
        Ok(self
            .received(to, from)?
            .into_iter()
            .enumerate()
            .map(|(i, p)| Credit {
                key: format!("{}:{}:{i}", hex::encode(p.from.as_bytes()), p.epoch),
                amount: p.amount,
                epoch: p.epoch,
                mined: false,
                staked: false,
            })
            .collect())
    }
    /// What `credits` finds and the staking rewards too, for phones that
    /// asked to hear about those.
    fn income(&self, to: &AccountId, from: u64) -> Result<Vec<Credit>> {
        self.credits(to, from)
    }
    /// The epoch the network is in now.
    fn epoch(&self) -> Result<u64>;
    /// Payments to `to` from epoch `from` on, final ones only.
    fn received(&self, to: &AccountId, from: u64) -> Result<Vec<Incoming>>;
    /// Whether `account` has ever held ORN or paid anything.
    fn has_held(&self, account: &AccountId) -> Result<bool>;
    /// The ORN `account` can spend now, in the smallest units.
    fn spendable(&self, account: &AccountId) -> Result<u64>;
    /// `spendable`, only when validators holding enough of the stake agree on
    /// it now: an error otherwise, never a guess.
    fn free_balance(&self, account: &AccountId) -> Result<u64> {
        self.spendable(account)
    }
    /// Fee for a regular payment of this amount.
    fn payment_fee(&self, amount: u64) -> u64 {
        orien_ledger::Fees::default().on(&orien_ledger::Kind::Payment, amount)
    }
    /// How the network is doing, for the founder's dashboard.
    fn status(&self) -> Result<NetworkStatus>;
    /// Where the ORN are, from the latest checkpoint.
    fn tokenomics(&self) -> Result<Tokenomics>;
    /// Up to `max` checkpoints from epoch `from` on, as each of this
    /// epoch's validators hands them out (in seat order; None where one did
    /// not answer), for the explorer.
    fn checkpoints_each(&self, _from: u64, _max: u32) -> Vec<Option<Vec<orien_ledger::close::Decided>>> {
        Vec::new()
    }
    /// The validators the genesis file names: the first epoch's.
    fn launch_seats(&self) -> Vec<orien_ledger::Member> {
        Vec::new()
    }
    /// An address as the network knows it, for the explorer.
    fn lookup(&self, _id: &AccountId) -> Result<crate::explorer::Looked> {
        anyhow::bail!("addresses cannot be looked up here")
    }
    /// What came into `account` from epoch `from` on, as the fullest
    /// validator record has it, for the explorer's reward lists.
    fn earnings(&self, _account: &AccountId, _from: u64) -> Option<orien_net::history::HistoryPage> {
        None
    }
    /// Mining's rules: the first target, the math that judges `epoch`'s
    /// shares, and whether the next epoch's target was set by a switch of
    /// math rather than by the shares found.
    fn work_rules(&self, _epoch: u64) -> Option<WorkRules> {
        None
    }
    /// A locked payment proven directly on the Orien network by validators.
    /// The validators people can stake behind, as the validators list
    /// them. None when no validator can say.
    fn operators(&self) -> Option<orien_net::client::Operators> {
        None
    }

    /// Whether `operator` has ever set its validator's commission. None
    /// when no validator can say.
    fn commission_set(&self, _operator: &AccountId) -> Option<bool> {
        None
    }

    /// A commission `operator` set since the last checkpoint: the network
    /// applies it at once, while the list shows it only after the next.
    fn fresh_commission(&self, _operator: &AccountId) -> Option<u32> {
        None
    }

    /// The orders of the hour under way, final already, which the lists of
    /// the last checkpoint leave out.
    fn epoch_orders(&self) -> Vec<orien_ledger::Order> {
        Vec::new()
    }

    /// What `account` had behind `operator` at the last checkpoint.
    fn behind(&self, _account: &AccountId, _operator: &AccountId) -> u64 {
        0
    }

    /// This epoch's validators, in the order the last checkpoint named
    /// them.
    fn members(&self) -> Vec<orien_ledger::Member> {
        Vec::new()
    }

    /// How many more coins behind each of `operators` would still earn in
    /// full, in their order (see `orien_net::Client::rooms`).
    fn rooms(&self, operators: &[orien_ledger::Operator]) -> Vec<u64> {
        operators.iter().map(orien_ledger::Operator::room).collect()
    }

    /// The epoch the checked checkpoints reach, which `members` is of.
    /// `None` when this source does not follow checkpoints.
    fn followed_epoch(&self) -> Option<u64> {
        None
    }

    /// Who has coins behind whom in the epoch under way, unless it is still
    /// the epoch `known`. None too when it can't be read and proven just now.
    fn backing(&self, _known: Option<u64>) -> Option<crate::validator_stops::Backing> {
        None
    }

    /// The least stake of its own a validator needs.
    fn min_stake(&self) -> u64 {
        0
    }

    /// Asks the validator at `address` what a wallet would. None when it
    /// does not answer for this network.
    fn probe(&self, _address: &str) -> Option<Probe> {
        None
    }

    /// What miners report, in this hour's shares, about reaching each staked
    /// validator, by its account (see `orien_net::reach`).
    fn miners_report(&self, _epoch: u64) -> std::collections::HashMap<AccountId, MinersSay> {
        std::collections::HashMap::new()
    }

    fn public_observations(&self, _epoch: u64) -> Vec<orien_net::observation::Observation> { Vec::new() }

    fn proven_lock(&self, _from: &AccountId, _seq: u64) -> Result<Option<orien_net::client::ProvenLock>> {
        Ok(None)
    }
    /// As `proven_lock`, but also answers, with neither `made` nor `secret`,
    /// when a proof of the head epoch's state was read and shows neither
    /// (see `orien_net::client::Client::proven_lock_checked`).
    fn proven_lock_checked(&self, from: &AccountId, seq: u64) -> Result<Option<orien_net::client::ProvenLock>> {
        self.proven_lock(from, seq)
    }
    /// The secret the locked payment `from` made as order number `seq` was
    /// claimed with, as soon as validators holding a quorum of the stake
    /// say so (`proven_lock` shows it only from the next checkpoint on).
    /// Only one that opens `hash`. None while it isn't claimed.
    fn lock_claimed(&self, _from: &AccountId, _seq: u64, _hash: &[u8; 32]) -> Result<Option<[u8; 32]>> {
        Ok(None)
    }
    /// How long an Orien epoch lasts, as genesis sets it. None when unknown.
    fn epoch_seconds(&self) -> Option<u64> {
        None
    }
    /// Submits an open `Kind::Claim` on Orien using an ephemeral zero-balance
    /// signing key. Pays only the lock's recorded payee (`to`).
    fn claim_lock(&self, _from: &AccountId, _seq: u64, _to: &AccountId, _amount: u64, _secret: [u8; 32]) -> Result<()> {
        anyhow::bail!("claiming Orien locks is not supported here")
    }

    // What selling locked ORN needs (see locked.rs).

    /// The network's fee rule.
    fn fees(&self) -> orien_ledger::Fees {
        orien_ledger::Fees::default()
    }
    /// Which network this is: what its orders are signed for.
    fn network(&self) -> orien_crypto::Hash32 {
        orien_crypto::Hash32([0; 32])
    }
    /// Where the network's clock stands.
    fn clock(&self) -> Result<Clock> {
        anyhow::bail!("this network's clock can't be read here")
    }
    /// The ORN `seller` has locked for sale, as validators holding more than
    /// two thirds of the stake agree. An error while they don't, which says
    /// nothing about any sale.
    fn sales(&self, _seller: &AccountId) -> Result<orien_net::client::Selling> {
        anyhow::bail!("sales can't be read here")
    }
    /// Sees a signed order through until it is final. After an error it may
    /// be final or not: send the same one again.
    fn send_order(&self, _signed: &orien_ledger::SignedOrder) -> Result<()> {
        anyhow::bail!("orders can't be sent here")
    }
    /// The number of `account`'s next order: every order before it is final.
    fn next_order(&self, _account: &AccountId) -> Result<u64> {
        anyhow::bail!("accounts can't be read here")
    }
    /// `next_order`, only when validators holding more than two thirds of the
    /// stake say so: none of them is behind.
    fn next_order_agreed(&self, account: &AccountId) -> Result<u64> {
        self.next_order(account)
    }
    /// Whether the locked payment `from` made as order `seq` still waits to
    /// be claimed; None while the validators don't agree.
    fn lock_waiting(&self, _from: &AccountId, _seq: u64) -> Result<Option<bool>> {
        Ok(None)
    }
}

/// Where the network's clock stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    /// The epoch the checkpoints reach, proven.
    pub epoch: u64,
    /// The latest epoch it can be by the time, whatever the checkpoints say.
    pub latest: u64,
    /// How far into that epoch it is, in seconds.
    pub into: u64,
    /// How long an epoch lasts, in seconds.
    pub length: u64,
}

impl Clock {
    /// How many seconds until epoch `epoch` begins, by the clock; 0 when it
    /// has.
    pub fn until(&self, epoch: u64) -> u64 {
        epoch.saturating_sub(self.latest).saturating_mul(self.length).saturating_sub(self.into)
    }
}

/// What miners say, in one hour's shares, about reaching one validator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct MinersSay {
    pub shares: u64,
    pub observed_at: u64,
    /// Shares others mined that carry a report, and of those, how many say
    /// the miner could not reach it.
    pub reports: u64,
    pub against: u64,
    /// Accounts others mined with that count as miners (see
    /// `orien_net::reach::MINER_REPORTS`), and of those, how many could not
    /// reach it in most of their reports.
    pub miners: u64,
    pub miners_against: u64,
    /// Whether that is many enough to tell its operator about
    /// (`orien_net::reach::Tally::out_of_reach`). It costs it nothing.
    pub out_of_reach: bool,
}

/// How many reports there must be before they say anything.
const LEAST_REPORTS: u64 = 500;

/// What a validator said when asked the way a wallet asks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Probe {
    pub epoch: Option<u64>,
    /// The release it runs, if it is one that says.
    pub release: Option<String>,
}

/// Mining's rules for one epoch, for the explorer.
#[derive(Clone, Debug)]
pub struct WorkRules {
    /// The target the very first epoch was mined at.
    pub first_target: u64,
    /// "Blake3" or "RandomX".
    pub math: String,
    /// The next epoch starts a new math, at a target set for it.
    pub switches: bool,
    /// How many work shares the epoch aims for.
    pub wanted: u64,
}

/// One validator, as it answered (or did not).
#[derive(Clone, Debug, Default, Serialize)]
pub struct ValidatorStatus {
    pub endpoint: String,
    pub up: bool,
    pub name: String,
    /// Its place in this epoch's list of validators.
    pub seat: Option<u16>,
    pub epoch: u64,
    pub closing: bool,
    pub accounts: u64,
    pub certificates: u64,
    /// Signing keys it has used of its key tree, and how many it has.
    pub keys_used: u32,
    pub keys_total: u32,
}

/// The network as a whole.
#[derive(Clone, Debug, Default, Serialize)]
pub struct NetworkStatus {
    pub validators: Vec<ValidatorStatus>,
    pub epoch: u64,
    /// When the epoch under way began, in seconds since 1970.
    pub epoch_started: u64,
    pub epoch_seconds: u64,
    /// Mining's target now, and the one its math started at (launch for
    /// BLAKE3, the switch for RandomX): a lower target is harder.
    pub target: Option<u64>,
    pub first_target: u64,
    /// "Blake3" or "RandomX".
    pub math: String,
}

/// The live network, asked through its validators.
pub struct Network {
    client: Client,
    network: orien_crypto::Hash32,
    min_stake: u64,
    epoch_seconds: u64,
    first_target: u64,
    start_time: u64,
    cap: u64,
    fees: orien_ledger::Fees,
    /// The validators the genesis file names.
    launch_seats: Vec<orien_ledger::Member>,
    /// Worked out once per epoch: the snapshot only changes at a checkpoint.
    tokenomics: Mutex<Option<Tokenomics>>,
}

impl Network {
    pub fn open(genesis: &Path) -> Result<Network> {
        Self::open_keeping(genesis, None)
    }

    /// As `open`, keeping how far the checkpoints were followed in `head`,
    /// so a restart picks up there instead of checking every checkpoint
    /// since the genesis file again. While a fresh start is catching up,
    /// the validators it knows are those of an old epoch.
    pub fn open_keeping(genesis: &Path, head: Option<std::path::PathBuf>) -> Result<Network> {
        let genesis = orien_net::keys::load_genesis(genesis).context("cannot read the genesis file")?;
        let client = match head {
            Some(path) => Client::cached(&genesis, path, &[]),
            None => Client::new(&genesis),
        };
        Ok(Network {
            client,
            network: genesis.id(),
            min_stake: genesis.min_stake,
            epoch_seconds: genesis.epoch_seconds,
            first_target: genesis.first_target,
            start_time: genesis.start_time,
            cap: genesis.cap,
            fees: genesis.fee,
            launch_seats: orien_ledger::Committee::new(&genesis).members().to_vec(),
            tokenomics: Mutex::new(None),
        })
    }
}

impl Payments for Network {
    fn payment_fee(&self, amount: u64) -> u64 {
        self.fees.on(&orien_ledger::Kind::Payment, amount)
    }

    fn epoch(&self) -> Result<u64> {
        let epochs: Vec<u64> = self.client.info().into_iter().filter_map(|info| info.ok().map(|i| i.epoch)).collect();
        epochs.into_iter().max().context("no validator answers")
    }

    fn received(&self, to: &AccountId, from: u64) -> Result<Vec<Incoming>> {
        let mut found = Vec::new();
        let mut next = Some(from);
        // A few pages at most: a check looks back minutes, not months.
        for _ in 0..5 {
            let Some(at) = next else { break };
            let page = self.client.history(to, at, 1000).context("no validator keeps history")?;
            found.extend(
                page.entries
                    .iter()
                    .filter(|entry| entry.income == Income::Payment)
                    .filter_map(|entry| Some(Incoming { from: entry.counterparty?, amount: entry.amount, epoch: entry.epoch })),
            );
            next = page.next;
        }
        Ok(found)
    }

    fn credits(&self, to: &AccountId, from: u64) -> Result<Vec<Credit>> {
        let mut credits = self.income(to, from)?;
        credits.retain(|credit| !credit.staked);
        Ok(credits)
    }

    fn income(&self, to: &AccountId, from: u64) -> Result<Vec<Credit>> {
        let page = self.client.history(to, from, 1000).context("no validator keeps history")?;
        Ok(page
            .entries
            .iter()
            .filter(|entry| matches!(entry.income, Income::Payment | Income::Claim | Income::Mining | Income::Fees))
            .map(|entry| Credit {
                // The order behind it names it; anything without one, by
                // what and when.
                key: match entry.order {
                    Some((from, seq)) => format!("{}:{seq}", hex::encode(from.as_bytes())),
                    // Coins behind two validators can earn the same amount
                    // in one epoch: the validator tells them apart.
                    None if entry.income == Income::Fees => {
                        let behind = entry.counterparty.map(|v| hex::encode(v.as_bytes())).unwrap_or_default();
                        format!("Fees:{}:{behind}:{}", entry.epoch, entry.amount)
                    }
                    None => format!("{:?}:{}:{}", entry.income, entry.epoch, entry.amount),
                },
                amount: entry.amount,
                epoch: entry.epoch,
                mined: entry.income == Income::Mining,
                staked: entry.income == Income::Fees,
            })
            .collect())
    }

    fn spendable(&self, account: &AccountId) -> Result<u64> {
        let status = self.client.account(account, 0);
        if status.views.iter().all(Option::is_none) {
            anyhow::bail!("no validator answers");
        }
        let spendable = status.spendable.or(status.proven.as_ref().map(|a| a.balance)).unwrap_or(0);
        Ok(u64::try_from(spendable.max(0)).unwrap_or(u64::MAX))
    }

    fn free_balance(&self, account: &AccountId) -> Result<u64> {
        let spendable = self.client.account(account, 0).spendable;
        let spendable = spendable.ok_or_else(|| anyhow::anyhow!("the validators don't agree yet on what it holds"))?;
        Ok(u64::try_from(spendable.max(0)).unwrap_or(u64::MAX))
    }

    fn has_held(&self, account: &AccountId) -> Result<bool> {
        let status = self.client.account(account, 0);
        if status.views.iter().all(Option::is_none) {
            anyhow::bail!("no validator answers");
        }
        let held = status.views.iter().flatten().any(|view| view.balance > 0 || view.seq > 0);
        Ok(held || status.seq > 0 || status.proven.is_some())
    }

    fn proven_lock(&self, from: &AccountId, seq: u64) -> Result<Option<orien_net::client::ProvenLock>> {
        Ok(self.client.proven_lock(from, seq))
    }

    fn proven_lock_checked(&self, from: &AccountId, seq: u64) -> Result<Option<orien_net::client::ProvenLock>> {
        Ok(self.client.proven_lock_checked(from, seq))
    }

    fn lock_claimed(&self, from: &AccountId, seq: u64, hash: &[u8; 32]) -> Result<Option<[u8; 32]>> {
        Ok(self.client.locked(from, seq, hash).secret)
    }

    fn epoch_seconds(&self) -> Option<u64> {
        Some(self.epoch_seconds)
    }

    fn fees(&self) -> orien_ledger::Fees {
        self.fees
    }

    fn network(&self) -> orien_crypto::Hash32 {
        self.network
    }

    fn clock(&self) -> Result<Clock> {
        self.client.follow();
        let head = self.client.head();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let (passed, length) = (now.saturating_sub(head.time), self.epoch_seconds.max(1));
        Ok(Clock { epoch: head.epoch, latest: head.epoch + passed / length, into: passed % length, length })
    }

    fn sales(&self, seller: &AccountId) -> Result<orien_net::client::Selling> {
        self.client.sales(seller).map_err(|why| anyhow::anyhow!(why))
    }

    fn send_order(&self, signed: &orien_ledger::SignedOrder) -> Result<()> {
        self.client.pay(signed, std::time::Duration::from_secs(60)).map(|_| ()).map_err(|e| anyhow::anyhow!("{e}"))
    }

    fn next_order(&self, account: &AccountId) -> Result<u64> {
        let status = self.client.account(account, 0);
        if status.views.iter().all(Option::is_none) {
            anyhow::bail!("no validator answers");
        }
        Ok(status.seq)
    }

    fn next_order_agreed(&self, account: &AccountId) -> Result<u64> {
        let status = self.client.account(account, 0);
        // Given only when a quorum is at that order.
        if status.spendable.is_none() {
            anyhow::bail!("validators do not agree yet on an account's next order");
        }
        Ok(status.seq)
    }

    fn lock_waiting(&self, from: &AccountId, seq: u64) -> Result<Option<bool>> {
        let now = self.client.locked(from, seq, &[0; 32]);
        if now.answered == 0 {
            anyhow::bail!("no validator answers");
        }
        Ok(if now.secret.is_some() {
            Some(false)
        } else if now.agreed {
            Some(now.waiting.is_some())
        } else {
            None
        })
    }

    fn claim_lock(&self, from: &AccountId, seq: u64, to: &AccountId, amount: u64, secret: [u8; 32]) -> Result<()> {
        let mut seed = [0u8; 32];
        getrandom::fill(&mut seed).map_err(|e| anyhow::anyhow!("randomness failed: {e}"))?;
        let key0 = orien_crypto::ots::SecretKey::from_seed(seed);
        let mut next_seed = [0u8; 32];
        getrandom::fill(&mut next_seed).map_err(|e| anyhow::anyhow!("randomness failed: {e}"))?;
        let next_key = orien_crypto::ots::SecretKey::from_seed(next_seed).commitment();
        let spare = orien_crypto::Hash32([0u8; 32]);
        let claimer = orien_ledger::address(&key0.commitment(), &spare);
        let kind = orien_ledger::Kind::Claim { from: *from, seq, secret };
        let order = orien_ledger::Order {
            kind: kind.clone(),
            from: claimer,
            seq: 0,
            to: *to,
            amount,
            max_fee: self.fees.on(&kind, amount),
            next_key,
            spare,
        };
        let network = *self.client.committee().network();
        let digest = order.digest(&network);
        let signed = orien_ledger::SignedOrder { signature: orien_ledger::Signature::Key(key0.sign(digest.as_bytes())), order };
        self.client.pay(&signed, std::time::Duration::from_secs(60)).map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(())
    }

    fn operators(&self) -> Option<orien_net::client::Operators> {
        self.client.follow();
        self.client.operators()
    }

    fn commission_set(&self, operator: &AccountId) -> Option<bool> {
        self.client.commission_set(operator)
    }

    fn fresh_commission(&self, operator: &AccountId) -> Option<u32> {
        self.client.fresh_commission(operator)
    }

    fn epoch_orders(&self) -> Vec<orien_ledger::Order> {
        self.client.epoch_orders().unwrap_or_default()
    }

    fn behind(&self, account: &AccountId, operator: &AccountId) -> u64 {
        self.client.proven_delegations(account).map_or(0, |record| record.behind(operator))
    }

    fn members(&self) -> Vec<orien_ledger::Member> {
        self.client.follow();
        self.client.committee().members().to_vec()
    }

    fn rooms(&self, operators: &[orien_ledger::Operator]) -> Vec<u64> {
        self.client.rooms(operators)
    }

    fn followed_epoch(&self) -> Option<u64> {
        Some(self.client.epoch())
    }

    fn backing(&self, known: Option<u64>) -> Option<crate::validator_stops::Backing> {
        self.client.follow();
        let (committee, head) = (self.client.committee(), self.client.head());
        // Both of one epoch, or read again at the next look.
        if known == Some(head.epoch) || committee.epoch() != head.epoch {
            return None;
        }
        let (root, members) = (head.state?, committee.members().to_vec());
        // People are told what this says about their coins, so no validator
        // is taken at its word: the state must be the checkpoint's.
        self.client.endpoints().iter().find_map(|endpoint| {
            let state = orien_ledger::State::from_snapshot(&snapshot(endpoint, head.epoch)?, self.fees).ok()?;
            (state.root() == root).then(|| crate::validator_stops::Backing::of(&state, head.epoch, members.clone()))
        })
    }

    fn min_stake(&self) -> u64 {
        self.min_stake
    }

    fn public_observations(&self, epoch: u64) -> Vec<orien_net::observation::Observation> {
        crate::validator_health::snapshots(&self.network.to_string(), epoch)
    }

    fn miners_report(&self, epoch: u64) -> std::collections::HashMap<AccountId, MinersSay> {
        use orien_net::wire::Request;
        use std::time::{Duration, Instant};
        let committee = self.client.committee();
        if committee.epoch() != epoch {
            return Default::default();
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        let observed_at = crate::validator_health::now();
        let Some(tally) = committee.members().iter().find_map(|member| {
            crate::validator_health::tally(epoch, |after| {
                let wait = deadline.checked_duration_since(Instant::now())?.min(Duration::from_secs(3));
                let request = Request::Shares { epoch, after, max: 20_000 };
                orien_net::client::rpc(&member.address, &request, wait).ok()
            })
        }) else {
            // Unknown is safer than displaying an old or partial sample as healthy.
            return Default::default();
        };
        committee.members().iter().enumerate().filter_map(|(place, member)| {
            let account = member.account?;
            let (shares, reports, against) = tally.of(place as u16, &account);
            let (miners, miners_against) = tally.miners(place as u16, &account);
            let out_of_reach = tally.out_of_reach(place as u16, &account, LEAST_REPORTS);
            Some((account, MinersSay { shares, reports, against, miners, miners_against, observed_at, out_of_reach }))
        }).collect()
    }

    fn probe(&self, address: &str) -> Option<Probe> {
        use orien_net::wire::{Request, Response};
        let wait = std::time::Duration::from_secs(5);
        // Asked as a wallet asks. Validators running 1.11.4 or later turn it
        // away where they turn wallets away, though this server's address
        // is a validator's.
        let epoch = orien_net::observation::wallet_epoch(address, &self.network, wait)?;
        // A validator from before this request existed hangs up instead.
        let release = match orien_net::client::rpc(address, &Request::Release, wait) {
            Ok(Response::Release(release)) => Some(release),
            _ => None,
        };
        Some(Probe { epoch: Some(epoch), release })
    }

    fn tokenomics(&self) -> Result<Tokenomics> {
        let epoch = self.epoch()?;
        if let Some(known) = self.tokenomics.lock().unwrap().as_ref().filter(|t| t.epoch == epoch) {
            return Ok(known.clone());
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        // Any validator will do; the first that hands over the whole snapshot.
        for endpoint in self.client.endpoints() {
            let Some(bytes) = snapshot(&endpoint, epoch) else { continue };
            let Ok(state) = orien_ledger::State::from_snapshot(&bytes, self.fees) else { continue };
            let found = crate::tokenomics::of(&state, epoch, self.start_time, self.cap, now);
            *self.tokenomics.lock().unwrap() = Some(found.clone());
            return Ok(found);
        }
        anyhow::bail!("no validator handed over the state for epoch {epoch}")
    }

    fn checkpoints_each(&self, from: u64, max: u32) -> Vec<Option<Vec<orien_ledger::close::Decided>>> {
        use orien_net::wire::{Request, Response};
        let request = Request::Checkpoints { from, max };
        std::thread::scope(|scope| {
            let asks: Vec<_> = (0..self.client.validators())
                .map(|index| {
                    let request = &request;
                    scope.spawn(move || match self.client.call(index, request) {
                        Ok(Response::Checkpoints(found)) => Some(found),
                        _ => None,
                    })
                })
                .collect();
            asks.into_iter().map(|ask| ask.join().ok().flatten()).collect()
        })
    }

    fn launch_seats(&self) -> Vec<orien_ledger::Member> {
        self.launch_seats.clone()
    }

    fn earnings(&self, account: &AccountId, from: u64) -> Option<orien_net::history::HistoryPage> {
        self.client.history(account, from, 1000)
    }

    fn work_rules(&self, epoch: u64) -> Option<WorkRules> {
        let rules = self.client.committee().work();
        let math = rules.math(epoch);
        Some(WorkRules {
            first_target: if rules.randomx_from == 0 { rules.randomx_target } else { self.first_target },
            math: format!("{math:?}"),
            switches: rules.math(epoch + 1) != math,
            wanted: rules.wanted(epoch),
        })
    }

    fn lookup(&self, id: &AccountId) -> Result<crate::explorer::Looked> {
        let status = self.client.account(id, 0);
        if status.views.iter().all(Option::is_none) {
            anyhow::bail!("no validator answers");
        }
        let proven = status.proven.as_ref();
        let balance = status.spendable.or(proven.map(|account| account.balance)).unwrap_or(0);
        // Coins behind validators others run are staked too, and those
        // released from behind them are on their way back.
        let record = self.client.proven_delegations(id).unwrap_or_default();
        let sum = |amounts: &mut dyn Iterator<Item = u64>| amounts.fold(0u64, u64::saturating_add);
        let staked = proven.map_or(0, |account| account.staked)
            .saturating_add(sum(&mut record.behind.iter().map(|(_, amount)| *amount)));
        let returning = proven
            .map_or(0, |account| account.unstaking + account.releases.iter().map(|(_, amount)| amount).sum::<u64>())
            .saturating_add(sum(&mut record.leaving.iter().map(|(_, amount)| *amount)))
            .saturating_add(sum(&mut record.releases.iter().map(|(_, _, amount)| *amount)));
        // Everything, oldest first, a page at a time: an hour's activity
        // fits in a page for all but the busiest addresses.
        let mut entries = Vec::new();
        let mut next = Some(0);
        let mut since = 0;
        for _ in 0..10 {
            let Some(at) = next else { break };
            let Some(page) = self.client.activity(id, at, 1000).or_else(|| self.client.history(id, at, 1000)) else {
                break;
            };
            since = page.since;
            entries.extend(page.entries);
            next = page.next;
        }
        Ok(crate::explorer::Looked { balance, staked, returning, payments_made: status.seq, entries, since })
    }

    fn status(&self) -> Result<NetworkStatus> {
        let endpoints = self.client.endpoints();
        let infos = self.client.info();
        let epoch = infos.iter().flatten().map(|info| info.epoch).max().unwrap_or(0);
        let epoch_started =
            infos.iter().flatten().filter(|info| info.epoch == epoch).map(|info| info.epoch_started).max().unwrap_or(0);
        let validators: Vec<ValidatorStatus> = infos
            .into_iter()
            .enumerate()
            .map(|(index, info)| {
                let endpoint = endpoints.get(index).cloned().unwrap_or_default();
                match info {
                    Ok(info) => ValidatorStatus {
                        endpoint,
                        up: true,
                        name: info.name,
                        seat: info.validator,
                        epoch: info.epoch,
                        closing: info.closing,
                        accounts: info.accounts,
                        certificates: info.certificates,
                        keys_used: info.keys_used,
                        keys_total: info.keys_total,
                    },
                    Err(_) => ValidatorStatus { endpoint, ..ValidatorStatus::default() },
                }
            })
            .collect();
        if validators.iter().all(|v| !v.up) {
            anyhow::bail!("no validator answers");
        }
        let work = self.client.work();
        let rules = self.client.committee().work();
        let math = rules.math(epoch);
        let first_target = if math == orien_ledger::work::Math::RandomX { rules.randomx_target } else { self.first_target };
        Ok(NetworkStatus {
            validators,
            epoch,
            epoch_started,
            epoch_seconds: self.epoch_seconds,
            target: work.map(|(_, _, target)| target),
            first_target,
            math: format!("{math:?}"),
        })
    }
}

/// The state at the start of `epoch`, as one validator keeps it.
fn snapshot(endpoint: &str, epoch: u64) -> Option<Vec<u8>> {
    use orien_net::wire::{Request, Response};
    let mut bytes = Vec::new();
    loop {
        let request = Request::Snapshot { epoch, offset: bytes.len() as u64, max: 4 << 20 };
        let Ok(Response::Snapshot(Some((piece, total)))) = orien_net::client::rpc(endpoint, &request, std::time::Duration::from_secs(20))
        else {
            return None;
        };
        if piece.is_empty() && (bytes.len() as u64) < total {
            return None;
        }
        bytes.extend_from_slice(&piece);
        if bytes.len() as u64 >= total {
            return Some(bytes);
        }
    }
}

/// For tests: payments added by hand.
#[derive(Default)]
pub struct Fake {
    pub epoch: Mutex<u64>,
    pub payments: Mutex<Vec<(AccountId, Incoming)>>,
    /// Accounts that hold ORN.
    pub held: Mutex<Vec<AccountId>>,
    /// Mining rewards: to whom, how much, in which epoch.
    pub mined: Mutex<Vec<(AccountId, u64, u64)>>,
    /// Staking rewards, likewise.
    pub earned: Mutex<Vec<(AccountId, u64, u64)>>,
    /// What accounts can spend; any other has plenty.
    pub spendable: Mutex<Vec<(AccountId, u64)>>,
    /// Settled payments by their order: (to, from, seq, amount).
    pub orders: Mutex<Vec<(AccountId, AccountId, u64, u64)>>,
    /// Proven ORN locks for tests: (from, seq, escrow).
    pub locks: Mutex<Vec<(AccountId, u64, orien_ledger::Escrow)>>,
    /// Claimed ORN locks recorded by `claim_lock`: (from, seq, to, amount, secret).
    pub claimed_locks: Mutex<Vec<(AccountId, u64, AccountId, u64, [u8; 32])>>,
    /// The validators people can stake behind, and the epoch that opens.
    pub operators: Mutex<Option<orien_net::client::Operators>>,
    /// Operators that have never set a commission; any other has.
    pub unpriced: Mutex<Vec<AccountId>>,
    /// This epoch's validators.
    pub members: Mutex<Vec<orien_ledger::Member>>,
    /// Who has coins behind whom, when set.
    pub backing: Mutex<Option<crate::validator_stops::Backing>>,
    /// How far the checkpoints have been followed, when set.
    pub followed: Mutex<Option<u64>>,
    /// The validators that answer, by address, with the release each runs.
    pub answering: Mutex<Vec<(String, Option<String>)>>,
    /// While set, no lock can be read from Orien.
    pub locks_unreadable: Mutex<bool>,
    /// While set, locks are proven only by their certificate: no proof of
    /// the state was read, so a missing secret proves nothing.
    pub locks_unproven: Mutex<bool>,
    /// While set, `claim_lock` fails and claims nothing.
    pub orn_claims_fail: Mutex<bool>,
    /// While set, `claim_lock` claims but its answer is lost.
    pub orn_claim_answers_lost: Mutex<bool>,
    /// Payments in the network's history: to whom, from whom, their order
    /// number, amount and epoch. None: no history can be read.
    pub history: Mutex<Option<Vec<(AccountId, AccountId, u64, u64, u64)>>>,
    /// While set, Orien's epoch can't be read.
    pub epoch_unreadable: Mutex<bool>,
    /// The network's own ledger, for selling locked ORN by its real rules:
    /// orders sent are checked and applied to it.
    pub ledger: Mutex<Option<orien_ledger::State>>,
    /// While set, orders sent never arrive.
    pub orders_fail: Mutex<bool>,
    /// Nobody says what is for sale.
    pub sales_unreadable: Mutex<bool>,
    /// While set, orders sent become final but their answer is lost.
    pub order_answers_lost: Mutex<bool>,
    /// Every order sent, in order, whether or not it arrived.
    pub sent_orders: Mutex<Vec<orien_ledger::SignedOrder>>,
    /// While set, no balance can be read.
    pub balances_unreadable: Mutex<bool>,
    /// What miners say about reaching each validator.
    pub miners_say: Mutex<std::collections::HashMap<AccountId, MinersSay>>,
    /// How long each question about sales, and each order, takes.
    pub latency: Mutex<std::time::Duration>,
    /// How often sales, and the clock, were read.
    pub sales_read: std::sync::atomic::AtomicUsize,
    pub clock_read: std::sync::atomic::AtomicUsize,
}

/// Fresh randomness, for tests.
fn rand_seed() -> [u8; 32] {
    crate::store::random().expect("randomness")
}

impl Fake {
    /// Takes as long as a question to the network does.
    pub fn travel(&self) {
        let latency = *self.latency.lock().unwrap();
        if !latency.is_zero() {
            std::thread::sleep(latency);
        }
    }

    /// Closes `epochs` epochs of the ledger, as checkpoints do.
    pub fn pass_epochs(&self, epochs: u64) {
        for _ in 0..epochs {
            let mut epoch = self.epoch.lock().unwrap();
            if let Some(ledger) = self.ledger.lock().unwrap().as_mut() {
                ledger.refund_expired(*epoch);
                ledger.set_epoch(*epoch + 1);
            }
            *epoch += 1;
        }
    }

    /// Checks `order`, signed by `signed`, as a validator does, and applies
    /// it.
    fn settle(&self, signed: &orien_ledger::SignedOrder) -> Result<()> {
        let mut ledger = self.ledger.lock().unwrap();
        let ledger = ledger.as_mut().ok_or_else(|| anyhow::anyhow!("no ledger"))?;
        let digest = signed.order.digest(&self.network());
        let by = signed.signed_by(&self.network()).ok_or_else(|| anyhow::anyhow!("a bad signature"))?;
        if ledger.seq(&signed.order.from) > signed.order.seq {
            return match ledger.lock(&signed.order.from, signed.order.seq) {
                Some(voted) if *voted != digest => Err(anyhow::anyhow!("another order has that number")),
                _ => Ok(()),
            };
        }
        ledger.check_order(&signed.order, digest, &by).map_err(|e| anyhow::anyhow!("{e}"))?;
        ledger.apply(&signed.order).map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(())
    }
}

impl Payments for Fake {
    fn epoch(&self) -> Result<u64> {
        if *self.epoch_unreadable.lock().unwrap() {
            anyhow::bail!("no validator answers");
        }
        Ok(*self.epoch.lock().unwrap())
    }

    fn received(&self, to: &AccountId, from: u64) -> Result<Vec<Incoming>> {
        let payments = self.payments.lock().unwrap();
        Ok(payments.iter().filter(|(t, p)| t == to && p.epoch >= from).map(|(_, p)| p.clone()).collect())
    }

    fn credits(&self, to: &AccountId, from: u64) -> Result<Vec<Credit>> {
        let mut credits: Vec<Credit> = self
            .received(to, from)?
            .into_iter()
            .enumerate()
            .map(|(i, p)| Credit { key: format!("paid:{}:{i}", p.epoch), amount: p.amount, epoch: p.epoch, mined: false, staked: false })
            .collect();
        let mined = self.mined.lock().unwrap();
        credits.extend(mined.iter().enumerate().filter(|(_, (t, _, epoch))| t == to && *epoch >= from).map(|(i, (_, amount, epoch))| Credit {
            key: format!("mined:{epoch}:{i}"),
            amount: *amount,
            epoch: *epoch,
            mined: true,
            staked: false,
        }));
        // Payments named by their order, as the network names them.
        credits.extend(self.orders.lock().unwrap().iter().filter(|(t, ..)| t == to).map(|(_, from, seq, amount)| Credit {
            key: format!("{}:{seq}", hex::encode(from.as_bytes())),
            amount: *amount,
            epoch: 0,
            mined: false,
            staked: false,
        }));
        Ok(credits)
    }

    fn income(&self, to: &AccountId, from: u64) -> Result<Vec<Credit>> {
        let mut income = self.credits(to, from)?;
        let earned = self.earned.lock().unwrap();
        income.extend(earned.iter().enumerate().filter(|(_, (t, _, epoch))| t == to && *epoch >= from).map(|(i, (_, amount, epoch))| Credit {
            key: format!("earned:{epoch}:{i}"),
            amount: *amount,
            epoch: *epoch,
            mined: false,
            staked: true,
        }));
        Ok(income)
    }

    fn earnings(&self, account: &AccountId, from: u64) -> Option<orien_net::history::HistoryPage> {
        let history = self.history.lock().unwrap().clone()?;
        let entries = history.into_iter().filter(|(to, .., epoch)| to == account && *epoch >= from);
        let entries = entries.map(|(_, sender, seq, amount, epoch)| orien_net::history::Received {
            epoch,
            time: None,
            income: orien_ledger::Income::Payment,
            amount,
            counterparty: Some(sender),
            order: Some((sender, seq)),
        });
        Some(orien_net::history::HistoryPage { epoch: *self.epoch.lock().unwrap(), entries: entries.collect(), ..Default::default() })
    }

    fn operators(&self) -> Option<orien_net::client::Operators> {
        self.operators.lock().unwrap().clone()
    }

    fn commission_set(&self, operator: &AccountId) -> Option<bool> {
        Some(!self.unpriced.lock().unwrap().contains(operator))
    }

    fn miners_report(&self, _epoch: u64) -> std::collections::HashMap<AccountId, MinersSay> {
        self.miners_say.lock().unwrap().clone()
    }

    fn members(&self) -> Vec<orien_ledger::Member> {
        self.members.lock().unwrap().clone()
    }

    fn followed_epoch(&self) -> Option<u64> {
        *self.followed.lock().unwrap()
    }

    fn backing(&self, known: Option<u64>) -> Option<crate::validator_stops::Backing> {
        self.backing.lock().unwrap().clone().filter(|backing| known != Some(backing.epoch))
    }

    fn min_stake(&self) -> u64 {
        10_000_000_000_000
    }

    fn probe(&self, address: &str) -> Option<Probe> {
        let answering = self.answering.lock().unwrap();
        answering.iter().find(|(at, _)| at == address).map(|(_, release)| Probe { epoch: None, release: release.clone() })
    }

    fn has_held(&self, account: &AccountId) -> Result<bool> {
        Ok(self.held.lock().unwrap().contains(account))
    }

    fn spendable(&self, account: &AccountId) -> Result<u64> {
        if *self.balances_unreadable.lock().unwrap() {
            anyhow::bail!("no validator answers");
        }
        Ok(self.spendable.lock().unwrap().iter().find(|(a, _)| a == account).map_or(u64::MAX, |(_, n)| *n))
    }

    fn tokenomics(&self) -> Result<Tokenomics> {
        anyhow::bail!("no snapshot in tests")
    }

    fn status(&self) -> Result<NetworkStatus> {
        Ok(NetworkStatus { epoch: *self.epoch.lock().unwrap(), epoch_seconds: 3600, first_target: 1, ..NetworkStatus::default() })
    }

    fn epoch_seconds(&self) -> Option<u64> {
        Some(3600)
    }

    fn clock(&self) -> Result<Clock> {
        self.clock_read.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.travel();
        let epoch = self.epoch()?;
        Ok(Clock { epoch, latest: epoch, into: 0, length: 3600 })
    }

    fn sales(&self, seller: &AccountId) -> Result<orien_net::client::Selling> {
        self.sales_read.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.travel();
        if *self.sales_unreadable.lock().unwrap() {
            anyhow::bail!("validators do not agree yet");
        }
        let epoch = self.epoch()?;
        let ledger = self.ledger.lock().unwrap();
        let ledger = ledger.as_ref().ok_or_else(|| anyhow::anyhow!("no ledger"))?;
        Ok(orien_net::client::Selling { epoch, from: ledger.sales_from(), sales: ledger.sales_of(seller) })
    }

    fn send_order(&self, signed: &orien_ledger::SignedOrder) -> Result<()> {
        self.travel();
        self.sent_orders.lock().unwrap().push(signed.clone());
        if *self.orders_fail.lock().unwrap() {
            anyhow::bail!("no validator answers");
        }
        self.settle(signed)?;
        if *self.order_answers_lost.lock().unwrap() {
            anyhow::bail!("the answer was lost");
        }
        Ok(())
    }

    fn next_order(&self, account: &AccountId) -> Result<u64> {
        let ledger = self.ledger.lock().unwrap();
        Ok(ledger.as_ref().ok_or_else(|| anyhow::anyhow!("no ledger"))?.seq(account))
    }

    fn lock_waiting(&self, from: &AccountId, seq: u64) -> Result<Option<bool>> {
        self.travel();
        let ledger = self.ledger.lock().unwrap();
        Ok(ledger.as_ref().map(|ledger| ledger.escrow(from, seq).is_some()))
    }

    fn proven_lock(&self, from: &AccountId, seq: u64) -> Result<Option<orien_net::client::ProvenLock>> {
        if *self.locks_unreadable.lock().unwrap() {
            anyhow::bail!("no validator answers");
        }
        let epoch = *self.epoch.lock().unwrap();
        let claimed = self
            .claimed_locks
            .lock()
            .unwrap()
            .iter()
            .find(|(f, s, ..)| f == from && *s == seq)
            .map(|(_, _, _, _, secret)| *secret);
        let made = self
            .locks
            .lock()
            .unwrap()
            .iter()
            .find(|(f, s, _)| f == from && *s == seq)
            .map(|(_, _, e)| e.clone());
        if made.is_none() && claimed.is_none() {
            return Ok(None);
        }
        let checked = !*self.locks_unproven.lock().unwrap();
        Ok(Some(orien_net::client::ProvenLock { epoch, made, secret: claimed, checked }))
    }

    fn lock_claimed(&self, from: &AccountId, seq: u64, hash: &[u8; 32]) -> Result<Option<[u8; 32]>> {
        if let Some(secret) = self.ledger.lock().unwrap().as_ref().and_then(|ledger| ledger.revealed(from, seq)) {
            return Ok(Some(secret).filter(|s| orien_ledger::types::lock_hash(s) == *hash));
        }
        let claimed = self.claimed_locks.lock().unwrap();
        Ok(claimed.iter().find(|(f, s, ..)| f == from && *s == seq).map(|c| c.4).filter(|s| orien_ledger::types::lock_hash(s) == *hash))
    }

    fn claim_lock(&self, from: &AccountId, seq: u64, to: &AccountId, amount: u64, secret: [u8; 32]) -> Result<()> {
        if *self.orn_claims_fail.lock().unwrap() {
            anyhow::bail!("no validator answers");
        }
        if let Some(ledger) = self.ledger.lock().unwrap().as_mut() {
            // As an order from an account that holds nothing.
            let (key, next) = (orien_crypto::ots::SecretKey::from_seed(rand_seed()), orien_crypto::Hash32(rand_seed()));
            let spare = orien_crypto::Hash32([0; 32]);
            let kind = orien_ledger::Kind::Claim { from: *from, seq, secret };
            let claimer = orien_ledger::address(&key.commitment(), &spare);
            let order = orien_ledger::Order { max_fee: self.fees().on(&kind, amount), kind, from: claimer, seq: 0, to: *to, amount, next_key: next, spare };
            let digest = order.digest(&self.network());
            let by = orien_ledger::SignedBy::Key(key.commitment());
            ledger.check_order(&order, digest, &by).map_err(|e| anyhow::anyhow!("{e}"))?;
            ledger.apply(&order).map_err(|e| anyhow::anyhow!("{e}"))?;
            return Ok(());
        }
        let escrow = self
            .locks
            .lock()
            .unwrap()
            .iter()
            .find(|(f, s, _)| f == from && *s == seq)
            .map(|(_, _, e)| e.clone())
            .ok_or_else(|| anyhow::anyhow!("no such ORN lock"))?;
        if escrow.to != *to || escrow.amount != amount {
            anyhow::bail!("lock terms do not match");
        }
        if orien_ledger::types::lock_hash(&secret) != escrow.hash {
            anyhow::bail!("wrong secret");
        }
        self.claimed_locks.lock().unwrap().push((*from, seq, *to, amount, secret));
        if *self.orn_claim_answers_lost.lock().unwrap() {
            anyhow::bail!("the answer was lost");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asks the live network: `cargo test -p orien-market has_held_live -- --ignored`.
    #[test]
    #[ignore]
    fn has_held_live() {
        let genesis = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/public/network/genesis.json");
        let network = Network::open(&genesis).unwrap();
        let market: AccountId = "74fa1ab82c45ebeed539b03146243ddfc6f0ccb5163f45ea87d21692ba774b7a".parse().unwrap();
        assert!(network.has_held(&market).unwrap(), "the marketplace's wallet has been paid");
        let nobody: AccountId = "1234".repeat(16).parse().unwrap();
        assert!(!network.has_held(&nobody).unwrap(), "a made-up address never held anything");
        let t = network.tokenomics().unwrap();
        println!("{}", serde_json::to_string_pretty(&t).unwrap());
        assert!(t.released > 0 && t.holding > 0);
    }
}
