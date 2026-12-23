//! Buy orders that fill in parts, on Solana's `orien-book` program.
//!
//! The buyer's wallet locks SOL in an order that commits to 64 secret
//! hashes, and gives the 64 secrets to this server over TLS: kept only in
//! SQLite, never returned by any endpoint or logged. A seller asks to sell
//! part of it: this server (the order's named filler) reserves that part on
//! Solana under a secret not used before, and tells the seller its hash.
//! The seller locks that many ORN on Orien for the buyer under that hash and
//! reports the lock. Only after checking the lock directly on Orien does
//! this server claim the ORN for the buyer with the part's secret, and then
//! the part's SOL for the seller with the same secret. A part whose seller
//! never locks goes back into the order after its deadline.
//!
//! Orders on the older `orien-order` program (whole fills only) carry on in
//! `orders.rs` until they're filled, cancelled or expire.

use crate::orders::check_proven_lock;
use crate::store::{Store, now};
use anyhow::{Context, Result, anyhow, bail};
use orien_ledger::AccountId;
use orien_swap::book::{self, BookAccount, SECRETS, Secrets};
use crate::order_solana::OrderSolana;
use orien_swap::solana::{self, Keypair, Pubkey};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Most open part-filling buy orders one account may have at once.
pub const MAX_BOOK_ORDERS: i64 = 20;
/// How long a part whose fill never reached Solana is kept before it's given up.
const FILL_LANDS_SECONDS: u64 = 300;
/// ORN are claimed for the buyer only with at least this long left to pay the
/// seller on Solana: once the buyer has the ORN, the seller's SOL must follow.
pub(crate) const CLAIM_MARGIN_SECONDS: i64 = 600;
/// A part still reserved or filled this long after its deadline is stuck: the
/// release that should have given it back isn't landing. One still
/// orn_claimed is stuck too: the seller's SOL claim never landed, and the
/// buyer can now take that SOL back.
const STUCK_GRACE_SECONDS: i64 = 120;
/// No SOL claim is sent with less than this left before the part's deadline:
/// one landing after it fails, and the part's SOL is then released to the
/// buyer. As the wallet's `LAST_CLAIM_SECONDS`.
const LAST_CLAIM_SECONDS: i64 = orien_swap::sol::LAST_CLAIM_SECONDS;
/// A SOL claim not landed this long after it was sent is sent again.
const CLAIM_RESEND_SECONDS: i64 = 90;
/// An order's account counts as closed on Solana only after "no account"
/// on two reads at least this far apart: one service lagging or wrong
/// must never close an order still live there.
const GONE_CONFIRM_SECONDS: i64 = 30;
/// A "no account" read this long after the last one starts the count
/// again: the reads in between (a restart, say) are not known.
const GONE_READS_GAP_SECONDS: i64 = 300;
/// An Orien epoch's length when Orien can't say: its usual hour.
const DEFAULT_EPOCH_SECONDS: u64 = 3600;
/// What the seller's wallet keeps between its ORN lock's end and the
/// part's deadline, and the time it may take to finalize and sign the lock.
const LOCK_MARGIN_SECONDS: i64 = 1800;
const LOCK_SIGN_SECONDS: i64 = 1800;
/// The longest a part is held where its order's own limit isn't known yet.
const LONGEST_HOLD_SECONDS: i64 = 5 * 3600;
/// The most parts of one order an account may hold on Solana without having
/// locked its ORN: an order has only `book::SLOTS` places, and a part given
/// up still takes one until its deadline.
const MAX_UNLOCKED_OF_ORDER: i64 = 2;
/// The most it may hold so over all orders.
const MAX_UNLOCKED: i64 = 10;
/// After a part whose ORN never came runs out, how long before the same
/// account may take another of that order.
pub(crate) const UNFILLED_COOLDOWN_SECONDS: i64 = 3600;
/// The most reservations one account makes in a day (UTC) that don't end in
/// a sale. One Solana refuses isn't counted, and one sold is given back.
const RESERVATIONS_A_DAY: u64 = 100;
/// The most reservations one account makes in a day (UTC), sold or not. Two
/// accounts selling to each other could otherwise spend everyone's share of
/// the relayer's fees.
const ALL_RESERVATIONS_A_DAY: u64 = 300;
/// What the relayer spends on a reservation, in lamports: the fill, and what
/// ends it (the SOL claim or the release), with one to spare.
const RESERVATION_FEES: u64 = 3 * orien_swap::sol::FEE;
/// The most the relayer spends on new reservations in a day (UTC): 0.05 SOL,
/// some 3,300 of them. Claims, releases and refunds are never held back.
const RESERVATION_FEES_A_DAY: u64 = 50_000_000;
/// How long an order whose buyer says its cancel was just sent is kept off
/// the board and not sold into. One whose cancel never lands is back by
/// itself after it; one that landed is closed here well before.
pub const CANCELLING_SECONDS: u64 = 300;
/// Said to a seller when an order can't give a part long enough.
pub const TOO_LITTLE_TIME: &str = "This buy order doesn't have enough time left to sell into.";

/// How long a part is held on Solana: the seller's wallet locks its ORN
/// until the start of Orien epoch (latest + 3), so a lock signed across a
/// checkpoint is never refused, and only if that leaves
/// `LOCK_MARGIN_SECONDS` before the part's deadline, so three epochs, the
/// margin and time to sign. As the wallet's rule.
pub fn fill_window(epoch_seconds: Option<u64>) -> i64 {
    let epoch = epoch_seconds.filter(|s| *s > 0).unwrap_or(DEFAULT_EPOCH_SECONDS) as i64;
    3 * epoch + LOCK_MARGIN_SECONDS + LOCK_SIGN_SECONDS
}

/// The most epochs past Orien's own a seller's lock may run (`until`): the
/// wallet locks to latest + 3; more only keeps the buyer's SOL held longer
/// if this server can't claim in time.
pub(crate) const MAX_LOCK_EPOCHS: u64 = 6;

/// Whether an order with `max_fill_window` (None: not known yet) and
/// `expiry` can give a part `window` long at time `t`: its deadline,
/// min(t + window, expiry), must then be t + window.
pub fn fillable(max_fill_window: Option<i64>, expiry: i64, t: i64, window: i64) -> bool {
    let room = match max_fill_window {
        Some(w) => t.saturating_add(w).min(expiry),
        None => expiry,
    };
    room >= t.saturating_add(window)
}

/// The "no account" reads of an order kept so far (first, last; Solana
/// time) and one more at `t`: what to keep, and whether the order is now
/// known closed.
fn gone_reads(missing: Option<(i64, i64)>, t: i64) -> ((i64, i64), bool) {
    let since = match missing {
        Some((since, last)) if t >= last && t - last <= GONE_READS_GAP_SECONDS => since,
        _ => t,
    };
    ((since, t), t - since >= GONE_CONFIRM_SECONDS)
}

/// What to do with a part whose ORN were claimed for the buyer and that is
/// still on Solana with `deadline`, at Solana time `t`. `sent` is when the
/// last SOL claim was sent and whether it has landed: `Some(true)` landed
/// without error, `Some(false)` landed with one, `None` not seen yet.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ClaimStep {
    /// The seller's SOL claim landed: the part is done.
    Done,
    /// Send the SOL claim (again).
    Send,
    /// Wait for the claim sent to land, or nothing more can be sent.
    Wait,
}

pub(crate) fn orn_claimed_step(sent: Option<(i64, Option<bool>)>, deadline: i64, t: i64) -> ClaimStep {
    let may_send = t + LAST_CLAIM_SECONDS < deadline;
    match sent {
        Some((_, Some(true))) => ClaimStep::Done,
        Some((at, None)) if t < at + CLAIM_RESEND_SECONDS => ClaimStep::Wait,
        _ if may_send => ClaimStep::Send,
        _ => ClaimStep::Wait,
    }
}

/// Whether a part in `state` may have its SOL released to the buyer: only
/// if its secret was never used, so its ORN were not claimed for the buyer.
/// A filled part (lock reported) only once Orien proved this round that
/// its ORN were not claimed and can no longer be (`cleared`).
fn releasable(state: Option<&str>, cleared: bool) -> bool {
    match state {
        None | Some("reserved" | "released" | "failed") => true,
        Some("filled") => cleared,
        _ => false,
    }
}

/// The slots of `on_chain` parts whose time ran out at `t` and that may go
/// back into the order: never one whose ORN were claimed for the buyer, nor
/// a filled one Orien hasn't just cleared (part ids in `cleared`).
fn release_slots(on_chain: &[book::Part], parts: &[BookPart], t: i64, cleared: &[i64]) -> Vec<u8> {
    on_chain
        .iter()
        .filter(|p| t >= p.deadline)
        .filter(|p| {
            let mine: Vec<&BookPart> = parts.iter().filter(|q| q.index == p.index).collect();
            mine.is_empty() || mine.iter().all(|q| releasable(Some(&q.state), cleared.contains(&q.id)))
        })
        .map(|p| p.slot)
        .collect()
}

/// What Orien says of a filled part's ORN lock.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LockSays {
    /// Its secret is out: the lock was claimed for the buyer.
    Revealed,
    /// Never claimed, and it can't be any more: a proof of the state at
    /// Orien's head epoch, at or past the lock's `until`, carries the
    /// revealed secrets and not this one. Any claim of the lock, finished
    /// by anyone, lands before `until` and so is in that state.
    Unclaimed,
    /// Not known (yet): ask again. Claims are possible until `until`
    /// begins, and an answer resting on no such proof proves nothing.
    Unknown,
}

/// What `lock` says, with `until` the lock's end as this server kept it
/// when the lock was reported (the proven lock's own wins when later).
/// A secret is readable in the state for `REVEALED_EPOCHS`: past that
/// (less some slack), a missing one proves nothing.
pub(crate) fn lock_says(lock: &Result<Option<orien_net::client::ProvenLock>>, until: Option<u64>) -> LockSays {
    let Ok(Some(proven)) = lock else { return LockSays::Unknown };
    if proven.secret.is_some() {
        return LockSays::Revealed;
    }
    let until = match (proven.made.as_ref().map(|e| e.until), until) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    };
    let readable = |u: u64| proven.epoch < u.saturating_add(orien_ledger::state::REVEALED_EPOCHS).saturating_sub(2 * MAX_LOCK_EPOCHS);
    match until {
        Some(u) if proven.checked && proven.epoch >= u && readable(u) => LockSays::Unclaimed,
        _ => LockSays::Unknown,
    }
}

/// Whether finding a filled part's secret out is worth an alarm: not while
/// the seller's SOL can still be claimed (this server's own ORN claim
/// landed with its answer lost, say), only once it is too late for that.
pub(crate) fn secret_out_alarms(deadline: i64, t: i64) -> bool {
    t + LAST_CLAIM_SECONDS >= deadline
}

/// What became of a filled part gone from Solana, by `gone_after_orn_claimed`
/// (None: seen there before this was kept) and what Orien says.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FilledGone {
    /// Claimed for the seller (only a claim takes a part before its
    /// deadline): the seller's wallet claimed it once the secret was out.
    Done,
    /// Released to the buyer, and Orien proves the ORN were never claimed.
    Released,
    /// Released while the buyer has the ORN too: the seller is owed.
    Owed,
    /// Its secret is out and it went at about its deadline: claimed or
    /// released, Solana must say.
    Unsure,
    /// Orien can't say yet: kept filled, to look again.
    Wait,
}

pub(crate) fn filled_gone_step(claim_landed: bool, seen: Option<(i64, i64)>, t: i64, says: LockSays) -> FilledGone {
    if claim_landed {
        return FilledGone::Done;
    }
    let when = match seen {
        None => "unsure",
        seen => gone_after_orn_claimed(seen, t),
    };
    match (when, says) {
        // Gone before its deadline: only a claim takes it, and a claim
        // needs the secret, so counted done only once Orien shows it out.
        ("done", LockSays::Revealed) => FilledGone::Done,
        ("done", _) => FilledGone::Wait,
        (_, LockSays::Unclaimed) => FilledGone::Released,
        ("released", LockSays::Revealed) => FilledGone::Owed,
        (_, LockSays::Revealed) => FilledGone::Unsure,
        _ => FilledGone::Wait,
    }
}

