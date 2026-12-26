//! Solana, for ORN–SOL swaps and Orien Wallet's SOL.
//!
//! Reading: several RPC services, all asked at the same time, answers reused
//! while fresh, and one that says it's busy (429) or failing (5xx) left alone
//! for a while. What their answers are worth:
//!
//! - One good answer is enough. A service that shows an account, a balance
//!   or a payment is believed by itself: what is final on Solana stays so,
//!   and waiting for a second one held up every order whenever one of the
//!   free services was busy.
//! - A service that is behind doesn't count: one well behind another that
//!   answered, or, when it's the only one that did, well behind this
//!   computer's clock.
//! - "It isn't there" is never taken from one service alone, as a wrong one
//!   can close a live order or pay twice. It counts once a second service
//!   says so too; until then the read is an error ([`one_says_missing`]).
//!   One that does show it settles it at once. The same goes for a payment
//!   that never landed ([`Solana::never_landed`]).
//!
//! Writing: legacy transactions built and signed here, byte by byte, so the
//! wallet (and the iPhone app) need none of Solana's own large libraries.
//! The format is small and fixed; a live test on devnet checks it.

pub mod dapp;
pub mod history;
pub mod devnet_pool;
pub mod devnet_usdc;
pub mod jupiter;
pub mod profile;

use crate::chain::{MAX_REST, REST, remember, remembered, rest, rest_but_ask_after, resting, wake};
use anyhow::{Context, Result, anyhow, bail};
use ed25519_dalek::{Signer, SigningKey};
use serde_json::{Value, json};
use std::time::Duration;

/// orien-lock on Solana's main network: deployed 2026-11-16 from the
/// reviewed 4,016-byte build, then made final, so nobody can change it.
pub const MAINNET_LOCK_PROGRAM: &str = "DAeXj31NAoSgno7SiFX7t4tWoMDBtpN9rn8c2X7WNtYE";

pub const LAMPORTS_PER_SOL: u64 = 1_000_000_000;
/// The orien-lock program's lock account, in bytes.
pub const LOCK_LEN: u64 = 113;
/// orien-lock on devnet, for testing. (Mainnet's is set once it's deployed.)
pub const DEVNET_LOCK_PROGRAM: &str = "99zcMPAgZwXxoLDwor424zro9BGMATTsMk8djqov2qKf";
/// Solana's System Program: all zeros.
pub const SYSTEM_PROGRAM: Pubkey = [0; 32];

/// How long a read is reused: a Solana slot is 400 ms, but nothing a wallet
/// shows needs to be fresher than this.
const FRESH: Duration = Duration::from_secs(10);
/// That an account isn't there is reused only this long.
const MISSING_FRESH: Duration = Duration::from_secs(1);
/// Balances, though, are reused only briefly, so money that just arrived
/// shows within seconds.
const BALANCE_FRESH: Duration = Duration::from_secs(2);
/// How long a service that couldn't be reached is left alone, while others
/// answer: where one is blocked, it's tried again only this often.
const UNREACHABLE_REST: Duration = Duration::from_secs(600);
/// A resting service is asked anyway when no other answers, or when a
/// "missing" needs a second one, once it has rested this long: after saying
/// it was busy, and after it couldn't be reached.
const BUSY_NEEDED: Duration = Duration::from_secs(5);
const UNREACHABLE_NEEDED: Duration = Duration::from_secs(60);
/// An answer this many slots (about a minute) behind another service's
/// doesn't count.
const BEHIND_SLOTS: u64 = 150;
/// The only service that answers counts while it is at most this many
/// seconds behind this computer's clock (its finalized time is normally
/// some 15 behind).
const BEHIND_SECONDS: i64 = 120;
/// Solana's own clock, an account every service has.
const CLOCK: &str = "SysvarC1ock11111111111111111111111111111111";

/// Only one service answered, and it doesn't show what was asked for: not
/// known to be missing. See [`one_says_missing`].
#[derive(Debug)]
pub struct OneSaysMissing;

/// How an [`one_says_missing`] error reads.
pub const ONE_SAYS: &str = "Only one Solana service is answering right now, and it doesn't show this yet";

impl std::fmt::Display for OneSaysMissing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(ONE_SAYS)
    }
}

impl std::error::Error for OneSaysMissing {}

/// Whether `error` is one service's word that something isn't there, which
/// no other service could confirm.
pub fn one_says_missing(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| cause.is::<OneSaysMissing>())
}

/// The service answers, but not this kind of request (403): a free plan
/// without Solana's history, say. It says nothing about what was asked for.
#[derive(Debug)]
pub struct NotOffered(String);

impl std::fmt::Display for NotOffered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NotOffered {}

/// Whether `error` is a [`NotOffered`].
pub fn not_offered(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| cause.is::<NotOffered>())
}

/// A read where a wrong "missing" can do no harm: one service's word for it
/// is enough.
pub fn or_missing<T>(read: Result<Option<T>>) -> Result<Option<T>> {
    match read {
        Err(error) if one_says_missing(&error) => Ok(None),
        read => read,
    }
}

/// Whether asking a service failed on the way there (no connection, no
/// answer in time) rather than by what it said.
fn unreachable(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        matches!(cause.downcast_ref::<ureq::Error>(), Some(ureq::Error::Transport(_))) || cause.downcast_ref::<std::io::Error>().is_some()
    })
}

/// `text` with any key a service's address holds hidden, as it mustn't reach
/// a log or a message: the value of an `api-key=`, and a long word that is a
/// part of the address's path.
pub fn hidden(text: &str) -> String {
    let key = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    let mut shown = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (before, after) = rest.split_at(at + 3);
        shown.push_str(before);
        let end = after.find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | ',')).unwrap_or(after.len());
        let (address, next) = after.split_at(end);
        for (n, part) in address.split('/').enumerate() {
            if n > 0 {
                shown.push('/');
            }
            let word = part.find(|c| !key(c)).unwrap_or(part.len());
            if n > 0 && word >= 20 {
                shown.push('…');
                shown.push_str(&part[word..]);
            } else {
                shown.push_str(part);
            }
        }
        rest = next;
    }
    shown.push_str(rest);
    hidden_api_key(&shown)
}

fn hidden_api_key(text: &str) -> String {
    const NAME: &str = "api-key=";
    let mut shown = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(NAME) {
        let (before, after) = rest.split_at(at + NAME.len());
        shown.push_str(before);
        shown.push('…');
        let end = after.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).unwrap_or(after.len());
        rest = &after[end..];
    }
    shown.push_str(rest);
    shown
}

pub type Pubkey = [u8; 32];

/// A Solana address from its usual base58 text.
pub fn address(text: &str) -> Result<Pubkey> {
    let bytes = bs58::decode(text.trim()).into_vec().map_err(|_| anyhow!("that is not a Solana address"))?;
    bytes.try_into().map_err(|_| anyhow!("that is not a Solana address"))
}

/// An address, or a signature, as base58 text.
pub fn text(bytes: &[u8]) -> String {
    bs58::encode(bytes).into_string()
}

/// Whether an address can have a regular Ed25519 wallet signing key.
pub fn is_wallet_key(key: &Pubkey) -> bool {
    ed25519_dalek::VerifyingKey::from_bytes(key).is_ok_and(|key| !key.is_weak())
}

/// A Solana key pair.
pub struct Keypair(SigningKey);

impl Keypair {
    /// From a 32-byte ed25519 secret (Orien Wallet derives one per account).
    pub fn from_secret(secret: &[u8; 32]) -> Keypair {
        Keypair(SigningKey::from_bytes(secret))
    }

    /// A fresh one, for a lock account.
    pub fn random() -> Keypair {
        let mut secret = [0u8; 32];
        bitcoin::secp256k1::rand::RngCore::fill_bytes(&mut bitcoin::secp256k1::rand::thread_rng(), &mut secret);
        Keypair::from_secret(&secret)
    }

    pub fn pubkey(&self) -> Pubkey {
        self.0.verifying_key().to_bytes()
    }

    fn sign(&self, message: &[u8]) -> [u8; 64] {
        self.0.sign(message).to_bytes()
    }
}

// ---- Reading -------------------------------------------------------------

/// One RPC service.
pub struct Rpc {
    base: String,
    /// `base` as it may be shown in messages and logs: any key in it hidden.
    shown: String,
    agent: ureq::Agent,
    /// The only service asked: a busy answer rests it for seconds, never
    /// minutes, since nothing else can answer meanwhile.
    alone: bool,
}

