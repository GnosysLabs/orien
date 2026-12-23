//! One validator's view of the ledger, and the two rules it enforces:
//! when to vote for an order, and how a certified order changes balances.

use crate::attendance::{self, Attendance};
use crate::delegation::{self, Delegations, Earner, MAX_BACKED, MAX_COMMISSION, MAX_WAITING, Operator};
use crate::genesis::{Fees, Genesis};
use crate::types::{AccountId, Kind, LOCK_EPOCHS, Order, SALE_EPOCHS, SALE_SECRETS, SPARE_HEIGHT, SignedBy, Validator, address, lock_hash, secrets_root};
use crate::versions::{self, Notice, Release, Versions};
use borsh::{BorshDeserialize, BorshSerialize};
use orien_crypto::merkle;
use orien_crypto::{Hash32, Tag, hash};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::io;

/// Where the coins of a validator caught cheating go. No key can sign for
/// this address, so they can never be spent: they are burned, and stay
/// counted in the supply.
pub const FORFEITED: AccountId = Hash32([0; 32]);

/// Where an epoch's fees gather until its checkpoint shares them out. No
/// key can sign for this address either.
pub const FEES: AccountId = Hash32([1; 32]);

/// Counts the coins released so far, as a debt: its balance is minus that
/// sum, so all balances together still add up to what the genesis file
/// set up. No key can sign for it.
pub const MINT: AccountId = Hash32([2; 32]);

/// Where released coins wait until work shares earn them. No key can sign
/// for it.
pub const REWARDS: AccountId = Hash32([3; 32]);

/// Which key must sign an account's next order.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Signer {
    /// The account has never signed anything. Its address commits to its
    /// first key and to its spare keys, and its first order reveals both.
    First,
    /// The one-time key with this commitment, named by the order before.
    Key(Hash32),
    /// Spare key number `n`, after a cancellation.
    Spare(u32),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Account {
    /// Signed, because certificates can arrive out of order: a validator may
    /// learn of a spend before the payment that funded it. Voting still
    /// requires a non-negative result, so a dip below zero is only ever a
    /// validator catching up, never money that does not exist.
    pub balance: i128,
    /// Number of orders this account has made; the number its next one must carry.
    pub seq: u64,
    pub signer: Signer,
    /// The root of the account's spare keys. Not known until its first order
    /// reveals it; all zeros until then.
    pub spare: Hash32,
    /// How many spare keys cancellations have used up.
    pub spares_used: u32,
    /// Coins locked as stake behind `validator`. Not spendable.
    pub staked: u64,
    /// Coins an unstake order has released from the stake during the
    /// current epoch. The checkpoint that closes it dates their release.
    pub unstaking: u64,
    /// Coins on their way back to the balance: each amount becomes
    /// spendable at the checkpoint that closes the epoch named with it.
    /// Until then they are as locked as the stake.
    pub releases: Vec<(u64, u64)>,
    /// The validator this account's stake backs, as its latest stake order
    /// named it.
    pub validator: Option<Validator>,
}

impl Account {
    fn holding(balance: i128) -> Account {
        Account {
            balance,
            seq: 0,
            signer: Signer::First,
            spare: Hash32::default(),
            spares_used: 0,
            staked: 0,
            unstaking: 0,
            releases: Vec::new(),
            validator: None,
        }
    }

    /// Every coin the account holds: spendable, staked, or waiting to be
    /// released.
    pub fn holdings(&self) -> i128 {
        self.balance
            + self.staked as i128
            + self.unstaking as i128
            + self.releases.iter().map(|(_, amount)| *amount as i128).sum::<i128>()
    }

    fn requires(&self, id: &AccountId, order: &Order, by: &SignedBy) -> bool {
        authorized(id, &self.signer, &self.spare, order, by)
    }
}

/// Whether `by` is the key that an account in this condition requires to
/// have signed `order`.
pub fn authorized(id: &AccountId, signer: &Signer, spare: &Hash32, order: &Order, by: &SignedBy) -> bool {
    match (signer, by) {
        // A first order reveals the first key and the spare root, which
        // together must make the address.
        (Signer::First, SignedBy::Key(key)) => address(key, &order.spare) == *id,
        (Signer::Key(expected), SignedBy::Key(key)) => key == expected && order.spare == *spare,
        (Signer::Spare(expected), SignedBy::Spare { root, leaf }) => {
            leaf == expected && root == spare && order.spare == *spare
        }
        _ => false,
    }
}

/// An order together with what checking its signature found.
pub struct Checked<'a> {
    pub order: &'a Order,
    pub digest: Hash32,
    pub by: SignedBy,
}

/// Why two orders do not cancel an account's current number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelError {
    /// They are not two different orders, both signed with the key the
    /// account requires for its current number.
    NotEvidence,
    /// Every spare key the account had is used up. It stays locked.
    NoSpareLeft,
}

/// Why a validator refuses to vote for an order.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Reject {
    UnknownAccount,
    ZeroAmount,
    /// The account has already moved past this payment number.
    StaleSeq { current: u64 },
    /// The order does not accept the network's fee.
    FeeTooLow { fee: u64, accepted: u64 },
    /// This validator has not yet seen the account's earlier payments.
    FutureSeq { current: u64 },
    BadSignature,
    InsufficientFunds { balance: i128, needed: u64 },
    /// The validator already voted for a different order with this number.
    Conflict { voted: Hash32 },
    /// A stake or unstake order names an account other than its own.
    NotOwnAccount,
    /// A stake order names a key tree too tall to build, or an address that
    /// is empty or too long.
    BadValidator,
    InsufficientStake { staked: u64, needed: u64 },
    /// A payment to the mint or the rewards pot, which only the checkpoint
    /// moves coins in and out of.
    ReservedAccount,
    /// Locked payments are not open yet on this network.
    LocksNotYet { from: u64 },
    /// A locked payment's deadline is too soon or too far off.
    BadDeadline { earliest: u64, latest: u64 },
    /// A locked payment too small to pay for its own claim.
    LockTooSmall { least: u64 },
    /// A claim of a locked payment that is not waiting for this account,
    /// or not for this amount.
    NoSuchLock,
    /// A claim whose secret does not open the lock.
    WrongSecret,
    /// A claim made after the locked payment's deadline.
    LockExpired { until: u64 },
    /// Staking behind someone else's validator is not open yet on this
    /// network.
    DelegationNotYet { from: u64 },
    /// The account named does not run a validator: no stake order of its
    /// own names one, or the one it names was barred for cheating.
    NotAValidator,
    /// A delegate order naming the sender's own account. An account backs
    /// its own validator with a stake order.
    OwnValidator,
    /// The account already has coins behind as many validators as one
    /// account may.
    TooManyValidators { most: u32 },
    /// The account already has as many amounts on their way back as one
    /// account may.
    TooManyWaiting { most: u32 },
    /// A commission above the most allowed, or a commission order that
    /// names an amount.
    BadCommission { most: u32 },
    /// Locking coins for sale is not open yet on this network.
    SalesNotYet { from: u64 },
    /// A part or a return of a sale that is not there, or that another
    /// account is the agent of.
    NoSuchSale,
    /// A part of a sale its seller has withdrawn.
    SaleWithdrawn,
    /// A part under a secret hash an earlier part already used, or one the
    /// sale did not commit to.
    BadSaleHash,
    /// More of a sale than it has left.
    SaleTooSmall { left: i128, needed: u64 },
    /// A withdrawal that names an amount.
    NamesAmount,
}

