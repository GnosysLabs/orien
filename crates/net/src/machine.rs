//! An anonymous tag for this computer, the same from Orien Wallet and from
//! `orien`, so Your rigs can show one machine once even when both report
//! for it. It's a hash of the system's own machine id: nothing about the
//! computer can be read back from it.

/// The tag, or None where the system has no machine id to give. Worked out
/// once: on Macs and Windows it asks the system each time otherwise.
pub fn tag() -> Option<String> {
    static TAG: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    TAG.get_or_init(work_out).clone()
}

fn work_out() -> Option<String> {
    let id = system_id()?;
    let id = id.trim();
    if id.is_empty() {
        return None;
    }
    let hash = blake3::hash(format!("orien-machine:{id}").as_bytes());
    Some(hex::encode(&hash.as_bytes()[..16]))
}

#[cfg(target_os = "linux")]
fn system_id() -> Option<String> {
    ["/etc/machine-id", "/var/lib/dbus/machine-id"].iter().find_map(|path| std::fs::read_to_string(path).ok())
}

#[cfg(target_os = "macos")]
fn system_id() -> Option<String> {
    let out = std::process::Command::new("/usr/sbin/ioreg").args(["-rd1", "-c", "IOPlatformExpertDevice"]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().find(|l| l.contains("\"IOPlatformUUID\""))?;
    Some(line.rsplit('"').nth(1)?.to_string())
}

#[cfg(target_os = "windows")]
fn system_id() -> Option<String> {
    use std::os::windows::process::CommandExt;
    // No console window flashing up from the wallet.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("reg")
        .args(["query", r"HKLM\SOFTWARE\Microsoft\Cryptography", "/v", "MachineGuid"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().find(|l| l.contains("MachineGuid"))?;
    Some(line.split_whitespace().last()?.to_string())
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn system_id() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_tag_is_steady_and_short() {
        if let Some(tag) = super::tag() {
            assert_eq!(tag.len(), 32);
            assert_eq!(Some(tag), super::tag());
        }
    }
}