impl Rpc {
    pub fn at(base: &str) -> Rpc {
        let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(6)).timeout(Duration::from_secs(12)).user_agent("orien-swap").build();
        let base = base.trim_end_matches('/').to_string();
        Rpc { shown: hidden(&base), base, agent, alone: false }
    }

    /// A JSON-RPC call. With `fresh`, an answer is reused for that long.
    fn call(&self, method: &str, params: Value, fresh: Option<Duration>) -> Result<Value> {
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string();
        let key = format!("{} {body}", self.base);
        if let Some(fresh) = fresh
            && let Some(answer) = remembered(&key, fresh)
        {
            return Ok(serde_json::from_str(&answer)?);
        }
        if let Some(until) = resting(&self.base) {
            bail!("{} is busy; asking again in {} seconds", self.shown, until.saturating_duration_since(std::time::Instant::now()).as_secs());
        }
        let answer = match self.agent.post(&self.base).set("Content-Type", "application/json").send_string(&body) {
            Ok(response) => response.into_string()?,
            Err(ureq::Error::Status(code, response)) if code == 429 || code >= 500 => {
                let asked = response.header("retry-after").and_then(|after| after.trim().parse::<u64>().ok());
                // A service asked alone is asked again in seconds, never
                // left alone for minutes.
                let length = if self.alone { asked.unwrap_or(3).clamp(1, 5) } else { asked.unwrap_or(REST.as_secs()).clamp(10, MAX_REST.as_secs()) };
                rest_but_ask_after(&self.base, Duration::from_secs(length), BUSY_NEEDED);
                bail!("{} is busy ({code}); asking the other services", self.shown)
            }
            Err(ureq::Error::Status(403, _)) => return Err(anyhow::Error::new(NotOffered(format!("{} refuses {method} (403)", self.shown)))),
            // ureq's own text names the address, which can hold a key: told again without it. Failing on the way stays an
            // io::Error, so `unreachable` still knows it.
            Err(ureq::Error::Transport(failed)) => {
                let failed = std::io::Error::other(hidden(&failed.to_string()));
                return Err(anyhow::Error::new(failed)).with_context(|| format!("cannot reach {}", self.shown));
            }
            Err(error) => return Err(anyhow!("{}", hidden(&error.to_string()))).with_context(|| format!("cannot reach {}", self.shown)),
        };
        let parsed: Value = serde_json::from_str(&answer).with_context(|| format!("{} gave no JSON", self.shown))?;
        if let Some(error) = parsed.get("error") {
            // Some services say they're busy in the answer itself.
            if error["code"].as_i64() == Some(429) || error["code"].as_i64() == Some(-32429) {
                rest_but_ask_after(&self.base, if self.alone { Duration::from_secs(3) } else { REST }, BUSY_NEEDED);
            }
            bail!("{}: {}", self.shown, error["message"].as_str().unwrap_or("an error"));
        }
        let result = parsed["result"].clone();
        // Nothing found (a transaction it doesn't have yet) is asked again.
        if fresh.is_some() && !result.is_null() {
            remember(&key, &result.to_string());
        }
        Ok(result)
    }

    /// `who`'s account, finalized, and the slot this is from.
    fn account(&self, who: &Pubkey) -> Result<(u64, Option<Account>)> {
        let ask = |fresh| self.call("getAccountInfo", json!([text(who), { "commitment": "finalized", "encoding": "base64" }]), Some(fresh));
        let mut found = ask(FRESH)?;
        if found["value"].is_null() {
            // One that isn't there yet may be any moment: a new order waits
            // for this.
            found = ask(MISSING_FRESH)?;
        }
        Ok((slot_of(&found), self.account_in(&found["value"])?))
    }

    /// The account an answer holds, if it holds one.
    fn account_in(&self, value: &Value) -> Result<Option<Account>> {
        if value.is_null() {
            return Ok(None);
        }
        use base64::Engine;
        let data = value["data"][0].as_str().ok_or_else(|| anyhow!("{} gave no account data", self.shown))?;
        Ok(Some(Account {
            lamports: value["lamports"].as_u64().ok_or_else(|| anyhow!("no lamports"))?,
            owner: address(value["owner"].as_str().ok_or_else(|| anyhow!("no owner"))?)?,
            data: base64::engine::general_purpose::STANDARD.decode(data)?,
            executable: value["executable"].as_bool().ok_or_else(|| anyhow!("no executable flag"))?,
        }))
    }

    /// Solana's time and up to 99 accounts, finalized, in one request.
    fn look(&self, who: &[Pubkey]) -> Result<(i64, Vec<Option<Account>>)> {
        let names: Vec<String> = std::iter::once(CLOCK.to_string()).chain(who.iter().map(|k| text(k))).collect();
        let found = self.call("getMultipleAccounts", json!([names, { "commitment": "finalized", "encoding": "base64" }]), None)?;
        let values = found["value"].as_array().filter(|v| v.len() == names.len()).ok_or_else(|| anyhow!("{} gave no accounts", self.shown))?;
        let clock = self.account_in(&values[0])?;
        let time = clock.as_ref().and_then(|clock| Some(i64::from_le_bytes(clock.data.get(32..40)?.try_into().ok()?))).ok_or_else(|| anyhow!("{} gave no clock", self.shown))?;
        Ok((time, values[1..].iter().map(|value| self.account_in(value)).collect::<Result<_>>()?))
    }

    /// How many seconds an answer of this service's from `slot` is behind
    /// this computer's clock, by Solana's own clock as the service has it.
    fn behind(&self, slot: u64) -> Result<i64> {
        let found = self.call("getAccountInfo", json!([CLOCK, { "commitment": "finalized", "encoding": "base64" }]), Some(Duration::from_secs(30)))?;
        use base64::Engine;
        let data = base64::engine::general_purpose::STANDARD.decode(found["value"]["data"][0].as_str().unwrap_or_default())?;
        let word = |at: usize| -> Option<[u8; 8]> { data.get(at..at + 8)?.try_into().ok() };
        let (at, time) = word(0).zip(word(32)).ok_or_else(|| anyhow!("{} gave no clock", self.shown))?;
        let here = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs() as i64);
        // A slot is 400 ms: one answer can come from an older block than the clock did.
        let older = u64::from_le_bytes(at).saturating_sub(slot) as i64 * 2 / 5;
        Ok(here - i64::from_le_bytes(time) + older)
    }
}

/// The slot an answer is from (0 when the service doesn't say).
fn slot_of(answer: &Value) -> u64 {
    answer["context"]["slot"].as_u64().unwrap_or(0)
}

/// One service's answer that counts (see [`Solana::current`]).
struct Seen<T> {
    slot: u64,
    value: T,
    /// It stands without a second one even when it says "missing": the only
    /// one there is, or the only one asked.
    alone: bool,
}

/// An account as Solana holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub lamports: u64,
    pub owner: Pubkey,
    pub data: Vec<u8>,
    /// A program: it can never be paid.
    pub executable: bool,
}

/// An orien-lock lock, as it stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lock {
    pub hash: [u8; 32],
    /// Paid the amount with the secret.
    pub seller: Pubkey,
    /// Paid everything back after the deadline.
    pub buyer: Pubkey,
    /// A Unix time, in seconds.
    pub deadline: i64,
    pub amount: u64,
    /// What the lock account holds: the amount and its deposit.
    pub lamports: u64,
}

impl Lock {
    /// The lock in an account, if the account is one: owned by `program`,
    /// the right length, and locked.
    pub fn read(account: &Account, program: &Pubkey) -> Option<Lock> {
        let d = &account.data;
        if &account.owner != program || d.len() != LOCK_LEN as usize || d[0] != 1 {
            return None;
        }
        let at = |range: std::ops::Range<usize>| -> [u8; 32] { d[range].try_into().expect("32 bytes") };
        Some(Lock {
            hash: at(1..33),
            seller: at(33..65),
            buyer: at(65..97),
            deadline: i64::from_le_bytes(d[97..105].try_into().expect("8 bytes")),
            amount: u64::from_le_bytes(d[105..113].try_into().expect("8 bytes")),
            lamports: account.lamports,
        })
    }
}

/// A lock's claim, as Solana kept it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Claimed {
    pub secret: [u8; 32],
    /// Who the claim paid, when the transaction says.
    pub seller: Option<Pubkey>,
    /// What their balance grew by, in lamports (0 when it isn't known).
    pub paid: u64,
}

/// What several services say an address holds, by (slot, lamports): the
/// newest that shows any SOL there, the least of those from the same slot;
/// 0 when none does.
fn latest_held(seen: impl Iterator<Item = (u64, u64)>) -> u64 {
    seen.filter(|(_, held)| *held > 0).max_by_key(|(slot, held)| (*slot, std::cmp::Reverse(*held))).map_or(0, |(_, held)| held)
}

/// The answer from the newest slot; of several, the first.
fn newest<T>(answers: Vec<(u64, T)>) -> T {
    answers.into_iter().reduce(|best, one| if one.0 > best.0 { one } else { best }).expect("at least one").1
}

/// Said when no service gave an answer that counts.
pub const NO_ANSWER: &str = "Solana isn't answering right now";

/// How far along a sent transaction is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Landed {
    Processed,
    Confirmed,
    Finalized,
}

pub struct TransactionStatus {
    pub level: Landed,
    pub error: Option<Value>,
}

/// Free public Solana services, asked straight from the wallet the way its
/// Bitcoin and Ethereum balances are: each wallet uses its own free
/// allowance, so no shared plan can run out for everyone at once.
pub const MAINNET_PUBLIC: [&str; 2] = ["https://solana-rpc.publicnode.com", "https://api.mainnet-beta.solana.com"];

/// Circle USDC on Solana's main network.
pub const MAINNET_USDC: &str = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v";

/// Solana, through several services, and where orien-lock is on it.
pub struct Solana {
    rpcs: Vec<Rpc>,
    /// orien-lock's address on this network, once it's there.
    pub lock_program: Option<Pubkey>,
    /// Circle USDC's mint on this network.
    pub usdc: &'static str,
    /// Take the first service's answer rather than comparing several: see
    /// [`Solana::first_answer`].
    one: bool,
}

impl Solana {
    /// Solana's main network, through the free public services.
    ///
    /// Balances, history and sends take the first service that answers.
    /// Swaps ask every service at once and go by the first good answer; a
    /// "missing" needs two of them.
    pub fn mainnet() -> Solana {
        let mut network = Solana::with(&MAINNET_PUBLIC, Some(address(MAINNET_LOCK_PROGRAM).expect("a valid address")));
        network.usdc = MAINNET_USDC;
        network
    }

    /// Solana's test network, with orien-lock.
    pub fn devnet() -> Solana {
        Solana::with(&["https://api.devnet.solana.com"], Some(address(DEVNET_LOCK_PROGRAM).expect("a valid address")))
    }

    pub fn with(bases: &[&str], lock_program: Option<Pubkey>) -> Solana {
        let alone = bases.len() == 1;
        let rpcs = bases.iter().map(|base| Rpc { alone, ..Rpc::at(base) }).collect();
        Solana { rpcs, lock_program, usdc: devnet_usdc::USDC, one: false }
    }

    /// For sending your own SOL or USDC: go by the first service that
    /// answers, in order, rather than waiting on all of them and needing
    /// most to agree. Where the public services can't be reached (some
    /// countries block them, and they turn away many VPNs) a send would
    /// otherwise never get its fee. A wrong answer here can only make the
    /// send fail: the wallet signs the transfer itself. Swaps ask every
    /// service, since they act on what Solana says another person did.
    pub fn first_answer(mut self) -> Solana {
        self.one = true;
        self
    }

