//! Solana as the Market reads it and writes to it: through the free public
//! services. A service of your own (`--solana-rpc`) is asked first when one
//! is set, and the free ones only when it fails: busy or out of credits
//! (429), failing (5xx), not answering in time, or giving an answer that
//! makes no sense.
//!
//! The free services lag, and one may be at an older block than another. One
//! good answer from them is enough, but "it isn't there" never is:
//!
//! - Solana's time, a recent blockhash (the newest any gives), sending a
//!   transaction and whether one landed: one free service's answer will do.
//!   Their time only while it is no more than 5 minutes behind this server's
//!   clock, so a deadline never seems further off than it is.
//! - An account found: one free service that shows it is enough, whatever the
//!   others fail to answer or don't show; the newest, if several do. What is
//!   final on Solana stays so, and waiting for every service held up each
//!   order whenever one was busy. A service well behind another doesn't
//!   count, and the only one left counts only while it is close to this
//!   server's clock.
//! - An account missing (or no longer the order asked about): never on one
//!   service's word. Only when at least two free services answer and all of
//!   them say so, and they still all say so at least `MISSING_CONFIRM` later
//!   by this server's own clock. Until then the read is an error
//!   ([`NotSeenYet`]), so nothing is closed, finished or released that round.
//!   A free service behind the others can say an order that exists isn't
//!   there; closing an order on that would stop this server settling it while
//!   a seller's ORN are locked for it. The book orders' own rule (two "no
//!   account" reads 30 s apart in Solana's time) still comes on top of this.
//!
//! A service of your own is believed the same way: what it shows counts by
//! itself while it is close to this server's clock, and a "missing" of its
//! counts as one service's, which the free ones must confirm. Only where
//! there are no free ones is its word enough.
//!
//! Orders with nothing under way are looked at together ([`OrderSolana::look`]):
//! one request to one service for all of them and Solana's time. Any it
//! doesn't show is then read by itself, by the rules above.

use anyhow::{Result, anyhow, bail};
use orien_swap::solana::{self, Account, Pubkey, Solana, TransactionStatus};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The free public Solana services.
pub const PUBLIC: [&str; 2] = ["https://api.mainnet-beta.solana.com", "https://solana-rpc.publicnode.com"];

/// The services a file names, one a line. What is wrong with it is said
/// without repeating any of it: an address can hold a key.
pub fn addresses(text: &str) -> Result<Vec<String>> {
    let lines: Vec<String> = text.lines().map(|line| line.trim().to_string()).filter(|line| !line.is_empty()).collect();
    if lines.is_empty() {
        bail!("it is empty");
    }
    for (n, line) in lines.iter().enumerate() {
        let host = line.strip_prefix("https://").map(|rest| rest.split('/').next().unwrap_or_default());
        if !host.is_some_and(|host| host.contains('.') && !host.contains('@')) || line.contains(char::is_whitespace) {
            bail!("line {} is not an https:// address without a user name", n + 1);
        }
    }
    Ok(lines)
}

/// How long a service of your own is passed over once it fails: asked again
/// after this, so one that is down or slow to time out doesn't hold up
/// every read meanwhile.
const PRIMARY_REST: Duration = Duration::from_secs(30);
/// A "missing" from the free services counts only once they all still say
/// so this long after they first did.
pub const MISSING_CONFIRM: Duration = Duration::from_secs(30);
/// A "missing" this long after the last one starts the count again: what
/// happened in between is not known.
const MISSING_GAP: Duration = Duration::from_secs(300);
/// The free services' time is used only while it is at most this far
/// behind this server's own clock. A deadline must never be thought
/// further off than it is: ORN are claimed for a buyer only with time left
/// to pay the seller on Solana.
pub(crate) const SPARE_TIME_BEHIND: i64 = 300;
/// A free service's account doesn't count when it is this many slots (about
/// a minute) older than another's answer.
const SPARE_BEHIND_SLOTS: u64 = 150;
/// The only free service whose answer counts must be at most this many
/// seconds behind this server's own clock (finalized is normally some 15).
const SPARE_ALONE_BEHIND: i64 = 90;

/// No free service shows an account, and that isn't confirmed: the read is
/// put off, never taken as the account being gone.
#[derive(Debug)]
pub struct NotSeenYet;

impl std::fmt::Display for NotSeenYet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("That order isn't showing on Solana yet. Try again in a moment.")
    }
}

