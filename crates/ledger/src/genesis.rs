use crate::types::{AccountId, COIN, Certificate, Confirmation, Kind, SALE_SECRETS, Receipt, Vote, confirmation_item};
use crate::versions::ReleaseKey;
use borsh::{BorshDeserialize, BorshSerialize};
use orien_crypto::{Hash32, Tag, hash, keytree, merkle};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ValidatorInfo {
    pub name: String,
    /// Root of the validator's key tree: its public key.
    pub root: Hash32,
    pub height: u8,
    pub stake: u64,
    /// Where to reach it. Not part of the network's identity, so validators
    /// can move without changing the network.
    pub address: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Allocation {
    pub account: AccountId,
    pub amount: u64,
}

/// Everything that defines a network: who validates, who starts with what,
/// and the settings every validator must share.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Genesis {
    pub network: String,
    pub validators: Vec<ValidatorInfo>,
    pub allocations: Vec<Allocation>,
    /// Seconds from one checkpoint to the next.
    #[serde(default = "an_hour")]
    pub epoch_seconds: u64,
    /// An epoch ends early once it holds this many payments, so that no
    /// checkpoint has too much to reconcile.
    #[serde(default = "fifty_thousand")]
    pub epoch_payments: u64,
    /// When the network starts, in seconds since 1970. The first checkpoint
    /// is due one epoch after it.
    #[serde(default)]
    pub start_time: u64,
    /// The least a stake order may lock for a validator to be chosen. The
    /// validators of the genesis file are exempt: they are the launch seats.
    #[serde(default = "ten_thousand")]
    pub min_stake: u64,
    /// The most validators any epoch may have. The largest stakes win.
    #[serde(default = "thirty_three")]
    pub max_validators: u16,
    /// How many epochs unstaked coins stay locked before they can be spent,
    /// so that a validator that cheats cannot take its stake and run before
    /// the evidence against it is acted on.
    #[serde(default = "a_week_of_epochs")]
    pub unstake_epochs: u64,
    /// What orders pay, taken from the sender's spendable coins when an
    /// order is applied, and shared out to the validators at the
    /// checkpoint.
    #[serde(default)]
    pub fee: Fees,
    /// The most coins that will ever be released, in units.
    #[serde(default = "the_cap")]
    pub cap: u64,
    /// How many work shares an epoch should hold. The work target moves at
    /// each checkpoint to keep near it.
    #[serde(default = "a_thousand")]
    pub shares_per_epoch: u64,
    /// The work target of the first epoch: a share counts if its hash,
    /// read as a number, is below it.
    #[serde(default = "a_first_target")]
    pub first_target: u64,
    /// A Bitcoin block announced in advance. Its hash is part of the
    /// network's identity, and the identity is the seed the first epoch's
    /// work is done against, so nobody can mine before that block exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitcoin: Option<BitcoinBlock>,
    /// The first epoch whose shares RandomX judges, rather than BLAKE3, and
    /// that epoch's target. None for a network that keeps BLAKE3; the live
    /// network, made before RandomX, has its own in `work`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub randomx: Option<RandomXFrom>,
    /// From an epoch on, the launch seats are reached at new addresses (in
    /// genesis order), names rather than fixed numbers, so a seat can move
    /// to another server with a change of name records. None for a network
    /// whose seats keep the addresses above; the live network, made before
    /// this, has its own in `work`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seat_addresses: Option<SeatAddresses>,
    /// The first epoch in which coins may be staked behind someone else's
    /// validator (see `delegation`): from it on, stake earns a share of the
    /// coins released, and a validator caught cheating loses a share of
    /// what is behind it rather than all of its operator's stake. None for
    /// a network that never opens it; the live network, made before
    /// delegation, has its own in `work`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delegation_from: Option<u64>,
    /// The first epoch whose checkpoint keeps the network going when
    /// validators go down (see `attendance`): no staked validator votes with
    /// more than an eighth, one that stops signing leaves the vote, and the
    /// launch seats wait for steady validators before they leave. None for
    /// a network that never does; the live network, made before this, has
    /// its own in `work`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resilience_from: Option<u64>,
    /// The first epoch whose statements name the release their validator
    /// runs, and from which a validator on a release older than an
    /// announced upgrade needs leaves the vote before the upgrade begins
    /// (see `versions`). None for a network that never does; the live
    /// network, made before this, has its own in `work`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub versions_from: Option<u64>,
    /// The first epoch whose checkpoint gives stake 25% of the coins it
    /// releases rather than 7% (see `delegation::RAISED_STAKERS_SHARE`).
    /// None for a network that never does; the live network, made before
    /// this, has its own in `work`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stakers_25_from: Option<u64>,
    /// The first epoch in which coins may be locked for sale (`Kind::Sell`).
    /// None for a network that never opens it; the live network, made before
    /// this, has its own in `work`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sales_from: Option<u64>,
    /// The key that signs notices of upgrades on this network. None for a
    /// network that takes none; the live network's is the Orien release
    /// key, in `work`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_key: Option<ReleaseKey>,
}