impl fmt::Display for Reject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reject::UnknownAccount => f.write_str("account has never held funds here"),
            Reject::ZeroAmount => f.write_str("amount is zero"),
            Reject::StaleSeq { current } => {
                write!(f, "that payment number is already final (account is at #{current})")
            }
            Reject::FutureSeq { current } => {
                write!(f, "earlier payments are missing here (account is at #{current})")
            }
            Reject::BadSignature => f.write_str("not signed with the key the account must use next"),
            Reject::FeeTooLow { fee, accepted } => {
                write!(f, "the fee is {fee}, and the order accepts at most {accepted}")
            }
            Reject::InsufficientFunds { balance, needed } => {
                write!(f, "insufficient funds: balance {balance}, needs {needed}")
            }
            Reject::Conflict { voted } => write!(
                f,
                "already voted for a different payment with this number ({})",
                voted.short()
            ),
            Reject::NotOwnAccount => {
                f.write_str("stake and unstake orders must name the sender's own account")
            }
            Reject::BadValidator => f.write_str("the validator named has an unusable key tree or address"),
            Reject::InsufficientStake { staked, needed } => {
                write!(f, "not enough stake: staked {staked}, needs {needed}")
            }
            Reject::ReservedAccount => {
                f.write_str("that address belongs to the network itself (the mint, the rewards or fees pot, or forfeited stake); nobody can pay it")
            }
            Reject::LocksNotYet { from } => write!(f, "locked payments open at epoch {from}"),
            Reject::BadDeadline { earliest, latest } => {
                write!(f, "a locked payment's deadline must be an epoch from {earliest} to {latest}")
            }
            Reject::LockTooSmall { least } => {
                write!(f, "a locked payment must be more than {least} units, the fee its claim pays")
            }
            Reject::NoSuchLock => f.write_str("no locked payment of that amount is waiting for this account"),
            Reject::WrongSecret => f.write_str("that secret does not open the lock"),
            Reject::LockExpired { until } => write!(f, "the locked payment's time ran out at epoch {until}"),
            Reject::DelegationNotYet { from } => write!(f, "staking behind validators opens at epoch {from}"),
            Reject::NotAValidator => f.write_str("that account does not run a validator"),
            Reject::OwnValidator => {
                f.write_str("an account stakes behind its own validator with a stake order, not a delegation")
            }
            Reject::TooManyValidators { most } => {
                write!(f, "an account can have coins behind at most {most} validators at a time")
            }
            Reject::TooManyWaiting { most } => {
                write!(f, "an account can have at most {most} amounts on their way back at a time; wait for one to arrive")
            }
            Reject::BadCommission { most } => write!(
                f,
                "a commission is at most {}%, and its order names no amount",
                most / 10_000
            ),
            Reject::SalesNotYet { from } => write!(f, "locking coins for sale opens at epoch {from}"),
            Reject::NoSuchSale => f.write_str("no sale with this agent is waiting there"),
            Reject::SaleWithdrawn => f.write_str("the seller has withdrawn that sale"),
            Reject::BadSaleHash => f.write_str("that secret hash is used already, or is not one the sale committed to"),
            Reject::SaleTooSmall { left, needed } => write!(f, "the sale has {left} left, and this needs {needed}"),
            Reject::NamesAmount => f.write_str("a withdrawal ends the whole sale, so its order names no amount"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accepted {
    /// First time this order is seen; the vote is now locked in.
    Fresh,
    /// The same order was accepted before.
    Repeat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applied {
    New,
    Already,
}

/// What one account contributes to the state root.
fn leaf(id: &AccountId, account: &Account) -> Hash32 {
    hash(
        Tag::Account,
        &[
            id.as_bytes(),
            &account.balance.to_le_bytes(),
            &account.seq.to_le_bytes(),
            account.spare.as_bytes(),
            &account.spares_used.to_le_bytes(),
            &borsh::to_vec(&account.signer).expect("writing to memory cannot fail"),
            &account.staked.to_le_bytes(),
            &account.unstaking.to_le_bytes(),
            &borsh::to_vec(&account.releases).expect("writing to memory cannot fail"),
            &borsh::to_vec(&account.validator).expect("writing to memory cannot fail"),
        ],
    )
}

/// The state root under which `account` is the state of `id`, if `proof` is
/// to be believed. Compare the result with a root you already trust.
pub fn account_root(id: &AccountId, account: &Account, proof: &merkle::Path) -> Option<Hash32> {
    merkle::root_from_path_in(merkle::Kind::State, &leaf(id, account), proof)
}

/// What one account's delegation record contributes to the state root.
fn delegations_leaf(id: &AccountId, record: &Delegations) -> Hash32 {
    let bytes = borsh::to_vec(record).expect("writing to memory cannot fail");
    hash(Tag::Delegations, &[id.as_bytes(), &bytes])
}

/// The state root under which `record` is what `id` has behind other
/// validators and offers behind its own, if `proof` is to be believed.
/// Compare the result with a root you already trust. An account with no
/// record has no leaf, so a record left out proves nothing: use its absence
/// only to learn nothing.
pub fn delegations_root(id: &AccountId, record: &Delegations, proof: &merkle::Path) -> Option<Hash32> {
    merkle::root_from_path_in(merkle::Kind::State, &delegations_leaf(id, record), proof)
}

/// Proofs of any account against one state root. Building this once costs
/// as much as computing the root; each proof after that is cheap.
pub struct Proofs {
    places: HashMap<AccountId, usize>,
    /// Where each delegation record sits, after everything else.
    records: HashMap<AccountId, usize>,
    tree: merkle::Tree,
    locks: LocksProof,
}

impl Proofs {
    pub fn path(&self, id: &AccountId) -> Option<merkle::Path> {
        self.places.get(id).map(|place| self.tree.path(*place))
    }

    /// Every locked payment and revealed secret, with proof.
    pub fn locks(&self) -> &LocksProof {
        &self.locks
    }

    /// The path of `id`'s delegation record, if it has one.
    pub fn delegations(&self, id: &AccountId) -> Option<merkle::Path> {
        self.records.get(id).map(|place| self.tree.path(*place))
    }
}

/// Locked payments not yet claimed or refunded, by sender and number.
pub type Escrows = BTreeMap<(AccountId, u64), Escrow>;
/// Revealed secrets, with the epoch each was revealed in, by the locked
/// payment's sender and number.
pub type Revealed = BTreeMap<(AccountId, u64), ([u8; 32], u64)>;

/// A state's locked payments and revealed secrets, each list with its path
/// to the state root. A list the state does not have is `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct LocksProof {
    pub escrows: Option<(Vec<u8>, merkle::Path)>,
    pub revealed: Option<(Vec<u8>, merkle::Path)>,
}

impl LocksProof {
    /// The locked payments and revealed secrets this shows, if it holds
    /// under `root`, a state root you already trust. A list it leaves out
    /// reads as empty: a state with an empty list has no leaf for it, so
    /// leaving out a list that exists only hides what the list holds. Use a
    /// list's absence only to learn nothing.
    pub fn open(&self, root: &Hash32) -> Option<(Escrows, Revealed)> {
        let read = |list: &Option<(Vec<u8>, merkle::Path)>, tag: Tag| -> Option<Option<Vec<u8>>> {
            match list {
                None => Some(None),
                Some((bytes, path)) => {
                    let leaf = hash(tag, &[bytes]);
                    (merkle::root_from_path_in(merkle::Kind::State, &leaf, path) == Some(*root)).then(|| Some(bytes.clone()))
                }
            }
        };
        let escrows = read(&self.escrows, Tag::Escrows)?.map(|b| borsh::from_slice(&b).ok()).unwrap_or(Some(Escrows::new()))?;
        let revealed = read(&self.revealed, Tag::Revealed)?.map(|b| borsh::from_slice(&b).ok()).unwrap_or(Some(Revealed::new()))?;
        Some((escrows, revealed))
    }
}

/// A locked payment waiting to be claimed: `amount` taken from `from` for
/// `to`, who receives it by revealing the secret behind `hash` before epoch
/// `until` begins. Named by the sender and the number of the order that
/// made it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Escrow {
    pub to: AccountId,
    pub amount: u64,
    pub hash: [u8; 32],
    pub until: u64,
}

/// Coins locked for sale by a `Sell` order, named by the seller and the
/// number of that order.
///
/// Within an epoch, coins leave it only in the orders of its agent (`Part`
/// and `Return`), which go in order like any account's, so two orders can
/// never both be promised the same coins, however differently validators
/// hear of them. Everything another account can do to a sale (its seller
/// withdrawing it, a buyer claiming a part or letting it lapse) takes
/// effect on what is left at a checkpoint, where every validator holds the
/// same orders. So the order in which these reach a validator changes
/// nothing, as for payments.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Sale {
    /// The one account that may hand out parts of it or give it back.
    pub agent: AccountId,
    /// Commits to the hashes of the secrets its parts are claimed with.
    pub root: [u8; 32],
    /// What is left goes back when this epoch begins. Zero in a validator
    /// that has heard of a part before the sale itself.
    pub until: u64,
    /// Coins neither sold nor in a part in progress. Signed for the same
    /// reason as a balance.
    pub left: i128,
    /// Which of the secrets have been used, one bit each.
    pub used: u64,
    /// Its seller has withdrawn it: no new parts, and what is left goes back
    /// at the next checkpoint.
    pub withdrawn: bool,
}

/// Every sale, by seller and number.
pub type Sales = BTreeMap<(AccountId, u64), Sale>;

/// The parts of sales in progress: the locked payment each is, and the sale
/// it came from. When the locked payment lapses, its coins go back there.
type Parts = BTreeMap<(AccountId, u64), (AccountId, u64)>;

/// Why coins came into an account.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Income {
    /// A payment from another account.
    Payment,
    /// A locked payment its payee claimed with the secret.
    Claim,
    /// A locked payment nobody claimed in time, back with its sender.
    Refund,
    /// A validator's share of an epoch's fees.
    Fees,
    /// A miner's share of the coins an epoch released.
    Mining,
    /// Unstaked coins, spendable again once their wait is over.
    Unstaked,
    /// Not income: a payment or locked payment the account sent, its
    /// amount without the fee, to `counterparty`. Recorded so that a wallet
    /// restored elsewhere can show what it sent; kept out of answers to
    /// wallets that ask only what came in.
    Sent,
}

