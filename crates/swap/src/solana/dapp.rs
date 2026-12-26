//! Transactions and messages a website asks the wallet's Solana address to
//! sign (through WalletConnect), such as a checkout paid in USDC or USDT.
//!
//! The website builds the transaction and nothing it says is trusted. It is
//! read here byte for byte, what is clearly dangerous is refused, and then
//! Solana runs it as a test: what the wallet and each of its token accounts
//! would hold afterwards is compared with what they hold now. Only those
//! exact bytes can then be signed, and only in the wallet's own place.
//!
//! Legacy, version 0 and version 1 transactions are read. Version 1
//! (SIMD-0385) can weigh more, names every account itself, and has its
//! signatures after the message rather than before it.
//!
//! A checkout may use a program of its own that this wallet can't read. That
//! is allowed, and judged by the test run alone, which [`Review::programs`]
//! lets the wallet say. A program can act differently later than in a test.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, VerifyingKey};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;

/// Every refusal, as the person sees it. Translated by its exact text.
pub const UNREADABLE: &str = "Orien cannot read this Solana request.";
pub const NOT_OURS: &str = "This request is for a different Solana address.";
pub const UNSIGNED: &str = "Another signature is missing. Start the payment again on the website.";
pub const NEVER_EXPIRES: &str = "This payment would never expire. Orien refused it.";
pub const CONTROL: &str = "This request would give someone else control of your wallet or tokens. Orien refused it.";
pub const REFUSED: &str = "Solana refused this payment in a test run. Nothing was sent.";
pub const MISMATCH: &str = "The test run did not match this payment. Nothing was sent.";
pub const LAPSED: &str = "This payment expired. Start it again on the website.";
pub const NO_FEE: &str = "You don't have enough SOL for the network fee.";
pub const HIGH_FEE: &str = "The network fee is too high. Orien refused it.";
pub const NO_SOL: &str = "Not enough SOL.";
pub const NO_USDC: &str = "Not enough USDC.";
pub const NO_USDT: &str = "Not enough USDT.";
pub const NO_TOKENS: &str = "Not enough tokens.";
pub const SILENT: &str = "Solana is not answering. Try again in a moment.";

/// The most a transaction can weigh on Solana, in bytes: version 1.
pub const MAX_WIRE: usize = 4096;
/// The same for legacy and version 0 transactions.
const MAX_OLDER_WIRE: usize = 1232;
/// How a version 1 transaction starts.
const VERSION_1: u8 = 0x81;
/// The most the network fee may be, priority fee included: 0.01 SOL.
const MAX_FEE: u64 = 10_000_000;
/// How much of an account is read: a token account, and what kind it is.
const HEAD: usize = 166;

const TOKEN_2022: &str = "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb";
const BUDGET: &str = "ComputeBudget111111111111111111111111111111";
const MEMOS: [&str; 2] = ["MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr", "Memo1UhkJRfHyvLMcVucJwxXeuD728EqVDDwQDxFMNo"];
const TABLES: &str = "AddressLookupTab1e1111111111111111111111111";
/// Their accounts can be the wallet's without showing in any balance.
const HOLDERS: [&str; 2] = ["Stake11111111111111111111111111111111111111", "BPFLoaderUpgradeab1e11111111111111111111111"];

type Checked<T> = std::result::Result<T, &'static str>;

fn known(text: &str) -> Pubkey {
    address(text).expect("a valid address")
}

fn is_token(program: &Pubkey) -> bool {
    *program == known(devnet_usdc::TOKEN) || *program == known(TOKEN_2022)
}

fn check(good: bool, otherwise: &'static str) -> Checked<()> {
    if good { Ok(()) } else { Err(otherwise) }
}

// ---- Reading the transaction ---------------------------------------------

struct Bytes<'a> {
    all: &'a [u8],
    at: usize,
}

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Checked<&'a [u8]> {
        let end = self.at.checked_add(count).ok_or(UNREADABLE)?;
        let found = self.all.get(self.at..end).ok_or(UNREADABLE)?;
        self.at = end;
        Ok(found)
    }

    fn byte(&mut self) -> Checked<u8> {
        Ok(self.take(1)?[0])
    }

    fn key(&mut self) -> Checked<Pubkey> {
        self.take(32)?.try_into().map_err(|_| UNREADABLE)
    }

    /// Solana's compact length, in its one shortest form: Solana refuses
    /// the others, so they are never what a real transaction holds.
    fn length(&mut self) -> Checked<usize> {
        let mut value = 0;
        for place in 0..3 {
            let byte = self.byte()?;
            check(!(place > 0 && byte == 0 || place == 2 && byte > 3), UNREADABLE)?;
            value |= usize::from(byte & 0x7f) << (7 * place);
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(UNREADABLE)
    }

    fn list(&mut self) -> Checked<&'a [u8]> {
        let count = self.length()?;
        self.take(count)
    }
}

/// One instruction, by the places of its program and accounts.
struct Step {
    program: usize,
    accounts: Vec<usize>,
    data: Vec<u8>,
}

/// Accounts named by their places in a table kept on Solana.
struct Table {
    at: Pubkey,
    writable: Vec<usize>,
    readonly: Vec<usize>,
}