/// When the launch seats move to new addresses, and those addresses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatAddresses {
    pub from: u64,
    pub addresses: Vec<String>,
}

/// When a network moves its mining to RandomX, and the target it starts at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RandomXFrom {
    pub epoch: u64,
    pub target: u64,
}

/// A Bitcoin block, its hash written as block explorers show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BitcoinBlock {
    pub height: u64,
    pub hash: Hash32,
}

fn the_cap() -> u64 {
    crate::release::CAP
}

fn a_thousand() -> u64 {
    1_000
}

/// About one share in 16 million hashes: a few seconds of one computer's
/// work.
fn a_first_target() -> u64 {
    u64::MAX >> 24
}

/// The rules for releasing coins and paying them for work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Work {
    /// When the network starts, in seconds since 1970.
    pub start_time: u64,
    pub cap: u64,
    pub shares_per_epoch: u64,
    /// This epoch's target.
    pub target: u64,
    /// The first epoch RandomX judges (never, as u64::MAX), and the target
    /// it starts at.
    pub randomx_from: u64,
    pub randomx_target: u64,
    /// The first epoch that aims for `more_shares` shares instead of
    /// `shares_per_epoch` (never, as u64::MAX).
    pub more_shares_from: u64,
    pub more_shares: u64,
    /// The first epoch that aims for `most_shares` shares instead
    /// (never, as u64::MAX).
    pub most_shares_from: u64,
    pub most_shares: u64,
}

impl Work {
    /// The math that judges `epoch`'s shares.
    pub fn math(&self, epoch: u64) -> crate::work::Math {
        if epoch >= self.randomx_from { crate::work::Math::RandomX } else { crate::work::Math::Blake3 }
    }

    /// How many shares `epoch` aims for.
    pub fn wanted(&self, epoch: u64) -> u64 {
        if epoch >= self.most_shares_from {
            self.most_shares
        } else if epoch >= self.more_shares_from {
            self.more_shares
        } else {
            self.shares_per_epoch
        }
        .max(1)
    }
}

/// The fee rule: a share of each payment, never less than `min` and never
/// more than `max`, for payments, locked payments and the parts of a sale.
/// Every other order pays `min` (the first withdrawal of a sale pays nothing:
/// see `State`). A share of the
/// amount keeps the fee about the same in real money however the coin's
/// value moves; the minimum stops floods of tiny payments, and the maximum
/// keeps a large payment from paying far more than the work it costs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fees {
    pub min: u64,
    pub max: u64,
    /// Millionths of the amount: 1,000 is 0.1%.
    pub rate: u32,
}

impl Fees {
    /// No fee at all, for tests.
    pub const NONE: Fees = Fees { min: 0, max: 0, rate: 0 };

    /// The fee for an order of this kind and amount.
    pub fn on(&self, kind: &Kind, amount: u64) -> u64 {
        match kind {
            Kind::Payment | Kind::Lock { .. } | Kind::Part { .. } => {
                let share = (amount as u128 * self.rate as u128 / 1_000_000) as u64;
                share.clamp(self.min, self.max.max(self.min))
            }
            _ => self.min,
        }
    }

    /// What a sale of `listed` coins locks on top of them, so that it can pay
    /// the fee of every part it may be sold in, and of giving back the rest.
    pub fn reserve(&self, listed: u64) -> u64 {
        let shares = (listed as u128 * self.rate as u128 / 1_000_000) as u64;
        shares.saturating_add(self.min.saturating_mul(SALE_SECRETS as u64 + 1))
    }
}

/// Counted in the smallest unit, a billionth of a coin once coins have
/// decimals: 0.1% of each payment, at least 0.000001 coin, at most 1 coin.
impl Default for Fees {
    fn default() -> Fees {
        Fees { min: 1_000, max: 1_000_000_000, rate: 1_000 }
    }
}

