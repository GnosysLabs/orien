//! The offers: the plan, the derived keys, the journal and the lock, and
//! a swap stepped again and again. Nothing here touches a network.
use super::*;
use anyhow::{anyhow, bail};
use orien_net::keys::Wallet;
use orien_swap::solana::Account;
use orien_swap::swap::{LockRef, LockState, Waiting};
use std::sync::Mutex;

pub(super) fn folder(name: &str) -> PathBuf {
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
fn an_offer_fits_its_own_price_shown_to_nine_decimals() {
    // 300 ORN for 0.03131524 SOL: 104384.13 lamports an ORN, shown as 0.000104384 SOL.
    let offers = [Ask { id: 216, orn: 300 * ORN_UNIT, lamports: 31_315_240, mine: false }];
    let shown = 104_384;
    assert!(plan(&offers, By::Orn, 300 * ORN_UNIT, Some(shown)).parts.is_empty(), "rounded down, it is above its own price");
    assert_eq!(plan(&offers, By::Orn, 300 * ORN_UNIT, Some(shown + 1)).parts, [(216, 300 * ORN_UNIT)], "the ticket asks one lamport more");
}

#[test]
fn a_plan_honours_the_limit_the_smallest_part_and_five_offers() {
    let offers: Vec<Ask> = (1..=8).map(|i| ask(i, 10 * ORN_UNIT, 100_000_000 * i as u64, false)).collect();
    // At most five offers, and more was asked for.
    let all = plan(&offers, By::Orn, 80 * ORN_UNIT, None);
    assert_eq!(all.parts.len(), MAX_PARTS);
    assert_eq!(all.parts.iter().map(|p| p.0).collect::<Vec<_>>(), vec![1, 2, 3, 4, 5]);
    assert!(all.capped);
    assert_eq!(all.why, Some("parts"), "says it's the five-offer limit");
    // A price limit of 0.03 SOL per ORN: offer 1 (0.01) and 2 (0.02) and 3 (0.03).
    let limited = plan(&offers, By::Orn, 80 * ORN_UNIT, Some(30_000_000));
    assert_eq!(limited.parts.iter().map(|p| p.0).collect::<Vec<_>>(), vec![1, 2, 3]);
    assert!(limited.capped);
    assert_eq!(limited.why, Some("limit"), "says the rest is above the limit");
    // The book runs out.
    let thin = plan(&offers[..2], By::Orn, 80 * ORN_UNIT, None);
    assert_eq!(thin.why, Some("book"));
    // The rest is under the smallest part one offer sells: 12 ORN of a cheap
    // offer, then less than 0.01 SOL left for the next.
    let two = [ask(1, 12 * ORN_UNIT, 10_522_000, false), ask(2, 472 * ORN_UNIT, 940_000_000, false)];
    let small = plan(&two, By::Sol, 19_300_000, None);
    assert_eq!(small.parts, vec![(1, 12 * ORN_UNIT)]);
    assert_eq!(small.why, Some("small"));
    assert_eq!(plan(&two, By::Sol, 10_522_000, None).why, None, "nothing said when all is bought");
    // 12 ORN whole and most of a 472.85 ORN offer: the rest would leave it
    // under 0.01 SOL, so it is "small" too, never "no more offers".
    let big = [ask(1, 12 * ORN_UNIT, 10_522_000, false), ask(2, 47_285 * ORN_UNIT / 100, 940_000_000, false)];
    for (by, amount) in [(By::Sol, 10_522_000 + 935_000_000), (By::Orn, 484 * ORN_UNIT)] {
        let most = plan(&big, by, amount, None);
        assert_eq!(most.parts.len(), 2, "{by:?}");
        assert!(most.parts[1].1 < 47_285 * ORN_UNIT / 100);
        assert_eq!(most.why, Some("small"), "{by:?}");
    }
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

pub(super) fn wallet(dir: &Path) -> Wallet {
    Wallet::create(&dir.join("test.wallet")).unwrap()
}

#[test]
fn an_offers_keys_come_from_the_phrase_and_never_repeat() {
    let dir = folder("keys");
    let w = wallet(&dir);
    let (a, b) = (offer_keys(w.order_key(OFFER_BASE)), offer_keys(w.order_key(OFFER_BASE + 1)));
    let again = offer_keys(w.order_key(OFFER_BASE));
    assert_eq!((a.one_time, a.lock), (again.one_time, again.lock), "stable");
    assert_ne!(a.one_time, b.one_time);
    assert_ne!(a.lock, b.lock);
    assert_ne!(a.one_time, a.lock);
    // Not the buy orders' keys either.
    assert_ne!(a.one_time, w.order_key(OFFER_BASE));
    assert_ne!(a.one_time, w.order_key(0));
    // Another wallet, other keys.
    let other = Wallet::create(&dir.join("other.wallet")).unwrap();
    assert_ne!(offer_keys(other.order_key(OFFER_BASE)).one_time, a.one_time);
}

#[test]
fn a_sale_gets_the_derived_secret_and_a_purchase_the_derived_addresses() {
    let dir = folder("made");
    let w = wallet(&dir);
    let secret = sale_secret(w.order_key(OFFER_BASE + 3), &[7; 32]);
    let orien = Fake::new(true);
    let kept = make_sale(&orien, "mainnet", &Hash32([9; 32]).to_string(), 5, 2 * MIN_LAMPORTS, &solana::text(&[4; 32]), &[1; 32], secret).unwrap();
    assert_eq!(kept.swap.secret, Some(secret));
    assert_eq!(kept.swap.hash, orien_ledger::types::lock_hash(&secret));
    let again = make_sale(&orien, "mainnet", &Hash32([9; 32]).to_string(), 5, 2 * MIN_LAMPORTS, &solana::text(&[4; 32]), &[1; 32], secret).unwrap();
    assert_eq!(kept.id, again.id, "the same number and salt are the same swap, never a random one");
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
                    let index = with_lists(&dir, |lists| allocate_sale(&dir, "me", "mainnet", lists, 0, None)).unwrap().0;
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
    let (next, salt) = with_lists(&dir, |lists| allocate_sale(&dir, "me", "mainnet", lists, 0, None)).unwrap();
    assert_eq!(next, OFFER_BASE + 40);
    // Each sale's salt is journaled before use, and new every time: one
    // number used twice still never makes the same secret.
    assert_eq!(journal(&dir).last().unwrap().salt.as_deref(), Some(hex::encode(salt).as_str()));
    let (_, again) = with_lists(&dir, |lists| allocate_sale(&dir, "me", "mainnet", lists, 0, None)).unwrap();
    assert_ne!(sale_secret([3; 32], &salt), sale_secret([3; 32], &again));
    // A seller never starts below its next Orien order number.
    let far = with_lists(&dir, |lists| allocate_sale(&dir, "me", "mainnet", lists, 500, None)).unwrap().0;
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
        // As Orien does: one order number signs one thing.
        if self.locks.lock().unwrap().iter().any(|(s, _)| *s == seq) {
            bail!("order number {seq} is already used");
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

/// The old steps alone: nothing here is locked for sale on the network.
impl Sells for Fake {}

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
    let secret = sale_secret(w.order_key(OFFER_BASE), &[7; 32]);
    let buyer = Hash32([9; 32]);
    let blind = Fake::new(false);
    let mut kept = make_sale(&blind, "mainnet", &buyer.to_string(), 5, 2 * MIN_LAMPORTS, &solana::text(&[4; 32]), &[1; 32], secret).unwrap();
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
    assert_eq!(signs.locks.lock().unwrap()[0].1.hash, orien_ledger::types::lock_hash(&secret));
    assert!(kept.offer.is_some(), "the offer code is made");
    // A copy saved and read back, as after a crash, steps on the same.
    let mut again: Kept = serde_json::from_str(&serde_json::to_string(&kept).unwrap()).unwrap();
    advance(&signs, &Empty, &mut again);
    assert_eq!(signs.locks.lock().unwrap().len(), 1);
    assert_eq!(view(&again).stage, "reply");
}

#[test]
fn a_paid_seller_opens_the_wallet_to_deliver_the_buyers_orn_a_few_minutes_on() {
    let dir = folder("deliver");
    let w = wallet(&dir);
    let secret = sale_secret(w.order_key(OFFER_BASE), &[7; 32]);
    let mut kept = make_sale(&Fake::new(false), "mainnet", &Hash32([9; 32]).to_string(), 5, 2 * MIN_LAMPORTS, &solana::text(&[4; 32]), &[1; 32], secret).unwrap();
    assert!(needs_signing(&kept), "locking signs");
    kept.swap.stage = SolStage::WaitingForSecret;
    assert!(!needs_signing(&kept), "waiting only reads");
    // Paid just now: delivered a few minutes on, not yet.
    kept.swap.stage = SolStage::Done;
    kept.swap.paid_at = Some(crate::exchange::now() as i64);
    assert!(!needs_signing(&kept));
    kept.swap.paid_at = Some(crate::exchange::now() as i64 - orien_swap::sol::DELIVER_AFTER_SECONDS - 1);
    assert!(needs_signing(&kept), "delivering the ORN signs");
    assert!(!needs_signing(&kept), "at most once a minute");
    kept.swap.orn_delivered = true;
    assert!(!needs_signing(&kept), "once");
}

#[test]
fn an_offer_id_reads_back() {
    assert_eq!(offer_of(&offer_id(42)), Some(42));
    assert_eq!(offer_of("abcd"), None);
}

// ---- Finding SOL left behind by takes -------------------------------------------------

use crate::exchange::tests::{Chain, b58};

/// A Market that only knows the swap board: `mine` is what `swaps/mine` says.
struct Board {
    mine: Mutex<Value>,
}

impl Market for Board {
    fn register_book_order(&self, _: &str, _: &[String]) -> Result<i64> {
        Err("no".into())
    }
    fn my_book_orders(&self) -> Result<Value> {
        Err("no".into())
    }
    fn reserve_book_part(&self, _: i64, _: &str, _: &str, _: u64) -> Result<Value> {
        Err("no".into())
    }
    fn report_book_fill(&self, _: i64, _: &str, _: u64) -> Result<Value> {
        Err("no".into())
    }
    fn board_get(&self, path: &str) -> Result<Value> {
        match path {
            "swaps/mine" => Ok(json!({ "swaps": self.mine.lock().unwrap().clone() })),
            _ => Err("no".into()),
        }
    }
    fn board_post(&self, path: &str, _: Value) -> Result<Value> {
        Ok(if path.ends_with("/run") { json!({ "run": true }) } else { json!({}) })
    }
}

fn one_time_of(w: &Wallet, index: u32) -> [u8; 32] {
    Keypair::from_secret(&offer_keys(w.order_key(index)).one_time).pubkey()
}

fn used(owner: &str, index: u32, refund: &[u8; 32], created: u64) -> Used {
    Used { owner: owner.into(), cluster: "mainnet".into(), index, kind: "buy".into(), offer: Some(9), address: None, refund: Some(b58(refund)), salt: None, created }
}

/// exchange-offers.json is gone but the journal is not: SOL at a take's
/// one-time address (journaled or in the next few numbers) goes back, once.
#[test]
fn find_my_funds_returns_sol_left_at_a_taken_offers_address() {
    let dir = folder("find-take");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (chain, board) = (Chain::new(), Board { mine: Mutex::new(json!([])) });
    let (refund, other) = ([4u8; 32], [6u8; 32]);
    chain.pay(&refund, 1);
    chain.pay(&other, 1);
    // Journaled takes: one to `refund`, a newer one to `other` that left nothing.
    write_used(&dir, &used(&owner, OFFER_BASE + 3, &refund, 100)).unwrap();
    write_used(&dir, &used(&owner, OFFER_BASE + 4, &other, 200)).unwrap();
    chain.pay(&one_time_of(&w, OFFER_BASE + 3), 200_000_000);
    // A take whose journal line never landed: just past the journal, so the newest refund address.
    chain.pay(&one_time_of(&w, OFFER_BASE + 10), 100_000_000);
    // Far past anything this wallet used: not looked at.
    chain.pay(&one_time_of(&w, OFFER_BASE + 60), 100_000_000);
    let keys = |i| w.order_key(i);
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    let found = crate::exchange::find_funds(&env, &owner, &keys, 10, None, None).unwrap();
    assert_eq!(found.returned_sol, show_sol(300_000_000 - 2 * FEE));
    assert_eq!(chain.balance(&refund), 1 + 200_000_000 - FEE);
    assert_eq!(chain.balance(&other), 1 + 100_000_000 - FEE);
    assert_eq!(chain.balance(&one_time_of(&w, OFFER_BASE + 3)), 0);
    assert_eq!(chain.balance(&one_time_of(&w, OFFER_BASE + 60)), 100_000_000);
    // Again: nothing left, nothing sent.
    let before = chain.sent();
    let sol = chain.connect();
    let env = Env { sol: &sol, ..env };
    assert_eq!(crate::exchange::find_funds(&env, &owner, &keys, 10, None, None).unwrap().returned_sol, "0");
    assert_eq!(chain.sent(), before);
}

/// A take still being paid keeps its SOL, and with no journal or list at
/// all the first numbers are still looked at and go to the given address.
#[test]
fn find_my_funds_leaves_a_take_that_is_still_going() {
    let dir = folder("find-take-busy");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (chain, board) = (Chain::new(), Board { mine: Mutex::new(json!([])) });
    let (refund, fallback) = ([4u8; 32], [8u8; 32]);
    chain.pay(&fallback, 1);
    write_used(&dir, &used(&owner, OFFER_BASE + 1, &refund, 100)).unwrap();
    let busy = offer_keys(w.order_key(OFFER_BASE + 1));
    with_lists(&dir, |lists| {
        lists.links.links.push(Link {
            offer: 9,
            selling: false,
            address: b58(&refund),
            owner: owner.clone(),
            cluster: "mainnet".into(),
            wallet: dir.join("test.wallet"),
            swap: None,
            finished: false,
            taken: Some(Taken { index: OFFER_BASE + 1, one_time: hex32(&busy.one_time), lock: hex32(&busy.lock) }),
            orn: 5,
            lamports: 5,
            to_pay: 5,
            created: 100,
            auto: Default::default(),
            pending: false,
            cancelled: None,
            agreed: None,
            unagreed: false,
            listed: false,
            sale: None,
            extra: Default::default(),
        });
        Ok(())
    })
    .unwrap();
    chain.pay(&one_time_of(&w, OFFER_BASE + 1), 50_000_000);
    let keys = |i| w.order_key(i);
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    assert_eq!(crate::exchange::find_funds(&env, &owner, &keys, 10, None, None).unwrap().returned_sol, "0");
    assert_eq!(chain.balance(&one_time_of(&w, OFFER_BASE + 1)), 50_000_000);
    // Same wallet, nothing kept anywhere: an address in the first numbers still goes to the fallback.
    let other_dir = folder("find-take-lost");
    chain.pay(&one_time_of(&w, OFFER_BASE + 5), 70_000_000);
    let sol = chain.connect();
    let env = Env { dir: &other_dir, sol: &sol, cluster: "mainnet", market: &board };
    let found = crate::exchange::find_funds(&env, &owner, &keys, 10, Some(&solana::text(&fallback)), None).unwrap();
    // (Both: with no list kept, the earlier take's address is no longer known to be busy.)
    assert_eq!(found.returned_sol, show_sol(120_000_000 - 2 * FEE));
    assert_eq!(chain.balance(&fallback), 1 + 120_000_000 - 2 * FEE);
}

// ---- Approval given when an offer is posted ---------------------------------------------

fn held_offer(owner: &str, buyer: &Hash32) -> Value {
    json!({
        "offer": { "id": 7, "coin": "sol", "state": "held", "side": "sell", "orn": 5, "lamports": 2 * MIN_LAMPORTS, "created": 100 },
        "selling": true, "wallet": owner, "payout": solana::text(&[4; 32]),
        "taker_wallet": buyer.to_string(), "offer_code": null, "finished": false
    })
}

fn sale_link(owner: &str, dir: &Path) -> Link {
    Link {
        offer: 7,
        selling: true,
        address: solana::text(&[4; 32]),
        owner: owner.into(),
        cluster: "mainnet".into(),
        wallet: dir.join("test.wallet"),
        swap: None,
        finished: false,
        taken: None,
        orn: 5,
        lamports: 2 * MIN_LAMPORTS,
        to_pay: 0,
        created: 100,
        auto: Default::default(),
        pending: false,
        cancelled: None,
        agreed: None,
        unagreed: false,
        listed: false,
        sale: None,
        extra: Default::default(),
    }
}

/// A taken offer with a stored approval locks its ORN in the background
/// stepping, once; without one it stops at "approve", signing nothing.
#[test]
fn a_taken_offer_goes_ahead_only_with_its_stored_approval() {
    let dir = folder("approved");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let wallet_file = dir.join("test.wallet");
    let (chain, buyer) = (Chain::new(), Hash32([9; 32]));
    let board = Board { mine: Mutex::new(json!([held_offer(&owner, &buyer)])) };
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    with_lists(&dir, |lists| {
        lists.links.links.push(sale_link(&owner, &dir));
        Ok(())
    })
    .unwrap();
    let blind = Fake::new(false);
    let signs = Arc::new(Fake::new(true));
    let granting = signs.clone();
    let keys = |i: u32| w.order_key(i);
    let opener = move |_: Option<&str>| -> Option<Granted<'_>> {
        Some(Granted { orien: Box::new(ArcOrien(granting.clone())), order_key: Box::new(keys), fee_secret: [1; 32], own_secret: [2; 32] })
    };
    let stage = |stepped: Stepped| stepped.views.into_iter().find(|v| v.offer == Some(7)).map(|v| (v.stage, v.needs_approval));
    // No approval stored: it waits at "approve", again and again.
    for _ in 0..3 {
        let stepped = step(&env, &blind, &owner, &wallet_file, None, Some(&opener)).unwrap();
        assert_eq!(stage(stepped), Some(("approve", true)));
    }
    assert!(signs.locks.lock().unwrap().is_empty());
    assert!(load_kept(&dir).is_empty());
    // Approved when posted: the next background step locks the ORN, once.
    approval::approve(&dir, 7, 5, &wallet_file, None).unwrap();
    for _ in 0..4 {
        step(&env, &blind, &owner, &wallet_file, None, Some(&opener)).unwrap();
    }
    assert_eq!(signs.locks.lock().unwrap().len(), 1, "one lock, with no finish call");
    let kept = load_kept(&dir);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].swap.stage, SolStage::WaitingForReply);
    // A different offer's approval, or another amount, covers nothing here.
    assert!(approval::approved(&dir, 8, 5, &wallet_file).is_none());
    assert!(approval::approved(&dir, 7, 6, &wallet_file).is_none());
    approval::forget(&dir, 7, None);
}

