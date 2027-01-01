//! The Orien wallet as a desktop app. The window is plain HTML in `ui/`;
//! everything that touches keys or the network happens here, in Rust,
//! through the same code the `orien` command uses.
//!
//! The wallet itself is the same file the `orien` command uses,
//! `~/.orien/wallet` (or `$ORIEN_HOME/wallet`), so the app and the command
//! line always agree. The app keeps its own things in its own folder (on a
//! Mac, `~/Library/Application Support/network.orien.wallet`): the network
//! file it was built with, how far it has followed the network, payment
//! history, contacts, and a note of any other wallet file the person chose.


mod activity;
#[cfg(mobile)]
mod image_export;
mod approval;
mod assets;
#[cfg(desktop)]
mod awake;
#[cfg(desktop)]
mod background;
mod board;
mod draft_media;
#[cfg(any(target_os = "ios", target_os = "android"))]
#[path = "../frontend/src-tauri/src/youtube.rs"]
mod youtube;
#[cfg(any(target_os = "ios", target_os = "android"))]
#[path = "../frontend/src-tauri/src/nexus_tools.rs"]
mod nexus_tools;
mod biometric;
#[cfg(any(target_os = "macos", target_os = "ios"))]
mod keychain;
mod browser;
mod contacts;
mod haptics;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(desktop)]
mod large_pages;
#[cfg(any(desktop, all(target_os = "android", not(android_play))))]
mod mining;
#[cfg(all(target_os = "android", not(android_play)))]
mod mine_guard;
mod money;
mod orders;
mod pair;
mod profile_link;
#[cfg(target_os = "ios")]
mod push;
#[cfg(target_os = "android")]
#[path = "push_android.rs"]
mod push;
#[cfg(desktop)]
mod extension;
#[cfg(desktop)]
mod firefox;
mod sitesignin;
#[cfg(desktop)]
mod miniapps;
#[cfg(desktop)]
mod exchanges;
/// The exchange chooser is on computers only: phones open no Exchange.
#[cfg(mobile)]
mod exchanges {
    #[tauri::command]
    pub fn exchanges_list() -> Result<Vec<()>, String> {
        Ok(Vec::new())
    }
    #[tauri::command]
    pub fn exchange_open() -> Result<(), String> {
        Err("Not on this device.".into())
    }
}
/// Mini apps are for computers only.
#[cfg(mobile)]
mod miniapps {
    #[tauri::command]
    pub fn apps_installed() -> Result<Vec<()>, String> {
        Ok(Vec::new())
    }
    #[tauri::command]
    pub fn app_open() -> Result<(), String> {
        Err("Apps open on computers.".into())
    }
    #[tauri::command]
    pub fn app_close() -> Result<(), String> {
        Ok(())
    }
    #[tauri::command]
    pub fn app_pay_answer() -> Result<(), String> {
        Ok(())
    }
    #[tauri::command]
    pub fn app_account_answer() -> Result<(), String> {
        Ok(())
    }
    #[tauri::command]
    pub fn app_board() -> Result<(), String> {
        Err("Apps are on computers.".into())
    }
    #[tauri::command]
    pub fn app_pop_out() -> Result<bool, String> {
        Err("Apps are on computers.".into())
    }
    #[tauri::command]
    pub fn app_focus_popped() -> bool {
        false
    }
    #[tauri::command]
    pub fn app_freshen() -> Result<bool, String> {
        Ok(false)
    }
    #[tauri::command]
    pub fn apps_sync() -> Result<bool, String> {
        Ok(false)
    }
    #[tauri::command]
    pub fn apps_sync_setting() -> Result<bool, String> {
        Ok(false)
    }
    #[tauri::command]
    pub fn app_data_pull() -> Result<(), String> {
        Ok(())
    }
    #[tauri::command]
    pub fn app_preview() -> Result<(), String> {
        Err("Apps are on computers.".into())
    }
    #[tauri::command]
    pub fn app_load_demo() -> Result<(), String> {
        Err("Apps are on computers.".into())
    }
    #[tauri::command]
    pub fn apps_discover() -> Result<(), String> {
        Err("Apps are on computers.".into())
    }
    #[tauri::command]
    pub fn app_add() -> Result<(), String> {
        Err("Apps are on computers.".into())
    }
    #[tauri::command]
    pub fn app_remove() -> Result<(), String> {
        Ok(())
    }
    #[tauri::command]
    pub fn app_report() -> Result<(), String> {
        Ok(())
    }
    #[tauri::command]
    pub fn developer_mode() -> Result<bool, String> {
        Ok(false)
    }
    #[tauri::command]
    pub fn app_load_folder() -> Result<(), String> {
        Err("Apps are on computers.".into())
    }
    #[tauri::command]
    pub fn app_widen() -> bool {
        false
    }
    #[tauri::command]
    pub fn app_order() -> Result<(), String> {
        Ok(())
    }
}
mod chains;
mod signin_slots;
mod portfolio;
mod solana_send;

/// iPhones: no "previous / next / done" bar above the keyboard. Web views
/// add it to every text box; apps don't have it.
#[cfg(target_os = "ios")]
mod keyboard {
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2::sel;

    unsafe extern "C-unwind" fn none(_this: &AnyObject, _cmd: Sel) -> *mut AnyObject {
        std::ptr::null_mut()
    }

    /// The app's web view: the keyboard makes it shorter, as an iPhone app's
    /// screen gets shorter, so the page always fits above the keyboard.
    static WEB: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    /// Follows the keyboard: each time it moves, the web view is resized to
    /// end at its top edge (full height again when it goes), and the page is
    /// told how much it covers (0 when down).
    pub fn follow(app: tauri::AppHandle) {
        use objc2_foundation::{NSNotification, NSNotificationCenter, NSValue};
        use objc2_ui_kit::{UIKeyboardFrameEndUserInfoKey, UIKeyboardWillChangeFrameNotification, UIKeyboardWillHideNotification};
        use tauri::Emitter;
        let center = NSNotificationCenter::defaultCenter();
        for (name, hide) in [(unsafe { UIKeyboardWillChangeFrameNotification }, false), (unsafe { UIKeyboardWillHideNotification }, true)] {
            let app = app.clone();
            let block = block2::RcBlock::new(move |note: std::ptr::NonNull<NSNotification>| {
                let note = unsafe { note.as_ref() };
                let top = if hide {
                    None
                } else {
                    note.userInfo()
                        .and_then(|info| info.objectForKey(unsafe { UIKeyboardFrameEndUserInfoKey }))
                        .and_then(|value| value.downcast::<NSValue>().ok())
                        .map(|value| unsafe { objc2_ui_kit::NSValueUIGeometryExtensions::CGRectValue(&*value) }.origin.y)
                };
                let covered = fit(top);
                let _ = app.emit("keyboard", covered);
            });
            let observer = unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block) };
            std::mem::forget(observer);
        }
    }

    /// Makes the web view end at `top` (in screen points), or fill its place
    /// when None. Returns how many points the keyboard covers.
    fn fit(top: Option<f64>) -> f64 {
        use objc2::msg_send;
        use objc2_core_foundation::CGRect;
        let web = WEB.load(std::sync::atomic::Ordering::Relaxed) as *mut AnyObject;
        if web.is_null() {
            return 0.0;
        }
        unsafe {
            let holder: *mut AnyObject = msg_send![web, superview];
            if holder.is_null() {
                return 0.0;
            }
            let room: CGRect = msg_send![holder, bounds];
            let covered = top.map(|top| (room.size.height - top).max(0.0)).unwrap_or(0.0);
            let mut frame = room;
            frame.size.height = room.size.height - covered;
            let _: () = msg_send![web, setFrame: frame];
            covered
        }
    }

    /// Holds the web view still and takes the keyboard away from it: left to
    /// itself it pads and slides the page for the keyboard, which fights the
    /// app fitting itself above it (the page jumps and jitters). Without
    /// that, the web view is simply made shorter, and nothing else moves.
    pub fn hold_still(window: &tauri::WebviewWindow) {
        let _ = window.with_webview(|webview| unsafe {
            use objc2::msg_send;
            use objc2_foundation::NSNotificationCenter;
            let web = webview.inner() as *mut AnyObject;
            if web.is_null() {
                return;
            }
            let scroll: *mut AnyObject = msg_send![web, scrollView];
            if !scroll.is_null() {
                let _: () = msg_send![scroll, setScrollEnabled: false];
                let _: () = msg_send![scroll, setBounces: false];
                // UIScrollViewContentInsetAdjustmentNever
                let _: () = msg_send![scroll, setContentInsetAdjustmentBehavior: 2isize];
            }
            let center = NSNotificationCenter::defaultCenter();
            for name in [
                objc2_ui_kit::UIKeyboardWillShowNotification,
                objc2_ui_kit::UIKeyboardDidShowNotification,
                objc2_ui_kit::UIKeyboardWillHideNotification,
                objc2_ui_kit::UIKeyboardDidHideNotification,
                objc2_ui_kit::UIKeyboardWillChangeFrameNotification,
                objc2_ui_kit::UIKeyboardDidChangeFrameNotification,
            ] {
                let _: () = msg_send![&*center, removeObserver: web, name: name, object: std::ptr::null_mut::<AnyObject>()];
            }
            // Behind the web view, the app's own colour (#1b1c1f), so the
            // moment the keyboard is still rising shows no black band.
            let holder: *mut AnyObject = msg_send![web, superview];
            let color: *mut AnyObject = msg_send![objc2::class!(UIColor), colorWithRed: 27.0f64 / 255.0, green: 28.0f64 / 255.0, blue: 31.0f64 / 255.0, alpha: 1.0f64];
            if !holder.is_null() {
                let _: () = msg_send![holder, setBackgroundColor: color];
            }
            // The scroll view's own colour too (black by default), for any
            // moment it shows past the page.
            if !scroll.is_null() {
                let _: () = msg_send![scroll, setBackgroundColor: color];
            }
            let _: () = msg_send![web, setOpaque: false];
            let _: () = msg_send![web, setBackgroundColor: color];
            SCROLL.store(scroll as usize, std::sync::atomic::Ordering::Relaxed);
            pin_page();
            WEB.store(web as usize, std::sync::atomic::Ordering::Relaxed);
            // OrienTube's picture in picture (gen/apple/Sources/orien-wallet/Pip.m).
            if let Some(pip) = AnyClass::get(c"OrienPip") {
                let _: () = msg_send![pip, attach: web];
            }
        });
    }

    /// The app's web view's scroll view: its page is pinned at the top.
    static SCROLL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    static SET_OFFSET: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    static SET_OFFSET_ANIMATED: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

    type SetOffset = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, objc2_core_foundation::CGPoint);
    type SetOffsetAnimated = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, objc2_core_foundation::CGPoint, objc2::runtime::Bool);

    /// The point the app's page is moved to: always the top. iOS moves it
    /// to show a tapped box (the dark band above), but the page never
    /// needs moving: it fits above the keyboard and screens scroll inside.
    fn pinned(this: *mut AnyObject, point: objc2_core_foundation::CGPoint) -> objc2_core_foundation::CGPoint {
        if this as usize == SCROLL.load(std::sync::atomic::Ordering::Relaxed) {
            objc2_core_foundation::CGPoint { x: 0.0, y: 0.0 }
        } else {
            point
        }
    }

    unsafe extern "C-unwind" fn set_offset(this: *mut AnyObject, cmd: Sel, point: objc2_core_foundation::CGPoint) {
        if let Some(&original) = SET_OFFSET.get() {
            let original = unsafe { std::mem::transmute::<usize, SetOffset>(original) };
            unsafe { original(this, cmd, pinned(this, point)) }
        }
    }

    unsafe extern "C-unwind" fn set_offset_animated(this: *mut AnyObject, cmd: Sel, point: objc2_core_foundation::CGPoint, animated: objc2::runtime::Bool) {
        if let Some(&original) = SET_OFFSET_ANIMATED.get() {
            let original = unsafe { std::mem::transmute::<usize, SetOffsetAnimated>(original) };
            unsafe { original(this, cmd, pinned(this, point), animated) }
        }
    }

    /// Replaces the web view's scroll view's offset setters (on its own class
    /// only, never UIScrollView's) with ones that keep the app's page at the
    /// top. Other scroll views pass straight through.
    fn pin_page() {
        let Some(class) = AnyClass::get(c"WKScrollView") else { return };
        let class = class as *const AnyClass as *mut AnyClass;
        unsafe {
            let plain = std::mem::transmute::<SetOffset, Imp>(set_offset);
            let animated = std::mem::transmute::<SetOffsetAnimated, Imp>(set_offset_animated);
            for (selector, replacement, keep, types) in [
                (sel!(setContentOffset:), plain, &SET_OFFSET, c"v@:{CGPoint=dd}"),
                (sel!(setContentOffset:animated:), animated, &SET_OFFSET_ANIMATED, c"v@:{CGPoint=dd}B"),
            ] {
                if keep.get().is_some() {
                    continue;
                }
                let method = objc2::ffi::class_getInstanceMethod(class, selector);
                if method.is_null() {
                    continue;
                }
                let original = objc2::ffi::method_getImplementation(method);
                let Some(original) = original else { continue };
                let _ = keep.set(original as usize);
                // An override of its own on WKScrollView, so UIScrollView's
                // stays as it is; or WKScrollView's own, replaced.
                if !objc2::ffi::class_addMethod(class, selector, replacement, types.as_ptr()).as_bool() {
                    objc2::ffi::method_setImplementation(method as *mut _, replacement);
                }
            }
        }
    }

    /// Sets the colour behind and around the web view, for the theme.
    /// Opens the share sheet for `text` and, when given, a picture (PNG).
    /// The web view's own share opens as a small panel pinned to the side
    /// and cut off by the screen's edge; iPhones get the usual sheet from
    /// the bottom this way.
    pub fn share(text: &str, png: Option<&[u8]>) {
        share_file(text, png, "Orien address.png");
    }

    pub fn share_file(text: &str, image: Option<&[u8]>, name: &str) {
        use objc2::{class, msg_send};
        use objc2_foundation::NSString;
        let web = WEB.load(std::sync::atomic::Ordering::Relaxed) as *mut AnyObject;
        if web.is_null() {
            return;
        }
        // SAFETY: plain UIKit calls on the main thread with live objects;
        // the controller made here is released once presented.
        unsafe {
            let window: *mut AnyObject = msg_send![web, window];
            if window.is_null() {
                return;
            }
            let mut top: *mut AnyObject = msg_send![window, rootViewController];
            if top.is_null() {
                return;
            }
            loop {
                let next: *mut AnyObject = msg_send![top, presentedViewController];
                if next.is_null() {
                    break;
                }
                top = next;
            }
            let items: *mut AnyObject = msg_send![class!(NSMutableArray), array];
            if let Some(bytes) = image {
                let path = std::env::temp_dir().join(name);
                if std::fs::write(&path, bytes).is_ok() {
                    let path = NSString::from_str(&path.to_string_lossy());
                    let url: *mut AnyObject = msg_send![class!(NSURL), fileURLWithPath: &*path];
                    if !url.is_null() {
                        let _: () = msg_send![items, addObject: url];
                    }
                }
            }
            if !text.is_empty() {
                let text = NSString::from_str(text);
                let _: () = msg_send![items, addObject: &*text];
            } else {
                let count: usize = msg_send![items, count];
                if count == 0 { return; }
            }
            let sheet: *mut AnyObject = msg_send![class!(UIActivityViewController), alloc];
            let sheet: *mut AnyObject = msg_send![sheet, initWithActivityItems: items, applicationActivities: std::ptr::null_mut::<AnyObject>()];
            if sheet.is_null() {
                return;
            }
            let device: *mut AnyObject = msg_send![class!(UIDevice), currentDevice];
            let idiom: isize = msg_send![device, userInterfaceIdiom];
            if idiom == 1 {
                // iPads show it as a panel and need a place to point at:
                // the bottom middle of the screen.
                let panel: *mut AnyObject = msg_send![sheet, popoverPresentationController];
                if !panel.is_null() {
                    let bounds: objc2_core_foundation::CGRect = msg_send![web, bounds];
                    let at = objc2_core_foundation::CGRect::new(
                        objc2_core_foundation::CGPoint::new(bounds.size.width / 2.0, bounds.size.height - 80.0),
                        objc2_core_foundation::CGSize::new(1.0, 1.0),
                    );
                    let _: () = msg_send![panel, setSourceView: web];
                    let _: () = msg_send![panel, setSourceRect: at];
                }
                let _: () = msg_send![top, presentViewController: sheet, animated: true, completion: std::ptr::null_mut::<AnyObject>()];
            } else {
                // iPhones: on newer iOS the share sheet insists on coming up
                // as a narrow floating panel in the corner, its rows cut off,
                // whatever style or place it is given. So it goes inside a
                // sheet of our own, the usual one from the bottom, full width,
                // half height and pulled up to full.
                let holder: *mut AnyObject = msg_send![class!(UIViewController), new];
                let _: () = msg_send![holder, setModalPresentationStyle: 1isize]; // page sheet
                let sizes: *mut AnyObject = msg_send![holder, sheetPresentationController];
                if !sizes.is_null() {
                    let half: *mut AnyObject = msg_send![class!(UISheetPresentationControllerDetent), mediumDetent];
                    let full: *mut AnyObject = msg_send![class!(UISheetPresentationControllerDetent), largeDetent];
                    let detents: *mut AnyObject = msg_send![class!(NSMutableArray), array];
                    let _: () = msg_send![detents, addObject: half];
                    let _: () = msg_send![detents, addObject: full];
                    let _: () = msg_send![sizes, setDetents: detents];
                    let _: () = msg_send![sizes, setPrefersGrabberVisible: true];
                }
                let inside: *mut AnyObject = msg_send![holder, view];
                let _: () = msg_send![holder, addChildViewController: sheet];
                let shown: *mut AnyObject = msg_send![sheet, view];
                let bounds: objc2_core_foundation::CGRect = msg_send![inside, bounds];
                let _: () = msg_send![shown, setFrame: bounds];
                let _: () = msg_send![shown, setAutoresizingMask: 18usize]; // follows the sheet's width and height
                let _: () = msg_send![inside, addSubview: shown];
                let _: () = msg_send![sheet, didMoveToParentViewController: holder];
                // Once something is shared, or the sheet's own close is
                // pressed, our sheet goes too.
                // (The share sheet holds this; while it runs, the share sheet
                // is alive and its parent is ours or gone.)
                let asked = sheet as usize;
                let done = block2::RcBlock::new(move |_: *mut AnyObject, _: objc2::runtime::Bool, _: *mut AnyObject, _: *mut AnyObject| {
                    let holder: *mut AnyObject = msg_send![asked as *mut AnyObject, parentViewController];
                    if holder.is_null() {
                        return;
                    }
                    let under: *mut AnyObject = msg_send![holder, presentingViewController];
                    if !under.is_null() {
                        let _: () = msg_send![holder, dismissViewControllerAnimated: true, completion: std::ptr::null_mut::<AnyObject>()];
                    }
                });
                let _: () = msg_send![sheet, setCompletionWithItemsHandler: &*done];
                let _: () = msg_send![top, presentViewController: holder, animated: true, completion: std::ptr::null_mut::<AnyObject>()];
                let _: () = msg_send![holder, release];
            }
            let _: () = msg_send![sheet, release];
        }
    }

    pub fn backdrop(red: u8, green: u8, blue: u8, light: bool) {
        use objc2::msg_send;
        let web = WEB.load(std::sync::atomic::Ordering::Relaxed) as *mut AnyObject;
        if web.is_null() {
            return;
        }
        unsafe {
            let (r, g, b) = (red as f64 / 255.0, green as f64 / 255.0, blue as f64 / 255.0);
            let color: *mut AnyObject = msg_send![objc2::class!(UIColor), colorWithRed: r, green: g, blue: b, alpha: 1.0f64];
            let _: () = msg_send![web, setBackgroundColor: color];
            let scroll: *mut AnyObject = msg_send![web, scrollView];
            if !scroll.is_null() {
                let _: () = msg_send![scroll, setBackgroundColor: color];
            }
            let holder: *mut AnyObject = msg_send![web, superview];
            if !holder.is_null() {
                let _: () = msg_send![holder, setBackgroundColor: color];
            }
            // The clock and battery at the top: dark on a light theme.
            let window: *mut AnyObject = msg_send![web, window];
            if !window.is_null() {
                // UIUserInterfaceStyleLight = 1, Dark = 2
                let _: () = msg_send![window, setOverrideUserInterfaceStyle: if light { 1isize } else { 2isize }];
            }
        }
    }

    pub fn hide_accessory_bar() {
        let Some(class) = AnyClass::get(c"WKContentView") else { return };
        // SAFETY: the replacement has the method's shape: an object, its
        // selector, an object (nil) back.
        unsafe {
            let imp = std::mem::transmute::<unsafe extern "C-unwind" fn(&AnyObject, Sel) -> *mut AnyObject, Imp>(none);
            let class = class as *const AnyClass as *mut AnyClass;
            let method = objc2::ffi::class_getInstanceMethod(class, sel!(inputAccessoryView));
            if method.is_null() {
                objc2::ffi::class_addMethod(class, sel!(inputAccessoryView), imp, c"@@:".as_ptr());
            } else {
                objc2::ffi::method_setImplementation(method as *mut _, imp);
            }
        }
    }
}
mod send;
mod solswaps;
mod staking;
mod swaps;
#[cfg(desktop)]
mod update;
mod vault;
/// Android copies come from orien.network and update from there.
#[cfg(all(target_os = "android", not(android_play)))]
#[path = "update_android.rs"]
mod update;
#[cfg(target_os = "android")]
mod java;
/// iPhone copies come from the App Store, which updates them.
#[cfg(target_os = "ios")]
mod update {
    #[tauri::command]
    pub async fn check_update() -> Result<Option<()>, String> {
        Ok(None)
    }
    #[tauri::command]
    pub async fn install_update() -> Result<(), String> {
        Err("Updates come from the App Store.".into())
    }
    #[tauri::command]
    pub async fn download_update() -> Result<Option<String>, String> {
        Ok(None)
    }
    #[tauri::command]
    pub fn away_seconds() -> u64 {
        0
    }
}