fn an_hour() -> u64 {
    3600
}

fn fifty_thousand() -> u64 {
    50_000
}

fn ten_thousand() -> u64 {
    10_000 * COIN
}

fn thirty_three() -> u16 {
    33
}

fn a_week_of_epochs() -> u64 {
    168
}

impl Genesis {
    /// A network with the usual settings.
    pub fn new(network: &str, validators: Vec<ValidatorInfo>, allocations: Vec<Allocation>) -> Genesis {
        Genesis {
            network: network.into(),
            validators,
            allocations,
            epoch_seconds: an_hour(),
            epoch_payments: fifty_thousand(),
            start_time: 0,
            min_stake: ten_thousand(),
            max_validators: thirty_three(),
            unstake_epochs: a_week_of_epochs(),
            fee: Fees::default(),
            cap: the_cap(),
            shares_per_epoch: a_thousand(),
            first_target: a_first_target(),
            bitcoin: None,
            randomx: None,
            seat_addresses: None,
            delegation_from: None,
            resilience_from: None,
            versions_from: None,
            stakers_25_from: None,
            sales_from: None,
            release_key: None,
        }
    }

    /// The network's identity. Every signature is bound to it.
    pub fn id(&self) -> Hash32 {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(self.network.len() as u32).to_le_bytes());
        bytes.extend_from_slice(self.network.as_bytes());
        bytes.extend_from_slice(&(self.validators.len() as u32).to_le_bytes());
        for validator in &self.validators {
            bytes.extend_from_slice(validator.root.as_bytes());
            bytes.push(validator.height);
            bytes.extend_from_slice(&validator.stake.to_le_bytes());
        }
        bytes.extend_from_slice(&(self.allocations.len() as u32).to_le_bytes());
        for allocation in &self.allocations {
            bytes.extend_from_slice(allocation.account.as_bytes());
            bytes.extend_from_slice(&allocation.amount.to_le_bytes());
        }
        let settings = [
            self.epoch_seconds,
            self.epoch_payments,
            self.start_time,
            self.min_stake,
            self.max_validators as u64,
            self.unstake_epochs,
            self.fee.min,
            self.fee.max,
            self.fee.rate as u64,
            self.cap,
            self.shares_per_epoch,
            self.first_target,
        ];
        for setting in settings {
            bytes.extend_from_slice(&setting.to_le_bytes());
        }
        if let Some(block) = &self.bitcoin {
            bytes.extend_from_slice(&block.height.to_le_bytes());
            bytes.extend_from_slice(block.hash.as_bytes());
        }
        // Only networks that name a switch: the live network's identity
        // stays as it was made.
        if let Some(randomx) = &self.randomx {
            bytes.extend_from_slice(b"randomx");
            bytes.extend_from_slice(&randomx.epoch.to_le_bytes());
            bytes.extend_from_slice(&randomx.target.to_le_bytes());
        }
        if let Some(seats) = &self.seat_addresses {
            bytes.extend_from_slice(b"seat addresses");
            bytes.extend_from_slice(&seats.from.to_le_bytes());
            bytes.extend_from_slice(&(seats.addresses.len() as u32).to_le_bytes());
            for address in &seats.addresses {
                bytes.extend_from_slice(&(address.len() as u32).to_le_bytes());
                bytes.extend_from_slice(address.as_bytes());
            }
        }
        if let Some(epoch) = self.delegation_from {
            bytes.extend_from_slice(b"delegation");
            bytes.extend_from_slice(&epoch.to_le_bytes());
        }
        if let Some(epoch) = self.resilience_from {
            bytes.extend_from_slice(b"resilience");
            bytes.extend_from_slice(&epoch.to_le_bytes());
        }
        if let Some(epoch) = self.versions_from {
            bytes.extend_from_slice(b"versions");
            bytes.extend_from_slice(&epoch.to_le_bytes());
        }
        if let Some(epoch) = self.stakers_25_from {
            bytes.extend_from_slice(b"stakers 25");
            bytes.extend_from_slice(&epoch.to_le_bytes());
        }
        if let Some(epoch) = self.sales_from {
            bytes.extend_from_slice(b"sales");
            bytes.extend_from_slice(&epoch.to_le_bytes());
        }
        if let Some(key) = &self.release_key {
            bytes.extend_from_slice(b"release key");
            bytes.extend_from_slice(key.root.as_bytes());
            bytes.push(key.height);
        }
        hash(Tag::Genesis, &[&bytes])
    }

    /// The first epoch in which this network takes coins staked behind
    /// someone else's validator: on the live network the one set in `work`,
    /// on any other the one its genesis file names, and never without one.
    pub fn delegation_from(&self) -> u64 {
        if self.id().to_string() == crate::work::LIVE_NETWORK {
            crate::work::LIVE_DELEGATION_FROM
        } else {
            self.delegation_from.unwrap_or(u64::MAX)
        }
    }

    /// The first epoch whose checkpoint applies the rules of `attendance`:
    /// on the live network the one set in `work`, on any other the one its
    /// genesis file names, and never without one.
    pub fn resilience_from(&self) -> u64 {
        if self.id().to_string() == crate::work::LIVE_NETWORK {
            crate::work::LIVE_RESILIENCE_FROM
        } else {
            self.resilience_from.unwrap_or(u64::MAX)
        }
    }

    /// The first epoch whose statements name their validator's release and
    /// whose checkpoints apply the rules of `versions`: on the live network
    /// the one set in `work`, on any other the one its genesis file names,
    /// and never without one.
    pub fn versions_from(&self) -> u64 {
        if self.id().to_string() == crate::work::LIVE_NETWORK {
            crate::work::LIVE_VERSIONS_FROM
        } else {
            self.versions_from.unwrap_or(u64::MAX)
        }
    }

    /// The first epoch whose checkpoint gives stake 25% of the coins it
    /// releases: on the live network the one set in `work`, on any other the
    /// one its genesis file names, and never without one.
    pub fn stakers_25_from(&self) -> u64 {
        if self.id().to_string() == crate::work::LIVE_NETWORK {
            crate::work::LIVE_STAKERS_25_FROM
        } else {
            self.stakers_25_from.unwrap_or(u64::MAX)
        }
    }

    /// The first epoch in which this network takes sales: on the live
    /// network the one set in `work`, on any other the one its genesis file
    /// names, and never without one.
    pub fn sales_from(&self) -> u64 {
        if self.id().to_string() == crate::work::LIVE_NETWORK {
            crate::work::LIVE_SALES_FROM
        } else {
            self.sales_from.unwrap_or(u64::MAX)
        }
    }

    /// The key that signs this network's notices of upgrades: on the live
    /// network the Orien release key, on any other the one its genesis file
    /// names, if any.
    pub fn release_key(&self) -> Option<ReleaseKey> {
        if self.id().to_string() == crate::work::LIVE_NETWORK {
            Some(crate::work::live_release_key())
        } else {
            self.release_key
        }
    }

    pub fn staking(&self) -> Staking {
        Staking {
            min_stake: self.min_stake,
            max_validators: self.max_validators,
            unstake_epochs: self.unstake_epochs,
        }
    }

    pub fn supply(&self) -> u128 {
        self.allocations.iter().map(|a| a.amount as u128).sum()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.validators.is_empty() {
            return Err("no validators".into());
        }
        if self.validators.len() > self.max_validators as usize {
            return Err(format!("more validators than the limit of {}", self.max_validators));
        }
        let mut roots = HashSet::new();
        let mut total: u64 = 0;
        for validator in &self.validators {
            if validator.stake == 0 {
                return Err(format!("validator {} has no stake", validator.name));
            }
            if validator.height > keytree::MAX_HEIGHT {
                return Err(format!("validator {} has an oversized key tree", validator.name));
            }
            if !roots.insert(validator.root) {
                return Err(format!("validator {} repeats another validator's key", validator.name));
            }
            total = total.checked_add(validator.stake).ok_or("total stake overflows")?;
        }
        let mut accounts = HashSet::new();
        for allocation in &self.allocations {
            if !accounts.insert(allocation.account) {
                return Err(format!("account {} is allocated twice", allocation.account));
            }
        }
        if self.supply() > u64::MAX as u128 {
            return Err("total supply overflows".into());
        }
        if self.epoch_seconds == 0 || self.epoch_payments == 0 {
            return Err("an epoch must have a length and a payment limit".into());
        }
        if self.fee.min > self.fee.max || self.fee.rate > 1_000_000 {
            return Err("the fee's minimum must not exceed its maximum, nor its rate the whole amount".into());
        }
        if self.min_stake == 0 || self.unstake_epochs == 0 {
            return Err("staking needs a minimum stake and an unstake waiting period".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerifyError {
    UnknownValidator(u16),
    BadBatchPath(u16),
    BadSignature(u16),
    VotesOutOfOrder,
    NoQuorum { stake: u64, total: u64 },
    /// The certificate's votes were cast in a different epoch.
    WrongEpoch { found: u64, current: u64 },
    /// The certificate is good, but too few validators confirmed it.
    NotConfirmed { stake: u64, total: u64 },
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VerifyError::UnknownValidator(v) => write!(f, "signature from unknown validator {v}"),
            VerifyError::BadBatchPath(v) => write!(f, "validator {v}'s signature has a malformed batch path"),
            VerifyError::BadSignature(v) => write!(f, "validator {v}'s signature does not verify"),
            VerifyError::VotesOutOfOrder => f.write_str("signatures are repeated or out of order"),
            VerifyError::NoQuorum { stake, total } => {
                write!(f, "votes cover {stake} of {total} stake, which is not more than two thirds")
            }
            VerifyError::WrongEpoch { found, current } => {
                write!(f, "the votes are from epoch {found}, and this is epoch {current}")
            }
            VerifyError::NotConfirmed { stake, total } => write!(
                f,
                "confirmations cover {stake} of {total} stake, which is not more than two thirds"
            ),
        }
    }
}

impl std::error::Error for VerifyError {}

/// One validator of an epoch: the key it signs with, the weight of its
/// vote, and where to reach it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Member {
    /// Root of the validator's key tree.
    pub root: Hash32,
    pub height: u8,
    pub stake: u64,
    pub address: String,
    /// The account whose stake makes it a validator. None for the
    /// validators of the genesis file, which hold launch seats.
    pub account: Option<AccountId>,
    /// For a launch seat, its place among the genesis file's validators.
    pub seat: Option<u16>,
}