/// An `Orien` that is a shared `Fake`, so the test can see what was signed.
struct ArcOrien(Arc<Fake>);

impl Orien for ArcOrien {
    fn network(&self) -> String {
        self.0.network()
    }
    fn me(&self) -> Hash32 {
        self.0.me()
    }
    fn epoch(&self) -> anyhow::Result<u64> {
        self.0.epoch()
    }
    fn latest_epoch(&self) -> anyhow::Result<u64> {
        self.0.latest_epoch()
    }
    fn epoch_seconds(&self) -> u64 {
        self.0.epoch_seconds()
    }
    fn next_seq(&self) -> anyhow::Result<u64> {
        self.0.next_seq()
    }
    fn proven(&self, lock: &LockRef) -> anyhow::Result<LockState> {
        self.0.proven(lock)
    }
    fn lock(&self, seq: u64, to: &Hash32, amount: u64, hash: [u8; 32], until: u64) -> anyhow::Result<LockRef> {
        self.0.lock(seq, to, amount, hash, until)
    }
    fn claim(&self, lock: &LockRef, to: &Hash32, amount: u64, secret: [u8; 32]) -> anyhow::Result<()> {
        self.0.claim(lock, to, amount, secret)
    }
    fn still_waiting(&self, lock: &LockRef) -> anyhow::Result<Option<bool>> {
        self.0.still_waiting(lock)
    }
}

impl Sells for ArcOrien {}

// ---- A buyer's take can be cancelled until a swap is kept -----------------------------

fn take_link(dir: &Path, w: &Wallet, owner: &str, refund: &[u8; 32], swap: Option<String>) -> Link {
    let keys = offer_keys(w.order_key(OFFER_BASE + 1));
    Link {
        offer: 9,
        selling: false,
        address: b58(refund),
        owner: owner.into(),
        cluster: "mainnet".into(),
        wallet: dir.join("test.wallet"),
        swap,
        finished: false,
        taken: Some(Taken { index: OFFER_BASE + 1, one_time: hex32(&keys.one_time), lock: hex32(&keys.lock) }),
        orn: 5,
        lamports: 5,
        to_pay: 5,
        created: 100,
        auto: Default::default(),
        pending: false,
        cancelled: None,
        agreed: None,
        unagreed: false,
        listed: false,
        sale: None,
        extra: Default::default(),
    }
}

