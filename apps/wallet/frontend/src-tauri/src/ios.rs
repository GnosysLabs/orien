//! The iPhone app's web view, as 1.x set it up: no "previous / next / done"
//! bar above the keyboard, the page made shorter to end at the keyboard (the
//! page is told how much it covers, in a "keyboard" event), the page pinned
//! so iOS never slides it, the theme's colour behind it, and the usual share
//! sheet from the bottom.
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::sel;
use tauri::{AppHandle, Manager};

/// Shows the window and sets its web view up. Runs once, at start.
pub fn setup(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        hold_still(&window);
    }
    hide_accessory_bar();
    follow(app.clone());
}

/// The theme's background, behind and around the page, and the clock and
/// battery dark on a light theme.
#[tauri::command]
pub fn phone_backdrop(app: AppHandle, red: u8, green: u8, blue: u8, light: bool) {
    let _ = app.run_on_main_thread(move || backdrop(red, green, blue, light));
}

/// The share sheet, for an address or a link.
#[tauri::command]
pub fn phone_share(app: AppHandle, text: String) {
    let _ = app.run_on_main_thread(move || share(&text, None));
}

/// A tap of the Taptic Engine, as iPhone apps give: "select" when a choice
/// changes (a tab, a switch, a wallet), "success", "warning" or "error" when
/// something finishes.
#[tauri::command]
pub fn phone_haptic(app: AppHandle, kind: String) {
    let _ = app.run_on_main_thread(move || unsafe {
        use objc2::{class, msg_send};
        let outcome: Option<isize> = match kind.as_str() {
            "success" => Some(0),
            "warning" => Some(1),
            "error" => Some(2),
            _ => None,
        };
        if let Some(outcome) = outcome {
            let generator: *mut AnyObject = msg_send![class!(UINotificationFeedbackGenerator), new];
            if !generator.is_null() {
                let _: () = msg_send![generator, notificationOccurred: outcome];
                let _: () = msg_send![generator, release];
            }
        } else {
            let generator: *mut AnyObject = msg_send![class!(UISelectionFeedbackGenerator), new];
            if !generator.is_null() {
                let _: () = msg_send![generator, selectionChanged];
                let _: () = msg_send![generator, release];
            }
        }
    });
}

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
            // An app never zooms: not by pinching, not when a text field is
            // tapped. (The page's viewport says so too.)
            let _: () = msg_send![scroll, setMinimumZoomScale: 1.0f64];
            let _: () = msg_send![scroll, setMaximumZoomScale: 1.0f64];
            let _: () = msg_send![scroll, setBouncesZoom: false];
            let pinch: *mut AnyObject = msg_send![scroll, pinchGestureRecognizer];
            if !pinch.is_null() {
                let _: () = msg_send![pinch, setEnabled: false];
            }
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
        // Behind the web view, black until the page sets its theme's, so the
        // moment the keyboard is still rising shows no black band.
        let holder: *mut AnyObject = msg_send![web, superview];
        let color: *mut AnyObject = msg_send![objc2::class!(UIColor), colorWithRed: 0.0f64, green: 0.0f64, blue: 0.0f64, alpha: 1.0f64];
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