use orien_ledger::AccountId;
use orien_net::client::Client;
use orien_net::keys::{OpenError, Wallet, load_genesis};
use orien_net::unlock::Signing;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

/// Whatever signs, or writes down what the balance did, takes turns, and each
/// turn counts. A balance check asks the network without holding up a payment;
/// what it saw is written down only if nobody had a turn meanwhile, so one
/// that ran while a payment went out never records half of it, or it twice.
static TURNS: Turns = Turns(std::sync::Mutex::new(0));

struct Turns(std::sync::Mutex<u64>);

impl Turns {
    /// Waits for whoever has the turn.
    fn take(&self) -> std::sync::MutexGuard<'_, u64> {
        let mut turn = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        *turn += 1;
        turn
    }

    /// The turn, unless someone has it.
    fn try_take(&self) -> Option<std::sync::MutexGuard<'_, u64>> {
        let mut turn = self.free()?;
        *turn += 1;
        Some(turn)
    }

    fn free(&self) -> Option<std::sync::MutexGuard<'_, u64>> {
        match self.0.try_lock() {
            Ok(turn) => Some(turn),
            Err(std::sync::TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => None,
        }
    }

    /// How many turns there were, or `None` while someone has one.
    fn count(&self) -> Option<u64> {
        self.free().map(|turn| *turn)
    }

    /// The turn, if nobody has had one since `count` gave `before`.
    fn still(&self, before: Option<u64>) -> Option<std::sync::MutexGuard<'_, u64>> {
        let mut turn = self.free().filter(|turn| Some(**turn) == before)?;
        *turn += 1;
        Some(turn)
    }
}
/// Set while an update waits to install: balance checks and swap steps then
/// stand aside instead of taking a turn again and again, so the update gets
/// it as soon as whatever is under way finishes.
pub static UPDATING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The network this copy of the app was built for.
const GENESIS: &str = include_str!(concat!(env!("OUT_DIR"), "/genesis.json"));

/// The balance the validators last agreed on, in units, for fee quotes.
static LAST_BALANCE: std::sync::Mutex<Option<i128>> = std::sync::Mutex::new(None);

/// What the window shows about a wallet.
#[derive(Serialize)]
struct Overview {
    address: String,
    /// As people read it, such as "1,250.5". `None` while too few
    /// validators are caught up to agree on it.
    balance: Option<String>,
    /// The most that can be sent once the fee is added, written plainly for
    /// the amount box.
    most: Option<String>,
    #[serde(skip)]
    units: Option<i128>,
    payments: u64,
    /// The wallet has a password, so sending needs it.
    locked: bool,
    /// The password is kept behind Touch ID or Face ID.
    biometric: bool,
    /// The wallet has no password at all.
    unprotected: bool,
    /// This system offers Touch ID or Face ID.
    biometric_available: bool,
    answered: usize,
    validators: usize,
    /// The validators that answered hold more than two thirds of the stake:
    /// enough to make payments final, so the wallet is fully connected even
    /// when some validator is down.
    quorum: bool,
    epoch: u64,
    /// The network takes orders to stake behind validators: the Staking
    /// button shows.
    staking: bool,
    /// What the wallet has staked, on its own validator or behind others,
    /// or on its way back, as people read it, when it has any. Not part of
    /// the balance.
    staked: Option<String>,
    /// The same in units, 0 when it has none. `None` when no validator showed
    /// the account.
    #[serde(skip)]
    staked_units: Option<u128>,
}

/// Which wallet the app uses, kept in `settings.json`.
#[derive(Default, Serialize, Deserialize)]
struct Settings {
    /// A wallet file the person chose. The app uses it where it is and never
    /// copies it: two copies of one wallet could sign two different payments
    /// with the same one-time key.
    wallet: Option<PathBuf>,
    /// The network the choice was made on. A choice made while trying the
    /// app on a test network is ignored on any other.
    #[serde(default)]
    network: Option<String>,
    /// Every wallet the app knows besides the shared one, and the names
    /// given to any of them (the shared one's included).
    #[serde(default)]
    wallets: Vec<Named>,
    /// The wallet open now; the first one when unset.
    #[serde(default)]
    current: Option<PathBuf>,
    /// How much of the processor mining used, in percent, before it was
    /// set in threads. Read once, for `mining_threads`.
    #[serde(default)]
    mining_percent: Option<u8>,
    /// How many threads mining uses.
    #[serde(default)]
    mining_threads: Option<usize>,
    /// Mining was running on this many threads when an update restarted
    /// the app: the new copy starts it again once, then clears this.
    #[serde(default)]
    resume_mining: Option<usize>,
    /// What the benchmark found on this computer.
    #[cfg(any(desktop, all(target_os = "android", not(android_play))))]
    #[serde(default)]
    mining_sweet: Option<mining::Sweet>,
    /// Android: mining carries on with the phone off its charger. Off
    /// unless the person turns it on: mining pauses until the phone
    /// charges.
    #[serde(default)]
    mining_on_battery: bool,
    /// This app granted Windows' "Lock pages in memory" right to the
    /// account, so mining can use large pages from the next sign-in.
    #[serde(default)]
    large_pages_granted: bool,
    /// Signing in to websites: which one-time sign-in key this device uses
    /// next, for each wallet by address. Kept here, on this device only, so
    /// devices sharing a wallet never share a key.
    #[serde(default)]
    sign_ins: std::collections::BTreeMap<String, sitesignin::Count>,
    /// Developer Mode: mini apps can be loaded from a folder, to test them.
    #[serde(default)]
    developer_mode: bool,
    /// Mini apps and what they saved are kept on this computer only, not
    /// with the Orien Network account (they are by default).
    #[serde(default)]
    apps_unsynced: bool,
}

/// The one-time sign-in key this device uses next for the wallet at
/// `address`, counted and saved before it signs. A new random bottom tree
/// once one is used up (or on the first sign-in).
fn next_sign_in_key(dir: &Path, address: &str) -> Result<(u32, u32), String> {
    let mut saved = settings(dir);
    let count = saved.sign_ins.entry(address.to_string()).or_default();
    if count.next == 0 || count.next >= 1 << orien_crypto::signin::BOTTOM_HEIGHT {
        let random = orien_net::keys::random_seed();
        count.slot = u32::from_le_bytes([random[0], random[1], random[2], 0]);
        count.next = 0;
    }
    let key = (count.slot, count.next);
    count.next += 1;
    save_settings(dir, &saved)?;
    Ok(key)
}

/// A wallet the app knows, with the short name the person gave it.
#[derive(Clone, Serialize, Deserialize)]
struct Named {
    path: PathBuf,
    name: String,
}

/// The id of the network this app was built for.
fn network_id() -> Option<String> {
    serde_json::from_str::<orien_ledger::Genesis>(GENESIS).ok().map(|genesis| genesis.id().to_string())
}

/// Where orien keeps its files: `$ORIEN_HOME`, else `~/.orien`, as the
/// `orien` command does.
#[cfg(target_os = "android")]
fn orien_home(app_data: &Path) -> PathBuf {
    app_data.join("orien")
}

#[cfg(not(target_os = "android"))]
fn orien_home(_app_data: &Path) -> PathBuf {
    if let Some(home) = std::env::var_os("ORIEN_HOME") {
        return PathBuf::from(home);
    }
    let user = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).unwrap_or_default();
    // An iPhone app may write only inside its own folder, and no `orien`
    // command shares the wallet there: it lives in the app's support folder,
    // backed up with the phone like other app data.
    if cfg!(target_os = "ios") {
        return PathBuf::from(user).join("Library/Application Support/orien");
    }
    PathBuf::from(user).join(".orien")
}

/// The wallet a new or restored wallet is saved as: the one the `orien`
/// command uses too.
fn shared_wallet(dir: &Path) -> PathBuf {
    orien_home(dir).join("wallet")
}

fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|error| error.to_string())?;
    fs::create_dir_all(&dir).map_err(|error| format!("cannot create {}: {error}", dir.display()))?;
    Ok(dir)
}