/// The rules for choosing validators, from the genesis file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Staking {
    pub min_stake: u64,
    pub max_validators: u16,
    pub unstake_epochs: u64,
}

/// The validator set of one epoch, with what is needed to check its votes.
#[derive(Clone)]
pub struct Committee {
    network: Hash32,
    /// The epoch this validator set serves. Signatures made in one epoch
    /// count for nothing in another.
    epoch: u64,
    members: Vec<Member>,
    total_stake: u64,
    staking: Staking,
    work: Work,
    /// Each launch seat's share of the seats' weight: its stake in the
    /// genesis file, in genesis order.
    seats: Vec<u64>,
    /// From which epoch the launch seats are reached at other addresses,
    /// and those addresses, in genesis order.
    seat_addresses: Option<SeatAddresses>,
    /// The first epoch in which coins may be staked behind someone else's
    /// validator (never, as u64::MAX).
    delegation_from: u64,
    /// The first epoch whose checkpoint applies the rules of `attendance`
    /// (never, as u64::MAX).
    resilience_from: u64,
    /// The first epoch whose statements name their validator's release and
    /// whose checkpoint applies the rules of `versions` (never, as
    /// u64::MAX).
    versions_from: u64,
    /// The first epoch whose checkpoint gives stake 25% of the coins it
    /// releases rather than 7% (never, as u64::MAX).
    stakers_25_from: u64,
    /// The first epoch in which coins may be locked for sale (never, as
    /// u64::MAX).
    sales_from: u64,
    /// The key that signs notices of upgrades, if the network takes any.
    release_key: Option<ReleaseKey>,
}