    /// Every service's answer, in their order, asked at the same time: a
    /// service that can't be reached would otherwise hold up the rest for
    /// as long as it takes to give up on it. One that couldn't be reached
    /// while another answered is then left alone for a while; when none
    /// answers, the resting ones are asked too.
    fn all<T: Send>(&self, ask: impl Fn(&Rpc) -> Result<T> + Sync) -> Vec<Result<T>> {
        let mut results = Self::together(&self.rpcs.iter().collect::<Vec<_>>(), &ask);
        if !results.iter().any(Result::is_ok) {
            self.ask_resting(&ask, &mut results);
        }
        self.rest_unreachable(&results);
        results
    }

    fn together<T: Send>(rpcs: &[&Rpc], ask: &(impl Fn(&Rpc) -> Result<T> + Sync)) -> Vec<Result<T>> {
        if let [only] = rpcs {
            return vec![ask(only)];
        }
        std::thread::scope(|scope| {
            let asked: Vec<_> = rpcs.iter().map(|rpc| scope.spawn(move || ask(rpc))).collect();
            asked.into_iter().map(|one| one.join().unwrap_or_else(|_| Err(anyhow!("a Solana request stopped short")))).collect()
        })
    }

    /// Asks the services that didn't answer because they were resting, if
    /// they have rested long enough to be asked when needed. Whether one
    /// answered now.
    fn ask_resting<T: Send>(&self, ask: &(impl Fn(&Rpc) -> Result<T> + Sync), results: &mut [Result<T>]) -> bool {
        let woken: Vec<usize> = (0..self.rpcs.len()).filter(|&i| results[i].is_err() && wake(&self.rpcs[i].base)).collect();
        let answers = Self::together(&woken.iter().map(|&i| &self.rpcs[i]).collect::<Vec<_>>(), ask);
        let mut answered = false;
        for (i, answer) in woken.into_iter().zip(answers) {
            answered |= answer.is_ok();
            results[i] = answer;
        }
        answered
    }

    fn rest_unreachable<T>(&self, results: &[Result<T>]) {
        if results.iter().any(Result::is_ok) {
            for (rpc, result) in self.rpcs.iter().zip(results) {
                if result.as_ref().is_err_and(unreachable) {
                    rest_but_ask_after(&rpc.base, UNREACHABLE_REST, UNREACHABLE_NEEDED);
                }
            }
        }
    }

    /// The answers that count: every service's but those well behind
    /// another's. One left by itself counts only while it is
    /// close to this computer's clock. When only one answers and it is a
    /// `missing`, the resting services are asked as well. An error if none
    /// counts.
    fn current<T: Send>(&self, ask: impl Fn(&Rpc) -> Result<(u64, T)> + Sync, missing: impl Fn(&T) -> bool) -> Result<Vec<Seen<T>>> {
        if self.one {
            return self.first(ask).map(|(slot, value)| vec![Seen { slot, value, alone: true }]);
        }
        let mut results = self.all(&ask);
        let mut answered = results.iter().filter_map(|r| r.as_ref().ok());
        if let (Some((_, only)), None) = (answered.next(), answered.next())
            && missing(only)
            && self.ask_resting(&ask, &mut results)
        {
            self.rest_unreachable(&results);
        }
        let newest = results.iter().flatten().map(|(slot, _)| *slot).max().unwrap_or(0);
        let (mut seen, mut last) = (Vec::new(), None);
        for (i, result) in results.into_iter().enumerate() {
            match result {
                Ok((slot, value)) if slot.saturating_add(BEHIND_SLOTS) >= newest => {
                    seen.push((i, Seen { slot, value, alone: self.rpcs.len() == 1 }));
                }
                Ok(_) => {}
                Err(error) => last = Some(error),
            }
        }
        if let [(i, only)] = seen.as_slice()
            && !only.alone
        {
            let rpc = &self.rpcs[*i];
            match rpc.behind(only.slot) {
                Ok(behind) if behind <= BEHIND_SECONDS => {}
                Ok(behind) => {
                    last = Some(anyhow!("{} is {behind} s behind this computer's clock", rpc.shown));
                    seen.clear();
                }
                Err(error) => {
                    last = Some(error);
                    seen.clear();
                }
            }
        }
        if seen.is_empty() {
            return Err(last.unwrap_or_else(|| anyhow!("no Solana service is set")).context(NO_ANSWER));
        }
        Ok(seen.into_iter().map(|(_, seen)| seen).collect())
    }

    /// What the services that answer say; an error only if none does.
    fn answers<T: Send>(&self, ask: impl Fn(&Rpc) -> Result<T> + Sync) -> Result<Vec<T>> {
        if self.one {
            return self.first(ask).map(|answer| vec![answer]);
        }
        let (mut answers, mut last) = (Vec::new(), None);
        for result in self.all(ask) {
            match result {
                Ok(answer) => answers.push(answer),
                Err(error) => last = Some(error),
            }
        }
        if answers.is_empty() {
            return Err(last.unwrap_or_else(|| anyhow!("no Solana service is set")));
        }
        Ok(answers)
    }

    /// The first service that answers, in order, for what the wallet only
    /// shows. One that couldn't be reached before another answered is then
    /// left alone for a while, so where a country blocks the free services
    /// each read doesn't wait on them first.
    fn first<T>(&self, ask: impl Fn(&Rpc) -> Result<T>) -> Result<T> {
        let mut last = None;
        let mut unreached = Vec::new();
        for rpc in &self.rpcs {
            match ask(rpc) {
                Ok(answer) => {
                    for base in unreached {
                        rest(base, UNREACHABLE_REST);
                    }
                    return Ok(answer);
                }
                Err(error) => {
                    if unreachable(&error) {
                        unreached.push(&rpc.base);
                    }
                    last = Some(error);
                }
            }
        }
        Err(last.unwrap_or_else(|| anyhow!("no Solana service is set")))
    }

    /// An address's SOL, in lamports, confirmed, as the most up to date
    /// service has it. For showing a balance and checking one can pay. One
    /// that shows SOL there is believed over one that shows none.
    pub fn balance(&self, who: &Pubkey) -> Result<u64> {
        let seen = self.current(
            |rpc| {
                let found = rpc.call("getBalance", json!([text(who), { "commitment": "confirmed" }]), Some(BALANCE_FRESH))?;
                Ok((slot_of(&found), found["value"].as_u64().ok_or_else(|| anyhow!("{} gave no balance", rpc.shown))?))
            },
            |held| *held == 0,
        )?;
        Ok(latest_held(seen.iter().map(|s| (s.slot, s.value))))
    }

    /// The SOL of up to 100 addresses at once (one call, so a wide scan stays
    /// light on the services), each as [`Solana::balance`] reads it. An
    /// address that holds nothing counts 0.
    pub fn balances(&self, who: &[Pubkey]) -> Result<Vec<u64>> {
        if who.is_empty() {
            return Ok(Vec::new());
        }
        if who.len() > 100 {
            bail!("ask for at most 100 balances at a time");
        }
        let names: Vec<String> = who.iter().map(|k| text(k)).collect();
        let seen = self.current(
            |rpc| {
                let found = rpc.call("getMultipleAccounts", json!([names, { "commitment": "confirmed", "encoding": "base64", "dataSlice": { "offset": 0, "length": 0 } }]), Some(BALANCE_FRESH))?;
                let values = found["value"].as_array().filter(|v| v.len() == names.len()).ok_or_else(|| anyhow!("{} gave no balances", rpc.shown))?;
                Ok((slot_of(&found), values.iter().map(|v| v["lamports"].as_u64().unwrap_or(0)).collect::<Vec<u64>>()))
            },
            |_| false,
        )?;
        Ok((0..who.len()).map(|i| latest_held(seen.iter().map(|s| (s.slot, s.value[i])))).collect())
    }

    /// An address's SOL for showing in the wallet: the first service that
    /// answers, so one busy service never blanks or slows the balance.
    pub fn shown_balance(&self, who: &Pubkey) -> Result<u64> {
        self.shown_balance_at(who).map(|(_, held)| held)
    }

    /// [`Solana::shown_balance`], after the slot it is from (0 when the
    /// service doesn't say): the next answer can come from a service that is
    /// further behind.
    pub fn shown_balance_at(&self, who: &Pubkey) -> Result<(u64, u64)> {
        self.first(|rpc| {
            let found = rpc.call("getBalance", json!([text(who), { "commitment": "confirmed" }]), Some(BALANCE_FRESH))?;
            Ok((slot_of(&found), found["value"].as_u64().ok_or_else(|| anyhow!("{} gave no balance", rpc.shown))?))
        })
    }

    /// The total owned across token accounts for a mint, in its smallest
    /// units, for showing: the first service that answers.
    pub fn token_balance(&self, owner: &Pubkey, mint: &Pubkey) -> Result<u64> {
        self.token_balance_at(owner, mint).map(|(_, held)| held)
    }

    /// [`Solana::token_balance`], after the slot it is from.
    pub fn token_balance_at(&self, owner: &Pubkey, mint: &Pubkey) -> Result<(u64, u64)> {
        self.first(|rpc| {
            let found = rpc.call(
                "getTokenAccountsByOwner",
                json!([text(owner), { "mint": text(mint) }, { "commitment": "confirmed", "encoding": "jsonParsed" }]),
                Some(BALANCE_FRESH),
            )?;
            let accounts = found["value"].as_array().ok_or_else(|| anyhow!("{} gave no token accounts", rpc.shown))?;
            let held = accounts.iter().try_fold(0_u64, |total, account| {
                let amount = account.pointer("/account/data/parsed/info/tokenAmount/amount")
                    .and_then(Value::as_str)
                    .and_then(|amount| amount.parse::<u64>().ok())
                    .ok_or_else(|| anyhow!("{} gave an invalid token balance", rpc.shown))?;
                total.checked_add(amount).ok_or_else(|| anyhow!("token balance is too large"))
            })?;
            Ok((slot_of(&found), held))
        })
    }