fn settings(dir: &Path) -> Settings {
    let mut settings: Settings =
        fs::read(dir.join("settings.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    // An iPhone moves an app's folder when the app is installed again, so a
    // wallet the app made is looked for in its folder as it is now, by name.
    let here = |path: &PathBuf| -> PathBuf {
        if path.is_file() {
            return path.clone();
        }
        let in_folder = path.parent().and_then(Path::file_name).is_some_and(|folder| folder == "wallets");
        match path.file_name().map(|name| dir.join("wallets").join(name)) {
            Some(moved) if in_folder && moved.is_file() => moved,
            _ => path.clone(),
        }
    };
    for wallet in &mut settings.wallets {
        wallet.path = here(&wallet.path);
    }
    settings.current = settings.current.as_ref().map(here);
    settings
}

fn save_settings(dir: &Path, settings: &Settings) -> Result<(), String> {
    let text = serde_json::to_string_pretty(settings).map_err(|error| error.to_string())?;
    fs::write(dir.join("settings.json"), text).map_err(|error| error.to_string())
}

/// Every wallet the app knows, in order: the one the `orien` command uses,
/// one the person chose from a file, then the ones added in the app. Only
/// those whose file is there.
fn known_wallets(dir: &Path) -> Vec<Named> {
    let settings = settings(dir);
    let name_of = |path: &Path, default: &str| {
        settings.wallets.iter().find(|w| w.path == path).map_or_else(|| default.to_string(), |w| w.name.clone())
    };
    let mut all = Vec::new();
    let shared = shared_wallet(dir);
    if shared.is_file() {
        all.push(Named { name: name_of(&shared, "Main"), path: shared });
    }
    if let Some(chosen) = settings.wallet.clone().filter(|path| path.is_file() && settings.network == network_id())
        && !all.iter().any(|w| w.path == chosen)
    {
        all.push(Named { name: name_of(&chosen, "Chosen wallet"), path: chosen });
    }
    for wallet in &settings.wallets {
        if wallet.path.is_file() && !all.iter().any(|w| w.path == wallet.path) {
            all.push(wallet.clone());
        }
    }
    all
}

/// The wallet file in use, if there is one: the one open now, else the
/// first the app knows.
fn wallet_file(dir: &Path) -> Option<PathBuf> {
    let all = known_wallets(dir);
    let current = settings(dir).current;
    all.iter().find(|w| Some(&w.path) == current.as_ref()).or(all.first()).map(|w| w.path.clone())
}

/// Whether the wallet file is sealed with a password, read without it.
fn has_password(wallet_file: &Path) -> bool {
    fs::read(wallet_file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .is_some_and(|file| file.get("sealed").is_some_and(|sealed| !sealed.is_null()))
}

/// The wallet, ready to sign, opened with its password if it has one. The
/// window recognises the two answers that start with "password:".
fn open_signing(wallet_file: &Path, password: Option<&str>) -> Result<Signing, String> {
    let password = password.filter(|password| !password.is_empty());
    // Unlocked by Touch ID or Face ID a moment ago.
    let remembered = if password.is_none() { biometric::unlocked(wallet_file) } else { None };
    let password = password.or(remembered.as_deref());
    Wallet::open(wallet_file, password).map(Signing::Here).map_err(|error| match error.downcast_ref::<OpenError>() {
        Some(OpenError::NeedsPassword) => "password: needed".to_string(),
        Some(OpenError::WrongPassword) => "password: wrong".to_string(),
        None => format!("could not open the wallet: {error}"),
    })
}

/// Writes the built-in network file to the app's folder, where the client
/// reads it and keeps its progress next to it.
fn genesis_file(dir: &Path) -> Result<PathBuf, String> {
    if GENESIS.is_empty() {
        return Err("this copy of the app was built without a network".into());
    }
    let path = dir.join("genesis.json");
    if fs::read_to_string(&path).ok().as_deref() != Some(GENESIS) {
        fs::write(&path, GENESIS).map_err(|error| error.to_string())?;
    }
    Ok(path)
}

fn head_file(genesis: &Path) -> PathBuf {
    let mut name = genesis.as_os_str().to_owned();
    name.push(".head");
    PathBuf::from(name)
}

/// Account reads (including the pre-signing read) already follow the
/// network. Start those from the cache without an extra round trip.
fn wallet_client(genesis_file: &Path) -> Result<Client, String> {
    Ok(patient_client(genesis_file)?.brisk())
}

fn patient_client(genesis_file: &Path) -> Result<Client, String> {
    let genesis =
        load_genesis(genesis_file).map_err(|error| format!("could not read the network file: {error}"))?;
    Ok(Client::cached(&genesis, head_file(genesis_file), &[]))
}

/// For the miner, which nobody waits in front of, with connections of its own.
#[allow(dead_code)] // not in builds without mining
fn mining_client(genesis_file: &Path) -> Result<Client, String> {
    let client = patient_client(genesis_file)?;
    client.follow();
    Ok(client)
}

/// Operations that need a current committee before any account read.
fn connect(genesis_file: &Path) -> Result<Client, String> {
    let client = wallet_client(genesis_file)?;
    client.follow();
    Ok(client)
}

/// The wallet's address and how many of its payments it knows are final,
/// read without its password.
fn peek(wallet_file: &Path) -> Result<(AccountId, u64), String> {
    Wallet::peek(wallet_file).map_err(|error| format!("could not read the wallet: {error}"))
}

fn overview(wallet_file: &Path, genesis_file: &Path) -> Result<(Overview, Client, AccountId), String> {
    let (address, next_seq) = peek(wallet_file)?;
    let client = wallet_client(genesis_file)?;

    let status = client.account(&address, next_seq);
    let answered = client.answering(&address, &status);
    if answered == 0 {
        return Err("no validator could be reached".into());
    }
    // The views come in the validators' order, as the committee lists them.
    let committee = client.committee();
    let reached: u64 = status.views.iter().enumerate().filter(|(_, view)| view.is_some()).map(|(seat, _)| committee.stake_of(seat as u16)).sum();
    let quorum = committee.has_quorum(reached);
    // The Staking button is always there. Before the network takes orders to
    // stake behind validators nobody can set a commission, so every validator
    // fails that check and shows greyed out, and an operator can still see
    // how theirs stands and name it. Orders are checked against the network
    // before anything is signed either way.
    let staking = true;
    // What the balance leaves out: coins behind other validators, and the
    // wallet's own stake when it runs one, with what is on its way back.
    let own_stake = status.proven.as_ref().map_or(0u128, |account| {
        account.staked as u128
            + account.unstaking as u128
            + account.releases.iter().map(|(_, amount)| *amount as u128).sum::<u128>()
    });
    // Stake ordered since the checkpoint counts at once: the proofs above
    // are of the checkpoint, and only orders made since need reading back.
    let since = status.proven.as_ref().map_or(0, |account| account.seq);
    let fresh = if status.seq > since { staking::fresh(&client, &address, since, Some(status.seq)).added() } else { 0 };
    let staked = if staking {
        Some(staking::held(&client, &address).unwrap_or(0) + own_stake + fresh).filter(|held| *held > 0)
    } else {
        None
    };
    let view = Overview {
        address: address.to_string(),
        balance: status.spendable.map(money::show),
        most: status.spendable.map(|balance| orien_ledger::coins(money::most(&money::fees(GENESIS), balance) as i128)),
        units: status.spendable,
        payments: status.seq,
        locked: has_password(wallet_file) && biometric::unlocked(wallet_file).is_none(),
        biometric: biometric::enabled(wallet_file),
        unprotected: !has_password(wallet_file),
        biometric_available: biometric::available(),
        answered,
        validators: client.validators(),
        quorum,
        epoch: client.epoch(),
        staking,
        staked: staked.map(|held| money::show(held.min(i128::MAX as u128) as i128)),
        staked_units: status.proven.as_ref().map(|_| staked.unwrap_or(0)),
    };
    Ok((view, client, address))
}

/// What the validators' history says came into the account since the app
/// last asked, the epoch under way, and the closed epochs history has not
/// recorded yet. None if no validator keeps history.
fn history(
    client: &Client,
    dir: &Path,
    address: &AccountId,
) -> Option<(u64, Vec<u64>, Vec<orien_net::history::Received>)> {
    // A wallet new to this app (or restored) is read from the start, so its
    // past shows too; after that, from where the app left off.
    let mut from = activity::history_from(dir, &address.to_string()).unwrap_or(0);
    let mut received = Vec::new();
    let mut unknown = Vec::new();
    // What the account received and sent, from validators that record what
    // it sent (1.7.0 on); else what it received.
    let uses_activity = client.activity(address, from, 1).is_some();
    // Pages are whole epochs; a long absence takes a few of them.
    for _ in 0..200 {
        let page = if uses_activity {
            client.activity(address, from, orien_net::history::MAX_ENTRIES)?
        } else {
            client.history(address, from, orien_net::history::MAX_ENTRIES)?
        };
        received.extend(page.entries);
        unknown.extend(page.unknown);
        match page.next {
            Some(next) if next > from => from = next,
            _ => return Some((page.epoch, unknown, received)),
        }
    }
    None
}

/// Everything the validators' history holds for the account, from the
/// first epoch it was kept. None if it can't all be read now.
fn whole_history(client: &Client, address: &AccountId) -> Option<Vec<orien_net::history::Received>> {
    let mut from = client.history(address, 0, 1)?.since;
    let mut all = Vec::new();
    for _ in 0..200 {
        let page = client.history(address, from, orien_net::history::MAX_ENTRIES)?;
        all.extend(page.entries);
        match page.next {
            Some(next) if next > from => from = next,
            _ => return Some(all),
        }
    }
    None
}

/// Everything the validators' activity holds for the account, sent and
/// received, from the start. None if it can't all be read now.
fn whole_activity(client: &Client, address: &AccountId) -> Option<Vec<orien_net::history::Received>> {
    let mut from = 0;
    let mut all = Vec::new();
    for _ in 0..200 {
        let page = client.activity(address, from, orien_net::history::MAX_ENTRIES)?;
        all.extend(page.entries);
        match page.next {
            Some(next) if next > from => from = next,
            _ => return Some(all),
        }
    }
    None
}

/// Whether the app has a wallet yet.
#[tauri::command]
fn has_wallet(app: AppHandle) -> Result<bool, String> {
    Ok(wallet_file(&folder(&app)?).is_some())
}

/// Makes the folder the shared wallet lives in, readable by this user only.
fn make_home(dir: &Path) -> Result<PathBuf, String> {
    let path = shared_wallet(dir);
    if path.exists() {
        return Err(format!("{} already exists, and the app never overwrites a wallet", path.display()));
    }
    let home = orien_home(dir);
    fs::create_dir_all(&home).map_err(|error| format!("cannot create {}: {error}", home.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&home, fs::Permissions::from_mode(0o700));
    }
    Ok(path)
}

/// Uses the shared wallet from now on, forgetting any other file chosen.
fn use_shared(app: &AppHandle) -> Result<(), String> {
    let dir = folder(app)?;
    let mut settings = settings(&dir);
    settings.wallet = None;
    settings.current = Some(shared_wallet(&dir));
    save_settings(&dir, &settings)
}

/// Initialize both public addresses while setup has the unlocked wallet.
fn initialize_wallet(dir: &Path, path: &Path, master: Option<[u8; 32]>, account: u32) -> Result<Wallet, String> {
    let wallet = match master {
        Some(master) => Wallet::from_master(path, master, account),
        None => Wallet::create(path),
    }.map_err(|error| error.to_string())?;
    assets::remember_devnet_address(dir, &wallet);
    Ok(wallet)
}

/// Makes a new wallet, as `orien wallet new` does, and returns its 24-word
/// recovery phrase for the person to write down.
#[tauri::command]
async fn create_wallet(app: AppHandle) -> Result<Vec<String>, String> {
    let dir = folder(&app)?;
    let path = make_home(&dir)?;
    let words = tauri::async_runtime::spawn_blocking(move || {
        let wallet = initialize_wallet(&dir, &path, None, 1)?;
        Ok::<_, String>(wallet.phrase().unwrap_or_default().into_iter().map(str::to_string).collect())
    })
    .await
    .map_err(|error| error.to_string())??;
    use_shared(&app)?;
    Ok(words)
}

// Keep the account and phrase together through the two-step add flow.
// An older host that expects only a string must reject a numbered request.
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum RecoveryInput {
    Legacy(String),
    Numbered { phrase: String, account: std::num::NonZeroU32 },
}

impl RecoveryInput {
    fn decode(self) -> Result<([u8; 32], u32), String> {
        let (words, account) = match self {
            Self::Legacy(words) => (words, 1),
            Self::Numbered { phrase, account } => (phrase, account.get()),
        };
        phrase_check_master(&words).map(|master| (master, account))
    }
}

#[derive(Serialize)]
struct RecoveryBackup {
    words: Vec<String>,
    account: u32,
}

#[tauri::command]
async fn restore_wallet(app: AppHandle, words: RecoveryInput) -> Result<(), String> {
    let (master, account) = words.decode()?;
    let dir = folder(&app)?;
    let path = make_home(&dir)?;
    tauri::async_runtime::spawn_blocking(move || initialize_wallet(&dir, &path, Some(master), account).map(|_| ()))
        .await
        .map_err(|error| error.to_string())??;
    use_shared(&app)
}

/// Whether `words` are a whole, valid recovery phrase, said plainly if not.
#[tauri::command]
fn phrase_check(words: String) -> Result<(), String> {
    phrase_check_master(&words).map(|_| ())
}

fn phrase_check_master(words: &str) -> Result<[u8; 32], String> {
    orien_net::phrase::from_words(words.trim()).map_err(|error| {
        let text = error.to_string();
        let mut chars = text.chars();
        chars.next().map(|first| first.to_uppercase().chain(chars).collect::<String>() + ".").unwrap_or(text)
    })
}

/// Puts a password on the wallet, which then has to be typed to send.
#[tauri::command]
async fn set_password(app: AppHandle, password: String) -> Result<(), String> {
    if password.chars().count() < 8 {
        return Err("Use at least 8 characters.".into());
    }
    let dir = folder(&app)?;
    let path = wallet_file(&dir).ok_or("no wallet yet")?;
    tauri::async_runtime::spawn_blocking(move || {
        // Before it's sealed: the vault keys, kept for syncing contacts.
        let _ = vault::keys(&dir, &path, None);
        let mut wallet = Wallet::load(&path).map_err(|error| error.to_string())?;
        wallet.set_password(Some(&password)).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Which the device has, Face ID or Touch ID, for the words on buttons:
/// iPads can have either. Computers: Touch ID, on the Macs that have it.
#[tauri::command]
fn biometry_kind() -> &'static str {
    #[cfg(target_os = "ios")]
    {
        #[link(name = "LocalAuthentication", kind = "framework")]
        unsafe extern "C" {}
        use objc2::rc::Retained;
        use objc2::runtime::AnyObject;
        use objc2::{class, msg_send};
        // LAContext: asked whether biometrics can be used, then which kind
        // (1 Touch ID, 2 Face ID, 4 Optic ID).
        let context: Retained<AnyObject> = unsafe { msg_send![class!(LAContext), new] };
        let _: bool = unsafe { msg_send![&*context, canEvaluatePolicy: 1isize, error: std::ptr::null_mut::<*mut AnyObject>()] };
        let kind: isize = unsafe { msg_send![&*context, biometryType] };
        return if kind == 1 { "Touch ID" } else { "Face ID" };
    }
    #[allow(unreachable_code)]
    "Touch ID"
}

/// Asks for Touch ID or Face ID, and unlocks the open wallet for a few
/// minutes.
#[tauri::command]
async fn biometric_unlock(app: AppHandle, path: Option<String>) -> Result<(), String> {
    // The open wallet, or another of the app's, such as the one a taken
    // swap offer sells from.
    let wallet = match path {
        Some(path) => known_wallets(&folder(&app)?).into_iter().map(|w| w.path).find(|known| known.display().to_string() == path).ok_or("That wallet is not in this app.")?,
        None => wallet_file(&folder(&app)?).ok_or("no wallet yet")?,
    };
    let dir = folder(&app)?;
    // Mostly asked for right before a payment: every validator is asked about
    // the account meanwhile, so that the read before signing needn't wait for
    // the slowest again (`Client::brisk`).
    if let (Ok(genesis), Ok((address, next))) = (genesis_file(&dir), peek(&wallet)) {
        std::thread::spawn(move || wallet_client(&genesis).map(|client| client.account(&address, next)));
    }
    tauri::async_runtime::spawn_blocking(move || {
        biometric::unlock(&wallet)?;
        // Unlocked: work out its vault keys too, if not kept yet, so its
        // contacts and wallet icons sync from now on without asking.
        if let Some(password) = biometric::unlocked(&wallet) {
            let _ = vault::keys(&dir, &wallet, Some(&password));
        }
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Protects the open wallet with Touch ID or Face ID instead of a typed
/// password: with `password`, the one it already has (checked first);
/// without, a new random one it's sealed with, kept only in the Keychain.
#[tauri::command]
async fn biometric_enable(app: AppHandle, password: Option<String>) -> Result<(), String> {
    let dir = folder(&app)?;
    let wallet = wallet_file(&dir).ok_or("no wallet yet")?;
    tauri::async_runtime::spawn_blocking(move || {
        match password.filter(|p| !p.is_empty()) {
            Some(password) => {
                Wallet::open(&wallet, Some(&password)).map_err(|_| "That is not this wallet's password.".to_string())?;
                biometric::remember(&wallet, &password)
            }
            None => {
                let password = biometric::new_password();
                // Kept before it's sealed, so the wallet can't end up sealed
                // with a password nobody has.
                biometric::remember(&wallet, &password)?;
                let _ = vault::keys(&dir, &wallet, None);
                let mut opened = Wallet::load(&wallet).map_err(|error| error.to_string())?;
                opened.set_password(Some(&password)).map_err(|error| error.to_string())
            }
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Saves a new wallet's recovery phrase as a text file where the person
/// chooses: through the save window on a computer, or the Files app on an
/// iPhone. Returns false if they closed it.
#[tauri::command]
async fn save_phrase(app: AppHandle, words: Vec<String>, account: Option<std::num::NonZeroU32>) -> Result<bool, String> {
    if words.len() != 24 {
        return Err("There is no recovery phrase to save.".into());
    }
    let account = account.map_or(1, |n| n.get());
    let mut text = format!("Orien Wallet recovery phrase\nAccount {account}\n\n");
    for (n, word) in words.iter().enumerate() {
        text.push_str(&format!("{:>2}. {word}\n", n + 1));
    }
    text.push_str("\nAnyone with these 24 words can spend funds from all accounts under this phrase. Keep this file private.\n");
    let name = "Orien recovery phrase.txt";
    tauri::async_runtime::spawn_blocking(move || {
        // An iPhone can only hand a finished file to the Files app: written
        // first to the app's own documents, then removed once handed over.
        #[cfg(target_os = "ios")]
        {
            let documents = PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Documents");
            let draft = documents.join(name);
            fs::create_dir_all(&documents).map_err(|error| error.to_string())?;
            fs::write(&draft, &text).map_err(|error| error.to_string())?;
            let saved = app.dialog().file().set_file_name(name).blocking_save_file().is_some();
            let _ = fs::remove_file(&draft);
            Ok(saved)
        }
        #[cfg(target_os = "android")]
        {
            use std::io::Write;
            use tauri_plugin_fs::{FsExt, OpenOptions};
            let Some(file) = app.dialog().file().set_file_name(name).add_filter("Text", &["txt"]).blocking_save_file() else {
                return Ok(false);
            };
            let mut options = OpenOptions::new();
            options.write(true).truncate(true);
            let mut output = app.fs().open(file, options).map_err(|e| e.to_string())?;
            output.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
            Ok(true)
        }
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        {
            let Some(path) = app.dialog().file().set_file_name(name).add_filter("Text", &["txt"]).blocking_save_file() else {
                return Ok(false);
            };
            let path = path.into_path().map_err(|error| error.to_string())?;
            orien_net::store::write_replacing(&path, text.as_bytes(), true).map_err(|error| format!("could not save it: {error}"))?;
            Ok(true)
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Lets the person pick a wallet file they already have. Returns false if
/// they closed the chooser.
#[tauri::command]
async fn choose_wallet(app: AppHandle) -> Result<bool, String> {
    let picked = app.dialog().file().add_filter("Orien wallet", &["wallet"]).blocking_pick_file();
    let Some(path) = picked.and_then(|file| file.into_path().ok()) else { return Ok(false) };
    Wallet::peek(&path).map_err(|_| "that file is not an Orien wallet".to_string())?;
    let dir = folder(&app)?;
    let mut settings = settings(&dir);
    settings.wallet = Some(path.clone());
    settings.network = network_id();
    settings.current = Some(path);
    save_settings(&dir, &settings)?;
    Ok(true)
}

/// A wallet as the switcher shows it.
#[derive(Serialize)]
struct WalletView {
    solana_address: Option<String>,
    path: String,
    name: String,
    address: String,
    current: bool,
    /// The one the `orien` command uses, which stays first and can't be
    /// forgotten here.
    shared: bool,
}

/// Every wallet the app knows.
#[tauri::command]
fn wallets(app: AppHandle) -> Result<Vec<WalletView>, String> {
    let dir = folder(&app)?;
    let current = wallet_file(&dir);
    Ok(known_wallets(&dir)
        .into_iter()
        .filter_map(|w| {
            let address = Wallet::peek(&w.path).ok()?.0.to_string();
            Some(WalletView {
                solana_address: assets::cached_devnet_address(&dir, &address),
                current: Some(&w.path) == current.as_ref(),
                shared: w.path == shared_wallet(&dir),
                path: w.path.display().to_string(),
                name: w.name,
                address,
            })
        })
        .collect())
}

/// Each known wallet's balance, by address, as the validators report it.
#[tauri::command]
async fn wallet_balances(app: AppHandle) -> Result<std::collections::BTreeMap<String, String>, String> {
    let dir = folder(&app)?;
    let genesis = genesis_file(&dir)?;
    let addresses: Vec<(AccountId, u64)> = known_wallets(&dir).iter().filter_map(|w| Wallet::peek(&w.path).ok().map(|(a, _)| (a, 0))).collect();
    tauri::async_runtime::spawn_blocking(move || {
        let client = wallet_client(&genesis)?;
        let balances = addresses
            .iter()
            .zip(client.accounts(&addresses))
            .filter_map(|((address, _), status)| status.spendable.map(|units| (address.to_string(), money::show(units))))
            .collect();
        Ok(balances)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn known(dir: &Path, path: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(path);
    known_wallets(dir).iter().any(|w| w.path == path).then_some(path).ok_or_else(|| "That wallet is not in this app.".into())
}

/// Opens another of the app's wallets.
#[tauri::command]
fn use_wallet(app: AppHandle, path: String) -> Result<(), String> {
    let dir = folder(&app)?;
    let path = known(&dir, &path)?;
    let mut settings = settings(&dir);
    settings.current = Some(path);
    save_settings(&dir, &settings)
}

/// Gives a wallet a short name of the person's own.
#[tauri::command]
fn rename_wallet(app: AppHandle, path: String, name: String) -> Result<(), String> {
    let dir = folder(&app)?;
    let path = known(&dir, &path)?;
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 24 {
        return Err("A wallet's name is 1 to 24 characters.".into());
    }
    let mut settings = settings(&dir);
    match settings.wallets.iter_mut().find(|w| w.path == path) {
        Some(named) => named.name = name.to_string(),
        None => settings.wallets.push(Named { path, name: name.to_string() }),
    }
    save_settings(&dir, &settings)
}

/// The folder, readable by this user only, that wallets added in the app
/// live in.
fn wallets_folder(dir: &Path) -> Result<PathBuf, String> {
    let folder = dir.join("wallets");
    fs::create_dir_all(&folder).map_err(|error| format!("cannot create {}: {error}", folder.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).map_err(|error| error.to_string())?;
    }
    Ok(folder)
}

/// Adds a wallet: a new one, whose 24 words it returns, or one rebuilt
/// from `words`. It opens at once. Never overwrites a file.
#[tauri::command]
async fn add_wallet(app: AppHandle, name: String, words: Option<RecoveryInput>) -> Result<Vec<String>, String> {
    let dir = folder(&app)?;
    let name = name.trim().to_string();
    if name.is_empty() || name.chars().count() > 24 {
        return Err("Give the wallet a name of 1 to 24 characters.".into());
    }
    let (master, account) = match words {
        Some(input) => {
            let (master, account) = input.decode()?;
            (Some(master), account)
        }
        None => (None, 1),
    };
    let folder = wallets_folder(&dir)?;
    let path = (1..10_000).map(|n| folder.join(format!("wallet-{n}.wallet"))).find(|p| !p.exists()).ok_or("too many wallets")?;
    let made = path.clone();
    let cache_dir = dir.clone();
    let words = tauri::async_runtime::spawn_blocking(move || {
        let wallet = initialize_wallet(&cache_dir, &made, master, account)?;
        let words = if master.is_some() { Vec::new() } else {
            wallet.phrase().unwrap_or_default().into_iter().map(str::to_string).collect()
        };
        Ok::<_, String>(words)
    })
    .await
    .map_err(|error| error.to_string())??;
    // The same wallet twice would sign with the same one-time keys from two
    // files: a restored wallet already here is refused, and its copy removed.
    let address = Wallet::peek(&path).map_err(|error| error.to_string())?.0;
    if known_wallets(&dir).iter().any(|w| Wallet::peek(&w.path).is_ok_and(|(a, _)| a == address)) {
        let _ = fs::remove_file(&path);
        return Err("That wallet is already in this app.".into());
    }
    let mut settings = settings(&dir);
    settings.wallets.push(Named { path: path.clone(), name });
    settings.current = Some(path);
    save_settings(&dir, &settings)?;
    Ok(words)
}

/// Takes a wallet off the app's list. Its file stays where it is: this only
/// forgets it. The shared one can't be forgotten here.
#[tauri::command]
fn forget_wallet(app: AppHandle, path: String) -> Result<(), String> {
    let dir = folder(&app)?;
    let path = known(&dir, &path)?;
    if path == shared_wallet(&dir) {
        return Err("The orien command uses this wallet, so it stays.".into());
    }
    biometric::forget(&path);
    vault::forget(&dir, &path);
    if let Ok((owner, _)) = peek(&path) { chains::forget(&dir, &owner.to_string()); }
    let mut settings = settings(&dir);
    settings.wallets.retain(|w| w.path != path);
    if settings.wallet.as_ref() == Some(&path) {
        settings.wallet = None;
    }
    if settings.current.as_ref() == Some(&path) {
        settings.current = None;
    }
    save_settings(&dir, &settings)
}

/// Mining, on computers and Android phones.
#[cfg(any(desktop, all(target_os = "android", not(android_play))))]
mod mine_commands {
    use super::*;

/// The threads mining uses: as set, or the old percent turned into threads.
fn mine_threads(saved: &Settings) -> usize {
    let cores = orien_net::miner::cores();
    saved.mining_threads.unwrap_or_else(|| orien_net::miner::threads_for(saved.mining_percent.unwrap_or(50))).clamp(1, cores)
}

/// Starts mining for the open wallet on `threads` threads, and remembers
/// them.
#[tauri::command]
pub fn mine_start(app: AppHandle, threads: usize) -> Result<(), String> {
    let dir = folder(&app)?;
    let wallet = wallet_file(&dir).ok_or("no wallet yet")?;
    let account = Wallet::peek(&wallet).map_err(|error| error.to_string())?.0;
    let genesis = genesis_file(&dir)?;
    let mut saved = settings(&dir);
    saved.mining_threads = Some(threads.max(1));
    save_settings(&dir, &saved)?;
    #[cfg(target_os = "android")]
    crate::mine_guard::want(account, threads, genesis, saved.mining_on_battery, dir.clone());
    #[cfg(desktop)]
    {
        let file = genesis.clone();
        mining::start(account, threads, move || mining_client(&file), genesis);
    }
    Ok(())
}

/// Notes that mining is running, just before an update restarts the app,
/// so the new copy starts it again. Quitting or stopping never sets this.
#[cfg(desktop)]
pub fn remember_for_update(app: &AppHandle) {
    let status = mining::status();
    if !status.running {
        return;
    }
    let Ok(dir) = folder(app) else { return };
    let mut saved = settings(&dir);
    saved.resume_mining = Some(status.threads.max(1));
    let _ = save_settings(&dir, &saved);
}

/// An update that didn't install: nothing to start again.
#[cfg(desktop)]
pub fn forget_resume(app: &AppHandle) {
    let Ok(dir) = folder(app) else { return };
    let mut saved = settings(&dir);
    if saved.resume_mining.take().is_some() {
        let _ = save_settings(&dir, &saved);
    }
}

/// Starts mining again if an update stopped it, on the same threads, once.
/// True when it did.
#[tauri::command]
pub fn mine_resume(app: AppHandle) -> Result<bool, String> {
    let dir = folder(&app)?;
    let mut saved = settings(&dir);
    let Some(threads) = saved.resume_mining.take() else { return Ok(false) };
    save_settings(&dir, &saved)?;
    if mining::status().running {
        return Ok(false);
    }
    mine_start(app, threads)?;
    Ok(true)
}

#[tauri::command]
pub async fn mine_stop() -> Result<(), String> {
    #[cfg(target_os = "android")]
    let stop = crate::mine_guard::unwant;
    #[cfg(desktop)]
    let stop = mining::stop;
    tauri::async_runtime::spawn_blocking(stop).await.map_err(|error| error.to_string())
}

/// Android: whether mining carries on off the charger. Elsewhere mining
/// doesn't ask.
#[tauri::command]
pub fn mine_on_battery(app: AppHandle, on: bool) -> Result<(), String> {
    let dir = folder(&app)?;
    let mut saved = settings(&dir);
    saved.mining_on_battery = on;
    save_settings(&dir, &saved)?;
    #[cfg(target_os = "android")]
    crate::mine_guard::on_battery(on);
    Ok(())
}

/// Changes how many threads mine while it runs, without restarting it,
/// and remembers them.
#[tauri::command]
pub fn mine_set(app: AppHandle, threads: usize) -> Result<bool, String> {
    let dir = folder(&app)?;
    let mut saved = settings(&dir);
    saved.mining_threads = Some(threads.max(1));
    save_settings(&dir, &saved)?;
    #[cfg(target_os = "android")]
    crate::mine_guard::threads(threads);
    Ok(mining::set_threads(threads))
}

/// Finds this computer's sweet spot while mining runs, then mines there
/// and remembers it. False if mining isn't running.
#[tauri::command]
pub fn mine_benchmark(app: AppHandle) -> Result<bool, String> {
    let dir = folder(&app)?;
    let back = mine_threads(&settings(&dir));
    Ok(mining::benchmark(back, move |sweet| {
        let mut saved = settings(&dir);
        saved.mining_sweet = Some(sweet);
        saved.mining_threads = Some(sweet.threads);
        let _ = save_settings(&dir, &saved);
    }))
}

#[tauri::command]
pub fn mine_benchmark_cancel() {
    mining::cancel_benchmark();
}

/// Whether mining can use large pages here, and whether they're set up.
#[cfg(desktop)]
#[tauri::command]
pub fn large_pages_state(app: AppHandle) -> Result<large_pages::State, String> {
    Ok(large_pages::state(settings(&folder(&app)?).large_pages_granted))
}

/// Sets this computer up for large pages, with an administrator's approval.
#[cfg(desktop)]
#[tauri::command]
pub async fn large_pages_set_up(app: AppHandle) -> Result<large_pages::State, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(large_pages::set_up).await.map_err(|error| error.to_string())??;
    let mut saved = settings(&dir);
    saved.large_pages_granted = true;
    save_settings(&dir, &saved)?;
    Ok(large_pages::state(true))
}

/// Android phones: no large pages.
#[cfg(target_os = "android")]
#[tauri::command]
pub fn large_pages_state() -> Result<serde_json::Value, String> {
    Ok(serde_json::json!({ "supported": false }))
}
#[cfg(target_os = "android")]
#[tauri::command]
pub async fn large_pages_set_up() -> Result<(), String> {
    Err("Not on phones.".into())
}

/// How mining is going, with the remembered percent, which wallet it mines
/// to, and the last mining reward that wallet received.
#[tauri::command]
pub fn mine_status(app: AppHandle) -> Result<serde_json::Value, String> {
    let dir = folder(&app)?;
    let status = mining::status();
    #[cfg(target_os = "android")]
    let paused = crate::mine_guard::paused();
    #[cfg(desktop)]
    let paused: Option<String> = None;
    let open = wallet_file(&dir).and_then(|w| Wallet::peek(&w).ok()).map(|(a, _)| a.to_string());
    let address = status.address.clone().or(open);
    let name = address.as_ref().and_then(|address| {
        known_wallets(&dir).into_iter().find(|w| Wallet::peek(&w.path).is_ok_and(|(a, _)| &a.to_string() == address)).map(|w| w.name)
    });
    let reward = address.as_ref().and_then(|address| {
        activity::list(&dir, address).into_iter().find(|e| e.kind == Some(activity::Kind::Mining)).map(|e| {
            serde_json::json!({ "amount": money::show(e.amount as i128), "time": e.time })
        })
    });
    Ok(serde_json::json!({
        "status": status,
        "threads": mine_threads(&settings(&dir)),
        "sweet": settings(&dir).mining_sweet.filter(|s| s.cores == orien_net::miner::cores()),
        "wallet": name,
        "last_reward": reward,
        "on_battery": settings(&dir).mining_on_battery,
        "paused": paused,
    }))
}
}
/// No mining on iPhones: Apple's rules forbid it.
#[cfg(target_os = "ios")]
mod mine_commands {
    #[tauri::command]
    pub fn mine_start() -> Result<(), String> {
        Err("Mining is on the desktop app and the orien command.".into())
    }
    #[tauri::command]
    pub async fn mine_stop() -> Result<(), String> {
        Ok(())
    }
    #[tauri::command]
    pub fn mine_resume() -> Result<bool, String> {
        Ok(false)
    }
    #[tauri::command]
    pub fn mine_set() -> Result<bool, String> {
        Ok(false)
    }
    #[tauri::command]
    pub fn mine_benchmark() -> Result<bool, String> {
        Ok(false)
    }
    #[tauri::command]
    pub fn mine_benchmark_cancel() {}
    #[tauri::command]
    pub fn large_pages_state() -> Result<serde_json::Value, String> {
        Ok(serde_json::json!({ "supported": false }))
    }
    #[tauri::command]
    pub async fn large_pages_set_up() -> Result<(), String> {
        Err("Mining is on the desktop app.".into())
    }
    #[tauri::command]
    pub fn mine_status() -> Result<serde_json::Value, String> {
        Ok(serde_json::json!({ "status": { "running": false, "cores": 0 }, "threads": 1, "unavailable": true }))
    }
    #[tauri::command]
    pub fn mine_on_battery() -> Result<(), String> {
        Ok(())
    }
}
#[cfg(not(android_play))]
use mine_commands::{large_pages_set_up, large_pages_state, mine_benchmark, mine_benchmark_cancel, mine_on_battery, mine_resume, mine_set, mine_start, mine_status, mine_stop};

/// Asks the validators about the wallet's account.
#[tauri::command]
async fn overview_now(app: AppHandle) -> Result<Overview, String> {
    let dir = folder(&app)?;
    let wallet = wallet_file(&dir).ok_or("no wallet yet")?;
    let genesis = genesis_file(&dir)?;
    tauri::async_runtime::spawn_blocking(move || {
        if UPDATING.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("The app is updating.".into());
        }
        let before = TURNS.count();
        let (view, client, address) = overview(&wallet, &genesis)?;
        if let (Some(balance), Some(_)) = (view.units, before) {
            // History first, so the balance is only asked to explain what
            // history did not.
            let fees = money::fees(GENESIS);
            let fee_of = |amount: u64| fees.on(&orien_ledger::Kind::Payment, amount);
            let heard = history(&client, &dir, &address).map(|(epoch, unknown, received)| {
                // Trades made on a computer: what is still for sale, from the
                // network, and what was sold, from the Market.
                let trades = || {
                    let (mut trades, asked) = board::trades(&dir);
                    let selling = client.sales(&address);
                    trades.agents.extend(selling.iter().flat_map(|now| &now.sales).map(|(_, sale, _)| sale.agent.to_string()));
                    (trades, asked && selling.is_ok())
                };
                let trades = activity::trades_for(&dir, &view.address, &received, &trades);
                (epoch, unknown, received, trades)
            });
            // Once: a record started before 1.6.0 gets the wallet's past.
            let past = activity::needs_past(&dir, &view.address).then(|| whole_activity(&client, &address)).flatten();
            // Once: lines worked out from the balance before history was read
            // for their hour take what history says they were.
            let repair = activity::needs_repair(&dir, &view.address).then(|| whole_history(&client, &address)).flatten();
            // Only now, with nothing left to ask. A payment went out
            // meanwhile: the next check writes down what there is.
            if let Some(_turn) = TURNS.still(before) {
                if let Some((epoch, unknown, received, trades)) = heard {
                    activity::heard(&dir, &view.address, epoch, &unknown, received, &fee_of, trades);
                }
                if let Some(all) = past {
                    activity::past(&dir, &view.address, all, &fee_of);
                }
                if let Some(all) = repair {
                    activity::repair(&dir, &view.address, all);
                }
                activity::observe(&dir, &view.address, balance, view.staked_units, &fees);
            }
        }
        *LAST_BALANCE.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = view.units;
        #[cfg(desktop)]
        extension::share(&view.address, view.balance.as_deref(), view.most.as_deref());
        Ok(view)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The address book, sorted by name.
#[tauri::command]
fn contacts(app: AppHandle) -> Result<Vec<contacts::Contact>, String> {
    Ok(contacts::list(&folder(&app)?))
}

/// Adds a contact, or edits the one at `previous`.
#[tauri::command]
fn save_contact(app: AppHandle, name: String, address: String, previous: Option<String>) -> Result<(), String> {
    let dir = folder(&app)?;
    contacts::save(&dir, &name, &address, previous.as_deref())?;
    sync_contacts_later(dir);
    Ok(())
}

/// Orien Network members saved as contacts.
#[tauri::command]
fn members(app: AppHandle) -> Result<Vec<contacts::Member>, String> {
    Ok(contacts::members(&folder(&app)?))
}

/// Saves a member as a contact.
#[tauri::command]
fn save_member(app: AppHandle, id: i64, name: String) -> Result<(), String> {
    let dir = folder(&app)?;
    contacts::save_member(&dir, id, &name)?;
    sync_contacts_later(dir);
    Ok(())
}

/// Removes a member from the contacts.
#[tauri::command]
fn delete_member(app: AppHandle, id: i64) -> Result<(), String> {
    let dir = folder(&app)?;
    contacts::delete_member(&dir, id)?;
    sync_contacts_later(dir);
    Ok(())
}

/// Puts the changed address book in the vault, in the background.
fn sync_contacts_later(dir: PathBuf) {
    std::thread::spawn(move || {
        let _ = vault::sync_all(&dir, wallet_file(&dir).as_deref());
    });
}

/// Brings the address book into step with the open wallet's vault, so
/// contacts added on another device show here. False when the vault keys
/// aren't known yet: a wallet with a password works them out the first time
/// its password is typed in this app.
#[tauri::command]
async fn contacts_sync(app: AppHandle) -> Result<bool, String> {
    let dir = folder(&app)?;
    let wallet = wallet_file(&dir).ok_or("no wallet yet")?;
    tauri::async_runtime::spawn_blocking(move || vault::sync_all(&dir, Some(&wallet)))
    .await
    .map_err(|error| error.to_string())?
}

/// The page has drawn itself at launch: the window can come up. A command
/// without async, so it runs on the main thread, where the window lives.
#[tauri::command]
fn window_ready(app: AppHandle) {
    #[cfg(desktop)]
    background::ready(&app);
    #[cfg(mobile)]
    let _ = app;
}

/// The window between its two sizes, from the button on Home: wide (the
/// width it last had wide, else 1200, and never past the screen) or its
/// smallest (719), keeping its height, and kept on the screen. Not async, so
/// it runs where the window lives (the main thread), never beside it.
#[tauri::command]
fn window_wide(app: AppHandle, wide: bool, width: Option<f64>) -> Result<bool, String> {
    #[cfg(desktop)]
    {
        let window = app.get_window("main").ok_or("no window")?;
        // In full screen: out of it first. The size waits until it has left
        // (the page asks again), as a window can't be resized meanwhile.
        if window.is_fullscreen().unwrap_or(false) {
            let _ = window.set_fullscreen(false);
            return Ok(true);
        }
        if window.is_maximized().unwrap_or(false) {
            let _ = window.unmaximize();
        }
        let scale = window.scale_factor().map_err(|e| e.to_string())?;
        let height = window.inner_size().map_err(|e| e.to_string())?.height as f64 / scale;
        let monitor = window.current_monitor().ok().flatten();
        let mut width: f64 = if wide { width.filter(|w| *w >= 860.0).unwrap_or(1200.0) } else { 719.0 };
        if let (true, Some(m)) = (wide, &monitor) {
            let room = m.size().width as f64 / m.scale_factor() - 40.0;
            width = width.min(room).max(719.0);
        }
        window.set_size(tauri::LogicalSize::new(width, height)).map_err(|e| e.to_string())?;
        // Grown past the screen's right edge: moved back onto it.
        if let (Some(m), (Ok(outer), Ok(pos))) = (&monitor, miniapps::outside(&window)) {
            let right = m.position().x + m.size().width as i32;
            if pos.x + outer.width as i32 > right {
                let x = (right - outer.width as i32).max(m.position().x);
                let _ = window.set_position(tauri::PhysicalPosition::new(x, pos.y));
            }
        }
    }
    #[cfg(not(desktop))]
    let _ = (app, wide, width);
    Ok(false)
}

/// A page of the explorer's figures: the overview, checkpoints, an address,
/// the top wallets.
#[tauri::command]
async fn explorer(path: String) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || board::explorer_get(&path)).await.map_err(|error| error.to_string())?
}

/// A theme's name as its picture is kept: "c-" and a few letters and digits.
fn theme_picture_id(id: &str) -> Result<(), String> {
    let ok = id.len() <= 40 && id.starts_with("c-") && id[2..].chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()) && id.len() > 2;
    if ok { Ok(()) } else { Err("not a theme".into()) }
}

/// Keeps a built theme's picture (a data: address) for the person's other
/// computers, sealed in every vault whose keys this app knows.
#[tauri::command]
async fn theme_picture_save(app: AppHandle, id: String, data: String) -> Result<(), String> {
    theme_picture_id(&id)?;
    use base64::Engine;
    let body = data.split_once(";base64,").map(|(_, b)| b).ok_or("not a picture")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(body).map_err(|_| "not a picture")?;
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let keys = vault::all_keys(&dir, wallet_file(&dir).as_deref());
        if keys.is_empty() {
            return Err("This wallet's keys aren't known yet: open it with its password once.".to_string());
        }
        let mut last = None;
        let mut kept = false;
        for k in &keys {
            match vault::put_picture(k, &id, &bytes) {
                Ok(()) => kept = true,
                Err(error) => last = Some(error),
            }
        }
        if kept { Ok(()) } else { Err(last.unwrap_or_default()) }
    })
    .await
    .map_err(|error| error.to_string())?
}

/// A built theme's picture from the person's vault, as a data: address, if
/// another of their computers kept one.
#[tauri::command]
async fn theme_picture_load(app: AppHandle, id: String) -> Result<Option<String>, String> {
    use base64::Engine;
    theme_picture_id(&id)?;
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        for k in vault::all_keys(&dir, wallet_file(&dir).as_deref()) {
            if let Ok(Some(bytes)) = vault::get_picture(&k, &id) {
                return Ok(Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))));
            }
        }
        Ok(None)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn theme_picture_delete(app: AppHandle, id: String) -> Result<(), String> {
    theme_picture_id(&id)?;
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        for k in vault::all_keys(&dir, wallet_file(&dir).as_deref()) {
            vault::delete_picture(&k, &id);
        }
    })
    .await
    .map_err(|error| error.to_string())
}

/// The wallets' icons, by address: shared across devices with the contacts.
#[tauri::command]
fn wallet_icons(app: AppHandle) -> Result<std::collections::BTreeMap<String, String>, String> {
    let dir = folder(&app)?;
    Ok(contacts::icons(&dir).into_iter().map(|(address, icon)| (address, icon.emoji)).collect())
}

/// The app's theme, as last chosen on any of the person's devices.
#[tauri::command]
fn app_theme(app: AppHandle) -> Result<String, String> {
    let dir = folder(&app)?;
    Ok(contacts::prefs(&dir).get("theme").map(|pref| pref.value.clone()).unwrap_or_default())
}

/// Sets the app's theme and shares it with the person's other devices.
#[tauri::command]
fn set_app_theme(app: AppHandle, theme: String) -> Result<(), String> {
    let dir = folder(&app)?;
    contacts::set_pref(&dir, "theme", &theme)?;
    sync_contacts_later(dir);
    Ok(())
}

/// The person's choices that follow them to every device: the theme, hidden
/// balances, shorter balances.
#[tauri::command]
fn app_prefs(app: AppHandle) -> Result<std::collections::BTreeMap<String, String>, String> {
    let dir = folder(&app)?;
    Ok(contacts::prefs(&dir).into_iter().map(|(name, pref)| (name, pref.value)).collect())
}

#[tauri::command]
fn set_app_pref(app: AppHandle, name: String, value: String) -> Result<(), String> {
    if !["theme", "themes", "builtins", "hide", "short", "arrow", "lang"].contains(&name.as_str()) {
        return Err("unknown setting".into());
    }
    let dir = folder(&app)?;
    contacts::set_pref(&dir, &name, &value)?;
    sync_contacts_later(dir);
    Ok(())
}

/// The kinds of notification this device has turned off: "received",
/// "mining", "staking", "market", "swaps". Kept on this device only.
pub(crate) fn muted(dir: &Path) -> Vec<String> {
    fs::read(dir.join("notifications-off.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

#[tauri::command]
fn notifications_muted(app: AppHandle) -> Result<Vec<String>, String> {
    Ok(muted(&folder(&app)?))
}

/// Turns one kind of notification on or off on this device (and tells the
/// server, which sends an iPhone's).
#[tauri::command]
fn set_notification(app: AppHandle, kind: String, on: bool) -> Result<(), String> {
    if !["received", "mining", "staking", "market", "community", "swaps"].contains(&kind.as_str()) {
        return Err("unknown notification".into());
    }
    let dir = folder(&app)?;
    let mut off = muted(&dir);
    off.retain(|k| *k != kind);
    if !on {
        off.push(kind);
    }
    off.sort();
    fs::write(dir.join("notifications-off.json"), serde_json::to_vec(&off).map_err(|error| error.to_string())?).map_err(|error| error.to_string())?;
    #[cfg(mobile)]
    std::thread::spawn(push::sync);
    Ok(())
}

/// Asks for Touch ID or Face ID to open the app, when the person turned
/// that on.
#[tauri::command]
async fn app_unlock() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(biometric::check).await.map_err(|error| error.to_string())?
}

/// This computer's own settings: opening at login, whether closing the
/// window keeps the wallet running, whether updates install by themselves,
/// and whether the computer is kept awake. None on iPhones.
#[tauri::command]
fn computer_settings(app: AppHandle) -> Option<(bool, bool, bool, bool)> {
    #[cfg(desktop)]
    return Some((background::opens_at_login(&app), background::keep_running(), background::updates_itself(&app), awake::on(&app)));
    #[cfg(not(desktop))]
    {
        let _ = app;
        None
    }
}

#[tauri::command]
fn set_computer_setting(app: AppHandle, name: String, on: bool) -> Result<(), String> {
    #[cfg(desktop)]
    match name.as_str() {
        "login" => background::set_opens_at_login(&app, on),
        "running" => {
            background::set_keep_running(&app, on);
            Ok(())
        }
        "updates" => background::set_updates_itself(&app, on),
        "awake" => awake::set(&app, on),
        _ => Err("unknown setting".into()),
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, name, on);
        Err("Not on this device.".into())
    }
}

/// The colour behind the app's page, so its edges and the moments before
/// it draws match the theme.
pub(crate) static BACKDROP: std::sync::Mutex<(u8, u8, u8)> = std::sync::Mutex::new((16, 16, 22));

#[tauri::command]
fn set_backdrop(app: AppHandle, red: u8, green: u8, blue: u8, light: Option<bool>) {
    let light = light.unwrap_or(false);
    // Kept for a mini app's view, which starts out in this colour.
    *BACKDROP.lock().unwrap() = (red, green, blue);
    // (Linux: nothing shows behind the page there, so only the colour is kept.)
    #[cfg(all(desktop, not(target_os = "linux")))]
    if let Some(window) = app.get_window("main") {
        let _ = window.set_background_color(Some(tauri::window::Color(red, green, blue, 255)));
        // The page's own view too: what a Mac fills a just-grown window with
        // until the page has drawn there is this colour, not its grey.
        if let Some(page) = app.get_webview("main") {
            let _ = page.set_background_color(Some(tauri::window::Color(red, green, blue, 255)));
        }
        let _ = window.set_theme(Some(if light { tauri::Theme::Light } else { tauri::Theme::Dark }));
    }
    #[cfg(target_os = "ios")]
    let _ = app.run_on_main_thread(move || keyboard::backdrop(red, green, blue, light));
    #[cfg(any(target_os = "linux", not(any(desktop, target_os = "ios"))))]
    let _ = (app, red, green, blue, light);
}

/// Sets a wallet's icon and shares it with this wallet's other devices.
#[tauri::command]
fn set_wallet_icon(app: AppHandle, address: String, emoji: String) -> Result<(), String> {
    let dir = folder(&app)?;
    contacts::set_icon(&dir, &address, &emoji)?;
    sync_contacts_later(dir);
    Ok(())
}

/// Whether contacts and wallet icons can sync on this device: the open
/// wallet's vault keys are known (they need the wallet unlocked once).
#[tauri::command]
fn vault_ready(app: AppHandle) -> Result<bool, String> {
    let dir = folder(&app)?;
    let Some(wallet) = wallet_file(&dir) else { return Ok(false) };
    Ok(vault::keys(&dir, &wallet, None).is_some())
}

/// Unlocks the open wallet once, with its password or Touch ID / Face ID
/// a moment ago, to work out its vault keys, then syncs. After this,
/// contacts and wallet icons sync by themselves on this device.
#[tauri::command]
async fn vault_unlock(app: AppHandle, password: Option<String>) -> Result<bool, String> {
    let dir = folder(&app)?;
    let wallet = wallet_file(&dir).ok_or("no wallet yet")?;
    tauri::async_runtime::spawn_blocking(move || {
        let password = password.filter(|p| !p.is_empty()).or_else(|| biometric::unlocked(&wallet));
        if vault::keys(&dir, &wallet, password.as_deref()).is_none() {
            return Err(if has_password(&wallet) { "That is not this wallet's password.".to_string() } else { "This wallet can't be opened.".to_string() });
        }
        vault::sync_all(&dir, Some(&wallet))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn delete_contact(app: AppHandle, address: String) -> Result<(), String> {
    let dir = folder(&app)?;
    contacts::delete(&dir, &address)?;
    sync_contacts_later(dir);
    Ok(())
}

/// One payment as the window shows it.
#[derive(Serialize)]
struct ActivityView {
    direction: activity::Direction,
    kind: Option<activity::Kind>,
    amount: String,
    fee: Option<String>,
    counterparty: Option<String>,
    time: u64,
    /// "staked", "unstake" or "commission" for a staking order, "sell" or
    /// "sold" for a trade on the Exchange, "staked-elsewhere" or
    /// "staking-elsewhere" for staking on another device.
    note: Option<String>,
}

/// The wallet's payments, newest first.
#[tauri::command]
fn activity(app: AppHandle) -> Result<Vec<ActivityView>, String> {
    let dir = folder(&app)?;
    let (address, _) = peek(&wallet_file(&dir).ok_or("no wallet yet")?)?;
    Ok(activity::list(&dir, &address.to_string())
        .into_iter()
        .map(|entry| ActivityView {
            direction: entry.direction,
            kind: entry.kind,
            amount: money::show(entry.amount as i128),
            fee: (entry.fee > 0).then(|| money::show(entry.fee as i128)),
            counterparty: entry.counterparty,
            time: entry.time,
            note: entry.note,
        })
        .collect())
}

/// The fee and the balance afterwards for an amount being typed.
#[tauri::command]
fn quote(amount: String) -> money::Quote {
    let balance = *LAST_BALANCE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    money::quote(&money::fees(GENESIS), balance, &amount)
}

/// Sends `amount` to the address `to` and waits until it is final.
#[tauri::command]
async fn send_payment(app: AppHandle, to: String, amount: String, password: Option<String>) -> Result<send::Sent, String> {
    send_payment_inner(app, to, amount, None, None, password).await
}

/// The same payment, but only under the order number the shop reviewed. If
/// another payment is ahead, it finishes and this one is not signed.
#[tauri::command]
async fn send_payment_at(app: AppHandle, to: String, amount: String, at: u64, expected_from: Option<String>, password: Option<String>) -> Result<send::Sent, String> {
    send_payment_inner(app, to, amount, Some(at), expected_from, password).await
}

async fn send_payment_inner(app: AppHandle, to: String, amount: String, at: Option<u64>, expected_from: Option<String>, password: Option<String>) -> Result<send::Sent, String> {
    let to: AccountId = to.trim().parse().map_err(|_| "That is not an Orien address. An address is 64 letters and digits.".to_string())?;
    let amount = money::read(&amount)?;
    let dir = folder(&app)?;
    let wallet_file = wallet_file(&dir).ok_or("no wallet yet")?;
    let genesis = genesis_file(&dir)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _turn = TURNS.take();
        // Each payment is approved on its own: its password typed, or a
        // Touch ID or Face ID answered for it (not one from a few minutes
        // ago, which only keeps a swap's later steps from asking again).
        if password.as_deref().is_none_or(str::is_empty) && biometric::enabled(&wallet_file) && !biometric::take_fresh(&wallet_file) {
            return Err("password: needed".into());
        }
        let mut wallet = open_signing(&wallet_file, password.as_deref())?;
        let _ = vault::keys(&dir, &wallet_file, password.as_deref());
        if to == wallet.address() {
            return Err("That is this wallet's own address.".into());
        }
        let client = wallet_client(&genesis)?;
        let fees = money::fees(GENESIS);
        let kind = orien_ledger::Kind::Payment;
        let sent = if let Some(expected) = expected_from {
            // Collectables journals a specific wallet and sequence before approval.
            // Never finish a different pending order (even one with the same price).
            if expected != wallet.address().to_string() {
                return Err("The selected wallet changed.".into());
            }
            let total = i128::from(amount) + i128::from(fees.on(&kind, amount));
            send::send_order_checked(&client, &mut wallet, fees, kind, to, amount, at, |status, pending| {
                if Some(status.seq) != at || !pending.is_empty() || !status.locks.is_empty() {
                    return Err("Check your pending payment in Activity.".into());
                }
                if status.spendable.is_some_and(|balance| balance < total) {
                    return Err("Insufficient funds for this purchase.".into());
                }
                Ok(())
            })
        } else {
            send::send_order_at(&client, &mut wallet, fees, kind, to, amount, at)
        };
        if let Ok(sent) = &sent {
            record_sent(&dir, &wallet.address().to_string(), sent);
        }
        sent
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Writes an order that just became final into the wallet's activity: a
/// payment, or a staking order, of which only coins staked left the balance.
fn record_sent(dir: &Path, address: &str, sent: &send::Sent) {
    let left = match sent.note {
        Some("unstake" | "commission") => 0,
        _ => sent.amount,
    };
    activity::sent_as(dir, address, left, sent.fee, &sent.to, Some(sent.seq), sent.note);
}

/// What this wallet has behind validators, the validators the network
/// lists, and whether it takes orders to stake behind them yet.
#[tauri::command]
async fn staking_now(app: AppHandle) -> Result<staking::Staking, String> {
    let dir = folder(&app)?;
    let wallet = wallet_file(&dir).ok_or("no wallet yet")?;
    let genesis = genesis_file(&dir)?;
    tauri::async_runtime::spawn_blocking(move || {
        if UPDATING.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("The app is updating.".into());
        }
        // This view reads the public address and network proofs only. It never
        // records activity or signs an order, so a balance/history refresh need
        // not block it. Check the selection again after the network round trips.
        let (address, _) = peek(&wallet)?;
        let client = connect(&genesis)?;
        let snapshot = staking::now(&client, &address, GENESIS)?;
        if wallet_file(&dir).as_ref() != Some(&wallet) || peek(&wallet)?.0 != address {
            return Err("The selected wallet changed.".into());
        }
        Ok(snapshot)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// What each of these wallets has staked, null for one that
/// couldn't be read. Public records, read only.
#[tauri::command]
async fn staking_positions(
    app: AppHandle,
    addresses: Vec<String>,
) -> Result<std::collections::BTreeMap<String, Option<staking::Held>>, String> {
    let genesis = genesis_file(&folder(&app)?)?;
    tauri::async_runtime::spawn_blocking(move || staking::positions_of(&connect(&genesis)?, addresses, GENESIS))
        .await
        .map_err(|error| error.to_string())?
}

/// The validators as Orien Network lists them: who runs each, and the
/// checks each must pass before the app offers it.
#[tauri::command]
async fn staking_validators() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(board::validators).await.map_err(|error| error.to_string())?
}

/// Whether validators would take a staking order, before anything is
/// signed: the fee, and anything the owner should know first.
#[tauri::command]
async fn staking_check(
    app: AppHandle,
    action: String,
    validator: Option<String>,
    amount: Option<String>,
    percent: Option<String>,
) -> Result<staking::Checked, String> {
    let dir = folder(&app)?;
    let wallet = wallet_file(&dir).ok_or("no wallet yet")?;
    let genesis = genesis_file(&dir)?;
    tauri::async_runtime::spawn_blocking(move || {
        let (address, _) = peek(&wallet)?;
        let asked = staking::asked(&action, &address, validator.as_deref(), amount.as_deref(), percent.as_deref())?;
        let _turn = TURNS.take();
        let client = connect(&genesis)?;
        let balance = *LAST_BALANCE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        staking::check(&client, &address, &asked, balance, GENESIS)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Stakes behind a validator, asks coins back from behind one, or sets this
/// wallet's validator's commission, and waits until the order is final.
/// Checked against the last checkpoint first: an order validators refuse
/// would hold the account up, as its one-time key cannot sign another.
#[tauri::command]
async fn staking_send(
    app: AppHandle,
    action: String,
    validator: Option<String>,
    amount: Option<String>,
    percent: Option<String>,
    password: Option<String>,
) -> Result<send::Sent, String> {
    let dir = folder(&app)?;
    let wallet_file = wallet_file(&dir).ok_or("no wallet yet")?;
    let genesis = genesis_file(&dir)?;
    tauri::async_runtime::spawn_blocking(move || {
        let (address, _) = peek(&wallet_file)?;
        let asked = staking::asked(&action, &address, validator.as_deref(), amount.as_deref(), percent.as_deref())?;
        let _turn = TURNS.take();
        // Approved on its own, like a payment.
        if password.as_deref().is_none_or(str::is_empty) && biometric::enabled(&wallet_file) && !biometric::take_fresh(&wallet_file) {
            return Err("password: needed".into());
        }
        let mut wallet = open_signing(&wallet_file, password.as_deref())?;
        let _ = vault::keys(&dir, &wallet_file, password.as_deref());
        let client = connect(&genesis)?;
        let balance = *LAST_BALANCE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        asked.sendable()?;
        staking::check(&client, &address, &asked, balance, GENESIS)?;
        let kind = asked.order(&client, &address)?;
        let sent = send::send_order(&client, &mut wallet, money::fees(GENESIS), kind, asked.to, asked.amount);
        if let Ok(sent) = &sent {
            record_sent(&dir, &address.to_string(), sent);
        }
        sent
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Swaps run with the app's client and wallet.
fn with_swaps<T: Send + 'static>(
    app: &AppHandle,
    password: Option<String>,
    work: impl FnOnce(&Path, &swaps::AppOrien) -> Result<T, String> + Send + 'static,
) -> tauri::async_runtime::JoinHandle<Result<T, String>> {
    let dir = folder(app);
    tauri::async_runtime::spawn_blocking(move || {
        let dir = dir?;
        let wallet_file = wallet_file(&dir).ok_or("no wallet yet")?;
        let genesis = genesis_file(&dir)?;
        if UPDATING.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("The app is updating.".into());
        }
        let _turn = TURNS.take();
        let client = connect(&genesis)?;
        let orien = swaps::AppOrien {
            client: &client,
            wallet_file,
            password,
            fees: money::fees(GENESIS),
            network: network_id().unwrap_or_default(),
            epoch_seconds: serde_json::from_str::<orien_ledger::Genesis>(GENESIS).map_or(3_600, |genesis| genesis.epoch_seconds),
        };
        work(&dir, &orien)
    })
}

fn views(swaps: &[swaps::Kept]) -> Vec<swaps::View> {
    let mut views: Vec<swaps::View> = swaps.iter().map(swaps::view).collect();
    views.sort_by_key(|view| std::cmp::Reverse(view.created));
    views
}

/// Every swap this wallet has made, newest first.
#[tauri::command]
fn swap_list(app: AppHandle) -> Result<Vec<swaps::View>, String> {
    Ok(views(&swaps::load(&folder(&app)?)))
}

/// Sells `orn` ORN for `btc` Bitcoin to the Orien address `buyer`: locks the
/// ORN for them and makes the offer code.
#[tauri::command]
async fn swap_sell(app: AppHandle, buyer: String, orn: String, btc: String, payout: String, password: Option<String>) -> Result<swaps::View, String> {
    let orn = money::read(&orn)?;
    let sats = swaps::read_btc(&btc)?;
    with_swaps(&app, password, move |dir, orien| {
        // Saved with its secret before anything is signed; then the ORN are
        // locked, and the swap saved again.
        let kept = swaps::sell(orien, &buyer, orn, sats, &payout)?;
        let mut all = swaps::load(dir);
        all.push(kept);
        swaps::save(dir, &all)?;
        let (_, chain) = swaps::bitcoin();
        let kept = all.last_mut().expect("just added");
        swaps::advance(orien, &chain, kept);
        let view = swaps::view(kept);
        let problem = kept.problem.clone();
        swaps::save(dir, &all)?;
        match problem {
            Some(problem) if problem.starts_with("password:") => Err(problem),
            _ => Ok(view),
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Takes up a seller's offer: checks it on Orien and makes the reply code.
#[tauri::command]
async fn swap_buy(app: AppHandle, offer: String, refund: String) -> Result<swaps::View, String> {
    with_swaps(&app, None, move |dir, orien| {
        let kept = swaps::buy(orien, &offer, &refund)?;
        let mut all = swaps::load(dir);
        if all.iter().any(|known| known.id == kept.id) {
            return Err("This offer is already taken up here.".into());
        }
        all.push(kept.clone());
        swaps::save(dir, &all)?;
        Ok(swaps::view(&kept))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The seller pastes the buyer's reply.
#[tauri::command]
async fn swap_accept(app: AppHandle, id: String, reply: String) -> Result<swaps::View, String> {
    with_swaps(&app, None, move |dir, orien| {
        let mut all = swaps::load(dir);
        let kept = all.iter_mut().find(|kept| kept.id == id).ok_or("That swap is not here.")?;
        swaps::accept(orien, kept, &reply)?;
        let view = swaps::view(kept);
        swaps::save(dir, &all)?;
        Ok(view)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The smallest swap that can complete at Bitcoin's fee rate now, in BTC,
/// as the explorers report it.
#[tauri::command]
async fn swap_smallest() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let (_, chain) = swaps::bitcoin();
        let rate = chain.fee_rate().map_err(|error| error.to_string())?;
        Ok(swaps::show_btc(orien_swap::swap::smallest_now(rate)))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Moves every unfinished swap along, and this wallet's swaps on the swap
/// board, starting their swaps as their turn comes. The window calls this
/// every so often. Claiming ORN signs, so it may need the wallet's password.
#[tauri::command]
async fn swap_step(app: AppHandle, password: Option<String>) -> Result<serde_json::Value, String> {
    with_swaps(&app, password, move |dir, orien| {
        let mut all = swaps::load(dir);
        // The board is asked first, so a swap it starts is moved along at
        // once; if it can't be reached, the swaps here still move.
        let (mine, board_problem) = match board::drive(orien, dir, &mut all) {
            Ok(mine) => (mine, None),
            Err(error) => (serde_json::json!([]), Some(error)),
        };
        // SOL swaps, the main kind: the board's first, then each one's steps.
        let mut sol = solswaps::load(dir);
        if let Err(error) = board::drive_sol(orien, dir, &mine, &mut sol) {
            eprintln!("swap board SOL offers: {error}");
        }
        if swaps::active(&all) {
            swaps::step(orien, dir, &mut all)?;
            // A swap that just finished is marked on the board now.
            let _ = board::drive(orien, dir, &mut all);
        }
        if solswaps::active(&sol) {
            solswaps::step_all(orien, dir, &mut sol)?;
        }
        // SOL left at a one-time address whose order was lost goes back.
        orders::rescue(dir);
        let mut funded = orders::load(dir);
        if orders::active(&funded) {
            funded = orders::step_all(orien, dir)?;
        }
        let mut sol_views: Vec<solswaps::View> = sol.iter().map(solswaps::view).collect();
        sol_views.sort_by_key(|view| std::cmp::Reverse(view.created));
        let mut order_views: Vec<orders::View> = funded.iter().map(orders::view).collect();
        order_views.sort_by_key(|view| std::cmp::Reverse(view.created));
        // Offers taken down because the wallet couldn't lock their ORN.
        let withdrawn: Vec<serde_json::Value> =
            board::withdrawn().into_iter().map(|(offer, orn)| serde_json::json!({ "offer": offer, "orn": money::show(orn as i128) })).collect();
        Ok(serde_json::json!({ "swaps": views(&all), "sol_swaps": sol_views, "funded_orders": order_views, "waiting": board::waiting(dir, &mine), "problem": board_problem, "withdrawn": withdrawn }))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The swap board's open offers, and Bitcoin's dollar price. Needs no
/// sign-in.
#[tauri::command]
async fn board_offers(app: AppHandle) -> Result<serde_json::Value, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::offers(&dir)).await.map_err(|error| error.to_string())?
}

/// Tells the board this wallet is open, so the person's offers can be taken.
/// Light and on its own: the swaps' slower steps (which ask the network)
/// can take a while, and an open wallet must never look closed meanwhile.
#[tauri::command]
async fn board_here(app: AppHandle) -> Result<(), String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::mine(&dir).map(|_| ())).await.map_err(|error| error.to_string())?
}

/// Who is signed in to the swap board, if anyone.
#[tauri::command]
async fn board_me(app: AppHandle) -> Result<Option<serde_json::Value>, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::me(&dir)).await.map_err(|error| error.to_string())?
}

#[tauri::command]
async fn board_email_start(app: AppHandle, email: String) -> Result<(), String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::email_start(&dir, &email)).await.map_err(|error| error.to_string())?
}

/// Signs in with the emailed code: false when the email has no account yet
/// and a name is wanted.
#[tauri::command]
async fn board_email_finish(app: AppHandle, email: String, code: String, name: Option<String>) -> Result<bool, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::email_finish(&dir, &email, &code, name.as_deref())).await.map_err(|error| error.to_string())?
}

#[tauri::command]
async fn board_sign_out(app: AppHandle) -> Result<(), String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::sign_out(&dir)).await.map_err(|error| error.to_string())?
}

/// Posts an offer of `orn` ORN for `btc` Bitcoin, paid to `payout`.
#[tauri::command]
async fn board_post(app: AppHandle, orn: String, btc: String, payout: String, password: Option<String>) -> Result<(), String> {
    let orn = money::read(&orn)?;
    let sats = swaps::read_btc(&btc)?;
    let dir = folder(&app)?;
    let wallet = wallet_file(&dir).ok_or("no wallet yet")?;
    tauri::async_runtime::spawn_blocking(move || {
        // Posting approves the offer: the wallet must open now, with the
        // password typed or Touch ID a moment ago, so it can lock the ORN
        // later with no one there.
        let password = password.filter(|p| !p.is_empty()).or_else(|| biometric::unlocked(&wallet));
        if has_password(&wallet) {
            Wallet::open(&wallet, password.as_deref()).map_err(|error| match error.downcast_ref::<OpenError>() {
                Some(OpenError::NeedsPassword) => "password: needed".to_string(),
                Some(OpenError::WrongPassword) => "password: wrong".to_string(),
                None => format!("could not open the wallet: {error}"),
            })?;
        }
        board::post(&dir, &wallet, orn, sats, &payout, password.as_deref().filter(|_| has_password(&wallet)))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Whether SOL swaps are open in this copy of the app: on Solana's test
/// network for test copies; on Solana itself once the lock is live there.
/// What's wrong with a SOL payout address as the seller types it, if
/// anything.
#[tauri::command]
async fn sol_payout_check(payout: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || solswaps::payout_problem(&payout)).await.unwrap_or(None)
}

#[tauri::command]
async fn collection_preview(app: AppHandle, asset: draft_media::DraftMedia) -> Result<tauri::ipc::Response, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::collection_preview(&dir, asset)).await.map_err(|error| error.to_string())?
}

/// A signed-in Market call: listings, messages, payment requests, reports.
#[tauri::command]
async fn market_call(app: AppHandle, method: String, path: String, body: Option<serde_json::Value>) -> Result<serde_json::Value, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::market_call(&dir, &method, &path, body)).await.map_err(|error| error.to_string())?
}

/// Pictures the person picked, the only files a listing picture may be
/// sent from.
static PICKED: std::sync::Mutex<Vec<tauri_plugin_dialog::FilePath>> = std::sync::Mutex::new(Vec::new());

fn read_picture(_app: &AppHandle, path: tauri_plugin_dialog::FilePath, max_mb: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    #[cfg(target_os = "android")]
    let file = {
        use tauri_plugin_fs::{FsExt, OpenOptions};
        let mut options = OpenOptions::new();
        options.read(true);
        _app.fs().open(path, options)
    };
    #[cfg(not(target_os = "android"))]
    let file = fs::File::open(path.into_path().map_err(|e| e.to_string())?);
    let limit = max_mb * 1024 * 1024;
    let mut bytes = Vec::new();
    file.map_err(|e| e.to_string())?.take(limit as u64 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() > limit { return Err(format!("That picture is too big. Pick one under {max_mb} MB.")); }
    Ok(bytes)
}

fn picked_picture(app: &AppHandle, id: &str) -> Result<Vec<u8>, String> {
    let file = PICKED.lock().unwrap_or_else(|p| p.into_inner()).iter().find(|f| f.to_string() == id).cloned()
        .ok_or("Pick the picture again.")?;
    read_picture(app, file, 8)
}

/// Picks up to `room` pictures for a listing: their paths, and each as a
/// data: URL to show before it's sent.
#[tauri::command]
async fn market_pick_pictures(app: AppHandle, room: usize) -> Result<Vec<serde_json::Value>, String> {
    use base64::Engine;
    let picked = app.dialog().file().add_filter("Pictures", &["jpg", "jpeg", "png", "webp", "gif"]).blocking_pick_files().unwrap_or_default();
    let mut out = Vec::new();
    for file in picked.into_iter().take(room) {
        let path = file.to_string();
        let bytes = read_picture(&app, file.clone(), 8)?;
        PICKED.lock().unwrap_or_else(|p| p.into_inner()).push(file);
        let kind = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) { "image/png" } else if bytes.starts_with(b"RIFF") { "image/webp" } else if bytes.starts_with(b"GIF") { "image/gif" } else { "image/jpeg" };
        out.push(serde_json::json!({ "path": path, "url": format!("data:{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)) }));
    }
    Ok(out)
}

/// Sends a picked picture to listing `id`.
#[tauri::command]
async fn market_listing_picture(app: AppHandle, id: i64, path: String) -> Result<serde_json::Value, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::listing_picture(&dir, id, &picked_picture(&app, &path)?)).await.map_err(|error| error.to_string())?
}

/// GIFs from KLIPY, trending or searched, a page at a time.
#[tauri::command]
async fn klipy_gifs(app: AppHandle, q: String, page: u32) -> Result<serde_json::Value, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::klipy(&dir, &q, page)).await.map_err(|error| error.to_string())?
}

// The phone renders postcards in memory. No paths from the webview and
// no broad photo-library permissions are needed to export or post one.
#[cfg(mobile)]
fn postcard_bytes(png: &str) -> Result<Vec<u8>, String> {
    use base64::Engine;
    let payload = png.strip_prefix("data:image/png;base64,").ok_or("invalid")?;
    if payload.len() > 11_184_812 { return Err("invalid".into()); }
    let data = base64::engine::general_purpose::STANDARD.decode(payload).map_err(|_| "invalid")?;
    if data.len() > 8 * 1024 * 1024 || !data.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") {
        return Err("invalid".into());
    }
    Ok(data)
}

#[cfg(mobile)]
#[tauri::command]
async fn upload_postcard(app: AppHandle, viewer: i64, png: String) -> Result<serde_json::Value, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let image = postcard_bytes(&png)?;
        let account = board::me(&dir)?.ok_or("signed-out")?;
        if account["id"].as_i64() != Some(viewer) { return Err("account-changed".into()); }
        board::community_picture(&dir, &image)
    }).await.map_err(|_| "unavailable")?
}

#[cfg(mobile)]
#[tauri::command]
async fn save_postcard(app: AppHandle, png: String) -> Result<bool, String> {
    export_image(app, png, true).await
}

#[cfg(mobile)]
#[tauri::command]
async fn save_image(app: AppHandle, data: String) -> Result<bool, String> {
    export_image(app, data, false).await
}

#[cfg(mobile)]
async fn export_image(app: AppHandle, data: String, postcard: bool) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (ext, bytes) = if postcard { ("png", postcard_bytes(&data)?) } else { image_export::decode(&data)? };
        let name = if postcard { "Orienverse.png".to_owned() } else { format!("Orien.{ext}") };
        #[cfg(target_os = "ios")]
        {
            app.run_on_main_thread(move || keyboard::share_file(if postcard { "Orienverse" } else { "" }, Some(&bytes), &name))
                .map_err(|_| "unavailable")?;
        }
        #[cfg(target_os = "android")]
        {
            use std::io::Write;
            use tauri_plugin_fs::{FsExt, OpenOptions};
            let Some(file) = app.dialog().file().set_file_name(name)
                .add_filter(ext.to_ascii_uppercase(), &[ext]).blocking_save_file() else { return Ok(false) };
            let mut options = OpenOptions::new();
            options.write(true).truncate(true);
            let mut output = app.fs().open(file, options).map_err(|e| e.to_string())?;
            output.write_all(&bytes).map_err(|e| e.to_string())?;
        }
        Ok(true)
    }).await.map_err(|_| "unavailable")?
}

/// Sends a picked picture for a Community post.
#[tauri::command]
async fn community_picture(app: AppHandle, path: String) -> Result<serde_json::Value, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::community_picture(&dir, &picked_picture(&app, &path)?)).await.map_err(|error| error.to_string())?
}

/// Shows a notification the Mac's own way (UNUserNotificationCenter, which
/// the app asks permission from), as the notification plugin's older route
/// is dropped silently on current macOS. False where this isn't a Mac.
#[tauri::command]
fn mac_notify(title: String, body: String) -> bool {
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::NSString;
        use objc2_user_notifications::{UNMutableNotificationContent, UNNotificationRequest, UNNotificationSound, UNUserNotificationCenter};
        if objc2_foundation::NSBundle::mainBundle().bundleIdentifier().is_none() {
            return false;
        }
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(&title));
        content.setBody(&NSString::from_str(&body));
        content.setSound(Some(&UNNotificationSound::defaultSound()));
        let id = NSString::from_str(&format!("orien-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&id, &content, None);
        UNUserNotificationCenter::currentNotificationCenter().addNotificationRequest_withCompletionHandler(&request, None);
        return true;
    }
    #[allow(unreachable_code)]
    {
        let _ = (title, body);
        false
    }
}

/// iPhones: shares the address (and its QR picture, a PNG in base64)
/// with the system's share sheet. Elsewhere the page shares by itself.
#[tauri::command]
fn share_address(app: AppHandle, text: String, picture: Option<String>) {
    #[cfg(target_os = "ios")]
    {
        use base64::Engine;
        let png = picture.and_then(|p| base64::engine::general_purpose::STANDARD.decode(p).ok());
        let _ = app.run_on_main_thread(move || keyboard::share(&text, png.as_deref()));
    }
    #[cfg(not(target_os = "ios"))]
    let _ = (app, text, picture);
}

/// The number on the Dock icon (none for 0). Tauri's badge call says it
/// worked but leaves the Dock blank here, so this asks AppKit directly.
#[tauri::command]
fn dock_badge(app: AppHandle, count: u32) {
    #[cfg(target_os = "macos")]
    let _ = app.run_on_main_thread(move || unsafe {
        use objc2::msg_send;
        use objc2::runtime::{AnyClass, AnyObject};
        use objc2_foundation::NSString;
        let Some(class) = AnyClass::get(c"NSApplication") else { return };
        let shared: *mut AnyObject = msg_send![class, sharedApplication];
        if shared.is_null() {
            return;
        }
        let tile: *mut AnyObject = msg_send![shared, dockTile];
        if tile.is_null() {
            return;
        }
        let label = (count > 0).then(|| NSString::from_str(&count.to_string()));
        let ptr: *const NSString = label.as_deref().map_or(std::ptr::null(), |l| l as *const NSString);
        let _: () = msg_send![tile, setBadgeLabel: ptr];
    });
    #[cfg(not(target_os = "macos"))]
    let _ = (app, count);
}


/// A page of Market listings.
#[tauri::command]
async fn market_listings(app: AppHandle, category: String, text: String, offset: u32) -> Result<serde_json::Value, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::listings(&dir, &category, &text, offset)).await.map_err(|error| error.to_string())?
}

/// One Market listing with its seller.
#[tauri::command]
async fn market_listing(app: AppHandle, id: i64) -> Result<serde_json::Value, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::listing(&dir, id)).await.map_err(|error| error.to_string())?
}

/// A seller's Market profile and listings.
#[tauri::command]
async fn market_profile(app: AppHandle, id: i64) -> Result<serde_json::Value, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::profile(&dir, id)).await.map_err(|error| error.to_string())?
}

/// Marketplace profiles matching a name, for Send.
#[tauri::command]
async fn market_search(app: AppHandle, text: String) -> Result<serde_json::Value, String> {
    let dir = folder(&app).ok();
    tauri::async_runtime::spawn_blocking(move || board::search(dir.as_deref(), &text)).await.map_err(|error| error.to_string())?
}

/// A marketplace picture by name, as a data: URL, from the app's own copy.
#[tauri::command]
async fn market_image(app: AppHandle, name: String) -> Option<String> {
    let dir = folder(&app).ok()?;
    tauri::async_runtime::spawn_blocking(move || board::image(&dir, &name)).await.ok().flatten()
}

/// A Theme Store picture, fetched and not kept.
#[tauri::command]
async fn theme_store_picture(name: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || board::passing_image(&name)).await.ok().flatten()
}

/// Deletes the Orien Network account for good, `confirm` being its name.
#[tauri::command]
async fn board_delete_account(app: AppHandle, confirm: String) -> Result<(), String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::delete_account(&dir, &confirm)).await.map_err(|error| error.to_string())?
}

/// Takes the profile's banner away.
#[tauri::command]
async fn board_banner_remove(app: AppHandle) -> Result<(), String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::remove_banner(&dir)).await.map_err(|error| error.to_string())?
}

