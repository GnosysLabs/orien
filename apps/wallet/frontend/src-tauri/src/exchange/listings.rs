//! Standing sell orders (a listing on the Market's book) and buying from
//! them. Posting one moves nothing: no Solana transaction and no ORN lock.
//! A buyer's own `orien-book` buy order takes ORN from it, the Market
//! reserves that part for this seller only, and the wallet then delivers it
//! like any sale (`step_book`): lock the ORN, report the lock. Locking is
//! signing, so it waits for the person's approval, never done in the
//! background.
//!
//! Kept in its own file (`exchange-listings.json`), not in the orders list,
//! so a 1.x wallet reading `funded-orders.json` never meets anything new.
//! Changed only under the same lock as the orders list. It holds no key.
use super::*;

/// Takes from sell orders one click makes, at most (the Market allows five under way).
pub const MAX_TAKES: usize = 5;

// ---- Which asks to take --------------------------------------------------------

/// A standing sell order, as buying looks at it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub id: i64,
    /// ORN (units) and SOL (lamports) it has left, the price being their ratio.
    pub orn: u64,
    pub lamports: u64,
    /// One of this wallet's own: never bought from.
    pub mine: bool,
    /// Its seller's wallet isn't open: nobody can lock the ORN.
    pub offline: bool,
}

/// What a buyer spends: so many ORN to get, or so many lamports to spend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Budget {
    Orn(u64),
    Sol(u64),
}

/// The highest price a limit buy pays: `lamports` for `orn`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limit {
    pub lamports: u64,
    pub orn: u64,
}

/// One buy order to place, bought from one sell order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Take {
    pub ask: i64,
    pub orn: u64,
    pub lamports: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Cheapest first, at most [`MAX_TAKES`].
    pub takes: Vec<Take>,
    /// A limit buy's rest, placed as a normal buy order at the limit price.
    pub rest_orn: u64,
    pub rest_lamports: u64,
    /// What the budget still had (ORN or lamports, as it was given) after the takes and the rest.
    pub unfilled: u64,
}

/// The part of `ask` to take for `want` ORN, with at most `room` lamports to
/// pay: its ORN and cost, following the Market's rules (at least 0.01 SOL
/// each way, or all of it).
fn fit(ask: &Ask, want: u64, room: u64) -> Option<(u64, u64)> {
    let affordable = (room as u128 * ask.orn as u128 / ask.lamports as u128).min(u64::MAX as u128) as u64;
    let want = want.min(ask.orn).min(affordable);
    if want == 0 {
        return None;
    }
    if let Ok(paid) = books::listing_take(ask.lamports, ask.orn, want)
        && paid <= room
    {
        return Some((want, paid));
    }
    // Taking this would leave under 0.01 SOL of it: take less, so the rest stays.
    if want < ask.orn {
        let most_paid = ask.lamports.checked_sub(MIN_PART)?;
        let t = ((most_paid as u128 * ask.orn as u128 / ask.lamports as u128) as u64).min(want);
        if t > 0
            && let Ok(paid) = books::listing_take(ask.lamports, ask.orn, t)
            && paid <= room
        {
            return Some((t, paid));
        }
    }
    None
}