    /// An account, finalized. One service that shows it is enough (the most
    /// up to date, if several do). None only when a second one agrees that
    /// it isn't there; one service's word alone is an error,
    /// [`one_says_missing`], unless it is the only one there is.
    pub fn account(&self, who: &Pubkey) -> Result<Option<Account>> {
        self.shown(who, |_| true)
    }

    /// [`Solana::account`], where an account that isn't `wanted` counts as
    /// missing: one that closed can be sent a little SOL, and is then there
    /// again as something else.
    fn shown(&self, who: &Pubkey, wanted: impl Fn(&Account) -> bool + Sync) -> Result<Option<Account>> {
        let seen = self.current(|rpc| rpc.account(who).map(|(slot, account)| (slot, account.filter(&wanted))), Option::is_none)?;
        let (agree, alone) = (seen.len() > 1, seen.iter().any(|s| s.alone));
        let mut found: Option<(u64, Account)> = None;
        for one in seen {
            let Some(account) = one.value else { continue };
            match &found {
                Some((slot, other)) if *slot == one.slot && *other != account => {
                    bail!("the Solana services disagree about {}; trying again shortly", text(who))
                }
                Some((slot, _)) if *slot >= one.slot => {}
                _ => found = Some((one.slot, account)),
            }
        }
        match found {
            Some((_, account)) => Ok(Some(account)),
            None if agree || alone => Ok(None),
            None => Err(anyhow::Error::new(OneSaysMissing)),
        }
    }

    /// An account as one service has it, with the slot it is from and how
    /// many seconds that is behind this computer's clock: for a caller that
    /// weighs each service's answer itself.
    pub fn account_seen(&self, who: &Pubkey) -> Result<(u64, Option<Account>)> {
        self.first(|rpc| rpc.account(who))
    }

    /// Solana's finalized time and up to 99 accounts as they are then, by one
    /// request to the first service that answers.
    pub fn look(&self, who: &[Pubkey]) -> Result<(i64, Vec<Option<Account>>)> {
        anyhow::ensure!(who.len() < 100, "ask for at most 99 accounts at a time");
        self.first(|rpc| rpc.look(who))
    }

    /// How many seconds an answer from `slot` is behind this computer's
    /// clock, by the first service that says.
    pub fn behind(&self, slot: u64) -> Result<i64> {
        self.first(|rpc| rpc.behind(slot))
    }

    /// The orien-lock lock at `at`, finalized, if there is one.
    pub fn lock(&self, at: &Pubkey) -> Result<Option<Lock>> {
        let program = self.lock_program.ok_or_else(|| anyhow!("SOL swaps are not open on this network yet"))?;
        Ok(self.shown(at, |account| Lock::read(account, &program).is_some())?.and_then(|account| Lock::read(&account, &program)))
    }

    /// The orien-order account at `at` owned by `program`, finalized, if open or filled.
    pub fn order(&self, program: &Pubkey, at: &Pubkey) -> Result<Option<crate::order::OrderAccount>> {
        let read = |account: &Account| crate::order::OrderAccount::read(account, program);
        Ok(self.shown(at, |account| read(account).is_some())?.as_ref().and_then(read))
    }

    /// The orien-book order at `at` owned by `program`, finalized, if open.
    pub fn book(&self, program: &Pubkey, at: &Pubkey) -> Result<Option<crate::book::BookAccount>> {
        let read = |account: &Account| crate::book::BookAccount::read(account, program);
        Ok(self.shown(at, |account| read(account).is_some())?.as_ref().and_then(read))
    }

    /// Solana's clock, finalized: the latest any service reports, so a
    /// deadline is never thought further off than it is.
    pub fn time(&self) -> Result<i64> {
        let times = self.answers(|rpc| {
            let slot = rpc.call("getSlot", json!([{ "commitment": "finalized" }]), Some(Duration::from_secs(2)))?;
            let slot = slot.as_u64().ok_or_else(|| anyhow!("{} gave no slot", rpc.shown))?;
            rpc.call("getBlockTime", json!([slot]), Some(Duration::from_secs(2)))?.as_i64().ok_or_else(|| anyhow!("{} gave no time", rpc.shown))
        })?;
        Ok(times.into_iter().max().expect("at least one"))
    }

    /// The deposit an account of `len` bytes needs: the most any service says.
    pub fn rent(&self, len: u64) -> Result<u64> {
        let rents = self.answers(|rpc| {
            rpc.call("getMinimumBalanceForRentExemption", json!([len]), Some(Duration::from_secs(3600)))?
                .as_u64()
                .ok_or_else(|| anyhow!("{} gave no rent", rpc.shown))
        })?;
        Ok(rents.into_iter().max().expect("at least one"))
    }

    /// A recent blockhash, for a new transaction: the newest any service
    /// gives, as one from a service that is behind may have run out.
    pub fn blockhash(&self) -> Result<[u8; 32]> {
        let hashes = self.answers(|rpc| {
            let found = rpc.call("getLatestBlockhash", json!([{ "commitment": "confirmed" }]), None)?;
            Ok((slot_of(&found), address(found["value"]["blockhash"].as_str().ok_or_else(|| anyhow!("{} gave no blockhash", rpc.shown))?)?))
        })?;
        Ok(newest(hashes))
    }

    /// A recent blockhash and the height after which it can no longer land.
    pub fn blockhash_lifetime(&self) -> Result<(Pubkey, u64)> {
        let values = self.answers(|rpc| {
            let found = rpc.call("getLatestBlockhash", json!([{ "commitment": "confirmed" }]), None)?;
            let value = &found["value"];
            let hash = address(value["blockhash"].as_str().ok_or_else(|| anyhow!("Solana gave no blockhash"))?)?;
            let last = value["lastValidBlockHeight"].as_u64().ok_or_else(|| anyhow!("Solana gave no transaction expiry"))?;
            Ok((slot_of(&found), (hash, last)))
        })?;
        Ok(newest(values))
    }

    /// Whether a transaction that could land up to block height `last` never
    /// did and no longer can, so it may be made again. A wrong yes pays
    /// twice, so one service's word is never enough (unless it is the only
    /// one there is): a second one must be past that height too and not have it,
    /// or have it as failed. Each is asked both, so one that is behind can't
    /// say "not here" while another says the time is over. False when any
    /// shows it landed, or while it isn't known.
    pub fn never_landed(&self, signature: &str, last: u64) -> Result<bool> {
        let ask = |rpc: &Rpc| {
            let height = rpc.call("getBlockHeight", json!([{ "commitment": "finalized" }]), None)?.as_u64().ok_or_else(|| anyhow!("Solana gave no block height"))?;
            let found = rpc.call("getSignatureStatuses", json!([[signature], { "searchTransactionHistory": true }]), None)?;
            let status = &found["value"][0];
            Ok(if !status.is_null() && status["err"].is_null() { Some(false) } else { (height > last).then_some(true) })
        };
        if self.one {
            return Ok(self.first(ask)? == Some(true));
        }
        let mut results = self.all(ask);
        if results.iter().flatten().count() == 1 && self.ask_resting(&ask, &mut results) {
            self.rest_unreachable(&results);
        }
        let answers: Vec<Option<bool>> = results.into_iter().flatten().collect();
        Ok(answers.iter().all(|gone| *gone == Some(true)) && (answers.len() > 1 || (answers.len() == 1 && self.rpcs.len() == 1)))
    }

    /// The finalized block height: the least any service that answers gives.
    pub fn finalized_block_height(&self) -> Result<u64> {
        let heights = self.answers(|rpc| {
            rpc.call("getBlockHeight", json!([{ "commitment": "finalized" }]), None)?
                .as_u64()
                .ok_or_else(|| anyhow!("Solana gave no block height"))
        })?;
        Ok(heights.into_iter().min().expect("at least one"))
    }

    pub fn blockhash_valid(&self, blockhash: &Pubkey) -> Result<bool> {
        let answers = self.answers(|rpc| {
            let found = rpc.call("isBlockhashValid", json!([text(blockhash), { "commitment": "confirmed" }]), None)?;
            found["value"].as_bool().ok_or_else(|| anyhow!("Solana did not check the blockhash"))
        })?;
        Ok(answers.into_iter().all(|valid| valid))
    }

