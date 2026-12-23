//! A pretend Solana, for testing SOL swaps without real coins. It reads the
//! real transactions a swap builds, checks their signatures, and applies
//! Solana's rules (fees, "nothing or the rent minimum") and orien-lock's, so
//! the bytes themselves are tested.

use crate::sol::{FEE, Sol};
use crate::solana::{self, LOCK_LEN, Landed, Lock, Pubkey};
use anyhow::{Result, anyhow, bail, ensure};
use ed25519_dalek::{Signature, VerifyingKey};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

/// Where the pretend Solana has orien-lock.
pub const PROGRAM: Pubkey = [77; 32];

/// What an account of `len` bytes must hold.
pub fn rent(len: u64) -> u64 {
    (len + 128) * 6_960
}

/// The pretend Solana's state.
#[derive(Clone, Default)]
pub struct Chain {
    pub time: i64,
    pub balances: HashMap<Pubkey, u64>,
    /// orien-lock accounts' data, by address.
    pub locks: HashMap<Pubkey, Vec<u8>>,
    pub secrets: HashMap<Pubkey, [u8; 32]>,
    pub landed: HashMap<String, Landed>,
    /// Given 113 bytes but not yet handed to orien-lock.
    pub sized: HashSet<Pubkey>,
    /// Programs: they hold SOL but can never be paid.
    pub programs: HashSet<Pubkey>,
    /// Transactions sent; with `lose_sends`, they never land.
    pub sent: usize,
    pub lose_sends: bool,
    /// Only one Solana service answers: what it doesn't show isn't known to
    /// be missing.
    pub lone: bool,
}

/// A pretend Solana, for tests: one that several threads can share.
#[derive(Clone, Default)]
pub struct TestSol(pub Arc<Mutex<Chain>>);

fn compact(bytes: &[u8], at: &mut usize) -> Result<usize> {
    let (mut n, mut shift) = (0usize, 0);
    loop {
        let byte = *bytes.get(*at).ok_or_else(|| anyhow!("short"))?;
        *at += 1;
        n |= ((byte & 0x7f) as usize) << shift;
        if byte & 0x80 == 0 {
            return Ok(n);
        }
        shift += 7;
    }
}

fn take<'a>(bytes: &'a [u8], at: &mut usize, n: usize) -> Result<&'a [u8]> {
    let slice = bytes.get(*at..*at + n).ok_or_else(|| anyhow!("short"))?;
    *at += n;
    Ok(slice)
}

impl TestSol {
    /// One whose clock says `time`.
    pub fn at(time: i64) -> TestSol {
        TestSol(Arc::new(Mutex::new(Chain { time, ..Chain::default() })))
    }

    pub fn chain(&self) -> MutexGuard<'_, Chain> {
        self.0.lock().unwrap()
    }
}