#[test]
fn a_buyers_take_is_cancellable_before_paying_and_returns_any_sol() {
    let dir = folder("take-cancel");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (chain, board) = (Chain::new(), Board { mine: Mutex::new(json!([])) });
    let refund = [4u8; 32];
    with_lists(&dir, |lists| {
        lists.links.links.push(take_link(&dir, &w, &owner, &refund, None));
        Ok(())
    })
    .unwrap();
    chain.pay(&one_time_of(&w, OFFER_BASE + 1), 50_000_000);
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    let shown = |dir: &Path| {
        with_lists(dir, |lists| Ok(views("mainnet", &owner, Path::new(""), lists, &json!([{ "offer": { "id": 9, "coin": "sol", "state": "held", "orn": 5, "lamports": 5, "created": 100 } }]), &[])))
            .unwrap()
    };
    let before = shown(&dir);
    assert!(before.iter().any(|v| v.role == "buy" && v.can_cancel));
    cancel_offer(&env, &owner, &dir.join("test.wallet"), 9).unwrap();
    assert_eq!(chain.balance(&refund), 50_000_000 - FEE);
    // It ends on a clear word at once, never "Cancelling…" with nothing behind it.
    let after = shown(&dir);
    assert_eq!(after.len(), 1);
    assert_eq!((after[0].stage, after[0].finished, after[0].can_cancel), ("cancelled", true, false));
    assert_eq!(after[0].stage_text.as_deref(), Some("Cancelled. Your SOL was sent back to this wallet."));
    // Again: nothing more to do.
    assert!(cancel_offer(&env, &owner, &dir.join("test.wallet"), 9).is_ok());
}

#[test]
fn a_take_that_lapsed_says_so_instead_of_vanishing() {
    let dir = folder("take-lapsed");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let refund = [4u8; 32];
    let mut link = take_link(&dir, &w, &owner, &refund, None);
    link.created = now();
    with_lists(&dir, |lists| {
        lists.links.links.push(link.clone());
        Ok(())
    })
    .unwrap();
    let shown = |dir: &Path| with_lists(dir, |lists| Ok(views("mainnet", &owner, Path::new(""), lists, &json!([]), &[]))).unwrap();
    // The seller's wallet never locked: the Market let the hold lapse and
    // the take ended with no swap. Not just gone from the buyer's list.
    with_lists(&dir, |lists| {
        lists.links.links[0].finished = true;
        Ok(())
    })
    .unwrap();
    let rows = shown(&dir);
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].stage, rows[0].finished, rows[0].can_cancel, rows[0].offer), ("cancelled", true, false, Some(9)));
    assert!(rows[0].stage_text.as_deref().is_some_and(|t| t.contains("lapsed")));
    // One cancelled here keeps its own words, once.
    with_lists(&dir, |lists| {
        lists.links.links[0].cancelled = Some((now(), false));
        Ok(())
    })
    .unwrap();
    let rows = shown(&dir);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].stage_text.as_deref(), Some("Cancelled. No SOL was paid."));
    // A day on, it leaves the list.
    with_lists(&dir, |lists| {
        lists.links.links[0].cancelled = None;
        lists.links.links[0].created = now() - 90_000;
        Ok(())
    })
    .unwrap();
    assert!(shown(&dir).is_empty());
}

#[test]
fn a_part_bought_just_before_its_offer_is_taken_down_keeps_an_approval() {
    let dir = folder("part-at-cancel");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let wallet_file = dir.join("test.wallet");
    let part = |id: i64, parent: i64, state: &str| json!({ "selling": true, "offer": { "id": id, "parent": parent, "coin": "sol", "state": state, "orn": 4, "lamports": 5, "created": 100 } });
    // Offer 9 of 10: part 10 was bought and no step has seen it, 11 is over,
    // and 21 is of another offer.
    let board = Board { mine: Mutex::new(json!([part(10, 9, "held"), part(11, 9, "done"), part(21, 20, "held")])) };
    approval::approve(&dir, 9, 10, &wallet_file, Some("secret")).unwrap();
    let chain = Chain::new();
    let sol = chain.connect();
    cancel_offer(&Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board }, &owner, &wallet_file, 9).unwrap();
    assert_eq!(approval::approved(&dir, 10, 4, &wallet_file), Some(Some("secret".into())));
    for id in [9, 11, 21] {
        assert_eq!(approval::approved(&dir, id, 1, &wallet_file), None, "{id}");
    }
    // One that was never approved approves none of its parts.
    let board = Board { mine: Mutex::new(json!([part(31, 30, "held")])) };
    cancel_offer(&Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board }, &owner, &wallet_file, 30).unwrap();
    assert_eq!(approval::approved(&dir, 31, 4, &wallet_file), None);
}

#[test]
fn a_buyers_take_with_a_kept_swap_is_not_cancellable() {
    let dir = folder("take-kept");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (chain, board) = (Chain::new(), Board { mine: Mutex::new(json!([])) });
    let refund = [4u8; 32];
    with_lists(&dir, |lists| {
        lists.links.links.push(take_link(&dir, &w, &owner, &refund, Some("gone".into())));
        Ok(())
    })
    .unwrap();
    chain.pay(&one_time_of(&w, OFFER_BASE + 1), 50_000_000);
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    // No buyer's row offers Cancel for a link that has a swap; SOL stays put.
    let rows = with_lists(&dir, |lists| Ok(views("mainnet", &owner, Path::new(""), lists, &json!([]), &[]))).unwrap();
    assert!(rows.iter().all(|v| !v.can_cancel));
    let _ = cancel_offer(&env, &owner, &dir.join("test.wallet"), 9);
    assert_eq!(chain.balance(&refund), 0);
    assert_eq!(chain.balance(&one_time_of(&w, OFFER_BASE + 1)), 50_000_000);
}

#[test]
fn a_take_paid_from_the_wallet_or_already_locked_by_the_seller_is_not_cancellable() {
    let dir = folder("take-paid");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (chain, board) = (Chain::new(), Board { mine: Mutex::new(json!([])) });
    let refund = [4u8; 32];
    let mut link = take_link(&dir, &w, &owner, &refund, None);
    link.auto.paid = Some(("sig".into(), 1));
    with_lists(&dir, |lists| {
        lists.links.links.push(link);
        Ok(())
    })
    .unwrap();
    chain.pay(&one_time_of(&w, OFFER_BASE + 1), 50_000_000);
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    let rows = |state: &str| {
        with_lists(&dir, |lists| Ok(views("mainnet", &owner, Path::new(""), lists, &json!([{ "offer": { "id": 9, "coin": "sol", "state": state, "orn": 5, "lamports": 5, "created": 100 } }]), &[])))
            .unwrap()
    };
    assert!(rows("held").iter().all(|v| !v.can_cancel), "paid: no Cancel");
    assert_eq!(cancel_offer(&env, &owner, &dir.join("test.wallet"), 9).unwrap_err(), PAID_TAKE);
    assert_eq!(chain.balance(&refund), 0, "the SOL stays for the swap");
    // Not paid, but the seller is locking: no Cancel either.
    with_lists(&dir, |lists| {
        lists.links.links[0].auto.paid = None;
        Ok(())
    })
    .unwrap();
    assert!(rows("swapping").iter().all(|v| !v.can_cancel));
    assert!(rows("held").iter().any(|v| v.can_cancel));
}

// ---- A taken offer is paid from the wallet's own Solana balance ------------------------

fn own_take(dir: &Path, w: &Wallet, owner: &str) -> (Link, [u8; 32]) {
    let secret = w.solana_devnet_secret();
    let own = Keypair::from_secret(&secret).pubkey();
    let mut link = take_link(dir, w, owner, &own, None);
    link.to_pay = 50_000_000;
    (link, own)
}

#[test]
fn a_take_is_paid_from_the_wallets_own_solana_balance_once() {
    let dir = folder("take-autopay");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (mut link, own) = own_take(&dir, &w, &owner);
    let chain = Chain::new();
    chain.pay(&own, 200_000_000);
    let sol = chain.connect();
    auto_pay(&sol, &w.solana_devnet_secret(), &mut link).unwrap();
    let one_time = one_time_of(&w, OFFER_BASE + 1);
    assert_eq!(chain.balance(&one_time), 50_000_000);
    assert_eq!(chain.balance(&own), 150_000_000 - FEE);
    assert!(link.auto.paid.is_some());
    assert_eq!(link.auto.short_by, 0);
    // Again, and again after a restart: never twice, whether it has landed or not.
    auto_pay(&sol, &w.solana_devnet_secret(), &mut link).unwrap();
    assert_eq!(chain.sent(), 1);
    chain.empty(&one_time);
    auto_pay(&chain.connect(), &w.solana_devnet_secret(), &mut link).unwrap();
    assert_eq!(chain.sent(), 1, "a payment kept with the take that can still land is waited for");
}

#[test]
fn a_wallet_short_of_sol_keeps_the_qr_and_says_how_much_to_add() {
    let dir = folder("take-short");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (mut link, own) = own_take(&dir, &w, &owner);
    let chain = Chain::new();
    chain.pay(&own, 30_000_000);
    let sol = chain.connect();
    auto_pay(&sol, &w.solana_devnet_secret(), &mut link).unwrap();
    assert_eq!(chain.sent(), 0);
    assert!(link.auto.paid.is_none());
    assert_eq!(link.auto.short_by, 50_000_000 + FEE - 30_000_000);
    with_lists(&dir, |lists| {
        lists.links.links.push(link.clone());
        Ok(())
    })
    .unwrap();
    let rows = with_lists(&dir, |lists| Ok(views("mainnet", &owner, Path::new(""), lists, &json!([{ "offer": { "id": 9, "coin": "sol", "state": "held", "orn": 5, "lamports": 5, "created": 100 } }]), &[9]))).unwrap();
    let row = rows.iter().find(|v| v.role == "buy").unwrap();
    assert!(!row.from_wallet && row.short_by.is_some() && row.pay_address.is_some());
}

#[test]
fn a_take_refunding_to_another_wallet_is_not_paid_by_this_one() {
    let dir = folder("take-other");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let mut link = take_link(&dir, &w, &owner, &[4u8; 32], None);
    link.to_pay = 50_000_000;
    let chain = Chain::new();
    chain.pay(&Keypair::from_secret(&w.solana_devnet_secret()).pubkey(), 200_000_000);
    auto_pay(&chain.connect(), &w.solana_devnet_secret(), &mut link).unwrap();
    assert_eq!(chain.sent(), 0);
}

// ---- A stalled take's SOL comes back by itself -------------------------------------------