    /// Executes a read-only preflight using placeholder signatures.
    pub fn simulate_unsigned(&self, payer: &Pubkey, instructions: &[Instruction], blockhash: Pubkey) -> Result<Value> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let (message, signers) = legacy_message(payer, instructions, blockhash);
        let mut wire = Vec::new();
        compact(signers.len(), &mut wire);
        wire.resize(wire.len() + signers.len() * 64, 0);
        wire.extend(message);
        anyhow::ensure!(wire.len() <= 1232, "Too many token accounts for one transaction. Try a smaller amount.");
        let response = self.answers(|rpc| rpc.call("simulateTransaction", json!([STANDARD.encode(&wire),
            {"sigVerify":false,"encoding":"base64","commitment":"confirmed"}]), None))?;
        let value = &response[0]["value"];
        anyhow::ensure!(value.get("err").is_some(), "Solana could not simulate this transaction.");
        Ok(value.clone())
    }

    /// Quotes the fee for the same message the wallet will sign.
    pub fn fee_for_message(&self, payer: &Pubkey, instructions: &[Instruction], blockhash: Pubkey) -> Result<u64> {
        use base64::Engine;
        let (message, _) = legacy_message(payer, instructions, blockhash);
        let wire = base64::engine::general_purpose::STANDARD.encode(message);
        let fees = self.answers(|rpc| {
            let found = rpc.call("getFeeForMessage", json!([wire, { "commitment": "confirmed" }]), None)?;
            found["value"].as_u64().ok_or_else(|| anyhow!("Solana could not quote the fee. Review the transfer again."))
        })?;
        Ok(fees.into_iter().max().expect("at least one"))
    }

    /// Sends a signed transaction through every service; its signature, if
    /// any of them took it.
    pub fn send(&self, transaction: &[u8]) -> Result<String> {
        use base64::Engine;
        let wire = base64::engine::general_purpose::STANDARD.encode(transaction);
        self.answers(|rpc| {
            rpc.call("sendTransaction", json!([wire, { "encoding": "base64", "preflightCommitment": "confirmed" }]), None)?
                .as_str()
                .map(str::to_string)
                .ok_or_else(|| anyhow!("{} gave no signature", rpc.shown))
        })
        .map(|signatures| signatures[0].clone())
    }

    /// How far a sent transaction has landed; an error if it failed.
    pub fn landed(&self, signature: &str) -> Result<Option<Landed>> {
        let Some(status) = self.transaction_status(signature)? else { return Ok(None) };
        if let Some(error) = status.error {
            bail!("{REFUSED}: {error}");
        }
        Ok(Some(status.level))
    }

    pub fn transaction_status(&self, signature: &str) -> Result<Option<TransactionStatus>> {
        let statuses = self.answers(|rpc| {
            let found = rpc.call("getSignatureStatuses", json!([[signature], { "searchTransactionHistory": true }]), None)?;
            Ok(found["value"][0].clone())
        })?;
        let mut best = None;
        for status in statuses.iter().filter(|s| !s.is_null()) {
            let level = match status["confirmationStatus"].as_str() {
                Some("finalized") => Landed::Finalized,
                Some("confirmed") => Landed::Confirmed,
                _ => Landed::Processed,
            };
            if !status["err"].is_null() {
                return Ok(Some(TransactionStatus { level, error: Some(status["err"].clone()) }));
            }
            best = best.max(Some(level));
        }
        Ok(best.map(|level| TransactionStatus { level, error: None }))
    }

    /// Whether Solana has any transaction for `who`, ever: an address that
    /// was used and emptied still has its history. Any service that has
    /// one is enough.
    pub fn ever_used(&self, who: &Pubkey) -> Result<bool> {
        let found = self.answers(|rpc| {
            let signatures = rpc.call("getSignaturesForAddress", json!([text(who), { "limit": 1, "commitment": "confirmed" }]), Some(FRESH))?;
            Ok(signatures.as_array().is_some_and(|all| !all.is_empty()))
        })?;
        Ok(found.into_iter().any(|used| used))
    }

    /// What `who` held right after transaction `signature`, from Solana's
    /// own record of it: exact, unlike a balance read now from a service
    /// that may be behind. None while no service has the transaction.
    pub fn balance_after(&self, signature: &str, who: &Pubkey) -> Result<Option<u64>> {
        let name = text(who);
        let found = self.answers(|rpc| {
            let tx = rpc.call(
                "getTransaction",
                json!([signature, { "encoding": "json", "commitment": "confirmed", "maxSupportedTransactionVersion": 0 }]),
                Some(Duration::from_secs(3600)),
            )?;
            let keys = tx["transaction"]["message"]["accountKeys"].as_array().cloned().unwrap_or_default();
            Ok(keys.iter().position(|k| k.as_str() == Some(name.as_str())).and_then(|i| tx["meta"]["postBalances"][i].as_u64()))
        })?;
        Ok(found.into_iter().flatten().max())
    }

    /// The secret that claimed the lock at `lock`, read from the claim
    /// transaction, if one has. Checked against `hash`, so any one service
    /// that has it is enough.
    pub fn secret(&self, lock: &Pubkey, hash: &[u8; 32]) -> Result<Option<[u8; 32]>> {
        let program = self.lock_program.ok_or_else(|| anyhow!("SOL swaps are not open on this network yet"))?;
        Ok(self.claimed(&program, lock, hash)?.map(|claimed| claimed.secret))
    }

    /// The claim that took the orien-lock lock at `lock`, if one has: its
    /// secret, checked against `hash`, who it paid and what they got.
    pub fn claimed(&self, program: &Pubkey, lock: &Pubkey, hash: &[u8; 32]) -> Result<Option<Claimed>> {
        let found = self.answers(|rpc| {
            let signatures = rpc.call("getSignaturesForAddress", json!([text(lock), { "limit": 20, "commitment": "confirmed" }]), Some(FRESH))?;
            for entry in signatures.as_array().into_iter().flatten().filter(|e| e["err"].is_null()) {
                let Some(signature) = entry["signature"].as_str() else { continue };
                let tx = rpc.call(
                    "getTransaction",
                    json!([signature, { "encoding": "json", "commitment": "confirmed", "maxSupportedTransactionVersion": 0 }]),
                    Some(Duration::from_secs(3600)),
                )?;
                let keys = &tx["transaction"]["message"]["accountKeys"];
                for ix in tx["transaction"]["message"]["instructions"].as_array().into_iter().flatten() {
                    let index = ix["programIdIndex"].as_u64().unwrap_or(u64::MAX) as usize;
                    if keys[index].as_str().and_then(|k| address(k).ok()) != Some(*program) {
                        continue;
                    }
                    // Its accounts are the lock, the seller and the buyer.
                    let at = |place: usize| ix["accounts"][place].as_u64().unwrap_or(u64::MAX) as usize;
                    if keys[at(0)].as_str().and_then(|k| address(k).ok()) != Some(*lock) {
                        continue;
                    }
                    let data = bs58::decode(ix["data"].as_str().unwrap_or("")).into_vec().unwrap_or_default();
                    if data.len() == 33 && data[0] == 1 {
                        let secret: [u8; 32] = data[1..].try_into().expect("32 bytes");
                        if &orien_ledger::types::lock_hash(&secret) == hash {
                            let seller = at(1);
                            let held = |when: &str| tx["meta"][when][seller].as_u64();
                            return Ok(Some(Claimed {
                                secret,
                                seller: keys[seller].as_str().and_then(|k| address(k).ok()),
                                paid: held("postBalances").zip(held("preBalances")).map_or(0, |(after, before)| after.saturating_sub(before)),
                            }));
                        }
                    }
                }
            }
            Ok(None)
        })?;
        Ok(found.into_iter().flatten().next())
    }
}

// ---- Writing -------------------------------------------------------------

/// One instruction: a program, its accounts as (address, signer, writable),
/// and its data.
#[derive(Clone, Debug)]
pub struct Instruction {
    pub program: Pubkey,
    pub accounts: Vec<(Pubkey, bool, bool)>,
    pub data: Vec<u8>,
}

/// Solana's compact length: 7 bits a byte, high bit for "more".
fn compact(mut n: usize, out: &mut Vec<u8>) {
    loop {
        let mut byte = (n & 0x7f) as u8;
        n >>= 7;
        if n != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if n == 0 {
            break;
        }
    }
}

fn legacy_message(payer: &Pubkey, instructions: &[Instruction], blockhash: Pubkey) -> (Vec<u8>, Vec<Pubkey>) {
    // Every account once, with the strongest rights any use gives it.
    let mut keys: Vec<(Pubkey, bool, bool)> = vec![(*payer, true, true)];
    let mut note = |key: Pubkey, signer: bool, writable: bool| match keys.iter_mut().find(|(k, _, _)| *k == key) {
        Some(entry) => {
            entry.1 |= signer;
            entry.2 |= writable;
        }
        None => keys.push((key, signer, writable)),
    };
    for ix in instructions {
        for &(key, signer, writable) in &ix.accounts {
            note(key, signer, writable);
        }
        note(ix.program, false, false);
    }
    // The payer first, then signers that write, signers that don't, others
    // that write, others that don't.
    let rank = |&(_, signer, writable): &(Pubkey, bool, bool)| match (signer, writable) {
        (true, true) => 0,
        (true, false) => 1,
        (false, true) => 2,
        (false, false) => 3,
    };
    keys[1..].sort_by_key(rank);
    let signers: Vec<Pubkey> = keys.iter().filter(|k| k.1).map(|k| k.0).collect();
    let readonly_signed = keys.iter().filter(|k| k.1 && !k.2).count();
    let readonly_unsigned = keys.iter().filter(|k| !k.1 && !k.2).count();

    let mut message = vec![signers.len() as u8, readonly_signed as u8, readonly_unsigned as u8];
    compact(keys.len(), &mut message);
    for (key, _, _) in &keys {
        message.extend_from_slice(key);
    }
    message.extend_from_slice(&blockhash);
    compact(instructions.len(), &mut message);
    let index = |key: &Pubkey| keys.iter().position(|(k, _, _)| k == key).expect("noted above") as u8;
    for ix in instructions {
        message.push(index(&ix.program));
        compact(ix.accounts.len(), &mut message);
        for (key, _, _) in &ix.accounts {
            message.push(index(key));
        }
        compact(ix.data.len(), &mut message);
        message.extend_from_slice(&ix.data);
    }
    (message, signers)
}

/// A signed legacy transaction, ready to send. `payer` pays the fee and
/// signs first; `others` are the other signers the instructions need.
pub fn transaction(payer: &Keypair, others: &[&Keypair], instructions: &[Instruction], blockhash: Pubkey) -> Result<Vec<u8>> {
    let payer_key = payer.pubkey();
    let (message, signers) = legacy_message(&payer_key, instructions, blockhash);
    let mut out = Vec::new();
    compact(signers.len(), &mut out);
    for key in &signers {
        let signer = if *key == payer_key { payer } else { others.iter().find(|o| o.pubkey() == *key).ok_or_else(|| anyhow!("a signer is missing"))? };
        out.extend_from_slice(&signer.sign(&message));
    }
    out.extend_from_slice(&message);
    if out.len() > 1232 {
        bail!("the transaction is too big for Solana");
    }
    Ok(out)
}

/// The transaction's id: its first signature, as base58.
pub fn signature_of(transaction: &[u8]) -> String {
    text(&transaction[1..65])
}

/// System Program: send `lamports` from `from` to `to`.
pub fn transfer(from: &Pubkey, to: &Pubkey, lamports: u64) -> Instruction {
    let mut data = 2u32.to_le_bytes().to_vec();
    data.extend_from_slice(&lamports.to_le_bytes());
    Instruction { program: SYSTEM_PROGRAM, accounts: vec![(*from, true, true), (*to, false, true)], data }
}