impl Chain {
    fn run(&mut self, tx: &[u8]) -> Result<String> {
        let mut at = 0;
        let signatures: Vec<[u8; 64]> =
            (0..compact(tx, &mut at)?).map(|_| take(tx, &mut at, 64).map(|s| s.try_into().unwrap())).collect::<Result<_>>()?;
        let message = &tx[at..];
        let header = take(tx, &mut at, 3)?.to_vec();
        let keys: Vec<Pubkey> = (0..compact(tx, &mut at)?).map(|_| take(tx, &mut at, 32).map(|k| k.try_into().unwrap())).collect::<Result<_>>()?;
        take(tx, &mut at, 32)?;
        ensure!(signatures.len() == header[0] as usize, "signature count");
        for (signature, key) in signatures.iter().zip(&keys) {
            VerifyingKey::from_bytes(key)?.verify_strict(message, &Signature::from_bytes(signature)).map_err(|_| anyhow!("bad signature"))?;
        }
        let signer = |i: usize| i < header[0] as usize;
        let mut next = self.clone();
        let payer = keys[0];
        let fee = FEE * signatures.len() as u64;
        let balance = next.balances.entry(payer).or_default();
        ensure!(*balance >= fee, "the payer can't pay the fee");
        *balance -= fee;
        for _ in 0..compact(tx, &mut at)? {
            let program = keys[take(tx, &mut at, 1)?[0] as usize];
            let accounts: Vec<usize> = (0..compact(tx, &mut at)?).map(|_| take(tx, &mut at, 1).map(|b| b[0] as usize)).collect::<Result<_>>()?;
            let n = compact(tx, &mut at)?;
            let data = take(tx, &mut at, n)?.to_vec();
            next.apply(&program, &keys, &accounts, &data, &signer)?;
        }
        // Solana's rule: every ordinary account holds nothing or at least the
        // rent minimum; a lock account at least its deposit.
        for program in &next.programs {
            ensure!(next.balances.get(program) == self.balances.get(program), "a program's balance can't change");
        }
        for (key, balance) in &next.balances {
            let minimum = if next.locks.contains_key(key) { rent(LOCK_LEN) } else { rent(0) };
            ensure!(*balance == 0 || *balance >= minimum, "{} would be left below the rent minimum", solana::text(key));
        }
        *self = next;
        let id = solana::text(&signatures[0]);
        self.landed.insert(id.clone(), Landed::Finalized);
        Ok(id)
    }

    fn apply(&mut self, program: &Pubkey, keys: &[Pubkey], accounts: &[usize], data: &[u8], signer: &dyn Fn(usize) -> bool) -> Result<()> {
        let key = |i: usize| keys[accounts[i]];
        let u64_at = |range: std::ops::Range<usize>| u64::from_le_bytes(data[range].try_into().unwrap());
        if *program == solana::SYSTEM_PROGRAM {
            ensure!(signer(accounts[0]), "the sender must sign");
            let from = key(0);
            match u32::from_le_bytes(data[..4].try_into().unwrap()) {
                // Allocate: the lock account, still the System Program's and empty.
                8 => {
                    ensure!(!self.locks.contains_key(&from) && !self.sized.contains(&from), "already in use");
                    ensure!(u64_at(4..12) == LOCK_LEN, "only lock accounts here");
                    self.sized.insert(from);
                }
                // Assign: to orien-lock, once sized.
                1 => {
                    ensure!(data[4..36] == PROGRAM && self.sized.remove(&from), "only lock accounts here");
                    self.locks.insert(from, vec![0; LOCK_LEN as usize]);
                }
                0 => {
                    let (lamports, space) = (u64_at(4..12), u64_at(12..20));
                    let to = key(1);
                    ensure!(signer(accounts[1]), "a new account signs");
                    ensure!(self.balances.get(&to).copied().unwrap_or(0) == 0, "already in use");
                    ensure!(data[20..52] == PROGRAM && space == LOCK_LEN, "only lock accounts here");
                    self.debit(&from, lamports)?;
                    *self.balances.entry(to).or_default() += lamports;
                    self.locks.insert(to, vec![0; LOCK_LEN as usize]);
                }
                2 => {
                    let lamports = u64_at(4..12);
                    self.debit(&from, lamports)?;
                    *self.balances.entry(key(1)).or_default() += lamports;
                }
                other => bail!("system instruction {other}"),
            }
            return Ok(());
        }
        ensure!(*program == PROGRAM, "unknown program");
        // orien-lock, as programs/orien-lock does it.
        let lock = key(0);
        let stored = self.locks.get(&lock).cloned().ok_or_else(|| anyhow!("not a lock account"))?;
        let held = self.balances.get(&lock).copied().unwrap_or(0);
        match data[0] {
            0 => {
                ensure!(signer(accounts[0]) && data.len() == 113 && stored[0] == 0, "lock refused");
                ensure!(data[33..65] != data[65..97] && held >= u64_at(105..113), "lock refused");
                let mut written = data.to_vec();
                written[0] = 1;
                self.locks.insert(lock, written);
            }
            1 => {
                ensure!(stored[0] == 1 && data.len() == 33, "claim refused");
                let deadline = i64::from_le_bytes(stored[97..105].try_into().unwrap());
                ensure!(key(1).as_slice() == &stored[33..65] && key(2).as_slice() == &stored[65..97], "wrong accounts");
                ensure!(orien_ledger::types::lock_hash(data[1..33].try_into().unwrap()).as_slice() == &stored[1..33], "wrong secret");
                ensure!(self.time < deadline, "too late");
                let amount = u64::from_le_bytes(stored[105..113].try_into().unwrap());
                *self.balances.entry(key(1)).or_default() += amount;
                *self.balances.entry(key(2)).or_default() += held - amount;
                self.close(&lock);
                self.secrets.insert(lock, data[1..33].try_into().unwrap());
            }
            2 => {
                ensure!(stored[0] == 1 && key(1).as_slice() == &stored[65..97], "refund refused");
                ensure!(self.time >= i64::from_le_bytes(stored[97..105].try_into().unwrap()), "too early");
                *self.balances.entry(key(1)).or_default() += held;
                self.close(&lock);
            }
            _ => bail!("unknown instruction"),
        }
        Ok(())
    }