impl std::error::Error for NotSeenYet {}

/// Whether `error` is a [`NotSeenYet`].
pub fn not_seen_yet(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| cause.is::<NotSeenYet>())
}

pub struct OrderSolana {
    /// Services of your own, asked first; None when there are none.
    primary: Option<Solana>,
    /// The primary services as they may be logged: any key hidden.
    shown: String,
    /// Each free service by itself, so their answers can be compared here.
    spare: Vec<Solana>,
    confirm: Duration,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// Reading through the free services: logged once each way.
    on_spare: bool,
    primary_rests_until: Option<Instant>,
    /// Accounts the free services all said were missing: first and last time.
    missing: HashMap<Pubkey, (Instant, Instant)>,
}

impl OrderSolana {
    /// Solana through `primary`, falling back on `fallback` (those of them
    /// that aren't already in `primary`; none: no fallback). With no
    /// `primary`, through `fallback` alone, by the same rules.
    pub fn new(primary: &[&str], fallback: &[&str]) -> OrderSolana {
        let same = |a: &str, b: &str| a.trim().trim_end_matches('/') == b.trim().trim_end_matches('/');
        let spare: Vec<&str> = fallback.iter().copied().filter(|f| !f.trim().is_empty() && !primary.iter().any(|p| same(p, f))).collect();
        OrderSolana {
            primary: (!primary.is_empty()).then(|| Solana::with(primary, None)),
            shown: primary.iter().map(|base| solana::hidden(base)).collect::<Vec<_>>().join(", "),
            spare: spare.iter().map(|base| Solana::with(&[base.trim()], None)).collect(),
            confirm: MISSING_CONFIRM,
            state: Mutex::new(State::default()),
        }
    }

    /// How long a "missing" from the free services must hold before it
    /// counts: `MISSING_CONFIRM` unless changed (tests make it short).
    pub fn missing_confirmed_after(mut self, wait: Duration) -> OrderSolana {
        self.confirm = wait;
        self
    }