/// What to buy from `asks` for `budget`: the cheapest first (Buy Market),
/// or, with a `limit`, only those at or below that price, the rest of the
/// budget placed as a normal buy order. Never your own, never one whose
/// seller's wallet is closed; at most [`MAX_TAKES`], each its own order of
/// at most [`MAX_ORDER_LAMPORTS`]. Pure: it decides, the caller places.
pub fn plan_buy(asks: &[Ask], budget: Budget, limit: Option<Limit>) -> Plan {
    let mut usable: Vec<&Ask> = asks
        .iter()
        .filter(|a| !a.mine && !a.offline && a.orn > 0 && a.lamports > 0)
        .filter(|a| limit.is_none_or(|l| l.orn > 0 && a.lamports as u128 * l.orn as u128 <= l.lamports as u128 * a.orn as u128))
        .collect();
    usable.sort_by(|a, b| (a.lamports as u128 * b.orn as u128).cmp(&(b.lamports as u128 * a.orn as u128)).then(a.id.cmp(&b.id)));
    let mut left = match budget {
        Budget::Orn(n) | Budget::Sol(n) => n,
    };
    let mut takes = Vec::new();
    for ask in usable {
        if takes.len() >= MAX_TAKES || left == 0 {
            break;
        }
        let (want, room) = match budget {
            Budget::Orn(_) => (left, MAX_ORDER_LAMPORTS),
            Budget::Sol(_) => ((left as u128 * ask.orn as u128 / ask.lamports as u128).min(u64::MAX as u128) as u64, left.min(MAX_ORDER_LAMPORTS)),
        };
        let Some((orn, paid)) = fit(ask, want, room) else { continue };
        left -= match budget {
            Budget::Orn(_) => orn,
            Budget::Sol(_) => paid,
        };
        takes.push(Take { ask: ask.id, orn, lamports: paid });
    }
    let mut plan = Plan { takes, rest_orn: 0, rest_lamports: 0, unfilled: left };
    if let Some(limit) = limit.filter(|l| l.orn > 0 && l.lamports > 0)
        && left > 0
    {
        let (orn, lamports) = match budget {
            Budget::Orn(_) => (left, (limit.lamports as u128 * left as u128 / limit.orn as u128).min(u64::MAX as u128) as u64),
            Budget::Sol(_) => ((left as u128 * limit.orn as u128 / limit.lamports as u128).min(u64::MAX as u128) as u64, left),
        };
        if (MIN_LAMPORTS..=MAX_ORDER_LAMPORTS).contains(&lamports) && orn > 0 {
            plan.rest_orn = orn;
            plan.rest_lamports = lamports;
            plan.unfilled = 0;
        }
    }
    plan
}

// ---- This wallet's own sell orders -------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ListingState {
    /// Asked of the Market; its number not known yet (a crash or a lost answer).
    Posting,
    Open,
    Withdrawn,
    Ended,
}

/// What this wallet knows of one of its own sell orders. It is the seller's
/// own record, kept so the wallet can tell which parts reserved for it are
/// really its own (price and payout) before anything is delivered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listing {
    pub id: String,
    pub owner: String,
    pub cluster: String,
    pub server_id: Option<i64>,
    pub orn: u64,
    pub lamports: u64,
    pub payout: String,
    /// The Orien address the ORN are locked from.
    pub wallet: String,
    pub created: u64,
    pub state: ListingState,
    #[serde(default)]
    pub why: Option<String>,
}

fn listings_file(dir: &Path) -> PathBuf {
    dir.join("exchange-listings.json")
}

