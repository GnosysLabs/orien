//! A machine mining with `orien mine`, as Orien Wallet's Your rigs list
//! shows it: paired once with the account's code (`--pair`), then
//! reporting its name, speed and this hour's shares every five seconds to
//! orien.network. Its rewards still come from the network, by address;
//! these reports are only for the list.
//!
//! Requests go through the system's curl, as `orien update` does, in the
//! background, so a slow or missing connection never slows mining.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const API: &str = "https://orien.network/api/market/rigs";
/// How often a rig reports.
const EVERY: Duration = Duration::from_secs(5);

#[derive(Serialize, Deserialize, Clone)]
pub struct Paired {
    pub rig: String,
    pub secret: String,
    pub name: String,
}

/// This machine's name, as the system calls it.
pub fn hostname() -> String {
    let named = std::env::var("HOSTNAME").or_else(|_| std::env::var("COMPUTERNAME")).ok().filter(|n| !n.trim().is_empty());
    named
        .or_else(|| {
            Command::new("hostname")
                .output()
                .ok()
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|n| n.trim().trim_end_matches(".local").to_string())
                .filter(|n| !n.is_empty())
        })
        .unwrap_or_else(|| "rig".into())
}

fn file(name: &str) -> PathBuf {
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    crate::orien_home().join("rigs").join(format!("{safe}.json"))
}

/// The pairing this machine keeps under `name`, if it was paired.
pub fn saved(name: &str) -> Option<Paired> {
    serde_json::from_slice(&std::fs::read(file(name)).ok()?).ok()
}

/// A JSON POST through curl; the server's own words when it says no.
fn post(path: &str, body: &Value) -> Result<Value> {
    let mut child = Command::new("curl")
        .args(["-sS", "--max-time", "20", "-H", "content-type: application/json", "--data-binary", "@-"])
        .arg(format!("{API}{path}"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("cannot run curl, which rig reports need")?;
    use std::io::Write;
    child.stdin.take().expect("piped").write_all(body.to_string().as_bytes())?;
    let out = child.wait_with_output()?;
    if !out.status.success() {
        bail!("could not reach orien.network: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    let answer: Value = serde_json::from_slice(&out.stdout).context("orien.network gave an answer this version doesn't understand")?;
    if let Some(error) = answer["error"].as_str() {
        bail!("{error}");
    }
    Ok(answer)
}

/// Joins the account whose pairing code this is, as `name`, and keeps the
/// pairing for next time.
pub fn pair(code: &str, name: &str) -> Result<Paired> {
    let answer = post("/join", &json!({ "code": code, "name": name }))?;
    let paired = Paired {
        rig: answer["rig"].as_str().context("no rig in the answer")?.to_string(),
        secret: answer["secret"].as_str().context("no secret in the answer")?.to_string(),
        name: name.to_string(),
    };
    let path = file(name);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    orien_net::store::write_replacing(&path, &serde_json::to_vec(&paired)?, true).context("could not save the pairing")?;
    Ok(paired)
}

fn system() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// Reports a mining rig's state now and then, without ever waiting on the
/// network itself.
pub struct Reporter {
    paired: Paired,
    address: String,
    threads: usize,
    last: Option<Instant>,
    /// This epoch, and the shares validators took in it so far.
    epoch: u64,
    taken: u64,
    warned: bool,
}

impl Reporter {
    pub fn new(paired: Paired, address: String, threads: usize) -> Reporter {
        Reporter { paired, address, threads, last: None, epoch: 0, taken: 0, warned: false }
    }

    /// A new epoch began: its shares are counted from none.
    pub fn epoch(&mut self, epoch: u64) {
        self.epoch = epoch;
        self.taken = 0;
    }

    /// After a round of mining, with the shares validators took in it:
    /// reports if it's time.
    pub fn round(&mut self, tries_per_second: f64, taken: u64) {
        self.taken += taken;
        if self.last.is_some_and(|at| at.elapsed() < EVERY) {
            return;
        }
        self.last = Some(Instant::now());
        let body = json!({
            "rig": self.paired.rig, "secret": self.paired.secret, "mining": true,
            "tries_per_second": tries_per_second, "threads": self.threads,
            "epoch": self.epoch, "shares": self.taken,
            "address": self.address, "version": env!("CARGO_PKG_VERSION"), "system": system(),
            "machine": orien_net::machine::tag(),
        });
        let warned = self.warned;
        self.warned = true;
        std::thread::spawn(move || {
            if let Err(error) = post("/report", &body)
                && !warned
            {
                eprintln!("  (Your rigs in Orien Wallet isn't updated: {error})");
            }
        });
    }
}