#[cfg(any(target_os = "ios", target_os = "android"))]
#[tauri::command]
async fn nexus_request(app: AppHandle, request: board::NexusRequest) -> Result<serde_json::Value, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::nexus(&dir, request)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn articles_list(app: AppHandle) -> Result<serde_json::Value, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::articles(&dir)).await.map_err(|error| error.to_string())?
}

#[tauri::command]
async fn article_get(app: AppHandle, slug: String) -> Result<serde_json::Value, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::article(&dir, &slug)).await.map_err(|error| error.to_string())?
}

/// Your rigs: every mining machine of the signed-in account.
#[cfg(not(android_play))]
#[tauri::command]
async fn rigs_list(app: AppHandle) -> Result<Option<serde_json::Value>, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::rigs(&dir)).await.map_err(|error| error.to_string())?
}

#[cfg(not(android_play))]
#[tauri::command]
async fn rigs_new_code(app: AppHandle) -> Result<String, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::rigs_new_code(&dir)).await.map_err(|error| error.to_string())?
}

#[cfg(not(android_play))]
#[tauri::command]
async fn rig_rename(app: AppHandle, id: String, name: String) -> Result<(), String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::rig_rename(&dir, &id, &name)).await.map_err(|error| error.to_string())?
}

#[cfg(not(android_play))]
#[tauri::command]
async fn rig_remove(app: AppHandle, id: String) -> Result<(), String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::rig_remove(&dir, &id)).await.map_err(|error| error.to_string())?
}