struct Message {
    signers: usize,
    readonly_signers: usize,
    readonly_others: usize,
    /// The accounts the message itself names: signers first.
    keys: Vec<Pubkey>,
    blockhash: Pubkey,
    steps: Vec<Step>,
    tables: Vec<Table>,
    /// The priority fee a version 1 message names, in lamports. The others
    /// ask for theirs in an instruction.
    priority: u64,
}

impl Message {
    /// Reads a message of any known version that fills `bytes` exactly.
    fn read(bytes: &[u8]) -> Checked<Message> {
        if bytes.first() == Some(&VERSION_1) {
            let mut from = Bytes { all: bytes, at: 0 };
            let message = Message::version_1(&mut from)?;
            check(from.at == bytes.len(), UNREADABLE)?;
            return Ok(message);
        }
        Message::older(bytes)
    }

    /// Reads a version 1 message (SIMD-0385), which says itself how long it
    /// is. It has no tables, and sets the fee and limits in its head.
    fn version_1(from: &mut Bytes) -> Checked<Message> {
        check(from.byte()? == VERSION_1, UNREADABLE)?;
        let header = from.take(3)?;
        let [signers, readonly_signers, readonly_others] = [header[0], header[1], header[2]].map(usize::from);
        let mask = u32::from_le_bytes(from.take(4)?.try_into().map_err(|_| UNREADABLE)?);
        let blockhash = from.key()?;
        let (count, named) = (usize::from(from.byte()?), usize::from(from.byte()?));
        // Solana allows none, which only pays a fee. No website needs that.
        check((1..=64).contains(&count) && named <= 64 && signers <= 12, UNREADABLE)?;
        check(readonly_signers < signers && signers + readonly_others <= named, UNREADABLE)?;
        let keys = (0..named).map(|_| from.key()).collect::<Checked<Vec<_>>>()?;
        // Bits 0 and 1 together are the priority fee, then come the compute,
        // loaded data and heap limits. Solana knows no others yet.
        check(mask < 32 && matches!(mask & 3, 0 | 3), UNREADABLE)?;
        let priority = if mask & 3 == 3 { number(from.take(8)?) } else { 0 };
        for bit in [4, 8, 16] {
            if mask & bit != 0 {
                let value = u32::from_le_bytes(from.take(4)?.try_into().map_err(|_| UNREADABLE)?);
                check(bit != 16 || value % 1024 == 0 && (32 * 1024..=256 * 1024).contains(&value), UNREADABLE)?;
            }
        }
        let heads = from.take(4 * count)?;
        let mut steps = Vec::new();
        for head in heads.chunks_exact(4) {
            let accounts = places(from.take(head[1].into())?);
            let data = from.take(u16::from_le_bytes([head[2], head[3]]).into())?.to_vec();
            steps.push(Step { program: head[0].into(), accounts, data });
        }
        check(steps.iter().all(|s| (1..named).contains(&s.program) && s.accounts.iter().all(|&a| a < named)), UNREADABLE)?;
        Ok(Message { signers, readonly_signers, readonly_others, keys, blockhash, steps, tables: Vec::new(), priority })
    }

    /// Reads a legacy or version 0 message.
    fn older(bytes: &[u8]) -> Checked<Message> {
        let mut from = Bytes { all: bytes, at: 0 };
        let first = *bytes.first().ok_or(UNREADABLE)?;
        let versioned = first & 0x80 != 0;
        if versioned {
            // 0x80 is version 0. Later ones than 1 aren't known here.
            check(from.byte()? == 0x80, UNREADABLE)?;
        }
        let header = from.take(3)?;
        let [signers, readonly_signers, readonly_others] = [header[0], header[1], header[2]].map(usize::from);
        let count = from.length()?;
        // The first signer pays the fee, so it can't be read-only.
        check(readonly_signers < signers && signers + readonly_others <= count, UNREADABLE)?;
        let keys = (0..count).map(|_| from.key()).collect::<Checked<Vec<_>>>()?;
        let blockhash = from.key()?;
        let count = from.length()?;
        check(count > 0, UNREADABLE)?;
        let mut steps = Vec::new();
        for _ in 0..count {
            steps.push(Step { program: from.byte()?.into(), accounts: places(from.list()?), data: from.list()?.to_vec() });
        }
        let mut tables = Vec::new();
        if versioned {
            for _ in 0..from.length()? {
                let table = Table { at: from.key()?, writable: places(from.list()?), readonly: places(from.list()?) };
                check(!(table.writable.is_empty() && table.readonly.is_empty()), UNREADABLE)?;
                tables.push(table);
            }
        }
        check(from.at == bytes.len(), UNREADABLE)?;
        let total = keys.len() + tables.iter().map(|t| t.writable.len() + t.readonly.len()).sum::<usize>();
        check(total <= 256, UNREADABLE)?;
        // A program is never the fee payer and never comes from a table.
        check(steps.iter().all(|s| (1..keys.len()).contains(&s.program) && s.accounts.iter().all(|&a| a < total)), UNREADABLE)?;
        Ok(Message { signers, readonly_signers, readonly_others, keys, blockhash, steps, tables, priority: 0 })
    }