    /// Whether there is anything to fall back on.
    pub fn has_fallback(&self) -> bool {
        !self.spare.is_empty()
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn primary_resting(&self) -> bool {
        self.state().primary_rests_until.is_some_and(|until| Instant::now() < until)
    }

    fn primary_failed(&self, error: &anyhow::Error) {
        let mut state = self.state();
        state.primary_rests_until = Some(Instant::now() + PRIMARY_REST);
        if !state.on_spare {
            state.on_spare = true;
            eprintln!(
                "Solana for buy orders: {} failed ({}); reading through the free public services until it answers again",
                self.shown,
                solana::hidden(&format!("{error:#}"))
            );
        }
    }

    fn primary_answered(&self) {
        let mut state = self.state();
        state.primary_rests_until = None;
        if state.on_spare {
            state.on_spare = false;
            eprintln!("Solana for buy orders: {} answers again; reading through it", self.shown);
        }
    }

    /// The primary's answer; the free services' when it fails, or while
    /// it rests after failing. Whether the answer is theirs.
    fn either<T>(&self, primary: impl FnOnce(&Solana) -> Result<T>, spare: impl FnOnce(&[Solana]) -> Result<T>) -> Result<(T, bool)> {
        let Some(own) = &self.primary else {
            return spare(&self.spare).map(|answer| (answer, true));
        };
        if self.spare.is_empty() {
            return primary(own).map(|answer| (answer, false));
        }
        if !self.primary_resting() {
            match primary(own) {
                Ok(answer) => {
                    self.primary_answered();
                    return Ok((answer, false));
                }
                // Only this kind of request: it is still asked the others.
                Err(error) if solana::not_offered(&error) => {}
                Err(error) => self.primary_failed(&error),
            }
        }
        spare(&self.spare).map(|answer| (answer, true))
    }

    /// Solana's finalized time: the latest any service that answers gives,
    /// only while it isn't far behind this server's own clock.
    pub fn time(&self) -> Result<i64> {
        let own = |own: &Solana| {
            let time = own.time()?;
            if !self.spare.is_empty() && time < here() - SPARE_TIME_BEHIND {
                bail!("its time is {} s behind this server's", here() - time);
            }
            Ok(time)
        };
        self.either(own, |spare| {
            let time = answers(ask_each(spare, Solana::time))?.into_iter().max().expect("at least one");
            if time < here() - SPARE_TIME_BEHIND {
                bail!("the free Solana services' time is {} s behind this server's; trying again shortly", here() - time);
            }
            Ok(time)
        })
        .map(|(time, _)| time)
    }

    /// Solana's time, and those of `who` that are there, by one request (for
    /// each 99) to the first service that answers and is close to this
    /// server's clock. One that isn't in the answer is not known to be gone:
    /// [`OrderSolana::read`] settles that.
    pub fn look(&self, who: &[Pubkey]) -> Result<(i64, HashMap<Pubkey, Account>)> {
        let ask = |one: &Solana| {
            let (mut time, mut found) = (None, HashMap::new());
            let none: &[Pubkey] = &[];
            for some in if who.is_empty() { vec![none] } else { who.chunks(99).collect() } {
                // One that refuses even this is no use at all.
                let (at, accounts) = one.look(some).map_err(|error| if solana::not_offered(&error) { anyhow!("{error:#}") } else { error })?;
                if at < here() - SPARE_ALONE_BEHIND {
                    bail!("it is {} s behind this server", here() - at);
                }
                time = time.max(Some(at));
                found.extend(some.iter().zip(accounts).filter_map(|(who, account)| Some((*who, account?))));
            }
            Ok((time.expect("asked at least once"), found))
        };
        self.either(ask, |spare| {
            let mut last = None;
            for one in spare {
                match ask(one) {
                    Ok(found) => return Ok(found),
                    Err(error) => last = Some(error),
                }
            }
            Err(last.unwrap_or_else(|| anyhow!("no Solana service is set")))
        })
        .map(|(found, _)| found)
    }

    /// The claim that took the orien-lock lock at `lock`, if one has. It
    /// carries the secret behind `hash`, so any one service that shows it
    /// will do; None while none does.
    pub fn claimed(&self, program: &Pubkey, lock: &Pubkey, hash: &[u8; 32]) -> Result<Option<solana::Claimed>> {
        let ask = |one: &Solana| one.claimed(program, lock, hash);
        self.either(ask, |spare| Ok(answers(ask_each(spare, ask))?.into_iter().flatten().next())).map(|(claimed, _)| claimed)
    }

    /// A recent blockhash: from the free services the one that lasts longest,
    /// as one from a service that is behind may have run out already.
    pub fn blockhash(&self) -> Result<[u8; 32]> {
        self.either(Solana::blockhash, |spare| {
            let given = answers(ask_each(spare, Solana::blockhash_lifetime))?;
            Ok(given.into_iter().max_by_key(|(_, last)| *last).expect("at least one").0)
        })
        .map(|(hash, _)| hash)
    }

    /// Sends a signed transaction: through the primary, and through the
    /// free services when it can't be reached or is busy. One that answers
    /// with an error about the transaction itself is believed: the free
    /// services would only be paid to fail it again on Solana.
    pub fn send(&self, transaction: &[u8]) -> Result<String> {
        if let Some(own) = &self.primary
            && (self.spare.is_empty() || !self.primary_resting())
        {
            match own.send(transaction) {
                Ok(signature) => {
                    if !self.spare.is_empty() {
                        self.primary_answered();
                    }
                    return Ok(signature);
                }
                Err(error) if self.spare.is_empty() || !service_failed(&error) => return Err(error),
                Err(error) if solana::not_offered(&error) => {}
                Err(error) => self.primary_failed(&error),
            }
        }
        first(ask_each(&self.spare, |one| one.send(transaction)))
    }

    /// How far a sent transaction has landed, if it has: from the free
    /// services, the furthest any of them says, or an error if any says it
    /// failed.
    pub fn transaction_status(&self, signature: &str) -> Result<Option<TransactionStatus>> {
        self.either(
            |primary| primary.transaction_status(signature),
            |spare| {
                let mut best: Option<TransactionStatus> = None;
                for status in answers(ask_each(spare, |one| one.transaction_status(signature)))?.into_iter().flatten() {
                    if status.error.is_some() {
                        return Ok(Some(status));
                    }
                    if best.as_ref().is_none_or(|b| status.level > b.level) {
                        best = Some(status);
                    }
                }
                Ok(best)
            },
        )
        .map(|(status, _)| status)
    }

    /// The account at `who`, finalized, as `parse` reads it (None: not
    /// there, or not what `parse` looks for), by the rules at the top of
    /// this file.
    pub fn read<T>(&self, who: &Pubkey, parse: impl Fn(&Account) -> Option<T>) -> Result<Option<T>> {
        let wanted = |account: &Account| parse(account).is_some();
        let free = || self.spare.iter().collect::<Vec<_>>();
        let own = |own: &Solana| {
            if self.spare.is_empty() {
                return own.account(who);
            }
            let (slot, account) = own.account_seen(who)?;
            let account = account.filter(&wanted);
            if account.is_some() {
                let behind = own.behind(slot)?;
                if behind > SPARE_ALONE_BEHIND {
                    bail!("it is {behind} s behind this server");
                }
            }
            Ok(account)
        };
        let (mut found, mut spare) = self.either(own, |_| spare_account(&free(), who, wanted))?;
        if let (None, false, Some(own)) = (&found, spare || self.spare.is_empty(), &self.primary) {
            // One service's "missing": the free ones have a say.
            let all: Vec<&Solana> = std::iter::once(own).chain(&self.spare).collect();
            (found, spare) = (spare_account(&all, who, wanted)?, true);
        }
        let read = found.as_ref().and_then(parse);
        let mut state = self.state();
        if read.is_some() {
            state.missing.remove(who);
            return Ok(read);
        }
        if !spare {
            return Ok(None);
        }
        let now = Instant::now();
        state.missing.retain(|_, (_, last)| now.saturating_duration_since(*last) <= MISSING_GAP);
        let (keep, confirmed) = missing_reads(state.missing.get(who).copied(), now, self.confirm);
        state.missing.insert(*who, keep);
        if confirmed { Ok(None) } else { Err(anyhow::Error::new(NotSeenYet)) }
    }
}

/// The "missing" reads of an account kept so far (first, last) and one
/// more `now`: what to keep, and whether it now counts as missing.
fn missing_reads(kept: Option<(Instant, Instant)>, now: Instant, confirm: Duration) -> ((Instant, Instant), bool) {
    let since = match kept {
        Some((since, last)) if now >= last && now - last <= MISSING_GAP => since,
        _ => now,
    };
    ((since, now), now - since >= confirm)
}

/// The account at `who` as the free services give it, when one of them shows
/// it as `wanted`: the newest one's. None only if at least two answer and
/// none shows it; one service's "missing" is not seen yet. Services that
/// don't answer, or are well behind another, don't count, and one left by
/// itself only while it is close to this server's clock.
fn spare_account(spare: &[&Solana], who: &Pubkey, wanted: impl Fn(&Account) -> bool) -> Result<Option<Account>> {
    let (mut seen, mut last) = (Vec::new(), None);
    for (one, answer) in spare.iter().zip(ask_each(spare.iter().copied(), |one| one.account_seen(who))) {
        match answer {
            Ok((slot, account)) => seen.push((one, slot, account.filter(&wanted))),
            Err(error) => last = Some(error),
        }
    }
    let newest = seen.iter().map(|(_, slot, _)| *slot).max().ok_or_else(|| last.unwrap_or_else(|| anyhow!("no Solana service is set")))?;
    seen.retain(|(_, slot, _)| slot.saturating_add(SPARE_BEHIND_SLOTS) >= newest);
    if let [(one, slot, Some(_))] = seen.as_slice() {
        let behind = one.behind(*slot)?;
        if behind > SPARE_ALONE_BEHIND {
            bail!("the only free Solana service that answers is {behind} s behind this server; trying again shortly");
        }
    }
    let answered = seen.len();
    let shown: Vec<(u64, Account)> = seen.into_iter().filter_map(|(_, slot, account)| Some((slot, account?))).collect();
    let Some(newest) = shown.iter().map(|(slot, _)| *slot).max() else {
        return if answered >= 2 { Ok(None) } else { Err(anyhow::Error::new(NotSeenYet)) };
    };
    let mut latest = shown.into_iter().filter(|(slot, _)| *slot == newest).map(|(_, account)| account);
    let account = latest.next().expect("the newest is one of them");
    if latest.any(|other| other != account) {
        bail!("the free Solana services disagree about {}; trying again shortly", solana::text(who));
    }
    Ok(Some(account))
}

/// This server's own clock.
fn here() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs() as i64)
}