impl Income {
    /// Whether coins came in, rather than went out.
    pub fn incoming(self) -> bool {
        !matches!(self, Income::Sent)
    }
}

/// Coins credited to an account while an epoch was closed: the record a
/// validator keeps of each account's history. Not part of the rules.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Credit {
    pub account: AccountId,
    pub income: Income,
    pub amount: u64,
    /// The account on the other side: the payer of a payment, the sender of
    /// a claimed locked payment, the payee of a refunded one.
    pub counterparty: Option<AccountId>,
    /// The order behind it, by sender and number: the payment, or the
    /// locked payment claimed or refunded.
    pub order: Option<(AccountId, u64)>,
}

#[derive(Clone)]
pub struct State {
    /// In address order, so that every validator lists them alike.
    accounts: BTreeMap<AccountId, Account>,
    /// The order this validator voted for, per account and payment number.
    /// Entries exist only for payments that are not final yet.
    locks: HashMap<(AccountId, u64), Hash32>,
    /// What orders pay, from the genesis file.
    fees: Fees,
    /// The key trees of validators caught cheating, in order. None of them
    /// is ever chosen again. Part of `root()` once there is any.
    banned: BTreeSet<Hash32>,
    /// Locked payments not yet claimed or refunded, by sender and number.
    escrows: BTreeMap<(AccountId, u64), Escrow>,
    /// The secret each claim revealed, with the epoch it was revealed in,
    /// by the locked payment's sender and number: the other side of a swap
    /// reads it here. Kept for a week of epochs.
    revealed: BTreeMap<(AccountId, u64), ([u8; 32], u64)>,
    /// The epoch this state is in. Not part of the root: every validator
    /// sets it alike, from the epoch it is working in.
    epoch: u64,
    /// The first epoch in which locked payments may be made.
    locks_from: u64,
    /// The first epoch in which anyone may claim a locked payment for its
    /// payee, not only the payee itself.
    open_claims_from: u64,
    /// What accounts have behind other validators, and the terms their own
    /// offer, for the accounts that have any. Part of `root()` once there
    /// is any.
    delegations: BTreeMap<AccountId, Delegations>,
    /// The first epoch in which coins may be staked behind someone else's
    /// validator. Never, until it is set.
    delegation_from: u64,
    /// Which of their latest checkpoints each validator signed (see
    /// `attendance`). Kept from the epoch that switches those rules on;
    /// part of `root()` once there is any.
    attendance: Attendance,
    /// The release each validator says it runs, and the upgrades announced
    /// (see `versions`). Kept from the epoch that switches those rules on;
    /// part of `root()` once there is any.
    versions: Versions,
    /// Coins locked for sale, and the parts of them in progress, which are
    /// among `escrows` too. Part of `root()` while there are any.
    sales: Sales,
    parts: Parts,
    /// The first epoch in which coins may be locked for sale. Never, until
    /// it is set.
    sales_from: u64,
    /// Every credit to an account since `record_credits`, when it was
    /// called. Never part of the root or of snapshots, and never read by
    /// the rules.
    credits: Option<Vec<Credit>>,
}

/// How many epochs a revealed secret stays readable in the state.
pub const REVEALED_EPOCHS: u64 = 168;

impl State {
    pub fn from_genesis(genesis: &Genesis) -> State {
        let accounts = genesis
            .allocations
            .iter()
            .map(|a| (a.account, Account::holding(a.amount as i128)))
            .collect();
        State {
            accounts,
            locks: HashMap::new(),
            fees: genesis.fee,
            banned: BTreeSet::new(),
            escrows: BTreeMap::new(),
            revealed: BTreeMap::new(),
            epoch: 0,
            locks_from: 0,
            open_claims_from: 0,
            delegations: BTreeMap::new(),
            delegation_from: u64::MAX,
            attendance: Attendance::new(),
            versions: Versions::default(),
            sales: Sales::new(),
            parts: Parts::new(),
            sales_from: u64::MAX,
            credits: None,
        }
    }

    /// What orders pay.
    pub fn fees(&self) -> Fees {
        self.fees
    }

    pub fn account(&self, id: &AccountId) -> Option<&Account> {
        self.accounts.get(id)
    }

    /// Every account, in address order, for reading: what holds the coins.
    pub fn each_account(&self) -> impl Iterator<Item = (&AccountId, &Account)> {
        self.accounts.iter()
    }

    /// Coins in locked payments not yet claimed or refunded.
    pub fn escrowed(&self) -> u128 {
        self.escrows.values().map(|escrow| escrow.amount as u128).sum()
    }

    pub fn accounts(&self) -> usize {
        self.accounts.len()
    }

    /// Whether `by` is the key `order`'s account requires for its next
    /// order. An account never heard of here requires its first key.
    pub fn authorizes(&self, order: &Order, by: &SignedBy) -> bool {
        match self.accounts.get(&order.from) {
            Some(account) => account.requires(&order.from, order, by),
            None => Account::holding(0).requires(&order.from, order, by),
        }
    }

    /// The payment number `id` must use next, as far as this validator knows.
    pub fn seq(&self, id: &AccountId) -> u64 {
        self.accounts.get(id).map_or(0, |a| a.seq)
    }

    pub fn lock(&self, id: &AccountId, seq: u64) -> Option<&Hash32> {
        self.locks.get(&(*id, seq))
    }

    fn tree(&self) -> merkle::Tree {
        let mut leaves: Vec<Hash32> = self.accounts.iter().map(|(id, account)| leaf(id, account)).collect();
        // The banned keys follow the accounts, so no account's place moves.
        if !self.banned.is_empty() {
            let roots: Vec<&[u8]> = self.banned.iter().map(|root| root.as_bytes().as_slice()).collect();
            leaves.push(hash(Tag::Banned, &roots));
        }
        // So do the locked payments and revealed secrets, when there are any:
        // a state without them has the root it had before they existed.
        if !self.escrows.is_empty() {
            let bytes = borsh::to_vec(&self.escrows).expect("writing to memory cannot fail");
            leaves.push(hash(Tag::Escrows, &[&bytes]));
        }
        if !self.revealed.is_empty() {
            let bytes = borsh::to_vec(&self.revealed).expect("writing to memory cannot fail");
            leaves.push(hash(Tag::Revealed, &[&bytes]));
        }
        // And last the delegation records, one leaf each in address order,
        // so that an account's own is proved without the rest.
        leaves.extend(self.delegations.iter().map(|(id, record)| delegations_leaf(id, record)));
        // After everything, who signed the latest checkpoints, once anyone
        // is recorded: no place above moves.
        if !self.attendance.is_empty() {
            let bytes = borsh::to_vec(&self.attendance).expect("writing to memory cannot fail");
            leaves.push(hash(Tag::Attendance, &[&bytes]));
        }
        // Then the releases validators run, once any is recorded.
        if !self.versions.is_empty() {
            let bytes = borsh::to_vec(&self.versions).expect("writing to memory cannot fail");
            leaves.push(hash(Tag::Versions, &[&bytes]));
        }
        // And last the sales, while there are any.
        if self.has_sales() {
            let bytes = borsh::to_vec(&(&self.sales, &self.parts)).expect("writing to memory cannot fail");
            leaves.push(hash(Tag::Sales, &[&bytes]));
        }
        merkle::Tree::of(merkle::Kind::State, &leaves)
    }

    /// A fingerprint of every account: the root of a Merkle tree over the
    /// accounts in address order. Two validators hold the same balances,
    /// payment numbers and keys exactly when their roots are equal, however
    /// differently the payments reached them. Votes promised for payments
    /// that are not final are a validator's own business and not part of it.
    pub fn root(&self) -> Hash32 {
        self.tree().root()
    }

    /// What is needed to prove any account of this state against `root()`.
    pub fn proofs(&self) -> Proofs {
        let places = self.accounts.keys().enumerate().map(|(place, id)| (*id, place)).collect();
        let tree = self.tree();
        // The lists sit after the accounts and the barred keys, as in `tree`.
        let mut place = self.accounts.len() + usize::from(!self.banned.is_empty());
        let mut locks = LocksProof::default();
        if !self.escrows.is_empty() {
            locks.escrows = Some((borsh::to_vec(&self.escrows).expect("writing to memory cannot fail"), tree.path(place)));
            place += 1;
        }
        if !self.revealed.is_empty() {
            locks.revealed = Some((borsh::to_vec(&self.revealed).expect("writing to memory cannot fail"), tree.path(place)));
            place += 1;
        }
        let records = self.delegations.keys().enumerate().map(|(nth, id)| (*id, place + nth)).collect();
        Proofs { places, records, tree, locks }
    }

    /// An account's state, with a proof of it against `root()`.
    pub fn prove(&self, id: &AccountId) -> Option<(Account, merkle::Path)> {
        let index = self.accounts.keys().position(|known| known == id)?;
        Some((self.accounts[id].clone(), self.tree().path(index)))
    }