    /// Every account and whether it can change, with the tables' (`found`,
    /// in order) filled in: the message's own, then all the tables' writable
    /// ones, then all their read-only ones.
    fn accounts(&self, found: &[Option<Account>]) -> Checked<Vec<(Pubkey, bool)>> {
        let writable = |i: usize| if i < self.signers { i < self.signers - self.readonly_signers } else { i < self.keys.len() - self.readonly_others };
        let mut all: Vec<(Pubkey, bool)> = self.keys.iter().enumerate().map(|(i, key)| (*key, writable(i))).collect();
        check(found.len() == self.tables.len(), UNREADABLE)?;
        for changes in [true, false] {
            for (table, account) in self.tables.iter().zip(found) {
                let listed = account.as_ref().filter(|a| a.owner == known(TABLES)).and_then(|a| table_list(&a.data)).ok_or(UNREADABLE)?;
                for &place in if changes { &table.writable } else { &table.readonly } {
                    let key = listed.get(place * 32..place * 32 + 32).ok_or(UNREADABLE)?;
                    all.push((key.try_into().map_err(|_| UNREADABLE)?, changes));
                }
            }
        }
        // Solana refuses an account named twice.
        let mut seen = HashSet::new();
        check(all.iter().all(|(key, _)| seen.insert(*key)), UNREADABLE)?;
        Ok(all)
    }
}

fn places(bytes: &[u8]) -> Vec<usize> {
    bytes.iter().map(|&b| b.into()).collect()
}

/// The addresses in a lookup table's data, after its 56-byte head.
fn table_list(data: &[u8]) -> Option<&[u8]> {
    let list = data.get(56..)?;
    (data[..4] == [1, 0, 0, 0] && list.len() % 32 == 0).then_some(list)
}

/// A whole transaction: its message, and where its signatures go.
struct Transaction {
    message: Message,
    /// What every signature covers, the version byte included.
    bytes: Range<usize>,
    /// Where the signatures start: before the message, or after it in
    /// version 1.
    signatures: usize,
}

impl Transaction {
    /// Reads a transaction that fills `wire` exactly.
    fn read(wire: &[u8]) -> Checked<Transaction> {
        let mut from = Bytes { all: wire, at: 0 };
        if wire.first() == Some(&VERSION_1) {
            check(wire.len() <= MAX_WIRE, UNREADABLE)?;
            let message = Message::version_1(&mut from)?;
            let end = from.at;
            from.take(64 * message.signers)?;
            check(from.at == wire.len(), UNREADABLE)?;
            return Ok(Transaction { message, bytes: 0..end, signatures: end });
        }
        check(wire.len() <= MAX_OLDER_WIRE, UNREADABLE)?;
        let count = from.length()?;
        let signatures = from.at;
        from.take(count.checked_mul(64).ok_or(UNREADABLE)?)?;
        let bytes = from.at..wire.len();
        let message = Message::older(&wire[bytes.clone()])?;
        check(message.signers == count, UNREADABLE)?;
        Ok(Transaction { message, bytes, signatures })
    }

    /// Whether the signature at `place` is there and good.
    fn signed(&self, wire: &[u8], place: usize) -> bool {
        let at = self.signatures + 64 * place;
        let signature = wire.get(at..at + 64).and_then(|s| Signature::from_slice(s).ok());
        signature.zip(VerifyingKey::from_bytes(&self.message.keys[place]).ok()).is_some_and(|(signature, key)| key.verify_strict(&wire[self.bytes.clone()], &signature).is_ok())
    }

    /// The wallet's place among those asked to sign. When the transaction is
    /// to be sent (`send`), every other signature must already be good.
    fn place(&self, wire: &[u8], wallet: &Pubkey, send: bool) -> Checked<usize> {
        let signers = &self.message.keys[..self.message.signers];
        let place = signers.iter().position(|key| key == wallet).ok_or(NOT_OURS)?;
        check(!send || (0..signers.len()).all(|i| i == place || self.signed(wire, i)), UNSIGNED)?;
        Ok(place)
    }
}

// ---- What each instruction does ------------------------------------------

enum Act {
    /// SOL from one address to another.
    Sol { from: Pubkey, to: Pubkey, units: u64 },
    /// Tokens from one token account to another.
    Token { from: Pubkey, to: Pubkey, mint: Option<Pubkey>, by: Pubkey, units: u64 },
    /// A new token account, for `owner`.
    Open { payer: Pubkey, account: Pubkey, owner: Pubkey },
    Memo(String),
    /// Only sets the fee and the like.
    Nothing,
    /// Not read here: judged by the test run alone.
    Unknown(Pubkey),
}

fn number(bytes: &[u8]) -> u64 {
    u64::from_le_bytes(bytes.try_into().expect("8 bytes"))
}

