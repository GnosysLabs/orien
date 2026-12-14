//! The offers: the plan, the derived keys, the journal and the lock, and
//! a swap stepped again and again. Nothing here touches a network.
use super::*;
use anyhow::{anyhow, bail};
use orien_net::keys::Wallet;
use orien_swap::solana::Account;
use orien_swap::swap::{LockRef, LockState, Waiting};
use std::sync::Mutex;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orien-offers-test-{}-{name}-{}", std::process::id(), now()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

const ORN_UNIT: u64 = 1_000_000_000;

fn ask(id: i64, orn: u64, lamports: u64, mine: bool) -> Ask {
    Ask { id, orn, lamports, mine }
}

// ---- The plan ------------------------------------------------------------------

#[test]
fn a_plan_takes_the_cheapest_first_and_never_your_own() {
    // Prices per ORN: 0.02, 0.01 (cheapest, but mine), 0.03, 0.015.
    let offers = [
        ask(1, 100 * ORN_UNIT, 2_000_000_000, false),
        ask(2, 100 * ORN_UNIT, 1_000_000_000, true),
        ask(3, 100 * ORN_UNIT, 3_000_000_000, false),
        ask(4, 100 * ORN_UNIT, 1_500_000_000, false),
    ];
    let plan = plan(&offers, By::Orn, 150 * ORN_UNIT, None);
    assert_eq!(plan.parts, vec![(4, 100 * ORN_UNIT), (1, 50 * ORN_UNIT)]);
    assert_eq!((plan.orn, plan.lamports, plan.capped), (150 * ORN_UNIT, 1_500_000_000 + 1_000_000_000, false));
    assert_eq!(plan_buy(&offers, By::Orn, 150 * ORN_UNIT, None), plan.parts);
}

#[test]
fn a_plan_by_sol_spends_what_it_is_given() {
    let offers = [ask(1, 100 * ORN_UNIT, 2_000_000_000, false), ask(4, 100 * ORN_UNIT, 1_500_000_000, false)];
    // 2 SOL: all of offer 4 (1.5), then 0.5 SOL of offer 1 = 25 ORN.
    let plan = plan(&offers, By::Sol, 2_000_000_000, None);
    assert_eq!(plan.parts, vec![(4, 100 * ORN_UNIT), (1, 25 * ORN_UNIT)]);
    assert_eq!(plan.lamports, 2_000_000_000);
    assert!(!plan.capped);
}

#[test]
fn a_plan_honours_the_limit_the_smallest_part_and_five_offers() {
    let offers: Vec<Ask> = (1..=8).map(|i| ask(i, 10 * ORN_UNIT, 100_000_000 * i as u64, false)).collect();
    // At most five offers, and more was asked for.
    let all = plan(&offers, By::Orn, 80 * ORN_UNIT, None);
    assert_eq!(all.parts.len(), MAX_PARTS);
    assert_eq!(all.parts.iter().map(|p| p.0).collect::<Vec<_>>(), vec![1, 2, 3, 4, 5]);
    assert!(all.capped);
    // A price limit of 0.03 SOL per ORN: offer 1 (0.01) and 2 (0.02) and 3 (0.03).
    let limited = plan(&offers, By::Orn, 80 * ORN_UNIT, Some(30_000_000));
    assert_eq!(limited.parts.iter().map(|p| p.0).collect::<Vec<_>>(), vec![1, 2, 3]);
    assert!(limited.capped);
    // Under 0.01 SOL of an offer is no part; nothing is planned.
    assert!(plan(&offers, By::Orn, ORN_UNIT / 20, None).parts.is_empty());
    // Every part is worth at least the smallest swap, and leaves as much (or is the whole).
    for amount in [3 * ORN_UNIT, 7 * ORN_UNIT + 5, 25 * ORN_UNIT] {
        for (id, part) in plan_buy(&offers, By::Orn, amount, None) {
            let o = offers.iter().find(|o| o.id == id).unwrap();
            let paid = paid_for(o.lamports, o.orn, part);
            assert!(part == o.orn || (paid >= MIN_LAMPORTS && o.lamports - paid >= MIN_LAMPORTS), "{id} {part}");
        }
    }
}

#[test]
fn an_offer_is_taken_whole_when_its_rest_would_be_too_small() {
    // 1 ORN = 0.02 SOL. Asked for the whole 5.4 ORN, or more: all of it.
    let offers = [ask(1, 54 * ORN_UNIT / 10, 108_000_000, false)];
    assert_eq!(plan_buy(&offers, By::Orn, 60 * ORN_UNIT / 10, None), vec![(1, 54 * ORN_UNIT / 10)]);
    // 5.2 ORN would leave under 0.01 SOL: only so much is taken that enough stays.
    assert_eq!(plan_buy(&offers, By::Orn, 52 * ORN_UNIT / 10, None), vec![(1, 49 * ORN_UNIT / 10)]);
    // Asked for less than the whole and the whole is more than asked: shrunk to leave the minimum.
    let shrunk = plan_buy(&offers, By::Sol, 100_000_000, None);
    assert_eq!(shrunk.len(), 1);
    let part = shrunk[0].1;
    assert!(108_000_000 - paid_for(108_000_000, 54 * ORN_UNIT / 10, part) >= MIN_LAMPORTS);
    assert_eq!(min_part(54 * ORN_UNIT / 10, 108_000_000), 5 * ORN_UNIT / 10);
}