impl Committee {
    pub fn new(genesis: &Genesis) -> Committee {
        let members: Vec<Member> = genesis
            .validators
            .iter()
            .enumerate()
            .map(|(seat, v)| Member {
                root: v.root,
                height: v.height,
                stake: v.stake,
                address: v.address.clone(),
                account: None,
                seat: Some(seat as u16),
            })
            .collect();
        let total_stake = members.iter().map(|m| m.stake).sum();
        let seats = genesis.validators.iter().map(|v| v.stake).collect();
        let network = genesis.id();
        let randomx = if network.to_string() == crate::work::LIVE_NETWORK {
            RandomXFrom { epoch: crate::work::LIVE_RANDOMX_FROM, target: crate::work::LIVE_RANDOMX_TARGET }
        } else {
            genesis.randomx.unwrap_or(RandomXFrom { epoch: u64::MAX, target: genesis.first_target })
        };
        let live = network.to_string() == crate::work::LIVE_NETWORK;
        let (more_shares_from, more_shares) = if live {
            (crate::work::LIVE_MORE_SHARES_FROM, crate::work::LIVE_MORE_SHARES)
        } else {
            (u64::MAX, genesis.shares_per_epoch)
        };
        let (most_shares_from, most_shares) = if live {
            (crate::work::LIVE_MOST_SHARES_FROM, crate::work::LIVE_MOST_SHARES)
        } else {
            (u64::MAX, genesis.shares_per_epoch)
        };
        let work = Work {
            start_time: genesis.start_time,
            cap: genesis.cap,
            shares_per_epoch: genesis.shares_per_epoch,
            // A network that mines with RandomX from its first epoch starts at
            // RandomX's target, not BLAKE3's.
            target: if randomx.epoch == 0 { randomx.target } else { genesis.first_target },
            randomx_from: randomx.epoch,
            randomx_target: randomx.target,
            more_shares_from,
            more_shares,
            most_shares_from,
            most_shares,
        };
        let seat_addresses = if network.to_string() == crate::work::LIVE_NETWORK {
            Some(SeatAddresses {
                from: crate::work::LIVE_SEAT_NAMES_FROM,
                addresses: crate::work::LIVE_SEAT_NAMES.iter().map(|name| name.to_string()).collect(),
            })
        } else {
            genesis.seat_addresses.clone()
        };
        let delegation_from = genesis.delegation_from();
        let resilience_from = genesis.resilience_from();
        let versions_from = genesis.versions_from();
        let stakers_25_from = genesis.stakers_25_from();
        let sales_from = genesis.sales_from();
        let release_key = genesis.release_key();
        Committee {
            network,
            epoch: 0,
            members,
            total_stake,
            staking: genesis.staking(),
            work,
            seats,
            seat_addresses,
            delegation_from,
            resilience_from,
            versions_from,
            stakers_25_from,
            sales_from,
            release_key,
        }
    }