/// What one instruction does, or why it is refused outright. `ours` says
/// whether a token account belongs to `wallet`.
fn act(program: Pubkey, accounts: &[Pubkey], data: &[u8], wallet: &Pubkey, ours: impl Fn(&Pubkey) -> bool) -> Checked<Act> {
    if program == SYSTEM_PROGRAM {
        let kind = data.get(..4).map(|k| u32::from_le_bytes(k.try_into().expect("4 bytes")));
        match (kind, accounts) {
            (Some(2), [from, to, ..]) if data.len() == 12 => return Ok(Act::Sol { from: *from, to: *to, units: number(&data[4..]) }),
            // A durable nonce: once signed, it could be sent at any time.
            (Some(4), _) => return Err(NEVER_EXPIRES),
            // Assign, Allocate and both with a seed, on the wallet itself.
            (Some(1 | 8 | 9 | 10), [who, ..]) if who == wallet => return Err(CONTROL),
            _ => {}
        }
    } else if is_token(&program) {
        match (data.first(), accounts) {
            (Some(3), [from, to, by, ..]) if data.len() == 9 => {
                return Ok(Act::Token { from: *from, to: *to, mint: None, by: *by, units: number(&data[1..]) });
            }
            (Some(12), [from, mint, to, by, ..]) if data.len() == 10 => {
                return Ok(Act::Token { from: *from, to: *to, mint: Some(*mint), by: *by, units: number(&data[1..9]) });
            }
            // Approve, ApproveChecked, SetAuthority.
            (Some(4 | 6 | 13), [account, others @ ..]) if ours(account) || others.contains(wallet) => return Err(CONTROL),
            // CloseAccount, with what is left in it going to someone else.
            (Some(9), [account, to, by @ ..]) if (ours(account) || by.contains(wallet)) && to != wallet => return Err(CONTROL),
            _ => {}
        }
    } else if program == known(devnet_usdc::ASSOCIATED) {
        if let ([] | [0] | [1], [payer, account, owner, _, _, token, ..]) = (data, accounts)
            && is_token(token)
        {
            return Ok(Act::Open { payer: *payer, account: *account, owner: *owner });
        }
    } else if program == known(BUDGET) {
        return Ok(Act::Nothing);
    } else if MEMOS.iter().any(|memo| program == known(memo)) {
        return Ok(Act::Memo(one_line(&String::from_utf8_lossy(data))));
    }
    Ok(Act::Unknown(program))
}