    /// Every account, in a form `from_snapshot` reads back.
    ///
    /// A state with no delegation records is written exactly as it was
    /// before they existed, so that while a network is being upgraded a
    /// validator still on the version before can read it.
    pub fn snapshot(&self) -> Vec<u8> {
        // While there are sales, they are written last.
        if self.has_sales() {
            return borsh::to_vec(&(
                (&self.accounts, &self.banned, &self.escrows, &self.revealed, &self.delegations, &self.attendance, &self.versions),
                &self.sales,
                &self.parts,
            ))
            .expect("writing to memory cannot fail");
        }
        // Once the releases validators run are kept, they are written last.
        if !self.versions.is_empty() {
            return borsh::to_vec(&(
                &self.accounts,
                &self.banned,
                &self.escrows,
                &self.revealed,
                &self.delegations,
                &self.attendance,
                &self.versions,
            ))
            .expect("writing to memory cannot fail");
        }
        // Before that, once validators' attendance is kept, it is last.
        if !self.attendance.is_empty() {
            return borsh::to_vec(&(
                &self.accounts,
                &self.banned,
                &self.escrows,
                &self.revealed,
                &self.delegations,
                &self.attendance,
            ))
            .expect("writing to memory cannot fail");
        }
        if self.delegations.is_empty() {
            return borsh::to_vec(&(&self.accounts, &self.banned, &self.escrows, &self.revealed))
                .expect("writing to memory cannot fail");
        }
        borsh::to_vec(&(&self.accounts, &self.banned, &self.escrows, &self.revealed, &self.delegations))
            .expect("writing to memory cannot fail")
    }