    /// The first epoch in which coins may be staked behind someone else's
    /// validator on this network (never, as u64::MAX).
    pub fn delegation_from(&self) -> u64 {
        self.delegation_from
    }

    /// Whether this validator set's epoch is one in which delegation is
    /// open: its checkpoint counts coins behind validators, pays stake its
    /// share of the coins released, and scales the penalty for cheating.
    pub fn delegating(&self) -> bool {
        self.epoch >= self.delegation_from
    }

    /// The same validators on a network that opens delegation at `epoch`:
    /// for trying an upgrade on a network that does not name one.
    pub fn with_delegation_from(&self, epoch: u64) -> Committee {
        Committee { delegation_from: epoch, ..self.clone() }
    }

    /// The first epoch whose checkpoint applies the rules of `attendance`
    /// on this network (never, as u64::MAX).
    pub fn resilience_from(&self) -> u64 {
        self.resilience_from
    }

    /// Whether the checkpoint closing this validator set's epoch applies the
    /// rules of `attendance`: it notes who signed, and weighs the next
    /// epoch's validators by them.
    pub fn resilient(&self) -> bool {
        self.epoch >= self.resilience_from
    }

    /// The same validators on a network that applies the rules of
    /// `attendance` from `epoch`: for trying an upgrade on a network that
    /// does not name one, as a validator built before it would not.
    pub fn with_resilience_from(&self, epoch: u64) -> Committee {
        Committee { resilience_from: epoch, ..self.clone() }
    }

    /// The first epoch whose statements name their validator's release on
    /// this network (never, as u64::MAX).
    pub fn versions_from(&self) -> u64 {
        self.versions_from
    }

    /// Whether this validator set's epoch is one whose statements name
    /// their validator's release, and whose checkpoint notes them and
    /// applies the rules of `versions`.
    pub fn versioned(&self) -> bool {
        self.epoch >= self.versions_from
    }

    /// The same validators on a network that applies the rules of
    /// `versions` from `epoch`: for trying an upgrade on a network that does
    /// not name one, as a validator built before it would not.
    pub fn with_versions_from(&self, epoch: u64) -> Committee {
        Committee { versions_from: epoch, ..self.clone() }
    }

    /// The first epoch whose checkpoint gives stake 25% of the coins it
    /// releases on this network (never, as u64::MAX).
    pub fn stakers_25_from(&self) -> u64 {
        self.stakers_25_from
    }