/// `text` on a single line with nothing hidden in it, so a memo can't pass
/// for another line of the review.
fn one_line(text: &str) -> String {
    let hidden = |c: char| {
        c.is_control() || c.is_whitespace() || matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
    };
    text.split(hidden).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

// ---- What the wallet holds -----------------------------------------------

/// A token account.
#[derive(Clone, PartialEq)]
struct Held {
    program: Pubkey,
    mint: Pubkey,
    owner: Pubkey,
    units: u64,
    /// Who else may spend from it, and how much.
    delegate: Option<(Pubkey, u64)>,
    /// Who else may close it.
    closer: Option<Pubkey>,
    /// It holds wrapped SOL: its units are part of its lamports.
    native: bool,
}

impl Held {
    fn read(account: &Account) -> Option<Held> {
        let data = &account.data;
        // Longer ones say what they are: 2 is a token account.
        if !is_token(&account.owner) || data.len() < 165 || data[108] == 0 || (data.len() > 165 && data[165] != 2) {
            return None;
        }
        let key = |at: usize| -> Pubkey { data[at..at + 32].try_into().expect("32 bytes") };
        let set = |at: usize| data[at..at + 4] != [0; 4];
        Some(Held {
            program: account.owner,
            mint: key(0),
            owner: key(32),
            units: number(&data[64..72]),
            delegate: set(72).then(|| (key(76), number(&data[121..129]))),
            closer: set(129).then(|| key(133)),
            native: set(109),
        })
    }
}

/// Whether `wallet` may issue or freeze a token, by its mint account.
fn issues(account: &Account, wallet: &Pubkey) -> [bool; 2] {
    let named = |at: usize| account.data.get(at..at + 36).is_some_and(|d| d[..4] == [1, 0, 0, 0] && d[4..] == wallet[..]);
    [named(0), named(46)]
}

/// What an account of `mint` is a payment in: none is SOL.
pub type Coin = Option<Pubkey>;

/// A transaction that passed every check, and what it does to the wallet.
pub struct Review {
    wallet: Pubkey,
    wire: Vec<u8>,
    message: Range<usize>,
    /// Where the signatures start, and the wallet's own.
    signatures: usize,
    slot: usize,
    pub blockhash: Pubkey,
    /// The network fee the wallet pays, in lamports: none when a sponsor does.
    pub fee: u64,
    /// What the wallet gains (or, below zero, pays) of each coin, in its
    /// smallest units, without the fee and the deposits below.
    pub changes: Vec<(Coin, i128)>,
    /// What the wallet puts down for each token account it opens, in lamports.
    pub deposits: Vec<u64>,
    /// The wallets it plainly pays, each once.
    pub paid: Vec<Pubkey>,
    /// The one wallet that gets everything it pays, if that is known.
    pub recipient: Option<Pubkey>,
    /// Programs this wallet can't read, each once.
    pub programs: Vec<Pubkey>,
    pub memos: Vec<String>,
}

impl Review {
    /// The reviewed transaction with the wallet's signature in its place.
    /// Every other byte is as the website gave it.
    pub fn signed(&self, signer: &Keypair) -> Checked<Signed> {
        check(signer.pubkey() == self.wallet, NOT_OURS)?;
        let signature = signer.sign(&self.wire[self.message.clone()]);
        let mut wire = self.wire.clone();
        wire[self.slot..self.slot + 64].copy_from_slice(&signature);
        let id = text(&wire[self.signatures..self.signatures + 64]);
        Ok(Signed { signature: text(&signature), id, wire })
    }
}

pub struct Signed {
    /// The wallet's own signature, as base58.
    pub signature: String,
    /// The transaction's ID: the fee payer's signature, which is a
    /// sponsor's when one pays the fee.
    pub id: String,
    pub wire: Vec<u8>,
}

/// Reads `wire` and has Solana run it as a test. With `send`, it must be
/// ready to go out once the wallet signs.
pub fn review(network: &Solana, wallet: Pubkey, wire: &[u8], send: bool) -> Checked<Review> {
    let transaction = Transaction::read(wire)?;
    let place = transaction.place(wire, &wallet, send)?;
    check(place > 0 || transaction.message.priority <= MAX_FEE, HIGH_FEE)?;
    let mut answer = Err(SILENT);
    for attempt in 0..2 {
        if attempt > 0 {
            // Money moved between two reads, or a service was a little behind.
            std::thread::sleep(Duration::from_millis(400));
        }
        let lapsed = Cell::new(false);
        // A service that doesn't know the blockhash may only be behind.
        let found = network.first(|rpc| match judge(rpc, wallet, wire, &transaction, place)? {
            Err(LAPSED) => {
                lapsed.set(true);
                bail!(LAPSED)
            }
            answer => Ok(answer),
        });
        answer = found.unwrap_or(Err(if lapsed.get() { LAPSED } else { SILENT }));
        if !matches!(answer, Err(LAPSED | SILENT | MISMATCH)) {
            break;
        }
    }
    answer
}

/// The accounts one service holds, by one request, and the slot they are from.
fn read_accounts(rpc: &Rpc, who: &[Pubkey], head: bool) -> Result<(u64, Vec<Option<Account>>)> {
    if who.is_empty() {
        return Ok((0, Vec::new()));
    }
    let mut options = json!({ "commitment": "confirmed", "encoding": "base64" });
    if head {
        options["dataSlice"] = json!({ "offset": 0, "length": HEAD });
    }
    let names: Vec<String> = who.iter().map(|key| text(key)).collect();
    let found = rpc.call("getMultipleAccounts", json!([names, options]), None)?;
    let values = found["value"].as_array().filter(|v| v.len() == who.len()).context("no accounts")?;
    Ok((slot_of(&found), values.iter().map(|v| rpc.account_in(v)).collect::<Result<_>>()?))
}

/// The checks one service's answers allow. An error when it doesn't answer.
fn judge(rpc: &Rpc, wallet: Pubkey, wire: &[u8], transaction: &Transaction, place: usize) -> Result<Checked<Review>> {
    let pays_fee = place == 0;
    let message = &transaction.message;
    let tables: Vec<Pubkey> = message.tables.iter().map(|t| t.at).collect();
    let accounts = match message.accounts(&read_accounts(rpc, &tables, false)?.1) {
        Ok(accounts) => accounts,
        Err(problem) => return Ok(Err(problem)),
    };
    // What can change, the wallet first.
    let others: Vec<Pubkey> = accounts.iter().filter(|(key, writable)| *writable && *key != wallet).map(|(key, _)| *key).collect();
    if others.len() > 99 {
        return Ok(Err(UNREADABLE));
    }
    let (slot, before) = read_accounts(rpc, &[&[wallet], &others[..]].concat(), true)?;
    let mut before: HashMap<Pubkey, Account> = std::iter::once(wallet).chain(others.iter().copied()).zip(before).filter_map(|(key, a)| Some((key, a?))).collect();
    let acts = match acts(message, &accounts, &wallet, &before) {
        Ok(acts) => acts,
        Err(problem) => return Ok(Err(problem)),
    };

    // Programs' own accounts can be large, and none of them is the wallet's.
    let watched: Vec<Pubkey> = std::iter::once(wallet)
        .chain(others.into_iter().filter(|key| before.get(key).is_none_or(|a| a.owner == SYSTEM_PROGRAM || is_token(&a.owner))))
        .collect();
    let names: Vec<String> = watched.iter().map(|key| text(key)).collect();
    let answer = rpc.call(
        "simulateTransaction",
        json!([STANDARD.encode(wire), {
            "sigVerify": false, "replaceRecentBlockhash": false, "commitment": "confirmed", "encoding": "base64", "minContextSlot": slot,
            "accounts": { "encoding": "base64", "addresses": names },
        }]),
        None,
    )?;
    let value = &answer["value"];
    let error = value.get("err").context("no test run")?;
    if !error.is_null() {
        return Ok(Err(reason(value, &accounts, &acts, &wallet, pays_fee, &before)));
    }
    let after = value["accounts"].as_array().filter(|a| a.len() == watched.len()).context("no accounts after the test run")?;
    let after: HashMap<Pubkey, Account> = watched
        .iter()
        .zip(after)
        .filter_map(|(key, account)| rpc.account_in(account).map(|a| Some((*key, a.filter(|a| a.lamports > 0)?))).transpose())
        .collect::<Result<_>>()?;
    // Newer services say what each account held as the test began: exact,
    // where the read above can be a moment older.
    if let Some(began) = value["preBalances"].as_array().filter(|b| b.len() == accounts.len()) {
        for ((key, _), held) in accounts.iter().zip(began) {
            if let (Some(account), Some(held)) = (before.get_mut(key), held.as_u64()) {
                account.lamports = held;
            }
        }
    }
    for row in value["preTokenBalances"].as_array().into_iter().flatten() {
        let key = row["accountIndex"].as_u64().and_then(|i| accounts.get(usize::try_from(i).ok()?)).map(|(key, _)| key);
        let units = row["uiTokenAmount"]["amount"].as_str().and_then(|n| n.parse::<u64>().ok());
        let (Some(key), Some(units)) = (key, units) else { bail!("an unclear token balance") };
        match before.get_mut(key) {
            Some(account) if Held::read(account).is_some() => account.data[64..72].copy_from_slice(&units.to_le_bytes()),
            // Opened between the two reads: read both again.
            _ if watched.contains(key) => return Ok(Err(MISMATCH)),
            _ => {}
        }
    }

    let fee = if !pays_fee {
        0
    } else if let Some(fee) = value["fee"].as_u64() {
        fee
    } else {
        let encoded = STANDARD.encode(&wire[transaction.bytes.clone()]);
        rpc.call("getFeeForMessage", json!([encoded, { "commitment": "confirmed" }]), None)?["value"].as_u64().context("no fee")?
    };
    anyhow::ensure!(!pays_fee || fee >= message.priority, "a fee below the priority fee");
    // The deposit of each account the wallet may be opening.
    let mut rents = HashMap::new();
    for act in &acts {
        if let Act::Open { account, .. } = act
            && let Some(opened) = after.get(account)
        {
            let rent = rpc.call("getMinimumBalanceForRentExemption", json!([opened.data.len()]), Some(Duration::from_secs(3600)))?;
            rents.insert(*account, rent.as_u64().context("no rent")?);
        }
    }
    Ok(outcome(&wallet, &acts, &watched, &before, &after, fee, &rents).map(|found| Review {
        wallet,
        wire: wire.to_vec(),
        message: transaction.bytes.clone(),
        signatures: transaction.signatures,
        slot: transaction.signatures + 64 * place,
        blockhash: message.blockhash,
        ..found
    }))
}

/// What every instruction does, once none is refused.
fn acts(message: &Message, accounts: &[(Pubkey, bool)], wallet: &Pubkey, before: &HashMap<Pubkey, Account>) -> Checked<Vec<Act>> {
    // Accounts the wallet controls whose loss no balance would show: staked
    // SOL, programs, and SOL kept in a nonce account.
    let holders = HOLDERS.map(known);
    let hidden = |account: &Account| {
        (account.owner == SYSTEM_PROGRAM || holders.contains(&account.owner)) && account.data.windows(32).any(|part| part == wallet)
    };
    check(!before.iter().any(|(key, account)| key != wallet && hidden(account)), CONTROL)?;
    let ours = |key: &Pubkey| before.get(key).and_then(Held::read).is_some_and(|held| held.owner == *wallet);
    message
        .steps
        .iter()
        .map(|step| {
            let named: Vec<Pubkey> = step.accounts.iter().map(|&i| accounts[i].0).collect();
            act(accounts[step.program].0, &named, &step.data, wallet, ours)
        })
        .collect()
}

/// Why Solana refused the test run, in the words that fit best: more than
/// that it did only where it is sure.
fn reason(run: &Value, accounts: &[(Pubkey, bool)], acts: &[Act], wallet: &Pubkey, pays_fee: bool, before: &HashMap<Pubkey, Account>) -> &'static str {
    let error = &run["err"];
    match error.as_str() {
        Some("BlockhashNotFound") => return LAPSED,
        Some("InsufficientFundsForFee" | "AccountNotFound") if pays_fee => return NO_FEE,
        _ => {}
    }
    let short = error["InsufficientFundsForRent"]["account_index"].as_u64().and_then(|i| accounts.get(usize::try_from(i).ok()?));
    if short.is_some_and(|(key, _)| key == wallet) {
        return NO_SOL;
    }
    let coin = |mint: &Pubkey| match text(mint).as_str() {
        MAINNET_USDC => NO_USDC,
        devnet_usdc::MAINNET_USDT => NO_USDT,
        _ => NO_TOKENS,
    };
    let held = |key: &Pubkey| before.get(key).and_then(Held::read);
    if acts.iter().any(|act| matches!(act, Act::Unknown(_))) {
        // A checkout's own program, which says no more than what the token
        // and System programs log.
        let logged = |words: &str| run["logs"].as_array().into_iter().flatten().filter_map(Value::as_str).any(|line| line.to_lowercase().replace(' ', "").contains(words));
        let own = |mint: &str| devnet_usdc::associated(*wallet, known(mint), known(devnet_usdc::TOKEN), known(devnet_usdc::ASSOCIATED)).ok();
        let empty: Vec<&str> = [MAINNET_USDC, devnet_usdc::MAINNET_USDT]
            .into_iter()
            .filter(|mint| own(mint).is_some_and(|own| accounts.contains(&(own, true)) && held(&own).is_none_or(|h| h.units == 0)))
            .collect();
        return match empty[..] {
            [mint] if logged("insufficientfunds") => coin(&known(mint)),
            _ if pays_fee && logged("insufficientlamports") => NO_SOL,
            _ => REFUSED,
        };
    }
    // Every instruction was read: the amounts themselves say.
    let mut needed: HashMap<Pubkey, i128> = HashMap::new();
    let (mut spent, mut opens) = (0_i128, false);
    for act in acts {
        match act {
            Act::Token { from, to, units, .. } => {
                *needed.entry(*from).or_default() += i128::from(*units);
                *needed.entry(*to).or_default() -= i128::from(*units);
            }
            Act::Sol { from, to, units } if from == wallet && to != wallet => spent += i128::from(*units),
            Act::Open { payer, account, .. } if payer == wallet => opens |= held(account).is_none(),
            _ => {}
        }
    }
    for act in acts {
        let Act::Token { from, mint, by, .. } = act else { continue };
        let source = held(from);
        let (owner, units) = source.as_ref().map_or((*by, 0), |h| (h.owner, h.units));
        if owner == *wallet
            && needed[from] > i128::from(units)
            && let Some(mint) = mint.or(source.map(|h| h.mint))
        {
            return coin(&mint);
        }
    }
    if spent > before.get(wallet).map_or(0, |a| i128::from(a.lamports)) {
        return NO_SOL;
    }
    // One of the wallet's own transfers or deposits ran out of SOL.
    let failed = error["InstructionError"][0].as_u64().and_then(|i| acts.get(usize::try_from(i).ok()?));
    let ran_out = error["InstructionError"][1]["Custom"] == 1;
    match failed {
        Some(Act::Open { payer, .. }) if ran_out && payer == wallet => NO_SOL,
        Some(Act::Sol { from, .. }) if ran_out && from == wallet => if opens || !pays_fee { NO_SOL } else { NO_FEE },
        _ => REFUSED,
    }
}