// ---- Derived keys ------------------------------------------------------------------

fn wallet(dir: &Path) -> Wallet {
    Wallet::create(&dir.join("test.wallet")).unwrap()
}

#[test]
fn an_offers_keys_come_from_the_phrase_and_never_repeat() {
    let dir = folder("keys");
    let w = wallet(&dir);
    let (a, b) = (offer_keys(w.order_key(OFFER_BASE)), offer_keys(w.order_key(OFFER_BASE + 1)));
    let again = offer_keys(w.order_key(OFFER_BASE));
    assert_eq!((a.secret, a.one_time, a.lock), (again.secret, again.one_time, again.lock), "stable");
    assert_ne!(a.secret, b.secret);
    assert_ne!(a.one_time, b.one_time);
    assert_ne!(a.lock, b.lock);
    assert_ne!(a.secret, a.one_time);
    assert_ne!(a.one_time, a.lock);
    // Not the buy orders' keys either.
    assert_ne!(a.one_time, w.order_key(OFFER_BASE));
    assert_ne!(a.one_time, w.order_key(0));
    // Another wallet, other keys.
    let other = Wallet::create(&dir.join("other.wallet")).unwrap();
    assert_ne!(offer_keys(other.order_key(OFFER_BASE)).secret, a.secret);
}

#[test]
fn a_sale_gets_the_derived_secret_and_a_purchase_the_derived_addresses() {
    let dir = folder("made");
    let w = wallet(&dir);
    let keys = offer_keys(w.order_key(OFFER_BASE + 3));
    let orien = Fake::new(true);
    let kept = make_sale(&orien, "mainnet", &Hash32([9; 32]).to_string(), 5, 2 * MIN_LAMPORTS, &solana::text(&[4; 32]), &[1; 32], keys.secret).unwrap();
    assert_eq!(kept.swap.secret, Some(keys.secret));
    assert_eq!(kept.swap.hash, orien_ledger::types::lock_hash(&keys.secret));
    let again = make_sale(&orien, "mainnet", &Hash32([9; 32]).to_string(), 5, 2 * MIN_LAMPORTS, &solana::text(&[4; 32]), &[1; 32], keys.secret).unwrap();
    assert_eq!(kept.id, again.id, "the same number is the same swap, never a random one");
}

// ---- The journal and the lock ---------------------------------------------------------