#[cfg(not(android_play))]
#[tauri::command]
async fn rigs_remove(app: AppHandle, ids: Vec<String>) -> Result<Option<Vec<String>>, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::rigs_remove(&dir, &ids)).await.map_err(|error| error.to_string())?
}

/// This app's own report for Your rigs, named after this computer.
#[cfg(not(android_play))]
#[tauri::command]
async fn rig_report(app: AppHandle, report: serde_json::Value) -> Result<Option<String>, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || rig_report_now(&dir, report)).await.map_err(|error| error.to_string())?
}

/// Sends this app's line in Your rigs, with this machine's name, version
/// and system added.
#[cfg(not(android_play))]
pub fn rig_report_now(dir: &std::path::Path, mut report: serde_json::Value) -> Result<Option<String>, String> {
    report["name"] = serde_json::json!(board::machine_name());
    report["version"] = serde_json::json!(env!("CARGO_PKG_VERSION"));
    report["system"] = serde_json::json!(format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH));
    report["machine"] = serde_json::json!(orien_net::machine::tag());
    board::rig_report_app(dir, report)
}

/// The account's wallets: which are verified, which wait for their payment.
#[tauri::command]
async fn board_wallet_states(app: AppHandle) -> Result<serde_json::Value, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::wallet_states(&dir)).await.map_err(|error| error.to_string())?
}

