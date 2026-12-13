//! Debian installs the action with the application. Standalone Linux builds
//! offer a one-time, user-initiated install without elevating the wallet.
use crate::{Result, session};
use std::{
    fs,
    io::{self, Write},
    process::{Command, Stdio},
    sync::Mutex,
};

const DEST: &str = "/usr/share/polkit-1/actions/network.orien.wallet2.policy";
const POLICY: &[u8] = include_bytes!("../network.orien.wallet2.policy");
const INSTALL_FAILED: &str = "linux-auth-install";
static INSTALLING: Mutex<()> = Mutex::new(());

pub fn ready() -> Result<()> {
    match fs::metadata(DEST) {
        Ok(meta) if meta.is_file() => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Err("linux-auth"),
        _ => Err(INSTALL_FAILED),
    }
}

// Pass the compiled policy directly to install. No shell, user-controlled
// filename, writable staging file or webview-supplied policy content.
fn policy_input() -> io::Result<io::PipeReader> {
    const { assert!(POLICY.len() <= 4096) }
    let (input, mut writer) = io::pipe()?;
    writer.write_all(POLICY)?;
    Ok(input)
}

fn install(app: &tauri::AppHandle) -> Result<()> {
    let _guard = INSTALLING.try_lock().map_err(|_| INSTALL_FAILED)?;
    if tauri::is_dev() || cfg!(feature = "live") || session(app).open {
        return Err(INSTALL_FAILED);
    }
    match ready() {
        Err("linux-auth") => (),
        result => return result,
    }

    // Only the fixed install command gets administrative rights. pkexec must
    // use the desktop authentication agent and cannot read a password on stdin.
    let status = Command::new("/usr/bin/pkexec")
        .args([
            "--disable-internal-agent",
            "/usr/bin/install",
            "-m",
            "0644",
            "--",
            "/dev/stdin",
            DEST,
        ])
        .stdin(policy_input().map_err(|_| INSTALL_FAILED)?)
        .stdout(Stdio::null())
        .status()
        .map_err(|_| INSTALL_FAILED)?;
    if status.code() == Some(126) {
        return Err("linux-auth-cancelled");
    }
    if !status.success() || fs::read(DEST).ok().as_deref() != Some(POLICY) {
        return Err(INSTALL_FAILED);
    }
    Ok(())
}

#[tauri::command]
pub async fn install_linux_auth(app: tauri::AppHandle) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || install(&app))
        .await
        .map_err(|_| INSTALL_FAILED)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn standalone_installs_exactly_the_packaged_policy() {
        let dir = std::env::temp_dir().join(format!("orien-auth-{}", getrandom::u64().unwrap()));
        fs::create_dir(&dir).unwrap();
        let target = dir.join(Path::new(DEST).file_name().unwrap());
        let status = Command::new("/usr/bin/install")
            .args(["-m", "0644", "--", "/dev/stdin"])
            .arg(&target)
            .stdin(policy_input().unwrap())
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(fs::read(&target).unwrap(), POLICY);
        fs::remove_dir_all(dir).unwrap();
    }
}