fn lock_bytes(hash: [u8; 32], seller: [u8; 32], buyer: [u8; 32], deadline: i64) -> Vec<u8> {
    let mut d = vec![1u8];
    d.extend_from_slice(&hash);
    d.extend_from_slice(&seller);
    d.extend_from_slice(&buyer);
    d.extend_from_slice(&deadline.to_le_bytes());
    d.extend_from_slice(&5u64.to_le_bytes());
    d.resize(orien_swap::solana::LOCK_LEN as usize, 0);
    d
}

fn lost_take(dir: &Path, w: &Wallet, owner: &str, refund: &[u8; 32]) -> ([u8; 32], [u8; 32]) {
    let keys = offer_keys(w.order_key(OFFER_BASE + 1));
    with_lists(dir, |lists| {
        lists.links.links.push(take_link(dir, w, owner, refund, Some("lost".into())));
        Ok(())
    })
    .unwrap();
    (Keypair::from_secret(&keys.one_time).pubkey(), Keypair::from_secret(&keys.lock).pubkey())
}

#[test]
fn a_buyers_lock_that_ran_out_is_refunded_by_the_step_once() {
    let dir = folder("lock-refund");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (chain, board) = (Chain::new(), Board { mine: Mutex::new(json!([])) });
    let refund = [4u8; 32];
    let (one_time, lock) = lost_take(&dir, &w, &owner, &refund);
    chain.pay(&one_time, 20_000);
    chain.set_book(&lock, lock_bytes([1; 32], [2; 32], one_time, 1_800_000_000 - 10));
    let sol = chain.connect_with(Some([7; 32]));
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    let blind = Fake::new(false);
    let file = dir.join("test.wallet");
    for _ in 0..3 {
        step(&env, &blind, &owner, &file, None, None).unwrap();
    }
    assert_eq!(chain.sent(), 1, "asked once; the next steps see it land");
    // Nothing is swept to the refund address while the lock still holds the SOL.
    assert_eq!(chain.balance(&refund), 0);
    assert!(with_lists(&dir, |lists| Ok(!lists.links.links[0].finished)).unwrap());
}

#[test]
fn a_lock_still_running_is_left_alone() {
    let dir = folder("lock-running");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (chain, board) = (Chain::new(), Board { mine: Mutex::new(json!([])) });
    let (one_time, lock) = lost_take(&dir, &w, &owner, &[4u8; 32]);
    chain.pay(&one_time, 20_000);
    chain.set_book(&lock, lock_bytes([1; 32], [2; 32], one_time, 1_800_000_000 + 600));
    let sol = chain.connect_with(Some([7; 32]));
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    step(&env, &Fake::new(false), &owner, &dir.join("test.wallet"), None, None).unwrap();
    assert_eq!(chain.sent(), 0);
}

#[test]
fn a_take_the_seller_never_locked_sends_the_pay_address_back_when_the_hold_lapses() {
    let dir = folder("lapsed-take");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (chain, board) = (Chain::new(), Board { mine: Mutex::new(json!([])) });
    let refund = [4u8; 32];
    with_lists(&dir, |lists| {
        lists.links.links.push(take_link(&dir, &w, &owner, &refund, None));
        Ok(())
    })
    .unwrap();
    chain.pay(&one_time_of(&w, OFFER_BASE + 1), 50_000_000);
    let sol = chain.connect_with(Some([7; 32]));
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    step(&env, &Fake::new(false), &owner, &dir.join("test.wallet"), None, None).unwrap();
    assert_eq!(chain.balance(&refund), 50_000_000 - FEE);
    let again = chain.connect_with(Some([7; 32]));
    let env = Env { dir: &dir, sol: &again, cluster: "mainnet", market: &board };
    step(&env, &Fake::new(false), &owner, &dir.join("test.wallet"), None, None).unwrap();
    assert!(with_lists(&dir, |lists| Ok(lists.links.links[0].finished)).unwrap());
}

#[test]
fn find_my_funds_asks_for_a_run_out_lock_back_without_the_list() {
    let dir = folder("lock-find");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (chain, board) = (Chain::new(), Board { mine: Mutex::new(json!([])) });
    let keys = offer_keys(w.order_key(OFFER_BASE + 1));
    let (one_time, lock) = (Keypair::from_secret(&keys.one_time).pubkey(), Keypair::from_secret(&keys.lock).pubkey());
    chain.pay(&one_time, 20_000);
    chain.pay(&lock, 5_000_000);
    chain.set_book(&lock, lock_bytes([1; 32], [2; 32], one_time, 1_800_000_000 - 10));
    let sol = chain.connect_with(Some([7; 32]));
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    let order_key = |i: u32| w.order_key(i);
    let found = find_funds(&env, &owner, &order_key, Some(&[4u8; 32]), None).unwrap();
    assert_eq!(found.signatures.len(), 1);

    // The one-time address can't pay Solana's fee: the wallet's own Solana
    // balance pays it, as in the background steps.
    let dir = folder("lock-find-payer");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let chain = Chain::new();
    let keys = offer_keys(w.order_key(OFFER_BASE + 1));
    let (one_time, lock) = (Keypair::from_secret(&keys.one_time).pubkey(), Keypair::from_secret(&keys.lock).pubkey());
    chain.pay(&lock, 5_000_000);
    chain.set_book(&lock, lock_bytes([1; 32], [2; 32], one_time, 1_800_000_000 - 10));
    let own = [23u8; 32];
    chain.pay(&Keypair::from_secret(&own).pubkey(), 1_000_000);
    let sol = chain.connect_with(Some([7; 32]));
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    let order_key = |i: u32| w.order_key(i);
    let found = find_funds(&env, &owner, &order_key, Some(&[4u8; 32]), None).unwrap();
    assert_eq!((found.signatures.len(), found.failed), (0, 1), "without the wallet's key: not sent");
    let found = find_funds(&env, &owner, &order_key, Some(&[4u8; 32]), Some(own)).unwrap();
    assert_eq!(found.signatures.len(), 1, "fee paid from the wallet's own balance");
}

#[test]
fn a_market_buy_of_the_whole_balance_leaves_room_for_each_offers_fees() {
    // As seen: 0.0259 SOL in the wallet, an offer far bigger than that.
    let asks = [ask(1, 100 * 100_000_000, 200_000_000, false), ask(2, 100 * 100_000_000, 300_000_000, false)];
    let (balance, extras) = (25_877_685, 1_449_815);
    let (plan, fitted) = fit_plan(&asks, By::Sol, balance, None, balance, extras);
    assert!(fitted);
    assert!(!plan.parts.is_empty());
    assert!(plan.lamports + extras * plan.parts.len() as u64 <= balance);
    // Room enough: nothing changes.
    let (same, fitted) = fit_plan(&asks, By::Sol, 10_000_000, None, balance, extras);
    assert!(!fitted);
    assert_eq!(same.lamports, plan_of(&asks, 10_000_000).lamports);
    // Whatever is bought, the balance covers it with its fees.
    for balance in [11_000_000, 21_000_000, 40_000_000, 60_000_000] {
        let (p, _) = fit_plan(&asks, By::Sol, balance, None, balance, extras);
        assert!(p.lamports + extras * p.parts.len() as u64 <= balance, "{balance}");
        // Bought by ORN amount: fitted the same way.
        let (p, _) = fit_plan(&asks, By::Orn, 150 * 100_000_000, None, balance, extras);
        assert!(p.lamports + extras * p.parts.len() as u64 <= balance, "orn {balance}");
    }
}

#[test]
fn sol_owed_to_takes_not_paid_yet_is_not_spent_twice() {
    let dir = folder("owed");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (mut link, _) = own_take(&dir, &w, &owner);
    link.to_pay = 30_000_000;
    with_lists(&dir, |lists| {
        lists.links.links.push(link);
        Ok(())
    })
    .unwrap();
    assert_eq!(owed(&dir, &owner, "mainnet"), 30_000_000);
    // Paid: the SOL left the balance already, so it isn't owed any more.
    with_lists(&dir, |lists| {
        lists.links.links[0].auto.paid = Some(("sig".into(), 1));
        Ok(())
    })
    .unwrap();
    assert_eq!(owed(&dir, &owner, "mainnet"), 0);
}

fn plan_of(asks: &[Ask], lamports: u64) -> Plan {
    plan(asks, By::Sol, lamports, None)
}

#[test]
fn a_take_that_would_leave_less_than_solanas_minimum_sends_everything() {
    let dir = folder("take-rent");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (mut link, own) = own_take(&dir, &w, &owner);
    let chain = Chain::new();
    // Paying exactly would leave 100,000 lamports: under Solana's minimum.
    chain.pay(&own, 50_000_000 + FEE + 100_000);
    auto_pay(&chain.connect(), &w.solana_devnet_secret(), &mut link).unwrap();
    assert_eq!(chain.sent(), 1, "paid, not refused by Solana");
    assert_eq!(chain.balance(&one_time_of(&w, OFFER_BASE + 1)), 50_100_000);
    assert_eq!(chain.balance(&own), 0);
    assert!(link.auto.failed.is_none());
    // With room to spare, only what is needed goes.
    assert_eq!(crate::exchange::send_amount(60_000_000, 50_000_000, 890_880), 50_000_000);
    assert_eq!(crate::exchange::send_amount(50_000_000 + FEE, 50_000_000, 890_880), 50_000_000);
}

/// The buyer's rows for a taken offer, as the board's `state` has it.
fn buyer_rows(dir: &Path, owner: &str, state: &str) -> Vec<View> {
    with_lists(dir, |lists| Ok(views("mainnet", owner, Path::new(""), lists, &json!([{ "offer": { "id": 9, "coin": "sol", "state": state, "orn": 5, "lamports": 5, "created": 100 } }]), &[9])))
        .unwrap()
        .into_iter()
        .filter(|v| v.role == "buy")
        .collect()
}

const BY_HAND: [&str; 5] = ["Send the SOL", "Send exactly", "send it", "from your SOL wallet", "to the address below"];