#[test]
fn numbers_are_journaled_and_never_come_up_twice_even_from_many_threads() {
    let dir = folder("journal");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let threads: Vec<_> = (0..8)
        .map(|_| {
            let (dir, seen) = (dir.clone(), seen.clone());
            std::thread::spawn(move || {
                for _ in 0..5 {
                    let index = with_lists(&dir, |lists| allocate_sale(&dir, "me", "mainnet", lists, 0, None)).unwrap();
                    seen.lock().unwrap().push(index);
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    let mut all = seen.lock().unwrap().clone();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 40, "every number once");
    assert_eq!(journal(&dir).len(), 40, "and every one journaled");
    // A lost list does not bring a number back: the journal remembers.
    let _ = fs::remove_file(links_file(&dir));
    let _ = fs::remove_file(kept_file(&dir));
    let next = with_lists(&dir, |lists| allocate_sale(&dir, "me", "mainnet", lists, 0, None)).unwrap();
    assert_eq!(next, OFFER_BASE + 40);
    // A seller never starts below its next Orien order number.
    let far = with_lists(&dir, |lists| allocate_sale(&dir, "me", "mainnet", lists, 500, None)).unwrap();
    assert_eq!(far, OFFER_BASE + 500);
}

use std::sync::Arc;

// ---- A swap stepped again and again ----------------------------------------------------

struct Fake {
    me: Hash32,
    signs: bool,
    locks: Mutex<Vec<(u64, Waiting)>>,
}

impl Fake {
    fn new(signs: bool) -> Fake {
        Fake { me: Hash32([5; 32]), signs, locks: Mutex::new(Vec::new()) }
    }
}

impl Orien for Fake {
    fn network(&self) -> String {
        "test".into()
    }
    fn me(&self) -> Hash32 {
        self.me
    }
    fn epoch(&self) -> anyhow::Result<u64> {
        Ok(10)
    }
    fn latest_epoch(&self) -> anyhow::Result<u64> {
        Ok(10)
    }
    fn epoch_seconds(&self) -> u64 {
        3600
    }
    fn next_seq(&self) -> anyhow::Result<u64> {
        Ok(7 + self.locks.lock().unwrap().len() as u64)
    }
    fn proven(&self, lock: &LockRef) -> anyhow::Result<LockState> {
        match self.locks.lock().unwrap().iter().find(|(seq, _)| *seq == lock.seq) {
            Some((_, w)) => Ok(LockState { epoch: 10, waiting: Some(w.clone()), secret: None }),
            None => bail!("the validators have not proven the locked ORN yet"),
        }
    }
    fn lock(&self, seq: u64, to: &Hash32, amount: u64, hash: [u8; 32], until: u64) -> anyhow::Result<LockRef> {
        if !self.signs {
            bail!(APPROVAL);
        }
        self.locks.lock().unwrap().push((seq, Waiting { to: *to, amount, hash, until }));
        Ok(LockRef { from: self.me, seq })
    }
    fn claim(&self, _: &LockRef, _: &Hash32, _: u64, _: [u8; 32]) -> anyhow::Result<()> {
        bail!(APPROVAL)
    }
    fn still_waiting(&self, _: &LockRef) -> anyhow::Result<Option<bool>> {
        Ok(Some(true))
    }
}

/// A Solana with nothing on it but a wallet that can be paid.
struct Empty;

impl Sol for Empty {
    fn lock_program(&self) -> Option<Pubkey> {
        Some([77; 32])
    }
    fn balance(&self, _: &Pubkey) -> anyhow::Result<u64> {
        Ok(0)
    }
    fn account(&self, _: &Pubkey) -> anyhow::Result<Option<Account>> {
        Ok(None)
    }
    fn lock(&self, _: &Pubkey) -> anyhow::Result<Option<orien_swap::solana::Lock>> {
        Ok(None)
    }
    fn time(&self) -> anyhow::Result<i64> {
        Ok(1_800_000_000)
    }
    fn rent(&self, len: u64) -> anyhow::Result<u64> {
        Ok((len + 128) * 6_960)
    }
    fn blockhash(&self) -> anyhow::Result<[u8; 32]> {
        Ok([1; 32])
    }
    fn send(&self, _: &[u8]) -> anyhow::Result<String> {
        Err(anyhow!("nothing is sent here"))
    }
    fn landed(&self, _: &str) -> anyhow::Result<Option<orien_swap::solana::Landed>> {
        Ok(None)
    }
    fn secret(&self, _: &Pubkey, _: &[u8; 32]) -> anyhow::Result<Option<[u8; 32]>> {
        Ok(None)
    }
}

#[test]
fn stepping_a_sale_again_never_locks_twice_and_never_signs_without_approval() {
    let dir = folder("restep");
    let w = wallet(&dir);
    let keys = offer_keys(w.order_key(OFFER_BASE));
    let buyer = Hash32([9; 32]);
    let blind = Fake::new(false);
    let mut kept = make_sale(&blind, "mainnet", &buyer.to_string(), 5, 2 * MIN_LAMPORTS, &solana::text(&[4; 32]), &[1; 32], keys.secret).unwrap();
    let before = serde_json::to_string(&kept.swap).unwrap();
    // Without the person's approval: it waits, again and again, unchanged.
    for _ in 0..3 {
        advance(&blind, &Empty, &mut kept);
        assert_eq!(kept.problem.as_deref(), Some(APPROVAL));
        assert_eq!(serde_json::to_string(&kept.swap).unwrap(), before);
        assert!(blind.locks.lock().unwrap().is_empty());
    }
    assert!(view(&kept).needs_approval);
    // Approved: the ORN are locked, once, however often it is stepped after.
    let signs = Fake::new(true);
    for _ in 0..4 {
        advance(&signs, &Empty, &mut kept);
    }
    assert_eq!(kept.problem, None);
    assert_eq!(kept.swap.stage, SolStage::WaitingForReply);
    assert_eq!(signs.locks.lock().unwrap().len(), 1, "one lock");
    assert_eq!(signs.locks.lock().unwrap()[0].1.hash, orien_ledger::types::lock_hash(&keys.secret));
    assert!(kept.offer.is_some(), "the offer code is made");
    // A copy saved and read back, as after a crash, steps on the same.
    let mut again: Kept = serde_json::from_str(&serde_json::to_string(&kept).unwrap()).unwrap();
    advance(&signs, &Empty, &mut again);
    assert_eq!(signs.locks.lock().unwrap().len(), 1);
    assert_eq!(view(&again).stage, "reply");
}

#[test]
fn an_offer_id_reads_back() {
    assert_eq!(offer_of(&offer_id(42)), Some(42));
    assert_eq!(offer_of("abcd"), None);
}