    fn debit(&mut self, from: &Pubkey, lamports: u64) -> Result<()> {
        let balance = self.balances.entry(*from).or_default();
        ensure!(*balance >= lamports, "insufficient funds");
        *balance -= lamports;
        Ok(())
    }

    fn close(&mut self, lock: &Pubkey) {
        self.balances.remove(lock);
        self.locks.remove(lock);
    }
}

impl Sol for TestSol {
    fn lock_program(&self) -> Option<Pubkey> {
        Some(PROGRAM)
    }
    fn balance(&self, who: &Pubkey) -> Result<u64> {
        Ok(self.chain().balances.get(who).copied().unwrap_or(0))
    }
    fn account(&self, who: &Pubkey) -> Result<Option<solana::Account>> {
        let chain = self.chain();
        let lamports = chain.balances.get(who).copied().unwrap_or(0);
        Ok(if let Some(data) = chain.locks.get(who) {
            Some(solana::Account { lamports, owner: PROGRAM, data: data.clone(), executable: false })
        } else if chain.programs.contains(who) {
            Some(solana::Account { lamports, owner: [9; 32], data: vec![], executable: true })
        } else if lamports > 0 {
            Some(solana::Account { lamports, owner: solana::SYSTEM_PROGRAM, data: vec![], executable: false })
        } else if chain.lone {
            return Err(solana::OneSaysMissing.into());
        } else {
            None
        })
    }
    fn lock(&self, at: &Pubkey) -> Result<Option<Lock>> {
        let chain = self.chain();
        let Some(data) = chain.locks.get(at) else {
            return if chain.lone { Err(solana::OneSaysMissing.into()) } else { Ok(None) };
        };
        let account = solana::Account { lamports: chain.balances.get(at).copied().unwrap_or(0), owner: PROGRAM, data: data.clone(), executable: false };
        Ok(Lock::read(&account, &PROGRAM))
    }
    fn time(&self) -> Result<i64> {
        Ok(self.chain().time)
    }
    fn rent(&self, len: u64) -> Result<u64> {
        Ok(rent(len))
    }
    fn blockhash(&self) -> Result<[u8; 32]> {
        Ok([1; 32])
    }
    fn send(&self, tx: &[u8]) -> Result<String> {
        let mut chain = self.chain();
        chain.sent += 1;
        if chain.lose_sends {
            return Ok(format!("lost {}", chain.sent));
        }
        chain.run(tx)
    }
    fn landed(&self, signature: &str) -> Result<Option<Landed>> {
        Ok(self.chain().landed.get(signature).copied())
    }
    fn secret(&self, lock: &Pubkey, hash: &[u8; 32]) -> Result<Option<[u8; 32]>> {
        Ok(self.chain().secrets.get(lock).copied().filter(|s| &orien_ledger::types::lock_hash(s) == hash))
    }
}