/// System Program: a new account at `new`, funded from `from`.
pub fn create_account(from: &Pubkey, new: &Pubkey, lamports: u64, space: u64, owner: &Pubkey) -> Instruction {
    let mut data = 0u32.to_le_bytes().to_vec();
    data.extend_from_slice(&lamports.to_le_bytes());
    data.extend_from_slice(&space.to_le_bytes());
    data.extend_from_slice(owner);
    Instruction { program: SYSTEM_PROGRAM, accounts: vec![(*from, true, true), (*new, true, true)], data }
}

/// orien-lock: the instructions that create and fill a lock at `lock`,
/// funded by `buyer` with the amount and the deposit.
pub fn lock(program: &Pubkey, buyer: &Pubkey, lock: &Pubkey, terms: &Lock, deposit: u64) -> Vec<Instruction> {
    let mut data = vec![0u8];
    data.extend_from_slice(&terms.hash);
    data.extend_from_slice(&terms.seller);
    data.extend_from_slice(&terms.buyer);
    data.extend_from_slice(&terms.deadline.to_le_bytes());
    data.extend_from_slice(&terms.amount.to_le_bytes());
    // Not create_account, which fails on an address that already holds
    // SOL: anyone who reads the lock address in the reply code could send
    // it a little to block the swap. A transfer, then making the account
    // 113 bytes and the program's (both need the lock key), works either way.
    vec![
        transfer(buyer, lock, terms.amount + deposit),
        allocate(lock, LOCK_LEN),
        assign(lock, program),
        Instruction { program: *program, accounts: vec![(*lock, true, true)], data },
    ]
}

/// System Program: gives an account `space` bytes; it signs.
pub fn allocate(who: &Pubkey, space: u64) -> Instruction {
    let mut data = 8u32.to_le_bytes().to_vec();
    data.extend_from_slice(&space.to_le_bytes());
    Instruction { program: SYSTEM_PROGRAM, accounts: vec![(*who, true, true)], data }
}

/// System Program: hands an account to `owner`; it signs.
pub fn assign(who: &Pubkey, owner: &Pubkey) -> Instruction {
    let mut data = 1u32.to_le_bytes().to_vec();
    data.extend_from_slice(owner);
    Instruction { program: SYSTEM_PROGRAM, accounts: vec![(*who, true, true)], data }
}

/// orien-lock: pay the seller with the secret.
pub fn claim(program: &Pubkey, lock: &Pubkey, terms: &Lock, secret: &[u8; 32]) -> Instruction {
    let mut data = vec![1u8];
    data.extend_from_slice(secret);
    Instruction { program: *program, accounts: vec![(*lock, false, true), (terms.seller, false, true), (terms.buyer, false, true)], data }
}

/// How a `landed` error starts when Solana refused the transaction.
const REFUSED: &str = "Solana refused the transaction";

/// Whether a `landed` error says Solana refused the transaction, rather
/// than that Solana couldn't be asked: only then is it known not to land.
pub fn refused(error: &anyhow::Error) -> bool {
    error.to_string().starts_with(REFUSED)
}