/// What the test run did to the wallet, once none of it is refused. The
/// transaction itself is filled in by the caller.
fn outcome(wallet: &Pubkey, acts: &[Act], watched: &[Pubkey], before: &HashMap<Pubkey, Account>, after: &HashMap<Pubkey, Account>, fee: u64, rents: &HashMap<Pubkey, u64>) -> Checked<Review> {
    check(fee <= MAX_FEE, HIGH_FEE)?;
    // The wallet stays an ordinary wallet.
    let plain = |all: &HashMap<Pubkey, Account>| all.get(wallet).is_none_or(|a| a.owner == SYSTEM_PROGRAM && a.data.is_empty() && !a.executable);
    check(plain(before) && plain(after), CONTROL)?;
    let lamports = |all: &HashMap<Pubkey, Account>, key: &Pubkey| all.get(key).map_or(0, |a| i128::from(a.lamports));

    // Its token accounts stay its own, with nobody else newly let in.
    let mut changes: BTreeMap<Coin, i128> = BTreeMap::new();
    let mut moved: HashMap<Pubkey, (i128, Pubkey)> = HashMap::new();
    let mut closed = 0_i128;
    for key in watched.iter().filter(|key| *key != wallet) {
        let (was, is) = (before.get(key).and_then(Held::read), after.get(key).and_then(Held::read));
        let was = was.filter(|h| h.owner == *wallet);
        let change = match (&was, &is) {
            (Some(was), Some(is)) => {
                check(is.owner == *wallet && is.mint == was.mint && is.program == was.program && is.closer == was.closer, CONTROL)?;
                let kept = |new: &(Pubkey, u64)| was.delegate.is_some_and(|old| old.0 == new.0 && new.1 <= old.1);
                check(is.delegate.as_ref().is_none_or(kept), CONTROL)?;
                i128::from(is.units) - i128::from(was.units)
            }
            (Some(was), None) => {
                check(after.get(key).is_none_or(|a| a.owner == SYSTEM_PROGRAM && a.data.is_empty()), CONTROL)?;
                // Closed: its deposit counts as paid unless it came back.
                closed += lamports(before, key) - if was.native { i128::from(was.units) } else { 0 };
                -i128::from(was.units)
            }
            (None, Some(is)) if is.owner == *wallet => {
                check(is.delegate.is_none() && is.closer.is_none(), CONTROL)?;
                i128::from(is.units)
            }
            _ => {
                if let Some(mint) = before.get(key).filter(|a| is_token(&a.owner)) {
                    let still = after.get(key).map_or([false; 2], |a| issues(a, wallet));
                    check(issues(mint, wallet).iter().zip(still).all(|(was, is)| !was || is), CONTROL)?;
                }
                continue;
            }
        };
        let held = is.or(was).ok_or(MISMATCH)?;
        moved.insert(*key, (change, held.program));
        *changes.entry(Some(held.mint)).or_default() += change;
    }

    // What the instructions themselves say.
    let owner = |key: &Pubkey| {
        let [was, is] = [before, after].map(|all| all.get(key).and_then(Held::read).map(|h| h.owner));
        match (was, is) {
            (Some(was), Some(is)) if was != is => Err(MISMATCH),
            // One opened and closed again, as a swap does with wrapped SOL.
            (None, None) => Ok(acts.iter().find_map(|act| match act {
                Act::Open { account, owner, .. } if account == key => Some(*owner),
                _ => None,
            })),
            (was, is) => Ok(is.or(was)),
        }
    };
    let (mut said_sol, mut said): (i128, HashMap<Pubkey, i128>) = (0, HashMap::new());
    let (mut paid, mut programs, mut memos): (Vec<Pubkey>, Vec<Pubkey>, Vec<String>) = Default::default();
    let mut to_paid: BTreeMap<Coin, i128> = BTreeMap::new();
    let mut opened: Vec<(Pubkey, Pubkey)> = Vec::new();
    let mut pay = |who: Pubkey, coin: Coin, units: u64| {
        if !paid.contains(&who) {
            paid.push(who);
        }
        *to_paid.entry(coin).or_default() += i128::from(units);
    };
    for act in acts {
        match act {
            Act::Sol { from, to, units } => {
                if from != to && from == wallet {
                    said_sol -= i128::from(*units);
                    let who = owner(to)?.unwrap_or(*to);
                    if who != *wallet {
                        pay(who, None, *units);
                    }
                } else if from != to && to == wallet {
                    said_sol += i128::from(*units);
                }
            }
            Act::Token { from, to, units, .. } => {
                *said.entry(*from).or_default() -= i128::from(*units);
                *said.entry(*to).or_default() += i128::from(*units);
                if owner(from)? == Some(*wallet) {
                    let who = owner(to)?.ok_or(MISMATCH)?;
                    if who != *wallet {
                        let held = before.get(from).or(after.get(from)).and_then(Held::read).ok_or(MISMATCH)?;
                        pay(who, Some(held.mint), *units);
                    }
                }
            }
            Act::Open { payer, account, .. } => {
                let new = before.get(account).and_then(Held::read).is_none() && after.get(account).and_then(Held::read).is_some();
                if new && !opened.iter().any(|(_, a)| a == account) {
                    opened.push((*payer, *account));
                }
            }
            Act::Memo(memo) if !memo.is_empty() => memos.push(memo.clone()),
            Act::Unknown(program) if !programs.contains(program) => programs.push(*program),
            Act::Memo(_) | Act::Unknown(_) | Act::Nothing => {}
        }
    }
    // The deposit is what the account needed and didn't already have. Never
    // more than Solana asks for: anything above that is a payment.
    let mut deposits = Vec::new();
    for (payer, account) in &opened {
        let sent: i128 = acts
            .iter()
            .map(|act| match act {
                Act::Sol { to, units, .. } if to == account => i128::from(*units),
                _ => 0,
            })
            .sum();
        let most = i128::from(*rents.get(account).ok_or(MISMATCH)?);
        let put = (lamports(after, account) - lamports(before, account) - sent).clamp(0, most);
        if payer == wallet && put > 0 {
            deposits.push(u64::try_from(put).map_err(|_| MISMATCH)?);
        }
    }
    let put_down: i128 = deposits.iter().map(|d| i128::from(*d)).sum();
    let sol = lamports(after, wallet) - lamports(before, wallet) + i128::from(fee) + put_down;

    // When every instruction was read, the test must have done just that.
    if programs.is_empty() {
        check(sol == said_sol && closed == 0, MISMATCH)?;
        for (key, (change, program)) in &moved {
            let said = said.get(key).copied().unwrap_or(0);
            // A Token-2022 mint can keep a fee out of what arrives.
            let less = *program == known(TOKEN_2022) && (0..=said).contains(change);
            check(*change == said || less, MISMATCH)?;
        }
    }
    changes.insert(None, sol - closed);
    changes.retain(|_, units| *units != 0);
    // A lone wallet paid counts as the recipient only if all of it goes there.
    let whole = |(coin, units): (&Coin, &i128)| *units > 0 || to_paid.get(coin) == Some(&-units);
    let recipient = match paid[..] {
        [who] if changes.iter().all(whole) => Some(who),
        _ => None,
    };
    Ok(Review {
        wallet: *wallet,
        wire: Vec::new(),
        message: 0..0,
        signatures: 0,
        slot: 0,
        blockhash: [0; 32],
        fee,
        changes: changes.into_iter().collect(),
        deposits,
        paid,
        recipient,
        programs,
        memos,
    })
}