/// What became of a part whose ORN were claimed for the buyer, once it is
/// gone from Solana: its SOL can only be claimed before its deadline and
/// only released after it. `seen` is its deadline and when it was last
/// seen there; `t` is Solana's time now. "unsure" when it was last seen
/// before the deadline and is noticed gone after it.
pub(crate) fn gone_after_orn_claimed(seen: Option<(i64, i64)>, t: i64) -> &'static str {
    match seen {
        None => "unsure", // never seen there: no evidence it was claimed
        Some((deadline, at)) if at >= deadline => "released",
        Some((deadline, _)) if t < deadline => "done",
        Some(_) => "unsure",
    }
}

/// Whether a part in `state` with `deadline` is stuck at time `t`, and not said yet.
fn part_stuck(state: &str, deadline: i64, t: i64, alerted: bool) -> bool {
    !alerted && matches!(state, "reserved" | "filled" | "orn_claimed") && t > deadline + STUCK_GRACE_SECONDS
}

fn stuck_part_text(order: &BookOrder, part: &BookPart, deadline: i64, t: i64) -> String {
    format!(
        "Buy order #{} part #{} (slot {}) is stuck {} min past its deadline, still {}: {} ORN for {:.4} SOL, order {}.",
        order.id,
        part.id,
        part.index,
        (t - deadline) / 60,
        part.state,
        crate::store::orn(part.orn),
        part.lamports as f64 / 1e9,
        order.order_pubkey
    )
}

/// How this server reads `orien-book` orders and sends its transactions.
pub trait BookChain: Send + Sync {
    fn program(&self) -> Pubkey;
    /// The key that signs fills: the filler every order must name.
    fn filler(&self) -> Option<Pubkey>;
    fn now(&self) -> Result<i64>;
    fn read(&self, order: &Pubkey) -> Result<Option<BookAccount>>;
    /// Solana's time, and those of `orders` seen there with it. One that
    /// isn't among them is only known by [`BookChain::read`].
    fn look(&self, _orders: &[Pubkey]) -> Result<(i64, HashMap<Pubkey, BookAccount>)> {
        Ok((self.now()?, HashMap::new()))
    }
    #[allow(clippy::too_many_arguments)]
    fn fill(&self, order: &Pubkey, index: usize, hash: &[u8; 32], proof: &[[u8; 32]; book::DEPTH], seller: &Pubkey, orn: u64, window: i64) -> Result<String>;
    fn claim(&self, order: &Pubkey, slot: u8, seller: &Pubkey, buyer: &Pubkey, secret: &[u8; 32]) -> Result<String>;
    /// Whether a sent transaction landed: `Some(true)` confirmed without
    /// error, `Some(false)` landed with an error, `None` not (yet) seen.
    fn landed(&self, signature: &str) -> Result<Option<bool>>;
    fn release(&self, order: &Pubkey, slot: u8) -> Result<String>;
    fn expire(&self, order: &Pubkey, buyer: &Pubkey) -> Result<String>;
}

pub struct LiveBookChain {
    /// The free public services, mostly: see `order_solana` for how far their
    /// answers are trusted.
    solana: Arc<OrderSolana>,
    program: Pubkey,
    relayer: Option<Keypair>,
}

impl LiveBookChain {
    pub fn new(solana: Arc<OrderSolana>, program_id: &str, relayer_secret: Option<[u8; 32]>) -> Result<LiveBookChain> {
        let program = solana::address(program_id).context("invalid --book-program Solana address")?;
        Ok(LiveBookChain { solana, program, relayer: relayer_secret.map(|s| Keypair::from_secret(&s)) })
    }

    fn send(&self, ixs: &[solana::Instruction]) -> Result<String> {
        let payer = self.relayer.as_ref().ok_or_else(|| anyhow!("no Solana relayer key configured"))?;
        let tx = solana::transaction(payer, &[], ixs, self.solana.blockhash()?)?;
        self.solana.send(&tx)
    }
}

impl BookChain for LiveBookChain {
    fn program(&self) -> Pubkey {
        self.program
    }
    fn filler(&self) -> Option<Pubkey> {
        self.relayer.as_ref().map(Keypair::pubkey)
    }
    fn now(&self) -> Result<i64> {
        self.solana.time()
    }
    fn read(&self, order: &Pubkey) -> Result<Option<BookAccount>> {
        self.solana.read(order, |account| BookAccount::read(account, &self.program))
    }
    fn look(&self, orders: &[Pubkey]) -> Result<(i64, HashMap<Pubkey, BookAccount>)> {
        match self.solana.look(orders) {
            Ok((time, found)) => Ok((time, found.iter().filter_map(|(at, account)| Some((*at, BookAccount::read(account, &self.program)?))).collect())),
            // Read one by one then.
            Err(_) => Ok((self.now()?, HashMap::new())),
        }
    }
    fn fill(&self, order: &Pubkey, index: usize, hash: &[u8; 32], proof: &[[u8; 32]; book::DEPTH], seller: &Pubkey, orn: u64, window: i64) -> Result<String> {
        let filler = self.filler().ok_or_else(|| anyhow!("no Solana relayer key configured"))?;
        self.send(&[book::fill(&self.program, order, &filler, index, hash, proof, seller, orn, window)])
    }
    fn claim(&self, order: &Pubkey, slot: u8, seller: &Pubkey, buyer: &Pubkey, secret: &[u8; 32]) -> Result<String> {
        self.send(&[book::claim(&self.program, order, slot, seller, buyer, secret)])
    }
    fn landed(&self, signature: &str) -> Result<Option<bool>> {
        Ok(match self.solana.transaction_status(signature)? {
            None => None,
            Some(status) if status.error.is_some() => Some(false),
            Some(status) => matches!(status.level, solana::Landed::Confirmed | solana::Landed::Finalized).then_some(true),
        })
    }
    fn release(&self, order: &Pubkey, slot: u8) -> Result<String> {
        self.send(&[book::release(&self.program, order, slot)])
    }
    fn expire(&self, order: &Pubkey, buyer: &Pubkey) -> Result<String> {
        self.send(&[book::expire(&self.program, order, buyer)])
    }
}

/// In-memory `orien-book` for tests, following the program's rules.
pub struct FakeBookChain {
    pub program: Pubkey,
    pub filler: Pubkey,
    pub clock: Mutex<i64>,
    pub orders: Mutex<HashMap<Pubkey, BookAccount>>,
    /// Paid parts: (order, seller, lamports).
    pub paid: Mutex<Vec<(Pubkey, Pubkey, u64)>>,
    pub released: Mutex<Vec<(Pubkey, u8)>>,
    pub expired: Mutex<Vec<Pubkey>>,
    /// While set, SOL claims are taken but never land.
    pub lose_claims: Mutex<bool>,
    /// Claims sent, by signature, and whether each landed.
    pub claims: Mutex<Vec<(String, bool)>>,
    /// While set, fills fail with this error.
    pub fill_error: Mutex<Option<String>>,
}

impl FakeBookChain {
    pub fn new(now_unix: i64, filler: Pubkey) -> FakeBookChain {
        FakeBookChain {
            program: solana::address(book::DEVNET_BOOK_PROGRAM).expect("devnet program"),
            filler,
            clock: Mutex::new(now_unix),
            orders: Mutex::default(),
            paid: Mutex::default(),
            released: Mutex::default(),
            expired: Mutex::default(),
            lose_claims: Mutex::default(),
            claims: Mutex::default(),
            fill_error: Mutex::default(),
        }
    }
}

impl BookChain for FakeBookChain {
    fn program(&self) -> Pubkey {
        self.program
    }
    fn filler(&self) -> Option<Pubkey> {
        Some(self.filler)
    }
    fn now(&self) -> Result<i64> {
        Ok(*self.clock.lock().unwrap())
    }
    fn read(&self, order: &Pubkey) -> Result<Option<BookAccount>> {
        Ok(self.orders.lock().unwrap().get(order).cloned())
    }
    fn fill(&self, order: &Pubkey, index: usize, hash: &[u8; 32], proof: &[[u8; 32]; book::DEPTH], seller: &Pubkey, orn: u64, window: i64) -> Result<String> {
        if let Some(error) = self.fill_error.lock().unwrap().clone() {
            bail!(error);
        }
        let t = *self.clock.lock().unwrap();
        let mut map = self.orders.lock().unwrap();
        let acct = map.get_mut(order).ok_or_else(|| anyhow!("no order"))?;
        if t >= acct.terms.expiry || index >= SECRETS || acct.used & (1u64 << index) != 0 || book::root_of(hash, index, proof) != acct.terms.root {
            bail!("refused");
        }
        if window <= 0 || window > acct.terms.max_fill_window || acct.parts.len() >= book::SLOTS {
            bail!("refused");
        }
        let lamports = acct.share(orn).ok_or_else(|| anyhow!("bad size"))?;
        let slot = (0..book::SLOTS as u8).find(|s| acct.parts.iter().all(|p| p.slot != *s)).expect("a free slot");
        acct.used |= 1u64 << index;
        acct.orn_left -= orn;
        acct.lamports_left -= lamports;
        let deadline = (t + window).min(acct.terms.expiry);
        acct.parts.push(book::Part { slot, index: index as u8, hash: *hash, seller: *seller, orn, lamports, deadline });
        Ok(format!("fake-fill-{index}"))
    }
    fn claim(&self, order: &Pubkey, slot: u8, seller: &Pubkey, buyer: &Pubkey, secret: &[u8; 32]) -> Result<String> {
        let t = *self.clock.lock().unwrap();
        let mut map = self.orders.lock().unwrap();
        let acct = map.get_mut(order).ok_or_else(|| anyhow!("no order"))?;
        let at = acct.parts.iter().position(|p| p.slot == slot).ok_or_else(|| anyhow!("no part"))?;
        let part = acct.parts[at].clone();
        if &part.seller != seller || &acct.terms.buyer != buyer || book::secret_hash(secret) != part.hash || t >= part.deadline {
            bail!("refused");
        }
        let mut claims = self.claims.lock().unwrap();
        let signature = format!("fake-claim-{slot}-{}", claims.len());
        if *self.lose_claims.lock().unwrap() {
            claims.push((signature.clone(), false));
            return Ok(signature);
        }
        claims.push((signature.clone(), true));
        acct.parts.remove(at);
        self.paid.lock().unwrap().push((*order, *seller, part.lamports));
        if acct.orn_left == 0 && acct.parts.is_empty() {
            map.remove(order);
        }
        Ok(signature)
    }
    fn landed(&self, signature: &str) -> Result<Option<bool>> {
        Ok(self.claims.lock().unwrap().iter().find(|c| c.0 == signature).and_then(|c| c.1.then_some(true)))
    }
    fn release(&self, order: &Pubkey, slot: u8) -> Result<String> {
        let t = *self.clock.lock().unwrap();
        let mut map = self.orders.lock().unwrap();
        let acct = map.get_mut(order).ok_or_else(|| anyhow!("no order"))?;
        let at = acct.parts.iter().position(|p| p.slot == slot && t >= p.deadline).ok_or_else(|| anyhow!("refused"))?;
        let part = acct.parts.remove(at);
        acct.orn_left += part.orn;
        acct.lamports_left += part.lamports;
        self.released.lock().unwrap().push((*order, slot));
        Ok(format!("fake-release-{slot}"))
    }
    fn expire(&self, order: &Pubkey, _buyer: &Pubkey) -> Result<String> {
        self.orders.lock().unwrap().remove(order);
        self.expired.lock().unwrap().push(*order);
        Ok("fake-expire".into())
    }
}

/// A part-filling buy order, as anyone may see it (never its secrets).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BookOrder {
    pub id: i64,
    pub buyer: i64,
    pub buyer_name: String,
    pub buyer_picture: Option<String>,
    pub buyer_done: i64,
    pub order_pubkey: String,
    pub buyer_orien: String,
    pub buyer_sol: String,
    pub orn_total: u64,
    pub lamports_total: u64,
    /// What's still to fill, as Solana last said.
    pub orn_left: u64,
    pub lamports_left: u64,
    pub expiry: i64,
    /// open, done, cancelled or expired.
    pub state: String,
    pub created: u64,
    /// The longest a part may be held, as Solana says; None if not known yet.
    pub max_fill_window: Option<i64>,
}

/// A part of an order a seller is filling.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BookPart {
    pub id: i64,
    pub order: i64,
    pub index: u8,
    /// The hash the seller's ORN lock must use.
    pub hash: String,
    pub seller: i64,
    pub seller_sol: String,
    pub orn: u64,
    pub lamports: u64,
    /// reserved, filled (lock reported), orn_claimed, done, released or failed.
    pub state: String,
    pub lock_from: Option<String>,
    pub lock_seq: Option<u64>,
    pub created: u64,
}

