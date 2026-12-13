//! The user's always-awake preference and a running miner own independent
//! requests. Neither requires the window or any webview timer to stay alive.
use std::sync::Mutex;

#[cfg(windows)]
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    System::{
        Power::{
            PowerClearRequest, PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest,
        },
        SystemServices::POWER_REQUEST_CONTEXT_VERSION,
        Threading::{
            GetCurrentProcess, GetPriorityClass, HIGH_PRIORITY_CLASS,
            POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
            SetPriorityClass,
        },
    },
};

pub struct Awake {
    #[cfg(windows)]
    request: OwnedHandle,
    #[cfg(target_os = "linux")]
    _inhibitor: zbus::zvariant::OwnedFd,
    #[cfg(target_os = "macos")]
    child: std::process::Child,
}

impl Awake {
    #[cfg(windows)]
    pub fn acquire(reason: &str) -> Option<Self> {
        let mut text: Vec<u16> = reason.encode_utf16().chain([0]).collect();
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: text.as_mut_ptr(),
            },
        };
        // SAFETY: the reason is NUL-terminated and outlives PowerCreateRequest.
        // Each valid request handle has one owner, even if activation fails.
        unsafe {
            let handle = PowerCreateRequest(&context);
            if handle == INVALID_HANDLE_VALUE || handle.is_null() {
                return None;
            }
            let request = OwnedHandle::from_raw_handle(handle);
            if PowerSetRequest(handle, PowerRequestSystemRequired) == 0 {
                return None;
            }
            Some(Self { request })
        }
    }

    #[cfg(target_os = "linux")]
    pub fn acquire(reason: &str) -> Option<Self> {
        // logind releases this inhibitor when the last descriptor closes.
        let bus = zbus::blocking::Connection::system().ok()?;
        // A remote or restricted session may only have the idle permission.
        for what in ["idle:sleep", "idle"] {
            if let Ok(reply) = bus.call_method(
                Some("org.freedesktop.login1"),
                "/org/freedesktop/login1",
                Some("org.freedesktop.login1.Manager"),
                "Inhibit",
                &(what, "Orien Wallet", reason, "block"),
            ) {
                return Some(Self {
                    _inhibitor: reply.body().deserialize().ok()?,
                });
            }
        }
        None
    }

    #[cfg(target_os = "macos")]
    pub fn acquire(_reason: &str) -> Option<Self> {
        let child = std::process::Command::new("/usr/bin/caffeinate")
            .args(["-i", "-s", "-w", &std::process::id().to_string()])
            .spawn()
            .ok()?;
        Some(Self { child })
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        #[cfg(windows)]
        // SAFETY: this request was activated once and the handle is still open.
        unsafe {
            PowerClearRequest(self.request.as_raw_handle(), PowerRequestSystemRequired);
        }
        #[cfg(target_os = "macos")]
        {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[cfg(windows)]
struct HighPriority(u32);

#[cfg(windows)]
impl HighPriority {
    fn acquire() -> Option<Self> {
        // SAFETY: the process pseudo-handle always refers to this wallet.
        unsafe {
            let process = GetCurrentProcess();
            let previous = GetPriorityClass(process);
            if previous == 0 || SetPriorityClass(process, HIGH_PRIORITY_CLASS) == 0 {
                return None;
            }
            Some(Self(previous))
        }
    }
}

#[cfg(windows)]
impl Drop for HighPriority {
    fn drop(&mut self) {
        // SAFETY: restore the class read from this process, unless the user
        // changed it manually while we were mining.
        unsafe {
            let process = GetCurrentProcess();
            if GetPriorityClass(process) == HIGH_PRIORITY_CLASS {
                SetPriorityClass(process, self.0);
            }
        }
    }
}

static WARNING: Mutex<Option<&'static str>> = Mutex::new(None);

pub fn warning() -> Option<&'static str> {
    *WARNING.lock().unwrap_or_else(|p| p.into_inner())
}

pub struct Mining {
    _awake: Option<Awake>,
    #[cfg(windows)]
    _priority: Option<HighPriority>,
}

impl Mining {
    pub fn begin() -> Self {
        let awake = Awake::acquire("Mining ORN");
        #[cfg(windows)]
        let priority = HighPriority::acquire();
        let issue = match () {
            #[cfg(windows)]
            _ if priority.is_none() => Some("Windows couldn’t give the miner high priority."),
            _ if awake.is_none() => Some("Couldn’t prevent idle sleep while mining."),
            _ => None,
        };
        *WARNING.lock().unwrap_or_else(|p| p.into_inner()) = issue;
        Self {
            _awake: awake,
            #[cfg(windows)]
            _priority: priority,
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn mining_requests_high_priority_and_releases_it() {
        // Exercise only the test process. No wallet, network or mining.
        let class = || unsafe { GetPriorityClass(GetCurrentProcess()) };
        let before = class();
        let activity = Mining::begin();
        assert_eq!(warning(), None);
        assert_eq!(class(), HIGH_PRIORITY_CLASS);
        drop(activity);
        assert_eq!(class(), before);
    }
}
