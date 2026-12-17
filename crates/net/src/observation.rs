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
    wallet_reply(address, network, wait).ok()
}

/// Diagnostic labels describe what the observer saw. A reset alone cannot
/// distinguish a firewall from a busy validator or a process that exited.
/// Never include a remote error string in an observer log.
pub fn wallet_reply(address: &str, network: &Hash32, wait: Duration) -> Result<u64, &'static str> {
    use std::io::ErrorKind::*;
    match rpc(address, &Request::Info, wait) {
        Ok(Response::Info(info)) if info.network == *network => Ok(info.epoch),
        Ok(Response::Info(_)) => Err("wrong_network"),
        Ok(_) => Err("unexpected_reply"),
        Err(e) => Err(match e.kind() {
            ConnectionRefused => "refused",
            ConnectionReset => "reset",
            UnexpectedEof | BrokenPipe | ConnectionAborted => "closed",
            TimedOut | WouldBlock => "timeout",
            HostUnreachable | NetworkUnreachable => "unreachable",
            InvalidData => "invalid_reply",
            _ => "io_error",
        }),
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
