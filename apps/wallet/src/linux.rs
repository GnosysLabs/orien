//! On Linux, an AppImage that is simply double-clicked has no app entry, so
//! the desktop shows a generic icon for its window and lists it nowhere.
//! Each time it starts, the app writes its entry and icon into the user's
//! own folders, pointing at wherever the AppImage is now, so they follow it
//! when it moves or updates itself.

use std::fs;
use std::path::PathBuf;

const ICON_128: &[u8] = include_bytes!("../icons/128x128.png");
const ICON_256: &[u8] = include_bytes!("../icons/128x128@2x.png");

pub fn register_appimage() {
    let (Some(appimage), Some(home)) = (std::env::var_os("APPIMAGE"), std::env::var_os("HOME")) else {
        return;
    };
    let share = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(&home).join(".local/share"));
    let icons = share.join("icons/hicolor");
    for (size, bytes) in [("128x128", ICON_128), ("256x256", ICON_256)] {
        let dir = icons.join(size).join("apps");
        if fs::create_dir_all(&dir).is_ok() {
            let _ = fs::write(dir.join("orien-wallet.png"), bytes);
        }
    }
    let exec = appimage.to_string_lossy().replace('"', "\\\"");
    let entry = |hidden: bool| {
        format!(
            "[Desktop Entry]\nType=Application\nName=Orien Wallet\nComment=Send and receive ORN\nExec=\"{exec}\"\n\
             Icon=orien-wallet\nStartupWMClass=orien-wallet\nCategories=Office;Finance;\nTerminal=false\n{}",
            if hidden { "NoDisplay=true\n" } else { "" }
        )
    };
    let applications = share.join("applications");
    if fs::create_dir_all(&applications).is_ok() {
        // The window is matched by its program name on X11, and on Wayland
        // by its app id, which may be the app's identifier instead. The
        // second entry is hidden, so the menu lists Orien once.
        let _ = fs::write(applications.join("orien-wallet.desktop"), entry(false));
        let _ = fs::write(applications.join("network.orien.wallet.desktop"), entry(true));
    }
}

/// Opening Orien Wallet while an older copy still runs (in the tray, with
/// its window closed) used to show that older copy, even when the person
/// had just downloaded a fixed one. This one ends it and starts instead
/// when the running copy is another AppImage file, or an older version of
/// this same file (replaced since it started). Opening the same copy again
/// still shows the one running.
pub fn take_over_older_copy() {
    let Some(mine) = std::env::var_os("APPIMAGE").map(PathBuf::from) else { return };
    take_over("orien-wallet", &mine);
}

fn take_over(program: &str, mine: &PathBuf) {
    let changed = fs::metadata(mine).and_then(|m| m.modified()).ok();
    let me = std::process::id();
    let Ok(entries) = fs::read_dir("/proc") else { return };
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|p| p.parse::<u32>().ok()) else { continue };
        if pid == me || fs::read_to_string(format!("/proc/{pid}/comm")).map(|c| c.trim().to_string()).ok().as_deref() != Some(program) {
            continue;
        }
        let Ok(environ) = fs::read(format!("/proc/{pid}/environ")) else { continue };
        let theirs = environ
            .split(|b| *b == 0)
            .find_map(|var| var.strip_prefix(b"APPIMAGE="))
            .map(|path| PathBuf::from(String::from_utf8_lossy(path).into_owned()));
        let older = match &theirs {
            Some(theirs) if theirs != mine => true,
            // The same file: older if it was replaced after that copy started.
            _ => match (changed, started(pid)) {
                (Some(changed), Some(started)) => changed > started,
                _ => false,
            },
        };
        if !older {
            continue;
        }
        let _ = std::process::Command::new("kill").arg(pid.to_string()).status();
        for _ in 0..30 {
            if !PathBuf::from(format!("/proc/{pid}")).exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        if PathBuf::from(format!("/proc/{pid}")).exists() {
            let _ = std::process::Command::new("kill").args(["-9", &pid.to_string()]).status();
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    }
}

/// When a process started, from the system's boot time and its start in
/// clock ticks (100 a second on Linux).
fn started(pid: u32) -> Option<std::time::SystemTime> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name in brackets may hold spaces: count fields after it.
    let after = &stat[stat.rfind(')')? + 2..];
    let ticks: u64 = after.split_whitespace().nth(19)?.parse().ok()?;
    let boot: u64 = fs::read_to_string("/proc/stat").ok()?.lines().find_map(|l| l.strip_prefix("btime ")?.trim().parse().ok())?;
    Some(std::time::UNIX_EPOCH + std::time::Duration::from_millis(boot * 1000 + ticks * 10))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    /// A stand-in copy: `sleep` under the app's kind of name, as an AppImage.
    fn copy(dir: &std::path::Path, appimage: &std::path::Path) -> std::process::Child {
        let dir = dir.join(appimage.file_stem().unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("orien-wtest");
        std::fs::copy("/bin/sleep", &program).unwrap();
        Command::new(&program).arg("60").env("APPIMAGE", appimage).stdout(Stdio::null()).spawn().unwrap()
    }

    fn alive(child: &mut std::process::Child) -> bool {
        child.try_wait().unwrap().is_none()
    }

    #[test]
    fn a_newer_copy_takes_over_from_an_older_one() {
        let dir = std::env::temp_dir().join(format!("orien-takeover-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (old, new) = (dir.join("old.AppImage"), dir.join("new.AppImage"));
        std::fs::write(&old, b"old").unwrap();
        std::fs::write(&new, b"new").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        // The same copy opened again: the running one stays.
        let mut same = copy(&dir, &new);
        std::thread::sleep(std::time::Duration::from_millis(300));
        super::take_over("orien-wtest", &new);
        assert!(alive(&mut same), "the same copy, unchanged, keeps running");
        // Another file: it gives way.
        let mut other = copy(&dir, &old);
        std::thread::sleep(std::time::Duration::from_millis(300));
        super::take_over("orien-wtest", &new);
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(!alive(&mut other), "a copy from another file gives way");
        assert!(alive(&mut same));
        // The same file, replaced since the copy started: it gives way.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(&new, b"newer").unwrap();
        super::take_over("orien-wtest", &new);
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(!alive(&mut same), "a copy of a file replaced since gives way");
        let _ = std::fs::remove_dir_all(&dir);
        let _: PathBuf = dir;
    }
}