    /// The state a snapshot was taken of, on a network whose orders pay
    /// `fees`. No votes are promised in it.
    pub fn from_snapshot(bytes: &[u8], fees: Fees) -> io::Result<State> {
        // A snapshot from before locked payments holds only the accounts and
        // the barred keys; it reads as a state with no locked payments.
        type Before = (BTreeMap<AccountId, Account>, BTreeSet<Hash32>);
        type Locks = (BTreeMap<AccountId, Account>, BTreeSet<Hash32>, BTreeMap<(AccountId, u64), Escrow>, BTreeMap<(AccountId, u64), ([u8; 32], u64)>);
        // And one from before delegation holds no delegation records. A
        // snapshot that has them lists them last.
        type Now = (
            BTreeMap<AccountId, Account>,
            BTreeSet<Hash32>,
            BTreeMap<(AccountId, u64), Escrow>,
            BTreeMap<(AccountId, u64), ([u8; 32], u64)>,
            BTreeMap<AccountId, Delegations>,
        );
        // And one from after attendance was kept lists it after them.
        type Kept = (
            BTreeMap<AccountId, Account>,
            BTreeSet<Hash32>,
            BTreeMap<(AccountId, u64), Escrow>,
            BTreeMap<(AccountId, u64), ([u8; 32], u64)>,
            BTreeMap<AccountId, Delegations>,
            Attendance,
        );
        // And one from after the releases validators run were kept lists
        // them last of all.
        type Versioned = (
            BTreeMap<AccountId, Account>,
            BTreeSet<Hash32>,
            BTreeMap<(AccountId, u64), Escrow>,
            BTreeMap<(AccountId, u64), ([u8; 32], u64)>,
            BTreeMap<AccountId, Delegations>,
            Attendance,
            Versions,
        );
        // And one taken while there are sales has them after all of that.
        type Selling = (Versioned, Sales, Parts);
        let (before, sales, parts) = match borsh::from_slice::<Selling>(bytes) {
            Ok((before, sales, parts)) => (Some(before), sales, parts),
            Err(_) => (None, Sales::new(), Parts::new()),
        };
        let ((accounts, banned, escrows, revealed, delegations, attendance), versions) =
            match before.map_or_else(|| borsh::from_slice::<Versioned>(bytes), Ok) {
                Ok((accounts, banned, escrows, revealed, delegations, attendance, versions)) => {
                    ((accounts, banned, escrows, revealed, delegations, attendance), versions)
                }
                Err(_) => match borsh::from_slice::<Kept>(bytes) {
                    Ok(kept) => (kept, Versions::default()),
                    Err(_) => match borsh::from_slice::<Now>(bytes) {
                        Ok((accounts, banned, escrows, revealed, delegations)) => {
                            ((accounts, banned, escrows, revealed, delegations, Attendance::new()), Versions::default())
                        }
                        Err(_) => match borsh::from_slice::<Locks>(bytes) {
                            Ok((accounts, banned, escrows, revealed)) => (
                                (accounts, banned, escrows, revealed, BTreeMap::new(), Attendance::new()),
                                Versions::default(),
                            ),
                            Err(_) => {
                                let (accounts, banned): Before = borsh::from_slice(bytes)?;
                                (
                                    (accounts, banned, BTreeMap::new(), BTreeMap::new(), BTreeMap::new(), Attendance::new()),
                                    Versions::default(),
                                )
                            }
                        },
                    },
                },
            };
        // The state keeps no empty record and writes each in one form, so
        // that equal holdings always make an equal root.
        if delegations.values().any(|record| record.is_empty() || !record.is_canonical()) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "a delegation record is empty or out of order"));
        }
        Ok(State {
            accounts,
            locks: HashMap::new(),
            fees,
            banned,
            escrows,
            revealed,
            epoch: 0,
            locks_from: 0,
            open_claims_from: 0,
            delegations,
            delegation_from: u64::MAX,
            attendance,
            versions,
            sales,
            parts,
            sales_from: u64::MAX,
            credits: None,
        })
    }

    /// Sets the epoch this state is in. Every validator sets it alike.
    pub fn set_epoch(&mut self, epoch: u64) {
        self.epoch = epoch;
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// From now on, keeps a record of every credit to an account, forgetting
    /// any kept before.
    pub fn record_credits(&mut self) {
        self.credits = Some(Vec::new());
    }

    /// The credits recorded since `record_credits`, if it was called.
    pub fn take_credits(&mut self) -> Option<Vec<Credit>> {
        self.credits.take()
    }

    fn credit(&mut self, credit: Credit) {
        if let Some(credits) = &mut self.credits
            && credit.amount > 0
        {
            credits.push(credit);
        }
    }

    /// Sets the first epoch in which locked payments may be made.
    /// The first epoch in which anyone may claim a locked payment for its
    /// payee. Before it, only the payee may.
    pub fn set_open_claims_from(&mut self, epoch: u64) {
        self.open_claims_from = epoch;
    }

    pub fn set_locks_from(&mut self, epoch: u64) {
        self.locks_from = epoch;
    }

    /// Sets the first epoch in which coins may be staked behind someone
    /// else's validator. Every validator sets it alike, from its network.
    pub fn set_delegation_from(&mut self, epoch: u64) {
        self.delegation_from = epoch;
    }

    pub fn delegation_from(&self) -> u64 {
        self.delegation_from
    }

    /// Sets the first epoch in which coins may be locked for sale. Every
    /// validator sets it alike, from its network.
    pub fn set_sales_from(&mut self, epoch: u64) {
        self.sales_from = epoch;
    }

    pub fn sales_from(&self) -> u64 {
        self.sales_from
    }

    fn has_sales(&self) -> bool {
        !self.sales.is_empty() || !self.parts.is_empty()
    }

    /// The sale `seller` made as order `seq`, while it has coins left or a
    /// part in progress.
    pub fn sale(&self, seller: &AccountId, seq: u64) -> Option<&Sale> {
        self.sales.get(&(*seller, seq))
    }

    /// Every sale `seller` has, with the coins in its parts in progress.
    pub fn sales_of(&self, seller: &AccountId) -> Vec<(u64, Sale, u64)> {
        // One pass over the parts, however many sales the account has: anyone
        // can ask a validator for this.
        let mut selling: BTreeMap<u64, u64> = BTreeMap::new();
        for (part, (_, seq)) in self.parts.iter().filter(|(_, (of, _))| of == seller) {
            let amount = self.escrows.get(part).map_or(0, |escrow| escrow.amount);
            let sum = selling.entry(*seq).or_insert(0);
            *sum = sum.saturating_add(amount);
        }
        self.sales
            .range((*seller, 0)..=(*seller, u64::MAX))
            .map(|((_, seq), sale)| (*seq, sale.clone(), selling.get(seq).copied().unwrap_or(0)))
            .collect()
    }

    /// The sale a locked payment is a part of, while it is in progress.
    pub fn part_of(&self, from: &AccountId, seq: u64) -> Option<(AccountId, u64)> {
        self.parts.get(&(*from, seq)).copied()
    }

    /// Coins in sales, not counting their parts in progress.
    pub fn on_sale(&self) -> i128 {
        self.sales.values().map(|sale| sale.left).sum()
    }

    /// Refuses an order of a kind this network has not opened yet.
    ///
    /// A validator asks this before anything else about an order, and
    /// before keeping it as evidence that its owner signed twice. Until the
    /// epoch that opens a kind, a validator on the version before cannot
    /// even read such an order, so none may reach a closing statement.
    pub fn opens(&self, kind: &Kind) -> Result<(), Reject> {
        if kind.is_delegation() && self.epoch < self.delegation_from {
            return Err(Reject::DelegationNotYet { from: self.delegation_from });
        }
        if kind.is_sale() && self.epoch < self.sales_from {
            return Err(Reject::SalesNotYet { from: self.sales_from });
        }
        Ok(())
    }

    /// What `id` has behind other validators and offers behind its own, if
    /// anything.
    pub fn delegations(&self, id: &AccountId) -> Option<&Delegations> {
        self.delegations.get(id)
    }

    /// Every delegation record, in address order.
    pub fn each_delegations(&self) -> impl Iterator<Item = (&AccountId, &Delegations)> {
        self.delegations.iter()
    }

    /// An account's delegation record, with a proof of it against `root()`.
    pub fn prove_delegations(&self, id: &AccountId) -> Option<(Delegations, merkle::Path)> {
        let record = self.delegations.get(id)?.clone();
        Some((record, self.proofs().delegations(id)?))
    }

    /// Who has coins behind each validator, by its operator's account, and
    /// how many: those that count now, not those on their way back.
    pub fn backers(&self) -> BTreeMap<AccountId, Vec<(AccountId, u64)>> {
        let mut backers: BTreeMap<AccountId, Vec<(AccountId, u64)>> = BTreeMap::new();
        for (id, record) in &self.delegations {
            for (operator, amount) in &record.behind {
                backers.entry(*operator).or_default().push((*id, *amount));
            }
        }
        backers
    }

    /// The coins others have behind each validator, by its operator's
    /// account.
    pub fn delegated(&self) -> BTreeMap<AccountId, u64> {
        let mut delegated = BTreeMap::new();
        for record in self.delegations.values() {
            for (operator, amount) in &record.behind {
                let sum: &mut u64 = delegated.entry(*operator).or_insert(0);
                *sum = sum.saturating_add(*amount);
            }
        }
        delegated
    }

    /// Every account with coins staked behind a validator of its own whose
    /// key is not banned, with what others have behind it and the terms it
    /// offers them, in address order.
    pub fn operators(&self) -> Vec<Operator> {
        let backers = self.backers();
        self.accounts
            .iter()
            .filter(|(_, account)| account.staked > 0)
            .filter_map(|(id, account)| {
                let validator = account.validator.as_ref().filter(|validator| !self.banned.contains(&validator.root))?;
                let behind = backers.get(id).map(Vec::as_slice).unwrap_or_default();
                Some(Operator {
                    account: *id,
                    address: validator.address.clone(),
                    key: validator.root,
                    own: account.staked,
                    delegated: behind.iter().fold(0u64, |sum, (_, amount)| sum.saturating_add(*amount)),
                    backers: behind.len() as u32,
                    commission: self.commission(id),
                    raise: self.delegations.get(id).and_then(|record| record.raise),
                })
            })
            .collect()
    }

    /// The commission `operator`'s validator takes now, in millionths.
    pub fn commission(&self, operator: &AccountId) -> u32 {
        self.delegations.get(operator).map_or(MAX_COMMISSION, Delegations::rate)
    }

    /// Every coin `id` holds: spendable, staked behind its own validator or
    /// others', or waiting to be released.
    pub fn holdings(&self, id: &AccountId) -> i128 {
        self.accounts.get(id).map_or(0, Account::holdings)
            + self.delegations.get(id).map_or(0, |record| record.holdings() as i128)
    }

    /// The locked payment that `from` made as order `seq`, if it is still
    /// waiting.
    pub fn escrow(&self, from: &AccountId, seq: u64) -> Option<&Escrow> {
        self.escrows.get(&(*from, seq))
    }

    /// The secret that claimed the locked payment `from` made as order
    /// `seq`, once a claim has revealed it.
    pub fn revealed(&self, from: &AccountId, seq: u64) -> Option<[u8; 32]> {
        self.revealed.get(&(*from, seq)).map(|(secret, _)| *secret)
    }

    /// At the checkpoint closing `epoch`: every locked payment whose time is
    /// up goes back to its sender, or to the sale it is a part of; then what
    /// is left of every sale that is over goes back to its seller. Secrets
    /// revealed a week ago are let go.
    pub fn refund_expired(&mut self, epoch: u64) {
        let expired: Vec<_> =
            self.escrows.iter().filter(|(_, e)| e.until <= epoch + 1).map(|(key, _)| *key).collect();
        for key in expired {
            let escrow = self.escrows.remove(&key).expect("listed just now");
            if let Some(from) = self.parts.remove(&key) {
                self.sales.entry(from).or_default().left += escrow.amount as i128;
                continue;
            }
            self.accounts.entry(key.0).or_insert_with(|| Account::holding(0)).balance += escrow.amount as i128;
            self.credit(Credit {
                account: key.0,
                income: Income::Refund,
                amount: escrow.amount,
                counterparty: Some(escrow.to),
                order: Some(key),
            });
        }
        self.revealed.retain(|_, (_, revealed)| revealed.saturating_add(REVEALED_EPOCHS) > epoch);
        self.end_sales(epoch);
    }

    /// Gives back what is left of every sale withdrawn, or whose time is up
    /// at the checkpoint closing `epoch`, and lets go of those with nothing
    /// left and no part in progress. A part never outlasts its sale, so one
    /// still in progress belongs to a sale withdrawn or sold out.
    fn end_sales(&mut self, epoch: u64) {
        let over = |sale: &Sale| sale.left > 0 && (sale.withdrawn || sale.until <= epoch + 1);
        let ended: Vec<_> = self.sales.iter().filter(|(_, sale)| over(sale)).map(|(key, _)| *key).collect();
        for key in ended {
            let sale = self.sales.get_mut(&key).expect("listed just now");
            let (left, agent) = (std::mem::take(&mut sale.left), sale.agent);
            self.accounts.entry(key.0).or_insert_with(|| Account::holding(0)).balance += left;
            self.credit(Credit {
                account: key.0,
                income: Income::Refund,
                amount: left as u64,
                counterparty: Some(agent),
                order: Some(key),
            });
        }
        let busy: BTreeSet<_> = self.parts.values().copied().collect();
        self.sales.retain(|key, sale| sale.left != 0 || busy.contains(key));
    }

    /// Which of their latest checkpoints each validator signed.
    pub fn attendance(&self) -> &Attendance {
        &self.attendance
    }

    /// Notes who signed the checkpoint closing `epoch`: of `members`, its
    /// validators, those `merged` names.
    pub fn note_attendance(&mut self, epoch: u64, members: &[crate::genesis::Member], merged: impl Fn(u16) -> bool) {
        self.attendance = attendance::noted(&self.attendance, epoch, members, merged);
    }

    /// The release each validator says it runs, and the upgrades announced.
    pub fn versions(&self) -> &Versions {
        &self.versions
    }

    /// Notes the releases named in the statements the checkpoint closing
    /// `epoch` was built from: of `members`, its validators, `said` gives
    /// the release in the merged statement of the one at each place, and
    /// `holds` whether a notice carries the network's release key's
    /// signature. An upgrade beginning with the next epoch begins here.
    pub fn note_versions<'a>(
        &mut self,
        epoch: u64,
        members: &[crate::genesis::Member],
        said: impl Fn(u16) -> Option<&'a Release>,
        holds: impl Fn(&Notice) -> bool,
    ) {
        self.versions = versions::noted(&self.versions, epoch, members, said, holds);
    }

    /// The key trees of validators caught cheating, which are never chosen
    /// again.
    pub fn banned(&self) -> &BTreeSet<Hash32> {
        &self.banned
    }

    /// Bars a validator's key tree for good.
    pub fn ban(&mut self, root: Hash32) {
        self.banned.insert(root);
    }

    /// An account that has paid out more than it holds, if there is one.
    /// A validator still catching up can see this in passing. A closed
    /// epoch must not contain it.
    pub fn overdrawn(&self) -> Option<AccountId> {
        // The same of a sale: more handed out than was ever locked, or parts
        // of one that is not there.
        let account = self.accounts.iter().find(|(id, account)| account.balance < 0 && **id != MINT).map(|(id, _)| *id);
        account.or_else(|| self.sales.iter().find(|(_, sale)| sale.left < 0 || sale.until == 0).map(|((seller, _), _)| *seller))
    }

    /// Every coin in every account, staked and waiting ones included.
    /// Applying a certificate moves money and never creates it, so this
    /// always equals the genesis supply.
    pub fn total(&self) -> i128 {
        self.accounts.values().map(Account::holdings).sum::<i128>()
            + self.escrows.values().map(|e| e.amount as i128).sum::<i128>()
            + self.on_sale()
            + self.delegations.values().map(|record| record.holdings() as i128).sum::<i128>()
    }

    /// Every account that has named a validator and has at least
    /// `min_stake` staked, with that validator and stake, in address order.
    /// Coins being unstaked no longer count.
    pub fn stakers(&self, min_stake: u64) -> Vec<(AccountId, &Validator, u64)> {
        self.accounts
            .iter()
            .filter(|(_, account)| account.staked >= min_stake)
            .filter_map(|(id, account)| account.validator.as_ref().map(|v| (*id, v, account.staked)))
            .collect()
    }

    /// Shares out the fees gathered so far among `earners`, each an account
    /// with its stake, in proportion to stake. What does not divide evenly,
    /// and everything when there is nobody to pay, stays in the pot for the
    /// next checkpoint.
    pub fn pay_fees(&mut self, earners: &[(AccountId, u64)]) {
        self.pay_out(FEES, earners);
    }

    /// How many units have been released so far.
    pub fn released(&self) -> u64 {
        self.accounts.get(&MINT).map_or(0, |mint| (-mint.balance) as u64)
    }

    /// Releases coins up to `total` released in all, into the rewards pot.
    /// Returns how many were released now.
    pub fn release_up_to(&mut self, total: u64) -> u64 {
        let new = total.saturating_sub(self.released());
        if new > 0 {
            self.accounts.entry(MINT).or_insert_with(|| Account::holding(0)).balance -= new as i128;
            self.accounts.entry(REWARDS).or_insert_with(|| Account::holding(0)).balance += new as i128;
        }
        new
    }

    /// Shares out the rewards pot among `earners`, each an account with its
    /// count of work shares, the way `pay_fees` does.
    pub fn pay_rewards(&mut self, earners: &[(AccountId, u64)]) {
        self.pay_out(REWARDS, earners);
    }

    fn pay_out(&mut self, from: AccountId, earners: &[(AccountId, u64)]) {
        let pot = self.accounts.get(&from).map_or(0, |pot| pot.balance.max(0) as u128);
        let total: u128 = earners.iter().map(|(_, stake)| *stake as u128).sum();
        if pot == 0 || total == 0 {
            return;
        }
        let income = if from == REWARDS { Income::Mining } else { Income::Fees };
        let mut paid = 0i128;
        for (account, stake) in earners {
            let share = (pot * *stake as u128 / total) as i128;
            if share > 0 {
                self.accounts.entry(*account).or_insert_with(|| Account::holding(0)).balance += share;
                paid += share;
                let credit = Credit { account: *account, income, amount: share as u64, counterparty: None, order: None };
                self.credit(credit);
            }
        }
        if let Some(pot) = self.accounts.get_mut(&from) {
            pot.balance -= paid;
        }
    }

    /// Moves the stakers' share of the coins just released, `percent`
    /// hundredths of them, from the rewards pot to the fees pot, to be paid
    /// out with the fees. Returns how much moved.
    pub fn share_release(&mut self, released: u64, percent: u64) -> u64 {
        let share = (released as u128 * percent.min(100) as u128 / 100) as u64;
        if share > 0 {
            self.accounts.entry(REWARDS).or_insert_with(|| Account::holding(0)).balance -= share as i128;
            self.accounts.entry(FEES).or_insert_with(|| Account::holding(0)).balance += share as i128;
        }
        share
    }

    /// Shares out the fees pot among an epoch's staked validators and those
    /// with coins behind them (see `delegation::split`). What does not
    /// divide evenly, and everything when there is nobody to pay, stays in
    /// the pot for the next checkpoint.
    pub fn pay_staked(&mut self, earners: &[Earner]) {
        let pot = self.accounts.get(&FEES).map_or(0, |pot| pot.balance.max(0) as u128);
        let mut paid = 0i128;
        for earned in delegation::split(pot, earners) {
            self.accounts.entry(earned.account).or_insert_with(|| Account::holding(0)).balance += earned.amount as i128;
            paid += earned.amount as i128;
            // Coins earned behind someone else's validator name its
            // operator, which is how a wallet tells them from the earnings
            // of its own.
            self.credit(Credit {
                account: earned.account,
                income: Income::Fees,
                amount: earned.amount,
                counterparty: earned.behind,
                order: None,
            });
        }
        if let Some(pot) = self.accounts.get_mut(&FEES) {
            pot.balance -= paid;
        }
    }

    /// The validator `operator` runs was caught cheating. `rate` millionths
    /// of everything at stake behind it are burned: of its operator's own
    /// stake, of the coins others have behind it, and of coins from either
    /// still waiting to be released. What is left of the stake and of the
    /// coins behind it starts its way back, since the validator's key is
    /// barred for good; coins already waiting keep their dates.
    pub fn penalise(&mut self, operator: &AccountId, rate: u64) {
        let mut burned = 0i128;
        if let Some(account) = self.accounts.get_mut(operator) {
            let lost = delegation::taken(account.staked, rate);
            let left = account.staked - lost;
            account.staked = 0;
            burned += lost as i128;
            let lost = delegation::taken(account.unstaking, rate);
            account.unstaking = (account.unstaking - lost).saturating_add(left);
            burned += lost as i128;
            for (_, amount) in account.releases.iter_mut() {
                let lost = delegation::taken(*amount, rate);
                *amount -= lost;
                burned += lost as i128;
            }
            account.releases.retain(|(_, amount)| *amount > 0);
        }
        for record in self.delegations.values_mut() {
            burned += record.penalise(operator, rate) as i128;
        }
        self.delegations.retain(|_, record| !record.is_empty());
        if burned > 0 {
            self.accounts.entry(FORFEITED).or_insert_with(|| Account::holding(0)).balance += burned;
        }
    }

    /// Takes everything `id` has staked, including coins still waiting to
    /// be released, and burns it.
    pub fn forfeit(&mut self, id: &AccountId) {
        let Some(account) = self.accounts.get_mut(id) else { return };
        let taken = account.staked as i128
            + account.unstaking as i128
            + account.releases.iter().map(|(_, amount)| *amount as i128).sum::<i128>();
        account.staked = 0;
        account.unstaking = 0;
        account.releases.clear();
        if taken > 0 {
            self.accounts.entry(FORFEITED).or_insert_with(|| Account::holding(0)).balance += taken;
        }
    }

    /// Replaces the key tree of the validator `id` names, when its
    /// validator has announced a new one at a checkpoint.
    pub fn rekey_validator(&mut self, id: &AccountId, root: Hash32, height: u8) {
        if let Some(validator) = self.accounts.get_mut(id).and_then(|a| a.validator.as_mut()) {
            validator.root = root;
            validator.height = height;
        }
    }

    /// The stake side of closing `epoch`. Releases whose wait ends with
    /// this epoch become spendable, and coins unstaked during it start
    /// their wait of `unstake_epochs` epochs.
    pub fn settle_stakes(&mut self, epoch: u64, unstake_epochs: u64) {
        let mut credits = Vec::new();
        for (id, account) in self.accounts.iter_mut() {
            let mut released = 0;
            account.releases.retain(|(until, amount)| {
                let due = *until <= epoch;
                if due {
                    released += *amount as i128;
                }
                !due
            });
            account.balance += released;
            if released > 0 {
                let amount = released as u64;
                credits.push(Credit { account: *id, income: Income::Unstaked, amount, counterparty: None, order: None });
            }
            if account.unstaking > 0 {
                account.releases.push((epoch.saturating_add(unstake_epochs), account.unstaking));
                account.unstaking = 0;
            }
        }
        // The same for coins behind other validators, and a commission
        // raise whose wait is over becomes the rate.
        for (id, record) in self.delegations.iter_mut() {
            for (operator, amount) in record.settle(epoch, unstake_epochs) {
                self.accounts.entry(*id).or_insert_with(|| Account::holding(0)).balance += amount as i128;
                let (income, counterparty) = (Income::Unstaked, Some(operator));
                credits.push(Credit { account: *id, income, amount, counterparty, order: None });
            }
            record.settle_commission(epoch);
        }
        self.delegations.retain(|_, record| !record.is_empty());
        for credit in credits {
            self.credit(credit);
        }
    }

    /// Re-establishes a vote recorded before a restart.
    pub fn restore_lock(&mut self, from: AccountId, seq: u64, digest: Hash32) {
        if seq >= self.seq(&from) {
            self.locks.insert((from, seq), digest);
        }
    }

    /// Decides whether to vote for `order`.
    ///
    /// `digest` is the order's digest and `signed_by` is what its signature
    /// proves about the key that made it. On `Fresh`, the vote is locked: no
    /// other order with this account and number will be accepted. The caller
    /// must make that lock durable before releasing its vote.
    pub fn check_order(
        &mut self,
        order: &Order,
        digest: Hash32,
        signed_by: &SignedBy,
    ) -> Result<Accepted, Reject> {
        self.opens(&order.kind)?;
        // A commission order moves no coins, and a withdrawal ends a whole
        // sale: these alone name no amount.
        if order.amount == 0 && !matches!(order.kind, Kind::Commission { .. } | Kind::Withdraw { .. }) {
            return Err(Reject::ZeroAmount);
        }
        // A payee claiming a locked payment may hold nothing yet, and nor may
        // a sale's agent, whose fees the sale pays.
        let newcomer = Account::holding(0);
        let account = match self.accounts.get(&order.from) {
            Some(account) => account,
            None if matches!(order.kind, Kind::Claim { .. } | Kind::Part { .. } | Kind::Return { .. }) => &newcomer,
            None => return Err(Reject::UnknownAccount),
        };
        if order.seq < account.seq {
            return Err(Reject::StaleSeq { current: account.seq });
        }
        if order.seq > account.seq {
            return Err(Reject::FutureSeq { current: account.seq });
        }
        if !account.requires(&order.from, order, signed_by) {
            return Err(Reject::BadSignature);
        }
        let promised = self.locks.get(&(order.from, order.seq));
        if let Some(voted) = promised
            && *voted != digest
        {
            return Err(Reject::Conflict { voted: *voted });
        }
        // The network's own accounts take coins only by its rules: a payment to
        // the fees pot would hand coins to validators, and one to the forfeited
        // account would destroy them, both most likely by mistake.
        if [MINT, REWARDS, FEES, FORFEITED].contains(&order.to) {
            return Err(Reject::ReservedAccount);
        }
        // A claim pays only its payee, so once claims are open anyone holding
        // the secret may make it: the seller who just took a swap's Bitcoin,
        // for a buyer whose wallet is closed.
        let open_claim = matches!(order.kind, Kind::Claim { .. }) && self.epoch >= self.open_claims_from;
        let names_another = matches!(
            order.kind,
            Kind::Payment
                | Kind::Lock { .. }
                | Kind::Delegate
                | Kind::Undelegate
                | Kind::Sell { .. }
                | Kind::Part { .. }
                | Kind::Return { .. }
        );
        if !names_another && order.to != order.from && !open_claim {
            return Err(Reject::NotOwnAccount);
        }
        match &order.kind {
            Kind::Lock { until, .. } => {
                if self.epoch < self.locks_from {
                    return Err(Reject::LocksNotYet { from: self.locks_from });
                }
                let (earliest, latest) = (self.epoch + LOCK_EPOCHS.start(), self.epoch + LOCK_EPOCHS.end());
                if !(earliest..=latest).contains(until) {
                    return Err(Reject::BadDeadline { earliest, latest });
                }
                if order.amount <= self.fees.min {
                    return Err(Reject::LockTooSmall { least: self.fees.min });
                }
            }
            Kind::Claim { from, seq, secret } => {
                if self.epoch < self.locks_from {
                    return Err(Reject::LocksNotYet { from: self.locks_from });
                }
                let escrow = self.escrows.get(&(*from, *seq)).ok_or(Reject::NoSuchLock)?;
                if escrow.to != order.to || escrow.amount != order.amount {
                    return Err(Reject::NoSuchLock);
                }
                if self.epoch >= escrow.until {
                    return Err(Reject::LockExpired { until: escrow.until });
                }
                if lock_hash(secret) != escrow.hash {
                    return Err(Reject::WrongSecret);
                }
            }
            Kind::Delegate => {
                if order.to == order.from {
                    return Err(Reject::OwnValidator);
                }
                // Coins behind an account that runs no validator would be
                // locked for a week for nothing, most likely by a mistyped
                // address.
                let runs = self.accounts.get(&order.to).and_then(|operator| operator.validator.as_ref());
                if !runs.is_some_and(|validator| !self.banned.contains(&validator.root)) {
                    return Err(Reject::NotAValidator);
                }
                let record = self.delegations.get(&order.from);
                let (backed, already) = record.map_or((0, false), |r| (r.behind.len(), r.behind(&order.to) > 0));
                if !already && backed >= MAX_BACKED {
                    return Err(Reject::TooManyValidators { most: MAX_BACKED as u32 });
                }
            }
            Kind::Undelegate => {
                let record = self.delegations.get(&order.from);
                let behind = record.map_or(0, |r| r.behind(&order.to));
                if behind < order.amount {
                    return Err(Reject::InsufficientStake { staked: behind, needed: order.amount });
                }
                let leaving_already = record.is_some_and(|r| r.leaving.iter().any(|(operator, _)| *operator == order.to));
                if !leaving_already && record.is_some_and(|r| r.waiting() >= MAX_WAITING) {
                    return Err(Reject::TooManyWaiting { most: MAX_WAITING as u32 });
                }
            }
            Kind::Commission { rate } => {
                if *rate > MAX_COMMISSION || order.amount != 0 {
                    return Err(Reject::BadCommission { most: MAX_COMMISSION });
                }
                if account.validator.is_none() {
                    return Err(Reject::NotAValidator);
                }
            }
            Kind::Sell { until, .. } => {
                // One that reaches the network late is taken all the same:
                // refused for good, it would leave its seller unable to make
                // another order. No part of it can be long enough, and it
                // goes back at the checkpoint closing this epoch. Zero marks
                // a sale not heard of yet, so no order may name it.
                let (earliest, latest) = (self.epoch + SALE_EPOCHS.start(), self.epoch + SALE_EPOCHS.end());
                if *until == 0 || *until > latest {
                    return Err(Reject::BadDeadline { earliest, latest });
                }
                if order.amount <= self.fees.min {
                    return Err(Reject::LockTooSmall { least: self.fees.min });
                }
            }
            Kind::Part { seller, seq, index, hash, proof, until } => {
                let sale = self.sales.get(&(*seller, *seq)).filter(|sale| sale.agent == order.from && sale.until > 0);
                let sale = sale.ok_or(Reject::NoSuchSale)?;
                if sale.withdrawn {
                    return Err(Reject::SaleWithdrawn);
                }
                let fresh = (*index as usize) < SALE_SECRETS && sale.used & 1 << index == 0;
                if !fresh || secrets_root(hash, *index, proof) != sale.root {
                    return Err(Reject::BadSaleHash);
                }
                // A part never outlasts its sale.
                let (earliest, latest) = (self.epoch + LOCK_EPOCHS.start(), (self.epoch + LOCK_EPOCHS.end()).min(sale.until));
                if !(earliest..=latest).contains(until) {
                    return Err(Reject::BadDeadline { earliest, latest });
                }
                if order.amount <= self.fees.min {
                    return Err(Reject::LockTooSmall { least: self.fees.min });
                }
            }
            Kind::Return { seq } => {
                let sale = self.sales.get(&(order.to, *seq));
                if !sale.is_some_and(|sale| sale.agent == order.from && sale.until > 0) {
                    return Err(Reject::NoSuchSale);
                }
            }
            // Taken whether or not the sale is still there. By the time this
            // reaches a validator the last of it may have been sold, and an
            // order that could then never become final would leave its
            // account unable to make another.
            Kind::Withdraw { .. } => {
                if order.amount != 0 {
                    return Err(Reject::NamesAmount);
                }
            }
            _ => {}
        }
        if let Kind::Stake { validator, .. } = &order.kind
            && !validator.is_usable()
        {
            return Err(Reject::BadValidator);
        }
        // Checked on every vote, a repeated one included. A promise to vote
        // for an order is not a promise that its funds are still there: a
        // checkpoint can undo the payment that provided them, or take the
        // stake of a validator that cheated.
        let fee = self.fee_of(order);
        if order.max_fee < fee {
            return Err(Reject::FeeTooLow { fee, accepted: order.max_fee });
        }
        let spends = match order.kind {
            Kind::Unstake => {
                if account.staked < order.amount {
                    return Err(Reject::InsufficientStake { staked: account.staked, needed: order.amount });
                }
                fee
            }
            // A claim's fee comes out of the locked amount.
            Kind::Claim { .. } => 0,
            // Neither takes coins from the balance: one releases coins
            // already locked, the other moves none.
            Kind::Undelegate | Kind::Commission { .. } | Kind::Withdraw { .. } => fee,
            // These take coins from the sale, and their fee with them.
            Kind::Part { seller, seq, .. } => {
                self.sale_holds((seller, seq), order.amount.saturating_add(fee))?;
                0
            }
            Kind::Return { seq } => {
                self.sale_holds((order.to, seq), order.amount.saturating_add(fee))?;
                0
            }
            _ => order.amount.saturating_add(fee),
        };
        if account.balance < spends as i128 {
            return Err(Reject::InsufficientFunds { balance: account.balance, needed: spends });
        }
        if promised.is_some() {
            return Ok(Accepted::Repeat);
        }
        self.locks.insert((order.from, order.seq), digest);
        Ok(Accepted::Fresh)
    }

    /// What `order` pays, as its account's next one: the network's fee for
    /// its kind, except that withdrawing a sale is free. A seller who listed
    /// every coin has none left to pay with, and could not otherwise take
    /// them back without the agent until the sale's time is up. Free once for
    /// each sale, whose own order paid a fee, so nobody can make free orders
    /// without end.
    ///
    /// Only the account's own earlier orders decide it, and those go in
    /// order, so every validator reckons the same.
    fn fee_of(&self, order: &Order) -> u64 {
        match order.kind {
            Kind::Withdraw { seq } if self.withdraws(order, seq).is_some_and(|sale| !sale.withdrawn) => 0,
            _ => self.fees.on(&order.kind, order.amount),
        }
    }

    /// The sale a withdrawal ends, if it is still there. Only an earlier
    /// order of the account can have made it: a validator catching up may
    /// hold the makings of a later one, from a part it heard of first.
    fn withdraws(&self, order: &Order, seq: u64) -> Option<&Sale> {
        self.sales.get(&(order.from, seq)).filter(|_| seq < order.seq)
    }

    /// Refuses to take `needed` from a sale that has less left.
    fn sale_holds(&self, sale: (AccountId, u64), needed: u64) -> Result<(), Reject> {
        let left = self.sales.get(&sale).map_or(0, |sale| sale.left);
        if left < needed as i128 {
            return Err(Reject::SaleTooSmall { left, needed });
        }
        Ok(())
    }

    /// Applies an order that a valid certificate proves final. The caller
    /// has already verified the certificate.
    ///
    /// Balances are not checked here: the validators who voted checked them,
    /// and this validator may simply not have seen the funding payment yet.
    pub fn apply(&mut self, order: &Order) -> Result<Applied, Reject> {
        let current = self.seq(&order.from);
        if order.seq < current {
            return Ok(Applied::Already);
        }
        if order.seq > current {
            return Err(Reject::FutureSeq { current });
        }
        // Once claims are open, two people can claim one lock at once, and
        // both claims can become final. The second pays nothing and costs
        // nothing; only its order number is used up.
        let claimed_already = match &order.kind {
            Kind::Claim { from, seq, .. } => self.revealed.contains_key(&(*from, *seq)),
            _ => false,
        };
        let fee = self.fee_of(order);
        let sender = self.accounts.entry(order.from).or_insert_with(|| Account::holding(0));
        let fee = if claimed_already { 0 } else { fee };
        sender.seq += 1;
        // A claim pays its fee out of the locked amount, and a sale's agent
        // out of the sale.
        if !matches!(order.kind, Kind::Claim { .. } | Kind::Part { .. } | Kind::Return { .. }) {
            sender.balance -= fee as i128;
        }
        if sender.signer == Signer::First {
            sender.spare = order.spare;
        }
        sender.signer = Signer::Key(order.next_key);
        match &order.kind {
            Kind::Payment => {
                sender.balance -= order.amount as i128;
                self.credit(Credit {
                    account: order.from,
                    income: Income::Sent,
                    amount: order.amount,
                    counterparty: Some(order.to),
                    order: Some((order.from, order.seq)),
                });
                let recipient = self.accounts.entry(order.to).or_insert_with(|| Account::holding(0));
                recipient.balance += order.amount as i128;
                self.credit(Credit {
                    account: order.to,
                    income: Income::Payment,
                    amount: order.amount,
                    counterparty: Some(order.from),
                    order: Some((order.from, order.seq)),
                });
            }
            Kind::Stake { validator, .. } => {
                sender.balance -= order.amount as i128;
                sender.staked += order.amount;
                sender.validator = Some(validator.clone());
            }
            Kind::Unstake => {
                // The voters saw enough stake. A checkpoint may since have
                // taken it, and coins that are gone cannot be released.
                let amount = order.amount.min(sender.staked);
                sender.staked -= amount;
                sender.unstaking += amount;
            }
            Kind::Lock { hash, until } => {
                sender.balance -= order.amount as i128;
                self.credit(Credit {
                    account: order.from,
                    income: Income::Sent,
                    amount: order.amount,
                    counterparty: Some(order.to),
                    order: Some((order.from, order.seq)),
                });
                // A validator can learn of the claim before the lock: then
                // the payee is already paid, and nothing is left to hold.
                let key = (order.from, order.seq);
                if !self.revealed.contains_key(&key) {
                    let escrow = Escrow { to: order.to, amount: order.amount, hash: *hash, until: *until };
                    self.escrows.insert(key, escrow);
                }
            }
            Kind::Delegate => {
                sender.balance -= order.amount as i128;
                self.delegations.entry(order.from).or_default().delegate(&order.to, order.amount);
            }
            Kind::Undelegate => {
                // No more than is there, as for an unstake.
                if let Some(record) = self.delegations.get_mut(&order.from) {
                    record.undelegate(&order.to, order.amount);
                }
            }
            Kind::Commission { rate } => {
                self.delegations.entry(order.from).or_default().set_commission(*rate, self.epoch);
            }
            Kind::Sell { root, until } => {
                sender.balance -= order.amount as i128;
                self.credit(Credit {
                    account: order.from,
                    income: Income::Sent,
                    amount: order.amount,
                    counterparty: Some(order.to),
                    order: Some((order.from, order.seq)),
                });
                // A validator can learn of a part before the sale it is of.
                let sale = self.sales.entry((order.from, order.seq)).or_default();
                sale.agent = order.to;
                sale.root = *root;
                sale.until = *until;
                sale.left += order.amount as i128;
            }
            Kind::Part { seller, seq, index, hash, until, .. } => {
                let from = (*seller, *seq);
                let sale = self.sales.entry(from).or_default();
                sale.left -= order.amount as i128 + fee as i128;
                sale.used |= 1u64.checked_shl(u32::from(*index)).unwrap_or(0);
                // As for a locked payment: its claim may have come first.
                let key = (order.from, order.seq);
                if !self.revealed.contains_key(&key) {
                    let escrow = Escrow { to: order.to, amount: order.amount, hash: *hash, until: *until };
                    self.escrows.insert(key, escrow);
                    self.parts.insert(key, from);
                }
            }
            Kind::Return { seq } => {
                let sale = self.sales.entry((order.to, *seq)).or_default();
                sale.left -= order.amount as i128 + fee as i128;
                let seller = self.accounts.entry(order.to).or_insert_with(|| Account::holding(0));
                seller.balance += order.amount as i128;
                self.credit(Credit {
                    account: order.to,
                    income: Income::Refund,
                    amount: order.amount,
                    counterparty: Some(order.from),
                    order: Some((order.to, *seq)),
                });
            }
            Kind::Withdraw { seq } => {
                // The sale is an earlier order of the same account, so it is
                // here unless a checkpoint has let it go. One that names a
                // later order ends nothing (see `withdraws`).
                if let Some(sale) = self.sales.get_mut(&(order.from, *seq)).filter(|_| *seq < order.seq) {
                    sale.withdrawn = true;
                }
            }
            Kind::Claim { .. } if claimed_already => {}
            Kind::Claim { from, seq, secret } => {
                // The payee is paid, whoever made the claim. Before claims
                // were open, that was always the claimer itself.
                let payee = self.accounts.entry(order.to).or_insert_with(|| Account::holding(0));
                payee.balance += order.amount as i128 - fee as i128;
                self.escrows.remove(&(*from, *seq));
                self.parts.remove(&(*from, *seq));
                self.revealed.insert((*from, *seq), (*secret, self.epoch));
                self.credit(Credit {
                    account: order.to,
                    income: Income::Claim,
                    amount: order.amount.saturating_sub(fee),
                    counterparty: Some(*from),
                    order: Some((*from, *seq)),
                });
            }
        }
        if fee > 0 {
            self.accounts.entry(FEES).or_insert_with(|| Account::holding(0)).balance += fee as i128;
        }
        self.locks.remove(&(order.from, order.seq));
        Ok(Applied::New)
    }

    /// Cancels an account's current order number, given evidence that its
    /// owner signed twice: two different orders under that number, each
    /// signed with the key the account requires.
    ///
    /// Nothing moves and the number stays. The burned key is retired: the
    /// account's next order must be signed with its next unused spare key.
    /// Any vote promised here under that number is dropped.
    ///
    /// The caller applies every final payment first. If one of the two
    /// orders became final, the number has moved on and this is no longer
    /// evidence of anything that matters.
    pub fn cancel(&mut self, one: &Checked, other: &Checked) -> Result<(), CancelError> {
        let id = one.order.from;
        let account = self.accounts.get_mut(&id).ok_or(CancelError::NotEvidence)?;
        let evidence = other.order.from == id
            && one.digest != other.digest
            && one.order.seq == account.seq
            && other.order.seq == account.seq
            && account.requires(&id, one.order, &one.by)
            && account.requires(&id, other.order, &other.by);
        if !evidence {
            return Err(CancelError::NotEvidence);
        }
        if account.spares_used >= 1 << SPARE_HEIGHT {
            return Err(CancelError::NoSpareLeft);
        }
        if account.signer == Signer::First {
            // Both orders revealed the spare root the address commits to.
            account.spare = one.order.spare;
        }
        account.signer = Signer::Spare(account.spares_used);
        account.spares_used += 1;
        let seq = account.seq;
        self.locks.remove(&(id, seq));
        Ok(())
    }
}
