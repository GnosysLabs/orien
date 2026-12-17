//! Throwaway: what miners report about reaching each validator this hour,
//! read from ALL shares a seat holds, plus a wallet-like check from here.
//! Run: cargo run --release -p orien-net --example reach_check -- <genesis.json>
use orien_net::wire::{Request, Response};
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

fn short(bytes: &[u8]) -> String {
    bytes.iter().take(4).map(|b| format!("{b:02x}")).collect()
}

fn main() {
    let path = std::env::args().nth(1).expect("genesis path");
    let genesis = orien_net::keys::load_genesis(std::path::Path::new(&path)).expect("genesis");
    let client = orien_net::client::Client::new(&genesis);
    client.follow();
    let committee = client.committee();
    let epoch = committee.epoch();
    let members = committee.members().to_vec();
    println!("epoch {epoch}, {} validators", members.len());
    let wait = Duration::from_secs(5);
    for (place, m) in members.iter().enumerate() {
        let mut ok = 0;
        for _ in 0..5 {
            if orien_net::client::answers_wallets(&m.address, &genesis.id(), wait) {
                ok += 1;
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        let release = match orien_net::client::rpc(&m.address, &Request::Release, wait) {
            Ok(Response::Release(r)) => r,
            _ => "?".into(),
        };
        println!(
            "place {place:2} {:24} seat={:?} account={} stake={} | wallet-like check from this Mac: {ok}/5 answered | release {release}",
            m.address,
            m.seat,
            m.account.map(|a| short(&a.0)).unwrap_or("-".into()),
            m.stake
        );
    }
    // Read every share one validator holds, from the start.
    let mut shares = Vec::new();
    'outer: for m in &members {
        let mut after = None;
        let mut got_any = false;
        loop {
            let req = Request::Shares { epoch, after, max: 20_000 };
            match orien_net::client::rpc(&m.address, &req, Duration::from_secs(30)) {
                Ok(Response::Shares { epoch: theirs, shares: page }) if theirs == epoch => {
                    got_any = true;
                    if page.is_empty() {
                        break;
                    }
                    after = page.last().copied();
                    shares.extend(page);
                }
                _ => {
                    if got_any { break; }
                    shares.clear();
                    continue 'outer;
                }
            }
        }
        println!("read {} shares from {}", shares.len(), m.address);
        break;
    }
    let total = shares.len() as u64;
    let mut reporting = 0u64;
    let mut against: BTreeMap<u16, u64> = BTreeMap::new();
    // account -> (shares, reporting, against by place)
    let mut by: HashMap<[u8; 32], (u64, u64, BTreeMap<u16, u64>)> = HashMap::new();
    for s in &shares {
        let e = by.entry(s.account.0).or_default();
        e.0 += 1;
        if let Some(named) = orien_net::reach::read(s.nonce) {
            reporting += 1;
            e.1 += 1;
            for p in named {
                *against.entry(p).or_default() += 1;
                *e.2.entry(p).or_default() += 1;
            }
        }
    }
    println!("\nshares {total}, carrying a report {reporting} ({:.1}%)", 100.0 * reporting as f64 / total.max(1) as f64);
    for (place, n) in &against {
        println!("place {place:2}: named unreachable by {n} reports = {:.1}% of reports", 100.0 * *n as f64 / reporting.max(1) as f64);
    }
    let worst = against.iter().max_by_key(|(_, n)| **n).map(|(p, _)| *p);
    if let Some(worst) = worst {
        println!("\nper account, for place {worst} (sorted by shares):");
        let mut rows: Vec<_> = by.iter().collect();
        rows.sort_by_key(|(_, v)| std::cmp::Reverse(v.0));
        let (mut ok_work, mut fail_work, mut ok_n, mut fail_n, mut silent) = (0, 0, 0, 0, 0);
        for (acct, (n, rep, ag)) in rows.iter() {
            let a = ag.get(&worst).copied().unwrap_or(0);
            if *rep == 0 { silent += *n; } else if a * 2 > *rep { fail_work += rep; fail_n += 1; } else { ok_work += rep; ok_n += 1; }
            println!("  {} shares {n:6} reporting {rep:6} cannot-reach {a:6}", short(&acct[..]));
        }
        println!("\naccounts mostly reaching it: {ok_n} ({ok_work} reporting shares); mostly not: {fail_n} ({fail_work}); shares with no report: {silent}");
    }
}
