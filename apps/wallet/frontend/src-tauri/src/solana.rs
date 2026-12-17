//! Use only the public Solana address cached by Orien. Never derive a key.
use crate::{
    Result,
    activity::{Direction, Kind},
    money,
    profile::{Profile, Row},
};
use orien_swap::solana::{self, Solana, history::Movement};
use serde::Serialize;

#[derive(Serialize)]
pub struct Assets {
    owner: String,
    address: String,
    assets: [Asset; 2],
}

#[derive(Serialize)]
struct Asset {
    unit: &'static str,
    balance: Option<String>,
    entries: Vec<Row>,
    incomplete: bool,
    next: Option<String>,
}

impl Asset {
    fn push(
        &mut self,
        amount: i128,
        peer: Option<String>,
        time: u64,
        finalized: bool,
        signature: &str,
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
            note: None,
            finalized: Some(finalized),
        });
    }
}

pub fn read(profile: Profile) -> Result<Assets> {
    let raw = profile.solana_address().ok_or("no-address")?;
    let owner = solana::address(&raw).map_err(|_| "no-address")?;
    let network = Solana::mainnet();
    let mint = solana::address(network.usdc).map_err(|_| "network")?;
    let mut sol = Asset {
        unit: "SOL",
        entries: vec![],
        incomplete: true,
        next: None,
        balance: network
            .shown_balance(&owner)
            .ok()
            .map(|v| money::show(v.into())),
    };
    let mut usdc = Asset {
        unit: "USDC",
        entries: vec![],
        incomplete: true,
        next: None,
        balance: network
            .token_balance(&owner, &mint)
            .ok()
            .map(|v| money::show(i128::from(v) * 1000)),
    };
    if let Ok(history) = network.recent_history(&owner, &mint) {
        sol.next = history.next.clone();
        usdc.next = history.next;
        sol.incomplete = history.incomplete;
        usdc.incomplete = history.incomplete;
        for item in history.entries {
            if item.failed {
                continue;
            }
            let Some(time) = item.time else { continue };
            match item.movement {
                Some(Movement::Sol { units, peer }) => {
                    sol.push(units, Some(peer), time, item.finalized, &item.signature)
                }
                Some(Movement::Token { units }) => {
                    usdc.push(units * 1000, None, time, item.finalized, &item.signature)
                }
                Some(Movement::PoolSwap { sol: units, token }) => {
                    sol.push(units, None, time, item.finalized, &item.signature);
                    usdc.push(token * 1000, None, time, item.finalized, &item.signature);
                }
                None => {}
            }
        }
    }
    Ok(Assets {
        owner: profile.address.to_string(),
        address: raw,
        assets: [sol, usdc],
    })
}