pub fn load_listings(dir: &Path) -> Vec<Listing> {
    fs::read(listings_file(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Reads, changes and saves the sell orders under the list's lock, so no
/// step's old copy is ever written over a new one.
pub(super) fn change_listings<R>(dir: &Path, work: impl FnOnce(&mut Vec<Listing>) -> Result<R>) -> Result<R> {
    let _held = LIST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut all = load_listings(dir);
    let result = work(&mut all)?;
    let text = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    write_replacing(&listings_file(dir), text.as_bytes(), true).map_err(|e| format!("could not save the sell order: {e}"))?;
    Ok(result)
}

/// Whether a Market error leaves it unknown if the request was done.
fn unsure(error: &str) -> bool {
    let e = error.to_lowercase();
    e.contains("can't be reached") || e.contains("cannot be reached") || e.contains("unavailable") || e.contains("can't read")
}

/// One of this account's sell orders as the Market shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub id: i64,
    pub orn: u64,
    pub lamports: u64,
    pub state: String,
    pub paused: bool,
    pub online: bool,
    pub payout: String,
}

pub fn seen_listings(market: &dyn Market) -> Result<Vec<Seen>> {
    let mine = market.my_listings()?;
    Ok(mine["swaps"]
        .as_array()
        .map(|all| {
            all.iter()
                .filter(|s| s["selling"].as_bool() == Some(true) && s["offer"]["book"].as_bool() == Some(true))
                .filter_map(|s| {
                    let o = &s["offer"];
                    Some(Seen {
                        id: o["id"].as_i64()?,
                        orn: o["orn"].as_u64()?,
                        lamports: o["lamports"].as_u64()?,
                        state: o["state"].as_str()?.to_string(),
                        paused: o["paused"].as_bool().unwrap_or(false),
                        online: o["seller_online"].as_bool().unwrap_or(false),
                        payout: s["payout"].as_str().unwrap_or_default().to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default())
}

/// Posts a standing sell order: `orn` for `lamports` in all, paid at
/// `payout`, the ORN to be locked from `wallet` (this wallet's Orien
/// address). The Market checks the wallet holds the ORN. Nothing is locked or sent.
pub fn post_listing(env: &Env, owner: &str, orn: u64, lamports: u64, payout: &str, wallet: &str) -> Result<Listing> {
    let payout = payout.trim().to_string();
    if orn == 0 {
        return Err("Enter an amount of ORN to sell.".into());
    }
    if lamports < MIN_PART {
        return Err(format!("The smallest sell order is {} SOL.", show_sol(MIN_PART)));
    }
    if let Some(problem) = payout_problem(env.sol, &payout) {
        return Err(problem);
    }
    // A number of its own, never one another sell order of this wallet has had (the same offer twice, in a second, is two).
    static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let id = hex::encode(&blake3::hash(format!("{owner}|{nanos}|{n}|{orn}|{lamports}|{payout}").as_bytes()).as_bytes()[..8]);
    let record = Listing {
        id: id.clone(),
        owner: owner.to_string(),
        cluster: env.cluster.into(),
        server_id: None,
        orn,
        lamports,
        payout: payout.clone(),
        wallet: wallet.to_string(),
        created: now(),
        state: ListingState::Posting,
        why: None,
    };
    // Written before the Market is asked: a crash can't leave a sell order
    // up that this wallet has no record of.
    change_listings(env.dir, |all| {
        all.push(record.clone());
        Ok(())
    })?;
    match env.market.post_listing(orn, lamports, &payout, wallet) {
        Ok(server_id) => change_listings(env.dir, |all| {
            let r = all.iter_mut().find(|l| l.id == id).ok_or("could not find the sell order")?;
            r.server_id = Some(server_id);
            r.state = ListingState::Open;
            Ok(r.clone())
        }),
        Err(error) => {
            // Refused: nothing is up, so nothing is kept. Not sure: kept, and
            // found again by `reconcile` if it did reach the Market.
            if !unsure(&error) {
                change_listings(env.dir, |all| {
                    all.retain(|l| l.id != id);
                    Ok(())
                })?;
            }
            Err(error)
        }
    }
}

/// Withdraws a sell order (nothing is on Solana or Orien to undo). A part
/// already bought from it still has to be delivered.
pub fn withdraw_listing(env: &Env, id: &str) -> Result<()> {
    let record = load_listings(env.dir).into_iter().find(|l| l.id == id).ok_or("Could not find that sell order.")?;
    if matches!(record.state, ListingState::Withdrawn | ListingState::Ended) {
        return Ok(());
    }
    let Some(server_id) = record.server_id else {
        reconcile(env, &record.owner)?;
        return Err("That sell order is still being posted. Try again in a moment.".into());
    };
    if let Err(error) = env.market.withdraw_listing(server_id) {
        // Already gone (taken whole, or withdrawn elsewhere) is as good as done.
        let gone = error.to_lowercase().contains("isn't") || error.to_lowercase().contains("no such") || error.to_lowercase().contains("not an open");
        if !gone {
            return Err(error);
        }
    }
    change_listings(env.dir, |all| {
        if let Some(r) = all.iter_mut().find(|l| l.id == id) {
            r.state = ListingState::Withdrawn;
        }
        Ok(())
    })
}

/// Matches this wallet's records with the Market's list of its sell
/// orders: finds one whose answer was lost, and sees one withdrawn or
/// closed elsewhere. Returns what the Market shows. Quiet on a Market
/// that can't be reached.
pub fn reconcile(env: &Env, owner: &str) -> Result<Vec<Seen>> {
    let seen = seen_listings(env.market)?;
    let mine = load_listings(env.dir);
    if !mine.iter().any(|l| l.owner == owner && matches!(l.state, ListingState::Posting | ListingState::Open)) {
        return Ok(seen);
    }
    change_listings(env.dir, |all| {
        let taken: Vec<i64> = all.iter().filter_map(|l| l.server_id).collect();
        for record in all.iter_mut().filter(|l| l.owner == owner && l.cluster == env.cluster) {
            match (record.state, record.server_id) {
                (ListingState::Posting, None) => {
                    let found = seen.iter().find(|s| {
                        !taken.contains(&s.id)
                            && s.payout == record.payout
                            && s.orn == record.orn
                            && s.lamports == record.lamports
                            && matches!(s.state.as_str(), "open" | "sold")
                    });
                    if let Some(found) = found {
                        record.server_id = Some(found.id);
                        record.state = ListingState::Open;
                    } else if now() > record.created + 600 {
                        record.state = ListingState::Ended;
                        record.why = Some("it never reached the Market".into());
                    }
                }
                (ListingState::Open, Some(id)) => {
                    if let Some(s) = seen.iter().find(|s| s.id == id)
                        && matches!(s.state.as_str(), "cancelled" | "closed")
                    {
                        record.state = ListingState::Withdrawn;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    })?;
    Ok(seen)
}

// ---- What the window sees ----------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListingView {
    pub id: String,
    pub server_id: Option<i64>,
    /// posting, open, paused (a part lapsed: refresh to list again), sold
    /// (all of it bought), withdrawn or ended.
    pub state: &'static str,
    pub orn: String,
    pub sol: String,
    pub orn_left: Option<String>,
    pub sol_left: Option<String>,
    /// SOL for one ORN.
    pub price: String,
    pub payout: String,
    /// Its wallet isn't open as the Market sees it: buyers can't take from it now.
    pub offline: bool,
    pub created: u64,
    pub why: Option<String>,
    pub can_withdraw: bool,
}

pub fn price_text(lamports: u64, orn: u64) -> String {
    if orn == 0 {
        return "0".into();
    }
    let text = format!("{:.9}", lamports as f64 * 1e9 / orn as f64 / 1e9);
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub fn listing_views(dir: &Path, owner: &str, cluster: &str, seen: &[Seen]) -> Vec<ListingView> {
    let mut mine: Vec<Listing> = load_listings(dir).into_iter().filter(|l| l.owner == owner && l.cluster == cluster).collect();
    mine.sort_by_key(|l| std::cmp::Reverse(l.created));
    mine.into_iter()
        .filter(|l| l.state != ListingState::Ended || now() < l.created + 7 * 24 * 3600)
        .map(|l| {
            let market = l.server_id.and_then(|id| seen.iter().find(|s| s.id == id));
            let state = match (l.state, market) {
                (ListingState::Posting, _) => "posting",
                (ListingState::Withdrawn, _) => "withdrawn",
                (ListingState::Ended, _) => "ended",
                (ListingState::Open, Some(s)) if s.state == "sold" => "sold",
                (ListingState::Open, Some(s)) if s.paused => "paused",
                (ListingState::Open, _) => "open",
            };
            ListingView {
                id: l.id,
                server_id: l.server_id,
                state,
                orn: money::show(l.orn as i128),
                sol: show_sol(l.lamports),
                orn_left: market.map(|s| money::show(s.orn as i128)),
                sol_left: market.map(|s| show_sol(s.lamports)),
                price: price_text(l.lamports, l.orn),
                payout: l.payout,
                offline: market.is_some_and(|s| !s.online),
                created: l.created,
                why: l.why,
                can_withdraw: matches!(state, "open" | "paused" | "sold" | "posting"),
            }
        })
        .collect()
}

// ---- Delivering the parts bought from this wallet's sell orders -------------------------

/// Finds the parts the Market reserved for this wallet out of its own sell
/// orders and keeps each as a sale to finish. Never signs, never moves ORN.
/// A part is taken only if it is one this wallet's records explain: from a
/// sell order of its own, paid at its payout address, at its price or
/// better, no more ORN than it offered. Anything else is left to lapse.
pub fn adopt_parts(env: &Env, orien: &dyn Orien, owner: &str, wallet_file: &Path) -> Result<usize> {
    let records: Vec<Listing> = load_listings(env.dir).into_iter().filter(|l| l.owner == owner && l.cluster == env.cluster && l.server_id.is_some()).collect();
    if records.is_empty() {
        return Ok(0);
    }
    let mine = env.market.my_book_orders()?;
    let parts = mine["parts"].as_array().cloned().unwrap_or_default();
    let known: Vec<String> = load(env.dir).into_iter().map(|o| o.id).collect();
    let program = book_program_id(env.cluster)?;
    let mut adopted = 0u64;
    let mut count = 0;
    for part in parts {
        let (Some(part_id), Some(listing)) = (part["id"].as_i64(), part["listing"].as_i64()) else { continue };
        if part["state"].as_str() != Some("reserved") || known.contains(&format!("part-{part_id}")) {
            continue;
        }
        let Some(record) = records.iter().find(|l| l.server_id == Some(listing)) else { continue };
        let (Some(orn), Some(lamports), Some(payout)) = (part["orn"].as_u64(), part["lamports"].as_u64(), part["seller_sol"].as_str()) else { continue };
        // The price is the sell order's, within a hundredth of a percent, or better.
        let priced = lamports as u128 * record.orn as u128 * 10_001 >= record.lamports as u128 * orn as u128 * 10_000;
        if payout != record.payout || orn == 0 || orn > record.orn || !priced {
            continue;
        }
        let (Some(order_pubkey), Some(buyer_orien)) = (part["order_pubkey"].as_str(), part["buyer_orien"].as_str()) else { continue };
        let (Ok(order_pk), Ok(buyer_id)) = (solana::address(order_pubkey), Hash32::from_str(buyer_orien)) else { continue };
        let hash: Option<[u8; 32]> = part["hash"].as_str().and_then(|h| hex::decode(h).ok()).and_then(|b| b.try_into().ok());
        let Some(hash) = hash else { continue };
        // Solana's own record of the order decides who it is and when it ends.
        let Ok(Some(acct)) = env.sol.book(&program, &order_pk) else { continue };
        if acct.terms.buyer_orien != buyer_id.0 || solana::text(&acct.terms.buyer) == payout {
            continue;
        }
        let (Ok(next_seq), Ok(epoch)) = (orien.next_seq(), orien.epoch()) else { continue };
        let id = format!("part-{part_id}");
        let kept = KeptOrder {
            id: id.clone(),
            role: OrderRole::Seller,
            stage: OrderStage::Reserving,
            cluster: env.cluster.into(),
            program: solana::text(&program),
            server_id: part["order"].as_i64(),
            order_pubkey: solana::text(&order_pk),
            orn,
            lamports,
            hash,
            buyer_orien: buyer_id.to_string(),
            buyer_sol: solana::text(&acct.terms.buyer),
            expiry: acct.terms.expiry,
            max_fill_window: acct.terms.max_fill_window,
            wallet: Some(wallet_file.to_path_buf()),
            created: now(),
            problem: None,
            owner: Some(owner.to_string()),
            key_index: None,
            secret: None,
            one_time: None,
            order_key: None,
            authority_key: None,
            to_pay: 0,
            arrived: 0,
            swept: true,
            sent: None,
            seller_sol: Some(payout.to_string()),
            // Parts adopted together never share a lock number.
            lock_from: next_seq + adopted,
            lock_seq: None,
            lock_until: epoch + ORN_EPOCHS,
            reported: false,
            other_name: part["buyer_name"].as_str().map(str::to_string),
            book: true,
            filler: None,
            orn_left: None,
            self_pay: false,
            part_id: Some(part_id),
            index: part["index"].as_u64().map(|i| i as u8),
            listing: Some(listing),
            refused: None,
        };
        let added = change(env.dir, |all| {
            if all.iter().any(|o| o.id == id) {
                return Ok(false);
            }
            all.push(kept);
            Ok(true)
        })?;
        if added {
            adopted += 1;
            count += 1;
        }
    }
    Ok(count)
}