/// Saves the marketplace profile: name, a few lines about you, your
/// Telegram, X and Discord usernames, and who can message you.
#[tauri::command]
async fn board_profile_save(app: AppHandle, name: String, bio: String, telegram: String, x: String, discord: Option<String>, messages_from: Option<String>) -> Result<(), String> {
    let dir = folder(&app)?;
    let discord = discord.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || board::save_profile(&dir, &name, &bio, &telegram, &x, &discord, messages_from.as_deref()))
        .await
        .map_err(|error| error.to_string())?
}

/// Picks a picture and makes it the profile picture, or with `banner` the
/// profile's wide banner. False if none was picked.
#[tauri::command]
async fn board_picture_pick(app: AppHandle, banner: Option<bool>) -> Result<bool, String> {
    let banner = banner.unwrap_or(false);
    let dir = folder(&app)?;
    let picked = app.dialog().file().add_filter("Pictures", &["jpg", "jpeg", "png", "webp", "gif"]).blocking_pick_file();
    let Some(file) = picked else { return Ok(false) };
    tauri::async_runtime::spawn_blocking(move || board::set_picture(&dir, &read_picture(&app, file, 10)?, banner)).await.map_err(|error| error.to_string())??;
    Ok(true)
}

/// Picks a picture and makes it the one for the validator this wallet
/// backs, apart from the account's own. False if none was picked.
#[tauri::command]
async fn validator_picture_pick(app: AppHandle, address: String) -> Result<bool, String> {
    let dir = folder(&app)?;
    let picked = app.dialog().file().add_filter("Pictures", &["jpg", "jpeg", "png", "webp", "gif"]).blocking_pick_file();
    let Some(file) = picked else { return Ok(false) };
    tauri::async_runtime::spawn_blocking(move || board::set_validator_picture(&dir, &address, &read_picture(&app, file, 10)?))
        .await
        .map_err(|error| error.to_string())??;
    Ok(true)
}

/// Marketplace names and pictures for wallet addresses, where the
/// address's owner has a profile.
#[tauri::command]
async fn wallet_profiles(app: AppHandle, addresses: Vec<String>) -> Result<serde_json::Value, String> {
    let dir = folder(&app).ok();
    tauri::async_runtime::spawn_blocking(move || board::lookup(dir.as_deref(), &addresses)).await.map_err(|error| error.to_string())?
}

/// Adds a wallet rebuilt from its recovery phrase on another device: the
/// app's first, or one more. Its name and icon come along.
fn rebuild_wallet(app: &AppHandle, parcel: pair::Parcel) -> Result<String, String> {
    let dir = folder(app)?;
    let master = orien_net::phrase::from_words(&parcel.words).map_err(|error| error.to_string())?;
    let name: String = parcel.name.trim().chars().take(24).collect();
    let name = if name.is_empty() { "Wallet".to_string() } else { name };
    let first = wallet_file(&dir).is_none();
    let path = if first { make_home(&dir)? } else {
        let folder = wallets_folder(&dir)?;
        (1..10_000).map(|n| folder.join(format!("wallet-{n}.wallet"))).find(|p| !p.exists()).ok_or("too many wallets")?
    };
    let address = initialize_wallet(&dir, &path, Some(master), parcel.account.max(1))?.address();
    if !first && known_wallets(&dir).iter().any(|w| w.path != path && Wallet::peek(&w.path).is_ok_and(|(a, _)| a == address)) {
        let _ = fs::remove_file(&path);
        return Err(format!("{name} is already on this device."));
    }
    if first {
        use_shared(app)?;
    }
    let mut settings = settings(&dir);
    settings.wallets.retain(|w| w.path != path);
    settings.wallets.push(Named { path: path.clone(), name: name.clone() });
    settings.current = Some(path);
    save_settings(&dir, &settings)?;
    if let Some(icon) = parcel.icon.filter(|icon| !icon.is_empty()) {
        let _ = contacts::set_icon(&dir, &address.to_string(), &icon);
    }
    Ok(name)
}

/// A wallet's 24-word recovery phrase, to show its owner: needs the wallet
/// unlocked (Touch ID or Face ID a moment before, or its password).
#[tauri::command]
async fn wallet_phrase(app: AppHandle, path: String, password: Option<String>) -> Result<RecoveryBackup, String> {
    let dir = folder(&app)?;
    let path = known(&dir, &path)?;
    tauri::async_runtime::spawn_blocking(move || {
        let wallet = match open_signing(&path, password.as_deref())? {
            Signing::Here(wallet) => wallet,
            _ => Wallet::open(&path, password.as_deref()).map_err(|_| "password: needed".to_string())?,
        };
        let words = wallet.phrase().ok_or("This wallet was brought in from a file, so it has no recovery phrase.")?;
        Ok(RecoveryBackup {
            account: wallet.account_number().ok_or("Missing account number.")?,
            words: words.into_iter().map(str::to_string).collect(),
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Starts moving a wallet to another device: the code to show.
#[tauri::command]
async fn pair_offer() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(pair::offer).await.map_err(|error| error.to_string())?
}

/// The emoji to compare once the other device has joined; None until then.
#[tauri::command]
async fn pair_offer_wait() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(pair::offer_wait).await.map_err(|error| error.to_string())?
}

/// Sends the wallet at `path`, sealed, once the emoji match. Needs the
/// wallet unlocked: Touch ID or Face ID a moment before, or its password.
#[tauri::command]
async fn pair_offer_send(app: AppHandle, path: String, password: Option<String>) -> Result<(), String> {
    let dir = folder(&app)?;
    let path = known(&dir, &path)?;
    tauri::async_runtime::spawn_blocking(move || {
        let wallet = match open_signing(&path, password.as_deref())? {
            Signing::Here(wallet) => wallet,
            _ => Wallet::open(&path, password.as_deref()).map_err(|_| "password: needed".to_string())?,
        };
        let words = wallet.phrase().ok_or("This wallet has no recovery phrase, so it can't be moved this way.")?.join(" ");
        let account = wallet.account_number().unwrap_or(1);
        let name = known_wallets(&dir).into_iter().find(|w| w.path == path).map(|w| w.name).unwrap_or_else(|| "Wallet".into());
        let icon = contacts::icons(&dir).get(&wallet.address().to_string()).map(|icon| icon.emoji.clone());
        pair::offer_send(&pair::Parcel { words, account, name, icon })
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Joins with a code from the other device: the emoji to compare.
#[tauri::command]
async fn pair_join(code: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || pair::join(&code)).await.map_err(|error| error.to_string())?
}

/// The wallet's name once it has arrived and been added ("3 wallets" when
/// several came together); None until then. The first of them opens.
#[tauri::command]
async fn pair_join_wait(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(parcels) = pair::join_wait()? else { return Ok(None) };
        if parcels.len() == 1 {
            return rebuild_wallet(&app, parcels.into_iter().next().ok_or("nothing arrived")?).map(Some);
        }
        let dir = folder(&app)?;
        let mut added: Vec<(String, Option<PathBuf>)> = Vec::new();
        let mut last_error = None;
        for parcel in parcels {
            match rebuild_wallet(&app, parcel) {
                Ok(name) => added.push((name, settings(&dir).current)),
                Err(error) => last_error = Some(error),
            }
        }
        let Some((first, path)) = added.first().cloned() else {
            return Err(match last_error {
                Some(error) if error.ends_with("already on this device.") => "These wallets are already on this device.".into(),
                Some(error) => error,
                None => "Nothing arrived.".into(),
            });
        };
        let mut chosen = settings(&dir);
        chosen.current = path;
        save_settings(&dir, &chosen)?;
        Ok(Some(if added.len() == 1 { first } else { format!("{} wallets", added.len()) }))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// "Use my other device": the code this new device shows.
#[tauri::command]
async fn pair_invite() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(pair::invite).await.map_err(|error| error.to_string())?
}

/// The emoji to compare once the other device has typed the code; None
/// until then.
#[tauri::command]
async fn pair_invite_wait() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(pair::invite_wait).await.map_err(|error| error.to_string())?
}

/// "Link a new device": the code the new device shows, typed or scanned.
/// The emoji to compare.
#[tauri::command]
async fn pair_accept(code: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || pair::accept(&code)).await.map_err(|error| error.to_string())?
}

/// The wallets "Link a new device" would send: names, and which need a
/// typed password (no Touch ID or Face ID kept for them).
#[tauri::command]
async fn pair_wallets(app: AppHandle) -> Result<Vec<serde_json::Value>, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        Ok(known_wallets(&dir)
            .into_iter()
            .map(|w| {
                let typed = has_password(&w.path) && !biometric::enabled(&w.path);
                serde_json::json!({ "path": w.path.display().to_string(), "name": w.name, "password": typed })
            })
            .collect())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Sends every wallet, sealed, once the emoji match: one Touch ID or Face
/// ID for those that keep their password in the Keychain, and `passwords`
/// (by path) for the rest. Wallets brought in from a file, with no recovery
/// phrase, stay behind. Errors "password: needed <path>" or "password:
/// wrong <path>" name the wallet to ask about.
#[tauri::command]
async fn pair_accept_send(app: AppHandle, passwords: std::collections::HashMap<String, String>) -> Result<usize, String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let all = known_wallets(&dir);
        let open = |w: &Named| {
            let typed = passwords.get(&w.path.display().to_string()).map(String::as_str);
            match open_signing(&w.path, typed) {
                Ok(Signing::Here(wallet)) => Ok(wallet),
                Ok(_) => Wallet::open(&w.path, typed).map_err(|_| "password: needed".to_string()),
                Err(error) => Err(error),
            }
        };
        // One Touch ID or Face ID for every wallet that needs it.
        let locked: Vec<PathBuf> = all.iter().filter(|w| matches!(open(w), Err(ref e) if e == "password: needed") && biometric::enabled(&w.path)).map(|w| w.path.clone()).collect();
        if !locked.is_empty() {
            biometric::unlock_all(&locked)?;
        }
        let icons = contacts::icons(&dir);
        let mut wallets = Vec::new();
        for w in &all {
            let wallet = open(w).map_err(|error| match error.as_str() {
                "password: needed" | "password: wrong" => format!("{error} {}", w.path.display()),
                _ => error,
            })?;
            let Some(words) = wallet.phrase() else { continue };
            let icon = icons.get(&wallet.address().to_string()).map(|icon| icon.emoji.clone());
            wallets.push(pair::Parcel { words: words.join(" "), account: wallet.account_number().unwrap_or(1), name: w.name.clone(), icon });
        }
        if wallets.is_empty() {
            return Err("None of these wallets has a recovery phrase, so they can't be moved this way.".into());
        }
        let count = wallets.len();
        pair::accept_send(&pair::Bundle { wallets })?;
        Ok(count)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn pair_cancel() {
    let _ = tauri::async_runtime::spawn_blocking(|| {
        pair::cancel_sending();
        pair::cancel_receiving();
    })
    .await;
}

/// A QR code, as an SVG picture, for `text`: the Receive screen's address.
#[tauri::command]
fn qr_code(text: String) -> Option<String> {
    swaps::qr(&text)
}

/// Your address as a QR code with Orien's sun in the middle. It uses the
/// strongest error correction, so the code still reads with its centre
/// covered by the sun.
#[tauri::command]
fn address_qr(text: String) -> Option<String> {
    use qrcode::{Color, EcLevel, QrCode};
    let code = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::H).ok()?;
    let width = code.width();
    let colors = code.to_colors();
    let quiet = 3;
    let size = width + quiet * 2;
    // A round clearing in the middle for the sun: a white disc drawn over
    // the code, cutting the squares under its edge into a clean circle.
    // About a quarter of the code across; the strongest error correction
    // reads the code without what it covers.
    let middle = width as f64 / 2.0;
    let radius = width as f64 * 0.15;
    let mut path = String::new();
    for y in 0..width {
        for x in 0..width {
            if colors[y * width + x] == Color::Dark {
                path.push_str(&format!("M{} {}h1v1h-1z", x + quiet, y + quiet));
            }
        }
    }
    // The sun, drawn in a 400-wide box (the favicon's), scaled to fit well
    // inside the circle.
    let centre = middle + quiet as f64;
    let sun = radius * 2.0 * 0.62;
    let box_at = centre - sun / 2.0;
    let scale = sun / 400.0;
    Some(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size} {size}" shape-rendering="crispEdges"><defs><linearGradient id="orien-sun" x1="76" y1="74" x2="436" y2="442" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#f4b6d4"/><stop offset="0.25" stop-color="#b8c7ff"/><stop offset="0.48" stop-color="#d3b6ff"/><stop offset="0.72" stop-color="#a6ead6"/><stop offset="1" stop-color="#f9dda4"/></linearGradient></defs><rect width="{size}" height="{size}" fill="#fff"/><path d="{path}" fill="#16131f"/><circle cx="{centre}" cy="{centre}" r="{radius}" fill="#fff" shape-rendering="geometricPrecision"/><g transform="translate({box_at} {box_at}) scale({scale}) translate(-56 -58)" fill="url(#orien-sun)" shape-rendering="geometricPrecision"><rect x="239" y="74" width="36" height="66" rx="18"/><rect x="239" y="74" width="36" height="66" rx="18" transform="rotate(-44 256 298)"/><rect x="239" y="74" width="36" height="66" rx="18" transform="rotate(44 256 298)"/><path d="M138 298 A118 118 0 0 1 374 298 Z"/><rect x="76" y="338" width="360" height="40" rx="20"/><rect x="156" y="406" width="200" height="36" rx="18"/></g></svg>"##
    ))
}

/// Opens Orien's website in the phone's or computer's browser. Only this
/// one address, so the page can't be made to open anything else.
#[tauri::command]
fn open_site(app: AppHandle, path: Option<String>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    // A page of orien.network only, such as /developers/apps/.
    let path = path.filter(|p| p.starts_with('/') && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"/-_.#".contains(&b))).unwrap_or_default();
    app.opener().open_url(format!("https://orien.network{path}"), None::<&str>).map_err(|error| error.to_string())
}

/// Opens the network map's details view in the browser, from a Community
/// post about a new validator.
#[tauri::command]
fn open_network_map(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_url("https://explorer.orien.network/map/?view=details", None::<&str>).map_err(|error| error.to_string())
}

/// Opens the place to add a browser extension: Safari's own settings at
/// Orien Wallet's extension (Macs, where the extension comes with the app),
/// Orien Wallet's page on the Chrome Web Store, which Chrome, Edge and
/// Brave all add extensions from, or on Firefox Add-ons. The page opens in the browser named when
/// it's on this computer, otherwise in the usual one.
#[tauri::command]
fn open_extension(app: AppHandle, browser: String) -> Result<(), String> {
    const STORE: &str = "https://chromewebstore.google.com/detail/orien-wallet/oogifphigefggbdlcomcohbjfbgomcmn";
    match browser.as_str() {
        "chrome" | "edge" | "brave" => {
            if !browser::open_in(&browser, STORE) {
                use tauri_plugin_opener::OpenerExt;
                app.opener().open_url(STORE, None::<&str>).map_err(|error| error.to_string())?;
            }
            Ok(())
        }
        #[cfg(target_os = "macos")]
        "safari" => {
            #[link(name = "SafariServices", kind = "framework")]
            unsafe extern "C" {}
            let _ = app.run_on_main_thread(|| {
                use objc2::runtime::AnyObject;
                use objc2::{class, msg_send};
                let id = objc2_foundation::NSString::from_str("network.orien.wallet.safari");
                let done = block2::RcBlock::new(|_: *mut AnyObject| {});
                // SAFETY: a class method of SafariServices with a string and a block.
                unsafe {
                    let _: () = msg_send![class!(SFSafariApplication), showPreferencesForExtensionWithIdentifier: &*id, completionHandler: &*done];
                }
            });
            Ok(())
        }
        "firefox" => {
            const ADDONS: &str = "https://addons.mozilla.org/firefox/addon/orien-wallet/";
            if !browser::open_in("firefox", ADDONS) {
                use tauri_plugin_opener::OpenerExt;
                app.opener().open_url(ADDONS, None::<&str>).map_err(|error| error.to_string())?;
            }
            Ok(())
        }
        _ => Err("That can't be opened.".into()),
    }
}

/// Opens the web page a Community post links to, in the browser. Only
/// web addresses.
#[tauri::command]
fn open_post_link(app: AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let url = url.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) || url.len() > 2048 || url.chars().any(char::is_whitespace) {
        return Err("That link can't be opened.".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|error| error.to_string())
}

/// Opens orien.network's privacy policy or terms of service.
#[tauri::command]
fn open_legal(app: AppHandle, page: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let url = match page.as_str() {
        "privacy" => "https://orien.network/privacy/",
        "terms" => "https://orien.network/terms/",
        _ => return Err("That can't be opened.".into()),
    };
    app.opener().open_url(url, None::<&str>).map_err(|error| error.to_string())
}

/// Opens a way to reach someone from their profile: an email in the mail
/// app, a Telegram or X handle on its site. Only those, built here.
#[tauri::command]
fn open_contact(app: AppHandle, kind: String, value: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let handle = |v: &str| !v.is_empty() && v.len() <= 32 && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let url = match kind.as_str() {
        "email" if value.len() <= 254 && value.contains('@') && !value.chars().any(|c| c.is_whitespace() || "<>\"'?&#/:".contains(c)) => format!("mailto:{value}"),
        "telegram" if handle(&value) => format!("https://t.me/{value}"),
        "x" if handle(&value) => format!("https://x.com/{value}"),
        _ => return Err("That can't be opened.".into()),
    };
    app.opener().open_url(url, None::<&str>).map_err(|error| error.to_string())
}

/// "devnet" for test copies, "mainnet" otherwise: the Solana this app uses.
#[tauri::command]
fn sol_cluster() -> &'static str {
    solswaps::cluster()
}

#[tauri::command]
async fn sol_open() -> bool {
    tauri::async_runtime::spawn_blocking(|| solswaps::lock_live(solswaps::cluster())).await.unwrap_or(false)
}