/// A part of a buyer's own order whose SOL may still be held for a seller,
/// as that buyer may see it: nothing of who the seller is, nor its hash.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FillingPart {
    pub id: i64,
    pub order: i64,
    pub index: u8,
    pub orn: u64,
    pub lamports: u64,
    /// As [`BookPart::state`].
    pub state: String,
    pub created: u64,
}

const ORDER: &str = "SELECT o.id, o.buyer, a.name, a.picture,
        (SELECT COUNT(*) FROM swap_offers d WHERE d.state = 'done' AND (d.seller = o.buyer OR d.taker = o.buyer)),
        o.order_pubkey, o.buyer_orien, o.buyer_sol, o.orn_total, o.lamports_total, o.orn_left, o.lamports_left,
        o.expiry, o.state, o.created, o.max_fill_window
     FROM book_orders o JOIN accounts a ON a.id = o.buyer";

fn order_row(r: &rusqlite::Row) -> rusqlite::Result<BookOrder> {
    Ok(BookOrder {
        id: r.get(0)?,
        buyer: r.get(1)?,
        buyer_name: r.get(2)?,
        buyer_picture: r.get(3)?,
        buyer_done: r.get(4)?,
        order_pubkey: r.get(5)?,
        buyer_orien: r.get(6)?,
        buyer_sol: r.get(7)?,
        orn_total: r.get::<_, i64>(8)? as u64,
        lamports_total: r.get::<_, i64>(9)? as u64,
        orn_left: r.get::<_, i64>(10)? as u64,
        lamports_left: r.get::<_, i64>(11)? as u64,
        expiry: r.get(12)?,
        state: r.get(13)?,
        created: r.get::<_, i64>(14)? as u64,
        max_fill_window: r.get(15)?,
    })
}

const PART: &str = "SELECT id, order_id, idx, hash, seller, seller_sol, orn, lamports, state, lock_from, lock_seq, created FROM book_parts";

fn part_row(r: &rusqlite::Row) -> rusqlite::Result<BookPart> {
    Ok(BookPart {
        id: r.get(0)?,
        order: r.get(1)?,
        index: r.get::<_, i64>(2)? as u8,
        hash: r.get(3)?,
        seller: r.get(4)?,
        seller_sol: r.get(5)?,
        orn: r.get::<_, i64>(6)? as u64,
        lamports: r.get::<_, i64>(7)? as u64,
        state: r.get(8)?,
        lock_from: r.get(9)?,
        lock_seq: r.get::<_, Option<i64>>(10)?.map(|n| n as u64),
        created: r.get::<_, i64>(11)? as u64,
    })
}

