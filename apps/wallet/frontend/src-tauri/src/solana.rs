//! Use only the public Solana address cached by Orien. Never derive a key.
use crate::{
    Result,
    activity::{Direction, Kind},
    money,
    profile::{Profile, Row},
};
use orien_swap::solana::{self, Solana, history::Movement};
use serde::Serialize;

/// SOL and USDC of the open wallet: their balances, or their activity.
#[derive(Serialize)]
pub struct Assets<T> {
    owner: String,
    address: String,
    assets: [T; 2],
}

#[derive(Serialize)]
pub struct Balance {
    unit: &'static str,
    balance: Option<String>,
    /// How far along Solana was where this was read, so an older answer
    /// never replaces it.
    slot: Option<u64>,
}

#[derive(Serialize)]
pub struct Activity {
    unit: &'static str,
    entries: Vec<Row>,
    incomplete: bool,
    next: Option<String>,
}

impl Activity {
    fn new(unit: &'static str) -> Self {
        Self {
            unit,
            entries: vec![],
            incomplete: true,
            next: None,
        }
    }

    fn push(
        &mut self,
        amount: i128,
        peer: Option<String>,
        time: u64,
        finalized: bool,
        signature: &str,
        note: Option<&str>,
    ) {
        self.entries.push(Row {
            direction: if amount < 0 {
                Direction::Sent
            } else {
                Direction::Received
            },
            amount: money::show(amount.abs()),
            counterparty: peer,
            kind: Some(Kind::Payment),
            time,
            fee: None,
            reference: Some(signature.to_owned()),
            total: None,
            note: note.map(str::to_owned),
            finalized: Some(finalized),
        });
    }
}

/// The open wallet's Solana address (as text, and read), the network, and
/// USDC's mint.
fn open(profile: &Profile) -> Result<(String, solana::Pubkey, Solana, solana::Pubkey)> {
    let raw = profile.solana_address().ok_or("no-address")?;
    let owner = solana::address(&raw).map_err(|_| "no-address")?;
    let network = Solana::mainnet();
    let mint = solana::address(network.usdc).map_err(|_| "network")?;
    Ok((raw, owner, network, mint))
}

/// The balances alone. Activity is read apart ([`activity`]): it can take a
/// minute when only Solana's own service answers, and balances never wait
/// for it.
pub fn balances(profile: Profile) -> Result<Assets<Balance>> {
    let (address, owner, network, mint) = open(&profile)?;
    let (sol, usdc) = std::thread::scope(|scope| {
        let sol = scope.spawn(|| network.shown_balance_at(&owner).ok());
        let usdc = network.token_balance_at(&owner, &mint).ok();
        (sol.join().ok().flatten(), usdc)
    });
    Ok(Assets {
        owner: profile.address.to_string(),
        address,
        assets: [
            Balance {
                unit: "SOL",
                balance: sol.map(|(_, v)| money::show(v.into())),
                slot: sol.map(|(slot, _)| slot),
            },
            Balance {
                unit: "USDC",
                balance: usdc.map(|(_, v)| money::show(i128::from(v) * 1000)),
                slot: usdc.map(|(slot, _)| slot),
            },
        ],
    })
}

/// The latest payments and swaps in SOL and USDC.
pub fn activity(profile: Profile) -> Result<Assets<Activity>> {
    let (address, owner, network, mint) = open(&profile)?;
    let mut sol = Activity::new("SOL");
    let mut usdc = Activity::new("USDC");
    if let Ok(history) = network.recent_history(&owner, &mint) {
        sol.next = history.next.clone();
        usdc.next = history.next;
        sol.incomplete = history.incomplete;
        usdc.incomplete = history.incomplete;
        let paid = crate::exchange::pay_addresses(&profile.root, &profile.address.to_string());
        for item in history.entries {
            if item.failed {
                continue;
            }
            let Some(time) = item.time else { continue };
            match item.movement {
                Some(Movement::Sol { units, peer }) => {
                    let note = solana::history::trade(&peer, units < 0, &paid);
                    sol.push(units, Some(peer), time, item.finalized, &item.signature, note)
                }
                Some(Movement::Token { units, peer }) => {
                    usdc.push(units * 1000, peer, time, item.finalized, &item.signature, None)
                }
                Some(Movement::PoolSwap { sol: units, token }) => {
                    sol.push(units, None, time, item.finalized, &item.signature, None);
                    usdc.push(token * 1000, None, time, item.finalized, &item.signature, None);
                }
                None => {}
            }
        }
    }
    Ok(Assets {
        owner: profile.address.to_string(),
        address,
        assets: [sol, usdc],
    })
}