#[test]
fn a_take_the_wallet_pays_never_asks_the_person_to_send_sol() {
    let dir = folder("take-words");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (link, _) = own_take(&dir, &w, &owner);
    with_lists(&dir, |lists| {
        lists.links.links.push(link);
        Ok(())
    })
    .unwrap();
    for paid in [false, true] {
        with_lists(&dir, |lists| {
            lists.links.links[0].auto.paid = paid.then(|| ("sig".into(), 1));
            Ok(())
        })
        .unwrap();
        for state in ["held", "swapping"] {
            let row = &buyer_rows(&dir, &owner, state)[0];
            let text = row.stage_text.clone().unwrap_or_default();
            assert!(row.from_wallet, "{state}: paid by the wallet");
            assert!(row.pay_address.is_none() && row.pay_link.is_none(), "{state}: no address to pay by hand");
            assert!(BY_HAND.iter().all(|w| !text.contains(w)), "{state}: {text}");
            assert!(text.contains("nothing to do"), "{state}: {text}");
            assert_eq!(text.contains("Your SOL is paid"), paid);
        }
    }
    // Short: says how much to add to this wallet's own address.
    with_lists(&dir, |lists| {
        let l = &mut lists.links.links[0];
        l.auto.paid = None;
        l.auto.short_by = 1_000_000;
        Ok(())
    })
    .unwrap();
    let row = &buyer_rows(&dir, &owner, "held")[0];
    assert!(!row.from_wallet && row.short_by.as_deref() == Some("0.001"));
    assert_eq!(row.pay_address.as_deref(), Some(own_take(&dir, &w, &owner).0.address.as_str()));
    assert!(row.stage_text.as_deref().unwrap_or_default().contains("Add it to this wallet's Solana address"));
    // A failed try says why.
    with_lists(&dir, |lists| {
        let l = &mut lists.links.links[0];
        l.auto.short_by = 0;
        l.auto.failed = Some("Couldn't send the SOL just now (down). Trying again shortly.".into());
        Ok(())
    })
    .unwrap();
    assert!(buyer_rows(&dir, &owner, "held")[0].problem.as_deref().is_some_and(|p| p.starts_with("Couldn't send")));
}

#[test]
fn a_sellers_taken_offer_locks_by_itself_when_approved_at_posting() {
    let dir = folder("sell-held");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let mut link = take_link(&dir, &w, &owner, &[4u8; 32], None);
    link.selling = true;
    link.taken = None;
    with_lists(&dir, |lists| {
        lists.links.links.push(link);
        Ok(())
    })
    .unwrap();
    let row = |approved: &[i64]| {
        with_lists(&dir, |lists| Ok(views("mainnet", &owner, Path::new(""), lists, &json!([{ "offer": { "id": 9, "coin": "sol", "state": "held", "orn": 5, "lamports": 5, "created": 100 } }]), approved)))
            .unwrap()
            .into_iter()
            .find(|v| v.role == "sell")
            .unwrap()
    };
    let approved = row(&[9]);
    assert!(!approved.needs_approval && approved.stage == "locking");
    assert!(!approved.stage_text.unwrap().contains("Finish"));
    let posted_elsewhere = row(&[]);
    assert!(posted_elsewhere.needs_approval && posted_elsewhere.stage == "approve");
}

#[test]
fn a_lock_that_pays_back_to_the_takes_refund_address_is_refunded() {
    // The lock names the take's refund address (the wallet's own) as its
    // buyer, as `buyer_pay` makes it.
    let dir = folder("lock-refund-own");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (chain, board) = (Chain::new(), Board { mine: Mutex::new(json!([])) });
    let refund = [4u8; 32];
    let (one_time, lock) = lost_take(&dir, &w, &owner, &refund);
    chain.pay(&one_time, 20_000);
    chain.set_book(&lock, lock_bytes([1; 32], [2; 32], refund, 1_800_000_000 - 10));
    let sol = chain.connect_with(Some([7; 32]));
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    step(&env, &Fake::new(false), &owner, &dir.join("test.wallet"), None, None).unwrap();
    assert_eq!(chain.sent(), 1, "the refund is asked for");
}

#[test]
fn a_take_is_not_paid_until_the_sellers_orn_are_locked_and_checked() {
    let dir = folder("take-wait-lock");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (link, own) = own_take(&dir, &w, &owner);
    with_lists(&dir, |lists| {
        lists.links.links.push(link);
        Ok(())
    })
    .unwrap();
    let chain = Chain::new();
    chain.pay(&own, 200_000_000);
    let sol = chain.connect();
    for state in ["held", "swapping"] {
        let board = Board { mine: Mutex::new(json!([{ "offer": { "id": 9, "coin": "sol", "state": state, "orn": 5, "lamports": 5, "created": 100 } }])) };
        let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
        let order_key = |i: u32| w.order_key(i);
        let ok = Approved { order_key: &order_key, fee_secret: w.solana_devnet_secret(), own_secret: w.solana_devnet_secret() };
        step(&env, &Fake::new(false), &owner, &dir.join("test.wallet"), Some(&ok), None).unwrap();
        assert_eq!(chain.sent(), 0, "{state}: nothing paid before the seller's lock is checked");
        assert!(buyer_rows(&dir, &owner, state)[0].stage_text.as_deref().unwrap().contains("Then this wallet pays by itself"));
    }
}

#[test]
fn a_cancelled_take_never_becomes_a_swap() {
    let dir = folder("take-cancelled");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let mut link = take_link(&dir, &w, &owner, &[4u8; 32], None);
    link.finished = true;
    with_lists(&dir, |lists| {
        lists.links.links.push(link);
        Ok(())
    })
    .unwrap();
    let chain = Chain::new();
    let sol = chain.connect();
    let board = Board { mine: Mutex::new(json!([{ "offer": { "id": 9, "coin": "sol", "state": "swapping", "orn": 5, "lamports": 5, "created": 100 }, "offer_code": "anything" }])) };
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    step(&env, &Fake::new(false), &owner, &dir.join("test.wallet"), None, None).unwrap();
    assert!(with_lists(&dir, |lists| Ok(lists.kept.is_empty() && lists.links.links[0].swap.is_none())).unwrap());
}


/// A wallet opened to sign, as the app's own: it knows what it signed but
/// Orien hasn't made final yet, and goes on after it. A second copy opened
/// separately doesn't (it reads Orien's last final number).
struct Opened {
    fake: Arc<Fake>,
    last: Mutex<Option<u64>>,
}

impl Orien for Opened {
    fn network(&self) -> String {
        self.fake.network()
    }
    fn me(&self) -> Hash32 {
        self.fake.me()
    }
    fn epoch(&self) -> anyhow::Result<u64> {
        self.fake.epoch()
    }
    fn latest_epoch(&self) -> anyhow::Result<u64> {
        self.fake.latest_epoch()
    }
    fn epoch_seconds(&self) -> u64 {
        self.fake.epoch_seconds()
    }
    fn next_seq(&self) -> anyhow::Result<u64> {
        // Nothing is final yet on Orien: 7, or after what this copy signed.
        Ok(self.last.lock().unwrap().map_or(7, |s| s + 1))
    }
    fn proven(&self, lock: &LockRef) -> anyhow::Result<LockState> {
        self.fake.proven(lock)
    }
    fn lock(&self, seq: u64, to: &Hash32, amount: u64, hash: [u8; 32], until: u64) -> anyhow::Result<LockRef> {
        let done = self.fake.lock(seq, to, amount, hash, until)?;
        *self.last.lock().unwrap() = Some(seq);
        Ok(done)
    }
    fn claim(&self, lock: &LockRef, to: &Hash32, amount: u64, secret: [u8; 32]) -> anyhow::Result<()> {
        self.fake.claim(lock, to, amount, secret)
    }
    fn still_waiting(&self, lock: &LockRef) -> anyhow::Result<Option<bool>> {
        self.fake.still_waiting(lock)
    }
}

impl Sells for Opened {}

/// Two parts of one offer taken at once (one market order): the seller's
/// wallet locks both in the same step, with one order number each.
#[test]
fn two_takes_from_one_seller_at_once_both_lock() {
    let dir = folder("two-takes");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let wallet_file = dir.join("test.wallet");
    let (chain, buyer) = (Chain::new(), Hash32([9; 32]));
    let mut first = held_offer(&owner, &buyer);
    let mut second = held_offer(&owner, &buyer);
    // The second is a part split from the first offer, as the Market makes
    // one: no approval of its own, the offer's covers it.
    first["offer"]["id"] = json!(7);
    second["offer"]["id"] = json!(8);
    second["offer"]["parent"] = json!(7);
    let board = Board { mine: Mutex::new(json!([first, second])) };
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    with_lists(&dir, |lists| {
        lists.links.links.push(sale_link(&owner, &dir));
        Ok(())
    })
    .unwrap();
    // Approved when posted, for the whole offer before it was split.
    approval::approve(&dir, 7, 10, &wallet_file, None).unwrap();
    let signs = Arc::new(Fake::new(true));
    let granting = signs.clone();
    let keys = |i: u32| w.order_key(i);
    // Each opening is a copy of its own, as the app's.
    let opener = move |_: Option<&str>| -> Option<Granted<'_>> {
        Some(Granted { orien: Box::new(Opened { fake: granting.clone(), last: Mutex::new(None) }), order_key: Box::new(keys), fee_secret: [1; 32], own_secret: [2; 32] })
    };
    step(&env, &Fake::new(false), &owner, &wallet_file, None, Some(&opener)).unwrap();
    let seqs: Vec<u64> = signs.locks.lock().unwrap().iter().map(|(s, _)| *s).collect();
    assert_eq!(seqs, vec![7, 8], "both locked in one step, one number each");
    assert_eq!(load_kept(&dir).len(), 2);
    approval::forget(&dir, 7, None);
    approval::forget(&dir, 8, None);
}

/// The app stopped after the board took the offer and before its answer was
/// saved: the take saved just before is found again on the board.
#[test]
fn a_take_cut_off_by_a_crash_is_found_again_on_the_board() {
    let dir = folder("orphan-take");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (mut link, _) = own_take(&dir, &w, &owner);
    link.offer = 40;
    link.pending = true;
    link.agreed = Some(Agreed::shown(5, 2 * MIN_LAMPORTS));
    link.lamports = 0;
    link.to_pay = 0;
    with_lists(&dir, |lists| {
        lists.links.links.push(link);
        Ok(())
    })
    .unwrap();
    // The board took a part of offer 40, as offer 41.
    let board = Board { mine: Mutex::new(json!([{ "selling": false, "offer": { "id": 41, "parent": 40, "coin": "sol", "state": "held", "side": "sell", "orn": 5, "lamports": 2 * MIN_LAMPORTS, "created": 100 } }])) };
    let chain = Chain::new();
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    // The take was approved (before the board heard of it): it's paid with
    // that approval, now for the part.
    approval::approve(&dir, 40, 5, &dir.join("test.wallet"), None).unwrap();
    step(&env, &Fake::new(false), &owner, &dir.join("test.wallet"), None, None).unwrap();
    let links = with_lists(&dir, |lists| Ok(lists.links.links.clone())).unwrap();
    assert_eq!(links.len(), 1);
    assert!(!links[0].pending);
    assert_eq!((links[0].offer, links[0].lamports), (41, 2 * MIN_LAMPORTS));
    assert!(links[0].to_pay >= 2 * MIN_LAMPORTS);
    assert!(approval::approved(&dir, 41, 5, &dir.join("test.wallet")).is_some());
}