    /// The share of the coins released at the checkpoint closing this
    /// validator set's epoch that goes to stake, in hundredths, once
    /// delegation is open and there is a staked validator to pay.
    pub fn stakers_share(&self) -> u64 {
        match self.epoch >= self.stakers_25_from {
            true => crate::delegation::RAISED_STAKERS_SHARE,
            false => crate::delegation::STAKERS_SHARE,
        }
    }

    /// The same validators on a network that gives stake 25% of the coins
    /// released from `epoch`: for trying an upgrade on a network that does
    /// not name one, as a validator built before it would not.
    pub fn with_stakers_25_from(&self, epoch: u64) -> Committee {
        Committee { stakers_25_from: epoch, ..self.clone() }
    }

    /// The first epoch in which coins may be locked for sale on this
    /// network (never, as u64::MAX).
    pub fn sales_from(&self) -> u64 {
        self.sales_from
    }

    /// Whether this validator set's epoch is one in which coins may be
    /// locked for sale.
    pub fn selling(&self) -> bool {
        self.epoch >= self.sales_from
    }

    /// The same validators on a network that opens sales at `epoch`: for
    /// trying an upgrade on a network that does not name one.
    pub fn with_sales_from(&self, epoch: u64) -> Committee {
        Committee { sales_from: epoch, ..self.clone() }
    }

    /// The key that signs this network's notices of upgrades, if any.
    pub fn release_key(&self) -> Option<ReleaseKey> {
        self.release_key
    }

    /// Where launch seat `seat` is reached in `epoch`, if it has moved from
    /// its genesis address by then.
    pub fn seat_address(&self, seat: u16, epoch: u64) -> Option<&str> {
        let moved = self.seat_addresses.as_ref().filter(|moved| epoch >= moved.from)?;
        moved.addresses.get(seat as usize).map(String::as_str)
    }

    /// Every address the launch seats will ever be reached at after moving,
    /// whatever the epoch: a place to look for the network when the
    /// addresses a client knows no longer answer.
    pub fn seat_names(&self) -> &[String] {
        self.seat_addresses.as_ref().map_or(&[], |moved| &moved.addresses)
    }

    /// Each launch seat's share of the seats' weight, in genesis order.
    /// Together they are the weight the seats carry while no real stake
    /// exists.
    pub fn seats(&self) -> &[u64] {
        &self.seats
    }

    pub fn staking(&self) -> Staking {
        self.staking
    }

    pub fn work(&self) -> Work {
        self.work
    }