/// orien-lock: everything back to the buyer, after the deadline.
pub fn refund(program: &Pubkey, lock: &Pubkey, terms: &Lock) -> Instruction {
    Instruction { program: *program, accounts: vec![(*lock, false, true), (terms.buyer, false, true)], data: vec![2] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_in_a_service_address_never_reaches_a_message() {
        assert_eq!(hidden("https://solana.example/?api-key=0a1b-2c3d_4e"), "https://solana.example/?api-key=…");
        // A key that is a part of the path, wherever the address stands.
        let key = "0123456789abcdef0123456789abcdef";
        assert_eq!(hidden(&format!("cannot reach https://solana.example/{key}: https://solana.example/{key}?a=1 (busy)")), "cannot reach https://solana.example/…: https://solana.example/…?a=1 (busy)");
        assert_eq!(hidden("https://orien.network/api/market/solana is busy"), "https://orien.network/api/market/solana is busy");
        assert_eq!(hidden("https://x.io/?api-key=abc&cluster=main: Connection Failed"), "https://x.io/?api-key=…&cluster=main: Connection Failed");
        assert_eq!(hidden("a: https://a/?api-key=k1 then https://b/?api-key=k2."), "a: https://a/?api-key=… then https://b/?api-key=….");
        assert_eq!(hidden("https://api.mainnet-beta.solana.com"), "https://api.mainnet-beta.solana.com");

        // Nothing listens on port 9 here: ureq's own error names the address.
        let rpc = Rpc::at("http://127.0.0.1:9/?api-key=SECRET-123");
        let error = rpc.call("getSlot", json!([]), None).unwrap_err();
        let told = format!("{error:#} {error:?}");
        assert!(!told.contains("SECRET-123"), "{told}");
        assert!(told.contains("api-key=…"), "{told}");
        assert!(unreachable(&error), "still known as unreachable, so the service rests");
    }

    #[test]
    fn compact_lengths_match_solanas() {
        let enc = |n| {
            let mut out = Vec::new();
            compact(n, &mut out);
            out
        };
        assert_eq!(enc(0), [0]);
        assert_eq!(enc(127), [0x7f]);
        assert_eq!(enc(128), [0x80, 0x01]);
        assert_eq!(enc(16383), [0xff, 0x7f]);
        assert_eq!(enc(16384), [0x80, 0x80, 0x01]);
    }

    #[test]
    fn addresses_round_trip_and_bad_ones_are_refused() {
        let key = address(DEVNET_LOCK_PROGRAM).unwrap();
        assert_eq!(text(&key), DEVNET_LOCK_PROGRAM);
        assert_eq!(text(&SYSTEM_PROGRAM), "11111111111111111111111111111111");
        assert!(address("not an address").is_err());
        assert!(address("111").is_err());
    }

    /// A pretend Solana service on this computer: one that answers every
    /// question with `value`, or (with none) one that takes the call and
    /// never says a word, as a blocked service does.
    fn service(value: Option<u64>) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let mut held = Vec::new();
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let Some(value) = value else {
                    held.push(stream);
                    continue;
                };
                let (mut request, mut chunk) = (Vec::new(), [0u8; 2048]);
                while !request.windows(2).any(|pair| pair == b"}]") && !request.ends_with(b"}") {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(read) => request.extend_from_slice(&chunk[..read]),
                    }
                }
                let body = format!(r#"{{"jsonrpc":"2.0","id":1,"result":{{"context":{{"slot":1}},"value":{value}}}}}"#);
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        at
    }

    /// A service that is busy (429) for its first answer, then answers
    /// `value`.
    fn busy_once(value: u64) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for (n, stream) in listener.incoming().enumerate() {
                let Ok(mut stream) = stream else { continue };
                let (mut request, mut chunk) = (Vec::new(), [0u8; 2048]);
                while !request.ends_with(b"}") {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(read) => request.extend_from_slice(&chunk[..read]),
                    }
                }
                if n == 0 {
                    let _ = write!(stream, "HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    continue;
                }
                // Solana's clock, when that is asked for: this computer's.
                let value = if String::from_utf8_lossy(&request).contains(CLOCK) {
                    use base64::Engine;
                    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
                    let clock = [[0u8; 32].as_slice(), &time.to_le_bytes()].concat();
                    json!({ "lamports": 1, "owner": text(&SYSTEM_PROGRAM), "executable": false, "data": [base64::engine::general_purpose::STANDARD.encode(clock), "base64"] })
                } else {
                    json!(value)
                };
                let body = format!(r#"{{"jsonrpc":"2.0","id":1,"result":{{"context":{{"slot":1}},"value":{value}}}}}"#);
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        at
    }

    #[test]
    fn the_only_service_is_rested_seconds_not_minutes_after_one_busy_answer() {
        let only = busy_once(5);
        let network = Solana::with(&[&only], None);
        assert!(network.balance(&[8; 32]).is_err(), "busy once");
        std::thread::sleep(Duration::from_millis(3_200));
        assert_eq!(network.balance(&[8; 32]).unwrap(), 5, "asked again within seconds");
        // One of several is rested for longer: the others answer meanwhile.
        let (busy, other) = (busy_once(5), service(Some(5)));
        let network = Solana::with(&[&busy, &other], None);
        let _ = network.balance(&[9; 32]);
        assert!(resting(busy.trim_end_matches('/')).is_some_and(|until| until > std::time::Instant::now() + Duration::from_secs(5)));
    }

    #[test]
    fn a_send_goes_by_the_first_service_that_answers() {
        // Two of three services never answer, as in a country that blocks
        // them. A send's questions are settled by the one that does, at
        // once, where comparing services would wait on the silent two and
        // then refuse.
        let (up, silent_one, silent_two) = (service(Some(140_000_000)), service(None), service(None));
        let network = Solana::with(&[&up, &silent_one, &silent_two], None).first_answer();
        let asked = std::time::Instant::now();
        assert_eq!(network.balance(&[7; 32]).unwrap(), 140_000_000);
        assert!(asked.elapsed() < Duration::from_secs(3), "waited on a service that wasn't needed");

        // A service that can't be reached at all is passed over for the next.
        let gone = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            format!("http://{}", listener.local_addr().unwrap())
        };
        let other = service(Some(5));
        let network = Solana::with(&[&gone, &other], None).first_answer();
        assert_eq!(network.balance(&[8; 32]).unwrap(), 5);
    }

    /// The address of a service that isn't there: calls to it fail at once.
    fn nowhere() -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    }

    #[test]
    fn a_service_left_alone_must_show_that_it_is_up_to_date() {
        // The others can't be reached, and this one has no clock to go by.
        let (one, blocked_one, blocked_two) = (service(Some(7_000)), nowhere(), nowhere());
        assert!(through(&[&blocked_one, &one, &blocked_two]).balance(&[1; 32]).is_err());
        // The two that couldn't be reached are left alone for a while.
        assert!(resting(&blocked_one).is_some() && resting(&blocked_two).is_some());
        assert!(resting(&one).is_none());

        // When they all answer from the same slot, the least stands.
        let (mid, low, high) = (service(Some(50)), service(Some(40)), service(Some(60)));
        assert_eq!(through(&[&mid, &low, &high]).balance(&[4; 32]).unwrap(), 40);
    }

    /// A pretend service whose chain is at `slot` (and block height), `late`
    /// seconds behind this computer's clock, with `held` lamports at every
    /// address. With none, it has no accounts and no transactions.
    fn node(slot: u64, late: i64, held: Option<u64>) -> String {
        use base64::Engine;
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let (mut request, mut chunk) = (Vec::new(), [0u8; 2048]);
                let asked: Value = loop {
                    if let Some(body) = request.windows(4).position(|four| four == b"\r\n\r\n")
                        && let Ok(asked) = serde_json::from_slice(&request[body + 4..])
                    {
                        break asked;
                    }
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => break Value::Null,
                        Ok(read) => request.extend_from_slice(&chunk[..read]),
                    }
                };
                let account = |lamports: u64, data: &[u8]| {
                    json!({ "lamports": lamports, "owner": text(&SYSTEM_PROGRAM), "executable": false,
                        "data": [base64::engine::general_purpose::STANDARD.encode(data), "base64"] })
                };
                let params = &asked["params"];
                let value = match asked["method"].as_str().unwrap_or("") {
                    "getAccountInfo" if params[0] == CLOCK => {
                        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64 - late;
                        account(1, &[slot.to_le_bytes(), [0; 8], [0; 8], [0; 8], time.to_le_bytes()].concat())
                    }
                    "getAccountInfo" => held.map_or(Value::Null, |held| account(held, &[])),
                    "getBalance" => json!(held.unwrap_or(0)),
                    "getMultipleAccounts" => json!(vec![held.map(|held| account(held, &[])); params[0].as_array().map_or(0, Vec::len)]),
                    "getSignatureStatuses" => json!([held.map(|_| json!({ "confirmationStatus": "finalized", "err": null }))]),
                    "getBlockHeight" => json!(slot),
                    other => panic!("the pretend service does not know {other}"),
                };
                let result = if asked["method"] == "getBlockHeight" { value } else { json!({ "context": { "slot": slot }, "value": value }) };
                let body = json!({ "jsonrpc": "2.0", "id": 1, "result": result }).to_string();
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        at
    }

    fn through(services: &[&String]) -> Solana {
        Solana::with(&services.iter().map(|at| at.as_str()).collect::<Vec<_>>(), None)
    }

    #[test]
    fn one_good_answer_is_enough() {
        let (good, gone, silent_too) = (node(1_000, 15, Some(7)), nowhere(), nowhere());
        for network in [through(&[&good, &gone, &silent_too]), through(&[&gone, &silent_too, &good])] {
            assert_eq!(network.balance(&[21; 32]).unwrap(), 7);
            assert_eq!(network.balances(&[[21; 32], [22; 32]]).unwrap(), [7, 7]);
            assert_eq!(network.account(&[21; 32]).unwrap().unwrap().lamports, 7);
        }
        // Over others that say it isn't there, or are behind.
        let (missing, behind) = (node(1_100, 15, None), node(1_000 - BEHIND_SLOTS, 75, Some(3)));
        let network = through(&[&missing, &behind, &good]);
        assert_eq!(network.balance(&[23; 32]).unwrap(), 7);
        assert_eq!(network.account(&[23; 32]).unwrap().unwrap().lamports, 7);
    }

    #[test]
    fn a_service_that_is_behind_does_not_count() {
        // By itself: against this computer's clock.
        let (behind, gone) = (node(1_000, BEHIND_SECONDS + 5, Some(7)), nowhere());
        let network = through(&[&behind, &gone]);
        for error in [network.balance(&[24; 32]).unwrap_err(), network.account(&[24; 32]).unwrap_err()] {
            assert_eq!(error.to_string(), NO_ANSWER);
        }
        // Next to another: against that one. What it still shows is gone,
        // and its "missing" doesn't make a second.
        let there = node(1_000 + BEHIND_SLOTS + 1, 15, None);
        assert_eq!(through(&[&behind, &there]).balance(&[25; 32]).unwrap(), 0);
        for old in [behind, node(1_000, 75, None)] {
            assert!(one_says_missing(&through(&[&old, &there]).account(&[25; 32]).unwrap_err()));
        }
    }

    #[test]
    fn missing_takes_a_second_service() {
        let (one, two, gone) = (node(1_000, 15, None), node(1_010, 15, None), nowhere());
        let error = through(&[&one, &gone]).account(&[26; 32]).unwrap_err();
        assert!(one_says_missing(&error));
        assert_eq!(error.to_string(), ONE_SAYS);
        assert_eq!(or_missing::<Account>(Err(error)).unwrap(), None);
        assert!(or_missing::<Account>(Err(anyhow!("anything else"))).is_err());
        assert_eq!(through(&[&one, &gone, &two]).account(&[26; 32]).unwrap(), None);
        // The only one there is needs no second.
        assert_eq!(through(&[&one]).account(&[26; 32]).unwrap(), None);
    }

    #[test]
    fn a_payment_never_landed_only_by_two_services_past_its_time() {
        let (one, two, early) = (node(1_000, 15, None), node(1_010, 15, None), node(900, 55, None));
        let (landed, gone) = (node(1_000, 15, Some(1)), nowhere());
        let says = |services: &[&String], last| through(services).never_landed("x", last).unwrap();
        assert!(says(&[&one, &gone, &two], 950));
        assert!(!says(&[&one, &gone], 950), "one service's word");
        assert!(!says(&[&one, &early], 950), "one of them isn't past its time");
        assert!(!says(&[&one, &two, &landed], 950), "one has it");
        assert!(!says(&[&one, &two], 1_005), "it can still land");
        assert!(says(&[&one], 950), "the only one there is");
    }

    #[test]
    fn a_busy_service_is_asked_again_within_seconds_when_no_other_answers() {
        let (busy, gone) = (busy_once(5), nowhere());
        let network = through(&[&busy, &gone]);
        assert!(network.balance(&[27; 32]).is_err(), "busy once");
        std::thread::sleep(BUSY_NEEDED + Duration::from_millis(200));
        assert_eq!(network.balance(&[27; 32]).unwrap(), 5);
    }

    #[test]
    fn mainnet_asks_only_the_free_services() {
        let network = Solana::mainnet();
        let bases: Vec<&str> = network.rpcs.iter().map(|rpc| rpc.base.as_str()).collect();
        assert_eq!(bases, MAINNET_PUBLIC);
        assert!(!bases.iter().any(|base| base.contains("orien.network")));
    }

    #[test]
    fn a_shown_balance_falls_back_to_the_last_service() {
        // The free services refuse (one can't be reached, one wants a paid
        // token): the backup at the end answers.
        let refusing = {
            use std::io::{Read, Write};
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let at = format!("http://{}", listener.local_addr().unwrap());
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { continue };
                    let mut chunk = [0u8; 2048];
                    let _ = stream.read(&mut chunk);
                    let _ = write!(stream, "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                }
            });
            at
        };
        let (gone, backup) = (nowhere(), service(Some(11)));
        let network = Solana::with(&[&gone, &refusing, &backup], None);
        assert_eq!(network.shown_balance(&[10; 32]).unwrap(), 11);
        // The one that couldn't be reached isn't waited on again for a while;
        // one that answered, even with a refusal, isn't rested.
        assert!(resting(&gone).is_some());
        assert!(resting(&refusing).is_none());
    }

    #[test]
    fn services_are_asked_at_the_same_time() {
        // Two services that take the call and never answer: the wait is one
        // service's patience, not one after the other.
        let (up, silent_one, silent_two) = (node(1_000, 15, Some(3)), service(None), service(None));
        let network = through(&[&up, &silent_one, &silent_two]);
        let asked = std::time::Instant::now();
        assert_eq!(network.balance(&[5; 32]).unwrap(), 3);
        assert!(asked.elapsed() < Duration::from_secs(18), "the silent services were waited on in turn: {:?}", asked.elapsed());
        // And they're then left alone: the next question is answered at once.
        let asked = std::time::Instant::now();
        assert_eq!(network.balance(&[6; 32]).unwrap(), 3);
        assert!(asked.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn a_transfer_is_laid_out_as_solana_expects() {
        let (payer, to) = (Keypair::from_secret(&[1; 32]), [9u8; 32]);
        let tx = transaction(&payer, &[], &[transfer(&payer.pubkey(), &to, 5)], [3; 32]).unwrap();
        // 1 signature, then the header: 1 signer, 0 read-only signed, 1 read-only (the System Program).
        assert_eq!(tx[0], 1);
        let message = &tx[65..];
        assert_eq!(&message[..3], &[1, 0, 1]);
        // Keys: payer, recipient, System Program.
        assert_eq!(message[3], 3);
        assert_eq!(&message[4..36], &payer.pubkey());
        assert_eq!(&message[36..68], &to);
        assert_eq!(&message[68..100], &SYSTEM_PROGRAM);
        assert_eq!(&message[100..132], &[3; 32]);
        // One instruction: program 2, accounts [0, 1], 12 bytes of data.
        assert_eq!(&message[132..137], &[1, 2, 2, 0, 1]);
        assert_eq!(message[137], 12);
        assert_eq!(&message[138..150], &[2, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0]);
        // The signature is the payer's, over the message.
        let signature = ed25519_dalek::Signature::from_bytes(tx[1..65].try_into().unwrap());
        assert!(ed25519_dalek::VerifyingKey::from_bytes(&payer.pubkey()).unwrap().verify_strict(message, &signature).is_ok());
    }

    #[test]
    fn a_missing_signer_is_caught() {
        let (payer, lock) = (Keypair::from_secret(&[1; 32]), Keypair::from_secret(&[2; 32]));
        let ix = create_account(&payer.pubkey(), &lock.pubkey(), 1, LOCK_LEN, &[5; 32]);
        assert!(transaction(&payer, &[], std::slice::from_ref(&ix), [0; 32]).is_err());
        assert!(transaction(&payer, &[&lock], &[ix], [0; 32]).is_ok());
    }

    #[test]
    fn a_lock_is_read_only_from_the_right_program() {
        let program = [7u8; 32];
        let mut data = vec![1u8];
        data.extend_from_slice(&[1; 32]);
        data.extend_from_slice(&[2; 32]);
        data.extend_from_slice(&[3; 32]);
        data.extend_from_slice(&1_800_000_000i64.to_le_bytes());
        data.extend_from_slice(&5u64.to_le_bytes());
        let account = Account { lamports: 99, owner: program, data, executable: false };
        let lock = Lock::read(&account, &program).unwrap();
        assert_eq!((lock.seller, lock.buyer, lock.deadline, lock.amount), ([2; 32], [3; 32], 1_800_000_000, 5));
        assert!(Lock::read(&account, &[8; 32]).is_none(), "another program's account");
        let mut unlocked = account.clone();
        unlocked.data[0] = 0;
        assert!(Lock::read(&unlocked, &program).is_none());
    }

    /// The real thing, on devnet: a lock, a wrong secret refused, the claim,
    /// and the secret read back from Solana. Pays with the test-network key.
    /// `cargo test -p orien-swap solana_devnet -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn solana_devnet() {
        let key = std::fs::read_to_string(std::env::var("HOME").unwrap() + "/.config/orien/solana-devnet.json").unwrap();
        let bytes: Vec<u8> = serde_json::from_str(&key).unwrap();
        let buyer = Keypair::from_secret(bytes[..32].try_into().unwrap());
        assert_eq!(buyer.pubkey().as_slice(), &bytes[32..64], "the key file's public half matches");
        let sol = Solana::devnet();
        let program = sol.lock_program.unwrap();
        let seller = Keypair::random();
        let wait = |signature: &str| {
            for _ in 0..60 {
                std::thread::sleep(Duration::from_millis(800));
                if sol.landed(signature).unwrap() >= Some(Landed::Confirmed) {
                    return;
                }
            }
            panic!("{signature} did not land");
        };

        let fund = transaction(&buyer, &[], &[transfer(&buyer.pubkey(), &seller.pubkey(), LAMPORTS_PER_SOL / 100)], sol.blockhash().unwrap()).unwrap();
        wait(&sol.send(&fund).unwrap());
        println!("funded the seller: {}", signature_of(&fund));

        let secret = [42u8; 32];
        let terms = Lock {
            hash: orien_ledger::types::lock_hash(&secret),
            seller: seller.pubkey(),
            buyer: buyer.pubkey(),
            deadline: sol.time().unwrap() + 600,
            amount: LAMPORTS_PER_SOL / 50,
            lamports: 0,
        };
        let at = Keypair::random();
        // A stranger sends the lock address a little first: it still locks.
        let early = transaction(&buyer, &[], &[transfer(&buyer.pubkey(), &at.pubkey(), sol.rent(0).unwrap())], sol.blockhash().unwrap()).unwrap();
        wait(&sol.send(&early).unwrap());
        let deposit = sol.rent(LOCK_LEN).unwrap();
        let locking = transaction(&buyer, &[&at], &lock(&program, &buyer.pubkey(), &at.pubkey(), &terms, deposit), sol.blockhash().unwrap()).unwrap();
        wait(&sol.send(&locking).unwrap());
        println!("locked: {}", signature_of(&locking));

        // Finalized before the seller trusts it.
        let mut found = None;
        for _ in 0..60 {
            std::thread::sleep(Duration::from_secs(1));
            if let Ok(Some(lock)) = sol.lock(&at.pubkey()) {
                found = Some(lock);
                break;
            }
        }
        let found = found.expect("the lock, finalized");
        assert_eq!((found.seller, found.buyer, found.amount, found.hash), (terms.seller, terms.buyer, terms.amount, terms.hash));

        let wrong = transaction(&buyer, &[], &[claim(&program, &at.pubkey(), &terms, &[1; 32])], sol.blockhash().unwrap()).unwrap();
        assert!(sol.send(&wrong).is_err(), "a wrong secret is refused before it lands");

        let before = sol.balance(&seller.pubkey()).unwrap();
        let claiming = transaction(&buyer, &[], &[claim(&program, &at.pubkey(), &terms, &secret)], sol.blockhash().unwrap()).unwrap();
        wait(&sol.send(&claiming).unwrap());
        println!("claimed: {}", signature_of(&claiming));
        std::thread::sleep(Duration::from_secs(11));
        assert_eq!(sol.balance(&seller.pubkey()).unwrap(), before + terms.amount);

        let mut read = None;
        for _ in 0..30 {
            if let Ok(Some(secret)) = sol.secret(&at.pubkey(), &terms.hash) {
                read = Some(secret);
                break;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        assert_eq!(read, Some(secret), "the buyer can read the secret back from Solana");
    }

    /// Each free service answers by itself, close enough to the clock to
    /// count (reads only): `cargo test -p orien-swap one_free_service -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn one_free_service_is_enough_on_mainnet() {
        let clock = address(CLOCK).unwrap();
        for public in MAINNET_PUBLIC {
            let network = through(&[&public.to_string(), &nowhere()]);
            let (slot, _) = network.account_seen(&clock).unwrap();
            println!("{public}: {} s behind", network.behind(slot).unwrap());
            assert!(network.account(&clock).unwrap().is_some());
            assert!(network.balance(&clock).unwrap() > 0);
            assert!(one_says_missing(&network.account(&Keypair::random().pubkey()).unwrap_err()));
        }
    }

    /// One small lock claimed and one refunded on the main network, paid
    /// by the deploy key: `cargo test -p orien-swap solana_mainnet -- --ignored`.
    #[test]
    #[ignore]
    fn solana_mainnet() {
        let key = std::fs::read_to_string(std::env::var("HOME").unwrap() + "/.config/orien/solana-mainnet-deployer.json").unwrap();
        let bytes: Vec<u8> = serde_json::from_str(&key).unwrap();
        let buyer = Keypair::from_secret(bytes[..32].try_into().unwrap());
        assert_eq!(buyer.pubkey().as_slice(), &bytes[32..64]);
        let sol = Solana::mainnet();
        let program = sol.lock_program.unwrap();
        let wait = |signature: &str| {
            for _ in 0..90 {
                std::thread::sleep(Duration::from_secs(1));
                if sol.landed(signature).unwrap_or(None) >= Some(Landed::Confirmed) {
                    return;
                }
            }
            panic!("{signature} did not land");
        };
        let deposit = sol.rent(LOCK_LEN).unwrap();
        let amount = 1_000_000; // 0.001 SOL, above the 0.00089 a new address needs
        let make = |seller: &Keypair, secret: &[u8; 32], seconds: i64| -> (Keypair, Lock) {
            let terms = Lock {
                hash: orien_ledger::types::lock_hash(secret),
                seller: seller.pubkey(),
                buyer: buyer.pubkey(),
                deadline: sol.time().unwrap() + seconds,
                amount,
                lamports: 0,
            };
            let at = Keypair::random();
            let tx = transaction(&buyer, &[&at], &lock(&program, &buyer.pubkey(), &at.pubkey(), &terms, deposit), sol.blockhash().unwrap()).unwrap();
            wait(&sol.send(&tx).unwrap());
            println!("locked: {}", signature_of(&tx));
            (at, terms)
        };
        let finalized = |at: &Keypair| {
            for _ in 0..60 {
                std::thread::sleep(Duration::from_secs(1));
                if let Ok(Some(found)) = sol.lock(&at.pubkey()) {
                    return found;
                }
            }
            panic!("the lock never finalized");
        };

        // Claimed with the secret: the seller is paid, the deposit comes back.
        let (seller, secret) = (Keypair::random(), [7u8; 32]);
        let (at, terms) = make(&seller, &secret, 600);
        let found = finalized(&at);
        assert_eq!((found.seller, found.buyer, found.amount, found.hash), (terms.seller, terms.buyer, terms.amount, terms.hash));
        let wrong = transaction(&buyer, &[], &[claim(&program, &at.pubkey(), &terms, &[1; 32])], sol.blockhash().unwrap()).unwrap();
        assert!(sol.send(&wrong).is_err(), "a wrong secret is refused");
        let early = transaction(&buyer, &[], &[refund(&program, &at.pubkey(), &terms)], sol.blockhash().unwrap()).unwrap();
        assert!(sol.send(&early).is_err(), "no refund before the deadline");
        let claiming = transaction(&buyer, &[], &[claim(&program, &at.pubkey(), &terms, &secret)], sol.blockhash().unwrap()).unwrap();
        wait(&sol.send(&claiming).unwrap());
        println!("claimed: {}", signature_of(&claiming));
        let mut read = None;
        for _ in 0..45 {
            std::thread::sleep(Duration::from_secs(2));
            if let Ok(Some(found)) = sol.secret(&at.pubkey(), &terms.hash) {
                read = Some(found);
                break;
            }
        }
        assert_eq!(read, Some(secret), "the secret can be read back");
        assert_eq!(sol.balance(&seller.pubkey()).unwrap(), amount, "the seller has exactly the amount");
        // The seller's 0.001 SOL back to the deploy key, leaving nothing.
        let home = transaction(&seller, &[], &[transfer(&seller.pubkey(), &buyer.pubkey(), amount - 5_000)], sol.blockhash().unwrap()).unwrap();
        wait(&sol.send(&home).unwrap());
        println!("seller's SOL home: {}", signature_of(&home));

        // Not claimed: refunded in full once the deadline passes.
        let (at, terms) = make(&Keypair::random(), &[8u8; 32], 30);
        finalized(&at);
        while sol.time().unwrap() < terms.deadline {
            std::thread::sleep(Duration::from_secs(3));
        }
        let back = transaction(&buyer, &[], &[refund(&program, &at.pubkey(), &terms)], sol.blockhash().unwrap()).unwrap();
        wait(&sol.send(&back).unwrap());
        println!("refunded: {}", signature_of(&back));
    }
}