#[test]
fn a_take_found_on_the_board_without_its_approval_is_given_back() {
    let dir = folder("orphan-take-unapproved");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (mut link, _) = own_take(&dir, &w, &owner);
    link.offer = 40;
    link.pending = true;
    with_lists(&dir, |lists| {
        lists.links.links.push(link);
        Ok(())
    })
    .unwrap();
    let board = Posts { mine: json!([{ "selling": false, "offer": { "id": 41, "parent": 40, "coin": "sol", "state": "held", "side": "sell", "orn": 5, "lamports": 2 * MIN_LAMPORTS, "created": 100 } }]), posted: Mutex::new(Vec::new()) };
    let chain = Chain::new();
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    step(&env, &Fake::new(false), &owner, &dir.join("test.wallet"), None, None).unwrap();
    assert!(board.posted.lock().unwrap().iter().any(|p| p == "swaps/41/release"), "{:?}", board.posted.lock().unwrap());
    let links = with_lists(&dir, |lists| Ok(lists.links.links.clone())).unwrap();
    assert!(links[0].finished, "not paid, not left holding the seller's ORN");
}

struct Posts {
    mine: Value,
    posted: Mutex<Vec<String>>,
}

impl Market for Posts {
    fn register_book_order(&self, _: &str, _: &[String]) -> Result<i64> {
        Err("no".into())
    }
    fn my_book_orders(&self) -> Result<Value> {
        Err("no".into())
    }
    fn reserve_book_part(&self, _: i64, _: &str, _: &str, _: u64) -> Result<Value> {
        Err("no".into())
    }
    fn report_book_fill(&self, _: i64, _: &str, _: u64) -> Result<Value> {
        Err("no".into())
    }
    fn board_get(&self, path: &str) -> Result<Value> {
        Board { mine: Mutex::new(self.mine.clone()) }.board_get(path)
    }
    fn board_post(&self, path: &str, _: Value) -> Result<Value> {
        self.posted.lock().unwrap().push(path.to_string());
        Ok(json!({}))
    }
}

#[test]
fn a_take_number_used_once_and_emptied_never_comes_up_again() {
    // Journal lost: the first number's one-time address was paid and emptied
    // before. Its keys (and lock secret) are never handed out again.
    let dir = folder("take-reuse");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let chain = Chain::new();
    let sol = chain.connect_with(Some([7; 32]));
    let board = Board { mine: Mutex::new(json!([])) };
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    let order_key = |i: u32| w.order_key(i);
    let first = with_lists(&dir, |lists| allocate_take(&env, &owner, lists, &solana::text(&[4; 32]), 1, &order_key)).unwrap().0;
    let other = folder("take-reuse-restored");
    let used_at = Keypair::from_secret(&offer_keys(w.order_key(first)).one_time).pubkey();
    chain.pay(&used_at, 1_000_000);
    chain.empty(&used_at);
    let sol = chain.connect_with(Some([7; 32]));
    let env = Env { dir: &other, sol: &sol, cluster: "mainnet", market: &board };
    let again = with_lists(&other, |lists| allocate_take(&env, &owner, lists, &solana::text(&[4; 32]), 2, &order_key)).unwrap().0;
    assert_ne!(again, first);
}

#[test]
fn a_take_whose_answer_was_lost_is_never_taken_twice_and_counts_as_owed() {
    let dir = folder("take-waiting");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let (mut link, _) = own_take(&dir, &w, &owner);
    link.offer = 40;
    link.pending = true;
    link.lamports = 0;
    link.to_pay = 7_000_000;
    with_lists(&dir, |lists| {
        lists.links.links.push(link);
        Ok(())
    })
    .unwrap();
    assert!(owed(&dir, &owner, "mainnet") >= 7_000_000, "its SOL isn't spent on another buy meanwhile");
    let chain = Chain::new();
    let sol = chain.connect_with(Some([7; 32]));
    let board = Board { mine: Mutex::new(json!([])) };
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    let order_key = |i: u32| w.order_key(i);
    let refund = solana::text(&Keypair::from_secret(&w.solana_devnet_secret()).pubkey());
    let refused = take_offer(&env, &owner, &dir.join("test.wallet"), 40, Agreed::shown(5, 100), &refund, 7_000_000, &order_key).unwrap_err();
    assert_eq!(refused, TAKE_WAITING);
}

struct TakeAnswers(String);

impl Market for TakeAnswers {
    fn register_book_order(&self, _: &str, _: &[String]) -> Result<i64> {
        Err("no".into())
    }
    fn my_book_orders(&self) -> Result<Value> {
        Err("no".into())
    }
    fn reserve_book_part(&self, _: i64, _: &str, _: &str, _: u64) -> Result<Value> {
        Err("no".into())
    }
    fn report_book_fill(&self, _: i64, _: &str, _: u64) -> Result<Value> {
        Err("no".into())
    }
    fn board_post(&self, _: &str, _: Value) -> Result<Value> {
        Err(self.0.clone())
    }
}

#[test]
fn a_refused_take_is_let_go_at_once_and_an_unanswered_one_waits() {
    for (said, waits) in [
        ("That offer is gone.", false),
        ("Orien Network can't be reached. Check your internet connection.", true),
        ("Orien Network sent an answer this app can't read.", true),
    ] {
        let dir = folder(&format!("take-{}", said.len()));
        let w = wallet(&dir);
        let owner = w.address().to_string();
        let chain = Chain::new();
        let own = Keypair::from_secret(&w.solana_devnet_secret()).pubkey();
        chain.pay(&own, 1_000_000_000);
        let sol = chain.connect_with(Some([7; 32]));
        let board = TakeAnswers(said.into());
        let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
        let order_key = |i: u32| w.order_key(i);
        let error = take_offer(&env, &owner, &dir.join("test.wallet"), 40, Agreed::shown(5, 100), &solana::text(&own), 7_000_000, &order_key).unwrap_err();
        assert_eq!(error, said);
        let pending = with_lists(&dir, |lists| Ok(lists.links.links.iter().filter(|l| l.pending).count())).unwrap();
        assert_eq!(pending == 1, waits, "{said}");
        assert_eq!(owed(&dir, &owner, "mainnet") > 0, waits, "owed only while it may have gone through");
    }
}

#[test]
fn an_open_offer_posted_before_this_app_keeps_its_approval() {
    // Offer 108, posted long ago (1.x or another computer), sits open on the
    // board with no link here. Its approval stays, so a part taken from it
    // starts by itself.
    let dir = folder("old-offer-approval");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let wallet_file = dir.join("test.wallet");
    approval::approve(&dir, 108, 472, &wallet_file, None).unwrap();
    approval::approve(&dir, 999, 5, &wallet_file, None).unwrap();
    approval::as_if_old(&wallet_file);
    let board = Board { mine: Mutex::new(json!([{ "selling": true, "wallet": owner, "payout": solana::text(&[3; 32]), "offer": { "id": 108, "coin": "sol", "state": "open", "side": "sell", "orn": 472, "lamports": 20 * MIN_LAMPORTS, "created": 100 } }])) };
    let chain = Chain::new();
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    step(&env, &Fake::new(false), &owner, &wallet_file, None, None).unwrap();
    assert!(approval::approved(&dir, 108, 28, &wallet_file).is_some(), "still approved while on the board");
    assert!(approval::approved(&dir, 999, 5, &wallet_file).is_none(), "an offer that ended keeps none");
}

#[test]
fn an_old_offer_never_approved_here_asks_once_and_then_runs_alone() {
    let dir = folder("old-offer-unapproved");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let wallet_file = dir.join("test.wallet");
    let mine = json!([{ "selling": true, "wallet": owner, "payout": solana::text(&[3; 32]), "offer": { "id": 108, "coin": "sol", "state": "open", "side": "sell", "orn": 472, "lamports": 20 * MIN_LAMPORTS, "created": 100 } }]);
    let board = Board { mine: Mutex::new(mine) };
    let chain = Chain::new();
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    let seen = step(&env, &Fake::new(false), &owner, &wallet_file, None, None).unwrap();
    let v = seen.views.iter().find(|v| v.offer == Some(108)).unwrap();
    assert!(v.needs_approval, "the seller is asked before anyone takes it");
    approve_open(&env, &owner, &wallet_file, 108, None).unwrap();
    let seen = step(&env, &Fake::new(false), &owner, &wallet_file, None, None).unwrap();
    assert!(!seen.views.iter().find(|v| v.offer == Some(108)).unwrap().needs_approval);
    assert!(approval::approved(&dir, 108, 28, &wallet_file).is_some(), "a part of it starts alone");
}

#[test]
fn an_old_offer_is_off_the_board_until_approved_here() {
    let dir = folder("old-offer-ready");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let wallet_file = dir.join("test.wallet");
    let mine = json!([{ "selling": true, "wallet": owner, "payout": solana::text(&[3; 32]), "offer": { "id": 208, "coin": "sol", "state": "open", "side": "sell", "orn": 472, "lamports": 20 * MIN_LAMPORTS, "created": 100 } }]);
    let board = Posts { mine, posted: Mutex::new(Vec::new()) };
    let chain = Chain::new();
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    step(&env, &Fake::new(false), &owner, &wallet_file, None, None).unwrap();
    step(&env, &Fake::new(false), &owner, &wallet_file, None, None).unwrap();
    let readies = |b: &Posts| b.posted.lock().unwrap().iter().filter(|p| *p == "swaps/208/ready").count();
    assert_eq!(readies(&board), 1, "not takeable while nobody here can lock for it; said once");
    approve_open(&env, &owner, &wallet_file, 208, None).unwrap();
    step(&env, &Fake::new(false), &owner, &wallet_file, None, None).unwrap();
    assert_eq!(readies(&board), 2, "back on the board once approved");
}