/// Each service's answer, in their order, asked at the same time.
fn ask_each<'a, T: Send>(services: impl IntoIterator<Item = &'a Solana>, ask: impl Fn(&Solana) -> Result<T> + Sync) -> Vec<Result<T>> {
    let ask = &ask;
    std::thread::scope(|scope| {
        let asked: Vec<_> = services.into_iter().map(|one| scope.spawn(move || ask(one))).collect();
        asked.into_iter().map(|one| one.join().unwrap_or_else(|_| Err(anyhow!("a Solana request stopped short")))).collect()
    })
}

/// The answers given; an error only if there are none.
fn answers<T>(results: Vec<Result<T>>) -> Result<Vec<T>> {
    let (mut answers, mut last) = (Vec::new(), None);
    for result in results {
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

/// The first answer, in order.
fn first<T>(results: Vec<Result<T>>) -> Result<T> {
    answers(results).map(|answers| answers.into_iter().next().expect("at least one"))
}

/// Whether a service failed (couldn't be reached, was busy or out of
/// credits, gave no JSON) rather than answering with an error about the
/// request.
fn service_failed(error: &anyhow::Error) -> bool {
    let text = format!("{error:#}");
    solana::not_offered(error) || error.chain().any(|cause| cause.is::<std::io::Error>()) || ["is busy", "cannot reach", "gave no JSON"].iter().any(|said| text.contains(said))
}

/// Whether a transaction that couldn't be sent cost nothing: Solana tried it
/// before taking it and refused. Not when it says the transaction is already
/// done: then an earlier send of it got through.
pub(crate) fn refused_unsent(error: &anyhow::Error) -> bool {
    let text = format!("{error:#}").to_lowercase();
    text.contains("simulation failed") && !text.contains("already been processed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_counts_only_once_it_holds_for_the_wait_without_a_long_gap() {
        let start = Instant::now();
        let wait = MISSING_CONFIRM;
        let (kept, gone) = missing_reads(None, start, wait);
        assert!(!gone, "one read is never enough");
        let (kept, gone) = missing_reads(Some(kept), start + Duration::from_secs(10), wait);
        assert!(!gone, "nor two 10 s apart");
        assert_eq!(kept.0, start);
        let (kept, gone) = missing_reads(Some(kept), start + Duration::from_secs(30), wait);
        assert!(gone, "still missing 30 s after the first");
        // A gap longer than MISSING_GAP starts the count again.
        let later = kept.1 + MISSING_GAP + Duration::from_secs(1);
        let (kept, gone) = missing_reads(Some(kept), later, wait);
        assert!(!gone);
        assert_eq!(kept, (later, later));
    }

    #[test]
    fn no_fallback_when_the_free_services_are_the_primary() {
        let same = OrderSolana::new(&PUBLIC, &PUBLIC);
        assert!(!same.has_fallback());
        let own = OrderSolana::new(&["https://solana.example/?api-key=secret"], &PUBLIC);
        assert!(own.has_fallback());
        assert!(!own.shown.contains("secret"), "{}", own.shown);
        let off = OrderSolana::new(&["https://solana.example/?api-key=secret"], &[]);
        assert!(!off.has_fallback());
    }

    #[test]
    fn a_file_names_the_services_and_a_wrong_one_is_told_without_its_key() {
        assert_eq!(addresses("https://a.example/key\n\n https://b.example \n").unwrap(), ["https://a.example/key", "https://b.example"]);
        for wrong in ["", "\n", "a.example/secret", "http://a.example/secret", "https://me:secret@a.example", "https://a.example/secret more"] {
            let error = format!("{:#}", addresses(wrong).unwrap_err());
            assert!(!error.contains("secret"), "{error}");
        }
    }

    #[test]
    fn a_busy_or_unreachable_service_failed_but_a_refused_transaction_did_not() {
        assert!(service_failed(&anyhow!("https://x is busy (429); asking the other services")));
        assert!(service_failed(&anyhow::Error::new(std::io::Error::other("timed out")).context("cannot reach https://x")));
        assert!(!service_failed(&anyhow!("https://x: Transaction simulation failed: Error processing Instruction 0")));
        assert!(refused_unsent(&anyhow!("https://x: Transaction simulation failed: Error processing Instruction 0").context("Solana didn't take the part")));
        assert!(!refused_unsent(&anyhow!("https://x: Transaction simulation failed: This transaction has already been processed")));
        assert!(!refused_unsent(&anyhow::Error::new(std::io::Error::other("timed out")).context("cannot reach https://x")));
    }
}