impl Store {
    pub(crate) fn create_book_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS book_orders (
                 id INTEGER PRIMARY KEY,
                 buyer INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 order_pubkey TEXT NOT NULL UNIQUE,
                 secrets BLOB NOT NULL,
                 buyer_orien TEXT NOT NULL,
                 buyer_sol TEXT NOT NULL,
                 orn_total INTEGER NOT NULL,
                 lamports_total INTEGER NOT NULL,
                 orn_left INTEGER NOT NULL,
                 lamports_left INTEGER NOT NULL,
                 expiry INTEGER NOT NULL,
                 state TEXT NOT NULL,
                 created INTEGER NOT NULL,
                 updated INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS book_orders_state ON book_orders(state, created);
             CREATE TABLE IF NOT EXISTS book_parts (
                 id INTEGER PRIMARY KEY,
                 order_id INTEGER NOT NULL REFERENCES book_orders(id) ON DELETE CASCADE,
                 idx INTEGER NOT NULL,
                 hash TEXT NOT NULL,
                 seller INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 seller_sol TEXT NOT NULL,
                 orn INTEGER NOT NULL,
                 lamports INTEGER NOT NULL,
                 state TEXT NOT NULL,
                 lock_from TEXT,
                 lock_seq INTEGER,
                 claim_sig TEXT,
                 created INTEGER NOT NULL,
                 updated INTEGER NOT NULL,
                 finished INTEGER,
                 usd REAL,
                 UNIQUE (order_id, idx)
             );
             CREATE INDEX IF NOT EXISTS book_parts_seller ON book_parts(seller, updated);",
        )?;
        // When the founder was told this part is stuck past its deadline, so it's said once.
        let has: bool = self.db.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('book_parts') WHERE name = 'late_alerted'", [], |r| r.get(0))?;
        if !has {
            self.db.execute("ALTER TABLE book_parts ADD COLUMN late_alerted INTEGER", [])?;
        }
        // The part's deadline on Solana and when it was last seen there,
        // so a part that is gone can be told claimed from released.
        let has: bool = self.db.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('book_parts') WHERE name = 'seen_deadline'", [], |r| r.get(0))?;
        if !has {
            self.db.execute("ALTER TABLE book_parts ADD COLUMN seen_deadline INTEGER", [])?;
            self.db.execute("ALTER TABLE book_parts ADD COLUMN seen_at INTEGER", [])?;
        }
        // The last SOL claim sent for the seller and when (Solana time), so a
        // part is done only once that claim has landed, and it is sent again
        // if it hasn't.
        let has: bool = self.db.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('book_parts') WHERE name = 'claim_sig'", [], |r| r.get(0))?;
        if !has {
            self.db.execute("ALTER TABLE book_parts ADD COLUMN claim_sig TEXT", [])?;
        }
        let has: bool = self.db.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('book_parts') WHERE name = 'claim_at'", [], |r| r.get(0))?;
        if !has {
            self.db.execute("ALTER TABLE book_parts ADD COLUMN claim_at INTEGER", [])?;
        }
        // The epoch the seller's ORN lock ends (its `until`), from the lock
        // as proven on Orien. (A column orn_claim_epoch, once kept, is
        // no longer read.)
        let has: bool = self.db.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('book_parts') WHERE name = 'lock_until'", [], |r| r.get(0))?;
        if !has {
            self.db.execute("ALTER TABLE book_parts ADD COLUMN lock_until INTEGER", [])?;
        }
        // The order's longest part, from Solana, to hide orders too short to sell into.
        let has: bool = self.db.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('book_orders') WHERE name = 'max_fill_window'", [], |r| r.get(0))?;
        if !has {
            self.db.execute("ALTER TABLE book_orders ADD COLUMN max_fill_window INTEGER", [])?;
        }
        // When Solana first and last said this order has no account, while
        // still open here: it is closed only on two such reads apart.
        let has: bool = self.db.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('book_orders') WHERE name = 'missing_since'", [], |r| r.get(0))?;
        if !has {
            self.db.execute("ALTER TABLE book_orders ADD COLUMN missing_since INTEGER", [])?;
            self.db.execute("ALTER TABLE book_orders ADD COLUMN missing_last INTEGER", [])?;
        }
        // When the buyer's wallet last said it sent this order's cancel.
        let has: bool = self.db.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('book_orders') WHERE name = 'cancelling'", [], |r| r.get(0))?;
        if !has {
            self.db.execute("ALTER TABLE book_orders ADD COLUMN cancelling INTEGER", [])?;
        }
        // Every SOL claim sent for a part, so it counts done if any landed.
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS book_claims (
                 part_id INTEGER NOT NULL REFERENCES book_parts(id) ON DELETE CASCADE,
                 sig TEXT NOT NULL,
                 at INTEGER NOT NULL,
                 UNIQUE (part_id, sig)
             );
             INSERT OR IGNORE INTO book_claims (part_id, sig, at)
                 SELECT id, claim_sig, COALESCE(claim_at, 0) FROM book_parts WHERE claim_sig IS NOT NULL;",
        )?;
        Ok(())
    }

    /// When Solana first and last said order `id` has no account, if it has.
    fn book_order_missing(&self, id: i64) -> Result<Option<(i64, i64)>> {
        Ok(self.db.query_row("SELECT missing_since, missing_last FROM book_orders WHERE id = ?1", [id], |r| {
            Ok(match (r.get::<_, Option<i64>>(0)?, r.get::<_, Option<i64>>(1)?) {
                (Some(s), Some(l)) => Some((s, l)),
                _ => None,
            })
        })?)
    }

    fn set_book_order_missing(&self, id: i64, (since, last): (i64, i64)) -> Result<()> {
        self.db.execute("UPDATE book_orders SET missing_since = ?2, missing_last = ?3 WHERE id = ?1", params![id, since, last])?;
        Ok(())
    }

    /// Solana has order `id`'s account again: any "no account" read is forgotten.
    fn clear_book_order_missing(&self, id: i64) -> Result<()> {
        self.db.execute("UPDATE book_orders SET missing_since = NULL, missing_last = NULL WHERE id = ?1 AND missing_since IS NOT NULL", [id])?;
        Ok(())
    }

    /// The epoch part `id`'s ORN lock ends, as kept.
    fn book_part_lock_until(&self, id: i64) -> Result<Option<u64>> {
        let until: Option<i64> = self.db.query_row("SELECT lock_until FROM book_parts WHERE id = ?1", [id], |r| r.get(0))?;
        Ok(until.map(|u| u as u64))
    }

    /// Keeps the end of part `id`'s ORN lock if not kept yet (parts filled
    /// before it was kept at report time).
    fn keep_book_part_lock_until(&self, id: i64, until: u64) -> Result<()> {
        self.db.execute("UPDATE book_parts SET lock_until = COALESCE(lock_until, ?2) WHERE id = ?1", params![id, until.min(i64::MAX as u64) as i64])?;
        Ok(())
    }

    /// Every SOL claim sent for a part.
    fn book_part_claims(&self, id: i64) -> Result<Vec<String>> {
        let mut stmt = self.db.prepare("SELECT sig FROM book_claims WHERE part_id = ?1 ORDER BY at")?;
        let rows = stmt.query_map([id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn set_book_window(&self, id: i64, window: i64) -> Result<()> {
        self.db.execute("UPDATE book_orders SET max_fill_window = ?2 WHERE id = ?1 AND max_fill_window IS NOT ?2", params![id, window])?;
        Ok(())
    }

    /// A seller gives up a part they reserved and never reported a lock
    /// for: freed as a released part. On Solana it stays held until its
    /// deadline (the program releases no part before), when the settler
    /// gives it back to the order; its secret is never used.
    pub fn abandon_book_part(&self, part: i64, seller: i64) -> Result<BookPart> {
        let found = self.book_part(part)?.ok_or_else(|| anyhow!("there is no such part"))?;
        if found.seller != seller {
            bail!("that part is not yours");
        }
        let changed = self.db.execute(
            "UPDATE book_parts SET state = 'released', updated = ?3, finished = COALESCE(finished, ?3)
             WHERE id = ?1 AND seller = ?2 AND state = 'reserved' AND lock_from IS NULL",
            params![part, seller, now()],
        )?;
        if changed == 0 {
            bail!("that part can no longer be given up: its ORN lock was reported, or it is finished");
        }
        self.book_part(part)?.ok_or_else(|| anyhow!("just written"))
    }

    fn seen_book_part(&self, id: i64, deadline: i64, at: i64) -> Result<()> {
        self.db.execute("UPDATE book_parts SET seen_deadline = ?2, seen_at = ?3 WHERE id = ?1", params![id, deadline, at])?;
        Ok(())
    }

    fn book_part_seen(&self, id: i64) -> Result<Option<(i64, i64)>> {
        Ok(self.db.query_row("SELECT seen_deadline, seen_at FROM book_parts WHERE id = ?1", [id], |r| {
            Ok(match (r.get::<_, Option<i64>>(0)?, r.get::<_, Option<i64>>(1)?) {
                (Some(d), Some(a)) => Some((d, a)),
                _ => None,
            })
        })?)
    }

    fn book_part_claim_sent(&self, id: i64, signature: &str, at: i64) -> Result<()> {
        self.db.execute("UPDATE book_parts SET claim_sig = ?2, claim_at = ?3, updated = ?4 WHERE id = ?1", params![id, signature, at, now()])?;
        self.db.execute("INSERT OR IGNORE INTO book_claims (part_id, sig, at) VALUES (?1, ?2, ?3)", params![id, signature, at])?;
        Ok(())
    }

    /// The last SOL claim sent for a part and when, if any.
    fn book_part_claim(&self, id: i64) -> Result<Option<(String, i64)>> {
        Ok(self.db.query_row("SELECT claim_sig, claim_at FROM book_parts WHERE id = ?1", [id], |r| {
            Ok(match (r.get::<_, Option<String>>(0)?, r.get::<_, Option<i64>>(1)?) {
                (Some(s), Some(a)) => Some((s, a)),
                (Some(s), None) => Some((s, 0)),
                _ => None,
            })
        })?)
    }

    fn book_part_late_alerted(&self, id: i64) -> Result<bool> {
        Ok(self.db.query_row("SELECT late_alerted IS NOT NULL FROM book_parts WHERE id = ?1", [id], |r| r.get(0))?)
    }

    fn mark_book_part_late_alerted(&self, id: i64) -> Result<()> {
        self.db.execute("UPDATE book_parts SET late_alerted = ?2 WHERE id = ?1", params![id, now() as i64])?;
        Ok(())
    }

    /// Registers a buyer's part-filling order, found on Solana as `acct`,
    /// with its 64 `secrets` (kept here only). The secrets must be the
    /// order's, and the order must name `filler` as the one who fills.
    pub fn post_book_order(&self, buyer: i64, order_pubkey: &str, acct: &BookAccount, secrets: &[[u8; 32]], filler: &Pubkey, max_lamports: u64) -> Result<BookOrder> {
        let tree = Secrets::from_secrets(secrets).ok_or_else(|| anyhow!("an order has 64 secrets"))?;
        if tree.root() != acct.terms.root {
            bail!("those secrets aren't this order's");
        }
        if &acct.terms.filler != filler {
            bail!("this order names another server to fill it");
        }
        if acct.terms.lamports_total < book::MIN_PART || acct.terms.lamports_total > max_lamports {
            bail!("a buy order is between {} and {} SOL", book::MIN_PART as f64 / 1e9, max_lamports as f64 / 1e9);
        }
        if acct.orn_left != acct.terms.orn_total || !acct.parts.is_empty() || acct.used != 0 {
            bail!("that order has been filled from already");
        }
        let open: i64 = self.db.query_row("SELECT COUNT(*) FROM book_orders WHERE buyer = ?1 AND state = 'open'", [buyer], |r| r.get(0))?;
        if open >= MAX_BOOK_ORDERS {
            bail!("you can have {MAX_BOOK_ORDERS} buy orders open at once");
        }
        let blob: Vec<u8> = secrets.iter().flatten().copied().collect();
        let at = now();
        self.db.execute(
            "INSERT INTO book_orders (buyer, order_pubkey, secrets, buyer_orien, buyer_sol, orn_total, lamports_total, orn_left, lamports_left, expiry, state, created, updated, max_fill_window)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?6, ?7, ?8, 'open', ?9, ?9, ?10)",
            params![
                buyer,
                order_pubkey,
                blob,
                hex::encode(acct.terms.buyer_orien),
                solana::text(&acct.terms.buyer),
                acct.terms.orn_total as i64,
                acct.terms.lamports_total as i64,
                acct.terms.expiry,
                at,
                acct.terms.max_fill_window
            ],
        )?;
        self.book_order(self.db.last_insert_rowid())?.ok_or_else(|| anyhow!("just written"))
    }

    pub fn book_order(&self, id: i64) -> Result<Option<BookOrder>> {
        Ok(self.db.query_row(&format!("{ORDER} WHERE o.id = ?1"), [id], order_row).optional()?)
    }

    /// Open orders with something left to fill, for the board: not those
    /// their buyer is cancelling just now.
    pub fn open_book_orders(&self) -> Result<Vec<BookOrder>> {
        let mut stmt = self.db.prepare(&format!(
            "{ORDER} WHERE o.state = 'open' AND o.orn_left > 0 AND (o.cancelling IS NULL OR o.cancelling + ?1 <= ?2) ORDER BY o.created DESC LIMIT 200"
        ))?;
        let rows = stmt.query_map(params![CANCELLING_SECONDS, now()], order_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// `buyer` says the cancel of order `id` was just sent to Solana: it is
    /// kept off the board and not sold into for `CANCELLING_SECONDS`. Only
    /// that: whether it closed is still read from Solana alone. Nothing
    /// changes for an order no longer open.
    pub fn cancelling_book_order(&self, id: i64, buyer: i64) -> Result<BookOrder> {
        let order = self.book_order(id)?.ok_or_else(|| anyhow!("there is no such order"))?;
        if order.buyer != buyer {
            bail!("that is not your order");
        }
        self.db.execute("UPDATE book_orders SET cancelling = ?2 WHERE id = ?1 AND state = 'open'", params![id, now()])?;
        Ok(order)
    }

    /// Whether order `id`'s buyer said within `CANCELLING_SECONDS` that its cancel was sent.
    fn book_order_cancelling(&self, id: i64) -> Result<bool> {
        let at: Option<u64> = self.db.query_row("SELECT cancelling FROM book_orders WHERE id = ?1", [id], |r| r.get(0))?;
        Ok(at.is_some_and(|at| at + CANCELLING_SECONDS > now()))
    }

    /// An account's orders as buyer, and the parts it's filling as seller.
    pub fn my_books(&self, account: i64) -> Result<(Vec<BookOrder>, Vec<BookPart>)> {
        let mut stmt = self.db.prepare(&format!("{ORDER} WHERE o.buyer = ?1 ORDER BY o.updated DESC LIMIT 50"))?;
        let orders = stmt.query_map([account], order_row)?.collect::<rusqlite::Result<_>>()?;
        let mut stmt = self.db.prepare(&format!("{PART} WHERE seller = ?1 ORDER BY updated DESC LIMIT 50"))?;
        let parts = stmt.query_map([account], part_row)?.collect::<rusqlite::Result<_>>()?;
        Ok((orders, parts))
    }

    /// Parts sellers took of `buyer`'s own open orders, while Solana may
    /// still hold their SOL: those under way, and those that ended (given up,
    /// say) within the longest a part can be held, and ten minutes.
    pub fn filling_parts(&self, buyer: i64) -> Result<Vec<FillingPart>> {
        let mut stmt = self.db.prepare(
            "SELECT p.id, p.order_id, p.idx, p.orn, p.lamports, p.state, p.created
             FROM book_parts p JOIN book_orders o ON o.id = p.order_id
             WHERE o.buyer = ?1 AND o.state IN ('open', 'closing')
               AND (p.state IN ('reserved', 'filled', 'orn_claimed') OR p.created + COALESCE(o.max_fill_window, ?2) + 600 > ?3)
             ORDER BY p.created",
        )?;
        let rows = stmt.query_map(params![buyer, LONGEST_HOLD_SECONDS, now()], |r| {
            Ok(FillingPart {
                id: r.get(0)?,
                order: r.get(1)?,
                index: r.get::<_, i64>(2)? as u8,
                orn: r.get::<_, i64>(3)? as u64,
                lamports: r.get::<_, i64>(4)? as u64,
                state: r.get(5)?,
                created: r.get::<_, i64>(6)? as u64,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn book_part(&self, id: i64) -> Result<Option<BookPart>> {
        Ok(self.db.query_row(&format!("{PART} WHERE id = ?1"), [id], part_row).optional()?)
    }

    fn book_parts_of(&self, order: i64) -> Result<Vec<BookPart>> {
        let mut stmt = self.db.prepare(&format!("{PART} WHERE order_id = ?1"))?;
        let rows = stmt.query_map([order], part_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn book_secret(&self, order: i64, index: u8) -> Result<[u8; 32]> {
        let blob: Vec<u8> = self.db.query_row("SELECT secrets FROM book_orders WHERE id = ?1", [order], |r| r.get(0))?;
        let at = index as usize * 32;
        blob.get(at..at + 32).and_then(|s| s.try_into().ok()).ok_or_else(|| anyhow!("no such secret"))
    }

    fn book_secrets(&self, order: i64) -> Result<Secrets> {
        let blob: Vec<u8> = self.db.query_row("SELECT secrets FROM book_orders WHERE id = ?1", [order], |r| r.get(0))?;
        let secrets: Vec<[u8; 32]> = blob.chunks(32).filter_map(|c| c.try_into().ok()).collect();
        Secrets::from_secrets(&secrets).ok_or_else(|| anyhow!("an order's secrets are damaged"))
    }

    /// A secret number neither used on Solana (`used`) nor given to a part here.
    fn book_free_index(&self, order: i64, used: u64) -> Result<Option<usize>> {
        let taken: Vec<i64> = {
            let mut stmt = self.db.prepare("SELECT idx FROM book_parts WHERE order_id = ?1")?;
            stmt.query_map([order], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
        };
        Ok((0..SECRETS).find(|i| used & (1u64 << i) == 0 && !taken.contains(&(*i as i64))))
    }

    #[allow(clippy::too_many_arguments)]
    fn insert_book_part(&self, order: i64, index: usize, hash: &[u8; 32], seller: i64, seller_sol: &str, orn: u64, lamports: u64) -> Result<BookPart> {
        let at = now();
        self.db.execute(
            "INSERT INTO book_parts (order_id, idx, hash, seller, seller_sol, orn, lamports, state, created, updated)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'reserved', ?8, ?8)",
            params![order, index as i64, hex::encode(hash), seller, seller_sol, orn as i64, lamports as i64, at],
        )?;
        self.book_part(self.db.last_insert_rowid())?.ok_or_else(|| anyhow!("just written"))
    }

    /// Whether `seller` may take another part of `order` at Solana time `t`,
    /// parts there being held for `window`.
    fn may_reserve_book_part(&self, order: i64, seller: i64, t: i64, window: i64) -> Result<()> {
        // Still on Solana with no lock reported. Where its deadline was never
        // read, counted from when it was made.
        const HELD: &str = "seller = ?1 AND lock_from IS NULL AND (state = 'reserved'
            OR (state = 'released' AND CASE WHEN seen_deadline IS NULL THEN created + ?3 > ?4 ELSE seen_deadline > ?2 END))";
        let (all, here): (i64, i64) = self.db.query_row(
            &format!("SELECT COUNT(*), COALESCE(SUM(order_id = ?5), 0) FROM book_parts WHERE {HELD}"),
            params![seller, t, window, now() as i64, order],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if here >= MAX_UNLOCKED_OF_ORDER {
            bail!("you already hold {here} parts of this order without having locked your ORN; finish those, or wait until their time runs out");
        }
        if all >= MAX_UNLOCKED {
            bail!("you already hold {all} parts of buy orders without having locked your ORN; finish those, or wait until their time runs out");
        }
        let lapsed: bool = self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM book_parts WHERE order_id = ?1 AND seller = ?2 AND lock_from IS NULL AND state = 'released'
                AND seen_deadline <= ?3 AND seen_deadline > ?3 - ?4)",
            params![order, seller, t, UNFILLED_COOLDOWN_SECONDS],
            |r| r.get(0),
        )?;
        if lapsed {
            bail!("your last part of this order ran out before your ORN were locked; try again in an hour");
        }
        Ok(())
    }

    fn set_book_part(&self, id: i64, state: &str) -> Result<()> {
        let finished = matches!(state, "done" | "released" | "failed").then(now);
        self.db.execute(
            "UPDATE book_parts SET state = ?2, updated = ?3, finished = COALESCE(finished, ?4) WHERE id = ?1",
            params![id, state, now(), finished],
        )?;
        Ok(())
    }

    fn set_book_left(&self, id: i64, orn: u64, lamports: u64) -> Result<()> {
        self.db.execute(
            "UPDATE book_orders SET orn_left = ?2, lamports_left = ?3, updated = ?4 WHERE id = ?1 AND (orn_left != ?2 OR lamports_left != ?3)",
            params![id, orn as i64, lamports as i64, now()],
        )?;
        Ok(())
    }

    /// Closes an order gone from Solana, with what's left as its done parts
    /// say. While any part is undecided it waits as "closing"; it takes its
    /// final state (done, expired or cancelled) only once every part is
    /// decided. An order stored as expired or cancelled before "closing"
    /// existed keeps its label but is still brought up to date.
    fn close_book_order(&self, id: i64, state: &str, orn_left: u64, lamports_left: u64) -> Result<()> {
        self.db.execute(
            "UPDATE book_orders SET
                 state = CASE WHEN state IN ('open', 'closing') OR ?2 = 'done' THEN ?2 ELSE state END,
                 orn_left = ?3, lamports_left = ?4, updated = ?5
             WHERE id = ?1 AND state != 'done'
               AND ((state IN ('open', 'closing') AND state != ?2) OR ?2 = 'done' OR orn_left != ?3 OR lamports_left != ?4)",
            params![id, state, orn_left as i64, lamports_left as i64, now()],
        )?;
        Ok(())
    }

    fn any_book_part_under_way(&self) -> Result<bool> {
        Ok(self.db.query_row("SELECT EXISTS (SELECT 1 FROM book_parts WHERE state IN ('reserved', 'filled', 'orn_claimed'))", [], |r| r.get(0))?)
    }

    /// Whether a part of the order is under way.
    fn book_order_busy(&self, id: i64) -> Result<bool> {
        Ok(self.book_parts_of(id)?.iter().any(under_way))
    }

    fn active_book_ids(&self) -> Result<Vec<i64>> {
        let mut stmt = self.db.prepare(
            "SELECT id FROM book_orders WHERE state IN ('open', 'closing')
             UNION SELECT DISTINCT order_id FROM book_parts WHERE state IN ('reserved', 'filled', 'orn_claimed')",
        )?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Finished parts not yet given a dollar value.
    pub fn unpriced_book_parts(&self) -> Result<Vec<(i64, u64)>> {
        let mut stmt = self.db.prepare("SELECT id, lamports FROM book_parts WHERE state = 'done' AND usd IS NULL")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn price_book_part(&self, id: i64, usd: f64) -> Result<()> {
        self.db.execute("UPDATE book_parts SET usd = ?2 WHERE id = ?1 AND usd IS NULL", params![id, usd])?;
        Ok(())
    }

    /// Finished parts as trades, newest first, with no names or addresses, none from before `TRADES_SINCE`.
    pub fn book_history(&self, before: Option<u64>, limit: u32) -> Result<Vec<serde_json::Value>> {
        let mut stmt = self.db.prepare(
            "SELECT orn, lamports, usd, finished FROM book_parts
             WHERE state = 'done' AND usd IS NOT NULL AND finished < ?1 AND finished >= ?3
             ORDER BY finished DESC, id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![before.unwrap_or(i64::MAX as u64) as i64, limit, crate::swaps::TRADES_SINCE as i64], |r| {
            Ok(serde_json::json!({
                "orn": r.get::<_, i64>(0)? as u64,
                "coin": "sol",
                "lamports": r.get::<_, i64>(1)? as u64,
                "usd": r.get::<_, Option<f64>>(2)?,
                "at": r.get::<_, i64>(3)? as u64,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Records the seller's reported ORN lock for `part`, ending at epoch
    /// `until` as proven on Orien.
    pub fn book_part_locked(&self, part: i64, seller: i64, lock_from: &str, lock_seq: u64, until: Option<u64>) -> Result<BookPart> {
        let changed = self.db.execute(
            "UPDATE book_parts SET state = 'filled', lock_from = ?3, lock_seq = ?4, lock_until = ?6, updated = ?5 WHERE id = ?1 AND seller = ?2 AND state = 'reserved'",
            params![part, seller, lock_from, lock_seq as i64, now(), until.map(|u| u.min(i64::MAX as u64) as i64)],
        )?;
        let found = self.book_part(part)?.ok_or_else(|| anyhow!("no such part"))?;
        if changed == 0 && found.state != "filled" {
            bail!("that part is no longer waiting for your ORN lock");
        }
        Ok(found)
    }
}

/// What the relayer's fees for new reservations are counted under.
const RELAYER: &str = "solana reservations";

fn reservations_of(seller: i64) -> String {
    format!("reservations of {seller}")
}

fn all_reservations_of(seller: i64) -> String {
    format!("all reservations of {seller}")
}

/// Counts one more reservation by `seller` that the relayer pays for, or
/// refuses it past the day's limits. The day it is counted on.
pub(crate) fn take_reservation(app: &crate::api::App, seller: i64) -> Result<u64> {
    let day = now() / 86_400;
    if app.store_lock().payer_day_take(&all_reservations_of(seller), day, ALL_RESERVATIONS_A_DAY, 1)?.is_none() {
        bail!("you have sold into as many buy orders as one account can in a day; try again tomorrow");
    }
    if app.store_lock().payer_day_take(&reservations_of(seller), day, RESERVATIONS_A_DAY, 1)?.is_none() {
        app.store_lock().payer_day_give(&all_reservations_of(seller), day, 1)?;
        bail!("you have taken as many buy orders without selling as one account can in a day; try again tomorrow");
    }
    let taken = app.store_lock().payer_day_take(RELAYER, day, RESERVATION_FEES_A_DAY, RESERVATION_FEES)?;
    match taken {
        Some(0) => app.alerts().fine(RELAYER, "Buy orders can be sold into again."),
        Some(_) => {}
        None => {
            app.alerts().trouble_every(
                RELAYER,
                "The Solana relayer has spent its fees for new reservations today: nobody can sell into a buy order until tomorrow (UTC). What is under way still settles.".into(),
                std::time::Duration::from_secs(86_400),
            );
            let store = app.store_lock();
            store.payer_day_give(&reservations_of(seller), day, 1)?;
            store.payer_day_give(&all_reservations_of(seller), day, 1)?;
            bail!("too many buy orders were taken today; try again tomorrow");
        }
    }
    Ok(day)
}

/// A reservation counted on `day` that couldn't be sent to Solana. It and
/// the relayer's fees are given back only when Solana surely took none:
/// otherwise the day's limits could be passed.
pub(crate) fn reservation_refused(app: &crate::api::App, seller: i64, day: u64, error: &anyhow::Error) -> Result<()> {
    if crate::order_solana::refused_unsent(error) {
        let store = app.store_lock();
        store.payer_day_give(&reservations_of(seller), day, 1)?;
        store.payer_day_give(&all_reservations_of(seller), day, 1)?;
        store.payer_day_give(RELAYER, day, RESERVATION_FEES)?;
    }
    Ok(())
}

/// A reservation of `seller`'s counted on `day` ended in a sale, so it no
/// longer counts against them. Its fees were spent and still count.
pub(crate) fn reservation_sold(store: &Store, seller: i64, day: u64) -> Result<()> {
    store.payer_day_give(&reservations_of(seller), day, 1)
}

/// Serializes reserving parts, so two sellers never get the same secret.
static RESERVING: Mutex<()> = Mutex::new(());

/// Reserves `orn` of order `id` for `seller`, paid at `seller_sol`: a part
/// on Solana under a secret not used before. Returns the part, whose hash
/// the seller's ORN lock must use. Blocking: call from a blocking task.
pub fn reserve(app: &crate::api::App, chain: &dyn BookChain, id: i64, seller: i64, seller_sol: &Pubkey, orn: u64) -> Result<BookPart> {
    let _one = RESERVING.lock().unwrap_or_else(|p| p.into_inner());
    let order = app.store_lock().book_order(id)?.ok_or_else(|| anyhow!("there is no such order"))?;
    if order.state != "open" {
        bail!("that order is no longer open");
    }
    if order.buyer == seller {
        bail!("this is your own order");
    }
    if app.store_lock().book_order_cancelling(id)? {
        bail!("that order is being cancelled");
    }
    let order_pk = solana::address(&order.order_pubkey)?;
    let acct = chain.read(&order_pk)?.ok_or_else(|| anyhow!("that order is no longer on Solana"))?;
    if seller_sol == &acct.terms.buyer {
        bail!("that SOL address is the buyer's own: give your own SOL wallet");
    }
    let t = chain.now()?;
    // Held just long enough for the seller's wallet to lock its ORN to the
    // start of Orien epoch (latest + 2) with its margin, not the order's
    // whole max_fill_window: the buyer can't cancel while a part is held.
    let window = fill_window(app.payments().epoch_seconds());
    if !fillable(Some(acct.terms.max_fill_window), acct.terms.expiry, t, window) {
        bail!(TOO_LITTLE_TIME);
    }
    if acct.parts.len() >= book::SLOTS {
        bail!("that order is busy with other sellers; try again in a few minutes");
    }
    let lamports = acct.share(orn).ok_or_else(|| {
        anyhow!("sell at least 0.01 SOL worth, and leave at least 0.01 SOL of the order (or fill all of it)")
    })?;
    app.store_lock().may_reserve_book_part(id, seller, t, window)?;
    let secrets = app.store_lock().book_secrets(id)?;
    let index = app.store_lock().book_free_index(id, acct.used)?.ok_or_else(|| anyhow!("that order has no parts left to give"))?;
    let hash = secrets.hash(index);
    let day = take_reservation(app, seller)?;
    let part = app.store_lock().insert_book_part(id, index, &hash, seller, &solana::text(seller_sol), orn, lamports)?;
    if let Err(e) = chain.fill(&order_pk, index, &hash, &secrets.proof(index), seller_sol, orn, window) {
        app.store_lock().set_book_part(part.id, "failed")?;
        reservation_refused(app, seller, day, &e)?;
        return Err(e.context("Solana didn't take the part"));
    }
    Ok(part)
}

/// Checks a seller's report that they locked part `part`'s ORN: the part is
/// on Solana for them, and the lock on Orien pays the buyer that many ORN
/// under the part's hash. Blocking.
/// Checks the seller's reported ORN lock for `part`: the epoch it ends.
pub fn check_lock(app: &crate::api::App, chain: &dyn BookChain, part: &BookPart, lock_from: &AccountId, lock_seq: u64) -> Result<u64> {
    let order = app.store_lock().book_order(part.order)?.ok_or_else(|| anyhow!("no such order"))?;
    let acct = chain.read(&solana::address(&order.order_pubkey)?)?.ok_or_else(|| anyhow!("that order is no longer on Solana"))?;
    let on_chain = acct.parts.iter().find(|p| p.index == part.index).ok_or_else(|| anyhow!("Solana hasn't finalized your part yet; try again in a few seconds"))?;
    if solana::text(&on_chain.seller) != part.seller_sol || hex::encode(on_chain.hash) != part.hash || on_chain.orn != part.orn {
        bail!("that part on Solana isn't yours");
    }
    if chain.now()? >= on_chain.deadline {
        bail!("that part's time has run out");
    }
    let buyer_orien: AccountId = order.buyer_orien.parse().map_err(|_| anyhow!("bad buyer address"))?;
    let hash: [u8; 32] = hex::decode(&part.hash).ok().and_then(|b| b.try_into().ok()).ok_or_else(|| anyhow!("bad hash"))?;
    let proven = app.payments().proven_lock(lock_from, lock_seq)?.ok_or_else(|| anyhow!("the seller's ORN lock is not proven on Orien yet"))?;
    check_proven_lock(&proven, &buyer_orien, part.orn, &hash, None, 1)?;
    let until = proven.made.as_ref().map(|e| e.until).ok_or_else(|| anyhow!("no active ORN lock found at that address and sequence"))?;
    if until > proven.epoch.saturating_add(MAX_LOCK_EPOCHS) {
        bail!("that ORN lock runs too long; lock until at most {MAX_LOCK_EPOCHS} epochs ahead");
    }
    Ok(until)
}

/// One pass over every order with something under way: claims ORN for the
/// buyer, then SOL for the seller, part by part, once each seller's ORN lock
/// is checked on Orien; gives back parts whose time ran out; returns expired
/// orders' SOL; keeps what's left current for the board.
///
/// SECURITY INVARIANT: a part's secret is used only after its seller's ORN
/// lock has been checked directly on Orien.
pub fn settle_once(app: &Arc<crate::api::App>) -> Result<usize> {
    let Some(chain) = app.book_chain() else { return Ok(0) };
    static SETTLING: Mutex<()> = Mutex::new(());
    let _one = SETTLING.lock().unwrap_or_else(|p| p.into_inner());
    let ids = app.store_lock().active_book_ids()?;
    // With no order there is nothing to ask Solana.
    if ids.is_empty() {
        return Ok(0);
    }
    let mut quiet = Vec::new();
    for &id in &ids {
        if !app.store_lock().book_order_busy(id)?
            && let Some(order) = app.store_lock().book_order(id)?
            && let Ok(at) = solana::address(&order.order_pubkey)
        {
            quiet.push(at);
        }
    }
    let (t, mut seen) = chain.look(&quiet)?;
    let mut settled = 0;
    for id in ids {
        let Some(order) = app.store_lock().book_order(id)? else { continue };
        let Ok(order_pk) = solana::address(&order.order_pubkey) else { continue };
        let Ok(buyer_pk) = solana::address(&order.buyer_sol) else { continue };
        let parts = app.store_lock().book_parts_of(id)?;
        // As it was seen with the others, unless a part is under way by now:
        // what is paid out goes by a read of its own, made after the parts'.
        let seen = seen.remove(&order_pk).filter(|_| !parts.iter().any(under_way));
        let acct = match seen.map_or_else(|| chain.read(&order_pk), |acct| Ok(Some(acct))) {
            Ok(acct) => acct,
            Err(e) => {
                eprintln!("book order #{id}: cannot read Solana: {e}");
                continue;
            }
        };
        let Some(acct) = acct else {
            // An order still open here is closed only once that is
            // confirmed (`gone_reads`); until then nothing changes. A
            // "no account" from the free public services gets here only
            // once they all said so twice, 30 s apart (`order_solana`).
            if order.state == "open" {
                let missing = app.store_lock().book_order_missing(id)?;
                let (keep, gone) = gone_reads(missing, t);
                app.store_lock().set_book_order_missing(id, keep)?;
                if !gone {
                    eprintln!("book order #{id}: Solana says no account; not closed until a read {GONE_CONFIRM_SECONDS} s later says so too");
                    continue;
                }
            }
            // Closed: filled to the end, cancelled or expired.
            for part in &parts {
                match part.state.as_str() {
                    "orn_claimed" => settled += usize::from(orn_claimed_gone(app, chain.as_ref(), &order, part, t)?),
                    "reserved" => app.store_lock().set_book_part(part.id, "released")?,
                    "filled" => settled += usize::from(filled_gone(app, chain.as_ref(), &order, part, t)?),
                    _ => {}
                }
            }
            // Counted from the parts done, never the last orn_left: a part
            // still undecided at close may later prove done (or released),
            // and the order is brought up to date in that later pass.
            let parts = app.store_lock().book_parts_of(id)?;
            let (state, orn_bought, lamports_bought) = closed_state(&order, &parts, t);
            app.store_lock().close_book_order(id, state, order.orn_total - orn_bought, order.lamports_total - lamports_bought)?;
            continue;
        };
        app.store_lock().clear_book_order_missing(id)?;
        app.store_lock().set_book_left(id, acct.orn_left, acct.lamports_left)?;
        app.store_lock().set_book_window(id, acct.terms.max_fill_window)?;
        if t >= acct.terms.expiry {
            if let Err(e) = chain.expire(&order_pk, &buyer_pk) {
                eprintln!("book order #{id}: cannot expire: {e}");
            }
            continue;
        }
        // Filled parts past their deadline Orien says were not claimed:
        // only these may be released this round.
        let mut cleared: Vec<i64> = Vec::new();
        for part in &parts {
            let on_chain = acct.parts.iter().find(|p| p.index == part.index);
            if let Some(p) = on_chain {
                app.store_lock().seen_book_part(part.id, p.deadline, t)?;
            }
            match (part.state.as_str(), on_chain) {
                // Never reached Solana: given up after a while.
                ("reserved", None) if now() > part.created + FILL_LANDS_SECONDS && acct.used & (1u64 << part.index) == 0 => {
                    app.store_lock().set_book_part(part.id, "failed")?;
                }
                // Reached Solana and then gone without being claimed: released.
                ("reserved", None) if acct.used & (1u64 << part.index) != 0 => {
                    app.store_lock().set_book_part(part.id, "released")?;
                }
                // A filled part gone from Solana: claimed for the seller if
                // it went before its deadline, else released (see filled_gone).
                ("filled", None) if acct.used & (1u64 << part.index) != 0 => settled += usize::from(filled_gone(app, chain.as_ref(), &order, part, t)?),
                ("filled", Some(p)) if t + CLAIM_MARGIN_SECONDS < p.deadline => {
                    let (Some(from), Some(seq)) = (part.lock_from.as_deref(), part.lock_seq) else { continue };
                    let Ok(from) = from.parse::<AccountId>() else { continue };
                    let Ok(buyer_orien) = order.buyer_orien.parse::<AccountId>() else { continue };
                    let secret = app.store_lock().book_secret(id, part.index)?;
                    let hash: [u8; 32] = p.hash;
                    let checked = match filled_lock(app, part) {
                        Ok(Some(proven)) => check_proven_lock(&proven, &buyer_orien, part.orn, &hash, Some(&secret), 1),
                        Ok(None) => Err(anyhow!("the seller's ORN lock is not proven on Orien yet")),
                        Err(e) => Err(e),
                    };
                    match checked {
                        Ok(true) => secret_out(app, &order, part, p.deadline, t)?,
                        Ok(false) => match claim_orn(app, part, &from, seq, &buyer_orien, secret)? {
                            Ok(()) => {
                                eprintln!("book order #{id}: claimed {} ORN on Orien for the buyer", crate::store::orn(part.orn));
                                app.store_lock().set_book_part(part.id, "orn_claimed")?;
                            }
                            Err(e) => {
                                eprintln!("book order #{id}: ORN claim failed: {e}");
                                continue;
                            }
                        },
                        Err(e) => {
                            eprintln!("book order #{id}: waiting for a valid ORN lock: {e}");
                            continue;
                        }
                    }
                    // The ORN are the buyer's: the seller's SOL at once. The
                    // part stays orn_claimed until that claim has landed.
                    send_sol_claim(app, chain.as_ref(), &order, &order_pk, &acct.terms.buyer, part, p, &secret, t);
                }
                // Too late for this server to claim the ORN: still checked
                // on Orien, in case a claim of ours (or one anyone finished)
                // landed; and, once its time is out, released only when
                // Orien proves the lock can no longer be claimed and wasn't.
                ("filled", Some(p)) => {
                    let lock = filled_lock(app, part);
                    let until = app.store_lock().book_part_lock_until(part.id)?;
                    match lock_says(&lock, until) {
                        LockSays::Revealed => {
                            secret_out(app, &order, part, p.deadline, t)?;
                            let secret = app.store_lock().book_secret(id, part.index)?;
                            send_sol_claim(app, chain.as_ref(), &order, &order_pk, &acct.terms.buyer, part, p, &secret, t);
                        }
                        LockSays::Unclaimed if t >= p.deadline => cleared.push(part.id),
                        LockSays::Unclaimed => {}
                        LockSays::Unknown if t >= p.deadline => {
                            eprintln!("book order #{id}: part {} waits for Orien to prove its ORN lock can no longer be claimed; not released this round", part.id)
                        }
                        LockSays::Unknown => {}
                    }
                }
                // ORN claimed: done once the SOL claim has landed; sent again
                // if it hasn't, while there's time for it to land.
                ("orn_claimed", Some(p)) => {
                    let sent = app.store_lock().book_part_claim(part.id)?;
                    let landed = if any_claim_landed(app, chain.as_ref(), part.id)? {
                        Some((0, Some(true)))
                    } else {
                        sent.as_ref().map(|(sig, at)| (*at, chain.landed(sig).unwrap_or(None)))
                    };
                    match orn_claimed_step(landed, p.deadline, t) {
                        ClaimStep::Done => {
                            part_done(app, &order, part)?;
                            settled += 1;
                        }
                        ClaimStep::Send => {
                            let secret = app.store_lock().book_secret(id, part.index)?;
                            send_sol_claim(app, chain.as_ref(), &order, &order_pk, &acct.terms.buyer, part, p, &secret, t);
                        }
                        ClaimStep::Wait => {}
                    }
                }
                ("orn_claimed", None) => settled += usize::from(orn_claimed_gone(app, chain.as_ref(), &order, part, t)?),
                _ => {}
            }
        }
        for part in &parts {
            let Some(p) = acct.parts.iter().find(|p| p.index == part.index) else { continue };
            let alerted = app.store_lock().book_part_late_alerted(part.id).unwrap_or(true);
            if part_stuck(&part.state, p.deadline, t, alerted) {
                app.alerts().event(format!("🔴 {}", stuck_part_text(&order, part, p.deadline, t)));
                app.store_lock().mark_book_part_late_alerted(part.id)?;
            }
        }
        // Parts whose time ran out go back into the order, never one whose
        // secret is out. Read again: this pass may have claimed some ORN.
        let parts = app.store_lock().book_parts_of(id)?;
        for slot in release_slots(&acct.parts, &parts, t, &cleared) {
            if let Err(e) = chain.release(&order_pk, slot) {
                eprintln!("book order #{id}: cannot release slot {slot}: {e}");
            }
        }
    }
    Ok(settled)
}

/// A closed order's state from its parts: "closing" while any part is
/// undecided; then done if the done parts bought all of it, else expired or
/// cancelled; with the ORN and lamports bought, counted from the parts done.
/// "closing" is closed for trading (never on the board, never reserved) but
/// still settled.
fn closed_state(order: &BookOrder, parts: &[BookPart], t: i64) -> (&'static str, u64, u64) {
    let done = parts.iter().filter(|p| p.state == "done");
    let orn = done.clone().map(|p| p.orn).sum::<u64>().min(order.orn_total);
    let lamports = done.map(|p| p.lamports).sum::<u64>().min(order.lamports_total);
    let undecided = parts.iter().any(|p| matches!(p.state.as_str(), "reserved" | "filled" | "orn_claimed"));
    let state = if undecided {
        "closing"
    } else if order.orn_total > 0 && orn == order.orn_total {
        "done"
    } else if t >= order.expiry {
        "expired"
    } else {
        "cancelled"
    };
    (state, orn, lamports)
}

/// Sends the SOL claim that pays `part`'s seller and keeps its signature;
/// the part is done only once it lands. Never with too little time left.
#[allow(clippy::too_many_arguments)]
fn send_sol_claim(app: &Arc<crate::api::App>, chain: &dyn BookChain, order: &BookOrder, order_pk: &Pubkey, buyer: &Pubkey, part: &BookPart, p: &book::Part, secret: &[u8; 32], t: i64) {
    if t + LAST_CLAIM_SECONDS >= p.deadline {
        return;
    }
    match chain.claim(order_pk, p.slot, &p.seller, buyer, secret) {
        Ok(sig) => {
            eprintln!("book order #{}: sent the SOL claim for part {} to {} ({sig})", order.id, part.id, solana::text(&p.seller));
            if let Err(e) = app.store_lock().book_part_claim_sent(part.id, &sig, t) {
                eprintln!("book order #{}: cannot keep the claim of part {}: {e}", order.id, part.id);
            }
        }
        Err(e) => eprintln!("book order #{}: SOL claim failed, trying again: {e}", order.id),
    }
}

/// The seller's SOL claim landed: the part is done, and both are told.
fn part_done(app: &Arc<crate::api::App>, order: &BookOrder, part: &BookPart) -> Result<()> {
    {
        let store = app.store_lock();
        store.set_book_part(part.id, "done")?;
        reservation_sold(&store, part.seller, part.created / 86_400)?;
    }
    notify(app, order, part);
    Ok(())
}

/// A part whose ORN went to the buyer is gone from Solana: done if its SOL
/// was claimed for the seller (its claim landed, or it went before its
/// deadline); if it went back to the buyer, the seller was not paid, and
/// the founder is told at once. Whether it is done.
fn orn_claimed_gone(app: &Arc<crate::api::App>, chain: &dyn BookChain, order: &BookOrder, part: &BookPart, t: i64) -> Result<bool> {
    if any_claim_landed(app, chain, part.id)? {
        part_done(app, order, part)?;
        return Ok(true);
    }
    let seen = app.store_lock().book_part_seen(part.id)?;
    match gone_after_orn_claimed(seen, t) {
        "done" => {
            part_done(app, order, part)?;
            return Ok(true);
        }
        why => {
            app.store_lock().set_book_part(part.id, "released")?;
            let sure = if why == "unsure" { " (it may have been claimed just before; check Solana)" } else { "" };
            app.alerts().event(format!(
                "🔴 Buy order #{}: part {} ({} ORN) was claimed for the buyer but its {} lamports went back to the buyer, not to the seller {}{sure}",
                order.id, part.id, crate::store::orn(part.orn), part.lamports, part.seller_sol
            ));
        }
    }
    Ok(false)
}

/// Claims part `part`'s ORN on Orien for the buyer. The claim gives the
/// secret to Orien even if its answer is lost, and anyone can finish it
/// until the lock's `until`: so a filled part is released only once Orien
/// proves that time over with no secret out (`lock_says`).
fn claim_orn(app: &Arc<crate::api::App>, part: &BookPart, from: &AccountId, seq: u64, buyer_orien: &AccountId, secret: [u8; 32]) -> Result<Result<()>> {
    Ok(app.payments().claim_lock(from, seq, buyer_orien, part.orn, secret))
}

/// Whether any SOL claim sent for part `id` landed: a lost answer, or one
/// sent again, must not make a paid seller look unpaid.
fn any_claim_landed(app: &Arc<crate::api::App>, chain: &dyn BookChain, id: i64) -> Result<bool> {
    let sigs = app.store_lock().book_part_claims(id)?;
    Ok(sigs.iter().any(|sig| chain.landed(sig).unwrap_or(None) == Some(true)))
}

/// Filled part `part`'s ORN lock as Orien proves it (see `lock_says`),
/// keeping the lock's end if this server hadn't yet.
fn filled_lock(app: &Arc<crate::api::App>, part: &BookPart) -> Result<Option<orien_net::client::ProvenLock>> {
    let (Some(from), Some(seq)) = (part.lock_from.as_deref(), part.lock_seq) else { return Ok(None) };
    let from = from.parse::<AccountId>().map_err(|_| anyhow!("bad lock address"))?;
    let lock = app.payments().proven_lock_checked(&from, seq)?;
    if let Some(escrow) = lock.as_ref().and_then(|l| l.made.as_ref()) {
        app.store_lock().keep_book_part_lock_until(part.id, escrow.until)?;
    }
    Ok(lock)
}

/// A filled part turns out to have its secret out on Orien: the buyer has
/// the ORN, so the seller must have the SOL. Marked orn_claimed, and its
/// SOL claim follows. Expected when this server's own ORN claim landed
/// with its answer lost; the founder is told only when it's too late to
/// claim the SOL for the seller.
fn secret_out(app: &Arc<crate::api::App>, order: &BookOrder, part: &BookPart, deadline: i64, t: i64) -> Result<()> {
    app.store_lock().set_book_part(part.id, "orn_claimed")?;
    if secret_out_alarms(deadline, t) {
        app.alerts().event(format!(
            "🔴 Buy order #{}: part {} ({} ORN, {} lamports) was still 'filled' but its ORN were claimed for the buyer on Orien, and it is too late to claim its SOL for the seller; check Solana. Seller {}.",
            order.id, part.id, crate::store::orn(part.orn), part.lamports, part.seller_sol
        ));
    } else {
        eprintln!("book order #{}: part {}'s ORN were claimed for the buyer on Orien; claiming its SOL for the seller", order.id, part.id);
    }
    Ok(())
}

/// A filled part is gone from Solana (see `filled_gone_step`): done if it
/// was claimed for the seller, as the seller's wallet does once the secret
/// is out; released if it went back to the buyer, and the founder told only
/// when the buyer has the ORN too. Kept filled while Orien can't say.
/// Whether it is done.
fn filled_gone(app: &Arc<crate::api::App>, chain: &dyn BookChain, order: &BookOrder, part: &BookPart, t: i64) -> Result<bool> {
    let landed = any_claim_landed(app, chain, part.id)?;
    let seen = app.store_lock().book_part_seen(part.id)?;
    let says = if landed {
        LockSays::Unknown
    } else {
        let lock = filled_lock(app, part);
        let until = app.store_lock().book_part_lock_until(part.id)?;
        lock_says(&lock, until)
    };
    let step = filled_gone_step(landed, seen, t, says);
    let owed = |why: &str| {
        format!(
            "🔴 Buy order #{}: part {} ({} ORN) went back to the buyer on Solana, but its ORN were claimed for the buyer on Orien: seller {} is owed {} lamports{why}.",
            order.id, part.id, crate::store::orn(part.orn), part.seller_sol, part.lamports
        )
    };
    match step {
        FilledGone::Done => {
            part_done(app, order, part)?;
            return Ok(true);
        }
        FilledGone::Released => app.store_lock().set_book_part(part.id, "released")?,
        FilledGone::Owed => {
            app.store_lock().set_book_part(part.id, "released")?;
            app.alerts().event(owed(""));
        }
        FilledGone::Unsure => {
            app.store_lock().set_book_part(part.id, "released")?;
            app.alerts().event(owed(" (it may have been claimed for the seller just before its deadline; check Solana)"));
        }
        FilledGone::Wait => eprintln!("book order #{}: part {} is gone from Solana; Orien can't say yet whether its ORN were claimed", order.id, part.id),
    }
    Ok(false)
}

fn notify(app: &Arc<crate::api::App>, order: &BookOrder, part: &BookPart) {
    let sol = format!("{} SOL", format!("{:.4}", part.lamports as f64 / 1e9).trim_end_matches('0').trim_end_matches('.'));
    app.tell(crate::push::Event {
        account: order.buyer,
        address: Some(order.buyer_orien.clone()),
        body: format!("Buy order: {} ORN are in your wallet", crate::store::orn(part.orn)),
        kind: "swap",
        open: serde_json::json!({ "book": order.id }),
    });
    app.tell(crate::push::Event {
        account: part.seller,
        address: part.lock_from.clone(),
        body: format!("Sold {} ORN: {sol} sent to your SOL wallet", crate::store::orn(part.orn)),
        kind: "swap",
        open: serde_json::json!({ "book": order.id }),
    });
}

/// Whether a part still has something to do on Solana or Orien.
fn under_way(part: &BookPart) -> bool {
    matches!(part.state.as_str(), "reserved" | "filled" | "orn_claimed")
}

/// Settles part-filling orders every few seconds while a part is under way,
/// and otherwise looks at them every other time: they only wait for a seller,
/// for their buyer to cancel, or to expire.
pub fn watch(app: Arc<crate::api::App>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(8));
        let mut skipped = true;
        loop {
            tick.tick().await;
            skipped = !skipped && !app.store_lock().any_book_part_under_way().unwrap_or(true);
            if skipped {
                continue;
            }
            let app = app.clone();
            let _ = tokio::task::spawn_blocking(move || {
                if let Err(e) = settle_once(&app) {
                    eprintln!("book orders: {e:#}");
                }
            })
            .await;
        }
    });
}

#[cfg(test)]
mod stuck_tests {
    use super::*;

    #[test]
    fn only_reservations_that_reached_solana_and_didnt_sell_count_against_a_seller() {
        let folder = std::env::temp_dir().join(format!("reservations-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let network = Arc::new(crate::wallets::Fake::default());
        let app = crate::api::App::new(Store::in_memory().unwrap(), crate::images::Folder::open(&folder).unwrap(), "https://orien.network", true, crate::mail::Mailer::log_only(), crate::screen::Screener::off(), network, &"0".repeat(64)).unwrap();
        let spent = |who: &str| -> u64 { app.store_lock().db.query_row("SELECT spent FROM payer_days WHERE wallet = ?1", [who], |r| r.get::<_, i64>(0)).unwrap() as u64 };
        let refused = anyhow!("https://x: Transaction simulation failed: Error processing Instruction 0");
        for _ in 0..RESERVATIONS_A_DAY + 5 {
            let day = take_reservation(&app, 7).unwrap();
            reservation_refused(&app, 7, day, &refused).unwrap();
        }
        assert_eq!((spent(&reservations_of(7)), spent(RELAYER)), (0, 0));
        // One that may have been taken still counts toward the fees.
        let day = take_reservation(&app, 7).unwrap();
        reservation_refused(&app, 7, day, &anyhow!("cannot reach https://x")).unwrap();
        assert_eq!((spent(&reservations_of(7)), spent(&all_reservations_of(7)), spent(RELAYER)), (1, 1, RESERVATION_FEES));
        reservation_sold(&app.store_lock(), 7, day).unwrap();
        // Sales don't count, their fees do.
        for _ in 0..RESERVATIONS_A_DAY + 5 {
            let day = take_reservation(&app, 7).unwrap();
            reservation_sold(&app.store_lock(), 7, day).unwrap();
        }
        assert_eq!(spent(RELAYER), (RESERVATIONS_A_DAY + 6) * RESERVATION_FEES);
        for _ in 0..RESERVATIONS_A_DAY {
            take_reservation(&app, 7).unwrap();
        }
        assert!(take_reservation(&app, 7).unwrap_err().to_string().contains("without selling"));
        assert_eq!(spent(&all_reservations_of(7)), 2 * RESERVATIONS_A_DAY + 6, "sales too");
        app.store_lock().db.execute("UPDATE payer_days SET spent = 0 WHERE wallet = ?1", [reservations_of(7)]).unwrap();
        for _ in 2 * RESERVATIONS_A_DAY + 6..ALL_RESERVATIONS_A_DAY {
            let day = take_reservation(&app, 7).unwrap();
            reservation_sold(&app.store_lock(), 7, day).unwrap();
        }
        assert!(take_reservation(&app, 7).unwrap_err().to_string().contains("as one account can in a day"));
        assert!(take_reservation(&app, 8).is_ok());
        // The relayer's ceiling holds for everyone, and counts against nobody.
        app.store_lock().db.execute("UPDATE payer_days SET spent = ?2 WHERE wallet = ?1", params![RELAYER, RESERVATION_FEES_A_DAY as i64]).unwrap();
        assert!(take_reservation(&app, 8).unwrap_err().to_string().contains("too many buy orders were taken today"));
        assert_eq!(spent(&reservations_of(8)), 1);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_part_is_stuck_only_past_deadline_and_grace_and_once() {
        let d = 1000;
        assert!(!part_stuck("reserved", d, d + STUCK_GRACE_SECONDS, false), "grace not over");
        assert!(part_stuck("reserved", d, d + STUCK_GRACE_SECONDS + 1, false));
        assert!(part_stuck("filled", d, d + 500, false));
        assert!(!part_stuck("filled", d, d + 500, true), "said already");
        assert!(part_stuck("orn_claimed", d, d + 500, false), "its SOL claim never landed");
        // Gone from Solana after its ORN were claimed for the buyer.
        assert_eq!(gone_after_orn_claimed(None, d + 10), "unsure", "never seen: no evidence it was claimed");
        assert_eq!(gone_after_orn_claimed(Some((d, d - 30)), d - 5), "done", "only a claim takes it before the deadline");
        assert_eq!(gone_after_orn_claimed(Some((d, d + 3)), d + 9), "released", "still there after the deadline: released");
        assert_eq!(gone_after_orn_claimed(Some((d, d - 2)), d + 4), "unsure");
        assert!(!part_stuck("done", d, d + 500, false));
        assert!(!part_stuck("reserved", d, d - 5, false), "before the deadline");
    }

    fn part(index: u8, state: &str) -> BookPart {
        BookPart {
            id: index as i64, order: 7, index, hash: String::new(), seller: 2, seller_sol: String::new(), orn: 1, lamports: 1,
            state: state.into(), lock_from: None, lock_seq: None, created: 0,
        }
    }

    fn on_chain(slot: u8, index: u8, deadline: i64) -> book::Part {
        book::Part { slot, index, hash: [0; 32], seller: [0; 32], orn: 1, lamports: 1, deadline }
    }

    #[test]
    fn a_sol_claim_sent_but_not_landed_is_not_done_and_is_sent_again_while_there_is_time() {
        let d = 10_000;
        let t = d - 1000;
        // Nothing sent yet: send it.
        assert_eq!(orn_claimed_step(None, d, t), ClaimStep::Send);
        // Sent, not seen on Solana yet: not done, wait.
        assert_eq!(orn_claimed_step(Some((t, None)), d, t + 10), ClaimStep::Wait);
        // Still not landed after the resend interval: sent again.
        assert_eq!(orn_claimed_step(Some((t, None)), d, t + CLAIM_RESEND_SECONDS), ClaimStep::Send);
        // Landed with an error: sent again.
        assert_eq!(orn_claimed_step(Some((t, Some(false))), d, t + 10), ClaimStep::Send);
        // Too close to the deadline to land in time: never sent.
        assert_eq!(orn_claimed_step(None, d, d - LAST_CLAIM_SECONDS), ClaimStep::Wait);
        assert_eq!(orn_claimed_step(Some((t, None)), d, d - LAST_CLAIM_SECONDS), ClaimStep::Wait);
        assert_eq!(orn_claimed_step(Some((t, Some(false))), d, d + 5), ClaimStep::Wait);
        assert_eq!(orn_claimed_step(None, d, d - LAST_CLAIM_SECONDS - 1), ClaimStep::Send);
    }

    #[test]
    fn a_sol_claim_is_done_once_it_has_landed() {
        let d = 10_000;
        assert_eq!(orn_claimed_step(Some((d - 1000, Some(true))), d, d - 990), ClaimStep::Done);
        assert_eq!(orn_claimed_step(Some((d - 1000, Some(true))), d, d + 60), ClaimStep::Done, "landed in time, seen late");
    }

    #[test]
    fn a_part_whose_secret_is_out_is_never_released() {
        let d = 1000;
        let chain = [on_chain(0, 1, d), on_chain(1, 2, d), on_chain(2, 3, d), on_chain(3, 4, d), on_chain(4, 5, d + 50), on_chain(5, 6, d)];
        let parts = [part(1, "filled"), part(2, "orn_claimed"), part(3, "done"), part(4, "claimed"), part(5, "reserved")];
        // Slot 0: filled, released only once Orien cleared it. Slot 4: time
        // not out. Slot 5: not ours.
        assert_eq!(release_slots(&chain, &parts, d, &[]), vec![5], "a filled part Orien hasn't cleared stays");
        assert_eq!(release_slots(&chain, &parts, d, &[1]), vec![0, 5]);
        assert!(release_slots(&chain, &parts, d - 1, &[1]).is_empty(), "before the deadline");
        for state in ["orn_claimed", "claimed", "done"] {
            assert!(!releasable(Some(state), true), "{state}");
        }
        assert!(!releasable(Some("filled"), false));
    }

    fn proven(epoch: u64, until: Option<u64>, secret: bool, checked: bool) -> Result<Option<orien_net::client::ProvenLock>> {
        let made = until.map(|until| orien_ledger::Escrow { to: orien_crypto::Hash32([1; 32]), amount: 1, hash: [2; 32], until });
        Ok(Some(orien_net::client::ProvenLock { epoch, made, secret: secret.then_some([3; 32]), checked }))
    }

    #[test]
    fn a_filled_part_is_not_released_before_its_locks_until_even_long_after_this_servers_claim() {
        // Lock until epoch 310; this server tried its ORN claim at epoch 300.
        // Any claim can still be finished until 310 begins.
        for epoch in [302, 305, 309] {
            assert_eq!(lock_says(&proven(epoch, Some(310), false, true), None), LockSays::Unknown, "epoch {epoch}");
            assert_eq!(lock_says(&proven(epoch, None, false, true), Some(310)), LockSays::Unknown, "epoch {epoch}, kept until");
        }
    }

    #[test]
    fn a_filled_part_is_released_at_or_after_until_on_a_head_epoch_proof_of_no_secret() {
        assert_eq!(lock_says(&proven(310, Some(310), false, true), None), LockSays::Unclaimed);
        assert_eq!(lock_says(&proven(312, None, false, true), Some(310)), LockSays::Unclaimed, "refunded: until as kept");
        // The proven lock's own until wins when later than the one kept.
        assert_eq!(lock_says(&proven(311, Some(312), false, true), Some(310)), LockSays::Unknown);
        // No until known at all: nothing to go by.
        assert_eq!(lock_says(&proven(400, None, false, true), None), LockSays::Unknown);
        // A secret out is out, whenever.
        assert_eq!(lock_says(&proven(305, Some(310), true, true), None), LockSays::Revealed);
        assert_eq!(lock_says(&proven(320, None, true, false), None), LockSays::Revealed);
        // Past the time a secret stays readable, a missing one proves nothing.
        let far = 310 + orien_ledger::state::REVEALED_EPOCHS;
        assert_eq!(lock_says(&proven(far, None, false, true), Some(310)), LockSays::Unknown);
    }

    #[test]
    fn a_filled_part_is_not_released_on_a_certificate_fallback_answer() {
        assert_eq!(lock_says(&proven(320, Some(310), false, false), None), LockSays::Unknown);
        assert_eq!(lock_says(&proven(320, Some(310), false, false), Some(310)), LockSays::Unknown);
        assert_eq!(lock_says(&Ok(None), Some(310)), LockSays::Unknown, "nothing proven");
        assert_eq!(lock_says(&Err(anyhow!("no validator answers")), Some(310)), LockSays::Unknown);
    }

    #[test]
    fn a_filled_part_gone_from_solana_before_its_deadline_was_claimed_for_the_seller() {
        let d = 10_000;
        // Seen before the deadline and gone before it: only a claim takes
        // it, and that needs the secret: done only once Orien shows it out.
        assert_eq!(filled_gone_step(false, Some((d, d - 200)), d - 60, LockSays::Revealed), FilledGone::Done);
        for says in [LockSays::Unknown, LockSays::Unclaimed] {
            assert_eq!(filled_gone_step(false, Some((d, d - 200)), d - 60, says), FilledGone::Wait, "no evidence: never done");
        }
        assert_eq!(filled_gone_step(true, Some((d, d + 5)), d + 60, LockSays::Revealed), FilledGone::Done, "our claim landed");
        // Seen after the deadline: released; the seller owed only if the buyer has the ORN.
        assert_eq!(filled_gone_step(false, Some((d, d + 5)), d + 60, LockSays::Unclaimed), FilledGone::Released);
        assert_eq!(filled_gone_step(false, Some((d, d + 5)), d + 60, LockSays::Revealed), FilledGone::Owed);
        assert_eq!(filled_gone_step(false, Some((d, d + 5)), d + 60, LockSays::Unknown), FilledGone::Wait);
        // Last seen before the deadline, gone after it: either.
        assert_eq!(filled_gone_step(false, Some((d, d - 5)), d + 60, LockSays::Revealed), FilledGone::Unsure);
        assert_eq!(filled_gone_step(false, Some((d, d - 5)), d + 60, LockSays::Unclaimed), FilledGone::Released);
        assert_eq!(filled_gone_step(false, None, d + 60, LockSays::Revealed), FilledGone::Unsure, "never seen: not assumed claimed");
    }

    #[test]
    fn an_order_is_closed_only_on_two_no_account_reads_30_s_apart() {
        let t = 1_000;
        assert_eq!(gone_reads(None, t), ((t, t), false), "one read changes nothing");
        assert_eq!(gone_reads(Some((t, t)), t + 8), ((t, t + 8), false));
        assert_eq!(gone_reads(Some((t, t + 8)), t + 29), ((t, t + 29), false));
        assert_eq!(gone_reads(Some((t, t + 29)), t + 30), ((t, t + 30), true));
        // A gap in the reads (a restart, say) starts the count again.
        assert_eq!(gone_reads(Some((t, t)), t + GONE_READS_GAP_SECONDS + 1).1, false);
        // A clock going back starts it again too.
        assert_eq!(gone_reads(Some((t, t + 40)), t + 35), ((t + 35, t + 35), false));
    }

    #[test]
    fn a_secret_found_out_alarms_only_when_the_sellers_sol_can_no_longer_be_claimed() {
        let d = 10_000;
        assert!(!secret_out_alarms(d, d - LAST_CLAIM_SECONDS - 1), "our own claim's answer was lost: just claim the SOL");
        assert!(!secret_out_alarms(d, d - 600));
        assert!(secret_out_alarms(d, d - LAST_CLAIM_SECONDS), "too late to claim");
        assert!(secret_out_alarms(d, d + 30), "found too late");
    }

    #[test]
    fn a_part_is_held_three_epochs_and_an_hour_and_only_orders_that_can_hold_it_are_sold_into() {
        assert_eq!(fill_window(Some(3600)), 4 * 3600);
        assert_eq!(fill_window(None), 4 * 3600, "an hour when Orien can't say");
        assert_eq!(fill_window(Some(600)), 3 * 600 + 3600);
        let t = 1000;
        let w = 4 * 3600;
        assert!(fillable(Some(5 * 3600), t + 7 * 86400, t, w));
        assert!(!fillable(Some(3 * 3600), t + 7 * 86400, t, w), "parts may not be held long enough");
        assert!(!fillable(Some(5 * 3600), t + w - 1, t, w), "expires first");
        assert!(fillable(Some(w), t + w, t, w), "just enough");
        assert!(fillable(None, t + w, t, w));
        assert!(!fillable(None, t + w - 1, t, w));
    }

    #[test]
    fn an_order_closed_with_an_undecided_part_waits_as_closing_until_it_is_decided() {
        let path = std::env::temp_dir().join(format!("orien-market-closing-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let store = crate::store::Store::open(&path).unwrap();
        store.db.execute_batch(
            "INSERT INTO accounts (id, name, handle, created) VALUES (1, 'B', 'b', 1), (2, 'S', 's', 1);
             INSERT INTO book_orders (id, buyer, order_pubkey, secrets, buyer_orien, buyer_sol, orn_total, lamports_total, orn_left, lamports_left, expiry, state, created, updated)
                 VALUES (7, 1, 'pk7', x'00', '', '', 2, 2, 2, 2, 1000, 'open', 1, 1);",
        ).unwrap();
        let close = |parts: &[BookPart], t: i64| {
            let order = store.book_order(7).unwrap().unwrap();
            let (state, orn, lamports) = closed_state(&order, parts, t);
            store.close_book_order(7, state, order.orn_total - orn, order.lamports_total - lamports).unwrap();
            let order = store.book_order(7).unwrap().unwrap();
            (order.state, order.orn_left)
        };
        // Closed with a part undecided: closing, never offered or reserved,
        // but still settled.
        assert_eq!(close(&[part(0, "done"), part(1, "filled")], 10), ("closing".into(), 1));
        assert!(store.open_book_orders().unwrap().is_empty());
        assert!(store.active_book_ids().unwrap().contains(&7));
        assert_eq!(close(&[part(0, "done"), part(1, "orn_claimed")], 2000), ("closing".into(), 1), "still waiting, even past expiry");
        // Decided: done once everything was bought, and final.
        assert_eq!(close(&[part(0, "done"), part(1, "done")], 2000), ("done".into(), 0));
        assert!(!store.active_book_ids().unwrap().contains(&7));
        assert_eq!(close(&[part(0, "done"), part(1, "filled")], 2000), ("done".into(), 0), "done never changes");
        // Nothing bought: cancelled (or expired) once the part is decided.
        store.db.execute("UPDATE book_orders SET state = 'open', orn_left = 2, lamports_left = 2 WHERE id = 7", []).unwrap();
        assert_eq!(close(&[part(0, "reserved")], 10), ("closing".into(), 2));
        assert_eq!(close(&[part(0, "released")], 10), ("cancelled".into(), 2));
        assert_eq!(close(&[part(0, "released")], 2000), ("cancelled".into(), 2), "final: not relabelled expired");
        drop(store);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn an_order_being_cancelled_is_off_the_board_five_minutes_and_keeps_its_state() {
        let store = crate::store::Store::in_memory().unwrap();
        store.db.execute_batch(
            "INSERT INTO accounts (id, name, handle, created) VALUES (1, 'B', 'b', 1), (2, 'S', 's', 1);
             INSERT INTO book_orders (id, buyer, order_pubkey, secrets, buyer_orien, buyer_sol, orn_total, lamports_total, orn_left, lamports_left, expiry, state, created, updated)
                 VALUES (7, 1, 'pk7', x'00', '', '', 2, 2, 2, 2, 1000, 'open', 1, 1);",
        ).unwrap();
        let listed = || !store.open_book_orders().unwrap().is_empty();
        assert!(listed() && !store.book_order_cancelling(7).unwrap());
        assert!(store.cancelling_book_order(7, 2).is_err(), "only its buyer");
        assert!(store.cancelling_book_order(8, 1).is_err(), "no such order");
        assert!(listed());
        assert_eq!(store.cancelling_book_order(7, 1).unwrap().state, "open");
        assert!(!listed() && store.book_order_cancelling(7).unwrap());
        assert!(store.active_book_ids().unwrap().contains(&7), "still settled");
        // Its cancel never landed: back by itself.
        store.db.execute("UPDATE book_orders SET cancelling = ?1 WHERE id = 7", [(now() - CANCELLING_SECONDS) as i64]).unwrap();
        assert!(listed() && !store.book_order_cancelling(7).unwrap());
        // No longer open: nothing changes, and that is fine.
        store.close_book_order(7, "cancelled", 2, 2).unwrap();
        assert_eq!(store.cancelling_book_order(7, 1).unwrap().state, "cancelled");
    }

    #[test]
    fn the_text_names_order_part_amounts_age_and_state() {
        let order = BookOrder {
            id: 7, buyer: 1, buyer_name: "b".into(), buyer_picture: None, buyer_done: 0, order_pubkey: "OrdPk".into(),
            buyer_orien: String::new(), buyer_sol: String::new(), orn_total: 0, lamports_total: 0, orn_left: 0, lamports_left: 0,
            expiry: 0, state: "open".into(), created: 0, max_fill_window: None,
        };
        let part = BookPart {
            id: 9, order: 7, index: 3, hash: String::new(), seller: 2, seller_sol: String::new(), orn: 5_000_000_000, lamports: 250_000_000,
            state: "filled".into(), lock_from: None, lock_seq: None, created: 0,
        };
        let text = stuck_part_text(&order, &part, 1000, 1000 + 600);
        assert!(text.contains("#7") && text.contains("part #9") && text.contains("10 min") && text.contains("filled") && text.contains("0.2500 SOL") && text.contains("OrdPk"), "{text}");
    }
}
