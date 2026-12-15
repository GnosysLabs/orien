//! Keep a public last observation apart from the signed outbox. A read may
//! finish after another send. It must never rewrite or remove the signed bytes.
use super::*;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub(super) enum Outcome {
    Unknown,
    Pending,
    Confirmed,
    Failed,
    Replaced(String),
    // Finalized sender nonce advanced. This does not identify which payment won.
    NonceUsed,
}
impl Outcome {
    fn resolved(&self) -> bool {
        !matches!(self, Self::Pending | Self::Unknown)
    }
    fn label(&self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::Pending => "Pending",
            Self::Confirmed => "Confirmed",
            Self::Failed => "Failed",
            Self::Replaced(_) => "Replaced",
            Self::NonceUsed => "NonceUsed",
        }
    }
}

#[derive(Deserialize, Serialize)]
struct Observation {
    hash: String,
    outcome: Outcome,
    time: u64,
}

static OBSERVATIONS: Mutex<()> = Mutex::new(());

pub(super) struct Checked {
    pub view: Value,
    pub wire: String,
    pub retry: bool,
    resolved: bool,
}

fn observe(path: &Path, view: &mut Value, live: Result<Outcome>) -> Result<(bool, bool)> {
    let hash = view["hash"].as_str().ok_or(RECORD)?.to_owned();
    let _lock = OBSERVATIONS.lock().map_err(|_| RECORD)?;
    let file = path.with_extension("observed");
    let previous = fs::read(&file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Observation>(&bytes).ok())
        .filter(|o| o.hash == hash && o.outcome.resolved());

    // Never grant permission on cached evidence alone, including after restart.
    let resolved = live.as_ref().is_ok_and(Outcome::resolved);
    let retry = previous.is_none() && matches!(live, Ok(Outcome::Unknown));
    let (outcome, stale, at) = match live {
        Ok(state) if state.resolved() => {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            if previous.as_ref().is_none_or(|o| o.outcome != state) {
                let record = Observation {
                    hash,
                    outcome: state.clone(),
                    time: now,
                };
                write_replacing(
                    &file,
                    &serde_json::to_vec(&record).map_err(|_| RECORD)?,
                    true,
                )
                .map_err(|_| RECORD)?;
            }
            (state, false, Some(now))
        }
        _ if previous.is_some() => {
            let prior = previous.ok_or(RECORD)?;
            (prior.outcome, true, Some(prior.time))
        }
        Ok(state) => (state, false, None),
        Err(_) => (Outcome::Unknown, true, None),
    };
    view["status"] = json!(outcome.label());
    view["stale"] = json!(stale);
    view["observedAt"] = json!(at);
    view["canRetry"] = json!(retry);
    if let Outcome::Replaced(other) = outcome {
        view["replacedBy"] = json!(other);
    }
    Ok((resolved, retry))
}

pub(super) fn inspect(path: &Path, chain: u64, owner: &Addresses) -> Result<Option<Checked>> {
    let raw = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(RECORD.into()),
    };
    let mut view: Value = serde_json::from_slice(&raw).map_err(|_| RECORD)?;
    let Some(Value::String(wire)) = view.as_object_mut().ok_or(RECORD)?.remove("wire") else {
        return Err(RECORD.into());
    };
    let hash = view["hash"].as_str().ok_or(RECORD)?;
    let bytes = hex::decode(&wire).map_err(|_| RECORD)?;
    let live = if chain == 0 {
        btc::status(hash, &bytes, &owner.bitcoin)
    } else {
        evm::network(chain)?.status(hash, &bytes, &owner.evm)
    };
    if live.as_ref().err().map(String::as_str) == Some(RECORD) {
        return Err(RECORD.into());
    }
    let (resolved, retry) = observe(path, &mut view, live)?;
    Ok(Some(Checked {
        view,
        wire,
        retry,
        resolved,
    }))
}

pub(super) fn ready(path: &Path, chain: u64, owner: &Addresses) -> Result<Value> {
    let Some(last) = inspect(path, chain, owner)? else {
        return Ok(Value::Null);
    };
    ensure!(
        last.resolved,
        "Check the previous payment on this network before sending again."
    );
    Ok(last.view)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_evidence_cannot_authorize_new_sends_or_retries() {
        let dir = std::env::temp_dir().join(format!("orien-observed-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("0");
        let read = |hash, result| {
            let mut view = json!({"hash":hash});
            let flags = observe(&path, &mut view, result).unwrap();
            (flags, view)
        };
        assert_eq!(read("a", Err(OFFLINE.into())).0, (false, false));
        assert_eq!(read("a", Ok(Outcome::Unknown)).0, (false, true));
        assert_eq!(read("a", Ok(Outcome::Pending)).0, (false, false));
        assert_eq!(read("a", Ok(Outcome::Confirmed)).0, (true, false));
        for result in [Err(OFFLINE.into()), Ok(Outcome::Unknown)] {
            let (flags, prior) = read("a", result);
            assert_eq!(flags, (false, false));
            assert_eq!(prior["status"], "Confirmed");
            assert_eq!(prior["stale"], true);
            assert!(prior["observedAt"].is_u64());
        }
        assert_eq!(read("b", Ok(Outcome::Unknown)).0, (false, true));
        let (flags, view) = read("b", Ok(Outcome::Replaced("c".into())));
        assert_eq!(flags, (true, false));
        assert_eq!(view["replacedBy"], "c");
        assert_eq!(read("d", Ok(Outcome::NonceUsed)).0, (true, false));
        fs::remove_dir_all(dir).unwrap();
    }
}
