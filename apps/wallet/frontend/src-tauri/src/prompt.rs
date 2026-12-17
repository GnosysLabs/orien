//! In-app prompts for wallet passwords and recovery words.
//!
//! Native code asks from a worker thread and waits. The desktop window polls
//! `password_prompt`, shows the prompt in the wallet's own design and sends
//! the answer back with `password_answer`. Only the main window can call
//! these commands (see `apps::wallet_only`), and an answer is accepted only
//! for a prompt that native code opened and is still waiting on.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, mpsc};
use std::time::Duration;
use zeroize::Zeroizing;

#[cfg(desktop)]
pub mod backup;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Kind {
    /// A masked wallet password.
    Password,
    /// The 24 recovery words, to restore a wallet.
    Words,
    /// The account number belongs to the native backup, never to the save request.
    Backup {
        #[serde(skip)]
        account: u32,
    },
}

#[derive(Clone, Debug, Serialize)]
pub struct Prompt {
    id: u64,
    #[serde(flatten)]
    kind: Kind,
    title: String,
    detail: String,
    /// Offer to remember the password for ORN payments.
    remember: bool,
    words: Vec<String>,
}

pub struct Answer {
    pub secret: Zeroizing<String>,
    pub remember: bool,
}

struct Waiting {
    prompt: Prompt,
    reply: mpsc::SyncSender<Answer>,
}

static NEXT: AtomicU64 = AtomicU64::new(1);
static OPEN: Mutex<BTreeMap<u64, Waiting>> = Mutex::new(BTreeMap::new());
static CHANGED: Condvar = Condvar::new();

// Nobody answering for this long means the window went away.
const PATIENCE: Duration = Duration::from_secs(15 * 60);
const POLL: Duration = Duration::from_secs(25);

fn open() -> std::sync::MutexGuard<'static, BTreeMap<u64, Waiting>> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Blocks the calling worker thread until the person answers or cancels.
/// Never call this on the main thread: the answer arrives through it.
pub fn ask(
    kind: Kind,
    title: &str,
    detail: String,
    remember: bool,
    words: Vec<String>,
) -> Result<Answer, &'static str> {
    let (reply, answer) = mpsc::sync_channel(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let prompt = Prompt {
        id,
        kind,
        title: title.into(),
        detail,
        remember,
        words,
    };
    open().insert(id, Waiting { prompt, reply });
    CHANGED.notify_all();
    let result = answer.recv_timeout(PATIENCE);
    if open().remove(&id).is_some() {
        CHANGED.notify_all();
    }
    result.map_err(|_| "cancelled")
}

/// The oldest prompt after `after` that is still waiting, if one opens
/// within a short poll. The window asks again with the same `after` when
/// this returns nothing, and with the shown id once it has a prompt.
#[tauri::command]
pub async fn password_prompt(after: u64) -> Option<Prompt> {
    tauri::async_runtime::spawn_blocking(move || {
        let guard = open();
        let (guard, _) = CHANGED
            .wait_timeout_while(guard, POLL, |open| {
                open.range(after + 1..).next().is_none()
            })
            .unwrap_or_else(|e| e.into_inner());
        guard.range(after + 1..).next().map(|(_, w)| w.prompt.clone())
    })
    .await
    .ok()
    .flatten()
}

/// Ids of prompts still waiting, so the window can drop ones that timed out.
#[tauri::command]
pub fn password_waiting() -> Vec<u64> {
    open().keys().copied().collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    secret: String,
    #[serde(default)]
    remember: bool,
}

/// `reply` is None when the person cancels.
#[tauri::command]
pub fn password_answer(id: u64, reply: Option<Reply>) -> Result<(), &'static str> {
    let reply = reply.map(|r| (Zeroizing::new(r.secret), r.remember));
    let Some(waiting) = open().remove(&id) else {
        return Err("expired");
    };
    CHANGED.notify_all();
    let Some((secret, remember)) = reply else {
        return Ok(()); // Dropping the sender cancels the waiting caller.
    };
    let empty_ok = matches!(waiting.prompt.kind, Kind::Backup { .. });
    if (!empty_ok && secret.trim().is_empty()) || secret.contains('\0') {
        return Ok(());
    }
    let _ = waiting.reply.send(Answer {
        secret,
        remember: remember && waiting.prompt.remember,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_reach_only_the_waiting_prompt() {
        let asker = std::thread::spawn(|| {
            ask(Kind::Password, "Wallet password", "x".into(), false, vec![])
                .map(|a| (a.secret.to_string(), a.remember))
        });
        let id = loop {
            if let Some(id) = password_waiting().into_iter().max() {
                break id;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(password_answer(id + 1000, None), Err("expired"));
        let reply = Reply {
            secret: "pw".into(),
            remember: true,
        };
        assert_eq!(password_answer(id, Some(reply)), Ok(()));
        // remember is ignored when the prompt did not offer it.
        assert_eq!(asker.join().unwrap(), Ok(("pw".into(), false)));
        assert_eq!(password_answer(id, None), Err("expired"));

        let asker = std::thread::spawn(|| {
            ask(Kind::Password, "Wallet password", "x".into(), true, vec![]).is_err()
        });
        let id = loop {
            if let Some(id) = password_waiting().into_iter().max() {
                break id;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(password_answer(id, None), Ok(()));
        assert!(asker.join().unwrap());
    }
}