/// Puts a SOL offer on the board: `orn` ORN for `sol` SOL, paid at
/// `payout`, the seller's own SOL wallet. Approves it, as for Bitcoin.
#[tauri::command]
async fn board_post_sol(app: AppHandle, orn: String, sol: String, payout: String, password: Option<String>) -> Result<(), String> {
    let orn = money::read(&orn)?;
    let lamports = solswaps::read_sol(&sol)?;
    let dir = folder(&app)?;
    let wallet = wallet_file(&dir).ok_or("no wallet yet")?;
    tauri::async_runtime::spawn_blocking(move || {
        let password = password.filter(|p| !p.is_empty()).or_else(|| biometric::unlocked(&wallet));
        if has_password(&wallet) {
            Wallet::open(&wallet, password.as_deref()).map_err(|error| match error.downcast_ref::<OpenError>() {
                Some(OpenError::NeedsPassword) => "password: needed".to_string(),
                Some(OpenError::WrongPassword) => "password: wrong".to_string(),
                None => format!("could not open the wallet: {error}"),
            })?;
        }
        board::post_sol(&dir, &wallet, orn, lamports, &payout, password.as_deref().filter(|_| has_password(&wallet)))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Takes `orn` ORN of SOL offer `offer` (all of it, or part) for this
/// wallet; the buyer pays from `refund`, their own SOL wallet, where
/// anything left over goes back. `lamports` is the price they were shown for
/// it: nothing dearer is taken. Returns the swap's offer id: a part taken is
/// an offer of its own.
#[tauri::command]
async fn board_take_sol(app: AppHandle, offer: i64, refund: String, orn: String, lamports: u64, password: Option<String>) -> Result<i64, String> {
    let orn = money::read(&orn)?;
    let dir = folder(&app)?;
    let wallet = wallet_file(&dir).ok_or("no wallet yet")?;
    let address = Wallet::peek(&wallet).map_err(|error| error.to_string())?.0.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let password = approve_take(&wallet, password)?;
        let (offer, orn) = board::take_sol(&dir, &wallet, offer, orn, lamports, &address, &refund)?;
        approval::approve(&dir, offer, orn, &wallet, password.as_deref());
        Ok(offer)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// A buyer approves once, when taking an offer, so the ORN are claimed by
/// themselves at the end: the wallet must open with what was given (the
/// password, or Touch ID a moment ago). What unlocks it, for the approval.
fn approve_take(wallet: &std::path::Path, password: Option<String>) -> Result<Option<String>, String> {
    let password = password.filter(|p| !p.is_empty()).or_else(|| biometric::unlocked(wallet));
    if !has_password(wallet) {
        return Ok(None);
    }
    Wallet::open(wallet, password.as_deref()).map_err(|error| match error.downcast_ref::<OpenError>() {
        Some(OpenError::NeedsPassword) => "password: needed".to_string(),
        Some(OpenError::WrongPassword) => "password: wrong".to_string(),
        None => format!("could not open the wallet: {error}"),
    })?;
    Ok(password)
}

/// Takes offer `offer` for this wallet; a refund would go to `refund`.
#[tauri::command]
async fn board_take(app: AppHandle, offer: i64, refund: String, orn: String, password: Option<String>) -> Result<(), String> {
    let orn = money::read(&orn)?;
    let dir = folder(&app)?;
    let wallet = wallet_file(&dir).ok_or("no wallet yet")?;
    let address = orien_net::keys::Wallet::peek(&wallet).map_err(|error| error.to_string())?.0.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let password = approve_take(&wallet, password)?;
        board::take(&dir, &wallet, offer, &address, &refund)?;
        approval::approve(&dir, offer, orn, &wallet, password.as_deref());
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Lists this wallet's funded SOL buy orders and fills, newest first.
#[tauri::command]
fn order_list(app: AppHandle) -> Result<Vec<orders::View>, String> {
    let mut list: Vec<orders::View> = orders::load(&folder(&app)?).iter().map(orders::view).collect();
    list.sort_by_key(|v| std::cmp::Reverse(v.created));
    Ok(list)
}

/// Buyer: creates a new funded SOL buy order locally and returns its ID so the
/// UI immediately opens the funding QR screen.
#[tauri::command]
async fn order_create_buy(app: AppHandle, orn: String, sol: String, refund: String, password: Option<String>, filler: Option<String>) -> Result<String, String> {
    let orn = money::read(&orn)?;
    let lamports = solswaps::read_sol(&sol)?;
    let dir = folder(&app)?;
    let wallet = wallet_file(&dir).ok_or("no wallet yet")?;
    tauri::async_runtime::spawn_blocking(move || {
        let password = approve_take(&wallet, password)?;
        orders::create_buy_order(&dir, &wallet, orn, lamports, &refund, password.as_deref(), filler.as_deref())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Seller: starts filling a funded SOL buy order from the order book (0 SOL
/// required in the seller's wallet; verifies finalized Solana fill before locking ORN).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn order_fill_buy(
    app: AppHandle,
    server_id: i64,
    order_pubkey: String,
    orn: u64,
    lamports: u64,
    hash: String,
    buyer_orien: String,
    buyer_name: Option<String>,
    payout: String,
    password: Option<String>,
) -> Result<String, String> {
    let dir = folder(&app)?;
    let wallet = wallet_file(&dir).ok_or("no wallet yet")?;
    let password = tauri::async_runtime::spawn_blocking({
        let wallet = wallet.clone();
        move || approve_take(&wallet, password)
    })
    .await
    .map_err(|e| e.to_string())??;
    with_swaps(&app, password.clone(), move |dir, orien| {
        orders::fill_buy_order(
            orien,
            dir,
            &wallet,
            server_id,
            &order_pubkey,
            orn,
            lamports,
            &hash,
            &buyer_orien,
            buyer_name,
            &payout,
            password.as_deref(),
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Seller: sells `orn` ORN into a part-filling buy order (0 SOL needed).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn order_fill_book(
    app: AppHandle,
    server_id: i64,
    order_pubkey: String,
    orn: String,
    buyer_orien: String,
    buyer_name: Option<String>,
    payout: String,
    password: Option<String>,
) -> Result<String, String> {
    let orn = money::read(&orn)?;
    let dir = folder(&app)?;
    let wallet = wallet_file(&dir).ok_or("no wallet yet")?;
    let password = tauri::async_runtime::spawn_blocking({
        let wallet = wallet.clone();
        move || approve_take(&wallet, password)
    })
    .await
    .map_err(|e| e.to_string())??;
    with_swaps(&app, password.clone(), move |dir, orien| {
        orders::fill_book_order(orien, dir, &wallet, server_id, &order_pubkey, orn, &buyer_orien, buyer_name, &payout, password.as_deref())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Buyer: 1-click cancels a funded SOL buy order and returns SOL to `refund`.
#[tauri::command]
async fn order_cancel_buy(app: AppHandle, id: String) -> Result<(), String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || orders::cancel_buy_order(&dir, &id))
        .await
        .map_err(|error| error.to_string())?
}

/// Posts a buy offer for `orn` ORN paying `sol` SOL.
#[tauri::command]
async fn board_post_buy_sol(app: AppHandle, orn: String, sol: String, refund: String, password: Option<String>) -> Result<(), String> {
    let orn = money::read(&orn)?;
    let lamports = solswaps::read_sol(&sol)?;
    let dir = folder(&app)?;
    let wallet = wallet_file(&dir).ok_or("no wallet yet")?;
    tauri::async_runtime::spawn_blocking(move || {
        let password = approve_take(&wallet, password)?;
        board::post_buy_sol(&dir, &wallet, orn, lamports, &refund, password.as_deref())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Posts a buy offer for `orn` ORN paying `btc` Bitcoin.
#[tauri::command]
async fn board_post_buy(app: AppHandle, orn: String, btc: String, refund: String, password: Option<String>) -> Result<(), String> {
    let orn = money::read(&orn)?;
    let sats = swaps::read_btc(&btc)?;
    let dir = folder(&app)?;
    let wallet = wallet_file(&dir).ok_or("no wallet yet")?;
    tauri::async_runtime::spawn_blocking(move || {
        let password = approve_take(&wallet, password)?;
        board::post_buy(&dir, &wallet, orn, sats, &refund, password.as_deref())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Sells into a SOL buy offer: locks `orn` ORN and receives SOL at `payout`.
#[tauri::command]
async fn board_take_buy_sol(app: AppHandle, offer: i64, payout: String, orn: String, password: Option<String>) -> Result<(), String> {
    let orn = money::read(&orn)?;
    let dir = folder(&app)?;
    let wallet = wallet_file(&dir).ok_or("no wallet yet")?;
    tauri::async_runtime::spawn_blocking(move || {
        let password = approve_take(&wallet, password)?;
        board::take_buy_sol(&dir, &wallet, offer, orn, &payout, password.as_deref())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Sells into a Bitcoin buy offer: locks `orn` ORN and receives Bitcoin at `payout`.
#[tauri::command]
async fn board_take_buy(app: AppHandle, offer: i64, payout: String, orn: String, password: Option<String>) -> Result<(), String> {
    let orn = money::read(&orn)?;
    let dir = folder(&app)?;
    let wallet = wallet_file(&dir).ok_or("no wallet yet")?;
    tauri::async_runtime::spawn_blocking(move || {
        let password = approve_take(&wallet, password)?;
        board::take_buy(&dir, &wallet, offer, orn, &payout, password.as_deref())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Links this wallet to the signed-in marketplace account, as signing in
/// through the app does. Nothing is paid. False when no one is signed in.
#[tauri::command]
async fn board_link(app: AppHandle) -> Result<bool, String> {
    let dir = folder(&app)?;
    let address = wallet_file(&dir).and_then(|file| orien_net::keys::Wallet::peek(&file).ok()).map(|(address, _)| address.to_string()).ok_or("no wallet yet")?;
    tauri::async_runtime::spawn_blocking(move || board::link_wallet(&dir, &address)).await.map_err(|error| error.to_string())?
}

/// Market buyers pay this wallet from now on.
#[tauri::command]
async fn board_paid_wallet(app: AppHandle, address: String) -> Result<(), String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::set_paid_wallet(&dir, &address)).await.map_err(|error| error.to_string())?
}

/// Takes a wallet off the Orien profile.
#[tauri::command]
async fn board_wallet_remove(app: AppHandle, address: String, account: i64) -> Result<(), String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        profile_link::check_account(&dir, account)?;
        board::remove_wallet(&dir, &address)?;
        profile_link::clear_attempt(&dir, account, &address);
        Ok(())
    }).await.map_err(|error| error.to_string())?
}

#[tauri::command]
async fn board_withdraw(app: AppHandle, offer: i64) -> Result<(), String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::withdraw(&dir, offer)).await.map_err(|error| error.to_string())?
}

/// Asks the Mac, once, whether the wallet may show notifications, so the
/// question comes as the wallet opens and not with the first payment,
/// which macOS would drop while asking. Elsewhere there is nothing to ask.
#[tauri::command]
fn notifications_ask(app: AppHandle) {
    // Phones also sign up with Apple or Firebase, to be told of payments
    // while closed.
    #[cfg(mobile)]
    push::start(&app);
    #[cfg(not(mobile))]
    let _ = app;
    #[cfg(target_os = "macos")]
    {
        use objc2_user_notifications::{UNAuthorizationOptions, UNUserNotificationCenter};
        // Only a bundled app may ask; a bare program would be stopped.
        if objc2_foundation::NSBundle::mainBundle().bundleIdentifier().is_none() {
            return;
        }
        let center = UNUserNotificationCenter::currentNotificationCenter();
        let done = block2::RcBlock::new(|_granted: objc2::runtime::Bool, _error: *mut objc2_foundation::NSError| {});
        center.requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound | UNAuthorizationOptions::Badge,
            &done,
        );
    }
}

/// Tells the Market this device's wallets and their names, while signed in,
/// when they changed.
#[tauri::command]
async fn board_wallets_sync(app: AppHandle) -> Result<(), String> {
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || board::report_wallets(&dir, false)).await.map_err(|error| error.to_string())?
}

/// Tells the Market server which wallets this phone wants to hear about,
/// when that changed. Nothing to do on computers.
#[tauri::command]
async fn push_sync() {
    #[cfg(mobile)]
    let _ = tauri::async_runtime::spawn_blocking(push::sync).await;
}

/// The wallet's commands answer the wallet's own page only: a mini app's
/// webview is turned away, whatever it calls.
fn guarded<R: tauri::Runtime>(
    handler: impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke| {
        #[cfg(desktop)]
        if !miniapps::allowed(invoke.message.webview_ref().label()) {
            invoke.resolver.reject("Apps can't use the wallet directly: ask through window.orien.");
            return true;
        }
        handler(invoke)
    }
}

/// Starts the app: the desktop program's main, and the phone app's entry.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Started by Firefox for its extension: pass its questions to the
    // running app and nothing else.
    #[cfg(desktop)]
    if firefox::asked_by_firefox() {
        firefox::answer_firefox();
        return;
    }
    // Started as administrator to grant the right for large pages: do
    // that and nothing else.
    #[cfg(desktop)]
    large_pages::grant_if_asked();
    #[cfg(target_os = "linux")]
    linux::take_over_older_copy();
    #[cfg(target_os = "linux")]
    linux::register_appimage();
    // Linux with NVIDIA graphics: WebKit's newer way of drawing crashes the
    // app (seen switching themes); the older way is steady everywhere.
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        // SAFETY: set before any other thread starts.
        unsafe { std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1") };
    }
    let builder = tauri::Builder::default();
    // Mini apps' files and their questions for the wallet.
    #[cfg(desktop)]
    let builder = builder.register_asynchronous_uri_scheme_protocol(miniapps::SCHEME, |ctx, request, responder| {
        miniapps::serve(ctx.app_handle(), ctx.webview_label(), request, responder)
    });
    // Reopening after an update that installed by itself: stay behind the
    // app the person is using (a Mac brings a starting app in front).
    #[cfg(target_os = "macos")]
    let builder = builder.activate_ignoring_other_apps(
        !std::env::var_os("HOME").is_some_and(|home| std::path::Path::new(&home).join("Library/Application Support/network.orien.wallet/reopen-as").exists()),
    );
    // One copy at a time on computers: opening it again shows the one that
    // is running (from the tray, too) instead of starting another.
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| background::show(app)));
    // The window opens at the size and place it was left, never shown by
    // it: a start at login stays out of sight.
    #[cfg(desktop)]
    // (Not an app popped out into its own window: that opens at the wallet
    // window's size every time, not a remembered one.)
    let builder = builder.plugin(
        tauri_plugin_window_state::Builder::default()
            .with_state_flags(background::WINDOW_STATE)
            .with_filter(|label| !label.starts_with("popped-"))
            .build(),
    );
    #[cfg(target_os = "android")]
    let builder = builder.plugin(tauri_plugin_fs::init());
    let builder = builder.plugin(tauri_plugin_dialog::init()).plugin(tauri_plugin_haptics::init()).plugin(tauri_plugin_notification::init()).plugin(tauri_plugin_opener::init());
    // iPhones scan the QR code another device shows, to move a wallet here.
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init()).plugin(tauri_plugin_deep_link::init());
    // The caption overlay lives inside Bunny's nested frame, beyond the wallet stylesheet.
    #[cfg(mobile)]
    let builder = builder.plugin(
        tauri::plugin::Builder::<_>::new("orientube-captions")
            .js_init_script_on_all_frames(include_str!("orientube-captions.js"))
            .build(),
    );
    // Desktop copies update themselves; iPhone copies come from the App Store.
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build()).plugin(
        tauri_plugin_autostart::Builder::new().args([background::QUIET]).build(),
    );
    builder
        .setup(|app| {
            // Test copies of the app use Solana's free test network, for
            // swaps and the built-in Solana wallet alike.
            solswaps::set_cluster(app.config().identifier.contains(".check"));
            // Computers keep the wallet running in the menu bar or tray; the
            // window starts hidden so a login start shows nothing.
            #[cfg(desktop)]
            background::setup(app.handle())?;
            #[cfg(desktop)]
            miniapps::keep_updated(app.handle());
            // Kept awake, if the person asked, from the moment it starts.
            #[cfg(desktop)]
            awake::start(app.handle());
            #[cfg(desktop)]
            extension::serve(app.handle().clone());
            #[cfg(desktop)]
            std::thread::spawn(firefox::register);
            // Your rigs, live: each machine's change reaches the window at once.
            #[cfg(not(android_play))]
            if let Ok(dir) = folder(app.handle()) {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    use tauri::Emitter;
                    board::rigs_live(&dir, |update| {
                        let _ = handle.emit("rig-update", update);
                    })
                });
            }
            #[cfg(mobile)]
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                #[cfg(target_os = "ios")]
                keyboard::hold_still(&window);
            }
            #[cfg(target_os = "ios")]
            {
                keyboard::hide_accessory_bar();
                keyboard::follow(app.handle().clone());
            }
            Ok(())
        })
        .invoke_handler(guarded(tauri::generate_handler![exchanges::exchanges_list, exchanges::exchange_open, miniapps::apps_installed, miniapps::apps_discover, miniapps::app_add, miniapps::app_remove, miniapps::app_report, miniapps::developer_mode, miniapps::app_load_folder, miniapps::app_widen, miniapps::app_open, miniapps::app_close, miniapps::app_pay_answer, miniapps::app_account_answer, miniapps::app_board, miniapps::app_pop_out, miniapps::app_focus_popped, miniapps::app_freshen, miniapps::apps_sync, miniapps::apps_sync_setting, miniapps::app_order, miniapps::app_data_pull, miniapps::app_preview, miniapps::app_load_demo, share_address, biometry_kind, portfolio::chain_request, assets::solana_devnet_address, assets::solana_devnet_balances, assets::solana_devnet_history, assets::solana_devnet_transaction_activity, solana_send::solana_devnet_quote, solana_send::solana_devnet_send, solana_send::solana_devnet_receipt, solana_send::swap::devnet_swap_quote, solana_send::swap::devnet_swap_max, solana_send::swap::devnet_swap_approve, solana_send::swap::devnet_swap_status, has_wallet, create_wallet, save_phrase, restore_wallet, set_password, choose_wallet, overview_now, send_payment, send_payment_at, staking_now, staking_positions, staking_validators, staking_check, staking_send, activity, quote, contacts, save_contact, delete_contact, contacts_sync, members, save_member, delete_member, biometric_unlock, biometric_enable, #[cfg(not(android_play))] update::check_update, #[cfg(not(android_play))] update::install_update, #[cfg(not(android_play))] update::download_update, #[cfg(not(android_play))] update::away_seconds, #[cfg(not(android_play))] mine_start, #[cfg(not(android_play))] mine_stop, #[cfg(not(android_play))] mine_resume, #[cfg(not(android_play))] mine_set, #[cfg(not(android_play))] mine_status, #[cfg(not(android_play))] mine_on_battery, #[cfg(not(android_play))] mine_benchmark, #[cfg(not(android_play))] mine_benchmark_cancel, #[cfg(not(android_play))] large_pages_state, #[cfg(not(android_play))] large_pages_set_up, wallets, wallet_balances, use_wallet, rename_wallet, add_wallet, forget_wallet, swap_list, swap_sell, swap_buy, swap_accept, swap_step, swap_smallest, board_offers, board_me, board_here, board_email_start, board_email_finish, board_sign_out, board_post, board_take, board_withdraw, board_link, notifications_ask, push_sync, open_network_map, board_wallets_sync, board_post_sol, board_take_sol, board_post_buy, board_post_buy_sol, board_take_buy, board_take_buy_sol, order_list, order_create_buy, order_fill_buy, order_fill_book, order_cancel_buy, sol_open, sol_cluster, sol_payout_check, open_site, qr_code, address_qr, wallet_profiles, #[cfg(any(target_os = "ios", target_os = "android"))] nexus_request, board_profile_save, board_picture_pick, validator_picture_pick, profile_link::profile_link_quote, profile_link::profile_link_confirm, board_wallet_states, articles_list, article_get, #[cfg(not(android_play))] rigs_list, #[cfg(not(android_play))] rigs_new_code, #[cfg(not(android_play))] rig_rename, #[cfg(not(android_play))] rig_remove, #[cfg(not(android_play))] rigs_remove, #[cfg(not(android_play))] rig_report, market_image,
            theme_store_picture, board_banner_remove, market_search, market_listings, market_listing, market_profile, market_call, collection_preview, market_pick_pictures, market_listing_picture, community_picture, #[cfg(mobile)] save_postcard, #[cfg(mobile)] save_image, #[cfg(mobile)] upload_postcard, klipy_gifs, dock_badge, mac_notify, board_delete_account, wallet_icons, set_wallet_icon, vault_ready, vault_unlock, open_contact, pair_offer, pair_offer_wait, pair_offer_send, pair_join, pair_join_wait, pair_invite, pair_invite_wait, pair_accept, pair_wallets, pair_accept_send, pair_cancel, wallet_phrase, phrase_check, app_theme, set_app_theme, set_backdrop, theme_picture_save, theme_picture_load, theme_picture_delete, explorer, window_wide, window_ready, app_prefs, set_app_pref, app_unlock, computer_settings, set_computer_setting, notifications_muted, set_notification, open_legal, open_post_link, open_extension, haptics::haptic, haptics::haptic_ready, sitesignin::site_signin_answer, board_paid_wallet, board_wallet_remove]))
        .build(tauri::generate_context!())
        .expect("the wallet window could not start")
        .run(|_app, _event| {
            // On a Mac, a click on the Dock icon brings the window back.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                background::show(_app);
            }
        });
}

#[cfg(test)]
mod tests {
    /// What a balance check saw is written down only when no payment had a
    /// turn since the check began, and a check never waits for one.
    #[test]
    fn a_balance_check_gives_way_to_payments() {
        let turns = super::Turns(std::sync::Mutex::new(0));
        let before = turns.count();
        assert!(before.is_some());
        drop(turns.still(before).expect("nobody had a turn"));
        // Another check wrote down its own meanwhile.
        assert!(turns.still(before).is_none());

        let before = turns.count();
        let paying = turns.take();
        assert!(turns.still(before).is_none(), "a payment is going out");
        assert!(turns.count().is_none() && turns.try_take().is_none());
        assert!(turns.still(turns.count()).is_none(), "begun during a payment");
        drop(paying);
        assert!(turns.still(before).is_none(), "a payment went out");
        assert!(turns.still(None).is_none(), "begun during a payment that is over");
        assert!(turns.still(turns.count()).is_some());
    }

    #[test]
    fn recovery_inputs_preserve_numbered_and_legacy_accounts() {
        let master = [33; 32];
        let phrase = orien_net::phrase::to_words(&master).join(" ");
        let decode = |value| serde_json::from_value::<super::RecoveryInput>(value).unwrap().decode().unwrap();
        assert!(decode(serde_json::json!(phrase)) == (master, 1));
        assert!(decode(serde_json::json!({"phrase":phrase,"account":2})) == (master, 2));
        for account in [serde_json::json!(0), serde_json::json!(-1), serde_json::json!(4294967296_u64)] {
            let input = serde_json::json!({"phrase":phrase,"account":account});
            assert!(serde_json::from_value::<super::RecoveryInput>(input).is_err());
        }
    }

    /// Installed again, an iPhone app finds itself in a new folder: the
    /// wallets it made are found there, under the names they were given.
    #[test]
    fn wallets_follow_the_apps_folder() {
        let dir = std::env::temp_dir().join(format!("orien-moved-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("wallets")).unwrap();
        std::fs::write(dir.join("wallets/wallet-1.wallet"), "{}").unwrap();
        let old = std::path::PathBuf::from("/var/mobile/Containers/Data/Application/OLD/Library/wallets/wallet-1.wallet");
        let saved = super::Settings {
            wallets: vec![super::Named { name: "Savings".into(), path: old.clone() }],
            current: Some(old),
            ..Default::default()
        };
        super::save_settings(&dir, &saved).unwrap();
        let found = super::settings(&dir);
        assert_eq!(found.wallets[0].path, dir.join("wallets/wallet-1.wallet"));
        assert_eq!(found.current, Some(dir.join("wallets/wallet-1.wallet")));
        assert_eq!(found.wallets[0].name, "Savings");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A whole swap with the app's own code: a real lock and a real claim on
    /// a running local test network, and a pretend Bitcoin network. Start one
    /// first, with epochs short enough for a swap's 48 hours to fit in 720:
    /// `orien devnet init --dir /tmp/orien-swap-net --epoch-seconds 600 && orien devnet
    /// run --dir /tmp/orien-swap-net`, then run with ORIEN_DEVNET set to it.
    #[test]
    fn a_whole_swap_on_a_local_network() {
        use orien_swap::bitcoin::{Address, CompressedPublicKey, Network};
        use orien_swap::swap::{Offer, Orien, Reply, Stage, Swap};
        use orien_swap::testing::TestChain;
        let Ok(root) = std::env::var("ORIEN_DEVNET") else {
            eprintln!("ORIEN_DEVNET is not set; skipped");
            return;
        };
        let root = std::path::Path::new(&root);
        let genesis = root.join("genesis.json");
        let client = super::connect(&genesis).unwrap();
        let network = orien_net::keys::load_genesis(&genesis).unwrap();
        let side = |wallet: std::path::PathBuf| super::swaps::AppOrien {
            client: &client,
            wallet_file: wallet,
            password: None,
            fees: network.fee,
            network: network.id().to_string(),
            epoch_seconds: network.epoch_seconds,
        };
        let seller = side(root.join("wallets/alice.wallet"));
        let fresh = root.join(format!("buyer-{}.wallet", std::process::id()));
        orien_net::keys::Wallet::create(&fresh).unwrap();
        let buyer = side(fresh.clone());
        let btc = || {
            let (_, key) = orien_swap::htlc::new_key();
            Address::p2wpkh(&CompressedPublicKey(key.inner), Network::Regtest).to_string()
        };
        let bitcoin = TestChain::at(100);
        let chain = orien_swap::chain::Explorers::one(bitcoin.clone());

        let orn = 5 * orien_ledger::COIN;
        let mut sell = Swap::sell(&seller, Network::Regtest, buyer.me(), orn, 1_000_000, &btc()).unwrap();
        sell.advance(&chain, &seller).unwrap();
        let offer = Offer::read(&sell.offer(seller.network()).unwrap().code()).unwrap();
        let (mut buy, reply) = Swap::buy(&buyer, &chain, Network::Regtest, &offer, &btc()).unwrap();
        sell.accept(&chain, &seller, &Reply::read(&reply.code()).unwrap()).unwrap();
        bitcoin.pay(&buy.bitcoin_address().unwrap(), 1_000_000);
        bitcoin.mine(3);
        for _ in 0..4 {
            sell.advance(&chain, &seller).unwrap();
            buy.advance(&chain, &buyer).unwrap();
        }
        bitcoin.mine(3);
        sell.advance(&chain, &seller).unwrap();
        buy.advance(&chain, &buyer).unwrap();
        assert_eq!((sell.stage, buy.stage), (Stage::Done, Stage::Done));
        let status = client.account(&buyer.me(), 0);
        assert_eq!(status.spendable, Some(orn as i128 - network.fee.min as i128), "the buyer has the ORN, less the claim's fee");
        let _ = std::fs::remove_file(fresh);
    }

    /// A whole swap through a running test copy of the swap board, between
    /// alice and bob of a running local test network, on a pretend Bitcoin
    /// network: alice posts, bob takes, and each side's wallet does the rest
    /// through the board. Needs ORIEN_DEVNET, ORIEN_MARKET (a debug build)
    /// and ORIEN_BOARD_TEST, a folder with `alice` and `bob` folders whose
    /// board.json holds a session of a board account.
    #[test]
    #[ignore = "needs a local network and a test copy of the swap board"]
    fn a_whole_swap_through_the_board() {
        use orien_swap::bitcoin::{Address, CompressedPublicKey, Network};
        use orien_swap::swap::Stage;
        use orien_swap::testing::TestChain;
        let root = std::path::PathBuf::from(std::env::var("ORIEN_DEVNET").unwrap());
        let folders = std::path::PathBuf::from(std::env::var("ORIEN_BOARD_TEST").unwrap());
        let genesis = root.join("genesis.json");
        let client = super::connect(&genesis).unwrap();
        let network = orien_net::keys::load_genesis(&genesis).unwrap();
        let side = |name: &str| super::swaps::AppOrien {
            client: &client,
            wallet_file: root.join(format!("wallets/{name}.wallet")),
            password: None,
            fees: network.fee,
            network: network.id().to_string(),
            epoch_seconds: network.epoch_seconds,
        };
        let (alice, bob) = (side("alice"), side("bob"));
        let (alice_dir, bob_dir) = (folders.join("alice"), folders.join("bob"));
        let btc = || {
            let (_, key) = orien_swap::htlc::new_key();
            Address::p2wpkh(&CompressedPublicKey(key.inner), Network::Regtest).to_string()
        };
        let bitcoin = TestChain::at(100);
        let chain = orien_swap::chain::Explorers::one(bitcoin.clone());
        let bob_before = client.account(&orien_net::keys::Wallet::peek(&bob.wallet_file).unwrap().0, 0).spendable.unwrap();

        // Alice posts 5 ORN for 0.01 BTC; bob takes it.
        let orn = 5 * orien_ledger::COIN;
        super::board::post_on(&alice_dir, &alice.wallet_file, Network::Regtest, orn, 1_000_000, &btc()).unwrap();
        let posted = super::board::mine(&alice_dir).unwrap();
        let id = posted.as_array().unwrap().iter().find(|s| s["offer"]["state"] == "open").unwrap()["offer"]["id"].as_i64().unwrap();
        let bob_address = orien_net::keys::Wallet::peek(&bob.wallet_file).unwrap().0.to_string();
        super::board::take_on(&bob_dir, &bob.wallet_file, Network::Regtest, id, &bob_address, &btc()).unwrap();

        let (mut alice_swaps, mut bob_swaps) = (Vec::new(), Vec::new());
        let mut paid = false;
        let mut board_state = String::new();
        for round in 0..40 {
            super::board::drive_on(&alice, Network::Regtest, &chain, &alice_dir, &mut alice_swaps).unwrap();
            super::swaps::step_on(&alice, &chain, &alice_dir, &mut alice_swaps).unwrap();
            super::board::drive_on(&bob, Network::Regtest, &chain, &bob_dir, &mut bob_swaps).unwrap();
            super::swaps::step_on(&bob, &chain, &bob_dir, &mut bob_swaps).unwrap();
            // Bob pays the Bitcoin, as a person would, once his wallet shows
            // where.
            if !paid
                && let Some(kept) = bob_swaps.first()
                && kept.swap.stage == Stage::WaitingForBitcoin
            {
                bitcoin.pay(&kept.swap.bitcoin_address().unwrap(), 1_000_000);
                paid = true;
            }
            if paid {
                bitcoin.mine(1);
            }
            let stages: Vec<_> = alice_swaps.iter().chain(&bob_swaps).map(|k| format!("{:?} {:?}", k.swap.stage, k.problem)).collect();
            board_state = super::board::mine(&alice_dir).unwrap().as_array().unwrap().iter()
                .find(|s| s["offer"]["id"] == id).map(|s| s["offer"]["state"].as_str().unwrap().to_string()).unwrap_or_default();
            println!("round {round}: board {board_state}; {stages:?}");
            if board_state == "done" && alice_swaps.iter().chain(&bob_swaps).all(|k| k.swap.stage == Stage::Done) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        assert_eq!(board_state, "done");
        assert_eq!((alice_swaps[0].swap.stage.clone(), bob_swaps[0].swap.stage.clone()), (Stage::Done, Stage::Done));
        let bob_after = client.account(&orien_net::keys::Wallet::peek(&bob.wallet_file).unwrap().0, 0).spendable.unwrap();
        assert_eq!(bob_after - bob_before, orn as i128 - network.fee.min as i128, "bob has the ORN, less the claim's fee");
    }
    /// The same swap, with Bob's app closed from the moment he has paid: Alice's
    /// wallet takes the Bitcoin and delivers Bob's ORN to him all the same.
    #[test]
    #[ignore = "needs a local network and a test copy of the swap board"]
    fn the_seller_delivers_when_the_buyer_is_away() {
        use orien_swap::bitcoin::{Address, CompressedPublicKey, Network};
        use orien_swap::swap::Stage;
        use orien_swap::testing::TestChain;
        let root = std::path::PathBuf::from(std::env::var("ORIEN_DEVNET").unwrap());
        let folders = std::path::PathBuf::from(std::env::var("ORIEN_BOARD_TEST").unwrap());
        let genesis = root.join("genesis.json");
        let client = super::connect(&genesis).unwrap();
        let network = orien_net::keys::load_genesis(&genesis).unwrap();
        let side = |name: &str| super::swaps::AppOrien {
            client: &client,
            wallet_file: root.join(format!("wallets/{name}.wallet")),
            password: None,
            fees: network.fee,
            network: network.id().to_string(),
            epoch_seconds: network.epoch_seconds,
        };
        let (alice, bob) = (side("alice"), side("bob"));
        let (alice_dir, bob_dir) = (folders.join("alice"), folders.join("bob"));
        let btc = || {
            let (_, key) = orien_swap::htlc::new_key();
            Address::p2wpkh(&CompressedPublicKey(key.inner), Network::Regtest).to_string()
        };
        let bitcoin = TestChain::at(100);
        let chain = orien_swap::chain::Explorers::one(bitcoin.clone());
        let bob_before = client.account(&orien_net::keys::Wallet::peek(&bob.wallet_file).unwrap().0, 0).spendable.unwrap();

        // Alice posts 5 ORN for 0.01 BTC; bob takes it.
        let orn = 5 * orien_ledger::COIN;
        super::board::post_on(&alice_dir, &alice.wallet_file, Network::Regtest, orn, 1_000_000, &btc()).unwrap();
        let posted = super::board::mine(&alice_dir).unwrap();
        let id = posted.as_array().unwrap().iter().find(|s| s["offer"]["state"] == "open").unwrap()["offer"]["id"].as_i64().unwrap();
        let bob_address = orien_net::keys::Wallet::peek(&bob.wallet_file).unwrap().0.to_string();
        super::board::take_on(&bob_dir, &bob.wallet_file, Network::Regtest, id, &bob_address, &btc()).unwrap();

        let (mut alice_swaps, mut bob_swaps) = (Vec::new(), Vec::new());
        let mut paid = false;
        let mut board_state = String::new();
        // The seller waits an epoch before delivering, so an open buyer's
        // wallet can claim first: give it a few epochs.
        for round in 0..900 {
            super::board::drive_on(&alice, Network::Regtest, &chain, &alice_dir, &mut alice_swaps).unwrap();
            super::swaps::step_on(&alice, &chain, &alice_dir, &mut alice_swaps).unwrap();
            // Bob's app closes once he has paid and Alice's wallet has his
            // reply: only Alice's runs on.
            let bob_away = paid && alice_swaps.first().is_some_and(|k| !matches!(k.swap.stage, Stage::Preparing | Stage::WaitingForReply));
            if !bob_away {
                super::board::drive_on(&bob, Network::Regtest, &chain, &bob_dir, &mut bob_swaps).unwrap();
                super::swaps::step_on(&bob, &chain, &bob_dir, &mut bob_swaps).unwrap();
            }
            // Bob pays the Bitcoin, as a person would, once his wallet shows
            // where.
            if !paid
                && let Some(kept) = bob_swaps.first()
                && kept.swap.stage == Stage::WaitingForBitcoin
            {
                bitcoin.pay(&kept.swap.bitcoin_address().unwrap(), 1_000_000);
                paid = true;
            }
            if paid {
                bitcoin.mine(1);
            }
            let stages: Vec<_> = alice_swaps.iter().chain(&bob_swaps).map(|k| format!("{:?} {:?}", k.swap.stage, k.problem)).collect();
            board_state = super::board::mine(&alice_dir).unwrap().as_array().unwrap().iter()
                .find(|s| s["offer"]["id"] == id).map(|s| s["offer"]["state"].as_str().unwrap().to_string()).unwrap_or_default();
            println!("round {round}: board {board_state}; {stages:?}");
            if alice_swaps.first().is_some_and(|k| k.swap.finished()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1000));
        }
        let _ = board_state;
        assert!(alice_swaps[0].swap.finished(), "Alice's wallet took the Bitcoin and delivered");
        let bob_after = client.account(&orien_net::keys::Wallet::peek(&bob.wallet_file).unwrap().0, 0).spendable.unwrap();
        assert_eq!(bob_after - bob_before, orn as i128 - network.fee.min as i128, "bob has the ORN, less the claim's fee");
    }

    /// Signing up to a test copy of the swap board with an emailed code,
    /// taking an offer at once with no linked wallet, and then linking bob's
    /// wallet, as signing in in the app does. Needs ORIEN_DEVNET, ORIEN_MARKET (a debug
    /// build) pointing at a board that watches that network and prints its
    /// codes to the file ORIEN_BOARD_LOG.
    #[test]
    #[ignore = "needs a local network and a test copy of the swap board"]
    fn signing_up_links_the_wallet_on_the_board() {
        let root = std::path::PathBuf::from(std::env::var("ORIEN_DEVNET").unwrap());
        let log = std::path::PathBuf::from(std::env::var("ORIEN_BOARD_LOG").unwrap());
        let dir = std::env::temp_dir().join(format!("orien-board-signup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let email = format!("signup-{}@example.com", std::process::id());

        super::board::email_start(&dir, &email).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let text = std::fs::read_to_string(&log).unwrap();
        let line = text.lines().rev().find(|line| line.contains(&email)).expect("the code in the log");
        let code = line.rsplit(' ').next().unwrap().trim();
        assert!(!super::board::email_finish(&dir, &email, code, None).unwrap(), "a new email asks for a name");
        assert!(super::board::email_finish(&dir, &email, code, Some("Bob (signup test)")).unwrap());
        let me = super::board::me(&dir).unwrap().expect("signed in");
        assert_eq!((me["name"].as_str(), me["wallet"].as_str()), (Some("Bob (signup test)"), None));

        // Signed in with no verified wallet, an account can take an offer
        // at once, for this wallet's address.
        let bob_file = root.join("wallets/bob.wallet");
        let bob = orien_net::keys::Wallet::peek(&bob_file).unwrap().0.to_string();
        let offers = super::board::offers(&dir).unwrap();
        if let Some(offer) = offers["offers"].as_array().and_then(|o| o.first()).and_then(|o| o["id"].as_i64()) {
            let refund = "bcrt1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080";
            super::board::take_on(&dir, &bob_file, orien_swap::bitcoin::Network::Regtest, offer, &bob, refund).unwrap();
        }

        // Signing in links the wallet, with no payment.
        assert!(super::board::link_wallet(&dir, &bob).unwrap());
        assert_eq!(super::board::me(&dir).unwrap().unwrap()["wallet"].as_str(), Some(bob.as_str()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Reads a wallet from a running local test network, if there is one:
    /// `orien devnet init && orien devnet run` in the repository root, then
    /// run with ORIEN_DEVNET=devnet.
    #[test]
    fn reads_a_wallet_from_the_local_network() {
        let Ok(root) = std::env::var("ORIEN_DEVNET") else {
            eprintln!("ORIEN_DEVNET does not name a running local test network; skipped");
            return;
        };
        let root = std::path::Path::new(&root);
        if !root.join("genesis.json").is_file() {
            eprintln!("no local test network at {}; skipped", root.display());
            return;
        }
        let view = super::overview(&root.join("wallets/alice.wallet"), &root.join("genesis.json")).unwrap().0;
        assert_eq!(view.address.len(), 64);
        assert!(view.balance.is_some());
        assert_eq!(view.answered, view.validators);
        println!("{} holds {:?}", view.address, view.balance);
    }

    /// Reads this computer's wallet's balance from the live network the app
    /// is built for. Read-only: nothing is signed or sent. Run with
    /// `cargo test -- --ignored live`.
    #[test]
    #[ignore = "reaches the live network"]
    fn reads_the_live_network() {
        let dir = std::env::temp_dir().join("orien-wallet-live-check");
        std::fs::create_dir_all(&dir).unwrap();
        let genesis = super::genesis_file(&dir).unwrap();
        let wallet = super::shared_wallet(&dir);
        assert!(wallet.is_file(), "no wallet at {}", wallet.display());
        let (view, client, address) = super::overview(&wallet, &genesis).unwrap();
        if let Some(page) = client.activity(&address, 0, orien_net::history::MAX_ENTRIES) {
            let sent = page.entries.iter().filter(|e| e.income == orien_ledger::Income::Sent).count();
            println!("activity since epoch {}: {} entries, {} of them sent", page.since, page.entries.len(), sent);
        }
        match client.history(&address, 0, orien_net::history::MAX_ENTRIES) {
            Some(page) => {
                println!("history kept since epoch {}, now epoch {}:", page.since, page.epoch);
                for item in &page.entries {
                    println!("  epoch {} {:?} {} ORN", item.epoch, item.income, super::money::show(item.amount as i128));
                }
            }
            None => println!("no validator keeps history yet"),
        }
        println!(
            "{} holds {:?} ORN after {} payments; {} of {} validators answered; epoch {}; password: {}",
            view.address, view.balance, view.payments, view.answered, view.validators, view.epoch, view.locked
        );
        assert!(view.balance.is_some());
    }

    /// Sends 1 from alice to bob on a running local test network, through
    /// the app's own sending code, and checks both balances moved.
    #[test]
    fn sends_a_payment_on_the_local_network() {
        let Ok(root) = std::env::var("ORIEN_DEVNET") else {
            eprintln!("ORIEN_DEVNET does not name a running local test network; skipped");
            return;
        };
        let root = std::path::Path::new(&root);
        if !root.join("genesis.json").is_file() {
            eprintln!("no local test network at {}; skipped", root.display());
            return;
        }
        let (alice, bob, genesis) =
            (root.join("wallets/alice.wallet"), root.join("wallets/bob.wallet"), root.join("genesis.json"));
        let balance = |file: &std::path::Path| super::overview(file, &genesis).unwrap().0.units.unwrap();
        let (alice_before, bob_before) = (balance(&alice), balance(&bob));
        let fees = orien_net::keys::load_genesis(&genesis).unwrap().fee;

        let client = super::connect(&genesis).unwrap();
        let mut wallet = super::open_signing(&alice, None).unwrap();
        let to = super::peek(&bob).unwrap().0;
        let amount = 250_000_000; // 0.25 coin
        let sent = super::send::send(&client, &mut wallet, fees, to, amount).unwrap();
        assert!(!sent.earlier);
        assert_eq!(sent.fee, fees.on(&orien_ledger::Kind::Payment, amount));
        println!("sent {} with a fee of {} in {:.3} s", sent.amount_text, sent.fee_text, sent.seconds);

        let (alice_after, bob_after) = (balance(&alice), balance(&bob));
        assert_eq!(alice_after, alice_before - amount as i128 - sent.fee as i128);
        assert_eq!(bob_after, bob_before + amount as i128);

        // Bob's history names the payment, and who sent it.
        let alice_id = super::peek(&alice).unwrap().0;
        let page = client.history(&to, 0, orien_net::history::MAX_ENTRIES).expect("validators keep history");
        assert!(
            page.entries.iter().any(|item| item.income == orien_ledger::Income::Payment
                && item.amount == amount
                && item.counterparty == Some(alice_id)),
            "the payment is in bob's history"
        );
    }
}
