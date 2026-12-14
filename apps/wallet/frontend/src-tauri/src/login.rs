//! Opening at login, the same way Wallet 1.x does, so an updated copy keeps
//! the person's existing login item and never adds a second one: a Mac login
//! item (System Settings > Login Items) for Orien Wallet, and the autostart
//! entry named after the app on Windows and Linux. The marker files are 1.x's.
use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

/// The argument the login start passes, to start with no window.
pub const QUIET: &str = "--background";

pub fn enabled(app: &AppHandle) -> Option<bool> {
    // A test build never opens at login (and must not report the real
    // wallet's login item as its own).
    if crate::profile::TEST_ID.is_some() {
        return Some(false);
    }
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        Some(mac::is_login_item())
    }
    #[cfg(not(target_os = "macos"))]
    app.autolaunch().is_enabled().ok()
}

pub fn set(app: &AppHandle, on: bool) -> Result<(), ()> {
    if crate::profile::TEST_ID.is_some() {
        return Err(());
    }
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        if on {
            mac::open_at_login().then_some(()).ok_or(())
        } else {
            mac::stop_opening_at_login()
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let launch = app.autolaunch();
        if on { launch.enable() } else { launch.disable() }.map_err(|_| ())
    }
}

/// Whether this launch came from logging in: no window then.
pub fn started_at_login() -> bool {
    let quiet = std::env::args().any(|arg| arg == QUIET);
    #[cfg(target_os = "macos")]
    let quiet = quiet || mac::opened_at_login();
    quiet
}

/// Opening at login is set up once, the first time the app runs, and after
/// that left as the person has it. A copy that Wallet 1.x already set up has
/// both markers, so nothing changes.
pub fn first_run(app: &AppHandle) {
    if crate::profile::TEST_ID.is_some() {
        return;
    }
    let Ok(dir) = crate::folder(app) else { return };
    let marker = dir.join("starts-at-login");
    #[cfg(target_os = "macos")]
    {
        // Newer Macs open the app at login their own way, which names it
        // "Orien Wallet" (the older way named the developer).
        let moved = dir.join("opens-at-login");
        if !moved.exists() && mac::open_at_login() {
            if marker.exists() {
                let _ = app.autolaunch().disable();
            }
            let _ = std::fs::write(&marker, b"");
            let _ = std::fs::write(moved, b"");
        }
    }
    if !marker.exists() && app.autolaunch().enable().is_ok() {
        let _ = std::fs::write(marker, b"");
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use objc2::runtime::AnyClass;
    use objc2_foundation::NSAppleEventManager;
    use objc2_service_management::SMAppService;

    pub fn open_at_login() -> bool {
        if AnyClass::get(c"SMAppService").is_none() {
            return false;
        }
        // SAFETY: the class exists on this macOS, checked just above.
        let service = unsafe { SMAppService::mainAppService() };
        match unsafe { service.registerAndReturnError() } {
            Ok(()) => true,
            Err(error) => {
                error.code() == objc2_service_management::kSMErrorAlreadyRegistered as isize
            }
        }
    }

    pub fn is_login_item() -> bool {
        if AnyClass::get(c"SMAppService").is_none() {
            return false;
        }
        // SAFETY: the class exists on this macOS, checked just above.
        let service = unsafe { SMAppService::mainAppService() };
        let status = unsafe { service.status() };
        status == objc2_service_management::SMAppServiceStatus::Enabled
    }

    pub fn stop_opening_at_login() -> Result<(), ()> {
        if AnyClass::get(c"SMAppService").is_none() {
            return Ok(());
        }
        // SAFETY: the class exists on this macOS, checked just above.
        let service = unsafe { SMAppService::mainAppService() };
        unsafe { service.unregisterAndReturnError() }.map_err(|_| ())
    }

    /// Whether macOS opened the app as a login item: the "open" it sent says so.
    pub fn opened_at_login() -> bool {
        const PROPERTY_DATA: u32 = u32::from_be_bytes(*b"prdt");
        const LOGIN_ITEM: u32 = u32::from_be_bytes(*b"lgit");
        NSAppleEventManager::sharedAppleEventManager()
            .currentAppleEvent()
            .and_then(|event| event.paramDescriptorForKeyword(PROPERTY_DATA))
            .is_some_and(|data| data.enumCodeValue() == LOGIN_ITEM)
    }
}