    /// The same validators with another work target: the one the checkpoint
    /// that opened their epoch set.
    pub fn with_target(&self, target: u64) -> Committee {
        Committee { work: Work { target, ..self.work }, ..self.clone() }
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// The same validators serving another epoch. Their signatures from
    /// this epoch count for nothing there.
    pub fn at_epoch(&self, epoch: u64) -> Committee {
        Committee { epoch, ..self.clone() }
    }

    pub fn members(&self) -> &[Member] {
        &self.members
    }

    /// The validator set of the epoch after this one, as the checkpoint
    /// that closes this epoch names it.
    pub fn following(&self, members: Vec<Member>) -> Committee {
        self.with(self.epoch + 1, members)
    }

    /// These validators, serving `epoch` of the same network.
    pub fn with(&self, epoch: u64, members: Vec<Member>) -> Committee {
        let total_stake = members.iter().map(|m| m.stake).sum();
        Committee {
            network: self.network,
            epoch,
            members,
            total_stake,
            staking: self.staking,
            work: self.work,
            seats: self.seats.clone(),
            seat_addresses: self.seat_addresses.clone(),
            delegation_from: self.delegation_from,
            resilience_from: self.resilience_from,
            versions_from: self.versions_from,
            stakers_25_from: self.stakers_25_from,
            sales_from: self.sales_from,
            release_key: self.release_key,
        }
    }

    pub fn network(&self) -> &Hash32 {
        &self.network
    }

    pub fn len(&self) -> usize {
        self.members.len()
    }

    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    pub fn total_stake(&self) -> u64 {
        self.total_stake
    }

    pub fn stake_of(&self, validator: u16) -> u64 {
        self.members.get(validator as usize).map_or(0, |m| m.stake)
    }

    /// True when `stake` is more than two thirds of the total.
    pub fn has_quorum(&self, stake: u64) -> bool {
        3 * stake as u128 > 2 * self.total_stake as u128
    }

    /// The message a validator signs for a batch with this Merkle root. It
    /// names the network and the epoch.
    pub fn batch_message(&self, batch_root: &Hash32) -> Hash32 {
        hash(
            Tag::BatchMessage,
            &[self.network.as_bytes(), &self.epoch.to_le_bytes(), batch_root.as_bytes()],
        )
    }

    /// Checks one vote for the order with this digest. Returns the voter's stake.
    pub fn verify_vote(&self, order_digest: &Hash32, vote: &Vote) -> Result<u64, VerifyError> {
        self.verify_signed(order_digest, vote)
    }

    /// Checks one confirmation of the order with this digest. Returns the
    /// confirming validator's stake.
    pub fn verify_confirmation(
        &self,
        order_digest: &Hash32,
        confirmation: &Confirmation,
    ) -> Result<u64, VerifyError> {
        self.verify_signed(&confirmation_item(order_digest), confirmation)
    }

    /// Checks that a validator of this epoch signed a batch containing
    /// `item`. Returns that validator's stake.
    pub fn verify_item(&self, item: &Hash32, signature: &Vote) -> Result<u64, VerifyError> {
        self.verify_signed(item, signature)
    }

    fn verify_signed(&self, item: &Hash32, vote: &Vote) -> Result<u64, VerifyError> {
        let member = self
            .members
            .get(vote.validator as usize)
            .ok_or(VerifyError::UnknownValidator(vote.validator))?;
        let batch_root = merkle::root_from_path(item, &vote.batch_path)
            .ok_or(VerifyError::BadBatchPath(vote.validator))?;
        let message = self.batch_message(&batch_root);
        if !keytree::verify(&member.root, member.height, &vote.signature, message.as_bytes()) {
            return Err(VerifyError::BadSignature(vote.validator));
        }
        Ok(member.stake)
    }

    /// Adds up the stake behind signatures over `item`. They must be valid
    /// and listed in increasing validator order, which also rules out repeats.
    fn stake_behind(&self, item: &Hash32, signatures: &[Vote]) -> Result<u64, VerifyError> {
        let mut stake: u64 = 0;
        let mut previous: Option<u16> = None;
        for signature in signatures {
            if previous.is_some_and(|p| signature.validator <= p) {
                return Err(VerifyError::VotesOutOfOrder);
            }
            previous = Some(signature.validator);
            stake += self.verify_signed(item, signature)?;
        }
        Ok(stake)
    }

    /// Whether these could be the votes of a good certificate, by their
    /// number alone: no more than there are validators, and no validator
    /// twice. Costs no signature check. Every certificate that
    /// `verify_certificate` accepts passes, since it takes votes only in
    /// rising validator order, each from a validator of this epoch.
    pub fn plausible_votes(&self, votes: &[Vote]) -> bool {
        let mut seen = std::collections::BTreeSet::new();
        votes.len() <= self.members.len() && votes.iter().all(|vote| seen.insert(vote.validator))
    }

    /// Checks that a certificate holds votes of this epoch from more than
    /// two thirds of the stake.
    ///
    /// The owner's signature inside it is not checked here: that needs the
    /// account's key, which only a validator's state knows.
    pub fn verify_certificate(&self, certificate: &Certificate) -> Result<(), VerifyError> {
        if certificate.epoch != self.epoch {
            return Err(VerifyError::WrongEpoch { found: certificate.epoch, current: self.epoch });
        }
        let digest = certificate.order.digest(&self.network);
        let stake = self.stake_behind(&digest, &certificate.votes)?;
        if !self.has_quorum(stake) {
            return Err(VerifyError::NoQuorum { stake, total: self.total_stake });
        }
        Ok(())
    }

    /// Checks that a receipt proves its payment final: a good certificate,
    /// and confirmations of it from more than two thirds of the stake.
    pub fn verify_receipt(&self, receipt: &Receipt) -> Result<(), VerifyError> {
        self.verify_certificate(&receipt.certificate)?;
        let digest = receipt.certificate.order.digest(&self.network);
        let stake = self.stake_behind(&confirmation_item(&digest), &receipt.confirmations)?;
        if !self.has_quorum(stake) {
            return Err(VerifyError::NotConfirmed { stake, total: self.total_stake });
        }
        Ok(())
    }
}