// ---- Messages ------------------------------------------------------------

/// The text of a base58 message of at most `most` bytes. Refused when it
/// isn't text, or when Solana could take its signature for a transaction's.
pub fn message_text(encoded: &str, most: usize) -> Checked<String> {
    // Base58 is at most 1.4 characters a byte.
    check(encoded.len() <= most * 7 / 5 + 1, UNREADABLE)?;
    let bytes = bs58::decode(encoded).into_vec().map_err(|_| UNREADABLE)?;
    check(!bytes.is_empty() && bytes.len() <= most && Message::read(&bytes).is_err(), UNREADABLE)?;
    String::from_utf8(bytes).map_err(|_| UNREADABLE)
}

/// Signs a message [`message_text`] gave; the signature, as base58.
pub fn sign_message(signer: &Keypair, message: &str) -> Checked<String> {
    check(Message::read(message.as_bytes()).is_err(), UNREADABLE)?;
    Ok(text(&signer.sign(message.as_bytes())))
}

/// Whether a transaction sent earlier can no longer change anything: it
/// landed, it failed, or its time ran out. `age` is how long ago it was
/// sent, in seconds. A blockhash lasts about a minute and a half, so after
/// ten nothing needs to be asked.
pub fn settled(network: &Solana, id: &str, blockhash: &Pubkey, age: u64) -> bool {
    if age >= 600 {
        return true;
    }
    match network.transaction_status(id) {
        Ok(Some(status)) => status.error.is_some() || status.level >= Landed::Confirmed,
        Ok(None) => age >= 150 && network.blockhash_valid(blockhash).is_ok_and(|valid| !valid),
        Err(_) => false,
    }
}

/// The recent blockhash a transaction names.
pub fn blockhash_of(wire: &[u8]) -> Option<Pubkey> {
    Transaction::read(wire).ok().map(|transaction| transaction.message.blockhash)
}

#[cfg(test)]
#[path = "dapp_tests.rs"]
mod tests;