#[test]
fn an_offer_posted_here_whose_approval_is_gone_asks_instead_of_saying_on_the_board() {
    let dir = folder("posted-unapproved");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    with_lists(&dir, |lists| {
        lists.links.links.push(sale_link(&owner, &dir));
        Ok(())
    })
    .unwrap();
    let open = json!([{ "selling": true, "wallet": owner, "payout": solana::text(&[4; 32]), "offer": { "id": 7, "coin": "sol", "state": "open", "side": "sell", "orn": 5, "lamports": 2 * MIN_LAMPORTS, "created": 100, "seller_online": false } }]);
    let shown = |approved: &[i64]| with_lists(&dir, |lists| Ok(views("mainnet", &owner, &dir.join("test.wallet"), lists, &open, approved))).unwrap();
    // No approval here (the file lost): the Market hides it, and this
    // wallet says why and asks, rather than "on the board".
    let rows = shown(&[]);
    assert_eq!(rows.len(), 1);
    assert!(rows[0].needs_approval);
    assert!(!rows[0].offline, "hidden for want of approval, not for the wallet being away");
    assert!(rows[0].stage_text.as_deref().is_some_and(|t| t.contains("approve")));
    // Approved: on the board again, nothing asked.
    let rows = shown(&[7]);
    assert!(!rows[0].needs_approval);
    assert!(rows[0].stage_text.as_deref().is_some_and(|t| t.starts_with("On the swap board")));
}

/// A board that records what was said of each offer's readiness, and can
/// be unreachable.
struct Readies {
    mine: Value,
    said: Mutex<Vec<(String, Value)>>,
    down: Mutex<bool>,
}

impl Market for Readies {
    fn register_book_order(&self, _: &str, _: &[String]) -> Result<i64> {
        Err("no".into())
    }
    fn my_book_orders(&self) -> Result<Value> {
        Err("no".into())
    }
    fn reserve_book_part(&self, _: i64, _: &str, _: &str, _: u64) -> Result<Value> {
        Err("no".into())
    }
    fn report_book_fill(&self, _: i64, _: &str, _: u64) -> Result<Value> {
        Err("no".into())
    }
    fn board_get(&self, path: &str) -> Result<Value> {
        Board { mine: Mutex::new(self.mine.clone()) }.board_get(path)
    }
    fn board_post(&self, path: &str, body: Value) -> Result<Value> {
        // Said with the lists let go: a slow Market never holds the steps.
        // (Other tests hold the lock now and then; this step holding it would never let go.)
        let free = (0..300).any(|_| super::super::LIST.try_lock().is_ok() || {
            std::thread::sleep(std::time::Duration::from_millis(10));
            false
        });
        assert!(free, "ready is said outside the list's lock");
        if *self.down.lock().unwrap() {
            return Err(crate::exchange_cmd::UNREACHED.into());
        }
        self.said.lock().unwrap().push((path.to_string(), body));
        Ok(json!({}))
    }
}

#[test]
fn a_ready_that_didnt_get_through_is_said_again_at_the_next_step() {
    let dir = folder("ready-blip");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let wallet_file = dir.join("test.wallet");
    approval::approve(&dir, 308, 472, &wallet_file, None).unwrap();
    let mine = json!([{ "selling": true, "wallet": owner, "payout": solana::text(&[3; 32]), "offer": { "id": 308, "coin": "sol", "state": "open", "side": "sell", "orn": 472, "lamports": 20 * MIN_LAMPORTS, "created": 100 } }]);
    let board = Readies { mine, said: Mutex::new(Vec::new()), down: Mutex::new(true) };
    let chain = Chain::new();
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    step(&env, &Fake::new(false), &owner, &wallet_file, None, None).unwrap();
    *board.down.lock().unwrap() = false;
    step(&env, &Fake::new(false), &owner, &wallet_file, None, None).unwrap();
    let said = board.said.lock().unwrap().clone();
    assert_eq!(said.len(), 1, "said once it could be: {said:?}");
    assert_eq!(said[0].1["ready"], true);
    assert!(said[0].1["device"].as_str().is_some_and(|d| !d.is_empty()), "as this device");
}

#[test]
fn another_wallets_open_offer_is_off_the_board_from_this_device() {
    // The account's other wallet isn't the one open here, so this app
    // doesn't step it: a take of its offer would wait for nobody.
    let dir = folder("ready-other-wallet");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let wallet_file = dir.join("test.wallet");
    let mine = json!([{ "selling": true, "wallet": Hash32([0x77; 32]).to_string(), "payout": solana::text(&[3; 32]), "offer": { "id": 408, "coin": "sol", "state": "open", "side": "sell", "orn": 5, "lamports": 2 * MIN_LAMPORTS, "created": 100 } }]);
    let board = Readies { mine, said: Mutex::new(Vec::new()), down: Mutex::new(false) };
    let chain = Chain::new();
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    step(&env, &Fake::new(false), &owner, &wallet_file, None, None).unwrap();
    let said = board.said.lock().unwrap().clone();
    assert_eq!(said, vec![("swaps/408/ready".to_string(), said[0].1.clone())]);
    assert_eq!(said[0].1["ready"], false);
}

#[test]
fn a_part_taken_is_paid_with_the_approval_given_for_the_offer_it_came_from() {
    // Part 41 taken from offer 40: the approval given before taking (for
    // 40) pays it until the part's own is kept, and isn't trimmed while
    // the part runs.
    let dir = folder("part-parent-approval");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let wallet_file = dir.join("test.wallet");
    let mut link = take_link(&dir, &w, &owner, &[4; 32], None);
    link.offer = 41;
    link.extra.insert("parent".into(), json!(40));
    approval::approve(&dir, 40, 5, &wallet_file, None).unwrap();
    assert_eq!(parent_of(&link), Some(40));
    assert_eq!(take_approval(&dir, &link), Some(None));
    with_lists(&dir, |lists| {
        lists.links.links.push(link);
        Ok(())
    })
    .unwrap();
    approval::as_if_old(&wallet_file);
    // Held for this wallet on the board, the seller not locked yet.
    let board = Board { mine: Mutex::new(json!([{ "selling": false, "offer": { "id": 41, "parent": 40, "coin": "sol", "state": "held", "orn": 5, "lamports": 5, "created": 100 } }])) };
    let chain = Chain::new();
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    step(&env, &Fake::new(false), &owner, &wallet_file, None, None).unwrap();
    let still = with_lists(&dir, |lists| Ok(lists.links.links.iter().any(|l| l.offer == 41 && !l.finished))).unwrap();
    assert!(still, "the part is still running");
    assert!(approval::approved(&dir, 40, 5, &wallet_file).is_some(), "kept while its part runs");
}

#[test]
fn a_take_with_no_approval_kept_asks_for_it_and_finish_keeps_it() {
    let dir = folder("take-unapproved");
    let w = wallet(&dir);
    let owner = w.address().to_string();
    let wallet_file = dir.join("test.wallet");
    let (link, _) = own_take(&dir, &w, &owner);
    with_lists(&dir, |lists| {
        lists.links.links.push(link);
        Ok(())
    })
    .unwrap();
    // No approval kept for it: nothing would pay it, so it asks.
    let rows = with_lists(&dir, |lists| Ok(views("mainnet", &owner, Path::new(""), lists, &json!([{ "offer": { "id": 9, "coin": "sol", "state": "swapping", "orn": 5, "lamports": 5, "created": 100 } }]), &[]))).unwrap();
    let row = rows.iter().find(|v| v.role == "buy" && !v.finished).unwrap();
    assert!(row.needs_approval, "an Approve button, never \"nothing to do\"");
    assert!(row.stage_text.as_deref().unwrap().contains("Approve this buy here"), "{:?}", row.stage_text);
    // Finish keeps its approval, so the steps pay it.
    let board = Board { mine: Mutex::new(json!([])) };
    let chain = Chain::new();
    let sol = chain.connect();
    let env = Env { dir: &dir, sol: &sol, cluster: "mainnet", market: &board };
    approve_open(&env, &owner, &wallet_file, 9, None).unwrap();
    assert!(approval::approved(&dir, 9, 5, &wallet_file).is_some());
}

// ---- Only the price that was agreed is ever paid ------------------------------------------

/// A Market that answers a take of offer 40 as offer 41, with `part` of its
/// own choosing, and lists it in `state` until it is released.
struct Stall {
    part: Mutex<(u64, u64)>,
    state: Mutex<&'static str>,
    code: Mutex<Option<String>>,
    asked: Mutex<Vec<(String, Value)>>,
    /// Whether it hears a release.
    hears: Mutex<bool>,
}

impl Stall {
    fn new(orn: u64, lamports: u64) -> Stall {
        Stall { part: Mutex::new((orn, lamports)), state: Mutex::new("open"), code: Mutex::new(None), asked: Mutex::new(Vec::new()), hears: Mutex::new(true) }
    }
    fn part(&self) -> Value {
        let (orn, lamports) = *self.part.lock().unwrap();
        json!({ "id": 41, "parent": 40, "coin": "sol", "state": *self.state.lock().unwrap(), "side": "sell", "orn": orn, "lamports": lamports, "created": 100 })
    }
    fn asked(&self, what: &str) -> usize {
        self.asked.lock().unwrap().iter().filter(|(path, _)| path == what).count()
    }
}

impl Market for Stall {
    fn register_book_order(&self, _: &str, _: &[String]) -> Result<i64> {
        Err("no".into())
    }
    fn my_book_orders(&self) -> Result<Value> {
        Err("no".into())
    }
    fn reserve_book_part(&self, _: i64, _: &str, _: &str, _: u64) -> Result<Value> {
        Err("no".into())
    }
    fn report_book_fill(&self, _: i64, _: &str, _: u64) -> Result<Value> {
        Err("no".into())
    }
    fn board_get(&self, _: &str) -> Result<Value> {
        if *self.state.lock().unwrap() == "open" {
            return Ok(json!({ "swaps": [] }));
        }
        Ok(json!({ "swaps": [{ "selling": false, "offer": self.part(), "offer_code": *self.code.lock().unwrap() }] }))
    }
    fn board_post(&self, path: &str, body: Value) -> Result<Value> {
        self.asked.lock().unwrap().push((path.into(), body));
        match path {
            "swaps/40/take" => {
                *self.state.lock().unwrap() = "held";
                Ok(json!({ "swap": { "offer": self.part() } }))
            }
            "swaps/41/release" if !*self.hears.lock().unwrap() => Err("Orien Network can't be reached. Check your internet connection.".into()),
            "swaps/41/release" => {
                *self.state.lock().unwrap() = "open";
                Ok(json!({}))
            }
            _ => Ok(json!({})),
        }
    }
}

/// A buyer with 1 SOL, and the seller's ORN locked for them as `code` says.
struct Buyer {
    dir: PathBuf,
    w: Wallet,
    owner: String,
    own: [u8; 32],
    chain: Chain,
    orien: Fake,
}

