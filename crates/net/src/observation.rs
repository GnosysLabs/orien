//! Advisory wallet-style observations. Never consulted by the ledger or closer.
use crate::client::rpc;
use crate::wire::{Request, Response};
use orien_crypto::Hash32;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Duration;

/// A fresh connection, not a stream that survived a change to admission limits.
/// An answer from a lagging node still identifies the epoch it is serving.
pub fn wallet_epoch(address: &str, network: &Hash32, wait: Duration) -> Option<u64> {
    match rpc(address, &Request::Info, wait) {
        Ok(Response::Info(info)) if info.network == *network => Some(info.epoch),
        _ => None,
    }
}

#[derive(Serialize, Deserialize)]
pub struct Observation {
    pub network: String,
    pub epoch: u64,
    pub observed_at: u64,
    /// Omitted if not tested, null if no matching network answer.
    pub answers: BTreeMap<String, Option<u64>>,
}