impl Buyer {
    fn new(name: &str) -> Buyer {
        let dir = folder(name);
        let w = wallet(&dir);
        let own = Keypair::from_secret(&w.solana_devnet_secret()).pubkey();
        let chain = Chain::now();
        chain.pay(&own, 1_000_000_000);
        let orien = Fake { me: w.address(), signs: true, locks: Mutex::new(Vec::new()) };
        Buyer { owner: w.address().to_string(), dir, w, own, chain, orien }
    }
    fn file(&self) -> PathBuf {
        self.dir.join("test.wallet")
    }
    fn take(&self, market: &Stall, agreed: Agreed) -> Result<Started> {
        let sol = self.chain.connect_with(Some([7; 32]));
        let env = Env { dir: &self.dir, sol: &sol, cluster: "mainnet", market };
        approval::approve(&self.dir, 40, agreed.orn, &self.file(), None)?;
        take_offer(&env, &self.owner, &self.file(), 40, agreed, &solana::text(&self.own), 7_000_000, &|i| self.w.order_key(i))
    }
    fn step(&self, market: &Stall) -> Vec<View> {
        let sol = self.chain.connect_with(Some([7; 32]));
        let env = Env { dir: &self.dir, sol: &sol, cluster: "mainnet", market };
        let order_key = |i: u32| self.w.order_key(i);
        let ok = Approved { order_key: &order_key, fee_secret: self.w.solana_devnet_secret(), own_secret: self.w.solana_devnet_secret() };
        step(&env, &self.orien, &self.owner, &self.file(), Some(&ok), None).unwrap().views
    }
    /// The seller locks `orn` for this buyer and asks `lamports` for them.
    fn seller_locks(&self, market: &Stall, orn: u64, lamports: u64) {
        let hash = orien_ledger::types::lock_hash(&[9; 32]);
        self.orien.locks.lock().unwrap().push((3, Waiting { to: self.w.address(), amount: orn, hash, until: 200 }));
        let offer = SolOffer {
            network: "test".into(),
            orn,
            lamports,
            hash,
            lock: LockRef { from: Hash32([8; 32]), seq: 3 },
            buyer: self.w.address(),
            payout: solana::text(&[6; 32]),
            fee: solana::text(&[6; 32]),
        };
        *market.code.lock().unwrap() = Some(offer.code());
        *market.state.lock().unwrap() = "swapping";
    }
    fn links(&self) -> Vec<Link> {
        with_lists(&self.dir, |lists| Ok(lists.links.links.clone())).unwrap()
    }
    /// Nothing left the wallet, and none of it counts as spoken for.
    fn paid_nothing(&self) {
        assert_eq!(self.chain.sent(), 0, "nothing paid");
        assert_eq!(self.chain.balance(&self.own), 1_000_000_000);
        assert_eq!(owed(&self.dir, &self.owner, "mainnet"), 0);
    }
}

const SHOWN: u64 = 2 * MIN_LAMPORTS;

#[test]
fn only_the_orn_and_the_price_shown_are_agreed_to() {
    let agreed = Agreed::shown(1_000, 5_000_000);
    assert!(agreed.check(1_000, 5_000_000).is_ok());
    assert!(agreed.check(1_000, 4_000_000).is_ok(), "cheaper is fine");
    // What is left of an order after others bought parts of it: rounded.
    assert!(agreed.check(1_000, 5_000_001).is_ok());
    assert_eq!(agreed.check(1_000, 5_000_100).unwrap_err(), PRICE_CHANGED);
    assert_eq!(agreed.check(1_001, 5_000_000).unwrap_err(), PRICE_CHANGED);
    // Fewer ORN: at the same price, and at a higher one for no more SOL in all.
    assert_eq!(agreed.check(400, 2_000_000).unwrap_err(), LESS_LEFT);
    assert_eq!(agreed.check(400, 5_000_000).unwrap_err(), PRICE_CHANGED);
}

#[test]
fn a_part_of_an_order_others_bought_from_costs_what_was_shown() {
    // Shown 7 of 1,000 for 1 SOL; meanwhile others took 19 odd parts of it.
    let (mut orn, mut lamports) = (1_000u64, 1_000_000_001u64);
    let agreed = Agreed::shown(7, cost_of(&ask(1, orn, lamports, false), 7));
    for part in 1..20 {
        let cost = paid_for(lamports, orn, part);
        (orn, lamports) = (orn - part, lamports - cost);
        agreed.check(7, paid_for(lamports, orn, 7)).unwrap();
    }
}

#[test]
fn a_take_says_what_was_agreed_and_pays_it() {
    let buyer = Buyer::new("agreed-paid");
    let market = Stall::new(5, SHOWN);
    let started = buyer.take(&market, Agreed::shown(5, SHOWN)).unwrap();
    assert_eq!((started.offer, started.lamports), (41, SHOWN));
    let said = market.asked.lock().unwrap()[0].1.clone();
    assert_eq!(said["orn"], 5);
    assert_eq!(said["most"], SHOWN + ROUNDING);
    buyer.step(&market);
    buyer.paid_only_once_locked(&market);
}

impl Buyer {
    fn paid_only_once_locked(&self, market: &Stall) {
        assert_eq!(self.chain.sent(), 0);
        self.seller_locks(market, 5, SHOWN);
        self.step(market);
        assert_eq!(self.chain.sent(), 1, "paid by itself: {:?}", self.links().iter().map(|l| (l.swap.clone(), l.auto.failed.clone())).collect::<Vec<_>>());
    }
}

#[test]
fn a_take_answered_with_another_price_is_given_back_and_never_paid() {
    // An older Market, which knows nothing of the agreed price.
    for (orn, lamports, said) in [(5, SHOWN * 10, PRICE_CHANGED), (5, SHOWN + 1_000, PRICE_CHANGED), (3, SHOWN * 3 / 5, LESS_LEFT), (6, SHOWN, PRICE_CHANGED)] {
        let buyer = Buyer::new(&format!("agreed-answer-{orn}-{lamports}"));
        let market = Stall::new(orn, lamports);
        assert_eq!(buyer.take(&market, Agreed::shown(5, SHOWN)).unwrap_err(), said);
        assert_eq!(market.asked("swaps/41/release"), 1);
        assert!(buyer.links().is_empty(), "nothing of it is kept");
        buyer.paid_nothing();
    }
}

#[test]
fn a_take_at_another_price_the_market_didnt_hear_back_about_is_still_never_paid() {
    let buyer = Buyer::new("agreed-unheard");
    let market = Stall::new(5, SHOWN * 10);
    *market.hears.lock().unwrap() = false;
    assert_eq!(buyer.take(&market, Agreed::shown(5, SHOWN)).unwrap_err(), PRICE_CHANGED);
    // The person is told, the step asks again, and the seller locking for it
    // changes nothing.
    let row = buyer.step(&market).into_iter().find(|v| v.role == "buy").unwrap();
    assert_eq!((row.stage, row.finished), ("cancelled", true));
    assert_eq!(row.stage_text.as_deref(), Some("The price changed before anything was paid, so nothing was bought."));
    assert_eq!(market.asked("swaps/41/release"), 2);
    buyer.seller_locks(&market, 5, SHOWN * 10);
    buyer.step(&market);
    buyer.step(&market);
    buyer.paid_nothing();
    assert!(with_lists(&buyer.dir, |lists| Ok(lists.kept.is_empty())).unwrap(), "it never becomes a swap");
}

#[test]
fn a_take_found_again_at_another_price_is_given_back() {
    let buyer = Buyer::new("agreed-found");
    let (mut link, _) = own_take(&buyer.dir, &buyer.w, &buyer.owner);
    (link.offer, link.pending, link.lamports, link.agreed) = (40, true, 0, Some(Agreed::shown(5, SHOWN)));
    approval::approve(&buyer.dir, 40, 5, &buyer.file(), None).unwrap();
    with_lists(&buyer.dir, |lists| {
        lists.links.links.push(link);
        Ok(())
    })
    .unwrap();
    // The app stopped before the answer: the Market took it at a new price.
    let market = Stall::new(5, SHOWN * 10);
    *market.state.lock().unwrap() = "held";
    buyer.step(&market);
    assert_eq!(market.asked("swaps/41/release"), 1);
    assert!(buyer.links()[0].unagreed);
    buyer.paid_nothing();
}

#[test]
fn a_sellers_code_asking_more_than_agreed_is_never_paid() {
    let buyer = Buyer::new("agreed-code");
    let market = Stall::new(5, SHOWN);
    buyer.take(&market, Agreed::shown(5, SHOWN)).unwrap();
    // The board still shows the agreed price; the seller's code asks for more.
    buyer.seller_locks(&market, 5, SHOWN * 10);
    buyer.step(&market);
    buyer.step(&market);
    buyer.paid_nothing();
    assert!(buyer.links()[0].unagreed);
}

#[test]
fn a_swap_that_isnt_what_was_agreed_stops_before_its_sol_are_locked() {
    // Kept somehow all the same (an earlier build, a changed file), and its
    // one-time address already holds SOL: it goes back, none of it is locked.
    for reached in [true, false] {
        let buyer = Buyer::new(&format!("agreed-last-look-{reached}"));
        let market = Stall::new(5, SHOWN);
        let one_time = {
            buyer.take(&market, Agreed::shown(5, SHOWN)).unwrap();
            buyer.seller_locks(&market, 5, SHOWN);
            let sol = buyer.chain.connect_with(Some([7; 32]));
            let link = buyer.links()[0].clone();
            let taken = link.taken.clone().unwrap();
            let code = market.code.lock().unwrap().clone().unwrap();
            let mut kept = make_purchase(&buyer.orien, &sol, "mainnet", &code, &link.address, &taken).unwrap();
            kept.swap.lamports = SHOWN * 10;
            (kept.board, kept.owner, kept.wallet) = (Some(41), Some(buyer.owner.clone()), Some(buyer.file()));
            with_lists(&buyer.dir, |lists| {
                lists.links.links[0].swap = Some(kept.id.clone());
                lists.kept.push(kept);
                Ok(())
            })
            .unwrap();
            key_from_hex(&taken.one_time).unwrap().pubkey()
        };
        buyer.chain.pay(&one_time, 500_000_000);
        if !reached {
            // The Market is away: looked at all the same.
            *market.state.lock().unwrap() = "open";
        }
        let row = buyer.step(&market).into_iter().find(|v| v.role == "buy").unwrap();
        assert_eq!(row.stage, "cancelled", "{:?}", row.stage_text);
        buyer.step(&market);
        assert_eq!(buyer.chain.balance(&one_time), 0);
        assert!(buyer.chain.balance(&buyer.own) >= 1_500_000_000 - 2 * FEE, "all of it is back: {}", buyer.chain.balance(&buyer.own));
    }
}
